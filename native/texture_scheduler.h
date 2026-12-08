/* SPDX-License-Identifier: AGPL-3.0-or-later */
#pragma once
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
/* All arrays have n entries. Caller supplies a stable, deduplicated snapshot.
   Flags are authoritative at snapshot time only. Revalidate before GPU use. */
enum { FOX_VISIBLE=1, FOX_DIRTY=2, FOX_READY=4, FOX_SAFE=8 };
enum { FOX_REFERENCE=0, FOX_FORTRAN=1 };
typedef struct {
    int32_t n;
    const int32_t *flags, *age, *demand;
    const int64_t *upload_bytes, *new_local_bytes;
} fox_texture_batch_v1;
typedef struct {
    int64_t local_budget, local_used, reserve, pending_local;
    int64_t staging_free, transfer_cap;
} fox_texture_limits_v1;
typedef struct {
    int64_t transfer_limit, local_limit, transfer_selected, local_selected;
    int32_t selected;
} fox_texture_result_v1;
/* Returns 0 on success. Output contains snapshot indices, not resource IDs.
   out_capacity must be >= n. No GPU calls, eviction, or descriptor writes. */
int32_t fox_texture_plan_v1(int32_t backend, const fox_texture_batch_v1 *batch,
    const fox_texture_limits_v1 *limits, int32_t *out, int32_t out_capacity,
    fox_texture_result_v1 *result);
/* Exact same greedy plan, with bounded ranking and budget pruning. */
int32_t fox_texture_plan_partial_v1(int32_t backend, const fox_texture_batch_v1 *batch,
    const fox_texture_limits_v1 *limits, int32_t *out, int32_t out_capacity,
    fox_texture_result_v1 *result);
/* Adaptive ranking, with optional runtime-dispatched AVX2 filtering.
   filter: 0 scalar, 1 automatic AVX2 (scalar fallback).
   strategy_used: 0 full, 1 partial; asm_used: 0 scalar, 1 AVX2.
   Diagnostic pointers may be null. Existing v1 entry points are unchanged. */
int32_t fox_texture_plan_adaptive_v1(int32_t backend, int32_t filter,
    const fox_texture_batch_v1 *batch, const fox_texture_limits_v1 *limits,
    int32_t *out, int32_t out_capacity, fox_texture_result_v1 *result,
    int32_t *strategy_used, int32_t *asm_used);
int32_t fox_texture_asm_available_v1(void);
/* Internal filtering: validated inputs, n >= 0, output capacity >= n.
   budget[0] = transfer, budget[1] = local. Output indices in ascending order.
   Call AVX2 only after runtime feature detection. */
int32_t fox_texture_filter_scalar(int32_t n, const int32_t *score,
    const int64_t *bytes, const int64_t *local, const int64_t *budget, int32_t *out);
int32_t fox_texture_filter_avx2(int32_t n, const int32_t *score,
    const int64_t *bytes, const int64_t *local, const int64_t *budget, int32_t *out);
/* Internal numerical kernels: callers must validate arrays and nonnegative limits. */
void fox_texture_priority_f90(int32_t n, const int32_t *flags, const int32_t *age,
    const int32_t *demand, const int64_t *bytes, int32_t *score);
void fox_texture_priority_ref(int32_t n, const int32_t *flags, const int32_t *age,
    const int32_t *demand, const int64_t *bytes, int32_t *score);
void fox_texture_budget_f90(const int64_t *limits, int64_t *budget);
#ifdef __cplusplus
}
#endif
