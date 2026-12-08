// SPDX-License-Identifier: AGPL-3.0-or-later
#pragma once
#include <d3d12.h>
#include <cstdint>
#include <cstddef>

#ifdef WOMBATVI_DXR_SCENE_EXPORTS
#define WOMBATVI_DXR_SCENE_API __declspec(dllexport)
#else
#define WOMBATVI_DXR_SCENE_API __declspec(dllimport)
#endif

// Synthetic validation only, not guest geometry translation.
struct wombatvi_dxr_scene_result_v1 {
    std::uint32_t hits[4];
    std::uint64_t ticks[4];
    std::uint64_t blas_bytes, tlas_bytes, scratch_bytes, update_scratch_bytes;
};
static_assert(sizeof(wombatvi_dxr_scene_result_v1) == 80);
static_assert(offsetof(wombatvi_dxr_scene_result_v1, ticks) == 16);
static_assert(offsetof(wombatvi_dxr_scene_result_v1, blas_bytes) == 48);

// Borrowed device/list. List must be open, direct, and dedicated to this scene.
// On failure discard the list without executing it. On success the opaque
// handle retains every resource referenced by recorded commands. Caller owns
// close, submission, fence, and destruction; no queue or wait in the DLL.
// Do not read or destroy a submitted scene until its fence completes.
extern "C" WOMBATVI_DXR_SCENE_API HRESULT wombatvi_dxr_scene_tier_v1(
    ID3D12Device*, UINT*) noexcept;
extern "C" WOMBATVI_DXR_SCENE_API HRESULT wombatvi_dxr_scene_record_v1(
    ID3D12Device*, ID3D12GraphicsCommandList*, void**) noexcept;
extern "C" WOMBATVI_DXR_SCENE_API HRESULT wombatvi_dxr_scene_readback_v1(
    void*, wombatvi_dxr_scene_result_v1*) noexcept;
extern "C" WOMBATVI_DXR_SCENE_API void wombatvi_dxr_scene_destroy_v1(void*) noexcept;

#include "dxr_geometry.h"
// Headless persistent single-slot cache. Caller uses one direct queue, serializes
// record/submit/readback, and signals the supplied fence with exactly target.
// No reuse until readback confirms completion. On record failure discard list;
// destroy only after all submitted work completes. No production guest ABI.
struct wombatvi_dxr_cache_result_v1 {
    std::uint32_t hits[2], blas_action, tlas_action;
    std::uint64_t ticks[3], blas_address, tlas_address, logical_bytes;
};
static_assert(sizeof(wombatvi_dxr_cache_result_v1)==64);
extern "C" WOMBATVI_DXR_SCENE_API HRESULT wombatvi_dxr_cache_create_v1(
    ID3D12Device*, ID3D12Fence*, void**) noexcept;
extern "C" WOMBATVI_DXR_SCENE_API HRESULT wombatvi_dxr_cache_record_v1(
    void*, ID3D12GraphicsCommandList*, UINT64 target, const wombatvi_dxr_mesh_v1*) noexcept;
extern "C" WOMBATVI_DXR_SCENE_API HRESULT wombatvi_dxr_cache_read_v1(
    void*, wombatvi_dxr_cache_result_v1*) noexcept;
extern "C" WOMBATVI_DXR_SCENE_API void wombatvi_dxr_cache_destroy_v1(void*) noexcept;

// RTX.7 single-slot AS/scratch admission. Cap and reserve apply only to new
// AS/scratch allocations; existing allocations may be reused/refit. DXGI
// budget is a point-in-time estimate, not a reservation. Upload, pipeline,
// query and readback allocations are not included in this cap.
struct wombatvi_dxr_cache_stats_v1 {
    std::uint64_t cap, reserve, local_budget, local_usage, requested, allocated_estimate;
    std::uint64_t scratch_address, scratch_logical, scratch_separate_logical;
    std::uint64_t admissions, rejects;
    std::uint64_t blas_builds, blas_updates, blas_reuses, tlas_builds, tlas_updates, tlas_reuses;
};
static_assert(sizeof(wombatvi_dxr_cache_stats_v1)==136);
// Configure before first successful record; zero cap is a valid deny-all.
extern "C" WOMBATVI_DXR_SCENE_API HRESULT wombatvi_dxr_cache_set_budget_v1(
    void*, UINT64 cap, UINT64 reserve) noexcept;
extern "C" WOMBATVI_DXR_SCENE_API HRESULT wombatvi_dxr_cache_get_stats_v1(
    void*, wombatvi_dxr_cache_stats_v1*) noexcept;
