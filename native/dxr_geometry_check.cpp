// SPDX-License-Identifier: AGPL-3.0-or-later
#include "dxr_geometry.h"
#include <cstdio>
#include <cstdlib>
#include <limits>
using namespace wombatvi::dxr;
void require(bool ok) { if (!ok) std::abort(); }
int main() {
    float xyz[]{-.5f,-.5f,0,0,.5f,0,.5f,-.5f,0};
    std::uint32_t ix[]{0,1,2};
    wombatvi_dxr_mesh_v1 m{1,1,1,xyz,ix,3,3,{1,0,0,0,0,1,0,0,0,0,1,0}};
    Snapshot old,next; Plan p{};
    auto step=[&](Action b,Action t) {
        require(capture(m,next)); require(plan(old,next,p)); require(p.blas==b && p.tlas==t); old=next;
    };
    step(Action::build,Action::build);
    step(Action::reuse,Action::reuse);
    ++m.generation; step(Action::reuse,Action::reuse);
    m.transform[3]=2; require(capture(m,next)); require(!plan(old,next,p));
    ++m.generation; step(Action::reuse,Action::update);
    xyz[0]-=2; ++m.generation; step(Action::update,Action::update);
    std::swap(ix[1],ix[2]); ++m.generation; step(Action::build,Action::build);
    --m.generation; require(capture(m,next)); require(!plan(old,next,p));
    ++m.lifetime; m.generation=1; step(Action::build,Action::build);
    --m.lifetime; require(capture(m,next)); require(!plan(old,next,p)); ++m.lifetime;
    next=old; next.indices.push_back(0); require(!plan(old,next,p));
    ix[2]=3; require(!capture(m,next)); ix[2]=1;
    xyz[0]=std::numeric_limits<float>::quiet_NaN(); require(!capture(m,next)); xyz[0]=0;
    m.transform[0]=0; require(!capture(m,next)); m.transform[0]=1;
    m.index_count=2; require(!capture(m,next)); m.index_count=3;
    m.xyz=nullptr; require(!capture(m,next)); m.xyz=xyz;
    m.identity=0; require(!capture(m,next)); m.identity=1;
    m.vertices=65537; require(!capture(m,next));
    std::puts("RTX.345 CPU GEOMETRY CACHE POLICY PASS");
}
