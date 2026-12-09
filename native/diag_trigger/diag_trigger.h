/* SPDX-License-Identifier: AGPL-3.0-or-later
 * WOMBATVI rendering diagnostics (PHONE.P0): the frame clock every
 * diagnostic log line is stamped with, the capture windows (frame ranges
 * and a key) that decide which frames are captured, and a sink for null
 * descriptor substitutions. Built only with -DWOMBATVI_DIAGNOSTICS=ON and
 * loaded only by victory builds with the `diagnostics` feature; production
 * builds neither build nor load it. Original WOMBATVI code, 2026-12-07.
 *
 * Controls (read once, on first use, unless wdg_configure_v1 came first):
 *   VICTORY_DIAG_FRAMES  frames to capture: "first-last" or "n", comma
 *                        separated (at most 64 ranges). Unset: none.
 *   VICTORY_DIAG_KEY     Windows virtual-key code that arms a capture window
 *                        when pressed (decimal or 0x hex, 1..254). Unset:
 *                        0x13 (Pause). An off spelling (FRAN, 0, off): no key.
 *   VICTORY_DIAG_WINDOW  frames a key press captures, 1..64. Unset: 4.
 * Frames are counted as victory counts presents: frame n is the frame whose
 * present makes the count n; the frame being built is presents so far + 1.
 * A key press seen at present p captures frames p+2 .. p+1+window (p+1 is
 * already partly recorded). Invalid values are reported, not guessed at. */
#ifndef WOMBATVI_DIAG_TRIGGER_H
#define WOMBATVI_DIAG_TRIGGER_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#if defined(_WIN32) && defined(WOMBATVI_DIAG_EXPORTS)
#define WDG_API __declspec(dllexport)
#elif defined(_WIN32)
#define WDG_API __declspec(dllimport)
#else
#define WDG_API __attribute__((visibility("default")))
#endif

/* Why a slot holds a null view (`wdg_null_v1`'s reason). */
enum {
    WDG_NULL_UNMADE = 1,        /* the slot's view was taken away (stale or erased) */
    WDG_NULL_MAKE_FAILED = 2,   /* the host could not make the slot's view */
    WDG_NULL_WAITING = 3,       /* made later: waiting for the texture's host copy */
    WDG_NULL_MIRROR_FAILED = 4, /* mirroring the title's slot made no view */
    WDG_NULL_NEUTRAL = 5,       /* the neutral texture until earlier lists ran (show-new-later) */
    WDG_NULL_HIGH = 6           /* a guest-map (high) slot made null */
};
/* What the title's slot held (`wdg_null_v1`'s kind). */
enum {
    WDG_KIND_OTHER = 0,
    WDG_KIND_SHADER = 1,        /* shader view of a texture object or buffer */
    WDG_KIND_PLACED = 2,        /* shader view of a texture placed in title memory */
    WDG_KIND_PLACED_UAV = 3,    /* unordered view of placed memory */
    WDG_KIND_UNORDERED = 4,
    WDG_KIND_CONSTANT = 5
};

/* Sets the controls instead of the environment (tests). `frames` may be
 * null (none); key 0: no key. 0 on success; -1 on an invalid frame list or
 * window, and nothing changes then. */
WDG_API int32_t wdg_configure_v1(const char *frames, uint32_t key, uint32_t window);
/* The present that made the count `presented`: polls the key. Returns the
 * first frame of a window this call armed, else 0. */
WDG_API uint64_t wdg_presented_v1(uint64_t presented);
/* As wdg_presented_v1 with the key's state given (tests; non-Windows). */
WDG_API uint64_t wdg_poll_v1(uint64_t presented, int32_t key_down);
/* The frame being built: presents so far + 1. */
WDG_API uint64_t wdg_frame_v1(void);
/* Whether `frame` is to be captured. */
WDG_API int32_t wdg_listed_v1(uint64_t frame);
/* A null view put in view slot `index` of a host heap, in the frame being built. */
WDG_API void wdg_null_v1(uint32_t index, uint32_t reason, uint32_t kind);
/* SHADOW.ALIAS evidence: a texture the title placed in its memory at
 * [start, start + bytes) and filled from it (host copy uploaded from title
 * memory), by the emulator's id; and its release. */
WDG_API void wdg_placed_v1(uint64_t id, uint64_t start, uint64_t bytes);
WDG_API void wdg_placed_gone_v1(uint64_t id);
/* What shaders wrote was put into title memory at [at, at + len): counted
 * against the placed textures whose memory it lies in (their host copies
 * hold what was uploaded before, unless something uploads them again). */
WDG_API void wdg_landed_v1(uint64_t at, uint64_t len);
/* Writes what was noted since the last report as text lines into `out`
 * (NUL-terminated, cut at `capacity` - 1 bytes) and starts a new interval.
 * Returns the bytes written, without the NUL. */
WDG_API uint32_t wdg_report_v1(char *out, uint32_t capacity);

#ifdef __cplusplus
}
#endif

#endif
