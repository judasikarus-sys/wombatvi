// SPDX-License-Identifier: AGPL-3.0-or-later
// RT.A3.H / RT.A5: synthetic GPU validation of alias copies (original
// WOMBATVI test code, 2026-12-07; no game data). `fill` writes a value unique
// to every (mip, layer, x, y) into a target through unordered access; `read`
// loads a view of it through a shader resource view (RGBA8_UINT texels of the
// R32_UINT words) and stores the raw bits for an exact comparison.
#define RS "DescriptorTable(UAV(u0)), DescriptorTable(SRV(t0)), RootConstants(num32BitConstants=4, b0), UAV(u1)"

RWTexture2DArray<uint> target : register(u0);
Texture2DArray<uint4> view : register(t0);
RWByteAddressBuffer result : register(u1);

cbuffer Level : register(b0) {
    uint mip;
    uint layers;
    uint width;
    uint height;
};

uint pattern(uint m, uint layer, uint x, uint y) {
    return (m << 28) | (layer << 24) | (y << 12) | x;
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void fill(uint3 id : SV_DispatchThreadID) {
    if (id.x >= width || id.y >= height || id.z >= layers) return;
    target[id] = pattern(mip, id.z, id.x, id.y);
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void read(uint3 id : SV_DispatchThreadID) {
    if (id.x >= width || id.y >= height || id.z >= layers) return;
    uint4 t = view.Load(int4(id.x, id.y, id.z, mip));
    uint bits = (t.x & 0xff) | ((t.y & 0xff) << 8) | ((t.z & 0xff) << 16) | ((t.w & 0xff) << 24);
    result.Store(((id.z * height + id.y) * width + id.x) * 4, bits);
}
