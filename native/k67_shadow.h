// SPDX-License-Identifier: AGPL-3.0-or-later
#ifndef WOMBATVI_K67_SHADOW_H
#define WOMBATVI_K67_SHADOW_H
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
/* Caller serializes a context. IDs and epochs are authoritative, nonzero,
   never reused while a matching record may survive. Reset on device/session reset.
   No pointer ownership, GPU calls, scheduling decisions or speculative feedback. */
typedef struct wk6_history wk6_history;
typedef struct { uint64_t id, lifetime; } wk6_key;
wk6_history *wombatvi_k6_history_create_v1(uint32_t capacity);
void wombatvi_k6_history_destroy_v1(wk6_history *h);
/* Only real demand observations, not prefetches. One hit per distinct frame.
   Returns 0 or -1 (invalid arguments or backwards frame; no mutation). */
int32_t wombatvi_k6_observe_v1(wk6_history *h, uint64_t frame,
                              uint32_t n, const wk6_key *keys);
/* Snapshot structure-of-arrays for the existing Fortran scorer. Unknown or
   stale history: age=4097, interval=0, hits=0. Does not update demand history. */
int32_t wombatvi_k6_snapshot_v1(wk6_history *h, uint64_t frame,
    uint32_t n, const wk6_key *keys, int32_t *age, int32_t *interval, int32_t *hits);
/* One exact byte range of one subresource. layout_id must represent the
   complete copy interpretation by exact identity, NOT a probabilistic hash.
   Epochs cover source writes, mappings, destination recreation/writes and aliasing.
   Zero IDs/epochs/size fail closed. Never substitute guest address for identity. */
typedef struct {
    uint64_t source_id, source_lifetime, content_epoch, mapping_epoch;
    uint64_t destination_id, destination_lifetime, destination_write_epoch;
    uint64_t layout_id, source_offset, destination_offset, bytes;
    uint32_t subresource;
} wk7_copy;
enum {
    WK7_SOURCE_TRACKED = 1u << 0, WK7_MAPPING_CURRENT = 1u << 1,
    WK7_DESTINATION_CURRENT = 1u << 2, WK7_COMPLETE_COVERAGE = 1u << 3,
    WK7_FENCE_COMPLETE = 1u << 4, WK7_NO_CONFLICTING_WRITES = 1u << 5,
    WK7_COPY_ONLY = 1u << 6, WK7_REQUIRED = (1u << 7) - 1u,
    WK7_KEEP_UNPROVEN = 1u, WK7_KEEP_INVALID = 2u, WK7_KEEP_DIFFERENT = 4u
};
/* Completed record must be published by authoritative owner AFTER completion.
   flags certify current state under the same ownership/synchronization domain.
   Output 0 means WOULD_SKIP in shadow only; nonzero means KEEP (reason bits).
   Caller must still handle barriers, descriptors, fences and dependent work.
   Never use this result outside the validated snapshot/ownership domain. */
int32_t wombatvi_k7_classify_v1(uint32_t n, const wk7_copy *requested,
    const wk7_copy *completed, const uint32_t *flags, uint32_t *reasons);
#ifdef __cplusplus
}
#endif
#endif