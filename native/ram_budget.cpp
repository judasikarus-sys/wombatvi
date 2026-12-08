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
std::atomic<uint64_t> sampled_room{0};

constexpr uint64_t subtract(uint64_t bytes, uint64_t charge)
{
    return bytes - std::min(bytes, charge);
}
}

extern "C" uint64_t wombatvi_texture_ram_budget_v1(uint64_t now_ms, uint64_t configured,
    uint64_t staging, uint64_t io_in_flight, uint32_t pressured)
{
    auto next = next_sample.load(std::memory_order_relaxed);
    const auto deadline = now_ms + std::min(sample_interval_ms,
        std::numeric_limits<uint64_t>::max() - now_ms);
    if (now_ms >= next &&
        next_sample.compare_exchange_strong(next, deadline, std::memory_order_relaxed)) {
        MEMORYSTATUSEX status{};
        status.dwLength = sizeof(status);
        const auto room = GlobalMemoryStatusEx(&status)
            ? subtract(std::min(status.ullAvailPhys, status.ullAvailPageFile), reserve) / 2
            : 0;
        sampled_room.store(room, std::memory_order_relaxed);
    }
    if (pressured) {
        return 0;
    }
    const auto budget = std::min(configured, sampled_room.load(std::memory_order_relaxed));
    return subtract(subtract(budget, staging), io_in_flight);
}
