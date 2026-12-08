// SPDX-License-Identifier: AGPL-3.0-or-later
// Native texture admission arithmetic (PLÅN J.1).
#include <algorithm>
#include <cstdint>

extern "C" {
uint64_t wombatvi_texture_floor_v1(uint64_t budget, uint32_t known)
{
    constexpr uint64_t floor = uint64_t{2} << 30;
    return known ? std::min(floor, budget / 4) : floor;
}

uint64_t wombatvi_texture_line_v1(uint64_t budget)
{
    const auto margin = std::max(uint64_t{768} << 20, budget / 20);
    return std::max(budget - std::min(budget, margin), budget / 100 * 90);
}

uint32_t wombatvi_texture_credited_v1(
    uint64_t used, uint64_t blocks, uint64_t buffers, uint64_t targets, uint64_t line)
{
    return used - std::min(used, blocks) + buffers + targets < line;
}

uint32_t wombatvi_texture_pc_room_v1(uint64_t budget, uint64_t used)
{
    return budget > 0 && used < budget / 4 * 3;
}
}
