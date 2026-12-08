// SPDX-License-Identifier: AGPL-3.0-or-later
// DESC.4 fixture: typed buffer SRV only. Never remap internal host indices or samplers.
ByteAddressBuffer GuestMap : register(t0);
ByteAddressBuffer Requests : register(t1);
RWByteAddressBuffer Results : register(u0);
cbuffer Config : register(b0) {
    uint GuestCount;
    uint PoolFirst;
    uint PoolCount;
    uint NullSlot;
    uint RequestCount;
};
uint GuestToPhysical(uint guest) {
    // GuestCount is nonzero by the native configuration contract. Clamp the
    // load address itself, even if the compiler predicates the branch.
    uint safeGuest = min(guest, GuestCount - 1u);
    uint p = GuestMap.Load(safeGuest * 4u);
    if (guest >= GuestCount || p < PoolFirst || p - PoolFirst >= PoolCount) return NullSlot;
    return p;
}
[numthreads(32,1,1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= RequestCount) return;
    uint guest = Requests.Load(id.x * 4u);
    uint physical = GuestToPhysical(guest);
    Buffer<uint> view = ResourceDescriptorHeap[NonUniformResourceIndex(physical)];
    Results.Store2(id.x * 8u, uint2(physical, view[0]));
}
