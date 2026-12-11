/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.6: the queue of texture uploads ahead (see upload_queue.h).
 */
#include "upload_queue.h"

#include <stdlib.h>
#include <string.h>

typedef struct {
    wuq_job *at;
    uint64_t head, count, capacity; /* entries at[head .. head + count) */
} fifo;

struct wombatvi_upload_queue {
    fifo cls[2]; /* 0 urgent, 1 ordinary */
};

wombatvi_upload_queue *wombatvi_wuq_create_v1(void) { return calloc(1, sizeof(wombatvi_upload_queue)); }

void wombatvi_wuq_destroy_v1(wombatvi_upload_queue *q) {
    if (q) {
        free(q->cls[0].at);
        free(q->cls[1].at);
        free(q);
    }
}

static int room(fifo *f) {
    if (f->head + f->count < f->capacity) {
        return 1;
    }
    if (f->head > 0 && f->head >= f->capacity / 2) {
        memmove(f->at, f->at + f->head, (size_t)f->count * sizeof *f->at);
        f->head = 0;
        return 1;
    }
    const uint64_t capacity = f->capacity ? f->capacity * 2 : 64;
    if (capacity > SIZE_MAX / sizeof *f->at) {
        return 0;
    }
    wuq_job *grown = malloc((size_t)capacity * sizeof *grown);
    if (!grown) {
        return 0;
    }
    if (f->count) {
        memcpy(grown, f->at + f->head, (size_t)f->count * sizeof *grown);
    }
    free(f->at);
    f->at = grown;
    f->head = 0;
    f->capacity = capacity;
    return 1;
}

int32_t wombatvi_wuq_push_v1(wombatvi_upload_queue *q, const wuq_job *job) {
    if (!q || !job) {
        return WUQ_INVALID;
    }
    fifo *f = &q->cls[job->urgent ? 0 : 1];
    if (!room(f)) {
        return WUQ_CAPACITY;
    }
    f->at[f->head + f->count] = *job;
    f->count += 1;
    return WUQ_OK;
}

static const fifo *first(const wombatvi_upload_queue *q) {
    return q->cls[0].count ? &q->cls[0] : q->cls[1].count ? &q->cls[1] : NULL;
}

int32_t wombatvi_wuq_front_v1(const wombatvi_upload_queue *q, wuq_job *out) {
    if (!q || !out) {
        return WUQ_INVALID;
    }
    const fifo *f = first(q);
    if (!f) {
        return WUQ_EMPTY;
    }
    *out = f->at[f->head];
    return WUQ_OK;
}

int32_t wombatvi_wuq_pop_v1(wombatvi_upload_queue *q, wuq_job *out) {
    if (!q || !out) {
        return WUQ_INVALID;
    }
    fifo *f = (fifo *)first(q);
    if (!f) {
        return WUQ_EMPTY;
    }
    *out = f->at[f->head];
    f->head += 1;
    f->count -= 1;
    if (f->count == 0) {
        f->head = 0;
    }
    return WUQ_OK;
}

void wombatvi_wuq_len_v1(const wombatvi_upload_queue *q, uint64_t out[2]) {
    out[0] = q ? q->cls[0].count : 0;
    out[1] = q ? q->cls[1].count : 0;
}

static const wuq_job *entry(const wombatvi_upload_queue *q, uint64_t split, uint64_t i) {
    const fifo *f = i < split ? &q->cls[0] : &q->cls[1];
    return &f->at[f->head + (i < split ? i : i - split)];
}

int32_t wombatvi_wuq_window_v1(const wombatvi_upload_queue *q, uint32_t most, uint64_t now_us, uint32_t which,
                               int32_t *flags, int32_t *age_ms, int64_t *bytes, uint64_t *keys, uint32_t *n,
                               uint32_t *split) {
    if (!q || !n || !split || which > 1 || (most && (!flags || !age_ms || !bytes || !keys))) {
        return WUQ_INVALID;
    }
    const uint64_t urgent = q->cls[0].count < most ? q->cls[0].count : most;
    const uint64_t rest = most - urgent;
    const uint64_t ordinary = q->cls[1].count < rest ? q->cls[1].count : rest;
    const uint64_t total = urgent + ordinary;
    for (uint64_t i = 0; i < total; ++i) {
        const wuq_job *j = entry(q, urgent, i);
        flags[i] = 14 | (j->urgent ? 1 : 0);
        const uint64_t age = now_us > j->asked_us ? (now_us - j->asked_us) / 1000 : 0;
        age_ms[i] = (int32_t)(age < 65535 ? age : 65535);
        const uint64_t cost = j->cost[which];
        bytes[i] = cost == 0 ? 1 : cost > (uint64_t)INT64_MAX ? INT64_MAX : (int64_t)cost;
        keys[2 * i] = j->key_id;
        keys[2 * i + 1] = j->key_lifetime;
    }
    *n = (uint32_t)total;
    *split = (uint32_t)urgent;
    return WUQ_OK;
}

static void compact(fifo *f, uint64_t k, const unsigned char *chosen) {
    uint64_t write = f->head + k, removed = 0;
    for (uint64_t i = f->head + k; i-- > f->head;) {
        if (chosen[i - f->head]) {
            ++removed;
        } else {
            f->at[--write] = f->at[i];
        }
    }
    f->head = write;
    f->count -= removed;
    if (f->count == 0) {
        f->head = 0;
    }
}

int32_t wombatvi_wuq_take_v1(wombatvi_upload_queue *q, uint32_t window, uint32_t split, const int32_t *chosen,
                             uint32_t count, uint64_t *handles) {
    if (!q || (count && (!chosen || !handles)) || count > window) {
        return WUQ_INVALID;
    }
    /* The window must still be what `window_v1` laid out. */
    const uint64_t urgent = q->cls[0].count < window ? q->cls[0].count : window;
    if (split != urgent || (uint64_t)window - split > q->cls[1].count) {
        return WUQ_INVALID;
    }
    if (count == 0) {
        return WUQ_OK;
    }
    unsigned char *mark = calloc(window, 1);
    if (!mark) {
        return WUQ_CAPACITY;
    }
    for (uint32_t j = 0; j < count; ++j) {
        if (chosen[j] < 0 || (uint32_t)chosen[j] >= window || mark[chosen[j]]) {
            free(mark);
            return WUQ_INVALID;
        }
        mark[chosen[j]] = 1;
    }
    for (uint32_t j = 0; j < count; ++j) {
        handles[j] = entry(q, split, (uint64_t)chosen[j])->handle;
    }
    compact(&q->cls[0], split, mark);
    compact(&q->cls[1], window - split, mark + split);
    free(mark);
    return WUQ_OK;
}
