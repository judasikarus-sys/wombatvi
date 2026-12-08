// SPDX-License-Identifier: AGPL-3.0-or-later
#include "texture_scheduler.h"
#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <random>
#include <vector>
using Clock=std::chrono::steady_clock;
static void check(bool ok,const char* msg) { if(!ok){std::fprintf(stderr,"FAIL: %s\n",msg);std::exit(1);} }
static bool same(const fox_texture_result_v1&a,const fox_texture_result_v1&b){
    return a.transfer_limit==b.transfer_limit && a.local_limit==b.local_limit &&
        a.transfer_selected==b.transfer_selected && a.local_selected==b.local_selected && a.selected==b.selected;
}
struct Data {
    std::vector<int32_t> flags,age,demand,a,b;
    std::vector<int64_t> bytes,local;
    fox_texture_batch_v1 batch;
    explicit Data(int n):flags(n),age(n),demand(n),a(n),b(n),bytes(n),local(n),
        batch{n,flags.data(),age.data(),demand.data(),bytes.data(),local.data()} {
        std::mt19937 gen(14700+n);
        for(int i=0;i<n;++i){
            flags[i]=14|((gen()%4==0)?1:0);
            if(gen()%5==0) flags[i]&=~FOX_DIRTY;
            if(gen()%7==0) flags[i]&=~FOX_READY;
            if(gen()%9==0) flags[i]&=~FOX_SAFE;
            age[i]=gen()%500; demand[i]=gen()%1024;
            bytes[i]=4096*(1+gen()%512); local[i]=(gen()%3==0)?0:bytes[i];
        }
    }
};
static void compare(Data&d,const fox_texture_limits_v1&l){
    const auto n=d.batch.n;
    if(n){
        fox_texture_priority_ref(n,d.flags.data(),d.age.data(),d.demand.data(),d.bytes.data(),d.a.data());
        fox_texture_priority_f90(n,d.flags.data(),d.age.data(),d.demand.data(),d.bytes.data(),d.b.data());
        check(d.a==d.b,"score mismatch");
    }
    fox_texture_result_v1 a{},b{};
    check(!fox_texture_plan_v1(0,&d.batch,&l,d.a.data(),n,&a),"reference status");
    check(!fox_texture_plan_v1(1,&d.batch,&l,d.b.data(),n,&b),"Fortran status");
    check(same(a,b)&&std::equal(d.a.begin(),d.a.begin()+a.selected,d.b.begin()),"plan mismatch");
    for(int backend=0;backend<2;++backend){
        fox_texture_result_v1 partial{};
        check(!fox_texture_plan_partial_v1(backend,&d.batch,&l,d.b.data(),n,&partial),"partial status");
        check(same(a,partial)&&std::equal(d.a.begin(),d.a.begin()+a.selected,d.b.begin()),"partial mismatch");
        for(int filter=0;filter<2;++filter){
            int32_t strategy=-1,assembly=-1;
            fox_texture_result_v1 adaptive{};
            check(!fox_texture_plan_adaptive_v1(backend,filter,&d.batch,&l,d.b.data(),n,&adaptive,&strategy,&assembly),"adaptive status");
            check(same(a,adaptive)&&std::equal(d.a.begin(),d.a.begin()+a.selected,d.b.begin()),"adaptive mismatch");
            check(strategy==0 || strategy==1,"adaptive strategy");
            check(assembly==(filter && n>=8 && a.transfer_limit && fox_texture_asm_available_v1()),"ASM dispatch mismatch");
        }
    }
    int64_t u=0,m=0; std::vector<bool> seen(n); bool background=false;
    for(int j=0;j<a.selected;++j){
        int i=d.a[j]; check(i>=0&&i<n&&!seen[i],"duplicate or invalid index"); seen[i]=true;
        check((d.flags[i]&14)==14 && d.bytes[i]>0,"ineligible item");
        check(!background || !(d.flags[i]&1),"visible ordering");
        background|=!(d.flags[i]&1); u+=d.bytes[i];m+=d.local[i];
    }
    check(u==a.transfer_selected&&m==a.local_selected&&u<=a.transfer_limit&&m<=a.local_limit,"budget violation");
}
static void test_filter(){
    std::mt19937_64 gen(12345);
    const bool avx2=fox_texture_asm_available_v1()!=0;
    for(int trial=0;trial<3000;++trial){
        const int n=trial<65?trial:gen()%4097;
        std::vector<int32_t> score(n+1),a(n+2,-99),b(n+2,-99);
        std::vector<int64_t> bytes(n+1),local(n+1);
        const int64_t budget[2]={trial%5==0?INT64_MAX:static_cast<int64_t>(gen()%100000),
                                 trial%7==0?0:static_cast<int64_t>(gen()%100000)};
        for(int i=1;i<=n;++i){
            score[i]=trial%11==0?0:static_cast<int32_t>(gen()%5)-1;
            bytes[i]=trial%13==0?budget[0]:static_cast<int64_t>(gen()%200000);
            local[i]=trial%17==0?budget[1]:static_cast<int64_t>(gen()%200000);
        }
        int count=fox_texture_filter_scalar(n,score.data()+1,bytes.data()+1,local.data()+1,budget,a.data()+1);
        if(avx2){
            int other=fox_texture_filter_avx2(n,score.data()+1,bytes.data()+1,local.data()+1,budget,b.data()+1);
            check(count==other && a==b,"AVX2 filter mismatch or overwrite");
        }
        check(a.front()==-99 && a.back()==-99,"filter bounds");
    }
    std::printf("K4_TEST filter 3000 cases PASS AVX2=%d (0 means scalar only)\n",avx2);
}
int main(){
    test_filter();
    constexpr int64_t MiB=1024*1024, GiB=1024*MiB;
    const fox_texture_limits_v1 limits{11*GiB,9*GiB,512*MiB,256*MiB,96*MiB,64*MiB};
    Data zero(0); compare(zero,limits);
    Data edge(8);
    for(int i=0;i<8;++i){edge.flags[i]=14;edge.age[i]=0;edge.demand[i]=0;edge.bytes[i]=4096;edge.local[i]=4096;}
    edge.flags[3]|=1; edge.flags[4]&=~FOX_SAFE;edge.flags[5]&=~FOX_DIRTY;
    edge.flags[6]&=~FOX_READY;edge.local[7]=0;
    compare(edge,{8192,0,0,0,8192,8192});
    check(edge.a[0]==3&&edge.a[1]==0,"visible and stable tie break");
    compare(edge,{8192,8192,0,0,8192,8192});
    check(edge.a[0]==7,"resident update under zero local room");
    compare(edge,{8192,0,0,0,0,8192});
    edge.age[0]=INT32_MAX;edge.demand[1]=INT32_MIN;edge.bytes[2]=INT64_MAX;edge.local[2]=INT64_MAX;
    compare(edge,{INT64_MAX,INT64_MAX,INT64_MAX,INT64_MAX,INT64_MAX,8192});
    fox_texture_result_v1 r{}; edge.bytes[0]=-1;
    check(fox_texture_plan_v1(1,&edge.batch,&limits,edge.a.data(),8,&r)==1,"negative input rejected");
    std::puts("K2_TEST edge cases PASS");
    std::mt19937 gen(20261203);
    for (int trial=0;trial<1000;++trial){
        Data d(gen()%4097);
        for(int i=0;i<d.batch.n;++i){
            if(trial%3==0){d.age[i]=0;d.demand[i]=0;}
            if(trial%5==0)d.bytes[i]=1+gen()%8192;
            if(trial%7==0)d.local[i]=0;
        }
        int64_t cap=(trial%4==0)?INT64_MAX:4096LL*(gen()%65536);
        int64_t room=(trial%6==0)?0:4096LL*(gen()%65536);
        compare(d,{room,0,0,0,cap,cap});
    }
    std::puts("K4_TEST 1000 randomized budget and order comparisons PASS");
    volatile int32_t sink=0;
    for(int n:{256,1024,4096,16384,65536}){
        Data d(n);
        for(int scenario=0;scenario<3;++scenario){
            auto l=limits;
            if(scenario==1) l.local_used=l.local_budget;
            if(scenario==2) { l.staging_free=INT64_MAX; l.transfer_cap=INT64_MAX; l.local_budget=INT64_MAX; l.local_used=0; }
            compare(d,l);
            for(int rep=0;rep<5;++rep){
                for(int j=0;j<6;++j){
                    const int variant=(rep+j)%6;
                    const int backend=variant<4?variant%2:1;
                    const int strategy=variant<2?0:variant<4?1:2;
                    const int filter=variant==5?1:0;
                    const auto planner=strategy==1?fox_texture_plan_partial_v1:fox_texture_plan_v1;
                    int32_t used=strategy,assembly=0;
                    const int runs=std::max(20,200000/n);
                    auto start=Clock::now();
                    for(int i=0;i<runs;++i){
                        const int status=strategy==2?fox_texture_plan_adaptive_v1(backend,filter,&d.batch,&l,d.a.data(),n,&r,&used,&assembly):planner(backend,&d.batch,&l,d.a.data(),n,&r);
                        check(!status,"timed plan status");sink=r.selected;
                    }
                    auto ns=std::chrono::duration<double,std::nano>(Clock::now()-start).count()/runs;
                    std::printf("K4_BENCH %d %s %s %s %d plan_ns=%.2f selected=%d transfer_bytes=%lld local_bytes=%lld strategy=%s asm=%d\n",
                        n,scenario==0?"NORMAL":scenario==1?"PRESSURE":"UNLIMITED",backend?"FORTRAN":"CPP",variant==5?"AUTO_AVX2":variant==4?"AUTO_SCALAR":strategy==1?"PARTIAL":"FULL",rep+1,ns,r.selected,(long long)r.transfer_selected,(long long)r.local_selected,used?"PARTIAL":"FULL",assembly);
                }
            }
        }
    }
    for(int n:{256,1024,4096,16384,65536}){
        Data d(n);
        fox_texture_priority_f90(n,d.flags.data(),d.age.data(),d.demand.data(),d.bytes.data(),d.a.data());
        int64_t budget[2]={64*MiB,128*MiB};
        for(int rep=0;rep<5;++rep) for(int j=0;j<2;++j){
            const bool avx=(rep+j)%2;
            if(avx && !fox_texture_asm_available_v1()) continue;
            auto fn=avx?fox_texture_filter_avx2:fox_texture_filter_scalar;
            const int runs=std::max(100,1000000/n);
            auto start=Clock::now();
            for(int i=0;i<runs;++i) sink=fn(n,d.a.data(),d.bytes.data(),d.local.data(),budget,d.b.data());
            auto ns=std::chrono::duration<double,std::nano>(Clock::now()-start).count()/runs;
            std::printf("K4_FILTER %d %s %d filter_ns=%.2f eligible=%d\n",n,avx?"AVX2":"SCALAR",rep+1,ns,sink);
        }
    }
    std::printf("K4_TEST all comparisons PASS sink=%d\n",sink);
}
