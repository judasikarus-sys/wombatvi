// SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code)
// Built only with WOMBATVI_FORTRAN_LAYOUT=OFF: the layout engine's entry
// points exist (the Rust side links them) and report it unavailable, so
// partial alias views keep reading title memory.
#include "texture_layout.h"

extern "C" {
int32_t wombatvi_wtl_available_v1(void) { return 0; }
int32_t wombatvi_wtl_layout_v1(const wtl_desc *, wtl_layout *) { return WTL_UNAVAILABLE; }
int32_t wombatvi_wtl_layout_batch_v1(int32_t, const wtl_desc *, wtl_layout *, int32_t *) { return WTL_UNAVAILABLE; }
int32_t wombatvi_wtl_offset_v1(const wtl_layout *, int32_t, int32_t, int32_t, int32_t, int64_t *) { return WTL_UNAVAILABLE; }
int64_t wombatvi_wtl_bytes_from_v1(const wtl_layout *, int32_t) { return WTL_UNAVAILABLE; }
int32_t wombatvi_wtl_footprint_v1(const wtl_layout *, int32_t, int32_t, int64_t *, int64_t *) { return WTL_UNAVAILABLE; }
int32_t wombatvi_wtl_plan_v1(const wtl_layout *, int64_t, const wtl_layout *, int64_t, wtl_copy *, int32_t, int32_t *count) {
    if (count) *count = 0;
    return WTL_UNAVAILABLE;
}
}
