/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: checks for retire_queue.c. Hand cases; a random run
 * against a plain model of the Rust queue it replaces (a FIFO of (number,
 * object) drained from the front while number <= finished - lag); ring
 * wrap and growth; destroy releasing what is left; and threads retiring and
 * taking at once, every object released exactly once.
 */
#include "retire_queue.h"

#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>

static int failures;

#define CHECK(c)                                                                  \
    do {                                                                          \
        if (!(c)) {                                                               \
            fprintf(stderr, "%s:%d: CHECK(%s) failed\n", __FILE__, __LINE__, #c); \
            ++failures;                                                           \
        }                                                                         \
    } while (0)

enum { OBJECTS = 1 << 20 };
static unsigned char released[OBJECTS];
static pthread_mutex_t released_lock = PTHREAD_MUTEX_INITIALIZER;

static void release(void *object) {
    uintptr_t i = (uintptr_t)object;
    pthread_mutex_lock(&released_lock);
    if (i < OBJECTS) {
        ++released[i];
    }
    pthread_mutex_unlock(&released_lock);
}

static void other_release(void *object) { release(object); }

static wrq_object obj(uintptr_t i) { return (wrq_object){(void *)i, release}; }

static void hand_cases(void) {
    CHECK(wombatvi_wrq_create_v1(0) == NULL);
    CHECK(wombatvi_wrq_create_v1(WRQ_TIMELINES_MOST + 1) == NULL);
    wombatvi_retire_queue *q = wombatvi_wrq_create_v1(2);
    CHECK(q != NULL);
    wombatvi_retire_shard *s = wombatvi_wrq_shard_v1(q);
    CHECK(s != NULL);
    CHECK(wombatvi_wrq_retire_v1(NULL, 0, 5, 0, 0, NULL, 0) == WRQ_INVALID);
    wrq_object a = obj(1), bad = {(void *)2, NULL};
    CHECK(wombatvi_wrq_retire_v1(s, 2, 5, 0, 0, &a, 1) == WRQ_INVALID);
    CHECK(wombatvi_wrq_retire_v1(s, 0, 5, 0, 0, &bad, 1) == WRQ_INVALID);
    CHECK(wombatvi_wrq_retire_v1(s, 0, 5, 0, 0, NULL, 1) == WRQ_INVALID);
    /* Nothing running, no lag: now. Equal numbers count as finished. */
    CHECK(wombatvi_wrq_retire_v1(s, 0, 7, 7, 0, &a, 1) == WRQ_NOW);
    CHECK(wombatvi_wrq_retire_v1(s, 0, 6, 7, 0, &a, 1) == WRQ_NOW);
    /* A lag always queues, even with nothing running. */
    CHECK(wombatvi_wrq_retire_v1(s, 0, 7, 7, 2, &a, 1) == WRQ_OK);
    /* Running: queued. */
    wrq_object b = obj(2), c = obj(3), d = obj(4);
    CHECK(wombatvi_wrq_retire_v1(s, 0, 9, 7, 0, &b, 1) == WRQ_OK);
    CHECK(wombatvi_wrq_retire_v1(s, 0, 8, 7, 0, &c, 1) == WRQ_OK); /* out of order */
    CHECK(wombatvi_wrq_retire_v1(s, 1, 3, 1, 0, &d, 1) == WRQ_OK);
    wrq_entry out[8];
    uint32_t n = 99;
    /* 7 - 2 = 5 < 7: nothing yet; saturating lag. */
    CHECK(wombatvi_wrq_take_due_v1(q, 0, 7, 2, out, 8, &n) == WRQ_OK && n == 0);
    CHECK(wombatvi_wrq_take_due_v1(q, 0, 1, 5, out, 8, &n) == WRQ_OK && n == 0);
    /* 9 - 2 = 7: only the first (7); 9 behind it stops 8 too (order kept). */
    CHECK(wombatvi_wrq_take_due_v1(q, 0, 9, 2, out, 8, &n) == WRQ_OK && n == 1);
    CHECK(out[0].value == 7 && out[0].object == (void *)1 && out[0].release == release);
    CHECK(wombatvi_wrq_take_due_v1(q, 0, 8, 0, out, 8, &n) == WRQ_OK && n == 0);
    /* Capacity 1: MORE. */
    CHECK(wombatvi_wrq_take_due_v1(q, 0, 9, 0, out, 1, &n) == WRQ_MORE && n == 1 && out[0].value == 9);
    CHECK(wombatvi_wrq_take_due_v1(q, 0, 9, 0, out, 1, &n) == WRQ_OK && n == 1 && out[0].value == 8);
    /* Timelines are separate. */
    CHECK(wombatvi_wrq_take_due_v1(q, 0, 100, 0, out, 8, &n) == WRQ_OK && n == 0);
    CHECK(wombatvi_wrq_take_due_v1(q, 1, 2, 0, out, 8, &n) == WRQ_OK && n == 0);
    CHECK(wombatvi_wrq_take_due_v1(q, 1, 3, 0, out, 8, &n) == WRQ_OK && n == 1 && out[0].object == (void *)4);
    CHECK(wombatvi_wrq_take_due_v1(q, 1, 3, 0, NULL, 0, &n) == WRQ_OK && n == 0);
    CHECK(wombatvi_wrq_take_due_v1(q, 1, 3, 0, out, 8, NULL) == WRQ_INVALID);
    uint64_t st[4];
    wombatvi_wrq_stats_v1(q, st);
    CHECK(st[0] == 2 && st[1] == 4 && st[2] == 0 && st[3] == 4);
    /* Destroy releases what is left, with its own function. */
    wrq_object e[2] = {{(void *)10, release}, {(void *)11, other_release}};
    CHECK(wombatvi_wrq_retire_v1(s, 1, 50, 0, 0, e, 2) == WRQ_OK);
    wombatvi_wrq_destroy_v1(q);
    CHECK(released[10] == 1 && released[11] == 1);
}

static uint32_t rng_state = 0x1234567u;
static uint32_t rnd(void) {
    rng_state ^= rng_state << 13;
    rng_state ^= rng_state >> 17;
    rng_state ^= rng_state << 5;
    return rng_state;
}

/* The replaced Rust behaviour, as a plain array. */
typedef struct {
    uint64_t value;
    uintptr_t object;
} model_entry;

static void against_the_model(void) {
    for (int run = 0; run < 30; ++run) {
        wombatvi_retire_queue *q = wombatvi_wrq_create_v1(1);
        wombatvi_retire_shard *s = wombatvi_wrq_shard_v1(q);
        model_entry *model = malloc(sizeof(model_entry) * 200000);
        size_t head = 0, tail = 0;
        uint64_t finished = 0, started = 0, now = 0, queued = 0, taken = 0;
        uint64_t lag = rnd() % 3 == 0 ? 0 : rnd() % 70;
        uintptr_t next = 100;
        for (int step = 0; step < 4000; ++step) {
            uint32_t op = rnd() % 10;
            if (op < 5) {
                started += rnd() % 3;
                uint32_t count = 1 + rnd() % 8;
                wrq_object batch[8];
                for (uint32_t i = 0; i < count; ++i) {
                    batch[i] = obj(next + i);
                }
                /* Sometimes a number behind the newest (threads overtaking). */
                uint64_t at = started > 2 && rnd() % 7 == 0 ? started - 2 : started;
                int32_t got = wombatvi_wrq_retire_v1(s, 0, at, finished, lag, batch, count);
                if (lag == 0 && at <= finished) {
                    CHECK(got == WRQ_NOW);
                    now += count;
                } else {
                    CHECK(got == WRQ_OK);
                    for (uint32_t i = 0; i < count; ++i) {
                        model[tail++] = (model_entry){at, next + i};
                    }
                    queued += count;
                }
                next += count;
            } else if (op < 8) {
                if (finished < started) {
                    finished += 1 + rnd() % 3;
                    if (finished > started) {
                        finished = started;
                    }
                }
            } else {
                uint64_t due = finished > lag ? finished - lag : 0;
                wrq_entry out[16];
                uint32_t cap = 1 + rnd() % 16, n = 0;
                int32_t got = wombatvi_wrq_take_due_v1(q, 0, finished, lag, out, cap, &n);
                uint32_t want = 0;
                while (want < cap && head + want < tail && model[head + want].value <= due) {
                    ++want;
                }
                CHECK(n == want);
                for (uint32_t i = 0; i < n && i < want; ++i) {
                    CHECK(out[i].value == model[head + i].value);
                    CHECK(out[i].object == (void *)model[head + i].object);
                }
                head += want;
                taken += want;
                int more = head < tail && model[head].value <= due;
                CHECK(got == (more ? WRQ_MORE : WRQ_OK));
            }
        }
        uint64_t st[4];
        wombatvi_wrq_stats_v1(q, st);
        CHECK(st[0] == now && st[1] == queued && st[2] == tail - head && st[3] == taken);
        free(model);
        wombatvi_wrq_destroy_v1(q);
    }
}

/* Two retiring threads, one taking: every object released exactly once. */
enum { PER_THREAD = 200000 };
static wombatvi_retire_queue *shared;
static volatile uint64_t shared_finished;
static int stuck;

static void *retirer(void *arg) {
    uintptr_t base = (uintptr_t)arg;
    /* Half the objects on one shard, then the thread leaves it and takes
     * one again (its own back, or another left one): adoption under load. */
    wombatvi_retire_shard *s = wombatvi_wrq_shard_v1(shared);
    for (uintptr_t i = 0; i < PER_THREAD; ++i) {
        if (i == PER_THREAD / 2) {
            wombatvi_wrq_shard_leave_v1(s);
            s = wombatvi_wrq_shard_v1(shared);
        }
        wrq_object o = obj(base + i);
        uint64_t f = __atomic_load_n(&shared_finished, __ATOMIC_ACQUIRE);
        int32_t got = wombatvi_wrq_retire_v1(s, 0, f + 1 + i % 3, f, 0, &o, 1);
        if (got == WRQ_NOW) {
            release(o.object);
        }
    }
    wombatvi_wrq_shard_leave_v1(s);
    return NULL;
}

static void *taker(void *arg) {
    (void)arg;
    wrq_entry out[64];
    for (int round = 0; round < 200000; ++round) {
        uint64_t f = __atomic_add_fetch(&shared_finished, 1, __ATOMIC_ACQ_REL);
        for (;;) {
            uint32_t n = 0;
            int32_t got = wombatvi_wrq_take_due_v1(shared, 0, f, 0, out, 64, &n);
            for (uint32_t i = 0; i < n; ++i) {
                out[i].release(out[i].object);
            }
            if (got == WRQ_MORE && n == 0) {
                /* A queue that says more is due but gives nothing: a bug,
                 * not a reason to spin. */
                __atomic_add_fetch(&stuck, 1, __ATOMIC_RELAXED);
                return NULL;
            }
            if (got != WRQ_MORE) {
                break;
            }
        }
    }
    return NULL;
}

static void concurrent(void) {
    shared = wombatvi_wrq_create_v1(1);
    for (size_t i = 0; i < OBJECTS; ++i) {
        released[i] = 0;
    }
    pthread_t t[3];
    pthread_create(&t[0], NULL, retirer, (void *)(uintptr_t)0);
    pthread_create(&t[1], NULL, retirer, (void *)(uintptr_t)PER_THREAD);
    pthread_create(&t[2], NULL, taker, NULL);
    for (int i = 0; i < 3; ++i) {
        pthread_join(t[i], NULL);
    }
    wombatvi_wrq_destroy_v1(shared); /* releases what is still waiting */
    CHECK(stuck == 0);
    int wrong = 0;
    for (uintptr_t i = 0; i < 2 * PER_THREAD; ++i) {
        wrong += released[i] != 1;
    }
    CHECK(wrong == 0);
}

/* Batches across segment ends (one call of 9,000; 9,000 single calls), all
 * taken in order in small pieces; a left shard is adopted with its
 * waiting objects, and a second thread gets a shard of its own. */
static void segments_and_adoption(void) {
    enum { N = 9000 };
    wombatvi_retire_queue *q = wombatvi_wrq_create_v1(1);
    wombatvi_retire_shard *s = wombatvi_wrq_shard_v1(q);
    static wrq_object batch[N];
    for (uintptr_t i = 0; i < N; ++i) {
        batch[i] = obj(500000 + i);
    }
    CHECK(wombatvi_wrq_retire_v1(s, 0, 5, 0, 0, batch, N) == WRQ_OK);
    for (uintptr_t i = 0; i < N; ++i) {
        wrq_object o = obj(500000 + N + i);
        CHECK(wombatvi_wrq_retire_v1(s, 0, 6, 0, 0, &o, 1) == WRQ_OK);
    }
    wrq_entry out[700];
    uintptr_t next = 500000;
    int32_t got;
    do {
        uint32_t n = 0;
        got = wombatvi_wrq_take_due_v1(q, 0, 5, 0, out, 700, &n);
        for (uint32_t i = 0; i < n; ++i) {
            CHECK(out[i].object == (void *)next && out[i].value == 5);
            ++next;
        }
    } while (got == WRQ_MORE);
    CHECK(next == 500000 + N); /* the 6s wait */
    do {
        uint32_t n = 0;
        got = wombatvi_wrq_take_due_v1(q, 0, 6, 0, out, 700, &n);
        for (uint32_t i = 0; i < n; ++i) {
            CHECK(out[i].object == (void *)next && out[i].value == 6);
            ++next;
        }
    } while (got == WRQ_MORE);
    CHECK(next == 500000 + 2 * N);
    /* Leave with objects waiting; the next taker of a shard gets this one. */
    wrq_object w = obj(600000);
    CHECK(wombatvi_wrq_retire_v1(s, 0, 9, 0, 0, &w, 1) == WRQ_OK);
    wombatvi_wrq_shard_leave_v1(s);
    wombatvi_retire_shard *again = wombatvi_wrq_shard_v1(q);
    CHECK(again == s);
    wombatvi_retire_shard *other = wombatvi_wrq_shard_v1(q);
    CHECK(other != NULL && other != s);
    wrq_object w2 = obj(600001), w3 = obj(600002);
    CHECK(wombatvi_wrq_retire_v1(again, 0, 9, 0, 0, &w2, 1) == WRQ_OK);
    CHECK(wombatvi_wrq_retire_v1(other, 0, 9, 0, 0, &w3, 1) == WRQ_OK);
    uint32_t n = 0;
    CHECK(wombatvi_wrq_take_due_v1(q, 0, 9, 0, out, 700, &n) == WRQ_OK && n == 3);
    CHECK(out[0].object == (void *)600000 && out[1].object == (void *)600001 && out[2].object == (void *)600002);
    uint64_t st[4];
    wombatvi_wrq_stats_v1(q, st);
    CHECK(st[0] == 0 && st[1] == 2 * N + 3 && st[2] == 0 && st[3] == 2 * N + 3);
    wombatvi_wrq_destroy_v1(q);
}

int main(void) {
    hand_cases();
    segments_and_adoption();
    against_the_model();
    concurrent();
    if (failures) {
        fprintf(stderr, "retire_queue_check: %d failure(s)\n", failures);
        return 1;
    }
    puts("retire_queue_check: ok");
    return 0;
}
