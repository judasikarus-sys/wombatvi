// SPDX-License-Identifier: AGPL-3.0-or-later
#include "dxr_backend.h"

namespace {
constexpr UINT64 alignment = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BYTE_ALIGNMENT;
bool aligned(UINT64 a, UINT64 n) noexcept { return a && a % n == 0; }
bool valid_inputs(const D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS& in) noexcept {
    if (!in.NumDescs || in.DescsLayout != D3D12_ELEMENTS_LAYOUT_ARRAY) return false;
    if (in.Type == D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL)
        return in.pGeometryDescs != nullptr;
    if (in.Type == D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL)
        return aligned(in.InstanceDescs, D3D12_RAYTRACING_INSTANCE_DESCS_BYTE_ALIGNMENT);
    return false;
}
bool valid_buffer(ID3D12Resource* r, UINT64 bytes) noexcept {
    if (!r || !bytes) return false;
    const auto d = r->GetDesc();
    return d.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER && d.Width >= bytes
        && (d.Flags & D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS)
        && aligned(r->GetGPUVirtualAddress(), alignment);
}
// Avoid overflow in range-end arithmetic. Caller also excludes placed-resource aliasing.
bool overlap(ID3D12Resource* a, ID3D12Resource* b) noexcept {
    const auto x = a->GetGPUVirtualAddress(), y = b->GetGPUVirtualAddress();
    return x <= y ? y - x < a->GetDesc().Width : x - y < b->GetDesc().Width;
}
}
extern "C" HRESULT wombatvi_dxr_tier_v1(ID3D12Device* device, UINT* tier) noexcept {
    if (!tier) return E_POINTER;
    *tier = 0;
    if (!device) return E_POINTER;
    D3D12_FEATURE_DATA_D3D12_OPTIONS5 options{};
    const HRESULT hr = device->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS5,
        &options, sizeof(options));
    if (FAILED(hr)) return hr;
    *tier = static_cast<UINT>(options.RaytracingTier);
    return S_OK;
}
extern "C" HRESULT wombatvi_dxr_buffer_v1(ID3D12Device* device, UINT64 bytes,
    D3D12_HEAP_TYPE heap, D3D12_RESOURCE_STATES state, D3D12_RESOURCE_FLAGS flags,
    ID3D12Resource** out) noexcept {
    if (!out) return E_POINTER;
    *out = nullptr;
    if (!device) return E_POINTER;
    if (!bytes) return E_INVALIDARG;
    const D3D12_HEAP_PROPERTIES properties{heap, D3D12_CPU_PAGE_PROPERTY_UNKNOWN,
        D3D12_MEMORY_POOL_UNKNOWN, 1, 1};
    const D3D12_RESOURCE_DESC desc{D3D12_RESOURCE_DIMENSION_BUFFER, 0, bytes,
        1, 1, 1, DXGI_FORMAT_UNKNOWN, {1, 0}, D3D12_TEXTURE_LAYOUT_ROW_MAJOR, flags};
    return device->CreateCommittedResource(&properties, D3D12_HEAP_FLAG_NONE,
        &desc, state, nullptr, IID_PPV_ARGS(out));
}
extern "C" HRESULT wombatvi_dxr_prebuild_v1(ID3D12Device5* device,
    const D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS* in,
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO* out) noexcept {
    if (!out) return E_POINTER;
    *out = {};
    if (!device || !in) return E_POINTER;
    if (!valid_inputs(*in) || (in->Flags & D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PERFORM_UPDATE))
        return E_INVALIDARG;
    device->GetRaytracingAccelerationStructurePrebuildInfo(in, out);
    if (!out->ResultDataMaxSizeInBytes || !out->ScratchDataSizeInBytes) return E_INVALIDARG;
    return S_OK;
}
extern "C" HRESULT wombatvi_dxr_build_v1(ID3D12GraphicsCommandList4* list,
    const D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS* in,
    const D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO* info,
    ID3D12Resource* dest, ID3D12Resource* scratch, ID3D12Resource* source) noexcept {
    if (!list || !in || !info || !dest || !scratch) return E_POINTER;
    if (!valid_inputs(*in)) return E_INVALIDARG;
    const auto type = list->GetType();
    if (type != D3D12_COMMAND_LIST_TYPE_DIRECT && type != D3D12_COMMAND_LIST_TYPE_COMPUTE)
        return E_INVALIDARG;
    const bool update = (in->Flags & D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PERFORM_UPDATE) != 0;
    if (update != (source != nullptr)) return E_INVALIDARG;
    if (update && !(in->Flags & D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_ALLOW_UPDATE))
        return E_INVALIDARG;
    const auto needed = update ? info->UpdateScratchDataSizeInBytes : info->ScratchDataSizeInBytes;
    if (!valid_buffer(dest, info->ResultDataMaxSizeInBytes) || !valid_buffer(scratch, needed)
        || overlap(dest, scratch)) return E_INVALIDARG;
    if (source && (!valid_buffer(source, info->ResultDataMaxSizeInBytes) || overlap(source, scratch)
        || (source != dest && overlap(source, dest)))) return E_INVALIDARG;
    D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC build{};
    build.Inputs = *in;
    build.DestAccelerationStructureData = dest->GetGPUVirtualAddress();
    build.ScratchAccelerationStructureData = scratch->GetGPUVirtualAddress();
    if (source) build.SourceAccelerationStructureData = source->GetGPUVirtualAddress();
    list->BuildRaytracingAccelerationStructure(&build, 0, nullptr);
    return S_OK;
}
extern "C" HRESULT wombatvi_dxr_uav_v1(ID3D12GraphicsCommandList* list, ID3D12Resource* resource) noexcept {
    if (!list) return E_POINTER;
    D3D12_RESOURCE_BARRIER barrier{};
    barrier.Type = D3D12_RESOURCE_BARRIER_TYPE_UAV;
    barrier.UAV.pResource = resource;
    list->ResourceBarrier(1, &barrier);
    return S_OK;
}
