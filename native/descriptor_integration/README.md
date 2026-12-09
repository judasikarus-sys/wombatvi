<!-- SPDX-License-Identifier: AGPL-3.0-or-later -->
# DESC.NUKE — native dynamic descriptor allocation

On Windows x64 MSVC, the C++20 allocator is mandatory for view heaps. The old
Rust occupancy, cursor, free-run search and batched release are compiled only
for unsupported targets (the pure search reference also remains in tests).
Sampler heaps have no dynamic allocator. AVX2 is selected with packed scalar
fallback on CPUs without AVX2. The legacy Cargo feature `native-descriptors`
is a compatibility no-op, and `WOMBATVI_NATIVE_DESCRIPTORS` no longer selects
an allocator on Windows x64 MSVC. Native allocation failure never switches to
Rust. Existing Rust list-completion and COM resource ownership are unchanged.

The root CMake project now includes the `wombatvi_descriptor_live` target.
Build it with Windows x64 GNU UCRT64, C++20, -O2, no LTO. Example (PowerShell):

```powershell
$ucrt = 'G:\msys64\ucrt64\bin'
$env:PATH = "$ucrt;$env:PATH"
cmake -S . -B target/desc-native -G Ninja -DCMAKE_BUILD_TYPE=Release "-DCMAKE_C_COMPILER=$ucrt\gcc.exe" "-DCMAKE_CXX_COMPILER=$ucrt\g++.exe" "-DCMAKE_ASM_COMPILER=$ucrt\gcc.exe" -DCMAKE_INTERPROCEDURAL_OPTIMIZATION=OFF -DBUILD_TESTING=ON
cmake --build target/desc-native --target wombatvi_descriptor_live desc5a_query_check desc5a_allocator_check
ctest --test-dir target/desc-native -R '^desc5a_(query|allocator)$' --no-tests=error --output-on-failure
```

Check each command's exit status. The DLL is in
`target/desc-native/native/descriptor_integration/wombatvi_descriptor_live.dll`.
Package it next to each newly built `wombatvi.exe` or Windows x64 MSVC GPU test
executable, with its required UCRT64 runtime DLLs (or UCRT64 on PATH). This is
now a mandatory runtime dependency even when the old Cargo feature is absent.
Existing release binaries and launchers are not automatically updated by the
migration installer. Do not deploy a newly built executable without its DLL.

DESC.2–4 virtual mappings, retirement and shader lookup remain isolated
fixtures. Guest descriptor remapping, production fence/list integration and
shader translation are not integrated by DESC.NUKE. No gameplay validation or
FPS claim. The one-million physical heap limit is unchanged.

## DESC.5BCD-A

The live DLL now exports the shared virtual-map v1/v2 ABI from
`../descriptor_virtual/descriptor_virtual.cpp`. The renderer still calls only
the existing dynamic allocator. Run `desc5bcd_virtual` and `desc5bcd_concurrent`
in addition to the existing allocator tests. The new ABI is not yet connected
to HostHeap descriptor writes, HostList submission, or shader translation.

## DESC.5BCD-B — live identity/null lookup (experimental)

`VICTORY_GUEST_MAP=TILL` enables a native-filled immutable 8 MiB map per view heap
on Windows x64 MSVC. The shader compiler translates ResourceHeap leaves only,
before descriptor phis/selects. Physical tables, raw-address memory and samplers
retain their inherited paths. The map is bound as root SRV t251 in ROOT_CBV_SPACE;
its last entry is a null sentinel and the list retains the buffer. The shader
cache key includes the opt-in. The default remains off. No dynamic pool change.

This is a live indirection bootstrap, not a virtual residency implementation:
low guest indices still map to their original physical slots, high indices to
the inherited null slot. It does not make high guest resources resident or fix
all table aliasing. Existing generic null descriptors are not correct for all
SRV/UAV/CBV types. Added root parameters consume root-signature space and map
loads may reduce performance. No claim of gameplay correctness or FPS gain.

Native Linux x64 GCC 14.2 -O2/no LTO: four CTest regressions passed, including
identity-map boundaries and existing concurrent map checks. All four also
passed with ASan/UBSan. Windows Rust compilation, strict DXIL validation,
emitted lookup GPU dispatch, live HostHeap map storage and release build must
pass the installer. The GPU lookup test supplies a synthetic nonidentity map;
that is not a production high-index mapping. No deployment or gameplay launch.

Next (C/D): replace the in-place guest descriptor writers with versioned physical
slots, keep per-version COM/stride/raw-twin state, resolve submit-time guest
writes before freezing the GPU map, register actual Execute+Signal fences, and
retire only after completion. Handle heap switches, list reset/cancel, failed
signals, typed nulls, physical capacity and descriptor-table paths. Do not use
recording-time snapshots as a substitute for the renderer's submit-time sync.

## DESC.5BCD-C — shared overlay and synchronous submission ownership

The native virtual map borrows the exact dynamic allocator (checked heap ID,
base and capacity). Low guest slots keep identity mappings. High mappings
can reserve from the same physical pool as internal tables, without overlapping
allocations or a fixed reduction of the pool. A native map owns only its own
reservations and live/retired slots. The map holds the allocator alive through
an Arc. Production high-index descriptor writers are NOT connected yet.

With VICTORY_GUEST_MAP=TILL, the live list retains each map it binds. The direct
queue submission deduplicates maps, freezes each after heap synchronization
and make_waiting, executes, signals, checks the event and completed fence,
then registers and collects the native snapshot. Repeated list submissions
refresh the map at submission, not at recording. Late wait is disabled for
this opt-in; unexpected async map submission or failed signal/wait aborts
rather than reusing possibly in-flight slots. The default path remains off.

Costs: native per-heap metadata and an 8 MiB upload map; a full map refresh
per used heap per submission. No asynchronous overlap, no performance claim.
No new typed nulls, resource/stride/raw-twin versioning or guest writer/table
integration. Existing low-slot in-place writes are unchanged. This is C's
submission-ownership checkpoint, not completion of all C/D requirements.

Linux x64 GCC 14.2: 4/4 native regressions passed normally and with ASan/UBSan,
including shared allocator non-overlap, replacement, snapshot sentinel,
fence-gated retirement and preservation of ordinary allocations at destruction.
The Windows installer repeats B's tests and adds a real renderer submission
readback test: change a synthetic high mapping after list recording, execute,
verify the new index and sentinel on GPU readback, erase, reexecute, verify
null and allocator recovery. This is a GPU map-buffer readback, not a game
shader sampling a high guest resource. Windows compilation and GPU results
are not known until the installer passes. No deployment or gameplay launch.

Next: connect actual high guest descriptor writes/copies, preserve per-version
COM ownership and stride/raw-twin state, make table and typed-null handling
correct, and validate high guest SRV/UAV/CBV accesses through the renderer.
Then restore async overlap with independent in-flight map storage and actual
fence registration before deleting superseded production paths.

## DESC.5BCD-D — high guest write/residency candidate (opt-in)

`VICTORY_GUEST_MAP=TILL` now extends logical guest tracking beyond the capped
identity prefix. Descriptor API writes/copies, pending replay, write-watch
byte copies, buffer sweeps, texture publication/remakes/flips and invalidation
use the high overlay. `HostHeap::count()` is still the contiguous physical
identity prefix; `guest_count()` is the logical tracking extent. Ordinary
physical tables, internal memory views and sampler indices are not remapped.

A high write reserves one slot in the same native allocator as ordinary
physical tables, writes the primary descriptor, optional raw twin and stride
at the reserved physical index, then publishes. Failed makes discard their
reservation. Known pending buffers get typed null versions; invalid records
erase the mapping. Replacement never overwrites a pinned slot. Rust retains
one version hold containing the exact COM resource and (where applicable) its
Shadow or HostTexture backing owner. The ownership mutex couples publication
and native snapshot capture. A frozen submission retains the old versions
until C's actual completed queue fence has been verified. No independent Rust
physical allocator or retirement clock is introduced. Low identity slots and
the disabled path retain their inherited behavior.

A high table is not a contiguous physical range: use the existing fresh
physical-table path, including selected indexed entries crossing the identity
prefix. A high guest's tracking is not suppressed because a table read it.

Validation: Linux x64 GCC 14.2 -O2/no LTO, all four native CTest regressions
passed normally and with ASan/UBSan. Added shared-pool exhaustion, failed
reservation, frozen old version and exact completed-fence reuse test. Windows
installer must compile the Rust changes, repeat A/B/C checks, compile the D
SM6.6 fixture, and run real high SRV/UAV/CBV reads, API and raw-byte copies,
ordinary-index collision, null replacement, stride, COM cancellation and
allocator reclamation checks. It runs the fixture again in a separate test
process with a deliberately smaller raw-twin layout (not the RTX production
layout). No Windows results are claimed until those tests actually pass.

Limits: no low-slot COW, no async submission overlap, no bounded working-set
admission/eviction. High pending nulls occupy pool slots; full pool is an
explicit fail-stop rather than aliasing a live descriptor. Unknown/stale
records still use the generic sentinel; known buffer nulls preserve supported
formats, texture nulls retain the inherited dimension-based fallback. Existing
texture upload/state/tiling and buffer refresh policies are not redesigned;
resource contents are not immutable snapshots, and UAV counters remain an
inherited limitation. The full map is copied per submission, and live high
versions consume CPU metadata and retain backing allocations. The fixture is
not gameplay, not proof of all texture/table/shader paths, and not an FPS
claim. Keep the default off; do not deploy until Windows validation and
separate workload/capacity testing are complete.
