/* SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code) */
/* TEXTURE.NUKE P0.1: C ABI of the Fortran guest texture format table
 * (texture_format.f90), exported from wombatvi_descriptor_live.dll. */
#ifndef WOMBATVI_TEXTURE_FORMAT_H
#define WOMBATVI_TEXTURE_FORMAT_H
#include <stdint.h>

#if defined(WOMBATVI_DESC_EXPORTS)
#define WTF_API __declspec(dllexport)
#else
#define WTF_API __declspec(dllimport)
#endif

#ifdef __cplusplus
extern "C" {
#endif

/* By DXGI format number. Returns 0 and fills out[4]: host bytes per element,
 * texels per element edge (1, or 4 for BC), bytes per element of the
 * console's first plane (0: no console layout), 1 if the console keeps
 * stencil in a separate plane. Returns -1 and zeroes out[] for 1-bit, video
 * and unknown formats. */
WTF_API int32_t wombatvi_wtl_format_v1(int32_t dxgi, int32_t out[4]);

#ifdef __cplusplus
}
#endif
#endif
