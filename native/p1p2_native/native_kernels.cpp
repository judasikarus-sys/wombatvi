// SPDX-License-Identifier: AGPL-3.0-or-later
#include "native_kernels.h"
#include <cstring>
#include <limits>
#include <bit>
#include <immintrin.h>
#if !defined(__x86_64__) || !(defined(__GNUC__) || defined(__clang__))
#error This build targets GNU/Clang x86-64; do not enable global AVX2.
#endif
extern "C" uint32_t wb_native_abi(){return WB_ABI_VERSION;}
extern "C" int wb_native_avx2(){static const bool ok=[](){__builtin_cpu_init();return __builtin_cpu_supports("avx2")!=0;}();return ok;}
extern "C" uint64_t wb_diff64_asm(const uint8_t*,const uint8_t*);
extern "C" uint16_t wb_parts_asm(const uint64_t*,uint64_t);
static uint64_t diff_scalar(const uint8_t*a,const uint8_t*b,size_t n){
    uint64_t m=0; for(size_t i=0;i<n;++i) if(std::memcmp(a+4*i,b+4*i,4)!=0) m|=uint64_t(1)<<i; return m;
}
extern "C" int wb_copy_runs(int backend,const uint8_t*a,const uint8_t*b,size_t len,wb_run*out,size_t capacity,size_t*count){
    if(!count) return 1; *count=0;
    if((backend!=0&&backend!=1)||len%4||capacity<len/4||(len&&(!a||!b||!out)))return 1;
    const bool avx=backend==1&&wb_native_avx2();
    for(size_t at=0;at<len;){
        const size_t n=(len-at>=256)?64:(len-at)/4;
        uint64_t m=avx&&n==64?wb_diff64_asm(a+at,b+at):diff_scalar(a+at,b+at,n);
        while(m){
            const unsigned first=std::countr_zero(m), run=std::countr_one(m>>first);
            const size_t start=at+4*first, bytes=4*run;
            if(*count&&out[*count-1].offset+out[*count-1].bytes==start)out[*count-1].bytes+=bytes;
            else out[(*count)++]={start,bytes};
            if(first+run==64)break;
            m&=UINT64_MAX<<(first+run);
        }
        at+=4*n;
    }
    return 0;
}
extern "C" uint16_t wb_watch_parts_since(int backend,const uint64_t*p,uint64_t taken){
    if(backend==1&&wb_native_avx2())return wb_parts_asm(p,taken);
    uint16_t mask=0;for(unsigned i=0;i<16;++i)if(p[i]>taken)mask|=uint16_t(1u<<i);return mask;
}
extern "C" void wb_watch_note_parts(uint64_t*p,uint16_t mask,uint64_t g){for(unsigned i=0;i<16;++i)if(mask&(1u<<i))p[i]=g;}
extern "C" int wb_texture_valid_flags(size_t n,const int32_t*f,const wb_texture_stamp*e,const wb_texture_stamp*o,int32_t*out){
    if(n&&(!f||!e||!o||!out))return 1;
    for(size_t i=0;i<n;++i)out[i]=(e[i].lifetime==o[i].lifetime&&e[i].generation==o[i].generation)?f[i]:0;
    return 0;
}
#include <vector>
extern "C" int wb_texture_plan_stamped(const fox_texture_batch_v1*b,const fox_texture_limits_v1*l,const wb_texture_stamp*e,const wb_texture_stamp*o,int32_t*out,int32_t cap,fox_texture_result_v1*r,int32_t*strategy,int32_t*asm_used){
    if(strategy)*strategy=0;if(asm_used)*asm_used=0;
    if(!r)return 1;*r={};
    if(!b||!l||b->n<0||b->n>1048576||cap<b->n)return 1;
    if(b->n&&(!e||!o||!b->flags||!out))return 1;
    try {
        thread_local std::vector<int32_t> flags;
        flags.resize(b->n);
        if(wb_texture_valid_flags(b->n,b->flags,e,o,flags.data()))return 1;
        auto batch=*b;batch.flags=flags.data();
        return fox_texture_plan_adaptive_v1(FOX_FORTRAN,1,&batch,l,out,cap,r,strategy,asm_used);
    } catch (...) { *r={}; return 2; }
}
