
## RTX.1 - 20261203-224105-422
- Added versioned native DXR static backend and host-normalized instance packing (scalar, intrinsics, AMD64 AVX2); integrated only into the existing headless probe.
- Files: native/dxr_backend.{h,cpp}, native/dxr_instances.{h,cpp}, native/dxr_instances_amd64.S, native/dxr_instances_check.cpp, native/dxr_probe.cpp, native/dxr_scene.cpp, CMakeLists.txt.
- Passed CPU differential/invalid-input/canary tests, native SDK descriptor comparison, and 10 paired baseline/native GPU tests plus warmups. Original HLSL unchanged.
- GPU timings are for one triangle, one instance, two rays. CPU packing medians include input validation.
- Build: baseline 114.688 us; native 110.08 us; delta -4.02%
- Trace: baseline 12.288 us; native 12.288 us; delta 0%
- Update: baseline 17.408 us; native 17.408 us; delta 0%
- RTX.1 CPU median scalar 6.368 ns/instance
- RTX.1 CPU median intrinsic 6.377 ns/instance
- RTX.1 CPU median amd64 6.416 ns/instance
- Log: C:\Users\Koltin\AppData\Local\Temp\WOMBATVI-RTX1-20261203-224105-422.log; byte backups: C:\Users\Koltin\AppData\Roaming\wombat\diagnostics\RTX1-backup-20261203-224105-422.
- Unresolved: guest Xbox BVH representation and shader traversal translation, renderer-owned device/command-list integration, real geometry and persistent cache, production residency/fence retirement, BLAS update and large-scene testing. No production RT activation. No BC/K changes.
- Next: RTX.2 inspect the guest builder classification, memory/address handling, shader traversal and descriptor mapping; establish a faithful host geometry/instance source before restoring any pass.

## RTX.2 - 20261204-003951-830
- Source-pinned native scene DLL and renderer-owned headless test; existing device, direct queue, fence, event, submission lock and Host::new_list reused. No native queue or hidden wait. No production draw/guest changes.
- Files: native/dxr_scene.{h,cpp}, native/dxr_probe.cpp, CMakeLists.txt, crates/victory-gpu/{Cargo.toml,build.rs,src/host.rs,src/host/dxr_test.rs}.
- Passed CPU instance differential, 5 measured standalone/renderer pairs plus warmups, exact hit/miss reversal, and existing cold_texture_costs (GPU-backed marker present).
- RTX.2 MEDIAN standalone: build 112.640, trace 12.288, update+trace 17.408 us (n=5; first run excluded)
RTX.2 MEDIAN renderer: build 114.688, trace 12.288, update+trace 17.408 us (n=5; first run excluded)
- Log: C:\Users\Koltin\AppData\Local\Temp\WOMBATVI-RTX2-20261204-003951-830.log; backups: C:\Users\Koltin\AppData\Roaming\wombat\diagnostics\RTX2-backup-20261204-003951-830. CPU prepare/record includes allocation and pipeline creation, not comparable to RTX.1 record-only timings. Standalone uses OS runtime, renderer uses Agility 620; same adapter LUID verified, not a controlled speedup comparison. Synthetic scene only; no FPS claim.
- Unresolved: title submit/retirement integration, guest geometry/address mapping, guest shader traversal, real scenes, persistent cache/residency. Next: RTX.3 establish faithful guest geometry and instance source before enabling any pass.
## RTX.3-5 normalized fixture - 20261204-011121-545
- Native indexed XYZ/u32 mesh validation and exact snapshot comparison; fixed-capacity single BLAS/TLAS slot, same-device fence-gated reuse, in-place BLAS/TLAS updates, topology/lifetime rebuild. No guest format assumed.
- Files: native/dxr_geometry.h, native/dxr_geometry_check.cpp, native/dxr_scene.{h,cpp}, CMakeLists.txt, crates/victory-gpu/src/host/dxr_test.rs.
- Passed CPU geometry/cache policy and existing instance pack checks; existing RTX.2 standalone and renderer tests; 5 measured seven-submission cache sequences plus one warmup; cold_texture_costs regression marker present.
- RTX.345 MEDIAN cold: CPU record 1850.400, GPU build/refit 115.712, trace 12.288 us (n=5)
RTX.345 MEDIAN unchanged: CPU record 54.200, GPU build/refit 0.000, trace 34.816 us (n=5)
RTX.345 MEDIAN transform: CPU record 49.800, GPU build/refit 35.840, trace 9.216 us (n=5)
RTX.345 MEDIAN deform: CPU record 42.600, GPU build/refit 46.080, trace 9.216 us (n=5)
RTX.345 MEDIAN topology: CPU record 45.300, GPU build/refit 92.160, trace 9.216 us (n=5)
RTX.345 MEDIAN lifetime: CPU record 49.100, GPU build/refit 91.136, trace 9.216 us (n=5)
RTX.345 MEDIAN warm: CPU record 42.100, GPU build/refit 0.000, trace 34.816 us (n=5)
- Log: C:\Users\Koltin\AppData\Local\Temp\WOMBATVI-RTX345-20261204-011121-545.log; build root: G:\fortran\WOMBATVI\target\rtx2-20261204-003951-830; backups: C:\Users\Koltin\AppData\Roaming\wombat\diagnostics\RTX345-backup-20261204-011121-545. AS+scratch logical bytes exclude committed allocation overhead. Synthetic two-ray fixture; no gameplay FPS claim.
- Unresolved: actual guest geometry/command decode (RTX.3), multi-entry cache, eviction/residency and asynchronous retirement (RTX.4), real dynamic scenes and update-quality policy (RTX.5). Next: capture authoritative guest builder input and lifetime evidence, then connect normalized ABI without enabling unverified passes.
## RTX.7-9 headless budget and isolation - 20261204-011656-353
- Added same-adapter DXGI local budget admission, 64 MiB AS/scratch allocation-estimate cap, 256 MiB headroom reserve, one persistent scratch allocation and recorded action counters. Cap applies only to new AS/scratch allocations; provisional uploads, pipeline, query/readback and other resources excluded. No eviction or reservation guarantee.
- Files: native/dxr_budget.h, native/dxr_budget_check.cpp, native/dxr_scene.{h,cpp}, CMakeLists.txt, crates/victory-gpu/src/host/dxr_test.rs.
- Passed CPU budget policy (100000 differential cases), geometry/cache and instance packing; RTX.2 standalone and renderer regression; 5 measured seven-phase runs each for 1 and 4096 triangles plus warmups; cap and headroom denial/retry, scratch address and action counts; cold texture regression marker. Feature-off test binary has no DXR DLL import or DXR tests.
- RTX.8 MEDIAN 1 triangles cold: CPU record 1420.000, GPU build/refit 115.712, trace 13.312 us (n=5)
RTX.8 MEDIAN 1 triangles unchanged: CPU record 60.200, GPU build/refit 0.000, trace 35.840 us (n=5)
RTX.8 MEDIAN 1 triangles transform: CPU record 50.100, GPU build/refit 35.840, trace 9.216 us (n=5)
RTX.8 MEDIAN 1 triangles deform: CPU record 42.700, GPU build/refit 45.056, trace 9.216 us (n=5)
RTX.8 MEDIAN 1 triangles topology: CPU record 45.900, GPU build/refit 92.160, trace 9.216 us (n=5)
RTX.8 MEDIAN 1 triangles lifetime: CPU record 45.600, GPU build/refit 91.136, trace 9.216 us (n=5)
RTX.8 MEDIAN 1 triangles warm: CPU record 30.100, GPU build/refit 0.000, trace 33.792 us (n=5)
RTX.8 MEDIAN 4096 triangles cold: CPU record 1626.300, GPU build/refit 257.024, trace 12.288 us (n=5)
RTX.8 MEDIAN 4096 triangles unchanged: CPU record 116.800, GPU build/refit 0.000, trace 34.816 us (n=5)
RTX.8 MEDIAN 4096 triangles transform: CPU record 79.300, GPU build/refit 34.816, trace 9.216 us (n=5)
RTX.8 MEDIAN 4096 triangles deform: CPU record 74.100, GPU build/refit 99.328, trace 9.216 us (n=5)
RTX.8 MEDIAN 4096 triangles topology: CPU record 79.900, GPU build/refit 227.328, trace 9.216 us (n=5)
RTX.8 MEDIAN 4096 triangles lifetime: CPU record 75.100, GPU build/refit 226.304, trace 9.216 us (n=5)
RTX.8 MEDIAN 4096 triangles warm: CPU record 65.700, GPU build/refit 0.000, trace 34.816 us (n=5)
- Log: C:\Users\Koltin\AppData\Local\Temp\WOMBATVI-RTX789-20261204-011656-353.log; build root: G:\fortran\WOMBATVI\target\rtx2-20261204-003951-830; backups: C:\Users\Koltin\AppData\Roaming\wombat\diagnostics\RTX789-backup-20261204-011656-353. Synthetic geometry and two rays; no gameplay FPS claim.
- Unresolved: RTX.3 actual guest command decode, RTX.4 multi-entry cache and asynchronous retirement, RTX.5 real dynamic geometry, RTX.6 guest shader translation, RTX.7 global residency integration, RTX.8 real-world coverage, RTX.9 production activation. Next: establish authoritative guest geometry/shader semantics and fence ownership before enabling any guest RT pass.
## DESC.1 - 20261204-040423-772
- Source-pinned isolated C++20 descriptor allocator DLL and CPU tests in native/descriptor_allocator/. No root CMake, renderer, or production Rust changes.
- Passed 1,000,000 randomized operations across four variants, 320,000 concurrent allocation/release pairs, and standalone inherited Rust reference replay. SIMD requests fall back to packed scalar if unsupported; see actual backend in log.
- Preserves cursor search order, free and failed-run caching, batched releases, heap ID guard; overflow-safe clipping. Caller still owns fence and list lifetimes.
- Synthetic C ABI + mutex benchmark, ns/operation, five measured repetitions after warmup. Byte-array baseline is C++, not original Rust renderer.
MEDIAN workload=churn backend=0 ns_per_operation=19.5772
MEDIAN workload=churn backend=1 ns_per_operation=13.6975
MEDIAN workload=churn backend=2 ns_per_operation=13.686
MEDIAN workload=churn backend=3 ns_per_operation=13.6925
MEDIAN workload=long_scan backend=0 ns_per_operation=2556.15
MEDIAN workload=long_scan backend=1 ns_per_operation=579.529
MEDIAN workload=long_scan backend=2 ns_per_operation=237.683
MEDIAN workload=long_scan backend=3 ns_per_operation=297.534
- Log: C:\Users\Koltin\AppData\Local\Temp\WOMBATVI-DESC1-20261204-040423-772.log; build: G:\fortran\WOMBATVI\target\desc1-20261204-040423-772\build; archive: C:\Users\Koltin\AppData\Roaming\wombat\diagnostics.
- Unresolved: production FFI and list ownership, fence retirement, guest index remapping, shader translation and descriptor writes. No gameplay or FPS claims.
- Next: review Windows benchmark results and actual backend IDs; choose native variant and validate integration before enabling production. No automatic commit/push.

## DESC.2/3/4 - 20261204-044225-933
- Isolated native/descriptor_virtual: source-pinned DESC.1 allocator, dense guest map, generation-checked reserve/publish/discard/erase, single-queue fence retirement and immutable snapshots.
- CPU: 400,000 randomized operations across four requested backends; full 1,245,184 guest / 606,783 physical pool fill, retirement and reuse. Actual backend IDs in log.
- GPU: standalone NVIDIA SM6.6 typed buffer fixture, 16 physical slots / 4 pool slots; two queued snapshots, actual completion fence, 128 exact index/value readbacks, no premature reuse. Not a production renderer test.
- Snapshot cost: 4,980,736 bytes each, CPU copy only; no GPU or FPS speedup claim.
1: MEDIAN snapshot_copy backend=1 bytes=4980736 us=154.396
- Build: G:\fortran\WOMBATVI\target\desc234-20261204-044225-933\build; log: C:\Users\Koltin\AppData\Local\Temp\WOMBATVI-DESC234-20261204-044225-933.log; archive: C:\Users\Koltin\AppData\Roaming\wombat\diagnostics.
- Unresolved: multiple recording lists, actual renderer queue ownership, COM lifetime, typed nulls and all resource classes, raw twins, guest/internal classification, shader emitter/root signatures/cache keys, bounded dirty/paged snapshots, working-set admission.
- Next: renderer-owned integration fixture, then production activation only after correctness and performance tests. No production Rust removed; no automatic commit/push.

## DESC.5A - 20261204-045038-103
- Native dynamic allocation and batched release wired into HostHeap behind Windows x64 MSVC feature native-descriptors and WOMBATVI_NATIVE_DESCRIPTORS=TILL. AVX2 preferred; no duplicate occupancy array in native heaps. DESC.1 sources unchanged. Added read-only slot query for diagnostics.
- Files: native/descriptor_integration/, crates/victory-gpu/src/descriptor/host.rs, crates/victory-gpu/src/descriptor/host/native_allocator.rs, crates/victory-gpu/Cargo.toml.
- Native CPU regression and occupancy query passed; feature-off and feature-on Rust host tests, runtime-off and runtime-on, mandatory real host heap marker and PE import checks passed. Existing RTX test feature supplies Agility 620; no DXR test executed. No gameplay launch or app release deployment.
- Log: C:\Users\Koltin\AppData\Local\Temp\WOMBATVI-DESC5A-20261204-045038-103.log; build: G:\fortran\WOMBATVI\target\desc5a-20261204-045038-103; backups: C:\Users\Koltin\AppData\Roaming\wombat\diagnostics\DESC5A-backup-20261204-045038-103.
- Unresolved: guest mapping, production fence/list integration, shader indirection, full app build, gameplay performance and removal of Rust fallback. Next: DESC.5B guest descriptor write/copy integration audit. No commit/push.

## DESC.NUKE - 20261204-050029-152
- Windows x64 MSVC view heaps now use native C++20/AVX2 dynamic allocation unconditionally (packed scalar on unsupported CPUs). No runtime Rust fallback, duplicate occupancy array, Rust cursor/free/failed-run accounting or Rust release loop compiled on that target. Portable implementation retained for other targets; pure Rust search remains in tests. Legacy native-descriptors Cargo feature retained as no-op compatibility; legacy environment selector ignored. Samplers remain allocation-free.
- Root CMake includes mandatory wombatvi_descriptor_live target; README documents packaging. Files: CMakeLists.txt, crates/victory-gpu/Cargo.toml, crates/victory-gpu/src/descriptor/host.rs, crates/victory-gpu/src/descriptor/host/native_allocator.rs, native/descriptor_integration/README.md.
- Native CPU regression and occupancy query passed; real Windows host tests passed with FRAN, TILL and unset without native-descriptors feature; mandatory PE import verified in host test and full default-feature victory app build. Isolated app and native DLL staged, no release deployment or launch.
- DESC.6 gameplay validation deliberately skipped at user request. DESC.5B-D production guest remapping, native retirement integration and shader indirection remain unresolved; DESC.2-4 are headless fixtures only. Existing Rust list completion, resource ownership and descriptor writes remain authoritative. No FPS claim; physical descriptor heap limit unchanged.
- Log: C:\Users\Koltin\AppData\Local\Temp\WOMBATVI-DESCNUKE-20261204-050029-152.log; build: G:\fortran\WOMBATVI\target\desc-nuke-20261204-050029-152; backups: C:\Users\Koltin\AppData\Roaming\wombat\diagnostics\DESCNUKE-backup-20261204-050029-152. Next: review and push unstable manually; before gameplay deployment package the mandatory native DLL with the new app. No automatic commit/push.

## DESC.5BCD-A — concurrent map prerequisite
- Extended existing C++20 virtual map with v2 concurrent recording tokens, copy-on-write physical slots, per-slot pins and completed-fence retirement. v1 contract preserved. Shared implementation builds into wombatvi_descriptor_live. No new production Rust allocator.
- Corrected live diagnostics to use each initialized host heap's actual mirror count, report unread slots, and report capped partition accurately. Diagnostic census is tagged records, not evidence of shader sampling.
- Linux x64 GCC 14.2: four native tests passed at -O2/no LTO and again with ASan/UBSan; 400000 new randomized operations, 80000 threaded sequences; existing allocator and virtual map regression passed. Windows typed SRV fixture extended for newer-first submission; Windows build and GPU results must be recorded separately.
- Still NOT integrated: HostHeap guest writes/copies and COM ownership, HostList submission tokens, guest-only shader lookup/root signature/cache keys, typed nulls, bounded snapshot storage/residency. No gameplay fix or FPS claim. Next: implement renderer-owned descriptor mapping and snapshot binding without conflating guest and physical indices. No deployment or automatic commit/push.

- Windows validation: native regressions, v1/v2 typed SRV GPU fixtures, inherited dynamic host tests and isolated default-feature app build passed. Log: C:\Users\Koltin\AppData\Local\Temp\WOMBATVI-DESC5BCD-A-20261204-175135-844.log; build: G:\fortran\WOMBATVI\target\desc5bcd-a-20261204-175135-844; backup: C:\Users\Koltin\AppData\Roaming\wombat\diagnostics\DESC5BCD-A-backup-20261204-175135-844.

## DESC.5BCD-B — live guest-only lookup bootstrap
- Native immutable identity/null map; shader ResourceHeap leaves only, root SRV t251, inherited list retention, cache switch VICTORY_GUEST_MAP=1 (default off). No production high-index residency, no descriptor writer replacement, no dynamic pool change. Existing generic null typing and table paths remain limitations.
- Linux x64 GCC 14.2: 4/4 native tests passed at -O2/no LTO; 4/4 with ASan/UBSan. Windows validation recorded separately by installer.
- Next: versioned descriptor writes and resource/stride/raw-twin ownership, submit-time snapshot binding and actual fence registration, typed nulls, capacity and table integration. No gameplay or performance claim.
- Windows validation: native regressions, v1/v2 GPU fixtures, guest/physical lowering, strict DXIL and emitted GPU lookup, live map storage, inherited dynamic host tests and isolated default-feature app build passed. Log: C:\Users\Koltin\AppData\Local\Temp\WOMBATVI-DESC5BCD-B-20261204-181642-764.log; build: G:\fortran\WOMBATVI\target\desc5bcd-b-20261204-181642-764; backup: C:\Users\Koltin\AppData\Roaming\wombat\diagnostics\DESC5BCD-B-backup-20261204-181642-764.

## DESC.5BCD-C — shared native overlay and synchronous submission snapshots
- Native shared allocator identity/range validation; high mapping reservations share the physical dynamic pool. Low slots retain identity. Native map snapshots are frozen after live heap synchronization, retained by lists and collected after verified queue completion. Opt-in VICTORY_GUEST_MAP=1 disables late wait; default remains off.
- Linux x64 GCC 14.2: 4/4 native regressions passed normally and with ASan/UBSan, including shared overlay/fence tests. Windows validation pending installer.
- Remaining: production high-index writers/copies, per-version COM/stride/raw-twin ownership, typed nulls and tables, async overlap, gameplay validation. No performance claim or production Rust deletion.
- Windows validation: native regressions, v1/v2 GPU fixtures, guest/physical lowering, strict DXIL and emitted GPU lookup, live map storage, shared overlay and renderer submission readback, inherited dynamic host tests and isolated default-feature app build passed. Log: C:\Users\Koltin\AppData\Local\Temp\WOMBATVI-DESC5BCD-C-20261204-182751-788.log; build: G:\fortran\WOMBATVI\target\desc5bcd-c-20261204-182751-788; backup: C:\Users\Koltin\AppData\Roaming\wombat\diagnostics\DESC5BCD-C-backup-20261204-182751-788.

## DESC.5BCD-D — high guest descriptor write/residency candidate
- Opt-in high guest writes/copies, raw-byte sync, buffer/texture publication and invalidation use reserve/write/publish in the shared native allocator. Per-version COM and exact Shadow/HostTexture backing ownership, stride/raw-twin physical versioning and synchronous snapshot holds. Physical table indices remain distinct; selected indexed entries crossing the prefix use fresh physical tables. Low identity slots unchanged.
- Linux x64 GCC 14.2 -O2/no LTO: all four native CTest regressions passed normally and with ASan/UBSan, including new shared exhaustion and completed-fence reuse test. Windows Rust/DXIL/GPU validation recorded separately by installer.
- Still experimental: default off; full-pool fail-stop, no bounded working-set admission, generic unknown/stale nulls and inherited texture null/tiling/upload/state limitations, no low-slot COW or async overlap. No gameplay, deployment, FPS or phone-rendering fix claim.
- Windows validation: native regressions including shared exhaustion, v1/v2 GPU fixtures, guest/physical lowering, strict DXIL and emitted GPU lookup, live map storage, shared overlay and renderer submission readback, D production high SRV/UAV/CBV GPU fixture in normal and forced-twin test layouts, inherited dynamic host tests and isolated default-feature app build passed. Log: C:\Users\Koltin\AppData\Local\Temp\WOMBATVI-DESC5BCD-D-20261204-185647-522.log; build: G:\fortran\WOMBATVI\target\desc5bcd-d-20261204-185647-522; backup: C:\Users\Koltin\AppData\Roaming\wombat\diagnostics\DESC5BCD-D-backup-20261204-185647-522.

## SWITCH.1 - on/off switch values (2026-12-04)
- One parser, `victory_formats::switch` (also compiled into experimental-memory via #[path]): on = 1/on/true/yes; off = 0/off/false/no/unset/unrecognised; legacy TILL/FRAN/FRÅN still accepted. Replaces 11 TILL-only checks (BC7 native/compare, hybrid preload, preload cache, native detile, RAM offload, RAM stats, native residency, scheduler shadow, DXR test); dxr_probe.cpp has a matching parser.
- Launch-WOMBATVI-Experimental.ps1: parameters take On/Off (legacy values accepted) and write 1/0. launcher/Launcher.cs: options stored as on/off with load-time migration of saved TILL/FRAN, writes 1/0; removed duplicated Texture detile option and duplicated env line. Usage docs updated; historical results unchanged.
- VICTORY_RAM_PREFETCH and VICTORY_NVME_OFFLOAD are written by both launchers but read nowhere in crates/ or native/.
- Tests: victory-formats switch 2/2; experimental-memory (manifest path) passed; cargo check victory-gpu+victory-hle --all-targets default and hybrid-preload, victory-gpu --tests native-dxr-test: pass; g++ -fsyntax-only dxr_probe.cpp pass; csc launcher compile to scratch pass; launcher -Check with On/TILL/defaults/conflict verified. No release build, no gameplay run.
- Next: user-selected follow-up (phone diagnostics capture, guest-map slot exhaustion, or pipeline slot 0x218). No commit/push.
