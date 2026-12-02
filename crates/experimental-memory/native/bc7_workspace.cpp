// SPDX-License-Identifier: AGPL-3.0-only
#include "bc7_decode.h"

#include <limits>
#include <memory>
#include <new>

extern "C" int32_t fox_bc7_decode_v1(const uint8_t *input, uint64_t input_size,
    const uint16_t *frequencies, uint64_t frequency_count,
    const uint8_t *controls, uint64_t control_size,
    const uint8_t *dictionary, uint64_t dictionary_size,
    uint8_t *output, uint64_t output_size)
{
    static_assert(sizeof(size_t) == sizeof(uint64_t));
    if (!input || !frequencies || frequency_count != 128 * 9 ||
        !controls || control_size != 1024 || !dictionary || dictionary_size != 255 * 116 ||
        !output || output_size == 0 || output_size % 16 != 0 ||
        output_size > std::numeric_limits<size_t>::max() / 2) {
        return 1;
    }

    struct Workspace {
        std::unique_ptr<uint8_t[]> bytes;
        size_t capacity = 0;
    };
    thread_local Workspace scratch;
    const size_t required = output_size * 2;
    if (scratch.capacity < required) {
        // Windows x64 GNU limits a single object to PTRDIFF_MAX bytes.
        if (required > static_cast<size_t>(std::numeric_limits<ptrdiff_t>::max())) {
            return 1;
        }
        std::unique_ptr<uint8_t[]> replacement(new (std::nothrow) uint8_t[required]);
        if (!replacement) {
            return 1;
        }
        scratch.bytes = std::move(replacement);
        scratch.capacity = required;
    }
    return fox_bc7_decode(input, input_size, frequencies, frequency_count,
        controls, control_size, dictionary, dictionary_size,
        scratch.bytes.get(), scratch.capacity, output, output_size);
}
