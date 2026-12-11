/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: the native staging/texture block pool (C17).
 *
 * Owns the bookkeeping of a pool of equal-sized blocks: each block's free
 * ranges (staging_ranges.h), the highest byte ever handed out (`used_to`:
 * above it the memory is as made, zeros), the submission it was made under
 * (`made`, for "ripe" blocks: ones no running list can still read), the
 * resting queue (a piece given back is not free until `rest_ms` later), the
 * growth back-off after a failed block creation, and the empty blocks kept.
 *
 * The caller owns the memory objects (D3D12 heaps or upload buffers), indexed
 * by block number: it makes one when take says WSP_NEED_BLOCK (then add +
 * take_from), and releases the ones reclaim lists. No callbacks; no exceptions;
 * the module allocates and frees only its own arrays.
 */
#ifndef WOMBATVI_STAGING_POOL_H
#define WOMBATVI_STAGING_POOL_H

#include "staging_ranges.h"

#ifdef __cplusplus
extern "C" {
#endif

#define WSP_OK 0
#define WSP_NONE 1       /* no piece: too big, no room in the block, or growth backing off */
#define WSP_NEED_BLOCK 2 /* no block has room: make one, add it, take_from it */
#define WSP_INVALID (-1)
#define WSP_CAPACITY (-3)

typedef struct wombatvi_staging_pool wombatvi_staging_pool;

typedef struct {
    uint64_t len, align, now;
    /* Submissions begun and finished; blocks to keep made ahead (0: every
     * block is ripe and none is made ahead). */
    uint64_t started, finished, ahead;
    /* 1: the ripe block with the fewest free bytes that has a place;
     * 0: the first ripe block with room. */
    uint32_t pack, reserved;
} wsp_request;

typedef struct {
    int32_t status;
    /* 1: the piece came from a block that was not ripe. */
    uint32_t unripe;
    uint64_t block, start;
    /* 1: part of the piece was handed out before (not zeros). */
    uint32_t again;
    /* 1: fewer empty blocks than `ahead`: make one now if growth is allowed. */
    uint32_t want_ahead;
} wsp_result;

/* Per block: [0] live, [1] made, [2] since, [3] used_to, [4] free bytes,
 * [5] longest free range, [6] whole (all free). */
#define WSP_BLOCK_INFO 7
/* [0] live blocks, [1] pieces resting, [2] bytes resting, [3] empty blocks. */
#define WSP_STATS 4

WSR_API wombatvi_staging_pool *wombatvi_wsp_create_v1(uint64_t block_size, uint64_t most, uint64_t rest_ms);
WSR_API void wombatvi_wsp_destroy_v1(wombatvi_staging_pool *p);

/* A piece: from a ripe block with room, else (ahead > 0) the oldest block
 * with room. Call reclaim first. WSP_NEED_BLOCK when none has room and growth
 * is allowed; WSP_NONE when the piece is too big (more than half a block, a
 * whole block with ahead > 0) or growth is backing off. */
WSR_API int32_t wombatvi_wsp_take_v1(wombatvi_staging_pool *p, const wsp_request *q, wsp_result *out);
/* The same from block `block` only (one just added). */
WSR_API int32_t wombatvi_wsp_take_from_v1(wombatvi_staging_pool *p, uint64_t block, const wsp_request *q, wsp_result *out);

/* Whether a block may be made at `now` (not backing off). */
WSR_API int32_t wombatvi_wsp_grow_allowed_v1(const wombatvi_staging_pool *p, uint64_t now);
/* A block could not be made: no new one before now + 500 ms. */
WSR_API void wombatvi_wsp_grow_failed_v1(wombatvi_staging_pool *p, uint64_t now);
/* Registers a new, empty block in the lowest free slot; its number, or -1. */
WSR_API int64_t wombatvi_wsp_add_v1(wombatvi_staging_pool *p, uint64_t made, uint64_t since);

/* Gives a piece back: free once it has rested (`now` + rest_ms). */
WSR_API int32_t wombatvi_wsp_give_v1(wombatvi_staging_pool *p, uint64_t block, uint64_t start, uint64_t len, uint64_t now);

/* v2: also fenced. 'fence' is the submissions begun when the piece is given back;
 * reclaim_v2 frees it only once it has rested by time AND 'finished' >= 'fence', so
 * no submission that may still read it is running. v1 = fence 0 / finished max. */
WSR_API int32_t wombatvi_wsp_give_v2(wombatvi_staging_pool *p, uint64_t block, uint64_t start, uint64_t len, uint64_t now,
                                     uint64_t fence);
WSR_API int32_t wombatvi_wsp_reclaim_v2(wombatvi_staging_pool *p, uint64_t now, uint64_t finished, uint64_t limit,
                                        uint32_t sweep, uint64_t *released, uint64_t capacity, uint64_t *count);
/* Reclaims that held a piece rested by time because its fence had not passed:
 * each is a reuse the time rule alone would have made under a running submission. */
WSR_API uint64_t wombatvi_wsp_fence_waits_v2(const wombatvi_staging_pool *p);

/* Frees the pieces that rested, and lets go of empty blocks past
 * min(limit, most) when `sweep`, when a block became empty, or when that
 * number fell. Writes the numbers of the blocks let go to `released` (up to
 * `capacity`; pass one slot per block number in use) and their count to
 * `*count`; the caller releases their memory. */
WSR_API int32_t wombatvi_wsp_reclaim_v1(wombatvi_staging_pool *p, uint64_t now, uint64_t limit, uint32_t sweep,
                                        uint64_t *released, uint64_t capacity, uint64_t *count);

WSR_API void wombatvi_wsp_block_v1(const wombatvi_staging_pool *p, uint64_t block, uint64_t out[WSP_BLOCK_INFO]);
WSR_API void wombatvi_wsp_stats_v1(const wombatvi_staging_pool *p, uint64_t out[WSP_STATS]);
/* Block numbers in use (live or not): one past the highest ever used. */
WSR_API uint64_t wombatvi_wsp_slots_v1(const wombatvi_staging_pool *p);

#ifdef __cplusplus
}
#endif

#endif
