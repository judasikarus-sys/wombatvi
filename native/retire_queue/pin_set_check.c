/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: checks of the recording pin set: refusals, pin order,
 * exactly-once release across growth, reuse after release_all, destroy of a
 * non-empty set, and a model differential over random pin/reset sequences.
 */
#include "pin_set.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int failures;
#define CHECK(c)                                                                   \
    do {                                                                           \
        if (!(c)) {                                                                \
            failures++;                                                            \
            if (failures <= 20) fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__, __LINE__, #c); \
        }                                                                          \
    } while (0)

#define OBJECTS 100000u
static uint32_t released[OBJECTS];
static uint64_t order[OBJECTS];
static uint64_t order_n;
static uintptr_t objects[OBJECTS]; /* object i is &objects[i] */

static void release(void *object) {
    size_t i = (size_t)((uintptr_t *)object - objects);
    released[i]++;
    if (order_n < OBJECTS) order[order_n] = i;
    order_n++;
}

static void *obj(size_t i) { return &objects[i]; }

static void reset_log(void) {
    memset(released, 0, sizeof released);
    order_n = 0;
}

static void named(void) {
    CHECK(wombatvi_wps_pin_v1(NULL, obj(0), release) == WRQ_INVALID);
    CHECK(wombatvi_wps_count_v1(NULL) == 0);
    CHECK(wombatvi_wps_release_all_v1(NULL) == 0);
    wombatvi_wps_destroy_v1(NULL);

    wombatvi_pin_set *s = wombatvi_wps_create_v1();
    CHECK(s != NULL);
    CHECK(wombatvi_wps_pin_v1(s, NULL, release) == WRQ_INVALID);
    CHECK(wombatvi_wps_pin_v1(s, obj(0), NULL) == WRQ_INVALID);
    CHECK(wombatvi_wps_count_v1(s) == 0);

    /* Pin order across several growths; nothing released early. */
    reset_log();
    for (size_t i = 0; i < 1000; i++) CHECK(wombatvi_wps_pin_v1(s, obj(i), release) == WRQ_OK);
    CHECK(wombatvi_wps_count_v1(s) == 1000);
    for (size_t i = 0; i < 1000; i++) CHECK(released[i] == 0);
    CHECK(wombatvi_wps_release_all_v1(s) == 1000);
    CHECK(wombatvi_wps_count_v1(s) == 0);
    CHECK(order_n == 1000);
    for (size_t i = 0; i < 1000; i++) {
        CHECK(released[i] == 1);
        CHECK(order[i] == i);
    }
    /* Empty release does nothing. */
    CHECK(wombatvi_wps_release_all_v1(s) == 0);
    CHECK(order_n == 1000);

    /* Reuse, then destroy releases what is left, once. */
    reset_log();
    for (size_t i = 0; i < 37; i++) CHECK(wombatvi_wps_pin_v1(s, obj(500 + i), release) == WRQ_OK);
    wombatvi_wps_destroy_v1(s);
    CHECK(order_n == 37);
    for (size_t i = 0; i < 37; i++) CHECK(released[500 + i] == 1 && order[i] == 500 + i);
}

/* Random pins and resets against a model; the same object may be pinned
 * several times (each pin is one reference). */
static void differential(void) {
    uint64_t x = 0x9e3779b97f4a7c15ull;
    wombatvi_pin_set *s = wombatvi_wps_create_v1();
    CHECK(s != NULL);
    uint64_t *model = malloc(sizeof(uint64_t) * 200000u);
    uint64_t model_n = 0;
    uint64_t pinned_total = 0, released_total = 0;
    reset_log();
    for (int step = 0; step < 200000; step++) {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        if (x % 97u == 0) {
            uint64_t before = order_n;
            uint64_t n = wombatvi_wps_release_all_v1(s);
            CHECK(n == model_n);
            for (uint64_t i = 0; i < n && before + i < OBJECTS; i++) CHECK(order[before + i] == model[i]);
            released_total += n;
            model_n = 0;
            order_n = 0; /* keep the log small */
        } else if (model_n < 200000u) {
            size_t i = (size_t)((x >> 20) % OBJECTS);
            CHECK(wombatvi_wps_pin_v1(s, obj(i), release) == WRQ_OK);
            model[model_n++] = i;
            pinned_total++;
        }
        CHECK(wombatvi_wps_count_v1(s) == model_n);
    }
    released_total += model_n;
    order_n = 0;
    wombatvi_wps_destroy_v1(s);
    uint64_t sum = 0;
    for (size_t i = 0; i < OBJECTS; i++) sum += released[i];
    CHECK(sum == pinned_total);
    CHECK(released_total == pinned_total);
    free(model);
    printf("pin set differential: %llu pins, %llu released\n", (unsigned long long)pinned_total,
           (unsigned long long)released_total);
}

int main(void) {
    named();
    differential();
    if (failures) {
        fprintf(stderr, "pin set: %d check(s) failed\n", failures);
        return 1;
    }
    printf("pin set: all checks passed\n");
    return 0;
}
