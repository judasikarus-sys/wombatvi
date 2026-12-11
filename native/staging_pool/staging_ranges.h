/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: the free ranges of one staging block (C17). Best-fit
 * placement of `len` bytes at a multiple of `align`: the free range with the
 * least left over after alignment, the lowest start on a tie, an exact fit
 * ends the search; freed ranges join their neighbours. Same results as
 * `Ranges` in crates/wombatvi-gpu/src/pool.rs (differential test there).
 *
 * The C side owns the range array (malloc/free inside this module only).
 * No exceptions, no callbacks; every call is bounded by the range count.
 */
#ifndef WOMBATVI_STAGING_RANGES_H
#define WOMBATVI_STAGING_RANGES_H

#include <stdint.h>

#if defined(_WIN32) && defined(WOMBATVI_DESC_EXPORTS)
#define WSR_API __declspec(dllexport)
#elif defined(_WIN32)
#define WSR_API __declspec(dllimport)
#else
#define WSR_API
#endif

#ifdef __cplusplus
extern "C" {
#endif

#define WSR_OK 0
#define WSR_NONE 1       /* no free range holds the request */
#define WSR_INVALID (-1) /* bad argument, or a give that overlaps free space */
#define WSR_CAPACITY (-3) /* allocation failure (state unchanged) */

typedef struct wombatvi_staging_ranges wombatvi_staging_ranges;

/* A block of `size` bytes, all free. NULL: size 0 or no memory. */
WSR_API wombatvi_staging_ranges *wombatvi_wsr_create_v1(uint64_t size);
WSR_API void wombatvi_wsr_destroy_v1(wombatvi_staging_ranges *r);

/* Where `len` bytes at a multiple of `align` (a power of two) would go:
 * out[0] the free range's start, out[1] its length, out[2] the place. */
WSR_API int32_t wombatvi_wsr_place_v1(const wombatvi_staging_ranges *r, uint64_t len, uint64_t align, uint64_t out[3]);
/* Takes that place; *at receives it. */
WSR_API int32_t wombatvi_wsr_take_v1(wombatvi_staging_ranges *r, uint64_t len, uint64_t align, uint64_t *at);
/* Gives back [start, start+len); refuses (WSR_INVALID, unchanged) a range
 * outside the block or overlapping free space. */
WSR_API int32_t wombatvi_wsr_give_v1(wombatvi_staging_ranges *r, uint64_t start, uint64_t len);

/* out[0] free bytes, out[1] longest free range, out[2] free ranges,
 * out[3] 1 if the whole block is free. */
WSR_API void wombatvi_wsr_stats_v1(const wombatvi_staging_ranges *r, uint64_t out[4]);
/* Copies up to `capacity` (start, length) pairs in ascending order into
 * `pairs`; returns how many ranges there are. */
WSR_API uint64_t wombatvi_wsr_ranges_v1(const wombatvi_staging_ranges *r, uint64_t *pairs, uint64_t capacity);

#ifdef __cplusplus
}
#endif

#endif
