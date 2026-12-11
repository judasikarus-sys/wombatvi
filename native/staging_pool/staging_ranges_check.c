/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: checks for staging_ranges.c against hand-worked cases
 * and an independent brute-force model (a free map of 512-byte units whose
 * maximal free runs are the ranges; best fit chosen by scanning them).
 */
#include "staging_ranges.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int failures;

#define CHECK(c)                                                         \
    do {                                                                 \
        if (!(c)) {                                                      \
            fprintf(stderr, "%s:%d: CHECK(%s) failed\n", __FILE__, __LINE__, #c); \
            ++failures;                                                  \
        }                                                                \
    } while (0)

enum { UNIT = 512, UNITS = 512 };

typedef struct {
    unsigned char used[UNITS];
} model;

/* Best fit over maximal free runs, as documented in the header; in units. */
static int model_place(const model *m, uint64_t len, uint64_t align, uint64_t *place) {
    int found = 0;
    uint64_t least = 0;
    for (uint64_t s = 0; s < UNITS;) {
        if (m->used[s]) {
            ++s;
            continue;
        }
        uint64_t e = s;
        while (e < UNITS && !m->used[e]) {
            ++e;
        }
        uint64_t at = (s + align - 1) / align * align;
        if (at + len <= e) {
            uint64_t left = e - at - len;
            if (left == 0) {
                *place = at;
                return 1;
            }
            if (!found || left < least) {
                found = 1;
                least = left;
                *place = at;
            }
        }
        s = e;
    }
    return found;
}

static void compare(const wombatvi_staging_ranges *r, const model *m) {
    uint64_t pairs[2 * UNITS], n = wombatvi_wsr_ranges_v1(r, pairs, UNITS), k = 0, freeb = 0, longest = 0;
    for (uint64_t s = 0; s < UNITS;) {
        if (m->used[s]) {
            ++s;
            continue;
        }
        uint64_t e = s;
        while (e < UNITS && !m->used[e]) {
            ++e;
        }
        CHECK(k < n && pairs[2 * k] == s * UNIT && pairs[2 * k + 1] == (e - s) * UNIT);
        freeb += (e - s) * UNIT;
        if ((e - s) * UNIT > longest) {
            longest = (e - s) * UNIT;
        }
        ++k;
        s = e;
    }
    CHECK(k == n);
    uint64_t st[4];
    wombatvi_wsr_stats_v1(r, st);
    CHECK(st[0] == freeb && st[1] == longest && st[2] == n && st[3] == (freeb == (uint64_t)UNITS * UNIT));
}

static uint64_t rng = 0x5eed0b10c4a11ULL;
static uint64_t next(void) {
    rng ^= rng << 13;
    rng ^= rng >> 7;
    rng ^= rng << 17;
    return rng;
}

int main(void) {
    /* Hand-worked cases (1 KiB block, 64-byte units). */
    wombatvi_staging_ranges *h = wombatvi_wsr_create_v1(1024);
    uint64_t at = 0, out[3];
    CHECK(wombatvi_wsr_take_v1(h, 256, 256, &at) == WSR_OK && at == 0);
    CHECK(wombatvi_wsr_take_v1(h, 128, 512, &at) == WSR_OK && at == 512); /* hole [256,512) left */
    CHECK(wombatvi_wsr_give_v1(h, 0, 256) == WSR_OK);                    /* joins: [0,512) [640,1024) */
    CHECK(wombatvi_wsr_place_v1(h, 384, 128, out) == WSR_OK && out[2] == 640 && out[0] == 640); /* exact fit */
    CHECK(wombatvi_wsr_place_v1(h, 64, 1, out) == WSR_OK && out[2] == 640); /* leftovers 320 vs 448: tighter */
    CHECK(wombatvi_wsr_take_v1(h, 2048, 1, &at) == WSR_NONE);
    CHECK(wombatvi_wsr_give_v1(h, 100, 10) == WSR_INVALID);   /* overlaps free space */
    CHECK(wombatvi_wsr_give_v1(h, 1000, 100) == WSR_INVALID); /* past the block */
    CHECK(wombatvi_wsr_give_v1(h, 512, 128) == WSR_OK);
    uint64_t st[4];
    wombatvi_wsr_stats_v1(h, st);
    CHECK(st[0] == 1024 && st[2] == 1 && st[3] == 1);
    CHECK(wombatvi_wsr_take_v1(h, 0, 1, &at) == WSR_INVALID && wombatvi_wsr_take_v1(h, 1, 0, &at) == WSR_INVALID);
    wombatvi_wsr_destroy_v1(h);
    CHECK(wombatvi_wsr_create_v1(0) == NULL);

    /* Random takes and gives against the model. */
    for (int round = 0; round < 40; ++round) {
        wombatvi_staging_ranges *r = wombatvi_wsr_create_v1((uint64_t)UNITS * UNIT);
        model m;
        memset(&m, 0, sizeof m);
        uint64_t live[UNITS][2];
        int nlive = 0;
        for (int op = 0; op < 4000; ++op) {
            if (nlive > 0 && next() % 3 == 0) {
                int i = (int)(next() % (uint64_t)nlive);
                CHECK(wombatvi_wsr_give_v1(r, live[i][0] * UNIT, live[i][1] * UNIT) == WSR_OK);
                memset(&m.used[live[i][0]], 0, live[i][1]);
                live[i][0] = live[nlive - 1][0];
                live[i][1] = live[nlive - 1][1];
                --nlive;
            } else {
                uint64_t len = 1 + next() % (next() % 4 == 0 ? 96 : 12), align = 1ULL << (next() % 4);
                uint64_t want = 0;
                int fits = model_place(&m, len, align, &want);
                int32_t s = wombatvi_wsr_take_v1(r, len * UNIT, align * UNIT, &at);
                CHECK(s == (fits ? WSR_OK : WSR_NONE));
                if (fits && s == WSR_OK) {
                    CHECK(at == want * UNIT);
                    memset(&m.used[want], 1, len);
                    live[nlive][0] = want;
                    live[nlive][1] = len;
                    ++nlive;
                }
            }
            if (op % 97 == 0) {
                compare(r, &m);
            }
        }
        compare(r, &m);
        wombatvi_wsr_destroy_v1(r);
    }
    if (failures) {
        fprintf(stderr, "staging_ranges: %d failures\n", failures);
        return 1;
    }
    printf("staging_ranges: hand cases and 40 x 4000 random operations equal to the model\n");
    return 0;
}
