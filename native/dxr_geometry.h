// SPDX-License-Identifier: AGPL-3.0-or-later
#pragma once
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <vector>
#include <cstddef>
#include <utility>

// Host-normalized, CPU-readable snapshot. NOT an Xbox descriptor or guest VA.
// One indexed triangle geometry and one instance. All arrays borrowed for call.
struct wombatvi_dxr_mesh_v1 {
    std::uint64_t identity, lifetime, generation;
    const float* xyz;
    const std::uint32_t* indices;
    std::uint32_t vertices, index_count;
    float transform[12];
};
static_assert(sizeof(wombatvi_dxr_mesh_v1) == 96);
static_assert(offsetof(wombatvi_dxr_mesh_v1, transform) == 48);
namespace wombatvi::dxr {
enum class Action : std::uint32_t { reuse=0, build=1, update=2 };
struct Plan { Action blas, tlas; };
struct Snapshot {
    std::uint64_t identity=0, lifetime=0, generation=0;
    std::vector<float> xyz;
    std::vector<std::uint32_t> indices;
    float transform[12]{};
};
// Deliberately bounded validation cache; caller supplies stable readable arrays.
inline bool capture(const wombatvi_dxr_mesh_v1& m, Snapshot& s) {
    if (!m.identity || !m.lifetime || !m.generation || !m.xyz || !m.indices
        || m.vertices < 3 || m.vertices > 65536 || m.index_count < 3
        || m.index_count > 196608 || m.index_count % 3) return false;
    for (std::size_t i=0; i<std::size_t(m.vertices)*3; ++i)
        if (!std::isfinite(m.xyz[i])) return false;
    for (std::size_t i=0; i<m.index_count; ++i)
        if (m.indices[i] >= m.vertices) return false;
    for (float f : m.transform) if (!std::isfinite(f)) return false;
    // DXR instance transform must be invertible; evaluate determinant in double.
    const auto* t=m.transform;
    const double det=double(t[0])*(double(t[5])*t[10]-double(t[6])*t[9])
        -double(t[1])*(double(t[4])*t[10]-double(t[6])*t[8])
        +double(t[2])*(double(t[4])*t[9]-double(t[5])*t[8]);
    if (!std::isfinite(det) || det == 0) return false;
    Snapshot next;
    next.identity=m.identity; next.lifetime=m.lifetime; next.generation=m.generation;
    next.xyz.assign(m.xyz,m.xyz+std::size_t(m.vertices)*3);
    next.indices.assign(m.indices,m.indices+m.index_count);
    std::memcpy(next.transform,m.transform,sizeof(next.transform));
    s=std::move(next);
    return true;
}
inline bool plan(const Snapshot& old, const Snapshot& next, Plan& p) noexcept {
    p={Action::build,Action::build};
    if (!old.identity) return true;
    // Single fixed-capacity slot: different counts need a new session.
    if (old.xyz.size()!=next.xyz.size() || old.indices.size()!=next.indices.size()) return false;
    if (old.identity==next.identity && next.lifetime<old.lifetime) return false;
    if (old.identity!=next.identity || old.lifetime!=next.lifetime) return true;
    const bool same_vertices=std::memcmp(old.xyz.data(),next.xyz.data(),old.xyz.size()*sizeof(float))==0;
    const bool same_indices=old.indices==next.indices;
    const bool same_transform=std::memcmp(old.transform,next.transform,sizeof(old.transform))==0;
    if (next.generation<old.generation || (next.generation==old.generation
        && !(same_vertices && same_indices && same_transform))) return false;
    if (!same_indices) return true; // topology changed: full BLAS and TLAS build
    p.blas=same_vertices?Action::reuse:Action::update;
    p.tlas=(same_transform && same_vertices)?Action::reuse:Action::update;
    return true;
}
}
