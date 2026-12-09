// SPDX-License-Identifier: AGPL-3.0-or-later
// WOMBATVI texture trace recorder (see texture_trace.h). Original WOMBATVI
// code, 2026-12-09 (TEXTURE.NUKE P0.4).
#include "texture_trace.h"

#include <algorithm>
#include <array>
#include <atomic>
#include <cerrno>
#include <charconv>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <format>
#include <mutex>
#include <span>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace {

constexpr uint64_t unknown_span = 32ull << 20; // until an upload gives the length
constexpr size_t max_traced = 16;
constexpr uint64_t default_files = 512;
constexpr uint64_t default_bytes = 2ull << 30;
constexpr uint64_t manifest_cap = 64ull << 20;
constexpr size_t max_views = 256;

struct Traced {
    uint64_t at = 0;
    std::atomic<uint64_t> len{0};
    std::atomic<uint64_t> faults{0};
    std::atomic<uint64_t> last_fault{0};

    uint64_t span() const noexcept
    {
        const auto n = len.load(std::memory_order_relaxed);
        return n ? n : unknown_span;
    }
};

struct State {
    std::array<Traced, max_traced> list{};
    // Published once the list is complete; read by the fault handler.
    std::atomic<uint32_t> count{0};
    std::string folder;
    uint64_t max_files = default_files;
    uint64_t max_bytes = default_bytes;
    std::mutex io;
    std::FILE *manifest = nullptr;
    bool manifest_failed = false;
    uint64_t manifest_bytes = 0;
    uint64_t seq = 0;
    uint64_t files = 0;
    uint64_t bytes = 0;
    std::vector<std::pair<uint64_t, std::vector<uint32_t>>> views;
    std::atomic<uint64_t> events{0};
    std::atomic<uint64_t> dropped{0};
    std::atomic<uint64_t> failures{0};
};

State g;
std::mutex config_mutex;
bool configured = false;

uint64_t saturating_add(uint64_t a, uint64_t b) noexcept
{
    return a > UINT64_MAX - b ? UINT64_MAX : a + b;
}

// Parses "0x1,0x2": the valid, non-zero addresses, sorted, unique, at most 16.
std::vector<uint64_t> parse_addresses(std::string_view text)
{
    std::vector<uint64_t> out;
    while (!text.empty()) {
        const auto comma = text.find(',');
        auto item = text.substr(0, comma);
        text = comma == std::string_view::npos ? std::string_view{} : text.substr(comma + 1);
        while (!item.empty() && (item.front() == ' ' || item.front() == '\t')) item.remove_prefix(1);
        while (!item.empty() && (item.back() == ' ' || item.back() == '\t')) item.remove_suffix(1);
        if (item.starts_with("0x") || item.starts_with("0X")) item.remove_prefix(2);
        uint64_t v = 0;
        const auto [end, ec] = std::from_chars(item.data(), item.data() + item.size(), v, 16);
        if (!item.empty() && ec == std::errc{} && end == item.data() + item.size() && v != 0) out.push_back(v);
    }
    std::ranges::sort(out);
    out.erase(std::unique(out.begin(), out.end()), out.end());
    if (out.size() > max_traced) out.resize(max_traced);
    return out;
}

// Replaces the state. Caller holds config_mutex.
void install(const std::vector<uint64_t> &addresses, std::string folder, uint64_t max_files, uint64_t max_bytes)
{
    g.count.store(0, std::memory_order_release);
    std::lock_guard lock(g.io);
    if (g.manifest) std::fclose(g.manifest);
    g.manifest = nullptr;
    g.manifest_failed = false;
    g.manifest_bytes = g.seq = g.files = g.bytes = 0;
    g.views.clear();
    g.events = 0;
    g.dropped = 0;
    g.failures = 0;
    g.folder = std::move(folder);
    g.max_files = max_files ? max_files : default_files;
    g.max_bytes = max_bytes ? max_bytes : default_bytes;
    for (size_t i = 0; i < max_traced; ++i) {
        auto &t = g.list[i];
        t.at = i < addresses.size() ? addresses[i] : 0;
        t.len = 0;
        t.faults = 0;
        t.last_fault = 0;
    }
    g.count.store(static_cast<uint32_t>(addresses.size()), std::memory_order_release);
}

// Reads the environment once unless wtt_configure_v1 came first.
void ensure()
{
    static std::once_flag once;
    std::call_once(once, [] {
        std::lock_guard lock(config_mutex);
        if (configured) return;
        configured = true;
        const char *list = std::getenv("VICTORY_TEXTURE_TRACE");
        const char *dir = std::getenv("VICTORY_TEXTURE_TRACE_DIR");
        if (!dir || !*dir) dir = std::getenv("VICTORY_CAPTURE");
        install(list ? parse_addresses(list) : std::vector<uint64_t>{}, dir ? dir : "", 0, 0);
    });
}

std::span<Traced> traced()
{
    ensure();
    return {g.list.data(), g.count.load(std::memory_order_acquire)};
}

Traced *find(uint64_t at)
{
    for (auto &t : traced()) {
        if (t.at == at) return &t;
    }
    return nullptr;
}

// Tabs and line ends would break the manifest's columns.
std::string clean(const char *text, uint32_t len)
{
    std::string s = text ? std::string(text, len) : std::string();
    for (auto &c : s) {
        if (c == '\t' || c == '\n' || c == '\r') c = ' ';
    }
    return s.empty() ? std::string("-") : s;
}

std::string hex64(uint64_t v) { return std::format("{:016x}", v); }

// Opens `name` in the trace folder for writing, creating the folder.
// Caller holds g.io.
std::FILE *open_in_folder(std::string_view name)
{
    std::error_code ec;
    const std::filesystem::path folder(g.folder);
    std::filesystem::create_directories(folder, ec);
    const auto path = folder / std::filesystem::path(name);
#ifdef _WIN32
    return _wfopen(path.c_str(), L"wb");
#else
    return std::fopen(path.c_str(), "wb");
#endif
}

struct Payload {
    const char *key;   // manifest field naming the file
    std::string stage; // part of the file name
    const uint8_t *data;
    uint64_t len;
};

// Opens the manifest on first use. Caller holds g.io.
bool open_manifest()
{
    if (g.manifest) return true;
    if (g.folder.empty() || g.manifest_failed) return false;
    g.manifest = open_in_folder("trace-manifest.tsv");
    if (!g.manifest) {
        g.manifest_failed = true;
        g.failures.fetch_add(1, std::memory_order_relaxed);
        return false;
    }
    const std::string_view header = "# wombatvi texture trace v1\tseq\tframe\tkind\ttexture\tfields...\n";
    std::fwrite(header.data(), 1, header.size(), g.manifest);
    g.manifest_bytes = header.size();
    return true;
}

// One event: its byte files (within the bounds) and its manifest line.
void emit(const Traced &t, std::string_view kind, std::string fields, std::initializer_list<Payload> payloads = {})
{
    std::lock_guard lock(g.io);
    const auto seq = g.seq++;
    const auto frame = wdg_frame_v1();
    for (const auto &p : payloads) {
        if (!p.data || g.folder.empty()) continue;
        if (g.files >= g.max_files || p.len > g.max_bytes - std::min(g.bytes, g.max_bytes)) {
            g.dropped.fetch_add(1, std::memory_order_relaxed);
            fields += std::format("\t{}=dropped", p.key);
            continue;
        }
        const auto name = std::format("trace-{:x}-{:04}-{}-f{}.bin", t.at, seq, p.stage, frame);
        std::FILE *f = open_in_folder(name);
        const bool ok = f && std::fwrite(p.data, 1, p.len, f) == p.len;
        if (f && std::fclose(f) != 0) {
            fields += std::format("\t{}=failed", p.key);
            g.failures.fetch_add(1, std::memory_order_relaxed);
            continue;
        }
        if (!ok) {
            g.failures.fetch_add(1, std::memory_order_relaxed);
            fields += std::format("\t{}=failed", p.key);
            continue;
        }
        ++g.files;
        g.bytes += p.len;
        fields += std::format("\t{}={}", p.key, name);
    }
    g.events.fetch_add(1, std::memory_order_relaxed);
    if (!open_manifest()) return;
    const auto line = std::format("{}\t{}\t{}\t{:x}\t{}\n", seq, frame, kind, t.at, fields);
    if (g.manifest_bytes + line.size() > manifest_cap) {
        g.dropped.fetch_add(1, std::memory_order_relaxed);
        return;
    }
    if (std::fwrite(line.data(), 1, line.size(), g.manifest) != line.size() || std::fflush(g.manifest) != 0) {
        g.failures.fetch_add(1, std::memory_order_relaxed);
        return;
    }
    g.manifest_bytes += line.size();
}

std::string first_difference(const uint8_t *a, uint64_t a_len, const uint8_t *b, uint64_t b_len)
{
    const auto n = std::min(a_len, b_len);
    for (uint64_t i = 0; i < n; ++i) {
        if (a[i] != b[i]) return std::to_string(i);
    }
    return a_len != b_len ? std::to_string(n) : std::string("-");
}

std::string words(const uint32_t *w, uint32_t n)
{
    std::string s;
    for (uint32_t i = 0; i < n; ++i) s += std::format("{}{:x}", i ? "," : "", w[i]);
    return s.empty() ? std::string("-") : s;
}

} // namespace

extern "C" {

WDG_API int32_t wtt_configure_v1(const char *addresses, const char *folder, uint64_t max_files, uint64_t max_bytes)
{
    auto list = addresses ? parse_addresses(addresses) : std::vector<uint64_t>{};
    if (addresses && list.empty()) return -1;
    std::lock_guard lock(config_mutex);
    configured = true;
    install(list, folder ? folder : "", max_files, max_bytes);
    return 0;
}

WDG_API int32_t wtt_active_v1(void) { return traced().empty() ? 0 : 1; }

WDG_API int32_t wtt_is_traced_v1(uint64_t at) { return find(at) ? 1 : 0; }

WDG_API uint32_t wtt_hits_v1(uint64_t at, uint64_t len, uint64_t *texture, uint64_t *lo, uint64_t *hi, uint32_t capacity)
{
    const auto end = saturating_add(at, len);
    uint32_t n = 0;
    for (const auto &t : traced()) {
        const auto l = std::max(at, t.at);
        const auto h = std::min(end, saturating_add(t.at, t.span()));
        if (l >= h) continue;
        if (n < capacity && texture && lo && hi) {
            texture[n] = t.at;
            lo[n] = l;
            hi[n] = h;
        }
        ++n;
    }
    return n;
}

WDG_API uint64_t wtt_fnv1a64_v1(const uint8_t *bytes, uint64_t len)
{
    uint64_t h = 0xcbf29ce484222325ull;
    for (uint64_t i = 0; i < len; ++i) {
        h ^= bytes[i];
        h *= 0x100000001b3ull;
    }
    return h;
}

WDG_API void wtt_faulted_v1(uint64_t at)
{
    // No lock, no allocation, no I/O; nothing before the list is published.
    const auto n = g.count.load(std::memory_order_acquire);
    for (uint32_t i = 0; i < n; ++i) {
        auto &t = g.list[i];
        if (at >= t.at && at < saturating_add(t.at, t.span())) {
            t.faults.fetch_add(1, std::memory_order_relaxed);
            t.last_fault.store(wdg_frame_v1(), std::memory_order_relaxed);
        }
    }
}

WDG_API void wtt_notified_v1(uint64_t at, uint64_t len, const char *who, uint32_t who_len)
{
    const auto end = saturating_add(at, len);
    for (const auto &t : traced()) {
        const auto lo = std::max(at, t.at);
        const auto hi = std::min(end, saturating_add(t.at, t.span()));
        if (lo < hi) emit(t, "notified", std::format("offset={}\tbytes={}\twho={}", lo - t.at, hi - lo, clean(who, who_len)));
    }
}

WDG_API void wtt_decoded_v1(uint64_t texture, uint64_t offset, const uint8_t *bytes, uint64_t len, const uint8_t *now,
    uint64_t source, uint32_t bc, const char *how, uint32_t how_len)
{
    const auto *t = find(texture);
    if (!t || !bytes) return;
    emit(*t, "decoded",
        std::format("offset={}\tbytes={}\tfnv={}\tmemory_now={}\tfirst_differing_now={}\tsource={}\tbc={}\thow={}", offset, len,
            hex64(wtt_fnv1a64_v1(bytes, len)), now ? hex64(wtt_fnv1a64_v1(now, len)) : std::string("-"),
            now ? first_difference(bytes, len, now, len) : std::string("-"), hex64(source), bc, clean(how, how_len)),
        {{"file", std::format("decoded-o{:x}", offset), bytes, len}});
}

WDG_API void wtt_staged_v1(uint64_t at, const uint8_t *tiled, uint64_t len, int32_t format)
{
    auto *t = find(at);
    if (!t || !tiled) return;
    t->len.store(len, std::memory_order_relaxed);
    const bool zero = std::all_of(tiled, tiled + len, [](uint8_t b) { return b == 0; });
    emit(*t, "staged",
        std::format("bytes={}\tfnv={}\tall_zero={}\ttitle_cpu_write_faults={}\tlast_fault_frame={}\tformat={}", len,
            hex64(wtt_fnv1a64_v1(tiled, len)), zero ? 1 : 0, t->faults.load(std::memory_order_relaxed),
            t->last_fault.load(std::memory_order_relaxed), format),
        {{"file", "staged", tiled, len}});
}

WDG_API void wtt_detiled_v1(uint64_t at, uint32_t mip, uint32_t slice, const uint8_t *linear, uint64_t len,
    const uint8_t *reference, uint64_t reference_len, uint64_t pitch, uint32_t width, uint32_t height, int32_t format,
    const char *path, uint32_t path_len)
{
    const auto *t = find(at);
    if (!t || !linear) return;
    const auto differing = reference ? first_difference(reference, reference_len, linear, len) : std::string("-");
    const auto shape = std::format("m{}-s{}-p{}-w{}-h{}-f{}", mip, slice, pitch, width, height, format);
    const bool keep_reference = reference && differing != "-";
    emit(*t, "detiled",
        std::format("mip={}\tslice={}\tbytes={}\tfnv={}\treference_fnv={}\tfirst_differing_from_reference={}\tpitch={}\t"
                    "width={}\theight={}\tformat={}\tpath={}",
            mip, slice, len, hex64(wtt_fnv1a64_v1(linear, len)),
            reference ? hex64(wtt_fnv1a64_v1(reference, reference_len)) : std::string("-"), differing, pitch, width, height,
            format, clean(path, path_len)),
        {{"file", "detiled-" + shape, linear, len},
            {"reference_file", "reference-" + shape, keep_reference ? reference : nullptr, reference_len}});
}

WDG_API void wtt_view_v1(uint64_t at, const uint32_t *resource, uint32_t resource_words, const uint32_t *view,
    uint32_t view_words, int32_t made)
{
    const auto *t = find(at);
    if (!t) return;
    std::vector<uint32_t> key(resource, resource + (resource ? resource_words : 0));
    if (view) key.insert(key.end(), view, view + view_words);
    {
        std::lock_guard lock(g.io);
        const auto seen = std::ranges::find(g.views, std::pair{at, key});
        if (seen != g.views.end() || g.views.size() >= max_views) return;
        g.views.emplace_back(at, std::move(key));
    }
    emit(*t, "view",
        std::format("resource={}\tview={}\tmade={}", words(resource, resource ? resource_words : 0),
            words(view, view ? view_words : 0), made ? 1 : 0));
}

WDG_API void wtt_status_v1(uint64_t out[5])
{
    std::lock_guard lock(g.io);
    out[0] = g.events.load(std::memory_order_relaxed);
    out[1] = g.files;
    out[2] = g.bytes;
    out[3] = g.dropped.load(std::memory_order_relaxed);
    out[4] = g.failures.load(std::memory_order_relaxed);
}

WDG_API uint32_t wtt_describe_v1(char *out, uint32_t capacity)
{
    std::string s = "addresses=";
    for (const auto &t : traced()) s += std::format("{}{:#x}", s.back() == '=' ? "" : ",", t.at);
    {
        std::lock_guard lock(g.io);
        s += std::format(" folder={} max_files={} max_bytes={}", g.folder.empty() ? "-" : g.folder, g.max_files, g.max_bytes);
    }
    if (!out || capacity == 0) return 0;
    const auto n = static_cast<uint32_t>(std::min<size_t>(s.size(), capacity - 1));
    std::memcpy(out, s.data(), n);
    out[n] = '\0';
    return n;
}

} // extern "C"
