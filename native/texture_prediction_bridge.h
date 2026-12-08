// SPDX-License-Identifier: AGPL-3.0-or-later
#pragma once
#include "texture_scheduler.h"
#include "k67_shadow.h"
#ifdef __cplusplus
extern "C" {
#endif
/* Caller serializes the history, provides a stable snapshot, and supplies
   a real frame number. Observations must come from demand, never prefetch.
   This does not observe, allocate GPU resources, or submit copies.
   Existing queue age (ms), flags, limits and v1 ABI remain unchanged. */
int32_t fox_texture_plan_predicted_v1(int32_t backend, int32_t filter,
    wk6_history *history, uint64_t frame, const wk6_key *keys,
    const fox_texture_batch_v1 *batch, const fox_texture_limits_v1 *limits,
    int32_t *out, int32_t capacity, fox_texture_result_v1 *result,
    int32_t *strategy_used, int32_t *asm_used);
#ifdef __cplusplus
}
#endif