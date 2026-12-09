/* SPDX-License-Identifier: AGPL-3.0-or-later
 * WOMBATVI texture trace (TEXTURE.NUKE P0.4, diagnostics builds only): one
 * texture's bytes, stage by stage, for finding the first stage at which
 * they go wrong. Part of wombatvi_diag.dll; production builds neither build
 * nor load it. Replaces the Rust recorder (crates/wombatvi-gpu/src/
 * texture_trace.rs is now a thin shim over this) and, with
 * wombatvi_texture_trace_report.exe, the former Python analyzer (deleted).
 *
 * Controls (read once, on first use, unless wtt_configure_v1 came first):
 *   VICTORY_TEXTURE_TRACE      0x<address>[,0x<address>...]: title start
 *                              addresses of placed textures, as a capture's
 *                              ops file lists them (at most 16; 0 ignored).
 *   VICTORY_TEXTURE_TRACE_DIR  folder for the manifest and byte files;
 *                              unset: VICTORY_CAPTURE; neither: nothing is
 *                              written (events are still counted).
 * Nothing about any title is built in.
 *
 * Output, in that folder:
 *   trace-manifest.tsv  one event per line: seq, frame, kind, texture (hex),
 *                       then key=value fields, tab separated. First line:
 *                       "# wombatvi texture trace v1".
 *   trace-<address>-<seq>-<stage>-f<frame>.bin  the bytes of an event
 *                       (decoded pieces, staged memory, detiled
 *                       subresources, and a reference walk where it differs).
 * Bounds per run: 512 byte files, 2 GiB of byte files, 64 MiB of manifest.
 * Past them events are dropped and counted (wtt_status_v1).
 *
 * Thread safety: every function may be called from any thread.
 * wtt_faulted_v1 takes no lock, allocates nothing and does no I/O (it is
 * called from the fault handler); before the controls have been read it
 * does nothing. */
#ifndef WOMBATVI_TEXTURE_TRACE_H
#define WOMBATVI_TEXTURE_TRACE_H

#include <stdint.h>

#include "diag_trigger.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Sets the controls instead of the environment (tests): `addresses` as
 * VICTORY_TEXTURE_TRACE (null: none), `folder` (null: none), and the file
 * and byte bounds (0: the defaults). Clears all state. 0 on success; -1 on
 * an address list with no valid address while non-null. */
WDG_API int32_t wtt_configure_v1(const char *addresses, const char *folder, uint64_t max_files, uint64_t max_bytes);
/* 1 if any texture is traced (reads the controls on first use). */
WDG_API int32_t wtt_active_v1(void);
/* 1 if the texture whose memory starts at `at` is traced. */
WDG_API int32_t wtt_is_traced_v1(uint64_t at);
/* The traced textures [at, at + len) overlaps: up to `capacity` of them,
 * each as its start and the overlap [lo, hi). Returns how many overlap. */
WDG_API uint32_t wtt_hits_v1(uint64_t at, uint64_t len, uint64_t *texture, uint64_t *lo, uint64_t *hi, uint32_t capacity);
/* FNV-1a 64 of `len` bytes. */
WDG_API uint64_t wtt_fnv1a64_v1(const uint8_t *bytes, uint64_t len);
/* A title CPU write at `at` faulted on a guard (fault handler). */
WDG_API void wtt_faulted_v1(uint64_t at);
/* The GPU side was told of a write into [at, at + len) by `who`. */
WDG_API void wtt_notified_v1(uint64_t at, uint64_t len, const char *who, uint32_t who_len);
/* A DirectStorage request decoded `len` bytes into traced texture `texture`
 * at `offset`; `now` is what title memory held there right after (`len`
 * bytes; null: not read). `source` is the packed input's FNV-1a 64, `bc`
 * the BCn format (0: none), `how` the decoder. */
WDG_API void wtt_decoded_v1(uint64_t texture, uint64_t offset, const uint8_t *bytes, uint64_t len, const uint8_t *now,
    uint64_t source, uint32_t bc, const char *how, uint32_t how_len);
/* An upload read the whole memory of the texture at `at`: `len` tiled bytes
 * of DXGI `format`. Also fixes the texture's length. */
WDG_API void wtt_staged_v1(uint64_t at, const uint8_t *tiled, uint64_t len, int32_t format);
/* Subresource (mip, slice) as staged: `len` bytes, rows `pitch` apart,
 * width x height texels of DXGI `format`, by `path`. `reference` (null:
 * none) is the reference walk's `reference_len` bytes for it. */
WDG_API void wtt_detiled_v1(uint64_t at, uint32_t mip, uint32_t slice, const uint8_t *linear, uint64_t len,
    const uint8_t *reference, uint64_t reference_len, uint64_t pitch, uint32_t width, uint32_t height, int32_t format,
    const char *path, uint32_t path_len);
/* A placed view of the texture at `at`: its resource and view words, and
 * whether a host view was made. Each distinct one is recorded once (at most
 * 256). */
WDG_API void wtt_view_v1(uint64_t at, const uint32_t *resource, uint32_t resource_words, const uint32_t *view,
    uint32_t view_words, int32_t made);
/* Counters: [0] events recorded, [1] byte files written, [2] bytes
 * written, [3] events or files dropped at a bound, [4] write failures. */
WDG_API void wtt_status_v1(uint64_t out[5]);
/* A one-line description of the controls (addresses, folder), NUL
 * terminated and cut at `capacity` - 1. Returns the bytes written. */
WDG_API uint32_t wtt_describe_v1(char *out, uint32_t capacity);

#ifdef __cplusplus
}
#endif

#endif
