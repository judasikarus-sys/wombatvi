// SPDX-License-Identifier: AGPL-3.0-or-later
#include "dxr_instances.h"
#include <cmath>
#include <cstring>
#include <immintrin.h>
#include <limits>

// Microsoft x64 ABI, also used by the portable differential test on Linux.
#if defined(_WIN32)
#define DXR_MSABI
#else
#define DXR_MSABI __attribute__((ms_abi))
#endif
extern "C" DXR_MSABI void wombatvi_dxr_pack_amd64_v1(wombatvi_dxr_packed_instance_v1*,
    const wombatvi_dxr_instance_v1*, std::size_t) noexcept;
namespace {
void scalar(wombatvi_dxr_packed_instance_v1* out, const wombatvi_dxr_instance_v1* in,
    std::size_t n) noexcept {
    for (std::size_t i = 0; i < n; ++i) {
        std::memcpy(out[i].transform, in[i].transform, 48);
        out[i].id_mask = in[i].id | (in[i].mask << 24);
        out[i].contribution_flags = in[i].contribution | (in[i].flags << 24);
        out[i].blas = in[i].blas;
    }
}
__attribute__((target("avx2")))
void intrinsic(wombatvi_dxr_packed_instance_v1* out, const wombatvi_dxr_instance_v1* in,
    std::size_t n) noexcept {
    for (std::size_t i = 0; i < n; ++i) {
        _mm256_storeu_ps(out[i].transform, _mm256_loadu_ps(in[i].transform));
        _mm_storeu_ps(out[i].transform + 8, _mm_loadu_ps(in[i].transform + 8));
        out[i].id_mask = in[i].id | (in[i].mask << 24);
        out[i].contribution_flags = in[i].contribution | (in[i].flags << 24);
        out[i].blas = in[i].blas;
    }
}
}
extern "C" int wombatvi_dxr_avx2_v1() noexcept {
    return __builtin_cpu_supports("avx2") ? 1 : 0;
}
extern "C" int wombatvi_dxr_pack_instances_v1(wombatvi_dxr_packed_instance_v1* out,
    const wombatvi_dxr_instance_v1* in, std::size_t count, unsigned mode) noexcept {
    if (mode > 2 || (mode && !wombatvi_dxr_avx2_v1())) return -2;
    if (!count) return 0;
    if (!out || !in || count > std::numeric_limits<std::size_t>::max() / sizeof(*in)) return -1;
    const auto a = reinterpret_cast<std::uintptr_t>(out), b = reinterpret_cast<std::uintptr_t>(in);
    if (a % alignof(wombatvi_dxr_packed_instance_v1) || b % alignof(wombatvi_dxr_instance_v1)) return -1;
    const auto out_bytes = count * sizeof(*out), in_bytes = count * sizeof(*in);
    if (out_bytes > UINTPTR_MAX - a || in_bytes > UINTPTR_MAX - b
        || (a <= b ? b - a < out_bytes : a - b < in_bytes)) return -1;
    for (std::size_t i = 0; i < count; ++i) {
        const auto& x = in[i];
        if (x.id > 0xffffff || x.mask > 255 || x.contribution > 0xffffff || x.flags > 255
            || !x.blas || x.blas % 256) return -1;
        for (float f : x.transform) if (!std::isfinite(f)) return -1;
    }
    if (mode == 0) scalar(out, in, count);
    else if (mode == 1) intrinsic(out, in, count);
    else wombatvi_dxr_pack_amd64_v1(out, in, count);
    return 0;
}
