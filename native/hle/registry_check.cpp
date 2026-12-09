// SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code)
#include "registry.h"

#include <atomic>
#include <string_view>
#include <thread>

namespace {
wombatvi_hle_text text(std::string_view s) {
    return {reinterpret_cast<const uint8_t *>(s.data()), s.size()};
}

bool check() {
    const wombatvi_hle_text prefix[] = {text("api-test-*")};
    const wombatvi_hle_text exact[] = {text("api-test-v1.dll")};
    const wombatvi_hle_export first[] = {{text("Shared"), 10}, {text("Shared"), 11}};
    const wombatvi_hle_export second[] = {{text("Shared"), 20}, {text("#7"), 21}};
    const wombatvi_hle_module input[] = {
        {text("first"), prefix, 1, first, 2},
        {text("second"), exact, 1, second, 2},
    };
    if (wombatvi_hle_init_v1(input, 2) != 1) return false;

    const auto dll = text("API-TEST-V1.DLL");
    const auto handle = wombatvi_hle_module_v1(dll);
    wombatvi_hle_text name{};
    if (!handle || !wombatvi_hle_module_name_v1(handle, &name)
        || std::string_view(reinterpret_cast<const char *>(name.bytes), name.size) != "first"
        || wombatvi_hle_module_export_v1(handle, text("Shared")) != 10
        || wombatvi_hle_module_export_v1(handle, text("#7")) != 0
        || wombatvi_hle_module_name_v1(1, &name)) return false;

    uintptr_t address{};
    return wombatvi_hle_resolve_v1(dll, text("Shared"), prefix, 1, &address) == WOMBATVI_HLE_GUEST
        && address == 10
        && wombatvi_hle_resolve_v1(dll, text("#7"), nullptr, 0, &address) == WOMBATVI_HLE_GUEST
        && address == 21
        && wombatvi_hle_resolve_v1(dll, text("shared"), prefix, 1, &address) == WOMBATVI_HLE_HOST
        && address == 0
        && wombatvi_hle_resolve_v1(text("api-test"), text("Shared"), prefix, 1, &address)
            == WOMBATVI_HLE_MISSING
        && address == 0;
}
}

int main() {
    std::atomic<bool> success{true};
    auto worker = [&] {
        for (int i = 0; i < 100; ++i)
            if (!check()) success = false;
    };
    std::jthread a(worker), b(worker), c(worker);
    worker();
    a.join();
    b.join();
    c.join();
    return success ? 0 : 1;
}
