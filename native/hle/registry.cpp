// SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code)
#include "registry.h"

#include <atomic>
#include <mutex>
#include <string>
#include <string_view>
#include <vector>

namespace {
using Export = std::pair<std::string, uintptr_t>;
struct Module {
    std::string name;
    std::vector<std::string> patterns;
    std::vector<Export> exports;
};

std::once_flag initialized;
std::vector<Module> registry;
std::atomic<bool> ready{false};

std::string_view view(wombatvi_hle_text text) noexcept {
    return {reinterpret_cast<const char *>(text.bytes), text.size};
}

bool matches(std::string_view pattern, std::string_view dll) noexcept {
    if (pattern.ends_with('*')) {
        pattern.remove_suffix(1);
        dll = dll.substr(0, pattern.size());
    }
    if (pattern.size() != dll.size()) return false;
    for (size_t i = 0; i < pattern.size(); ++i) {
        const char c = dll[i];
        const char lower = c >= 'A' && c <= 'Z' ? static_cast<char>(c + ('a' - 'A')) : c;
        if (pattern[i] != lower) return false;
    }
    return true;
}

bool serves(const Module &module, std::string_view dll) noexcept {
    for (const auto &pattern : module.patterns)
        if (matches(pattern, dll)) return true;
    return false;
}
}

extern "C" int wombatvi_hle_init_v1(const wombatvi_hle_module *modules, size_t count) noexcept {
    try {
        std::call_once(initialized, [&] {
            std::vector<Module> copy;
            copy.reserve(count);
            for (size_t i = 0; i < count; ++i) {
                const auto &source = modules[i];
                Module &module = copy.emplace_back();
                module.name = view(source.name);
                for (size_t j = 0; j < source.pattern_count; ++j)
                    module.patterns.emplace_back(view(source.patterns[j]));
                for (size_t j = 0; j < source.export_count; ++j) {
                    const auto &entry = source.exports[j];
                    module.exports.emplace_back(view(entry.name), entry.address);
                }
            }
            registry.swap(copy);
            ready.store(true, std::memory_order_release);
        });
        return 1;
    } catch (...) {
        return 0;
    }
}

namespace {
const Module *find_handle(uintptr_t handle) noexcept {
    if (!ready.load(std::memory_order_acquire)) return nullptr;
    for (const auto &module : registry)
        if (reinterpret_cast<uintptr_t>(&module) == handle) return &module;
    return nullptr;
}

const Export *find_export(const Module &module, std::string_view symbol) noexcept {
    for (const auto &entry : module.exports)
        if (entry.first == symbol) return &entry;
    return nullptr;
}
}

extern "C" uintptr_t wombatvi_hle_module_v1(wombatvi_hle_text dll) noexcept {
    if (ready.load(std::memory_order_acquire))
        for (const auto &module : registry)
            if (serves(module, view(dll))) return reinterpret_cast<uintptr_t>(&module);
    return 0;
}

extern "C" int wombatvi_hle_module_name_v1(uintptr_t handle, wombatvi_hle_text *name) noexcept {
    const auto *module = find_handle(handle);
    if (!module) return 0;
    *name = {reinterpret_cast<const uint8_t *>(module->name.data()), module->name.size()};
    return 1;
}

extern "C" uintptr_t wombatvi_hle_module_export_v1(uintptr_t handle, wombatvi_hle_text name) noexcept {
    const auto *module = find_handle(handle);
    const auto *entry = module ? find_export(*module, view(name)) : nullptr;
    return entry ? entry->second : 0;
}

extern "C" int wombatvi_hle_allows_v1(wombatvi_hle_text dll,
                                      const wombatvi_hle_text *allow, size_t count) noexcept {
    for (size_t i = 0; i < count; ++i)
        if (matches(view(allow[i]), view(dll))) return 1;
    return 0;
}

extern "C" int wombatvi_hle_resolve_v1(wombatvi_hle_text dll, wombatvi_hle_text symbol,
                                       const wombatvi_hle_text *allow, size_t count,
                                       uintptr_t *address) noexcept {
    *address = 0;
    if (ready.load(std::memory_order_acquire)) {
        for (const auto &module : registry) {
            if (!serves(module, view(dll))) continue;
            if (const auto *entry = find_export(module, view(symbol))) {
                *address = entry->second;
                return WOMBATVI_HLE_GUEST;
            }
        }
    }
    return wombatvi_hle_allows_v1(dll, allow, count) ? WOMBATVI_HLE_HOST : WOMBATVI_HLE_MISSING;
}
