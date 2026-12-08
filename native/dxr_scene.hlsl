// SPDX-License-Identifier: AGPL-3.0-or-later
RaytracingAccelerationStructure scene : register(t0);
RWByteAddressBuffer result : register(u0);

struct Payload { uint value; };

[shader("raygeneration")]
void RayGen()
{
    uint index = DispatchRaysIndex().x;
    RayDesc ray;
    ray.Origin = float3(index * 2, 0, -1);
    ray.Direction = float3(0, 0, 1);
    ray.TMin = 0;
    ray.TMax = 10;
    Payload payload = {0};
    TraceRay(scene, RAY_FLAG_NONE, 255, 0, 1, 0, ray, payload);
    result.Store(index * 4, payload.value);
}

[shader("closesthit")]
void ClosestHit(inout Payload payload, BuiltInTriangleIntersectionAttributes attributes)
{
    payload.value = 1;
}

[shader("miss")]
void Miss(inout Payload payload)
{
    payload.value = 2;
}
