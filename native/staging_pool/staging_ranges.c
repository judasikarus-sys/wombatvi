/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: free ranges of one staging block (see staging_ranges.h).
 * A sorted, contiguous array of (start, length); never two ranges that touch.
 */
#include "staging_ranges.h"

#include <stdlib.h>
#include <string.h>

typedef struct {
    uint64_t start, len;
} wsr_range;

struct wombatvi_staging_ranges {
    uint64_t size, free;
    wsr_range *at;
    uint64_t count, capacity;
};

wombatvi_staging_ranges *wombatvi_wsr_create_v1(uint64_t size) {
    if (size == 0) {
        return NULL;
    }
    wombatvi_staging_ranges *r = calloc(1, sizeof *r);
    if (!r) {
        return NULL;
    }
    r->capacity = 16;
    r->at = malloc(r->capacity * sizeof *r->at);
    if (!r->at) {
        free(r);
        return NULL;
    }
    r->size = r->free = size;
    r->at[0] = (wsr_range){0, size};
    r->count = 1;
    return r;
}

void wombatvi_wsr_destroy_v1(wombatvi_staging_ranges *r) {
    if (r) {
        free(r->at);
        free(r);
    }
}

/* The smallest multiple of `align` at or above `v`; 0 on overflow (v > 0). */
static int next_multiple(uint64_t v, uint64_t align, uint64_t *out) {
    uint64_t rem = v % align;
    if (rem == 0) {
        *out = v;
        return 1;
    }
    uint64_t add = align - rem;
    if (v > UINT64_MAX - add) {
        return 0;
    }
    *out = v + add;
    return 1;
}

/* Index of the chosen range, or count if none. */
static uint64_t best(const wombatvi_staging_ranges *r, uint64_t len, uint64_t align, uint64_t *place) {
    uint64_t chosen = r->count, least = 0;
    for (uint64_t i = 0; i < r->count; ++i) {
        const wsr_range f = r->at[i];
        uint64_t at;
        if (!next_multiple(f.start, align, &at)) {
            continue;
        }
        const uint64_t end = f.start + f.len; /* <= size: no overflow */
        if (at > end || len > end - at) {
            continue;
        }
        const uint64_t leftover = end - at - len;
        if (leftover == 0) {
            *place = at;
            return i;
        }
        /* Ascending starts: a strict less keeps the lowest on a tie. */
        if (chosen == r->count || leftover < least) {
            chosen = i;
            least = leftover;
            *place = at;
        }
    }
    return chosen;
}

int32_t wombatvi_wsr_place_v1(const wombatvi_staging_ranges *r, uint64_t len, uint64_t align, uint64_t out[3]) {
    if (!r || !out || len == 0 || align == 0) {
        return WSR_INVALID;
    }
    uint64_t place = 0;
    const uint64_t i = best(r, len, align, &place);
    if (i == r->count) {
        return WSR_NONE;
    }
    out[0] = r->at[i].start;
    out[1] = r->at[i].len;
    out[2] = place;
    return WSR_OK;
}

static int reserve(wombatvi_staging_ranges *r, uint64_t more) {
    if (r->count + more <= r->capacity) {
        return 1;
    }
    uint64_t capacity = r->capacity * 2;
    while (capacity < r->count + more) {
        capacity *= 2;
    }
    if (capacity > SIZE_MAX / sizeof *r->at) {
        return 0;
    }
    wsr_range *grown = realloc(r->at, (size_t)capacity * sizeof *r->at);
    if (!grown) {
        return 0;
    }
    r->at = grown;
    r->capacity = capacity;
    return 1;
}

int32_t wombatvi_wsr_take_v1(wombatvi_staging_ranges *r, uint64_t len, uint64_t align, uint64_t *at) {
    if (!r || !at || len == 0 || align == 0) {
        return WSR_INVALID;
    }
    /* Room for a split first, so a failure changes nothing. */
    if (!reserve(r, 1)) {
        return WSR_CAPACITY;
    }
    uint64_t place = 0;
    const uint64_t i = best(r, len, align, &place);
    if (i == r->count) {
        return WSR_NONE;
    }
    const wsr_range f = r->at[i];
    const uint64_t end = f.start + f.len;
    const int before = place > f.start, after = place + len < end;
    if (before && after) {
        memmove(&r->at[i + 2], &r->at[i + 1], (size_t)(r->count - i - 1) * sizeof *r->at);
        r->at[i] = (wsr_range){f.start, place - f.start};
        r->at[i + 1] = (wsr_range){place + len, end - place - len};
        r->count += 1;
    } else if (before) {
        r->at[i].len = place - f.start;
    } else if (after) {
        r->at[i] = (wsr_range){place + len, end - place - len};
    } else {
        memmove(&r->at[i], &r->at[i + 1], (size_t)(r->count - i - 1) * sizeof *r->at);
        r->count -= 1;
    }
    r->free -= len;
    *at = place;
    return WSR_OK;
}

int32_t wombatvi_wsr_give_v1(wombatvi_staging_ranges *r, uint64_t start, uint64_t len) {
    if (!r || len == 0 || start > r->size || len > r->size - start) {
        return WSR_INVALID;
    }
    if (!reserve(r, 1)) {
        return WSR_CAPACITY;
    }
    /* First range starting at or after `start`. */
    uint64_t lo = 0, hi = r->count;
    while (lo < hi) {
        const uint64_t mid = lo + (hi - lo) / 2;
        if (r->at[mid].start < start) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    const uint64_t end = start + len;
    const int has_prev = lo > 0, has_next = lo < r->count;
    if (has_prev && r->at[lo - 1].start + r->at[lo - 1].len > start) {
        return WSR_INVALID;
    }
    if (has_next && r->at[lo].start < end) {
        return WSR_INVALID;
    }
    const int join_prev = has_prev && r->at[lo - 1].start + r->at[lo - 1].len == start;
    const int join_next = has_next && r->at[lo].start == end;
    if (join_prev && join_next) {
        r->at[lo - 1].len += len + r->at[lo].len;
        memmove(&r->at[lo], &r->at[lo + 1], (size_t)(r->count - lo - 1) * sizeof *r->at);
        r->count -= 1;
    } else if (join_prev) {
        r->at[lo - 1].len += len;
    } else if (join_next) {
        r->at[lo].start = start;
        r->at[lo].len += len;
    } else {
        memmove(&r->at[lo + 1], &r->at[lo], (size_t)(r->count - lo) * sizeof *r->at);
        r->at[lo] = (wsr_range){start, len};
        r->count += 1;
    }
    r->free += len;
    return WSR_OK;
}

void wombatvi_wsr_stats_v1(const wombatvi_staging_ranges *r, uint64_t out[4]) {
    if (!out) {
        return;
    }
    memset(out, 0, 4 * sizeof *out);
    if (!r) {
        return;
    }
    uint64_t longest = 0;
    for (uint64_t i = 0; i < r->count; ++i) {
        if (r->at[i].len > longest) {
            longest = r->at[i].len;
        }
    }
    out[0] = r->free;
    out[1] = longest;
    out[2] = r->count;
    out[3] = r->count == 1 && r->at[0].start == 0 && r->at[0].len == r->size;
}

uint64_t wombatvi_wsr_ranges_v1(const wombatvi_staging_ranges *r, uint64_t *pairs, uint64_t capacity) {
    if (!r) {
        return 0;
    }
    for (uint64_t i = 0; pairs && i < r->count && i < capacity; ++i) {
        pairs[2 * i] = r->at[i].start;
        pairs[2 * i + 1] = r->at[i].len;
    }
    return r->count;
}
