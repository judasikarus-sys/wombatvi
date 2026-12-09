// SPDX-License-Identifier: AGPL-3.0-or-later
// SHADER.WAVE64.NATIVE LDS footprint prover. See lds_footprint.h. Original WOMBATVI code.
#include "lds_footprint.h"

#include <algorithm>
#include <cstdint>
#include <new>
#include <vector>

namespace {

constexpr uint64_t kMax = 0xFFFF'FFFFull;
// Growths of one value before its bounds are widened (loops).
constexpr uint8_t kWiden = 4;

// An unsigned interval of 32-bit values; `set` false: no value yet (bottom).
struct Iv {
    uint64_t lo = 0, hi = 0;
    bool set = false;
    bool operator==(const Iv&) const = default;
};

constexpr Iv top() noexcept { return {0, kMax, true}; }
constexpr Iv exact(uint64_t v) noexcept { return {v, v, true}; }
constexpr Iv range(uint64_t lo, uint64_t hi) noexcept { return hi > kMax ? top() : Iv{lo, hi, true}; }
constexpr bool single(const Iv& v) noexcept { return v.lo == v.hi; }

Iv join(const Iv& a, const Iv& b) noexcept {
    if (!a.set) return b;
    if (!b.set) return a;
    return {std::min(a.lo, b.lo), std::max(a.hi, b.hi), true};
}

// The smallest 2^k - 1 at or above v.
uint64_t smear(uint64_t v) noexcept {
    v |= v >> 1; v |= v >> 2; v |= v >> 4; v |= v >> 8; v |= v >> 16;
    return v & kMax;
}

// A shift amount or bit-field operand: its low 5 bits.
Iv low5(const Iv& v) noexcept {
    if (single(v)) return exact(v.lo & 31);
    if (v.hi <= 31) return v;
    return {0, 31, true};
}

Iv add(const Iv& a, const Iv& b) noexcept { return range(a.lo + b.lo, a.hi + b.hi); }

Iv sub(const Iv& a, const Iv& b) noexcept {
    if (a.lo >= b.hi) return {a.lo - b.hi, a.hi - b.lo, true};
    return top();
}

Iv mul(const Iv& a, const Iv& b) noexcept {
    const unsigned __int128 hi = static_cast<unsigned __int128>(a.hi) * b.hi;
    if (hi > kMax) return top();
    return {a.lo * b.lo, static_cast<uint64_t>(hi), true};
}

// The least and greatest x op y for x in [a, b], y in [c, d] (32-bit unsigned):
// H. S. Warren, Hacker's Delight, 2nd ed., section 4-3. Exact bounds.
uint32_t min_or(uint32_t a, uint32_t b, uint32_t c, uint32_t d) noexcept {
    for (uint32_t m = 0x8000'0000u; m; m >>= 1) {
        if (~a & c & m) {
            const uint32_t t = (a | m) & (0u - m);
            if (t <= b) { a = t; break; }
        } else if (a & ~c & m) {
            const uint32_t t = (c | m) & (0u - m);
            if (t <= d) { c = t; break; }
        }
    }
    return a | c;
}

uint32_t max_or(uint32_t a, uint32_t b, uint32_t c, uint32_t d) noexcept {
    for (uint32_t m = 0x8000'0000u; m; m >>= 1) {
        if (b & d & m) {
            uint32_t t = (b - m) | (m - 1);
            if (t >= a) { b = t; break; }
            t = (d - m) | (m - 1);
            if (t >= c) { d = t; break; }
        }
    }
    return b | d;
}

uint32_t min_and(uint32_t a, uint32_t b, uint32_t c, uint32_t d) noexcept {
    for (uint32_t m = 0x8000'0000u; m; m >>= 1) {
        if (~a & ~c & m) {
            uint32_t t = (a | m) & (0u - m);
            if (t <= b) { a = t; break; }
            t = (c | m) & (0u - m);
            if (t <= d) { c = t; break; }
        }
    }
    return a & c;
}

uint32_t max_and(uint32_t a, uint32_t b, uint32_t c, uint32_t d) noexcept {
    for (uint32_t m = 0x8000'0000u; m; m >>= 1) {
        if (b & ~d & m) {
            const uint32_t t = (b & ~m) | (m - 1);
            if (t >= a) { b = t; break; }
        } else if (~b & d & m) {
            const uint32_t t = (d & ~m) | (m - 1);
            if (t >= c) { d = t; break; }
        }
    }
    return b & d;
}

uint32_t min_xor(uint32_t a, uint32_t b, uint32_t c, uint32_t d) noexcept {
    return min_and(a, b, ~d, ~c) | min_and(~b, ~a, c, d);
}

uint32_t max_xor(uint32_t a, uint32_t b, uint32_t c, uint32_t d) noexcept {
    return max_or(0, max_and(a, b, ~d, ~c), 0, max_and(~b, ~a, c, d));
}

using Bound = uint32_t (*)(uint32_t, uint32_t, uint32_t, uint32_t) noexcept;

Iv bits(const Iv& x, const Iv& y, Bound lo, Bound hi) noexcept {
    const auto a = static_cast<uint32_t>(x.lo), b = static_cast<uint32_t>(x.hi);
    const auto c = static_cast<uint32_t>(y.lo), d = static_cast<uint32_t>(y.hi);
    return {lo(a, b, c, d), hi(a, b, c, d), true};
}

Iv band(const Iv& a, const Iv& b) noexcept { return bits(a, b, min_and, max_and); }
Iv bor(const Iv& a, const Iv& b) noexcept { return bits(a, b, min_or, max_or); }
Iv bxor(const Iv& a, const Iv& b) noexcept { return bits(a, b, min_xor, max_xor); }

Iv shl(const Iv& a, const Iv& amount) noexcept {
    const Iv s = low5(amount);
    return range(a.lo << s.lo, a.hi << s.hi);
}

Iv shr(const Iv& a, const Iv& amount) noexcept {
    const Iv s = low5(amount);
    return {a.lo >> s.hi, a.hi >> s.lo, true};
}

constexpr uint64_t kSigned = 0x7FFF'FFFFull;

Iv bfe(const Iv& src, const Iv& offset, const Iv& width) noexcept {
    const Iv o = low5(offset), w = low5(width);
    if (single(src) && single(o) && single(w)) return exact(src.lo >> o.lo & ((1ull << w.lo) - 1));
    return {0, std::min((1ull << w.hi) - 1, src.hi >> o.lo), true};
}

struct Graph {
    const wlf_node* nodes;
    uint32_t count;
    const uint32_t* args;
    uint32_t arg_count;
};

bool valid(const Graph& g) noexcept {
    for (uint32_t i = 0; i < g.count; ++i) {
        const wlf_node& n = g.nodes[i];
        auto in = [&](uint32_t x) { return x < g.count; };
        switch (n.op) {
        case WLF_UNKNOWN:
        case WLF_CONST:
        case WLF_UNDEFINED:
            break;
        case WLF_RANGE:
            if (n.a > n.b) return false;
            break;
        case WLF_COPY:
            if (!in(n.a)) return false;
            break;
        case WLF_ADD: case WLF_SUB: case WLF_MUL: case WLF_AND: case WLF_OR: case WLF_XOR:
        case WLF_SHL: case WLF_SHR: case WLF_MIN_U: case WLF_MAX_U: case WLF_MIN_I: case WLF_MAX_I:
            if (!in(n.a) || !in(n.b)) return false;
            break;
        case WLF_JOIN:
            if (n.b == 0 || n.a > g.arg_count || n.b > g.arg_count - n.a) return false;
            for (uint32_t k = 0; k < n.b; ++k)
                if (!in(g.args[n.a + k])) return false;
            break;
        case WLF_BFE_U:
            if (!in(n.a) || !in(n.b) || !in(n.c)) return false;
            break;
        default:
            return false;
        }
    }
    return true;
}

// The node's value from its operands' current values.
Iv transfer(const Graph& g, const std::vector<Iv>& v, uint32_t i) noexcept {
    const wlf_node& n = g.nodes[i];
    switch (n.op) {
    case WLF_UNKNOWN: return top();
    case WLF_UNDEFINED: return {};
    case WLF_CONST: return exact(n.a);
    case WLF_RANGE: return {n.a, n.b, true};
    case WLF_COPY: return v[n.a];
    case WLF_JOIN: {
        Iv r;
        for (uint32_t k = 0; k < n.b; ++k) r = join(r, v[g.args[n.a + k]]);
        return r;
    }
    default: break;
    }
    const Iv& a = v[n.a];
    const Iv& b = v[n.b];
    if (!a.set || !b.set) return {};
    switch (n.op) {
    case WLF_ADD: return add(a, b);
    case WLF_SUB: return sub(a, b);
    case WLF_MUL: return mul(a, b);
    case WLF_AND: return band(a, b);
    case WLF_OR: return bor(a, b);
    case WLF_XOR: return bxor(a, b);
    case WLF_SHL: return shl(a, b);
    case WLF_SHR: return shr(a, b);
    case WLF_MIN_U: return {std::min(a.lo, b.lo), std::min(a.hi, b.hi), true};
    case WLF_MAX_U: return {std::max(a.lo, b.lo), std::max(a.hi, b.hi), true};
    case WLF_MIN_I:
    case WLF_MAX_I:
        // As unsigned while neither can be negative.
        if (a.hi > kSigned || b.hi > kSigned) return top();
        return n.op == WLF_MIN_I ? Iv{std::min(a.lo, b.lo), std::min(a.hi, b.hi), true}
                                 : Iv{std::max(a.lo, b.lo), std::max(a.hi, b.hi), true};
    case WLF_BFE_U: {
        const Iv& c = v[n.c];
        if (!c.set) return {};
        return bfe(a, b, c);
    }
    default: return top();
    }
}

// The operands a node reads, for its users' lists.
template <class F> void operands(const Graph& g, uint32_t i, F&& f) {
    const wlf_node& n = g.nodes[i];
    switch (n.op) {
    case WLF_UNKNOWN: case WLF_CONST: case WLF_RANGE: case WLF_UNDEFINED: return;
    case WLF_COPY: f(n.a); return;
    case WLF_JOIN:
        for (uint32_t k = 0; k < n.b; ++k) f(g.args[n.a + k]);
        return;
    case WLF_BFE_U: f(n.a); f(n.b); f(n.c); return;
    default: f(n.a); f(n.b); return;
    }
}

int32_t prove(const Graph& g, const wlf_access* accesses, uint32_t access_count, uint64_t* end_bytes,
              uint32_t* failed_access) {
    const uint32_t n = g.count;
    // Users of each node (compressed rows).
    std::vector<uint32_t> start(static_cast<size_t>(n) + 1, 0);
    for (uint32_t i = 0; i < n; ++i) operands(g, i, [&](uint32_t x) { ++start[x + 1]; });
    for (uint32_t i = 0; i < n; ++i) start[i + 1] += start[i];
    std::vector<uint32_t> users(start[n]);
    {
        std::vector<uint32_t> at(start.begin(), start.end() - 1);
        for (uint32_t i = 0; i < n; ++i) operands(g, i, [&](uint32_t x) { users[at[x]++] = i; });
    }
    std::vector<Iv> v(n);
    std::vector<uint8_t> grown(n, 0), queued(n, 1);
    std::vector<uint32_t> work(n);
    for (uint32_t i = 0; i < n; ++i) work[i] = n - 1 - i; // popped in index order
    while (!work.empty()) {
        const uint32_t i = work.back();
        work.pop_back();
        queued[i] = 0;
        Iv next = join(v[i], transfer(g, v, i));
        if (next == v[i]) continue;
        if (v[i].set && ++grown[i] > kWiden) {
            // Widening: a bound still moving goes to 0, or up to the next 2^k - 1 (at most
            // 33 more growths), so a value a mask keeps small stays bounded.
            if (next.lo < v[i].lo) next.lo = 0;
            if (next.hi > v[i].hi) next.hi = smear(next.hi);
        }
        v[i] = next;
        for (uint32_t k = start[i]; k < start[i + 1]; ++k) {
            const uint32_t u = users[k];
            if (!queued[u]) {
                queued[u] = 1;
                work.push_back(u);
            }
        }
    }
    // Narrowing: what widening overshot. Each value and its operation's result from the
    // others both hold every value a run can produce, so their intersection does too.
    for (int pass = 0; pass < 3; ++pass) {
        for (uint32_t i = 0; i < n; ++i) {
            const Iv t = transfer(g, v, i);
            if (!t.set || !v[i].set) continue;
            const Iv both{std::max(v[i].lo, t.lo), std::min(v[i].hi, t.hi), true};
            if (both.lo <= both.hi) v[i] = both;
        }
    }
    uint64_t end = 0;
    for (uint32_t k = 0; k < access_count; ++k) {
        const wlf_access& a = accesses[k];
        const Iv& x = v[a.address];
        const uint64_t last = x.hi + a.offset + a.bytes;
        if (!x.set || x.hi == kMax || last > kMax + 1) {
            *failed_access = k;
            return WLF_UNBOUNDED;
        }
        end = std::max(end, last);
    }
    *end_bytes = end;
    return WLF_PROVEN;
}

} // namespace

extern "C" WLF_API int32_t wombatvi_lds_footprint_v1(const wlf_node* nodes, uint32_t node_count,
                                                     const uint32_t* args, uint32_t arg_count,
                                                     const wlf_access* accesses, uint32_t access_count,
                                                     uint64_t* end_bytes, uint32_t* failed_access) {
    if (!end_bytes || !failed_access) return WLF_INVALID;
    *end_bytes = 0;
    *failed_access = UINT32_MAX;
    if ((node_count && !nodes) || (arg_count && !args) || (access_count && !accesses) ||
        node_count > WLF_MAX_NODES || arg_count > WLF_MAX_ARGS || access_count > WLF_MAX_ACCESSES)
        return WLF_INVALID;
    const Graph g{nodes, node_count, args, arg_count};
    if (!valid(g)) return WLF_INVALID;
    for (uint32_t k = 0; k < access_count; ++k) {
        const wlf_access& a = accesses[k];
        if (a.address >= node_count || a.bytes == 0 || a.bytes > 16 || a.reserved != 0) return WLF_INVALID;
    }
    try {
        return prove(g, accesses, access_count, end_bytes, failed_access);
    } catch (const std::bad_alloc&) {
        *end_bytes = 0;
        *failed_access = UINT32_MAX;
        return WLF_NO_MEMORY;
    } catch (...) {
        *end_bytes = 0;
        *failed_access = UINT32_MAX;
        return WLF_NO_MEMORY;
    }
}
