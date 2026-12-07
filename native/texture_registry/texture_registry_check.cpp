// SPDX-License-Identifier: GPL-3.0-or-later
// RT.A1/A2 registry checks: named cases (including the two defects of the
// address map it replaces), a differential run against a brute-force model,
// and concurrent use.
#include "texture_registry.h"

#include <atomic>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <map>
#include <random>
#include <thread>
#include <vector>

#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>

#define CHECK(x)                                                         \
    do {                                                                 \
        if (!(x)) {                                                      \
            std::fprintf(stderr, "FAIL line %d: %s\n", __LINE__, #x);    \
            std::exit(1);                                                \
        }                                                                \
    } while (0)

static wtr_shape rgba(uint32_t w, uint32_t h, uint32_t levels = 1) {
    wtr_shape s{};
    s.width = w;
    s.dimension = 3;
    s.height = h;
    s.layers = 1;
    s.levels = levels;
    s.format = 28;
    s.samples = 1;
    s.element = 4 * 16 + 1;
    s.canonical = 1;
    return s;
}

static void named_cases() {
    auto *r = wombatvi_texreg_create_v1();
    CHECK(r);
    wtr_shape view = rgba(64, 64), other{};
    uint64_t id = 0;
    CHECK(wombatvi_texreg_mark_v1(r, 0, 0x1000, 16, WTR_TARGET, &view) == -1);
    CHECK(wombatvi_texreg_mark_v1(r, 7, 0x1000, 16, 0, &view) == -1);
    CHECK(wombatvi_texreg_alias_v1(r, 0x1000, &view, 1, &id, &other) == -1);

    // Defect 1 of the replaced map: two targets placed at one address (heap
    // aliasing). The newest is authoritative; releasing it leaves the older.
    CHECK(wombatvi_texreg_mark_v1(r, 11, 0x10000, 0x4000, WTR_TARGET, &view) == 0);
    CHECK(wombatvi_texreg_mark_v1(r, 12, 0x10000, 0x4000, WTR_TARGET, &view) == 0);
    CHECK(wombatvi_texreg_alias_v1(r, 0x10000, &view, 1, &id, &other) == 1 && id == 12);
    // The older is written later: it becomes authoritative.
    CHECK(wombatvi_texreg_wrote_v1(r, 11) > wombatvi_texreg_epoch_v1(r, 12));
    CHECK(wombatvi_texreg_alias_v1(r, 0x10000, &view, 1, &id, &other) == 1 && id == 11);
    wombatvi_texreg_forget_v1(r, 11);
    CHECK(wombatvi_texreg_alias_v1(r, 0x10000, &view, 1, &id, &other) == 1 && id == 12);
    wombatvi_texreg_forget_v1(r, 12);
    CHECK(wombatvi_texreg_alias_v1(r, 0x10000, &view, 1, &id, &other) == -1);

    // Unlike shapes: 0, with the newest target's shape.
    wtr_shape wide = rgba(128, 64);
    CHECK(wombatvi_texreg_mark_v1(r, 13, 0x20000, 0x8000, WTR_TARGET, &wide) == 0);
    CHECK(wombatvi_texreg_alias_v1(r, 0x20000, &view, 1, &id, &other) == 0 && other.width == 128);
    // Depth, block-compressed, non-canonical and multi-level-without-whole are never alike.
    wtr_shape depth = rgba(64, 64);
    depth.flags = WTR_DESC_DEPTH;
    wtr_shape bc = rgba(64, 64);
    bc.element = 8 * 16 + 4;
    wtr_shape odd = rgba(64, 64);
    odd.canonical = 0;
    for (auto [n, s] : {std::pair{21ull, depth}, {22ull, bc}, {23ull, odd}}) {
        wtr_shape v = s.element == bc.element ? bc : view;
        CHECK(wombatvi_texreg_mark_v1(r, n, 0x30000 + n * 0x10000, 0x4000, WTR_TARGET, &s) == 0);
        CHECK(wombatvi_texreg_alias_v1(r, 0x30000 + n * 0x10000, &v, 1, &id, &other) == 0);
    }
    wtr_shape levels = rgba(64, 64, 4);
    CHECK(wombatvi_texreg_mark_v1(r, 30, 0x400000, 0x6000, WTR_TARGET, &levels) == 0);
    CHECK(wombatvi_texreg_alias_v1(r, 0x400000, &levels, 0, &id, &other) == 0);
    CHECK(wombatvi_texreg_alias_v1(r, 0x400000, &levels, 1, &id, &other) == 1 && id == 30);

    // Defect 2 of the replaced map: a long range starting earlier holds an
    // address past a short one that starts in between.
    wtr_hit hit{};
    CHECK(wombatvi_texreg_mark_v1(r, 40, 0x1000000, 0x100000, WTR_TARGET, &view) == 0);
    CHECK(wombatvi_texreg_mark_v1(r, 41, 0x1002000, 0x100, WTR_TARGET, &view) == 0);
    CHECK(wombatvi_texreg_containing_v1(r, 0x1050000, WTR_TARGET, 1, &hit) == 1 && hit.id == 40);
    CHECK(hit.start == 0x1000000 && hit.bytes == 0x100000);
    // Both hold 0x1002010: the newer (41).
    CHECK(wombatvi_texreg_containing_v1(r, 0x1002010, WTR_TARGET, 1, &hit) == 1 && hit.id == 41);
    // Strict: one starting at the address itself is not "inside".
    CHECK(wombatvi_texreg_containing_v1(r, 0x1002000, WTR_TARGET, 1, &hit) == 1 && hit.id == 40);
    CHECK(wombatvi_texreg_containing_v1(r, 0x1002000, WTR_TARGET, 0, &hit) == 1 && hit.id == 41);
    CHECK(wombatvi_texreg_containing_v1(r, 0x1100000, WTR_TARGET, 0, &hit) == 0);
    CHECK(wombatvi_texreg_containing_v1(r, 0x1050000, WTR_HOST_WRITTEN, 0, &hit) == 0);

    // Host-written: flags add up; a new range moves the entry; forget clears all.
    CHECK(wombatvi_texreg_flags_v1(r, 50) == 0 && wombatvi_texreg_wrote_v1(r, 50) == 0);
    CHECK(wombatvi_texreg_mark_v1(r, 50, 0x2000000, 0x1000, WTR_HOST_WRITTEN, nullptr) == 0);
    CHECK(wombatvi_texreg_mark_v1(r, 50, 0, 0, WTR_TARGET, nullptr) == 0);
    CHECK(wombatvi_texreg_flags_v1(r, 50) == (WTR_TARGET | WTR_HOST_WRITTEN));
    CHECK(wombatvi_texreg_containing_v1(r, 0x2000800, WTR_HOST_WRITTEN, 0, &hit) == 1 && hit.id == 50);
    CHECK(wombatvi_texreg_mark_v1(r, 50, 0x3000000, 0x1000, WTR_HOST_WRITTEN, nullptr) == 0);
    CHECK(wombatvi_texreg_containing_v1(r, 0x2000800, WTR_HOST_WRITTEN, 0, &hit) == 0);
    CHECK(wombatvi_texreg_containing_v1(r, 0x3000800, WTR_HOST_WRITTEN, 0, &hit) == 1 && hit.id == 50);
    CHECK(wombatvi_texreg_mark_v1(r, 50, 0x3000000, 0x2000, WTR_HOST_WRITTEN, nullptr) == 0);
    CHECK(wombatvi_texreg_containing_v1(r, 0x3001800, WTR_HOST_WRITTEN, 0, &hit) == 1 && hit.id == 50);
    wombatvi_texreg_forget_v1(r, 50);
    CHECK(wombatvi_texreg_flags_v1(r, 50) == 0 && wombatvi_texreg_epoch_v1(r, 50) == 0);
    CHECK(wombatvi_texreg_containing_v1(r, 0x3001800, WTR_HOST_WRITTEN, 0, &hit) == 0);
    wombatvi_texreg_forget_v1(r, 50);  // twice: no effect
    wombatvi_texreg_destroy_v1(r);
    wombatvi_texreg_destroy_v1(nullptr);
    std::puts("texture registry: named cases (same-address targets, nested ranges, epochs): PASS");
}

// Brute-force model of `containing` and `alias`.
struct Model {
    struct E {
        uint64_t start, bytes, epoch;
        uint32_t flags;
        wtr_shape shape;
    };
    std::map<uint64_t, E> ids;
};

static void differential() {
    std::mt19937_64 rng(20261207);
    auto *r = wombatvi_texreg_create_v1();
    Model m;
    uint64_t epoch_seen = 0;
    const wtr_shape shapes[3] = {rgba(64, 64), rgba(128, 64), rgba(64, 64, 2)};
    for (int step = 0; step < 200000; step++) {
        uint64_t id = 1 + rng() % 300;
        uint64_t start = 0x100000 + (rng() % 64) * 0x1000;
        uint64_t bytes = (rng() % 4 == 0) ? 0 : 0x800 * (1 + rng() % 40);
        switch (rng() % 6) {
        case 0:
        case 1: {
            uint32_t flags = 1 + rng() % 3;
            const wtr_shape *s = rng() % 2 ? &shapes[rng() % 3] : nullptr;
            CHECK(wombatvi_texreg_mark_v1(r, id, start, bytes, flags, s) == 0);
            auto [it, fresh] = m.ids.try_emplace(id, Model::E{0, 0, 0, 0, {}});
            if (fresh) it->second.epoch = wombatvi_texreg_epoch_v1(r, id);
            if (bytes) {
                it->second.start = start;
                it->second.bytes = bytes;
            }
            it->second.flags |= flags;
            if (s) it->second.shape = *s;
            CHECK(it->second.epoch == wombatvi_texreg_epoch_v1(r, id));
            break;
        }
        case 2: {
            uint64_t e = wombatvi_texreg_wrote_v1(r, id);
            auto it = m.ids.find(id);
            CHECK((e == 0) == (it == m.ids.end()));
            if (e) {
                CHECK(e > epoch_seen);
                it->second.epoch = e;
            }
            break;
        }
        case 3:
            wombatvi_texreg_forget_v1(r, id);
            m.ids.erase(id);
            break;
        default: {
            uint64_t address = 0x100000 + rng() % 0x80000;
            uint32_t mask = 1 + rng() % 3, strict = rng() % 2;
            const Model::E *best = nullptr;
            uint64_t best_id = 0;
            for (auto &[i, e] : m.ids) {
                bool in = e.bytes && e.start <= address && address - e.start < e.bytes && (!strict || e.start < address);
                if (in && (e.flags & mask) && (!best || e.epoch > best->epoch)) {
                    best = &e;
                    best_id = i;
                }
            }
            wtr_hit hit{};
            int32_t got = wombatvi_texreg_containing_v1(r, address, mask, strict, &hit);
            CHECK(got == (best ? 1 : 0));
            if (best) CHECK(hit.id == best_id && hit.start == best->start && hit.bytes == best->bytes);
        }
        }
        for (auto &[i, e] : m.ids) epoch_seen = std::max(epoch_seen, e.epoch);
        CHECK(wombatvi_texreg_flags_v1(r, id) == (m.ids.count(id) ? m.ids[id].flags : 0u));
    }
    uint64_t n = 0, ranges = 0, want_ranges = 0;
    wombatvi_texreg_stats_v1(r, &n, &ranges);
    for (auto &[i, e] : m.ids) want_ranges += e.bytes != 0;
    CHECK(n == m.ids.size() && ranges == want_ranges);
    wombatvi_texreg_destroy_v1(r);
    std::puts("texture registry: 200000-step differential against a brute-force model: PASS");
}

static void concurrent() {
    auto *r = wombatvi_texreg_create_v1();
    wtr_shape view = rgba(64, 64);
    std::atomic<bool> bad{false};
    std::vector<std::thread> threads;
    for (int t = 0; t < 8; t++) {
        threads.emplace_back([&, t] {
            std::mt19937_64 rng(t);
            for (int i = 0; i < 50000; i++) {
                // Each thread owns ids t*1000.. so its own records stay checkable.
                uint64_t id = uint64_t(t) * 1000 + 1 + rng() % 50;
                uint64_t start = 0x10000 * (1 + rng() % 16);
                switch (rng() % 4) {
                case 0:
                    if (wombatvi_texreg_mark_v1(r, id, start, 0x8000, WTR_TARGET, &view) != 0) bad = true;
                    if (!(wombatvi_texreg_flags_v1(r, id) & WTR_TARGET)) bad = true;
                    break;
                case 1:
                    wombatvi_texreg_forget_v1(r, id);
                    if (wombatvi_texreg_flags_v1(r, id) != 0) bad = true;
                    break;
                case 2:
                    wombatvi_texreg_wrote_v1(r, id);
                    break;
                default: {
                    uint64_t got = 0;
                    wtr_hit hit{};
                    wombatvi_texreg_alias_v1(r, start, &view, 1, &got, nullptr);
                    if (wombatvi_texreg_containing_v1(r, start + 0x10, WTR_TARGET, 0, &hit) == 1 &&
                        (hit.start > start + 0x10 || start + 0x10 - hit.start >= hit.bytes))
                        bad = true;
                }
                }
            }
        });
    }
    for (auto &t : threads) t.join();
    CHECK(!bad);
    wombatvi_texreg_destroy_v1(r);
    std::puts("texture registry: 8 threads x 50000 operations: PASS");
}

// The lock under contention (RT.A3, 2026-12-07): 8 Win32 threads each mark their
// own ids, read them back and forget them. Every mark must be seen at once
// and every forget must leave nothing; a deadlock fails after 60 s instead of
// hanging.
static void contended() {
    // Win32 threads, as the host's (Rust's) are. (This program passed with
    // either lock; the deadlock showed only in the Rust process, which
    // victory-gpu's the_texture_registry_takes_concurrent_host_threads
    // checks. Kept as a correctness check of the lock's contract.)
    struct Work {
        wombatvi_texreg *r;
        uint64_t t;
        std::atomic<uint64_t> *lost, *left, *finished;
    };
    auto *r = wombatvi_texreg_create_v1();
    std::atomic<uint64_t> lost{0}, left{0}, finished{0};
    Work work[8];
    HANDLE threads[8];
    for (uint64_t t = 0; t < 8; t++) {
        work[t] = Work{r, t, &lost, &left, &finished};
        threads[t] = CreateThread(nullptr, 0, [](void *arg) -> DWORD {
            const Work &w = *static_cast<Work *>(arg);
            for (uint64_t i = 0; i < 100000; i++) {
                const uint64_t id = 0x7000'0000'0000ull + (w.t << 32) + (i << 8);
                const uint64_t start = 0x6000'0000'0000ull + (w.t << 36) + (i << 16);
                if (wombatvi_texreg_mark_v1(w.r, id, start, 4096, WTR_TARGET, nullptr) != 0 ||
                    !(wombatvi_texreg_flags_v1(w.r, id) & WTR_TARGET))
                    (*w.lost)++;
                wombatvi_texreg_forget_v1(w.r, id);
                if (wombatvi_texreg_flags_v1(w.r, id) != 0) (*w.left)++;
            }
            (*w.finished)++;
            return 0;
        }, &work[t], 0, nullptr);
        CHECK(threads[t] != nullptr);
    }
    if (WaitForMultipleObjects(8, threads, TRUE, 60000) != WAIT_OBJECT_0) {
        std::fprintf(stderr, "FAIL: registry threads still waiting after 60 s (deadlock)\n");
        std::_Exit(1);
    }
    for (HANDLE h : threads) CloseHandle(h);
    CHECK(finished.load() == 8);
    CHECK(lost.load() == 0);
    CHECK(left.load() == 0);
    wombatvi_texreg_destroy_v1(r);
    std::puts("texture registry: 8 Win32 threads x 100000 mark/read/forget of their own ids, none lost: PASS");
}
// RT.A3: plans. Identity for a like target at the view's start; otherwise the
// layout engine against the newest target holding the start that has a
// guest layout; counted per kind.
static void plans() {
    auto *r = wombatvi_texreg_create_v1();
    CHECK(r);
    wtl_copy out[64];
    wtr_plan p{};
    uint64_t s0[4] = {}, s1[4] = {};
    wombatvi_texreg_plan_stats_v1(r, s0);
    // 256x256 BC7 target, 9 levels, 64 KiB D; at 0x100000.
    wtr_shape ts = rgba(256, 256, 9);
    ts.format = 98;
    ts.element = 16 * 16 + 4;
    ts.flags = 4;
    CHECK(wombatvi_texreg_mark_v1(r, 1, 0x100000, 131072, WTR_TARGET, &ts) == 0);
    const wtl_desc tg{2, 256, 256, 1, 9, 16, 4, 1, 10, 0};
    CHECK(wombatvi_texreg_describe_v1(r, 99, &tg) == -1);
    const int32_t described = wombatvi_texreg_describe_v1(r, 1, &tg);
    const bool fortran = wombatvi_wtl_available_v1() == 1;
    CHECK(described == (fortran ? WTL_OK : WTL_UNAVAILABLE));
    // A view of 8 levels (128x128) at the target's start.
    wtr_shape vs = ts;
    vs.width = 128;
    vs.height = 128;
    vs.levels = 8;
    vs.flags = 0;
    const wtl_desc vg{2, 128, 128, 1, 8, 16, 4, 1, 10, 0};
    int32_t rc = wombatvi_texreg_plan_v1(r, 0x100000, &vs, &vg, 1, 1, out, 64, &p);
    if (fortran) {
        CHECK(rc == 1 && p.engine == WTR_PLAN_LAYOUT && p.target == 1 && p.matched == 8 && p.count == 8);
        for (int i = 0; i < 8; i++) CHECK(out[i].status == WTL_MATCHED && out[i].target_subresource == i + 1);
    } else {
        CHECK(rc == 0 && p.target == 1 && p.count == 0);
    }
    // Partial plans off: a target, no plan.
    CHECK(wombatvi_texreg_plan_v1(r, 0x100000, &vs, &vg, 1, 0, out, 64, &p) == 0 && p.target == 1);
    // Too small an output: no plan.
    CHECK(wombatvi_texreg_plan_v1(r, 0x100000, &vs, &vg, 1, 1, out, 4, &p) == 0);
    // The whole BC7 chain (compressed: not "like", alias_v1): the layout engine.
    vs = ts;
    vs.flags = 0;
    rc = wombatvi_texreg_plan_v1(r, 0x100000, &vs, &tg, 1, 1, out, 64, &p);
    if (fortran) CHECK(rc == 1 && p.engine == WTR_PLAN_LAYOUT && p.matched == 9);
    // A like view at an uncompressed target's start: identity, no layout needed.
    wtr_shape us = rgba(64, 64, 3);
    us.flags = 1;
    CHECK(wombatvi_texreg_mark_v1(r, 3, 0x400000, 65536, WTR_TARGET, &us) == 0);
    us.flags = 0;
    rc = wombatvi_texreg_plan_v1(r, 0x400000, &us, nullptr, 1, 1, out, 64, &p);
    CHECK(rc == 1 && p.engine == WTR_PLAN_IDENTITY && p.matched == 3 && p.target == 3);
    for (int i = 0; i < 3; i++) CHECK(out[i].target_subresource == i);
    // Nothing there.
    CHECK(wombatvi_texreg_plan_v1(r, 0x10, &vs, &vg, 1, 1, out, 64, &p) == -1);
    // A newer target at the same place without a layout: the older one with
    // a layout is planned.
    CHECK(wombatvi_texreg_mark_v1(r, 2, 0x100000, 131072, WTR_TARGET, &ts) == 0);
    vs.width = 128;
    vs.height = 128;
    vs.levels = 8;
    rc = wombatvi_texreg_plan_v1(r, 0x100000, &vs, &vg, 1, 1, out, 64, &p);
    if (fortran) CHECK(rc == 1 && p.target == 1);
    // Forgotten: the other one without a layout holds the start.
    wombatvi_texreg_forget_v1(r, 1);
    CHECK(wombatvi_texreg_plan_v1(r, 0x100000, &vs, &vg, 1, 1, out, 64, &p) == 0 && p.target == 2);
    wombatvi_texreg_plan_stats_v1(r, s1);
    CHECK(s1[0] - s0[0] == 1);
    CHECK(s1[1] - s0[1] == (fortran ? 3u : 0u));
    CHECK(s1[2] - s0[2] == (fortran ? 25u : 0u));
    wombatvi_texreg_destroy_v1(r);
    std::printf("texture registry: alias plans (identity, layout engine %s): PASS\n",
                fortran ? "built" : "not built, unplanned");
}

int main() {
    named_cases();
    differential();
    concurrent();
    contended();
    plans();
    return 0;
}
