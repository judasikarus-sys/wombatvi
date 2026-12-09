// SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code)
#ifndef WOMBATVI_HLE_REGISTRY_H
#define WOMBATVI_HLE_REGISTRY_H
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
#define WOMBATVI_HLE_NOEXCEPT noexcept
extern "C" {
#else
#define WOMBATVI_HLE_NOEXCEPT
#endif

typedef struct {
    const uint8_t *bytes;
    size_t size;
} wombatvi_hle_text;

typedef struct {
    wombatvi_hle_text name;
    uintptr_t address;
} wombatvi_hle_export;

typedef struct {
    wombatvi_hle_text name;
    const wombatvi_hle_text *patterns;
    size_t pattern_count;
    const wombatvi_hle_export *exports;
    size_t export_count;
} wombatvi_hle_module;

enum { WOMBATVI_HLE_MISSING = 0, WOMBATVI_HLE_GUEST = 1, WOMBATVI_HLE_HOST = 2 };

/* Text spans and arrays are borrowed for the call. Counts of zero allow
 * a null array. Init copies the first successful registration, including
 * declaration order. Subsequent init calls leave the registry in place.
 * Module handles and returned name spans are valid for the process lifetime.
 * Resolve returns a host route only when the supplied policy allows it;
 * the caller performs platform export lookup and wraps the resulting address. */
int wombatvi_hle_init_v1(const wombatvi_hle_module *, size_t) WOMBATVI_HLE_NOEXCEPT;
uintptr_t wombatvi_hle_module_v1(wombatvi_hle_text) WOMBATVI_HLE_NOEXCEPT;
int wombatvi_hle_module_name_v1(uintptr_t, wombatvi_hle_text *) WOMBATVI_HLE_NOEXCEPT;
uintptr_t wombatvi_hle_module_export_v1(uintptr_t, wombatvi_hle_text) WOMBATVI_HLE_NOEXCEPT;
int wombatvi_hle_allows_v1(wombatvi_hle_text, const wombatvi_hle_text *, size_t) WOMBATVI_HLE_NOEXCEPT;
int wombatvi_hle_resolve_v1(wombatvi_hle_text, wombatvi_hle_text,
                            const wombatvi_hle_text *, size_t, uintptr_t *) WOMBATVI_HLE_NOEXCEPT;

#ifdef __cplusplus
}
#endif
#endif
