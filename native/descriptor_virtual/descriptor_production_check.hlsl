// SPDX-License-Identifier: AGPL-3.0-or-later
// DESC.5BCD-D renderer fixture. The ordinary index is already physical.
ByteAddressBuffer GuestMap : register(t0);
ByteAddressBuffer Strides : register(t1);
RWByteAddressBuffer Result : register(u0);
cbuffer Config : register(b0) {
    uint Guest;
    uint ApiCopy;
    uint ByteCopy;
    uint Ordinary;
    uint TwinBase;
};
struct ConstantData { uint value; };
[RootSignature("RootFlags(CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED), SRV(t0), SRV(t1), UAV(u0), RootConstants(num32BitConstants=5,b0)")]
[numthreads(1,1,1)]
void main() {
    uint a = GuestMap.Load(Guest * 4u);
    uint b = GuestMap.Load(ApiCopy * 4u);
    uint c = GuestMap.Load(ByteCopy * 4u);
    Buffer<uint> va = ResourceDescriptorHeap[a];
    Buffer<uint> vb = ResourceDescriptorHeap[b];
    Buffer<uint> vc = ResourceDescriptorHeap[c];
    ByteAddressBuffer ordinary = ResourceDescriptorHeap[Ordinary];
    uint twinValue = 0;
    if (TwinBase != 0) {
        ByteAddressBuffer twin = ResourceDescriptorHeap[TwinBase + a];
        twinValue = twin.Load(0);
    }
    Result.Store4(0, uint4(a, b, c, ordinary.Load(0)));
    Result.Store4(16, uint4(va[0], vb[0], vc[0], twinValue));
    Result.Store4(32, uint4(Strides.Load(a * 4u), Strides.Load(b * 4u),
        Strides.Load(c * 4u), Strides.Load(Ordinary * 4u)));
    uint u = GuestMap.Load((Guest + 3u) * 4u);
    uint k = GuestMap.Load((Guest + 4u) * 4u);
    RWBuffer<uint> uv = ResourceDescriptorHeap[u];
    ConstantBuffer<ConstantData> cv = ResourceDescriptorHeap[k];
    uint ut = 0, ct = 0;
    if (TwinBase != 0) {
        RWByteAddressBuffer uraw = ResourceDescriptorHeap[TwinBase + u];
        ConstantBuffer<ConstantData> craw = ResourceDescriptorHeap[TwinBase + k];
        ut = uraw.Load(0);
        ct = craw.value;
    }
    Result.Store4(48, uint4(uv[0], cv.value, ut, ct));
}
