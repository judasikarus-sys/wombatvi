// SPDX-License-Identifier: AGPL-3.0-or-later
#include "dxr_instances.h"
#include <algorithm>
#include <array>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <limits>
#include <random>
#include <vector>
#ifdef _WIN32
#include <d3d12.h>
#endif
namespace {
using Input = wombatvi_dxr_instance_v1;
using Output = wombatvi_dxr_packed_instance_v1;
void require(bool ok, const char* what) {
    if (!ok) { std::fprintf(stderr, "RTX.1 CPU FAIL: %s\n", what); std::exit(1); }
}
Output expected(const Input& x) {
#ifdef _WIN32
    static_assert(sizeof(D3D12_RAYTRACING_INSTANCE_DESC) == sizeof(Output));
    D3D12_RAYTRACING_INSTANCE_DESC d{};
    std::memcpy(d.Transform, x.transform, 48);
    d.InstanceID = x.id; d.InstanceMask = x.mask;
    d.InstanceContributionToHitGroupIndex = x.contribution; d.Flags = x.flags;
    d.AccelerationStructure = x.blas;
    Output o{}; std::memcpy(&o, &d, sizeof(o)); return o;
#else
    Output o{}; std::memcpy(o.transform, x.transform, 48);
    o.id_mask = x.id + x.mask * 0x1000000u;
    o.contribution_flags = x.contribution + x.flags * 0x1000000u;
    o.blas = x.blas; return o;
#endif
}
}
int main() {
    constexpr std::size_t n = 65536;
    std::vector<Input> in(n);
    std::vector<Output> ref(n), out(n+2);
    std::mt19937 rng(20261203);
    for (auto& x : in) {
        for (auto& f : x.transform) f = static_cast<float>(static_cast<int>(rng()%65536)-32768)/64.0f;
        x.id = rng() & 0xffffff; x.mask = rng() & 255;
        x.contribution = rng() & 0xffffff; x.flags = rng() & 15;
        x.blas = (static_cast<std::uint64_t>(rng()) + 1) * 256;
    }
    in[0].id = in[0].contribution = 0xffffff;
    in[0].mask = in[0].flags = 255;
    in[0].transform[0] = -0.0f;
    for (std::size_t i=0; i<n; ++i) ref[i] = expected(in[i]);
    const unsigned modes = wombatvi_dxr_avx2_v1() ? 3 : 1;
    const char* names[] = {"scalar", "intrinsic", "amd64"};
    for (unsigned mode=0; mode<modes; ++mode) {
        require(wombatvi_dxr_pack_instances_v1(nullptr,nullptr,0,mode)==0,"zero count");
        require(wombatvi_dxr_pack_instances_v1(nullptr,in.data(),1,mode)==-1,"null output");
        require(wombatvi_dxr_pack_instances_v1(out.data(),in.data(),SIZE_MAX,mode)==-1,"overflow");
        require(wombatvi_dxr_pack_instances_v1(reinterpret_cast<Output*>(in.data()),in.data(),1,mode)==-1,"overlap");
        for (auto count : {std::size_t{1},std::size_t{2},std::size_t{3},std::size_t{7},std::size_t{31},std::size_t{257},n}) {
            std::memset(out.data(),0xa5,out.size()*sizeof(Output));
            require(wombatvi_dxr_pack_instances_v1(out.data()+1,in.data(),count,mode)==0,"pack");
            require(std::memcmp(out.data()+1,ref.data(),count*sizeof(Output))==0,"descriptor bytes");
            std::array<unsigned char,sizeof(Output)> guard{}; guard.fill(0xa5);
            require(std::memcmp(out.data(),guard.data(),guard.size())==0,"leading canary");
            require(std::memcmp(out.data()+count+1,guard.data(),guard.size())==0,"trailing canary");
        }
        const auto save = in[1];
        for (unsigned bad=0; bad<6; ++bad) {
            in[1] = save;
            switch(bad) {
                case 0: in[1].id=0x1000000; break;
                case 1: in[1].mask=256; break;
                case 2: in[1].contribution=0x1000000; break;
                case 3: in[1].flags=256; break;
                case 4: in[1].blas=257; break;
                case 5: in[1].transform[0]=std::numeric_limits<float>::infinity(); break;
            }
            std::memset(out.data(),0xa5,2*sizeof(Output));
            require(wombatvi_dxr_pack_instances_v1(out.data(),in.data(),2,mode)==-1,"invalid input");
            const auto* bytes=reinterpret_cast<const unsigned char*>(out.data());
            require(std::all_of(bytes,bytes+2*sizeof(Output),[](unsigned char b){return b==0xa5;}),"partial write");
        }
        in[1]=save;
        std::printf("RTX.1 CPU differential %s: PASS (%zu descriptors plus tails/invalid/canaries)\n",names[mode],n);
    }
    require(wombatvi_dxr_pack_instances_v1(out.data(),in.data(),1,3)==-2,"unknown mode");
    if (modes==1) require(wombatvi_dxr_pack_instances_v1(out.data(),in.data(),1,2)==-2,"unsupported AVX2");
    constexpr unsigned reps=32, trials=7;
    std::array<std::array<double,trials>,3> times{};
    for (unsigned t=0;t<trials;++t) for (unsigned m=0;m<modes;++m) {
        const unsigned mode=(m+t)%modes;
        const auto start=std::chrono::steady_clock::now();
        for (unsigned r=0;r<reps;++r)
            require(wombatvi_dxr_pack_instances_v1(out.data(),in.data(),n,mode)==0,"bench pack");
        const auto end=std::chrono::steady_clock::now();
        require(std::memcmp(out.data(),ref.data(),n*sizeof(Output))==0,"bench bytes");
        times[mode][t]=std::chrono::duration<double,std::nano>(end-start).count()/(n*reps);
        std::printf("RTX.1 CPU trial %u %s %.3f ns/instance (validation included)\n",t+1,names[mode],times[mode][t]);
    }
    for (unsigned mode=0;mode<modes;++mode) {
        std::sort(times[mode].begin(),times[mode].end());
        std::printf("RTX.1 CPU median %s %.3f ns/instance\n",names[mode],times[mode][trials/2]);
    }
    std::puts("RTX.1 CPU PACK PASS");
}
