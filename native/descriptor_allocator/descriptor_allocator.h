/* SPDX-License-Identifier: GPL-3.0-or-later */
#ifndef WOMBATVI_DESCRIPTOR_ALLOCATOR_H
#define WOMBATVI_DESCRIPTOR_ALLOCATOR_H
#include <stdint.h>
#ifdef _WIN32
# ifdef WOMBATVI_DESC_EXPORTS
#  define WD_API __declspec(dllexport)
# else
#  define WD_API __declspec(dllimport)
# endif
#else
# define WD_API __attribute__((visibility("default")))
#endif
#ifdef __cplusplus
extern "C" {
#endif
/* DESC.1: CPU slot allocator only. Caller must establish GPU completion before
   releasing ranges. Destroy requires exclusive ownership. No D3D12 objects. */
typedef struct wd_allocator wd_allocator;
typedef struct { uint32_t first, count; } wd_range;
typedef struct {
    uint32_t capacity, free_slots, cursor, too_long, backend, reserved;
    uint64_t occupancy_bytes, searches, refused;
} wd_stats;
enum { WD_BYTE=0, WD_PACKED=1, WD_INTRINSICS=2, WD_AMD64=3 };
enum { WD_OK=0, WD_NO_SPACE=1, WD_WRONG_HEAP=2, WD_INVALID=-1, WD_ERROR=-2 };
/* SIMD backends fall back to WD_PACKED when AVX2 is unavailable. */
WD_API int32_t wombatvi_desc_create_v1(uint64_t id, uint32_t base, uint32_t capacity,
                                     uint32_t backend, wd_allocator **out);
/* Immutable identity/range check for a borrowed allocator. */
WD_API int32_t wombatvi_desc_matches_v1(const wd_allocator* a,uint64_t id,uint32_t base,uint32_t capacity);
WD_API void wombatvi_desc_destroy_v1(wd_allocator *a);
WD_API int32_t wombatvi_desc_allocate_v1(wd_allocator *a, uint32_t n, uint32_t *first);
/* Batch requests in input order under one lock. Each result has the same
   status/index as an individual allocation, without interleaved callers.
   Failed requests do not roll back successful ones. Buffers must not overlap.
   count==0 is a no-op. Return WD_OK means results were written, not that all
   requests succeeded. Destroy and GPU completion rules are unchanged. */
typedef struct { int32_t status; uint32_t first; } wd_alloc_result;
WD_API int32_t wombatvi_desc_allocate_many_v1(wd_allocator *a, const uint32_t *sizes,
    uint32_t count, wd_alloc_result *results);
/* Matches inherited clipping and idempotent release semantics. Overflow is
   avoided. This is NOT a generation token for individual allocations. */
WD_API int32_t wombatvi_desc_release_many_v1(wd_allocator *a, uint64_t id,
    const wd_range *ranges, uint32_t count, uint32_t *released);
WD_API int32_t wombatvi_desc_stats_v1(wd_allocator *a, wd_stats *out);
#ifdef __cplusplus
}
#endif
#endif
