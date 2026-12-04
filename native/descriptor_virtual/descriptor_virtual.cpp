#include "descriptor_virtual.h"
#include <algorithm>
#include <cstring>
#include <mutex>
#include <vector>
namespace {
enum State : uint32_t { Free, Reserved, Live, Retired };
struct Record { uint64_t generation=0, previous=0; uint32_t guest=0; State state=Free; };
struct Retirement { uint64_t fence=0; uint32_t physical=0; };
bool valid(const wdv_config& c) {
    return c.guest_count && c.guest_count<=UINT32_MAX/4 && c.physical_count &&
        c.pool_count && c.pool_first<c.physical_count &&
        c.pool_count<=c.physical_count-c.pool_first && c.null_slot<c.physical_count &&
        (c.null_slot<c.pool_first || c.null_slot-c.pool_first>=c.pool_count) && c.backend<=WD_AMD64;
}
bool in_pool(const wdv_config& c,uint32_t p) { return p>=c.pool_first && p-c.pool_first<c.pool_count; }
}
struct wdv_heap {
    const uint64_t id;
    const wdv_config c;
    std::mutex mutex;
    wd_allocator* allocator=nullptr;
    std::vector<uint32_t> map;
    std::vector<uint64_t> revision;
    std::vector<Record> records;
    std::vector<Retirement> queue;
    size_t head=0, tail=0, pending=0;
    uint32_t live=0,reserved=0;
    uint64_t serial=0, snapshot_serial=0, active=0, submitted=0, completed=0;
    wdv_heap(uint64_t i,const wdv_config& config):id(i),c(config),map(c.guest_count,c.null_slot),revision(c.guest_count),records(c.pool_count),queue(c.pool_count) {}
    ~wdv_heap(){ wombatvi_desc_destroy_v1(allocator); }
    Record& record(uint32_t p) { return records[p-c.pool_first]; }
    bool matches(const wdv_ticket& t,State s) {
        if(t.heap!=id || !in_pool(c,t.physical) || t.guest>=c.guest_count || !t.generation) return false;
        const auto& r=record(t.physical);
        return r.state==s && r.generation==t.generation && r.guest==t.guest;
    }
    int32_t release(uint32_t p) {
        const wd_range range{p,1}; uint32_t n=0;
        if(wombatvi_desc_release_many_v1(allocator,id,&range,1,&n)!=WD_OK || n!=1) return WDV_ERROR;
        record(p)={}; return WDV_OK;
    }
    int32_t retire(uint32_t p) {
        if(submitted==completed) return release(p);
        if(pending==queue.size()) return WDV_ERROR;
        queue[tail]={submitted,p}; tail=(tail+1)%queue.size(); ++pending;
        record(p).state=Retired; return WDV_OK;
    }
};
static_assert(sizeof(wdv_ticket)==24 && sizeof(wdv_config)==24 && sizeof(wdv_stats)==48);
namespace {
template<class F> int32_t locked(wdv_heap* h,F f) noexcept {
    if(!h) return WDV_INVALID;
    try { std::lock_guard guard(h->mutex); return f(*h); } catch(...) { return WDV_ERROR; }
}
}
extern "C" int32_t wdv_create_v1(uint64_t id,const wdv_config* c,wdv_heap** out) {
    if(!out) return WDV_INVALID;
    *out=nullptr;
    if(!id || !c || !valid(*c)) return WDV_INVALID;
    try {
        auto* h=new wdv_heap(id,*c);
        if(wombatvi_desc_create_v1(id,c->pool_first,c->pool_count,c->backend,&h->allocator)!=WD_OK) { delete h; return WDV_ERROR; }
        *out=h; return WDV_OK;
    } catch(...) { return WDV_ERROR; }
}
extern "C" int32_t wdv_destroy_v1(wdv_heap* h) {
    // Exclusive caller ownership required; no racing destruction.
    const auto result=locked(h,[](wdv_heap& a){return a.active || a.reserved || a.pending || a.completed!=a.submitted?WDV_BUSY:WDV_OK;});
    if(result==WDV_OK) delete h;
    return result;
}
extern "C" int32_t wdv_reserve_v1(wdv_heap* h,uint32_t guest,wdv_ticket* out) {
    if(!out) return WDV_INVALID;
    *out={};
    return locked(h,[&](wdv_heap& a)->int32_t {
        if(guest>=a.c.guest_count) return WDV_INVALID;
        if(a.active) return WDV_BUSY;
        if(a.serial==UINT64_MAX) return WDV_ERROR;
        uint32_t p=0; const auto result=wombatvi_desc_allocate_v1(a.allocator,1,&p);
        if(result==WD_NO_SPACE) return WDV_FULL;
        if(result!=WD_OK) return WDV_ERROR;
        auto& r=a.record(p); r={++a.serial,a.revision[guest],guest,Reserved}; ++a.reserved;
        *out={a.id,r.generation,guest,p}; return WDV_OK;
    });
}
extern "C" int32_t wdv_publish_v1(wdv_heap* h,const wdv_ticket* t) {
    if(!t) return WDV_INVALID;
    return locked(h,[&](wdv_heap& a)->int32_t {
        if(a.active) return WDV_BUSY;
        if(!a.matches(*t,Reserved)) return WDV_STALE;
        auto& r=a.record(t->physical);
        if(r.previous!=a.revision[t->guest]) return WDV_STALE;
        const auto old=a.map[t->guest];
        if(old!=a.c.null_slot) { const auto status=a.retire(old); if(status!=WDV_OK) return status; }
        else ++a.live;
        r.state=Live; a.map[t->guest]=t->physical; a.revision[t->guest]=t->generation; --a.reserved; return WDV_OK;
    });
}
extern "C" int32_t wdv_discard_v1(wdv_heap* h,const wdv_ticket* t) {
    if(!t) return WDV_INVALID;
    return locked(h,[&](wdv_heap& a)->int32_t {
        if(a.active) return WDV_BUSY;
        if(!a.matches(*t,Reserved)) return WDV_STALE;
        const auto status=a.release(t->physical); if(status==WDV_OK) --a.reserved;
        return status;
    });
}
extern "C" int32_t wdv_lookup_v1(wdv_heap* h,uint32_t guest,wdv_ticket* out) {
    if(!out) return WDV_INVALID;
    *out={};
    return locked(h,[&](wdv_heap& a)->int32_t {
        if(guest>=a.c.guest_count) return WDV_INVALID;
        const auto p=a.map[guest]; if(p==a.c.null_slot) return WDV_MISSING;
        *out={a.id,a.record(p).generation,guest,p}; return WDV_OK;
    });
}
extern "C" int32_t wdv_erase_v1(wdv_heap* h,const wdv_ticket* t) {
    if(!t) return WDV_INVALID;
    return locked(h,[&](wdv_heap& a)->int32_t {
        if(a.active) return WDV_BUSY;
        if(!a.matches(*t,Live)) return WDV_STALE;
        if(a.serial==UINT64_MAX) return WDV_ERROR;
        const auto status=a.retire(t->physical); if(status!=WDV_OK) return status;
        a.map[t->guest]=a.c.null_slot; a.revision[t->guest]=++a.serial; --a.live; return WDV_OK;
    });
}
extern "C" int32_t wdv_begin_v1(wdv_heap* h,uint32_t* map,uint32_t count,uint64_t* snapshot) {
    if(!map || !snapshot) return WDV_INVALID;
    *snapshot=0;
    return locked(h,[&](wdv_heap& a)->int32_t {
        if(count<a.c.guest_count) return WDV_INVALID;
        if(a.active || a.reserved) return WDV_BUSY;
        if(a.snapshot_serial==UINT64_MAX) return WDV_ERROR;
        std::memcpy(map,a.map.data(),a.map.size()*sizeof(uint32_t));
        *snapshot=a.active=++a.snapshot_serial; return WDV_OK;
    });
}
extern "C" int32_t wdv_submit_v1(wdv_heap* h,uint64_t snapshot,uint64_t fence) {
    return locked(h,[&](wdv_heap& a)->int32_t {
        if(!snapshot || snapshot!=a.active) return WDV_STALE;
        if(fence<=a.submitted || fence==UINT64_MAX) return WDV_INVALID;
        a.submitted=fence; a.active=0; return WDV_OK;
    });
}
extern "C" int32_t wdv_cancel_v1(wdv_heap* h,uint64_t snapshot) {
    return locked(h,[&](wdv_heap& a)->int32_t {
        if(!snapshot || snapshot!=a.active) return WDV_STALE;
        a.active=0; return WDV_OK;
    });
}
extern "C" int32_t wdv_collect_v1(wdv_heap* h,uint64_t fence) {
    return locked(h,[&](wdv_heap& a)->int32_t {
        if(fence<a.completed || fence>a.submitted) return WDV_INVALID;
        a.completed=fence;
        while(a.pending && a.queue[a.head].fence<=fence) {
            const auto status=a.release(a.queue[a.head].physical); if(status!=WDV_OK) return status;
            a.head=(a.head+1)%a.queue.size(); --a.pending;
        }
        return WDV_OK;
    });
}
extern "C" int32_t wdv_stats_v1(wdv_heap* h,wdv_stats* out) {
    if(!out) return WDV_INVALID;
    return locked(h,[&](wdv_heap& a)->int32_t {
        wd_stats s{}; if(wombatvi_desc_stats_v1(a.allocator,&s)!=WD_OK) return WDV_ERROR;
        *out={a.live,a.reserved,static_cast<uint32_t>(a.pending),s.free_slots,s.backend,
            a.active?1u:0u,a.submitted,a.completed,uint64_t(a.c.guest_count)*4}; return WDV_OK;
    });
}
extern "C" uint32_t wdv_translate_v1(const wdv_config* c,const uint32_t* map,uint32_t guest) {
    if(!c) return UINT32_MAX;
    if(!map || !valid(*c) || guest>=c->guest_count) return c->null_slot;
    const auto p=map[guest]; return in_pool(*c,p)?p:c->null_slot;
}
