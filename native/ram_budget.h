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

/* v2 (TEXTURE.NUKE P0.6): `cached` is the bytes the RAM cache holds now. The
   sampled free memory already lacks them and `staging`; both are added back
   before halving, so staging is charged once and the cache does not shrink
   its own budget as it fills. v1 = v2 with cached 0. */
uint64_t wombatvi_texture_ram_budget_v2(uint64_t now_ms, uint64_t configured,
    uint64_t cached, uint64_t staging, uint64_t io_in_flight, uint32_t pressured);

/* The decision alone, for tests: free_without_us is free memory as if this
   process held no texture RAM (UINT64_MAX: no sample, budget 0). Returns
   min(configured, (free_without_us - 8 GiB) / 2) - staging - io_in_flight,
   saturating at 0; 0 when pressured. */
uint64_t wombatvi_texture_ram_budget_from_v1(uint64_t free_without_us, uint64_t configured,
    uint64_t staging, uint64_t io_in_flight, uint32_t pressured);

#ifdef __cplusplus
}
#endif
#endif
