/* SPDX-License-Identifier: AGPL-3.0-or-later */
#ifndef WOMBATVI_RAM_BUDGET_H
#define WOMBATVI_RAM_BUDGET_H
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

/* Thread-safe and process-wide. All callers share a monotonic millisecond
   clock. Inputs and return value are byte counts, except the pressure flag.
   The budget can be zero on pressure, missing telemetry, or exhaustion. */
uint64_t wombatvi_texture_ram_budget_v1(uint64_t now_ms, uint64_t configured,
    uint64_t staging, uint64_t io_in_flight, uint32_t pressured);

#ifdef __cplusplus
}
#endif
#endif
