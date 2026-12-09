// SPDX-License-Identifier: AGPL-3.0-or-later
// SHADOW.ALIAS.NATIVE fixture shaders (synthetic; not the Victory renderer).
// write_main: a shader writes dwords that are then landed in "title memory".
// sample_main: reads one mip of a texture picked by descriptor heap index
// (SM 6.6 ResourceDescriptorHeap), the way translated shaders pick textures.
cbuffer Constants : register(b0) {
    uint A; // write: round        sample: descriptor index
    uint B; // write: first dword  sample: width
    uint C; // write: dword count  sample: height
    uint D; //                     sample: mip
    uint E; //                     sample: first output dword
};
RWByteAddressBuffer Out : register(u0);

uint Mix(uint round, uint i) {
    uint v = (round * 0x9E3779B1u) ^ (i * 0x85EBCA77u) ^ 0xC2B2AE3Du;
    v ^= v >> 15; v *= 0x2C1B3C6Du; v ^= v >> 12; v *= 0x297A2D39u; v ^= v >> 15;
    return v;
}

[numthreads(64, 1, 1)]
void write_main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= C) return;
    Out.Store(id.x * 4u, Mix(A, B + id.x));
}

[numthreads(8, 8, 1)]
void sample_main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= B || id.y >= C) return;
    Texture2D<uint> t = ResourceDescriptorHeap[A];
    Out.Store((E + id.y * B + id.x) * 4u, t.Load(int3(id.xy, D)));
}
