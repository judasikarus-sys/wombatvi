// SPDX-License-Identifier: GPL-3.0-or-later
// RT.A1/A2: which textures hold contents only the host GPU wrote, where they
// lie in title memory, and which of several overlapping ones is authoritative.
// Ids are opaque, nonzero and unique while the resource lives (the caller
// forgets an id before it can be reused). Owns no GPU object and no pointer
// of the caller's; thread-safe.
#ifndef WOMBATVI_TEXTURE_REGISTRY_H
#define WOMBATVI_TEXTURE_REGISTRY_H
#include <stdint.h>
#include "texture_layout.h"
#if defined(WOMBATVI_DESC_EXPORTS)
#define WTR_API __declspec(dllexport)
#else
#define WTR_API
#endif
#ifdef __cplusplus
extern "C" {
#endif

typedef struct wombatvi_texreg wombatvi_texreg;

enum {
    WTR_TARGET = 1u,       /* rendered to, depth or unordered access: host-only contents */
    WTR_HOST_WRITTEN = 2u, /* a host copy or resolve wrote it */
    WTR_DESC_DEPTH = 2u    /* wtr_shape::flags bit (D3D12 ALLOW_DEPTH_STENCIL) */
};

/* What alias matching compares. element: bytes per element * 16 + texels per
   element (0: unknown); canonical: the format is its own render-target format. */
typedef struct wtr_shape {
    uint64_t width;
    uint32_t dimension, height, layers, levels, format, samples, flags, element, canonical;
    uint32_t reserved;
} wtr_shape;

typedef struct wtr_hit {
    uint64_t id, start, bytes, epoch;
    wtr_shape shape;
} wtr_hit;

WTR_API wombatvi_texreg *wombatvi_texreg_create_v1(void);
WTR_API void wombatvi_texreg_destroy_v1(wombatvi_texreg *r);

/* Adds `flags` to texture `id`. bytes > 0 (re)places it at [start, start + bytes);
   shape non-null replaces its shape. A new id gets the next epoch.
   0 ok, -1 invalid (null, id 0, flags 0), -2 out of memory (no change). */
WTR_API int32_t wombatvi_texreg_mark_v1(wombatvi_texreg *r, uint64_t id, uint64_t start,
                                        uint64_t bytes, uint32_t flags, const wtr_shape *shape);
/* A host write into `id` was recorded now: its new epoch (> every earlier one), 0 if unknown. */
WTR_API uint64_t wombatvi_texreg_wrote_v1(wombatvi_texreg *r, uint64_t id);
/* Flags (0: unknown) and epoch (0: unknown) of `id`. */
WTR_API uint32_t wombatvi_texreg_flags_v1(wombatvi_texreg *r, uint64_t id);
WTR_API uint64_t wombatvi_texreg_epoch_v1(wombatvi_texreg *r, uint64_t id);
/* The resource is released: every record of `id` goes. */
WTR_API void wombatvi_texreg_forget_v1(wombatvi_texreg *r, uint64_t id);

/* The target starting exactly at `start` a view of shape `view` reads, newest
   epoch first among those like it. whole = 0: only one level and one layer.
   1: *id is that target; 0: targets start there but none is like the view,
   *other (may be null) is the newest; -1: none starts there or invalid. */
WTR_API int32_t wombatvi_texreg_alias_v1(wombatvi_texreg *r, uint64_t start, const wtr_shape *view,
                                         uint32_t whole, uint64_t *id, wtr_shape *other);
/* The newest-epoch texture with any of `mask` whose range holds `address`
   (strict: one starting before it). 1 found (*hit filled), 0 none, -1 invalid. */
WTR_API int32_t wombatvi_texreg_containing_v1(wombatvi_texreg *r, uint64_t address, uint32_t mask,
                                              uint32_t strict, wtr_hit *hit);
/* RT.A3: the guest layout of the first plane of `id` (null: none), laid out by
   the layout engine (texture_layout.h) and kept for plans. 0 ok, -1 unknown id
   or invalid, otherwise the engine's WTL_* code (the id keeps no layout). */
WTR_API int32_t wombatvi_texreg_describe_v1(wombatvi_texreg *r, uint64_t id, const wtl_desc *guest);

typedef struct wtr_plan {
    uint64_t target, target_start;
    int32_t matched, count; /* MATCHED entries; entries written */
    uint32_t engine;        /* WTR_PLAN_IDENTITY or WTR_PLAN_LAYOUT */
    uint32_t reserved;
} wtr_plan;

enum { WTR_PLAN_IDENTITY = 1u, WTR_PLAN_LAYOUT = 2u };

/* RT.A3: what a view of shape `view` (guest layout `guest`, may be null) placed
   at `start` reads of the texture the host writes there. A target starting at
   `start` like the view (alias_v1) gives the identity: every view subresource
   from the same one (WTR_PLAN_IDENTITY). Otherwise, with `partial`, the newest
   target holding `start` that has a layout is planned by the layout engine
   (WTR_PLAN_LAYOUT): per view subresource MATCHED (a bit-exact source),
   OUTSIDE, CONFLICT or SUB_UNSUPPORTED (wtl_copy). Returns 1 with entries in
   `out` (*plan filled), 0 if a target holds `start` but no plan exists (no
   layout, engine unavailable or refused, capacity; plan->target set, count 0)
   and -1 if none holds it or on invalid arguments. */
WTR_API int32_t wombatvi_texreg_plan_v1(wombatvi_texreg *r, uint64_t start, const wtr_shape *view,
                                        const wtl_desc *guest, uint32_t whole, uint32_t partial,
                                        wtl_copy *out, int32_t capacity, wtr_plan *plan);
/* Plans made: [0] identity, [1] by the layout engine, [2] layout-engine entries
   matched, [3] targets found without a plan. */
WTR_API void wombatvi_texreg_plan_stats_v1(wombatvi_texreg *r, uint64_t out[4]);

/* Live ids and indexed ranges (either may be null). */
WTR_API void wombatvi_texreg_stats_v1(wombatvi_texreg *r, uint64_t *ids, uint64_t *ranges);

#ifdef __cplusplus
}
#endif
#endif
