// SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code)
#include "qsv.h"
#include <chrono>
#include <iostream>
#include <vector>
#include <random>
int main(){std::mt19937_64 rng(12);uint64_t sum=0; constexpr int reps=200000; using clock=std::chrono::steady_clock;
for(size_t n:{8,32,64,256}){std::vector<qsv_head> h(n);std::vector<qsv_dep> d(n);for(size_t i=0;i<n;++i){h[i]={i,1,0,0,0};d[i]={i+1,rng()%1000,uint32_t(i%2),uint32_t(i%7)};}h.back().met=1;
auto a=clock::now();for(int i=0;i<reps;++i){h.back().met=i%2;sum+=qsv_queue_choose_v1(h.data(),n,1,1).index;}auto b=clock::now();for(int i=0;i<reps;++i)sum+=qsv_sync_reduce_v1(d.data(),n,0,i%32,i%100).value;auto c=clock::now();std::cout<<"heads/deps="<<n<<" queue_ns="<<std::chrono::duration<double,std::nano>(b-a).count()/reps<<" sync_ns="<<std::chrono::duration<double,std::nano>(c-b).count()/reps<<'\n';}
qsv_vram v{3ull<<30,12ull<<30,10ull<<30,1ull<<30,0,0,11ull<<30,0,1,0,1};auto a=clock::now();for(int i=0;i<reps;++i){v.used=(9ull<<30)+uint64_t(i)*8192;sum+=qsv_vram_room_v1(v).admit;}auto b=clock::now();std::cout<<"vram_ns="<<std::chrono::duration<double,std::nano>(b-a).count()/reps<<" checksum="<<sum<<'\n';}
