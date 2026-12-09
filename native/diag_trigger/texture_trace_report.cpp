// SPDX-License-Identifier: AGPL-3.0-or-later
// WOMBATVI texture trace analyzer (TEXTURE.NUKE P0.4): finds the first stage
// at which a traced texture's bytes go wrong, from the manifest and byte
// files texture_trace.cpp writes. Replaced the Python analyzer (deleted); reads
// no log and needs no Python. Original WOMBATVI code, 2026-12-09.
//
// Usage: wombatvi_texture_trace_report <capture folder> <0xaddress> [<out folder>]
//
// 1. Integrity: each byte file's FNV-1a 64 against the manifest's.
// 2. Decoded -> memory: decoded pieces are applied in event order to a model
//    of the texture's memory; each staged read (memory as an upload took it)
//    is compared with the model in 16-byte blocks: blocks decoded but
//    different (stale, overwritten, written elsewhere) and blocks never
//    decoded.
// 3. Memory -> detiled: every block of each detiled subresource must occur
//    in the staged bytes it was detiled from (detiling only moves blocks; no
//    tiling code is used here). Native-plan vs reference-walk differences
//    recorded at run time are listed.
// 4. For looking at with an independent decoder (any DDS viewer, texconv,
//    RenderDoc): each detiled subresource as a .dds file in its DXGI format;
//    blocks changed since the previous staging of the same subresource as a
//    .pgm mask. Views of the texture are listed.
//
// Writes only into <out folder> (default <capture folder>/trace-report).
// Exit: 0 analysed, 1 no events for the address, 2 usage or unreadable input.
#include <charconv>
#include <cstdint>
#include <cstdio>
#include <filesystem>
#include <format>
#include <fstream>
#include <map>
#include <optional>
#include <string>
#include <string_view>
#include <unordered_set>
#include <vector>

namespace {

namespace fs = std::filesystem;

struct Event {
    uint64_t seq = 0;
    uint64_t frame = 0;
    std::string kind;
    uint64_t texture = 0;
    std::map<std::string, std::string, std::less<>> f;

    std::string_view get(std::string_view key) const
    {
        const auto it = f.find(key);
        return it == f.end() ? std::string_view("-") : std::string_view(it->second);
    }
    std::optional<uint64_t> num(std::string_view key) const
    {
        const auto v = get(key);
        uint64_t n = 0;
        const auto [end, ec] = std::from_chars(v.data(), v.data() + v.size(), n);
        if (ec != std::errc{} || end != v.data() + v.size()) return std::nullopt;
        return n;
    }
};

void out(const std::string &s) { std::fputs(s.c_str(), stdout); }

std::optional<uint64_t> parse_hex(std::string_view s)
{
    if (s.starts_with("0x") || s.starts_with("0X")) s.remove_prefix(2);
    uint64_t v = 0;
    const auto [end, ec] = std::from_chars(s.data(), s.data() + s.size(), v, 16);
    if (s.empty() || ec != std::errc{} || end != s.data() + s.size()) return std::nullopt;
    return v;
}

std::vector<std::string_view> split(std::string_view s, char c)
{
    std::vector<std::string_view> parts;
    while (true) {
        const auto at = s.find(c);
        parts.push_back(s.substr(0, at));
        if (at == std::string_view::npos) return parts;
        s.remove_prefix(at + 1);
    }
}

std::optional<std::vector<Event>> events_of(const fs::path &manifest, uint64_t address)
{
    std::ifstream in(manifest, std::ios::binary);
    if (!in) return std::nullopt;
    std::vector<Event> evs;
    std::string line;
    while (std::getline(in, line)) {
        if (line.empty() || line.front() == '#') continue;
        if (line.back() == '\r') line.pop_back();
        const auto cols = split(line, '\t');
        if (cols.size() < 4) continue;
        Event e;
        const auto tex = parse_hex(cols[3]);
        if (!tex || *tex != address) continue;
        e.texture = *tex;
        std::from_chars(cols[0].data(), cols[0].data() + cols[0].size(), e.seq);
        std::from_chars(cols[1].data(), cols[1].data() + cols[1].size(), e.frame);
        e.kind = cols[2];
        for (size_t i = 4; i < cols.size(); ++i) {
            const auto eq = cols[i].find('=');
            if (eq != std::string_view::npos) e.f.emplace(std::string(cols[i].substr(0, eq)), std::string(cols[i].substr(eq + 1)));
        }
        evs.push_back(std::move(e));
    }
    return evs;
}

std::optional<std::string> read_file(const fs::path &folder, std::string_view name)
{
    if (name.empty() || name == "-" || name == "dropped" || name == "failed") return std::nullopt;
    const auto path = folder / fs::path(name).filename();
    std::ifstream in(path, std::ios::binary);
    if (!in) return std::nullopt;
    return std::string(std::istreambuf_iterator<char>(in), {});
}

uint64_t fnv(std::string_view d)
{
    uint64_t h = 0xcbf29ce484222325ull;
    for (unsigned char b : d) {
        h ^= b;
        h *= 0x100000001b3ull;
    }
    return h;
}

// DXGI format -> bytes per block (BCn, 4x4 texels) or per texel; 0 unknown.
struct Shape {
    uint32_t bytes = 0;
    bool block = false;
};
Shape shape_of(uint64_t format)
{
    switch (format) {
    case 70: case 71: case 72: case 79: case 80: case 81: return {8, true};               // BC1, BC4
    case 73: case 74: case 75: case 76: case 77: case 78:                                 // BC2, BC3
    case 82: case 83: case 84: case 94: case 95: case 96: case 97: case 98: case 99: return {16, true}; // BC5, BC6H, BC7
    case 9: case 10: case 11: case 12: case 13: case 14: return {8, false};                       // R16G16B16A16
    case 1: case 2: case 3: case 4: return {16, false};                                           // R32G32B32A32
    case 23: case 24: case 25: case 26: case 27: case 28: case 29: case 30: case 31: case 32: // R10G10B10A2, R11G11B10, R8G8B8A8
    case 33: case 34: case 35: case 36: case 37: case 38: case 39: case 40: case 41: case 42: case 43: // R16G16, R32
    case 87: case 88: case 89: case 90: case 91: case 92: case 93: return {4, false};              // B8G8R8A8/X8
    case 48: case 49: case 50: case 51: case 52: case 53: case 54: case 55: case 56: case 57: case 58: case 59: // R8G8, R16
    case 85: case 86: case 115: return {2, false};                                        // B5G6R5, B5G5R5A1, B4G4R4A4
    case 60: case 61: case 62: case 63: case 64: case 65: return {1, false};              // R8, A8
    default: return {};
    }
}

// The subresource's rows without their padding.
std::string packed_rows(std::string_view data, uint64_t pitch, uint64_t row_bytes, uint64_t rows)
{
    std::string s;
    for (uint64_t r = 0; r < rows; ++r) {
        const auto at = r * pitch;
        if (at >= data.size()) break;
        s.append(data.substr(at, row_bytes));
    }
    return s;
}

template <typename T> void put(std::string &s, T v) { s.append(reinterpret_cast<const char *>(&v), sizeof v); }

// A DDS file (DX10 header) holding one 2D subresource in its DXGI format.
bool write_dds(const fs::path &path, uint32_t format, uint32_t width, uint32_t height, std::string_view rows, bool block, uint32_t pitch)
{
    std::string s = "DDS ";
    put<uint32_t>(s, 124);
    put<uint32_t>(s, 0x1 | 0x2 | 0x4 | 0x1000 | (block ? 0x80000u : 0x8u)); // caps height width pixelformat, linearsize/pitch
    put<uint32_t>(s, height);
    put<uint32_t>(s, width);
    put<uint32_t>(s, block ? static_cast<uint32_t>(rows.size()) : pitch);
    put<uint32_t>(s, 0); // depth
    put<uint32_t>(s, 1); // mip levels
    for (int i = 0; i < 11; ++i) put<uint32_t>(s, 0);
    put<uint32_t>(s, 32);         // pixel format size
    put<uint32_t>(s, 0x4);        // fourcc
    s.append("DX10");
    for (int i = 0; i < 5; ++i) put<uint32_t>(s, 0);
    put<uint32_t>(s, 0x1000);     // caps: texture
    for (int i = 0; i < 4; ++i) put<uint32_t>(s, 0);
    put<uint32_t>(s, format);
    put<uint32_t>(s, 3);          // TEXTURE2D
    put<uint32_t>(s, 0);
    put<uint32_t>(s, 1);          // array size
    put<uint32_t>(s, 0);
    s.append(rows);
    std::ofstream o(path, std::ios::binary);
    return o.write(s.data(), static_cast<std::streamsize>(s.size())).good();
}

// A binary PGM, one pixel per block: 255 where the block changed.
uint64_t write_mask(const fs::path &path, std::string_view a, std::string_view b, uint64_t pitch, uint64_t bw, uint64_t bh, uint64_t size)
{
    std::string px(bw * bh, '\0');
    uint64_t changed = 0;
    for (uint64_t y = 0; y < bh; ++y) {
        for (uint64_t x = 0; x < bw; ++x) {
            const auto o = y * pitch + x * size;
            if (a.substr(std::min<size_t>(o, a.size()), size) != b.substr(std::min<size_t>(o, b.size()), size)) {
                px[y * bw + x] = static_cast<char>(255);
                ++changed;
            }
        }
    }
    std::ofstream o(path, std::ios::binary);
    o << std::format("P5\n{} {}\n255\n", bw, bh);
    o.write(px.data(), static_cast<std::streamsize>(px.size()));
    return changed;
}

} // namespace

int main(int argc, char **argv)
{
    if (argc < 3) {
        out("usage: wombatvi_texture_trace_report <capture folder> <0xaddress> [<out folder>]\n");
        return 2;
    }
    const fs::path folder = argv[1];
    const auto address = parse_hex(argv[2]);
    if (!address) {
        out(std::format("not a hex address: {}\n", argv[2]));
        return 2;
    }
    const fs::path report = argc > 3 ? fs::path(argv[3]) : folder / "trace-report";
    const auto evs = events_of(folder / "trace-manifest.tsv", *address);
    if (!evs) {
        out(std::format("cannot read {}\n", (folder / "trace-manifest.tsv").string()));
        return 2;
    }
    out(std::format("texture {:#x}: {} events\n", *address, evs->size()));
    if (evs->empty()) {
        out("no events for this address: was VICTORY_TEXTURE_TRACE set to it, in a diagnostics build?\n");
        return 1;
    }
    std::error_code ec;
    fs::create_directories(report, ec);
    struct Bad {
        std::string what;
        uint64_t frame, seq;
    };
    std::optional<Bad> first_bad;

    // 1. Integrity.
    uint64_t bad = 0, checked = 0, missing = 0;
    for (const auto &e : *evs) {
        for (auto [key, hash] : {std::pair{"file", "fnv"}, std::pair{"reference_file", "reference_fnv"}}) {
            const auto name = e.get(key);
            if (name == "-") continue;
            const auto data = read_file(folder, name);
            if (!data) {
                ++missing;
                continue;
            }
            ++checked;
            if (std::format("{:016x}", fnv(*data)) != e.get(hash)) {
                ++bad;
                out(std::format("  event {}: {} differs from its recorded hash\n", e.seq, name));
            }
        }
    }
    out(std::format("1. integrity: {} files checked, {} differ, {} not available (dropped, failed or missing)\n", checked, bad, missing));

    // 2. Decoded -> memory.
    std::optional<uint64_t> length;
    for (const auto &e : *evs) {
        if (e.kind == "staged" && (length = e.num("bytes"))) break;
    }
    std::string model(length.value_or(0), '\0');
    std::string covered(length.value_or(0), '\0');
    out("2. decoded pieces against what each upload read:\n");
    for (const auto &e : *evs) {
        if (e.kind == "decoded") {
            const auto off = e.num("offset").value_or(0);
            std::string note;
            if (e.get("first_differing_now") != "-")
                note = std::format(" memory right after differs at +{} (write did not land here, or was overwritten)", e.get("first_differing_now"));
            out(std::format("  f={} decoded +{:#x} {} B via {}{}\n", e.frame, off, e.get("bytes"), e.get("how"), note));
            if (const auto data = read_file(folder, e.get("file")); data && length && off < *length) {
                const auto n = std::min<uint64_t>(data->size(), *length - off);
                model.replace(off, n, data->substr(0, n));
                covered.replace(off, n, std::string(n, '\1'));
            }
        } else if (e.kind == "notified") {
            out(std::format("  f={} notified +{:#x} {} B by {}\n", e.frame, e.num("offset").value_or(0), e.get("bytes"), e.get("who")));
        } else if (e.kind == "staged") {
            const auto data = read_file(folder, e.get("file"));
            if (!data || !length) {
                out(std::format("  f={} staged (no file)\n", e.frame));
                continue;
            }
            constexpr uint64_t size = 16;
            uint64_t never = 0, decoded = 0;
            const auto end = std::min<uint64_t>(data->size(), *length);
            for (uint64_t i = 0; i + size <= end; i += size) {
                if (std::string_view(*data).substr(i, size) == std::string_view(model).substr(i, size)) continue;
                if (std::string_view(covered).substr(i, size).find('\1') != std::string_view::npos) ++decoded;
                else ++never;
            }
            out(std::format("  f={} staged: {} of {} blocks differ from the decoded bytes, {} never decoded and not as modelled; "
                            "title CPU write faults so far {}\n",
                e.frame, decoded, *length / size, never, e.get("title_cpu_write_faults")));
            if (decoded && !first_bad) first_bad = Bad{"memory at upload differs from the decoder's output", e.frame, e.seq};
        }
    }

    // 3. Memory -> detiled, and 4. files for an independent decoder.
    out("3. detiled subresources against the staged bytes they came from:\n");
    std::optional<std::string> staged;
    std::unordered_set<std::string_view> staged_blocks;
    uint64_t staged_block_size = 0;
    std::map<std::pair<uint64_t, uint64_t>, std::string> previous;
    for (const auto &e : *evs) {
        if (e.kind == "staged") {
            staged = read_file(folder, e.get("file"));
            staged_blocks.clear();
            staged_block_size = 0;
            continue;
        }
        if (e.kind != "detiled") continue;
        const auto format = e.num("format").value_or(0);
        const auto mip = e.num("mip").value_or(0), slice = e.num("slice").value_or(0);
        std::string line = std::format("  f={} m{} s{} {}x{} f{} via {}", e.frame, mip, slice, e.get("width"), e.get("height"), format, e.get("path"));
        if (e.get("first_differing_from_reference") != "-") {
            line += std::format("; native plan DIFFERS from the reference walk at byte {}", e.get("first_differing_from_reference"));
            if (!first_bad) first_bad = Bad{"native detile differs from the reference walk", e.frame, e.seq};
        }
        const auto shape = shape_of(format);
        const auto data = read_file(folder, e.get("file"));
        if (data && shape.bytes && e.get("path").find("not held") == std::string_view::npos) {
            const auto w = e.num("width").value_or(0), h = e.num("height").value_or(0), pitch = e.num("pitch").value_or(0);
            const auto bw = shape.block ? (w + 3) / 4 : w, bh = shape.block ? (h + 3) / 4 : h;
            const auto rows = packed_rows(*data, pitch, bw * shape.bytes, bh);
            if (staged) {
                if (staged_block_size != shape.bytes) {
                    staged_blocks.clear();
                    for (uint64_t i = 0; i + shape.bytes <= staged->size(); i += shape.bytes)
                        staged_blocks.insert(std::string_view(*staged).substr(i, shape.bytes));
                    staged_block_size = shape.bytes;
                }
                uint64_t foreign = 0;
                for (uint64_t i = 0; i + shape.bytes <= rows.size(); i += shape.bytes)
                    foreign += !staged_blocks.contains(std::string_view(rows).substr(i, shape.bytes));
                line += std::format("; {} of {} blocks not found in the staged bytes", foreign, bw * bh);
                if (foreign && !first_bad) first_bad = Bad{"detiled output holds blocks not in title memory", e.frame, e.seq};
            }
            const auto stem = std::format("f{}-m{}-s{}-e{}", e.frame, mip, slice, e.seq);
            line += write_dds(report / (stem + ".dds"), static_cast<uint32_t>(format), static_cast<uint32_t>(w), static_cast<uint32_t>(h), rows,
                        shape.block, static_cast<uint32_t>(bw * shape.bytes))
                ? std::format("; {}.dds", stem)
                : std::string("; dds not written");
            const auto key = std::pair{mip, slice};
            if (const auto it = previous.find(key); it != previous.end()) {
                const auto changed = write_mask(report / (stem + "-changed.pgm"), it->second, *data, pitch, bw, bh, shape.bytes);
                line += std::format("; {} blocks changed since the last staging", changed);
            }
            previous[key] = *data;
        } else if (data && !shape.bytes) {
            line += std::format("; format {} not handled", format);
        }
        out(line + "\n");
    }

    uint64_t views = 0;
    for (const auto &e : *evs) views += e.kind == "view";
    out(std::format("4. views of it: {}\n", views));
    uint64_t listed = 0;
    for (const auto &e : *evs) {
        if (e.kind != "view" || listed++ >= 16) continue;
        out(std::format("  resource {} view {} made {}\n", e.get("resource"), e.get("view"), e.get("made")));
    }
    out(first_bad ? std::format("first incorrect stage: {} (frame {}, event {})\n", first_bad->what, first_bad->frame, first_bad->seq)
                  : std::format("first incorrect stage: none found in the bytes compared; inspect the .dds files in {}\n", report.string()));
    return 0;
}
