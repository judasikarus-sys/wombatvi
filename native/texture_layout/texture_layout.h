/* SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code; the
 * engine behind it, texture_layout.f90, is GPL-3.0-or-later and MIT, see there) */
/* RT.A3.F: C ABI of the Fortran guest texture layout engine
 * (texture_layout.f90), exported from wombatvi_descriptor_live.dll. Built
 * with WOMBATVI_FORTRAN_LAYOUT=OFF, every entry point is a stub:
 * wombatvi_wtl_available_v1() returns 0 and the others WTL_UNAVAILABLE. */
#ifndef WOMBATVI_TEXTURE_LAYOUT_H
#define WOMBATVI_TEXTURE_LAYOUT_H
#include <stdint.h>

#if defined(WOMBATVI_DESC_EXPORTS)
#define WTL_API __declspec(dllexport)
#else
#define WTL_API __declspec(dllimport)
#endif

#ifdef __cplusplus
extern "C" {
#endif

enum {
    WTL_OK = 0,
    WTL_INVALID = -1,
    WTL_UNSUPPORTED = -2, /* valid layout, element addressing not implemented */
    WTL_CAPACITY = -3,    /* plan: *count entries are needed */
    WTL_UNAVAILABLE = -4  /* built without the Fortran engine */
};

/* Plan entry status. */
enum { WTL_MATCHED = 1, WTL_OUTSIDE = 2, WTL_CONFLICT = 3, WTL_SUB_UNSUPPORTED = 4 };

/* One plane, as wombatvi_formats::texture::Desc. dimension 1, 2, 3;
 * swizzle is addrlib's ADDR_SW_* number. */
typedef struct wtl_desc {
    uint32_t dimension, width, height, depth, mips, element_bytes, texel_block, samples, swizzle, reserved;
} wtl_desc;

typedef struct wtl_mip {
    uint32_t width, height, depth, pitch, rows, depth_pitch;
    uint64_t offset;
    uint32_t in_tail, tail_offset, tail_x, tail_y;
} wtl_mip;

typedef struct wtl_layout {
    wtl_desc desc;
    uint32_t block[3], thick, slices, first_tail_mip, mips;
    int32_t pattern; /* -1: not addressable (pipe/bank XOR, MSAA) */
    uint64_t slice_size, size, alignment;
    wtl_mip mip[16];
} wtl_layout;

typedef struct wtl_copy {
    uint32_t view_subresource;
    int32_t target_subresource; /* -1 when none */
    uint32_t status, reserved;
} wtl_copy;

WTL_API int32_t wombatvi_wtl_available_v1(void);
WTL_API int32_t wombatvi_wtl_layout_v1(const wtl_desc *desc, wtl_layout *layout);
WTL_API int32_t wombatvi_wtl_layout_batch_v1(int32_t n, const wtl_desc *desc, wtl_layout *layout, int32_t *status);
WTL_API int32_t wombatvi_wtl_offset_v1(const wtl_layout *layout, int32_t mip, int32_t x, int32_t y, int32_t z, int64_t *at);
WTL_API int64_t wombatvi_wtl_bytes_from_v1(const wtl_layout *layout, int32_t first);
WTL_API int32_t wombatvi_wtl_footprint_v1(const wtl_layout *layout, int32_t mip, int32_t slice, int64_t *start, int64_t *bytes);
/* Returns the number of matched view subresources, or a negative WTL_*. */
WTL_API int32_t wombatvi_wtl_plan_v1(const wtl_layout *target, int64_t target_start, const wtl_layout *view,
    int64_t view_start, wtl_copy *out, int32_t capacity, int32_t *count);

#ifdef __cplusplus
}
static_assert(sizeof(wtl_desc) == 40 && sizeof(wtl_mip) == 48 && sizeof(wtl_copy) == 16);
static_assert(sizeof(wtl_layout) == 40 + 32 + 24 + 16 * 48);
#endif
#endif
