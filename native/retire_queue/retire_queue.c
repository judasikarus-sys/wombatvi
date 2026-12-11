/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: deferred destruction by fence value (see the header).
 *
 * A shard holds, per timeline, a single-producer single-consumer queue of
 * segments of SEGMENT entries. The producer (the thread that holds the
 * shard) writes entries and publishes how many a segment holds with one
 * release store; a full segment is followed by a new one, linked with a
 * release store. The consumer (take_due, under the queue's lock) reads up
 * to what is published, and hands a segment it has read to the end back to
 * the producer on a lock-free spares stack (one CAS), so a steady state
 * allocates nothing. The producer never touches a segment it has left; the
 * consumer never touches one it has handed back.
 */
#include "retire_queue.h"

#include <stdatomic.h>
#include <stdlib.h>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
typedef SRWLOCK wrq_lock;
static void lock_init(wrq_lock *l) { InitializeSRWLock(l); }
static void lock_take(wrq_lock *l) { AcquireSRWLockExclusive(l); }
static void lock_give(wrq_lock *l) { ReleaseSRWLockExclusive(l); }
static void lock_end(wrq_lock *l) { (void)l; }
#else
#include <pthread.h>
typedef pthread_mutex_t wrq_lock;
static void lock_init(wrq_lock *l) { pthread_mutex_init(l, NULL); }
static void lock_take(wrq_lock *l) { pthread_mutex_lock(l); }
static void lock_give(wrq_lock *l) { pthread_mutex_unlock(l); }
static void lock_end(wrq_lock *l) { pthread_mutex_destroy(l); }
#endif

#define SEGMENT 4096u

typedef struct segment {
    wrq_entry at[SEGMENT];
    _Atomic uint32_t published;
    struct segment *_Atomic next;
} segment;

/* One timeline of one shard. */
typedef struct line {
    /* The producer's. */
    segment *tail;
    uint32_t tail_n;
    /* Set once by the producer (release), read by the consumer. */
    segment *_Atomic first;
    /* The consumer's. */
    segment *head;
    uint32_t head_n;
    /* Read segments handed back to the producer: a stack the consumer
     * pushes onto (CAS) and the producer empties whole (one exchange) into
     * its own free list, linked through `next`. */
    segment *_Atomic spares;
    segment *free_list; /* the producer's */
} line;

struct wombatvi_retire_shard {
    wombatvi_retire_queue *q;
    _Atomic int owned;
    /* Written by the producer only (relaxed stores), summed by stats. */
    _Atomic uint64_t now, queued;
    line lines[]; /* q->timelines */
};

struct wombatvi_retire_queue {
    wrq_lock lock;
    uint32_t timelines;
    wombatvi_retire_shard **shards;
    uint32_t shard_count, shard_room;
    uint64_t taken; /* under the lock */
};

wombatvi_retire_queue *wombatvi_wrq_create_v1(uint32_t timelines) {
    if (timelines == 0 || timelines > WRQ_TIMELINES_MOST) {
        return NULL;
    }
    wombatvi_retire_queue *q = calloc(1, sizeof *q);
    if (!q) {
        return NULL;
    }
    lock_init(&q->lock);
    q->timelines = timelines;
    return q;
}

static void release_line(line *l) {
    segment *s = l->head;
    uint32_t i = l->head_n;
    if (!s) {
        s = atomic_load_explicit(&l->first, memory_order_acquire);
        i = 0;
    }
    while (s) {
        uint32_t published = atomic_load_explicit(&s->published, memory_order_acquire);
        for (; i < published; ++i) {
            s->at[i].release(s->at[i].object);
        }
        segment *next = atomic_load_explicit(&s->next, memory_order_acquire);
        free(s);
        s = next;
        i = 0;
    }
    segment *lists[2] = {atomic_load_explicit(&l->spares, memory_order_acquire), l->free_list};
    for (int k = 0; k < 2; ++k) {
        for (segment *f = lists[k]; f;) {
            segment *next = atomic_load_explicit(&f->next, memory_order_relaxed);
            free(f);
            f = next;
        }
    }
}

void wombatvi_wrq_destroy_v1(wombatvi_retire_queue *q) {
    if (!q) {
        return;
    }
    for (uint32_t k = 0; k < q->shard_count; ++k) {
        wombatvi_retire_shard *s = q->shards[k];
        for (uint32_t t = 0; t < q->timelines; ++t) {
            release_line(&s->lines[t]);
        }
        free(s);
    }
    free(q->shards);
    lock_end(&q->lock);
    free(q);
}

wombatvi_retire_shard *wombatvi_wrq_shard_v1(wombatvi_retire_queue *q) {
    if (!q) {
        return NULL;
    }
    lock_take(&q->lock);
    for (uint32_t k = 0; k < q->shard_count; ++k) {
        int idle = 0;
        if (atomic_compare_exchange_strong_explicit(&q->shards[k]->owned, &idle, 1, memory_order_acq_rel,
                                                    memory_order_relaxed)) {
            wombatvi_retire_shard *s = q->shards[k];
            lock_give(&q->lock);
            return s;
        }
    }
    if (q->shard_count == q->shard_room) {
        uint32_t room = q->shard_room ? q->shard_room * 2 : 16;
        wombatvi_retire_shard **shards = realloc(q->shards, room * sizeof *shards);
        if (!shards) {
            lock_give(&q->lock);
            return NULL;
        }
        q->shards = shards;
        q->shard_room = room;
    }
    wombatvi_retire_shard *s = calloc(1, sizeof *s + q->timelines * sizeof(line));
    if (!s) {
        lock_give(&q->lock);
        return NULL;
    }
    s->q = q;
    atomic_store_explicit(&s->owned, 1, memory_order_relaxed);
    q->shards[q->shard_count++] = s;
    lock_give(&q->lock);
    return s;
}

void wombatvi_wrq_shard_leave_v1(wombatvi_retire_shard *s) {
    if (s) {
        atomic_store_explicit(&s->owned, 0, memory_order_release);
    }
}

/* A segment for the producer: a read one handed back, or a new one; NULL
 * on no memory. */
static segment *fresh(line *l) {
    if (!l->free_list) {
        l->free_list = atomic_exchange_explicit(&l->spares, NULL, memory_order_acquire);
    }
    segment *s = l->free_list;
    if (s) {
        l->free_list = atomic_load_explicit(&s->next, memory_order_relaxed);
    } else {
        s = malloc(sizeof *s);
        if (!s) {
            return NULL;
        }
    }
    atomic_store_explicit(&s->published, 0, memory_order_relaxed);
    atomic_store_explicit(&s->next, NULL, memory_order_relaxed);
    return s;
}

int32_t wombatvi_wrq_retire_v1(wombatvi_retire_shard *s, uint32_t timeline, uint64_t started,
                               uint64_t finished, uint64_t lag, const wrq_object *objects, uint32_t count) {
    if (!s || timeline >= s->q->timelines || (count && !objects)) {
        return WRQ_INVALID;
    }
    for (uint32_t i = 0; i < count; ++i) {
        if (!objects[i].release) {
            return WRQ_INVALID;
        }
    }
    if (lag == 0 && started <= finished) {
        atomic_store_explicit(&s->now, atomic_load_explicit(&s->now, memory_order_relaxed) + count,
                              memory_order_relaxed);
        return WRQ_NOW;
    }
    if (count == 0) {
        return WRQ_OK;
    }
    line *l = &s->lines[timeline];
    /* Every segment the batch needs, before anything is published. */
    uint32_t room = l->tail ? SEGMENT - l->tail_n : 0;
    segment *chain = NULL, *chain_end = NULL;
    if (count > room) {
        uint64_t more = ((uint64_t)count - room + SEGMENT - 1) / SEGMENT;
        for (uint64_t k = 0; k < more; ++k) {
            segment *n = fresh(l);
            if (!n) {
                while (chain) {
                    segment *next = atomic_load_explicit(&chain->next, memory_order_relaxed);
                    free(chain);
                    chain = next;
                }
                return WRQ_CAPACITY;
            }
            if (chain_end) {
                atomic_store_explicit(&chain_end->next, n, memory_order_relaxed);
            } else {
                chain = n;
            }
            chain_end = n;
        }
    }
    uint32_t i = 0;
    for (;;) {
        segment *t = l->tail;
        if (t && l->tail_n < SEGMENT) {
            uint32_t n = l->tail_n;
            while (i < count && n < SEGMENT) {
                t->at[n].value = started;
                t->at[n].object = objects[i].object;
                t->at[n].release = objects[i].release;
                ++n;
                ++i;
            }
            l->tail_n = n;
            atomic_store_explicit(&t->published, n, memory_order_release);
        }
        if (i == count) {
            break;
        }
        /* The next segment of the chain, linked as the producer reaches it. */
        segment *n = chain;
        chain = atomic_load_explicit(&n->next, memory_order_relaxed);
        atomic_store_explicit(&n->next, NULL, memory_order_relaxed);
        if (t) {
            atomic_store_explicit(&t->next, n, memory_order_release);
        } else {
            atomic_store_explicit(&l->first, n, memory_order_release);
        }
        l->tail = n;
        l->tail_n = 0;
    }
    atomic_store_explicit(&s->queued, atomic_load_explicit(&s->queued, memory_order_relaxed) + count,
                          memory_order_relaxed);
    return WRQ_OK;
}

/* Hands a segment the consumer has read to the end back to the producer. */
static void hand_back(line *l, segment *s) {
    segment *top = atomic_load_explicit(&l->spares, memory_order_relaxed);
    do {
        atomic_store_explicit(&s->next, top, memory_order_relaxed);
    } while (!atomic_compare_exchange_weak_explicit(&l->spares, &top, s, memory_order_release,
                                                    memory_order_relaxed));
}

/* Moves the due entries of `l` into out[*n..capacity): runs of a segment at
 * a time (`published` read once a segment). 1 if `out` filled while the
 * next entry was due. */
static int take_line(line *l, uint64_t due, wrq_entry *out, uint32_t capacity, uint32_t *n) {
    for (;;) {
        if (!l->head) {
            l->head = atomic_load_explicit(&l->first, memory_order_acquire);
            l->head_n = 0;
            if (!l->head) {
                return 0;
            }
        }
        segment *s = l->head;
        if (l->head_n == SEGMENT) {
            segment *next = atomic_load_explicit(&s->next, memory_order_acquire);
            if (!next) {
                return 0;
            }
            l->head = next;
            l->head_n = 0;
            hand_back(l, s);
            continue;
        }
        uint32_t published = atomic_load_explicit(&s->published, memory_order_acquire);
        uint32_t i = l->head_n, k = *n;
        while (i < published && k < capacity && s->at[i].value <= due) {
            out[k++] = s->at[i++];
        }
        *n = k;
        l->head_n = i;
        if (i < published) {
            /* Stopped at a waiting entry, or `out` is full. */
            return k == capacity && s->at[i].value <= due;
        }
        if (i < SEGMENT) {
            return 0; /* read all that is published */
        }
        /* Read to the end: on to the next segment, if there is one. */
        if (k == capacity) {
            segment *next = atomic_load_explicit(&s->next, memory_order_acquire);
            if (!next) {
                return 0;
            }
            uint32_t p = atomic_load_explicit(&next->published, memory_order_acquire);
            return p > 0 && next->at[0].value <= due;
        }
    }
}

int32_t wombatvi_wrq_take_due_v1(wombatvi_retire_queue *q, uint32_t timeline, uint64_t finished,
                                 uint64_t lag, wrq_entry *out, uint32_t capacity, uint32_t *count) {
    if (!q || timeline >= q->timelines || !count || (capacity && !out)) {
        return WRQ_INVALID;
    }
    uint64_t due = finished > lag ? finished - lag : 0;
    uint32_t n = 0;
    int more = 0;
    lock_take(&q->lock);
    for (uint32_t k = 0; k < q->shard_count && !more; ++k) {
        more = take_line(&q->shards[k]->lines[timeline], due, out, capacity, &n);
    }
    q->taken += n;
    lock_give(&q->lock);
    *count = n;
    return more ? WRQ_MORE : WRQ_OK;
}

void wombatvi_wrq_stats_v1(wombatvi_retire_queue *q, uint64_t out[4]) {
    if (!q || !out) {
        return;
    }
    lock_take(&q->lock);
    uint64_t now = 0, queued = 0;
    for (uint32_t k = 0; k < q->shard_count; ++k) {
        now += atomic_load_explicit(&q->shards[k]->now, memory_order_relaxed);
        queued += atomic_load_explicit(&q->shards[k]->queued, memory_order_relaxed);
    }
    out[0] = now;
    out[1] = queued;
    out[2] = queued > q->taken ? queued - q->taken : 0;
    out[3] = q->taken;
    lock_give(&q->lock);
}
