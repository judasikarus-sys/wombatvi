// SPDX-License-Identifier: GPL-3.0-or-later
#include "descriptor_allocator.h"
#include <algorithm>
#include <array>
#include <cstdlib>
#include <iostream>
#include <random>
#include <vector>
#define CHECK(x) do { if(!(x)) { std::cerr<<"FAIL "<<__LINE__<<": "<<#x<<'\n'; std::abort(); } } while(0)
int main() {
    uint64_t requests=0;
    for(uint32_t k=0;k<4;++k) {
        for(uint32_t cap:{0u,1u,63u,64u,65u,129u,4096u,393216u}) {
            wd_allocator *a=nullptr,*b=nullptr;
            CHECK(wombatvi_desc_create_v1(77,100,cap,k,&a)==WD_OK);
            CHECK(wombatvi_desc_create_v1(77,100,cap,k,&b)==WD_OK);
            CHECK(wombatvi_desc_allocate_many_v1(a,nullptr,0,nullptr)==WD_OK);
            CHECK(wombatvi_desc_allocate_many_v1(a,nullptr,1,nullptr)==WD_INVALID);
            CHECK(wombatvi_desc_allocate_many_v1(nullptr,nullptr,0,nullptr)==WD_INVALID);
            std::mt19937 rng(123+cap);
            std::vector<wd_range> live;
            for(unsigned iter=0;iter<500;++iter) {
                std::vector<uint32_t> sizes(1+rng()%64);
                for(auto& n:sizes) n=rng()%100;
                if(iter%7==0) sizes[0]=cap;
                if(iter%11==0) sizes.back()=cap+1;
                if(iter%13==0) sizes[0]=UINT32_MAX;
                std::vector<wd_alloc_result> out(sizes.size());
                CHECK(wombatvi_desc_allocate_many_v1(a,sizes.data(),static_cast<uint32_t>(sizes.size()),out.data())==WD_OK);
                for(size_t i=0;i<sizes.size();++i) {
                    uint32_t first=0;
                    const auto status=wombatvi_desc_allocate_v1(b,sizes[i],&first);
                    CHECK(out[i].status==status && out[i].first==first);
                    if(status==WD_OK) live.push_back({first,sizes[i]});
                    ++requests;
                }
                std::shuffle(live.begin(),live.end(),rng);
                const uint32_t count=static_cast<uint32_t>(live.size()/2);
                uint32_t ar=0,br=0;
                CHECK(wombatvi_desc_release_many_v1(a,77,live.data(),count,&ar)==WD_OK);
                CHECK(wombatvi_desc_release_many_v1(b,77,live.data(),count,&br)==WD_OK && ar==br);
                live.erase(live.begin(),live.begin()+count);
                wd_stats as{},bs{};
                CHECK(wombatvi_desc_stats_v1(a,&as)==WD_OK && wombatvi_desc_stats_v1(b,&bs)==WD_OK);
                CHECK(as.capacity==bs.capacity && as.free_slots==bs.free_slots && as.cursor==bs.cursor && as.too_long==bs.too_long && as.searches==bs.searches && as.refused==bs.refused);
            }
            wombatvi_desc_destroy_v1(a); wombatvi_desc_destroy_v1(b);
        }
    }
    std::cout<<"DESCRIPTOR BATCH CHECK PASS requests="<<requests<<'\n';
}
