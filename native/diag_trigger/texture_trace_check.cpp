// SPDX-License-Identifier: AGPL-3.0-or-later
// texture_trace check: the recorder's controls, overlaps, fault counts,
// hashes, bounds and manifest; and a fixture for the analyzer with two
// planted faults (CTest runs wombatvi_texture_trace_report on it):
//   0x1000  one 16-byte block of the staged memory differs from what was
//           decoded into it -> "memory at upload differs from the decoder's output"
//   0x5000  memory as decoded, but the detiled subresource holds a block
//           that is not in it -> "detiled output holds blocks not in title memory"
// Usage: wombatvi_texture_trace_check <fixture folder>
#include "texture_trace.h"

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <string>
#include <vector>

namespace {
int failures = 0;
void check(bool ok, const char *what)
{
    if (!ok) {
        std::fprintf(stderr, "FAIL: %s\n", what);
        ++failures;
    }
}

std::string slurp(const std::filesystem::path &p)
{
    std::ifstream in(p, std::ios::binary);
    return {std::istreambuf_iterator<char>(in), {}};
}

size_t count(const std::string &s, const std::string &needle)
{
    size_t n = 0;
    for (auto at = s.find(needle); at != std::string::npos; at = s.find(needle, at + 1)) ++n;
    return n;
}
} // namespace

int main(int argc, char **argv)
{
    if (argc < 2) {
        std::fprintf(stderr, "usage: wombatvi_texture_trace_check <fixture folder>\n");
        return 2;
    }
    namespace fs = std::filesystem;
    const fs::path folder = argv[1];
    std::error_code ec;
    fs::remove_all(folder, ec);

    // FNV-1a 64 published vectors.
    check(wtt_fnv1a64_v1(nullptr, 0) == 0xcbf29ce484222325ull, "fnv empty");
    check(wtt_fnv1a64_v1(reinterpret_cast<const uint8_t *>("a"), 1) == 0xaf63dc4c8601ec8cull, "fnv a");
    check(wtt_fnv1a64_v1(reinterpret_cast<const uint8_t *>("foobar"), 6) == 0x85944171f73967e8ull, "fnv foobar");

    // Controls.
    check(wtt_configure_v1("junk, 0", nullptr, 0, 0) == -1, "a list with no valid address is refused");
    check(wtt_configure_v1(nullptr, nullptr, 0, 0) == 0 && wtt_active_v1() == 0, "no list: inactive");
    wtt_faulted_v1(0x1000); // nothing traced: nothing happens
    const auto dir = folder.string();
    check(wtt_configure_v1(" 0x5000,0X1000 , zz, 0x1000", dir.c_str(), 0, 0) == 0, "configure");
    check(wtt_active_v1() == 1 && wtt_is_traced_v1(0x1000) && wtt_is_traced_v1(0x5000) && !wtt_is_traced_v1(0x2000), "traced set");
    char text[256];
    check(wtt_describe_v1(text, sizeof text) > 0 && std::strstr(text, "addresses=0x1000,0x5000") != nullptr, "describe");

    // Overlaps: until the length is known, 32 MiB are looked at.
    uint64_t tex[4], lo[4], hi[4];
    check(wtt_hits_v1(0x800, 0x1000, tex, lo, hi, 4) == 1 && tex[0] == 0x1000 && lo[0] == 0x1000 && hi[0] == 0x1800, "hit clipped at start");
    check(wtt_hits_v1(0x0, 0x800, tex, lo, hi, 4) == 0, "no hit before");
    check(wtt_hits_v1(0x4f00, 0x200, tex, lo, hi, 4) == 2, "both in the unknown span");

    // 0x1000: 256 bytes decoded, then staged with one block changed.
    std::vector<uint8_t> a(256);
    for (size_t i = 0; i < a.size(); ++i) a[i] = static_cast<uint8_t>(i * 7 + 1);
    wtt_decoded_v1(0x1000, 0, a.data(), a.size(), a.data(), 0x1234, 1, "fortran stream", 14);
    wtt_notified_v1(0x1000, 256, "page write\t(test)", 17);
    wtt_faulted_v1(0x1010);
    wtt_faulted_v1(0x1020);
    auto staged = a;
    staged[40] ^= 0xff;
    wtt_staged_v1(0x1000, staged.data(), staged.size(), 71);
    check(wtt_hits_v1(0x1080, 0x100, tex, lo, hi, 4) == 1 && tex[0] == 0x1000 && hi[0] == 0x1100, "length known after staging");
    // An 8x8 BC1 subresource: 2 x 2 blocks, rows 16 bytes apart, from the staged bytes.
    wtt_detiled_v1(0x1000, 0, 0, staged.data(), 32, staged.data(), 32, 16, 8, 8, 71, "native plan", 11);
    const uint32_t res[2] = {1, 2}, view[3] = {3, 4, 5};
    wtt_view_v1(0x1000, res, 2, view, 3, 1);
    wtt_view_v1(0x1000, res, 2, view, 3, 1); // the same view again: not recorded

    // 0x5000: as decoded, but one detiled block is foreign; the reference agrees.
    std::vector<uint8_t> b(128);
    for (size_t i = 0; i < b.size(); ++i) b[i] = static_cast<uint8_t>(255 - i);
    wtt_decoded_v1(0x5000, 0, b.data(), b.size(), nullptr, 0x99, 1, "fortran stream", 14);
    wtt_staged_v1(0x5000, b.data(), b.size(), 71);
    std::vector<uint8_t> linear(b.begin(), b.begin() + 32);
    for (int i = 8; i < 16; ++i) linear[i] = 0xee;
    wtt_detiled_v1(0x5000, 0, 0, linear.data(), linear.size(), linear.data(), linear.size(), 16, 8, 8, 71, "native plan", 11);
    wtt_detiled_v1(0x5000, 0, 0, linear.data(), linear.size(), nullptr, 0, 16, 8, 8, 71, "native plan", 11);

    uint64_t st[5];
    wtt_status_v1(st);
    check(st[0] == 9 && st[1] == 7 && st[3] == 0 && st[4] == 0, "status after the fixture");
    const auto manifest = slurp(folder / "trace-manifest.tsv");
    check(manifest.starts_with("# wombatvi texture trace v1"), "manifest header");
    check(count(manifest, "\tdecoded\t") == 2 && count(manifest, "\tstaged\t") == 2 && count(manifest, "\tdetiled\t") == 3, "event kinds");
    check(count(manifest, "\tview\t") == 1 && count(manifest, "\tnotified\t") == 1, "views once; notice");
    check(manifest.find("who=page write (test)") != std::string::npos, "tabs cleaned");
    check(manifest.find("title_cpu_write_faults=2") != std::string::npos, "faults told with the staging");
    check(manifest.find("reference_file=") == std::string::npos, "no reference file where it agrees");
    check(manifest.find("first_differing_now=-") != std::string::npos, "memory as written");

    // Bounds, in a separate folder: two files at most.
    const auto bounded = (folder / "bounded").string();
    check(wtt_configure_v1("0x9000", bounded.c_str(), 2, 0) == 0, "configure bounded");
    for (int i = 0; i < 4; ++i) wtt_staged_v1(0x9000, a.data(), a.size(), 71);
    wtt_status_v1(st);
    check(st[0] == 4 && st[1] == 2 && st[3] == 2, "file bound");
    check(count(slurp(folder / "bounded" / "trace-manifest.tsv"), "file=dropped") == 2, "dropped files named in the manifest");
    // No folder: events counted, nothing written.
    check(wtt_configure_v1("0x9000", nullptr, 0, 0) == 0, "configure without folder");
    wtt_staged_v1(0x9000, a.data(), a.size(), 71);
    wtt_status_v1(st);
    check(st[0] == 1 && st[1] == 0, "no folder: nothing written");

    if (failures) return 1;
    std::puts("wombatvi_texture_trace_check: all passed");
    return 0;
}
