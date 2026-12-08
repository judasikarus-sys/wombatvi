// SPDX-License-Identifier: AGPL-3.0-or-later
#include "descriptor_virtual.h"
#include <algorithm>
#include <array>
#include <cassert>
#include <cstdio>
#include <random>
#include <thread>
#include <vector>

namespace {
void ok(int32_t status) { assert(status==WDV_OK); }
wdv_stats stats(wdv_heap* h) { wdv_stats s{}; ok(wdv_stats_v1(h,&s)); return s; }
wdv_ticket put(wdv_heap* h,uint32_t guest) {
    wdv_ticket t{}; ok(wdv_reserve_v1(h,guest,&t)); ok(wdv_publish_v1(h,&t)); return t;
}
uint64_t begin(wdv_heap* h,std::vector<uint32_t>& map) {
    uint64_t id=0; ok(wdv_begin_v2(h,map.data(),static_cast<uint32_t>(map.size()),&id)); return id;
}
void submit(wdv_heap* h,uint64_t id,uint64_t fence) { ok(wdv_submit_many_v2(h,&id,1,fence)); }
void targeted(uint32_t backend) {
    const wdv_config c{1245184,1000000,606779,4,999999,backend};
    wdv_heap* h=nullptr; ok(wdv_create_v1(1,&c,&h));
    std::vector<uint32_t> a(c.guest_count),b(c.guest_count),d(c.guest_count);
    const auto x=put(h,1200000);
    const auto sa=begin(h,a);
    const auto sb=begin(h,b);
    const auto x2=put(h,x.guest);
    assert(x2.physical!=x.physical);
    const auto sd=begin(h,d);
    assert(a[x.guest]==x.physical && b[x.guest]==x.physical && d[x.guest]==x2.physical);
    ok(wdv_erase_v1(h,&x2));
    assert(stats(h).retired==2 && stats(h).recording==3);
    // Newest recording submits first; old snapshots still pin x.
    submit(h,sd,10); ok(wdv_collect_v1(h,10));
    assert(stats(h).retired==1 && stats(h).free_slots==3);
    const std::array<uint64_t,2> dup{sa,sa},bad{sa,UINT64_MAX};
    assert(wdv_submit_many_v2(h,dup.data(),2,20)==WDV_INVALID);
    assert(wdv_submit_many_v2(h,bad.data(),2,20)==WDV_STALE);
    assert(stats(h).recording==2 && stats(h).submitted==10);
    submit(h,sb,20); ok(wdv_collect_v1(h,20));
    assert(stats(h).retired==1);
    submit(h,sa,30); ok(wdv_collect_v1(h,29));
    assert(stats(h).retired==1); ok(wdv_collect_v1(h,30));
    assert(stats(h).free_slots==4);
    assert(wdv_cancel_v2(h,sa)==WDV_STALE);
    // A reservation is not visible in a snapshot; canceling a snapshot
    // must not cancel or publish that reservation.
    wdv_ticket r{}; ok(wdv_reserve_v1(h,999998,&r));
    const auto sr=begin(h,a); assert(a[r.guest]==c.null_slot);
    ok(wdv_publish_v1(h,&r)); const auto sp=begin(h,b);
    ok(wdv_erase_v1(h,&r)); assert(stats(h).retired==1);
    ok(wdv_cancel_v2(h,sr)); assert(stats(h).retired==1);
    ok(wdv_cancel_v2(h,sp)); assert(stats(h).free_slots==4);
    // Batch submit and shared pins; a stale v1 token cannot consume a v2 token.
    const auto q=put(h,7); const auto s1=begin(h,a),s2=begin(h,b);
    ok(wdv_erase_v1(h,&q)); assert(wdv_submit_v1(h,s1,40)==WDV_STALE);
    const std::array<uint64_t,2> batch{s1,s2};
    ok(wdv_submit_many_v2(h,batch.data(),2,40));
    assert(stats(h).recording==0 && stats(h).retired==1);
    ok(wdv_collect_v1(h,40)); assert(stats(h).free_slots==4);
    std::array<uint64_t,WDV_MAX_RECORDINGS_V2> tokens{};
    for(auto& t:tokens) t=begin(h,a);
    uint64_t denied=123; assert(wdv_begin_v2(h,a.data(),c.guest_count,&denied)==WDV_BUSY && !denied);
    assert(wdv_begin_v1(h,a.data(),c.guest_count,&denied)==WDV_BUSY);
    assert(wdv_destroy_v1(h)==WDV_BUSY);
    for(auto t:tokens) ok(wdv_cancel_v2(h,t));
    ok(wdv_destroy_v1(h));
}
struct Snap { uint64_t token=0,fence=0; std::vector<uint32_t> map; };
void randomized(uint32_t backend) {
    const wdv_config c{127,64,3,59,63,backend};
    wdv_heap* h=nullptr; ok(wdv_create_v1(2,&c,&h));
    std::mt19937 rng(0x5bcd); std::array<wdv_ticket,127> live{};
    std::vector<Snap> snaps; uint64_t submitted=0,completed=0;
    for(unsigned i=0;i<100000;++i) {
        const auto g=static_cast<uint32_t>(rng()%c.guest_count),op=static_cast<uint32_t>(rng()%8);
        if(op<3) {
            wdv_ticket t{}; const auto status=wdv_reserve_v1(h,g,&t);
            if(status==WDV_OK) {
                for(const auto& old:live) assert(!old.generation || old.physical!=t.physical);
                for(const auto& s:snaps) assert(std::find(s.map.begin(),s.map.end(),t.physical)==s.map.end());
                if(op==0) ok(wdv_discard_v1(h,&t));
                else { ok(wdv_publish_v1(h,&t)); live[g]=t; }
            } else assert(status==WDV_FULL && stats(h).free_slots==0);
        } else if(op==3 && live[g].generation) {
            ok(wdv_erase_v1(h,&live[g])); live[g]={};
        } else if(op==4 && snaps.size()<12) {
            Snap s; s.map.resize(c.guest_count); s.token=begin(h,s.map);
            for(uint32_t j=0;j<c.guest_count;++j) assert(s.map[j]==(live[j].generation?live[j].physical:c.null_slot));
            snaps.push_back(std::move(s));
        } else if((op==5 || op==6) && !snaps.empty()) {
            auto it=snaps.begin()+rng()%snaps.size();
            if(!it->fence) {
                if(op==5) { submit(h,it->token,++submitted); it->fence=submitted; }
                else { ok(wdv_cancel_v2(h,it->token)); snaps.erase(it); }
            }
        } else if(op==7 && completed<submitted) {
            completed+=1+rng()%(submitted-completed); ok(wdv_collect_v1(h,completed));
            std::erase_if(snaps,[&](const Snap& s){return s.fence && s.fence<=completed;});
        }
        // Independent reference: union of live and every outstanding snapshot.
        std::array<bool,64> current{},used{}; uint32_t nlive=0,nopen=0;
        for(const auto& t:live) if(t.generation) { current[t.physical]=used[t.physical]=true; ++nlive; }
        for(const auto& s:snaps) {
            nopen+=s.fence==0;
            for(const auto p:s.map) if(p!=c.null_slot) used[p]=true;
        }
        uint32_t retired=0; for(size_t j=0;j<used.size();++j) retired+=used[j]&&!current[j];
        const auto st=stats(h);
        assert(st.live==nlive && st.retired==retired && st.recording==nopen && st.reserved==0);
        assert(st.free_slots+nlive+retired==c.pool_count);
    }
    for(const auto& s:snaps) if(!s.fence) ok(wdv_cancel_v2(h,s.token));
    ok(wdv_collect_v1(h,submitted)); ok(wdv_destroy_v1(h));
    std::printf("DESC5BCD randomized backend=%u operations=100000 PASS\n",backend);
}
void threaded() {
    const wdv_config c{32,256,0,255,255,WD_INTRINSICS};
    wdv_heap* h=nullptr; ok(wdv_create_v1(3,&c,&h));
    std::array<std::thread,8> threads;
    for(uint32_t t=0;t<threads.size();++t) threads[t]=std::thread([=]{
        std::vector<uint32_t> map(c.guest_count);
        for(unsigned i=0;i<10000;++i) {
            const auto x=put(h,t); const auto s=begin(h,map);
            assert(map[t]==x.physical);
            const auto y=put(h,t); assert(y.physical!=x.physical);
            ok(wdv_erase_v1(h,&y)); ok(wdv_cancel_v2(h,s));
        }
    });
    for(auto& t:threads) t.join();
    const auto s=stats(h); assert(s.free_slots==c.pool_count && !s.recording && !s.retired && !s.live);
    ok(wdv_destroy_v1(h));
    std::puts("DESC5BCD concurrent threads=8 sequences=80000 PASS");
}
}
static void shared_overlay() {
    const wdv_config c{16,12,4,7,11,WD_INTRINSICS};
    wd_allocator* allocator=nullptr;
    assert(wombatvi_desc_create_v1(91,4,7,WD_INTRINSICS,&allocator)==WD_OK);
    wdv_heap* h=nullptr;
    assert(wdv_create_shared_v3(92,&c,allocator,4,&h)==WDV_INVALID && !h);
    ok(wdv_create_shared_v3(91,&c,allocator,4,&h));
    uint32_t ordinary=0;
    assert(wombatvi_desc_allocate_v1(allocator,2,&ordinary)==WD_OK);
    wdv_ticket t{};
    assert(wdv_reserve_v1(h,3,&t)==WDV_INVALID);
    const auto a=put(h,9);
    assert(a.physical!=ordinary && a.physical!=ordinary+1);
    std::vector<uint32_t> map(20,0xdeadbeef), next(20,0xdeadbeef);
    uint64_t token=0, second=0;
    assert(wdv_begin_v2(h,map.data(),20,&token)==WDV_INVALID);
    assert(wdv_begin_overlay_v3(h,map.data(),16,&token)==WDV_INVALID);
    ok(wdv_begin_overlay_v3(h,map.data(),20,&token));
    for(uint32_t i=0;i<20;++i) assert(map[i]==(i<4?i:i==9?a.physical:11));
    const auto b=put(h,9); assert(b.physical!=a.physical);
    ok(wdv_begin_overlay_v3(h,next.data(),20,&second));
    assert(next[9]==b.physical && map[9]==a.physical);
    assert(wdv_destroy_v1(h)==WDV_BUSY);
    ok(wdv_submit_many_v2(h,&token,1,10));
    ok(wdv_submit_many_v2(h,&second,1,20));
    assert(stats(h).retired==1);
    ok(wdv_collect_v1(h,9)); assert(stats(h).retired==1);
    ok(wdv_collect_v1(h,10)); assert(stats(h).retired==0);
    ok(wdv_collect_v1(h,20));
    ok(wdv_destroy_v1(h)); // live B returned to shared allocator, ordinary range untouched
    wd_stats st{}; assert(wombatvi_desc_stats_v1(allocator,&st)==WD_OK && st.free_slots==5);
    const wd_range range{ordinary,2}; uint32_t released=0;
    assert(wombatvi_desc_release_many_v1(allocator,91,&range,1,&released)==WD_OK && released==2);
    assert(wombatvi_desc_stats_v1(allocator,&st)==WD_OK && st.free_slots==7);
    wombatvi_desc_destroy_v1(allocator);
    std::puts("DESC5BCD-C SHARED OVERLAY PASS");
}
// Shared-pool pressure: a frozen version, its replacement, and an ordinary
// table occupy every slot. A failed reservation must not alter the map or
// steal the table. The old slot becomes reusable only at the completed fence.
static void shared_exhaustion() {
    const wdv_config c{12,8,4,3,7,WD_INTRINSICS};
    wd_allocator* allocator=nullptr;
    assert(wombatvi_desc_create_v1(92,4,3,WD_INTRINSICS,&allocator)==WD_OK);
    wdv_heap* h=nullptr; ok(wdv_create_shared_v3(92,&c,allocator,4,&h));
    uint32_t ordinary=0;
    assert(wombatvi_desc_allocate_v1(allocator,1,&ordinary)==WD_OK && ordinary==4);
    const auto a=put(h,4); // logical guest numerically equals ordinary physical slot
    std::vector<uint32_t> frozen(13),next(13);
    uint64_t token=0,second=0;
    ok(wdv_begin_overlay_v3(h,frozen.data(),13,&token));
    const auto b=put(h,4);
    assert(a.physical!=b.physical && a.physical!=ordinary && b.physical!=ordinary);
    wdv_ticket denied{};
    assert(wdv_reserve_v1(h,5,&denied)==WDV_FULL && !denied.generation);
    uint32_t other=0; assert(wombatvi_desc_allocate_v1(allocator,1,&other)==WD_NO_SPACE);
    ok(wdv_begin_overlay_v3(h,next.data(),13,&second));
    assert(frozen[4]==a.physical && next[4]==b.physical && next[5]==c.null_slot);
    ok(wdv_cancel_v2(h,second));
    ok(wdv_submit_many_v2(h,&token,1,19));
    ok(wdv_collect_v1(h,18));
    assert(wdv_reserve_v1(h,5,&denied)==WDV_FULL);
    ok(wdv_collect_v1(h,19));
    ok(wdv_reserve_v1(h,5,&denied)); assert(denied.physical==a.physical);
    ok(wdv_discard_v1(h,&denied));
    assert(stats(h).free_slots==1 && stats(h).live==1 && !stats(h).reserved);
    ok(wdv_destroy_v1(h));
    wd_stats st{}; assert(wombatvi_desc_stats_v1(allocator,&st)==WD_OK && st.free_slots==2);
    const wd_range range{ordinary,1}; uint32_t released=0;
    assert(wombatvi_desc_release_many_v1(allocator,92,&range,1,&released)==WD_OK && released==1);
    wombatvi_desc_destroy_v1(allocator);
    std::puts("DESC5BCD-D SHARED EXHAUSTION PASS");
}
int main() {
    shared_overlay();
    shared_exhaustion();
    std::vector<uint32_t> identity(1u<<21,0xdeadbeefu);
    for(const uint32_t mirrored : {0u,4u,606783u,1245184u}) {
        const uint32_t null_slot=mirrored>999999u ? (1u<<21)-1 : 999999u;
        ok(wdv_identity_map_v1(identity.data(),static_cast<uint32_t>(identity.size()),mirrored,null_slot));
        for(uint32_t i=0;i<identity.size();++i) assert(identity[i]==(i<mirrored?i:null_slot));
        assert(identity.back()==null_slot);
    }
    const auto old=identity;
    assert(wdv_identity_map_v1(identity.data(),4,4,3)==WDV_INVALID);
    assert(wdv_identity_map_v1(identity.data(),4,3,2)==WDV_INVALID);
    assert(wdv_identity_map_v1(nullptr,4,2,3)==WDV_INVALID);
    assert(identity==old);
    std::puts("DESC5BCD-B NATIVE IDENTITY MAP PASS");
    for(uint32_t b=0;b<=WD_AMD64;++b) { targeted(b); randomized(b); }
    threaded();
    std::puts("DESC5BCD NATIVE CONCURRENT MAP PASS");
}
