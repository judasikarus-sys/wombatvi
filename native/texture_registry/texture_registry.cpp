// SPDX-License-Identifier: AGPL-3.0-or-later
// RT.A1/A2 texture ownership registry. See texture_registry.h.
#include "texture_registry.h"

#include <algorithm>
#include <array>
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
#include <unknwn.h>

void wtr_com_init(wtr_com_owner* owner, void* object) {
    owner->object = object;
}

void wtr_com_drop(wtr_com_owner* owner) {
    auto* object = static_cast<IUnknown*>(owner->object);
    owner->object = nullptr;
    if (object) {
        object->Release();
    }
}

void wtr_backing_init(wtr_backing* backing, void* base, uint64_t offset,
                      void* owner, wtr_backing_release release) {
    static std::atomic<uint64_t> generation{0};
    void* data = offset == 0 ? base : static_cast<unsigned char*>(base) + offset;
    *backing = {data, owner, release,
                generation.fetch_add(1, std::memory_order_relaxed) + 1};
}

void wtr_backing_drop(wtr_backing* backing) {
    const auto owner = backing->owner;
    const auto release = backing->release;
    *backing = {};
    if (release) {
        release(owner);
    }
}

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

// SHADOW.ALIAS.NATIVE: a visible range of GPU-written title memory, by start.
struct Visible {
    uint64_t end = 0, epoch = 0;
};

struct Journal {
    SrwLock lock;
    // Landings begun and not ended: ticket (= epoch) -> [start, end).
    std::unordered_map<uint64_t, std::pair<uint64_t, uint64_t>> inflight;
    // Visible ranges: disjoint and not touching (one's end < the next start).
    std::map<uint64_t, Visible> spans;
    // Out of memory with no range to join into: one range covering them all.
    bool all = false;
    uint64_t all_start = 0, all_end = 0, all_epoch = 0;
    std::atomic<uint64_t> in_flight{0};
    std::atomic<uint64_t> stats[6] = {};

    void count(int i, uint64_t n = 1) { stats[i].fetch_add(n, std::memory_order_relaxed); }

    // Joins [s, e) (epoch ep) into the range at `it` and every later range it
    // then reaches. No allocation: the node is reused (re-keyed if it moves).
    // The caller guarantees no range before `it` touches [s, e).
    void absorb(std::map<uint64_t, Visible>::iterator it, uint64_t s, uint64_t e, uint64_t ep) {
        const uint64_t ns = std::min(s, it->first);
        uint64_t ne = std::max(e, it->second.end), nep = std::max(ep, it->second.epoch);
        auto next = std::next(it);
        while (next != spans.end() && next->first <= ne) {
            ne = std::max(ne, next->second.end);
            nep = std::max(nep, next->second.epoch);
            next = spans.erase(next);
        }
        if (ns != it->first) {
            auto node = spans.extract(it);
            node.key() = ns;
            node.mapped() = Visible{ne, nep};
            spans.insert(std::move(node));
        } else {
            it->second = Visible{ne, nep};
        }
    }

    // Past the bound: the neighbours with the smallest gaps between them are
    // joined (the gaps with them) until at most half the bound is left.
    // Supersets only; nothing is dropped. Without memory for the gaps: all
    // into one.
    void coarsen() {
        constexpr size_t keep = WTR_GPU_SPANS / 2;
        if (spans.size() <= keep) return;
        uint64_t threshold = UINT64_MAX;
        try {
            std::vector<uint64_t> gaps;
            gaps.reserve(spans.size() - 1);
            for (auto it = spans.begin(), next = std::next(it); next != spans.end(); it = next++)
                gaps.push_back(next->first - it->second.end);
            const size_t need = spans.size() - keep;  // <= gaps.size(): keep >= 1
            std::nth_element(gaps.begin(), gaps.begin() + std::ptrdiff_t(need - 1), gaps.end());
            threshold = gaps[need - 1];
        } catch (const std::bad_alloc &) {
        }
        for (auto it = spans.begin(); it != spans.end();) {
            auto next = std::next(it);
            if (next == spans.end()) break;
            if (next->first - it->second.end <= threshold) {
                it->second.end = std::max(it->second.end, next->second.end);
                it->second.epoch = std::max(it->second.epoch, next->second.epoch);
                spans.erase(next);
                count(4);
            } else {
                it = next;
            }
        }
    }

    // [s, e) with epoch ep is visible. Under the lock; never throws.
    void add(uint64_t s, uint64_t e, uint64_t ep) {
        if (e <= s) return;
        if (all) {
            all_start = std::min(all_start, s);
            all_end = std::max(all_end, e);
            all_epoch = std::max(all_epoch, ep);
            return;
        }
        // The first range that may touch [s, e): the last one starting at or
        // before s if it reaches s, else the first one starting after s.
        auto it = spans.upper_bound(s);
        if (it != spans.begin()) {
            auto p = std::prev(it);
            if (p->second.end >= s) it = p;
        }
        if (it != spans.end() && it->first <= e) {
            absorb(it, s, e, ep);
            return;
        }
        try {
            spans.emplace(s, Visible{e, ep});
        } catch (const std::bad_alloc &) {
            count(4);
            // Joined into a neighbour (none touches it: the gap between is
            // covered as well), or the catch-all.
            if (spans.empty()) {
                all = true;
                all_start = s;
                all_end = e;
                all_epoch = ep;
                return;
            }
            auto next = spans.upper_bound(s);
            absorb(next != spans.end() ? next : std::prev(next), s, e, ep);
            return;
        }
        if (spans.size() > WTR_GPU_SPANS) coarsen();
    }
};

uint64_t end_of(uint64_t start, uint64_t bytes) { return start + bytes < start ? UINT64_MAX : start + bytes; }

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

namespace {
using PlacedKey = std::pair<uint64_t, std::array<uint32_t, 14>>;

PlacedKey placed_key(uint64_t address, const uint32_t* words) {
    PlacedKey key{};
    key.first = address;
    std::copy_n(words, key.second.size(), key.second.begin());
    return key;
}

struct PlacedReference {
    void* guest;
    void (*release)(void*);

    PlacedReference(void* value, void (*drop)(void*)) : guest(value), release(drop) {}
    PlacedReference(const PlacedReference&) = delete;
    PlacedReference& operator=(const PlacedReference&) = delete;

    ~PlacedReference() {
        if (guest) release(guest);
    }
};
}

struct wombatvi_texreg {
    std::map<PlacedKey, PlacedReference> placed;
    SrwLock lock;
    std::unordered_map<uint64_t, Entry> ids;
    // Indexed ranges by start; several may share a start.
    std::map<uint64_t, std::vector<uint64_t>> starts;
    // Longest indexed range ever: bounds the backward scan of `containing`.
    uint64_t longest = 0;
    // Write epochs of textures and of GPU landings (one order for both).
    std::atomic<uint64_t> epoch{0};
    uint64_t ranges = 0;
    std::atomic<uint64_t> plans[4] = {};
    // SHADOW.ALIAS.NATIVE (its own lock: the texture pass and the landings
    // never wait for the registry's).
    Journal journal;

    uint64_t next_epoch() { return epoch.fetch_add(1, std::memory_order_relaxed) + 1; }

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

WTR_API void wombatvi_texreg_destroy_v1(wombatvi_texreg *r) {
    if (!r) return;
    // Destruction is quiescent. Unlink before a guest release callback.
    while (!r->placed.empty()) {
        auto entry = r->placed.extract(r->placed.begin());
    }
    delete r;
}

WTR_API void* wombatvi_texreg_placed_find_v1(wombatvi_texreg* registry, uint64_t address,
                                            const uint32_t* words) {
    if (!registry || !words) return nullptr;
    std::shared_lock guard(registry->lock);
    auto it = registry->placed.find(placed_key(address, words));
    return it == registry->placed.end() ? nullptr : it->second.guest;
}

WTR_API int32_t wombatvi_texreg_placed_insert_v1(wombatvi_texreg* registry, uint64_t address,
                                               const uint32_t* words, void* guest,
                                               void (*release)(void*)) {
    if (!registry || !words || !guest || !release) return -1;
    std::unique_lock guard(registry->lock);
    try {
        return registry->placed.try_emplace(placed_key(address, words), guest, release).second ? 1 : 0;
    } catch (const std::bad_alloc&) {
        return -2;
    }
}

WTR_API uint64_t wombatvi_texreg_placed_count_v1(wombatvi_texreg* registry) {
    if (!registry) return 0;
    std::shared_lock guard(registry->lock);
    return registry->placed.size();
}

WTR_API int32_t wombatvi_texreg_placed_take_v1(wombatvi_texreg* registry, void* guest) {
    if (!registry || !guest) return 0;
    std::unique_lock guard(registry->lock);
    auto it = std::find_if(registry->placed.begin(), registry->placed.end(),
                           [guest](const auto& entry) { return entry.second.guest == guest; });
    if (it == registry->placed.end()) return 0;
    it->second.guest = nullptr;
    registry->placed.erase(it);
    return 1;
}

WTR_API int32_t wombatvi_texreg_mark_v1(wombatvi_texreg *r, uint64_t id, uint64_t start,
                                        uint64_t bytes, uint32_t flags, const wtr_shape *shape) {
    if (!r || id == 0 || flags == 0) return -1;
    std::unique_lock guard(r->lock);
    try {
        auto [it, fresh] = r->ids.try_emplace(id);
        Entry &e = it->second;
        if (fresh) e.epoch = r->next_epoch();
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
    return it->second.epoch = r->next_epoch();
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

WTR_API uint64_t wombatvi_texreg_gpu_begin_v1(wombatvi_texreg *r, uint64_t start, uint64_t bytes) {
    if (!r || bytes == 0) return 0;
    Journal &j = r->journal;
    const uint64_t ticket = r->next_epoch();
    std::unique_lock guard(j.lock);
    try {
        j.inflight.emplace(ticket, std::pair{start, end_of(start, bytes)});
    } catch (const std::bad_alloc &) {
        return 0;
    }
    // (Under the lock: a query that sees the count sees the entry.)
    j.in_flight.fetch_add(1, std::memory_order_release);
    j.count(0);
    return ticket;
}

WTR_API int32_t wombatvi_texreg_gpu_end_v1(wombatvi_texreg *r, uint64_t ticket) {
    if (!r || ticket == 0) return -1;
    Journal &j = r->journal;
    std::unique_lock guard(j.lock);
    auto it = j.inflight.find(ticket);
    if (it == j.inflight.end()) return -1;
    const auto [start, end] = it->second;
    j.inflight.erase(it);
    j.add(start, end, ticket);
    j.in_flight.fetch_sub(1, std::memory_order_release);
    j.count(1);
    return 0;
}

WTR_API uint64_t wombatvi_texreg_gpu_visible_v1(wombatvi_texreg *r, uint64_t start, uint64_t bytes) {
    if (!r || bytes == 0) return 0;
    Journal &j = r->journal;
    const uint64_t epoch = r->next_epoch();
    std::unique_lock guard(j.lock);
    j.add(start, end_of(start, bytes), epoch);
    j.count(2);
    return epoch;
}

WTR_API uint64_t wombatvi_texreg_gpu_inflight_v1(wombatvi_texreg *r, uint64_t start, uint64_t bytes) {
    if (!r || bytes == 0) return 0;
    Journal &j = r->journal;
    if (j.in_flight.load(std::memory_order_acquire) == 0) return 0;
    const uint64_t end = end_of(start, bytes);
    uint64_t newest = 0;
    {
        std::shared_lock guard(j.lock);
        for (const auto &[ticket, range] : j.inflight)
            if (range.first < end && start < range.second) newest = std::max(newest, ticket);
    }
    if (newest) j.count(5);
    return newest;
}

WTR_API int32_t wombatvi_texreg_gpu_take_v1(wombatvi_texreg *r, wtr_span *out, int32_t capacity, uint64_t *left) {
    if (!r || capacity < 0 || (capacity > 0 && !out)) return -1;
    Journal &j = r->journal;
    std::unique_lock guard(j.lock);
    int32_t n = 0;
    if (j.all && n < capacity) {
        out[n++] = wtr_span{j.all_start, j.all_end, j.all_epoch};
        j.all = false;
    }
    while (n < capacity && !j.spans.empty()) {
        auto it = j.spans.begin();
        out[n++] = wtr_span{it->first, it->second.end, it->second.epoch};
        j.spans.erase(it);
    }
    j.count(3, uint64_t(n));
    if (left) *left = j.spans.size() + (j.all ? 1 : 0);
    return n;
}

WTR_API void wombatvi_texreg_gpu_stats_v1(wombatvi_texreg *r, uint64_t out[8]) {
    if (!r || !out) return;
    Journal &j = r->journal;
    for (int i = 0; i < 6; i++) out[i] = j.stats[i].load(std::memory_order_relaxed);
    std::shared_lock guard(j.lock);
    out[6] = j.inflight.size();
    out[7] = j.spans.size() + (j.all ? 1 : 0);
}
}
