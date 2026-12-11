/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: the staging generation state machine (see the header).
 */
#include "staging_generation.h"

#include <stdatomic.h>

/* The caller's word, seen as a C11 atomic (same size, alignment and lock-free
 * representation as uint32_t on Windows x64; checked below). */
typedef _Atomic uint32_t atomic_word;
_Static_assert(sizeof(atomic_word) == sizeof(uint32_t), "atomic word size");
_Static_assert(_Alignof(atomic_word) == _Alignof(uint32_t), "atomic word alignment");
_Static_assert(ATOMIC_INT_LOCK_FREE == 2, "lock-free 32-bit atomics");

static atomic_word *at(uint32_t *word) { return (atomic_word *)word; }

uint32_t wombatvi_wsg_load_v1(const uint32_t *word) {
    return atomic_load_explicit((atomic_word *)(uintptr_t)word, memory_order_acquire);
}

void wombatvi_wsg_mark_dirty_v1(uint32_t *word) {
    atomic_fetch_or_explicit(at(word), WSG_DIRTY, memory_order_acq_rel);
}

void wombatvi_wsg_detile_failed_v1(uint32_t *word) {
    uint32_t old = atomic_load_explicit(at(word), memory_order_relaxed);
    while (!atomic_compare_exchange_weak_explicit(at(word), &old, (old | WSG_INCOMPLETE) & ~WSG_DIRTY,
                                                  memory_order_acq_rel, memory_order_relaxed)) {
    }
}

void wombatvi_wsg_detile_complete_v1(uint32_t *word) {
    atomic_fetch_and_explicit(at(word), ~WSG_INCOMPLETE, memory_order_acq_rel);
}

int32_t wombatvi_wsg_claim_v1(uint32_t *word) {
    uint32_t old = atomic_load_explicit(at(word), memory_order_acquire);
    for (;;) {
        if ((old & WSG_INCOMPLETE) || ((old & WSG_UPLOADED) && !(old & WSG_DIRTY))) {
            return WSG_CLAIM_NONE;
        }
        uint32_t next = (old | WSG_UPLOADED) & ~WSG_DIRTY;
        if (atomic_compare_exchange_weak_explicit(at(word), &old, next, memory_order_acq_rel,
                                                  memory_order_acquire)) {
            return (old & WSG_UPLOADED) ? WSG_CLAIM_AGAIN : WSG_CLAIM_FIRST;
        }
    }
}

void wombatvi_wsg_published_v1(uint32_t *word) {
    uint32_t old = atomic_load_explicit(at(word), memory_order_relaxed);
    while (!atomic_compare_exchange_weak_explicit(at(word), &old, (old | WSG_UPLOADED) & ~WSG_DIRTY,
                                                  memory_order_acq_rel, memory_order_relaxed)) {
    }
}

void wombatvi_wsg_uploaded_v1(uint32_t *word) {
    atomic_fetch_or_explicit(at(word), WSG_UPLOADED, memory_order_acq_rel);
}

int32_t wombatvi_wsg_skip_record_v1(const uint32_t *word, int32_t baking) {
    uint32_t s = wombatvi_wsg_load_v1(word);
    if (s & WSG_INCOMPLETE) {
        return 1;
    }
    return !baking && (s & WSG_UPLOADED) && !(s & WSG_DIRTY);
}
