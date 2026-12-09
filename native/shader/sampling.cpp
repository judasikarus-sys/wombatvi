// SPDX-License-Identifier: AGPL-3.0-or-later
#include <algorithm>
#include <cstdint>
#include <limits>

extern "C" __declspec(dllexport) void wombatvi_srv_mip_window_v1(
    std::uint32_t first, std::uint32_t levels, std::uint32_t* most,
    std::uint32_t* count, float* min_lod) noexcept
{
    if (first >= levels || first <= *most) {
        return;
    }
    const auto skipped = first - *most;
    *most = first;
    if (*count != std::numeric_limits<std::uint32_t>::max()) {
        const auto remaining = *count > skipped ? *count - skipped : 0;
        *count = std::clamp(remaining, 1u, levels - first);
    }
    if (*min_lod > 0.0f) {
        *min_lod = std::max(0.0f, *min_lod - static_cast<float>(skipped));
    }
}
