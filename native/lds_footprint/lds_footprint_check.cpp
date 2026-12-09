// SPDX-License-Identifier: AGPL-3.0-or-later
// SHADER.WAVE64.NATIVE: checks of the LDS footprint prover (lds_footprint.h).
// Named cases, then a randomized soundness check: every value a concrete run of
// a random graph produces lies inside the interval the prover gives its node.
#include "lds_footprint.h"

#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <iterator>
#include <random>
#include <vector>

namespace {
int failures = 0;
void check(bool ok, const char* what) {
    if (!ok) {
        std::fprintf(stderr, "FAIL: %s\n", what);
        ++failures;
    }
}

struct G {
    std::vector<wlf_node> nodes;
    std::vector<uint32_t> args;
    std::vector<wlf_access> acc;
    uint32_t add(uint32_t op, uint32_t a = 0, uint32_t b = 0, uint32_t c = 0) {
        nodes.push_back({op, a, b, c});
        return static_cast<uint32_t>(nodes.size() - 1);
    }
    uint32_t k(uint32_t v) { return add(WLF_CONST, v); }
    uint32_t join(std::initializer_list<uint32_t> xs) {
        const auto at = static_cast<uint32_t>(args.size());
        args.insert(args.end(), xs);
        return add(WLF_JOIN, at, static_cast<uint32_t>(xs.size()));
    }
    void access(uint32_t address, uint32_t offset, uint32_t bytes) { acc.push_back({address, offset, bytes, 0}); }
    int32_t run(uint64_t& end, uint32_t& failed) const {
        return wombatvi_lds_footprint_v1(nodes.data(), static_cast<uint32_t>(nodes.size()), args.data(),
                                         static_cast<uint32_t>(args.size()), acc.data(),
                                         static_cast<uint32_t>(acc.size()), &end, &failed);
    }
};

void named() {
    uint64_t end = 0;
    uint32_t failed = 0;
    {
        G g; // nothing touched
        check(g.run(end, failed) == WLF_PROVEN && end == 0, "no accesses");
    }
    {
        G g; // ds_write2_b32 v1(=0), offset0:2 offset1:3 and ds_add_rtn_u32 0 offset:4
        const uint32_t zero = g.k(0);
        g.access(zero, 8, 4);
        g.access(zero, 12, 4);
        g.access(zero, 4, 4);
        check(g.run(end, failed) == WLF_PROVEN && end == 16, "constant addresses");
    }
    {
        G g; // the compaction bitmap: ((t >> 3) & 0x1ffffffc) + 16, t < 1024
        const uint32_t t = g.add(WLF_RANGE, 0, 1023);
        const uint32_t w = g.add(WLF_AND, g.add(WLF_SHR, t, g.k(3)), g.k(0x1ffffffc));
        g.access(w, 16, 4);
        check(g.run(end, failed) == WLF_PROVEN && end == 144, "thread-indexed bitmap word");
    }
    {
        G g; // t + 0xfffffff0 may wrap: not bounded
        const uint32_t t = g.add(WLF_RANGE, 0, 1023);
        g.access(g.add(WLF_ADD, t, g.k(0xfffffff0u)), 0, 4);
        check(g.run(end, failed) == WLF_UNBOUNDED && failed == 0, "a sum that may wrap");
    }
    {
        G g; // i = phi(0, i + 4): grows without end
        const uint32_t zero = g.k(0), four = g.k(4);
        const uint32_t i = g.join({zero, 3});
        check(i == 2, "node numbering");
        const uint32_t next = g.add(WLF_ADD, i, four);
        check(next == 3, "node numbering");
        g.access(i, 0, 4);
        check(g.run(end, failed) == WLF_UNBOUNDED && failed == 0, "an unbounded induction");
    }
    {
        G g; // j = phi(0, (j + 4) & 0xfc): bounded by its mask
        const uint32_t zero = g.k(0), four = g.k(4), mask = g.k(0xfc);
        const uint32_t j = g.join({zero, 5});
        const uint32_t sum = g.add(WLF_ADD, j, four);
        const uint32_t masked = g.add(WLF_AND, sum, mask);
        check(masked == 5, "node numbering");
        g.access(j, 0, 4);
        check(g.run(end, failed) == WLF_PROVEN && end == 256, "a masked induction");
    }
    {
        G g; // an unknown value as an address
        const uint32_t zero = g.k(0);
        g.access(zero, 0, 4);
        g.access(g.add(WLF_UNKNOWN), 0, 4);
        check(g.run(end, failed) == WLF_UNBOUNDED && failed == 1, "an unknown address");
    }
    {
        G g; // a value defined only by itself (no base): never bounded
        const uint32_t j = g.join({0});
        g.access(j, 0, 4);
        check(g.run(end, failed) == WLF_UNBOUNDED, "a value without a base");
    }
    {
        G g; // 1 << t, t < 1024: the amount's low 5 bits, so up to 1 << 31
        const uint32_t t = g.add(WLF_RANGE, 0, 1023);
        g.access(g.add(WLF_SHL, g.k(1), t), 0, 4);
        check(g.run(end, failed) == WLF_PROVEN && end == (1ull << 31) + 4, "shift amounts use 5 bits");
    }
    {
        G g; // v_bfe_u32 t, 2, 5 <= 31; exact for constants
        const uint32_t t = g.add(WLF_RANGE, 0, 1023);
        g.access(g.add(WLF_BFE_U, t, g.k(2), g.k(5)), 0, 4);
        g.access(g.add(WLF_BFE_U, g.k(0xabcd), g.k(4), g.k(8)), 0, 1);
        check(g.run(end, failed) == WLF_PROVEN && end == 0xbc + 1, "bit-field extracts");
    }
    {
        G g; // signed min of something that may be negative: not bounded
        const uint32_t t = g.add(WLF_RANGE, 0, 0x80000000u);
        g.access(g.add(WLF_MIN_I, t, g.k(16)), 0, 4);
        check(g.run(end, failed) == WLF_UNBOUNDED, "signed min of a possibly negative value");
        G h;
        const uint32_t u = h.add(WLF_RANGE, 0, 1023);
        h.access(h.add(WLF_MIN_I, u, h.k(16)), 0, 4);
        check(h.run(end, failed) == WLF_PROVEN && end == 20, "signed min of non-negative values");
    }
    {
        G g; // the subtraction that cannot go below zero, and one that can
        const uint32_t t = g.add(WLF_RANGE, 64, 127);
        g.access(g.add(WLF_SUB, t, g.k(64)), 0, 4);
        check(g.run(end, failed) == WLF_PROVEN && end == 63 + 4, "a subtraction that stays >= 0");
        G h;
        const uint32_t u = h.add(WLF_RANGE, 0, 127);
        h.access(h.add(WLF_SUB, u, h.k(64)), 0, 4);
        check(h.run(end, failed) == WLF_UNBOUNDED, "a subtraction that may wrap");
    }
    {
        G g; // a register written only where some lanes run, joined with its unwritten value
        const uint32_t none = g.add(WLF_UNDEFINED);
        const uint32_t t = g.add(WLF_RANGE, 0, 255);
        g.access(g.join({g.add(WLF_SHL, t, g.k(2)), none}), 0, 4);
        check(g.run(end, failed) == WLF_PROVEN && end == 1024, "a join with an unwritten value");
        G h; // only the unwritten value, or arithmetic on it: nothing to prove
        const uint32_t n = h.add(WLF_UNDEFINED);
        h.access(n, 0, 4);
        check(h.run(end, failed) == WLF_UNBOUNDED && failed == 0, "an unwritten address");
        G j;
        const uint32_t m = j.add(WLF_UNDEFINED);
        j.access(j.add(WLF_ADD, m, j.k(4)), 0, 4);
        check(j.run(end, failed) == WLF_UNBOUNDED, "arithmetic on an unwritten value");
    }
    // Malformed input.
    {
        G g;
        g.add(99);
        check(g.run(end, failed) == WLF_INVALID, "a bad op");
        G h;
        h.add(WLF_ADD, 0, 7);
        check(h.run(end, failed) == WLF_INVALID, "an operand out of range");
        G j;
        j.add(WLF_JOIN, 0, 0);
        check(j.run(end, failed) == WLF_INVALID, "an empty join");
        G r;
        r.add(WLF_RANGE, 5, 4);
        check(r.run(end, failed) == WLF_INVALID, "an inverted range");
        G a;
        a.k(0);
        a.access(0, 0, 0);
        check(a.run(end, failed) == WLF_INVALID, "an access of no bytes");
        G b;
        b.k(0);
        b.access(0, 0, 17);
        check(b.run(end, failed) == WLF_INVALID, "an access too wide");
        G c;
        c.k(0);
        c.access(1, 0, 4);
        check(c.run(end, failed) == WLF_INVALID, "an access of a missing node");
        check(wombatvi_lds_footprint_v1(nullptr, 1, nullptr, 0, nullptr, 0, &end, &failed) == WLF_INVALID,
              "a null node list");
        check(wombatvi_lds_footprint_v1(nullptr, 0, nullptr, 0, nullptr, 0, nullptr, &failed) == WLF_INVALID,
              "a null result");
    }
    std::puts(failures ? "LDS footprint named cases FAILED" : "LDS footprint named cases PASS");
}

// The prover's interval of node `x`, when bounded: the high end from an access of it, the low
// end as the largest c for which x - c is proven not to wrap.
bool bounds(const G& g, uint32_t x, uint64_t& lo, uint64_t& hi) {
    G h = g;
    h.acc.assign(1, {x, 0, 1, 0});
    uint64_t e = 0;
    uint32_t f = 0;
    if (h.run(e, f) != WLF_PROVEN) return false;
    hi = e - 1;
    uint64_t good = 0, bad = hi + 1;
    while (bad - good > 1) {
        const uint64_t mid = good + (bad - good) / 2;
        G s = g;
        const uint32_t d = s.add(WLF_SUB, x, s.k(static_cast<uint32_t>(mid)));
        s.acc.assign(1, {d, 0, 1, 0});
        (s.run(e, f) == WLF_PROVEN ? good : bad) = mid;
    }
    lo = good;
    return true;
}

// x op y over two small intervals: the prover's bounds against every pair's result.
void exactness() {
    std::mt19937 rng(0xb17b17u);
    const uint32_t ops[] = {WLF_AND, WLF_OR, WLF_XOR, WLF_MIN_U, WLF_MAX_U, WLF_ADD, WLF_SHR};
    uint64_t cases = 0;
    for (int round = 0; round < 3000; ++round) {
        const uint32_t op = ops[rng() % std::size(ops)];
        auto base = [&] {
            switch (rng() % 3) {
            case 0: return static_cast<uint32_t>(rng() % 512);
            case 1: return static_cast<uint32_t>(rng());
            default: return static_cast<uint32_t>(0xffffffffu - rng() % 512);
            }
        };
        const uint32_t a = base(), c = base();
        const uint32_t b = a + std::min<uint32_t>(rng() % 48, 0xffffffffu - a);
        const uint32_t d = op == WLF_SHR ? 0 : c + std::min<uint32_t>(rng() % 48, 0xffffffffu - c);
        const uint32_t c2 = op == WLF_SHR ? rng() % 32 : c;
        const uint32_t d2 = op == WLF_SHR ? c2 + rng() % (32 - c2) : d;
        uint64_t lo = UINT64_MAX, hi = 0;
        bool wraps = false;
        for (uint64_t x = a; x <= b; ++x)
            for (uint64_t y = c2; y <= d2; ++y) {
                uint64_t r = 0;
                switch (op) {
                case WLF_AND: r = x & y; break;
                case WLF_OR: r = x | y; break;
                case WLF_XOR: r = x ^ y; break;
                case WLF_MIN_U: r = std::min(x, y); break;
                case WLF_MAX_U: r = std::max(x, y); break;
                case WLF_ADD: r = x + y; wraps |= r > 0xffffffffu; r &= 0xffffffffu; break;
                case WLF_SHR: r = x >> (y & 31); break;
                }
                lo = std::min(lo, r);
                hi = std::max(hi, r);
            }
        G g;
        const uint32_t x = g.add(WLF_RANGE, a, b), y = g.add(WLF_RANGE, c2, d2);
        const uint32_t z = g.add(op, x, y);
        uint64_t plo = 0, phi = 0;
        if (!bounds(g, z, plo, phi)) {
            // only a result that may wrap, or reach the top value, is left unbounded
            check(wraps || hi == 0xffffffffu, "an exact interval refused");
            continue;
        }
        if (plo > lo || phi < hi) {
            std::fprintf(stderr, "op %u [%u,%u] [%u,%u]: proven [%llu,%llu] true [%llu,%llu]\n", op, a, b, c2, d2,
                         static_cast<unsigned long long>(plo), static_cast<unsigned long long>(phi),
                         static_cast<unsigned long long>(lo), static_cast<unsigned long long>(hi));
            check(false, "an interval that leaves out a result");
            return;
        }
        if (!wraps && (plo != lo || phi != hi)) {
            std::fprintf(stderr, "op %u [%u,%u] [%u,%u]: proven [%llu,%llu] true [%llu,%llu]\n", op, a, b, c2, d2,
                         static_cast<unsigned long long>(plo), static_cast<unsigned long long>(phi),
                         static_cast<unsigned long long>(lo), static_cast<unsigned long long>(hi));
            check(false, "an interval wider than the results");
            return;
        }
        ++cases;
    }
    std::printf("LDS footprint exact bit and min/max intervals PASS cases=%llu\n", static_cast<unsigned long long>(cases));
}

// The concrete semantics, for the randomized check.
uint32_t eval(const wlf_node& n, const std::vector<uint32_t>& v, const std::vector<uint32_t>& args, std::mt19937& rng,
              uint32_t leaf) {
    const auto a = [&] { return v[n.a]; };
    const auto b = [&] { return v[n.b]; };
    switch (n.op) {
    case WLF_UNKNOWN: return static_cast<uint32_t>(rng());
    case WLF_CONST: return n.a;
    case WLF_RANGE: return n.a + leaf % (n.b - n.a + 1ull);
    case WLF_COPY: return a();
    case WLF_ADD: return a() + b();
    case WLF_SUB: return a() - b();
    case WLF_MUL: return a() * b();
    case WLF_AND: return a() & b();
    case WLF_OR: return a() | b();
    case WLF_XOR: return a() ^ b();
    case WLF_SHL: return a() << (b() & 31);
    case WLF_SHR: return a() >> (b() & 31);
    case WLF_MIN_U: return a() < b() ? a() : b();
    case WLF_MAX_U: return a() > b() ? a() : b();
    case WLF_MIN_I: return static_cast<int32_t>(a()) < static_cast<int32_t>(b()) ? a() : b();
    case WLF_MAX_I: return static_cast<int32_t>(a()) > static_cast<int32_t>(b()) ? a() : b();
    case WLF_JOIN: return v[args[n.a + rng() % n.b]];
    case WLF_BFE_U: {
        const uint32_t w = v[n.c] & 31;
        return a() >> (b() & 31) & static_cast<uint32_t>((1ull << w) - 1);
    }
    default: std::abort();
    }
}

void randomized() {
    std::mt19937 rng(0x5eed1234u);
    const uint32_t kConsts[] = {0, 1, 2, 3, 4, 5, 8, 16, 31, 32, 33, 63, 64, 255, 256, 1023, 0x1ffffffc, 0x7fffffff,
                                0x80000000u, 0xfffffff0u, 0xffffffffu};
    uint64_t checked = 0;
    for (int round = 0; round < 4000; ++round) {
        G g;
        const uint32_t count = 4 + rng() % 40;
        for (uint32_t i = 0; i < count; ++i) {
            const uint32_t pick = i < 3 ? rng() % 3 : rng() % 18;
            if (pick == 0 || i == 0) {
                g.k(kConsts[rng() % std::size(kConsts)]);
            } else if (pick == 1) {
                const uint32_t lo = rng() % 2 ? 0 : rng() % 4096;
                g.add(WLF_RANGE, lo, lo + rng() % (rng() % 2 ? 64 : 70000));
            } else if (pick == 2) {
                g.add(WLF_UNKNOWN);
            } else {
                // an operation on earlier nodes (no loops: a run evaluates in order)
                const uint32_t op = 3 + rng() % (WLF_BFE_U + 1 - 3);
                const uint32_t x = rng() % i, y = rng() % i, z = rng() % i;
                if (op == WLF_JOIN) {
                    g.join({x, y, z});
                } else {
                    g.add(op, x, y, z);
                }
            }
        }
        for (uint32_t i = 0; i < count; ++i) g.access(i, rng() % 64, 1 + rng() % 16);
        uint64_t end = 0;
        uint32_t failed = 0;
        const int32_t r = g.run(end, failed);
        if (r != WLF_PROVEN && r != WLF_UNBOUNDED) {
            check(false, "randomized graph rejected");
            continue;
        }
        // Each node alone as the only access tells its bound: re-run per node.
        std::vector<uint64_t> hi(count, UINT64_MAX);
        for (uint32_t i = 0; i < count; ++i) {
            G one = g;
            one.acc.assign(1, {i, 0, 1, 0});
            uint64_t e = 0;
            uint32_t f = 0;
            if (one.run(e, f) == WLF_PROVEN) hi[i] = e - 1;
        }
        for (int sample = 0; sample < 64; ++sample) {
            std::vector<uint32_t> v(count);
            for (uint32_t i = 0; i < count; ++i) {
                v[i] = eval(g.nodes[i], v, g.args, rng, static_cast<uint32_t>(rng()));
                if (hi[i] != UINT64_MAX && v[i] > hi[i]) {
                    std::fprintf(stderr, "round %d node %u op %u value %u above bound %llu\n", round, i,
                                 g.nodes[i].op, v[i], static_cast<unsigned long long>(hi[i]));
                    check(false, "a concrete value outside its interval");
                    return;
                }
                ++checked;
            }
            if (r == WLF_PROVEN) {
                for (const auto& a : g.acc)
                    if (uint64_t{v[a.address]} + a.offset + a.bytes > end) {
                        check(false, "a concrete access past the proven end");
                        return;
                    }
            }
        }
    }
    std::printf("LDS footprint randomized soundness PASS values=%llu\n", static_cast<unsigned long long>(checked));
}

// Loops: joins may name later nodes (back edges, as phis do). A concrete run goes round the
// graph many times; a join takes one of its operands already given a value (this round or
// an earlier one). Every value seen must lie inside the prover's interval.
void randomized_loops() {
    std::mt19937 rng(0x100b5u);
    const uint32_t kConsts[] = {0, 1, 2, 3, 4, 8, 16, 31, 64, 0xfc, 0x3ff, 0x1ffffffc};
    uint64_t checked = 0, bounded = 0;
    for (int round = 0; round < 3000; ++round) {
        G g;
        const uint32_t count = 6 + rng() % 24;
        // reserve the join operand slots: filled once every node exists
        std::vector<std::pair<uint32_t, uint32_t>> joins;
        for (uint32_t i = 0; i < count; ++i) {
            const uint32_t pick = i < 2 ? rng() % 2 : rng() % 12;
            if (pick == 0 || i == 0) {
                g.k(kConsts[rng() % std::size(kConsts)]);
            } else if (pick == 1) {
                g.add(WLF_RANGE, 0, rng() % 1024);
            } else if (pick <= 4) {
                joins.push_back({g.join({0, 0}), i});
            } else {
                const uint32_t ops[] = {WLF_ADD, WLF_AND, WLF_OR, WLF_SHR, WLF_SHL, WLF_MIN_U, WLF_SUB, WLF_BFE_U};
                g.add(ops[rng() % std::size(ops)], rng() % i, rng() % i, rng() % i);
            }
        }
        for (const auto& [node, at] : joins) {
            const uint32_t slot = g.nodes[node].a;
            g.args[slot] = rng() % at;           // an earlier operand (the loop's entry)
            g.args[slot + 1] = rng() % count;    // any node: often a back edge
        }
        std::vector<uint64_t> lo(count, 0), hi(count, UINT64_MAX);
        std::vector<bool> known(count, false);
        for (uint32_t i = 0; i < count; ++i) {
            known[i] = bounds(g, i, lo[i], hi[i]);
            bounded += known[i] && g.nodes[i].op == WLF_JOIN;
        }
        std::vector<uint32_t> v(count, 0);
        std::vector<bool> given(count, false);
        for (int turn = 0; turn < 40; ++turn) {
            for (uint32_t i = 0; i < count; ++i) {
                const wlf_node& n = g.nodes[i];
                if (n.op == WLF_JOIN) {
                    const uint32_t x = g.args[n.a], y = g.args[n.a + 1];
                    const bool gx = given[x] && (x < i || turn > 0), gy = given[y] && (y < i || turn > 0);
                    if (!gx && !gy) continue;
                    v[i] = gx && gy ? v[rng() % 2 ? x : y] : v[gx ? x : y];
                } else {
                    // (an operation runs once its operands have values)
                    const bool three = n.op == WLF_BFE_U, two = n.op != WLF_CONST && n.op != WLF_RANGE;
                    if (two && (!given[n.a] || !given[n.b] || (three && !given[n.c]))) continue;
                    v[i] = eval(n, v, g.args, rng, static_cast<uint32_t>(rng()));
                }
                given[i] = true;
                if (known[i] && (v[i] < lo[i] || v[i] > hi[i])) {
                    std::fprintf(stderr, "loops round %d node %u op %u value %u outside [%llu,%llu]\n", round, i,
                                 n.op, v[i], static_cast<unsigned long long>(lo[i]),
                                 static_cast<unsigned long long>(hi[i]));
                    check(false, "a value of a loop outside its interval");
                    return;
                }
                ++checked;
            }
        }
    }
    std::printf("LDS footprint randomized loops soundness PASS values=%llu bounded joins=%llu\n",
                static_cast<unsigned long long>(checked), static_cast<unsigned long long>(bounded));
}

} // namespace

int main() {
    named();
    exactness();
    randomized();
    randomized_loops();
    if (failures) {
        std::fprintf(stderr, "LDS footprint check: %d failure(s)\n", failures);
        return 1;
    }
    std::puts("LDS footprint check PASS");
    return 0;
}
