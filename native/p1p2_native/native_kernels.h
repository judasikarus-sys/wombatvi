/* SPDX-License-Identifier: AGPL-3.0-or-later */
#pragma once
#include <stddef.h>
#include <stdint.h>
#if defined(_WIN32) && defined(WB_BUILD)
#define WB_API __declspec(dllexport)
#elif defined(_WIN32)
#define WB_API __declspec(dllimport)
#else
#define WB_API __attribute__((visibility("default")))
#endif
#ifdef __cplusplus
extern "C" {
#endif
#define WB_ABI_VERSION 1
/* Backend 0 scalar, 1 AVX2 when supported (otherwise scalar). */
typedef struct { size_t offset, bytes; } wb_run;
WB_API uint32_t wb_native_abi(void);
WB_API int wb_native_avx2(void);
/* Only stable, readable host snapshots; no guest pointers or GPU mappings.
   len must be a multiple of four. Output exact contiguous changed dwords.
   Capacity >= len/4, or return 1. Output is disjoint from inputs. */
WB_API int wb_copy_runs(int backend,const uint8_t *a,const uint8_t *b,size_t len,wb_run *out,size_t capacity,size_t *count);
/* Existing watch.rs semantics: 16 x 4 KiB parts per 64 KiB page.
   Caller holds the existing journal lock. Strict unsigned >, not >=.
   Missing parts entry is handled by caller (WHOLE). */
WB_API uint16_t wb_watch_parts_since(int backend,const uint64_t *parts,uint64_t taken);
WB_API void wb_watch_note_parts(uint64_t *parts,uint16_t mask,uint64_t generation);
/* Snapshot validation only. No ownership, locks, fault handlers or fences.
   Expected and observed resource lifetime/write generation must match. */
typedef struct { uint64_t lifetime, generation; } wb_texture_stamp;
WB_API int wb_texture_valid_flags(size_t n,const int32_t *flags,const wb_texture_stamp *expected,const wb_texture_stamp *observed,int32_t *out);
#ifdef __cplusplus
}
#endif
/* Builds a plan on two stable snapshots using existing Fortran score/budget
   and adaptive ASM filter. Epoch equality is not a GPU lifetime pin.
   Recheck on owner thread under the real lock immediately before submission. */
#include "texture_scheduler.h"
#ifdef __cplusplus
extern "C" {
#endif
WB_API int wb_texture_plan_stamped(const fox_texture_batch_v1 *batch,const fox_texture_limits_v1 *limits,const wb_texture_stamp *expected,const wb_texture_stamp *observed,int32_t *out,int32_t capacity,fox_texture_result_v1 *result,int32_t *strategy,int32_t *asm_used);
#ifdef __cplusplus
}
#endif
