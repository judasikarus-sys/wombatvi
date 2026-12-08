// SPDX-License-Identifier: AGPL-3.0-or-later
#include "k67_shadow.h"
#include <algorithm>
#include <new>
#include <limits>
namespace {
constexpr uint32_t limit = 1u << 20;
constexpr uint64_t horizon = 4096;
struct Entry { wk6_key key{}; uint64_t last{}; int32_t interval{}, hits{}; };
uint64_t mix(uint64_t x) {
    x ^= x >> 30; x *= UINT64_C(0xbf58476d1ce4e5b9);
    x ^= x >> 27; x *= UINT64_C(0x94d049bb133111eb);
    return x ^ (x >> 31);
}
bool key_valid(wk6_key k) { return k.id != 0 && k.lifetime != 0; }
bool equal(wk6_key a, wk6_key b) { return a.id == b.id && a.lifetime == b.lifetime; }
bool valid(const wk7_copy &a) {
    return a.source_id && a.source_lifetime && a.content_epoch && a.mapping_epoch &&
        a.destination_id && a.destination_lifetime && a.destination_write_epoch &&
        a.layout_id && a.bytes &&
        a.source_offset <= UINT64_MAX - a.bytes &&
        a.destination_offset <= UINT64_MAX - a.bytes;
}
bool equal(const wk7_copy &a, const wk7_copy &b) {
    return a.source_id == b.source_id && a.source_lifetime == b.source_lifetime &&
        a.content_epoch == b.content_epoch && a.mapping_epoch == b.mapping_epoch &&
        a.destination_id == b.destination_id && a.destination_lifetime == b.destination_lifetime &&
        a.destination_write_epoch == b.destination_write_epoch && a.layout_id == b.layout_id &&
        a.source_offset == b.source_offset && a.destination_offset == b.destination_offset &&
        a.bytes == b.bytes && a.subresource == b.subresource;
}
}
struct wk6_history { Entry *entries; uint32_t cap; uint64_t frame{}; };
namespace {
Entry &slot(wk6_history &h, wk6_key k) {
    return h.entries[mix(k.id ^ mix(k.lifetime)) % h.cap];
}
}
extern "C" wk6_history *wombatvi_k6_history_create_v1(uint32_t capacity) {
    if (!capacity || capacity > limit) return nullptr;
    auto *h = new (std::nothrow) wk6_history{nullptr, capacity};
    if (!h) return nullptr;
    h->entries = new (std::nothrow) Entry[capacity]{};
    if (!h->entries) { delete h; return nullptr; }
    return h;
}
extern "C" void wombatvi_k6_history_destroy_v1(wk6_history *h) {
    if (h) { delete[] h->entries; delete h; }
}
extern "C" int32_t wombatvi_k6_observe_v1(wk6_history *h, uint64_t frame,
                                         uint32_t n, const wk6_key *keys) {
    if (!h || n > limit || (n && !keys) || frame < h->frame) return -1;
    h->frame = frame;
    for (uint32_t i = 0; i < n; ++i) {
        const auto k = keys[i];
        if (!key_valid(k)) continue;
        auto &e = slot(*h, k);
        if (!equal(e.key, k) || frame - e.last > horizon) {
            e = Entry{k, frame, 0, 1};
        } else if (frame != e.last) {
            const auto gap = static_cast<int32_t>(frame - e.last);
            e.interval = e.hits < 2 ? gap : (3 * e.interval + gap + 2) / 4;
            e.hits = std::min(e.hits + 1, 64);
            e.last = frame;
        }
    }
    return 0;
}
extern "C" int32_t wombatvi_k6_snapshot_v1(wk6_history *h, uint64_t frame,
    uint32_t n, const wk6_key *keys, int32_t *age, int32_t *interval, int32_t *hits) {
    if (!h || n > limit || (n && (!keys || !age || !interval || !hits)) || frame < h->frame) return -1;
    h->frame = frame;
    for (uint32_t i = 0; i < n; ++i) {
        const auto k = keys[i];
        const auto &e = slot(*h, k);
        age[i] = 4097; interval[i] = 0; hits[i] = 0;
        if (key_valid(k) && equal(e.key, k) && frame - e.last <= horizon) {
            age[i] = static_cast<int32_t>(frame - e.last);
            interval[i] = e.interval; hits[i] = e.hits;
        }
    }
    return 0;
}
extern "C" int32_t wombatvi_k7_classify_v1(uint32_t n, const wk7_copy *requested,
    const wk7_copy *completed, const uint32_t *flags, uint32_t *reasons) {
    if (n > limit || (n && (!requested || !completed || !flags || !reasons))) return -1;
    for (uint32_t i = 0; i < n; ++i) {
        uint32_t reason = 0;
        if (flags[i] != WK7_REQUIRED) reason |= WK7_KEEP_UNPROVEN;
        if (!valid(requested[i]) || !valid(completed[i])) reason |= WK7_KEEP_INVALID;
        if (!equal(requested[i], completed[i])) reason |= WK7_KEEP_DIFFERENT;
        reasons[i] = reason;
    }
    return 0;
}