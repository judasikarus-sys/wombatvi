#pragma once

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/*
 * Inputs:
 *   age: frames since last use
 *   interval: estimated frames between uses
 *   hits: observed reuse count
 *
 * All arrays must contain at least n elements.
 * Input and output arrays must not overlap.
 *
 * Returns 0 on success, -1 for negative n.
 * Negative observations and zero hits score zero.
 * Larger output scores indicate higher predicted demand.
 */

int32_t wombatvi_texture_predict_v1(
    int32_t n,
    const int32_t* age,
    const int32_t* interval,
    const int32_t* hits,
    int32_t* scores
);

#ifdef __cplusplus
}
#endif
