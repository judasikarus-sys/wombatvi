/* SPDX-License-Identifier: AGPL-3.0-only */
/* Checks for upload_sched.c (ported from the retired Rust select_tests and
   demand test of crates/wombatvi-gpu/src/texture/scheduler.rs). */
#include "upload_sched.h"
#include <stdio.h>
#include <stdlib.h>

static int failures;
#define CHECK(c) do { if (!(c)) { fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__, __LINE__, #c); failures++; } } while (0)
#define MB (1ll << 20)

/* (urgent, age, bytes) -> plan; returns rc, fills out/count. */
static int32_t plan(uint32_t n, const int32_t *urgent, const int32_t *age, const int64_t *bytes,
                    const wk6_key *keys, uint64_t frame, uint64_t cap, uint32_t most,
                    int32_t *out, uint32_t *count) {
    int32_t flags[WUS_MOST];
    int64_t b[WUS_MOST];
    for (uint32_t i = 0; i < n; i++) {
        flags[i] = 14 | urgent[i];
        b[i] = bytes[i] < 1 ? 1 : bytes[i];
    }
    return wombatvi_usched_plan_v1(frame, n, flags, age, b, keys, cap, most, out, count);
}

int main(void) {
    int32_t out[WUS_MOST];
    uint32_t count = 0;
    wombatvi_usched_reset_v1();
    {   /* urgent first, then oldest, within the bytes and the count */
        int32_t urgent[] = { 1, 1, 0, 0, 0 }, age[] = { 5, 50, 900, 10, 400 };
        int64_t bytes[] = { 4 * MB, 4 * MB, 4 * MB, 4 * MB, 4 * MB };
        CHECK(plan(5, urgent, age, bytes, NULL, 0, 16 * MB, 64, out, &count) == WUS_OK);
        CHECK(count == 4);
        CHECK(out[0] < 2 && out[1] < 2);
        for (uint32_t i = 0; i < count; i++) CHECK(out[i] != 3);
        CHECK(plan(5, urgent, age, bytes, NULL, 0, 16 * MB, 2, out, &count) == WUS_OK && count == 2);
    }
    {   /* a job bigger than the batch alone: no plan */
        int32_t urgent[] = { 0 }, age[] = { 1 };
        int64_t big[] = { 32 * MB }, none[] = { 0 };
        CHECK(plan(1, urgent, age, big, NULL, 0, 16 * MB, 64, out, &count) == WUS_NO_PLAN && count == 0);
        /* zero bytes cost one, and are taken */
        CHECK(plan(1, urgent, age, none, NULL, 0, 16 * MB, 64, out, &count) == WUS_OK && count == 1 && out[0] == 0);
        CHECK(plan(0, urgent, age, none, NULL, 0, 16 * MB, 64, out, &count) == WUS_NO_PLAN);
    }
    /* invalid arguments */
    CHECK(wombatvi_usched_plan_v1(0, WUS_MOST + 1, out, out, NULL, NULL, 1, 1, out, &count) == WUS_INVALID);
    CHECK(wombatvi_usched_plan_v1(0, 1, out, out, NULL, NULL, 1, 1, out, NULL) == WUS_INVALID);
    CHECK(wombatvi_usched_note_v1(1, 0, 1) == WUS_INVALID);
    CHECK(wombatvi_usched_note_v1(1, 1, 0) == WUS_INVALID);
    {   /* real demand raises a texture through the Fortran predictor */
        wombatvi_usched_reset_v1();
        for (uint64_t f = 10; f <= 16; f += 2) {
            CHECK(wombatvi_usched_note_v1(f, 0x2000, 2) == WUS_OK);
            CHECK(wombatvi_usched_note_v1(f, 0x2000, 2) == WUS_OK); /* twice: one hit */
        }
        int32_t urgent[] = { 0, 0, 0 }, age[] = { 100, 100, 100 };
        int64_t bytes[] = { 8 * MB, 8 * MB, 8 * MB };
        wk6_key keys[] = { { 0x1000, 1 }, { 0x2000, 2 }, { 0x3000, 3 } };
        CHECK(plan(3, urgent, age, bytes, NULL, 17, 8 * MB, 64, out, &count) == WUS_OK && count == 1 && out[0] == 0);
        CHECK(plan(3, urgent, age, bytes, keys, 17, 8 * MB, 64, out, &count) == WUS_OK && count == 1 && out[0] == 1);
        wk6_key other[] = { { 0x1000, 1 }, { 0x2000, 7 }, { 0x3000, 3 } };
        CHECK(plan(3, urgent, age, bytes, other, 17, 8 * MB, 64, out, &count) == WUS_OK && count == 1 && out[0] == 0);
        /* an older frame plans at the history's latest frame (never backwards) */
        CHECK(plan(3, urgent, age, bytes, keys, 16, 8 * MB, 64, out, &count) == WUS_OK);
        uint64_t s[4];
        wombatvi_usched_stats_v1(s);
        CHECK(s[0] == 8 && s[1] == 0 && s[2] == 4);
        printf("stats noted=%llu refused=%llu planned=%llu none=%llu\n",
               (unsigned long long)s[0], (unsigned long long)s[1], (unsigned long long)s[2], (unsigned long long)s[3]);
    }
    wombatvi_usched_reset_v1();
    if (failures) { fprintf(stderr, "upload_sched_check: %d failure(s)\n", failures); return 1; }
    puts("upload_sched_check: PASS");
    return 0;
}
