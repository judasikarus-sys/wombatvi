/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: checks for staging_pool.c (hand-worked expected values):
 * resting, reclaim and released blocks, ripe and oldest-block choice, the
 * packing choice, `again`, growth back-off, refusals and double gives.
 */
#include "staging_pool.h"

#include <stdio.h>

static int failures;

#define CHECK(c)                                                         \
    do {                                                                 \
        if (!(c)) {                                                      \
            fprintf(stderr, "%s:%d: CHECK(%s) failed\n", __FILE__, __LINE__, #c); \
            ++failures;                                                  \
        }                                                                \
    } while (0)

enum { BLOCK = 1 << 20, REST = 2500 };

static wsp_request req(uint64_t len, uint64_t now, uint64_t started, uint64_t finished, uint64_t ahead, uint32_t pack) {
    return (wsp_request){len, 512, now, started, finished, ahead, pack, 0};
}

static uint64_t stat(const wombatvi_staging_pool *p, int i) {
    uint64_t s[WSP_STATS];
    wombatvi_wsp_stats_v1(p, s);
    return s[i];
}

int main(void) {
    wombatvi_staging_pool *p = wombatvi_wsp_create_v1(BLOCK, 2, REST);
    wsp_result r;
    wsp_request q = req(BLOCK / 4, 0, 0, 0, 0, 0);
    /* Empty pool: a block is needed; too big (over half a block) is refused. */
    CHECK(wombatvi_wsp_take_v1(p, &q, &r) == WSP_NEED_BLOCK);
    wsp_request big = req(BLOCK / 2 + 512, 0, 0, 0, 0, 0);
    CHECK(wombatvi_wsp_take_v1(p, &big, &r) == WSP_NONE);
    /* Back-off: no growth for 500 ms after a failure. */
    wombatvi_wsp_grow_failed_v1(p, 10);
    CHECK(!wombatvi_wsp_grow_allowed_v1(p, 509) && wombatvi_wsp_grow_allowed_v1(p, 510));
    q.now = 100;
    CHECK(wombatvi_wsp_take_v1(p, &q, &r) == WSP_NONE);
    q.now = 600;
    CHECK(wombatvi_wsp_take_v1(p, &q, &r) == WSP_NEED_BLOCK);
    CHECK(wombatvi_wsp_add_v1(p, 0, 600) == 0);
    CHECK(wombatvi_wsp_take_from_v1(p, 0, &q, &r) == WSP_OK && r.block == 0 && r.start == 0 && !r.again);
    CHECK(wombatvi_wsp_take_v1(p, &q, &r) == WSP_OK && r.block == 0 && r.start == BLOCK / 4 && !r.again);
    /* Given back at 1000: resting, not room, until 1000 + REST. */
    CHECK(wombatvi_wsp_give_v1(p, 0, 0, BLOCK / 4, 1000) == WSP_OK);
    CHECK(stat(p, 1) == 1 && stat(p, 2) == BLOCK / 4);
    uint64_t released[8], count = 9;
    CHECK(wombatvi_wsp_reclaim_v1(p, 1000 + REST - 1, 2, 0, released, 8, &count) == WSP_OK && count == 0);
    CHECK(stat(p, 1) == 1);
    CHECK(wombatvi_wsp_reclaim_v1(p, 1000 + REST, 2, 0, released, 8, &count) == WSP_OK && count == 0);
    CHECK(stat(p, 1) == 0 && stat(p, 2) == 0);
    /* Taken again: the tightest place is [0, BLOCK/4) (exact), handed out before. */
    CHECK(wombatvi_wsp_take_v1(p, &q, &r) == WSP_OK && r.start == 0 && r.again);
    /* A double give is refused when it rests out. */
    CHECK(wombatvi_wsp_give_v1(p, 0, 0, BLOCK / 4, 4000) == WSP_OK);
    CHECK(wombatvi_wsp_give_v1(p, 0, 0, BLOCK / 4, 4000) == WSP_OK);
    CHECK(wombatvi_wsp_reclaim_v1(p, 4000 + REST, 2, 0, released, 8, &count) == WSP_INVALID);
    wombatvi_wsp_destroy_v1(p);

    /* Ripe blocks: made under submission 5 is ripe once 5 has finished; with
     * none ripe, the oldest with room; packing takes the fullest ripe one. */
    p = wombatvi_wsp_create_v1(BLOCK, 8, REST);
    CHECK(wombatvi_wsp_add_v1(p, 5, 0) == 0);
    CHECK(wombatvi_wsp_add_v1(p, 3, 0) == 1);
    CHECK(wombatvi_wsp_add_v1(p, 1, 0) == 2);
    wsp_request ripe = req(BLOCK / 2, 0, 6, 4, 2, 0);
    CHECK(wombatvi_wsp_take_v1(p, &ripe, &r) == WSP_OK && r.block == 1 && !r.unripe); /* 3 <= 4, first ripe */
    CHECK(r.want_ahead == 0); /* blocks 0 and 2 still empty */
    ripe.finished = 2;
    CHECK(wombatvi_wsp_take_v1(p, &ripe, &r) == WSP_OK && r.block == 2 && !r.unripe); /* 1 <= 2: ripe */
    CHECK(r.want_ahead == 1); /* one empty block left, two wanted */
    ripe.finished = 0;
    CHECK(wombatvi_wsp_take_v1(p, &ripe, &r) == WSP_OK && r.block == 2 && r.unripe); /* none ripe: oldest (1) */
    wsp_request packed = req(BLOCK / 8, 0, 0, 10, 2, 1);
    CHECK(wombatvi_wsp_take_v1(p, &packed, &r) == WSP_OK && r.block == 1); /* block 2 full; 1 fuller than 0 */
    /* A whole block with ahead > 0 is allowed; without, refused. */
    wsp_request whole = req(BLOCK, 0, 0, 10, 2, 0);
    CHECK(wombatvi_wsp_take_v1(p, &whole, &r) == WSP_OK && r.block == 0);
    whole.ahead = 0;
    CHECK(wombatvi_wsp_take_v1(p, &whole, &r) == WSP_NONE);
    /* Everything back; a sweep keeps `limit` empty blocks and names the rest. */
    CHECK(wombatvi_wsp_give_v1(p, 0, 0, BLOCK, 0) == WSP_OK);
    CHECK(wombatvi_wsp_give_v1(p, 1, 0, BLOCK / 2, 0) == WSP_OK);
    CHECK(wombatvi_wsp_give_v1(p, 1, BLOCK / 2, BLOCK / 8, 0) == WSP_OK);
    CHECK(wombatvi_wsp_give_v1(p, 2, 0, BLOCK / 2, 0) == WSP_OK);
    CHECK(wombatvi_wsp_give_v1(p, 2, BLOCK / 2, BLOCK / 2, 0) == WSP_OK);
    CHECK(wombatvi_wsp_reclaim_v1(p, REST, 1, 1, released, 8, &count) == WSP_OK);
    CHECK(count == 2 && released[0] == 1 && released[1] == 2 && stat(p, 0) == 1 && stat(p, 3) == 1);
    uint64_t info[WSP_BLOCK_INFO];
    wombatvi_wsp_block_v1(p, 1, info);
    CHECK(info[0] == 0);
    /* The lowest free slot is used again. */
    CHECK(wombatvi_wsp_add_v1(p, 9, 0) == 1);
    wombatvi_wsp_block_v1(p, 1, info);
    CHECK(info[0] == 1 && info[1] == 9 && info[3] == 0 && info[4] == BLOCK && info[6] == 1);
    wombatvi_wsp_destroy_v1(p);
    CHECK(wombatvi_wsp_create_v1(0, 1, 1) == NULL);

    /* The boundary: a block made under submission 4 is ripe once 4 has
     * finished (made == finished), so it is the first ripe block. */
    p = wombatvi_wsp_create_v1(BLOCK, 8, REST);
    CHECK(wombatvi_wsp_add_v1(p, 4, 0) == 0);
    CHECK(wombatvi_wsp_add_v1(p, 2, 0) == 1);
    wsp_request edge = req(BLOCK / 4, 0, 5, 4, 2, 0);
    CHECK(wombatvi_wsp_take_v1(p, &edge, &r) == WSP_OK && r.block == 0 && !r.unripe);
    edge.finished = 3;
    CHECK(wombatvi_wsp_take_v1(p, &edge, &r) == WSP_OK && r.block == 1 && !r.unripe);
    wombatvi_wsp_destroy_v1(p);

    /* Fenced rest (v2): given back while submission 7 had begun, a piece is
     * free only once it has rested by time AND submission 7 has finished;
     * the queue stays in order (a later piece with an older fence waits). */
    p = wombatvi_wsp_create_v1(BLOCK, 8, REST);
    CHECK(wombatvi_wsp_add_v1(p, 0, 0) == 0);
    q = req(BLOCK / 4, 0, 0, 0, 0, 0);
    CHECK(wombatvi_wsp_take_v1(p, &q, &r) == WSP_OK && r.start == 0);
    CHECK(wombatvi_wsp_take_v1(p, &q, &r) == WSP_OK && r.start == BLOCK / 4);
    CHECK(wombatvi_wsp_give_v2(p, 0, 0, BLOCK / 4, 100, 7) == WSP_OK);
    CHECK(wombatvi_wsp_give_v2(p, 0, BLOCK / 4, BLOCK / 4, 100, 3) == WSP_OK);
    CHECK(wombatvi_wsp_reclaim_v2(p, 100 + REST - 1, 99, 8, 0, released, 8, &count) == WSP_OK);
    CHECK(stat(p, 1) == 2 && wombatvi_wsp_fence_waits_v2(p) == 0); /* time not yet: no fence wait */
    CHECK(wombatvi_wsp_reclaim_v2(p, 100 + REST, 6, 8, 0, released, 8, &count) == WSP_OK);
    CHECK(stat(p, 1) == 2 && wombatvi_wsp_fence_waits_v2(p) == 1); /* rested, 7 still runs: held */
    CHECK(wombatvi_wsp_reclaim_v2(p, 100 + 10 * REST, 6, 8, 0, released, 8, &count) == WSP_OK);
    CHECK(stat(p, 1) == 2 && wombatvi_wsp_fence_waits_v2(p) == 2); /* however long: held */
    CHECK(wombatvi_wsp_reclaim_v2(p, 100 + REST, 7, 8, 0, released, 8, &count) == WSP_OK);
    CHECK(stat(p, 1) == 0 && stat(p, 2) == 0); /* 7 finished: both free */
    wombatvi_wsp_block_v1(p, 0, info);
    CHECK(info[4] == BLOCK);
    /* v1 is v2 with fence 0 and nothing running. */
    CHECK(wombatvi_wsp_take_v1(p, &q, &r) == WSP_OK);
    CHECK(wombatvi_wsp_give_v1(p, 0, r.start, BLOCK / 4, 0) == WSP_OK);
    CHECK(wombatvi_wsp_reclaim_v2(p, REST, 0, 8, 0, released, 8, &count) == WSP_OK && stat(p, 1) == 0);
    CHECK(wombatvi_wsp_take_v1(p, &q, &r) == WSP_OK);
    CHECK(wombatvi_wsp_give_v2(p, 0, r.start, BLOCK / 4, 0, 5) == WSP_OK);
    CHECK(wombatvi_wsp_reclaim_v1(p, REST, 8, 0, released, 8, &count) == WSP_OK && stat(p, 1) == 0);
    CHECK(wombatvi_wsp_fence_waits_v2(NULL) == 0);
    wombatvi_wsp_destroy_v1(p);

    if (failures) {
        fprintf(stderr, "staging_pool: %d failures\n", failures);
        return 1;
    }
    printf("staging_pool: resting, reclaim, ripe/oldest/packed choice, again, back-off and refusals as expected\n");
    return 0;
}
