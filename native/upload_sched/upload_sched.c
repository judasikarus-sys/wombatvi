/* SPDX-License-Identifier: AGPL-3.0-only */
/* WOMBATVI TEXTURE.NUKE P0.6: upload-ahead batch choice (C17). Replaces the
   Rust demand gathering and plan validation of texture/scheduler.rs. */
#include "upload_sched.h"
#include "texture_prediction_bridge.h"
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

static SRWLOCK lock = SRWLOCK_INIT;
static struct {
    wk6_history *history;
    bool tried;          /* creation attempted (a failure plans without prediction) */
    uint64_t frame;      /* the frame `pending` belongs to */
    uint32_t pending_n;
    wk6_key *pending;    /* WUS_PENDING keys once made */
    uint64_t stats[4];
} ctx;

/* Under the lock. */
static void ensure(void) {
    if (ctx.tried) return;
    ctx.tried = true;
    ctx.history = wombatvi_k6_history_create_v1(WUS_HISTORY);
    ctx.pending = ctx.history ? malloc(sizeof(wk6_key) * WUS_PENDING) : NULL;
    if (ctx.history && !ctx.pending) {
        wombatvi_k6_history_destroy_v1(ctx.history);
        ctx.history = NULL;
    }
}

/* Under the lock: hands the pending demand to the history; `frame` begins. */
static void advance(uint64_t frame) {
    if (ctx.history && ctx.pending_n) {
        if (wombatvi_k6_observe_v1(ctx.history, ctx.frame, ctx.pending_n, ctx.pending) != 0)
            ctx.stats[1]++;
        ctx.pending_n = 0;
    }
    if (frame > ctx.frame) ctx.frame = frame;
}

int32_t wombatvi_usched_note_v1(uint64_t frame, uint64_t id, uint64_t lifetime) {
    if (!id || !lifetime) return WUS_INVALID;
    AcquireSRWLockExclusive(&lock);
    ensure();
    int32_t rc = WUS_INVALID;
    if (ctx.history) {
        if (frame != ctx.frame || ctx.pending_n >= WUS_PENDING) advance(frame);
        ctx.pending[ctx.pending_n++] = (wk6_key){ id, lifetime };
        ctx.stats[0]++;
        rc = WUS_OK;
    }
    ReleaseSRWLockExclusive(&lock);
    return rc;
}

int32_t wombatvi_usched_plan_v1(uint64_t frame, uint32_t n, const int32_t *flags,
    const int32_t *age, const int64_t *bytes, const wk6_key *keys,
    uint64_t cap, uint32_t most, int32_t *out, uint32_t *count) {
    if (!count) return WUS_INVALID;
    *count = 0;
    if (!n) return WUS_NO_PLAN;
    if (n > WUS_MOST || !flags || !age || !bytes || !out) return WUS_INVALID;
    /* Every queued job may be taken, as in the queue's order; urgency is the
       visible bit (flags 14 | urgent). No local-memory demand here. */
    static const int32_t zero32[WUS_MOST];
    static const int64_t zero64[WUS_MOST];
    fox_texture_batch_v1 batch = { (int32_t)n, flags, age, zero32, bytes, zero64 };
    int64_t c = cap > (uint64_t)INT64_MAX ? INT64_MAX : (int64_t)cap;
    fox_texture_limits_v1 limits = { 0, 0, 0, 0, c, c };
    fox_texture_result_v1 result;
    memset(&result, 0, sizeof result);
    int32_t strategy = 0, asm_used = 0, rc;
    AcquireSRWLockExclusive(&lock);
    ensure();
    if (ctx.history && keys) {
        advance(frame); /* this frame's demand so far counts too */
        rc = fox_texture_plan_predicted_v1(FOX_FORTRAN, 1, ctx.history, ctx.frame, keys,
            &batch, &limits, out, (int32_t)n, &result, &strategy, &asm_used);
    } else {
        rc = fox_texture_plan_adaptive_v1(FOX_FORTRAN, 1, &batch, &limits, out, (int32_t)n,
            &result, &strategy, &asm_used);
    }
    int32_t verdict = WUS_NO_PLAN;
    if (rc == 0 && result.selected > 0 && (uint32_t)result.selected <= n) {
        uint32_t take = (uint32_t)result.selected < most ? (uint32_t)result.selected : most;
        bool seen[WUS_MOST] = { false };
        verdict = take ? WUS_OK : WUS_NO_PLAN;
        for (uint32_t i = 0; i < take; i++) {
            int32_t j = out[i];
            if (j < 0 || (uint32_t)j >= n || seen[j]) { verdict = WUS_NO_PLAN; break; }
            seen[j] = true;
        }
        if (verdict == WUS_OK) *count = take;
    }
    ctx.stats[verdict == WUS_OK ? 2 : 3]++;
    ReleaseSRWLockExclusive(&lock);
    return verdict;
}

void wombatvi_usched_stats_v1(uint64_t out[4]) {
    if (!out) return;
    AcquireSRWLockShared(&lock);
    memcpy(out, ctx.stats, sizeof ctx.stats);
    ReleaseSRWLockShared(&lock);
}

void wombatvi_usched_reset_v1(void) {
    AcquireSRWLockExclusive(&lock);
    if (ctx.history) wombatvi_k6_history_destroy_v1(ctx.history);
    free(ctx.pending);
    memset(&ctx, 0, sizeof ctx);
    ReleaseSRWLockExclusive(&lock);
}
