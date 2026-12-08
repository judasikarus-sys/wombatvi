// SPDX-License-Identifier: AGPL-3.0-or-later
// Includes descriptor_allocator.cpp, which remains GPL-3.0-or-later.
// Reuse the pinned DESC.1 implementation without modifying its source/ABI.
#include "descriptor_allocator.cpp"
// Read-only occupancy query for the inherited slot_story diagnostic.
extern "C" WD_API int32_t wombatvi_desc_taken_v1(wd_allocator* a,uint32_t first,uint32_t* out) {
    if(!out) return WD_INVALID;
    *out=0;
    if(!a || first<a->base || first-a->base>=a->cap) return WD_INVALID;
    try {
        std::lock_guard g(a->lock);
        const auto i=first-a->base;
        *out=a->backend==WD_BYTE ? a->bytes[i]!=0 : (a->words[i/64]>>(i%64))&1u;
        return WD_OK;
    } catch(...) { return WD_ERROR; }
}
