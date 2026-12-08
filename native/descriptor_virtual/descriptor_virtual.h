/* SPDX-License-Identifier: AGPL-3.0-or-later */
#ifndef WOMBATVI_DESCRIPTOR_VIRTUAL_H
#define WOMBATVI_DESCRIPTOR_VIRTUAL_H
#include "descriptor_allocator.h"
#ifdef __cplusplus
extern "C" {
#endif
/* Single queue. v1 is a single recording transaction; v2 supports multiple. The caller owns the
   actual descriptors, resource references, upload buffers and queue signals.
   A heap ID must never be reused for another heap lifetime. */
typedef struct wdv_heap wdv_heap;
typedef struct { uint64_t heap, generation; uint32_t guest, physical; } wdv_ticket;
typedef struct {
    uint32_t guest_count, physical_count, pool_first, pool_count, null_slot, backend;
} wdv_config;
typedef struct {
    uint32_t live, reserved, retired, free_slots, backend, recording; /* open token count */
    uint64_t submitted, completed, snapshot_bytes;
} wdv_stats;
enum { WDV_OK=0, WDV_FULL=1, WDV_STALE=2, WDV_BUSY=3, WDV_MISSING=4,
       WDV_INVALID=-1, WDV_ERROR=-2 };
WD_API int32_t wdv_create_v1(uint64_t heap_id, const wdv_config* config, wdv_heap** out);
/* Only after all submitted fences complete, no open snapshot/reservations. */
WD_API int32_t wdv_destroy_v1(wdv_heap* h);
/* Reserve -> write physical descriptor -> publish. Never overwrite live slots.
   Cancel only after the caller has finished writing the reservation. */
WD_API int32_t wdv_reserve_v1(wdv_heap* h, uint32_t guest, wdv_ticket* out);
WD_API int32_t wdv_publish_v1(wdv_heap* h, const wdv_ticket* ticket);
WD_API int32_t wdv_discard_v1(wdv_heap* h, const wdv_ticket* ticket);
WD_API int32_t wdv_lookup_v1(wdv_heap* h, uint32_t guest, wdv_ticket* out);
WD_API int32_t wdv_erase_v1(wdv_heap* h, const wdv_ticket* ticket);
/* Copy an immutable uint32_t mapping into caller-owned storage. No map mutation
   until submit/cancel. Keep that storage and all referenced resources alive until
   the queue's actual completion. Submit only after Execute + successful Signal;
   cancel only if no GPU execution occurred. On failed Signal, stop and retain
   everything until device teardown. No fence guesses or frame-number proxies. */
WD_API int32_t wdv_begin_v1(wdv_heap* h, uint32_t* map, uint32_t count, uint64_t* snapshot);
WD_API int32_t wdv_submit_v1(wdv_heap* h, uint64_t snapshot, uint64_t signaled_fence);
WD_API int32_t wdv_cancel_v1(wdv_heap* h, uint64_t snapshot);
WD_API int32_t wdv_collect_v1(wdv_heap* h, uint64_t completed_fence);
WD_API int32_t wdv_stats_v1(wdv_heap* h, wdv_stats* out);
/* v2 concurrent recordings. A begin captures published mappings only (even
   if writes are reserved); those physical slots stay pinned until cancel or
   registration of a successful Execute+Signal. v1 and v2 open tokens cannot
   coexist. Snapshot IDs are scoped to the heap lifetime. Caller owns GPU
   map storage, descriptor writes and COM references; never overwrite a
   published/retired slot. Keep all referenced objects until completion.
   Max 32 open tokens per heap; WDV_BUSY is backpressure, not a wait.
   Register all tokens for one queue signal in a single batch, in increasing
   fence order. Serialize registration and completion observation externally.
   Never cancel a token after execution. On failed signal, retain all tokens
   and resources until device teardown. Collect with a completed fence no
   greater than the last registered fence. No automatic eviction. */
#define WDV_MAX_RECORDINGS_V2 32u
WD_API int32_t wdv_begin_v2(wdv_heap* h,uint32_t* map,uint32_t count,uint64_t* snapshot);
WD_API int32_t wdv_submit_many_v2(wdv_heap* h,const uint64_t* snapshots,uint32_t count,uint64_t fence);
WD_API int32_t wdv_cancel_v2(wdv_heap* h,uint64_t snapshot);
/* v3: borrow the renderer's dynamic allocator; caller keeps it alive and
   never releases map-owned slots through another path. Low identity slots
   are immutable in the map (NOT versioned descriptors); reserve only high
   guests. Snapshot includes a null sentinel and fills any extra entries.
   Only v3 begin is valid for a shared map. Destroy releases live map slots
   only after all snapshots/fences/reservations are settled. */
WD_API int32_t wdv_create_shared_v3(uint64_t id,const wdv_config* config,wd_allocator* allocator,uint32_t identity_prefix,wdv_heap** out);
WD_API int32_t wdv_begin_overlay_v3(wdv_heap* h,uint32_t* map,uint32_t count,uint64_t* snapshot);
/* Immutable bootstrap map for the live identity mirror. Last entry is a
   mandatory null sentinel for clamped GPU loads. No physical allocation or
   virtual residency occurs here. Caller owns count writable uint32_t entries. */
WD_API int32_t wdv_identity_map_v1(uint32_t* out,uint32_t count,uint32_t mirrored,uint32_t null_slot);
/* CPU equivalent of the HLSL lookup, for typed-null SRV fixture. */
WD_API uint32_t wdv_translate_v1(const wdv_config* config, const uint32_t* map, uint32_t guest);
#ifdef __cplusplus
}
#endif
#endif
