// SPDX-License-Identifier: AGPL-3.0-or-later
#pragma once
#include <d3d12.h>

// Native C linkage, versioned symbols. This header uses the Windows C++ COM ABI.
// No queues, waits, descriptor heaps or hidden resource retention in this module.
// All pointers are borrowed except a successful buffer creation (one COM ref).
extern "C" HRESULT wombatvi_dxr_tier_v1(ID3D12Device*, UINT* tier) noexcept;
extern "C" HRESULT wombatvi_dxr_buffer_v1(ID3D12Device*, UINT64 bytes,
    D3D12_HEAP_TYPE, D3D12_RESOURCE_STATES, D3D12_RESOURCE_FLAGS,
    ID3D12Resource** out) noexcept;
// Nonempty array-layout inputs only. Query the original build flags, not PERFORM_UPDATE.
extern "C" HRESULT wombatvi_dxr_prebuild_v1(ID3D12Device5*,
    const D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS*,
    D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO*) noexcept;
// Caller supplies prebuild info for the exact inputs, compatible open direct/compute
// list, and same-device, nonaliasing resources. AS buffers start and remain in AS
// state; scratch is UAV state. Input GPU addresses must be valid, resident and in
// appropriate states. Update requires the original ALLOW_UPDATE build, compatible
// geometry/instance counts and flags. Source may equal destination for in-place update.
// Caller retains all resources until the submission fence completes, handles queue
// dependencies and inserts UAV barriers before dependent reads/builds/scratch reuse.
// S_OK means recorded, NOT executed or GPU-validated. D3D12 build itself returns void.
extern "C" HRESULT wombatvi_dxr_build_v1(ID3D12GraphicsCommandList4*,
    const D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS*,
    const D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO*,
    ID3D12Resource* dest, ID3D12Resource* scratch, ID3D12Resource* source) noexcept;
// Null resource means global UAV barrier (including shared scratch dependencies).
extern "C" HRESULT wombatvi_dxr_uav_v1(ID3D12GraphicsCommandList*, ID3D12Resource*) noexcept;
