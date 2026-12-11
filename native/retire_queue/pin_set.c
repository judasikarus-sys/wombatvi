/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: recording pins (see the header). A growable array of
 * (object, release) pairs; doubling growth, storage kept across release_all
 * so a list reused frame after frame stops allocating.
 */
#include "pin_set.h"

#include <stdlib.h>

struct wombatvi_pin_set {
    wrq_object *at;
    uint64_t count;
    uint64_t capacity;
};

wombatvi_pin_set *wombatvi_wps_create_v1(void) {
    return calloc(1, sizeof(wombatvi_pin_set));
}

int32_t wombatvi_wps_pin_v1(wombatvi_pin_set *set, void *object, wrq_release_fn release) {
    if (!set || !object || !release) {
        return WRQ_INVALID;
    }
    if (set->count == set->capacity) {
        uint64_t grown = set->capacity ? set->capacity * 2u : 16u;
        if (grown > SIZE_MAX / sizeof(wrq_object)) {
            return WRQ_CAPACITY;
        }
        wrq_object *at = realloc(set->at, (size_t)grown * sizeof(wrq_object));
        if (!at) {
            return WRQ_CAPACITY;
        }
        set->at = at;
        set->capacity = grown;
    }
    set->at[set->count].object = object;
    set->at[set->count].release = release;
    set->count++;
    return WRQ_OK;
}

uint64_t wombatvi_wps_release_all_v1(wombatvi_pin_set *set) {
    if (!set) {
        return 0;
    }
    uint64_t n = set->count;
    /* Emptied before the calls, so a release function that fails to keep
     * the no-reentry rule finds an empty set rather than a half-released
     * one. */
    set->count = 0;
    for (uint64_t i = 0; i < n; i++) {
        set->at[i].release(set->at[i].object);
    }
    return n;
}

uint64_t wombatvi_wps_count_v1(const wombatvi_pin_set *set) {
    return set ? set->count : 0;
}

void wombatvi_wps_destroy_v1(wombatvi_pin_set *set) {
    if (!set) {
        return;
    }
    wombatvi_wps_release_all_v1(set);
    free(set->at);
    free(set);
}
