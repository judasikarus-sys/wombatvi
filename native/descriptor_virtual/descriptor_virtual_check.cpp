// SPDX-License-Identifier: AGPL-3.0-or-later
#include "descriptor_virtual.h"
#include <algorithm>
#include <array>
#include <cassert>
#include <chrono>
#include <cstdio>
#include <random>
#include <vector>
namespace {
void ok(int32_t r) { assert(r==WDV_OK); }
wdv_stats stats(wdv_heap* h) { wdv_stats s{}; ok(wdv_stats_v1(h,&s)); return s; }
wdv_ticket reserve(wdv_heap* h,uint32_t guest) { wdv_ticket t{}; ok(wdv_reserve_v1(h,guest,&t)); return t; }
wdv_ticket put(wdv_heap* h,uint32_t guest) { auto t=reserve(h,guest); ok(wdv_publish_v1(h,&t)); return t; }
void targeted(uint32_t backend) {
    const wdv_config c{1245184,1000000,606779,4,999999,backend};
    wdv_heap* h=nullptr; ok(wdv_create_v1(101,&c,&h));
    std::vector<uint32_t> a(c.guest_count),b(c.guest_count);
    const auto x=put(h,1200000), y=put(h,999998);
    assert(x.physical==c.pool_first && y.physical==c.pool_first+1);
    uint64_t sa=0,sb=0; ok(wdv_begin_v1(h,a.data(),c.guest_count,&sa));
    wdv_ticket tmp{}; assert(wdv_reserve_v1(h,0,&tmp)==WDV_BUSY);
    assert(wdv_erase_v1(h,&x)==WDV_BUSY); assert(wdv_destroy_v1(h)==WDV_BUSY);
    assert(wdv_submit_v1(h,sa,0)==WDV_INVALID); ok(wdv_submit_v1(h,sa,10));
    const auto x2=put(h,x.guest); assert(x2.physical!=x.physical);
    ok(wdv_erase_v1(h,&y)); assert(stats(h).retired==2);
    assert(wdv_erase_v1(h,&x)==WDV_STALE);
    const auto z=put(h,0); assert(z.physical==c.pool_first+3);
    assert(wdv_reserve_v1(h,1,&tmp)==WDV_FULL);
    ok(wdv_begin_v1(h,b.data(),c.guest_count,&sb)); ok(wdv_submit_v1(h,sb,20));
    assert(wdv_translate_v1(&c,a.data(),x.guest)==x.physical);
    assert(wdv_translate_v1(&c,b.data(),x.guest)==x2.physical);
    assert(wdv_translate_v1(&c,a.data(),y.guest)==y.physical);
    assert(wdv_translate_v1(&c,b.data(),y.guest)==c.null_slot);
    assert(wdv_translate_v1(&c,b.data(),UINT32_MAX)==c.null_slot);
    b[7]=606783; assert(wdv_translate_v1(&c,b.data(),7)==c.null_slot); // dynamic partition
    b[7]=1000000; assert(wdv_translate_v1(&c,b.data(),7)==c.null_slot);
    ok(wdv_collect_v1(h,9)); assert(stats(h).free_slots==0);
    assert(wdv_collect_v1(h,21)==WDV_INVALID);
    ok(wdv_collect_v1(h,10)); assert(stats(h).free_slots==2);
    const auto q=put(h,17); assert(q.physical==x.physical && q.generation!=x.generation);
    assert(wdv_erase_v1(h,&x)==WDV_STALE);
    auto wrong=q; ++wrong.heap; assert(wdv_erase_v1(h,&wrong)==WDV_STALE);
    assert(wdv_collect_v1(h,9)==WDV_INVALID);
    ok(wdv_collect_v1(h,20));
    ok(wdv_erase_v1(h,&q)); ok(wdv_erase_v1(h,&z)); ok(wdv_erase_v1(h,&x2));
    const auto r=reserve(h,3), s=reserve(h,3);
    assert(wdv_begin_v1(h,a.data(),c.guest_count,&sa)==WDV_BUSY);
    ok(wdv_publish_v1(h,&s)); ok(wdv_erase_v1(h,&s));
    assert(wdv_publish_v1(h,&r)==WDV_STALE); // absent -> live -> absent ABA
    ok(wdv_discard_v1(h,&r)); assert(wdv_discard_v1(h,&r)==WDV_STALE);
    ok(wdv_begin_v1(h,a.data(),c.guest_count,&sa)); ok(wdv_cancel_v1(h,sa));
    assert(wdv_submit_v1(h,sa,30)==WDV_STALE);
    assert(stats(h).free_slots==4); ok(wdv_destroy_v1(h));
}
void random_test(uint32_t backend) {
    const wdv_config c{257,128,7,73,127,backend};
    wdv_heap* h=nullptr; ok(wdv_create_v1(222,&c,&h));
    std::mt19937 rng(20261204); std::array<wdv_ticket,257> live{};
    std::vector<uint32_t> map(c.guest_count); std::array<uint64_t,128> retire{};
    uint64_t submitted=0,completed=0;
    struct Snapshot { uint64_t fence; std::vector<uint32_t> map; };
    std::vector<Snapshot> snapshots;
    for(unsigned i=0;i<100000;++i) {
        const auto g=static_cast<uint32_t>(rng()%c.guest_count);
        const auto op=rng()%8;
        if(op<4) {
            wdv_ticket t{}; const auto status=wdv_reserve_v1(h,g,&t);
            if(status==WDV_OK) {
                assert(t.physical>=c.pool_first && t.physical<c.pool_first+c.pool_count);
                assert(retire[t.physical]==0);
                for(const auto& old:live) assert(!old.generation || old.physical!=t.physical);
                for(const auto& snap:snapshots) assert(std::find(snap.map.begin(),snap.map.end(),t.physical)==snap.map.end());
                if(op==0) ok(wdv_discard_v1(h,&t));
                else {
                    if(live[g].generation && submitted>completed) retire[live[g].physical]=submitted;
                    ok(wdv_publish_v1(h,&t)); live[g]=t;
                }
            } else assert(status==WDV_FULL && stats(h).free_slots==0);
        } else if(op==4 && live[g].generation) {
            if(submitted>completed) retire[live[g].physical]=submitted;
            ok(wdv_erase_v1(h,&live[g])); assert(wdv_erase_v1(h,&live[g])==WDV_STALE); live[g]={};
        } else if(op==5) {
            uint64_t id=0; ok(wdv_begin_v1(h,map.data(),c.guest_count,&id));
            for(uint32_t j=0;j<c.guest_count;++j) assert(map[j]==(live[j].generation?live[j].physical:c.null_slot));
            if(submitted-completed<8) { ok(wdv_submit_v1(h,id,++submitted)); snapshots.push_back({submitted,map}); }
            else ok(wdv_cancel_v1(h,id));
        } else if(op==6 && completed<submitted) {
            ++completed; ok(wdv_collect_v1(h,completed));
            for(auto& f:retire) if(f<=completed) f=0;
            std::erase_if(snapshots,[&](const Snapshot& s){return s.fence<=completed;});
        } else {
            wdv_ticket t{}; const auto status=wdv_lookup_v1(h,g,&t);
            if(live[g].generation) { ok(status); assert(t.generation==live[g].generation && t.physical==live[g].physical); }
            else assert(status==WDV_MISSING);
        }
        const auto s=stats(h);
        const auto n=std::count_if(live.begin(),live.end(),[](const wdv_ticket& t){return t.generation!=0;});
        const auto r=std::count_if(retire.begin(),retire.end(),[](uint64_t f){return f!=0;});
        assert(s.live==n && s.retired==r && s.reserved==0 && s.live+s.retired+s.free_slots==c.pool_count);
    }
    ok(wdv_collect_v1(h,submitted)); const auto actual=stats(h).backend; ok(wdv_destroy_v1(h));
    std::printf("DESC234 randomized requested_backend=%u actual_backend=%u operations=100000 PASS\n",backend,actual);
}
void scale_test() {
    const wdv_config c{1245184,1000000,0,606783,999999,WD_PACKED};
    wdv_heap* h=nullptr; ok(wdv_create_v1(555,&c,&h));
    std::vector<wdv_ticket> tickets; tickets.reserve(c.pool_count);
    std::vector<uint32_t> map(c.guest_count);
    for(uint32_t i=0;i<c.pool_count;++i) tickets.push_back(put(h,c.guest_count-1-i));
    wdv_ticket denied{}; assert(wdv_reserve_v1(h,0,&denied)==WDV_FULL);
    uint64_t snapshot=0; ok(wdv_begin_v1(h,map.data(),c.guest_count,&snapshot));
    for(const auto& t:tickets) assert(wdv_translate_v1(&c,map.data(),t.guest)==t.physical);
    ok(wdv_submit_v1(h,snapshot,1));
    for(const auto& t:tickets) ok(wdv_erase_v1(h,&t));
    assert(stats(h).retired==c.pool_count && stats(h).free_slots==0);
    ok(wdv_collect_v1(h,0)); assert(wdv_reserve_v1(h,0,&denied)==WDV_FULL);
    ok(wdv_collect_v1(h,1)); assert(stats(h).free_slots==c.pool_count);
    const auto reused=put(h,0); assert(reused.physical==tickets[0].physical);
    assert(wdv_erase_v1(h,&tickets[0])==WDV_STALE);
    ok(wdv_erase_v1(h,&reused)); ok(wdv_destroy_v1(h));
    std::puts("DESC234 SCALE PASS guest=1245184 physical_pool=606783");
}
void bench(uint32_t backend) {
    const wdv_config c{1245184,1000000,0,606783,999999,backend};
    wdv_heap* h=nullptr; ok(wdv_create_v1(333,&c,&h));
    std::vector<uint32_t> map(c.guest_count); std::vector<double> timings;
    for(unsigned i=0;i<6;++i) {
        const auto start=std::chrono::steady_clock::now();
        for(unsigned j=0;j<100;++j) { uint64_t id=0; ok(wdv_begin_v1(h,map.data(),c.guest_count,&id)); ok(wdv_cancel_v1(h,id)); }
        const auto us=std::chrono::duration<double,std::micro>(std::chrono::steady_clock::now()-start).count()/100;
        if(i) timings.push_back(us);
    }
    std::sort(timings.begin(),timings.end());
    const auto s=stats(h);
    std::printf("MEDIAN snapshot_copy backend=%u bytes=%llu us=%.3f\n",s.backend,static_cast<unsigned long long>(s.snapshot_bytes),timings[2]);
    ok(wdv_destroy_v1(h));
}
}
int main() {
    wdv_heap* h=nullptr; wdv_config invalid{1,10,0,10,9,WD_PACKED};
    assert(wdv_create_v1(1,&invalid,&h)==WDV_INVALID && !h);
    for(uint32_t backend=0;backend<=WD_AMD64;++backend) { targeted(backend); random_test(backend); }
    scale_test(); bench(WD_PACKED);
    std::puts("DESC234 CPU PASS randomized_operations=400000");
}
