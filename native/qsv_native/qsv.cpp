// SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code)
#include "qsv.h"
#include <algorithm>
#include <limits>
static constexpr uint64_t mib=1ull<<20, gib=1ull<<30;
static uint64_t add(uint64_t a,uint64_t b) { return b>UINT64_MAX-a?UINT64_MAX:a+b; }
extern "C" qsv_choice qsv_queue_choose_v1(const qsv_head* h,size_t n,uint32_t forces,uint32_t present) {
    if(!h || !n) return {};
    bool folded=false;
    for(size_t i=0;i<n;++i) {
        folded |= h[i].folded!=0;
        if(h[i].has_wait ? h[i].met!=0 : (!h[i].present || h[i].number==h[0].number || !forces)) return {i,1,0};
    }
    if(!folded && forces && present) return {0,1,1};
    return {};
}
extern "C" qsv_wait qsv_sync_reduce_v1(const qsv_dep* d,size_t n,uint32_t engine,uint64_t finished,uint64_t already) {
    qsv_wait r{};
    if(!d || engine>1) return r;
    uint64_t best=already;
    for(size_t i=0;i<n;++i) if(d[i].engine==1-engine && d[i].number>finished && d[i].value>best) {
        best=d[i].value; r={best,1,d[i].why};
    }
    return r;
}
extern "C" qsv_room qsv_vram_room_v1(qsv_vram x) {
    const auto floor=x.has_budget?std::min(2*gib,x.budget/4):2*gib;
    const auto weighed=add(add(x.used-std::min(x.used,x.blocks),x.buffers),x.targets);
    const auto headroom=x.has_budget?x.budget-std::min(x.budget,x.used):0;
    if(x.has_limit) return {weighed,headroom,x.filled<x.explicit_limit,0};
    if(x.filled<floor) return {weighed,headroom,1,1};
    if(!x.has_budget) return {weighed,0,x.filled<4*gib,2};
    if(weighed<x.line && x.room_real && (x.used>x.budget || headroom<256*mib)) return {weighed,headroom,0,4};
    return {weighed,headroom,weighed<x.line,3};
}
