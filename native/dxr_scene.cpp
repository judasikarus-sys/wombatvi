// SPDX-License-Identifier: AGPL-3.0-or-later
#include <d3d12.h>
#include <dxgi1_4.h>
#include <wrl/client.h>

#include <algorithm>
#include <array>
#include <memory>
#include <new>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <stdexcept>

#include "dxr_scene_dxil.h"
#include "dxr_backend.h"
#include "dxr_scene.h"
#include "dxr_instances.h"
#include "dxr_budget.h"

using Microsoft::WRL::ComPtr;

namespace {

struct Failure { HRESULT hr; };
struct Readback {
    std::uint32_t hits[4];
    UINT64 ticks[4];
};
struct Scene {
    ComPtr<ID3D12RootSignature> root;
    ComPtr<ID3D12StateObject> state;
    ComPtr<ID3D12Resource> table, vertices, blas, original_instance, moved_instance,
        tlas, scratch, result, readback;
    ComPtr<ID3D12QueryHeap> timestamps;
    wombatvi_dxr_scene_result_v1 sizes{};
};

void check(HRESULT hr, const char* operation)
{
    if (FAILED(hr)) {
        std::fprintf(stderr, "%s failed (0x%08lx).\n", operation,
                     static_cast<unsigned long>(hr));
        throw Failure{hr};
    }
}

ComPtr<ID3D12Resource> buffer(ID3D12Device* device, UINT64 bytes,
    D3D12_HEAP_TYPE heap, D3D12_RESOURCE_STATES state,
    D3D12_RESOURCE_FLAGS flags = D3D12_RESOURCE_FLAG_NONE)
{
    ComPtr<ID3D12Resource> resource;
    check(wombatvi_dxr_buffer_v1(device, bytes, heap, state, flags,
        resource.GetAddressOf()), "Create buffer");
    return resource;
}

void write(ID3D12Resource* resource, const void* data, SIZE_T size)
{
    void* mapped = nullptr;
    const D3D12_RANGE no_reads{};
    check(resource->Map(0, &no_reads, &mapped), "Map upload");
    std::memcpy(mapped, data, size);
    const D3D12_RANGE written{0, size};
    resource->Unmap(0, &written);
}

void uav_barrier(ID3D12GraphicsCommandList* list, ID3D12Resource* resource)
{
    check(wombatvi_dxr_uav_v1(list, resource), "Record UAV barrier");
}

void prepare_pipeline(Scene& scene, ID3D12Device5* device) {
    const D3D12_ROOT_PARAMETER parameters[] = {
        {D3D12_ROOT_PARAMETER_TYPE_SRV, {.Descriptor = {0, 0}}, D3D12_SHADER_VISIBILITY_ALL},
        {D3D12_ROOT_PARAMETER_TYPE_UAV, {.Descriptor = {0, 0}}, D3D12_SHADER_VISIBILITY_ALL},
    };
    const D3D12_ROOT_SIGNATURE_DESC root_desc{2, parameters, 0, nullptr, D3D12_ROOT_SIGNATURE_FLAG_NONE};
    ComPtr<ID3DBlob> root_blob;
    check(D3D12SerializeRootSignature(&root_desc, D3D_ROOT_SIGNATURE_VERSION_1,
        root_blob.GetAddressOf(), nullptr), "Serialize root signature");
    auto& root = scene.root;
    check(device->CreateRootSignature(0, root_blob->GetBufferPointer(), root_blob->GetBufferSize(),
        IID_PPV_ARGS(root.GetAddressOf())), "Create root signature");

    const D3D12_DXIL_LIBRARY_DESC library{{dxr_scene_dxil, sizeof(dxr_scene_dxil)}, 0, nullptr};
    D3D12_HIT_GROUP_DESC hit{};
    hit.HitGroupExport = L"TriangleHit";
    hit.Type = D3D12_HIT_GROUP_TYPE_TRIANGLES;
    hit.ClosestHitShaderImport = L"ClosestHit";
    const D3D12_RAYTRACING_SHADER_CONFIG shader_config{4, 8};
    const D3D12_RAYTRACING_PIPELINE_CONFIG pipeline_config{1};
    const D3D12_GLOBAL_ROOT_SIGNATURE global_root{root.Get()};
    const D3D12_STATE_SUBOBJECT subobjects[] = {
        {D3D12_STATE_SUBOBJECT_TYPE_DXIL_LIBRARY, &library},
        {D3D12_STATE_SUBOBJECT_TYPE_HIT_GROUP, &hit},
        {D3D12_STATE_SUBOBJECT_TYPE_RAYTRACING_SHADER_CONFIG, &shader_config},
        {D3D12_STATE_SUBOBJECT_TYPE_RAYTRACING_PIPELINE_CONFIG, &pipeline_config},
        {D3D12_STATE_SUBOBJECT_TYPE_GLOBAL_ROOT_SIGNATURE, &global_root},
    };
    const D3D12_STATE_OBJECT_DESC state_desc{D3D12_STATE_OBJECT_TYPE_RAYTRACING_PIPELINE,
        static_cast<UINT>(std::size(subobjects)), subobjects};
    auto& state = scene.state;
    check(device->CreateStateObject(&state_desc, IID_PPV_ARGS(state.GetAddressOf())), "Create ray pipeline");
    ComPtr<ID3D12StateObjectProperties> ids;
    check(state.As(&ids), "Query shader identifiers");

    constexpr UINT table_stride = D3D12_RAYTRACING_SHADER_TABLE_BYTE_ALIGNMENT;
    std::array<std::uint8_t, 3 * table_stride> records{};
    const wchar_t* const exports[] = {L"RayGen", L"Miss", L"TriangleHit"};
    for (UINT i = 0; i < std::size(exports); ++i) {
        const void* id = ids->GetShaderIdentifier(exports[i]);
        if (!id) {
            throw std::runtime_error("Missing ray shader identifier");
        }
        std::memcpy(records.data() + i * table_stride, id, D3D12_SHADER_IDENTIFIER_SIZE_IN_BYTES);
    }
    const auto upload = [&](const void* data, SIZE_T size) {
        auto resource = buffer(device, size, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
        write(resource.Get(), data, size);
        return resource;
    };
    scene.table = upload(records.data(), records.size());
}

} // namespace

extern "C" HRESULT wombatvi_dxr_scene_tier_v1(ID3D12Device* device, UINT* tier) noexcept {
    return wombatvi_dxr_tier_v1(device, tier);
}

extern "C" HRESULT wombatvi_dxr_scene_record_v1(ID3D12Device* base_device,
    ID3D12GraphicsCommandList* base_list, void** out) noexcept
try {
    if (!out) return E_POINTER;
    *out = nullptr;
    if (!base_device || !base_list) return E_POINTER;
    if (base_list->GetType() != D3D12_COMMAND_LIST_TYPE_DIRECT) return E_INVALIDARG;
    ComPtr<IUnknown> device_identity, list_device_identity;
    check(base_device->QueryInterface(IID_PPV_ARGS(device_identity.GetAddressOf())), "Device identity");
    check(base_list->GetDevice(IID_PPV_ARGS(list_device_identity.GetAddressOf())), "List device identity");
    if (device_identity.Get() != list_device_identity.Get()) return E_INVALIDARG;
    UINT tier = 0;
    check(wombatvi_dxr_tier_v1(base_device, &tier), "DXR tier");
    if (tier < D3D12_RAYTRACING_TIER_1_0) return E_NOTIMPL;
    ComPtr<ID3D12Device5> device;
    check(base_device->QueryInterface(IID_PPV_ARGS(device.GetAddressOf())), "Query DXR device");
    ComPtr<ID3D12GraphicsCommandList4> list;
    check(base_list->QueryInterface(IID_PPV_ARGS(list.GetAddressOf())), "Query DXR list");
    auto scene = std::make_unique<Scene>();

    prepare_pipeline(*scene, device.Get());
    const auto& root = scene->root;
    const auto& state = scene->state;
    const auto& table = scene->table;
    constexpr UINT table_stride = D3D12_RAYTRACING_SHADER_TABLE_BYTE_ALIGNMENT;
    const auto upload = [&](const void* data, SIZE_T size) {
        auto resource = buffer(device.Get(), size, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
        write(resource.Get(), data, size);
        return resource;
    };
    const float triangle[] = {-0.5f, -0.5f, 0, 0, 0.5f, 0, 0.5f, -0.5f, 0};
    const auto& vertices = scene->vertices = upload(triangle, sizeof(triangle));
    D3D12_RAYTRACING_GEOMETRY_DESC geometry{};
    geometry.Type = D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES;
    geometry.Flags = D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE;
    geometry.Triangles.VertexFormat = DXGI_FORMAT_R32G32B32_FLOAT;
    geometry.Triangles.VertexCount = 3;
    geometry.Triangles.VertexBuffer = {vertices->GetGPUVirtualAddress(), 3 * sizeof(float)};

    D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC bottom{};
    bottom.Inputs.Type = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL;
    bottom.Inputs.DescsLayout = D3D12_ELEMENTS_LAYOUT_ARRAY;
    bottom.Inputs.NumDescs = 1;
    bottom.Inputs.pGeometryDescs = &geometry;
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO bottom_info{};
    check(wombatvi_dxr_prebuild_v1(device.Get(), &bottom.Inputs, &bottom_info), "BLAS prebuild");

    constexpr auto uav = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
    constexpr auto as_state = D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE;
    const auto& blas = scene->blas = buffer(device.Get(), bottom_info.ResultDataMaxSizeInBytes,
        D3D12_HEAP_TYPE_DEFAULT, as_state, uav);
    static_assert(sizeof(wombatvi_dxr_packed_instance_v1) == sizeof(D3D12_RAYTRACING_INSTANCE_DESC));
    wombatvi_dxr_instance_v1 instance{};
    instance.transform[0] = instance.transform[5] = instance.transform[10] = 1;
    instance.mask = 255;
    instance.blas = blas->GetGPUVirtualAddress();
    wombatvi_dxr_packed_instance_v1 packed{};
    const unsigned pack_mode = wombatvi_dxr_avx2_v1() ? 2u : 0u;
    const auto pack = [&] {
        if (wombatvi_dxr_pack_instances_v1(&packed, &instance, 1, pack_mode) != 0)
            throw std::runtime_error("Pack DXR instance");
        return upload(&packed, sizeof(packed));
    };
    const auto& original_instance = scene->original_instance = pack();
    instance.transform[3] = 2;
    const auto& moved_instance = scene->moved_instance = pack();
    std::printf("RTX.1 instance pack: %s\n", pack_mode ? "amd64" : "scalar");

    D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC top{};
    top.Inputs.Type = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL;
    top.Inputs.Flags = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_ALLOW_UPDATE;
    top.Inputs.DescsLayout = D3D12_ELEMENTS_LAYOUT_ARRAY;
    top.Inputs.NumDescs = 1;
    top.Inputs.InstanceDescs = original_instance->GetGPUVirtualAddress();
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO top_info{};
    check(wombatvi_dxr_prebuild_v1(device.Get(), &top.Inputs, &top_info), "TLAS prebuild");
    const auto& tlas = scene->tlas = buffer(device.Get(), top_info.ResultDataMaxSizeInBytes,
        D3D12_HEAP_TYPE_DEFAULT, as_state, uav);
    const auto& scratch = scene->scratch = buffer(device.Get(), std::max({bottom_info.ScratchDataSizeInBytes,
        top_info.ScratchDataSizeInBytes, top_info.UpdateScratchDataSizeInBytes}),
        D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, uav);
    scene->sizes.blas_bytes = bottom_info.ResultDataMaxSizeInBytes;
    scene->sizes.tlas_bytes = top_info.ResultDataMaxSizeInBytes;
    scene->sizes.scratch_bytes = scratch->GetDesc().Width;
    scene->sizes.update_scratch_bytes = top_info.UpdateScratchDataSizeInBytes;
    auto too_large = bottom_info;
    too_large.ResultDataMaxSizeInBytes = blas->GetDesc().Width + 1;
    if (wombatvi_dxr_build_v1(list.Get(), &bottom.Inputs, &too_large, blas.Get(), scratch.Get(), nullptr) != E_INVALIDARG
        || wombatvi_dxr_build_v1(list.Get(), &bottom.Inputs, &bottom_info, blas.Get(), blas.Get(), nullptr) != E_INVALIDARG
        || wombatvi_dxr_build_v1(nullptr, &bottom.Inputs, &bottom_info, blas.Get(), scratch.Get(), nullptr) != E_POINTER)
        throw std::runtime_error("DXR backend invalid argument validation");

    constexpr UINT result_bytes = 2 * sizeof(std::uint32_t);
    const auto& result = scene->result = buffer(device.Get(), 2 * result_bytes, D3D12_HEAP_TYPE_DEFAULT,
        D3D12_RESOURCE_STATE_UNORDERED_ACCESS, uav);
    const auto& readback = scene->readback = buffer(device.Get(), sizeof(Readback), D3D12_HEAP_TYPE_READBACK,
        D3D12_RESOURCE_STATE_COPY_DEST);
    auto& timestamps = scene->timestamps;
    const D3D12_QUERY_HEAP_DESC query_desc{D3D12_QUERY_HEAP_TYPE_TIMESTAMP, 4, 0};
    check(device->CreateQueryHeap(&query_desc, IID_PPV_ARGS(timestamps.GetAddressOf())), "Create timestamp heap");
    const auto stamp = [&](UINT index) {
        list->EndQuery(timestamps.Get(), D3D12_QUERY_TYPE_TIMESTAMP, index);
    };
    stamp(0);
    check(wombatvi_dxr_build_v1(list.Get(), &bottom.Inputs, &bottom_info,
        blas.Get(), scratch.Get(), nullptr), "Record BLAS");
    uav_barrier(list.Get(), nullptr); // BLAS visibility and shared scratch reuse.
    check(wombatvi_dxr_build_v1(list.Get(), &top.Inputs, &top_info,
        tlas.Get(), scratch.Get(), nullptr), "Record TLAS");
    uav_barrier(list.Get(), nullptr);
    stamp(1);

    list->SetComputeRootSignature(root.Get());
    list->SetPipelineState1(state.Get());
    list->SetComputeRootShaderResourceView(0, tlas->GetGPUVirtualAddress());
    const auto table_address = table->GetGPUVirtualAddress();
    D3D12_DISPATCH_RAYS_DESC dispatch{};
    dispatch.RayGenerationShaderRecord = {table_address, table_stride};
    dispatch.MissShaderTable = {table_address + table_stride, table_stride, table_stride};
    dispatch.HitGroupTable = {table_address + 2 * table_stride, table_stride, table_stride};
    dispatch.Width = 2;
    dispatch.Height = dispatch.Depth = 1;
    list->SetComputeRootUnorderedAccessView(1, result->GetGPUVirtualAddress());
    list->DispatchRays(&dispatch);
    uav_barrier(list.Get(), nullptr); // First traversal completes before in-place update.
    stamp(2);

    top.Inputs.Flags |= D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PERFORM_UPDATE;
    top.Inputs.InstanceDescs = moved_instance->GetGPUVirtualAddress();
    if (wombatvi_dxr_build_v1(list.Get(), &top.Inputs, &top_info,
        tlas.Get(), scratch.Get(), nullptr) != E_INVALIDARG)
        throw std::runtime_error("DXR update accepted without source");
    check(wombatvi_dxr_build_v1(list.Get(), &top.Inputs, &top_info,
        tlas.Get(), scratch.Get(), tlas.Get()), "Record TLAS update");
    uav_barrier(list.Get(), tlas.Get());
    list->SetComputeRootUnorderedAccessView(1, result->GetGPUVirtualAddress() + result_bytes);
    list->DispatchRays(&dispatch);
    stamp(3);

    D3D12_RESOURCE_BARRIER copy{};
    copy.Type = D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;
    copy.Transition = {result.Get(), D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
        D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE};
    list->ResourceBarrier(1, &copy);
    list->CopyBufferRegion(readback.Get(), 0, result.Get(), 0, 2 * result_bytes);
    list->ResolveQueryData(timestamps.Get(), D3D12_QUERY_TYPE_TIMESTAMP, 0, 4,
        readback.Get(), offsetof(Readback, ticks));
    *out = scene.release();
    return S_OK;
} catch (const Failure& error) {
    return error.hr;
} catch (const std::bad_alloc&) {
    return E_OUTOFMEMORY;
} catch (const std::exception& error) {
    std::fprintf(stderr, "DXR scene: %s\n", error.what());
    return E_FAIL;
} catch (...) {
    return E_FAIL;
}

extern "C" HRESULT wombatvi_dxr_scene_readback_v1(void* handle,
    wombatvi_dxr_scene_result_v1* out) noexcept {
    if (!out) return E_POINTER;
    *out = {};
    if (!handle) return E_POINTER;
    auto& scene = *static_cast<Scene*>(handle);
    void* mapped = nullptr;
    const D3D12_RANGE read_range{0, sizeof(Readback)};
    const HRESULT hr = scene.readback->Map(0, &read_range, &mapped);
    if (FAILED(hr)) return hr;
    Readback values{};
    std::memcpy(&values, mapped, sizeof(values));
    const D3D12_RANGE no_writes{};
    scene.readback->Unmap(0, &no_writes);
    *out = scene.sizes;
    std::copy_n(values.hits, 4, out->hits);
    std::copy_n(values.ticks, 4, out->ticks);
    if (values.hits[0] != 1 || values.hits[1] != 2
        || values.hits[2] != 2 || values.hits[3] != 1
        || !std::is_sorted(std::begin(values.ticks), std::end(values.ticks))
        || values.ticks[0] == values.ticks[3]) return E_FAIL;
    return S_OK;
}

extern "C" void wombatvi_dxr_scene_destroy_v1(void* handle) noexcept {
    delete static_cast<Scene*>(handle);
}

namespace {
using wombatvi::dxr::Action;
struct CacheReadback { std::uint32_t hits[2]; UINT64 ticks[3]; };
static_assert(sizeof(CacheReadback)==32);
struct Cache {
    Scene scene;
    ComPtr<ID3D12Device5> device;
    ComPtr<ID3D12Fence> fence;
    ComPtr<ID3D12Resource> indices;
    wombatvi::dxr::Snapshot snapshot;
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO bottom{}, top{};
    wombatvi_dxr_cache_result_v1 metadata{};
    wombatvi_dxr_cache_stats_v1 stats{};
    UINT64 target=0;
    bool pending=false, poisoned=false;
};
// Query the adapter that owns this renderer device, not the default adapter.
void sample_budget(Cache& c) {
    if (c.device->GetNodeCount()!=1) throw Failure{E_NOTIMPL};
    ComPtr<IDXGIFactory4> factory;
    check(CreateDXGIFactory1(IID_PPV_ARGS(factory.GetAddressOf())),"DXR budget factory");
    ComPtr<IDXGIAdapter3> adapter;
    check(factory->EnumAdapterByLuid(c.device->GetAdapterLuid(),IID_PPV_ARGS(adapter.GetAddressOf())),"DXR budget adapter");
    DXGI_QUERY_VIDEO_MEMORY_INFO info{};
    check(adapter->QueryVideoMemoryInfo(0,DXGI_MEMORY_SEGMENT_GROUP_LOCAL,&info),"DXR local budget");
    c.stats.local_budget=info.Budget; c.stats.local_usage=info.CurrentUsage;
}
UINT64 allocation_estimate(ID3D12Device* device, UINT64 bytes) {
    const D3D12_RESOURCE_DESC desc{D3D12_RESOURCE_DIMENSION_BUFFER,0,bytes,1,1,1,
        DXGI_FORMAT_UNKNOWN,{1,0},D3D12_TEXTURE_LAYOUT_ROW_MAJOR,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS};
    const auto info=device->GetResourceAllocationInfo(0,1,&desc);
    if (!info.SizeInBytes || info.SizeInBytes==UINT64_MAX || info.SizeInBytes<bytes) throw Failure{E_INVALIDARG};
    return info.SizeInBytes;
}
bool same_device(ID3D12Device* device, ID3D12DeviceChild* child) {
    ComPtr<IUnknown> a,b;
    check(device->QueryInterface(IID_PPV_ARGS(a.GetAddressOf())), "Cache device identity");
    check(child->GetDevice(IID_PPV_ARGS(b.GetAddressOf())), "Cache child device identity");
    return a.Get()==b.Get();
}
}
extern "C" HRESULT wombatvi_dxr_cache_create_v1(ID3D12Device* device, ID3D12Fence* fence, void** out) noexcept
try {
    if (!out) return E_POINTER;
    *out=nullptr;
    if (!device || !fence) return E_POINTER;
    if (!same_device(device,fence)) return E_INVALIDARG;
    UINT tier=0;
    check(wombatvi_dxr_tier_v1(device,&tier),"Cache DXR tier");
    if (tier<D3D12_RAYTRACING_TIER_1_0) return E_NOTIMPL;
    auto c=std::make_unique<Cache>();
    check(device->QueryInterface(IID_PPV_ARGS(c->device.GetAddressOf())),"Cache DXR device");
    c->fence=fence;
    c->stats.cap=64ull*1024*1024;
    c->stats.reserve=256ull*1024*1024;
    prepare_pipeline(c->scene,c->device.Get());
    *out=c.release();
    return S_OK;
} catch (const Failure& e) { return e.hr; }
  catch (const std::bad_alloc&) { return E_OUTOFMEMORY; }
  catch (...) { return E_FAIL; }

extern "C" HRESULT wombatvi_dxr_cache_record_v1(void* handle, ID3D12GraphicsCommandList* base,
    UINT64 target, const wombatvi_dxr_mesh_v1* mesh) noexcept {
    if (!handle || !base || !mesh) return E_POINTER;
    auto& c=*static_cast<Cache*>(handle);
    try {
        if (c.poisoned || c.pending) return E_UNEXPECTED;
        const UINT64 completed=c.fence->GetCompletedValue();
        if (completed==UINT64_MAX || target==UINT64_MAX || target<=completed || target<=c.target
            || base->GetType()!=D3D12_COMMAND_LIST_TYPE_DIRECT || !same_device(c.device.Get(),base)) return E_INVALIDARG;
        wombatvi::dxr::Snapshot next;
        wombatvi::dxr::Plan p{};
        if (!wombatvi::dxr::capture(*mesh,next) || !wombatvi::dxr::plan(c.snapshot,next,p)) return E_INVALIDARG;
        ComPtr<ID3D12GraphicsCommandList4> list;
        check(base->QueryInterface(IID_PPV_ARGS(list.GetAddressOf())),"Cache DXR list");
        auto& s=c.scene;
        auto* d=c.device.Get();
        const bool first=!c.snapshot.identity;
        // After this point a failed recording poisons the session; never submit it.
        c.poisoned=true;
        const auto upload=[&](UINT64 n) { return buffer(d,n,D3D12_HEAP_TYPE_UPLOAD,D3D12_RESOURCE_STATE_GENERIC_READ); };
        constexpr auto uav=D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        constexpr auto as_state=D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE;
        constexpr auto allow=D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_ALLOW_UPDATE;
        constexpr auto perform=D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PERFORM_UPDATE;
        if (first) {
            s.vertices=upload(next.xyz.size()*sizeof(float));
            c.indices=upload(next.indices.size()*sizeof(std::uint32_t));
            s.original_instance=upload(sizeof(wombatvi_dxr_packed_instance_v1));
        }
        D3D12_RAYTRACING_GEOMETRY_DESC geom{};
        geom.Type=D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES;
        geom.Flags=D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE;
        geom.Triangles.VertexFormat=DXGI_FORMAT_R32G32B32_FLOAT;
        geom.Triangles.VertexCount=mesh->vertices;
        geom.Triangles.VertexBuffer={s.vertices->GetGPUVirtualAddress(),3*sizeof(float)};
        geom.Triangles.IndexFormat=DXGI_FORMAT_R32_UINT;
        geom.Triangles.IndexCount=mesh->index_count;
        geom.Triangles.IndexBuffer=c.indices->GetGPUVirtualAddress();
        D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS b{},t{};
        b.Type=D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL;
        b.Flags=allow; b.DescsLayout=D3D12_ELEMENTS_LAYOUT_ARRAY; b.NumDescs=1; b.pGeometryDescs=&geom;
        t.Type=D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL;
        t.Flags=allow; t.DescsLayout=D3D12_ELEMENTS_LAYOUT_ARRAY; t.NumDescs=1;
        t.InstanceDescs=s.original_instance->GetGPUVirtualAddress();
        if (first) {
            check(wombatvi_dxr_prebuild_v1(d,&b,&c.bottom),"Cache BLAS prebuild");
            check(wombatvi_dxr_prebuild_v1(d,&t,&c.top),"Cache TLAS prebuild");
            if (!c.bottom.UpdateScratchDataSizeInBytes || !c.top.UpdateScratchDataSizeInBytes) throw Failure{E_NOTIMPL};
            wombatvi::dxr::ScratchPlan scratch{};
            if (!wombatvi::dxr::scratch_plan(c.bottom.ScratchDataSizeInBytes,c.bottom.UpdateScratchDataSizeInBytes,
                c.top.ScratchDataSizeInBytes,c.top.UpdateScratchDataSizeInBytes,scratch)) throw Failure{E_INVALIDARG};
            std::uint64_t needed=0;
            if (!wombatvi::dxr::allocation_total(allocation_estimate(d,c.bottom.ResultDataMaxSizeInBytes),
                allocation_estimate(d,c.top.ResultDataMaxSizeInBytes),allocation_estimate(d,scratch.shared),needed)) throw Failure{E_INVALIDARG};
            c.stats.requested=needed;
            sample_budget(c);
            if (!wombatvi::dxr::admit(needed,c.stats.cap,c.stats.local_budget,c.stats.local_usage,c.stats.reserve)) {
                // No AS allocations or commands recorded. Release provisional uploads;
                // allow caller to retry with a different cap or after pressure subsides.
                s.vertices.Reset(); c.indices.Reset(); s.original_instance.Reset();
                ++c.stats.rejects; c.poisoned=false; return E_OUTOFMEMORY;
            }
            s.blas=buffer(d,c.bottom.ResultDataMaxSizeInBytes,D3D12_HEAP_TYPE_DEFAULT,as_state,uav);
            s.tlas=buffer(d,c.top.ResultDataMaxSizeInBytes,D3D12_HEAP_TYPE_DEFAULT,as_state,uav);
            s.scratch=buffer(d,scratch.shared,D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_STATE_UNORDERED_ACCESS,uav);
            c.stats.allocated_estimate=needed;
            c.stats.scratch_address=s.scratch->GetGPUVirtualAddress();
            c.stats.scratch_logical=scratch.shared;
            c.stats.scratch_separate_logical=scratch.separate;
            ++c.stats.admissions;
            s.result=buffer(d,8,D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_STATE_UNORDERED_ACCESS,uav);
            s.readback=buffer(d,sizeof(CacheReadback),D3D12_HEAP_TYPE_READBACK,D3D12_RESOURCE_STATE_COPY_DEST);
            const D3D12_QUERY_HEAP_DESC q{D3D12_QUERY_HEAP_TYPE_TIMESTAMP,3,0};
            check(d->CreateQueryHeap(&q,IID_PPV_ARGS(s.timestamps.GetAddressOf())),"Cache timestamps");
        }
        if (p.blas!=Action::reuse) {
            write(s.vertices.Get(),next.xyz.data(),next.xyz.size()*sizeof(float));
            if (p.blas==Action::build) write(c.indices.Get(),next.indices.data(),next.indices.size()*sizeof(std::uint32_t));
        }
        if (p.tlas!=Action::reuse) {
            wombatvi_dxr_instance_v1 instance{};
            std::memcpy(instance.transform,next.transform,sizeof(instance.transform));
            instance.mask=255; instance.blas=s.blas->GetGPUVirtualAddress();
            wombatvi_dxr_packed_instance_v1 packed{};
            if (wombatvi_dxr_pack_instances_v1(&packed,&instance,1,0)!=0) throw Failure{E_INVALIDARG};
            write(s.original_instance.Get(),&packed,sizeof(packed));
        }
        if (!first && (p.blas!=Action::reuse || p.tlas!=Action::reuse)) uav_barrier(list.Get(),nullptr);
        list->EndQuery(s.timestamps.Get(),D3D12_QUERY_TYPE_TIMESTAMP,0);
        auto build=[&](Action a, D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS& in,
            const D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO& info, ID3D12Resource* dest) {
            if (a==Action::reuse) return;
            if (a==Action::update) in.Flags|=perform;
            check(wombatvi_dxr_build_v1(list.Get(),&in,&info,dest,s.scratch.Get(),a==Action::update?dest:nullptr),"Cache build/refit");
            uav_barrier(list.Get(),nullptr);
        };
        build(p.blas,b,c.bottom,s.blas.Get()); build(p.tlas,t,c.top,s.tlas.Get());
        list->EndQuery(s.timestamps.Get(),D3D12_QUERY_TYPE_TIMESTAMP,1);
        list->SetComputeRootSignature(s.root.Get()); list->SetPipelineState1(s.state.Get());
        list->SetComputeRootShaderResourceView(0,s.tlas->GetGPUVirtualAddress());
        list->SetComputeRootUnorderedAccessView(1,s.result->GetGPUVirtualAddress());
        constexpr UINT stride=D3D12_RAYTRACING_SHADER_TABLE_BYTE_ALIGNMENT;
        const auto addr=s.table->GetGPUVirtualAddress();
        D3D12_DISPATCH_RAYS_DESC rays{};
        rays.RayGenerationShaderRecord={addr,stride}; rays.MissShaderTable={addr+stride,stride,stride};
        rays.HitGroupTable={addr+2*stride,stride,stride}; rays.Width=2; rays.Height=rays.Depth=1;
        list->DispatchRays(&rays);
        list->EndQuery(s.timestamps.Get(),D3D12_QUERY_TYPE_TIMESTAMP,2);
        D3D12_RESOURCE_BARRIER copy{}; copy.Type=D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;
        copy.Transition={s.result.Get(),D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,D3D12_RESOURCE_STATE_UNORDERED_ACCESS,D3D12_RESOURCE_STATE_COPY_SOURCE};
        list->ResourceBarrier(1,&copy); list->CopyBufferRegion(s.readback.Get(),0,s.result.Get(),0,8);
        std::swap(copy.Transition.StateBefore,copy.Transition.StateAfter); list->ResourceBarrier(1,&copy);
        list->ResolveQueryData(s.timestamps.Get(),D3D12_QUERY_TYPE_TIMESTAMP,0,3,s.readback.Get(),offsetof(CacheReadback,ticks));
        c.metadata={}; c.metadata.blas_action=static_cast<std::uint32_t>(p.blas); c.metadata.tlas_action=static_cast<std::uint32_t>(p.tlas);
        c.metadata.blas_address=s.blas->GetGPUVirtualAddress(); c.metadata.tlas_address=s.tlas->GetGPUVirtualAddress();
        c.metadata.logical_bytes=s.blas->GetDesc().Width+s.tlas->GetDesc().Width+s.scratch->GetDesc().Width;
        // Counts represent successfully recorded operations, not completed work.
        if (p.blas==Action::build) ++c.stats.blas_builds;
        else if (p.blas==Action::update) ++c.stats.blas_updates;
        else ++c.stats.blas_reuses;
        if (p.tlas==Action::build) ++c.stats.tlas_builds;
        else if (p.tlas==Action::update) ++c.stats.tlas_updates;
        else ++c.stats.tlas_reuses;
        c.snapshot=std::move(next); c.target=target; c.pending=true; c.poisoned=false;
        return S_OK;
    } catch (const Failure& e) { return e.hr; }
      catch (const std::bad_alloc&) { return E_OUTOFMEMORY; }
      catch (...) { return E_FAIL; }
}
extern "C" HRESULT wombatvi_dxr_cache_read_v1(void* handle, wombatvi_dxr_cache_result_v1* out) noexcept {
    if (!out) return E_POINTER;
    *out={}; if (!handle) return E_POINTER;
    auto& c=*static_cast<Cache*>(handle);
    if (!c.pending || c.poisoned) return E_UNEXPECTED;
    const auto completed=c.fence->GetCompletedValue();
    if (completed==UINT64_MAX || FAILED(c.device->GetDeviceRemovedReason())) return E_FAIL;
    if (completed<c.target) return E_PENDING;
    void* mapped=nullptr; const D3D12_RANGE range{0,sizeof(CacheReadback)};
    const auto hr=c.scene.readback->Map(0,&range,&mapped); if (FAILED(hr)) return hr;
    CacheReadback r{}; std::memcpy(&r,mapped,sizeof(r));
    const D3D12_RANGE none{}; c.scene.readback->Unmap(0,&none);
    *out=c.metadata; std::copy_n(r.hits,2,out->hits); std::copy_n(r.ticks,3,out->ticks);
    c.pending=false;
    if (!std::is_sorted(std::begin(r.ticks),std::end(r.ticks)) || r.ticks[2]==r.ticks[0]) { c.poisoned=true; return E_FAIL; }
    return S_OK;
}
extern "C" void wombatvi_dxr_cache_destroy_v1(void* handle) noexcept { delete static_cast<Cache*>(handle); }

extern "C" HRESULT wombatvi_dxr_cache_set_budget_v1(void* handle, UINT64 cap, UINT64 reserve) noexcept {
    if (!handle) return E_POINTER;
    auto& c=*static_cast<Cache*>(handle);
    if (c.pending || c.poisoned || c.snapshot.identity) return E_UNEXPECTED;
    c.stats.cap=cap; c.stats.reserve=reserve; return S_OK;
}
extern "C" HRESULT wombatvi_dxr_cache_get_stats_v1(void* handle, wombatvi_dxr_cache_stats_v1* out) noexcept {
    if (!out) return E_POINTER;
    *out={}; if (!handle) return E_POINTER;
    *out=static_cast<Cache*>(handle)->stats; return S_OK;
}
