// SPDX-License-Identifier: AGPL-3.0-or-later
#include "native_kernels.h"
#include <algorithm>
#include <array>
#include <cstdio>
#include <cstdlib>
#include <random>
#include <vector>
#include <cstring>
static void check(bool yes,const char*m){if(!yes){std::fprintf(stderr,"FAIL %s\n",m);std::exit(1);}}
int main(){
    std::mt19937_64 g(20261208);
    check(wb_native_abi()==1,"ABI");
    for(int t=0;t<12000;++t){
        size_t n=t<130?size_t(t)*4:(g()%4097)*4;
        std::vector<uint8_t>a(n+1),b(n+1);
        for(size_t i=0;i<n;++i)a[i+1]=b[i+1]=uint8_t(g());
        for(size_t i=0;i<n;i+=4)if(t%4==0||(t%4!=1&&g()%7==0))b[i+1]^=1;
        std::vector<wb_run> want,got(n/4);
        for(size_t i=0;i<n;i+=4)if(std::memcmp(a.data()+1+i,b.data()+1+i,4)){
            if(!want.empty()&&want.back().offset+want.back().bytes==i)want.back().bytes+=4;
            else want.push_back({i,4});
        }
        for(int backend:{0,1}){
            size_t count=0;check(wb_copy_runs(backend,a.data()+1,b.data()+1,n,got.data(),got.size(),&count)==0,"copy status");
            check(count==want.size(),"copy count");for(size_t i=0;i<count;++i)check(got[i].offset==want[i].offset&&got[i].bytes==want[i].bytes,"copy run");
            auto rebuilt=a;for(size_t i=0;i<count;++i)std::memcpy(rebuilt.data()+1+got[i].offset,b.data()+1+got[i].offset,got[i].bytes);check(rebuilt==b,"copy reconstruction");
        }
        std::array<uint64_t,16>parts{},ref{};for(auto&v:parts)v=g();ref=parts;
        uint16_t mask=uint16_t(g());uint64_t gen=g();if(t%3==0)gen=0;if(t%3==1)gen=UINT64_MAX;
        wb_watch_note_parts(parts.data(),mask,gen);for(int i=0;i<16;++i)if(mask&(1u<<i))ref[i]=gen;check(parts==ref,"watch update");
        uint64_t taken=t%4==0?gen:t%4==1?UINT64_MAX:t%4==2?0:g();uint16_t expected=0;for(int i=0;i<16;++i)if(ref[i]>taken)expected|=uint16_t(1u<<i);
        for(int backend:{0,1})check(wb_watch_parts_since(backend,parts.data(),taken)==expected,"watch unsigned strict generation");
    }
    size_t count=99;check(wb_copy_runs(1,nullptr,nullptr,4,nullptr,0,&count)==1&&count==0,"bad capacity");check(wb_copy_runs(1,nullptr,nullptr,0,nullptr,0,&count)==0,"empty");
    for(int t=0;t<1000;++t){
        int n=t<16?t:int(g()%4097);std::vector<int32_t> flags(n),masked(n),age(n),demand(n),a(n),b(n);std::vector<int64_t>bytes(n),local(n);std::vector<wb_texture_stamp>e(n),o(n);
        for(int i=0;i<n;++i){flags[i]=int32_t(g()%16);age[i]=int32_t(g()%100000)-100;demand[i]=int32_t(g()%100000)-100;bytes[i]=int64_t(g()%1048577);local[i]=i%3?bytes[i]:0;e[i]={g(),g()};o[i]=e[i];if(i%5==0)++o[i].generation;if(i%7==0)++o[i].lifetime;masked[i]=(e[i].generation==o[i].generation&&e[i].lifetime==o[i].lifetime)?flags[i]:0;}
        fox_texture_batch_v1 batch{n,flags.data(),age.data(),demand.data(),bytes.data(),local.data()}, ref=batch;ref.flags=masked.data();
        fox_texture_limits_v1 l{int64_t(g()%100000000),0,0,0,int64_t(g()%100000000),int64_t(g()%100000000)};
        if(t%9==0)l.local_used=l.local_budget;if(t%11==0)l.transfer_cap=0;
        fox_texture_result_v1 x{},y{};int32_t strategy=-1,asm_used=-1;
        check(!fox_texture_plan_v1(FOX_REFERENCE,&ref,&l,a.data(),n,&x),"texture reference");check(!wb_texture_plan_stamped(&batch,&l,e.data(),o.data(),b.data(),n,&y,&strategy,&asm_used),"texture native");
        check(x.selected==y.selected&&x.transfer_limit==y.transfer_limit&&x.local_limit==y.local_limit&&x.transfer_selected==y.transfer_selected&&x.local_selected==y.local_selected,"texture totals");check(std::equal(a.begin(),a.begin()+x.selected,b.begin()),"texture selection/order");
        for(int j=0;j<y.selected;++j){int i=b[j];check(i>=0&&i<n&&e[i].lifetime==o[i].lifetime&&e[i].generation==o[i].generation,"stale texture selected");}
    }
    std::printf("PASS copy 12000, watch 12000, texture 1000 randomized cases; AVX2=%d\n",wb_native_avx2());
}
