// SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code)
// New standalone policy kernels; preserve upstream licensing and attribution when integrating.
#pragma once
#include <stdint.h>
#include <stddef.h>
#if defined(_WIN32) && defined(QSV_BUILD)
#define QSV_API __declspec(dllexport)
#elif defined(_WIN32)
#define QSV_API __declspec(dllimport)
#else
#define QSV_API
#endif
#ifdef __cplusplus
extern "C" {
#endif
// Snapshot of each queue's FIRST entry, ordered oldest-first. Flags are 0 or 1.
// Only the existing runtime may query wait readiness, fold or execute jobs.
typedef struct { uint64_t number; uint32_t has_wait, met, present, folded; } qsv_head;
typedef struct { uint64_t index; uint32_t found, forced; } qsv_choice;
QSV_API qsv_choice qsv_queue_choose_v1(const qsv_head*, size_t, uint32_t forces, uint32_t present_in_prefix);
// All values for a given engine refer to ONE monotonic fence timeline.
// Caller must resolve resource identity, dependencies and lifetime first.
typedef struct { uint64_t number, value; uint32_t engine, why; } qsv_dep;
typedef struct { uint64_t value; uint32_t needed, why; } qsv_wait;
QSV_API qsv_wait qsv_sync_reduce_v1(const qsv_dep*, size_t, uint32_t engine, uint64_t finished, uint64_t already_waited);
// Bytes. 'line' is computed by existing room_line(), respecting env overrides.
// 'explicit_limit' is used only if has_limit; budget valid only if has_budget.
typedef struct { uint64_t filled,budget,used,blocks,buffers,targets,line,explicit_limit; uint32_t has_budget,has_limit,room_real; } qsv_vram;
// Reason 0 explicit limit, 1 early floor, 2 unknown budget, 3 credited budget, 4 real margin.
typedef struct { uint64_t weighed,headroom; uint32_t admit,reason; } qsv_room;
QSV_API qsv_room qsv_vram_room_v1(qsv_vram);
#ifdef __cplusplus
}
#endif
