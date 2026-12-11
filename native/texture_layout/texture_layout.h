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

/* A texture as the title describes it: dimension 1, 2, 3; DXGI format;
 * depth_or_array is the depth of 3D textures, the slices of others; mips 0
 * means the full chain. */
typedef struct wtl_texture_desc {
    uint32_t dimension, width, height, depth_or_array, mips, format, samples, swizzle;
} wtl_texture_desc;

/* One data plane: offset from the texture's start; stencil 1 for the
 * console's separate stencil plane. */
typedef struct wtl_plane {
    uint64_t offset;
    uint32_t stencil, reserved;
    wtl_layout layout;
} wtl_plane;

WTL_API int32_t wombatvi_wtl_available_v1(void);
/* TEXTURE.NUKE P0.3: every data plane of a texture (depth, then stencil for
 * formats the console keeps apart), their total size and largest alignment.
 * 0, -1 (unknown format or refused extent) or -3 (capacity too small;
 * *count says how many are needed). */
WTL_API int32_t wombatvi_wtl_planes_v1(const wtl_texture_desc *texture, wtl_plane *out, int32_t capacity,
                                       int32_t *count, uint64_t *size, uint64_t *alignment);
WTL_API int32_t wombatvi_wtl_layout_v1(const wtl_desc *desc, wtl_layout *layout);
WTL_API int32_t wombatvi_wtl_layout_batch_v1(int32_t n, const wtl_desc *desc, wtl_layout *layout, int32_t *status);
WTL_API int32_t wombatvi_wtl_offset_v1(const wtl_layout *layout, int32_t mip, int32_t x, int32_t y, int32_t z, int64_t *at);
WTL_API int64_t wombatvi_wtl_bytes_from_v1(const wtl_layout *layout, int32_t first);
WTL_API int32_t wombatvi_wtl_footprint_v1(const wtl_layout *layout, int32_t mip, int32_t slice, int64_t *start, int64_t *bytes);
/* Returns the number of matched view subresources, or a negative WTL_*. */
WTL_API int32_t wombatvi_wtl_plan_v1(const wtl_layout *target, int64_t target_start, const wtl_layout *view,
    int64_t view_start, wtl_copy *out, int32_t capacity, int32_t *count);
/* TEXTURE.NUKE P0.2: subresource (mip, slice) of `src` (the texture from its
 * start, src_len bytes) into linear rows of `dst` (dst_len bytes), row_pitch
 * apart, 3D depth slices depth_pitch apart. WTL_OK, WTL_INVALID (mip/slice,
 * negative lengths), WTL_UNSUPPORTED (XOR/MSAA), WTL_CAPACITY (too small). */
/* TEXTURE.NUKE P0.3: D3D12_PLACED_SUBRESOURCE_FOOTPRINT, field for field. */
typedef struct wtl_footprint {
    int64_t offset;
    uint32_t format, width, height, depth, row_pitch, pad;
} wtl_footprint;
/* Whether host footprints (GetCopyableFootprints: footprints, rows, total)
 * hold the guest subresources: entry i is guest mip first + i % mips, slice
 * i / mips. status[i]: 0 fits, 1 row bytes > RowPitch, 2 rows differ,
 * 3 depth differs, 4 width differs, 5 misaligned (Offset 512, RowPitch 256),
 * 6 outside total or into the next subresource, 7 mip/slice outside the
 * guest layout, 8 host format elements differ from the guest's (stand-in). Returns how many do not fit, or WTL_INVALID. */
WTL_API int32_t wombatvi_wtl_upload_check_v1(const wtl_layout *layout, int32_t first, int32_t mips, int32_t count,
    const wtl_footprint *footprints, const uint32_t *rows, int64_t total, int32_t *status);
WTL_API int32_t wombatvi_wtl_detile_v1(const wtl_layout *layout, int32_t mip, int32_t slice, const uint8_t *src,
    int64_t src_len, uint8_t *dst, int64_t dst_len, int64_t row_pitch, int64_t depth_pitch);
/* TEXTURE.NUKE P0.8: the inverse of wombatvi_wtl_detile_v1: linear `src`
 * (row_pitch, depth_pitch) into tiled `dst`. Same refusals, checked before
 * writing (detile_check with the buffers' roles swapped); bytes of `dst` the
 * subresource does not cover are kept. */
WTL_API int32_t wombatvi_wtl_tile_v1(const wtl_layout *layout, int32_t mip, int32_t slice, const uint8_t *src,
    int64_t src_len, uint8_t *dst, int64_t dst_len, int64_t row_pitch, int64_t depth_pitch);
/* TEXTURE.NUKE P0.8: the row and run lists of the hybrid detile executor
 * (fox_detile_create_v1), as Rust Layout::detile_plan makes them: rows[y] the
 * tiled offset of row y (column part excluded), runs[2r..2r+1] = {tiled
 * offset from the row, bytes}. WTL_UNSUPPORTED where that refuses (XOR,
 * MSAA, 3D, depth > 1, slice outside, extents > 16384); WTL_CAPACITY for
 * short arrays (rows_cap >= height and runs_cap >= width suffice). */
WTL_API int32_t wombatvi_wtl_detile_plan_v1(const wtl_layout *layout, int32_t mip, int32_t slice, uint64_t *rows,
    int32_t rows_cap, uint64_t *runs, int32_t runs_cap, int32_t *n_rows, int32_t *n_runs);
/* TEXTURE.NUKE P0.8: the one pipe-XOR layout addressed (a 256x256 R32 2D
 * SW_64KB_R_X plane, one mip, 256 KiB; Rust configure_render_xor), with the
 * console's pipes: 8 (Series S) or 32 (Series X). Any other layout or pipe
 * count: WTL_UNSUPPORTED. Offsets and copies as the addressable layouts'. */
WTL_API int32_t wombatvi_wtl_render_xor_offset_v1(const wtl_layout *layout, int32_t pipes, int32_t x, int32_t y,
    int32_t z, int64_t *at);
WTL_API int32_t wombatvi_wtl_render_xor_detile_v1(const wtl_layout *layout, int32_t pipes, int32_t mip, int32_t slice,
    const uint8_t *src, int64_t src_len, uint8_t *dst, int64_t dst_len, int64_t row_pitch);
WTL_API int32_t wombatvi_wtl_render_xor_tile_v1(const wtl_layout *layout, int32_t pipes, int32_t mip, int32_t slice,
    const uint8_t *src, int64_t src_len, uint8_t *dst, int64_t dst_len, int64_t row_pitch);
/* TEXTURE.NUKE P0.3: what wombatvi_wtl_detile_v1 would refuse before writing,
 * with no buffers (the same function runs first inside it). Same codes. */
WTL_API int32_t wombatvi_wtl_detile_check_v1(const wtl_layout *layout, int32_t mip, int32_t slice, int64_t src_len,
    int64_t dst_len, int64_t row_pitch, int64_t depth_pitch);

#ifdef __cplusplus
}
static_assert(sizeof(wtl_desc) == 40 && sizeof(wtl_mip) == 48 && sizeof(wtl_copy) == 16 && sizeof(wtl_footprint) == 32);
static_assert(sizeof(wtl_layout) == 40 + 32 + 24 + 16 * 48);
#endif
#endif
