/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: the native staging/texture block pool (see staging_pool.h).
 */
#include "staging_pool.h"

#include <stdlib.h>
#include <string.h>

typedef struct {
    wombatvi_staging_ranges *free; /* NULL: the slot is not live */
    uint64_t used_to, made, since;
} wsp_block;

typedef struct {
    uint64_t ready, fence, block, start, len;
} wsp_rest;

struct wombatvi_staging_pool {
    uint64_t block_size, most, spare, rest_ms, retry_growth_at;
    wsp_block *blocks;
    uint64_t slots, block_capacity;
    wsp_rest *resting; /* a ring */
    uint64_t head, resting_count, rest_capacity, resting_bytes;
    /* Reclaims that found the oldest piece rested by time, not by fence. */
    uint64_t fence_waits;
};

wombatvi_staging_pool *wombatvi_wsp_create_v1(uint64_t block_size, uint64_t most, uint64_t rest_ms) {
    if (block_size == 0) {
        return NULL;
    }
    wombatvi_staging_pool *p = calloc(1, sizeof *p);
    if (p) {
        p->block_size = block_size;
        p->most = most;
        p->rest_ms = rest_ms;
    }
    return p;
}

void wombatvi_wsp_destroy_v1(wombatvi_staging_pool *p) {
    if (!p) {
        return;
    }
    for (uint64_t i = 0; i < p->slots; ++i) {
        wombatvi_wsr_destroy_v1(p->blocks[i].free);
    }
    free(p->blocks);
    free(p->resting);
    free(p);
}

static uint64_t ranges_stat(const wombatvi_staging_ranges *r, int which) {
    uint64_t s[4];
    wombatvi_wsr_stats_v1(r, s);
    return s[which];
}

static int whole(const wsp_block *b) {
    return b->free && ranges_stat(b->free, 3) == 1;
}

static int ripe(const wsp_request *q, const wsp_block *b) {
    return q->ahead == 0 || b->made <= q->finished;
}

/* Hands out [start, start+len) of block `i`: what was handed out before, and
 * whether the pool is short of empty blocks to keep ahead. */
static int32_t finish(wombatvi_staging_pool *p, const wsp_request *q, uint64_t i, uint64_t start, wsp_result *out) {
    wsp_block *b = &p->blocks[i];
    out->status = WSP_OK;
    out->block = i;
    out->start = start;
    out->unripe = q->ahead > 0 && !ripe(q, b);
    out->again = start < b->used_to;
    if (start + q->len > b->used_to) {
        b->used_to = start + q->len;
    }
    out->want_ahead = 0;
    if (q->ahead > 0) {
        uint64_t empty = 0;
        for (uint64_t k = 0; k < p->slots; ++k) {
            empty += (uint64_t)whole(&p->blocks[k]);
        }
        out->want_ahead = empty < q->ahead;
    }
    return WSP_OK;
}

static int invalid(const wombatvi_staging_pool *p, const wsp_request *q, wsp_result *out) {
    if (!out) {
        return 1;
    }
    memset(out, 0, sizeof *out);
    out->status = WSP_INVALID;
    return !p || !q || q->align == 0;
}

typedef struct {
    uint64_t made, i;
} wsp_age;

static int by_age(const void *a, const void *b) {
    const wsp_age *x = a, *y = b;
    if (x->made != y->made) {
        return x->made < y->made ? -1 : 1;
    }
    return x->i < y->i ? -1 : x->i > y->i;
}

int32_t wombatvi_wsp_take_v1(wombatvi_staging_pool *p, const wsp_request *q, wsp_result *out) {
    if (invalid(p, q, out)) {
        return WSP_INVALID;
    }
    const uint64_t limit = q->ahead > 0 ? p->block_size : p->block_size / 2;
    if (q->len == 0 || q->len > limit) {
        out->status = WSP_NONE;
        return WSP_NONE;
    }
    uint64_t at = 0;
    if (q->pack) {
        /* The ripe block with the fewest free bytes that has a place (the
         * lowest number on a tie). */
        uint64_t chosen = p->slots, least = 0, place[3];
        for (uint64_t i = 0; i < p->slots; ++i) {
            const wsp_block *b = &p->blocks[i];
            if (!b->free || !ripe(q, b) || wombatvi_wsr_place_v1(b->free, q->len, q->align, place) != WSR_OK) {
                continue;
            }
            const uint64_t f = ranges_stat(b->free, 0);
            if (chosen == p->slots || f < least) {
                chosen = i;
                least = f;
            }
        }
        if (chosen < p->slots) {
            int32_t s = wombatvi_wsr_take_v1(p->blocks[chosen].free, q->len, q->align, &at);
            if (s == WSR_OK) {
                return finish(p, q, chosen, at, out);
            }
            if (s == WSR_CAPACITY) {
                out->status = WSP_CAPACITY;
                return WSP_CAPACITY;
            }
        }
    } else {
        for (uint64_t i = 0; i < p->slots; ++i) {
            const wsp_block *b = &p->blocks[i];
            if (b->free && ripe(q, b) && wombatvi_wsr_take_v1(b->free, q->len, q->align, &at) == WSR_OK) {
                return finish(p, q, i, at, out);
            }
        }
    }
    if (q->ahead > 0 && p->slots > 0) {
        /* None ripe has room: the one that has been there the longest. */
        wsp_age *ages = malloc((size_t)p->slots * sizeof *ages);
        if (!ages) {
            out->status = WSP_CAPACITY;
            return WSP_CAPACITY;
        }
        uint64_t n = 0;
        for (uint64_t i = 0; i < p->slots; ++i) {
            if (p->blocks[i].free) {
                ages[n++] = (wsp_age){p->blocks[i].made, i};
            }
        }
        qsort(ages, (size_t)n, sizeof *ages, by_age);
        for (uint64_t k = 0; k < n; ++k) {
            if (wombatvi_wsr_take_v1(p->blocks[ages[k].i].free, q->len, q->align, &at) == WSR_OK) {
                const uint64_t i = ages[k].i;
                free(ages);
                return finish(p, q, i, at, out);
            }
        }
        free(ages);
    }
    out->status = q->now < p->retry_growth_at ? WSP_NONE : WSP_NEED_BLOCK;
    return out->status;
}

int32_t wombatvi_wsp_take_from_v1(wombatvi_staging_pool *p, uint64_t block, const wsp_request *q, wsp_result *out) {
    if (invalid(p, q, out) || block >= p->slots || !p->blocks[block].free) {
        return WSP_INVALID;
    }
    uint64_t at = 0;
    if (q->len == 0 || wombatvi_wsr_take_v1(p->blocks[block].free, q->len, q->align, &at) != WSR_OK) {
        out->status = WSP_NONE;
        return WSP_NONE;
    }
    return finish(p, q, block, at, out);
}

int32_t wombatvi_wsp_grow_allowed_v1(const wombatvi_staging_pool *p, uint64_t now) {
    return p && now >= p->retry_growth_at;
}

void wombatvi_wsp_grow_failed_v1(wombatvi_staging_pool *p, uint64_t now) {
    if (p) {
        p->retry_growth_at = now > UINT64_MAX - 500 ? UINT64_MAX : now + 500;
    }
}

int64_t wombatvi_wsp_add_v1(wombatvi_staging_pool *p, uint64_t made, uint64_t since) {
    if (!p) {
        return -1;
    }
    uint64_t i = 0;
    while (i < p->slots && p->blocks[i].free) {
        ++i;
    }
    if (i == p->slots && p->slots == p->block_capacity) {
        const uint64_t capacity = p->block_capacity ? p->block_capacity * 2 : 16;
        wsp_block *grown = realloc(p->blocks, (size_t)capacity * sizeof *grown);
        if (!grown) {
            return -1;
        }
        p->blocks = grown;
        p->block_capacity = capacity;
    }
    wombatvi_staging_ranges *r = wombatvi_wsr_create_v1(p->block_size);
    if (!r) {
        return -1;
    }
    if (i == p->slots) {
        p->slots += 1;
    }
    p->blocks[i] = (wsp_block){r, 0, made, since};
    return (int64_t)i;
}

int32_t wombatvi_wsp_give_v1(wombatvi_staging_pool *p, uint64_t block, uint64_t start, uint64_t len, uint64_t now) {
    return wombatvi_wsp_give_v2(p, block, start, len, now, 0);
}

int32_t wombatvi_wsp_give_v2(wombatvi_staging_pool *p, uint64_t block, uint64_t start, uint64_t len, uint64_t now,
                             uint64_t fence) {
    if (!p || len == 0) {
        return WSP_INVALID;
    }
    if (p->resting_count == p->rest_capacity) {
        const uint64_t capacity = p->rest_capacity ? p->rest_capacity * 2 : 64;
        wsp_rest *grown = malloc((size_t)capacity * sizeof *grown);
        if (!grown) {
            return WSP_CAPACITY;
        }
        for (uint64_t k = 0; k < p->resting_count; ++k) {
            grown[k] = p->resting[(p->head + k) % p->rest_capacity];
        }
        free(p->resting);
        p->resting = grown;
        p->head = 0;
        p->rest_capacity = capacity;
    }
    const uint64_t ready = now > UINT64_MAX - p->rest_ms ? UINT64_MAX : now + p->rest_ms;
    p->resting[(p->head + p->resting_count) % p->rest_capacity] = (wsp_rest){ready, fence, block, start, len};
    p->resting_count += 1;
    p->resting_bytes += len;
    return WSP_OK;
}

int32_t wombatvi_wsp_reclaim_v1(wombatvi_staging_pool *p, uint64_t now, uint64_t limit, uint32_t sweep,
                                uint64_t *released, uint64_t capacity, uint64_t *count) {
    return wombatvi_wsp_reclaim_v2(p, now, UINT64_MAX, limit, sweep, released, capacity, count);
}

int32_t wombatvi_wsp_reclaim_v2(wombatvi_staging_pool *p, uint64_t now, uint64_t finished, uint64_t limit,
                                uint32_t sweep, uint64_t *released, uint64_t capacity, uint64_t *count) {
    if (count) {
        *count = 0;
    }
    if (!p || !count || (capacity && !released)) {
        return WSP_INVALID;
    }
    int any = 0;
    int32_t status = WSP_OK;
    while (p->resting_count > 0 && p->resting[p->head].ready <= now) {
        if (p->resting[p->head].fence > finished) {
            /* Rested by time while a submission begun before it was given back
             * still runs: held (FIFO; later pieces wait behind it). */
            p->fence_waits += 1;
            break;
        }
        const wsp_rest r = p->resting[p->head];
        p->head = (p->head + 1) % p->rest_capacity;
        p->resting_count -= 1;
        p->resting_bytes -= r.len;
        /* A piece of a block let go meanwhile is dropped. */
        if (r.block < p->slots && p->blocks[r.block].free) {
            if (wombatvi_wsr_give_v1(p->blocks[r.block].free, r.start, r.len) != WSR_OK) {
                status = WSP_INVALID; /* given twice: refused, reported */
            }
            any |= whole(&p->blocks[r.block]);
        }
    }
    const uint64_t most = limit < p->most ? limit : p->most;
    const uint64_t previous = p->spare;
    p->spare = most;
    if (sweep || any || most < previous) {
        uint64_t spare = 0;
        for (uint64_t i = 0; i < p->slots; ++i) {
            if (!whole(&p->blocks[i])) {
                continue;
            }
            if (++spare > most) {
                if (*count >= capacity) {
                    return WSP_CAPACITY; /* kept, not lost: the caller passes too few slots */
                }
                wombatvi_wsr_destroy_v1(p->blocks[i].free);
                p->blocks[i].free = NULL;
                released[(*count)++] = i;
            }
        }
    }
    return status;
}

void wombatvi_wsp_block_v1(const wombatvi_staging_pool *p, uint64_t block, uint64_t out[WSP_BLOCK_INFO]) {
    if (!out) {
        return;
    }
    memset(out, 0, WSP_BLOCK_INFO * sizeof *out);
    if (!p || block >= p->slots || !p->blocks[block].free) {
        return;
    }
    const wsp_block *b = &p->blocks[block];
    uint64_t s[4];
    wombatvi_wsr_stats_v1(b->free, s);
    out[0] = 1;
    out[1] = b->made;
    out[2] = b->since;
    out[3] = b->used_to;
    out[4] = s[0];
    out[5] = s[1];
    out[6] = s[3];
}

void wombatvi_wsp_stats_v1(const wombatvi_staging_pool *p, uint64_t out[WSP_STATS]) {
    if (!out) {
        return;
    }
    memset(out, 0, WSP_STATS * sizeof *out);
    if (!p) {
        return;
    }
    for (uint64_t i = 0; i < p->slots; ++i) {
        out[0] += p->blocks[i].free != NULL;
        out[3] += (uint64_t)whole(&p->blocks[i]);
    }
    out[1] = p->resting_count;
    out[2] = p->resting_bytes;
}

uint64_t wombatvi_wsp_slots_v1(const wombatvi_staging_pool *p) {
    return p ? p->slots : 0;
}

uint64_t wombatvi_wsp_fence_waits_v2(const wombatvi_staging_pool *p) {
    return p ? p->fence_waits : 0;
}
