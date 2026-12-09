// SPDX-License-Identifier: GPL-3.0-or-later
#include <cstddef>
#include <cstdint>

extern "C" std::int32_t wombatvi_path_prefix_v1(
    const std::uint16_t* path,
    std::size_t path_len,
    const std::uint16_t* root,
    std::size_t root_len
) noexcept {
    if (!path || !root || root_len == 0)
        return -1;

    const auto separator = [](std::uint16_t c) noexcept {
        return c == '\\' || c == '/';
    };

    while (root_len > 0 && separator(root[root_len - 1]))
        --root_len;

    if (root_len == 0)
        return -1;

    if (path_len < root_len)
        return 0;

    for (std::size_t i = 0; i < root_len; ++i) {
        if (path[i] == root[i])
            continue;

        if (separator(path[i]) && separator(root[i]))
            continue;

        return 0;
    }

    return path_len == root_len ||
           separator(path[root_len]) ? 1 : 0;
}