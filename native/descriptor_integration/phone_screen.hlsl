// SPDX-License-Identifier: AGPL-3.0-or-later
// PHONE.SCREEN.NATIVE fixture shaders (synthetic; not a title's shaders).
// A producer renders a pattern into a colour target; a consumer reads that
// target only through a descriptor-heap index (SM 6.6 ResourceDescriptorHeap)
// and stores every texel, so the fixture can compare it with the target.

struct Constants {
    uint srv;    // heap index of the view the consumer reads
    uint uav;    // heap index of the consumer's output buffer
    uint width;
    uint round;  // pattern of this producer pass
};
ConstantBuffer<Constants> c : register(b0);

float4 vs_main(uint id : SV_VertexID) : SV_Position {
    // One triangle that covers the target.
    float2 uv = float2((id << 1) & 2, id & 2);
    return float4(uv * float2(2, -2) + float2(-1, 1), 0, 1);
}

uint mix(uint v) {
    v ^= v >> 15; v *= 0x2C1B3C6Du; v ^= v >> 12; v *= 0x297A2D39u; v ^= v >> 15;
    return v;
}

float4 ps_main(float4 at : SV_Position) : SV_Target {
    uint2 p = uint2(at.xy);
    uint v = mix((p.y * c.width + p.x) * 0x9E3779B1u ^ c.round * 0x85EBCA77u);
    // Bytes that are exact in an 8-bit UNORM target.
    return float4(v & 0xFF, (v >> 8) & 0xFF, (v >> 16) & 0xFF, (v >> 24) | 1) / 255.0;
}

[numthreads(8, 8, 1)]
void cs_main(uint3 id : SV_DispatchThreadID) {
    Texture2D<float4> t = ResourceDescriptorHeap[c.srv];
    RWByteAddressBuffer o = ResourceDescriptorHeap[c.uav];
    uint w, h;
    t.GetDimensions(w, h);
    if (id.x >= w || id.y >= h) return;
    uint4 b = uint4(round(saturate(t.Load(int3(id.xy, 0))) * 255.0));
    o.Store((id.y * w + id.x) * 4, b.r | b.g << 8 | b.b << 16 | b.a << 24);
}
