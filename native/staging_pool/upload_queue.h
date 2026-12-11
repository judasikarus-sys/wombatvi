/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.6: the queue of texture uploads ahead (C17).
 *
 * Two FIFO classes, urgent before ordinary. Each entry is the caller's opaque
 * handle with what choosing a batch needs: when it was asked for, its byte
 * cost (two ways of counting it), the texture's demand key (k67_shadow.h
 * wk6_key layout) and whether it is urgent. The queue owns only its arrays;
 * the caller owns the jobs the handles name and serializes calls (one lock).
 * No callbacks, no exceptions; every call is bounded by the queue length.
 *
 * `window` lays the first `most` entries (urgent ones first) out as the
 * native texture plan's arrays (fox_texture_batch_v1 fields and the keys of
 * fox_texture_plan_predicted_v1); `take` removes the entries a plan chose, by
 * window index, and returns their handles in the plan's order.
 */
#ifndef WOMBATVI_UPLOAD_QUEUE_H
#define WOMBATVI_UPLOAD_QUEUE_H

#include "staging_ranges.h"

#ifdef __cplusplus
extern "C" {
#endif

#define WUQ_OK 0
#define WUQ_EMPTY 1
#define WUQ_INVALID (-1)
#define WUQ_CAPACITY (-3)

typedef struct {
    uint64_t handle;
    uint64_t asked_us;
    uint64_t cost[2]; /* by the caller's two counts (e.g. charge, bytes read) */
    uint64_t key_id, key_lifetime;
    uint32_t urgent, reserved;
} wuq_job;

typedef struct wombatvi_upload_queue wombatvi_upload_queue;

WSR_API wombatvi_upload_queue *wombatvi_wuq_create_v1(void);
WSR_API void wombatvi_wuq_destroy_v1(wombatvi_upload_queue *q);
/* Appends to its class. CAPACITY (no memory): nothing changed. */
WSR_API int32_t wombatvi_wuq_push_v1(wombatvi_upload_queue *q, const wuq_job *job);
/* The first entry (urgent first) without removing it; EMPTY when none. */
WSR_API int32_t wombatvi_wuq_front_v1(const wombatvi_upload_queue *q, wuq_job *out);
/* Removes and returns the first entry; EMPTY when none. */
WSR_API int32_t wombatvi_wuq_pop_v1(wombatvi_upload_queue *q, wuq_job *out);
/* Entries queued: [0] urgent, [1] ordinary. */
WSR_API void wombatvi_wuq_len_v1(const wombatvi_upload_queue *q, uint64_t out[2]);
/* The first min(most, len) entries, urgent first, as plan arrays (each with
 * room for `most`): flags (14 | urgent), age in ms at `now_us` (0..65535),
 * cost[which] clamped to 1..INT64_MAX, and 16-byte keys. *n: entries laid
 * out, *split: how many of them are urgent. */
WSR_API int32_t wombatvi_wuq_window_v1(const wombatvi_upload_queue *q, uint32_t most, uint64_t now_us, uint32_t which,
                                       int32_t *flags, int32_t *age_ms, int64_t *bytes, uint64_t *keys, uint32_t *n,
                                       uint32_t *split);
/* Removes the `count` window entries named by `chosen` (distinct indices
 * below the current window of `window` entries, `split` of them urgent, as
 * the last window call gave) and writes their handles to `handles` in the
 * order of `chosen`; the others keep their order. INVALID (an index out of
 * range or named twice, or a window that no longer matches): nothing taken. */
WSR_API int32_t wombatvi_wuq_take_v1(wombatvi_upload_queue *q, uint32_t window, uint32_t split, const int32_t *chosen,
                                     uint32_t count, uint64_t *handles);

#ifdef __cplusplus
}
#endif

#endif
