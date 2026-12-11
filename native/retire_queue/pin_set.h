/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: recording pins (C17). A command list's pin set holds
 * the objects its recorded commands name (pipelines, root signatures, heaps,
 * upload buffers) from the moment they are recorded until the list is
 * reset, which happens only after the list's last submission finished. The
 * set owns one reference to each object and releases it with the function
 * given with it, in pin order, at release_all or destroy.
 *
 * One recording thread at a time (the list's own lock is held by the
 * caller); no internal lock. Release functions run in the caller and must
 * not unwind into C or call back into the same set.
 */
#ifndef WOMBATVI_PIN_SET_H
#define WOMBATVI_PIN_SET_H

#include <stdint.h>

#include "retire_queue.h" /* WRQ_API, wrq_release_fn, WRQ_ codes */

#ifdef __cplusplus
extern "C" {
#endif

typedef struct wombatvi_pin_set wombatvi_pin_set;

/* An empty set; NULL on no memory. */
WRQ_API wombatvi_pin_set *wombatvi_wps_create_v1(void);

/* Takes over one reference to `object`. WRQ_OK; WRQ_INVALID for a NULL set,
 * object or release (nothing taken); WRQ_CAPACITY on no memory (nothing
 * taken: the caller still owns the reference). */
WRQ_API int32_t wombatvi_wps_pin_v1(wombatvi_pin_set *set, void *object, wrq_release_fn release);

/* Releases every pinned object in pin order and empties the set (its
 * storage is kept for reuse). Returns how many were released. */
WRQ_API uint64_t wombatvi_wps_release_all_v1(wombatvi_pin_set *set);

/* How many objects the set holds. */
WRQ_API uint64_t wombatvi_wps_count_v1(const wombatvi_pin_set *set);

/* release_all, then frees the set. NULL is ignored. */
WRQ_API void wombatvi_wps_destroy_v1(wombatvi_pin_set *set);

#ifdef __cplusplus
}
#endif

#endif
