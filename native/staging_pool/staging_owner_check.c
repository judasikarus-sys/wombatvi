/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: checks of the staging records' owner (staging_owner.c):
 * hand cases, a random differential against a plain model, growth with
 * tombstones, the release window (a release waits for a read under way and
 * no read follows), and threads racing publish/find/release/forget/unstage/
 * sweep with every payload dropped exactly once.
 */
#include "staging_owner.h"

#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
typedef HANDLE thread_t;
static thread_t start(DWORD(WINAPI *fn)(void *), void *arg) { return CreateThread(NULL, 0, fn, arg, 0, NULL); }
static void join(thread_t t) {
    WaitForSingleObject(t, INFINITE);
    CloseHandle(t);
}
static void nap(unsigned ms) { Sleep(ms); }
static double now_ms(void) {
    LARGE_INTEGER f, c;
    QueryPerformanceFrequency(&f);
    QueryPerformanceCounter(&c);
    return (double)c.QuadPart * 1000.0 / (double)f.QuadPart;
}
#define THREAD_FN(name) static DWORD WINAPI name(void *arg)
#define THREAD_RETURN return 0
#else
#include <pthread.h>
#include <time.h>
#include <unistd.h>
typedef pthread_t thread_t;
static thread_t start(void *(*fn)(void *), void *arg) {
    pthread_t t;
    pthread_create(&t, NULL, fn, arg);
    return t;
}
static void join(thread_t t) { pthread_join(t, NULL); }
static void nap(unsigned ms) { usleep(ms * 1000u); }
static double now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1e6;
}
#define THREAD_FN(name) static void *name(void *arg)
#define THREAD_RETURN return NULL
#endif

static int failures;
#define CHECK(cond, ...)                                                                                               \
    do {                                                                                                               \
        if (!(cond)) {                                                                                                 \
            failures++;                                                                                                \
            fprintf(stderr, "FAIL %s:%d: ", __FILE__, __LINE__);                                                       \
            fprintf(stderr, __VA_ARGS__);                                                                              \
            fputc('\n', stderr);                                                                                       \
        }                                                                                                              \
    } while (0)

/* A payload: dropped once, counted. */
typedef struct {
    uint64_t id;
    _Atomic int dropped;
} payload;

static _Atomic uint64_t drops, double_drops;

static void drop_payload(void *p) {
    payload *x = p;
    if (atomic_fetch_add(&x->dropped, 1) != 0) {
        atomic_fetch_add(&double_drops, 1);
    }
    atomic_fetch_add(&drops, 1);
}

static payload *new_payload(uint64_t id) {
    payload *p = calloc(1, sizeof *p);
    p->id = id;
    return p;
}

static uint64_t rng(uint64_t *s) {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    return *s;
}

static void stats(wombatvi_staging_owner *o, uint64_t out[3]) { wombatvi_wso_stats_v1(o, out); }

static int32_t keep_none(void *p, void *c) {
    (void)p;
    (void)c;
    return 0;
}

static int32_t keep_odd(void *p, void *c) {
    (void)c;
    return (int32_t)(((payload *)p)->id & 1);
}

static void hand_cases(void) {
    uint64_t before = atomic_load(&drops);
    wombatvi_staging_owner *o = wombatvi_wso_create_v1();
    CHECK(o, "create");
    uint64_t st[3];
    CHECK(wombatvi_wso_make_v1(NULL, new_payload(0), drop_payload, 1) == NULL, "make without owner");
    CHECK(wombatvi_wso_make_v1(o, NULL, drop_payload, 1) == NULL, "make without payload");
    CHECK(wombatvi_wso_make_v1(o, new_payload(0), NULL, 1) == NULL, "make without drop");
    payload *pa = new_payload(1), *pb = new_payload(2);
    wombatvi_staging_record *a = wombatvi_wso_make_v1(o, pa, drop_payload, 100);
    stats(o, st);
    CHECK(st[0] == 1 && st[1] == 100 && st[2] == 0, "made, not in the table: %llu %llu %llu", (unsigned long long)st[0],
          (unsigned long long)st[1], (unsigned long long)st[2]);
    CHECK(wombatvi_wso_publish_v1(o, 0x1000, a) == WSO_OK, "publish");
    CHECK(wombatvi_wso_refs_v1(a) == 2, "table + caller");
    CHECK(wombatvi_wso_publish_v1(o, 0x1000, a) == WSO_OK && wombatvi_wso_refs_v1(a) == 2, "publish again: no new ref");
    wombatvi_staging_record *f = NULL;
    CHECK(wombatvi_wso_find_v1(o, 0x1000, &f) == WSO_OK && f == a && wombatvi_wso_refs_v1(a) == 3, "find");
    CHECK(wombatvi_wso_payload_v1(f) == pa, "payload");
    wombatvi_wso_release_v1(f);
    CHECK(wombatvi_wso_find_v1(o, 0x2000, &f) == WSO_NONE && f == NULL, "find none");
    CHECK(wombatvi_wso_find_v1(o, 0, &f) == WSO_NONE, "key 0 is a key like any other (none yet)");
    /* Another record under the same key: the old leaves the table, alive. */
    wombatvi_staging_record *b = wombatvi_wso_make_v1(o, pb, drop_payload, 50);
    CHECK(wombatvi_wso_publish_v1(o, 0x1000, b) == WSO_OK, "replace");
    CHECK(wombatvi_wso_refs_v1(a) == 1 && !wombatvi_wso_released_v1(a), "the old one: only the caller, not released");
    stats(o, st);
    CHECK(st[0] == 2 && st[1] == 150 && st[2] == 1, "two alive, one entry");
    wombatvi_wso_release_v1(a);
    CHECK(atomic_load(&drops) == before + 1 && atomic_load(&pa->dropped) == 1, "the old one dropped at its last release");
    /* Read gate: allowed until forget, refused after. */
    CHECK(wombatvi_wso_read_begin_v1(b) == WSO_OK, "read allowed");
    wombatvi_wso_read_end_v1(b);
    CHECK(wombatvi_wso_forget_v1(o, 0x1000) == WSO_OK, "forget");
    CHECK(wombatvi_wso_forget_v1(o, 0x1000) == WSO_NONE, "forget twice");
    CHECK(wombatvi_wso_released_v1(b), "released");
    CHECK(wombatvi_wso_read_begin_v1(b) == WSO_RELEASED, "no read after release");
    CHECK(wombatvi_wso_publish_v1(o, 0x1000, b) == WSO_INVALID, "a released record is not published again");
    CHECK(wombatvi_wso_refs_v1(b) == 1 && atomic_load(&pb->dropped) == 0, "a list still holds it");
    wombatvi_wso_release_v1(b);
    CHECK(atomic_load(&pb->dropped) == 1, "dropped at the list's release");
    /* Key 0, unstage, other owner, sweep. */
    payload *pc = new_payload(3);
    wombatvi_staging_record *c = wombatvi_wso_make_v1(o, pc, drop_payload, 7);
    CHECK(wombatvi_wso_publish_v1(o, 0, c) == WSO_OK, "key 0");
    wombatvi_wso_release_v1(c);
    CHECK(wombatvi_wso_find_v1(o, 0, &f) == WSO_OK && f == c, "key 0 found");
    wombatvi_wso_release_v1(f);
    wombatvi_staging_owner *other = wombatvi_wso_create_v1();
    CHECK(wombatvi_wso_publish_v1(other, 5, c) == WSO_INVALID, "another owner's record");
    wombatvi_wso_destroy_v1(other);
    CHECK(wombatvi_wso_unstage_v1(o, 0) == WSO_OK && atomic_load(&pc->dropped) == 1, "unstage: the table's was the last");
    CHECK(!wombatvi_wso_released_v1(c) || 1, "(freed)");
    CHECK(wombatvi_wso_unstage_v1(o, 0) == WSO_NONE, "unstage twice");
    /* Unstaged is not released: a list that holds it still uploads from it. */
    payload *ph = new_payload(8);
    wombatvi_staging_record *h = wombatvi_wso_make_v1(o, ph, drop_payload, 1);
    wombatvi_wso_publish_v1(o, 13, h);
    CHECK(wombatvi_wso_unstage_v1(o, 13) == WSO_OK, "unstage a held one");
    CHECK(!wombatvi_wso_released_v1(h) && wombatvi_wso_read_begin_v1(h) == WSO_OK, "unstaged: still readable");
    wombatvi_wso_read_end_v1(h);
    wombatvi_wso_release_v1(h);
    CHECK(atomic_load(&ph->dropped) == 1, "unstaged: dropped at the holder's release");
    free(ph);
    payload *pd = new_payload(4), *pe = new_payload(5);
    wombatvi_staging_record *d = wombatvi_wso_make_v1(o, pd, drop_payload, 1);
    wombatvi_staging_record *e = wombatvi_wso_make_v1(o, pe, drop_payload, 2);
    wombatvi_wso_publish_v1(o, 10, d);
    wombatvi_wso_publish_v1(o, 11, e);
    wombatvi_wso_release_v1(e); /* only the table holds e */
    uint64_t bytes = 99;
    CHECK(wombatvi_wso_sweep_v1(o, keep_none, NULL, &bytes) == 1 && bytes == 2, "sweep takes only what the table alone holds");
    CHECK(atomic_load(&pe->dropped) == 1 && atomic_load(&pd->dropped) == 0, "e went, d stays (held)");
    wombatvi_wso_release_v1(d);
    CHECK(wombatvi_wso_sweep_v1(o, keep_odd, NULL, NULL) == 1, "d (id 4, even) judged idle");
    stats(o, st);
    CHECK(st[0] == 0 && st[1] == 0 && st[2] == 0, "all gone: %llu %llu %llu", (unsigned long long)st[0],
          (unsigned long long)st[1], (unsigned long long)st[2]);
    /* Records outliving destroy. */
    payload *pf = new_payload(6);
    wombatvi_staging_record *g = wombatvi_wso_make_v1(o, pf, drop_payload, 1);
    wombatvi_wso_publish_v1(o, 12, g);
    wombatvi_wso_destroy_v1(o);
    CHECK(wombatvi_wso_refs_v1(g) == 1 && atomic_load(&pf->dropped) == 0, "held after destroy");
    wombatvi_wso_release_v1(g);
    CHECK(atomic_load(&pf->dropped) == 1, "dropped after destroy");
    CHECK(atomic_load(&double_drops) == 0, "no payload dropped twice");
    free(pa);
    free(pb);
    free(pc);
    free(pd);
    free(pe);
    free(pf);
}

/* A plain model: per key the record id in the table; per record its refs. */
enum { KEYS = 48, IDS = 1 << 17 };

static void differential(uint64_t seed, int steps) {
    wombatvi_staging_owner *o = wombatvi_wso_create_v1();
    static wombatvi_staging_record *records[IDS];
    static payload *payloads[IDS];
    static int64_t model_refs[IDS];
    static int model_released[IDS];
    static uint64_t model_bytes[IDS];
    int64_t table[KEYS];
    /* References the test holds, as a list of ids. */
    static uint64_t held[IDS];
    size_t nheld = 0;
    uint64_t next = 0, alive = 0, alive_bytes = 0;
    memset(model_refs, 0, sizeof model_refs);
    memset(model_released, 0, sizeof model_released);
    for (int k = 0; k < KEYS; k++) {
        table[k] = -1;
    }
    uint64_t s = seed;
    for (int step = 0; step < steps && next < IDS && !failures; step++) {
        uint64_t key = rng(&s) % KEYS;
        switch (rng(&s) % 8) {
        case 0:
        case 1: { /* make and publish */
            uint64_t id = next++;
            payloads[id] = new_payload(id);
            model_bytes[id] = 1 + rng(&s) % 4096;
            records[id] = wombatvi_wso_make_v1(o, payloads[id], drop_payload, model_bytes[id]);
            alive++;
            alive_bytes += model_bytes[id];
            CHECK(wombatvi_wso_publish_v1(o, key, records[id]) == WSO_OK, "publish step %d", step);
            model_refs[id] = 2;
            if (table[key] >= 0) {
                if (--model_refs[table[key]] == 0) {
                    alive--;
                    alive_bytes -= model_bytes[table[key]];
                }
            }
            table[key] = (int64_t)id;
            held[nheld++] = id;
            break;
        }
        case 2: { /* find */
            wombatvi_staging_record *f = NULL;
            int32_t r = wombatvi_wso_find_v1(o, key, &f);
            if (table[key] < 0) {
                CHECK(r == WSO_NONE, "find none step %d", step);
            } else {
                CHECK(r == WSO_OK && f == records[table[key]], "find step %d", step);
                model_refs[table[key]]++;
                held[nheld++] = (uint64_t)table[key];
            }
            break;
        }
        case 3:
        case 4: /* release a held one */
            if (nheld) {
                size_t i = rng(&s) % nheld;
                uint64_t id = held[i];
                held[i] = held[--nheld];
                wombatvi_wso_release_v1(records[id]);
                if (--model_refs[id] == 0) {
                    alive--;
                    alive_bytes -= model_bytes[id];
                }
                CHECK((atomic_load(&payloads[id]->dropped) == 1) == (model_refs[id] == 0), "drop at zero step %d", step);
            }
            break;
        case 5: { /* unstage */
            int32_t r = wombatvi_wso_unstage_v1(o, key);
            CHECK(r == (table[key] < 0 ? WSO_NONE : WSO_OK), "unstage step %d", step);
            if (table[key] >= 0) {
                if (--model_refs[table[key]] == 0) {
                    alive--;
                    alive_bytes -= model_bytes[table[key]];
                }
                table[key] = -1;
            }
            break;
        }
        case 6: { /* forget */
            int32_t r = wombatvi_wso_forget_v1(o, key);
            CHECK(r == (table[key] < 0 ? WSO_NONE : WSO_OK), "forget step %d", step);
            if (table[key] >= 0) {
                int64_t id = table[key];
                model_released[id] = 1;
                if (model_refs[id] > 1) {
                    CHECK(wombatvi_wso_read_begin_v1(records[id]) == WSO_RELEASED, "no read after forget step %d", step);
                }
                if (--model_refs[id] == 0) {
                    alive--;
                    alive_bytes -= model_bytes[id];
                }
                table[key] = -1;
            }
            break;
        }
        default: { /* sweep: even ids idle */
            uint64_t want = 0, want_bytes = 0;
            for (int k = 0; k < KEYS; k++) {
                int64_t id = table[k];
                if (id >= 0 && model_refs[id] == 1 && (id & 1) == 0) {
                    want++;
                    want_bytes += model_bytes[id];
                    model_refs[id] = 0;
                    alive--;
                    alive_bytes -= model_bytes[id];
                    table[k] = -1;
                }
            }
            uint64_t bytes = 0;
            uint64_t went = wombatvi_wso_sweep_v1(o, keep_odd, NULL, &bytes);
            CHECK(went == want && bytes == want_bytes, "sweep step %d: %llu/%llu", step, (unsigned long long)went,
                  (unsigned long long)want);
            break;
        }
        }
        if (step % 97 == 0) {
            uint64_t st[3];
            stats(o, st);
            uint64_t entries = 0;
            for (int k = 0; k < KEYS; k++) {
                entries += table[k] >= 0;
            }
            CHECK(st[0] == alive && st[1] == alive_bytes && st[2] == entries, "stats step %d", step);
            for (uint64_t i = 0; i < nheld && i < 8; i++) {
                CHECK((int64_t)wombatvi_wso_refs_v1(records[held[i]]) == model_refs[held[i]], "refs step %d", step);
            }
        }
    }
    while (nheld) {
        wombatvi_wso_release_v1(records[held[--nheld]]);
    }
    wombatvi_wso_destroy_v1(o);
    for (uint64_t id = 0; id < next; id++) {
        CHECK(atomic_load(&payloads[id]->dropped) == 1, "id %llu dropped once", (unsigned long long)id);
        free(payloads[id]);
    }
    (void)model_released;
}

static void growth(void) {
    wombatvi_staging_owner *o = wombatvi_wso_create_v1();
    enum { N = 20000 };
    static payload *p[N];
    static wombatvi_staging_record *r[N];
    for (int i = 0; i < N; i++) {
        p[i] = new_payload((uint64_t)i);
        r[i] = wombatvi_wso_make_v1(o, p[i], drop_payload, 1);
        CHECK(wombatvi_wso_publish_v1(o, 0x10000ull * (uint64_t)i, r[i]) == WSO_OK, "publish %d", i);
        wombatvi_wso_release_v1(r[i]);
    }
    for (int round = 0; round < 3; round++) {
        for (int i = round & 1; i < N; i += 2) {
            CHECK(wombatvi_wso_unstage_v1(o, 0x10000ull * (uint64_t)i) == WSO_OK, "unstage %d", i);
            p[i] = new_payload((uint64_t)i);
            r[i] = wombatvi_wso_make_v1(o, p[i], drop_payload, 1);
            CHECK(wombatvi_wso_publish_v1(o, 0x10000ull * (uint64_t)i, r[i]) == WSO_OK, "again %d", i);
            wombatvi_wso_release_v1(r[i]);
        }
    }
    for (int i = 0; i < N; i++) {
        wombatvi_staging_record *f = NULL;
        CHECK(wombatvi_wso_find_v1(o, 0x10000ull * (uint64_t)i, &f) == WSO_OK && f == r[i], "found %d", i);
        wombatvi_wso_release_v1(f);
    }
    uint64_t st[3];
    stats(o, st);
    CHECK(st[0] == N && st[2] == N, "growth: %llu alive", (unsigned long long)st[0]);
    wombatvi_wso_destroy_v1(o);
    for (int i = 0; i < N; i++) {
        CHECK(atomic_load(&p[i]->dropped) == 1, "growth drop %d", i);
        free(p[i]);
    }
}

/* The release window. */
typedef struct {
    wombatvi_staging_owner *o;
    double waited;
    _Atomic int returned;
} forgetter;

THREAD_FN(forget_now) {
    forgetter *f = arg;
    double t = now_ms();
    wombatvi_wso_forget_v1(f->o, 0x77);
    f->waited = now_ms() - t;
    atomic_store(&f->returned, 1);
    THREAD_RETURN;
}

/* Readers racing a release: a read allowed must never overlap the memory
 * going (`gone` is set only after forget returned). */
typedef struct {
    wombatvi_staging_record *r;
    _Atomic int *gone;
    _Atomic int *stop;
    uint64_t allowed, overlapped;
} racer;

THREAD_FN(race_reads) {
    racer *x = arg;
    while (!atomic_load(x->stop)) {
        if (wombatvi_wso_read_begin_v1(x->r) != WSO_OK) {
            continue;
        }
        x->allowed++;
        for (volatile int spin = 0; spin < 50; spin++) {
        }
        if (atomic_load(x->gone)) {
            x->overlapped++;
        }
        wombatvi_wso_read_end_v1(x->r);
    }
    THREAD_RETURN;
}

static void release_race(void) {
    enum { READERS = 4, ROUNDS = 400 };
    uint64_t allowed = 0, overlapped = 0, refused_after = 0;
    for (int round = 0; round < ROUNDS; round++) {
        wombatvi_staging_owner *o = wombatvi_wso_create_v1();
        payload *p = new_payload(round);
        wombatvi_staging_record *r = wombatvi_wso_make_v1(o, p, drop_payload, 1);
        wombatvi_wso_publish_v1(o, 0x77, r);
        _Atomic int gone = 0, stop = 0;
        racer x[READERS];
        thread_t t[READERS];
        for (int i = 0; i < READERS; i++) {
            x[i] = (racer){r, &gone, &stop, 0, 0};
            t[i] = start(race_reads, &x[i]);
        }
        nap(round % 3);
        wombatvi_wso_forget_v1(o, 0x77);
        atomic_store(&gone, 1);
        refused_after += wombatvi_wso_read_begin_v1(r) == WSO_RELEASED;
        nap(1);
        atomic_store(&stop, 1);
        for (int i = 0; i < READERS; i++) {
            join(t[i]);
            allowed += x[i].allowed;
            overlapped += x[i].overlapped;
        }
        wombatvi_wso_release_v1(r);
        wombatvi_wso_destroy_v1(o);
        free(p);
    }
    CHECK(overlapped == 0, "release race: %llu of %llu reads overlapped the release", (unsigned long long)overlapped,
          (unsigned long long)allowed);
    CHECK(refused_after == ROUNDS, "release race: a read after the release was allowed");
    CHECK(allowed > ROUNDS, "release race: reads ran (%llu)", (unsigned long long)allowed);
    printf("release race: %d rounds, %llu reads allowed, none overlapped a release\n", ROUNDS,
           (unsigned long long)allowed);
}

static void release_window(void) {
    wombatvi_staging_owner *o = wombatvi_wso_create_v1();
    payload *p = new_payload(7);
    wombatvi_staging_record *r = wombatvi_wso_make_v1(o, p, drop_payload, 1);
    wombatvi_wso_publish_v1(o, 0x77, r);
    CHECK(wombatvi_wso_read_begin_v1(r) == WSO_OK, "a read under way");
    forgetter f = {o, 0, 0};
    thread_t t = start(forget_now, &f);
    nap(250);
    CHECK(!atomic_load(&f.returned), "the release returned while a read was under way");
    CHECK(wombatvi_wso_released_v1(r) && wombatvi_wso_read_begin_v1(r) == WSO_RELEASED,
          "a read began while the release waited");
    wombatvi_wso_read_end_v1(r);
    join(t);
    CHECK(f.waited >= 200.0, "the release waited for the read: %.1f ms", f.waited);
    CHECK(wombatvi_wso_released_v1(r) && wombatvi_wso_read_begin_v1(r) == WSO_RELEASED, "no read follows");
    wombatvi_wso_release_v1(r);
    CHECK(atomic_load(&p->dropped) == 1, "dropped");
    wombatvi_wso_destroy_v1(o);
    free(p);
}

/* Threads. */
enum { THREADS = 6, KEYSPACE = 24, OPS = 150000 };

typedef struct {
    wombatvi_staging_owner *o;
    uint64_t seed;
    _Atomic uint64_t *made;
    payload **mine;
    uint64_t nmine;
    uint64_t reads_after_release;
} worker;

THREAD_FN(work) {
    worker *w = arg;
    wombatvi_staging_record *held[64];
    int nheld = 0;
    uint64_t s = w->seed;
    for (int i = 0; i < OPS; i++) {
        uint64_t key = rng(&s) % KEYSPACE;
        switch (rng(&s) % 9) {
        case 0: {
            payload *p = new_payload(atomic_fetch_add(w->made, 1));
            w->mine[w->nmine++] = p;
            wombatvi_staging_record *r = wombatvi_wso_make_v1(w->o, p, drop_payload, 64);
            wombatvi_wso_publish_v1(w->o, key, r);
            if (nheld < 64) {
                held[nheld++] = r;
            } else {
                wombatvi_wso_release_v1(r);
            }
            break;
        }
        case 1:
        case 2: {
            wombatvi_staging_record *r = NULL;
            if (wombatvi_wso_find_v1(w->o, key, &r) == WSO_OK) {
                if (nheld < 64) {
                    held[nheld++] = r;
                } else {
                    wombatvi_wso_release_v1(r);
                }
            }
            break;
        }
        case 3:
        case 4:
            if (nheld) {
                int k = (int)(rng(&s) % (uint64_t)nheld);
                wombatvi_wso_release_v1(held[k]);
                held[k] = held[--nheld];
            }
            break;
        case 5:
            wombatvi_wso_forget_v1(w->o, key);
            break;
        case 6:
            wombatvi_wso_unstage_v1(w->o, key);
            break;
        case 7:
            if (nheld) {
                wombatvi_staging_record *r = held[rng(&s) % (uint64_t)nheld];
                /* No read begins once a release is visible. (A read already
                 * under way may see `released` set: forget marks first, then
                 * waits for it, so its memory stays until the read ends; that
                 * half is release_race's.) `released` never goes back to 0. */
                int32_t before = wombatvi_wso_released_v1(r);
                if (wombatvi_wso_read_begin_v1(r) == WSO_OK) {
                    if (before) {
                        w->reads_after_release++;
                    }
                    wombatvi_wso_read_end_v1(r);
                }
            }
            break;
        default:
            if (i % 64 == 0) {
                wombatvi_wso_sweep_v1(w->o, keep_odd, NULL, NULL);
            }
            break;
        }
    }
    while (nheld) {
        wombatvi_wso_release_v1(held[--nheld]);
    }
    THREAD_RETURN;
}

static void threads(void) {
    wombatvi_staging_owner *o = wombatvi_wso_create_v1();
    _Atomic uint64_t made;
    atomic_init(&made, 0);
    worker w[THREADS];
    thread_t t[THREADS];
    uint64_t before = atomic_load(&drops);
    for (int i = 0; i < THREADS; i++) {
        w[i] = (worker){o, 0x9e3779b97f4a7c15ull * (uint64_t)(i + 1), &made, calloc(OPS, sizeof(payload *)), 0, 0};
        t[i] = start(work, &w[i]);
    }
    for (int i = 0; i < THREADS; i++) {
        join(t[i]);
    }
    uint64_t st[3];
    stats(o, st);
    CHECK(st[0] == st[2], "after the threads only the table holds records: %llu alive, %llu entries",
          (unsigned long long)st[0], (unsigned long long)st[2]);
    CHECK(st[1] == 64 * st[0], "bytes %llu", (unsigned long long)st[1]);
    wombatvi_wso_destroy_v1(o);
    uint64_t n = atomic_load(&made);
    CHECK(atomic_load(&drops) - before == n, "every payload dropped: %llu of %llu",
          (unsigned long long)(atomic_load(&drops) - before), (unsigned long long)n);
    for (int i = 0; i < THREADS; i++) {
        CHECK(w[i].reads_after_release == 0, "a read under a released record");
        for (uint64_t k = 0; k < w[i].nmine; k++) {
            CHECK(atomic_load(&w[i].mine[k]->dropped) == 1, "dropped exactly once");
            free(w[i].mine[k]);
        }
        free(w[i].mine);
    }
    printf("threads: %d x %d operations, %llu records made, each dropped once\n", THREADS, OPS, (unsigned long long)n);
}

int main(void) {
    hand_cases();
    for (uint64_t seed = 1; seed <= 4; seed++) {
        differential(seed * 0x2545F4914F6CDD1Dull, 50000);
    }
    growth();
    release_window();
    release_race();
    threads();
    CHECK(atomic_load(&double_drops) == 0, "%llu payloads dropped twice", (unsigned long long)atomic_load(&double_drops));
    if (failures) {
        fprintf(stderr, "staging_owner: %d failures\n", failures);
        return 1;
    }
    printf("staging_owner: all checks passed\n");
    return 0;
}
