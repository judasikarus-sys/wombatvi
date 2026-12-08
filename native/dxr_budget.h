// SPDX-License-Identifier: AGPL-3.0-or-later
#pragma once
#include <algorithm>
#include <cstdint>
#include <limits>

namespace wombatvi::dxr {
// AS/scratch allocation estimates only. Never double-count shared scratch.
struct ScratchPlan { std::uint64_t shared, separate; };
inline bool checked_add(std::uint64_t a, std::uint64_t b, std::uint64_t& out) noexcept {
    if (b > std::numeric_limits<std::uint64_t>::max()-a) return false;
    out=a+b; return true;
}
inline bool scratch_plan(std::uint64_t build_b, std::uint64_t update_b,
    std::uint64_t build_t, std::uint64_t update_t, ScratchPlan& out) noexcept {
    out={};
    if (!build_b || !update_b || !build_t || !update_t) return false;
    const auto b=std::max(build_b,update_b), t=std::max(build_t,update_t);
    std::uint64_t separate=0;
    if (!checked_add(b,t,separate)) return false;
    out={std::max(b,t),separate}; return true;
}
inline bool allocation_total(std::uint64_t b,std::uint64_t t,std::uint64_t scratch,
    std::uint64_t& total) noexcept {
    total=0;
    if (!b || !t || !scratch) return false;
    std::uint64_t as=0;
    return checked_add(b,t,as) && checked_add(as,scratch,total);
}
inline std::uint64_t headroom(std::uint64_t budget,std::uint64_t usage,std::uint64_t reserve) noexcept {
    if (usage>=budget) return 0;
    const auto free=budget-usage;
    return free>reserve?free-reserve:0;
}
inline bool admit(std::uint64_t bytes,std::uint64_t cap,std::uint64_t budget,
    std::uint64_t usage,std::uint64_t reserve) noexcept {
    return bytes && bytes<=cap && bytes<=headroom(budget,usage,reserve);
}
}
