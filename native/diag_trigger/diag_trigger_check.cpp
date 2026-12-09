// SPDX-License-Identifier: AGPL-3.0-or-later
// Regression test for the rendering diagnostics DLL (PHONE.P0): frame lists,
// key-armed windows, null-substitution accounting (also from many threads)
// and the report. CPU only. Original WOMBATVI code, 2026-12-07.
#include "diag_trigger.h"

#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <thread>
#include <vector>

static int failures = 0;
#define CHECK(c)                                                         \
    do {                                                                 \
        if (!(c)) {                                                      \
            std::fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__, __LINE__, #c); \
            failures++;                                                  \
        }                                                                \
    } while (0)

static std::string report() {
    std::vector<char> buffer(1 << 20);
    uint32_t n = wdg_report_v1(buffer.data(), static_cast<uint32_t>(buffer.size()));
    CHECK(n < buffer.size() && buffer[n] == '\0' && std::strlen(buffer.data()) == n);
    return std::string(buffer.data(), n);
}

static bool has(const std::string &s, const char *what) { return s.find(what) != std::string::npos; }

int main() {
    // Invalid controls are refused and change nothing.
    CHECK(wdg_configure_v1("5-x", 0x13, 4) == -1);
    CHECK(wdg_configure_v1("9-3", 0x13, 4) == -1);
    CHECK(wdg_configure_v1("0", 0x13, 4) == -1);
    CHECK(wdg_configure_v1("", 0x13, 0) == -1);
    CHECK(wdg_configure_v1("", 0x13, 65) == -1);
    CHECK(wdg_configure_v1("", 1, 4) == -1);  // a mouse button
    CHECK(wdg_configure_v1("", 255, 4) == -1);

    // Frame ranges.
    CHECK(wdg_configure_v1(" 10-12 , 20 ", 0x13, 3) == 0);
    for (uint64_t f : {0ull, 9ull, 13ull, 19ull, 21ull}) CHECK(!wdg_listed_v1(f));
    for (uint64_t f : {10ull, 11ull, 12ull, 20ull}) CHECK(wdg_listed_v1(f));

    // Key windows: a press at present p captures p+2 .. p+1+window; holding
    // the key arms nothing more; a new press moves the window.
    CHECK(wdg_poll_v1(30, 0) == 0);
    CHECK(wdg_frame_v1() == 31);
    CHECK(wdg_poll_v1(31, 1) == 33);
    CHECK(!wdg_listed_v1(32) && wdg_listed_v1(33) && wdg_listed_v1(35) && !wdg_listed_v1(36));
    CHECK(wdg_poll_v1(32, 1) == 0);
    CHECK(wdg_poll_v1(33, 0) == 0);
    CHECK(wdg_poll_v1(34, 1) == 36);
    CHECK(!wdg_listed_v1(35) && wdg_listed_v1(36) && wdg_listed_v1(38) && !wdg_listed_v1(39));
    CHECK(wdg_listed_v1(11));  // ranges still apply

    // No key configured: presses arm nothing.
    CHECK(wdg_configure_v1(nullptr, 0, 4) == 0);
    CHECK(wdg_poll_v1(40, 1) == 0);
    CHECK(!wdg_listed_v1(42));

    // Substitutions: counted per reason; captured frames list every slot.
    CHECK(wdg_configure_v1("51", 0x13, 4) == 0);
    std::string first = report();  // the configuration line, and an empty interval
    CHECK(has(first, "diagnostic capture: key 0x13"));
    CHECK(has(first, "1 frame ranges: 51-51"));
    wdg_poll_v1(49, 0);  // building frame 50: not captured
    wdg_null_v1(700000, WDG_NULL_WAITING, WDG_KIND_PLACED);
    wdg_null_v1(700000, WDG_NULL_WAITING, WDG_KIND_PLACED);
    wdg_poll_v1(50, 0);  // building frame 51: captured
    wdg_null_v1(12, WDG_NULL_UNMADE, WDG_KIND_SHADER);
    wdg_null_v1(900001, WDG_NULL_MIRROR_FAILED, WDG_KIND_UNORDERED);
    wdg_null_v1(5, 99, WDG_KIND_OTHER);  // unknown reason: counted as other
    std::string second = report();
    CHECK(has(second, "unmade 1, make-failed 0, waiting-for-host-copy 2, mirror-failed 1"));
    CHECK(has(second, "most frequent slots: 700000 waiting-for-host-copy x2"));
    CHECK(has(second, "captured frame 51 null-slot substitutions: 3; 5 other/other 12 unmade/shader 900001 mirror-failed/unordered"));
    CHECK(!has(second, "captured frame 50"));
    CHECK(!has(second, "diagnostic capture: key"));  // said once

    // A new interval starts empty; totals carry on.
    std::string third = report();
    CHECK(has(third, "unmade 0, make-failed 0, waiting-for-host-copy 0, mirror-failed 0, neutral-until-lists-ran 0, guest-map-null 0; distinct slots 0"));
    CHECK(has(third, "since the start: 1, 0, 2, 1"));

    // Many threads: nothing lost.
    {
        std::vector<std::thread> threads;
        for (uint32_t t = 0; t < 8; t++)
            threads.emplace_back([t] {
                for (uint32_t i = 0; i < 20000; i++) wdg_null_v1(t * 100000 + i % 1000, 1 + i % 4, WDG_KIND_PLACED);
            });
        for (auto &t : threads) t.join();
        std::string r = report();
        CHECK(has(r, "unmade 40000, make-failed 40000, waiting-for-host-copy 40000, mirror-failed 40000, neutral-until-lists-ran 0, guest-map-null 0; distinct slots 8000 (0 more"));
    }

    // A small buffer is cut, terminated, and the interval still ends.
    {
        wdg_null_v1(1, WDG_NULL_UNMADE, WDG_KIND_SHADER);
        char small[16];
        uint32_t n = wdg_report_v1(small, sizeof small);
        CHECK(n == 15 && small[15] == '\0');
        CHECK(has(report(), "unmade 0,"));
    }

    // Neutral and guest-map substitutions have their own counts.
    wdg_null_v1(7, WDG_NULL_NEUTRAL, WDG_KIND_SHADER);
    wdg_null_v1(8, WDG_NULL_HIGH, WDG_KIND_SHADER);
    wdg_null_v1(8, WDG_NULL_HIGH, WDG_KIND_SHADER);
    CHECK(has(report(), "neutral-until-lists-ran 1, guest-map-null 2;"));

    // GPU writes put into title memory, against placed textures.
    CHECK(wdg_configure_v1("200", 0, 4) == 0);
    wdg_placed_v1(0xA, 0x100000, 0x20000);       // two blocks
    wdg_placed_v1(0xB, 0x110000, 0x100);         // inside A's second block
    wdg_placed_v1(0xC, 0x400000, 0x10);
    wdg_placed_v1(0xD, 0x40000000, 0x40000000);  // 1 GiB: indexed in part
    wdg_placed_v1(0xE, 0, 0);                    // empty: ignored
    wdg_poll_v1(198, 0);                         // building frame 199
    wdg_landed_v1(0x10FFF0, 0x20);               // A (32 bytes) and B (its first 16)
    wdg_landed_v1(0x110080, 0x10);               // A and B
    wdg_landed_v1(0x200000, 0x1000);             // nothing
    wdg_landed_v1(0x400010, 0x10);               // just past C: nothing
    wdg_poll_v1(199, 0);                         // building frame 200: captured
    wdg_landed_v1(0x400000, 0x1);                // C
    std::string puts = report();
    CHECK(has(puts, "5 puts, 3 of them into the memory of 3 placed textures"));
    CHECK(has(puts, "placed textures known 4 (1 indexed in part"));
    CHECK(has(puts, " 0xa@0x100000+0x20000 x2 48 199-199"));
    CHECK(has(puts, " 0xb@0x110000+0x100 x2 32 199-199"));
    CHECK(has(puts, " 0xc@0x400000+0x10 x1 1 200-200"));
    CHECK(has(puts, "captured frame 200 GPU puts into placed textures: 1 textures; 0xc"));
    CHECK(!has(puts, "captured frame 199"));
    // Moved and released textures are counted where they are now.
    wdg_placed_v1(0xA, 0x500000, 0x10);
    wdg_placed_gone_v1(0xB);
    wdg_placed_gone_v1(0x999);                   // unknown: nothing
    wdg_landed_v1(0x100000, 0x20000);
    wdg_landed_v1(0x500000, 0x4);
    std::string moved = report();
    CHECK(has(moved, "2 puts, 1 of them into the memory of 1 placed textures filled from title memory; placed textures known 3"));
    CHECK(has(moved, " 0xa@0x500000+0x10 x1 4 "));
    CHECK(has(moved, "since the start: 7 puts, 4 into placed textures"));
    wdg_landed_v1(0x40000000 + 0x10000000 - 0x10, 0x20);  // inside D's indexed part
    CHECK(has(report(), "1 of them into the memory of 1 placed textures"));

    // Key presses are reported once.
    CHECK(wdg_configure_v1(nullptr, 0x13, 2) == 0);
    wdg_poll_v1(100, 1);
    std::string armed = report();
    CHECK(has(armed, "diagnostic capture window armed by key: frames 102-103"));
    CHECK(!has(report(), "armed by key"));

    if (failures) {
        std::fprintf(stderr, "%d failure(s)\n", failures);
        return 1;
    }
    std::puts("wombatvi_diag_check: all passed");
    return 0;
}
