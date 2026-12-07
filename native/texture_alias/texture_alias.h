/* SPDX-License-Identifier: AGPL-3.0-or-later
 * RT.A3.C: executes an alias copy plan (wombatvi_texreg_plan_v1) on the host
 * GPU: every MATCHED entry copies one target subresource into one view
 * subresource bit for bit, through a buffer (the only host copy between two
 * formats of one element size). Original WOMBATVI code, 2026-12-07.
 *
 * Ownership: borrows every COM object (no AddRef/Release); records into an
 * open list only. The caller keeps the buffer alive until the list has run
 * (fence), and has the target in COPY_SOURCE and the view in COPY_DEST
 * (whole-resource states its own state tracking owns). The buffer must rest
 * in COMMON between plans: the executor moves it COMMON -> COPY_DEST ->
 * COPY_SOURCE -> COMMON. */
#ifndef WOMBATVI_TEXTURE_ALIAS_H
#define WOMBATVI_TEXTURE_ALIAS_H
#include <stdint.h>

#include "texture_layout.h"

#if defined(WOMBATVI_DESC_EXPORTS)
#define WTA_API __declspec(dllexport)
#else
#define WTA_API
#endif

#ifdef __cplusplus
extern "C" {
#endif

typedef struct wta_result {
    uint64_t bytes;   /* buffer bytes the copies need */
    int32_t copies;   /* MATCHED entries copied (or to be copied) */
    int32_t rejected; /* MATCHED entries the host cannot copy as planned */
} wta_result;

enum { WTA_OK = 0, WTA_INVALID = -1, WTA_SMALL_BUFFER = -2 };

/* device: ID3D12Device*; list: ID3D12GraphicsCommandList* (null: measure
 * only); target, view, buffer: ID3D12Resource* (buffer may be null when
 * measuring). An entry is rejected when its subresource does not exist, either
 * texture is multisampled or depth/stencil, or the two subresources' copyable
 * footprints differ in rows, row bytes or depth. Returns WTA_OK with *result. */
WTA_API int32_t wombatvi_alias_copy_v1(void *device, void *list, void *target, void *view, void *buffer,
                                       uint64_t buffer_bytes, const wtl_copy *entries, int32_t count,
                                       wta_result *result);

#ifdef __cplusplus
}
static_assert(sizeof(wta_result) == 16);
#endif
#endif
