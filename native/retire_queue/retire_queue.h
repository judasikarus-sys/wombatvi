/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: deferred destruction by fence value (C17). Objects
 * the title lets go of while a submission may still use them wait here
 * until the submission they wait for (on their timeline: one per queue that
 * numbers its submissions) has finished, less a lag; then they are handed
 * back to be released.
 *
 * Each producing thread retires into a shard of its own (wombatvi_wrq_shard_v1,
 * kept by the caller per thread): a single-producer, single-consumer queue
 * of fixed segments, so retiring takes no lock and no atomic read-modify-
 * write. take_due (one consumer at a time; it takes the queue's lock) drains
 * every shard: oldest first within a shard, stopping in each at its first
 * object not yet due. Nothing is ever given back before its submission less
 * the lag has finished; objects of different threads are not ordered
 * against each other (none needs to be).
 *
 * The queue never touches an object: each comes with the function that
 * releases it (a COM Release, a Rust drop), called only by the caller of
 * take_due, or by destroy for what is left. These functions must not unwind
 * into C. No waits; the lock is never held while a release function runs.
 */
#ifndef WOMBATVI_RETIRE_QUEUE_H
#define WOMBATVI_RETIRE_QUEUE_H

#include <stdint.h>

#if defined(_WIN32) && defined(WOMBATVI_DESC_EXPORTS)
#define WRQ_API __declspec(dllexport)
#elif defined(_WIN32)
#define WRQ_API __declspec(dllimport)
#else
#define WRQ_API
#endif

#ifdef __cplusplus
extern "C" {
#endif

#define WRQ_OK 0
#define WRQ_NOW 1         /* retire: nothing can be using them; release them now */
#define WRQ_MORE 2        /* take_due: `out` is full and more are due */
#define WRQ_INVALID (-1)  /* bad argument (nothing changed) */
#define WRQ_CAPACITY (-3) /* allocation failure (nothing queued; the caller keeps them) */

#define WRQ_TIMELINES_MOST 16u

typedef void (*wrq_release_fn)(void *object);

/* An object and the function that releases it. */
typedef struct wrq_object {
    void *object;
    wrq_release_fn release;
} wrq_object;

/* A queued object, with the submission number it waits for. */
typedef struct wrq_entry {
    uint64_t value;
    void *object;
    wrq_release_fn release;
} wrq_entry;

typedef struct wombatvi_retire_queue wombatvi_retire_queue;
typedef struct wombatvi_retire_shard wombatvi_retire_shard;

/* 1..WRQ_TIMELINES_MOST timelines; NULL on a bad count or no memory. */
WRQ_API wombatvi_retire_queue *wombatvi_wrq_create_v1(uint32_t timelines);

/* Releases every object still waiting, then the queue and its shards. No
 * other call on the queue or its shards may run or follow. */
WRQ_API void wombatvi_wrq_destroy_v1(wombatvi_retire_queue *q);

/* A shard for the calling thread to retire into, only ever used by one
 * thread at a time: one left by a thread that is done (its waiting objects
 * stay and are taken as usual), else a new one. NULL on no memory. */
WRQ_API wombatvi_retire_shard *wombatvi_wrq_shard_v1(wombatvi_retire_queue *q);

/* The thread is done with `s` (it exits): another may have it. */
WRQ_API void wombatvi_wrq_shard_leave_v1(wombatvi_retire_shard *s);

/* `count` objects let go now. `started`: the newest submission number on
 * `timeline` that may use them (begun or queued); `finished`: the newest of
 * which every earlier one has finished. With no lag and `started <=
 * finished`, nothing can be using them: WRQ_NOW, nothing is queued and the
 * caller releases them. Otherwise they wait for `started`: WRQ_OK. */
WRQ_API int32_t wombatvi_wrq_retire_v1(wombatvi_retire_shard *s, uint32_t timeline, uint64_t started,
                                       uint64_t finished, uint64_t lag, const wrq_object *objects,
                                       uint32_t count);

/* Moves into `out` (at most `capacity`) the waiting objects of `timeline`
 * whose submission is at most `finished - lag` (saturating), from every
 * shard, oldest first within each. The caller releases them. WRQ_MORE if
 * `out` filled while more were due. */
WRQ_API int32_t wombatvi_wrq_take_due_v1(wombatvi_retire_queue *q, uint32_t timeline, uint64_t finished,
                                         uint64_t lag, wrq_entry *out, uint32_t capacity, uint32_t *count);

/* [released at once, queued, waiting now, taken due], over all timelines
 * and shards (each count exact once the threads retiring are quiet). */
WRQ_API void wombatvi_wrq_stats_v1(wombatvi_retire_queue *q, uint64_t out[4]);

#ifdef __cplusplus
}
#endif

#endif
