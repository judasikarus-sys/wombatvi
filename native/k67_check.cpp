// SPDX-License-Identifier: AGPL-3.0-or-later
#include "k67_shadow.h"
#include <array>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <random>
#include <vector>
#define CHECK(x) do { if (!(x)) { std::fprintf(stderr,"FAIL line %d: %s\n",__LINE__,#x); std::exit(1); } } while (0)
int main() {
    CHECK(!wombatvi_k6_history_create_v1(0));
    auto *h = wombatvi_k6_history_create_v1(1);
    CHECK(h);
    wk6_key a{1,1}, b{1,2};
    int32_t age{}, gap{}, hits{};
    auto snapshot = [&](uint64_t f, const wk6_key &k) {
        CHECK(wombatvi_k6_snapshot_v1(h,f,1,&k,&age,&gap,&hits)==0);
    };
    snapshot(10,a); CHECK(age==4097 && gap==0 && hits==0);
    CHECK(wombatvi_k6_observe_v1(h,10,1,&a)==0);
    CHECK(wombatvi_k6_observe_v1(h,10,1,&a)==0);
    snapshot(10,a); CHECK(age==0 && gap==0 && hits==1);
    CHECK(wombatvi_k6_observe_v1(h,18,1,&a)==0);
    snapshot(21,a); CHECK(age==3 && gap==8 && hits==2);
    CHECK(wombatvi_k6_observe_v1(h,20,1,&a)==-1);
    CHECK(wombatvi_k6_observe_v1(h,30,1,&a)==0);
    snapshot(30,a); CHECK(gap==9 && hits==3);
    snapshot(30,b); CHECK(hits==0);
    CHECK(wombatvi_k6_observe_v1(h,30,1,&b)==0);
    snapshot(30,a); CHECK(hits==0);
    snapshot(4127,b); CHECK(hits==0 && age==4097);
    CHECK(wombatvi_k6_observe_v1(h,4127,1,&b)==0);
    snapshot(4127,b); CHECK(hits==1 && gap==0);
    wombatvi_k6_history_destroy_v1(h);
    std::puts("K6 history: cold, same-frame, EWMA, backwards frame, lifetime, collision, stale: PASS");
    wk7_copy base{1,2,3,4,5,6,7,8,0,0,65536,0};
    uint32_t flags=WK7_REQUIRED, reason=99;
    auto classify = [&](const wk7_copy &a, const wk7_copy &b, uint32_t f) {
        CHECK(wombatvi_k7_classify_v1(1,&a,&b,&f,&reason)==0);
        return reason;
    };
    CHECK(classify(base,base,flags)==0);
    for (unsigned i=0;i<7;++i) CHECK(classify(base,base,flags & ~(1u<<i))==WK7_KEEP_UNPROVEN);
    auto changed=base; changed.content_epoch++; CHECK(classify(base,changed,flags)==WK7_KEEP_DIFFERENT);
    changed=base; changed.mapping_epoch++; CHECK(classify(base,changed,flags)==WK7_KEEP_DIFFERENT);
    changed=base; changed.destination_lifetime++; CHECK(classify(base,changed,flags)==WK7_KEEP_DIFFERENT);
    changed=base; changed.destination_write_epoch++; CHECK(classify(base,changed,flags)==WK7_KEEP_DIFFERENT);
    changed=base; changed.bytes--; CHECK(classify(base,changed,flags)==WK7_KEEP_DIFFERENT);
    changed=base; changed.source_offset=UINT64_MAX; CHECK(classify(changed,changed,flags)==WK7_KEEP_INVALID);
    changed=base; changed.source_id=0; CHECK(classify(changed,changed,flags)==WK7_KEEP_INVALID);
    CHECK(wombatvi_k7_classify_v1(1,nullptr,&base,&flags,&reason)==-1);
    constexpr uint32_t n=65536;
    std::vector<wk7_copy> req(n,base), done(n,base);
    std::vector<uint32_t> proofs(n,flags), out(n), expected(n);
    std::mt19937 rng(20261203);
    for(uint32_t i=0;i<n;++i) {
        req[i].source_id=done[i].source_id=i+1;
        switch(rng()%5) {
            case 0: expected[i]=0; break;
            case 1: done[i].content_epoch++; expected[i]=WK7_KEEP_DIFFERENT; break;
            case 2: proofs[i]&=~WK7_FENCE_COMPLETE; expected[i]=WK7_KEEP_UNPROVEN; break;
            case 3: done[i].subresource++; expected[i]=WK7_KEEP_DIFFERENT; break;
            default: req[i].layout_id=done[i].layout_id=0; expected[i]=WK7_KEEP_INVALID; break;
        }
    }
    CHECK(wombatvi_k7_classify_v1(n,req.data(),done.data(),proofs.data(),out.data())==0);
    CHECK(out==expected);
    std::puts("K7 proof gate: negative cases + 65536 seeded classifications: PASS");
    for (int rep=1;rep<=5;++rep) {
        const auto t=std::chrono::steady_clock::now();
        CHECK(wombatvi_k7_classify_v1(n,req.data(),done.data(),proofs.data(),out.data())==0);
        const auto ns=std::chrono::duration<double,std::nano>(std::chrono::steady_clock::now()-t).count();
        uint64_t would_skip=0;
        for(uint32_t i=0;i<n;++i) if(out[i]==0) ++would_skip;
        CHECK(out==expected);
        std::printf("K7 synthetic run %d: %.2f ns/candidate; would_skip=%llu; hypothetical_bytes=%llu\n",rep,ns/n,(unsigned long long)would_skip,(unsigned long long)(would_skip*base.bytes));
    }
    h=wombatvi_k6_history_create_v1(n*2);
    CHECK(h);
    std::vector<wk6_key> keys(n);
    std::vector<int32_t> ages(n), gaps(n), counts(n);
    for(uint32_t i=0;i<n;++i) keys[i]={i+1,1};
    for(uint64_t rep=1;rep<=5;++rep) {
        const uint64_t frame=rep*8;
        const auto t=std::chrono::steady_clock::now();
        CHECK(wombatvi_k6_observe_v1(h,frame,n,keys.data())==0);
        CHECK(wombatvi_k6_snapshot_v1(h,frame,n,keys.data(),ages.data(),gaps.data(),counts.data())==0);
        const auto ns=std::chrono::duration<double,std::nano>(std::chrono::steady_clock::now()-t).count();
        uint32_t known=0;
        for(uint32_t i=0;i<n;++i) {
            if(counts[i]) { ++known; CHECK(ages[i]==0 && counts[i]<=static_cast<int32_t>(rep)); }
            else CHECK(ages[i]==4097 && gaps[i]==0);
        }
        std::printf("K6 synthetic run %llu: %.2f ns/observe+snapshot pair; known=%u/%u\n",(unsigned long long)rep,ns/n,known,n);
    }
    wombatvi_k6_history_destroy_v1(h);
    std::puts("PASS: shadow only; no GPU transfer suppressed");
}