#include "texture_predict.h"

#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <vector>

static int32_t reference(
    int32_t age,
    int32_t interval,
    int32_t hits
) {
    if (age < 0 || interval < 0 || hits <= 0)
        return 0;

    const int32_t recent =
        (64 - std::min(age, 64)) * 16;

    const int32_t reuse =
        std::min(hits, 64) * 32;

    int32_t due = 0;

    if (hits >= 2 && interval > 0 &&
        interval <= 4096 && age <= 4096) {

        due = std::max(
            0, 16 - std::abs(interval - age)
        ) * 128;
    }

    return recent + reuse + due;
}

int main() {
    constexpr int32_t n = 65536;

    std::vector<int32_t> age(n);
    std::vector<int32_t> interval(n);
    std::vector<int32_t> hits(n);
    std::vector<int32_t> scores(n, -1);

    uint32_t state = 0x12345678u;

    auto random = [&]() {
        state = state * 1664525u + 1013904223u;
        return state;
    };

    for (int32_t i = 0; i < n; ++i) {
        age[i] = static_cast<int32_t>(
            random() % 8192u
        ) - 4;

        interval[i] = static_cast<int32_t>(
            random() % 8192u
        ) - 4;

        hits[i] = static_cast<int32_t>(
            random() % 128u
        ) - 4;
    }

    age[0] = 0;
    interval[0] = 1;
    hits[0] = 1;

    age[1] = 4096;
    interval[1] = 4096;
    hits[1] = 64;

    age[2] = std::numeric_limits<int32_t>::max();
    interval[2] = std::numeric_limits<int32_t>::max();
    hits[2] = std::numeric_limits<int32_t>::max();

    age[3] = std::numeric_limits<int32_t>::min();

    if (wombatvi_texture_predict_v1(
        n, age.data(), interval.data(),
        hits.data(), scores.data()
    ) != 0) {
        return 1;
    }

    for (int32_t i = 0; i < n; ++i) {
        const auto expected =
            reference(age[i], interval[i], hits[i]);

        if (scores[i] != expected) {
            std::printf(
                "MISMATCH: %d expected=%d actual=%d\n",
                i, expected, scores[i]
            );
            return 2;
        }
    }

    int32_t sentinel = 12345;

    if (wombatvi_texture_predict_v1(
        0, age.data(), interval.data(),
        hits.data(), &sentinel
    ) != 0 || sentinel != 12345) {
        return 3;
    }

    if (wombatvi_texture_predict_v1(
        -1, age.data(), interval.data(),
        hits.data(), &sentinel
    ) != -1 || sentinel != 12345) {
        return 4;
    }

    std::puts("PASS: 65536 exact integer comparisons");
    std::puts("PASS: boundary and empty-batch tests");
    std::puts("PASS: Fortran/C++ ABI validation");

    return 0;
}
