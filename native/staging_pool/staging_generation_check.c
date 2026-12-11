/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: checks for staging_generation.c. Every operation from
 * every one of the 8 states against hand-written expected results, the
 * sequences the Rust callers make, and racing claims (exactly one wins).
 */
#include "staging_generation.h"

#include <pthread.h>
#include <stdio.h>

static int failures;

#define CHECK(c)                                                                  \
    do {                                                                          \
        if (!(c)) {                                                               \
            fprintf(stderr, "%s:%d: CHECK(%s) failed\n", __FILE__, __LINE__, #c); \
            ++failures;                                                           \
        }                                                                         \
    } while (0)

enum { D = WSG_DIRTY, U = WSG_UPLOADED, I = WSG_INCOMPLETE };

static void every_state(void) {
    for (uint32_t s = 0; s < 8; ++s) {
        uint32_t w;
        w = s; wombatvi_wsg_mark_dirty_v1(&w); CHECK(w == (s | D));
        w = s; wombatvi_wsg_detile_failed_v1(&w); CHECK(w == ((s | I) & ~(uint32_t)D));
        w = s; wombatvi_wsg_detile_complete_v1(&w); CHECK(w == (s & ~(uint32_t)I));
        w = s; wombatvi_wsg_published_v1(&w); CHECK(w == ((s | U) & ~(uint32_t)D));
        w = s; wombatvi_wsg_uploaded_v1(&w); CHECK(w == (s | U));
        w = s; CHECK(wombatvi_wsg_load_v1(&w) == s);

        /* Claims: written out per state, not derived from the code. */
        static const int32_t claim[8] = {
            /* 0      */ WSG_CLAIM_FIRST,
            /* D      */ WSG_CLAIM_FIRST,
            /* U      */ WSG_CLAIM_NONE,
            /* U|D    */ WSG_CLAIM_AGAIN,
            /* I      */ WSG_CLAIM_NONE,
            /* I|D    */ WSG_CLAIM_NONE,
            /* I|U    */ WSG_CLAIM_NONE,
            /* I|U|D  */ WSG_CLAIM_NONE,
        };
        w = s;
        int32_t c = wombatvi_wsg_claim_v1(&w);
        CHECK(c == claim[s]);
        CHECK(w == (c == WSG_CLAIM_NONE ? s : (s | U) & ~(uint32_t)D));

        static const int32_t skip[8] = {0, 0, 1, 0, 1, 1, 1, 1};
        static const int32_t skip_baking[8] = {0, 0, 0, 0, 1, 1, 1, 1};
        w = s;
        CHECK(wombatvi_wsg_skip_record_v1(&w, 0) == skip[s]);
        CHECK(wombatvi_wsg_skip_record_v1(&w, 1) == skip_baking[s]);
        CHECK(w == s);
    }
}

/* The sequences of `an_incomplete_generation_is_never_published` and the
 * movie/upload-ahead paths. */
static void sequences(void) {
    uint32_t w = 0;
    /* A failed first detile: nothing is published, first stays first. */
    wombatvi_wsg_mark_dirty_v1(&w);
    wombatvi_wsg_detile_failed_v1(&w);
    CHECK(wombatvi_wsg_claim_v1(&w) == WSG_CLAIM_NONE);
    CHECK(wombatvi_wsg_claim_v1(&w) == WSG_CLAIM_NONE);
    wombatvi_wsg_mark_dirty_v1(&w);
    wombatvi_wsg_detile_complete_v1(&w);
    CHECK(wombatvi_wsg_claim_v1(&w) == WSG_CLAIM_FIRST);
    CHECK(wombatvi_wsg_claim_v1(&w) == WSG_CLAIM_NONE);
    /* A failed later detile keeps the published generation. */
    wombatvi_wsg_mark_dirty_v1(&w);
    wombatvi_wsg_detile_failed_v1(&w);
    CHECK(wombatvi_wsg_claim_v1(&w) == WSG_CLAIM_NONE);
    CHECK(wombatvi_wsg_skip_record_v1(&w, 1) == 1);
    wombatvi_wsg_mark_dirty_v1(&w);
    wombatvi_wsg_detile_complete_v1(&w);
    CHECK(wombatvi_wsg_claim_v1(&w) == WSG_CLAIM_AGAIN);
    /* Upload-ahead publication, then nothing to claim until dirty again. */
    w = WSG_NEW;
    wombatvi_wsg_published_v1(&w);
    CHECK(wombatvi_wsg_claim_v1(&w) == WSG_CLAIM_NONE);
    wombatvi_wsg_mark_dirty_v1(&w);
    CHECK(wombatvi_wsg_claim_v1(&w) == WSG_CLAIM_AGAIN);
}

enum { THREADS = 8, ROUNDS = 20000 };
static uint32_t shared_word;
static int wins[THREADS];
static pthread_barrier_t gate;

static void *racer(void *arg) {
    int me = (int)(intptr_t)arg;
    for (int r = 0; r < ROUNDS; ++r) {
        pthread_barrier_wait(&gate);
        if (wombatvi_wsg_claim_v1(&shared_word) != WSG_CLAIM_NONE) {
            ++wins[me];
        }
        pthread_barrier_wait(&gate);
        if (me == 0) {
            wombatvi_wsg_mark_dirty_v1(&shared_word);
        }
    }
    return NULL;
}

static void racing_claims(void) {
    shared_word = WSG_NEW;
    pthread_barrier_init(&gate, NULL, THREADS);
    pthread_t t[THREADS];
    for (int i = 0; i < THREADS; ++i) {
        pthread_create(&t[i], NULL, racer, (void *)(intptr_t)i);
    }
    for (int i = 0; i < THREADS; ++i) {
        pthread_join(t[i], NULL);
    }
    pthread_barrier_destroy(&gate);
    int total = 0;
    for (int i = 0; i < THREADS; ++i) {
        total += wins[i];
    }
    /* One generation each round (dirty set between rounds): one win each. */
    CHECK(total == ROUNDS);
}

int main(void) {
    every_state();
    sequences();
    racing_claims();
    if (failures) {
        fprintf(stderr, "staging_generation_check: %d failure(s)\n", failures);
        return 1;
    }
    puts("staging_generation_check: ok");
    return 0;
}
