// SPDX-License-Identifier: AGPL-3.0-or-later
// WOMBATVI rendering diagnostics (PHONE.P0): see diag_trigger.h. C++20.
// Original WOMBATVI code, 2026-12-07.
#include "diag_trigger.h"

#include <algorithm>
#include <atomic>
#include <charconv>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <map>
#include <mutex>
#include <string>
#include <string_view>
#include <unordered_map>
#include <vector>

#include "../common/wombat_switch.h"

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#endif

namespace {

constexpr uint32_t kDefaultKey = 0x13;  // VK_PAUSE
constexpr uint32_t kDefaultWindow = 4;
constexpr uint32_t kMaxWindow = 64;
constexpr size_t kMaxRanges = 64;
constexpr size_t kMaxSlots = 65536;     // distinct (slot, reason) kept per interval
constexpr size_t kMaxEvents = 16384;    // substitutions kept from captured frames
constexpr size_t kSlotsPerFrameLine = 256;

struct Range {
    uint64_t first, last;
};

// Published once and never freed: readers on every draw take it without a lock;
// a test reconfiguring leaks the previous one (a few bytes).
struct Config {
    std::vector<Range> ranges;
    uint32_t key = kDefaultKey;
    uint32_t window = kDefaultWindow;
    std::string problems;  // invalid environment values, said in the first report
};

std::atomic<const Config *> g_config{nullptr};
std::mutex g_config_lock;

std::atomic<uint64_t> g_presented{0};
std::atomic<uint64_t> g_armed_first{0};
std::atomic<uint64_t> g_armed_last{0};
std::atomic<bool> g_was_down{false};

struct Event {
    uint64_t frame;
    uint32_t index, reason, kind;
};

struct Nulls {
    std::mutex lock;
    uint64_t total[7]{};
    uint64_t interval[7]{};
    std::unordered_map<uint64_t, uint64_t> slots;  // (index << 8 | reason) -> count
    uint64_t slots_dropped = 0;
    std::vector<Event> events;
    uint64_t events_dropped = 0;
    uint64_t interval_from = 1;
    std::vector<std::pair<uint64_t, uint64_t>> arms;  // windows armed this interval (first, last)
    bool said_config = false;
};
Nulls g_nulls;

// SHADOW.ALIAS evidence: placed textures by the 64 KiB blocks of title memory
// they lie in, and the GPU writes put into that memory.
constexpr uint64_t kBlock = uint64_t{1} << 16;
constexpr uint64_t kMaxBlocksPerTexture = 4096;  // 256 MiB indexed; the rest counted
constexpr size_t kMaxCapturedHits = 16384;

struct Placed {
    uint64_t start, bytes;
};
struct HitStat {
    uint64_t landings = 0, bytes = 0, first_frame = 0, last_frame = 0;
};
struct Landings {
    std::mutex lock;
    std::unordered_map<uint64_t, Placed> textures;
    std::unordered_map<uint64_t, std::vector<uint64_t>> blocks;
    uint64_t too_large = 0;
    uint64_t puts = 0, puts_hit = 0, total_puts = 0, total_hit = 0;
    std::unordered_map<uint64_t, HitStat> hits;  // this interval, by texture id
    std::vector<std::pair<uint64_t, uint64_t>> captured;  // (frame, id)
    uint64_t captured_dropped = 0;
    uint64_t interval_from = 1;
};
Landings g_landed;

void index_blocks(Landings &l, uint64_t id, const Placed &p, bool add) {
    uint64_t first = p.start / kBlock, last = (p.start + p.bytes - 1) / kBlock;
    if (last - first + 1 > kMaxBlocksPerTexture) {
        if (add) l.too_large++;
        last = first + kMaxBlocksPerTexture - 1;
    }
    for (uint64_t b = first; b <= last; b++) {
        if (add) {
            l.blocks[b].push_back(id);
        } else if (auto it = l.blocks.find(b); it != l.blocks.end()) {
            std::erase(it->second, id);
            if (it->second.empty()) l.blocks.erase(it);
        }
    }
}

const char *reason_name(uint32_t r) {
    switch (r) {
    case WDG_NULL_UNMADE: return "unmade";
    case WDG_NULL_MAKE_FAILED: return "make-failed";
    case WDG_NULL_WAITING: return "waiting-for-host-copy";
    case WDG_NULL_MIRROR_FAILED: return "mirror-failed";
    case WDG_NULL_NEUTRAL: return "neutral-until-lists-ran";
    case WDG_NULL_HIGH: return "guest-map-null";
    default: return "other";
    }
}

const char *kind_name(uint32_t k) {
    switch (k) {
    case WDG_KIND_SHADER: return "shader";
    case WDG_KIND_PLACED: return "placed";
    case WDG_KIND_PLACED_UAV: return "placed-uav";
    case WDG_KIND_UNORDERED: return "unordered";
    case WDG_KIND_CONSTANT: return "constant";
    default: return "other";
    }
}

std::string_view trim(std::string_view s) {
    while (!s.empty() && wombat_switch_space(static_cast<unsigned char>(s.front()))) s.remove_prefix(1);
    while (!s.empty() && wombat_switch_space(static_cast<unsigned char>(s.back()))) s.remove_suffix(1);
    return s;
}

bool parse_u64(std::string_view s, uint64_t &out) {
    s = trim(s);
    int base = 10;
    if (s.size() > 2 && s[0] == '0' && (s[1] == 'x' || s[1] == 'X')) {
        s.remove_prefix(2);
        base = 16;
    }
    if (s.empty()) return false;
    auto [end, ec] = std::from_chars(s.data(), s.data() + s.size(), out, base);
    return ec == std::errc{} && end == s.data() + s.size();
}

// "a-b,c": ranges, each first <= last; empty text: none.
bool parse_frames(std::string_view text, std::vector<Range> &out) {
    out.clear();
    if (trim(text).empty()) return true;
    while (true) {
        size_t comma = text.find(',');
        std::string_view part = trim(text.substr(0, comma));
        Range r{};
        size_t dash = part.find('-');
        if (dash == std::string_view::npos) {
            if (!parse_u64(part, r.first)) return false;
            r.last = r.first;
        } else if (!parse_u64(part.substr(0, dash), r.first) || !parse_u64(part.substr(dash + 1), r.last)) {
            return false;
        }
        if (r.first == 0 || r.last < r.first || out.size() == kMaxRanges) return false;
        out.push_back(r);
        if (comma == std::string_view::npos) return true;
        text.remove_prefix(comma + 1);
    }
}

const Config *from_environment() {
    auto *c = new Config;
    if (const char *f = std::getenv("VICTORY_DIAG_FRAMES"); f && !parse_frames(f, c->ranges)) {
        c->ranges.clear();
        c->problems += "VICTORY_DIAG_FRAMES=" + std::string(f) + " is not a frame list (first-last,n): no frame ranges; ";
    }
    if (const char *k = std::getenv("VICTORY_DIAG_KEY")) {
        // A number is a key code (0: no key; codes below 8 are mouse buttons
        // and refused); otherwise an off spelling is no key, an on spelling
        // (TILL) the default key.
        uint64_t v = 0;
        int sw = wombat_switch_parse(k);
        if (parse_u64(k, v)) {
            if (v == 0 || (v >= 8 && v <= 254)) {
                c->key = static_cast<uint32_t>(v);
            } else {
                c->problems += "VICTORY_DIAG_KEY=" + std::string(k) + " is not a keyboard virtual-key code 8..254: the default 0x13 (Pause); ";
            }
        } else if (sw == WOMBAT_SWITCH_OFF) {
            c->key = 0;
        } else if (sw != WOMBAT_SWITCH_ON && sw != WOMBAT_SWITCH_UNSET) {
            c->problems += "VICTORY_DIAG_KEY=" + std::string(k) + " is not a key code or on/off value: the default 0x13 (Pause); ";
        }
    }
    if (const char *w = std::getenv("VICTORY_DIAG_WINDOW")) {
        uint64_t v = 0;
        if (!trim(w).empty()) {
            if (parse_u64(w, v) && v >= 1 && v <= kMaxWindow) {
                c->window = static_cast<uint32_t>(v);
            } else {
                c->problems += "VICTORY_DIAG_WINDOW=" + std::string(w) + " is not 1..64: the default 4; ";
            }
        }
    }
    return c;
}

const Config &config() {
    if (const Config *c = g_config.load(std::memory_order_acquire)) return *c;
    std::lock_guard guard(g_config_lock);
    if (const Config *c = g_config.load(std::memory_order_acquire)) return *c;
    const Config *c = from_environment();
    g_config.store(c, std::memory_order_release);
    return *c;
}

bool listed(uint64_t frame) {
    if (frame == 0) return false;
    uint64_t first = g_armed_first.load(std::memory_order_acquire);
    if (first != 0 && frame >= first && frame <= g_armed_last.load(std::memory_order_acquire)) return true;
    for (const Range &r : config().ranges)
        if (frame >= r.first && frame <= r.last) return true;
    return false;
}

void append(std::string &s, const char *format, auto... args) {
    char line[512];
    int n = std::snprintf(line, sizeof line, format, args...);
    if (n > 0) s.append(line, static_cast<size_t>(std::min<int>(n, sizeof line - 1)));
}

}  //Vordhosbn

extern "C" {

WDG_API int32_t wdg_configure_v1(const char *frames, uint32_t key, uint32_t window) {
    auto *c = new Config;
    if ((frames && !parse_frames(frames, c->ranges)) || window < 1 || window > kMaxWindow || key > 254 || (key != 0 && key < 8)) {
        delete c;
        return -1;
    }
    c->key = key;
    c->window = window;
    std::lock_guard guard(g_config_lock);
    g_config.store(c, std::memory_order_release);
    g_armed_first.store(0, std::memory_order_release);
    g_armed_last.store(0, std::memory_order_release);
    g_was_down.store(false);
    return 0;
}

WDG_API uint64_t wdg_poll_v1(uint64_t presented, int32_t key_down) {
    g_presented.store(presented, std::memory_order_release);
    const Config &c = config();
    bool down = c.key != 0 && key_down != 0;
    bool was = g_was_down.exchange(down);
    if (!down || was) return 0;
    uint64_t first = presented + 2, last = presented + 1 + c.window;
    // Readers check first, then last: widen last before moving first.
    g_armed_first.store(0, std::memory_order_release);
    g_armed_last.store(last, std::memory_order_release);
    g_armed_first.store(first, std::memory_order_release);
    std::lock_guard guard(g_nulls.lock);
    if (g_nulls.arms.size() < 64) g_nulls.arms.emplace_back(first, last);
    return first;
}

WDG_API uint64_t wdg_presented_v1(uint64_t presented) {
    int32_t down = 0;
#ifdef _WIN32
    if (uint32_t key = config().key) down = (GetAsyncKeyState(static_cast<int>(key)) & 0x8000) != 0;
#endif
    return wdg_poll_v1(presented, down);
}

WDG_API uint64_t wdg_frame_v1(void) { return g_presented.load(std::memory_order_acquire) + 1; }

WDG_API int32_t wdg_listed_v1(uint64_t frame) { return listed(frame) ? 1 : 0; }

WDG_API void wdg_null_v1(uint32_t index, uint32_t reason, uint32_t kind) {
    uint64_t frame = wdg_frame_v1();
    if (reason > 6) reason = 0;
    bool captured = listed(frame);
    std::lock_guard guard(g_nulls.lock);
    g_nulls.total[reason]++;
    g_nulls.interval[reason]++;
    uint64_t key = static_cast<uint64_t>(index) << 8 | reason;
    if (auto it = g_nulls.slots.find(key); it != g_nulls.slots.end()) {
        it->second++;
    } else if (g_nulls.slots.size() < kMaxSlots) {
        g_nulls.slots.emplace(key, 1);
    } else {
        g_nulls.slots_dropped++;
    }
    if (captured) {
        if (g_nulls.events.size() < kMaxEvents) {
            g_nulls.events.push_back({frame, index, reason, kind});
        } else {
            g_nulls.events_dropped++;
        }
    }
}

WDG_API void wdg_placed_v1(uint64_t id, uint64_t start, uint64_t bytes) {
    if (bytes == 0 || start + bytes < start) return;
    std::lock_guard guard(g_landed.lock);
    if (auto it = g_landed.textures.find(id); it != g_landed.textures.end()) {
        index_blocks(g_landed, id, it->second, false);
        g_landed.textures.erase(it);
    }
    Placed p{start, bytes};
    g_landed.textures.emplace(id, p);
    index_blocks(g_landed, id, p, true);
}

WDG_API void wdg_placed_gone_v1(uint64_t id) {
    std::lock_guard guard(g_landed.lock);
    if (auto it = g_landed.textures.find(id); it != g_landed.textures.end()) {
        index_blocks(g_landed, id, it->second, false);
        g_landed.textures.erase(it);
    }
}

WDG_API void wdg_landed_v1(uint64_t at, uint64_t len) {
    if (len == 0 || at + len < at) return;
    uint64_t frame = wdg_frame_v1();
    bool captured = listed(frame);
    std::lock_guard guard(g_landed.lock);
    Landings &l = g_landed;
    l.puts++;
    l.total_puts++;
    std::vector<uint64_t> found;
    for (uint64_t b = at / kBlock, last = (at + len - 1) / kBlock; b <= last; b++) {
        auto it = l.blocks.find(b);
        if (it == l.blocks.end()) continue;
        for (uint64_t id : it->second) {
            if (std::find(found.begin(), found.end(), id) != found.end()) continue;
            const Placed &p = l.textures.at(id);
            uint64_t lo = std::max(at, p.start), hi = std::min(at + len, p.start + p.bytes);
            if (lo >= hi) continue;
            found.push_back(id);
            HitStat &h = l.hits[id];
            if (h.landings++ == 0) h.first_frame = frame;
            h.bytes += hi - lo;
            h.last_frame = frame;
            if (captured) {
                if (l.captured.size() < kMaxCapturedHits) {
                    l.captured.emplace_back(frame, id);
                } else {
                    l.captured_dropped++;
                }
            }
        }
    }
    if (!found.empty()) {
        l.puts_hit++;
        l.total_hit++;
    }
}

WDG_API uint32_t wdg_report_v1(char *out, uint32_t capacity) {
    if (!out || capacity == 0) return 0;
    const Config &c = config();
    uint64_t now = wdg_frame_v1();
    std::string s;
    {
        std::lock_guard guard(g_nulls.lock);
        Nulls &n = g_nulls;
        if (!n.said_config) {
            n.said_config = true;
            append(s, "diagnostic capture: key %#x (0: none), window %u frames, %zu frame ranges:", c.key, c.window, c.ranges.size());
            for (const Range &r : c.ranges) append(s, " %llu-%llu", static_cast<unsigned long long>(r.first), static_cast<unsigned long long>(r.last));
            s += '\n';
            if (!c.problems.empty()) s += "diagnostic capture controls rejected: " + c.problems + '\n';
        }
        for (auto [first, last] : n.arms)
            append(s, "diagnostic capture window armed by key: frames %llu-%llu\n", static_cast<unsigned long long>(first), static_cast<unsigned long long>(last));
        n.arms.clear();
        auto u = [](uint64_t v) { return static_cast<unsigned long long>(v); };
        append(s, "null-slot substitutions in frames %llu-%llu: unmade %llu, make-failed %llu, waiting-for-host-copy %llu, mirror-failed %llu, neutral-until-lists-ran %llu, guest-map-null %llu; distinct slots %zu (%llu more not kept); since the start: %llu, %llu, %llu, %llu, %llu, %llu\n",
               u(n.interval_from), u(now), u(n.interval[1]), u(n.interval[2]), u(n.interval[3]), u(n.interval[4]), u(n.interval[5]),
               u(n.interval[6]), n.slots.size(), u(n.slots_dropped), u(n.total[1]), u(n.total[2]), u(n.total[3]), u(n.total[4]),
               u(n.total[5]), u(n.total[6]));
        if (!n.slots.empty()) {
            std::vector<std::pair<uint64_t, uint64_t>> top(n.slots.begin(), n.slots.end());
            size_t keep = std::min<size_t>(top.size(), 16);
            std::partial_sort(top.begin(), top.begin() + static_cast<ptrdiff_t>(keep), top.end(),
                              [](auto &a, auto &b) { return a.second != b.second ? a.second > b.second : a.first < b.first; });
            s += "null-slot substitutions, most frequent slots:";
            for (size_t i = 0; i < keep; i++)
                append(s, " %llu %s x%llu", static_cast<unsigned long long>(top[i].first >> 8), reason_name(static_cast<uint32_t>(top[i].first & 0xff)),
                       static_cast<unsigned long long>(top[i].second));
            s += '\n';
        }
        // Captured frames: every substitution, grouped by frame, in slot order.
        std::map<uint64_t, std::vector<Event>> frames;
        for (const Event &e : n.events) frames[e.frame].push_back(e);
        for (auto &[frame, events] : frames) {
            std::sort(events.begin(), events.end(), [](const Event &a, const Event &b) { return a.index != b.index ? a.index < b.index : a.reason < b.reason; });
            append(s, "captured frame %llu null-slot substitutions: %zu;", static_cast<unsigned long long>(frame), events.size());
            for (size_t i = 0; i < events.size() && i < kSlotsPerFrameLine; i++)
                append(s, " %u %s/%s", events[i].index, reason_name(events[i].reason), kind_name(events[i].kind));
            if (events.size() > kSlotsPerFrameLine) append(s, " (%zu more)", events.size() - kSlotsPerFrameLine);
            s += '\n';
        }
        if (n.events_dropped) append(s, "captured-frame substitutions not kept: %llu\n", static_cast<unsigned long long>(n.events_dropped));
        std::fill(std::begin(n.interval), std::end(n.interval), 0);
        n.slots.clear();
        n.slots_dropped = 0;
        n.events.clear();
        n.events_dropped = 0;
        n.interval_from = now;
    }
    {
        std::lock_guard guard(g_landed.lock);
        Landings &l = g_landed;
        auto u = [](uint64_t v) { return static_cast<unsigned long long>(v); };
        append(s, "GPU writes put into title memory in frames %llu-%llu: %llu puts, %llu of them into the memory of %zu placed textures filled from title memory; placed textures known %zu (%llu indexed in part, too large); since the start: %llu puts, %llu into placed textures\n",
               u(l.interval_from), u(now), u(l.puts), u(l.puts_hit), l.hits.size(), l.textures.size(), u(l.too_large), u(l.total_puts), u(l.total_hit));
        if (!l.hits.empty()) {
            std::vector<std::pair<uint64_t, HitStat>> top(l.hits.begin(), l.hits.end());
            size_t keep = std::min<size_t>(top.size(), 16);
            std::partial_sort(top.begin(), top.begin() + static_cast<ptrdiff_t>(keep), top.end(),
                              [](auto &a, auto &b) { return a.second.landings != b.second.landings ? a.second.landings > b.second.landings : a.first < b.first; });
            s += "placed textures most written by GPU puts (id texture@start+bytes xputs bytes frames):";
            for (size_t i = 0; i < keep; i++) {
                const Placed *p = nullptr;
                if (auto it = l.textures.find(top[i].first); it != l.textures.end()) p = &it->second;
                append(s, " %#llx@%#llx+%#llx x%llu %llu %llu-%llu", u(top[i].first), u(p ? p->start : 0), u(p ? p->bytes : 0), u(top[i].second.landings),
                       u(top[i].second.bytes), u(top[i].second.first_frame), u(top[i].second.last_frame));
            }
            s += '\n';
        }
        std::map<uint64_t, std::vector<uint64_t>> frames;
        for (auto [frame, id] : l.captured) frames[frame].push_back(id);
        for (auto &[frame, ids] : frames) {
            std::sort(ids.begin(), ids.end());
            ids.erase(std::unique(ids.begin(), ids.end()), ids.end());
            append(s, "captured frame %llu GPU puts into placed textures: %zu textures;", u(frame), ids.size());
            for (size_t i = 0; i < ids.size() && i < kSlotsPerFrameLine; i++) append(s, " %#llx", u(ids[i]));
            if (ids.size() > kSlotsPerFrameLine) append(s, " (%zu more)", ids.size() - kSlotsPerFrameLine);
            s += '\n';
        }
        if (l.captured_dropped) append(s, "captured-frame puts not kept: %llu\n", u(l.captured_dropped));
        l.puts = l.puts_hit = 0;
        l.hits.clear();
        l.captured.clear();
        l.captured_dropped = 0;
        l.interval_from = now;
    }
    size_t len = std::min<size_t>(s.size(), capacity - 1);
    std::memcpy(out, s.data(), len);
    out[len] = '\0';
    return static_cast<uint32_t>(len);
}

}  // extern "C"
