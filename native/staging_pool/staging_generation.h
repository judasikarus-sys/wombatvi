/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: the generation state of one staging buffer (C17), and
 * the only code that changes it. One 32-bit word holds three bits:
 *
 *   WSG_DIRTY       detiled since the host texture was last given its bytes
 *   WSG_UPLOADED    the host texture was given its bytes at least once
 *   WSG_INCOMPLETE  the last detile failed part-way: nothing is published
 *
 * The word is the caller's (an `AtomicU32` inside the Rust `Staging`, 4-byte
 * aligned, alive for every call); this module only reads and changes it, with
 * C11 atomics. Every change is a single atomic operation, so a claim sees and
 * takes the three bits together (formerly two swaps and a separate load).
 * No allocation, no callbacks, no waits.
 */
#ifndef WOMBATVI_STAGING_GENERATION_H
#define WOMBATVI_STAGING_GENERATION_H

#include <stdint.h>

#include "staging_ranges.h" /* WSR_API */

#ifdef __cplusplus
extern "C" {
#endif

#define WSG_DIRTY 1u
#define WSG_UPLOADED 2u
#define WSG_INCOMPLETE 4u

/* The state of a staging buffer just made: dirty (detiled before any upload). */
#define WSG_NEW WSG_DIRTY

/* wombatvi_wsg_claim_v1 results. */
#define WSG_CLAIM_NONE (-1)  /* nothing to publish (or the generation is incomplete) */
#define WSG_CLAIM_AGAIN 0    /* publish: the host texture held an older generation */
#define WSG_CLAIM_FIRST 1    /* publish: the first upload of this staging buffer */

/* The word's bits now (acquire). */
WSR_API uint32_t wombatvi_wsg_load_v1(const uint32_t *word);

/* The staging buffer changed (or is to be detiled again): sets DIRTY. */
WSR_API void wombatvi_wsg_mark_dirty_v1(uint32_t *word);

/* A detile was refused or failed part-way: sets INCOMPLETE, clears DIRTY. */
WSR_API void wombatvi_wsg_detile_failed_v1(uint32_t *word);

/* A detile wrote every held subresource: clears INCOMPLETE. */
WSR_API void wombatvi_wsg_detile_complete_v1(uint32_t *word);

/* Whether a list's prelude copies the staging buffer into the host texture:
 * NONE if INCOMPLETE (nothing changes), or if UPLOADED and not DIRTY;
 * otherwise sets UPLOADED, clears DIRTY and returns FIRST if UPLOADED was
 * clear, else AGAIN. Exactly one of any number of racing claims wins. */
WSR_API int32_t wombatvi_wsg_claim_v1(uint32_t *word);

/* An upload was recorded or completed outside a claim (record-time upload,
 * upload-ahead job): sets UPLOADED, clears DIRTY. */
WSR_API void wombatvi_wsg_published_v1(uint32_t *word);

/* A movie plane was uploaded from its own buffer: sets UPLOADED only. */
WSR_API void wombatvi_wsg_uploaded_v1(uint32_t *word);

/* At record time: whether a list leaves the upload out (1) or records it (0).
 * Left out when INCOMPLETE, or (not baking) when UPLOADED and not DIRTY. */
WSR_API int32_t wombatvi_wsg_skip_record_v1(const uint32_t *word, int32_t baking);

#ifdef __cplusplus
}
#endif

#endif
