// SPDX-License-Identifier: AGPL-3.0-or-later
#include "texture_scheduler.h"
#include <algorithm>
#include <array>
#include <vector>
#include <new>
#include <limits>

extern "C" void fox_texture_priority_ref(int32_t n, const int32_t *flags,
    const int32_t *age, const int32_t *demand, const int64_t *bytes, int32_t *score) {
    for (int32_t i=0;i<n;++i) {
        const int32_t a=std::clamp(age[i],0,65535);
        const int32_t d=std::clamp(demand[i],0,65535);
        const int32_t cost=static_cast<int32_t>(std::min<int64_t>(bytes[i]>>12,65535));
        const int32_t p=a*16+d*4+65535-cost+((flags[i]&FOX_VISIBLE)?2000000:0);
        score[i]=((flags[i]&14)==14 && bytes[i]>0)?p:-1;
    }
}
extern "C" int32_t fox_texture_asm_available_v1(void) {
#if defined(__x86_64__) && (defined(__GNUC__) || defined(__clang__))
    static const bool available = [] { __builtin_cpu_init(); return __builtin_cpu_supports("avx2") != 0; }();
    return available ? 1 : 0;
#else
    return 0;
#endif
}
extern "C" int32_t fox_texture_filter_scalar(int32_t n, const int32_t *score,
    const int64_t *bytes, const int64_t *local, const int64_t *budget, int32_t *out) {
    int32_t count=0;
    for (int32_t i=0;i<n;++i)
        if (score[i]>=0 && bytes[i]<=budget[0] && local[i]<=budget[1]) out[count++]=i;
    return count;
}
static uint64_t add_sat(uint64_t a, uint64_t b) {
    return b>UINT64_MAX-a?UINT64_MAX:a+b;
}
static bool choose_partial(const std::vector<int32_t>& rank, const fox_texture_batch_v1 *b,
                           const int64_t *budget) {
    // Small queues favor full sort. Estimate how much of the eligible queue
    // can fit. Exact sums avoid a biased sample. No effect on correctness.
    if (rank.size()<=512) return false;
    uint64_t transfer=0,local=0;
    for (int32_t i:rank) {
        transfer=add_sat(transfer,static_cast<uint64_t>(b->upload_bytes[i]));
        local=add_sat(local,static_cast<uint64_t>(b->new_local_bytes[i]));
    }
    return static_cast<uint64_t>(budget[0])<transfer/2 ||
           static_cast<uint64_t>(budget[1])<local/2;
}
static int32_t plan(int32_t strategy, int32_t filter, int32_t backend, const fox_texture_batch_v1 *b,
    const fox_texture_limits_v1 *l, int32_t *out, int32_t capacity, fox_texture_result_v1 *r,
    int32_t *strategy_used=nullptr, int32_t *asm_used=nullptr) {
    if (strategy_used) *strategy_used=0;
    if (asm_used) *asm_used=0;
    if (!r) return 1;
    *r={};
    if (!b || !l || b->n<0 || b->n>1048576 || capacity<b->n ||
        (backend!=FOX_REFERENCE && backend!=FOX_FORTRAN) ||
        (filter!=0 && filter!=1)) return 1;
    const int32_t n=b->n;
    if (n && (!out || !b->flags || !b->age || !b->demand || !b->upload_bytes || !b->new_local_bytes)) return 1;
    const std::array<int64_t,6> limits={l->local_budget,l->local_used,l->reserve,
        l->pending_local,l->staging_free,l->transfer_cap};
    for (auto v:limits) if (v<0) return 1;
    for (int32_t i=0;i<n;++i) if (b->upload_bytes[i]<0 || b->new_local_bytes[i]<0) return 1;
    int64_t budget[2]{};
    if (backend==FOX_FORTRAN) fox_texture_budget_f90(limits.data(),budget);
    else {
        int64_t room=limits[0];
        for (int i=1;i<=3;++i) room=std::max<int64_t>(0,room-limits[i]);
        budget[0]=std::min(limits[4],limits[5]); budget[1]=room;
    }
    r->transfer_limit=budget[0]; r->local_limit=budget[1];
    if (!n || !budget[0]) return 0;
    try {
        // Reuse scratch across calls. No concurrent sharing between threads.
        struct Scratch { std::vector<int32_t> score, rank; };
        thread_local Scratch s;
        s.score.resize(n); s.rank.clear(); s.rank.reserve(n);
        const auto score=backend==FOX_FORTRAN?fox_texture_priority_f90:fox_texture_priority_ref;
        score(n,b->flags,b->age,b->demand,b->upload_bytes,s.score.data());
        const auto fits=[&](int32_t i){
            return b->upload_bytes[i]<=budget[0]-r->transfer_selected &&
                   b->new_local_bytes[i]<=budget[1]-r->local_selected;
        };
        bool partial=strategy==1;
        if (strategy==2) {
            s.rank.resize(n);
            const bool use_asm=filter==1 && n>=8 && fox_texture_asm_available_v1();
            const auto fn=use_asm?fox_texture_filter_avx2:fox_texture_filter_scalar;
            const int32_t count=fn(n,s.score.data(),b->upload_bytes,b->new_local_bytes,budget,s.rank.data());
            s.rank.resize(static_cast<size_t>(count));
            partial=choose_partial(s.rank,b,budget);
            if (asm_used) *asm_used=use_asm?1:0;
        } else {
            for (int32_t i=0;i<n;++i)
                if (s.score[i]>=0 && (!partial || fits(i))) s.rank.push_back(i);
        }
        if (strategy_used) *strategy_used=partial?1:0;
        const auto better=[&](int32_t a,int32_t z){
            return s.score[a]!=s.score[z]?s.score[a]>s.score[z]:a<z;
        };
        const auto admit=[&](int32_t i){
            if (!fits(i)) return;
            out[r->selected++]=i;
            r->transfer_selected+=b->upload_bytes[i];
            r->local_selected+=b->new_local_bytes[i];
        };
        if (!partial) {
            std::sort(s.rank.begin(),s.rank.end(),better);
            for (int32_t i:s.rank) admit(i);
        } else {
            // Extract exact ordered prefixes. Never discard a candidate that
            // can still fit: remaining budgets only decrease.
            size_t chunk=128;
            auto first=s.rank.begin();
            auto last=s.rank.end();
            while (first!=last && r->transfer_selected<budget[0]) {
                const auto count=static_cast<size_t>(last-first);
                auto mid=first+std::min(chunk,count);
                if (mid!=last) std::nth_element(first,mid,last,better);
                std::sort(first,mid,better);
                for (auto it=first;it!=mid;++it) admit(*it);
                first=mid;
                if (r->transfer_selected==budget[0]) break;
                last=std::remove_if(first,last,[&](int32_t i){return !fits(i);});
                chunk=std::min<size_t>(chunk*2,1048576);
            }
        }
    } catch (...) { *r={}; return 2; }
    return 0;
}

extern "C" int32_t fox_texture_plan_v1(int32_t backend, const fox_texture_batch_v1 *b,
    const fox_texture_limits_v1 *l, int32_t *out, int32_t capacity, fox_texture_result_v1 *r) {
    return plan(0,0,backend,b,l,out,capacity,r);
}
extern "C" int32_t fox_texture_plan_partial_v1(int32_t backend, const fox_texture_batch_v1 *b,
    const fox_texture_limits_v1 *l, int32_t *out, int32_t capacity, fox_texture_result_v1 *r) {
    return plan(1,0,backend,b,l,out,capacity,r);
}

extern "C" int32_t fox_texture_plan_adaptive_v1(int32_t backend, int32_t filter,
    const fox_texture_batch_v1 *b, const fox_texture_limits_v1 *l, int32_t *out,
    int32_t capacity, fox_texture_result_v1 *r, int32_t *strategy_used, int32_t *asm_used) {
    return plan(2,filter,backend,b,l,out,capacity,r,strategy_used,asm_used);
}
