/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.6: checks for upload_queue.c. Hand cases (classes, window
 * layout, take in plan order, refusals that change nothing) and a 200,000-step
 * differential against a model of two plain arrays.
 */
#include "upload_queue.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int failures;

#define CHECK(c)                                                                  \
    do {                                                                          \
        if (!(c)) {                                                               \
            fprintf(stderr, "%s:%d: CHECK(%s) failed\n", __FILE__, __LINE__, #c); \
            ++failures;                                                           \
        }                                                                         \
    } while (0)

static wuq_job job(uint64_t handle, int urgent, uint64_t asked_us, uint64_t cost) {
    return (wuq_job){handle, asked_us, {cost, cost * 2}, 0x1000 + handle, handle + 7, (uint32_t)urgent, 0};
}

/* Model: handles in two arrays, urgent then ordinary. */
enum { MAX = 1 << 16 };
static uint64_t model[2][MAX];
static uint64_t model_n[2];

static void model_remove(int c, uint64_t i) {
    memmove(&model[c][i], &model[c][i + 1], (size_t)(model_n[c] - i - 1) * sizeof(uint64_t));
    model_n[c] -= 1;
}

static uint64_t rng = 0x9e3779b97f4a7c15u;
static uint64_t next(void) {
    rng ^= rng << 13;
    rng ^= rng >> 7;
    rng ^= rng << 17;
    return rng;
}

int main(void) {
    wombatvi_upload_queue *q = wombatvi_wuq_create_v1();
    wuq_job out;
    uint64_t len[2];
    CHECK(q && wombatvi_wuq_front_v1(q, &out) == WUQ_EMPTY && wombatvi_wuq_pop_v1(q, &out) == WUQ_EMPTY);
    /* Urgent before ordinary, FIFO within each. */
    wuq_job a = job(1, 0, 1000, 10), b = job(2, 1, 2000, 20), c = job(3, 0, 3000, 0), d = job(4, 1, 4000, 40);
    CHECK(wombatvi_wuq_push_v1(q, &a) == WUQ_OK && wombatvi_wuq_push_v1(q, &b) == WUQ_OK);
    CHECK(wombatvi_wuq_push_v1(q, &c) == WUQ_OK && wombatvi_wuq_push_v1(q, &d) == WUQ_OK);
    wombatvi_wuq_len_v1(q, len);
    CHECK(len[0] == 2 && len[1] == 2);
    CHECK(wombatvi_wuq_front_v1(q, &out) == WUQ_OK && out.handle == 2);
    /* Window of 3 at 10 ms: urgent 2, 4 then ordinary 1. */
    int32_t flags[8], age[8], chosen[8];
    int64_t bytes[8];
    uint64_t keys[16], handles[8];
    uint32_t n = 0, split = 0;
    CHECK(wombatvi_wuq_window_v1(q, 3, 10000, 1, flags, age, bytes, keys, &n, &split) == WUQ_OK);
    CHECK(n == 3 && split == 2);
    CHECK(flags[0] == 15 && flags[1] == 15 && flags[2] == 14);
    CHECK(age[0] == 8 && age[1] == 6 && age[2] == 9);
    CHECK(bytes[0] == 40 && bytes[1] == 80 && bytes[2] == 20);
    CHECK(keys[0] == 0x1002 && keys[1] == 9 && keys[4] == 0x1001 && keys[5] == 8);
    /* Zero cost counts one; ages cap at 65535 ms; asked in the future is 0. */
    CHECK(wombatvi_wuq_window_v1(q, 8, 1000000000, 0, flags, age, bytes, keys, &n, &split) == WUQ_OK);
    CHECK(n == 4 && bytes[3] == 1 && age[0] == 65535);
    CHECK(wombatvi_wuq_window_v1(q, 8, 0, 0, flags, age, bytes, keys, &n, &split) == WUQ_OK && age[0] == 0);
    /* Refusals change nothing: duplicate, out of range, stale window. */
    chosen[0] = 2;
    chosen[1] = 2;
    CHECK(wombatvi_wuq_take_v1(q, 3, 2, chosen, 2, handles) == WUQ_INVALID);
    chosen[1] = 3;
    CHECK(wombatvi_wuq_take_v1(q, 3, 2, chosen, 2, handles) == WUQ_INVALID);
    CHECK(wombatvi_wuq_take_v1(q, 3, 1, chosen, 1, handles) == WUQ_INVALID);
    CHECK(wombatvi_wuq_take_v1(q, 9, 2, chosen, 1, handles) == WUQ_INVALID);
    wombatvi_wuq_len_v1(q, len);
    CHECK(len[0] == 2 && len[1] == 2);
    /* Take window entries 2 (ordinary 1) and 0 (urgent 2), in that order. */
    chosen[0] = 2;
    chosen[1] = 0;
    CHECK(wombatvi_wuq_take_v1(q, 3, 2, chosen, 2, handles) == WUQ_OK && handles[0] == 1 && handles[1] == 2);
    CHECK(wombatvi_wuq_pop_v1(q, &out) == WUQ_OK && out.handle == 4 && out.cost[1] == 80);
    CHECK(wombatvi_wuq_pop_v1(q, &out) == WUQ_OK && out.handle == 3);
    CHECK(wombatvi_wuq_pop_v1(q, &out) == WUQ_EMPTY);
    CHECK(wombatvi_wuq_push_v1(NULL, &a) == WUQ_INVALID && wombatvi_wuq_take_v1(q, 0, 0, NULL, 0, NULL) == WUQ_OK);
    wombatvi_wuq_destroy_v1(q);

    /* Differential against the model. */
    q = wombatvi_wuq_create_v1();
    uint64_t handle = 1;
    for (int step = 0; step < 200000; ++step) {
        const uint64_t r = next() % 100;
        if (r < 55 && model_n[0] + model_n[1] < MAX - 1) {
            const int urgent = (int)(next() % 3 == 0);
            if (model_n[urgent ? 0 : 1] >= MAX) continue;
            wuq_job j = job(handle, urgent, 0, handle);
            CHECK(wombatvi_wuq_push_v1(q, &j) == WUQ_OK);
            model[urgent ? 0 : 1][model_n[urgent ? 0 : 1]++] = handle++;
        } else if (r < 75) {
            const int got = wombatvi_wuq_pop_v1(q, &out);
            const int c = model_n[0] ? 0 : model_n[1] ? 1 : -1;
            if (c < 0) {
                CHECK(got == WUQ_EMPTY);
            } else {
                CHECK(got == WUQ_OK && out.handle == model[c][0]);
                model_remove(c, 0);
            }
        } else {
            uint32_t most = (uint32_t)(next() % 9);
            static int32_t f[8], g[8];
            static int64_t by[8];
            static uint64_t k[16];
            CHECK(wombatvi_wuq_window_v1(q, most, 0, 0, f, g, by, k, &n, &split) == WUQ_OK);
            const uint64_t mu = model_n[0] < most ? model_n[0] : most;
            const uint64_t mo = model_n[1] < most - mu ? model_n[1] : most - mu;
            CHECK(split == mu && n == mu + mo);
            for (uint32_t i = 0; i < n; ++i) {
                const uint64_t h = i < mu ? model[0][i] : model[1][i - mu];
                CHECK(k[2 * i] == 0x1000 + h && (uint64_t)by[i] == h);
            }
            /* A random subset in random order. */
            uint32_t count = 0;
            int32_t pick[8];
            for (uint32_t i = 0; i < n; ++i)
                if (next() & 1) pick[count++] = (int32_t)i;
            for (uint32_t i = count; i > 1; --i) {
                const uint32_t s = (uint32_t)(next() % i);
                const int32_t t = pick[i - 1];
                pick[i - 1] = pick[s];
                pick[s] = t;
            }
            uint64_t want[8], took[8];
            for (uint32_t i = 0; i < count; ++i) want[i] = (uint32_t)pick[i] < mu ? model[0][pick[i]] : model[1][pick[i] - mu];
            CHECK(wombatvi_wuq_take_v1(q, n, split, pick, count, took) == WUQ_OK);
            for (uint32_t i = 0; i < count; ++i) CHECK(took[i] == want[i]);
            /* Remove from the model, highest window index first. */
            for (int32_t i = (int32_t)n - 1; i >= 0; --i)
                for (uint32_t j = 0; j < count; ++j)
                    if (pick[j] == i) model_remove(i < (int32_t)mu ? 0 : 1, i < (int32_t)mu ? (uint64_t)i : (uint64_t)i - mu);
        }
        wombatvi_wuq_len_v1(q, len);
        CHECK(len[0] == model_n[0] && len[1] == model_n[1]);
        if (failures > 20) break;
    }
    wombatvi_wuq_destroy_v1(q);
    if (failures) {
        fprintf(stderr, "upload_queue: %d failures\n", failures);
        return 1;
    }
    printf("upload_queue: classes, window, planned take, refusals and 200000-step model differential as expected\n");
    return 0;
}
