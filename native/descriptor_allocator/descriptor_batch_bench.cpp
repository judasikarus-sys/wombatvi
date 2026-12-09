// SPDX-License-Identifier: GPL-3.0-or-later
#include "descriptor_allocator.h"
#include <algorithm>
#include <chrono>
#include <cstdlib>
#include <iostream>
#include <vector>
#define CHECK(x) do { if(!(x)) std::abort(); } while(0)
struct Sample { double ns; uint64_t checksum; uint32_t actual; };
Sample run(uint32_t backend,uint32_t count,bool batch) {
    wd_allocator* a=nullptr;
    CHECK(wombatvi_desc_create_v1(77,606783,393216,backend,&a)==WD_OK);
    std::vector<uint32_t> sizes(count);
    std::vector<wd_alloc_result> results(count);
    std::vector<wd_range> ranges(count);
    for(uint32_t i=0;i<count;++i) sizes[i]=1+(i*13)%32;
    constexpr uint32_t loops=4096;
    uint64_t checksum=0;
    const auto start=std::chrono::steady_clock::now();
    for(uint32_t j=0;j<loops;++j) {
        if(batch) CHECK(wombatvi_desc_allocate_many_v1(a,sizes.data(),count,results.data())==WD_OK);
        else for(uint32_t i=0;i<count;++i) results[i].status=wombatvi_desc_allocate_v1(a,sizes[i],&results[i].first);
        uint32_t expected=0;
        for(uint32_t i=0;i<count;++i) {
            CHECK(results[i].status==WD_OK);
            ranges[i]={results[i].first,sizes[i]}; expected+=sizes[i];
            checksum=checksum*131+results[i].first;
        }
        uint32_t released=0;
        CHECK(wombatvi_desc_release_many_v1(a,77,ranges.data(),count,&released)==WD_OK && released==expected);
    }
    const auto stop=std::chrono::steady_clock::now();
    wd_stats stats{}; CHECK(wombatvi_desc_stats_v1(a,&stats)==WD_OK && stats.free_slots==stats.capacity);
    wombatvi_desc_destroy_v1(a);
    return {std::chrono::duration<double,std::nano>(stop-start).count()/(double(loops)*count),checksum,stats.backend};
}
int main() {
    for(uint32_t k=0;k<4;++k) for(uint32_t count:{1u,8u,32u,128u}) {
        std::vector<double> scalar,batch;
        uint32_t actual=0;
        for(int rep=0;rep<6;++rep) {
            Sample a{},b{};
            if(rep%2) { b=run(k,count,true); a=run(k,count,false); }
            else { a=run(k,count,false); b=run(k,count,true); }
            CHECK(a.checksum==b.checksum && a.actual==b.actual);
            actual=a.actual;
            if(rep) { scalar.push_back(a.ns); batch.push_back(b.ns); }
        }
        std::sort(scalar.begin(),scalar.end()); std::sort(batch.begin(),batch.end());
        std::cout<<"MEDIAN requested="<<k<<" actual="<<actual<<" batch_size="<<count
                 <<" single_ns="<<scalar[2]<<" batch_ns="<<batch[2]<<" ratio="<<scalar[2]/batch[2]<<'\n';
    }
    std::cout<<"DESCRIPTOR BATCH BENCH PASS\n";
}
