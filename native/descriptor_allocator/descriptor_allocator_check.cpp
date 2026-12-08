// SPDX-License-Identifier: GPL-3.0-or-later
#include "descriptor_allocator.h"
#include <algorithm>
#include <array>
#include <atomic>
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <memory>
#include <random>
#include <thread>
#include <vector>
#define CHECK(x) do { if(!(x)) { std::cerr<<"FAIL "<<__LINE__<<": "<<#x<<'\n'; std::abort(); } } while(0)
using Handle=std::unique_ptr<wd_allocator,decltype(&wombatvi_desc_destroy_v1)>;
Handle create(uint32_t base,uint32_t cap,uint32_t backend) {
    wd_allocator* p=nullptr; CHECK(wombatvi_desc_create_v1(77,base,cap,backend,&p)==WD_OK);
    return Handle(p,wombatvi_desc_destroy_v1);
}
wd_stats stats(wd_allocator* a) { wd_stats s{}; CHECK(wombatvi_desc_stats_v1(a,&s)==WD_OK); return s; }
struct Model {
    uint32_t base,cap,free,cursor=0,too_long=UINT32_MAX;
    uint64_t searches=0,refused=0;
    std::vector<bool> used;
    Model(uint32_t b,uint32_t c):base(b),cap(c),free(c),used(c) {}
    std::pair<int32_t,uint32_t> alloc(uint32_t n) {
        if(!n || n>cap) return {WD_INVALID,UINT32_MAX};
        if(n>free || n>=too_long) { ++refused; return {WD_NO_SPACE,UINT32_MAX}; }
        ++searches;
        // Independent brute-force cyclic candidate order, never wrap a run.
        for(uint32_t j=0;j<cap;++j) {
            const uint32_t i=(cursor+j)%cap;
            if(n<=cap-i && std::none_of(used.begin()+i,used.begin()+i+n,[](bool x){return x;})) {
                std::fill(used.begin()+i,used.begin()+i+n,true); free-=n; cursor=(i+n)%cap;
                return {WD_OK,base+i};
            }
        }
        too_long=std::min(too_long,n); ++refused; return {WD_NO_SPACE,UINT32_MAX};
    }
    std::pair<int32_t,uint32_t> release(uint64_t id,const std::vector<wd_range>& rs) {
        if(id!=77) return {WD_WRONG_HEAP,0};
        uint32_t total=0;
        for(auto r:rs) if(r.first>=base && r.first-base<cap) {
            const auto at=r.first-base;
            for(uint32_t j=at;j<at+std::min(r.count,cap-at);++j) if(used[j]) {used[j]=false; ++total;}
        }
        if(total) { free+=total; too_long=UINT32_MAX; }
        return {WD_OK,total};
    }
};
struct Scenario {
    Model m;
    std::array<Handle,4> a;
    std::ostream& trace;
    Scenario(uint32_t base,uint32_t cap,std::ostream& t):m(base,cap),a{create(base,cap,0),create(base,cap,1),create(base,cap,2),create(base,cap,3)},trace(t) {
        trace<<"S "<<base<<' '<<cap<<'\n';
        for(uint32_t k=0;k<4;++k) {
            auto s=stats(a[k].get());
            CHECK(s.backend==k || (k>=2 && s.backend==1));
            CHECK(s.occupancy_bytes==(k==0?cap:((uint64_t(cap)+63)/64)*8));
        }
    }
    void verify() {
        for(auto& p:a) {auto s=stats(p.get()); CHECK(s.capacity==m.cap && s.free_slots==m.free && s.cursor==m.cursor && s.too_long==m.too_long && s.searches==m.searches && s.refused==m.refused);}
        trace<<' '<<m.free<<' '<<m.cursor<<' '<<m.too_long<<' '<<m.searches<<' '<<m.refused<<'\n';
    }
    uint32_t alloc(uint32_t n) {
        const auto [code,first]=m.alloc(n);
        for(auto& p:a) {uint32_t out=123; CHECK(wombatvi_desc_allocate_v1(p.get(),n,&out)==code); CHECK(out==first);}
        trace<<"A "<<n<<' '<<code<<' '<<first; verify(); return first;
    }
    void release(uint64_t id,const std::vector<wd_range>& rs) {
        const auto [code,total]=m.release(id,rs);
        for(auto& p:a) {uint32_t out=123; CHECK(wombatvi_desc_release_many_v1(p.get(),id,rs.data(),static_cast<uint32_t>(rs.size()),&out)==code); CHECK(out==total);}
        trace<<"R "<<id<<' '<<rs.size(); for(auto r:rs) trace<<' '<<r.first<<' '<<r.count;
        trace<<' '<<code<<' '<<total; verify();
    }
};
void concurrent(uint32_t k) {
    constexpr uint32_t cap=4096, base=606783;
    auto a=create(base,cap,k);
    std::array<std::atomic<unsigned>,cap> owners{};
    std::vector<std::thread> ts;
    for(unsigned t=0;t<8;++t) ts.emplace_back([&,t] {
        for(unsigned j=0;j<10000;++j) {
            const uint32_t n=1+(j+t)%31;
            uint32_t first=0; CHECK(wombatvi_desc_allocate_v1(a.get(),n,&first)==WD_OK);
            CHECK(first>=base && first-base<=cap-n);
            for(uint32_t i=first-base;i<first-base+n;++i) CHECK(owners[i].exchange(t+1)==0);
            for(uint32_t i=first-base;i<first-base+n;++i) CHECK(owners[i].exchange(0)==t+1);
            const wd_range r{first,n}; uint32_t released=0;
            CHECK(wombatvi_desc_release_many_v1(a.get(),77,&r,1,&released)==WD_OK && released==n);
        }
    });
    for(auto& t:ts) t.join();
    CHECK(stats(a.get()).free_slots==cap);
    for(auto& o:owners) CHECK(o.load()==0);
}
int main(int argc,char** argv) {
    CHECK(argc==2); std::ofstream trace(argv[1]); CHECK(trace.good());
    wd_allocator* p=nullptr;
    CHECK(wombatvi_desc_create_v1(0,0,1,0,&p)==WD_INVALID && !p);
    CHECK(wombatvi_desc_create_v1(1,UINT32_MAX,1,0,&p)==WD_INVALID && !p);
    CHECK(wombatvi_desc_create_v1(1,0,1,4,&p)==WD_INVALID && !p);
    CHECK(wombatvi_desc_create_v1(1,0,1,0,nullptr)==WD_INVALID);
    { auto a=create(1,8,1); uint32_t n=9; CHECK(wombatvi_desc_allocate_v1(nullptr,1,&n)==WD_INVALID && n==UINT32_MAX); CHECK(wombatvi_desc_release_many_v1(a.get(),77,nullptr,1,&n)==WD_INVALID && n==0); }
    {Scenario s(100,5,trace); CHECK(s.alloc(2)==100); s.release(77,{{101,1}}); CHECK(s.alloc(3)==102); s.release(77,{{101,3}}); CHECK(s.alloc(1)==101); s.release(77,{{101,1}}); CHECK(s.alloc(3)==101);}
    {Scenario s(100,6,trace); CHECK(s.alloc(6)==100); s.release(77,{{100,1},{105,1}}); CHECK(s.alloc(2)==UINT32_MAX); const auto n=s.m.searches; CHECK(s.alloc(2)==UINT32_MAX && s.m.searches==n); s.release(77,{{100,1}}); CHECK(s.alloc(2)==UINT32_MAX && s.m.searches==n); s.release(77,{{101,1}}); CHECK(s.alloc(2)==100);}
    {Scenario s(606783,393216,trace); CHECK(s.alloc(393216)==606783); s.release(77,{{999998,1}}); CHECK(s.alloc(1)==999998); s.release(77,{{606783+100000,100000}}); CHECK(s.alloc(100000)==706783); s.release(78,{{606783,393216}}); s.release(77,{{606783,UINT32_MAX},{606783,393216}}); CHECK(s.m.free==393216);}
    std::mt19937 rng(20261204);
    uint64_t ops=0;
    for(uint32_t cap:{0u,1u,7u,63u,64u,65u,127u,129u,257u,1025u}) {
        Scenario s(606783,cap,trace);
        std::vector<wd_range> live;
        for(unsigned j=0;j<100000;++j,++ops) {
            if((rng()%100)<58 || live.empty()) {
                uint32_t n=rng()%34;
                if(j%257==0) n=cap;
                if(j%509==0) n=cap+1;
                const auto first=s.alloc(n);
                if(first!=UINT32_MAX) live.push_back({first,n});
            } else {
                const size_t i=rng()%live.size(); const auto r=live[i];
                if(j%17==0) s.release(78,{r});
                else {s.release(77,j%13==0?std::vector<wd_range>{r,r}:std::vector<wd_range>{r}); live[i]=live.back(); live.pop_back();}
            }
        }
        s.release(77,live); CHECK(s.m.free==cap);
    }
    trace.flush(); CHECK(trace.good()); trace.close(); CHECK(!trace.fail());
    for(uint32_t k=0;k<4;++k) {concurrent(k); auto a=create(606783,393216,k); auto s=stats(a.get()); std::cout<<"backend_requested="<<k<<" actual="<<s.backend<<" occupancy_bytes="<<s.occupancy_bytes<<'\n';}
    std::cout<<"DESC1 CHECK PASS randomized_operations="<<ops<<" variants=4 concurrent_pairs=320000\n";
}
