<!-- SPDX-License-Identifier: AGPL-3.0-or-later -->
# WOMBATVI DESC.2 / DESC.3 / DESC.4 — isolated native fixture

Reuses the exact DESC.1 C++20 allocator and its scalar / AVX2 / AMD64 variants.
No changes to inherited Rust, production root signatures, shader caches, launcher,
renderer DLL imports, or gameplay. Preserve repository licensing and attribution.

## DESC.2: virtual addressing

A dense uint32 map covers the entire guest index space. Only the configured
physical pool is allocated; the dynamic-table region and null slot are excluded.
Reserve a ticket, write a new physical descriptor, then publish. The previous
physical descriptor is never overwritten. Reservations are generation checked,
including absent -> live -> absent ABA. Exhaustion refuses allocation; it does not
wrap, evict, alias, or wait. A caller must discard a rejected reservation after
its CPU descriptor writes are finished. The map does not deduplicate resources.

## DESC.3: retirement contract

One heap ID per lifetime, one queue timeline, one open recording snapshot. All
mapping mutations are blocked during an open snapshot; no outstanding reservations
when beginning one. Snapshot bytes are caller-owned and immutable until completion.
Submit the snapshot only after ExecuteCommandLists and successful queue Signal.
Cancel only before any execution. Never reuse a snapshot ID or resubmit a list
without another valid ownership transaction. A failed Signal is a terminal error:
retain resources and stop until device teardown. `collect` accepts only observed
monotonic completion on that same queue, not frame counts. Old physical slots are
retired conservatively at the most recent submitted fence. CPU-side generation
checks reject stale releases; the caller must also obey the reservation write
contract. Destruction requires exclusive ownership and no outstanding work.
The fixture does not own COM resources or GPU map buffers; callers must retain
those, and prevent CPU writes into any live or retired descriptor. It cannot
verify that a supplied fence value was actually observed.

## DESC.4: HLSL test

SM6.6 compute uses root SRVs for the map and requests, root UAV for results, root
constants for bounds, and NonUniformResourceIndex for a typed R32_UINT buffer SRV.
It tests the mapped index AND resource contents, including a type-correct null
SRV. The GPU fixture uses a 16-slot heap (4 allocatable slots) with the full
1,245,184-entry logical map. Two snapshots are queued behind a real fence gate,
then the map is updated without overwriting old descriptors. Both dispatches are
read back and compared, and reuse is allowed only after actual completion.
The CPU scale fixture separately fills and retires all 606,783 pool slots.
This is not a million-slot GPU heap test, nor general SRV/UAV/CBV/sampler support.
The GPU fixture has not been compiled or executed in the Linux authoring environment.

## Cost and production blockers

Each full dense snapshot is 4,980,736 bytes (4.75 MiB); per-guest revisions add
8 bytes/guest, and per-physical records, retirement ring, and DESC1 occupancy
add metadata. CPU copy benchmarks exclude GPU upload, shader cost, allocation,
and renderer synchronization. Do not copy the entire map per draw. A paged or
dirty-range versioned map and multiple recording transactions need measurement.
Production must distinguish guest indices from internal tables and raw twins,
handle typed nulls and all resource classes, preserve nonuniform semantics,
update shader cache keys/root signatures, track indirect/dynamic accesses and
resource lifetimes, and use the existing renderer's queue/list ownership.
The actual simultaneously live working set must fit, including retirement slack.
No claim of a gameplay fix or FPS gain. Next: validate Windows CPU/GPU fixture,
then implement renderer-owned integration and multi-list snapshot lifetime tests.

## DESC.5BCD-A: concurrent recording ownership

The same native implementation now also builds into `wombatvi_descriptor_live`.
The v1 single-recording contract is preserved. v2 permits up to 32 open
recordings, each pinning its own published physical slots. Reserve/publish/erase
can run while v2 snapshots are open. Batch submit registers all tokens for one
successful queue signal; cancellation is allowed only before execution. Retired
slots are released only after the last open pin is gone and all recorded fences
for that slot complete. No fence is inferred from a frame number. The caller
still owns COM references, actual D3D12 descriptor writes and GPU map storage.

CPU tests exercise out-of-order recording/submit, shared pins, stale and duplicate
tokens, unpublished reservations, backpressure, 400,000 differential operations
and 80,000 threaded sequences. The Windows typed-SRV fixture adds a newer-first
submission with actual completion while the older list remains open.

Dense snapshots remain expensive: up to 4.75 MiB map plus 2.31 MiB pin list per
open recording at the representative heap size. The 32-token limit is a safety
bound, not a recommended working set. This is not a per-draw design. Production
still needs immutable map binding at the right recording granularity, a coherent
COM ownership contract, all descriptor types, and guest-only shader remapping.
No production remapping is enabled by this change.
