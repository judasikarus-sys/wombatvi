// SPDX-License-Identifier: GPL-3.0-or-later
#include "descriptor_allocator.h"
#include <algorithm>
#include <bit>
#include <cstddef>
#include <immintrin.h>
#include <limits>
#include <mutex>
#include <vector>

namespace {
constexpr uint32_t none = UINT32_MAX;
using U = uint64_t;
using Scan = size_t (*)(const U*, size_t, U);
// Return the first word unequal to value, or n. Never read past n.
size_t scan_scalar(const U* p, size_t n, U value) {
    size_t i=0;
    while(i<n && p[i]==value) ++i;
    return i;
}
__attribute__((target("avx2"))) size_t scan_intrinsics(const U* p, size_t n, U value) {
    const auto v=_mm256_set1_epi64x(std::bit_cast<int64_t>(value));
    size_t i=0;
    for(; n-i>=4; i+=4) {
        const auto x=_mm256_loadu_si256(reinterpret_cast<const __m256i*>(p+i));
        const unsigned m=static_cast<unsigned>(_mm256_movemask_pd(_mm256_castsi256_pd(_mm256_cmpeq_epi64(x,v))));
        if(m!=15) return i+std::countr_zero((~m)&15u);
    }
    return i+scan_scalar(p+i,n-i,value);
}
extern "C" size_t wombatvi_desc_scan_amd64(const U*,size_t,U);
U low(unsigned n) { return n==64 ? ~U{0} : (U{1}<<n)-1; }
}
struct wd_allocator {
    uint64_t id;
    uint32_t base, cap, backend, free, cursor=0, too_long=none;
    uint64_t searches=0, refused=0;
    std::mutex lock;
    std::vector<uint8_t> bytes;
    std::vector<U> words;
    Scan scan=scan_scalar;
    wd_allocator(uint64_t i,uint32_t b,uint32_t c,uint32_t k):id(i),base(b),cap(c),backend(k),free(c) {
        if(k>=WD_INTRINSICS && !__builtin_cpu_supports("avx2")) backend=WD_PACKED;
        if(backend==WD_BYTE) bytes.resize(c);
        else words.resize((static_cast<size_t>(c)+63)/64);
        if(backend==WD_INTRINSICS) scan=scan_intrinsics;
        if(backend==WD_AMD64) scan=wombatvi_desc_scan_amd64;
    }
    // First matching bit in [start,end), or end. A masked first word, whole
    // interior words and a masked-by-result final word; no padding can escape.
    uint32_t next_bit(uint32_t start,uint32_t end,bool occupied) const {
        if(start>=end) return end;
        size_t w=start/64u;
        const size_t last=(static_cast<size_t>(end)-1)/64;
        const U invert=occupied?0:~U{0};
        U bits=(words[w]^invert)&(~U{0}<<(start%64u));
        if(!bits) {
            ++w;
            if(w>last) return end;
            // Short scans avoid AVX2 call overhead on common adjacent runs.
            if((words[w]^invert)==0) w+=scan(words.data()+w,last-w+1,invert);
            if(w>last) return end;
            bits=words[w]^invert;
        }
        const auto pos=w*64+std::countr_zero(bits);
        return pos<end?static_cast<uint32_t>(pos):end;
    }
    uint32_t find_slice(uint32_t begin,uint32_t end,uint32_t n) const {
        if(n>end-begin) return none;
        if(backend==WD_BYTE) {
            // Port of inherited find_in_slice: skip through last occupied byte.
            for(uint32_t i=begin;i<=end-n;) {
                uint32_t j=n;
                while(j && !bytes[i+j-1]) --j;
                if(!j) return i;
                i+=j;
            }
            return none;
        }
        uint32_t i=begin;
        while(i<=end-n) {
            i=next_bit(i,end,false);
            if(i>end-n) break;
            if(n==1) return i;
            const auto occupied=next_bit(i,i+n,true);
            if(occupied==i+n) return i;
            i=occupied+1;
        }
        return none;
    }
    uint32_t find(uint32_t n) const {
        auto i=find_slice(cursor,cap,n);
        if(i!=none) return i;
        const auto end=static_cast<uint32_t>(std::min<uint64_t>(cap,uint64_t(cursor)+n-1));
        return find_slice(0,end,n);
    }
    // Returns actual occupied bits cleared; duplicate releases do not inflate free.
    uint32_t change(uint32_t at,uint32_t end,bool take) {
        uint32_t cleared=0;
        if(backend==WD_BYTE) {
            for(;at<end;++at) { if(!take) cleared+=bytes[at]; bytes[at]=take; }
        } else {
            while(at<end) {
                const unsigned shift=at%64u;
                const unsigned n=std::min<uint32_t>(64u-shift,end-at);
                const U mask=low(n)<<shift;
                auto& w=words[at/64u];
                if(take) w|=mask;
                else { cleared+=std::popcount(w&mask); w&=~mask; }
                at+=n;
            }
        }
        return cleared;
    }
};
static_assert(sizeof(wd_range)==8 && sizeof(wd_stats)==48 && sizeof(wd_alloc_result)==8);
extern "C" int32_t wombatvi_desc_create_v1(uint64_t id,uint32_t base,uint32_t capacity,uint32_t backend,wd_allocator** out) {
    if(!out) return WD_INVALID;
    *out=nullptr;
    // UINT32_MAX is the no-result sentinel; keep the end exclusive representable.
    if(!id || backend>WD_AMD64 || uint64_t(base)+capacity>UINT32_MAX) return WD_INVALID;
    try { *out=new wd_allocator(id,base,capacity,backend); return WD_OK; }
    catch(...) { return WD_ERROR; }
}
extern "C" int32_t wombatvi_desc_matches_v1(const wd_allocator* a,uint64_t id,uint32_t base,uint32_t capacity) {
    return a && a->id==id && a->base==base && a->cap==capacity ? WD_OK : WD_INVALID;
}
extern "C" void wombatvi_desc_destroy_v1(wd_allocator* a) { delete a; }
namespace {
int32_t allocate_locked(wd_allocator* a, uint32_t n, uint32_t* first) {
    *first=none;
    if(!n || n>a->cap) return WD_INVALID;
    if(n>a->free || n>=a->too_long) { ++a->refused; return WD_NO_SPACE; }
    ++a->searches;
    const auto at=a->find(n);
    if(at==none) { a->too_long=std::min(a->too_long,n); ++a->refused; return WD_NO_SPACE; }
    a->change(at,at+n,true);
    a->free-=n;
    a->cursor=(at+n==a->cap)?0:at+n;
    *first=a->base+at;
    return WD_OK;
}
}
extern "C" int32_t wombatvi_desc_allocate_v1(wd_allocator* a, uint32_t n, uint32_t* first) {
    if(!first) return WD_INVALID;
    *first=none;
    if(!a || !n || n>a->cap) return WD_INVALID;
    try {
        std::lock_guard g(a->lock);
        return allocate_locked(a,n,first);
    } catch(...) { return WD_ERROR; }
}
extern "C" int32_t wombatvi_desc_allocate_many_v1(wd_allocator* a, const uint32_t* sizes,
    uint32_t count, wd_alloc_result* results) {
    if(!a || (count && (!sizes || !results))) return WD_INVALID;
    if(!count) return WD_OK;
    try {
        std::lock_guard g(a->lock);
        for(uint32_t i=0;i<count;++i) {
            results[i].status=allocate_locked(a,sizes[i],&results[i].first);
        }
        return WD_OK;
    } catch(...) { return WD_ERROR; }
}
extern "C" int32_t wombatvi_desc_release_many_v1(wd_allocator* a,uint64_t id,const wd_range* ranges,uint32_t count,uint32_t* released) {
    if(!released) return WD_INVALID;
    *released=0;
    if(!a || (count && !ranges)) return WD_INVALID;
    if(id!=a->id) return WD_WRONG_HEAP;
    try {
        std::lock_guard g(a->lock);
        for(uint32_t j=0;j<count;++j) {
            const auto r=ranges[j];
            if(r.first<a->base) continue;
            const auto at=r.first-a->base;
            if(at>=a->cap) continue;
            const auto end=at+std::min(r.count,a->cap-at);
            *released+=a->change(at,end,false);
        }
        if(*released) { a->free+=*released; a->too_long=none; }
        return WD_OK;
    } catch(...) { return WD_ERROR; }
}
extern "C" int32_t wombatvi_desc_stats_v1(wd_allocator* a,wd_stats* out) {
    if(!a || !out) return WD_INVALID;
    try {
        std::lock_guard g(a->lock);
        *out={a->cap,a->free,a->cursor,a->too_long,a->backend,0,
              a->bytes.size()+a->words.size()*sizeof(U),a->searches,a->refused};
        return WD_OK;
    } catch(...) { return WD_ERROR; }
}
