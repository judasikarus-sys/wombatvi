// SPDX-License-Identifier: AGPL-3.0-or-later
#pragma once
#include <cstddef>
#include <cstdint>

// Host-normalized input, NOT an Xbox guest format. Row-major 3x4 transform.
struct wombatvi_dxr_instance_v1 {
    float transform[12];
    std::uint32_t id, mask, contribution, flags;
    std::uint64_t blas;
};
// Exact D3D12_RAYTRACING_INSTANCE_DESC byte layout on Windows x64.
struct wombatvi_dxr_packed_instance_v1 {
    float transform[12];
    std::uint32_t id_mask, contribution_flags;
    std::uint64_t blas;
};
static_assert(sizeof(wombatvi_dxr_instance_v1) == 72);
static_assert(offsetof(wombatvi_dxr_instance_v1, id) == 48);
static_assert(offsetof(wombatvi_dxr_instance_v1, mask) == 52);
static_assert(offsetof(wombatvi_dxr_instance_v1, contribution) == 56);
static_assert(offsetof(wombatvi_dxr_instance_v1, flags) == 60);
static_assert(offsetof(wombatvi_dxr_instance_v1, blas) == 64);
static_assert(sizeof(wombatvi_dxr_packed_instance_v1) == 64);
static_assert(offsetof(wombatvi_dxr_packed_instance_v1, id_mask) == 48);
static_assert(offsetof(wombatvi_dxr_packed_instance_v1, contribution_flags) == 52);
static_assert(offsetof(wombatvi_dxr_packed_instance_v1, blas) == 56);
// 0 = scalar, 1 = AVX2 intrinsics, 2 = handwritten AVX2. No automatic selection.
// Returns 0 on success, -1 invalid input, -2 unsupported mode/CPU. No partial writes
// on validation failure. Input/output arrays must be valid for count elements.
extern "C" int wombatvi_dxr_pack_instances_v1(wombatvi_dxr_packed_instance_v1* out,
    const wombatvi_dxr_instance_v1* in, std::size_t count, unsigned mode) noexcept;
extern "C" int wombatvi_dxr_avx2_v1() noexcept;
