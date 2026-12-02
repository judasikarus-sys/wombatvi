// SPDX-License-Identifier: GPL-3.0-or-later
#include <d3d12.h>
#include <wrl/client.h>

#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <stdexcept>

#include "dxr_scene_dxil.h"

using Microsoft::WRL::ComPtr;

namespace {

void check(HRESULT hr, const char* operation)
{
    if (FAILED(hr)) {
        std::fprintf(stderr, "%s failed (0x%08lx).\n", operation,
                     static_cast<unsigned long>(hr));
        throw std::runtime_error(operation);
    }
}

ComPtr<ID3D12Resource> buffer(ID3D12Device* device, UINT64 bytes,
    D3D12_HEAP_TYPE heap, D3D12_RESOURCE_STATES state,
    D3D12_RESOURCE_FLAGS flags = D3D12_RESOURCE_FLAG_NONE)
{
    const D3D12_HEAP_PROPERTIES properties{heap, D3D12_CPU_PAGE_PROPERTY_UNKNOWN,
        D3D12_MEMORY_POOL_UNKNOWN, 1, 1};
    const D3D12_RESOURCE_DESC desc{D3D12_RESOURCE_DIMENSION_BUFFER, 0, bytes,
        1, 1, 1, DXGI_FORMAT_UNKNOWN, {1, 0}, D3D12_TEXTURE_LAYOUT_ROW_MAJOR, flags};
    ComPtr<ID3D12Resource> resource;
    check(device->CreateCommittedResource(&properties, D3D12_HEAP_FLAG_NONE,
        &desc, state, nullptr, IID_PPV_ARGS(resource.GetAddressOf())), "Create buffer");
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
    D3D12_RESOURCE_BARRIER barrier{};
    barrier.Type = D3D12_RESOURCE_BARRIER_TYPE_UAV;
    barrier.UAV.pResource = resource;
    list->ResourceBarrier(1, &barrier);
}

} // namespace

bool validate_dxr_scene(ID3D12Device* base_device)
try {
    ComPtr<ID3D12Device5> device;
    check(base_device->QueryInterface(IID_PPV_ARGS(device.GetAddressOf())), "Query DXR device");

    ComPtr<ID3D12CommandQueue> queue;
    ComPtr<ID3D12CommandAllocator> allocator;
    ComPtr<ID3D12GraphicsCommandList4> list;
    ComPtr<ID3D12Fence> fence;
    const D3D12_COMMAND_QUEUE_DESC queue_desc{};
    check(device->CreateCommandQueue(&queue_desc, IID_PPV_ARGS(queue.GetAddressOf())), "Create queue");
    check(device->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT,
        IID_PPV_ARGS(allocator.GetAddressOf())), "Create allocator");
    check(device->CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, allocator.Get(),
        nullptr, IID_PPV_ARGS(list.GetAddressOf())), "Create DXR command list");
    check(device->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(fence.GetAddressOf())), "Create fence");

    const D3D12_ROOT_PARAMETER parameters[] = {
        {D3D12_ROOT_PARAMETER_TYPE_SRV, {.Descriptor = {0, 0}}, D3D12_SHADER_VISIBILITY_ALL},
        {D3D12_ROOT_PARAMETER_TYPE_UAV, {.Descriptor = {0, 0}}, D3D12_SHADER_VISIBILITY_ALL},
    };
    const D3D12_ROOT_SIGNATURE_DESC root_desc{2, parameters, 0, nullptr, D3D12_ROOT_SIGNATURE_FLAG_NONE};
    ComPtr<ID3DBlob> root_blob;
    check(D3D12SerializeRootSignature(&root_desc, D3D_ROOT_SIGNATURE_VERSION_1,
        root_blob.GetAddressOf(), nullptr), "Serialize root signature");
    ComPtr<ID3D12RootSignature> root;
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
    ComPtr<ID3D12StateObject> state;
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
        auto resource = buffer(device.Get(), size, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
        write(resource.Get(), data, size);
        return resource;
    };
    const auto table = upload(records.data(), records.size());
    const float triangle[] = {-0.5f, -0.5f, 0, 0, 0.5f, 0, 0.5f, -0.5f, 0};
    const auto vertices = upload(triangle, sizeof(triangle));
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
    device->GetRaytracingAccelerationStructurePrebuildInfo(&bottom.Inputs, &bottom_info);

    constexpr auto uav = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
    constexpr auto as_state = D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE;
    const auto blas = buffer(device.Get(), bottom_info.ResultDataMaxSizeInBytes,
        D3D12_HEAP_TYPE_DEFAULT, as_state, uav);
    D3D12_RAYTRACING_INSTANCE_DESC instance{};
    instance.Transform[0][0] = instance.Transform[1][1] = instance.Transform[2][2] = 1;
    instance.InstanceMask = 255;
    instance.AccelerationStructure = blas->GetGPUVirtualAddress();
    const auto original_instance = upload(&instance, sizeof(instance));
    instance.Transform[0][3] = 2;
    const auto moved_instance = upload(&instance, sizeof(instance));

    D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC top{};
    top.Inputs.Type = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL;
    top.Inputs.Flags = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_ALLOW_UPDATE;
    top.Inputs.DescsLayout = D3D12_ELEMENTS_LAYOUT_ARRAY;
    top.Inputs.NumDescs = 1;
    top.Inputs.InstanceDescs = original_instance->GetGPUVirtualAddress();
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO top_info{};
    device->GetRaytracingAccelerationStructurePrebuildInfo(&top.Inputs, &top_info);
    const auto tlas = buffer(device.Get(), top_info.ResultDataMaxSizeInBytes,
        D3D12_HEAP_TYPE_DEFAULT, as_state, uav);
    const auto scratch = buffer(device.Get(), std::max({bottom_info.ScratchDataSizeInBytes,
        top_info.ScratchDataSizeInBytes, top_info.UpdateScratchDataSizeInBytes}),
        D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, uav);
    bottom.DestAccelerationStructureData = blas->GetGPUVirtualAddress();
    top.DestAccelerationStructureData = tlas->GetGPUVirtualAddress();
    bottom.ScratchAccelerationStructureData = top.ScratchAccelerationStructureData = scratch->GetGPUVirtualAddress();

    constexpr UINT result_bytes = 2 * sizeof(std::uint32_t);
    const auto result = buffer(device.Get(), 2 * result_bytes, D3D12_HEAP_TYPE_DEFAULT,
        D3D12_RESOURCE_STATE_UNORDERED_ACCESS, uav);
    struct Readback {
        std::uint32_t hits[4];
        UINT64 ticks[4];
    };
    const auto readback = buffer(device.Get(), sizeof(Readback), D3D12_HEAP_TYPE_READBACK,
        D3D12_RESOURCE_STATE_COPY_DEST);
    ComPtr<ID3D12QueryHeap> timestamps;
    const D3D12_QUERY_HEAP_DESC query_desc{D3D12_QUERY_HEAP_TYPE_TIMESTAMP, 4, 0};
    check(device->CreateQueryHeap(&query_desc, IID_PPV_ARGS(timestamps.GetAddressOf())), "Create timestamp heap");
    UINT64 frequency = 0;
    check(queue->GetTimestampFrequency(&frequency), "Get timestamp frequency");
    const auto stamp = [&](UINT index) {
        list->EndQuery(timestamps.Get(), D3D12_QUERY_TYPE_TIMESTAMP, index);
    };
    stamp(0);
    list->BuildRaytracingAccelerationStructure(&bottom, 0, nullptr);
    uav_barrier(list.Get(), nullptr); // BLAS visibility and shared scratch reuse.
    list->BuildRaytracingAccelerationStructure(&top, 0, nullptr);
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
    uav_barrier(list.Get(), tlas.Get());
    stamp(2);

    top.Inputs.Flags |= D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PERFORM_UPDATE;
    top.Inputs.InstanceDescs = moved_instance->GetGPUVirtualAddress();
    top.SourceAccelerationStructureData = tlas->GetGPUVirtualAddress();
    list->BuildRaytracingAccelerationStructure(&top, 0, nullptr);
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
    check(list->Close(), "Close scene command list");

    HANDLE completion = CreateEventW(nullptr, FALSE, FALSE, nullptr);
    if (!completion) {
        throw std::runtime_error("Create fence completion event");
    }
    ID3D12CommandList* commands[] = {list.Get()};
    queue->ExecuteCommandLists(1, commands);
    if (FAILED(queue->Signal(fence.Get(), 1))
        || FAILED(fence->SetEventOnCompletion(1, completion))
        || WaitForSingleObject(completion, 30000) != WAIT_OBJECT_0) {
        std::fputs("DXR fence did not complete.\n", stderr);
        std::_Exit(EXIT_FAILURE);
    }
    CloseHandle(completion);
    if (fence->GetCompletedValue() != 1) {
        throw std::runtime_error("DXR device removed during scene");
    }

    void* mapped = nullptr;
    const D3D12_RANGE read_range{0, sizeof(Readback)};
    check(readback->Map(0, &read_range, &mapped), "Map scene readback");
    Readback values{};
    std::memcpy(&values, mapped, sizeof(values));
    const D3D12_RANGE no_writes{};
    readback->Unmap(0, &no_writes);
    if (values.hits[0] != 1 || values.hits[1] != 2
        || values.hits[2] != 2 || values.hits[3] != 1
        || !frequency || !std::is_sorted(std::begin(values.ticks), std::end(values.ticks))) {
        throw std::runtime_error("Unexpected ray results or timestamps");
    }
    const double us_per_tick = 1e6 / static_cast<double>(frequency);
    std::printf("DXR readback hit/miss, then miss/hit. GPU us: build %.3f, trace %.3f, update and trace %.3f.\n",
        (values.ticks[1] - values.ticks[0]) * us_per_tick,
        (values.ticks[2] - values.ticks[1]) * us_per_tick,
        (values.ticks[3] - values.ticks[2]) * us_per_tick);
    return true;
} catch (const std::exception& error) {
    std::fprintf(stderr, "DXR scene: %s\n", error.what());
    return false;
}
