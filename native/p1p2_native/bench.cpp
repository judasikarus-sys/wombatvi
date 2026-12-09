// SPDX-License-Identifier: AGPL-3.0-or-later
#include "native_kernels.h"
#include <chrono>
#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <vector>
#include <random>
#include <array>
#include <cstring>
using Clock=std::chrono::steady_clock;
int main(){
    std::mt19937_64 g(27);uint64_t sink=0;
    for(size_t n:{4096,65536,1048576})for(int density:{0,1,10,100}){
        std::vector<uint8_t>a(n),b(n);for(auto&v:a)v=uint8_t(g());b=a;
        for(size_t i=0;i<n;i+=4)if(g()%100<unsigned(density))b[i]^=1;
        std::vector<wb_run>out(n/4);size_t count=0;int loops=int(16*1024*1024/n);
        for(int rep=0;rep<3;++rep)for(int j=0;j<2;++j){int mode=(rep+j)%2;auto start=Clock::now();for(int i=0;i<loops;++i){if(wb_copy_runs(mode,a.data(),b.data(),n,out.data(),out.size(),&count))return 1;sink+=count;}
            double ns=std::chrono::duration<double,std::nano>(Clock::now()-start).count()/loops;
            std::printf("COPY bytes=%zu density=%d backend=%s rep=%d ns=%.2f runs=%zu\n",n,density,mode?(wb_native_avx2()?"ASM":"FALLBACK"):"SCALAR",rep,ns,count);}
    }
    std::vector<std::array<uint64_t,16>>p(8192);for(auto&arr:p)for(auto&v:arr)v=g();
    for(int rep=0;rep<5;++rep)for(int j=0;j<2;++j){int mode=(rep+j)%2;auto start=Clock::now();for(int k=0;k<128;++k)for(size_t i=0;i<p.size();++i)sink+=wb_watch_parts_since(mode,p[i].data(),UINT64_MAX/2+k);
        double ns=std::chrono::duration<double,std::nano>(Clock::now()-start).count()/(128*p.size());std::printf("WATCH backend=%s rep=%d ns=%.2f\n",mode?(wb_native_avx2()?"ASM":"FALLBACK"):"SCALAR",rep,ns);}
    for(int n:{256,1024,4096,16384}){
        std::vector<int32_t> f(n),masked(n),age(n),demand(n),out(n);std::vector<int64_t> bytes(n),local(n);std::vector<wb_texture_stamp> e(n),o(n);
        for(int i=0;i<n;++i){f[i]=14|int(g()%2);age[i]=int(g()%1024);demand[i]=int(g()%1024);bytes[i]=4096*(1+g()%512);local[i]=i%3?bytes[i]:0;e[i]={g(),g()};o[i]=e[i];if(i%7==0)++o[i].generation;masked[i]=e[i].generation==o[i].generation?f[i]:0;}
        fox_texture_batch_v1 b{n,f.data(),age.data(),demand.data(),bytes.data(),local.data()},r=b;r.flags=masked.data();fox_texture_limits_v1 l{128LL<<20,0,0,0,16LL<<20,16LL<<20};fox_texture_result_v1 result{};
        for(int rep=0;rep<3;++rep)for(int j=0;j<2;++j){int mode=(rep+j)%2;int loops=std::max(16,65536/n);auto start=Clock::now();for(int k=0;k<loops;++k){int rc=mode?wb_texture_plan_stamped(&b,&l,e.data(),o.data(),out.data(),n,&result,nullptr,nullptr):fox_texture_plan_v1(0,&r,&l,out.data(),n,&result);if(rc)return 1;sink+=result.selected;}
            auto ns=std::chrono::duration<double,std::nano>(Clock::now()-start).count()/loops;std::printf("TEXTURE n=%d backend=%s rep=%d ns=%.2f selected=%d\n",n,mode?"STAMPED_FORTRAN_AUTO":"PREMASKED_CPP_FULL",rep,ns,result.selected);}
    }
    std::printf("sink=%llu\n",(unsigned long long)sink);
}
