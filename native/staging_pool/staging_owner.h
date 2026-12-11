/* SPDX-License-Identifier: AGPL-3.0-or-later
 * Copyright (C) 2026 WOMBATVI contributors
 *
 * TEXTURE.NUKE P0.5: the authoritative owner of title textures' staging
 * records (C17). It owns:
 *
 *   - the table from a title texture (its resource address) to the record
 *     of its current staging buffer;
 *   - each record's reference count: the table holds one, and so does every
 *     holder (a recorded list, an upload-ahead job, a caller); the last
 *     release drops the record's payload with the function given with it;
 *   - the release window: the title's release of a texture (forget) takes
 *     the record out of the table, marks it released and waits until no
 *     read of the texture's memory is under way. Every read counts itself
 *     in the record (read_begin/read_end, one atomic operation each) and is
 *     refused once the record is released. A read under way therefore ends
 *     before the memory can go, and no read follows;
 *   - the accounting: records alive (also those only a list still holds),
 *     their bytes, and table entries;
 *   - the idle sweep: records only the table holds that the caller's
 *     judgement lets go.
 *
 * The payload is opaque here (the Rust upload state: footprints, layout,
 * detile state, the native-owned staging buffer and its pool piece). It is
 * never read by this module, only handed to its drop function once.
 *
 * Locks: one table lock (never held while a payload is dropped, reads are
 * waited for, or a caller's function other than the sweep's judgement
 * runs); one reader count per record (forget must not be called by a
 * thread inside a read of the same record). Drop functions and the sweep's judgement run
 * in the caller's thread and must not unwind into C or call back into the
 * same owner (the judgement runs under the table lock).
 */
#ifndef WOMBATVI_STAGING_OWNER_H
#define WOMBATVI_STAGING_OWNER_H

#include <stdint.h>

#include "staging_ranges.h" /* WSR_API */

#ifdef __cplusplus
extern "C" {
#endif

#define WSO_OK 0
#define WSO_NONE 1       /* no record under the key */
#define WSO_RELEASED 2   /* the record's texture was released: no read */
#define WSO_INVALID (-1) /* bad argument (nothing changed) */
#define WSO_CAPACITY (-3) /* allocation failure (nothing changed) */

typedef struct wombatvi_staging_owner wombatvi_staging_owner;
typedef struct wombatvi_staging_record wombatvi_staging_record;

/* Drops a payload: called once, by the thread that lets go of the record's
 * last reference. */
typedef void (*wso_drop_fn)(void *payload);

/* The sweep's judgement of a record only the table holds: nonzero keeps it. */
typedef int32_t (*wso_keep_fn)(void *payload, void *context);

/* A visit of a table entry (tests, diagnostics), under the table lock. */
typedef void (*wso_visit_fn)(uint64_t key, wombatvi_staging_record *record, void *context);

/* An empty owner; NULL on no memory. */
WSR_API wombatvi_staging_owner *wombatvi_wso_create_v1(void);

/* Empties the table (its references let go) and gives the owner up; it is
 * freed when the last record still held elsewhere is released. NULL is
 * ignored. */
WSR_API void wombatvi_wso_destroy_v1(wombatvi_staging_owner *owner);

/* A record for `payload` (`bytes` counted while it lives), not in the table,
 * with one reference, the caller's. NULL (nothing counted, the payload
 * still the caller's) on no memory or a NULL owner, payload or drop. */
WSR_API wombatvi_staging_record *wombatvi_wso_make_v1(wombatvi_staging_owner *owner, void *payload, wso_drop_fn drop,
                                                      uint64_t bytes);

/* Puts `record` in the table under `key` (the table takes a reference of its
 * own); a record there before leaves the table (not released: a list may
 * still upload from it). WSO_OK; WSO_INVALID for a NULL owner or record, a
 * record of another owner, or a released record; WSO_CAPACITY when the table
 * cannot grow (nothing changed). */
WSR_API int32_t wombatvi_wso_publish_v1(wombatvi_staging_owner *owner, uint64_t key, wombatvi_staging_record *record);

/* The record under `key`, with a reference for the caller: WSO_OK and
 * `*out`, or WSO_NONE (`*out` NULL). */
WSR_API int32_t wombatvi_wso_find_v1(wombatvi_staging_owner *owner, uint64_t key, wombatvi_staging_record **out);

/* Takes the record under `key` out of the table, not released (the next
 * upload makes a staging buffer anew). WSO_OK or WSO_NONE. */
WSR_API int32_t wombatvi_wso_unstage_v1(wombatvi_staging_owner *owner, uint64_t key);

/* The title released the texture under `key`: its record leaves the table,
 * then waits for reads under way and is marked released (no read follows).
 * WSO_OK or WSO_NONE. */
WSR_API int32_t wombatvi_wso_forget_v1(wombatvi_staging_owner *owner, uint64_t key);

/* One more reference to a record the caller holds one of. */
WSR_API void wombatvi_wso_retain_v1(wombatvi_staging_record *record);

/* Lets go of one reference; the last drops the payload and the record.
 * NULL is ignored. */
WSR_API void wombatvi_wso_release_v1(wombatvi_staging_record *record);

/* The record's payload. */
WSR_API void *wombatvi_wso_payload_v1(const wombatvi_staging_record *record);

/* References held now (tests, diagnostics). */
WSR_API uint64_t wombatvi_wso_refs_v1(const wombatvi_staging_record *record);

/* A read of the texture's memory begins: WSO_OK with the read counted (end
 * it with read_end), or WSO_RELEASED with nothing counted. */
WSR_API int32_t wombatvi_wso_read_begin_v1(wombatvi_staging_record *record);

/* Ends a read read_begin allowed. */
WSR_API void wombatvi_wso_read_end_v1(wombatvi_staging_record *record);

/* Whether the record's texture was released (acquire). */
WSR_API int32_t wombatvi_wso_released_v1(const wombatvi_staging_record *record);

/* Takes out of the table every record only the table holds that `keep`
 * judges idle (returns 0); their payloads are dropped after the lock.
 * Returns how many went; `*bytes` (if not NULL) their bytes. */
WSR_API uint64_t wombatvi_wso_sweep_v1(wombatvi_staging_owner *owner, wso_keep_fn keep, void *context, uint64_t *bytes);

/* out[0] records alive (in the table or held elsewhere), out[1] their bytes,
 * out[2] table entries. */
WSR_API void wombatvi_wso_stats_v1(const wombatvi_staging_owner *owner, uint64_t out[3]);

/* Visits every table entry under the table lock; returns how many. */
WSR_API uint64_t wombatvi_wso_each_v1(wombatvi_staging_owner *owner, wso_visit_fn visit, void *context);

#ifdef __cplusplus
}
#endif

#endif
