/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: the staging records' owner (staging_owner.h).
 *
 * The table is open addressing with linear probing and tombstones, keyed by
 * the 64-bit resource address (any value, 0 included: occupancy is the
 * record pointer, not the key). It grows (and drops its tombstones) at 5/8
 * occupancy counting tombstones. One SRW lock (pthread rwlock elsewhere)
 * guards it; finds take it shared.
 *
 * A record's count holds the table's reference and every holder's. The
 * owner itself is counted by its records and by its creator, so records
 * may outlive destroy.
 */
#include "staging_owner.h"

#include <stdatomic.h>
#include <stdlib.h>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
typedef SRWLOCK wso_lock;
static void lock_init(wso_lock *l) { InitializeSRWLock(l); }
static void lock_write(wso_lock *l) { AcquireSRWLockExclusive(l); }
static void unlock_write(wso_lock *l) { ReleaseSRWLockExclusive(l); }
static void lock_read(wso_lock *l) { AcquireSRWLockShared(l); }
static void unlock_read(wso_lock *l) { ReleaseSRWLockShared(l); }
static void lock_end(wso_lock *l) { (void)l; }
static void pause_a_little(unsigned round) {
    if (round < 64) {
        YieldProcessor();
    } else if (round < 128) {
        SwitchToThread();
    } else {
        Sleep(1);
    }
}
#else
#include <pthread.h>
typedef pthread_rwlock_t wso_lock;
static void lock_init(wso_lock *l) { pthread_rwlock_init(l, NULL); }
static void lock_write(wso_lock *l) { pthread_rwlock_wrlock(l); }
static void unlock_write(wso_lock *l) { pthread_rwlock_unlock(l); }
static void lock_read(wso_lock *l) { pthread_rwlock_rdlock(l); }
static void unlock_read(wso_lock *l) { pthread_rwlock_unlock(l); }
static void lock_end(wso_lock *l) { pthread_rwlock_destroy(l); }
#include <sched.h>
#include <time.h>
static void pause_a_little(unsigned round) {
    if (round < 128) {
        sched_yield();
    } else {
        struct timespec t = {0, 1000000};
        nanosleep(&t, NULL);
    }
}
#endif

struct wombatvi_staging_record {
    wombatvi_staging_owner *owner;
    void *payload;
    wso_drop_fn drop;
    uint64_t bytes;
    _Atomic uint64_t refs;
    _Atomic int32_t released;
    /* Reads of the texture's memory under way. A read counts itself, then
     * looks at `released`; forget sets `released`, then waits for the count
     * to reach 0. Both sequentially consistent, so at least one of the two
     * sees the other: a read either is refused or is waited for. */
    _Atomic uint32_t readers;
};

typedef struct {
    uint64_t key;
    wombatvi_staging_record *record; /* NULL: empty; TOMB: was used */
} slot;

static wombatvi_staging_record tomb_record;
#define TOMB (&tomb_record)

struct wombatvi_staging_owner {
    wso_lock lock;
    slot *slots;
    uint64_t capacity; /* a power of two, or 0 */
    uint64_t used;     /* live entries */
    uint64_t tombs;
    /* The creator (until destroy) and each record alive. */
    _Atomic uint64_t refs;
    _Atomic uint64_t live;
    _Atomic uint64_t live_bytes;
};

static uint64_t hash(uint64_t key) {
    /* splitmix64's finaliser: addresses differ in their middle bits. */
    key ^= key >> 30;
    key *= 0xbf58476d1ce4e5b9ull;
    key ^= key >> 27;
    key *= 0x94d049bb133111ebull;
    key ^= key >> 31;
    return key;
}

static void owner_release(wombatvi_staging_owner *owner) {
    if (atomic_fetch_sub_explicit(&owner->refs, 1, memory_order_acq_rel) != 1) {
        return;
    }
    lock_end(&owner->lock);
    free(owner->slots);
    free(owner);
}

wombatvi_staging_owner *wombatvi_wso_create_v1(void) {
    wombatvi_staging_owner *owner = calloc(1, sizeof *owner);
    if (!owner) {
        return NULL;
    }
    lock_init(&owner->lock);
    atomic_init(&owner->refs, 1);
    atomic_init(&owner->live, 0);
    atomic_init(&owner->live_bytes, 0);
    return owner;
}

/* The slot holding `key`, or NULL. Under the lock. */
static slot *lookup(const wombatvi_staging_owner *owner, uint64_t key) {
    if (owner->capacity == 0) {
        return NULL;
    }
    uint64_t mask = owner->capacity - 1;
    for (uint64_t i = hash(key) & mask, n = 0; n < owner->capacity; i = (i + 1) & mask, n++) {
        slot *s = &owner->slots[i];
        if (s->record == NULL) {
            return NULL;
        }
        if (s->record != TOMB && s->key == key) {
            return s;
        }
    }
    return NULL;
}

/* Room for one more entry: grows (and rehashes away tombstones) at 5/8.
 * Under the write lock. 0 on no memory (nothing changed). */
static int room(wombatvi_staging_owner *owner) {
    if (owner->capacity != 0 && (owner->used + owner->tombs + 1) * 8 <= owner->capacity * 5) {
        return 1;
    }
    uint64_t capacity = owner->capacity ? owner->capacity : 64;
    while ((owner->used + 1) * 8 > capacity * 4) {
        capacity *= 2;
    }
    slot *slots = calloc(capacity, sizeof *slots);
    if (!slots) {
        return 0;
    }
    uint64_t mask = capacity - 1;
    for (uint64_t i = 0; i < owner->capacity; i++) {
        slot s = owner->slots[i];
        if (s.record == NULL || s.record == TOMB) {
            continue;
        }
        uint64_t j = hash(s.key) & mask;
        while (slots[j].record != NULL) {
            j = (j + 1) & mask;
        }
        slots[j] = s;
    }
    free(owner->slots);
    owner->slots = slots;
    owner->capacity = capacity;
    owner->tombs = 0;
    return 1;
}

/* Takes the entry of `s` out; returns its record (the table's reference is
 * now the caller's). Under the write lock. */
static wombatvi_staging_record *take(wombatvi_staging_owner *owner, slot *s) {
    wombatvi_staging_record *record = s->record;
    s->record = TOMB;
    owner->used--;
    owner->tombs++;
    return record;
}

wombatvi_staging_record *wombatvi_wso_make_v1(wombatvi_staging_owner *owner, void *payload, wso_drop_fn drop,
                                              uint64_t bytes) {
    if (!owner || !payload || !drop) {
        return NULL;
    }
    wombatvi_staging_record *record = calloc(1, sizeof *record);
    if (!record) {
        return NULL;
    }
    record->owner = owner;
    record->payload = payload;
    record->drop = drop;
    record->bytes = bytes;
    atomic_init(&record->refs, 1);
    atomic_init(&record->released, 0);
    atomic_init(&record->readers, 0);
    atomic_fetch_add_explicit(&owner->refs, 1, memory_order_relaxed);
    atomic_fetch_add_explicit(&owner->live, 1, memory_order_relaxed);
    atomic_fetch_add_explicit(&owner->live_bytes, bytes, memory_order_relaxed);
    return record;
}

int32_t wombatvi_wso_publish_v1(wombatvi_staging_owner *owner, uint64_t key, wombatvi_staging_record *record) {
    if (!owner || !record || record->owner != owner ||
        atomic_load_explicit(&record->released, memory_order_acquire)) {
        return WSO_INVALID;
    }
    wombatvi_staging_record *old = NULL;
    lock_write(&owner->lock);
    slot *s = lookup(owner, key);
    if (s) {
        if (s->record == record) {
            unlock_write(&owner->lock);
            return WSO_OK;
        }
        old = s->record;
        s->record = record;
    } else {
        if (!room(owner)) {
            unlock_write(&owner->lock);
            return WSO_CAPACITY;
        }
        uint64_t mask = owner->capacity - 1;
        uint64_t i = hash(key) & mask;
        while (owner->slots[i].record != NULL && owner->slots[i].record != TOMB) {
            i = (i + 1) & mask;
        }
        if (owner->slots[i].record == TOMB) {
            owner->tombs--;
        }
        owner->slots[i].key = key;
        owner->slots[i].record = record;
        owner->used++;
    }
    atomic_fetch_add_explicit(&record->refs, 1, memory_order_relaxed);
    unlock_write(&owner->lock);
    wombatvi_wso_release_v1(old);
    return WSO_OK;
}

int32_t wombatvi_wso_find_v1(wombatvi_staging_owner *owner, uint64_t key, wombatvi_staging_record **out) {
    if (out) {
        *out = NULL;
    }
    if (!owner || !out) {
        return WSO_INVALID;
    }
    lock_read(&owner->lock);
    slot *s = lookup(owner, key);
    if (s) {
        /* The table's reference keeps it alive until the lock is let go. */
        atomic_fetch_add_explicit(&s->record->refs, 1, memory_order_relaxed);
        *out = s->record;
    }
    unlock_read(&owner->lock);
    return *out ? WSO_OK : WSO_NONE;
}

int32_t wombatvi_wso_unstage_v1(wombatvi_staging_owner *owner, uint64_t key) {
    if (!owner) {
        return WSO_INVALID;
    }
    lock_write(&owner->lock);
    slot *s = lookup(owner, key);
    wombatvi_staging_record *gone = s ? take(owner, s) : NULL;
    unlock_write(&owner->lock);
    if (!gone) {
        return WSO_NONE;
    }
    wombatvi_wso_release_v1(gone);
    return WSO_OK;
}

int32_t wombatvi_wso_forget_v1(wombatvi_staging_owner *owner, uint64_t key) {
    if (!owner) {
        return WSO_INVALID;
    }
    lock_write(&owner->lock);
    slot *s = lookup(owner, key);
    wombatvi_staging_record *gone = s ? take(owner, s) : NULL;
    unlock_write(&owner->lock);
    if (!gone) {
        return WSO_NONE;
    }
    /* Outside the table lock: no read begins after this, and one under way
     * is waited for (reads are short; releases are rare). */
    atomic_store_explicit(&gone->released, 1, memory_order_seq_cst);
    for (unsigned round = 0; atomic_load_explicit(&gone->readers, memory_order_seq_cst) != 0; round++) {
        pause_a_little(round);
    }
    wombatvi_wso_release_v1(gone);
    return WSO_OK;
}

void wombatvi_wso_retain_v1(wombatvi_staging_record *record) {
    atomic_fetch_add_explicit(&record->refs, 1, memory_order_relaxed);
}

void wombatvi_wso_release_v1(wombatvi_staging_record *record) {
    if (!record || atomic_fetch_sub_explicit(&record->refs, 1, memory_order_acq_rel) != 1) {
        return;
    }
    wombatvi_staging_owner *owner = record->owner;
    record->drop(record->payload);
    atomic_fetch_sub_explicit(&owner->live, 1, memory_order_relaxed);
    atomic_fetch_sub_explicit(&owner->live_bytes, record->bytes, memory_order_relaxed);
    free(record);
    owner_release(owner);
}

void *wombatvi_wso_payload_v1(const wombatvi_staging_record *record) { return record->payload; }

uint64_t wombatvi_wso_refs_v1(const wombatvi_staging_record *record) {
    return atomic_load_explicit(&((wombatvi_staging_record *)record)->refs, memory_order_acquire);
}

int32_t wombatvi_wso_read_begin_v1(wombatvi_staging_record *record) {
    atomic_fetch_add_explicit(&record->readers, 1, memory_order_seq_cst);
    if (atomic_load_explicit(&record->released, memory_order_seq_cst)) {
        atomic_fetch_sub_explicit(&record->readers, 1, memory_order_release);
        return WSO_RELEASED;
    }
    return WSO_OK;
}

void wombatvi_wso_read_end_v1(wombatvi_staging_record *record) {
    atomic_fetch_sub_explicit(&record->readers, 1, memory_order_release);
}

int32_t wombatvi_wso_released_v1(const wombatvi_staging_record *record) {
    return atomic_load_explicit(&((wombatvi_staging_record *)record)->released, memory_order_acquire);
}

uint64_t wombatvi_wso_sweep_v1(wombatvi_staging_owner *owner, wso_keep_fn keep, void *context, uint64_t *bytes) {
    if (bytes) {
        *bytes = 0;
    }
    if (!owner || !keep) {
        return 0;
    }
    /* What goes, dropped after the lock (a chunk at a time). */
    enum { CHUNK = 256 };
    wombatvi_staging_record *gone[CHUNK];
    uint64_t went = 0, went_bytes = 0, from = 0;
    for (;;) {
        size_t n = 0;
        lock_write(&owner->lock);
        uint64_t i = from;
        for (; i < owner->capacity && n < CHUNK; i++) {
            slot *s = &owner->slots[i];
            if (s->record == NULL || s->record == TOMB) {
                continue;
            }
            /* Only the table holds it, and nobody can find it while the
             * lock is held: no holder exists to retain it. */
            if (atomic_load_explicit(&s->record->refs, memory_order_acquire) != 1 ||
                keep(s->record->payload, context)) {
                continue;
            }
            went_bytes += s->record->bytes;
            gone[n++] = take(owner, s);
        }
        int done = i >= owner->capacity;
        unlock_write(&owner->lock);
        for (size_t k = 0; k < n; k++) {
            wombatvi_wso_release_v1(gone[k]);
        }
        went += n;
        if (done) {
            break;
        }
        /* The table may have grown and rehashed meanwhile: an entry seen
         * twice is judged twice, one moved behind `i` waits for the next
         * sweep. Neither loses or doubles a reference. */
        from = i;
    }
    if (bytes) {
        *bytes = went_bytes;
    }
    return went;
}

void wombatvi_wso_stats_v1(const wombatvi_staging_owner *owner, uint64_t out[3]) {
    wombatvi_staging_owner *o = (wombatvi_staging_owner *)owner;
    out[0] = atomic_load_explicit(&o->live, memory_order_relaxed);
    out[1] = atomic_load_explicit(&o->live_bytes, memory_order_relaxed);
    lock_read(&o->lock);
    out[2] = o->used;
    unlock_read(&o->lock);
}

uint64_t wombatvi_wso_each_v1(wombatvi_staging_owner *owner, wso_visit_fn visit, void *context) {
    if (!owner || !visit) {
        return 0;
    }
    uint64_t n = 0;
    lock_read(&owner->lock);
    for (uint64_t i = 0; i < owner->capacity; i++) {
        slot *s = &owner->slots[i];
        if (s->record != NULL && s->record != TOMB) {
            visit(s->key, s->record, context);
            n++;
        }
    }
    unlock_read(&owner->lock);
    return n;
}

void wombatvi_wso_destroy_v1(wombatvi_staging_owner *owner) {
    if (!owner) {
        return;
    }
    for (;;) {
        enum { CHUNK = 256 };
        wombatvi_staging_record *gone[CHUNK];
        size_t n = 0;
        lock_write(&owner->lock);
        for (uint64_t i = 0; i < owner->capacity && n < CHUNK; i++) {
            slot *s = &owner->slots[i];
            if (s->record != NULL && s->record != TOMB) {
                gone[n++] = take(owner, s);
            }
        }
        unlock_write(&owner->lock);
        for (size_t k = 0; k < n; k++) {
            wombatvi_wso_release_v1(gone[k]);
        }
        if (n < CHUNK) {
            break;
        }
    }
    owner_release(owner);
}
