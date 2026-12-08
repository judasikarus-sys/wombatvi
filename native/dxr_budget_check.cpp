// SPDX-License-Identifier: AGPL-3.0-or-later
#include "dxr_budget.h"
#include <cstdio>
#include <cstdlib>
#include <random>
using namespace wombatvi::dxr;
static void require(bool b) { if (!b) std::abort(); }
int main() {
    constexpr auto max=std::numeric_limits<std::uint64_t>::max();
    ScratchPlan p{};
    require(scratch_plan(640,128,512,256,p) && p.shared==640 && p.separate==1152);
    require(!scratch_plan(0,128,512,256,p));
    require(!scratch_plan(max,1,1,1,p));
    std::uint64_t total=0;
    require(allocation_total(65536,65536,65536,total) && total==196608);
    require(!allocation_total(max,1,1,total));
    require(!allocation_total(max-1,1,1,total));
    require(!allocation_total(0,1,1,total));
    require(admit(100,100,300,100,100));
    require(!admit(101,100,300,100,100));
    require(!admit(101,200,300,100,100));
    require(!admit(1,max,100,101,0));
    require(!admit(1,max,100,0,max));
    require(!admit(0,max,max,0,0));
    require(admit(max,max,max,0,0));
    std::mt19937_64 rng(20261204);
    for (unsigned i=0;i<100000;++i) {
        const auto bytes=rng(),cap=rng(),budget=rng(),usage=rng(),reserve=rng();
        // Independent wide-arithmetic oracle, including near-U64_MAX values.
        const bool expected=bytes && bytes<=cap &&
            static_cast<__uint128_t>(bytes)+usage+reserve<=budget;
        require(admit(bytes,cap,budget,usage,reserve)==expected);
        const auto a=rng(),b=rng(),c=rng();
        const auto wide=static_cast<__uint128_t>(a)+b+c;
        const bool valid=allocation_total(a,b,c,total);
        require(valid==(a && b && c && wide<=max));
        if (valid) require(total==wide);
    }
    std::puts("RTX.7 CPU BUDGET POLICY PASS (100000 differential cases)");
}
