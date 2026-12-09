// SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code)
#include "qsv.h"
#include <algorithm>
#include <iostream>
#include <random>
#include <vector>
#include <cstdlib>
#define CHECK(x) do { if(!(x)){std::cerr<<"FAIL line "<<__LINE__<<'\n';return 1;} } while(0)
int main(){
    std::mt19937_64 rng(0x515356);
    qsv_head h[]={{1,1,0,0,0},{2,0,0,1,0},{3,0,0,0,0}};
    CHECK(qsv_queue_choose_v1(h,3,1,1).index==2);
    CHECK(qsv_queue_choose_v1(h,2,1,1).forced==1);
    h[0].folded=1; CHECK(!qsv_queue_choose_v1(h,2,1,1).found);
    CHECK(qsv_queue_choose_v1(h,2,0,1).index==1);
    CHECK(!qsv_queue_choose_v1(nullptr,0,1,1).found);
    qsv_dep d[]={{10,4,1,1},{11,9,0,2},{12,7,1,3},{13,7,1,4}};
    auto w=qsv_sync_reduce_v1(d,4,0,0,4); CHECK(w.needed && w.value==7 && w.why==3);
    CHECK(!qsv_sync_reduce_v1(d,4,0,0,7).needed);
    CHECK(!qsv_sync_reduce_v1(d,4,0,13,0).needed);
    constexpr uint64_t G=1ull<<30,M=1ull<<20;
    qsv_vram x{3*G,12*G,12*G-128*M,2*G,0,0,11*G,0,1,0,1};
    CHECK(!qsv_vram_room_v1(x).admit && qsv_vram_room_v1(x).reason==4);
    x.room_real=0; CHECK(qsv_vram_room_v1(x).admit);
    x.used=UINT64_MAX;x.blocks=0;x.buffers=1; CHECK(qsv_vram_room_v1(x).weighed==UINT64_MAX && !qsv_vram_room_v1(x).admit);
    for(int t=0;t<10000;++t){
        size_t n=rng()%65; std::vector<qsv_head> hs; std::vector<qsv_dep> ds;
        uint32_t force=rng()%2, present=rng()%2, eng=rng()%2;
        uint64_t done=rng()%50, already=rng()%100;
        for(size_t i=0;i<n;++i){hs.push_back({i,uint32_t(rng()%2),uint32_t(rng()%2),uint32_t(rng()%2),uint32_t(rng()%2)});ds.push_back({rng()%100,rng()%100,uint32_t(rng()%2),uint32_t(rng()%7)});}
        // Reference follows queue/behind.rs step() on already-collected heads.
        auto ready=std::find_if(hs.begin(),hs.end(),[&](auto a){return a.has_wait?a.met:(!a.present||a.number==hs.front().number||!force);});
        auto q=qsv_queue_choose_v1(hs.data(),n,force,present);
        bool fallback=n && force && present && std::none_of(hs.begin(),hs.end(),[](auto a){return a.folded;});
        if(ready!=hs.end()) CHECK(q.found&&!q.forced&&q.index==size_t(ready-hs.begin())); else CHECK(q.found==fallback && q.forced==fallback);
        // Reference follows host/two_queues.rs Plan::place's behind closure.
        std::vector<qsv_dep> elig; for(auto a:ds)if(a.engine!=eng&&a.number>done)elig.push_back(a);
        auto max=std::max_element(elig.begin(),elig.end(),[](auto a,auto b){return a.value<b.value;});
        auto s=qsv_sync_reduce_v1(ds.data(),n,eng,done,already);
        bool need=max!=elig.end()&&max->value>already; CHECK(s.needed==need); if(need)CHECK(s.value==max->value&&s.why==max->why);
        // Reference follows resource.rs room() with bounded, realistic inputs.
        qsv_vram v{rng()%(16*G),rng()%(24*G),rng()%(24*G),rng()%(4*G),rng()%(4*G),rng()%(4*G),rng()%(24*G),rng()%(16*G),uint32_t(rng()%2),uint32_t(rng()%2),uint32_t(rng()%2)};
        bool expected;if(v.has_limit)expected=v.filled<v.explicit_limit;else if(v.filled<(v.has_budget?std::min(2*G,v.budget/4):2*G))expected=true;else if(!v.has_budget)expected=v.filled<4*G;else expected=(std::max(v.used,v.blocks)-v.blocks+v.buffers+v.targets<v.line)&&(!v.room_real||v.used+256*M<=v.budget);
        CHECK(qsv_vram_room_v1(v).admit==expected);
    }
    std::cout<<"PASS: boundary fixtures + 30000 randomized policy comparisons\n";
}
