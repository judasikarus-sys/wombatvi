// SPDX-License-Identifier: AGPL-3.0-or-later
#include "descriptor_allocator.h"
#include <algorithm>
#include <array>
#include <chrono>
#include <cstdlib>
#include <iostream>
#include <random>
#include <vector>
#define CHECK(x) do {if(!(x)){std::cerr<<"FAIL "<<__LINE__<<": "<<#x<<'\n';std::abort();}}while(0)
using Clock=std::chrono::steady_clock;
constexpr uint32_t cap=393216, base=606783;
struct Result { double ns; uint64_t hash; uint32_t backend; };
Result run(uint32_t k,bool fragmented,const std::vector<uint32_t>& sizes) {
    wd_allocator* a=nullptr; CHECK(wombatvi_desc_create_v1(77,base,cap,k,&a)==WD_OK);
    uint32_t first=0,released=0; uint64_t hash=0,ops=0;
    std::array<wd_range,4096> live{};
    if(fragmented) { CHECK(wombatvi_desc_allocate_v1(a,cap,&first)==WD_OK); }
    else for(auto& r:live) { CHECK(wombatvi_desc_allocate_v1(a,16,&first)==WD_OK); r={first,16}; }
    const auto start=Clock::now();
    if(fragmented) {
        // One hole far from cursor. Every pair searches through occupied words.
        for(size_t j=0;j<4096;++j) {
            const wd_range r{base+cap-64,32};
            CHECK(wombatvi_desc_release_many_v1(a,77,&r,1,&released)==WD_OK && released==32);
            CHECK(wombatvi_desc_allocate_v1(a,32,&first)==WD_OK && first==r.first);
            hash=hash*131+first; ops+=2;
        }
    } else {
        for(size_t j=0;j<sizes.size();++j) {
            auto& r=live[j%live.size()];
            CHECK(wombatvi_desc_release_many_v1(a,77,&r,1,&released)==WD_OK && released==r.count);
            CHECK(wombatvi_desc_allocate_v1(a,sizes[j],&first)==WD_OK);
            r={first,sizes[j]}; hash=hash*131+first; ops+=2;
        }
    }
    const auto stop=Clock::now(); wd_stats s{}; CHECK(wombatvi_desc_stats_v1(a,&s)==WD_OK);
    wombatvi_desc_destroy_v1(a);
    return {std::chrono::duration<double,std::nano>(stop-start).count()/double(ops),hash,s.backend};
}
int main() {
    std::mt19937 rng(20261204); std::vector<uint32_t> sizes(200000); for(auto& n:sizes) n=1+rng()%32;
    for(bool frag:{false,true}) {
        std::array<std::vector<double>,4> values; uint64_t expected=0;
        for(unsigned rep=0;rep<6;++rep) for(unsigned j=0;j<4;++j) {
            const auto k=(j+rep)%4; auto r=run(k,frag,sizes);
            if(rep==0 && j==0) expected=r.hash;
            CHECK(r.hash==expected);
            std::cout<<"workload="<<(frag?"long_scan":"churn")<<" rep="<<rep<<" requested="<<k<<" actual="<<r.backend<<" ns_per_operation="<<r.ns<<" checksum="<<r.hash<<'\n';
            if(rep) values[k].push_back(r.ns);
        }
        for(unsigned k=0;k<4;++k) {auto& v=values[k];std::sort(v.begin(),v.end());std::cout<<"MEDIAN workload="<<(frag?"long_scan":"churn")<<" backend="<<k<<" ns_per_operation="<<v[2]<<'\n';}
    }
    std::cout<<"DESC1 BENCH PASS\n";
}
