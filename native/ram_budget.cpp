// SPDX-License-Identifier: AGPL-3.0-or-later
#include "ram_budget.h"

#include <windows.h>

#include <algorithm>
#include <atomic>
#include <limits>

namespace {
constexpr uint64_t reserve = uint64_t{8} << 30;
constexpr uint64_t sample_interval_ms = 250;
std::atomic<uint64_t> next_sample{0};
/* Free memory as if this process held none of its own texture RAM: the
   sampled min(AvailPhys, AvailPageFile) plus the cache and staging bytes held
   at that moment (TEXTURE.NUKE P0.6: they are already missing from the
   sample, so subtracting staging again counted it twice, and the cache
   shrank its own budget as it filled). UINT64_MAX: no sample yet. */
std::atomic<uint64_t> sampled_free{std::numeric_limits<uint64_t>::max()};

constexpr uint64_t subtract(uint64_t bytes, uint64_t charge)
{
    return bytes - std::min(bytes, charge);
}

constexpr uint64_t add(uint64_t a, uint64_t b)
{
    return a > std::numeric_limits<uint64_t>::max() - b ? std::numeric_limits<uint64_t>::max() : a + b;
}
}

extern "C" uint64_t wombatvi_texture_ram_budget_from_v1(uint64_t free_without_us, uint64_t configured,
    uint64_t staging, uint64_t io_in_flight, uint32_t pressured)
{
    if (pressured || free_without_us == std::numeric_limits<uint64_t>::max()) {
        return 0;
    }
    /* Half of what would be free above the reserve; never above the cap.
       Staging and I/O in flight are charged once, against that. */
    const auto room = subtract(free_without_us, reserve) / 2;
    const auto budget = std::min(configured, room);
    return subtract(subtract(budget, staging), io_in_flight);
}

extern "C" uint64_t wombatvi_texture_ram_budget_v2(uint64_t now_ms, uint64_t configured,
    uint64_t cached, uint64_t staging, uint64_t io_in_flight, uint32_t pressured)
{
    auto next = next_sample.load(std::memory_order_relaxed);
    const auto deadline = now_ms + std::min(sample_interval_ms,
        std::numeric_limits<uint64_t>::max() - now_ms);
    if (now_ms >= next &&
        next_sample.compare_exchange_strong(next, deadline, std::memory_order_relaxed)) {
        MEMORYSTATUSEX status{};
        status.dwLength = sizeof(status);
        const auto free_without_us = GlobalMemoryStatusEx(&status)
            ? add(add(std::min(status.ullAvailPhys, status.ullAvailPageFile), cached), staging)
            : 0;
        sampled_free.store(free_without_us, std::memory_order_relaxed);
    }
    return wombatvi_texture_ram_budget_from_v1(sampled_free.load(std::memory_order_relaxed),
        configured, staging, io_in_flight, pressured);
}

extern "C" uint64_t wombatvi_texture_ram_budget_v1(uint64_t now_ms, uint64_t configured,
    uint64_t staging, uint64_t io_in_flight, uint32_t pressured)
{
    return wombatvi_texture_ram_budget_v2(now_ms, configured, 0, staging, io_in_flight, pressured);
}
