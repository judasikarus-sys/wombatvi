// SPDX-License-Identifier: GPL-3.0-or-later
// Test vectors from crates/victory-formats/src/texture.rs (upstream,
// GPL-3.0-or-later; addrlib-derived, MIT notice in texture_layout.f90).
// RT.A5: unit tests of the Fortran layout engine. Layouts and element
// addresses against AMD addrlib (the vectors of wombatvi-formats'
// `layouts_match_addrlib`, hand-checked tail and volume addresses), then
// named alias plans, then a randomized check that every MATCHED plan entry
// is element-for-element identical and every OUTSIDE one disjoint, using
// the engine's own addressing as the brute-force model.
#include "texture_layout.h"

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <random>
#include <set>
#include <vector>

static int failures;
#define CHECK(c)                                                                  \
    do {                                                                          \
        if (!(c)) {                                                               \
            std::fprintf(stderr, "%s:%d: CHECK(%s) failed\n", __FILE__, __LINE__, #c); \
            ++failures;                                                           \
        }                                                                         \
    } while (0)

static wtl_desc desc(uint32_t dim, uint32_t w, uint32_t h, uint32_t d, uint32_t mips, uint32_t bpe, uint32_t blk,
                     uint32_t swizzle, uint32_t samples = 1) {
    return wtl_desc{dim, w, h, d, mips, bpe, blk, samples, swizzle, 0};
}

static wtl_layout layout(const wtl_desc &d) {
    wtl_layout l;
    std::memset(&l, 0xcd, sizeof l);
    int rc = wombatvi_wtl_layout_v1(&d, &l);
    CHECK(rc == WTL_OK);
    return l;
}

static int64_t at(const wtl_layout &l, int mip, int x, int y, int z) {
    int64_t a = -1;
    int rc = wombatvi_wtl_offset_v1(&l, mip, x, y, z, &a);
    return rc == WTL_OK ? a : rc;
}

static uint32_t slices_of(const wtl_layout &l, int mip) {
    return l.desc.dimension == 3 ? l.mip[mip].depth : l.slices;
}

static void addrlib() {
    struct Case { uint32_t sw, dim, bpe, blk, w, h, d, mips; uint64_t size; uint32_t tail; uint64_t hash; };
    static const Case cases[] = {
        {1, 2, 1, 1, 83, 31, 1, 6, 5120, 6, 0x435e9cad96ffdd81ull},
        {2, 2, 16, 4, 109, 71, 1, 6, 13824, 6, 0xbc2bb84fc5287cb3ull},
        {5, 2, 8, 1, 250, 175, 1, 8, 495616, 4, 0x1e8772404dcdc56eull},
        {5, 2, 16, 1, 70, 70, 3, 4, 479232, 4, 0xf9486d1d511cd75cull},
        {6, 2, 1, 1, 33, 17, 1, 6, 8192, 1, 0xaae10e3f15a1892eull},
        {9, 2, 2, 1, 40, 9, 1, 3, 65536, 0, 0xf7a37fe641c2d565ull},
        {9, 2, 4, 1, 100, 60, 6, 7, 786432, 1, 0xe6b750a0b65e09a3ull},
        {9, 2, 8, 1, 65, 33, 1, 7, 131072, 1, 0xdf0a7ddb9b9341eeull},
        {10, 2, 16, 4, 256, 256, 1, 9, 131072, 1, 0xe569763003d83e28ull},
        {10, 2, 4, 1, 100, 60, 1, 7, 131072, 1, 0xb1db1641adaf77a6ull},
        {10, 2, 1, 1, 255, 129, 2, 8, 262144, 1, 0xd70642f59a015115ull},
        {0, 2, 4, 1, 30, 20, 1, 5, 10240, 5, 0x819a9c1281e640f2ull},
        {0, 2, 2, 1, 17, 9, 3, 5, 15360, 5, 0xbf1a74f17803df62ull},
        {0, 1, 4, 1, 1000, 1, 1, 10, 9216, 10, 0xd37ef9aca5decab4ull},
        {5, 3, 4, 1, 64, 32, 16, 7, 188416, 3, 0xf06bd42a718390e6ull},
        {5, 3, 4, 1, 4, 4, 16, 5, 8192, 0, 0xbf87001bad72d375ull},
        {5, 3, 1, 1, 1, 1, 17, 2, 8192, 0, 0xcdf44ee333e5e03dull},
        {9, 3, 4, 1, 16, 16, 64, 4, 262144, 0, 0x5d1aa7afc371e8e5ull},
        {9, 3, 1, 1, 8, 8, 128, 4, 262144, 0, 0x8fecf01065426225ull},
        {9, 3, 16, 1, 33, 17, 40, 6, 1966080, 3, 0xec9cfd44b89c2fd5ull},
        {0, 3, 4, 1, 9, 7, 5, 3, 16640, 3, 0x6d5b351d4a3d7b5aull},
    };
    for (const Case &c : cases) {
        wtl_layout l = layout(desc(c.dim, c.w, c.h, c.d, c.mips, c.bpe, c.blk, c.sw));
        uint64_t h = 0xcbf29ce484222325ull;
        bool ok = true;
        for (uint32_t mip = 0; mip < l.mips; ++mip)
            for (uint32_t z = 0; z < slices_of(l, mip); ++z)
                for (uint32_t y = 0; y < l.mip[mip].height; ++y)
                    for (uint32_t x = 0; x < l.mip[mip].width; ++x) {
                        int64_t a = at(l, mip, x, y, z);
                        ok &= a >= 0;
                        for (int b = 0; b < 8; ++b) h = (h ^ ((uint64_t(a) >> (8 * b)) & 0xff)) * 0x100000001b3ull;
                    }
        CHECK(ok);
        CHECK(l.size == c.size);
        CHECK(l.first_tail_mip == c.tail);
        if (h != c.hash) std::fprintf(stderr, "addrlib hash: sw %u %ux%ux%u\n", c.sw, c.w, c.h, c.d);
        CHECK(h == c.hash);
    }
}

static void hand_checked() {
    // 256x256 BC7 in 64 KiB D: one tail block for mips 1-8, then mip 0.
    wtl_layout l = layout(desc(2, 64, 64, 1, 9, 16, 1, 10));
    CHECK(l.first_tail_mip == 1 && l.size == 2 * 65536 && l.mip[0].offset == 65536);
    CHECK(l.mip[1].in_tail == 1 && l.mip[1].tail_offset == 32768 && l.mip[1].tail_x == 32 && l.mip[1].tail_y == 0);
    CHECK(at(l, 1, 0, 0, 0) == 32768);
    l = layout(desc(2, 64, 64, 1, 9, 16, 1, 5));
    CHECK(l.first_tail_mip == 3 && l.mip[2].offset == 4096 && l.mip[1].offset == 8192 && l.mip[0].offset == 8192 + 16384);
    // Deep volume: every slab's tail holds the chain.
    l = layout(desc(3, 16, 16, 64, 4, 4, 1, 9));
    CHECK(l.block[0] == 32 && l.block[1] == 32 && l.block[2] == 16 && l.first_tail_mip == 0 && l.size == 4 * 65536);
    const int64_t v[][5] = {{0, 0, 0, 0, 32768}, {0, 0, 0, 15, 42128}, {0, 0, 0, 16, 65536 + 32768},
        {0, 15, 15, 63, 3 * 65536 + 49148}, {1, 0, 0, 0, 16384}, {1, 0, 0, 16, 65536 + 16384},
        {1, 0, 0, 31, 65536 + 25744}, {2, 0, 0, 0, 4096}, {3, 1, 1, 7, 3740}};
    for (const auto &e : v) CHECK(at(l, int(e[0]), int(e[1]), int(e[2]), int(e[3])) == e[4]);
    // Smaller mips need only the start; slices make it the whole texture.
    l = layout(desc(2, 1024, 1024, 1, 9, 8, 4, 5));
    CHECK(wombatvi_wtl_bytes_from_v1(&l, 0) == int64_t(l.size));
    for (int m = 1; m < 9; ++m) CHECK(wombatvi_wtl_bytes_from_v1(&l, m) <= wombatvi_wtl_bytes_from_v1(&l, m - 1));
    CHECK(wombatvi_wtl_bytes_from_v1(&l, 3) * 4 < int64_t(l.size));
    l = layout(desc(2, 1024, 1024, 2, 9, 8, 4, 5));
    CHECK(wombatvi_wtl_bytes_from_v1(&l, 4) == int64_t(l.size));
    // Refusals.
    wtl_layout bad;
    wtl_desc d = desc(2, 0, 1, 1, 1, 4, 1, 9);
    CHECK(wombatvi_wtl_layout_v1(&d, &bad) == WTL_INVALID);
    d = desc(3, 8, 8, 8, 1, 4, 1, 10); // 3D D mode
    CHECK(wombatvi_wtl_layout_v1(&d, &bad) == WTL_INVALID);
    d = desc(2, 8, 8, 1, 2, 4, 1, 9, 4); // MSAA with mips
    CHECK(wombatvi_wtl_layout_v1(&d, &bad) == WTL_INVALID);
    l = layout(desc(2, 64, 64, 1, 1, 4, 1, 27)); // R_X: valid, not addressable
    CHECK(l.pattern == -1 && at(l, 0, 0, 0, 0) == WTL_UNSUPPORTED && at(l, 0, 64, 0, 0) == WTL_INVALID);
}

static std::vector<wtl_copy> plan(const wtl_layout &t, int64_t ts, const wtl_layout &v, int64_t vs, int *matched) {
    int32_t count = 0;
    CHECK(wombatvi_wtl_plan_v1(&t, ts, &v, vs, nullptr, 0, &count) == WTL_CAPACITY || count == 0);
    std::vector<wtl_copy> out(count);
    *matched = wombatvi_wtl_plan_v1(&t, ts, &v, vs, out.data(), count, &count);
    return out;
}

static void named_plans() {
    int matched = 0;
    // A view with fewer levels at the target's address: view mip i is
    // target mip i + 1 (both in the tail block), never mip i.
    wtl_layout t = layout(desc(2, 256, 256, 1, 9, 16, 4, 10));
    wtl_layout v = layout(desc(2, 128, 128, 1, 8, 16, 4, 10));
    auto p = plan(t, 0x10000, v, 0x10000, &matched);
    CHECK(matched == 8 && p.size() == 8);
    for (uint32_t i = 0; i < p.size(); ++i) CHECK(p[i].status == WTL_MATCHED && p[i].target_subresource == int32_t(i + 1));
    // One slice of an array, placed at that slice.
    t = layout(desc(2, 64, 64, 6, 7, 4, 1, 9));
    v = layout(desc(2, 64, 64, 1, 7, 4, 1, 9));
    p = plan(t, 0, v, 3 * int64_t(t.slice_size), &matched);
    CHECK(matched == 7);
    for (uint32_t i = 0; i < p.size(); ++i) CHECK(p[i].target_subresource == int32_t(i + 3 * 7));
    // Two slices from slice 4 with their two smallest levels.
    v = layout(desc(2, 2, 2, 2, 2, 4, 1, 9));
    p = plan(t, 0, v, 4 * int64_t(t.slice_size), &matched);
    CHECK(p.size() == 4);
    // Other swizzle over the same bytes: the large mips have no
    // bit-preserving copy; S and D coincide on the smallest ones (checked
    // element by element), which do match.
    v = layout(desc(2, 64, 64, 1, 7, 4, 1, 10));
    p = plan(t, 0, v, 0, &matched);
    CHECK(matched > 0 && matched < 7);
    for (int i = 0; i < 3; ++i) CHECK(p[i].status == WTL_CONFLICT && p[i].target_subresource >= 0);
    for (auto &e : p)
        if (e.status == WTL_MATCHED) {
            uint32_t m = e.view_subresource;
            for (uint32_t y = 0; y < v.mip[m].height; ++y)
                for (uint32_t x = 0; x < v.mip[m].width; ++x) CHECK(at(v, m, x, y, 0) == at(t, e.target_subresource, x, y, 0));
        }
    // Beyond the target.
    v = layout(desc(2, 64, 64, 1, 7, 4, 1, 9));
    p = plan(t, 0, v, int64_t(t.size), &matched);
    CHECK(matched == 0);
    for (auto &e : p) CHECK(e.status == WTL_OUTSIDE && e.target_subresource == -1);
    // XOR modes: only the same slice at the same address.
    t = layout(desc(2, 128, 128, 2, 1, 4, 1, 27));
    v = layout(desc(2, 128, 128, 2, 1, 4, 1, 27));
    p = plan(t, 0, v, 0, &matched);
    CHECK(matched == 2 && p[1].target_subresource == 1);
    v = layout(desc(2, 128, 128, 1, 1, 4, 1, 27));
    p = plan(t, 0, v, int64_t(t.slice_size), &matched);
    CHECK(matched == 0 && p[0].status == WTL_CONFLICT);
    // 3D: identical only.
    t = layout(desc(3, 32, 32, 32, 3, 4, 1, 9));
    p = plan(t, 0, t, 0, &matched);
    CHECK(matched == 3);
    v = layout(desc(3, 16, 16, 16, 2, 4, 1, 9));
    p = plan(t, 0, v, 0, &matched);
    CHECK(matched == 0 && p[0].status == WTL_SUB_UNSUPPORTED);
    // Batch equals one by one.
    wtl_desc ds[3] = {desc(2, 64, 64, 1, 7, 4, 1, 9), desc(2, 0, 1, 1, 1, 4, 1, 9), desc(1, 300, 1, 4, 3, 2, 1, 0)};
    wtl_layout ls[3];
    int32_t st[3];
    CHECK(wombatvi_wtl_layout_batch_v1(3, ds, ls, st) == 2);
    CHECK(st[0] == 0 && st[1] == WTL_INVALID && st[2] == 0);
    wtl_layout one = layout(ds[2]);
    CHECK(std::memcmp(&one, &ls[2], sizeof one) == 0);
}

// Randomized: MATCHED means the same element bytes, OUTSIDE disjoint bytes.
static void randomized() {
    std::mt19937_64 rng(0x5eed1234);
    auto pick = [&](std::initializer_list<uint32_t> s) { return *(s.begin() + rng() % s.size()); };
    int pairs = 0, matched_total = 0;
    for (int iter = 0; iter < 3000; ++iter) {
        uint32_t sw = pick({0, 1, 2, 5, 6, 9, 10});
        uint32_t bpe = pick({1, 2, 4, 8, 16}), blk = pick({1, 4});
        uint32_t w = 1 + rng() % 70, h = 1 + rng() % 70, d = 1 + rng() % 4;
        auto mk = [&](uint32_t ww, uint32_t hh, uint32_t dd, uint32_t mm) {
            wtl_desc x = desc(2, ww, hh, dd, mm, bpe, blk, sw);
            wtl_layout l;
            return std::pair{wombatvi_wtl_layout_v1(&x, &l) == WTL_OK, l};
        };
        auto [ok_t, t] = mk(w, h, d, 1 + rng() % 7);
        if (!ok_t) continue;
        // A view: a smaller chain and/or slice range at a related address.
        uint32_t shift = rng() % 3;
        auto [ok_v, v] = mk(std::max(w >> shift, 1u), std::max(h >> shift, 1u), 1 + rng() % d, 1 + rng() % 5);
        if (!ok_v) continue;
        int64_t ts = 0x40000;
        int64_t vs = ts + int64_t(rng() % 3 == 0 ? (rng() % d) * t.slice_size : (rng() % 4) * t.alignment);
        int matched = 0;
        auto p = plan(t, ts, v, vs, &matched);
        ++pairs;
        matched_total += matched;
        std::set<int64_t> target_bytes;
        for (uint32_t m = 0; m < t.mips; ++m)
            for (uint32_t z = 0; z < t.slices; ++z)
                for (uint32_t y = 0; y < t.mip[m].height; ++y)
                    for (uint32_t x = 0; x < t.mip[m].width; ++x)
                        for (uint32_t b = 0; b < bpe; ++b) target_bytes.insert(ts + at(t, m, x, y, z) + b);
        for (const wtl_copy &e : p) {
            uint32_t vm = e.view_subresource % v.mips, vz = e.view_subresource / v.mips;
            if (e.status == WTL_MATCHED) {
                uint32_t tm = uint32_t(e.target_subresource) % t.mips, tz = uint32_t(e.target_subresource) / t.mips;
                bool same = v.mip[vm].width == t.mip[tm].width && v.mip[vm].height == t.mip[tm].height;
                for (uint32_t y = 0; same && y < v.mip[vm].height; ++y)
                    for (uint32_t x = 0; same && x < v.mip[vm].width; ++x)
                        same = vs + at(v, vm, x, y, vz) == ts + at(t, tm, x, y, tz);
                CHECK(same);
            } else if (e.status == WTL_OUTSIDE) {
                bool disjoint = true;
                for (uint32_t y = 0; disjoint && y < v.mip[vm].height; ++y)
                    for (uint32_t x = 0; disjoint && x < v.mip[vm].width; ++x)
                        disjoint = !target_bytes.count(vs + at(v, vm, x, y, vz));
                CHECK(disjoint);
            } else {
                CHECK(e.status == WTL_CONFLICT);
            }
        }
    }
    std::printf("randomized plans: %d pairs, %d matched subresources\n", pairs, matched_total);
    CHECK(pairs > 1000 && matched_total > 500);
}

// TEXTURE.NUKE P0.2: wombatvi_wtl_detile_v1 against the engine's own
// element addresses (wombatvi_wtl_offset_v1), element by element, with a
// nonzero destination offset, padded rows and guard bytes that must stay
// untouched; then its refusals.
static void detile() {
    const uint32_t modes[] = {1, 2, 5, 6, 9, 10, 17, 18, 21, 22, 25};
    const uint32_t shapes[][5] = {{2, 1, 1, 37, 23}, {2, 4, 1, 300, 5}, {2, 8, 4, 64, 64}, {2, 16, 4, 20, 12}, {3, 4, 1, 17, 9}};
    int copied = 0, unaddressed = 0;
    std::mt19937_64 rng(0xde711e);
    for (uint32_t mode : modes) {
        for (const auto &s : shapes) {
            const uint32_t depth = s[0] == 3 ? 5 : 3;
            wtl_desc d = desc(s[0], s[3], s[4], depth, 3, s[1], s[2], mode);
            wtl_layout l;
            if (wombatvi_wtl_layout_v1(&d, &l) != WTL_OK) continue;
            std::vector<uint8_t> src(l.size);
            for (auto &b : src) b = static_cast<uint8_t>(rng() >> 56);
            const uint32_t slices = s[0] == 3 ? 1 : l.slices;
            for (uint32_t mip = 0; mip < l.mips; ++mip) {
                const wtl_mip &m = l.mip[mip];
                const int64_t n = d.element_bytes, row = m.width * n + 12;
                const int64_t slice_bytes = (m.height - 1) * row + m.width * n, plane = slice_bytes + 8;
                const int64_t need = (m.depth - 1) * plane + slice_bytes;
                for (uint32_t slice = 0; slice < slices; ++slice) {
                    const int64_t lead = 16, guard = 32;
                    std::vector<uint8_t> dst(lead + need + guard, 0xa5);
                    const int32_t rc = wombatvi_wtl_detile_v1(&l, int32_t(mip), int32_t(slice), src.data(), int64_t(src.size()),
                                                              dst.data() + lead, need, row, plane);
                    if (l.pattern == -1) {
                        CHECK(rc == WTL_UNSUPPORTED);
                        ++unaddressed;
                        continue;
                    }
                    CHECK(rc == WTL_OK);
                    if (rc != WTL_OK) continue;
                    ++copied;
                    for (int64_t i = 0; i < lead; ++i) CHECK(dst[i] == 0xa5);
                    for (int64_t i = 0; i < guard; ++i) CHECK(dst[lead + need + i] == 0xa5);
                    for (uint32_t z = 0; z < m.depth; ++z)
                        for (uint32_t y = 0; y < m.height; ++y) {
                            const int64_t at_row = lead + z * plane + y * row;
                            const int64_t end = lead + z * plane + slice_bytes + (z + 1 < m.depth ? plane - slice_bytes : guard);
                            for (int64_t i = m.width * n; i < row && at_row + i < end; ++i)
                                CHECK(dst[at_row + i] == 0xa5); // row padding untouched
                            for (uint32_t x = 0; x < m.width; ++x) {
                                int64_t at = -1;
                                const uint32_t zz = s[0] == 3 ? z : slice;
                                if (wombatvi_wtl_offset_v1(&l, int32_t(mip), int32_t(x), int32_t(y), int32_t(zz), &at) != WTL_OK) {
                                    CHECK(false);
                                    continue;
                                }
                                if (std::memcmp(&dst[at_row + x * n], &src[at], size_t(n)) != 0) {
                                    std::fprintf(stderr, "detile mode %u mip %u slice %u (%u,%u,%u) differs\n", mode, mip, slice, x, y, z);
                                    ++failures;
                                }
                            }
                        }
                }
                if (l.pattern == -1) continue;
                // Refusals: short source, short destination, short pitch,
                // slice and mip outside, negative lengths.
                std::vector<uint8_t> dst(need);
                const int64_t tiled = wombatvi_wtl_bytes_from_v1(&l, int32_t(mip));
                CHECK(wombatvi_wtl_detile_v1(&l, int32_t(mip), 0, src.data(), tiled - 1, dst.data(), need, row, plane) == WTL_CAPACITY);
                CHECK(wombatvi_wtl_detile_v1(&l, int32_t(mip), 0, src.data(), int64_t(src.size()), dst.data(), need - 1, row, plane) == WTL_CAPACITY);
                CHECK(wombatvi_wtl_detile_v1(&l, int32_t(mip), 0, src.data(), int64_t(src.size()), dst.data(), need, m.width * n - 1, plane) == WTL_CAPACITY);
                CHECK(wombatvi_wtl_detile_v1(&l, int32_t(mip), int32_t(slices), src.data(), int64_t(src.size()), dst.data(), need, row, plane) == WTL_INVALID);
                CHECK(wombatvi_wtl_detile_v1(&l, int32_t(l.mips), 0, src.data(), int64_t(src.size()), dst.data(), need, row, plane) == WTL_INVALID);
                CHECK(wombatvi_wtl_detile_v1(&l, int32_t(mip), 0, src.data(), -1, dst.data(), need, row, plane) == WTL_INVALID);
            }
        }
    }
    std::printf("detile: %d subresources equal to element addresses, %d unaddressed refused\n", copied, unaddressed);
    CHECK(copied > 100);
}

// TEXTURE.NUKE P0.2: independent truth, not derived from addrlib. Microsoft's
// D3D12_TEXTURE_LAYOUT reference (64KB standard swizzle) gives, for a 2D
// 32 bpp format, the interleave masks (MSB left)
//   xBytesMask = 1010 1010 1000 1111, yMask = 0101 0101 0111 0000,
//   address = base + pdep(xOffset in bytes, xBytesMask) + pdep(y, yMask),
// within each 64 KiB page, and pages "laid out in linear order", tiles
// "arranged in row-major order". Tested: SW_64KB_S (mode 9), 32 bpp, one
// mip (no tail), widths that are and are not multiples of the 128-texel
// tile. Inference (not stated there): a tile row holds ceil(width / 128)
// tiles. Only this bpp is documented; others are not covered here.
static uint64_t pdep(uint64_t value, uint32_t mask) {
    uint64_t out = 0;
    for (int bit = 0; bit < 32; ++bit)
        if (mask & (1u << bit)) {
            if (value & 1) out |= uint64_t(1) << bit;
            value >>= 1;
        }
    return out;
}

static void independent_standard_swizzle() {
    const uint32_t x_bytes_mask = 0b1010101010001111u, y_mask = 0b0101010101110000u;
    const uint32_t sizes[][2] = {{128, 128}, {256, 384}, {300, 200}, {1024, 64}, {130, 129}};
    int checked = 0;
    for (const auto &s : sizes) {
        wtl_desc d = desc(2, s[0], s[1], 1, 1, 4, 1, 9);
        wtl_layout l;
        CHECK(wombatvi_wtl_layout_v1(&d, &l) == WTL_OK);
        CHECK(l.alignment == 65536 && l.block[0] == 128 && l.block[1] == 128);
        const uint64_t tiles_per_row = (s[0] + 127) / 128;
        for (uint32_t y = 0; y < s[1]; ++y)
            for (uint32_t x = 0; x < s[0]; ++x) {
                const uint64_t tile = (y / 128) * tiles_per_row + x / 128;
                const uint64_t want = tile * 65536 + pdep(uint64_t(x % 128) * 4, x_bytes_mask) + pdep(y % 128, y_mask);
                int64_t at = -1;
                CHECK(wombatvi_wtl_offset_v1(&l, 0, int32_t(x), int32_t(y), 0, &at) == WTL_OK);
                if (uint64_t(at) != want) {
                    if (failures < 20)
                        std::fprintf(stderr, "standard swizzle %ux%u (%u,%u): engine %lld, documented %llu\n", s[0], s[1], x, y,
                                     (long long)at, (unsigned long long)want);
                    ++failures;
                } else {
                    ++checked;
                }
            }
    }
    // Negative control: the display mode (SW_64KB_D, 10) is another layout,
    // so the documented standard masks must not describe it.
    {
        wtl_desc d = desc(2, 256, 256, 1, 1, 4, 1, 10);
        wtl_layout l;
        CHECK(wombatvi_wtl_layout_v1(&d, &l) == WTL_OK);
        int differ = 0;
        for (uint32_t y = 0; y < 256; ++y)
            for (uint32_t x = 0; x < 256; ++x) {
                const uint64_t want = ((y / 128) * 2 + x / 128) * 65536 + pdep(uint64_t(x % 128) * 4, x_bytes_mask) + pdep(y % 128, y_mask);
                int64_t at = -1;
                CHECK(wombatvi_wtl_offset_v1(&l, 0, int32_t(x), int32_t(y), 0, &at) == WTL_OK);
                differ += uint64_t(at) != want;
            }
        CHECK(differ > 0);
        std::printf("standard swizzle negative control (SW_64KB_D): %d of 65536 addresses differ\n", differ);
    }
    std::printf("standard swizzle (documented 32 bpp 64KB masks): %d element addresses equal\n", checked);
}

// TEXTURE.NUKE P0.2: independent truth for the other element sizes, at tile
// granularity. The D3D11.3 functional spec (section 5.9.2.8.2, "Texture2D
// Tiling") publishes the 64 KB tile shape in pixels per element size:
// 8 bpp 256x256, 16 bpp 256x128, 32 bpp 128x128, 64 bpp 128x64,
// 128 bpp 64x64, BC1/4 512x256, BC2/3/5/6/7 256x256. It leaves the layout
// inside a tile to the implementation (5.9.2.8), so only this is checked:
// every element of SW_64KB_S (mode 9) lies in the 64 KiB page of its tile
// (tiles row-major, as the D3D12 reference says), and each page holds
// exactly its tile's elements, each at its own element-aligned offset.
// (The 3D shapes in 5.9.2.8.3 are "for consideration in a future
// release" and are not used.)
static int tile_shape_mismatches(uint32_t element_bytes, uint32_t block, uint32_t tile_w, uint32_t tile_h, uint32_t width, uint32_t height,
                                 int *checked) {
    wtl_desc d = desc(2, width, height, 1, 1, element_bytes, block, 9);
    wtl_layout l;
    if (wombatvi_wtl_layout_v1(&d, &l) != WTL_OK) return -1;
    const uint32_t ew = (width + block - 1) / block, eh = (height + block - 1) / block;
    const uint32_t tw = tile_w / block, th = tile_h / block;
    const uint64_t tiles_per_row = (ew + tw - 1) / tw;
    const uint64_t tiles = tiles_per_row * ((eh + th - 1) / th);
    std::vector<uint8_t> seen(size_t(tiles) * 65536 / element_bytes, 0);
    int bad = 0;
    for (uint32_t y = 0; y < eh; ++y)
        for (uint32_t x = 0; x < ew; ++x) {
            int64_t at = -1;
            if (wombatvi_wtl_offset_v1(&l, 0, int32_t(x), int32_t(y), 0, &at) != WTL_OK || at < 0) {
                ++bad;
                continue;
            }
            const uint64_t tile = (y / th) * tiles_per_row + x / tw;
            const uint64_t slot = uint64_t(at) / element_bytes;
            if (uint64_t(at) / 65536 != tile || uint64_t(at) % element_bytes != 0 || slot >= seen.size() || seen[slot]++) {
                ++bad;
                continue;
            }
            ++*checked;
        }
    // Each tile is whole: a full tile's page has every element slot used.
    if (ew % tw == 0 && eh % th == 0)
        for (uint8_t s : seen) bad += s != 1;
    return bad;
}

static void independent_tile_shapes() {
    struct Shape {
        const char *name;
        uint32_t element_bytes, block, w, h;
    };
    const Shape shapes[] = {
        {"8 bpp", 1, 1, 256, 256},   {"16 bpp", 2, 1, 256, 128}, {"32 bpp", 4, 1, 128, 128}, {"64 bpp", 8, 1, 128, 64},
        {"128 bpp", 16, 1, 64, 64}, {"BC1/4", 8, 4, 512, 256},  {"BC2/3/5/6/7", 16, 4, 256, 256},
    };
    for (const Shape &s : shapes) {
        int checked = 0;
        // Whole tiles (2x2 of them), then an odd size with partial tiles.
        const int whole = tile_shape_mismatches(s.element_bytes, s.block, s.w, s.h, 2 * s.w, 2 * s.h, &checked);
        const int odd = tile_shape_mismatches(s.element_bytes, s.block, s.w, s.h, s.w + 3 * s.block, s.h / 2 + s.block, &checked);
        if (whole != 0 || odd != 0) {
            std::fprintf(stderr, "tile shape %s (%ux%u px): %d / %d mismatches against D3D11.3 5.9.2.8.2\n", s.name, s.w, s.h, whole, odd);
            ++failures;
        }
        std::printf("tile shape %s %ux%u px (D3D11.3 5.9.2.8.2): %d element addresses in their tile's page, pages whole\n", s.name, s.w, s.h,
                    checked);
    }
    // Negative control: the 16 bpp tile turned (128x256) is not the engine's.
    int checked = 0;
    const int turned = tile_shape_mismatches(2, 1, 128, 256, 512, 512, &checked);
    CHECK(turned > 0);
    std::printf("tile shape negative control (16 bpp as 128x256): %d mismatches\n", turned);
}

int main() {
    if (!wombatvi_wtl_available_v1()) {
        std::puts("texture layout engine not built (WOMBATVI_FORTRAN_LAYOUT=OFF)");
        return 77;
    }
    addrlib();
    hand_checked();
    named_plans();
    randomized();
    detile();
    independent_standard_swizzle();
    independent_tile_shapes();
    if (failures) std::fprintf(stderr, "%d failures\n", failures);
    else std::puts("texture layout: all checks passed");
    return failures ? 1 : 0;
}
