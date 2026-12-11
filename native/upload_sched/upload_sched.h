/* SPDX-License-Identifier: AGPL-3.0-only */
/* WOMBATVI TEXTURE.NUKE P0.6: C17 owner of the upload-ahead batch choice.
   Holds the process's demand history (k67_shadow, real demand only) and runs
   the Fortran priority/budget plan with prediction over a window the C17
   upload queue laid out. Plain data only: no GPU calls, no job ownership. */
#ifndef WOMBATVI_UPLOAD_SCHED_H
#define WOMBATVI_UPLOAD_SCHED_H
#include <stdint.h>
#include "k67_shadow.h"
#ifdef __cplusplus
extern "C" {
#endif
enum { WUS_MOST = 1024, WUS_PENDING = 1 << 16, WUS_HISTORY = 1 << 16 };
enum { WUS_OK = 0, WUS_NO_PLAN = 1, WUS_INVALID = -1 };

/* A draw read texture `id` (title address) of host copy `lifetime` in
   `frame` (real demand; never by-index passes or uploads ahead). Zero id or
   lifetime is ignored (WUS_INVALID). Thread-safe. */
int32_t wombatvi_usched_note_v1(uint64_t frame, uint64_t id, uint64_t lifetime);

/* Chooses a batch among the window's n jobs (n <= WUS_MOST; flags/age/bytes
   as wombatvi_wuq_window_v1 lays them out; keys may be null for no
   prediction): at most `most` jobs within `cap` bytes, in the plan's order.
   `out` holds n; *count receives the number chosen (distinct, < n).
   WUS_OK: chosen; WUS_NO_PLAN: nothing chosen (the caller takes the queue's
   order); WUS_INVALID: bad arguments. The frame's demand so far counts.
   Thread-safe (one lock around history and plan). */
int32_t wombatvi_usched_plan_v1(uint64_t frame, uint32_t n, const int32_t *flags,
    const int32_t *age, const int64_t *bytes, const wk6_key *keys,
    uint64_t cap, uint32_t most, int32_t *out, uint32_t *count);

/* out[0] demand noted, out[1] demand batches the history refused,
   out[2] plans made, out[3] no plan. Since the start (or reset). */
void wombatvi_usched_stats_v1(uint64_t out[4]);

/* Drops the history and the counts (tests; device/session reset). */
void wombatvi_usched_reset_v1(void);
#ifdef __cplusplus
}
#endif
#endif
