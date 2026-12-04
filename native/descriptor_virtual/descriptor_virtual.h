#ifndef WOMBATVI_DESCRIPTOR_VIRTUAL_H
#define WOMBATVI_DESCRIPTOR_VIRTUAL_H
#include "descriptor_allocator.h"
#ifdef __cplusplus
extern "C" {
#endif
/* Isolated, single queue, single recording transaction. The caller owns the
   actual descriptors, resource references, upload buffers and queue signals.
   A heap ID must never be reused for another heap lifetime. */
typedef struct wdv_heap wdv_heap;
typedef struct { uint64_t heap, generation; uint32_t guest, physical; } wdv_ticket;
typedef struct {
    uint32_t guest_count, physical_count, pool_first, pool_count, null_slot, backend;
} wdv_config;
typedef struct {
    uint32_t live, reserved, retired, free_slots, backend, recording;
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
/* CPU equivalent of the HLSL lookup, for typed-null SRV fixture. */
WD_API uint32_t wdv_translate_v1(const wdv_config* config, const uint32_t* map, uint32_t guest);
#ifdef __cplusplus
}
#endif
#endif
