// SPDX-License-Identifier: GPL-3.0-or-later
// RT.A1/A2 texture ownership registry. See texture_registry.h.
#include "texture_registry.h"

#include <algorithm>
#include <atomic>
#include <map>
#include <mutex>
#include <new>
#include <shared_mutex>
#include <unordered_map>
#include <vector>

#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>

namespace {
// The registry's reader/writer lock: a Windows slim reader/writer lock, for
// std::unique_lock and std::shared_lock. (std::shared_mutex of the MinGW-w64
// GCC toolchain is winpthreads' pthread_rwlock, which deadlocked here under
// contention: 8 threads of mark/flags/forget all waiting inside it, none
// holding it, after it had lost a target's entry. RT.A3, 2026-12-07.)
class SrwLock {
  public:
    void lock() { AcquireSRWLockExclusive(&srw_); }
    void unlock() { ReleaseSRWLockExclusive(&srw_); }
    void lock_shared() { AcquireSRWLockShared(&srw_); }
    void unlock_shared() { ReleaseSRWLockShared(&srw_); }

  private:
    SRWLOCK srw_ = SRWLOCK_INIT;
};

struct Entry {
    uint64_t start = 0, bytes = 0, epoch = 0;
    uint32_t flags = 0;
    bool shaped = false;
    bool laid_out = false;
    wtr_shape shape{};
    wtl_layout layout{};
};
constexpr uint32_t BUFFER = 1;

bool one(const wtr_shape &d, bool whole) {
    return d.dimension != BUFFER && d.levels >= 1 && d.layers >= 1 &&
           (whole || (d.levels == 1 && d.layers == 1)) && d.samples <= 1;
}

// A target `o` whose texels a view `v` placed at its start reads as they are.
bool alike(const wtr_shape &o, const wtr_shape &v, bool whole) {
    return one(o, whole) && o.dimension == v.dimension && o.width == v.width &&
           o.height == v.height && o.levels == v.levels && o.layers == v.layers &&
           (o.flags & WTR_DESC_DEPTH) == 0 && o.canonical != 0 && o.element != 0 &&
           o.element % 16 == 1 && o.element == v.element;
}
}  // namespace

struct wombatvi_texreg {
    SrwLock lock;
    std::unordered_map<uint64_t, Entry> ids;
    // Indexed ranges by start; several may share a start.
    std::map<uint64_t, std::vector<uint64_t>> starts;
    // Longest indexed range ever: bounds the backward scan of `containing`.
    uint64_t longest = 0;
    uint64_t epoch = 0;
    uint64_t ranges = 0;
    std::atomic<uint64_t> plans[4] = {};

    // The newest-epoch entry with any of `mask` whose range holds `address`
    // (strict: starting before it), accepted by `take`.
    template <class Take>
    const Entry *newest_holding(uint64_t address, uint32_t mask, bool strict, uint64_t *id, Take take) const {
        // Every range holding `address` starts in (address - longest, address].
        auto it = strict ? starts.lower_bound(address) : starts.upper_bound(address);
        const Entry *best = nullptr;
        const uint64_t floor = address >= longest ? address - longest : 0;
        while (it != starts.begin()) {
            --it;
            if (it->first < floor) break;
            for (uint64_t candidate : it->second) {
                const Entry &e = ids.at(candidate);
                if (!(e.flags & mask) || address - e.start >= e.bytes || !take(e)) continue;
                if (!best || e.epoch > best->epoch) {
                    best = &e;
                    *id = candidate;
                }
            }
        }
        return best;
    }

    void unindex(uint64_t id, const Entry &e) {
        if (e.bytes == 0) return;
        auto at = starts.find(e.start);
        if (at == starts.end()) return;
        auto &v = at->second;
        v.erase(std::remove(v.begin(), v.end(), id), v.end());
        if (v.empty()) starts.erase(at);
        ranges--;
    }
};

extern "C" {
WTR_API wombatvi_texreg *wombatvi_texreg_create_v1(void) { return new (std::nothrow) wombatvi_texreg; }

WTR_API void wombatvi_texreg_destroy_v1(wombatvi_texreg *r) { delete r; }

WTR_API int32_t wombatvi_texreg_mark_v1(wombatvi_texreg *r, uint64_t id, uint64_t start,
                                        uint64_t bytes, uint32_t flags, const wtr_shape *shape) {
    if (!r || id == 0 || flags == 0) return -1;
    std::unique_lock guard(r->lock);
    try {
        auto [it, fresh] = r->ids.try_emplace(id);
        Entry &e = it->second;
        if (fresh) e.epoch = ++r->epoch;
        if (bytes > 0 && e.bytes > 0 && e.start == start) {
            e.bytes = bytes;
            r->longest = std::max(r->longest, bytes);
        } else if (bytes > 0) {
            // Allocate first: on failure the entry stays where it was.
            // (Map references stay valid when another node is erased.)
            auto &slot = r->starts[start];
            slot.reserve(slot.size() + 1);
            r->unindex(id, e);
            slot.push_back(id);
            r->ranges++;
            e.start = start;
            e.bytes = bytes;
            r->longest = std::max(r->longest, bytes);
        }
        e.flags |= flags;
        if (shape) {
            e.shape = *shape;
            e.shaped = true;
        }
        return 0;
    } catch (const std::bad_alloc &) {
        auto it = r->ids.find(id);
        if (it != r->ids.end() && it->second.flags == 0) r->ids.erase(it);
        auto at = r->starts.find(start);
        if (at != r->starts.end() && at->second.empty()) r->starts.erase(at);
        return -2;
    }
}

WTR_API uint64_t wombatvi_texreg_wrote_v1(wombatvi_texreg *r, uint64_t id) {
    if (!r) return 0;
    std::unique_lock guard(r->lock);
    auto it = r->ids.find(id);
    if (it == r->ids.end()) return 0;
    return it->second.epoch = ++r->epoch;
}

WTR_API uint32_t wombatvi_texreg_flags_v1(wombatvi_texreg *r, uint64_t id) {
    if (!r) return 0;
    std::shared_lock guard(r->lock);
    auto it = r->ids.find(id);
    return it == r->ids.end() ? 0 : it->second.flags;
}

WTR_API uint64_t wombatvi_texreg_epoch_v1(wombatvi_texreg *r, uint64_t id) {
    if (!r) return 0;
    std::shared_lock guard(r->lock);
    auto it = r->ids.find(id);
    return it == r->ids.end() ? 0 : it->second.epoch;
}

WTR_API void wombatvi_texreg_forget_v1(wombatvi_texreg *r, uint64_t id) {
    if (!r) return;
    std::unique_lock guard(r->lock);
    auto it = r->ids.find(id);
    if (it == r->ids.end()) return;
    r->unindex(id, it->second);
    r->ids.erase(it);
}

WTR_API int32_t wombatvi_texreg_alias_v1(wombatvi_texreg *r, uint64_t start, const wtr_shape *view,
                                         uint32_t whole, uint64_t *id, wtr_shape *other) {
    if (!r || !view || !id) return -1;
    std::shared_lock guard(r->lock);
    auto at = r->starts.find(start);
    if (at == r->starts.end()) return -1;
    const Entry *best = nullptr, *newest = nullptr;
    uint64_t best_id = 0;
    for (uint64_t candidate : at->second) {
        const Entry &e = r->ids.at(candidate);
        if (!(e.flags & WTR_TARGET) || !e.shaped) continue;
        if (!newest || e.epoch > newest->epoch) newest = &e;
        if (alike(e.shape, *view, whole != 0) && (!best || e.epoch > best->epoch)) {
            best = &e;
            best_id = candidate;
        }
    }
    if (best) {
        *id = best_id;
        return 1;
    }
    if (!newest) return -1;
    if (other) *other = newest->shape;
    return 0;
}

WTR_API int32_t wombatvi_texreg_containing_v1(wombatvi_texreg *r, uint64_t address, uint32_t mask,
                                              uint32_t strict, wtr_hit *hit) {
    if (!r || !hit || mask == 0) return -1;
    std::shared_lock guard(r->lock);
    uint64_t best_id = 0;
    const Entry *best = r->newest_holding(address, mask, strict != 0, &best_id, [](const Entry &) { return true; });
    if (!best) return 0;
    *hit = wtr_hit{best_id, best->start, best->bytes, best->epoch, best->shape};
    return 1;
}

WTR_API int32_t wombatvi_texreg_describe_v1(wombatvi_texreg *r, uint64_t id, const wtl_desc *guest) {
    if (!r) return -1;
    wtl_layout layout{};
    int32_t rc = guest ? wombatvi_wtl_layout_v1(guest, &layout) : WTL_OK;
    std::unique_lock guard(r->lock);
    auto it = r->ids.find(id);
    if (it == r->ids.end()) return -1;
    it->second.laid_out = guest && rc == WTL_OK;
    if (it->second.laid_out) it->second.layout = layout;
    return rc;
}

WTR_API int32_t wombatvi_texreg_plan_v1(wombatvi_texreg *r, uint64_t start, const wtr_shape *view,
                                        const wtl_desc *guest, uint32_t whole, uint32_t partial,
                                        wtl_copy *out, int32_t capacity, wtr_plan *plan) {
    if (!r || !view || !plan || capacity < 0 || (capacity > 0 && !out)) return -1;
    *plan = wtr_plan{};
    std::shared_lock guard(r->lock);
    // A target like the view at its start: every subresource from the same
    // one (the alias matching of alias_v1; RT.A2 authority by epoch).
    if (auto at = r->starts.find(start); at != r->starts.end()) {
        const Entry *best = nullptr;
        uint64_t best_id = 0;
        for (uint64_t candidate : at->second) {
            const Entry &e = r->ids.at(candidate);
            if ((e.flags & WTR_TARGET) && e.shaped && alike(e.shape, *view, whole != 0) &&
                (!best || e.epoch > best->epoch)) {
                best = &e;
                best_id = candidate;
            }
        }
        if (best) {
            const int32_t layers = view->dimension == 4 ? 1 : int32_t(view->layers);
            const int64_t n = int64_t(view->levels) * layers;
            plan->target = best_id;
            plan->target_start = best->start;
            if (n > capacity) {
                r->plans[3]++;
                return 0;
            }
            for (int32_t i = 0; i < int32_t(n); i++) out[i] = wtl_copy{uint32_t(i), i, WTL_MATCHED, 0};
            plan->matched = plan->count = int32_t(n);
            plan->engine = WTR_PLAN_IDENTITY;
            r->plans[0]++;
            return 1;
        }
    }
    uint64_t id = 0;
    const Entry *any = r->newest_holding(start, WTR_TARGET, false, &id, [](const Entry &) { return true; });
    if (!any) return -1;
    plan->target = id;
    plan->target_start = any->start;
    const Entry *t = partial ? r->newest_holding(start, WTR_TARGET, false, &id, [](const Entry &e) { return e.laid_out; })
                             : nullptr;
    wtl_layout v{};
    if (!t || !guest || wombatvi_wtl_layout_v1(guest, &v) != WTL_OK) {
        r->plans[3]++;
        return 0;
    }
    plan->target = id;
    plan->target_start = t->start;
    int32_t count = 0;
    const int32_t matched = wombatvi_wtl_plan_v1(&t->layout, int64_t(t->start), &v, int64_t(start), out, capacity, &count);
    if (matched < 0) {
        r->plans[3]++;
        return 0;
    }
    plan->matched = matched;
    plan->count = count;
    plan->engine = WTR_PLAN_LAYOUT;
    r->plans[1]++;
    r->plans[2] += uint64_t(matched);
    return 1;
}

WTR_API void wombatvi_texreg_plan_stats_v1(wombatvi_texreg *r, uint64_t out[4]) {
    if (!r || !out) return;
    for (int i = 0; i < 4; i++) out[i] = r->plans[i].load(std::memory_order_relaxed);
}

WTR_API void wombatvi_texreg_stats_v1(wombatvi_texreg *r, uint64_t *ids, uint64_t *ranges) {
    if (!r) return;
    std::shared_lock guard(r->lock);
    if (ids) *ids = r->ids.size();
    if (ranges) *ranges = r->ranges;
}
}
