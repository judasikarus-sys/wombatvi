// SPDX-License-Identifier: AGPL-3.0-or-later
#pragma once
#include <stdint.h>
#if defined(_WIN32)
# ifdef WB_BUILD
# define WB_API __declspec(dllexport)
# else
# define WB_API __declspec(dllimport)
# endif
#else
# define WB_API __attribute__((visibility("default")))
#endif
#ifdef __cplusplus
extern "C" {
#endif
// Return codes. No exception may cross ABI. Null handles invalid.
enum { WB_OK=0, WB_PENDING=1, WB_BUSY=2, WB_INVALID=3, WB_IO=4, WB_NOMEM=5, WB_NOT_FOUND=6 };
// All amounts nonnegative signed 64-bit bytes. available is measured room,
// configured is total cache cap; staging and inflight are additional charges.
WB_API int wb_ram_room_v1(int64_t configured,int64_t available,int64_t reserve,int64_t resident,int64_t staging,int64_t inflight,int32_t pressure,int64_t* room);
// A bounded scratch store. UTF-8 parent directory must already exist. Creates
// a private subdirectory, not a persistent cache. Each slot is fixed-size.
// Up to jobs outstanding (including completed but unconsumed). One job per slot
// until completion is consumed. write copies input; read copies output on take.
// Write generation must increase even after failed I/O. Never reuse generations.
WB_API void* wb_disk_create_v1(const char* parent,uint32_t slots,uint32_t block_bytes,uint32_t jobs);
WB_API int wb_disk_write_v1(void*,uint32_t slot,uint64_t generation,const void* data,uint32_t bytes,uint64_t* ticket);
WB_API int wb_disk_read_v1(void*,uint32_t slot,uint64_t generation,uint64_t* ticket);
// WB_PENDING: still running; WB_INVALID: insufficient output capacity (retryable).
// Other completion statuses consume ticket. Write completion needs no output.
WB_API int wb_disk_take_v1(void*,uint64_t ticket,void* out,uint32_t capacity,uint32_t* bytes);
// Drains accepted operations, joins worker and deletes own scratch file/dir.
// Caller must stop concurrent API calls before destruction. Not a durability API.
WB_API void wb_disk_destroy_v1(void*);
// Resource ownership: adopt transfers one reference ONLY on success. release
// callback must be noexcept and may be called by collect outside registry lock.
// Queue indices 0..2. Fence values must belong to a single monotonic timeline
// per queue; fence zero means no submitted work. Pin before recording use, then
// unpin with queue/fence after successful submission (zero for abandoned use).
typedef void (*wb_release_fn)(void*);
WB_API void* wb_resources_create_v1(void);
WB_API int wb_resource_adopt_v1(void*,void* object,wb_release_fn,uint64_t* id);
WB_API int wb_resource_pin_v1(void*,uint64_t id,void** object);
WB_API int wb_resource_unpin_v1(void*,uint64_t id,uint32_t queue,uint64_t fence);
WB_API int wb_resource_retire_v1(void*,uint64_t id);
WB_API int wb_resource_collect_v1(void*,const uint64_t completed[3],uint64_t* released);
// WB_BUSY until all entries retired and collected. External lifetime lock required
// for destruction; no calls concurrent with destroy (including release callbacks).
WB_API int wb_resources_destroy_v1(void*);
#ifdef __cplusplus
}
#endif
