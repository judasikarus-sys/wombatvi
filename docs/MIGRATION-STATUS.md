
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

## PUSH - unstable 82a7d07 (2026-12-04)
- Pushed signed bacafc2 (DESC.5BCD guest map) and 82a7d07 (on/off switches + clippy fixes) to origin/unstable. Signing needs Gpg4win gpg: git -c "gpg.program=C:/Program Files (x86)/GnuPG/bin/gpg.exe".
- main readiness: fast-forward possible (main + 5), but NOT ready. CI (windows-latest, cargo test --workspace) cannot load wombatvi_descriptor_live.dll: no CI/build.rs/bundle step builds or ships it (local repro STATUS_DLL_NOT_FOUND). Both CI clippy passes now clean locally.
- Local GPU tests on this PC abort without Agility (OS D3D12 lacks SM 6.6), e.g. ambient::the_passes_build; DESC5BCD-C/D now skip unless VICTORY_GUEST_MAP=1 (last harness pass 18:56 log).
- Next: make CI build/stage the descriptor DLL (and bundle script copy it), then rerun CI before merging to main. Release rebuild still pending.

## CI.DLL - native DLLs for CI and bundle (2026-12-04)
- .github/workflows/ci.yml: before Tests, msys2/setup-msys2 (UCRT64 gcc, gfortran, cmake, ninja) builds the root CMake project with -DWOMBATVI_TEXTURE_SCHEDULER=ON into $RUNNER_TEMP/native and runs ctest; Tests prepends that dir, native/descriptor_integration and ucrt64/bin to PATH. main's CI never built fox_bc7_entropy.dll either, although victory-gpu/formats already load it via raw-dylib.
- scripts/build-wombatvi-experimental.ps1: also copies wombatvi_descriptor_live.dll (already built by the root add_subdirectory) and its GCC runtime DLLs (libstdc++-6, libgcc_s_seh-1, libwinpthread-1).
- Local reproduction of the CI steps: cmake configure/build pass; ctest 5/5 pass. cargo test with those DLLs on PATH: DLL load errors gone; victory-gpu aborts (exit 3) on this PC because OS D3D12 lacks SM 6.6 (ambient::tests::the_passes_build, descriptor::host::audit_regressions::audit_shared_copy_stale, ...). Workspace excluding victory-gpu: 1 failure, victory-loader console_insn::tests::a_clzero_loop_becomes_plain_stores ("a jump", left 15 right 233); file not changed on unstable vs main, so it is pre-existing.
- Not verified: the CI workflow itself (gh not installed; not pushed), and whether windows-latest's D3D12/WARP offers SM 6.6.
- Next: commit + push to unstable when authorized and watch the CI run (CI runs on pull_request, so a PR unstable->main triggers it); investigate the clzero test; release rebuild.

## LOADER.1 - flaky victory-loader tests (2026-12-04)
- console_insn.rs patch_clzero: the one stub room (STUBS) was placed near the first patched loop; a later loop over 2 GiB away (jmp rel32 out of reach) was never patched, silently emulated each time. Now a new room is made near `at` when the current one is out of reach or full (old room kept: patched code jumps into it). Test failed 7/40 full-suite runs (stub room 0x7ff7... near the test exe, test page 0x1d0...).
- crash.rs memory_at_names_what_an_access_hit: accepts "copy-on-write, executable, in victory_loader-..." too (another test's code patch in the same image page); failed 1/60.
- Tests: victory_loader lib test exe 100/100 full runs pass; clippy -p victory-loader --all-targets (default and --all-features) -D warnings pass. Not committed; no push (user: local only).

## TESTS.1 - test suites run to completion on Windows 10 (2026-12-04)
- victory-gpu host.rs require_direct_heaps: in cfg(test) returns false instead of process::exit(3); create() then fails, host() is None, GPU tests take their existing no-host path. Game binary unchanged (still exits with the message). victory-gpu lib: 482 pass, 37 ignored, 1 fail (dynamic_desc_nuke_host_integration: deliberately "cannot silently skip a missing host").
- victory-shader validator.rs: Validator::load reads IDxcVersionInfo and refuses validators older than 1.6 (SM 6.6). SDK 10.0.19041's dxil.dll (1.5, the only one here) crashed with an access violation in emit::atomic_tests::heap_texture_atomic_widths.
- xtask policy.rs: allows native/**/*.S (GNU asm) and LICENSE-GPL-3.0. Remaining violations: tracked junk files `N` (a PGP signature block) and `h -LiteralPath $Path -Algorithm SHA256).Hash)<U+F022>` (less help text), both from a97f785; deleting them awaits user approval.
- victory-shader now reports 38 environment failures instead of crashing: ~33 "no SM 6.6 device available" (hardware false, warp true but no 6.6), 4 that require a validator (1.5 refused), 1 dxc -dumpbin 0x80aa000f. Needs a Windows 11/SM 6.6 OS runtime (test exes cannot load the Agility SDK) and a newer dxil.dll (VICTORY_DXIL).
- clippy --workspace --all-targets (default and --all-features) -D warnings: pass. Not committed; no push (local only).

## SM66.1 - GPU tests on Shader Model 6.6 on Windows 10 (2026-12-04)
- scripts/test-sm66.ps1 (new): copies the signed Agility 1.620 D3D12Core.dll (default target/release/D3D12) to target/debug/deps/D3D12, builds native DLLs (scheduler + DXR probe) into target/native-test, puts them on PATH, runs victory-shader --lib (WOMBATVI_DESC_SHADER_TEST_AGILITY=620) and victory-gpu --lib --features native-dxr-test (WOMBATVI_DXR_TEST_AGILITY=620, --skip host::dxr_test). Existing switches only; optional -Dxil sets VICTORY_DXIL. Logs: target/debug/logs/test-sm66-*.log.
- texture.rs an_uncommitted_tail_reads_as_zeros: retries with_pinned_source up to 1 s (it try_reads the mapping lock and is None while a parallel test holds it); failed 1/1 full runs before, passed alone.
- Results: victory-gpu 483 passed, 0 failed, 37 ignored (3x). victory-shader 289 passed, 4 failed: three need a validator >= 1.6 (only SDK 10.0.19041's 1.5 here) and interpolated_f16_... needs a dxc that dumps SM 6.6 (0x80aa000f). Next: a current DXC release's dxil.dll via -Dxil.
- 2026-12-04: DXC v1.10.2611 (dxc_2026_11_26.zip, Microsoft-signed dxc.exe/dxil.dll/dxcompiler.dll 1.10.2611.19) in target/dxc-v1.10.2611/x/bin/x64. `scripts/test-sm66.ps1 -Dxil target/dxc-v1.10.2611/x/bin/x64/dxil.dll`: victory-shader 293 passed, 0 failed, 4 ignored; victory-gpu 483 passed, 0 failed, 37 ignored. All green.

- 2026-12-04: test-sm66.ps1 runs cargo through `cmd /c ... > log 2>&1` (Windows PowerShell 5.1 turned cargo's stderr into fatal NativeCommandErrors under `*>`). powershell.exe -File run: shader 293/0, gpu 483/0.

## POLICY.C - xtask ported to C (2026-12-07, owner's decision overriding the "no language-only rewrites" rule)
- native/tools/: policy.h, policy.c (rules, same allowlist/exceptions/magic/size/NUL/hex-run checks and messages as xtask/src/policy.rs), policy_main.c (`wombatvi_policy [--staged] [--root DIR]`; git ls-files, or `git ls-files --stage` + `git cat-file blob <oid>` for --staged so no path goes through a shell; non-git directory walk skipping target/.git; finds .victory-root upward), policy_test.c (ported unit tests), CMakeLists.txt (standalone or via root add_subdirectory; tests wombatvi_policy_test and, if git is found, wombatvi_policy_repository).
- Removed: xtask/ (Rust), .cargo/config.toml (only the alias), workspace member, Cargo.lock entry. anyhow/clap/walkdir stay (used by victory and others).
- .githooks/pre-commit: `cmake --build target/policy --target wombatvi_policy` then `--staged`. scripts/install-hooks.ps1 (new, -GccBin default G:\msys64\ucrt64\bin; PATH's first gcc is FPC's i386 one) configures target/policy and sets core.hooksPath. Not run: core.hooksPath is currently unset, and the hook would block commits until the junk files go.
- CI: new "Asset policy" pwsh step runs the exe from the native build (msys2 shell has no git, so ctest there skips the repository test).
- Verified: C and Rust checkers report the same two violations (`N`, `h -LiteralPath ...`); --staged on a temporary GIT_INDEX_FILE: clean 0, fake DDS blob rejected (3 problems); hook via Git sh: exit 0; walk fallback; root CMake build + ctest 10/11 (only wombatvi_policy_repository, the junk files); clippy --workspace --all-targets --locked -D warnings: pass. CI unverified. Not committed.
- 2026-12-07: owner keeps `N` and `h -LiteralPath ...` for now (they are not hashes: a PGP signature block and less help text). Until removed, wombatvi_policy_repository and the CI "Asset policy" step fail on them.

## RT.RESIDENCY.1 - GPU-written textures vs streamed textures (2026-12-07; title-independent)
- Audit (static, current source): classification is by host resource flags (render target/depth/UAV: `resource::fills`, `texture::title_written`) plus `texture::host_wrote` for copy/resolve destinations. Every path that could replace or drop host contents checks them: `upload_from` returns early for host-written (texture.rs ~869); idle sweep `resource::let_go_idle` needs fills && !host_wrote; `back_to_card` needs !host_wrote and only sees PC-heap copies, which are made only for fills && no RT/DS/UAV flags (resource.rs ~3122); upload-ahead (`ahead::take`) refuses flags&0x7, host_wrote, alias_of. Placed non-RT views at a render target's address with same size/levels/layers/texel width are copied from the target (`resource::alias_of` + `texture::alias`).
- Fortran/C++ path: `fox_texture_plan_*`, k6/k7 are observational shadow only (no resource ownership); the Fortran RAM cache (`TextureRam`, fox_fram_*) has no caller in the game path, so it cannot hold or return render-target contents.
- No defect demonstrated in the default configuration; no production code changed.
- New test resource::tests::host_written_textures_keep_their_contents (resource.rs): through the title list API, 3 rounds of a pattern copied into (a) a title-filled texture and (b) a render target, then copied on as a source in the same list; host copies read back equal; sweep gate excludes both; sweeps keep the copies. Mutation check: disabling the upload_from host-written guard fails it (flags 0x0, round 0); guard restored.
- Results (SM 6.6 via Agility 620, target/native-test DLLs): victory-gpu lib with native-texture-scheduler,hybrid-preload: 487 passed, 0 failed, 37 ignored; reference (default features): 484 passed, 0 failed, 37 ignored. clippy -p victory-gpu --all-targets --all-features -D warnings: pass. Logs: target/rt-residency-*.log.
- Not covered / risks: shader SRV sampling and descriptor-slot reuse (no draw-level test); idle sweeps not driven end to end (600 s idle without pressure); placed views at a target's address that differ in size/levels/layers are only warned about and filled from title memory; placed views over memory a copy wrote ("HERO LEAD") likewise; upload-ahead (opt-in VICTORY_UPLOAD_AHEAD) job taken before a later host copy into the same texture could land after it (unproven, unchecked at job completion). Game-level visual validation not done (not in scope here).

## RT.AUTHORITY milestone 1: RT.A1, A2, A4 (+ their part of A5 and NUKE) (2026-12-07)
- RT.A1/A2 native registry: native/texture_registry/{texture_registry.h,.cpp} (C++20, shared_mutex), built into the mandatory wombatvi_descriptor_live.dll (native/descriptor_integration/CMakeLists.txt). Ids = title resource addresses; flags TARGET / HOST_WRITTEN; per-id range, stored shape, monotonic write epoch. `alias_v1`: targets starting at an address, the alike one with the newest epoch; `containing_v1`: every range holding an address (backward scan bounded by the longest range), newest epoch.
- Defects fixed (old Rust TARGETS_AT map): (1) several targets at one address kept only the newest made; releasing it lost the others; (2) containment looked at the nearest start below only, missing a longer earlier range. alias_of no longer dereferences the candidate target (shape stored natively).
- Rust: new crates/victory-gpu/src/texture/registry.rs (FFI only). Removed TARGETS_AT (resource.rs), HOST_WRITTEN and HOST_WRITTEN_AT (texture.rs). alias_of/placed_inside_target/host_written/host_wrote/placed_in_host_written/upload_from use the registry; registration at texture creation, forget in Drop before free.
- RT.A4: ahead.rs Job records the registry epoch at take; the copy worker drops superseded jobs (both paths, counter SUPERSEDED in the hybrid totals line); texture::host_written calls ahead::written -> listed(copy): cancels queued/prepared hybrid jobs or waits for a copying job's fence before the write is recorded.
- Tests: ctest rta_texture_registry (named cases incl. both old defects, 200,000-step differential vs brute force, 8 threads x 50,000 ops): pass. Rust: resource::tests::a_view_shows_the_target_written_last_at_its_address (would fail on the old map), texture::ahead::tests::an_upload_ahead_superseded_by_a_host_write_is_not_copied (mutation: without the check the job copies, Ok(true)): pass on GPU.
- Results: victory-gpu lib, SM 6.6 (Agility 620): Fortran config (native-texture-scheduler,hybrid-preload) 489 passed / 0 failed / 37 ignored; reference 486 / 0 / 37. Native ctest 11/12 (only wombatvi_policy_repository: the two kept junk files; dxr probe skip code). Workspace clippy -D warnings default and --all-features: pass. Not committed.
- Performance: not measured. host_wrote is now an FFI call + shared lock + hash lookup (was a Mutex<HashSet>); the sweep calls it per candidate texture.
- Runtime note: the game exe needs the rebuilt wombatvi_descriptor_live.dll (new raw-dylib imports); an old DLL fails to load it.
- NEXT (RT.A3 + HLSL part of A5): console layouts put smaller mips nearest the start (victory-formats Layout::bytes_from), so a view with fewer levels at a target's address does NOT share its first levels. Plan: match each view (layer, mip) to a target (slice, mip) by layout - equal byte offset relative to the target start (view start - target start + view slice*slice_size + mip offset), equal Mip records (width, height, depth, pitch, rows, tail), same swizzle/element/block class - as a native C++ function over level records from Rust; alias() copies the matched pairs via the through buffer; covers views at an offset (placed_inside_target cases) too. GPU test: HLSL pixel shader renders a procedural pattern into a target, read back through a partial-level / offset view.

## RT.A3.F - Fortran guest texture layout engine + exact subresource matching (2026-12-07; first RT.A3/A5 milestone)
- native/texture_layout/: texture_layout.f90 (module wombatvi_texture_layout, ISO_C_BINDING/BIND(C), no I/O/allocation/runtime calls), texture_layout.h (C ABI, static_assert sizes 40/48/864/16), texture_layout_stub.cpp (OFF build), texture_layout_check.cpp (native tests). Built into wombatvi_descriptor_live.dll; exports wombatvi_wtl_{available,layout,layout_batch,offset,bytes_from,footprint,plan}_v1. objdump: no libgfortran import.
- Port, not new rules: exact translation of victory-formats Layout::new/linear/tiled/offset/bytes_from (addrlib GFX10 placement, tails, thick blocks, MICRO patterns). render_xor (configure_render_xor) not ported: XOR/MSAA layouts are non-addressable (pattern -1), as in Rust without that config.
- Plan (wombatvi_wtl_plan_v1, target layout+start vs view layout+start): per view subresource (D3D12 order mip + slice*mips; 3D: mip) MATCHED target sub / OUTSIDE / CONFLICT / SUB_UNSUPPORTED. Match = same mode/element/block/samples, same absolute mip start, same width/height/depth/pitch/tail (padding rows excluded: found by the brute-force model); otherwise an exhaustive element-address comparison (<= 65,536 elements) for addressable thin pairs, since S and D (and others) coincide on small regions. XOR/MSAA: only same slice at same address. 3D: identical layout at same address only (partial 3D views SUB_UNSUPPORTED). Overlap by subresource footprint (tail mips: whole tail block; conservative).
- CMake: option WOMBATVI_FORTRAN_LAYOUT (native/descriptor_integration, default ON; OFF -> stub, available()=0, test exits 77). build-wombatvi-experimental.ps1: new -NoFortranLayout, passes gfortran when the engine is on.
- Tests: ctest rta_texture_layout: addrlib vectors (21 layouts: size, first tail mip, FNV hash of every element address) + hand-checked tail/volume addresses + named plans (fewer-levels view -> target mip i+1; array slice at an offset; other mode; outside; XOR; 3D) + 3,000 randomized plans (MATCHED identical, OUTSIDE disjoint): pass. Rust (test-only module crates/victory-gpu/src/texture/layout_engine.rs): 60,000 random descriptions incl. invalid ones vs Rust Layout (every field, bytes_from, every element address when <= 256 KiB); batch == single; 700 random view/target pairs vs a brute-force model on Rust Layout::offset (soundness + completeness: 626 matched, 2,197 conflicts, 9 matched across modes): pass. OFF configuration (target/native-nofortran): builds without a Fortran compiler, test skipped.
- Results: native ctest 12/13 (only wombatvi_policy_repository: the two kept junk files; dxr probe skip code). victory-gpu lib SM 6.6 (Agility 620): Fortran config 493 / 0 / 37 ignored; reference 490 / 0 / 37. clippy --workspace --all-targets -D warnings, default and --all-features: pass. Logs target/rta3-*.log, target/native-ctest.log.
- Performance (synthetic, release, i7-14700KF, ignored test layout_engine_cost, 2 runs): Rust Layout::new ~100 ns/layout; Fortran one call ~115 ns; Fortran batch ~89 ns; plan for a 2048^2 BC7 chain vs an 11-level view ~0.41 us (11/11 matched). Not gameplay.
- Found: target/release/wombatvi_descriptor_live.dll is a stale copy (2026-12-04); `cargo test --release` puts target/release first on PATH and fails with 0xC0000139. Left untouched (owner's call); the benchmark was run by invoking the test exe directly.
- Not done (RT.A3.C/H, rest of A5): no production caller yet (Rust layout_engine module is #[cfg(test)]); C++ D3D12 executor of plans; HLSL reinterpretation/extraction; HLSL pattern + sampling + readback GPU tests; upload race / memory-pressure / lifetime tests for alias copies. No Rust layout removed: victory-formats Layout drives detile/tile, uploads and readbacks throughout victory-gpu.
- NEXT: RT.A3.C - C++20 executor in wombatvi_descriptor_live taking (target ID3D12Resource, view ID3D12Resource, plan entries) and recording CopyTextureRegion per MATCHED pair with barriers on a caller-supplied command list; Rust alias()/alias_of call plan (layouts from registry_shape + Layout descs) instead of whole-texture matching for Unlike targets; then the HLSL GPU test (pattern per mip/layer, partial and offset views, exact readback).

## LICENSE.TOOLS - audit of native/tools (asset-policy checker, ex-xtask) (2026-12-07)
- Provenance (git blame at 82a7d07): xtask/src/policy.rs 298 lines readmet3xt-lab (Foxhound import) + 26 WOMBATVI (allowlist lines, 4209b52/54673d7); xtask/src/main.rs readmet3xt-lab + Yoshi-233. The C files are ports of that GPL-3.0-or-later code.
- Headers added: policy.h, policy.c, policy_main.c, policy_test.c -> `SPDX-License-Identifier: GPL-3.0-or-later` + derived-from/attribution/modification notice (ported to C17, 2026-12-07); CMakeLists.txt (original WOMBATVI) -> `AGPL-3.0-or-later`. No upstream notice removed; no relicensing of upstream-derived code.
- Code audit: rules/messages/exit behaviour match the Rust original (staged blobs now via ls-files --stage + cat-file instead of `git show :path`). Defect fixed: non-git directory walk joined paths with unchecked snprintf + strcat (silent truncation -> file skipped = policy bypass; strcat one-byte overflow at a full buffer); now join_rel/length checks stop with exit 2.
- Tests: wombatvi_policy_test pass; wombatvi_policy_repository fails only on the two kept junk files; walk fallback on a scratch non-git tree flags a planted DDS, skips target/. POSIX branch not compiled here.
- Open: Windows walk without long-path support skips subtrees beyond MAX_PATH silently (upstream ignored walk errors too). README says independent components are "AGPL-3.0-only" (texture_ram.f90 etc. carry that) while the owner's stated intent is AGPL-3.0-or-later. New RT files (native/texture_registry, native/texture_layout, registry.rs, layout_engine.rs, scripts/install-hooks.ps1) have no SPDX header; native/texture_layout/texture_layout.f90 is a port of victory-formats texture.rs, which carries AMD addrlib's MIT notice that the port does not yet reproduce.

## RT.A3.C + RT.A3.H + RT.A5 (focused) - Fortran-planned alias copies in production (2026-12-07)
- Production path: `resource::alias_of` asks `wombatvi_texreg_plan_v1` (native/texture_registry). For a target like the view at its start it gives the identity plan; otherwise, with plans on, the newest target holding the view start that has a guest layout (`wombatvi_texreg_describe_v1` at target creation) is planned by the Fortran engine (`wombatvi_wtl_plan_v1`). The plan is one entry per view level/layer: MATCHED / OUTSIDE / CONFLICT / SUB_UNSUPPORTED. `Alias { source, copies, complete }`.
- Execution: native/texture_alias/texture_alias.{h,cpp} (C++20, AGPL-3.0-or-later, in wombatvi_descriptor_live.dll), `wombatvi_alias_copy_v1`. It validates each MATCHED entry (subresource exists; no MSAA/depth; equal rows, row bytes, depth and RowPitch from GetCopyableFootprints) and copies target -> buffer -> view per subresource at 512-byte-aligned offsets. Buffer barriers: COMMON -> COPY_DEST -> COPY_SOURCE -> COMMON. Measure-only mode (null list) sizes the buffer.
- `texture::alias` (Rust): per-view buffer, grown when needed; list.keep(buffer) holds it until the fence. The target goes to COPY_SOURCE through the list's state tracking (first use: submit prelude), the view to COPY_DEST, and the target is restored to its target/UAV state.
- Callers (draw.rs, external.rs): complete plan -> alias copy instead of an upload from title memory. Partial plan -> upload from title memory first, then the alias copy, so the host's texels land last.
- Explicit handling: OUTSIDE entries keep the title-memory upload (title memory owns them). CONFLICT and SUB_UNSUPPORTED entries are counted (`ALIAS_STATS.conflict_parts`), logged once per shape pair, and never copied. A view with no MATCHED entry -> no alias (title memory, as before RT.A3). Rejected MATCHED entries are warned about (first 16). GPU-written contents are never replaced from title memory by this path: OUTSIDE/CONFLICT parts only receive title memory where they did before.
- New switch: `VICTORY_ALIAS_PLAN` (default on; `0`/`off`/`false`/`no`/`FRAN`/`FRÅN` turn off -> identity plans only). Parsed with `victory_formats::switch::off` (new `value_off`/`off`, test `explicit_off_values`). Existing `VICTORY_ALIAS_COPY=0/1` unchanged. Startup log line says whether the DLL has the layout engine.
- Removed superseded Rust: registry.rs `alias_v1` binding and `Alias` enum; texture.rs per-part footprint/copy code (`ALIAS_PARTS`). Remaining Rust: FFI bindings, state tracking, buffer cache; `victory_formats::texture::Layout` stays (detile/tile/uploads).
- HLSL (RT.A3.H): no production shader needed. Bit-for-bit reinterpretation between formats of one element size is a plain CopyTextureRegion through a buffer, so ordinary D3D12 copies provide the semantics. HLSL is used for validation only: crates/victory-gpu/src/texture/alias_check.hlsl (AGPL), `fill` writes (mip<<28 | layer<<24 | y<<12 | x) into every level and layer through UAVs, and `read` loads a view through an SRV into a raw buffer.
- GPU test `resource::tests::placed_views_read_the_targets_levels_and_layers_exactly`:
  - Target: R32_UINT 64x64, 7 mips, 4 layers, UAV. Views: RGBA8_UINT.
  - Cases and results: whole layer at layer 2: 7/7 matched. Smaller 32x32 6-level texture at the start: 6/6 matched. Level 1 of layer 1 at its own offset: 1/1. Two layers from layer 3, past the end: 7/14 (partial, OUTSIDE). SW_4KB_D view at the start: conflict, no copy, counted.
  - Each plan entry is checked against a brute-force model on Rust `Layout::offset`. 21 view subresources read back exactly, and the test asserts layout-engine plan statistics increased (production invokes Fortran).
  - Skips without a host GPU or without the engine.
- Native: texture_registry_check `plans()` (identity, layout plan, partial off, capacity, no layout, forget, statistics) prints PASS in both configurations.
- Results:
  - ctest target/native-test 12/13. The only failure is wombatvi_policy_repository (the two kept junk files); the dxr probe is skipped.
  - ctest target/native-nofortran 7/8: same failure; rta_texture_layout skipped (77).
  - victory-gpu lib (debug, SM 6.6, Agility 620), Fortran config: 494 / 0 / 39 ignored. Reference features: 491 / 0 / 38 ignored (run before the last test-only edits).
  - Against the OFF DLL: 493 passed, 1 failed (`the_engine_is_built`, the intended guard against a DLL built without the engine). The other engine tests and the GPU test print "not run".
  - clippy -p victory-gpu -p victory-formats --all-targets -D warnings, with features and default: pass.
  - Logs: target/gpu-fortran.log, gpu-ref.log, gpu-nofortran.log, alias-gpu.log, ctest-on.log, ctest-off.log, clippy-rta3c*.log.
- Overhead (ignored test `alias_planning_cost`, DEBUG build only, 20,000 calls). These numbers are unoptimized: Rust debug and native without CMAKE_BUILD_TYPE. Not gameplay.
  - alias_of with no target: ~0.25 us.
  - Identity: ~2.0 us.
  - Layout plan, 7 entries: ~2.0 us.
  - Layout plan, 14 entries: ~2.2 us.
  - Executor measure pass: ~1.4 us.
  - The release measurement is blocked (below).
- DLL (owner-authorized): target/release/wombatvi_descriptor_live.dll replaced by the target/native-test build. The previous copy is kept in target/rollback/wombatvi_descriptor_live-2026-12-04/ with HASHES.txt. "NIST-512" was taken as SHA-512 (Get-FileHash SHA512); SHA3-512 is not available in this PowerShell.
  - previous: D4892E31...8D3A3D
  - first replacement: BF59ED9F...3B0C8
  - current (after a header-only rebuild): 5A978BF8...8EBE8
- Blockers / open:
  - Release tests: stale native DLLs in target/release/deps shadowed the current build (see NATIVE.SYNC below); synced 2026-12-07. Release benchmarks remain BLOCKED by the Defender detection below.
  - Windows Defender flagged the release test exe victory_gpu-cfbadedfbfba3d43.exe (and a scratchpad copy) as Trojan:Win32/Bearfoos.A!ml (ML heuristic; the owner judges it a false positive). Not restored, no exclusion added.
  - Integration tests replay/replay_big do not link with native-dxr-test (D3D12SDKPath/Version unresolved); pre-existing, so --lib was used.
  - Not covered: draw-level partial-plan ordering on the GPU (upload, then copy) end to end; memory pressure with many alias buffers (one per view, dropped in texture::forget when the title releases the view; lists hold theirs until the fence); default guest-layout guesses when the layout field is 0 (depth Z_X, RT R_X, else 4KB_S) are assumptions. Game-level validation not done.
- Licensing: SPDX added. texture_layout.f90: GPL-3.0-or-later, derived from texture.rs, plus AMD addrlib MIT notice. texture_layout.h and _stub.cpp: AGPL. texture_layout_check.cpp: GPL (upstream vectors). layout_engine.rs: AGPL. registry.rs and scripts/install-hooks.ps1 still have no header.
- NEXT: see NATIVE.SYNC.

## NATIVE.SYNC - stale native DLLs in cargo's profile directories (2026-12-07)
- Audit (SHA-256, objdump -p exports, ucrt64 objdump; PATH's objdump is FPC's i386 build and cannot read PE32+):
  - target/release/fox_bc7_entropy.dll: 2026-12-03 11:01, 79 exports, SHA-256 4108F1E2...; built with WOMBATVI_FORTRAN_RAM=ON (fox_texture_ram_engine symbols); no k6/k7/prediction.
  - target/release/deps/fox_bc7_entropy.dll: 2026-12-03 14:28, 61 exports, SHA-256 0750318D...; oldest.
  - target/native-test/fox_bc7_entropy.dll: 2026-12-04 21:56, 73 exports, SHA-256 3C96643D...; current source (ninja: no work), FORTRAN_RAM OFF, TEXTURE_SCHEDULER ON, DXR_PROBE ON, no CMAKE_BUILD_TYPE, ucrt64 GCC/gfortran.
  - wombatvi_dxr_scene.dll: deps 2026-12-04 01:16 (E95B3CCF...) vs native-test 21:56 (146BC295...), same size and exports.
  - wombatvi_descriptor_live.dll: target/release == native-test (2AFC0A0A...).
- Cause of 0xC0000139: Windows loads DLLs from the exe's directory before PATH, so the test runners in target/release/deps used the stale fox_bc7_entropy.dll there. Determined from source, not from the (quarantined) exe. The raw-dylib imports of victory-gpu with native-texture-scheduler are:
  - fox_texture_plan_v1 and fox_texture_plan_adaptive_v1 (production, scheduler_shadow.rs:35/37);
  - wombatvi_k6_history_create/destroy/observe_v1 and fox_texture_plan_predicted_v1 (#[cfg(test)], scheduler_shadow.rs:158-161).

  The deps copy lacks all 6. Which one the loader reported first is not verified: that would need the exe's import table, and the exe is quarantined.
- Origin: no build.rs, script or CI step writes into target/*/deps; the copies were placed by hand (dates match the 2026-12-03/04 sessions). No record found.
- Prevention: new scripts/sync-native-dlls.ps1 (AGPL).
  - Reads every raw-dylib import from crates/ (28 for fox_bc7_entropy, 17 for wombatvi_descriptor_live, 10 for wombatvi_dxr_scene).
  - Refuses a source build that lacks any import.
  - Check mode (default, exit 1 on problems) reports stale copies in target/{release,debug}[/deps].
  - -Apply backs up and replaces only existing stale copies, verifying SHA-256, with a manifest in target/rollback/native-sync-<time>/.
  - Reads DLLs only and never runs an executable.
  - Run it after rebuilding native code and before release tests.
- Applied (owner-authorized, 2026-12-07 15:08), target/release/deps only; backups and MANIFEST.txt in target/rollback/native-sync-20261207-150834/:
  - fox_bc7_entropy.dll 0750318D... -> 3C96643D...
  - wombatvi_dxr_scene.dll E95B3CCF... -> 146BC295...
  - Re-check: current.
- Deliberately not replaced: target/release/fox_bc7_entropy.dll. It exports every production import and lacks only the 4 test-only ones, which test runners in deps no longer load from there. Replacing it with the native-test build would silently switch that copy's RAM-cache backend from Fortran (FORTRAN_RAM=ON) to C++. Owner decision. target/release/wombatvi_descriptor_live.dll was replaced earlier (rollback in target/rollback/wombatvi_descriptor_live-2026-12-04/).
- Defender: the release test runner victory_gpu-cfbadedfbfba3d43.exe was detected as Trojan:Win32/Bearfoos.A!ml (ML heuristic; events 1116 at 14:46:27-14:46:59 on reads by cmd.exe and objdump), and a scratchpad copy was quarantined. The owner judges it a likely false positive. Nothing was restored, re-created or executed, and no exclusion was added. Release benchmarks are BLOCKED until the detection is resolved (a new release build would produce a new runner, which must not be run until then).
- Debug/synthetic results after the sync:
  - victory-gpu lib: Fortran config 494/0, reference 491/0, against the OFF DLL 493/1 (the intended engine guard).
  - victory-formats 46/0.
  - native ctest 12/13 (on) and 7/8 (off); the only failure is the policy test on the kept junk files.
- NEXT: resolve the Defender detection (owner: submit the sample to Microsoft or confirm otherwise), then the release overhead run (`alias_planning_cost`, `layout_engine_cost`). Then a memory-pressure test for alias buffers and a draw-level partial-plan GPU test. Owner decision on target/release/fox_bc7_entropy.dll (Fortran RAM build).

## WOMBAT.BOOL - TILL/FRAN for WOMBATVI's on/off switches (2026-12-07)
- Reverses the canonical direction of 82a7d07 ("Use 1/0 on/off switches; accept legacy TILL/FRAN"): TILL = on, FRAN = off (FRÅN accepted), case-insensitive, surrounding white space ignored. Legacy 1/0 and on/off, true/false, yes/no are still accepted (documented as legacy). Unset/empty = default. Any other value is REJECTED: reported once per variable and the switch keeps its default (previously: silently off, or on in victory-gpu's upstream parser).
- Ownership rule (no blind replacement): a switch is WOMBATVI-owned if its name was introduced by a judasikarus-sys commit or exists only uncommitted (git log -S over crates/native/scripts/launcher; 28 of 501 VICTORY_/WOMBATVI_/FOX_ names, list in target/wombat-bool-owned.txt).
  - Boolean: VICTORY_ALIAS_PLAN, BC7_COMPARE, BC7_NATIVE, GUEST_MAP, HYBRID_PRELOAD, NATIVE_DETILE, NATIVE_RESIDENCY, PRELOAD_CACHE, RAM_OFFLOAD, RAM_STATS, TEXTURE_DIRECT_WATCHED, TEXTURE_REFRESH_PROFILE, TEXTURE_SCHEDULER_SHADOW; WOMBATVI_NATIVE, WOMBATVI_RAM_OFFLOAD, WOMBATVI_DXR; test-only WOMBATVI_DESC_D_TEST_TWINS, FOX_BC7_BENCH; written but not parsed anywhere: VICTORY_RAM_PREFETCH, VICTORY_NVME_OFFLOAD.
  - Not boolean, unchanged: PRELOAD_WORKERS, RAM_BACKEND, RAM_POLICY, RAM_CACHE_GB (both prefixes), WOMBATVI_DESC_D_DXIL (path), *_TEST_AGILITY (SDK version). CMake ON/OFF, ABI flags and numeric settings untouched.
- Parsers:
  - Rust: crates/victory-formats/src/switch.rs rewritten: parse() -> Result<Option<bool>, Invalid>, get/on/off/first_on, spelling(bool), report-once with set_reporter()/rejected().
    - Also compiled by #[path] into experimental-memory (as before) and, new, victory-shader (no victory-formats dependency).
    - victory-gpu host creation connects the reporter to tracing::error.
  - Fixed: VICTORY_TEXTURE_DIRECT_WATCHED and VICTORY_TEXTURE_REFRESH_PROFILE were read by victory-gpu's upstream crate::switch (any value but 0 = on, so FRAN turned them ON); now victory_formats::switch.
  - VICTORY_GUEST_MAP: 7 ad hoc == "1" reads (victory-gpu descriptor/host.rs, host.rs; victory-shader emit/lower.rs, emit/shader.rs) now use the parser. The shader-cache key hashes the raw value, so TILL and 1 cache separately (harmless).
  - WOMBATVI_DESC_D_TEST_TWINS and FOX_BC7_BENCH (tests) use the parser.
  - C/C++: new native/common/wombat_switch.h (C17 and C++, header only; UTF-8 and Windows-1252 Å, since getenv returns the ANSI code page). native/dxr_probe.cpp uses it: invalid WOMBATVI_DXR exits 2 (fail) instead of skipping.
  - Fortran and C: no environment reads (audited: no get_environment_variable/getenv).
  - PowerShell: new scripts/WombatSwitch.ps1 (ConvertFrom-/ConvertTo-/Get-WombatSwitch; FRÅN built from its code point for PS 5.1).
- Launchers:
  - scripts/Launch-WOMBATVI-Experimental.ps1: ValidateSet TILL/FRAN/FRÅN (+ legacy On/Off), defaults FRAN, prints and writes TILL/FRAN for owned switches. Upstream VICTORY_THIN/THIN_BAKE/TEXTURE_NO_WAIT/STREAMLINE_PRESENT/DSTORAGE_WORKERS keep their numbers. It dot-sources WombatSwitch.ps1, which build-wombatvi-experimental.ps1 now copies into the bundle's scripts/.
  - launcher/Launcher.cs: writes TILL/FRAN for VICTORY_RAM_OFFLOAD/RAM_STATS/RAM_PREFETCH/NVME_OFFLOAD/HYBRID_PRELOAD/PRELOAD_CACHE/NATIVE_DETILE. Upstream values and the launcher's own on/off settings storage are unchanged.
  - Compatibility: every victory.exe accepts TILL/FRAN (pre-82a7d07 builds read TILL only; later builds accept it as legacy), so the new launchers work with old binaries too.
- Docs: README "On/off switches (WOMBAT.BOOL)"; experimental-memory/README.md; docs/plan-a-native-engine.md, plan-e-native-engine.md, texture-ram-offloading.md, experimental-bc7.md, experimental-preload.md; native/descriptor_integration/README.md; test/skip messages (WOMBATVI_DXR=TILL, VICTORY_GUEST_MAP=TILL). README-fxceless.md (upstream switches) unchanged.
- Tests:
  - Rust victory_formats::switch: 5 tests (canonical, legacy, empty, 19 rejected spellings, variable read + report once). They also run in victory-shader (pass) and experimental-memory (5 and 6 passed).
  - C: ctest wombatvi_switch_test (same table incl. Windows-1252): pass. Probe: WOMBATVI_DXR=enabled -> rejected, exit 2; =FRÅN from PowerShell -> skip.
  - PowerShell: scripts/test-wombat-switch.ps1 (all spellings, env, script parse, launcher ValidateSet/defaults): pass in pwsh 7.6.4 and Windows PowerShell 5.1 (run with process-scoped -ExecutionPolicy Bypass).
  - C#: Launcher.cs compiles (csc, into target/wombat-bool-check; not run); no C# test harness.
- Results:
  - workspace clippy -D warnings, default and --all-features: pass. experimental-memory clippy --all-features: pass (after a type_complexity fix).
  - victory-gpu lib (Fortran config): 494/0. victory-hle lib (hybrid-preload): 183/0.
  - victory-shader lib with WOMBATVI_DESC_SHADER_TEST_AGILITY=620: 294/4. The 4 fail on the toolchain: Windows SDK dxil.dll is validator 1.5 and SM 6.6 needs 1.6, plus `dxc -dumpbin` 0x80aa000f. The guest-map test fails at loading the validator, before any switch is read.
  - native ctest 13/14 (policy junk files only).
- Open:
  - Upstream switches read by victory-gpu's crate::switch (VICTORY_D3D12_DEBUG, VICTORY_PANEL, VICTORY_GPU_TIMING, ...) still treat any value but 0 as on, so FRAN turns them ON. Left as upstream semantics (owner decision); README warns.
  - The C# launcher's UI and settings keep On/Off words.
- RT.A3 status unchanged (see the entries above); release benchmarks still BLOCKED (Defender).

## WOMBAT.BOOL.2 - 2026-12-07
- Scope: upstream runtime on/off reads migrated to `victory_formats::switch`. Resolves WOMBAT.BOOL's open item: FRAN/FRÅN no longer turn any runtime switch on.
- Audit: 336 boolean-style read sites over 290 names (target/wombat-bool2-sites.csv, wombat-bool2-names.csv).
  - Mechanical exact-form transform: 241 sites (default_on 122, on 107, off 11, !on 1; log target/wombat-bool2-transform.txt).
  - About 40 manual sites. The rest are not booleans: numbers, paths, file formats, examples/, build.rs, test-set mode values.
- victory-gpu `crate::switch`:
  - `on()`, `toggled!` and `asked_for!` delegate to the shared parser. `crate::ab` A/B bits are kept.
  - New `toggled!(name, values)` arm for value-carrying settings (VICTORY_GUARD_REST µs).
- New `victory_formats::switch::normalized(name)`: on spellings become "1", off spellings "0", other values pass through trimmed and are not rejected.
  - Used for multistate/numeric settings: STALE_TEXTURES, INDIRECT_BATCH, LATE_WAIT, CARD_AWAKE, ASYNC_QUEUE, COPY_OVER_TITLE, PICKED_WRITES, TEXTURE_BACK, PAGE_WRITES, SOFT_VIEWS, DEPTH_TWINS, ALIAS_COPY, TEXTURE_SWEEP, TEXTURE_KEEP, RELAY, HEAP_SYNC, WALLS_TRACE (gpu + hle dstorage), D3D12_DRED, PROCESS_PRIORITY, HDR_INFO, WAVE_LOCAL, WAVE_WIDE.
- Other single sites:
  - ROOT_SRV_DIRECT = !on: TILL/1 gives root descriptors, FRAN bounded.
  - ASYNC_SUBMIT, REPLAY_LEAN, TIMER_LOG (apps): on.
  - Streamline: on() closures; DLSS_REACTIVE and FRAMEGEN_HUDLESS default_on; STREAMLINE_LOG ignores off values.
  - FG_RECT: off values.
  - Test toggles: BENCH_WARP, TEST_UNWATCHED, TEST_D3D_DEBUG.
- Unchanged: AUDIO_CAPTURE, DSTORAGE_LOG, SHADER_CENSUS, TEXTURE_BUDGET_MB, TEXTURE_ROOM_PERCENT, HELPER_PRIORITY, REPLAY_VENDOR, REPLAY_STEPS, EXIT_CHILD, FRAMEGEN_FRAMES, HEAP_SYNC_EARLY, DLSS_MODE/PRESET, examples/, build.rs.
- Behaviour changes (README "On/off switches"):
  - A rejected value is reported once and keeps the default; upstream, `2`/`x`/`FRAN` turned many switches on.
  - Values are trimmed.
  - Presence-only switches (D3D12_DEBUG, GPU_TIMING, CAPTURE_WORLD, REPLAY_GBV, REPLAY_PEEK, WAVE_WHY, MESH_OUTPUT_STRICT, DESC_WHY, STRICT_JOINS) need an on value.
  - The shader cache key hashes the raw value, so TILL and 1 get separate cache entries.
- Old-binary compatibility, checked from source (no binaries run):
  - At f0d17fe and a97f785 the launcher-written switches are on only for TILL (case-insensitive); FRAN and anything else is off. 82a7d07 adds 1/on/true/yes.
  - New launcher with old binary: same meaning. Legacy `1` does nothing before 82a7d07.
  - Existing executables, byte scan: target/release/victory.exe (2026-12-04 05:02) contains none of the launcher-written switch names, so those features are not in that build. target/debug/victory.exe (21:13) has the 82a7d07 parser.
- Tests:
  - New: victory-formats `multistate_values_are_normalized_not_rejected`. victory-gpu switch tests `fran_never_switches_on` and `other_values_are_rejected_not_on`.
  - cargo check --workspace --all-targets, default and --all-features: pass.
  - clippy -D warnings, workspace default and --all-features, and experimental-memory: pass.
  - victory-formats lib 49/0 (5 ignored). victory-hle lib 181/0 (2 ignored) + 1. experimental-memory 6/0.
  - victory-gpu lib (native-dxr-test, native-texture-scheduler, hybrid-preload; Agility 620; --skip host::dxr_test): 493/0, 39 ignored. This ran against target/native-test (FORTRAN_RAM=OFF DLLs); see NATIVE.SYNC.2.
  - Without native-dxr-test: 489/1. dynamic_desc_nuke_host_integration needs an SM 6.6 host by design, as recorded above.
  - victory-shader lib (DESC_SHADER agility 620): 295/4. The same 4 validator/toolchain failures: see SM66.VALIDATOR.

## NATIVE.SYNC.2 - 2026-12-07
- Separate build: target/native-production.
  - UCRT64 GCC/G++/GFortran 16.2.0 (x86_64-w64-mingw32), Ninja.
  - Options: WOMBATVI_FORTRAN_RAM=ON, FORTRAN_LAYOUT=ON, TEXTURE_SCHEDULER=ON, NUMERICAL_CHECK=OFF, DXR_PROBE=OFF (as in the bundle script). Verified in CMakeCache.txt.
  - Logs: target/native-production-{configure,build,ctest}.log.
- fox_bc7_entropy.dll:
  - PE32+, x86-64. 771,974 bytes, 180 exports.
  - SHA-256 30131A0377A8163813714620312D82147CA91584B12E2024436C3A3D1C6A4707.
  - Fortran RAM engine linked in: 22 fox_fram_/texture_ram_engine symbols. libgfortran is static: no gfortran DLL import.
  - Texture scheduler: 9 fox_texture_plan_/k6/k7 exports.
  - Imports only KERNEL32, api-ms-win-crt-* and libwinpthread-1.
  - For comparison, target/native-test (FORTRAN_RAM=OFF) has 0 engine symbols. It was not used as a substitute.
- wombatvi_descriptor_live.dll:
  - PE32+, x86-64. 90,920 bytes.
  - SHA-256 60ECAB0DB5A0EC30314FE30166F46B0AE2CCC44842CA4B34AFDB0EA613250E7A.
  - Fortran texture_layout module linked: 44 _MOD_ symbols.
  - Imports KERNEL32, CRT, libgcc_s_seh-1, libstdc++-6, libwinpthread-1.
- ABI and exports: scripts/sync-native-dlls.ps1 -NativeDir target/native-production (check only). The production build exports every Rust raw-dylib import (28 and 17).
  - target/release/fox_bc7_entropy.dll is STALE: it lacks 4 test-only imports (predicted_v1, k6 x3).
  - target/release/deps copy and target/release/wombatvi_descriptor_live.dll: different hashes, but lack nothing imported.
  - wombatvi_dxr_scene.dll is not built (DXR_PROBE=OFF, by design).
- Loaded tests, debug profile only. PATH order: native-production first, then native-test only for wombatvi_dxr_scene.dll. No copies exist in target/debug/deps.
  - victory-gpu lib (native-dxr-test, native-texture-scheduler, hybrid-preload; Agility 620; --skip host::dxr_test): 493/0, 39 ignored. the_engine_is_built passes. Log target/sync2-gpu-prod.log.
  - victory-hle lib (hybrid-preload): 183/0, 3 ignored, default REFERENCE backend.
  - victory-hle lib with VICTORY_RAM_BACKEND=FORTRAN (existing value setting): 183/0, and the log shows "Active texture RAM backend: FORTRAN".
  - Native ctest 9/10. Only wombatvi_policy_repository fails: the 2 kept junk files `N` and `h -LiteralPath ...`.
- Backup, no replacement: target/rollback/native-sync2-20261207-160007/ holds copies of target/release/fox_bc7_entropy.dll (SHA-256 4108F1E2…), target/release/deps/fox_bc7_entropy.dll (3C96643D…) and target/release/wombatvi_descriptor_live.dll (SHA-512 5A978BF8…, matching the recorded current value).
  - MANIFEST.txt has SHA-256 and SHA-512 for the backups and the two candidates.
  - target/release was NOT replaced: awaiting explicit authorization.
- Note: scripts/build-wombatvi-experimental.ps1 does not pass -DWOMBATVI_TEXTURE_SCHEDULER=ON, so its bundle DLL lacks the k6/k7 scheduler exports. Not changed.
- NEXT (after authorization): `scripts/sync-native-dlls.ps1 -NativeDir target/native-production -Apply`. It backs up again and replaces the stale target/release copies. Then rerun its check. Release test executables stay blocked (Defender).

## SM66.VALIDATOR - 2026-12-07
- Validator actually loaded by the 4 failing victory-shader tests: VICTORY_DXIL is unset (process, user and machine scope), so `Validator::default_path` (emit/validator.rs) picks the newest `C:\Program Files (x86)\Windows Kits\10\bin\<ver>\x64\dxil.dll`.
  - The only SDK installed is 10.0.19041.0, so the loaded DLL is C:\Program Files (x86)\Windows Kits\10\bin\10.0.19041.0\x64\dxil.dll.
  - It is loaded by full path through LoadLibraryW. File version 10.0.19041.685, Microsoft-signed (Valid).
  - IDxcVersionInfo reports validator (1, 5).
- Required: MIN_VERSION (1, 6). Shader Model 6.6 is DXIL 1.6, which needs validator 1.6 or newer. 3 tests fail on loading the validator: desc5bcd_b_gpu_emitter_lookup, immediate_sampler_slots_distinguish_comparison_uses, quad_neighbours_at_a_triangles_edge_are_read.
- 4th test, interpolated_f16_writes_the_op_sel_half_with_modifiers: `dxc -dumpbin` uses VICTORY_PC_DXC (unset), so the dxc.exe beside that dxil.dll (same SDK, 10.0.19041.685). It fails with HRESULT 0x80aa000f on an SM 6.6 container. The exact DXC error name is unverified (no dxcerrors.h locally).
- No newer official validator is present locally. Checked: Windows Kits (19041 only), Visual Studio dirs, NuGet microsoft.direct3d.dxc (absent), Microsoft GDK (absent), target/*/D3D12.
- Official Microsoft fix (not installed: needs owner approval). One of:
  - A signed DirectXShaderCompiler release from github.com/microsoft/DirectXShaderCompiler/releases (SM 6.6 since v1.6.2104; bin\x64\dxil.dll + dxc.exe).
  - The Microsoft.Direct3D.DXC NuGet package.
  - A newer Windows SDK, which default_path then picks automatically.
  - After installing a release: check `Get-AuthenticodeSignature` = Microsoft. Set VICTORY_DXIL=<dir>\dxil.dll and VICTORY_PC_DXC=<dir>\dxc.exe, or pass `scripts/test-sm66.ps1 -Dxil <dir>\dxil.dll`. Then rerun `cargo test -p victory-shader --lib` with WOMBATVI_DESC_SHADER_TEST_AGILITY=620.
- The tests are not skipped or suppressed. Current result: 295/4.

## RT.A3 (synthetic, continued) - 2026-12-07
- Against the production DLLs (debug): resource placed_views_read_the_targets_levels_and_layers_exactly; layout_engine the_engine_is_built, batched_layouts_equal_single_ones, alias_plans_match_a_brute_force_model, layouts_equal_the_rust_layout_for_random_descriptions: pass. Benches alias_planning_cost and layout_engine_cost ignored.
- Native rta_texture_registry and rta_texture_layout ctest: pass.
- Not done (new test development): alias-buffer memory-pressure test; draw-level partial-plan GPU test.
- Release benchmarks: still BLOCKED (Defender detection unresolved).

## NATIVE.PRODUCTION - 2026-12-07 (authorized)
- Replaced the stale release DLLs with verified target/native-production builds via `scripts/sync-native-dlls.ps1 -NativeDir target/native-production -Apply`. The script backs up first.
- Rollbacks kept, each with a MANIFEST:
  - target/rollback/native-sync2-20261207-160007: pre-replacement copies, SHA-256 + SHA-512.
  - native-sync-20261207-161022 and native-sync-20261207-164412.
- Current release copies (verified against the build, SHA-512 equal):
  - fox_bc7_entropy.dll (release and release/deps): 771,974 bytes, SHA-256 30131A03…4A6707.
  - wombatvi_descriptor_live.dll: 90,732 bytes, SHA-256 45F8D37A…395AE. This is the build with the registry lock fix (RT.A3 below). It replaced the first 60ECAB0D… copy installed earlier today.
  - The sync check reports every copy current. Its only warning is wombatvi_dxr_scene.dll, which is not built (DXR_PROBE=OFF by design).
- Confirmed in the release copies: Fortran RAM engine (22 symbols), Fortran texture layout (__wombatvi_texture_layout_MOD_), native texture scheduler (9 fox_texture_plan_/k6/k7 exports). The CMake cache has FORTRAN_RAM, FORTRAN_LAYOUT and TEXTURE_SCHEDULER all ON. No reference or Fortran-disabled library was used.
- scripts/build-wombatvi-experimental.ps1:
  - Fortran RAM and texture scheduler now ON by default. `-FortranRam` is still accepted (a no-op). The opt-outs `-NoFortranRam` and `-NoTextureScheduler` are not for production.
  - New gate before any DLL is packaged:
    - CMakeCache values must match the request.
    - Every Rust raw-dylib import must be exported, checked by sync-native-dlls.ps1 with the new `-Names` parameter and an absolute `-NativeDir`.
    - Marker symbols must be present: `__fox_texture_ram_engine_MOD_evict`, `wombatvi_k6_observe_v1`, `__wombatvi_texture_layout_MOD_`.
  - Gate tested by extracting the block: native-production passes, and native-test is rejected ("WOMBATVI_FORTRAN_RAM=OFF, expected ON"). The full bundle build (release cargo) was not run.

## SM66.VALIDATOR - resolved 2026-12-07
- Official DirectX Shader Compiler v1.10.2611 ("DX Compiler Release for November 2026", GitHub microsoft/DirectXShaderCompiler, published 2026-12-02, not a prerelease).
  - Installed to target/tools/dxc-v1.10.2611/ (isolated; the Windows SDK is untouched).
  - The zip SHA-256 c3a3a2ae…374f113 matches GitHub's published digest.
- dxc.exe, dxcompiler.dll, dxil.dll and dxv.exe all come from that release, file version 1.10.2611.19. Authenticode Valid, signer Microsoft Corporation, issuer Microsoft Code Signing PCA 2024.
  - SHA-256: dxc B72F208E…, dxcompiler 518CCA72…, dxil 5F85C590…, dxv 23382BB6…. Full list in MANIFEST.txt there.
- scripts/test-sm66.ps1: `-Dxil` now also sets VICTORY_PC_DXC to the dxc.exe beside it (same release), and restores it afterwards.
- Run: `scripts/test-sm66.ps1 -Dxil target/tools/dxc-v1.10.2611/release/bin/x64/dxil.dll -Dxc target/tools/dxc-v1.10.2611/release/bin/x64/dxc.exe`.
  - victory-shader: 299 passed / 0 failed / 4 ignored. The 4 validator/toolchain failures are fixed; none suppressed.
  - victory-gpu: 489/1 that run, then 490/0 on two reruns. The flaky test was descriptor::tests::records_copied_as_bytes_are_made_at_the_next_sync (3/3 alone, 2/2 rerun). Since the registry fix it passed in all 5 full runs below; its cause is unconfirmed.
- VICTORY_DXIL / VICTORY_PC_DXC are set per run (process scope), not machine-wide.

## RT.A3 - memory pressure and draw-level partial plan (complete)
- New tests in crates/victory-gpu/src/resource.rs (debug, SM 6.6, production DLLs):
  - `alias_buffers_are_one_per_view_reused_and_released_under_pressure`. 28 placed views over a GPU target. The 21 with exact sources get one copy buffer each (610 KiB) and reuse it in a second list. A failure injected on the test thread only (`texture::THROUGH_FAILS`, cfg(test)) means no copy is recorded and nothing is kept, while a view that already has its buffer still copies. Views released before their lists run hand their buffers back, the lists keep them alive, and the device is not removed. The 8 one- and two-level views with no plan are checked against the brute-force model, which agrees they have no exact source.
  - `a_drawn_partial_view_reads_the_target_and_title_memory_exactly`. A view spanning the target's last layer plus one layer past its end goes through the renderer's `draw::readable`, now pub(crate). Results: 5,461 texels from the target, exact although the upload brought zeros first, and 5,461 from title memory, exact.
  - Test hooks: `texture::through_of` and `THROUGH_FAILS` (cfg(test) only).
- Production bug found and fixed: native/texture_registry/texture_registry.cpp used std::shared_mutex, which on the MinGW-w64 toolchain is winpthreads' pthread_rwlock.
  - Called from Rust threads it deadlocked (gdb: all threads waiting in libwinpthread inside texreg mark/flags/forget, none holding the lock), crashed (0xC0000005), and lost a target's entry (flags 0x0 right after creation). In the GPU tests that showed up as missing alias plans.
  - Replaced with a Windows SRWLOCK adapter.
  - A/B in the same Rust probe, changing only the DLL: old lock 2 of 4 runs clean (1 hang, 1 access violation); SRW lock 16 of 16 clean.
  - New regression test `the_texture_registry_takes_concurrent_host_threads`: 8 threads × 20,000, with a 60 s deadlock watchdog.
  - Native check `contended()` added (8 Win32 threads × 100,000). It passes with both locks, so it is kept only as a contract check; the Rust test is the reproducer.
- Results:
  - victory-gpu lib (native-dxr-test, native-texture-scheduler, hybrid-preload; Agility 620; --skip host::dxr_test): 496/0, 39 ignored, in 5 of 5 parallel runs.
  - clippy -D warnings, workspace default and --all-features: pass.
  - Native ctest 9/10. The only failure is wombatvi_policy_repository, from the 2 kept junk files.

## WOMBATVI.BENCH - prepared, NOT run (Defender blocker)
- Audit against source (scripts/Launch-WOMBATVI-Experimental.ps1 → scripts/play-foxhound.ps1 → runtime):
  - Fortran RAM backend: `-RamBackend Fortran` → VICTORY_RAM_BACKEND=FORTRAN, read by preload.cpp (exact "FORTRAN"; needs a FORTRAN_RAM DLL, now in release). Only written with `-RamOffload TILL` or `-RamStudy`.
  - 16 GiB: `-RamCacheGB 16` → VICTORY_RAM_CACHE_GB=16 (dstorage_preload_cache.rs: default 16, max 16).
  - RAM offload: `-RamOffload TILL` → VICTORY_RAM_OFFLOAD=TILL (first_on WOMBATVI_/VICTORY_RAM_OFFLOAD). It requires hybrid preload and its disk cache FRAN, which the launcher enforces.
  - DLSS Balanced: `-Dlss balanced` → VICTORY_DLSS=1, VICTORY_DLSS_MODE=balanced, but only if `sl.interposer.dll` exists in the Streamline directory. Otherwise the play script silently runs without DLSS, so check the log.
  - Frame generation: set only by `-FrameGen`. Off when absent; FRAN is also passed explicitly (VICTORY_FRAMEGEN, VICTORY_FSR_FRAMEGEN; both read by switch::on).
  - Upload ahead: the play script defaults VICTORY_UPLOAD_AHEAD=1 (texture/ahead.rs, switch::on). The launcher's `-More` is merged last, so `VICTORY_UPLOAD_AHEAD='FRAN'` turns it off.
  - NVMe offload and RAM prefetch: the launcher writes VICTORY_NVME_OFFLOAD=FRAN and VICTORY_RAM_PREFETCH=FRAN. Neither has a reader in the runtime (inert labels).
  - 1440p: `-Resolution 1440` → VICTORY_NATIVE_1440P=1 (2560x1440 output; DLSS sets the scene size).
  - Texture synchronization: the RAM trial forces VICTORY_TEXTURE_NO_WAIT=0 (conservative; the play default is 1), VICTORY_THIN=1, THIN_BAKE=2, STREAMLINE_PRESENT=1, DSTORAGE_WORKERS=12.
- Frame rate: capped at 30 by default. The title sets a 33,333 µs interval (frame.rs), and neither script passes a rate.
  - Existing control: VICTORY_FRAME_INTERVAL_MS (victory-loader frame_rate.rs + victory-gpu frame.rs; 0 = no wait, which patches the title's limiter sites after a hash check) or VICTORY_FRAME_INTERVAL_US.
  - The command below uses VICTORY_FRAME_INTERVAL_MS='0'. The FOXHOUND baseline run must use the same value, or the comparison is invalid.
- Headless benchmark controls: there is no automated gameplay benchmark (no camera path or duration control).
  - VICTORY_BENCH_* drive ignored synthetic test benches (indirect, shadow, texture, dstorage).
  - VICTORY_GPU_TIMING is diagnostics-build only and serializes lists, so it is unsuitable.
  - The runtime logs `… fps, … ms/frame` and `frame times: … median/p95/p99` lines (host.rs).
  - Matched runs are manual: same save, camera path and duration.
- Exact command (validated with `-Check`, which prints the configuration and returns without launching):
```powershell
Set-Location G:\fortran\WOMBATVI
.\scripts\Launch-WOMBATVI-Experimental.ps1 -Game '<title executable or its folder>' -StreamlineDir '<Streamline SDK bin\x64>' `
  -Resolution 1440 -Dlss balanced -RamOffload TILL -RamCacheGB 16 -RamBackend Fortran `
  -Preload FRAN -PreloadCache FRAN -Backend FRAN -NativeDetile FRAN `
  -More @{ VICTORY_UPLOAD_AHEAD = 'FRAN'; VICTORY_FRAMEGEN = 'FRAN'; VICTORY_FSR_FRAMEGEN = 'FRAN'; VICTORY_FRAME_INTERVAL_MS = '0' }
```
  - Matched RAM-off control: the same command with `-RamOffload FRAN -RamStudy`. -RamStudy applies the same sync/THIN overrides; without it the control would run TEXTURE_NO_WAIT=1.
  - Do not pass -NoPrepare: shaders are prepared before the run. Separate cold runs (empty %LOCALAPPDATA%\FoxhoundExperimental\cache) from warm runs.
  - Log: %LOCALAPPDATA%\FoxhoundExperimental\victory\logs\foxhound-<time>.log (the launcher sets LOCALAPPDATA). The first line lists every switch.
  - Verify in the log: DLSS balanced active (Streamline found), "Active texture RAM backend: FORTRAN", RAM cache 16 GiB, frame interval override, no FRAMEGEN.
- Blockers:
  1. Defender detection unresolved: no release runs.
  2. target/release/victory.exe (2026-12-04 05:02, SHA-256 DC2311D6…4557) predates the RAM-offload switches. It contains none of their names, so the RAM trial would silently not run. It needs a release rebuild (`scripts/build-wombatvi-experimental.ps1`, or `cargo build --release -p victory --features native-bc7,hybrid-preload`) once release builds are cleared.
  3. Owner must confirm the FOXHOUND baseline used the same frame-interval setting.
- No measurements taken. Git HEAD 82a7d07, with all changes uncommitted.

## PLAN 30 / GAMEPLAY AUDIT (2026-12-07, read-only audit; no code changed)

Evidence: gameplay log `%LOCALAPPDATA%\FoxhoundExperimental\victory\logs\foxhound-20261207-205232.log` (title files not accessed).

Confirmed:
- Stale binary. The launcher runs `target/release/victory.exe` (2026-12-04 05:02, SHA-256 DC2311D6...). It predates 82a7d07 (WOMBAT.BOOL parser), bacafc2 (DESC.5BCD) and 01e3fb8 (RT.A3 / registry SRW lock). The log's `build unknown (b99f876b...)` line is the title executable's hash (`apps/victory/src/run.rs:151`), not the emulator's.
- FRAN read as on. In the Dec 4 binary a switch is on whenever it is not `0` (0d0fa7b `victory-gpu/src/switch.rs`, `texture/ahead.rs`). Every FRAN in that run was therefore on: UPLOAD_AHEAD (the job ran), HYBRID_PRELOAD, PRELOAD_CACHE, GPU_TIMING and others. The `(VICTORY_UPLOAD_AHEAD=1)` text is a hardcoded label (`ahead.rs:695`). The launcher forwarded FRAN correctly. `-NoPrepare` is forwarded (`Launch-WOMBATVI-Experimental.ps1:139`).
- RAM offload was not active. The log has no RAM-backend line, so the A/B/C RAM comparison has not been run yet.
- Ray tracing in gameplay: off. The title's BVH builder is gated by `VICTORY_BVH_BUILDER` (`pipeline.rs:331`, unset). 769 draws/frame are left out on purpose. Standalone DXR tests are a separate matter.
- Correctness warnings in the run:
  - 1295 draws/frame dropped without a host pipeline, 768 indirect; 769 of those are the intended RT omission. 29 pipelines use a creation method that is not implemented, at slot 0x218.
  - Host view heap capped at 1,000,000 while the title heap holds 1,245,184. Guest slots past the cap read a null descriptor; current source does the same unless the DESC.5BCD overlay is on.
  - 200 cases of "a texture picked by index changed after its upload with nothing to tell of it" (stale up to 176 frames).
  - VRAM full ("no room for more"; 18,388 textures waiting).
  - One compute shader without wave64->wave32 lowering.
- Frame time (5 s windows, 1440p DLSS balanced, Dec 4 binary): 11.5-14.4 fps in play, with 34-48 ms of submission preparation, of which 12.7-20.8 ms is copies.
- `sync-native-dlls.ps1:42` ignores `git grep` failure. Outside a git checkout it finds 0 imports and reports nothing missing. This is the likely source of the "zero imports" report.
- PE differences between production and deployed DLLs are only the TimeDateStamp, CheckSum and export timestamp (6 bytes).

Next action: P0 fixes (startup identity/effective-switch diagnostics; checker git failure and PE-normalized compare), then a release rebuild after the security sign-off, before any gameplay measurement or phone investigation run.

## PLAN 30 / P0 changes (2026-12-07)

The gameplay log of 20:52 came from the 2026-12-04 05:02 `target/release/victory.exe`: the log contains a message that was removed in bacafc2. The user's rebuild (17:40, SHA-256 8E84931B...) exists only in `target/experimental-build/release` and the bundle `target/foxhound-experimental`.

Changed:
- `apps/victory/src/identity.rs` (new), `main.rs`, `run.rs`, `build.rs`, `Cargo.toml` (windows-sys LibraryLoader). `victory run` now first prints:
  - the emulator path and SHA-256 (self-tested SHA-256, matches Get-FileHash);
  - the Git revision at build, whether it had uncommitted changes, and the features;
  - each WOMBATVI native DLL loaded (path and SHA-256, or "not loaded");
  - every `VICTORY_*` value with how an on/off reader takes it.
  - Limit: the "uncommitted changes" flag is refreshed on commit, checkout or a staged change, not on an unstaged edit.
- `crates/victory-gpu/src/texture/ahead.rs`: the upload-ahead summary prints the values read (UPLOAD_AHEAD and hybrid preload) instead of a fixed `=1`.
- `scripts/sync-native-dlls.ps1`:
  - throws when `git grep` fails or a DLL has 0 imports;
  - treats DLLs differing only in the PE TimeDateStamp, CheckSum and export timestamp as current;
  - the STALE line says "exports all N imports" instead of the ambiguous "lacks nothing imported".
- `scripts/Launch-WOMBATVI-Experimental.ps1`:
  - prints the executable's date and SHA-256;
  - in a Git checkout, refuses a `victory.exe` older than the last commit to apps/crates/Cargo.lock unless `-AllowStaleBuild` is given;
  - notes native DLLs newer than the exe.

Tests:
- `cargo test -p victory --bins identity`: 2/0.
- `cargo clippy -p victory -p victory-gpu --all-targets` (default and --all-features, -D warnings): clean.
- Checker:
  - production against release: current (timestamps only);
  - native-test against release: fox_bc7 STALE (code differs);
  - nofortran: rejected as a source;
  - copy outside Git: throws.
- Launcher `-Check`: refuses the Dec 4 exe; `-AllowStaleBuild` warns.
- Debug `victory run` on a missing title printed the identity block (UPLOAD_AHEAD=FRAN -> off).

Open:
- The bundle build uses `--features native-bc7,hybrid-preload`, without `native-texture-scheduler`, although CMake builds the scheduler ON.
- Other `(VICTORY_X=1)` log labels are still fixed text.

Next action: a release rebuild including these changes, then the run log's identity block confirms the build before any phone investigation or A/B/C measurement.

## PHONE.P0 — read-only investigation (2026-12-07)
- Identity verified from log foxhound-20261207-212104.log: target/release/victory.exe SHA-256 440860CA…598D, 01e3fb8 + uncommitted P0 changes, features native-bc7,hybrid-preload; fox_bc7_entropy 30131A03…, wombatvi_descriptor_live 45F8D37A…; dxr_scene not loaded. Preload/preload cache off; RAM offload on (FORTRAN, 16 GiB); DLSS balanced; FG off; VICTORY_GUEST_MAP unset.
- Log facts: host view heap 1,000,000 (NVIDIA cap, no raw twins; title heap ~1.245M, ~737,855 title slots reachable per descriptor.rs:192-197); 135 "picked by index changed ... uploaded again" (up to 176 frames late, all with pages shown at other addresses); 0x218/0x1c8 unknown pipeline methods startup-only (device.rs:366-376, title re-creates them); last frame lines drop 383 draws + 799 indirect per frame, 800 intentional RT, ~382 unexplained (reason breakdown is diagnostics-only, host.rs:11416); 20,379 indexed textures waiting for card room; 1 wave64 compute shader untranslated; 81 placed-in-target aliases copied (RT.A3 path active).
- Prior evidence in tree: bacafc2 "phone screen still black with the map on"; descriptor.rs:196 "small in-world screen's target drawn and shown at a low slot, yet nothing sampled it" (opt13, 2026-11-29); shadow.rs:779-781 emissive light table entry for that screen 0.55 vs thousands for sunlit entries, exposure value stored by a pixel shader.
- Not determined: which mechanism blacks the phone. No capture of a frame with the phone open exists; frame capture needs frame numbers in advance (no hotkey).
- No code changed in this step. Next: owner-run controlled A/B (DLSS off; RAM offload off; VICTORY_GUEST_MAP on) with phone opened/closed/reopened, plus a diagnostics-feature build for drop reasons, slots_in_use and VICTORY_WATCH_BYTES=0x1800,32 — awaiting owner approval and symptom description.
- Owner symptom (2026-12-07): phone screen BLACK with the cracked-glass screen texture visible. The screen surface draw runs and samples its static textures; the dynamic screen content is missing or zero. Ranking updated: content target never rendered, or not reachable by the surface's sample, or emissive scale near zero; "surface draw dropped" ruled out.

## PHONE.P0 — diagnostics bundle (2026-12-07)
- New native C++20 module native/diag_trigger (wombatvi_diag.dll, CMake option WOMBATVI_DIAGNOSTICS, default OFF): frame clock, capture windows by VICTORY_DIAG_FRAMES ("a-b,n") or key VICTORY_DIAG_KEY (default 0x13 Pause; codes <8 refused; off spelling disables) for VICTORY_DIAG_WINDOW frames (default 4, 1..64), null-slot substitution sink with per-interval/total counts, top slots and every substitution in captured frames. Test native/diag_trigger/diag_trigger_check.cpp (incl. 8 threads x 20000 events).
- Rust FFI only, all cfg(diagnostics): capture.rs `native` module (listed() also takes native windows), queue.rs present hook, host.rs 5 s report lines, descriptor/host.rs 3 null sites (unmade, make-failed, waiting-for-host-copy / mirror-failed with slot index and view kind), victory-core logging stamps every line "f=<frame being built>", identity.rs lists wombatvi_diag.dll. Production builds unchanged (capture module is diagnostics-only).
- scripts/build-wombatvi-experimental.ps1 -Diagnostics: target/phone-diag-build + bundle target/phone-diag; refuses target/release and the production bundle; runs the native test; writes BUILD-IDENTITY.txt.
- Built: target/phone-diag, 01e3fb8 + uncommitted, features native-bc7,hybrid-preload,diagnostics; victory.exe C18244A4…C394, wombatvi_diag.dll B26C14EC…EA40, wombatvi_descriptor_live.dll 8CA0F5A9…CBF9, fox_bc7_entropy.dll 95B97935…6535. Production target/release unchanged (440860CA…, descriptor 45F8D37A…).
- Tests: native check all passed (direct g++ and CMake build); clippy -D warnings clean with and without diagnostics (victory, victory-gpu, victory-core, all targets); victory-core frame-stamp test 1 passed; diag exe identity block verified (non-existent title, nothing launched); bundle launcher -Check passed. No gameplay run. ASan not available on MinGW: not run.
- Next: owner runs the three tests with the diagnostics bundle (phone open/close/reopen, Pause pressed with phone open), then log + capture folder analysis. Phone not fixed.

## PHONE.P0 — native priorities: code findings + evidence hooks (2026-12-07)
- DESC.PUBLICATION: a slot written with a view of a texture object without a host copy is left null (`later`, descriptor/host.rs mirror) and registered (descriptor.rs wait_for); `make_waiting` makes it before the next submission once `hosted` creates the copy (resource.rs:1940 texture_made). Render targets are never let go (let_go_idle skips non-`fills` and host_wrote). With VICTORY_SHOW_NEW_LATER=1 a newly made texture's slot shows the neutral texture until earlier lists run (FLIPS). No static defect found; neutral and guest-map nulls now counted too (reasons 5, 6).
- SHADOW.ALIAS: confirmed code gap. copy_back/relay_merge -> put_changed -> watch::landing puts shader writes into title memory and the write journal, but textures picked by index are uploaded once, fingerprint-rechecked RECHECK_FRAMES times, then Told::Done (draw.rs:3471-3490) and never consult the journal; list-bound textures do recheck at submission. GPU writes landing in an indexed placed texture's memory after the recheck window never reach its host copy. Evidence hook: native placed-texture block index (wdg_placed/wdg_placed_gone/wdg_landed, from resource.rs texture_at, texture.rs forget, watch::landing incl. aliased addresses) reports puts into placed textures per interval and per captured frame.
- READBACK: fence ordering correct by design (late_signal queues title fences behind in-flight flights). Not decidable statically; VICTORY_WATCH_BYTES=0x1800,0x20 lines in the run show title memory vs copy.
- Bundle rebuilt 22:07: victory.exe 29BF6515…3101, wombatvi_diag.dll DA9391DC…8901, others unchanged. Native check all passed (incl. new landing/neutral tests); clippy -D warnings clean with and without diagnostics. Production unchanged. No gameplay run.
- Next: owner's three runs with this bundle; then implement the native fix for whichever item the logs implicate (SHADOW.ALIAS candidate: on landing, mark overlapping indexed placed textures due for re-upload via the native registry). Phone not fixed.

## SHADOW.ALIAS.NATIVE — GPU write journal for indexed textures (2026-12-07)
- Correction to the previous entry: direct GPU write-backs already called `remapped()` (watch::landing -> writing), which makes indexed slots due at frame+1, but before the bytes were written (a heuristic, not ordering). Real gaps: (a) aliased addresses (`elsewhere`) were not scheduled in the direct path; (b) scheduling happened before the bytes were visible; (c) REMAPPED ranges past 32,768 between passes were dropped. After RECHECK_FRAMES an indexed slot is Told::Done, and only these paths can refresh it.
- Native (C++20, existing registry in wombatvi_descriptor_live): native/texture_registry/texture_registry.{h,cpp}, with the journal wombatvi_texreg_gpu_{begin,end,visible,inflight,take,stats}_v1. A landing is begun before its write and becomes visible at end; epochs come from the registry's write-epoch counter (now atomic). The bound is WTR_GPU_SPANS=65,536: past it the smallest gaps are joined (nothing dropped); out of memory, ranges are absorbed or a catch-all is used. The in-flight query is lock-free when nothing is in flight.
- Rust (FFI only): texture/registry.rs (FFI, `Landing` RAII), watch.rs (`landing` begins the primary and alias ranges, guards only; `landed_beside` makes the spans and their aliases visible), shadow.rs/land.rs (they keep the Landing until the write ends), descriptor/host.rs (`texture_slots_gpu_written`: take -> overlapping placed slots due this frame, mip-aware, table-read slots excluded; GPU_WRITTEN counters), draw.rs (the pass is called after texture_slots_remapped; a due slot with a landing in flight stays due, so half-written bytes are never uploaded), host.rs (5 s stats line). Host copies the GPU wrote (`host_wrote`) are still never overwritten from title memory (upload_from returns early).
- New control: VICTORY_GPU_JOURNAL (TILL/FRAN, default TILL). FRAN restores the old behaviour exactly (pre-write remapped). Superseded Rust tracking is skipped under the switch, not deleted: the pre-write `remapped` in landing and the `remapped` in landed_beside. Remove it after gameplay validation.
- Tests:
  - Native ctest in target/shadow-alias-native: 7/7 passed. This includes rta_texture_registry, with journal_named, journal_differential, journal_bound ("45184 ranges for 196608, none lost") and journal_concurrent (8 threads x 20,000 plus a taker and an asker).
  - New GPU fixture native/texture_registry/gpu_journal_gpu_check.cpp + gpu_journal.hlsl (CMake WOMBATVI_TEXREG_GPU, default OFF; -DWOMBATVI_DXC=target/dxc-v1.10.2611/x/bin/x64/dxc.exe -DWOMBATVI_TEXREG_AGILITY_VERSION=620 -DWOMBATVI_TEXREG_AGILITY_DIR=target/release/D3D12). It passed on the RTX 4070 (SM 6.6 via Agility 620) and covers:
    - an expired-recheck control that stays stale without the journal, then refreshes exactly;
    - 8 repeated partial writes into overlapping views A/B, with concurrent CPU writes through an aliased view;
    - half-open boundaries;
    - submission order (newest epoch and bytes);
    - aliased views C/E, with a stale control without the alias range;
    - a mip-1-only write;
    - an in-flight landing that is deferred, then refreshed exactly;
    - a control texture uploaded once and no recheck refreshes.

    Totals: 123 frames, 19 landings. The pass logic in the fixture emulates draw.rs/descriptor host; it is not the Rust renderer.
  - `cargo test -p victory-gpu --lib --features native-dxr-test` with WOMBATVI_DXR_TEST_AGILITY=620 and PATH=target/shadow-alias-native;target/native-test;ucrt64 (as in scripts/test-sm66.ps1): 494 passed, 39 ignored, 0 failed. The new heap test gpu_landings_make_indexed_texture_slots_due_after_their_rechecks ran with a real host heap; without Agility it prints "no host GPU, skipped".
  - Clippy -D warnings clean (victory, victory-gpu, all targets).
- Bundle: target/shadow-alias (build dir target/shadow-alias-build; production configuration, no diagnostics; features native-bc7,hybrid-preload, preload/RAM offload off at runtime).
  - victory.exe AD5D6262…FA92
  - wombatvi_descriptor_live.dll 4F0AC8A3…3E5E (exports the gpu_* functions)
  - fox_bc7_entropy.dll 5D9D052A…C3C6

  Launcher -Check passed (nothing launched). Production target/release unchanged (440860CA…) and target/phone-diag unchanged (29BF6515…).
- Not done: no gameplay run, no performance measurement, nothing committed. The phone is NOT fixed (P0, needs the owner's gameplay verification).
- Next: the owner runs the target/shadow-alias bundle (phone open/close/reopen; the "gpu journal" 5 s log line shows spans taken and slots made due), and compares VICTORY_GPU_JOURNAL=FRAN if needed.

## LICENCE.NATIVE.2 — SPDX for native code (2026-12-07)
- Provenance: git shows every file under native/ and the root CMakeLists.txt created by judasikarus-sys (2026-12-02..07). Inherited-code markers were searched for (port/derived/inherited/upstream/copyright).
- AGPL-3.0-or-later:
  - Switched from GPL (23 files): dxr_* (dxr_instances_amd64.S was already AGPL), k67_*, ram_budget.*, texture_prediction_bridge.*, texture_registry/texture_registry{.h,.cpp,_check.cpp}.
  - Added (26 files): the root CMakeLists.txt; texture_admission.cpp, texture_budget.f90, texture_priority.f90 and texture_scheduler*; descriptor_virtual/*; descriptor_integration/*; descriptor_allocator/{CMakeLists.txt, descriptor_allocator_bench.cpp}; diag_trigger/CMakeLists.txt; texture_registry/gpu_journal{.hlsl,_gpu_check.cpp}.
  - allocator_live.cpp is AGPL by the owner's decision. Its header notes that the included descriptor_allocator.cpp remains GPL.
- GPL-3.0-or-later:
  - Added (6 files): descriptor_allocator/{descriptor_allocator.cpp (find_in_slice port), .h, _amd64.S (inherited next-fit scan), _check.cpp (model of the inherited allocator), descriptor_reference.rs, README.md}.
  - Unchanged: texture_layout.f90 (GPL + AMD MIT), texture_layout_check.cpp, tools/policy*.c.
- Not touched:
  - crates/experimental-memory, including the BC7 sources and every AGPL-3.0-only declaration (owner: leave BC7 untouched).
  - LICENSE, LICENSE-GPL-3.0, THIRD_PARTY_NOTICES.md, README.md, and all Rust crates.
  - AMD/Microsoft notices verified unchanged.
- No LICENSES/ folder was added. The owner's answer said "agpl 2.0": no such licence exists, so this was applied as AGPL-3.0-or-later, per the brief.
- Builds and tests:
  - The isolated target/shadow-alias-native tree rebuilt; ctest 7/7 passed.
  - The root native tree in target/licence-check (scheduler and DXR probe on) built; ctest 13/14 passed.
  - wombatvi_policy_repository FAILED. Pre-existing stray root files "N" (2026-12-03) and one starting "h -LiteralPath $Path -Algorithm SHA256).Hash)" are not on the allowlist. Not deleted; that needs owner approval.
- Next: the owner reviews the diff and decides on the stray root files. README's licensing section names only "AGPL-3.0-only" components; updating it is optional and was not done. Nothing committed.

## P0.TRIPLE.FIX (2026-12-08)
- Bundle target/p0-triple-fix (build dir target/p0-triple-fix-build), revision 8c411bb. victory.exe 79150CB3…32AE; wombatvi_descriptor_live.dll 2E5584F1…8FE0. Launcher -Check resolves to the bundle exe; production target/release unchanged (440860CA…). Report: target/p0-triple-fix/P0-TRIPLE-FIX-REPORT.md.
- 0x1C8 and 0x218: NOT implemented.
  - 0x218's outer 96-byte layout is known from the run logs; the record, metadata and register-state formats are not. No dumps exist.
  - The repo's evidence (device.rs notes, 2026-12-08 log) shows both methods called at startup only. 0x218 is almost always followed by a successful usual creation. The play-time drops (~320–350 a frame beyond intentional RT) cannot be attributed to them.
  - Next: an owner run with VICTORY_DUMP_UNKNOWN_PIPELINES.
- CBV alignment: no new code.
  - Root CBVs (fill_scratch) and table CBVs (P0.CBV.ALIGN, 8c411bb) are already aligned, zero-padded copies of the exact guest bytes. GPU-written sources block the submission until their bytes are back.
  - The warning comes from the eager persistent-slot mirror, which the per-draw path replaces before any read. The gap remains only for the DESC.5BCD guest map (off by default).
- Tests:
  - native ctest 7/7;
  - victory-shader 304/0/4 ignored, with VICTORY_DXIL pointing at DXC 1.10 (4 failed first with the SDK validator 1.5);
  - victory-gpu lib 494/0/42 ignored;
  - wave64 GPU fixtures pass.
  - Marker stripping equals the 01e3fb8 sources. Cargo.lock (8c411bb) changes the translator fingerprint once.
- NVMe offload: no runtime code reads VICTORY_NVME_OFFLOAD.
- Not done: no gameplay run, no FPS measured, nothing committed. Phone and skin NOT fixed.
- Next: the owner runs the bundle (command in the report), optionally with the pipeline dump folder.

## WOMBATVI.P0.PHONE — evidence review (2026-12-08; no code changed)
- Newest run foxhound-20261208-014243.log: p0-triple-fix bundle (79150CB3…), about 70 s, VICTORY_WAVE_WIDE=0. No frame capture of the phone exists in any run; the phone-diag runs of 12-07 are 70–77 KB.
- Finding (config regression): since 00:48 every run sets VICTORY_WAVE_WIDE=0. That refuses 2cc4c197ee29e291, 369cbe906ea72764, 5dc3b25986622949 and 6f225b641c5b0708 (the water's tiled light) in addition to 6b82bc7d22016cb5; their dispatches are dropped. With the switch unset only 6b82 is refused. The switch is not the experimental wave64 scope (WOMBATVI_WAVE64_NATIVE).
- The "texture picked by index changed after its upload" warnings are remaps caught by rechecks (delayed availability; matches the arm corruption clearing after streaming).
- Phone: the black screen predates WAVE_WIDE=0, so that switch is not the cause. Known facts, all from before this pass:
  - opt13: the screen's target was drawn and shown at a low (reachable) slot, yet nothing sampled it;
  - the screen's emissive table entry was 0.55 against thousands for sunlit entries;
  - the exposure value is GPU-written.
  - None of this identifies the pass. No code-level evidence links 0x1C8/0x218 or the CBV warning to the phone.
- Next: an owner run of a diagnostics build of current source, with the capture key pressed while the phone shows, and without VICTORY_WAVE_WIDE=0. Optional A/B: WOMBATVI_WAVE64_NATIVE=6b82bc7d22016cb5, the only compute shader refused in every phone-black run.

## WOMBATVI.REBRAND (2026-12-08)
Visible branding, executable/workspace names and the runtime configuration namespace. No rendering, translation or GPU-synchronization logic changed.

- Window caption: `WOMBATVI | <fps> fps <ms> ms/frame <draws> draws/frame` (title's own caption no longer prefixed); own window class/title WOMBATVI. Diagnostic prefixes `VIctory:` → `WOMBATVI:`.
- Workspace: `apps/victory` → `apps/wombatvi` (package and binary `wombatvi`, so `wombatvi.exe`); `crates/victory-*` → `crates/wombatvi-*`; manifests, imports, Cargo.lock, scripts, launcher, native policy table and docs-in-code updated. Upstream attribution lines (DexNom/VIctory paths etc.) left as written.
- Shader cache preserved: `crates/wombatvi-gpu/build.rs` `legacy_names`/`legacy_lock` hash the inputs under their old names (crate tokens, `apps/wombatvi/`, Cargo.lock package order). VICTORY_TRANSLATOR stays c58847bece7ebd913e005aa922a1724b02471c33fe3082a0189605cc72f250c7 (verified in target/rebrand and the release bundle). VICTORY_WAVE64_NATIVE changed (clippy fixes in wave64_native.rs); it keys only shaders listed in WOMBATVI_WAVE64_NATIVE (off by default).
- Env: `apps/wombatvi/src/env_alias.rs` copies every `WOMBATVI_<NAME>` over `VICTORY_<NAME>` at the start of `main` (also into the UCRT environment), so canonical wins, legacy alone still works, values (TILL/FRAN/FRÅN, 1/0) unchanged and cache keys identical. Launchers save/clear/restore both namespaces.
- Folders (never moved/overwritten): `%LOCALAPPDATA%\WOMBATVI` (else legacy `victory` while only it exists; `wombatvi-core::config::app_dir`, also mods), launcher settings `WOMBATVI-Launcher` (else `foxhound`), experimental runtime `WOMBATVI-Experimental` (else `FoxhoundExperimental`). Config file `wombatvi.toml`, else `victory.toml`.
- Scripts: `scripts/play-foxhound.ps1` → `scripts/play-wombatvi.ps1` (logs `wombatvi-*.log`), `Play-VIctory.cmd` → `Play-WOMBATVI.cmd`, GUI launcher → `WOMBATVI-Launcher.exe`, package `target\wombatvi-windows-x64`. Bug template updated. CI unchanged (crate-name independent).
- NVMe: `VICTORY_NVME_OFFLOAD` removed from both launchers (no runtime reader).
- Kept on purpose:
  - `VICTORY_*` reader names and the `VICTORY_TRANSLATOR`/`VICTORY_WAVE64_NATIVE` build constants (cache keys);
  - DXIL metadata ident and D3DCompile source name `victory` (shader bytes);
  - DXGI adapter text `VIctory console GPU`, gameinput id `victory` (guest-visible);
  - Streamline engine version `VIctory 0.1` (DLSS);
  - `foxhound-*-v1` preload-cache domains;
  - `victory.example.toml`;
  - `target/foxhound-experimental` default bundle path;
  - fixture names;
  - upstream attribution and issue references;
  - historical docs.

Tests (this pass):
- cargo clippy --workspace --all-targets (also --all-features) -D warnings: clean.
- wombatvi 20 + census 2 + env_alias 3 (legacy only / canonical only / canonical wins); wombatvi-core 14 (incl. app_dir fallback); wombatvi-hle 181/0/2; wombatvi-loader 50/0; wombatvi-shader --features host (DXC 1.10, Agility 620) 304/0/4; wombatvi-gpu --features native-dxr-test 494/0/42 three times.
- Intermittent failures, each passed on rerun:
  - one wombatvi-gpu run failed descriptor::tests::records_copied_as_bytes_are_made_at_the_next_sync once in four (passes alone);
  - crash::tests::memory_at_names_what_an_access_hit failed once under the parallel workspace run (address reused by another test).
- Native ctest: all pass except wombatvi_policy_repository. It fails only on files that were already there before this pass:
  - tracked junk `N` and `h -LiteralPath $Path -Algorithm SHA256).Hash)…` (in HEAD);
  - untracked `*.wave64-backup`, `*.graph-backup` and `*.trace-backup` files, and the stray `victory-shadersrcemitlower.rs'; …` file.
  - Removing them needs owner approval.
- Release bundle target/wombatvi-rebrand: wombatvi.exe 350BBD64531EA6A5F9BC058ADF0A6DA2B31A5D0C961EFCCD52BD6AED13FB1A72; launcher -Check OK, falls back to the existing FoxhoundExperimental runtime. GUI launcher compiles (target\launcher\WOMBATVI-Launcher.exe).
- Not run: gameplay, FPS.
- Next: owner gameplay check with the bundle; promote to main only after that.

## WOMBATVI.P0.PHONE.CAPTURE — analysis of PHONE-20261208-093415 (2026-12-08; no code changed)
- Inputs (read-only): H:\WOMBATVI-Diagnostics\PHONE-20261208-093415 (243 dumps of frame 1168, frame-1169-ops.txt with 10,532 ops), log %LOCALAPPDATA%\FoxhoundExperimental\victory\logs\wombatvi-20261208-093527.log (bundle target/wombatvi-phone-diag, wombatvi.exe E589EC9F…, 8c411bb + uncommitted, features native-bc7,hybrid-preload,diagnostics). Compared with foxhound-20261208-014243.log (p0-triple-fix release, 79150CB3…).
- The phone is not in the dumped frame. Frame 1168 is the first interior cutscene close-up, about 40 s after the loading screen (frame-1024.png). None of the dumped targets showed phone content. The 256x256 RGBA8 targets 0x21539560a80…e00 are tiling detail maps. The single 1920x1088 sRGB target 0x2128a540620 (op 5247) was not dumped.
- Dumps: float targets are scaled to their own maximum through a cube root (capture.rs:670-825), so "black character, bright background" in HDR dumps does not by itself mean wrong light. Real values were taken from the log's "target values"/"target texel" lines, paired with the dumps by order (221/221, formats agree except depth copies). Table: scratchpad target-values-1168.txt.
- First wrong value: the lit HDR scene, before exposure. Target 90 (0x21282260c40, R16G16B16A16F) holds about 0.003-0.02, flat blue, for face, hoodie and walls, against 3-9 at the window and sky. Albedo (target 0) is correct. Final 8-bit (193) keeps the window at about 240 and the interior at 0-16. Exposure (target 190 texel [0.0017, -9.199, -9.199], probably 2^-9.2) is consistent with that input. Exposure and composite are downstream of the fault, not the cause (interpretation of 190 unconfirmed).
- Light chain, frame 1169:
  - Lighting compute f0c91b4d2578f5bf (op 1795) reads the G-buffer (dumps 0,1,3,4-7,45) and title 1x1 textures at 0xd57a00000/0xd57a10000, and writes 90, 214 and 215.
  - Then 348e1e8c414c7eca (op 2275).
  - Then 577248728544d74b (op 2460) applies the screen-probe light: 556x316 R9G9B9E5 placed at 0xdb0290000. Its alias 0x212a7153800 is copied bit for bit (texture.rs:207-300) from 0x212879854e0 at ops 2404 and 2537.
  - The Resolve-place programs d9978c76c746d809 and 982f3cccd5c04294 (ops 2541 and 2550; UAV s1+176) write 0x212879854e0 (dump 109), packed maximum 41.0, 100% non-zero.
  - 11bbed94ee7a3243 (op 2638) writes 0x2155ba78ce0 (dump 118), packed maximum 0.003; 488b12f581b37bfc reads it.
  - Not decided: whether the indirect light reaching op 2460 is near zero, or whether op 1795 lacks direct light. The stand-in's own log lines (wombatvi_gpu::ambient, info) were filtered out by VICTORY_LOG in this run.
- Drops in frame 1169 (2,410):
  - 1,530 intentional RT hit shading and 524 BVH builder stages.
  - 3 VICTORY_LEAVE_OUT.
  - 353 "being made" (pipeline not ready). About 50 per title frame fall in the lighting section: shadow-atlas casters into 0x215395631e0 at ops 2347-2484, the bloom chain 559fb027c6d5b1db at ops 2607-2612, and after STENCIL REF/DEPTH BOUNDS at ops 2680-2693 (local light volumes?).
  - The trace does not name the pipelines being made.
- 6b82bc7d22016cb5 does not translate ("no wave32 lowering", f=102). Neither frame of the trace dispatched it; a dispatch would be listed as dropped under its hash. It is not on this frame's path.
- Performance:
  - Diag run 2.5-3.4 fps in gameplay already before the capture key (f=1097-1149), with 300-750 pipelines "being made" the whole run.
  - The release run had 0 "being made" 5 s after start and 12-30 fps in gameplay (30 cap).
  - The slowdown is the pipeline backlog not draining, not capture overhead. Why the diag run did not drain is not determinable: wombatvi_gpu::pipeline::library info lines were filtered. Unverified: the diagnostics build's host pipeline descriptions differing from the library's.
  - Both runs log "shaders from the cache … hits=0" (2,099 and 2,704 misses): the translated-shader cache never hits. Pre-existing; not investigated.
- Next action: owner re-capture with the same diag bundle and VICTORY_LOG=warn,wombatvi_gpu::host=info,wombatvi_gpu::queue=info,wombatvi_gpu::capture=info,wombatvi_gpu::ambient=info,wombatvi_gpu::pipeline=info. Start it twice (the second start warm), wait until the 5 s line shows "(0 being made)", then press Pause while the phone is on screen. The same-scene release run gives the performance baseline.

## WOMBATVI.P0.PHONE — phone texture capture PHONE-20261208-095449 (2026-12-08)
- Inputs (read-only; zip extracted to the session scratchpad): frames 1370-1373 dumps and ops; log wombatvi-20261208-095455.log (same diag bundle as before; WAVE_WIDE unset).
- Confirmed:
  - Phone UI target 0x1bb592a0620 (512x1024 f29) holds the correct UI ("Temporarily suspended / Try again later"). In frame 1371 it is drawn by 06295fb1d1aefb78, 02c6cf86ca283ce1, e370f602fa0db9b2 and 46447d58f4954cd1, in list 0x…53180, ops 2684-2746.
  - The presented frame-1371.png shows the phone with black cracked glass: the screen material never shows the UI.
  - 145 alias copies in frame 1371, none of them from or into 0x1bb592a0620.
  - The log has no "placed texture lies where a texture the host writes does" warning and no "lies inside the memory" warning (both are warn level, resource.rs said_once/placed_inside_target).
  - No traced op names the target as a shader input. Textures taken by bindless index are not listed per op, so this alone does not show that nothing samples it.
  - Null-slot substitutions: low slots 11-16 are "waiting-for-host-copy/placed" in every captured frame. This is the normal wait of View::Placed: is_buffer() is true for all placed views, which are made by a draw or the texture pass. Not shown to be the phone.
- Not established: the phone target's title memory, and the slot(s) and view the screen material reads it through. This capture cannot provide them (the guest address is not logged; heap slots are not tied to textures). No correction implemented; the producer shaders are untouched.
- Diagnostics added (cfg(all(windows, feature = "diagnostics")) only; production and shader-cache fingerprint unchanged):
  - resource.rs: guest_span, describe_words, placed_fate.
  - descriptor.rs: slots_reading. It scans every tagged record of the shader-visible view heaps once and reports slots holding a shader view of a saved target itself, or a placed view whose address lies in a saved target's memory, with offset, shape, made texture, host copy and alias_of result.
  - capture.rs dump_targets: logs "target in title memory" per saved target and up to 512 such slot lines (info, target wombatvi_gpu::capture).
- Tests: cargo clippy -p wombatvi-gpu --no-deps --all-targets -D warnings, with and without --features diagnostics: clean. Workspace clippy fails in wombatvi-core/src/policy.rs:200 (needless_return). That file and the untracked crates/wombatvi-core/build.rs were changed outside this task after the rebrand staging; not touched.
- Bundle: target/phone-trace (build dir target/phone-trace-build), built 10:08 from 8c411bb + uncommitted, features native-bc7,hybrid-preload,diagnostics; wombatvi.exe C549655F…F8E8, fox_bc7_entropy F9FDAC5C…2519; wombatvi_diag_check all passed. Not run in gameplay.
- Next: owner runs target/phone-trace with the same capture settings, presses Pause with the phone on screen. The "view slots that read the saved targets" lines then give the screen view (slot, address, shape, alias result). Fix only after that.

## WOMBATVI.P0.PHONE.SCREEN.NATIVE.FIX (2026-12-08)
- Root cause (from source plus the 10:39 log and the 10:51 ops; gameplay not yet confirmed):
  - The phone screen material reads the UI render target only through a shader-visible heap slot that holds a direct SRV of the target. Run 10:39: slot 108029 = `View::Shader(0x1c1516bf6c0, f29)`. Not a placed alias, not past the 606,783 / 1,000,000 extents.
  - The producer list holds only the UI draws (frame 1479: list 0x1af2c0a3180, 41 ops; target 0x1b2dbe30c40 512x1024 f29, same four producer shaders). The consumer is a later list.
  - Host state tracking moves a texture only when a list names it (prelude: global state to first; close: global = last). A shader picking the view by computed index names nothing. So after the producer list the target stayed in RENDER_TARGET, and the consumer sampled it in that state: undefined on D3D12, black or compressed on NVIDIA.
  - The index pass's `readable` is only for the bake's sources, and host-written textures are only published there. Depth already had this fix (`twins_to_depth`); colour targets had none.
- Correction (Rust, minimal; title-independent; no ids or hashes):
  - host.rs: `HostList.drawn`, `drew_to`, `target_left`, `targets_to_read`, `target_to_read`. At close, every render target the list drew to and left in RENDER_TARGET, of which the title made a shader view, is settled to PIXEL|NON_PIXEL_SHADER_RESOURCE. Not done for DENY_SHADER_RESOURCE. A later list that draws to it names it, and its prelude moves it back.
  - Same list: when the bound targets change, a target no longer bound that has a shader view is settled for reading at once (draw.rs `set_targets`); rebinding moves it back.
  - descriptor.rs: `has_shader_view(resource)` (views table by_resource; View::Shader of the resource itself).
  - New control `VICTORY_TARGETS_READ` (default TILL; FRAN = previous behaviour). Does not change the shader-cache key.
  - Producer shaders, wave64, shader caches, SHADOW.ALIAS and DXR untouched.
- Tests:
  - New native fixture native/descriptor_integration/phone_screen_gpu_check.cpp + phone_screen.hlsl (CMake WOMBATVI_TEXREG_GPU). Build dir target/phone-fix-native; configured with -DWOMBATVI_TEXREG_GPU=ON -DWOMBATVI_DXC=target/dxc-v1.10.2611/x/bin/x64/dxc.exe -DWOMBATVI_TEXREG_AGILITY_VERSION=620 -DWOMBATVI_TEXREG_AGILITY_DIR=target/release/D3D12.
  - On the RTX 4070 (SM 6.6), all 9 cases pass pixel-exact (8192 texels each, against the CPU pattern and the target's own copy):
    - RT → direct SRV → bindless, next list (slot 108029);
    - past the mirror extent (606784);
    - the last slot of 1,000,000 (999999);
    - same list after unbinding;
    - GPU-written refresh;
    - RT → placed copy → bindless (900001);
    - a 3-frame transition loop.
  - The fixture checks the D3D12 sequence the fix produces. It is not the Rust renderer.
  - ctest (12 tests): 11 pass. wombatvi_policy_repository fails on untracked stray files not from this task: `apps/wombatvi/src/translate.rs.wave64-backup`, `wave64_native.rs.{graph,trace}-backup`, and three mis-named shell fragments (`N`, `h -LiteralPath …`, `victory-shadersrc…`). Not deleted (owner's call).
  - cargo test -p wombatvi-gpu --lib --features native-dxr-test (Agility 620, PATH as scripts/test-sm66.ps1, --skip host::dxr_test): 494 passed, 1 failed, 39 ignored. New test descriptor::tests::shader_views_of_a_target_are_found passes.
    - The failure, watch::tests::what_the_kernel_writes_through_is_not_guarded_for_another_view, passes 3/3 alone: interference between parallel tests in shared global state. watch.rs is not touched by this change.
  - cargo build -p wombatvi-gpu --release and clippy -p wombatvi-gpu --no-deps --features diagnostics: clean.
- Bundle target/phone-fix (build dir target/phone-fix-build), built 11:16 from 8c411bb + uncommitted. Features native-bc7,hybrid-preload,diagnostics; WOMBATVI_FORTRAN_RAM, TEXTURE_SCHEDULER, FORTRAN_LAYOUT and DIAGNOSTICS on.
  - wombatvi.exe 5EA296A0C44FC3C622C511DF594AC5423361FE7970F50F9FA7F70C3B093DDE9E
  - wombatvi_descriptor_live.dll 6C9E0CCD…FB36
  - fox_bc7_entropy.dll 469649DB…0B2A
  - wombatvi_diag.dll 2CCFABF7…B2F4
  - Launcher -Check (no -Game, nothing launched): exit 0.
  - target/release and the other bundles are untouched.
- Launch notes:
  - VICTORY_WAVE_WIDE is left unset (default widening). Setting it to 0 drops dispatches (see the 01:42 finding).
  - The wave64 experiment is off: WOMBATVI_WAVE64_NATIVE and VICTORY_WAVE64_NATIVE are cleared.
- Not verified in gameplay. Next: the owner runs the launch command from the final report, phone scene, Pause while the phone shows. A/B with VICTORY_TARGETS_READ=FRAN if needed.
- Section 7 check against the same process (log wombatvi-20261208-105156.log, diag bundle C549655F…; ops 1479/1480):
  - 0x1b2dbe30c40 (512x1024 f29) has 39 references per frame, all as a render target, by the four producer shaders. No alias or copy op names it, and no op names it as an input.
  - Guest memory: start 0xb72600000, 2,097,152 bytes (= 512x1024x4). That is the same address as the 10:39 run's target 0x1c1516bf6c0, under a different handle.
  - Heap 0x19ed0000 slot 130317 holds a direct `View::Shader` of the target itself: f29, Texture2D, 1 mip. 10:39 had slot 108029: the slot changes between runs, which is why nothing is hardcoded.
  - No placed view lies over its memory.
  - 0 "placed over host-written texture" warnings and 0 "past the host heap" warnings.
  - GUEST.MEMORY and BINDLESS: no defect found for the phone path; registration, address and slot all resolve. The single defect is the state of the target at the cross-list read, which the fix above addresses.

## WOMBATVI.P0.PHONE.CONSUMER — consumer evidence (2026-12-08, evening)
- A/B result as reported by the owner: TILL and FRAN (VICTORY_TARGETS_READ) give identical phone darkness. Phone not fixed.
  - Logs found on this PC do not show that A/B:
    - foxhound-20261208-175354.log is target/shadow-alias (victory.exe AD5D6262…, 01e3fb8, VICTORY_WAVE_WIDE=0);
    - wombatvi-20261208-175839.log is a diag start that wrote only its switch line (no TARGETS_READ, capture dir empty).
  - No log names wombatvi.exe 5EA296A0… or VICTORY_TARGETS_READ. The A/B logs' location is unknown.
- First correct and first wrong values, from capture PHONE-20261208-105156 (diag C549655F…, built BEFORE the state fix) and its log:
  - Correct: phone UI target 0x1b2dbe30c40 (512x1024 f29), produced in a list submitted (frame 1480 submit 3, position 14) before the G-buffer lists (submit 4).
  - Correct: G-buffer channel 0x1b2061138e0 (1484x835 f28, the sixth MRT of the main G-buffer set; dump frame-1478-45) holds the phone UI, with the "Temporarily suspended" box and crack overlay, in the screen region.
    - So the screen material draw samples the UI correctly: descriptor, slot, UV, format and resource state all work.
    - This was already so without the state fix, which is why the A/B shows no difference.
  - Wrong: G-buffer albedo (0x1b206113c60 f27) shows the screen near-black; that is expected for glass and is not the defect.
  - Wrong: the lit scene (0x1af1e070c40 f10; 0x1b206ad63c0 f26) and the final frame show the screen black.
  - => The first wrong value lies in the deferred lighting/composite stage that turns the 0x…8e0 channel into radiance for the screen's shading model.
    - 216 reads of 0x…8e0 in frame 1479, by many per-tile compute permutations (e.g. 940c2635dc1312f4 writes 0x1b20611fea0/fdc0 f26 HDR).
    - Not yet established: which permutation covers the screen's tiles, and whether it ran.
- Ruled out for this frame:
  - Dropped work is ray-tracing only (756 "shades ray-tracing hits without BVH", 669 builder stages) plus VICTORY_LEAVE_OUT 02384a60fda6f2d0 (decal defrag) and 731a39171b568298 (heat haze).
  - No placed-over-target or past-heap warnings.
- Not yet established: whether the screen's lighting depends on the dropped ray-tracing hit shading (missing lighting pass, item 6). This is the leading candidate, unproven.
- State fix (VICTORY_TARGETS_READ): D3D12-correct, but not shown necessary. The UI reached the G-buffer without it (NVIDIA tolerated the state, or a barrier made elsewhere covered it). Cost: one barrier per qualifying target per list close. Kept default TILL; FRAN restores the old behaviour.
- Instrumentation added (diagnostics only, draw.rs):
  - `index_sources` generalises `bake_sources` to compute roots.
  - `picked_targets_text` appends ` picks[slot …]` to each captured op line: slots a draw or dispatch's constants or buffers name that show a host render target or an alias of one, with view, alias, host state and host slot.
  - clippy -D warnings clean, with and without diagnostics.
  - Bundle target/phone-consumer (build dir target/phone-consumer-build), wombatvi.exe 3D3AA08EAB2334C9E643A9200D383D7347E13C593E019362791D39DEF02B2102. Not run.
- Next action: identify which tile-lighting permutation shades the screen pixels and whether it runs, from the existing ops (tile classification buffers), before another capture.

## WOMBATVI.P0.PHONE.LIGHTING — deferred lighting trace (2026-12-08, evening)
- Evidence (capture PHONE-20261208-105156 and its log; frames 1477-1480):
  - The screen's UI is correct in G-buffer channel 0x1b2061138e0 (sixth MRT, f28). The decal pass (list 0x1b2dc860980, UAV writes to the G-buffer) leaves it intact.
  - Material classification:
    - Full-screen compute f0c91b4d2578f5bf (186x105 groups) reads the whole G-buffer, including 0x…8e0, and writes the 24-bit plane of 0x1b20611d2e0 (f44, host depth-stencil, written via the depth twin).
    - The plane holds class ids as id<<8: 0 (60%), 5, 6, 7, 24, 29, 30.
  - The phone screen is ~37,400 texels: 9,357 black pixels in the half-scale 0x…9c0 dump. Class 24 (6144) has 37,445 / 37,393 texels in frames 1477/1478. The screen is very likely class 24 (matched by count, not per pixel).
  - Deferred lighting:
    - Lists 0x1b2ee3f0980 (180 indirect draws) and 0x1b2e492a980 (12) draw class tiles with depth EQUAL, writes off, against 0x1b20611d2e0, into HDR 0x1af1e070c40 (f10) and 0x1b206118420 (f42).
    - Argument records sit at 0xd5cdaf300 + 16·(30·family + class); three vertex families (25ebc920…, 1d7b3021…, 72c739b6…); every class 0-29 has draws.
    - Class 24 draws (op order): ebe3cfbb7f589b5a / 2df9f97cd6586068, 19fa793c58887164 / 76c4122122312996, dbbaadd28af3826d / 0d17116cce6cd5e3. All bind 0x…8e0 at s0+1264.
    - Classes 0 and 5 do not bind 0x…8e0; classes 6, 7, 24 and 29 do.
  - Nothing of the lighting is dropped. All per-frame drops are ray-tracing (746 hit shading, ~230 builder stages) and VICTORY_LEAVE_OUT (decal defrag, heat haze); "0 being made".
  - Lit HDR 0x1af1e070c40 and final frame: screen black. Classes 7 and 29 (hands, sweater) are lit, so depth-EQUAL classification works in general.
- Not decidable from this capture: whether the class-24 draws get any tiles (indirect arguments not recorded), and whether they write black (per-pixel HDR by class not recorded). Shader code not inspected (no game shader access).
- Diagnostics added (diagnostics feature only; title-independent):
  - capture.rs: 24-bit planes are dumped first. A plane with ≤64 distinct values is kept as a classification. Every same-size colour target then logs "per class: <id>: texels, % not black, mean rgb".
  - Indirect executions of a listed frame are noted (draw.rs → capture::note_indirect). At the dump their argument records are read back from the host copy and from title memory ("indirect arguments").
- State patch evaluated:
  - D3D12-correct for index-picked reads of render targets, but not needed for the phone.
  - Cost bound in frame 1480: 110 list/target pairs (37 lists, 55 targets; the G-buffer targets each in 7-12 lists), so up to ~110 settle and ~55 re-entry barriers per frame, possibly with decompression.
  - Now opt-in: VICTORY_TARGETS_READ=1 (default off).
- Tests:
  - clippy -D warnings clean, with and without diagnostics.
  - cargo test -p wombatvi-gpu --lib (native-dxr-test,diagnostics, Agility 620, serial): 545 passed, 1 failed. resource::tests::placed_views_read_the_targets_levels_and_layers_exactly passes alone in both feature sets, so this is test-order interference, not this change.
- Bundle target/phone-consumer (build dir target/phone-consumer-build), 18:26, diagnostics; wombatvi.exe 351F0CBDB81973A6B51FD033ABF908764533D66AC63B77514CF28828A9046B06 (includes the probe, per-class statistics, indirect arguments and VICTORY_TARGETS_READ default off). Launcher -Check exit 0; not run.
- Next: owner capture with this bundle (Pause while the phone shows). Read the 'per class' lines for 0x1af1e070c40 and 0x1b2061138e0 (class 0x1800) and the 'indirect arguments' lines for the class-24 lighting draws: their argument addresses come from the new run's own ops file (here they were 0xd5cdaf300+16*(30*f+24); addresses change between runs).

## AGILITY.TEST — Agility SDK runtime for GPU tests (2026-12-08)
- Problem: the wombatvi-gpu test executables exported D3D12SDKVersion/D3D12SDKPath only with feature native-dxr-test AND WOMBATVI_DXR_TEST_AGILITY=620; the statics lived in host/dxr_test.rs. Diagnostics or plain test builds got Windows 10's built-in runtime (SM 6.5, no direct heaps), so host() was None and GPU tests passed without running.
- Change (wombatvi-gpu only):
  - New src/agility_test.rs, cfg(all(test, windows, msvc, x86_64)), any features:
    - D3D12SDKVersion = 620, D3D12SDKPath = ".\D3D12\".
    - The /EXPORT directives are carried in the module's own object (.drectve), so examples and integration tests link without them.
    - Test test_runtime_runs_shader_model_6_6_with_direct_heaps: on a hardware adapter it requires a device, SM >= 6.6, binding tier 3, a root signature with CBV_SRV_UAV and SAMPLER heaps directly indexed (host::root_with_direct_heaps), and that the D3D12Core.dll loaded is the deployed one. It skips only without a hardware adapter.
  - host/dxr_test.rs: its gated statics removed. build.rs: the env/feature-gated link args removed.
  - build.rs deploy_agility: copies D3D12Core.dll (+ d3d12SDKLayers.dll and LICENSE.txt if present) of file version 1.620 into <target>/<profile>/deps/D3D12.
    - Source: WOMBATVI_AGILITY_DIR (new control: a folder with D3D12Core.dll or a D3D12 subfolder), else agility\D3D12, else target\release\D3D12.
    - Copied only when different, through a temporary file; a cargo warning when none is found.
    - Microsoft signature checks stay in get-d3d12.ps1 / test-sm66.ps1; build.rs checks the version only.
  - host.rs: root_with_direct_heaps pub(crate). scripts/test-sm66.ps1: no longer sets WOMBATVI_DXR_TEST_AGILITY.
- Not changed: wombatvi-shader. Editing any file under crates/wombatvi-shader/src changes VICTORY_TRANSLATOR (the shader-cache key). Its GPU tests keep WOMBATVI_DESC_SHADER_TEST_AGILITY=620 for the export and get the runtime from the same deps\D3D12.
  - The game's runtime set-up (apps/wombatvi/src/agility.rs, D3D12 beside wombatvi.exe) is unchanged.
- Results:
  - cargo test -p wombatvi-gpu --lib --features diagnostics -- agility_test (no env vars): loaded target\debug\deps\D3D12\D3D12Core.dll, SM 0x66, tier 3, direct heaps; ok.
  - objdump -p of the test exe: D3D12SDKPath and D3D12SDKVersion exported.
  - cargo build -p wombatvi-gpu --examples --tests --features diagnostics: ok. --features native-dxr-test --no-run: ok, no duplicate symbols.
  - Full lib tests, serial, no env vars:
    - diagnostics: 546 passed, 1 failed;
    - native-dxr-test: 495 passed, 1 failed.
    - Both failures are resource::tests::placed_views_read_the_targets_levels_and_layers_exactly, which passes alone: test-order interference, open.
  - VICTORY_TRANSLATOR unchanged by this work: f35c6efd… in this build and in the phone-trace/phone-fix/phone-consumer builds since 10:07.
    - It differs from the c58847be… recorded at the rebrand. Likely cause: the worktree's modified Cargo.lock (hashed input). Not investigated; it would explain the shader cache's hits=0 in the logs.

## RENDERING.CORRECTNESS — skin corruption and phone darkness (2026-12-08, night)
Both remain release blockers. Nothing here is a fix; no gameplay run since.
- Inputs (read-only):
  - Log wombatvi-20261208-210944.log: bundle target/phone-fix (5EA296A0…), diagnostics, VICTORY_DUMP_TARGETS off, ~90 s.
  - Captures PHONE-20261208-093415 and -105156.
  - No capture with target/phone-consumer exists yet, so the class-24 question below is still open.
  - The 20:54 Foxhound-vs-WOMBATVI-vs-LARP runs are kernel benchmarks: no rendering evidence.
- SKIN, evidence:
  - Missed dirty-page notifications (strongest lead):
    - 102 warnings "a texture picked by index changed after its upload with nothing to tell of it", over 48 distinct slots. Sizes: 544 KiB ×42, 2.1 MiB ×31.
    - Every one has blocks_shown_elsewhere ≥ 1: the pages are mapped at other title addresses too.
    - They were found only by the periodic recheck: looks 0-4 caught them 1-7, 12-16, 44-56, 155-161 and 576 frames after upload. The stale texels were on screen meanwhile; a change after the last look is never caught.
    - CPU write faults are already passed on to aliases (watch.rs open_unlocked/settle), and GPU landings are journalled to every alias (VICTORY_GPU_JOURNAL, on). The writer is therefore not identified.
  - Upload backlog:
    - Textures picked by index that were waiting: ~500 at start, 19,700-23,600 over f=1179-1579, still 7,473 at f=2243.
    - "the card has no room for more; they wait" at f=1275 (3.3 fps that second). About 160 MB/s uploaded, 9.1 GB in all.
    - Waiting slots show the old view or the neutral texture.
  - Null slots:
    - make-failed ~1.6k/frame and mirror-failed ~1.2k/frame are real view-creation failures; their reason is not logged.
    - waiting-for-host-copy ~4k/frame is null only on the background mirror pass; a draw's table read makes the view (for_draw), so it overstates null reads.
  - Stale material bakes: handled. 256 decoration bakes; every non-current source (357) was brought up to date before its bake; failed=0.
  - BC7/BCPack: crates/experimental-memory/tests/compare-reference.ps1 with VICTORY_BC7_NATIVE=1: 14 passed, 2 ignored (benchmark; reference_chunks needs game data).
    - native_blocks/native_entropy/native_dispatch match the reference byte-exactly on the built-in fixtures; not checked on skin assets.
    - The script needs MSYS2 gcc ahead of G:\FPC\…\gcc.exe on PATH, and Windows PowerShell 5.1 (pwsh 7 mangles the rustc --cfg quoting).
  - Detile/layout: native ctest rta_texture_layout passes; wombatvi-formats tests 49 passed, 5 ignored.
  - Not yet examined: mip/array-layer selection (first_shown/from_base), skin shader translation. There is no capture of a character with corrupt skin, and the symptom (black, blocky, wrong texture, flicker; transient or permanent) is not recorded.
- PHONE: unchanged from PHONE.LIGHTING. Also checked from the log:
  - The one misaligned CBV (0x3aaaa920) is the known eager-mirror case.
  - The heap cap is 606,783 mirrored of 1,245,184 guest slots (guest map off).
  - 6b82bc7d22016cb5 (wave64 compute) does not translate.
  - Shared lighting: all dropped work is ray tracing or VICTORY_LEAVE_OUT; native DXR not loaded in these runs.
- Diagnostics added:
  - descriptor/host.rs `unmade` (diagnostics only): make-failed and mirror-failed counted by the title's view kind (constant, shader, unordered, placed-texture, placed-buffer, sampler), plus `fits` refusals. Logged each frame line: "views the host could not make…".
  - draw.rs, the changed-after-upload warning (all builds; the warning path only): gpu_landed_here, gpu_landed_elsewhere (watch::landed_lately since the upload), watch_guarded, watch_published. They separate GPU writes the journal missed, CPU/kernel writes the watch missed, and unwatched ranges.
- Checks: cargo check -p wombatvi-gpu --lib (with and without diagnostics) ok. Native ctest 11/12; wombatvi_policy_repository fails as before, on untracked stray files.
- Worktree note: another session's uncommitted native-p1p2 work is present (watch.rs, shadow.rs, texture/scheduler_shadow.rs, feature-gated). Not touched; that feature is not in the bundle.
- Bundle target/rendering-correctness (build dir target/rendering-correctness-build), 21:24, diagnostics. wombatvi.exe AEEB65DAB36494C30A813CD73D16755D7FB27015555A29C13B31FE3DCB727155. Launcher -Check exit 0. Not run.
- Next: one owner run with this bundle, capturing (Pause) while the phone is on screen and, separately, with a character's corrupt skin visible. Read:
  - "views the host could not make";
  - the new fields of "changed after its upload";
  - "per class" and "indirect arguments" for class 24.
- SKIN symptom (owner screenshot, 2026-12-09):
  - In a cutscene, scattered single texel-blocks of saturated magenta, red and dark, over one character's face and neck only. Arms, hands, hair, clothing and the other character are clean.
  - Read: per-4x4-block corruption of one texture (the head/skin texture). Page-wide staleness would give larger contiguous patches. So the leading suspects are the block decode (BCPack->BC7 transcode, native or Rust) and the detile addressing, ahead of the alias-staleness lead.
- Next: owner A/B in the same cutscene with target/rendering-correctness:
  - (1) as before, -Backend TILL -NativeDetile TILL;
  - (2) -CompareBc7 -NativeDetile TILL (shows the Rust BC7 decode; logs "BC7 compare: decoded output differs" for any of the first 1,024 decodes ≤8 MiB);
  - (3) -CompareBc7 -NativeDetile FRAN.
  - Clean in (2) means native BC7. Clean only in (3) means native detile. Corrupt in all three means the Rust decode, layout or memory path.
  - Only BC7 has a native decoder; BC1-BC5 are always decoded in Rust.

## SKIN.TRACE — stage-by-stage byte trace of one texture (2026-12-09)
- Owner A/B: the same face corruption with the native BC7 decoder and with the Rust decoder shown (-CompareBc7). No logs of those runs exist under %LOCALAPPDATA%\FoxhoundExperimental\victory\logs (newest is 20261208-210944), so compare-mode mismatch lines are unread, and whether -NativeDetile FRAN was run is unconfirmed.
- Shared dependencies found in source (no fix made):
  - dstorage.rs into_destination / xmem: page destinations are written in place through a host view of the physical pages.
    - The GPU side is told after the write, at each title address SHOWN records (pages_written → kernel_will_write = watch::writing → descriptor::host::remapped).
    - Nothing is announced before or during the write, so an upload in between reads partly old bytes. An address missing from SHOWN is never told.
  - texture::fingerprint (the safety-net recheck of textures picked by index) samples 3 × 16 KiB of textures over 48 KiB.
  - Compare mode bypasses preload_cache::decode (RAM cache); normal mode routes BC7 through it.
- Added (diagnostics builds only):
  - crates/wombatvi-gpu/src/texture_trace.rs (new). Control VICTORY_TEXTURE_TRACE=0x<address>[,…]: title start addresses of placed textures, taken from the owner's ops file. Files go to VICTORY_CAPTURE; at most 512 files / 2 GiB.
  - Logs "texture trace: decoded | notified | staged | detiled | view" with FNV-1a 64 hashes:
    - decoded, from dstorage.rs trace_decoded: the decoded piece and memory right after; for BC7 not shown via compare, whether the Rust reference decode of the same stream is equal.
    - notified: watch::writing, kernel_writing, title_memory_written, landing (and its alias addresses).
    - Title CPU write faults are counted with atomics in the fault handler and reported with the next staged line.
    - staged and detiled: texture.rs detile_into_staging; a native plan is re-run against the Rust walk.
    - view: descriptor/host.rs, placed views.
  - xmem::shown_pieces: shown_at without merging, keeping each piece's offset in the write.
  - bcpack::decode_reference: the Rust decode regardless of switches.
- scripts/texture-trace.py <log> <capture folder> <0xaddress> [out]:
  - checks file integrity;
  - models memory from the decoded pieces and compares each staged read, block by block;
  - for detiled vs staged, checks that each detiled block occurs in staged memory (no tiling code used);
  - reports the native plan vs Rust walk difference from the log;
  - decodes PNGs with Pillow and makes block-change masks between stagings;
  - prints the first incorrect stage.
  - Pillow 9.3 validated on known blocks: BC1 color0-only → (255,0,0,255); BC7 mode 6 all-ones → white.
  - Synthetic fixture with planted faults (3 stale blocks, 1 foreign detiled block): both found; first stage reported as memory at upload.
- Tests:
  - texture_trace::tests::fnv_matches_the_published_vectors ok; Python gives the same three vectors.
  - wombatvi-gpu lib (diagnostics, serial): 547 passed, 1 failed (placed_views_read_the_targets_levels_and_layers_exactly, passes alone; the known order dependence).
  - cargo check -p wombatvi with and without diagnostics ok; clippy shows no warnings in changed files.
  - clippy -D warnings stops at an existing needless_return in crates/wombatvi-core/src/policy.rs:200 (not this work).
  - Running the gpu tests needs wombatvi_descriptor_live.dll, wombatvi_diag.dll and MSYS2 ucrt64 on PATH.
- Not traced: the GPU copy from staging to texture, and the textures' own GPU memory.
- Next: owner run with target/texture-trace. Capture first to get the face texture's address, then a trace run (commands in the report).
- Bundle target/texture-trace (build dir target/rendering-correctness-build): wombatvi.exe BBBB0E87D4706BAE0247928C99DA19D052E9224608E3023EDA12DC54AA63151D. Launcher -Check exit 0. Not run.

## PHONE.EMISSIVE — how class-24 lighting reads the screen (2026-12-09)
- Inputs (read-only):
  - capture PHONE-20261208-105156, frame-1480-ops.txt (multi-line entries, so earlier greps saw truncated lines);
  - the owner's translated shader cache H:\FoxhoundExperimentalCache\shaders (owner: "by any means necessary"). Disassembled locally with target/dxc-v1.10.2611 into the session scratchpad; nothing copied into the repo.
- Ruled out:
  - VS u8 table slot 328264 is null for every lighting draw, lit classes 7/29 included.
  - Tile classification: the 12x7 R32_UINT per-tile class mask holds 0x21000001 (bits 0, 24, 29), so class 24 is marked present in tiles (logs 095455/103935, "target values as words").
  - Class-24 lighting PS ebe3cfbb7f589b5a writes all HDR channels from computed values, not constants.
- Finding (from the translated DXIL of ebe3cfbb7f589b5a; class-7 PS 78a7a69c077ecfdc also binds the slot):
  - The PS loads G-buffer 0x…8e0 (table s0+1264 = byte 5056; R8G8B8A8_UNORM) at the pixel.
  - It rebuilds the 32-bit word from the four bytes (×255, round) and decodes it as packed light:
    - channel = (word >> {0,9,18} & 0x1fe) × 2^((word >> 27) − 24) × a buffer scalar;
    - 3-bit index from bits 0/9/18, which selects entries of the 2 KiB constant table at s0+1400;
    - added into the HDR output.
  - The exponent is the alpha byte's top five bits. Alpha < 8 gives ×2^-24: black whatever the RGB.
  - The capture's RGBA8 dumps (to_rgba, formats 27-32) write alpha 255. "UI correct in G-buffer" was therefore judged on RGB only; alpha is unrecorded.
- Added (capture.rs, diagnostics only):
  - "target alpha": low/high/mean/zero% for every RGBA8 target dumped (also the 512x1024 UI target 0x…c40);
  - "per class as packed light": per class of the 24-bit class plane, mean alpha, top exponents, top 3-bit indices, mean decoded value.
- Bundle target/phone-alpha (build dir target/rendering-correctness-build), wombatvi.exe D3A6942E566CFD885F45739771519ABB51C966BD5BF3A53D9CE2AACD7B2FE565; launcher -Check 0; not run. Also contains the SKIN.TRACE code.
- Next: owner capture with phone-alpha while the phone is on screen. Read "per class as packed light" for class 0x1800 on 0x…8e0's successor, and "target alpha" for the UI target.
  - Exponent ≈ 0 there: the material's alpha output (or the UI target's alpha) is the first incorrect value. Trace that producer next.
  - Exponent sane but the decoded value ≈ 0, or the class-24 HDR is still black: look at the s0+1400 table entry and the buffer scalar.
- Phone NOT fixed.

## P0 PHONE.EMISSIVE — PENDING gameplay evidence
- crates/wombatvi-gpu/src/capture.rs preserves RGBA8 bytes and exports full-resolution RGBA PNGs. Added a padded-row and PNG round-trip regression with alpha 192 and 7.
- The existing class-24 consumer analysis identifies the packed-light format and exponent. The material producer, s0+1400 table values and lighting scalar still need correlation with a new capture. No runtime shader fix or Rust removal.
- Next: run the focused capture test, rebuild the isolated diagnostics bundle and capture the phone to identify the first bad runtime value.

## P0 SKIN.TRACE — PENDING gameplay evidence
- Existing trace and comparison paths retained. Source findings in SKIN.TRACE above are hypotheses until correlated with the affected physical bytes, upload, descriptor generation and sampled mip/layer.
- No changes, Rust removal or new skin tests. Prior synthetic and decoder/layout checks do not establish the cause of the affected texture or validate its fence lifetime.
- Next: identify the affected placed texture from the corrupt cutscene capture, rerun with VICTORY_TEXTURE_TRACE, and compare the resulting byte artifacts before changing synchronization.

### P0 manual gameplay capture

From the repository root in PowerShell, set the game executable path and use a fresh capture directory for each run. The launcher prints the corresponding log path.

```powershell
$game = 'X:\path\to\game.exe'
$settings = @{ Game = $game; Resolution = '1440'; Dlss = 'balanced'; FrameGen = $false
    Preload = 'FRAN'; PreloadCache = 'FRAN'; RamOffload = 'FRAN'; NoPrepare = $true }
$phone = Join-Path (Resolve-Path target).Path ('p0-phone-' + (Get-Date -Format yyyyMMdd-HHmmss))
& .\target\p0-native-diagnostics\Launch-WOMBATVI-Experimental.ps1 @settings -More @{
    VICTORY_CAPTURE = $phone; VICTORY_DIAG_KEY = '0x13'; VICTORY_DIAG_WINDOW = '4'
    VICTORY_TEXTURE_NO_WAIT = '0'
}
```

Press Pause while the phone UI is visible. Keep the run log, frame ops, and target dumps. The new diagnostics bundle includes byte-derived alpha statistics and the RGBA PNG export change. Correlate class 24 with the packed G-buffer, producer output, lookup table and scalar before selecting a runtime correction.

```powershell
$skin = Join-Path (Resolve-Path target).Path ('p0-skin-' + (Get-Date -Format yyyyMMdd-HHmmss))
& .\target\texture-trace\Launch-WOMBATVI-Experimental.ps1 @settings -More @{
    VICTORY_CAPTURE = $skin; VICTORY_DIAG_KEY = '0x13'; VICTORY_DIAG_WINDOW = '4'
    VICTORY_TEXTURE_NO_WAIT = '0'
}
```

Press Pause on a corrupt cutscene frame and use its ops file to identify the affected placed-texture start address. Repeat the same cutscene in a fresh run with that address set at startup.

```powershell
$address = '0xREPLACE_WITH_PLACED_TEXTURE_START'
$trace = Join-Path (Resolve-Path target).Path ('p0-skin-trace-' + (Get-Date -Format yyyyMMdd-HHmmss))
& .\target\texture-trace\Launch-WOMBATVI-Experimental.ps1 @settings -More @{
    VICTORY_CAPTURE = $trace; VICTORY_TEXTURE_TRACE = $address
    VICTORY_DIAG_KEY = '0x13'; VICTORY_DIAG_WINDOW = '4'; VICTORY_TEXTURE_NO_WAIT = '0'
}
python .\scripts\texture-trace.py '<log path printed by this run>' $trace $address
```

Verify actual output resolution, DLSS mode, Frame Generation, preload, wave64, offloading and synchronization in the logs. No gameplay run or performance measurement was performed in this checkpoint.

- PHONE focused regression, `cargo test -p wombatvi-gpu --lib --features diagnostics rgba8_dump_preserves_packed_light_bytes_across_padded_rows`, exit 0 (1 passed). Test PATH included the existing phone bundle DLL directory and GNU UCRT64. Runtime producer defect remains unresolved.

## P0 HLE.CORE.1 — implemented and validated on unstable

- C++20 owns the ordered registry, DLL matching, guest lookup, pseudo-module identities and host allowlist decisions through the v1 C ABI in native/hle/registry.{h,cpp}. Rust copies in the existing module declarations once and retains guest functions, Windows export lookup, provenance mapping, and memory-write and diagnostics interception.
- Removed the production Rust registry and matching/selection paths from registry.rs, host.rs, lib.rs, modules/kernel.rs and the app's run.rs. Rust module declarations and guest implementations remain. Cargo.toml, Cargo.lock and the existing HLE build.rs link the C++ under the Rust host's ABI. Root CMakeLists.txt and native/hle/{CMakeLists.txt,registry_check.cpp} build and exercise the same C++ under GNU UCRT64.
- HLE library tests exit 0, 182 passed and 2 ignored, including reference-address comparison and existing host/override tests. Initial compile exited 101 on incomplete call-site integration, fixed. First executable attempt exited 0xc0000135, resolved by using the existing diagnostic DLL directory and UCRT64 on PATH.
- Focused native CTest exit 0, HLE and diagnostics 2/2 in the packaging configuration. The first standalone CMake configure exited 1 because PATH picked Free Pascal GCC without cc1. GNU UCRT64 C/C++ and GNU Fortran 16.2 configured successfully in a fresh build directory.
- Release host and diagnostic packaging exited 0 with native-bc7, hybrid-preload, diagnostics and Fortran RAM/layout and native texture scheduler enabled. Launcher -Check and packaged executable --help exited 0. Package is target/p0-native-diagnostics. Executable SHA-256 63AC0A03DEB2469A2D6847E98F1C7A1663F5D2F22BCFDEDA4422EDE21D3CB67A.
- PE import inspection confirmed the three existing application DLLs and VCRUNTIME140/VCRUNTIME140_1, plus new MSVCP140.dll from native HLE. Deployment requires the Microsoft x64 Visual C++ runtime. MSVCP140.dll was present locally and the packaged CLI loaded successfully. No separate HLE DLL is needed.
- Exact next action: collect the manual PHONE and SKIN evidence above. No further HLE migration is scheduled. No game launch or FPS measurements.

## CAPTURE.PREFLIGHT (2026-12-09)
- Failed owner capture runs (PHONE-ALPHA-20261209-105707 and -113154, bundle phone-alpha): each folder holds only run.log, with no PNGs. Cause, verified in the scripts and the log: Launch-WOMBATVI-Experimental.ps1 (line 154) and play-wombatvi.ps1 (line 109) clear every VICTORY_*/WOMBATVI_* set in the window. VICTORY_CAPTURE, VICTORY_DUMP_TARGETS and VICTORY_LOG never reached the process: the log's switch dump has no VICTORY_CAPTURE and no "frame saved" line appears even for power-of-two frames. The key trigger initialized (key 0x13, window 4). Activation was unobservable: its log line was under wombatvi_gpu::queue, which the given filter excluded. The supported pass-through is -More @{...}. The play script also writes its own log, under the launcher's runtime folder (`WOMBATVI\logs`); my earlier "stderr only" claim was wrong. This is not phone evidence.
- Added (diagnostics only, no rendering change):
  - capture.rs:
    - preflight(): once, at the first present: the effective folder plus a write probe, dump_targets, frames and world. Warns if a dump is asked for without a folder, or if the folder is unwritable.
    - armed(): "diagnostic capture key detected", under the capture target; warns if nothing will be written.
    - finished(frame): "capture of frame N complete" with the written and failed files; warns on none.
    - A record of every PNG and ops-file write.
    - The two silent read-back failures (buffer creation, Map) now log.
  - queue.rs: calls these.
  - scripts/Launch-WOMBATVI-Experimental.ps1: warns about window variables that will not be passed; prints the diagnostics passed via -More and creates and shows the capture folder.
  - docs/agents.md: the preflight rules.
- Tests:
  - `cargo test -p wombatvi-gpu --lib --features diagnostics -- capture::` passed 4/4, including the new capture_writer_records_written_and_failed_files fixture.
  - `cargo check -p wombatvi-gpu` without diagnostics: exit 0.
  - clippy with diagnostics: clean for capture.rs and queue.rs.
  - Launcher parse: 0 errors.
  - The launcher block was simulated with and without -More and behaved as intended.
  - Bundle launcher -Check: ok.
- Bundle target/capture-preflight (build dir target/rendering-correctness-build): wombatvi.exe 6F05DB15CDEBA54A420095A423AA3671796B5C6C9626A5E214E875BC18EF9533. Built from the working tree, so it includes another session's uncommitted HLE registry work. Not run.
- Next: owner run with -More carrying the capture controls. Confirm the "capture preflight", "diagnostic capture key detected" and "capture of frame N complete" lines, then read "target alpha" and "per class as packed light". Phone NOT fixed.

## PHONE.GLASS (2026-12-09), capture target/P0-PHONE-20261209-115020 (frames 1300-1303)
- Capture context: bundle p0-native-diagnostics (63AC0A03…), VICTORY_BC7_NATIVE=FRAN. The key armed frames 1300-1303; PNGs and ops were written. VICTORY_DUMP_TARGETS was off, so there are no target pixels or alpha. The frame shows the cracked glass over a black screen.
- UI target 0x198846f1260 512x1024 f29: 38 draws in frame 1301, ops 2531-2665. The first is an opaque full-screen pass; the rest blend SRC_ALPHA/INV_SRC_ALPHA, without depth. Ops "picks" never show a view of it, nor of any 512x1024 resource, so its consumer is not identifiable from these ops. Mesh draws record `state []` and their descriptor reads are not fully listed.
- VICTORY_LEAVE_OUT drops 3 draws in 1301 (02384a60fda6f2d0 decal defrag, 731a39171b568298 heat haze). Neither is the phone.
- HDR 0x19882260c40 f10:
  - 281 draws, together with R32_UINT 0x19b8b578500: opaque, depth EQUAL, no depth write (class lighting).
  - 44 indirect draws with dual-source blend ONE/SRC1_COLOR, depth GREATER_EQUAL, no depth write: the glass/transmittance candidates. Pixel shaders bf05ff89f149bb54 (32), 53d5053666960035 (8), 4eb407bd8e8d0223 (4).
- DXC 1.10 disassembly of the cached translations: all three declare and write SV_Target0 (rgb, a = 0) and SV_Target1 (rgb = transmittance, a = 1). The dual-source output is NOT dropped by translation.
  - bf05…: transmittance = saturate(1 - opacity), where opacity = material term × input row 11.x (f16-rounded). It is forced to 1.0 when bit 0 of cbuffer reg 1 word 0 is set.
  - An opaque glass therefore requires the runtime opacity to be about 1. That is not determinable statically.
- Unresolved: whether the black is the glass (transmittance 0) or the screen emissive under it (lighting). Distinguishing them needs the HDR target before and after the glass draws, which the current diagnostics cannot dump; they dump only at frame end.
- No rendering change made. Phone NOT fixed.

## GPU.NATIVE P0.1 baseline checkpoint — 2026-12-09

- Started on unstable at 8c411bb5699e975b8c5797a87c19fd2832c0c498 with a dirty index and worktree. The existing native texture registry owns alias/layout metadata and the GPU write journal, and its ABI explicitly owns no GPU objects. Rust `resource.rs` still owns guest resource objects, committed/placed/address backing and host COM resources. Rust command-list and queue paths are part of the lifetime boundary. No native production ownership was added and no Rust was removed.
- Isolated artifacts and logs under `target/gpu-native-resource-baseline`. GNU UCRT64 16.2.0 CMake/Ninja configure and build both exited 0 with Fortran RAM, scheduler, layout, numerical comparison and diagnostics enabled. Build log shows actual Fortran objects and linked DLLs. Focused CTest registry/layout passed 2/2 (exit 0).
- `cargo test --offline --locked --target-dir target/gpu-native-resource-baseline/cargo -p wombatvi-gpu --lib --features diagnostics -- resource::` with matching isolated native DLL directories and GNU UCRT64 prepended to PATH exited 0 (26 passed, one ignored benchmark).
- Full `ctest --test-dir target/gpu-native-resource-baseline/native -j 8 --output-on-failure` failed before production edits (exit 8, 13/14 passed). `wombatvi_policy_repository` reported 10 violations involving existing scratch filenames, backup suffixes, Python bytecode and a script with NUL bytes. See `target/gpu-native-resource-baseline/ctest.log`. Preserve user files and policy checks.
- Next: resolve disposition of the exact files in the policy log without discarding user work, rerun full baseline CTest, then port authoritative GPU.RESOURCE ownership through the existing native texture registry and production recording/submission boundaries. Keep GPU.DESCRIPTOR, GPU.WATCH and GPU.TEXTURE gated on GPU.RESOURCE parity. PHONE.GLASS, PHONE.EMISSIVE and SKIN.TRACE remain open. No gameplay or FPS measurement.

- Isolated diagnostic release build exited 0 using `scripts/build-wombatvi-experimental.ps1 -AgilityDir target/capture-preflight/target/release/D3D12 -Diagnostics -CheckNumerics -BuildDir target/gpu-native-resource-baseline/host -BundleDir target/gpu-native-resource-baseline/bundle`. The packager checked required exports and linked Fortran engines. Launcher `-Check` and bundled executable `--help` both exited 0. The PE imports `wombatvi_descriptor_live.dll`, `wombatvi_diag.dll` and `fox_bc7_entropy.dll`; imports are in `host-imports.log` and bundle hashes in `bundle/BUILD-IDENTITY.txt`. Executable SHA-256 D29AE8EA05845B3CB946ADC673D9F99765B12DA6096CD73A7FDDC63CB430ADB9. Gameplay DLL load paths and backend activation were not verified by these startup checks.

## GPU.NATIVE P0.2 — guest backing ownership slice

- On unstable, the Windows guest resource now embeds a native backing record through the existing descriptor DLL. Native initialization resolves the guest address, assigns a generation and takes the committed allocation or retained placed-heap reference. Native destruction releases it through the existing allocator or heap callback. Address resources carry no owner. Allocation APIs and non-Windows behavior remain in Rust.
- Changed crates/wombatvi-gpu/src/resource.rs and native/texture_registry/texture_registry.{h,cpp}; extended native/texture_registry/texture_registry_check.cpp. The Windows Rust backing destructor was replaced. Guest identity, stale-handle validation, host COM ownership, recording pins and queue retirement still require migration.
- Rebuilt the descriptor DLL and focused native checks in target/gpu-native-resource-baseline/native. Registry/layout CTest passed 2/2. Cargo resource diagnostics passed 26 and ignored 1 after two build-only pointer typing errors were corrected. Logs are resource-backing-*.log under target/gpu-native-resource-baseline.
- Repository policy CTest still exits 8 with the same 10 pre-existing violations. No policy edits or cleanup. No gameplay or FPS measurement.
- Exact next action: move the host texture and depth twin COM references into native ownership, then validate recording and per-queue submission pins before descriptor migration.

## GPU.NATIVE P0.3 — host texture COM ownership slice

- HostTexture now transfers its ID3D12Resource reference to an embedded C++ owner in the descriptor DLL. Rust borrows the interface for existing D3D12 calls. The same path covers regular and tiled host textures and depth twin colour/plane HostTexture copies. Separate twin scratch buffers, descriptor references, recording pins and submission retirement still use their existing Rust ownership.
- Changed crates/wombatvi-gpu/src/{resource.rs,host.rs,descriptor/host.rs,queue/behind.rs}, native/texture_registry/texture_registry.{h,cpp}, and native/descriptor_integration/CMakeLists.txt. The DLL now compiles as C++23. Replaced the generated Rust COM destructor for HostTexture's primary reference with native release.
- Focused Rust resource diagnostics: 26 passed, 1 ignored. Full native CTest after rebuilding the affected DLL: 13/14 passed. Only wombatvi_policy_repository failed (same 10 violations, exit 8). Logs: target/gpu-native-resource-baseline/resource-com-{native,rust,ctest}.log.
- Exact next action: map native pin inputs from HostList state, deferred descriptor lane and twin scratch uses into the synchronous, late and published submission paths. Validate real independent-queue fence retirement and stale guest handle rejection before GPU.DESCRIPTOR.

### GPU.NATIVE P0.3 validation and stop condition

- Focused descriptor, host and queue filters passed 74, 132 and 10 tests respectively. The host filter includes descriptor-host tests, so these counts overlap. Host filter ignored 16 tests. Logs: target/gpu-native-resource-baseline/resource-com-{descriptor,host,queue}.log.
- Full diagnostic GPU library executable exited 101: 549 passed, 1 failed, 39 ignored. timeline::report::tests::real_waits_are_recorded_with_who_ended_them failed at timeline/report.rs:962 (expected Some(9180), got None). This test was outside the verified resource-only baseline, so its prior status and relationship to these changes are unverified. Full log: target/gpu-native-resource-baseline/resource-com-full-gpu.log. Implementation stopped at the owner's correctness gate.
- Isolated diagnostic bundle: target/gpu-native-resource-ownership/bundle. Build command: scripts/build-wombatvi-experimental.ps1 -AgilityDir target/gpu-native-resource-baseline/bundle/target/release/D3D12 -Diagnostics -CheckNumerics -BuildDir target/gpu-native-resource-ownership/host -BundleDir target/gpu-native-resource-ownership/bundle. Build exited 0, launcher -Check and executable --help loaded successfully. Executable SHA-256 D366C43A476A0923E5FE3BBD517E9CFAD443E3922B42176BD70B75D4AB105E8E.
- PE inspection matched all named bundled imports to exports, including 38 descriptor DLL imports (four new ownership entry points), eight diagnostics DLL imports and 18 memory DLL imports. Bundled runtime dependencies resolved in the package or Windows System32/API sets. GNU Fortran 16.2 layout, RAM and prediction objects were compiled and linked. Confirmed from Ninja link inputs and final PE symbols. The first symbol verification used the wrong RAM module name; the corrected verification passed. Logs: resource-ownership-{package,verify,fortran}.log under target/gpu-native-resource-baseline.
- Exact next action: reproduce the failing timeline test under the same configuration and establish whether it also fails on the recorded source baseline before resuming GPU.RESOURCE. Guest identity/stale-handle validation, recording pins and independent-queue retirement remain incomplete. GPU.DESCRIPTOR, GPU.WATCH and GPU.TEXTURE replacements were gated and not started. PHONE.GLASS, PHONE.EMISSIVE and SKIN.TRACE investigations remain open. No game launch, rendering claim, FPS measurement, commit, push or promotion.


## GPU.NATIVE P0.3 — resumed correctness gate

- Fixed the placed-view GPU fixtures in crates/wombatvi-gpu/src/resource.rs. A serial two-test run reproduced the failure after either a_drawn_partial_view_reads_the_target_and_title_memory_exactly or alias_buffers_are_one_per_view_reused_and_released_under_pressure. Those fixtures released the cache's guest references while leaving their raw pointers in PLACED_TEXTURES. Fixture teardown now evicts each view before releasing it. Production ownership was unchanged.
- With the matching ownership-bundle DLL directory and UCRT64 on the process PATH, diagnostic resource tests passed 26 with 1 ignored (exit 0). The full diagnostic library passed 550 with 39 ignored in both normal and single-threaded runs (both exit 0). The prior timeline failure also passed in isolation. Logs: target/gpu-native-resource-baseline/resource-resume-{focused,fixed,full,full-serial-fixed,timeline,pairs}.log.
- Using the older baseline bundle with the newer test executable returned 0xC0000139. That run is excluded from functional results. Native CTest from the matching ownership build passed 13/14, exit 8, with the same ten policy violations in wombatvi_policy_repository. The repository policy remains a release blocker. Log: target/gpu-native-resource-baseline/resource-resume-ctest.log.
- No new production authority, Rust removal, bundle, gameplay or performance measurement in this checkpoint. Next: implement versioned native guest identity and lookup, then move recording and submission pins and validate retirement with independent queue fences before GPU.DESCRIPTOR.

## GPU.RESOURCE — native placed-view ownership

- The existing C++23 texture registry now owns the placed-view guest references and the address/description index through the versioned placed-view C ABI. Removed the Windows Rust placed-view map. Rust still serializes view creation and implements guest COM methods, host materialization, recording and queue lifetime policy. Lookup borrows a reference retained for the run. Failed publication releases the untransferred guest reference. The fixture takes its cache reference before testing release.
- Files: crates/wombatvi-gpu/src/resource.rs, crates/wombatvi-gpu/src/texture/registry.rs, native/texture_registry/texture_registry.h, native/texture_registry/texture_registry.cpp, native/texture_registry/texture_registry_check.cpp.
- Native configure/build and numerical check passed. The native registry fixture exercises duplicate insertion, lookup, transfer, stale take and exactly-once cleanup. Full CTest in target/gpu-native-resource-placed/host/native passed 13/14, exit 8, with the same ten repository policy violations. Diagnostic Rust focused tests using matching bundle DLLs passed 26 with 1 ignored, exit 0. Full diagnostics passed 550 with 39 ignored, exit 0. Logs: target/gpu-native-resource-baseline/resource-placed-{package,ctest,focused,full}.log.
- GPU.RESOURCE remains partial. General guest generation validation, recording pins, per-queue retirement and device-removal handling still require migration. GPU.DESCRIPTOR and GPU.WATCH remain gated on full resource parity. Next action: trace resource references through HostList state, deferred descriptor versions and twin scratch buffers, then transfer the pinned references to each independent submission fence. No gameplay or performance measurement.
- Focused native registry/layout CTest passed 2/2 (exit 0). The Rust placed-view GPU readback ran with the native registry and reported 21 exact subresources, one partial plan and 12 layout-engine plans (exit 0). Logs: resource-placed-native-focused.log and resource-placed-readback.log in the baseline log directory.
- Isolated release bundle target/gpu-native-resource-placed/bundle built with scripts/build-wombatvi-experimental.ps1 -AgilityDir target/gpu-native-resource-ownership/bundle/target/release/D3D12 -Diagnostics -CheckNumerics -BuildDir target/gpu-native-resource-placed/host -BundleDir target/gpu-native-resource-placed/bundle (exit 0). Launcher -Check and wombatvi.exe --help both exited 0. Cargo features native-bc7,hybrid-preload,diagnostics. GNU UCRT64 Fortran 16.2 compiled and linked layout, RAM and prediction objects. CMake enabled Fortran RAM, scheduler, layout and diagnostics.
- The host imports 41 descriptor, 8 diagnostics and 18 memory DLL symbols, all matched against packaged exports. The new production imports are placed find, insert and count. The fixture-only take entry point is exported but absent from release host imports. Binary SHA-256 values are in the bundle BUILD-IDENTITY.txt; executable 5466320F36D426A3C36211FA5870FA2654CD495A1042C81C5BC5EC3A3897A54E, descriptor DLL 0B8DA9FE036911D6BA6BDAB538DFFAB72EAB51E35035DBD18CEA7DDA9603EDFB. Agility hash and PE verification are in resource-placed-abi.log. Bundle identity reflects the dirty unstable worktree and includes concurrent-session work. This is a partial GPU.RESOURCE diagnostics build.

## Unified rendering capture — release and launcher validated (2026-12-09)

- Bundle `target/render-p0-unified`, built from the dirty `unstable` tree at `8c411bb5699e975b8c5797a87c19fd2832c0c498`. Reused `target/gpu-native-resource-placed/host` intermediates. The packager used the matching native CMake products. Only the new bundle was written. No production Rust removal, shader translation change, rendering fix, gameplay run or gameplay FPS measurement.
- PHONE captures one Pause-triggered frame. It reuses the frame operation and descriptor listing, alpha-preserving target output, classification stats and indirect argument diagnostics. RGBA8, R32_UINT and RGBA16 targets are also saved as packed rows. The class-24 shader `ebe3cfbb7f589b5a` and glass candidates `bf05ff89f149bb54`, `53d5053666960035` and `4eb407bd8e8d0223` get immediate before/after copies of the first bound color resource when it is a single-slice, single-mip, single-sample RGBA16 float/typeless texture. Files contain original little-endian half words with row padding removed. A separate TXT records draw and candidate state, including guest/host RT0 blend and write masks. Captures are tied to recording lifetime and mapped on the established completed-submission path. Candidate indirect commands are recorded individually during the window.
- SKIN reuses the existing DirectStorage/BCPack, WATCH, staging and detile diagnostics. Select up to 16 nonzero hexadecimal guest addresses for byte tracing from startup, which preserves pre-Pause streaming history. The Pause frame lists draw-time view candidates and published descriptor generations. Without addresses it is a discovery capture. BOTH captures a single gameplay session with PHONE and SKIN subdirectories and shared runtime log. The combined draw listing is in PHONE. Each subdirectory has a manifest with build identity and hashes.
- Capture limits are one frame, up to 96 frame targets and a 768 MiB target budget, up to 4 HDR draws per candidate shader and a 384 MiB HDR budget, and up to 512 SKIN payload files totaling 2 GiB. `VICTORY_CAPTURE_ONCE=TILL`, `VICTORY_BLEND_TRACE=TILL` and `VICTORY_TEXTURE_TRACE_DIR=<folder>` have explicit diagnostics readers. Pause uses `VICTORY_DIAG_KEY=0x13` and `VICTORY_DIAG_WINDOW=1`. The launcher forwards them through `-More`.
- Files changed for this milestone are `crates/wombatvi-gpu/src/{capture,draw,host,texture_trace}.rs`, `crates/wombatvi-gpu/src/{pipeline,descriptor}/host.rs`, `scripts/{Capture-P0,Launch-WOMBATVI-Experimental,play-wombatvi}.ps1`, and this checkpoint.
- Focused native CTest passed 7/7 (exit 0). Full native CTest passed 13/14 (exit 8). `wombatvi_policy_repository` reported 14 workspace asset-policy violations. Existing files and policy checks were preserved. See `target/render-p0-ctest.log`.
- Focused GPU filters, each exit 0: capture 6 passed, dual-source blend 1 passed, texture trace 1 passed, resource 27 passed/1 ignored and descriptor 74 passed. The updated full parallel run exited 101 with 553 passed, 39 ignored and one failure in `descriptor::tests::records_copied_as_bytes_are_made_at_the_next_sync` at `host.made(5)`. That test passed in focused and serial runs. Final full serial diagnostics passed 554 with 39 ignored (exit 0). Logs `target/render-p0-{focused,gpu-final,gpu-serial-final}.log`. The dual-source regression checks host blend state preservation, and the HDR regression checks raw bytes and bounds.
- Diagnostics-disabled release check and diagnostic release package exited 0. PHONE, SKIN and BOTH `-Check`, all three alternate comparison flag mappings, experimental launcher `-Check` and packaged `--help` exited 0. The launcher printed the actual inherited child environment immediately before executing `--help`. Gameplay parsing and capture on the title remain pending.
- PE validation matched 41 descriptor DLL, 8 diagnostics DLL and 18 memory DLL imports to packaged exports, including `wtr_com_drop`. Bundled dependency imports were resolved. GNU Fortran 16.2 RAM, prediction and layout objects were checked in Ninja link inputs and the corresponding symbols in the shipping DLLs. The numerical harness passed. See `target/render-p0-{build-final,abi,no-diagnostics-final}.log`.
- Executable SHA-256 `6025BFD94C6703FD0831E43899B0E5090464ECB1F3F9CD85A0EEC9D05C938B1E`. Descriptor `0B8DA9FE036911D6BA6BDAB538DFFAB72EAB51E35035DBD18CEA7DDA9603EDFB`, diagnostics `318F30BBC28EC36ADA85C710C668FDFBFE0D0712A3CC4FAC044FEDEE80FF84DA`, BC7/memory `4B6DC2392157BD603896E70387C0F85BB392B8058675B9F0020ED562B3FD2A9A`, signed Agility `70A6D47D335B4A15180544C01A35B84474522A369DC582D85FE057313A3AEAA0`. Runtime-library hashes are in `target/render-p0-unified/BUILD-IDENTITY.txt` and every capture manifest.
- Launcher requests 2560×1440, native BC7 and native detile by default, with conservative texture synchronization, Frame Generation FRAN, forced preload FRAN, preload cache FRAN, RAM offload FRAN and native wave64 FRAN. The runtime has no NVMe offload reader. Shader widening uses established defaults. The launcher requests Balanced with the discovered Streamline SDK and explicitly selects the title upscaler when the SDK interposer is absent. The RTX 4070 stand-in probe reported 0×0 optimal size and was stopped after 90 seconds (exit -1). Actual gameplay DLSS activation or fallback is pending. See `target/render-p0-dlss-probe.log`.
- Next action is the owner’s matching gameplay captures. Find the actual UI target producer and consumer, compare raw HDR at class-24, candidate glass and final composition, then inspect the selected skin resource from decode to sampling. Actual runtime transmittance, glass opacity inputs and shader CBV contents, descriptor replacement timing, the first incorrect skin stage and any common root cause remain unresolved. HDR deltas are evidence from a bounded candidate sample. They do not directly measure SV_Target1.

From the repository root in PowerShell 7, run the desired mode and press Pause/Break when the affected scene is visible. For PHONE, use separate sessions for incomplete streaming and fully resident states. For SKIN, start with discovery if the guest address is unknown, then pass the address from the frame operation listing. Launches produce unique capture folders, `runtime.log`, a file inventory and a compact Desktop TXT on exit.

```powershell
$game = Read-Host 'Full path to the title executable or its directory'
.\target\render-p0-unified\Capture-P0.ps1 -Mode PHONE -Game $game
.\target\render-p0-unified\Capture-P0.ps1 -Mode SKIN -Game $game
.\target\render-p0-unified\Capture-P0.ps1 -Mode BOTH -Game $game

# Use the address identified in discovery.
$address = Read-Host 'Guest texture address in hexadecimal'
.\target\render-p0-unified\Capture-P0.ps1 -Mode SKIN -Game $game -TextureAddress $address

# Select one comparison per matched run.
.\target\render-p0-unified\Capture-P0.ps1 -Mode SKIN -Game $game -TextureAddress $address -Comparison Bc7Reference
.\target\render-p0-unified\Capture-P0.ps1 -Mode SKIN -Game $game -TextureAddress $address -Comparison Bc7Compare
.\target\render-p0-unified\Capture-P0.ps1 -Mode SKIN -Game $game -TextureAddress $address -Comparison DetileReference
```

Use `-NoPrepare` for an already prepared cache and `-StreamlineDir` to select an SDK directory. An exact no-game check is `pwsh -NoProfile -File target/render-p0-unified/Capture-P0.ps1 -Mode BOTH -Check`.

## GPU.RESOURCE continuation — native stencil twin scratch owner

- On unstable, `crates/wombatvi-gpu/src/resource.rs` transfers the stencil twin's copy-through buffer reference into the existing native COM owner. `crates/wombatvi-gpu/src/host.rs` borrows the resource for barriers and copy locations. This replaces the Rust COM destructor for that reference. No Rust module or dependency was removed.
- Lifetime trace: `HostList::states` and `TwinUse` keep their texture and twin Arcs for the recording. Synchronous submit waits on the host fence. Late submit keeps detached lists in `Flight` through landing and recycling. Published submit sends through `Handoff` with the flight already in the completion line. Deferred descriptor replacements still retire Rust COM references through `retire_resource(s)` based on global submission counters. The relay copy queue has its own fence and local retained buffers. These are separate lifetime paths and still need an explicit native pin handoff.
- Logs and isolated builds are in `target/gpu-native-resource-continuation`. Rust resource diagnostics passed 26 with 1 ignored (exit 0). Exact stencil GPU readback passed (exit 0). Exact placed-view GPU readback passed with 21 matching subresources (exit 0). Diagnostics-only full suite passed 553 with 39 ignored in each of five parallel runs and one serial run (exit 0). The historical timeline failure did not recur in these runs or four pre-change artifact runs. Its test uses a fixed sleep before releasing the contended lock, so the runs do not resolve the scheduling dependency.
- Full native CTest passed 13/14 (exit 8). The only failure was `wombatvi_policy_repository`. The checker directly exited 1 with 14 violations, matching the later rendering checkpoint. Compared with the ten-violation placed-view log, there are four additional findings for `wombatvi.ico` (two), `wombatvi.rc` and `jesus.txt`. The policy release blocker remains.
- Isolated release diagnostics package, launcher `-Check` and executable `--help` exited 0. The bundle is `target/gpu-native-resource-continuation/bundle`. PE inspection matched 41 descriptor, 8 diagnostics and 18 memory imports against the packaged exports. Fortran 16.2 compiled the RAM, prediction and layout modules and their object files are in the shipping DLL link inputs. The numerical harness passed. Executable SHA-256 F997A4274B426D2DA6F6A310F2105F5B03FF366B7954ACBF7341EC7D79828822. Descriptor DLL SHA-256 EB7D8C5537CBB90DBEF17DD4F0B25529975E3AC283EB50112AE9731ED084E6E1. Full hashes are in the bundle BUILD-IDENTITY.txt.
- RESOURCE remains partial. Guest identity and release still use the Rust boxed pointer and refcount. Native stale-handle and duplicate-release protection, allocation rollback at identity publication, recording-to-submission pin transfer, independent queue retirement and device-removal validation remain pending. Exact next action: define a generation-carrying internal guest resource identity and atomic pin acquisition against final release, then integrate those pins at synchronous submit, late/published flight handoff and copy-queue submission. Verify each with concurrent release, allocation failure and distinct-fence fixtures before opening DESCRIPTOR or WATCH. No gameplay launch or FPS measurement.

- Full GPU diagnostics with the release feature set (diagnostics, hybrid-preload, native-bc7) passed 554 with 39 ignored (exit 0), logged in full-release-features.log. The recorded descriptor publication failure did not recur in this run. No new native lifetime differential fixture was run because the remaining pin and identity paths have yet to be implemented.

## POLICY.BASELINE (2026-12-09): repository policy is a release/promotion blocker only
- Rule (owner): `wombatvi_policy_repository` blocks release and promotion, not local functional engineering. Do not weaken, disable or bypass the checker. Do not delete user files without authorization. Report policy failures separately from compile, link and functional failures. Stop dependent migrations only on functional regressions. Do not re-investigate the known violations unless their number or nature changes.
- The recorded "14 violations" (render-p0-ctest.log) included 5 caused by this session's work, not pre-existing:
  - apps/wombatvi/res/wombatvi.rc (1): removed. build.rs now writes the script to OUT_DIR.
  - scripts/__pycache__/texture-trace.cpython-310.pyc (2): my own untracked bytecode cache, removed. texture-trace.py usage now uses `python -I -B`.
  - apps/wombatvi/res/wombatvi.ico (2: type, NUL bytes): pending an owner decision (a policy.c exception with a reason, or keeping it outside the repo).
- Checker run directly (`target/rendering-correctness-build/native/native/tools/wombatvi_policy.exe --root G:/fortran/WOMBATVI`), exit 1, 11 violations:
  - Pre-existing baseline (9; user/stray files, untouched):
    - `=` (… Get-Content -LiteralPath -Raw)
    - `N`
    - `h -LiteralPath $Path -Algorithm SHA256).Hash)`
    - `victory-shadersrcemitlower.rs'; Select-String …`
    - apps/wombatvi/src/translate.rs.wave64-backup
    - crates/wombatvi-shader/src/emit/wave64_native.rs.graph-backup
    - crates/wombatvi-shader/src/emit/wave64_native.rs.trace-backup
    - jesus.txt (NUL bytes)
    - scripts/Compare-Foxhound-WOMBATVI-LARP-V4-signed.ps1 (NUL bytes, likely UTF-16)
  - Icon (2): see above.
- Baseline for comparison: these 9, plus the icon's 2 until it is decided. Any other finding is new and must be reported.
- Update: owner chose a policy exception for the icon. Changes: native/tools/policy.c EXCEPTIONS entry for apps/wombatvi/res/wombatvi.ico, with a reason; docs/asset-policy.md section "The program's icon"; "The one exception" renamed "The BCPack exception". Rebuilt wombatvi_policy (target/rendering-correctness-build). `ctest -R policy`: wombatvi_policy_test passed; wombatvi_policy_repository failed (exit 8) with exactly the 9 pre-existing violations above. **Policy baseline = 9.**

## SHADER.NATIVE P0.1 — resident 2D SRV calculation validated, milestone open

- On unstable, the Windows production descriptor path at `crates/wombatvi-gpu/src/descriptor/host.rs` calls `tiles::show_from` for tiled 2D and 2D-array views. `native/shader/sampling.cpp` now owns its resident mip-window calculation through `wombatvi_srv_mip_window_v1`, built as C++23 in the existing descriptor DLL. Removed the Rust production arithmetic for that calculation. Rust retains descriptor construction, resource publication, guest instruction lowering, format handling and sampler translation. There is no native guest emitter, AVX2 shader calculation or rendering correction in this slice.
- Runtime, offline translation and PSO warming in `apps/wombatvi/src/{main,run,translate,warm}.rs` share the new `<cache>/shader-native-p0-v1/{shaders,pipelines}` namespace. Existing cache keys and ABI are unchanged within the namespace. The cache key test passed for hits, misses and build fingerprint changes. Actual title cold/warm cache equivalence and future native emitter/root/descriptor ABI key inputs remain pending.
- Local validation in `target/shader-p0-validation`. CMake/Ninja configured and built with GNU UCRT64 C, C++ and Fortran 16.2.0 and RAM/layout/scheduler/numerical/diagnostic targets enabled (exit 0). GNU Fortran RAM, prediction and layout objects linked into the native DLLs. The numerical comparator ran successfully. Rust `cargo test --offline -p wombatvi-gpu --lib tiles::tests -- --test-threads=1` passed 4, ignored 2 (exit 0), including 6,125 exact native/reference cases. The existing full card suite skipped on missing Windows Graphics Tools. The new focused `cargo test --offline -p wombatvi-gpu --lib tiles::tests::native_mip_window_gpu_readback -- --ignored --nocapture` executed on hardware, tiled resources tier 4, and matched 8 readback words (exit 0). It checks a distinct RGBA8 pattern, level selection and component constants through the production native call. This fixture uses CS 5.1. The separate existing phone_screen SM 6.6 fixture passed nine dispatch scenarios pixel-exact on NVIDIA with Agility 620; DXC and dxv passed all three fixture stages (exit 0).
- Full `ctest --test-dir target/shader-p0-validation/native --output-on-failure` passed 15/16 (exit 8). The sole failure was the asset-policy check with 10 findings. The nine recorded findings remain, and the pre-existing untracked `wombie.txt` adds a NUL-byte finding. The checker did not flag any file added or edited by this change.
- `cargo build --offline --locked --release --target-dir target/shader-p0-validation/cargo -p wombatvi --features diagnostics,hybrid-preload,native-bc7` and local `wombatvi.exe --help` with the matching native build on PATH exited 0. PE logs confirm the executable import and DLL export for the mip-window ABI. SHA-256 for the executable and three native DLLs is in `target/shader-p0-validation/hashes.log`. No final bundle, launcher -Check for this build, gameplay activation or performance measurements.
- HLE.CORE.1 remains validated by its native check. GPU.RESOURCE has native placed-view and COM ownership slices with Rust lifetime policy still present. GPU.DESCRIPTOR uses the native allocator and includes virtualization/publication paths. GPU.WATCH has GPU journal integration with remaining Rust tracking. No ownership migration was restarted.
- PHONE glass coverage/transmittance, packed emissive and descriptor/resource publication remain separate open hypotheses. SKIN sampling corruption remains unresolved. No title operation was proven incorrect. The production SRV `fits` path can substitute the backing resource's typed format for a requested format in the same family, including sRGB/linear. The historical log reports host format casting support but does not identify this substitution as the first incorrect PHONE or SKIN operation.
- Exact next action for P0.1: trace the actual texture/view creation pairs that enter `fits`, including the requested and created DXGI format, component mapping and publication generation. Reproduce a differing typed view in a production-path D3D12 readback before changing resource creation or format handling. Then validate the remaining GFX10 sample/load/gather and resident replacement cases. P0.2 through P0.4 and final packaging remain gated on P0.1 completion. The policy failure separately blocks release/promotion. No title launch, cache deletion, commit or push.

## CASSANDRA V5 automation runner (2026-12-09)

- Added the owner-invoked runner at `target/cassandra-v5-20261209-141236/Compare-CASSANDRA-V5.ps1`. It uses offline release fixtures, independent warmups and measured repetitions, scoped bundle discovery, sequential native smoke runs, per-run save and cache isolation, and incremental CSV reports with HTML and XLSX exports. No production Rust or native architecture changed.
- Ran `pwsh -NoProfile -NonInteractive -File target/cassandra-v5-20261209-141236/Compare-CASSANDRA-V5.ps1 -ValidateOnly -OutputDirectory target/cassandra-v5-20261209-141236/validation` (exit 0). W1/W2 each passed the bundled launcher Check and executable help. The manifest records hashes and Fortran link inputs for the RAM and descriptor-layout DLLs. The newer shader-validation executable is recorded as unpackaged. FOXHOUND and LARP-AMD have configured source trees without a discovered reference release executable. No pre-migration W0 was verified. W3/W4 lack verified integrated title DXR.
- Checked all required CSV/summary outputs and parsed the 21 XLSX package entries. Synthetic checks verified stdout/stderr capture, nonzero exit codes, timeout enforcement and a 2x lower-is-better delta. The isolated release native fixture targets built and the descriptor batch fixture linked. No gameplay, timed fixture suite, or standalone DXR dispatch was executed.
- W1/W2 are UNMATCHED smoke configurations. The existing replay command replays a captured GPU frame. No shared title replay or trusted phone/skin capture scene was verified. Unsupported or unwired fixture coverage and unavailable runtime metrics remain explicit in the reports. No FPS, rendering parity, or regression result has been measured.
- Next action is parent execution of ValidateOnly against `C:\Users\Koltin\Desktop\CASSANDRA-V5-AUTO-20261209-141236`, then normal invocation on exit 0. Inspect the runtime activation and failure evidence before interpreting any timings.

## SKIN.AB — owner 2x2 run read (2026-12-09)
- Input: H:\WOMBATVI-Diagnostics\SKIN-AB-20261209-145131 (A reference, B native BC7, C native detile, D both). Bundle phone-alpha D3A6942E…; all four exit 0, no ERROR lines.
- None of the runs has a Pause capture, a texture trace (VICTORY_TEXTURE_TRACE), or a "BC7 compare" mismatch line. The PNGs are only the power-of-two frames, and no face is legible in them.
- Seen in all four, including all-Rust A: "changed after its upload with nothing to tell of it: uploaded again" (A 87, B 131, C 200, D 200; the latter look capped). Most have gpu_landed_here/elsewhere=false and watch_guarded=false: an unannounced write to unguarded pages, independent of the BC7 or detile choice.
- No first incorrect value is established, so no fix has been made. Missing: the owner's per-run visual verdict (corrupt face in A/B/C/D?) and a Capture-P0.ps1 SKIN trace run (commands above, RENDER-P0 section).

## TEXTURE.NUKE P0.1 — native BC1/3/4/5 serialization (2026-12-09)

- On `unstable` at `fe6ca600ca5bed74fe729577a224a547e37f3968` with a dirty worktree. `native/texture_layout/bcpack_bits.f90` owns BC1/3/4/5 endpoint packing, bias removal, selector remapping, and little-endian serialization via `wombatvi_bcpack_serialize_v1`. `crates/wombatvi-formats/src/bcpack.rs` calls the existing descriptor DLL per batch of up to 64 blocks in Windows builds with the existing `native-bc7` Cargo feature. `crates/wombatvi-formats/src/bcpack_native.rs` retains the existing BC7 path. The Rust serializer remains available to the explicit byte-reference decoder and builds without that feature. No Rust module was removed. Rust still reconstructs entropy, the reference history and residuals, and BC6 blocks. BC payloads stay compressed for GPU sampling.
- `CMakeLists.txt`, `native/descriptor_integration/CMakeLists.txt` and `scripts/build-wombatvi-experimental.ps1` require GNU Fortran for the layout engine. The former layout stub is outside the build. A standalone configure with layout OFF failed as expected (exit 1). GNU UCRT64 tools from `G:/msys64/ucrt64/bin`, version 16.2.0, built layout and BC packing with `-std=f2018 -O2 -fno-lto -Wall -Wextra -Werror`. The descriptor DLL exports the BC ABI and the release executable imports it. The linked module adds no Fortran runtime DLL dependency.
- `crates/wombatvi-hle/src/modules/dstorage.rs` labels the Fortran packing path in `crates/wombatvi-gpu/src/texture_trace.rs`. When a decoded destination overlaps a selected texture, diagnostics compare against the Rust reference and report the first differing byte. Existing file limits remain in use. This extends the decoded-payload stage. End-to-end S0–S6 and deterministic concurrent-write validation remain open.
- The specified transitional Rust files all exist. `formats/texture.rs` still owns general guest layout construction and the fallback byte walk. The native layout engine already serves alias plans through `resource.rs` and `texture/registry.rs`. `upload.rs`, `pool.rs`, `texture.rs`, `texback.rs`, `tiles.rs` and `resource.rs` retain upload, staging, readback, mappings and lifetime responsibilities. `texture/ahead.rs` and `texture/scheduler_shadow.rs` retain streaming and scheduling coordination. No C++ ownership or residency policy migration in this slice. `dstorage.rs`, `xmem.rs` and `experimental-memory` remain dependencies for storage, memory mapping and native/cache interop.
- Logs in `target/texture-nuke-native-build`. `cargo test --offline --locked --release --target-dir target/texture-nuke-native-build/cargo -p wombatvi-formats --features native-bc7` passed 52 with 5 ignored (exit 0). Includes independent BC5 expected bytes, fixed-seed comparisons with guard bytes, and BC1/3/4/5 production decode comparisons across partial and full batches. `wombatvi-gpu` tiles tests with diagnostics and hybrid-preload passed 4 with 2 ignored (exit 0). The separately executed hardware resident SRV fixture matched 8 readback words (exit 0).
- `ctest --test-dir target/texture-nuke-native-build/native -j 4 -V` passed 15/16 (exit 8). The sole failure was `wombatvi_policy_repository`, with the existing ten findings including `wombie.txt`, identical to the latest comparable checkpoint. Alias-journal and phone-screen D3D12 fixtures ran on NVIDIA vendor `10DE`, device `2786`, shader model 6.6, Agility 620. The journal passed 123 frames and the phone fixture passed nine cases pixel-exact. These existing fixtures do not follow the new BC serializer's output to shader samples. The full card test and external BCPack reference fixtures were not run.
- Existing BCPack synthetic benchmark, three runs of 40 iterations over matched 16,384-block streams per format, found median production/reference output MB/s of BC1 105.2/105.0, BC3 102.8/102.9, BC4 97.7/98.8, and BC5 102.2/103.8. Fixed-width loop unrolling recovered the initial 3–17% throughput loss in this comparison. These runs include entropy and history, use warm repeated inputs, and do not measure gameplay. Cold, staging, upload and FPS measurements remain open.
- PHONE.GLASS and PHONE.EMISSIVE unresolved. SKIN.TRACE has no demonstrated first incorrect stage. Owner title captures with matched streaming states remain required. Exact next engineering action: run a known-block BC fixture from native serialization through guest tile conversion, verified D3D12 upload, full subresource readback and shader sampling, then compare selected title bytes at decoded, tiled, staged, readback and sample stages. P0.2–P0.8, integrated residency handoff and matched RAM FRAN/TILL gameplay remain open.

## TEXTURE.NUKE P0.1 — recovery after Ctrl+C (2026-12-09 15:27)
- State found: source edits ended 15:23:23, the P0.1 checkpoint above was written at 15:24:58, and the final diagnostics package finished at 15:25:07 (package-final.log: "Experimental bundle …"). The interruption came after packaging, before the bundle was validated or recorded. No build processes were left running. No source file was partially written: every file changed is older than the checkpoint.
- Bundle target/texture-nuke-native-20261209-152347156, built from fe6ca600 (dirty), features native-bc7, hybrid-preload, diagnostics; Fortran RAM, scheduler and layout ON. wombatvi.exe A4F0324AA4693FEA92E6BD1FF7469C0DA529A0DC942AADF61740325CEEE19E11; descriptor DLL 8EFB3F08…; diag 56F8EEFB…; fox_bc7_entropy 4B9A0863…. All seven bundled binaries re-hashed and match the package log.
- Recovery validation: the bundle's launcher -Check exited 0 (target/texture-nuke-native-build/recovery-check.log); wombatvi.exe --help exited 0 (recovery-help.log). Not run in game; no FPS measured.
- Nothing reverted or rebuilt. Exact next action is unchanged: the P0.1 end-to-end known-block BC fixture (native serialization → guest tiling → D3D12 upload → readback → shader sample).

## TEXTURE.NUKE P0.1 — end-to-end known-block BC1 fixture (2026-12-09)
- Added `crates/wombatvi-formats/src/bcpack.rs` `serialize_fixture_blocks` (doc-hidden fixture hook over the production `serialize_plain`, native Fortran with native-bc7; not called in production).
- Added `crates/wombatvi-gpu/src/tiles.rs` test `known_bc1_blocks_survive_tiling_upload_and_sampling` (ignored by default, hardware), built on the existing Rig. Steps:
  - 256 known BC1 blocks (134 four-colour, the rest three-colour) from the production serializer;
  - GFX10 SW_64KB_S tiling (`Layout::tile`);
  - detile at the card's pitch by the native plan (`cached_detile_plan().execute`) and the Rust walk;
  - upload to a committed BC1 texture, whole-subresource readback, and a point-sampling compute shader over all 4,096 texels.
- Result (RTX 4070, tier 4): native plan = Rust walk = known blocks; readback byte-exact; endpoints and three-colour black sampled exactly; 1,606 interpolated texels within 5/255 (111 beyond 3). The interpolant bound of 5 was set from this measurement (the card's BC1 interpolation precision); it is not a spec constant. Log: target/texture-nuke-native-build/bc1-e2e.log.
- Command: `cargo test --offline --locked --release --target-dir target/texture-nuke-native-build/cargo -p wombatvi-gpu --features diagnostics,hybrid-preload,wombatvi-formats/native-bc7 --lib tiles::tests::known_bc1_blocks_survive_tiling_upload_and_sampling -- --ignored --nocapture`, with the build's descriptor_integration and diag_trigger DLL folders and G:\msys64\ucrt64\bin on PATH.
- Also: wombatvi-formats --features native-bc7 52 passed / 5 ignored; clippy on wombatvi-formats without native-bc7 is clean.
- Limits:
  - the Rust layout has no address pattern for the XOR modes (`_X`), so titles' XOR-swizzled textures are not covered;
  - BC3/4/5 and mips/arrays are not covered;
  - title bytes are not compared at the decoded, tiled, staged, readback and sample stages.
- The bundle predates this test (test code only; production unchanged except the unused hook). SKIN is not fixed: this shows that the BC1 serialize/detile/upload/sample chain is correct on known blocks in a non-XOR layout.
- Next: decide with the owner whether to extend the fixture to BC3/BC5 and mips, or to cover XOR-mode textures through the native layout engine (the path title textures use).

## TEXTURE.NUKE resume — status and known-block GPU fixture (2026-12-09, supersedes the BC1-only entry above)
- Recovery: no change since the 15:32 checkpoint; the bundle remains valid (recovery section above). Owner instructions are in docs/CLAUDE.md (mandatory Fortran, branch unstable).
- Milestones:
  - P0.1 PARTIAL. Fortran BC1/3/4/5 serialization is integrated. Rust still owns entropy, history/residual reconstruction, BC6 and the format table.
  - P0.2 PARTIAL. The native detile plan equals the Rust walk on non-XOR layouts. Native layout addresses are checked against independent addrlib vectors (texture_layout_check addrlib(), including BC bpe 8/16). The XOR (_X) modes are not addressable in either implementation. All four SKIN-AB owner runs logged 0 "texture not detiled", so sampled textures did not hit that gap.
  - P0.3 PARTIAL (mip chain covered by this fixture; arrays/cube/volume not).
  - P0.7 PARTIAL (see below).
  - P0.4, P0.5, P0.6, P0.8 NOT STARTED.
- `crates/wombatvi-gpu/src/tiles.rs`: `known_blocks_survive_tiling_upload_and_sampling` replaces the BC1-only test (ignored by default, hardware). Cases, each a 64x64 texture with 4 levels in GFX10 SW_64KB_S:
  - BC1 and BC4 from the production serializer (`bcpack::serialize_fixture_blocks`, native Fortran);
  - BC7 mode 6 known blocks;
  - RGBA8 known bytes.
- Per level, the fixture checks:
  - staging after the Rust walk and after the native plan, at the card's footprints, against the known bytes;
  - whole-subresource readback, byte-exact;
  - every texel loaded by a compute shader. Endpoints and constants must be exact; interpolants must lie between their endpoints, and their deviation from the format's rounding is reported.
- Negative controls: one changed byte and one changed texel must be refused by the same comparisons.
- Result on RTX 4070, exit 0: all four formats byte-exact through readback, endpoints exact. Interpolant deviation: BC1 at most 5/255 over 2,114 texels; BC4 at most 6/255 over 3,405 texels (the card's interpolation precision, e.g. block 16 ff a4…: format 162, card 168). Log: target/texture-nuke-native-build/blocks-e2e.log. Clippy shows no warnings in the changed lines.
- Command: `cargo test --offline --locked --release --target-dir target/texture-nuke-native-build/cargo -p wombatvi-gpu --features diagnostics,hybrid-preload,wombatvi-formats/native-bc7 --lib tiles::tests::known_blocks_survive_tiling_upload_and_sampling -- --ignored --nocapture`, with the build's descriptor_integration and diag_trigger DLL folders and G:\msys64\ucrt64\bin on PATH.
- Not covered:
  - XOR modes, arrays, cubes, volumes, BC3/BC5/BC6, sRGB/typeless views;
  - the production staging object (`detile_into_staging`), its pool, fences and tiled residency;
  - title bytes.
- Meaning for SKIN: with known blocks, every stage from serialization to shader load is correct. The S0–S6 trace of the actual face texture (Capture-P0.ps1 SKIN with -TextureAddress) is still required to find the first wrong stage. No production Rust was retired, and nothing is fixed.
- Exact next action: owner SKIN trace run. Engineering next is P0.1's remaining Rust (BCPack entropy/history to Fortran) only after that trace, unless the owner directs otherwise.

## TEXTURE.NUKE P0.1 — BCPack BC1/3/4/5 records-to-blocks stage in Fortran (2026-12-09)
- Production change. `native/texture_layout/bcpack_bits.f90` adds `wombatvi_bcpack_plain_v1`, exported from wombatvi_descriptor_live.dll. One call per stream does:
  - residual unpacking: zigzag per element width, the 2x2-quad and pixel-pair rank tables;
  - endpoint/index reference decoding (interleaved for paired formats);
  - the sum with the 256-block history or the format dictionary, modulo each width;
  - BC1/3/4/5 serialization.
  Status codes: -1 format, -2 sizes, -3 reference past the dictionary (the Rust path would panic on an out-of-range index there). Reference-kind counts are returned for the existing REFERENCES statistics.
- `crates/wombatvi-formats/src/bcpack.rs`:
  - `decode_counted` calls `native_plain` (one FFI call per stream) when `plain_native_enabled(bc)` (Windows + native-bc7, i.e. the release bundle);
  - the Rust `plain`/residual functions remain only for `decode_reference` (diagnostic trace) and builds without native-bc7;
  - the entropy lanes (`lanes`, rANS models) are still Rust, as are BC6 and BC7 (BC7 has its separate native path).
- `native/descriptor_integration/CMakeLists.txt`: bcpack_bits.f90 alone is compiled at -O3. Measured: at -O2 the kernel was 35-90% slower than the Rust reference.
- Tests:
  - new `native_plain_records_match_reference`: random lane records, every byte value, 1-700 blocks across the history wrap; Fortran vs Rust byte-exact and identical reference counts; wrong sizes refused;
  - wombatvi-formats --features native-bc7: 53 passed / 5 ignored, including the existing whole-stream `native_plain_streams_match_reference_across_batches` and `noise_never_panics`, now on this path;
  - the GPU known-block fixture passes again (exit 0);
  - native ctest 13/14: only `wombatvi_policy_repository` fails, with the same 10 findings (the 9-file baseline plus wombie.txt).
- Benchmark: `bcpack_throughput` (synthetic 16,384-block streams, warm, entropy lanes included), 3 runs, median ns/block, reference vs Fortran stage:
  - BC1 80.0 vs 84.9 (+6%);
  - BC3 145.4 vs 152.3 (+5%);
  - BC4 79.1 vs 83.9 (+6%);
  - BC5 152.5 vs 157.0 (+3%).
  Logs: target/texture-nuke-native-build/plain-bench-final-{1,2,3}.log. This is a small measured regression, not gameplay FPS.
- Not done:
  - per-format specialized loops, which would likely close the gap (Rust's closures are monomorphized; the Fortran loop dispatches per block);
  - moving the entropy lanes into Fortran so the whole decode is one native call;
  - the bundle has not been rebuilt (target/texture-nuke-native-20261209-152347156 predates this);
  - no gameplay run.
- Next: specialize the per-format loops and re-measure (target: parity or better), then port the lanes. Rebuild the bundle with scripts/build-wombatvi-experimental.ps1 only after that.

## TEXTURE.NUKE P0.1 — per-format Fortran record-to-block kernels (2026-12-09)
- `native/texture_layout/bcpack_bits.f90` `wombatvi_bcpack_plain_v1` rewritten. Same ABI, status codes and reference counts. One specialised loop per format: `run_bc1`, `run_bc3`, `run_bc4`, `run_bc5`.
- Each block is held packed in the bit positions of its BC encoding. Endpoint and index parts are separate words because they have separate references:
  - colour endpoints: 32 bits, 5/6/5;
  - alpha endpoints: 16 bits;
  - colour indices: 16 x 2 bits;
  - alpha indices: 16 x 3 bits.
- The sum with a history or dictionary block, modulo each field's width, is one bit-parallel add per word (`madd`): low bits added, top bits by XOR. No word exceeds 48 bits, so no signed add can overflow.
- The BC1 colour codes [0,2,3,1] and BC4 alpha codes [0,2,..,7,1] are applied word-wide (`color_codes`, `alpha_codes`).
- The rank tables are spread to pixel positions once per call. The history is a 256-entry ring of words per part. Dictionary entries are packed on use, reduced to each field's width.
- `serialize_blocks` (`wombatvi_bcpack_serialize_v1`) is unchanged.
- New benchmark `plain_stage_throughput` in `crates/wombatvi-formats/src/bcpack.rs` (ignored; Windows + native-bc7). It times the record-to-block stage alone, Rust `plain` vs Fortran, on 16,384 random-record blocks; each run reports the median of 31 passes.
  - Baseline before this change, Rust vs old Fortran: BC1 17.1 vs 21.1, BC3 22.3 vs 27.8, BC4 9.5 vs 14.4, BC5 21.6 vs 24.5 ns/block.
- Results, 5 independent process runs (target/texture-nuke-native-build/stage-bench-swar-{1..5}.log), median ns/block, Rust vs Fortran:

  | Format | Rust | Fortran | Speed-up |
  |---|---|---|---|
  | BC1 | 17.25–17.50 | 4.52–4.65 | 3.8x |
  | BC3 | 22.43–22.78 | 8.22–8.27 | 2.7x |
  | BC4 | 9.50–9.54 | 4.26–4.35 | 2.2x |
  | BC5 | 21.25–21.44 | 7.95–7.98 | 2.7x |

- Whole decode, entropy lanes included (`bcpack_throughput`, plain-bench-swar-1.log), reference vs production: BC1 79.2 vs 67.0, BC3 152.5 vs 139.4, BC4 78.9 vs 72.7, BC5 148.8 vs 137.3 ns/block. The previous +3–6% regression is now an 8–15% gain. The Rust entropy lanes are now about 90% of the cost.
- -O3 vs -O2 for this file, 3 runs at -O2 (stage-bench-swar-o2-{1..3}.log): BC1 equal; BC3 9.07, BC4 5.4–5.9, BC5 10.3–11.1 ns/block, i.e. 10–35% slower. The per-file -O3 stays, with its CMake comment updated.
- Tests:
  - `native_plain_records_match_reference`, `native_plain_streams_match_reference_across_batches` and `native_plain_serialization_matches_reference` pass. They cover random records, every byte value, 1–700 blocks across the history wrap, byte-exact output with identical reference counts, and refusal of wrong sizes.
  - wombatvi-formats --features native-bc7: 53 passed, 0 failed, 6 ignored.
  - Native ctest: 13/14. `wombatvi_policy_repository` fails with the same 10 baseline findings.
  - Note: `cargo test` does not rebuild the native CMake tree. Run `cmake --build target\texture-nuke-native-build\cargo\native` first. One run here was invalid until that was done; it is discarded.
- Feature name: `native-bc7` is defined in apps/wombatvi/Cargo.toml and crates/wombatvi-formats/Cargo.toml, passed by scripts/build-wombatvi-experimental.ps1:133, and reported by apps/wombatvi/src/identity.rs:58. It now also gates BC1/3/4/5 native decoding, so the name is inaccurate. It is not renamed here, because renaming changes the build-identity line. Proposal: add `native-bcpack`, keep `native-bc7` as an alias that enables it, and change the identity line only with owner approval.
- BC6/BC7 behaviour unchanged. PHONE and SKIN are not fixed by this; decoder parity is not gameplay evidence.
- Isolated bundle target/texture-nuke-native-20261209-160118595:
  - built 16:02:10 from fe6ca600 (dirty) with `scripts/build-wombatvi-experimental.ps1 -AgilityDir target/texture-nuke-native-20261209-152347156/target/release/D3D12 -Diagnostics -CheckNumerics -BuildDir target/texture-nuke-native-build/cargo -BundleDir <bundle>`; exit 0 (target/texture-nuke-native-build/package-swar.log);
  - features native-bc7, hybrid-preload, diagnostics; Fortran RAM, scheduler and layout ON;
  - wombatvi.exe 4009E698CB005713455C29174BC2D52D0F958BFFB223D4600E50186539B7C8B4;
  - wombatvi_descriptor_live.dll 7E482F10D7C9ACE2C5693C4238D72DEE85DCFC8D196D5086E25A6F8569F2D28D: identical to the tested build's DLL, and it exports wombatvi_bcpack_plain_v1 and wombatvi_bcpack_serialize_v1;
  - other DLLs unchanged from the previous bundle;
  - launcher -Check exit 0 (swar-check.log); wombatvi.exe --help exit 0 (swar-help.log).
  - Not run in game.
- Next: port the entropy lanes (`lanes`, `Lane::step`, rANS models) to Fortran as their own milestone, with a differential test against the Rust lanes over the existing synthetic streams and noise inputs. The lanes are sequential per lane; only independent lanes may interleave. Then join them with `plain_blocks` in one stream-level ABI call that writes `dst` without the intermediate `records` Vec, and rebuild the bundle.
- Generated-code check (gfortran -O3 -S):
  - `color_residual` was called out of line once per block in run_bc1/run_bc3. It is split into the inlinable `endpoint_residual`; the hot loops now contain no calls.
  - Byte reads compile to a sign-extend plus a mask (minor; left as is).
  - Re-measured over 5 runs (stage-bench-inl-{1..5}.log), Fortran medians: BC1 4.24–4.27 (was 4.52), BC3 7.89–7.93 (was 8.22), BC4 4.24–4.27, BC5 7.97–8.01 ns/block. Rust: BC1 17.2–17.8 (one outlier of 24.9), BC3 22.1–22.8, BC4 9.5–9.6, BC5 21.2–21.5.
  - formats 53 passed / 0 failed / 6 ignored; ctest 13/14, the known policy failure only.
- Reconstruction-only bundle, superseding 160118595: target/texture-nuke-native-20261209-161007245.
  - wombatvi.exe 944085BD60D36F9EF78A31673EA27B80A25D56CBEC29660FEE8DCE6F23DD6677;
  - wombatvi_descriptor_live.dll B038BD4793EDA84040E772960E7E14CF96D563E59069D11220F8CE9F58A701F1, identical to the tested DLL;
  - -Check exit 0, --help exit 0.
- TEXTURE-NUKE.md (root) is updated; START HERE is now the entropy-lane migration.

## TEXTURE.NUKE P0.1 — BCPack entropy lanes in Fortran; one-call stream decode (2026-12-09 16:18)
- native/texture_layout/bcpack_bits.f90:
  - `wombatvi_bcpack_lanes_v1`: a generic rANS lane decoder that follows Rust `lanes`/`Lane::step` exactly. It uses Rust's prepared freq/start/bucket/recip tables as passed.
  - `wombatvi_bcpack_decode_v1`: BC1/3/4/5 lanes into caller scratch, then `plain_blocks`. Status -1/-2/-3/-4.
- crates/wombatvi-formats/src/bcpack.rs:
  - `decode_counted` calls `native_stream` for BC1/3/4/5 when Windows + native-bc7. The scratch is uninitialised Rust capacity, so there is no zero-fill.
  - The stage-only helpers are test-only.
  - Tests `native_lanes_match_reference` and `native_stream_matches_reference` (valid, truncated, flipped and noise input) pass; benchmark `lanes_throughput` added.
- Results, 5 runs each (target/texture-nuke-native-build/lanes-bench-*.log, stream-bench-*.log):
  - Fortran lanes are 4–10% faster than Rust lanes.
  - Whole BC1/3/4/5 decode is 10–19% faster than the Rust reference (BC1 ~80 → 65–72 ns/block).
  - BC7 unchanged.
- Validation:
  - formats 55 passed / 0 failed / 7 ignored;
  - clippy 0 warnings;
  - no-feature build 0;
  - ctest 13/14 (same policy baseline).
- Bundle target/texture-nuke-native-20261209-161751580: exe 22DFDFEE…DCCC1, descriptor DLL 44219C98…49BA7; -Check 0, --help 0.
- Rust `lanes`/`plain` are retained for BC6, the BC7 fallback, `decode_reference` and non-native builds. PHONE/SKIN unresolved.
- Next: format inventory, per the START HERE in TEXTURE-NUKE.md.

## TEXTURE.NUKE P0.4 — texture trace moved to native C++23 (2026-12-09 16:30)
- Owner request: replace `texture_trace.rs` and `scripts/texture-trace.py` with something better than Rust and Python.
- New files:
  - `native/diag_trigger/texture_trace.h` and `texture_trace.cpp`: the recorder, in wombatvi_diag.dll. That target is now C++23.
  - `texture_trace_report.cpp`: the analyzer, wombatvi_texture_trace_report.exe.
  - `texture_trace_check.cpp`: the recorder check, which also writes the analyzer fixture.
  - All are registered in `native/diag_trigger/CMakeLists.txt`.
- `crates/wombatvi-gpu/src/texture_trace.rs` is rewritten as a thin shim with the same public API, linked through raw-dylib in diagnostics + msvc x86_64 builds and a no-op elsewhere. `fnv` returns 0 where the recorder is absent; nothing calls it there.
- `scripts/build-wombatvi-experimental.ps1 -Diagnostics` now also runs wombatvi_texture_trace_check.exe and ships wombatvi_texture_trace_report.exe with its GCC runtimes.
- Controls are unchanged: VICTORY_TEXTURE_TRACE, VICTORY_TEXTURE_TRACE_DIR, VICTORY_CAPTURE. WOMBATVI_* aliases apply through env_alias at startup. Bounds unchanged: 512 byte files, 2 GiB; new manifest cap 64 MiB. Dropped and failed writes are counted and warned once in the log.
- Log lines:
  - one `texture trace: on` line at startup with the effective addresses and folder;
  - `texture trace: recorded` per staged/detiled stage, with event/file/drop/failure counters.
- Validation:
  - the native build is clean under -Wall -Wextra -Werror;
  - ctest 17/18: all 5 diagnostics/trace tests pass, and `wombatvi_policy_repository` fails with the same 10 baseline findings;
  - `cargo clippy --release -p wombatvi-gpu` exits 0 with and without `diagnostics`, with no warnings in texture_trace.rs (the 3 remaining warnings predate this, in capture.rs, draw.rs and host.rs).
- Bundle target/texture-nuke-native-20261209-162836170 (diagnostics):
  - wombatvi.exe 6E1291913B247B254F3757B764129FBF9FBA46D72834E25EC54455AC4A12A837;
  - wombatvi_diag.dll E495B480DE4C82366B148A6F379A3568AB77210EDC5BF5146D93E5D13C4E15D9;
  - wombatvi_texture_trace_report.exe A7BC9DFD67299CA8F564BD9C589F3ECC43DA0DA57CEF8CB5525D6935B242D8D5;
  - wombatvi_descriptor_live.dll 44219C98…49BA7, unchanged.
  - The exe imports 12 wtt_* functions (all but the test-only wtt_configure_v1); the DLL exports all 13.
  - -Check 0; --help 0; the report tool's usage exit is 2. Not run in game.
- Not done: no real SKIN trace yet; scripts/texture-trace.py is still on disk, superseded, and its deletion awaits owner approval.

### Owner commands — native texture trace (manual; not run by the agent)
```powershell
$bundle = '.\target\texture-nuke-native-20261209-162836170'
$game = 'X:\path\to\game.exe'
$settings = @{ Game = $game; Resolution = '1440'; Dlss = 'balanced'; FrameGen = $false
    Preload = 'FRAN'; PreloadCache = 'FRAN'; RamOffload = 'FRAN'; NoPrepare = $true }
# 1. A capture to find the corrupt texture's placed start address (ops file of the captured frame):
$skin = Join-Path (Resolve-Path target).Path ('p0-skin-' + (Get-Date -Format yyyyMMdd-HHmmss))
& "$bundle\Launch-WOMBATVI-Experimental.ps1" @settings -More @{
    VICTORY_CAPTURE = $skin; VICTORY_DIAG_KEY = '0x13'; VICTORY_DIAG_WINDOW = '4'; VICTORY_TEXTURE_NO_WAIT = '0' }
# 2. A fresh run of the same scene with that address traced from startup:
$address = '0xREPLACE_WITH_PLACED_TEXTURE_START'
$trace = Join-Path (Resolve-Path target).Path ('p0-skin-trace-' + (Get-Date -Format yyyyMMdd-HHmmss))
& "$bundle\Launch-WOMBATVI-Experimental.ps1" @settings -More @{
    VICTORY_CAPTURE = $trace; VICTORY_TEXTURE_TRACE = $address
    VICTORY_DIAG_KEY = '0x13'; VICTORY_DIAG_WINDOW = '4'; VICTORY_TEXTURE_NO_WAIT = '0' }
# 3. Analysis (writes only into $trace\trace-report):
& "$bundle\target\release\wombatvi_texture_trace_report.exe" $trace $address
```
Check the log for `texture trace: on` (effective addresses and folder) and `texture trace: recorded` lines. Missing trace output means the trace did not run; it is not evidence of a rendering defect.
- 2026-12-09: `scripts/texture-trace.py` (untracked, superseded) deleted with owner approval. References in comments are updated. Older sections above still show its usage for history; use wombatvi_texture_trace_report.exe instead.
## 2026-12-09 16:48 — TEXTURE.NUKE P0.1 format inventory and native format table

- Inventory (details in TEXTURE-NUKE.md, P0.1 "Format inventory"):
  - Production uploads raw detiled bytes. There is no CPU pixel, channel, sign or sRGB conversion.
  - Host format = guest DXGI number, except:
    - `pc_format` maps 118–120 to 45–47;
    - `target_format` stand-ins (86, 115 → 28; 67 → 10) are used only when the host refuses RT/UAV;
    - shader-read depth and sRGB+UAV textures are created typeless.
  - Gap: a family-cast view of a typed texture reads in the texture's format (`fits` shortcut, counted by `CAST_VIEWS`). It is a candidate only, not evidence.
  - Console formats 116/117/189/190/191 have no host mapping.
- New native authority: `native/texture_layout/texture_format.f90` exports `wombatvi_wtl_format_v1` from `wombatvi_descriptor_live.dll`. Production caller: `crates/wombatvi-gpu/src/resource.rs::element`; its Rust table was retired to a test reference.
- Remaining duplicate: `wombatvi_formats::texture::format` (console plane). It is pinned to the native table by `format_table_matches_formats`.
- Tests:
  - `rta_texture_format`: independent DXGI-width expectations, 107 known / 154 refused / 0 failures;
  - ctest 18/19 (policy only, the same 10 findings);
  - `cargo test -p wombatvi-gpu --lib`: 499/0/41;
  - clippy: only the pre-existing `host.rs:12567` warning.
- Bundle `target/texture-nuke-native-20261209-164753743`: exe 84E5D7AB…, descriptor DLL D95E3171…, `-Check` 0, `--help` 0. Not run in game.
- Dead source: `native/texture_layout/texture_layout_stub.cpp` (not built). Deletion awaits owner approval.
- PHONE and SKIN: unresolved.
- Next: P0.2 audit of `native/texture_layout` production callers (`texture/layout_engine.rs`, `registry::plan`, `tiles.rs`, `wombatvi_formats::texture::Layout`).
- P0.2 audit (recorded in TEXTURE-NUKE.md):
  - Production detile is still the Rust `wombatvi_formats::texture::Layout::detile`/`walk`, called from `wombatvi-gpu/src/texture.rs` `detile_into_staging` and `tiles.rs`.
  - The optional `DetilePlan` native executor (off by default) runs Rust-computed rows and runs.
  - The Fortran engine serves only the alias plans.
- Exact next action: implement `wombatvi_wtl_detile_v1` (Fortran, one subresource per call), add byte-exact differential and guard-byte fixtures, then integrate it for the non-XOR, non-MSAA layouts.
- Licence audit, 2026-12-09:
  - native/: 77 AGPL-3.0-or-later, 13 GPL-3.0-or-later (upstream-derived), 10 unlabelled (now AGPL-3.0-or-later).
  - Bundles now also ship the Swedish notice, GPL-3.0 text and addrlib MIT notice (next bundle onward).
  - `native-bc7` kept by owner decision.
## 2026-12-09 17:30 — TEXTURE.NUKE P0.2 Fortran detile (production default)

- Native: `wombatvi_wtl_detile_v1` (`native/texture_layout/texture_layout.f90` `detile`), one subresource per call, bounds-checked, status INVALID/UNSUPPORTED/CAPACITY as Rust Invalid/Unsupported/TooSmall. `-O3` for texture_layout.f90.
- Production: `crates/wombatvi-gpu/src/texture.rs` `detile_into_staging` → `texture::wtl::detile` (new `texture/wtl.rs`) for every layout the engine addresses; Rust `Layout::detile` remains for XOR/MSAA and any refusal, and at texture.rs:1177/1189 and tiles.rs:1728. Opt-in `DetilePlan` keeps precedence. New control `VICTORY_FORTRAN_DETILE` (default 1; 0 = Rust walk), logged at startup.
- Evidence:
  - byte-equal to the Rust walk on 23,336 random subresources plus wide rows;
  - C check against per-element engine addresses with guard bytes (222 subresources);
  - release throughput at parity (R8 5–13% slower). Table in TEXTURE-NUKE.md.
- Tests:
  - ctest 18/19 (policy: 3 findings after the owner-requested local excludes; checker unchanged);
  - wombatvi-gpu lib 501/0/42;
  - formats (native-bc7) 55/0/7;
  - clippy: no new warnings.
- Bundle `target/texture-nuke-native-20261209-173043796`: exe FBF69F83CAF9E3178DE6F5940A46A79A1387460340DB3801C6F5D026EF1BA2F0, descriptor DLL 0498241CA926D057652E417206F87D25099E54CD119600031D0F4E8BAA9FD71D, diag DLL 3C66E169…; `-Check` 0, `--help` 0; licence files now shipped.
- Not run in game. Owner A/B (same scene, same settings; only the detile switch differs):

```powershell
$bundle = '.\target\texture-nuke-native-20261209-173043796'
$game = 'X:\path\to\game.exe'
$settings = @{ Game = $game; Resolution = '1440'; Dlss = 'balanced'; FrameGen = $false
    Preload = 'FRAN'; PreloadCache = 'FRAN'; RamOffload = 'FRAN'; NoPrepare = $true }
# A: Fortran detile (default). Log must show fortran_detile="TILL" (B: "FRAN").
& "$bundle\Launch-WOMBATVI-Experimental.ps1" @settings
# B: Rust walk.
& "$bundle\Launch-WOMBATVI-Experimental.ps1" @settings -More @{ VICTORY_FORTRAN_DETILE = '0' }
```

  Compare SKIN (face/neck/arm patches), PHONE screen and general textures; any difference between A and B is a defect in the new path (bytes are proven equal on fixtures, so report it).
- PHONE and SKIN are unresolved.
- Next:
  - independent hand-derived block-address fixtures (P0.2);
  - after owner A/B, migrate the remaining `Layout::detile` callers and retire the walk for addressable layouts;
  - then P0.3.
- Independent address truth (P0.2), 2026-12-09:
  - `rta_texture_layout` `independent_standard_swizzle()`: the engine's `SW_64KB_S` 32 bpp addresses equal Microsoft's published standard-swizzle masks (D3D12_TEXTURE_LAYOUT page) for 256,994 elements.
  - Negative control: `SW_64KB_D` differs at 32,768/65,536.
  - No public tables exist for other bpp/3D/D/MSAA. The GPU oracle is unavailable (RTX 4070 `StandardSwizzle64KBSupported=0`).
  - ctest 18/19 (policy only, 3 findings).
## 2026-12-09 18:15 — TEXTURE.NUKE P0.3 host upload footprints, GPU upload/readback/sample fixture

- Fortran `wombatvi_wtl_upload_check_v1`:
  - checks the D3D12 `GetCopyableFootprints` result against every guest subresource of the engine layout;
  - covers rows, width, depth, row bytes vs RowPitch, 512/256 alignment, bounds/overlap, mip/slice range, and stand-in host formats via the native format table;
  - runs as one call per staging texture in production (`crates/wombatvi-gpu/src/texture.rs`). Misfits are counted (`texture::wtl::UPLOAD_MISFITS`) and logged once per status; the upload is unchanged.
- Evidence:
  - Rust `d3d12_footprints_hold_the_guest_subresources` on the real device: 3,536 textures, 68,525 subresources held; 3,536 stand-ins caught.
  - Native `rta_upload_gpu` (C++ for D3D12; FXC cs_5_0; default ctest; SKIPPED 77 without a device). 9 cases (odd, small BC mips, arrays, cube, volume, linear, 1536-byte offset):
    - copy readback byte-equal;
    - HLSL Load equal for RGBA8 on every mip, slice and depth slice;
    - padding and leading bytes untouched;
    - tampered footprints refused with the expected status;
    - shifted-upload negative control detected (24 mismatches).
- SKIN/PHONE: upload mip and pitch arithmetic is consistent with D3D12 in the tested space, so it is unlikely as the cause there. Two remaining upload-side mechanisms are now logged: stand-in formats (status 8) and "texture not detiled" (early return leaves stale subresources). Hypotheses only.
- Tests:
  - ctest 19/20 (policy only, 3 findings);
  - wombatvi-gpu lib 502/0/42;
  - one earlier full-suite failure of `watch::tests::faults_that_take_no_lock_tell_the_same`: watch.rs unchanged; passed 5/5 alone and on full rerun; recorded as a parallel-timing flake.
- Bundle `target/texture-nuke-native-20261209-181024270`: exe D0A3EC5D6CC61F9B9E89C8AD863A06C7C2ECDD19A98BBECE41E7ABD622E163DC, descriptor DLL 753A53D44886F713664B8D009BBC26F36F4AAC0CC87B5B3A242D33090DB175B8; `-Check` 0, `--help` 0. Not run in game.
- Owner run (supersedes the 17:30 bundle; same A/B plus the new log lines):

```powershell
$bundle = '.\target\texture-nuke-native-20261209-181024270'
$game = 'X:\path\to\game.exe'
$settings = @{ Game = $game; Resolution = '1440'; Dlss = 'balanced'; FrameGen = $false
    Preload = 'FRAN'; PreloadCache = 'FRAN'; RamOffload = 'FRAN'; NoPrepare = $true }
& "$bundle\Launch-WOMBATVI-Experimental.ps1" @settings                                        # A: Fortran detile
& "$bundle\Launch-WOMBATVI-Experimental.ps1" @settings -More @{ VICTORY_FORTRAN_DETILE = '0' }  # B: Rust walk
```

  In the log of a run that shows SKIN/PHONE, search:
  - `fortran_detile=` (TILL in A, FRAN in B);
  - `P0.3: a host upload footprint does not hold its guest subresource` (its `status` and `host_format`);
  - `texture not detiled`.
  Absence of these lines is evidence against those mechanisms, not proof of a rendering defect elsewhere.
- Next:
  - P0.4: the real SKIN trace;
  - after the owner A/B, retire the Rust walk and mip/pitch arithmetic;
  - P0.3 depth/stencil planes still open.

## 2026-12-09 18:27 — TEXTURE.NUKE P0.4 generation gate: a failed detile is not published

- Mechanism (source, `crates/wombatvi-gpu/src/texture.rs`): `detile_into_staging` set `dirty` before detiling; a walk failure returned early with `dirty` still set, so `finish_refresh` → `claim_upload` copied a partly written staging buffer into the host texture (failed and later subresources held the buffer's previous bytes — for a pool piece, another texture's).
- Fix: `Staging::incomplete`. Failure sets it and clears `dirty`; `claim_published` claims nothing while it is set (submission path) and the record-time path skips `record_upload`. The host texture keeps its last complete generation; a later complete detile publishes (as the first upload if none happened). `DETILE_FAILED` counter; warning text now "texture not detiled: this generation is not uploaded" with the descriptor.
- Not shown that SKIN/PHONE hit this path. Hypothesis only; no rendering logic changed beyond refusing to publish incomplete data.
- Tests: `prelude_upload_tests::an_incomplete_generation_is_never_published` new; wombatvi-gpu lib 503/0/42 (exit 0); clippy only the pre-existing host.rs:12567 warning.
- TEXTURE-NUKE.md: C++23-only wording replaced by the C-family policy (C17/C23 infrastructure, C++ only where D3D12/COM justifies it) in the master table, P0.2, P0.5, P0.6 and the shared gates.
- Bundle `target/texture-nuke-native-20261209-182642444`: exe 39A4227379EEC8A1BB82712EA84E9D94ACBD6160F9BF9CD5C7EF72587ECA4399, descriptor DLL 753A53D44886F713664B8D009BBC26F36F4AAC0CC87B5B3A242D33090DB175B8 (unchanged), wombatvi_diag.dll 3C66E169486240CE85BEF9CC30B2983F98D45CF034B08AD1D571B15DA226C6B4; `-Check` 0, `--help` 0. Revision 66e1c98 + uncommitted. Not run in game.
- Owner run: the 18:15 commands with `$bundle = '.\target\texture-nuke-native-20261209-182642444'`; search the log for `texture not detiled: this generation is not uploaded` in addition to the 18:15 lines.
- Next: P0.5 audit of staging/pool ownership (staging reuse before fence retirement), then P0.6 format/view metadata for stand-ins; P0.4 SKIN trace still owner-gated.

## 2026-12-09 — CI clippy (`-D warnings`) fix

- CI failed on `clippy::manual_dangling_ptr` at `crates/wombatvi-gpu/src/host.rs:12567`: `PCWSTR(1 as *const u16)` is `MAKEINTRESOURCEW(1)` (the icon resource id), not a dangling pointer; now `PCWSTR(std::ptr::without_provenance::<u16>(1))`, same value.
- Also `-D warnings`: unequal hex digit groups in a test seed (`layout_engine.rs`, `0x0b0a_7e5f_f007`; the random inputs of `d3d12_footprints_hold_the_guest_subresources` changed, still passes).
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0. wombatvi-gpu lib: 503/0/42 on rerun; one full-run failure of `watch::tests::what_the_kernel_writes_through_is_not_guarded_for_another_view` (watch.rs unchanged; 5/5 alone, full rerun passes) — second watch-test parallel-timing flake, recorded, not fixed.

## 2026-12-09 19:38 — TEXTURE.NUKE P0.5 staging audit; staging-block free ranges in C17 (production)

- Owner logs on bundle `-182642444`:
  - 18:30: the pipeline library was empty (`shader-native-p0-v1` cache folder new since 66e1c98), so 1.5–6.6 fps after loading, with up to 644 pipelines being built.
  - 18:37: warm, 1,581 pipelines started early; settled play 25.6–28.1 fps (35.6–39.1 ms per frame, about 18 ms preparing).
  - Both: 0 "texture not detiled", 0 P0.3 misfits. A short dip during loading was not a texture regression.
- Audit (source; no reuse-before-retirement found in this path):
  - Lists hold `Arc<Staging>` in `Deferred` until `HostList::reset`, which runs only after the list's last submission finished.
  - Pieces then rest 2,500 ms, are zeroed when reused, and new blocks are ripe only after earlier submissions finished.
  - Correction: a failed detile leaves the texture's own previous generation or zeros, not another texture's bytes.
  - Gap: a copy recorded before a failed submission-time refresh still runs (mixed generations). Documented in P0.4; no failures observed.
- New `native/staging_pool/staging_ranges.{h,c}` (C17, AGPL-3.0-or-later, `wombatvi_wsr_*_v1`) in `wombatvi_descriptor_live.dll`. CMake builds it as C17 with `-Wall -Wextra -Wpedantic -Werror`; `C` is added to the subproject's languages.
- Production: `pool.rs` `Ranges` owns the C handle (Send; destroy on drop). Free bytes are now `free_bytes()`. The Rust `BTreeMap` version is test-only `RustRanges`.
- Tests:
  - ctest `staging_ranges` (independent unit-map model, 40 × 4,000 operations) passes.
  - Rust differential `native_staging_ranges_equal_the_rust_ranges` passes.
  - Negative control: a planted tie-break change failed both tests.
  - ctest 20/21: policy only, the same 3 baseline findings.
  - wombatvi-gpu lib 504/0/42; `cargo clippy --workspace --all-targets -- -D warnings` exit 0.
- Benchmark `staging_ranges_throughput` (release, 400k operations, 5 rounds, identical results): Rust 89.2–91.1 ms, C17 68.5–68.8 ms. This is synthetic allocator speed, not gameplay.
- Bundle `target/texture-nuke-native-20261209-193844481`:
  - exe 16234A35EDF6DACFBBA64A3766C35501EAE6D993E63E3F5A99FB2216C1A653C9;
  - descriptor DLL 23CFEF9016360F1A654B388F7628AFD8C74FCCD28577DA828BCD32AC98929DE8 (exports 7 `wombatvi_wsr_*`);
  - `-Check` 0, `--help` 0; revision 66e1c98 plus uncommitted. Not run in game.
- Owner run: the 18:15 commands with `$bundle = '.\target\texture-nuke-native-20261209-193844481'`. Run once to warm, then compare. A pool bug would show as a "staging ranges: a piece given back overlaps free space" error line, or as wrong textures.
- Next: move the pool resting queue and ripe-block choice to C17, then `Staging` generation state; then P0.6.

## 2026-12-09 19:47 — TEXTURE.NUKE P0.5 block pool in C17; Rust pool algorithm removed

- New `native/staging_pool/staging_pool.{h,c}` (C17, AGPL-3.0-or-later, `wombatvi_wsp_*_v1`, in `wombatvi_descriptor_live.dll`). It owns blocks, free ranges, `used_to`/`again`, the resting queue (2,500 ms), reclaim (reports the blocks let go), ripe/oldest/packed choice, make-ahead and the 500 ms growth back-off. There are no callbacks: `take` returns `WSP_NEED_BLOCK`, and the caller makes the block, then calls `add` and `take_from`.
- `crates/wombatvi-gpu/src/pool.rs`: `Pool<B>` is the C handle plus `Vec<Option<B>>` of memory objects. Removed: the Rust `Ranges`/`RustRanges` (`BTreeMap`), `Block`, the take/give/reclaim algorithm, `Ripe::is`, and the Rust-vs-C differential and throughput tests (the old code stays in git history). File 1,167 → 1,127 lines.
- Tests:
  - ctest 21/22 (policy only, the same 3 findings), including new `staging_pool` and `staging_ranges`.
  - The 8 original `pool::tests` pass unchanged on the C pool.
  - wombatvi-gpu lib 501/0/42.
  - `cargo clippy --workspace --all-targets -D warnings` 0; `-p wombatvi-gpu --features diagnostics -D warnings` 0.
- Negative control: the ripe rule changed `<=` → `<` was undetected by all existing tests. A boundary case (`made == finished`) was added to `staging_pool_check`; it now fails on the planted bug and passes restored.
- Not measured: whole-pool speed against the old Rust pool (removed). The ranges part was measured 24% faster earlier.
- Bundle `target/texture-nuke-native-20261209-194711488`:
  - exe 73499441D18803FAC02A86D153C6E6CC1F3E3F72C6E7E1E5D82CB94D0A848EAB;
  - descriptor DLL 18526339A1FC06A33B6B8292E87253D73FCFAA9B1A032E51B4EA0D5511F6DBEC (19 `wombatvi_ws[pr]_*` exports);
  - `-Check` 0, `--help` 0; 66e1c98 plus uncommitted. Not run in game.
- Owner run: the 18:15 commands with `$bundle = '.\target\texture-nuke-native-20261209-194711488'`. Look for "staging pool:" error lines. Pool bugs would show as wrong or flickering textures, or as VRAM use growing without bound in the "texture blocks:" line.
- Still Rust in `pool.rs`: D3D12 block creation, placed resources, the give-back COM hook, the budget/spares policy and the diagnostics.
- Next: `Staging` generation state as C17, then P0.6.

## 2026-12-09 20:03 — TEXTURE.NUKE P0.4 gap closed: a texture's detile is checked before any write

- `crates/wombatvi-formats/src/texture.rs`: the walk's checks are now `Layout::bounds`, run first by `walk`, and public as `Layout::detile_check`. Refusals are unchanged.
- `crates/wombatvi-gpu/src/texture.rs` `detile_into_staging`: every held subresource is checked before any write. A refusal leaves the staging buffer untouched (previous complete generation, or zeros), sets `incomplete`, clears `dirty`, and does not store the on-demand judgement. So a copy a list already recorded uploads one consistent generation, and nothing is claimed until a detile succeeds.
- Tests:
  - new `detile_check_refuses_exactly_what_detile_refuses` (refusal agreement; a refused detile writes nothing);
  - `fortran_detile_equals_the_rust_walk` also asserts check/Fortran agreement;
  - wombatvi-formats (native-bc7) 56/0/7; wombatvi-gpu lib 501/0/42;
  - `cargo clippy --workspace --all-targets -D warnings` 0.
- Bundle `target/texture-nuke-native-20261209-200319102`: exe DDE1CFBA13D720B56CD9797A3C91912F72230F0C4807998B4C71E527A9DFB63A, descriptor DLL 18526339A1FC06A33B6B8292E87253D73FCFAA9B1A032E51B4EA0D5511F6DBEC; `-Check` 0, `--help` 0. Not run in game.
- Decision recorded: `Staging` state (`dirty`/`uploaded`/`incomplete`) stays as Rust atomics for now. It is read per texture per list on Rust callers' hot paths; moving three flags behind FFI alone would be a cosmetic rewrite with added call cost. It moves with its callers.
- P0.6 finding: the native scheduler (`native/texture_scheduler.cpp`, `texture_priority.f90`, `texture_budget.f90`, `texture_prediction_bridge.cpp`) is built only with `WOMBATVI_TEXTURE_SCHEDULER=OFF` by default and runs as an observational shadow (`texture/scheduler_shadow.rs`, `VICTORY_TEXTURE_SCHEDULER_SHADOW`). Its selection policy (priority score under limits) differs from production (urgent then ordinary, FIFO, `BATCH` bytes). Making it authoritative changes upload order, so it needs an owner decision and a gameplay A/B.

## 2026-12-09 20:07 — TEXTURE.NUKE P0.6 stand-in format/view semantics: R9G9B9E5 alpha

- Evidence (owner log 18:37, bundle `-182642444`):
  - stand-ins active: 86→28, 115→28, 67→10;
  - 0 P0.3 upload misfits;
  - 0 skipped stand-in copies (also 0 at 15:00).
  - So stand-in uploads and copies are not implicated in those runs.
- Defect (source): shader views of a 67 (R9G9B9E5, no alpha) texture stored in its stand-in 10 (R16G16B16A16_FLOAT) kept the title's component mapping and read the stand-in's stored alpha. Console and D3D12 semantics for an alpha-less format: alpha reads 1.
- Fix: `crates/wombatvi-gpu/src/descriptor/host.rs`:
  - `without_alpha` maps selector 3 to FORCE_VALUE_1 in each of the four channels; the rest is unchanged;
  - it is applied after `fits` in the shader-view path when `resource::stands_in_without_alpha`;
  - `ALPHA_ABSENT` [forced, default views not forced] counters; a once-warning for default views.
- New switch `VICTORY_STAND_IN_ALPHA`:
  - default 1, parsed with `switch::default_on`, so 1/0/TILL/FRAN are accepted;
  - logged with its effect at the first stand-in view;
  - pass it as `-More @{ VICTORY_STAND_IN_ALPHA = '0' }` (the launcher clears inherited `VICTORY_*`).
- Not changed: 86/115 quantization (RGBA8 keeps more precision than 1-bit alpha and 4/5-bit colour).
- Tests:
  - `a_stand_in_without_alpha_reads_alpha_as_one`;
  - wombatvi-gpu lib 502/0/42 serial and in 2 of 3 parallel runs. The third failed `watch::tests::what_is_put_in_beside_the_guards_is_told_at_every_view`: 51/51 watch tests pass alone ×3. This is the third distinct watch test to fail only in full parallel runs, first seen before the pool work. Pre-existing test-isolation problem in `watch.rs` (shared global state), recorded and not fixed.
  - clippy `-D warnings` 0 (workspace, and gpu with `diagnostics`).
- Bundle `target/texture-nuke-native-20261209-200718834`: exe D061F09EF574B1E158C227DB8A787A9F60C1BEEF3B08BB6BAA50DEB283885FF5, descriptor DLL 18526339A1FC06A33B6B8292E87253D73FCFAA9B1A032E51B4EA0D5511F6DBEC; `-Check` 0, `--help` 0. Not run in game.
- Owner A/B: the 18:15 commands with `$bundle = '.\target\texture-nuke-native-20261209-200718834'`, run as A (default) and B (`-More @{ VICTORY_STAND_IN_ALPHA = '0' }`), warm cache. Compare PHONE screen, SKIN and lighting. Check the log for "stand-ins without alpha" (switch confirmation) and the "texture blocks:" line.

## 2026-12-09 20:16 — TEXTURE.NUKE P0.6 native texture scheduler can choose batches (switch, default off)

- Owner direction: code now, gameplay test later.
- `crates/wombatvi-gpu/src/texture/scheduler_shadow.rs`:
  - `authoritative()` reads switch `VICTORY_TEXTURE_SCHEDULER` (default off, logged);
  - `select()` takes the batch out of the queue as `fox_texture_plan_adaptive_v1` (Fortran priority/budget, C++ planner, AVX2 filter) chooses it;
  - `plan()` makes the native call and validates the plan (count, range, duplicates);
  - `take_planned()` removes jobs from the urgent/ordinary deques in plan order;
  - `PLANNED` [native, fallback] counters.
- `crates/wombatvi-gpu/src/texture/ahead.rs` `Worker::work`: when on, the plan's batch replaces the front-first loop. On any refusal or an empty plan, the queue's order applies (a first job bigger than the batch is still taken). The counters are logged with the upload-ahead totals.
- `scripts/build-wombatvi-experimental.ps1`: Cargo feature `native-texture-scheduler` is enabled whenever `WOMBATVI_TEXTURE_SCHEDULER` is (default; `-NoTextureScheduler` disables both). Everything gated by the feature is switch-off by default: `VICTORY_TEXTURE_SCHEDULER`, `VICTORY_TEXTURE_SCHEDULER_SHADOW`, `VICTORY_TEXTURE_NATIVE`, plus counters.
- Tests:
  - `select_tests::urgent_first_then_oldest_within_the_bytes_and_count` (real native call: urgent first, the youngest ordinary job waits, byte and count limits, oversize → no plan, zero bytes taken);
  - `select_tests::planned_jobs_leave_the_queues_in_the_plans_order`;
  - wombatvi-gpu lib with features `native-texture-scheduler,hybrid-preload` 507/0/42 (serial);
  - clippy `-D warnings` 0 (workspace; gpu with scheduler + diagnostics).
- Bundle `target/texture-nuke-native-20261209-201645914`:
  - exe DF6AA2B2F1A1DAF792DB7AEB606AE3AFF78D33EB35F5E69578724E0705A8324A, features `native-bc7,hybrid-preload,diagnostics,native-texture-scheduler`;
  - fox_bc7_entropy 4B9A0863…, descriptor DLL 18526339…;
  - `-Check` 0, `--help` 0 (imports resolved). Not run in game.
- Deferred owner tests, warm cache, same scene:
  - default;
  - `-More @{ VICTORY_STAND_IN_ALPHA = '0' }`;
  - `-More @{ VICTORY_TEXTURE_SCHEDULER = '1' }` (log: "batches chosen by the native plan", and the planned/queue_order counts).
- Next: P0.6 item 3 (the measurements). Collect backlog, bytes, latency, stale/superseded and evictions from the existing counters into one periodic line.

## 2026-12-09 20:18 — TEXTURE.NUKE P0.6 upload-ahead queue measurements

- `crates/wombatvi-gpu/src/texture/ahead.rs`: `BACKLOG` (ready jobs left after each batch, the most ever, jobs taken, batches) is recorded under the queue lock at batch time. It is logged as "texture upload-ahead queue since the start" next to the existing upload-ahead totals: `ready_backlog`, `ready_backlog_most`, `batches`, `jobs_per_batch`, `in_flight_mb`, `superseded`, `failed_or_stale`.
- Tests: clippy `-D warnings` 0 (workspace; gpu with scheduler + diagnostics); wombatvi-gpu lib (scheduler features) 507/0/42 serial.
- Bundle `target/texture-nuke-native-20261209-201858243` (supersedes `-201645914`, same plus these counters): exe 6C93D9F6CFA32555D9FFBDAF0251B9596246B1BC1CB15D559BDAE07F344F9BAC; `-Check` 0, `--help` 0. Not run in game.
- Still open in P0.6 item 3: per-texture publication latency, and RAM-cache hits, misses and evictions in one line.
- Owner tests deferred (owner: code now, test later): the stand-in alpha A/B, the scheduler A/B and the RAM cache 16 GiB run, all on this bundle with a warm cache.

## 2026-12-09 20:28 — TEXTURE.NUKE P0.6 publication latency; RAM-cache line found

- `crates/wombatvi-gpu/src/texture.rs`:
  - `Staging.ready_us` is stamped (µs since process start, never 0) when a detile completes (`detile_into_staging`).
  - It is consumed (swap 0) when the generation is published: by a list's claim (`PreludeUpload::finish_refresh`) or by an upload-ahead job (`texture/ahead.rs`, success branch).
  - `PUBLICATION` [count, sum µs, longest µs]. Logged on the 1st publication and every 5,000th: "texture publication latency (complete detile to upload recorded) since the start", with `published`, `mean_ms`, `longest_ms`, `detile_failed`.
  - `DETILE_FAILED` was counted but never logged before; it is now logged here.
  - Only the latest detile before a publication is timed. The end point is when the upload is recorded or completed, not GPU execution or a descriptor read.
- RAM-cache hits/misses/evictions in one line already existed: `crates/wombatvi-hle/src/modules/dstorage_preload_cache.rs` `log()`, "texture RAM cache totals", under `VICTORY_RAM_STATS`. No change needed.
- Tests:
  - `prelude_upload_tests::publication_latency_is_timed_from_the_detile`;
  - wombatvi-gpu lib 508/0/42 (scheduler + hybrid-preload) and 503/0/42 (default);
  - clippy `-D warnings` 0 (gpu default; gpu scheduler + hybrid-preload + diagnostics; workspace).
- Bundle `target/texture-nuke-native-20261209-202823606` (supersedes `-201858243`): exe B754605EC38ACB6517D8F02A1D39844C23E2DD3B5C6D8F88C621FDEF9043C9F4; `-Check` 0, `--help` 0. Not run in game.
- P0.6 item 3 is coded in full; it stays PARTIAL until the counters are read from an owner log.
- Next: P0.6 item 4 (RAM cache FRAN/TILL validation) needs owner runs. The next coding dependency is the P0.5 `Staging` generation state as C17.

## 2026-12-09 20:36 — TEXTURE.NUKE P0.5 `Staging` generation state in C17

- New `native/staging_pool/staging_generation.{h,c}` (C17, AGPL-3.0-or-later), built into `wombatvi_descriptor_live.dll`.
  - One 32-bit word per staging buffer holds DIRTY=1, UPLOADED=2 and INCOMPLETE=4. Only these exports change it: `wombatvi_wsg_{load,mark_dirty,detile_failed,detile_complete,claim,published,uploaded,skip_record}_v1`, each a single C11 atomic operation (load, fetch_or/and, or a CAS loop).
  - The word is the caller's (`AtomicU32` in `Staging`). C only accesses it atomically; `_Static_assert` checks size, alignment and lock-freedom.
  - A claim is now one CAS over all three bits; it used to be two swaps and a separate `incomplete` load.
- Rust: `crates/wombatvi-gpu/src/texture/generation.rs` (`Generation`, thin FFI wrapper).
  - Callers: `texture.rs`:
    - record-time `skip_record` and the deferred `published`;
    - movie plane `plane_uploaded`;
    - `PreludeUpload::finish_refresh` `claim`;
    - `detile_into_staging` `mark_dirty`/`detile_failed`/`detile_complete`;
    - the levels-on-demand re-judge/re-ask `mark_dirty`;
    - the pool first-upload check;
    - diagnostics `staged_state`.
  - Callers: `texture/ahead.rs`: job success `published`, first-upload filter, test assertion.
  - Retired Rust: the `dirty`/`uploaded`/`incomplete` `AtomicBool`s and `claim_upload`/`claim_published`. Their tests were ported to `Generation`.
- Tests:
  - New ctest `staging_generation`: every operation from all 8 states (hand table), the caller sequences, and 8 pthreads x 20,000 racing claims with exactly one win per generation.
  - New Rust tests `texture::generation::tests::{claims_follow_the_generations, one_of_racing_claims_wins}`.
  - Negative control: removing the INCOMPLETE refusal from `claim` fails ctest `staging_generation` (5 checks) and `prelude_upload_tests::an_incomplete_generation_is_never_published`. Source restored byte-identical (hash compared) and rebuilt.
  - descriptor_integration ctest 12/12.
  - wombatvi-gpu lib 510/0/42 (scheduler + hybrid-preload) and 505/0/42 (default). With `diagnostics` also: 565/0/42 serial.
  - In parallel, `pool::tests::a_pc_texture_gives_its_piece_back_when_it_goes` failed twice. It compares the process-wide `pool::HELD` against an earlier read, and other diagnostics tests allocate card-heap textures concurrently. It passes alone and serially. Pre-existing isolation flake, same class as the watch tests; not fixed.
  - clippy `-D warnings` 0: gpu default; gpu scheduler + hybrid-preload + diagnostics; workspace.
- Bundle `target/texture-nuke-native-20261209-203629760` (supersedes `-202823606`):
  - exe 35C5308B6DC667C80DCE32AED75D4CA4D3682D618000096B1DB2AE794A6EF03B;
  - wombatvi_descriptor_live.dll 8D760EF82734ED740E1BAB61F4DACECC8B43F478C144C0A8A956364E7A9C7EE5 (8 `wombatvi_wsg_` exports);
  - `-Check` 0, `--help` 0. Not run in game.
- Not measured: the FFI cost per call (one per sampled title texture per list at record time, one per claim).
- Next:
  - P0.5 item 2 (COM ownership, pins, fence retirement): this needs the `Staging` struct and its D3D12 callers to move together. Scope it before starting.
  - Owner tests on this bundle: default, `VICTORY_STAND_IN_ALPHA=0`, `VICTORY_TEXTURE_SCHEDULER=1`, `VICTORY_RAM_STATS=1`.

## 2026-12-09 20:55 — TEXTURE.NUKE P0.7 GPU readback and sampling fixtures extended

- Owner direction (2026-12-09): skip anything that needs owner testing, keep going, and ask before deleting Rust. From here on, Rust removals wait for owner approval. The generation-state step above already removed `claim_upload`/`claim_published` after their C replacement passed.
- `crates/wombatvi-gpu/src/tiles.rs` (tests only, plus one diagnostic line in the hardware rig):
  - `Rig::new` prints the adapter (DXGI by LUID) and its highest shader model.
  - `known_blocks_survive_tiling_upload_and_sampling`:
    - adds BC3, BC5 (production serializer), BGRA8, B5G6R5, B5G5R5A1 and B4G4R4A4, with independent decoders;
    - per-channel ranges replace the alpha-exact special case;
    - SKIPPED reporting through `D3D12_FEATURE_FORMAT_SUPPORT`.
  - New `odd_sizes_and_array_slices_survive_upload_and_sampling` (`Texture2DArray`; odd and non-power-of-two sizes, partial BC blocks, every subresource at the card's footprints).
- Results on this machine ("NVIDIA GeForce RTX 4070", shader model 6.6, tiled tier 4, no debug layer), with `--features hybrid-preload` (both the Rust walk and the native Fortran plan):
  - both tests pass;
  - all 10 formats and 4 shapes read back byte-exact, every texel inside its allowed range;
  - worst deviation from the exact value: BC interpolants 5-6, 5/6-bit fields 1, exact formats 0.
- Finding: the RTX 4070 widens 5/6-bit UNORM fields by repeating bits (28/31 loads as 231/255, not 230). Recorded, both accepted; this matters for P0.6's 86/115 stand-in precision note.
- Mutation controls (applied, run, restored byte-identical): BGRA8 without swap; B5G6R5 red and blue exchanged; shader slice fixed at 0. All caught.
- Tests: wombatvi-gpu lib (scheduler + hybrid-preload) 510/0/43 (one new ignored hardware test); clippy `-D warnings` 0 with and without `hybrid-preload`.
- No bundle: test-only change (the rig is `#[cfg(test)]`); production code is unchanged.
- Not covered: BC7 modes other than 6, BC2/BC6H, sRGB and SNORM, cube and 3D, aliasing, fallback-to-resident, and the production upload path (`Staging`/`record_upload`/prelude).
- Next: a production-path fixture (real `Staging` through `record_upload` on a fixture device), or BC7 multi-mode blocks from a reference encoder. Then P0.3 depth/stencil planes.

## 2026-12-09 21:19 — TEXTURE.NUKE P0.5 deferred destruction and fence retirement in C17

- Owner direction: keep `native/texture_layout/texture_layout_stub.cpp`. Go on with P0.5. No answer on deleting the shadow observer or the Rust detile walk, so both are kept.
- New `native/retire_queue/retire_queue.{h,c}` (C17, AGPL-3.0-or-later), built into `wombatvi_descriptor_live.dll` (exports `wombatvi_wrq_{create,destroy,retire,take_due,stats}_v1`).
  - Per-timeline FIFO rings (up to 16) and a lock per queue.
  - Retire: WRQ_NOW when lag is 0 and `started <= finished`; otherwise queued with value `started`. take_due: from the front while `value <= finished - lag` (saturating), order kept, MORE when the output fills.
  - Objects are opaque, each with its release function, which runs only in the caller (or in destroy), outside the lock.
- `crates/wombatvi-gpu/src/host/retire.rs` (new):
  - Rust side: FFI, release functions (`ID3D12Resource::from_raw`, boxed `dyn Any`), and `Due`/`Pending`, which release on drop.
  - Robustness: if the queue is missing or refuses, objects are leaked with one error log rather than released early. `take_due` clamps `n` to the room given and stops on MORE-with-nothing.
- `host.rs`: `retire`, `retire_resource` (no allocation per call) and `retire_resources` go through the queue (`retire_window` = started+queued, finished). `bury` takes due items from it; the helper thread and the diagnostics timing are unchanged. The device-removal line reads the queue's stats.
- Removed Rust: `RETIRED`, `enum Retired` and its `Send` impl, and `RETIREMENTS`. This is the replaced queue mechanics: about 45 lines.
- Edit incidents, fixed: `\|` in `|`-delimited perl patterns became regex alternation twice. The text landed at host.rs line 1 and in retire.rs comments; each was restored exactly and checked by grep counts. The mutation run hung once and its `finally` never ran: the processes were stopped and the source restored by hand.
- Tests:
  - descriptor ctest 13/13 (new `retire_queue`);
  - wombatvi-gpu lib 511/0/43 (scheduler + hybrid-preload) and 506/0/43 (default);
  - clippy `-D warnings` 0: gpu default; gpu scheduler + hybrid-preload + diagnostics; workspace;
  - negative control (`<=` → `<`) caught by both checks; source restored byte-identical and rebuilt.
- Bundle `target/texture-nuke-native-20261209-211929483`: exe 24ABAE3630516967ABC0DF8C21467ECFF7E4BDA3E6FE84B93EFC72E3C61B6647, wombatvi_descriptor_live.dll 4451125D6447A4E047B37DD54E3FD6058564F63E30E834AFD54EC0C7AF40143A (5 `wombatvi_wrq_` exports); `-Check` 0, `--help` 0. Not run in game.
- Not measured: the per-call cost (FFI and SRWLOCK against the former Rust `Mutex<VecDeque>`). Retire runs about 20,000 times a frame; a micro-benchmark is the next measurement.
- Next:
  - benchmark retire/take_due against the Git-history Rust queue;
  - give copy and compute queues their own timelines if they retire separately (inspect callers first);
  - then `Staging` COM ownership and pins.
- Measured (21:25): `cargo test --release -p wombatvi-gpu --lib retire_cost -- --ignored --nocapture`, single thread, uncontended, best of 5 over 4,000,000 objects (retire while a submission runs, take, release):
  - C17 queue: 13.2 ns per object (0.264 ms per 20,000-object frame);
  - replaced Rust `Mutex<VecDeque>`: 10.5 ns per object (0.211 ms).
  - Regression: +26% per object, about +0.05 ms per frame. Not measured under contention or in gameplay. Possible later work: a batched retire for descriptor-slot releases (`retire_resources` already takes one call per batch).

## 2026-12-09 21:37 — TEXTURE.NUKE P0.5 retirement queue made faster than the replaced Rust

- Owner direction: "nope fix that try to go for 40# faster" (about the 21:25 +26% regression).
- `native/retire_queue/retire_queue.{h,c}` redesigned:
  - Shards: each retiring thread owns one (`wombatvi_wrq_shard_v1`, released with `wombatvi_wrq_shard_leave_v1` from a Rust thread-local's Drop, and adopted again by the next thread). Each shard has one single-producer line per timeline, made of 4096-entry segments.
  - `wombatvi_wrq_retire_v1(shard, ...)` takes no lock. It allocates every segment a batch needs first, so CAPACITY publishes nothing, then writes and publishes each segment with a release store.
  - `wombatvi_wrq_take_due_v1(queue, ...)` takes the queue's lock and drains each shard, oldest first, copying runs of published entries. Fully read segments go back on a lock-free spares stack (CAS), which the producer swaps into a private free list, so a steady state never calls malloc.
  - Stats `[now, queued, waiting, taken]` are unchanged in meaning.
- `crates/wombatvi-gpu/src/host/retire.rs`: thread-local shard (`Held`; a temporary shard if TLS has already been torn down), and the `take_due` buffer grows by doubling (it was +1024).
- Semantic change: order is kept within a thread, not across threads. Nothing is released before `started <= finished - lag`.
- Benchmark: `cargo test --release -p wombatvi-gpu --lib retire_cost -- --ignored --nocapture`, best of 5, 4,000,000 objects, 3 runs:

  | Run | C17 (retire + take/release) | Rust `Mutex<VecDeque>` | C17 time |
  |---|---|---|---|
  | 1 | 3.8 + 1.7 = 5.5 ns | 8.3 + 2.4 = 10.7 ns | -49% |
  | 2 | 3.7 + 1.7 = 5.4 ns | 8.3 + 2.4 = 10.7 ns | -50% |
  | 3 | 3.7 + 1.7 = 5.4 ns | 7.9 + 2.1 = 10.1 ns | -47% |

  This is about 0.11 ms against 0.21 ms per 20,000-object frame. Single thread, uncontended; not measured in gameplay.
- Tests:
  - descriptor ctest 13/13, including `retire_queue`: hand cases; model differential; 9000-entry segments and adoption; 2 retirers leaving and retaking shards plus 1 taker, 400,000 objects each released exactly once.
  - Negative control (`value <= due` → `<` in `take_line`): 247,290 check failures; source restored byte-identical (hash) and rebuilt. A first attempt run from Git Bash did not build the mutant (gcc failed under that PATH) and is discarded.
  - wombatvi-gpu lib 506/0/44 (default).
  - Diagnostics: 561/0/44 serially. In parallel, 560/1: the known `pool::tests::a_pc_texture_gives_its_piece_back_when_it_goes` HELD-counter race, which passes alone.
  - clippy `-D warnings` 0: workspace all-targets; gpu diagnostics; gpu release.
- Bundle `target/texture-nuke-native-20261209-213740579` (HEAD 56e88aa plus uncommitted work): wombatvi.exe 42FF9A88E181E0BB6470C7D8ABF3D64F8D4F781031F0C848974F64213F750BD1, wombatvi_descriptor_live.dll 7112E7345EE05B07BEE92EE269ADB94801C6E3DAC9FD48630DA596AE0CC9407B (7 `wombatvi_wrq_` exports); launcher `-Check` ran. Not run in game.
- Next (P0.5): inspect whether copy and compute queues retire separately and give them their own timelines; then `Staging` COM ownership and recording/submission pins in C; then alias-reuse safety.

## 2026-12-09 22:10 — TEXTURE.NUKE P0.7 coverage (BC2, sRGB, BC6H, cube, 3D) and P0.5 queue audit

- Owner direction: the "PLÅN TEXTURE.NUKE — CONTINUATION" list (P0.5, P0.2/P0.3, P0.6, P0.7), and "write test and ask me to run it".
- P0.5 audit:
  - Copy queues: `texture/ahead.rs` `Worker::copy`, the `host.rs` relay fetch and aside copy, the `descriptor/host.rs` one-shot. Compute queue: `host/awake.rs`.
  - Each one signals and waits for its own fence on the submitting thread. Upload-ahead jobs hold their resources and lease until then.
  - No deferred release waits on a non-graphics queue, so per-queue retire timelines were not built (no production user). The retire queue already supports 16 timelines.
- P0.7 (`crates/wombatvi-gpu/src/tiles.rs`, tests only; production code unchanged):
  - `known_blocks_survive_tiling_upload_and_sampling` adds BC2 and RGBA8 sRGB (12 formats in all).
  - New `bc6h_cube_and_volume_textures_survive_upload_and_sampling` covers BC6H UF16 mode 11, an RGBA8 cube, a BC1 cube and an odd RGBA8 volume.
  - Results on the RTX 4070 (SM 6.6): all pass. BC6H interpolants are bit-exact to the format definition. BC1 interpolants stay within their endpoints but do not follow textbook rounding.
  - Mutation controls (BC6H weights swapped; sRGB without the power) both fail; source restored byte-identical.
- Commands and results:
  - `cargo test -p wombatvi-gpu --lib --features hybrid-preload survive_upload_and_sampling -- --ignored --nocapture --test-threads=1`: 2 passed.
  - `... known_blocks_survive -- --ignored --nocapture`: 1 passed.
  - `cargo clippy -p wombatvi-gpu --no-deps --all-targets --features hybrid-preload -- -D warnings`: exit 0.
  - `cargo clippy --workspace --all-targets -- -D warnings`: exit 0.
- No bundle: test-only change.
- Next:
  - P0.7: a production-path fixture (`Staging` through `record_upload` on a real device), with failure injection.
  - P0.2/P0.3: independent address fixtures where reference data exists.
  - P0.5: `Staging` ownership and pins in C17.

## 2026-12-09 22:40 — TEXTURE.NUKE P0.7 production upload path on the card

- Owner direction: run tests myself, continue when green, ask only on errors.
- New test `texture.rs` `production_upload_tests::a_title_texture_reaches_the_card_through_the_production_upload_path` (`#[ignore]`, hardware), plus helper `resource::test_texture` (`#[cfg(test)]`, the title's own `CreateCommittedResource`).
- The test runs title memory (SW_64KB_S) → `upload_from` → host copy, `Staging`, C17 generation claim, `record_upload` → `execute_sync_internal` → read-back. Every level is byte-exact. An abandoned list is harmless, and generation 2 replaces generation 1.
- Controls (restored byte-identical, native rebuilt): no `upload_from` fails; `wombatvi_wsg_mark_dirty_v1` as a no-op fails.
- Commands and results:
  - `cargo test -p wombatvi-gpu --lib reaches_the_card -- --ignored --nocapture`: 1 passed.
  - clippy `-D warnings`, workspace and gpu+diagnostics: exit 0.
  - gpu lib default: 506/0/46.
- No bundle: test-only change.
- Next: P0.2/P0.3 independent address fixtures. Then P0.5 `Staging` ownership in C17.

## 2026-12-09 22:55 — TEXTURE.NUKE P0.2 independent tile shapes

- Source checked: the D3D11.3 functional spec (version 1.17), fetched by a read-only web agent. It has no in-tile masks: section 5.9.2.8 says the layout inside a tile is "implementation-chosen". It does publish the 2D tile shapes per element size (5.9.2.8.2). Its 3D shapes (5.9.2.8.3) are "for consideration in a future release", so they are not used.
- New `independent_tile_shapes()` in `native/texture_layout/texture_layout_check.cpp`. For SW_64KB_S at 8/16/32/64/128 bpp, BC1/4 and BC2/3/5/6/7, on whole and partial tiles: each element is in its tile's 64 KiB page (row-major), element-aligned, each slot once, and whole pages are full. All pass. The negative control (16 bpp tile turned) gives 393,216 mismatches.
- Result: ctest `rta_texture_layout` passed, and the executable prints "texture layout: all checks passed".
- The P0.2 item stays open: 3D/thick, D modes, 4 KB and 256 B modes, mip tails, and in-tile layout for bpp other than 32 still have no independent source.
- Next: P0.5 `Staging` ownership and pins in C17 (inventory the fields `texture.rs` `Staging` owns: buffer/piece/data/footprints/state; move the ownership record and pin counts behind a versioned C ABI with real callers).
- STOPPED here (owner, out of tokens). The P0.5 pin set has not been started; no files changed for it.
- Exact next action:
  - Add a C17 pin set, `native/retire_queue/pin_set.{h,c}`, reusing `wrq_release_fn`, `WRQ_API` and the `WRQ_` codes. API:
    - `wombatvi_wps_create_v1`;
    - `wombatvi_wps_pin_v1(set, object, release)`;
    - `wombatvi_wps_release_all_v1`, releasing in pin order;
    - `wombatvi_wps_count_v1`;
    - `wombatvi_wps_destroy_v1`.
  - Move `host.rs` `Deferred.kept` (`HostList::keep`) and `Deferred.uploads` (`hold_upload`) into it, released when `Deferred` drops at list reset (same timing as now).
  - Add a ctest check and a Rust test, then measure the cost.

## 2026-12-09 23:35 — TEXTURE.NUKE P0.5 recording pins in C17

- New `native/retire_queue/pin_set.{h,c}` (C17, AGPL-3.0-or-later, `wombatvi_wps_*_v1` in `wombatvi_descriptor_live.dll`) and check `pin_set_check.c` (ctest `pin_set`).
- Production: `crates/wombatvi-gpu/src/host/pins.rs` (new) `Pins`. In `host.rs`, `Deferred.pins` replaces `Deferred.kept` (`keep`, `bind_pipeline`) and the `Deferred.uploads` `Vec` (`hold_upload`; a count stays for `ALIVE`). `HostList::reset` releases the pins and keeps the native set's storage for the next recording. Release timing is unchanged: after the list's last submission finished.
- Tests: ctest 14/14 in descriptor_integration; `host::pins` 2/0/1; gpu lib 508/0/47 (default) and 563/0/47 with diagnostics, serial; `production_upload_tests` on the RTX 4070 pass; clippy `-D warnings` 0 (workspace; gpu diagnostics; gpu release). Mutation (release in reverse order) caught by ctest and the Rust test; restored byte-identical.
- Measured: `cargo test --release -p wombatvi-gpu --lib pins_cost -- --ignored --nocapture`, 3 runs. With real COM: 9.7–9.9 ns per object vs 10.5 (replaced cast + `Vec`). Container only: reused set 2.7 vs `Vec` 2.8 ns. The first version, which made a new set per list, measured 4.8 ns; it was changed to reuse before integration. Synthetic, not gameplay.
- Bundle `target/texture-nuke-native-20261209-233556520`: wombatvi.exe 45C94A7D5DD2AEFE7AB2F26F6C4B5E441AA9F42CAAE1BDABDF15EFF0E95C4020; wombatvi_descriptor_live.dll 6283C3A414D9F066CD6902B0466EB925CD7BB4159792FFEDCD89B6E80B710663 (5 `wombatvi_wps_` exports). `-Check` printed its configuration with no error; `--help` 0. Not run in game.
- Next (P0.5): alias-reuse safety and failed-submission handling. Inventory which `Staging`/placed-alias paths can reuse memory while a submission that read it is in flight, and what happens to pins and generation state when `ExecuteCommandLists` or the fence signal fails. Then `Staging` COM ownership.
## 2026-12-09 23:43 — TEXTURE.NUKE P0.5 failed submission waits no longer release early

- Defect (source): `host.rs` synchronous submit warned "host submission not waited for" on a failed `Signal`/`SetEventOnCompletion` and then stored `FINISHED`; the flight settle did the same ("submissions sent ahead not waited for"). Everything keyed on `FINISHED` (retire queue, list reset and pins, staging pool ripeness) could release memory the card was still reading. No gameplay log shows either warning; this is a robustness fix, not a PHONE/SKIN fix.
- Fix: `finished_after_failed_wait` (device removed → proceed; signal queued → poll `GetCompletedValue`; signal failed on a live device → `fail`). Both sites use it.
- Tests: `host::failed_wait_tests` passes on the RTX 4070; mutation caught; gpu lib 509/0/47 default, 564/0/47 diagnostics serial; clippy `-D warnings` 0 (workspace; gpu diagnostics).
- Bundle `target/texture-nuke-native-20261209-234310590`: wombatvi.exe B7AA0E9094C9E3ACA233774EF6C44A6C608D321EBC36597C1003324E542E0B53; descriptor DLL unchanged from `-233556520`. `-Check` no errors, `--help` 0. Not run in game.
- Next (P0.5): alias-reuse safety. Inventory placed/aliased memory reuse (`resource.rs` placed views, `texture.rs` alias buffers, pool pieces) against in-flight submissions; then `Staging` COM ownership.
## 2026-12-10 00:02 — Rust removed (owner: "do it"): detile fallback and scheduler shadow

- Removed from production:
  - `texture.rs` `detile_into_staging`: the Rust `Layout::detile` fallback after the Fortran engine, and `texture/wtl.rs` `enabled()` with its switch `VICTORY_FORTRAN_DETILE`. The Fortran engine is now the only staging detile; a refusal is a detile failure (generation not uploaded, as before). Why this is safe: staging layouts never carry the one extra layout the Rust walk addresses (render-XOR, set only in `resource::title_texture` for read-back), and the earlier `detile_check` already refuses XOR/MSAA; the differential tests show both engines refuse the same inputs.
  - `texture/scheduler_shadow.rs`: the K.5 shadow observer (`sample`, `compare`, `observe`, `Snapshot`, `Candidate`), its switch `VICTORY_TEXTURE_SCHEDULER_SHADOW`, the stamped native-p1p2 comparison and `native_p1p2::texture_on` (`VICTORY_TEXTURE_NATIVE`), the `fox_texture_plan_v1` import, the K.5 test; callers in `texture/ahead.rs`. Kept: the production `select`/`plan` (`VICTORY_TEXTURE_SCHEDULER`) and the K.6 prediction ABI test. An ABI size test replaces the K.5 one. README switch list updated.
- Kept on purpose: `wombatvi_formats::texture::Layout::detile`/`walk` itself. Other code still uses it: movie planes (`texture.rs` `plane` upload), `tile` for read-back (`texback`), HLE `xg.rs`, the opt-in `DetilePlan`, the diagnostics trace reference, and the differential tests. Replacing those needs a Fortran `tile` and render-XOR first.
- Tests: gpu lib 509/0/47 (default), 514/0/47 (scheduler + hybrid-preload), 564/0/47 (diagnostics, serial); GPU fixtures on the RTX 4070 (known blocks, BC6H/cube/volume, odd sizes/arrays, production upload path) pass; `fortran_detile_equals_the_rust_walk` (+ wide rows) pass; clippy `-D warnings` 0 for workspace, gpu scheduler+hybrid-preload+diagnostics, and gpu scheduler+native-p1p2.
- Bundle `target/texture-nuke-native-20261210-000159102`: wombatvi.exe E7972B07E5784745B0242CB83DB2619BD3362C0C93ADB01D2C2CA6E64E310783. `-Check` no errors, `--help` 0. Not run in game.
- Next: P0.5 alias-reuse safety (unchanged).
## 2026-12-10 00:18 — TEXTURE.NUKE P0.5 alias-reuse audit; pool rest fenced (C17)

- Audit: pooled textures, staging pieces and alias copy buffers are all released by reference only after the lists holding them were reset (fence). No reuse-before-retirement found. The pool's 2.5 s rest was the one time-only rule.
- `native/staging_pool/staging_pool.{h,c}`: `wombatvi_wsp_give_v2` / `reclaim_v2` / `fence_waits_v2`: a piece is free only when rested by time AND the submissions begun at its give have finished. `crates/wombatvi-gpu/src/pool.rs`: production pools `fenced()`; warning "pool: pieces rested by time were held for their submissions' fence" when the fence holds one.
- Tests: descriptor ctest 14/14 (new fenced cases; mutation caught, restored byte-identical); `pool::tests` 9/0; gpu lib 510/0/47 ×2. One earlier full run failed `watch::tests::unmapped_blocks_are_reported_once_until_mapped` (passes 3/3 alone; watch.rs unchanged): the fourth distinct parallel-only watch flake. Workspace clippy `-D warnings` 0.
- Bundle `target/texture-nuke-native-20261210-001853953`: wombatvi.exe AD835C70C3667EAFFA712CC6FD0D46588C76BC44389E4B6B6E4B0E8A0153C1EB; descriptor DLL D4FB9E4AE4A6126CCED933C0F861C4A27F630192432562EFEDBB583D780E0F38. `-Check` no errors, `--help` 0. Not run in game.
- Next: P0.2/P0.3 independent address evidence; P0.6 Fortran prediction and C17 upload queue; P0.5 `Staging` COM ownership.

## 2026-12-10 00:40 — TEXTURE.NUKE P0.2 independent addresses from Microsoft's standard swizzle (WARP)

- New `native/texture_layout/standard_swizzle_warp_check.cpp`, ctest `rta_standard_swizzle_warp` (`native/descriptor_integration/CMakeLists.txt`; SKIPPED 77 without WARP or support). WARP reports `StandardSwizzle64KBSupported=1`; IDs written by Microsoft's `WriteToSubresource` into a 64 KB standard-swizzle texture are located through `Map` and compared with the Fortran engine's addresses.
- 2D `SW_64KB_S`: 460,407 of 460,407 element addresses equal across R8, R16, R32, R32G32, R32G32B32A32, BC1 and BC3, odd sizes and mips 0–1. Negative control R32 as `SW_64KB_D`: 37,496 of 75,000 differ.
- 3D: the engine's `SW_64KB_S` differs from D3D's 3D standard swizzle in all 5 volumes. Reported, not asserted; no source ties the console's 3D S mode to D3D's.
- descriptor ctest 15/15. Test only; no production change, no bundle.
- Still without independent truth: 3D, D, 4 KB/256 B, XOR modes, mip tails.

## 2026-12-10 00:32 — TEXTURE.NUKE P0.6 C17 upload queue; Fortran prediction integrated

- New `native/staging_pool/upload_queue.{h,c}` + `upload_queue_check.c` (ctest `upload_queue`), built into `wombatvi_descriptor_live.dll`. `crates/wombatvi-gpu/src/texture/ahead.rs` `JobQueue` uses it (Rust keeps a slab of jobs by handle); `VecDeque` queues and `take_planned` removed.
- `crates/wombatvi-gpu/src/texture/scheduler_shadow.rs`: K.6 demand history in production; `select` lays the window out natively and plans with `fox_texture_plan_predicted_v1`. Demand from `texture.rs` `upload_from` (table reads only), only with `VICTORY_TEXTURE_SCHEDULER=1`.
- Results: descriptor ctest 16/16 PASS. Rust prediction test PASS (mutation caught). Hardware PASS, RTX 4070 SM 6.6 Agility 620: upload-ahead with the native plan choosing the batch (1/0) and exact read-back; default order PASS. gpu lib 515/0/47 and 510/0/47; clippy 0.
- Bundle `target/texture-nuke-native-20261210-003242971`: wombatvi.exe 821F5888377AE5D87673C4DC3E3E343418D3AFE20907D05C3DF27C6CACC4D0BB; descriptor DLL 41A48C72C41A57506A0087C67A13757170A4A911C70BDDA98EE415C0C20727EC. `-Check` 0 errors, `--help` 0. NOT TESTED in game.
- Next: owner A/B `-More @{ VICTORY_TEXTURE_SCHEDULER = '1' }` against the default (log: "batches chosen by the native plan", `demand_noted`); P0.5 `Staging` COM ownership; P0.3 depth/stencil second planes.

## 2026-12-10 00:55 — TEXTURE.NUKE P0.5 staging buffer COM ownership native

- `crates/wombatvi-gpu/src/texture.rs` `Staging::buffer` is `resource::NativeTexture` (native C++ owner `wtr_com_init`/`wtr_com_drop`, shared with host textures); `resource.rs` `NativeTexture::new` made `pub(crate)`; `texture.rs` and `texture/ahead.rs` copy locations borrow the interface.
- Hardware PASS (RTX 4070, SM 6.6, Agility 620): new `staging_com_tests` (one reference held and given back; mutation caught), `production_upload_tests`, odd-size/array and BC6H/cube/volume fixtures. gpu lib 511/0, 516/0 (scheduler), 566/0 (diagnostics serial); workspace clippy 0.
- Bundle `target/texture-nuke-native-20261210-005532652`: wombatvi.exe AE90D29C6CC0FE7E089F92B52D1091AE6B75108405FAA846C4C580C59566ABC1. `-Check` 0 errors, `--help` 0. NOT TESTED in game.
- Next (P0.5): validate concurrent allocation/release and exact final ownership counts across lists (P0.5 last checklist item); the rest of `Staging` moves with its callers.

## 2026-12-10 — TEXTURE.NUKE P0.5 concurrency and exact final ownership (hardware)

- New `crates/wombatvi-gpu/src/texture.rs` test `production_upload_tests::concurrent_uploads_and_releases_give_every_reference_back_exactly_once` (`#[ignore]`, hardware, serial): 4 threads x 16 textures through the production `upload_from`. Paths covered:
  - abandoned lists;
  - two generations;
  - title release while a recorded list names the texture;
  - two lists run in reverse order.

  Read-back is byte-exact. After draining retirement, the following return to baseline: staging entries, `STAGED` [count, bytes], pool `HELD` bytes, and every host copy's and staging buffer's COM reference count.
- Test-only helpers: `host.rs` `drain_retired`, `pool.rs` `held_bytes`, `resource.rs` `release_test_texture`. The existing single-texture test now releases its texture, which it previously left alive.
- Hardware PASS (RTX 4070, SM 6.6, Agility 620 from `debug\deps\D3D12`, source 56e88aa + uncommitted work):
  - `cargo test -p wombatvi-gpu --lib concurrent_uploads -- --ignored --test-threads=1`: 3/3 alone, plus once more after the final edit.
  - `-- --include-ignored --test-threads=1 texture:: pool:: resource:: host::retire`: 70/0 twice.
- Mutations caught, sources restored byte-identical:
  - `forget` keeping the staging entry;
  - an extra `Arc<Staging>` at `defer_texture`;
  - an extra host-copy `Arc` in the list's states.
- Mutations not caught, so not covered by this test:
  - prelude uploads, which are off by default;
  - `Pins` release/destroy, since these lists hold textures through `Deferred` `Arc`s.
- A blanket `--include-ignored` run of the whole lib is not valid: `card_steps` and `upcheck` tests are documented as needing `VICTORY_RELAY` settings and a process of their own, and fail without them. Not a regression.
- gpu lib 511/0/48 default; workspace clippy `-D warnings` 0. No production code changed: no new bundle, no gameplay run.
- Next (P0.5, still PARTIAL): stale handles, a second queue, failure injection (failed staging/host-copy creation) and aliasing under concurrency. The rest of `Staging` moves with its callers.
## 2026-12-10 01:33 — TEXTURE.NUKE P0.5 stale handles, second queue, failures, aliasing (hardware)

- New `#[ignore]` hardware tests (RTX 4070, SM 6.6, Agility 620; serial; source 56e88aa + uncommitted work). Each test runs alone with `cargo test -p wombatvi-gpu --lib <name> -- --ignored --test-threads=1`:
  - `texture::production_upload_tests::a_texture_made_where_a_released_one_was_inherits_nothing_of_it`: 8 address reuses in 141 textures. No host-written flag, staging entry, host copy or serial is inherited. The released texture's pending list runs before or after the new texture's upload. Byte-exact.
  - `texture::production_upload_tests::a_staging_buffer_that_cannot_be_had_leaves_nothing_and_the_next_upload_is_exact`: uses the test-only `STAGING_FAILS`. Covers pool failure, own-buffer failure, both, and a texture released after a failed upload.
  - `texture::production_upload_tests::two_textures_over_one_title_memory_upload_at_once_and_give_everything_back`: UNORM and sRGB views over one memory, uploaded concurrently.
  - `texture::ahead::tests::an_upload_ahead_of_a_released_texture_never_lands_in_the_one_on_its_address`: copy-queue jobs race host lists; stale jobs are dropped.
  - All four check that staging entries, `STAGED`, pool `HELD` bytes and exact COM counts return to baseline (shared `baseline`/`settle`).
- **Defect found and fixed** (`crates/wombatvi-gpu/src/texture/ahead.rs` worker):
  - Behaviour before: the non-hybrid upload-ahead batch did not check `current()`. A job whose texture was released was refreshed from that texture's title memory and copied into an orphaned host copy, and it reported success. The test showed `Ok(true)` before the fix and `Ok(false)` after.
  - Change: stale jobs are now finished as not copied, before the refresh.
  - Effect on new textures: their contents were never at risk.
  - Scope: only with `VICTORY_UPLOAD_AHEAD` on (default off).
  - Residual: a release between the check and the refresh is still possible.
- Mutations caught, each restored byte-identical:
  - registry record kept after release;
  - ahead fix removed;
  - failed own buffer leaking a staging count;
  - released view keeping its staging entry.
- Suite results:
  - texture/pool/resource/retire hardware group 74/0, three times;
  - gpu lib default 511/0/52;
  - scheduler + hybrid-preload 516/0/52;
  - diagnostics serial 566/0/52;
  - workspace clippy `-D warnings` 0.

  One default parallel run failed `watch::tests::what_the_kernel_writes_through_is_not_guarded_for_another_view`. It passed 3/3 alone and 2/2 in full reruns; `watch.rs` is unchanged. This is the known watch flake.
- Bundle `target/texture-nuke-native-20261210-013302075`:
  - wombatvi.exe 5CAF598125C6D237DE3A8FF5D614F02AFA786B65C7F3CEC09CAE7138516FB339;
  - build exit 0, with the numerical, diag and texture-trace checks passed and 0 error lines;
  - `--help` exit 0;
  - NOT TESTED in game.

  Note: the build script has no `-Check` mode. `-Check` abbreviates `-CheckNumerics`, and the checks run inside the build.
- Next (P0.5, still PARTIAL):
  - host-copy creation failure injection;
  - the relay copy queue (`VICTORY_RELAY_COPY`, needs its own process);
  - closing the residual upload-ahead release window (hold the resource, not only `Staging`);
  - `Staging` itself moves with its callers.
## 2026-12-10 01:51 — TEXTURE.NUKE P0.5 release window closed; host-copy failures, relay flights, pins (hardware)

- **Production change** (`crates/wombatvi-gpu/src/texture.rs`):
  - `Staging.released` is set by `forget` under the buffer's `last` lock, outside the table lock.
  - `refresh_timed` and `plane_unchanged` return without reading once it is set.
  - Effect: the title's release waits for a read of the texture's memory that is under way, and no read follows. This covers upload-ahead and recorded-list submission alike.
  - Evidence: a mutation without the check read 65,536 bytes of the released texture.
- **Test-only hooks:**
  - `resource::HOST_COPY_FAILS` / `host_copy_fails`, used in `pool.rs` placement and the `resource.rs` committed path;
  - `pool::texture_bytes_unaccounted`;
  - `host::execute_flight` / `settle_flights`.
- **New `#[ignore]` hardware tests** (RTX 4070, SM 6.6, Agility 620, serial):
  - `a_release_waits_for_a_read_under_way_and_no_read_follows` 3/3;
  - `a_host_copy_that_cannot_be_made_leaves_no_piece_and_nothing_behind` 3/3 (12 control, 12 placement-failed → committed, 12 refused; no pool piece unaccounted);
  - `a_lists_pins_hold_one_reference_each_until_reset_or_drop` 3/3 (869 pins, 4 threads);
  - `uploads_in_the_relays_flights_survive_releases_in_the_air_and_give_everything_back` 3/3 with `VICTORY_RELAY=2 VICTORY_RELAY_COPY=1`. It also passes with the relay off, so it is not evidence that the relay changed anything.
- **Mutations caught**, each restored byte-identical:
  - refresh ignoring release;
  - release not waiting;
  - failed placement not giving its piece back;
  - pin reset without `release_all`;
  - pin drop without destroy.

  The last two had survived in the previous checkpoint.
- **Results:**
  - texture/pool/resource/retire hardware group 77/0 twice;
  - all seven P0.5 tests also pass in a process with `VICTORY_RELAY=2 VICTORY_RELAY_COPY=1`. Their synchronous submissions do not go through the relay;
  - gpu lib 511/0/56 default, 516/0/56 scheduler + hybrid-preload, 566/0/56 diagnostics serial;
  - native ctest 16/16;
  - workspace clippy `-D warnings` 0.
- **Relay tests in their documented configuration** (own process each):
  - 5 PASS;
  - 6 FAIL on shadow placement preconditions: "the copy is in the card's memory", "where the copy is", and `wrong.is_empty()`. They fail also with `VICTORY_UPCOPY_CHECK=1`.
  - No uncommitted change touches the code they depend on. A HEAD baseline was attempted in a detached scratch worktree (since removed) but could not run: `STATUS_DLL_NOT_FOUND`, because no native DLLs were built there. Pre-existence is NOT established.
- **Bundle** `target/texture-nuke-native-20261210-015123460`:
  - wombatvi.exe 91550105CA0D57768D095370430411CA20703A4C7F719D6BAA2C3088188C2D4E;
  - build exit 0 (diag and texture-trace checks passed, numerical check built and run), 0 error lines;
  - `--help` 0;
  - NOT TESTED in game.
- **Next:**
  - P0.5: trace the 6 relay-test failures, starting with a HEAD baseline with native DLLs built.
  - Move `Staging`'s ownership to C, which would close P0.5.
  - Then P0.3 depth/stencil second planes and the P0.2 remaining independent truth.
## 2026-12-10 02:40 — RELAY.REGRESSION traced (P0.5)

- Baseline: detached worktree `G:\fortran\WOMBATVI-baseline-56e88aa` (HEAD 56e88aa, clean), native DLLs built there with CMake/Ninja (same options as `texture-nuke-native-build`: FORTRAN_RAM, TEXTURE_SCHEDULER, NUMERICAL_CHECK, FORTRAN_LAYOUT, DIAGNOSTICS ON; 87/87), Rust test binary with `WOMBATVI_AGILITY_DIR=target/texture-nuke-native-20261209-152347156/target/release/D3D12`.
- Without Agility, every hardware test there returns at once (`host()` is `None`, 0.00 s), which looks like a pass. A first baseline "11/11" was this; discarded.
- With Agility, the baseline fails the same 6 relay tests at the same lines as the current tree, so the failures are inherited. Cause: stale settings in the tests' `ignore` text.
  - `VICTORY_CARD_BUFFERS_MIN_MB=4` is needed on a ≤12 GiB card (default floor 16 MiB; measured `least=16777216` for a 4 MiB copy).
  - `VICTORY_FETCH_CHECK=1` for `a_result_caught_in_between_is_put_right`.
  - `VICTORY_PICKED_WRITES=2` for `writes_through_picked_views_come_back`.
  - `VICTORY_CARD_ALL=1` for `each_submission_reads_its_own_copy_in_pc_memory`.
- `ignore` text and the module doc corrected (`host/upcheck.rs`).
- Results with the corrected settings: baseline 11/11; current 12/12 ×3 (36/36).
- Positive relay evidence: test-only `host::relayed()` / `host::relay_ran()` (`host.rs`), plus a `#[cfg(test)]` count of relay copy-queue fetches in `relay_card_back`. Asserted at the end of all 12 relay tests (`host/upcheck.rs`, `host/card_steps.rs`, `texture.rs`); copy-queue fetches are required in 6.
  - Control: relay off → the texture relay test FAILS "relay NOT TESTED".
- Open: with `VICTORY_CARD_ALL` off (default), a one-sided PC-memory copy gives 12/18 wrong reads, at 56e88aa too. This is the documented `card_all` limit. Changing it needs an owner A/B; not changed.
- gpu lib 511/0/56, clippy `-D warnings` 0.
- Next: STAGING.NATIVE (`Staging` ownership to C17).
## 2026-12-10 ~03:30 — STAGING.NATIVE in progress (PAUSED by owner; NOT validated)

- New C17 `native/staging_pool/staging_owner.{h,c}` plus `staging_owner_check.c` (ctest `staging_owner`; in CMake).
  - It owns the table, refcounts, the release gate (SRW per record), accounting and the idle sweep.
  - The check passes: hand cases, 4×50k-step model differential, growth to 20k, the release window, and 6 threads × 150k ops each dropped once.
  - 4 mutations were caught (restored byte-identical).
- Rust `crates/wombatvi-gpu/src/texture/owner.rs` (`Staged` handle) replaces the `STAGING` map, `STAGED`, `Arc<Staging>` (texture.rs, host.rs incl. the `Held` trait for `texture_due`, ahead.rs) and `Staging.released`.
- Results so far: gpu lib 511/0/56 default.
- **BLOCKER:** hardware test `a_release_waits_for_a_read_under_way_and_no_read_follows` crashes with 0xC0000374 (heap corruption) inside `staging.refresh_now()` after the release (markers RWa reached, RWb not).
  - Suspect the read_begin/ReleaseSRWLock path or the record back-pointer; not yet traced.
  - The working tree contains this unvalidated change. Do NOT build a bundle from it.
- Next: trace the crash (start with `owner::read_begin` → `wombatvi_wso_read_begin_v1` on a released record).
  - Then rerun: the hardware group, the relay suite (`relay11.ps1` in the scratchpad), clippy and the 3 lib configurations.
  - Then the old-vs-new benchmark; then the docs and P0.3 planes.
- Baseline worktree `G:\fortran\WOMBATVI-baseline-56e88aa` is kept (clean, detached).
## 2026-12-10 16:50 — STAGING.NATIVE validated (P0.5): native staging ownership authoritative

- **Crash traced and fixed.** The 0xC0000374 was 0xC0000264 (STATUS_RESOURCE_NOT_OWNED) under gdb. Cause: `owner::read_begin` used `bool::then_some(ReadGate(record))`, which constructs the gate eagerly; on a released record the unused gate was dropped and called `read_end` on a gate never taken. Fix: `.then(|| ReadGate(record))` (`crates/wombatvi-gpu/src/texture/owner.rs`). Other `then_some` uses audited: the only one with a `Drop` payload (`staging_with_budget`, `then_some(s)`) releases a reference on refusal, as intended.
- **Release gate changed (C17, `native/staging_pool/staging_owner.{h,c}`).** The SRW gate per record became an atomic reader count. `read_begin` = seq_cst fetch_add, then check `released`; `forget` = seq_cst store `released`, then wait (YieldProcessor → SwitchToThread → Sleep(1)) until no reader is counted. `released` is now set before the wait, so a read beginning during the wait is refused.
  - Rust `refresh_timed` takes the gate just before each of its two title-memory reads, not at entry. Unchanged-texture answers (one-shot already hashed, write-watch/guard unchanged) take no gate. The gate never blocks, so it is taken under `last`; forget holds no lock while waiting. `plane_unchanged` unchanged.
- **Tests (all on a forced-rebuilt DLL, see build hygiene below):**
  - ctest 17/17. `staging_owner` gains `release_race`: 400 releases racing 4 reader threads, about 76 M reads allowed, none overlapping a release; every read after a release refused.
  - Native mutations caught: forget not waiting (release_window and race fail); `released` checked before counting (race: 94 of 59.7 M reads overlapped).
  - Hardware (RTX 4070) texture/pool/resource/retire group 77/0, twice. Release-window test asserts the release waits 250 ms, a read begun during the wait is refused, and a refresh after it reads 0 bytes.
  - Rust mutations caught: forget only unstaging; `Staged` drop not releasing (3 tests: counts not back); refresh ignoring the gate (65,536 bytes read after the release; also with both moved gates removed).
  - Relay suite: 12 tests × 3, each in its own process with its documented settings: 36/36, each with positive relay counts (scratch runner `relay12.ps1`).
  - gpu lib 511/0/57 default, 516/0/57 scheduler + hybrid-preload, 566/0/57 diagnostics serial; clippy `-D warnings` 0.
- **Benchmark** (`owner::bench::staging_ownership_cost_against_the_replaced_rust`, release, best of 5 per run, 5 runs, 4 M ops, 1,024 keys; replaced Rust replicated as `Mutex<HashMap<usize, Arc<_>>>` and a `Mutex` + flag per read). ns/op native vs replaced Rust:
  - find+drop 17.32–17.58 vs 17.26–17.31 (+0.3–1.8%);
  - clone+drop 9.13–9.16 vs 8.73–8.74 (+0.4 ns, +4.6%);
  - read gate 9.14–9.19 vs 6.56–6.67 (+2.5 ns). In production this is paid only before an actual title-memory read (bytes to MB); unchanged answers pay nothing, where the old code locked `last` and checked the flag (the lock is still taken);
  - contended find+drop, 8 threads (wall/op) 72.3–82.3 vs 121.8–133.3 (38–45% less).
  - Synthetic; not gameplay. Uncontended operations are slightly slower; this is recorded, not hidden.
- **Retired Rust:** the `STAGING` map, `STAGED` counters, `Arc<Staging>` holders and the `released` flag (in Git history). The `Staging` payload struct (footprints, layout, detile state) remains Rust data owned by the native record.
- **Build hygiene finding:** restoring a mutated source with `Copy-Item` keeps the backup's older timestamp, so ninja (and cargo) may not rebuild. One hardware run used a stale mutated DLL and failed; a forced rebuild (touch) fixed it. Every restore is now followed by touching the file. Mutation results from earlier checkpoints were failures (caught), which this does not affect. Any pass recorded right after an earlier restore without an intervening source edit should be treated as unverified; all passes listed above came after a forced rebuild.
- **Open:** `VICTORY_CARD_ALL` one-sided-copy limit (owner A/B); P0.5 audit of GPU.RESOURCE/WATCH/DESCRIPTOR completion; extra queue timelines only if a submission stops waiting synchronously. No bundle built yet; no gameplay run.
- **Bundle** `target/texture-nuke-native-20261210-165242989` (56e88aa + uncommitted; `scripts/build-wombatvi-experimental.ps1 -AgilityDir target/texture-nuke-native-20261209-152347156/target/release/D3D12 -Diagnostics -CheckNumerics -BuildDir target/texture-nuke-native-build/cargo -BundleDir <bundle>`, exit 0, log `target/texture-nuke-native-build/package-20261210-165242989.log`):
  - `target/release/wombatvi.exe` 956FEB3A3DBB943ED5045B479DB1DB481B1F1E81483171D021593424DD01D66E;
  - `wombatvi_descriptor_live.dll` 4ACABAD16BC8553191DD540A777864A75E637347D34B3018C24EBEC34B7F830E (exports `wombatvi_wso_*`);
  - `wombatvi_diag.dll` 3C66E169… (unchanged);
  - `--help` 0; launcher `-Check` 0; NOT TESTED in game.
- **Next:** P0.3 depth/stencil second-plane layouts (Fortran plane math, C-family ownership).

## 2026-12-10 17:05 — P0.3 depth/stencil second planes in Fortran

- New `wombatvi_wtl_planes_v1` (`native/texture_layout/texture_layout.f90`; `wtl_texture_desc`/`wtl_plane` in `texture_layout.h`): every data plane of a title texture (first plane in the console element size from the native format table; for 19–22, 44–47, 118–120 a 1-byte stencil plane of the same extent, mips and mode at the next multiple of its alignment), total size and largest alignment.
- Rust bindings (`crates/wombatvi-gpu/src/texture/wtl.rs`): `extent` (production, allocation-free) and `planes` (tests only).
- Production caller: `resource.rs` `footprint()` (allocation size/alignment) uses `wtl::extent` through the new `texture_desc` helper. `texture_layout` (`Texture::new`) remains for callers that use only `planes[0]`; it is retired with the P0.2 walk.
- Tests (`crates/wombatvi-gpu/src/texture/layout_engine.rs`):
  - parity with `Texture::new`: 40,000 random descriptions (16,647 valid, 9,467 two-plane, 3,492 address-checked); `extent` checked too;
  - independent footprint from the D3D11.3 64 KiB tile shapes: 3,000 textures, 64 KiB modes 9, 10, 24–27 (assumption labelled: the Z/D/R block shape follows element size);
  - real D3D12 device (RTX 4070), hardware PASS: plane slice 0 (R32_TYPELESS) and 1 (R8_TYPELESS) footprints of host D32S8/D24S8 hold all 34,910 guest plane subresources over 1,500 textures; console D16S8 depth plane refused with status 8, 500/500, as documented.
  - Mutations: 2-byte stencil plane caught (3 tests); unrounded stencil offset survived — equivalent on every valid description tried (>21,000), recorded.
- Cost (`planes_cost`, release, 5 runs): `extent` 49–51 / 89–90 / 83–85 ns against `Texture::new` 75–82 / 112–123 / 109–118 ns (24–35% less, synthetic).
- Results: clippy `-D warnings` 0; gpu lib 514/0/58 default, 519/0/58 scheduler + hybrid-preload, 569/0/58 diagnostics serial; hardware group 81/0 (×3); ctest 17/17; `cargo build --release -p wombatvi-gpu` 0.
- Test fragility seen once: `an_upload_ahead_of_a_released_texture_never_lands_in_the_one_on_its_address` reported "no address was taken again … stale jobs NOT TESTED" when other tests were skipped before it (allocator state); it passed alone and in the standard group three times. A precondition that was not met, not a wrong result; recorded.
- Not in a bundle yet (bundle `-165242989` predates this). NOT TESTED in game.
- Next: MSAA layouts are refused by both engines (no independent source) and stay open. Next dependency: P0.4 (owner SKIN trace) is owner-run; independent work continues with P0.2 independent truth / P0.8 retirement of `Layout` arithmetic after the owner's A/B, or the P0.5 GPU.RESOURCE/WATCH/DESCRIPTOR completion audit.
## 2026-12-10 17:10 — P0.5 audit: GPU.RESOURCE/WATCH/DESCRIPTOR (source only)

- Recorded under P0.5 in TEXTURE-NUKE.md (item struck).
  - RESOURCE is partly native: registry, placed views, backing, COM, staging, pool, generation, pins and retirement.
  - Still Rust in RESOURCE: the `Resource`/`Hosted` objects, the `TEXTURES` live-texture index and the counters.
  - WATCH is Rust (`watch.rs`).
  - DESCRIPTOR: occupancy allocator and guest map are native; slot, resource and list ownership are Rust (`descriptor/host.rs`).
- No second permanent ownership database: every native table replaced a Rust one or holds a fact held nowhere else.
- No code changed by the audit; no tests needed beyond the 17:05 results.
- P0.5 left open: item 2 (`Staging` payload data and rollback), item 3 (ABI rules, satisfied for the staging subsystem), the `VICTORY_CARD_ALL` owner A/B, and a bundle with the P0.3 change.
- Next: bundle the P0.3 plane change, then the `TEXTURES` index into the native registry (snapshot-and-retain walk, no sweep under a native lock) or the C17 write-watch, in dependency order.- **Bundle** `target/texture-nuke-native-20261210-171157824` (56e88aa + uncommitted; same build arguments as `-165242989`; exit 0, log `target/texture-nuke-native-build/package-20261210-171157824.log`). Contains the staging owner and the P0.3 planes:
  - `target/release/wombatvi.exe` BD13B3676864AEEA26E15D6F1895F0F501F2CBDE8FE58FCEFA0962B34BC4A7E0;
  - `wombatvi_descriptor_live.dll` 3DD5B6322E683B4DF5712307B7D664A1ED07416AE5E116C353E23D9E217B7F1F (exports `wombatvi_wtl_planes_v1`, `wombatvi_wso_*`);
  - `--help` 0; launcher `-Check` 0; NOT TESTED in game.
## 2026-12-10 17:20 — P0.7 SNORM views on hardware; `TEXTURES` port declined as cosmetic

- `TEXTURES` (the Rust live-texture index) was considered for a native port and not done.
  - Every sweep reads `Resource` fields under its lock, and `Drop` uses that lock for lifetime.
  - A C copy would keep the same lock-held walk, which is near-cosmetic under the "no cosmetic rewrites" rule.
  - Merging it into the native texture registry would make view lookups wait behind millisecond-long walks.
  - A real migration needs the `Resource` lifetime itself native, so `TEXTURES` stays in Rust until then.
- `crates/wombatvi-gpu/src/tiles.rs` `known_blocks_survive_tiling_upload_and_sampling` (hardware PASS, RTX 4070, SM 6.6) now covers RGBA8 SNORM, BC4 SNORM and BC5 SNORM.
  - The shader has a signed readout (round(v × 127) + 128) under a fourth root constant, `signed_view`; `snorm` is an HLSL keyword.
  - The decoders come from the format definitions.
  - The block data forces −128 endpoints and −127/−128 pairs.
  - Every texel is exact or within its endpoints. Run with and without `hybrid-preload`.
- Finding: the RTX 4070 decides the BC4/BC5 SNORM mode on the clamped endpoints (raw −127/−128 → six-value mode, index 7 = +1.0). This was confirmed by making that case exact each way. The test allows both.
- Mutations caught: no −128 clamp; SNORM read as UNORM.
- clippy 0; gpu lib 514/0/58.
- `tiles.rs` was kept CRLF, as in its working copy.
- Next P0.7 gaps: BC7 modes 0–5 and 7, BC6H modes other than 11 and SF16, aliasing, fallback-to-resident.

## 2026-12-10 17:27 — P0.7 BC7 every mode and every partition on hardware

- `crates/wombatvi-gpu/src/tiles.rs` `known_blocks_survive_tiling_upload_and_sampling` (hardware PASS, RTX 4070, SM 6.6) adds "BC7 all modes" (modes 0–7 plus reserved) and "BC7 every partition" (all 64 two-subset and 64 three-subset partitions).
  - The test decoder `bc7_texel` comes from the format definition and asserts a 128-bit consumption per mode.
  - `bc7_anchors_lie_in_their_subsets` checks the transcribed partition tables against the anchor tables.
  - Byte-exact for every texel, with and without `hybrid-preload`.
- Mutations caught: w3 weight; rotation channel; a partition bit at texel 0 (anchor check); an interior two-subset bit and a three-subset digit (card).
- clippy 0; gpu lib 515/0/58. `tiles.rs` kept CRLF. Test-only change: no new bundle.
- Next P0.7 gaps: BC6H modes other than 11 and SF16, aliasing, fallback-to-resident.

## 2026-12-10 17:48 — P0.7 BC6H every mode, UF16 and SF16, on hardware

- `crates/wombatvi-gpu/src/tiles.rs` `bc6h_cube_and_volume_textures_survive_upload_and_sampling` (hardware PASS, RTX 4070, SM 6.6) adds all-modes UF16 and SF16 128x64 shapes, including reserved codes.
  - The general test decoder `bc6h_texel` replaces `bc6h_mode11_texel`.
  - Every texel is exact (the interpolant range was removed); with and without `hybrid-preload`.
- Finding: D3D/card order for modes 13/14 is endpoint 0's high bits highest first; `bcpack.rs` `BC6_LAYOUT` writes them ascending as a BCPack record convention. Not shown to be a defect (a console-encoder round trip restores the bytes); unverified, left unchanged.
- Mutations caught: 6 (high-bit order, SF16 finish, delta wrap, reserved value, mode 10 transform, UF16 max code).
- clippy 0; gpu lib 515/0/58. Test-only change: no new bundle.
- Next P0.7 gaps: aliasing, fallback-to-resident, cross-queue synchronization.

## 2026-12-10 18:00 — P0.7 aliasing, fallback to resident and cross-queue, sampled on hardware

- New `crates/wombatvi-gpu/src/texture/sampled_tests.rs` (3 `#[ignore]` hardware tests, RTX 4070): production `upload_from` plus `ensure_state`, an HLSL `Load` of every texel of every level on the host's own device, and ownership counts back at baseline.
  - Cross-queue: 6 textures landed on the copy queue before the list, 6 sampled while still on it; exact.
  - Fallback to resident: 8 failed jobs fell back to the list; exact.
  - Aliasing: UNORM and sRGB textures over one title memory; UNORM exact, sRGB decoded.
- Test-only hooks in `texture/ahead.rs`: `claim_for_test` and `fail_for_test` (the production `finish(.., false)`).
- Finding: the documented one-list lag after a title write was measured. Default: copy-queue-filled textures 12/12 late by one list, list-uploaded 0/8, aliased views 4/8. `VICTORY_PRELUDE_UPLOADS=1`: none. Not changed (production default); candidate owner A/B `-More @{ VICTORY_PRELUDE_UPLOADS = '1' }`.
- Mutations: 3 caught; removing the copy queue's CPU fence wait survived (race not observable with small copies).
- clippy 0; gpu lib 515/0/61 and 520/0/61; hardware group 84/0. Test-only plus test hooks: no new bundle.
- Next: P0.7's remaining item is the real SKIN/PHONE trace (owner run). Next engineering candidates: P0.3 MSAA layouts; P0.5 remaining audits.

## 2026-12-10 18:41 — P0.3 MSAA: shapes confirmed; multisampled title memory no longer staged (abort fixed)

- `crates/wombatvi-gpu/src/texture/layout_engine.rs`:
  - `msaa_block_shapes_equal_d3d12_standard_tile_shapes` (RTX 4070, `GetResourceTiling`): 1x/4x shapes equal for 5 element sizes, tile counts equal where D3D does not pack; 2x/8x refused by D3D12 (SKIPPED).
  - `msaa_block_shapes_equal_the_d3d11_3_published_divisors`: 68 layouts equal the spec's 2×1/2×2/4×2 divisors.
- Production fix, `crates/wombatvi-gpu/src/texture.rs` `staging_with_budget`: multisampled title textures are refused before staging (like XOR). Before the fix, sampling one recorded a buffer → MSAA copy, the list failed to close (E_INVALIDARG) and the process aborted (0xC0000409). Test `texture::sampled_tests::a_multisampled_title_texture_is_never_staged_or_copied_from_title_memory` (prelude uploads 0 and 1). Test helper `resource::test_texture_with` (samples, flags).
- Mutations: 2 Fortran ones caught (2x/8x width-first; no sample factor in the size).
- clippy 0; gpu lib 517/0/62 (one parallel flake in `descriptor::tests::records_copied_as_bytes_are_made_at_the_next_sync`, passed 3/3 alone and 2/2 full), 522/0/62 scheduler + hybrid-preload; hardware group 87/0; ctest 17/17.
- Bundle `target/texture-nuke-native-20261210-183958224` (56e88aa plus uncommitted): exe `3ABA901AC83FE14F6044F479C4F0BFF17406C45122B89F2AA49CC1814C611EF6`, `wombatvi_descriptor_live.dll` `ED08F46F728EA63F33118979F12EFE52C4ECDD8BF3C6309971C097A45C71A8F0`; `--help` 0, `-Check` 0. NOT TESTED in game. A log line "multisampled texture contents not uploaded" in a gameplay run would show the path is reached.
- Next: P0.3's remaining item is retiring the Rust `Layout` mip/pitch arithmetic (with the P0.2 walk); P0.2 independent truth for 3D/D/4 KB/XOR/tails is still without a source.
## 2026-12-11 02:33 — P0.3 Rust `Layout` mip/pitch arithmetic retired from the staging upload path

- Fortran `texture_layout.f90`: new `detile_check` (every refusal `detile` makes before writing; `detile` now runs it first) exported as `wombatvi_wtl_detile_check_v1` (`texture_layout.h`).
- `crates/wombatvi-gpu/src/texture/wtl.rs`: production `detile_check`, `bytes_from`, `first_plane` (plane-0 layout + plane count from `wombatvi_wtl_planes_v1`).
- Production callers moved off the Rust `Layout`:
  - `texture.rs` `detile_into_staging` pre-check (was `Layout::detile_check`); the detile already was Fortran.
  - `texture.rs` staging creation: levels read (`read_from`), bytes read, footprint check and detile cache from one engine layout; a description the engine refuses is refused (logged once).
  - `texture.rs` `fill_plane` (CPU-written movie planes): engine layout + `wtl::detile` (was `Layout::detile`).
  - `texture.rs` `unchanged`, `title_span`; `resource.rs` `read_from` (now takes the engine layout), `base_level`, `placed_bytes_from`: `resource::native_layout` → `wtl::first_plane`, `wtl::bytes_from`.
- Still Rust `Layout` (not retired): `Staging.layout` for its description, the diagnostics reference walk (traced textures only) and the opt-in hybrid `cached_detile_plan`; `resource.rs` guest-layout uses for the registry/alias plans and XOR/`render_xor` (`texture_layout` at ~1838, 2038, 2611, 3414, 4013); test references (`tiles.rs` calls are all in `mod tests`).
- Tests (release, `--target-dir target/texture-nuke-native-build/cargo`, PATH = native build root, `native\descriptor_integration`, `native\diag_trigger`, `G:\msys64\ucrt64\bin`):
  - new `layout_engine::read_from_equals_the_rust_rule`: 40,000 random descriptions, 16,761 valid; `first_plane` equals `Texture::new` plane 0 field for field with the same count/refusals; `read_from` and its bytes equal the replaced rule for view starts 0..=17 (65,059 later-level starts).
  - `fortran_detile_equals_the_rust_walk` now asserts the native check returns the detile's own code for every call (23,336 copied, 10,830 refused) and for short sources.
  - Mutation: short-source refusal removed from the Fortran check only → caught ("short source, native check"); source restored byte-identical, touched, rebuilt.
  - gpu lib default 518/0/62; `native-texture-scheduler,hybrid-preload` 523/0/62; clippy `-D warnings` 0 (scheduler, hybrid, diagnostics, all targets).
  - Hardware (RTX 4070, Agility 620 via `WOMBATVI_AGILITY_DIR`), `-- texture:: pool:: resource:: host::retire --ignored --test-threads=1`: 23/24; the 1 is the relay-flight test, which needs its own configuration and fails by design without it ("relay NOT TESTED"); with `VICTORY_RELAY=2 VICTORY_RELAY_COPY=1` alone: PASS.
  - ctest 27/28: only `wombatvi_policy_repository`, now 3 findings from untracked local files (a file named `N`, one with a garbled name, `scripts/Compare-Foxhound-WOMBATVI-LARP-V4-signed.ps1`: NUL bytes). Not from this change; not touched.
- Not measured: per-call cost of `first_plane` vs `Texture::new` (planes_cost earlier: engine 24–35% less for `extent`; `first_plane` adds a 864-byte copy). No direct test of `fill_plane` (movie planes) beyond detile parity.
- Bundle `target/texture-nuke-native-20261211-023245866` (56e88aa + uncommitted; same build command as 2026-12-10 16:52; log `target/texture-nuke-native-build/package-20261211-023245866.log`): `wombatvi.exe` 315BFAF8520502F13031DD45D476F94D7B815EDEDB8D2133B0A037EAFFFABE15, `wombatvi_descriptor_live.dll` 35C5120C80067DA329911C8C7A01B1F4A42E600CBA6E2B38713E0E239F374F42 (exports `wombatvi_wtl_detile_check_v1`, `wombatvi_wtl_bytes_from_v1`; the exe imports both and `wombatvi_wtl_planes_v1`); `--help` 0; launcher `-Check` 0 with 1440, DLSS balanced, framegen off, RAM FRAN. Not run in game. Nothing committed.
- Next: owner SKIN/PHONE visual run on this bundle; then P0.3 remainder (registry/alias guest layouts onto the engine, `Staging.layout` reduced to its description) together with P0.8.

## 2026-12-11 — ctest 28/28: policy files untracked; staging_owner test assertion corrected

- `wombatvi_policy_repository`: the 3 findings were **tracked** files, so `.git/info/exclude` alone did not help. `N` (ASCII-armored PGP signature) and `scripts/Compare-Foxhound-WOMBATVI-LARP-V4-signed.ps1` (119-byte binary OpenPGP signature packet, not a script) came from a97f785; `h -LiteralPath $Path -Algorithm SHA256).Hash)` (a `less` help dump; the index name ends in a stray U+F022) from 66e1c98. `git rm --cached` (staged deletions, files kept on disk) plus entries in `.git/info/exclude`. Checker unchanged. Not committed; `git add -f` restores tracking.
- `staging_owner` failed intermittently (about 1 in 3, `staging_owner_check.c:591` "a read under a released record"). Test bug, not a production defect: `wombatvi_wso_forget_v1` marks `released` first and then waits for `readers`, so a read already holding the gate may see the flag while its memory is still held. The worker now checks the real guarantee: a read whose `released` was already visible is refused. Production `staging_owner.c` unchanged.
  - Evidence: 30/30 repeated runs pass. Mutation (`read_begin` never refuses) caught by the existing checks at lines 145 and 472; the mutant then livelocked `release_race` and was stopped. Source restored byte-identical, rebuilt.
- ctest 28/28.
- Mended (2026-12-11): `scripts/Compare-Foxhound-WOMBATVI-LARP-V4-signed.ps1` is a valid detached OpenPGP signature of `scripts/Compare-Foxhound-WOMBATVI-LARP-V4.ps1` (key 3EB4B997…563A, 2026-12-09; `gpg --verify` Good). It now also exists as the standard armored `scripts/Compare-Foxhound-WOMBATVI-LARP-V4.ps1.asc` (same packet, CRC24 `=aq3I`; Good signature, exit 0; an altered copy of the script gives BAD, exit 1). Kept local (`.git/info/exclude`): `.asc` is not on the policy allowlist (`native/tools/policy.c` `ALLOWED_EXTENSIONS`); adding it is an owner decision. `N` is a detached signature by the git-signing key 2A9F…C3C0 (2026-12-03 22:38) that matches no commit; nothing to verify it against, so it stays local and untouched.
- Policy (2026-12-11, owner): `asc` added to `ALLOWED_EXTENSIONS` in `native/tools/policy.c` for ASCII-armored OpenPGP signatures; binary content stays refused by the NUL/encoded-run checks. `policy_test.c`: armored signature passes, a binary packet named `.asc` fails. `scripts/Compare-Foxhound-WOMBATVI-LARP-V4.ps1.asc` is no longer excluded (untracked, ready to add). `N` deleted (owner). ctest 28/28.
- Re-signed (2026-12-11 03:30, owner): `scripts/Compare-Foxhound-WOMBATVI-LARP-V4.ps1.asc` is now a detached armored signature by the git-signing key 2A9F2D5C8223E33AC9892674F9D69E4A00B7C3C0 (Good; an altered copy gives BAD). The previous P-256 signature is backed up outside the repo; the binary `-signed.ps1` is untouched. Policy repository check passes.

## 2026-12-11 — P0.3 registry/alias guest layouts and upload-readable checks on the Fortran engine

- `crates/wombatvi-gpu/src/resource.rs` production callers moved off the Rust `Texture::new` (`texture_layout`) onto `native_layout` → `wtl::first_plane` (Fortran `wombatvi_wtl_planes_v1`):
  - `guest_layout` (registry/alias copy plans): the engine's own plane-0 `WtlDesc` (was `WtlDesc::of` of the Rust plane).
  - New `upload_readable` (engine layout exists and no XOR mode) replaces the two `texture_layout(..).is_some_and(!xor)` checks: tiled-resource partial upload (`readable`, ~2045) and block-cut placement of title-filled textures (~3423).
  - Memory-report walk over committed levels (~2620): engine `slices`, `slice_size`, `first_tail_mip`, `alignment`, `mip[..mips]` (`texels` takes `WtlMip`).
- Still Rust in resource.rs: `title_texture` (`render_xor` for `crate::texback`; the engine does not address XOR) and tests. Elsewhere: `texture.rs` staging creation (~2365, `Staging.layout`), ~2612, `texture/ahead.rs:1043`.
- Test: `layout_engine::read_from_equals_the_rust_rule` now also asserts `ours.desc == WtlDesc::of(&plane0.desc)` (16,761 valid of 40,000 random descriptions; pass). No mutation run for this assertion. Cost not measured (`first_plane` boxes an 864-byte layout per call; `Texture::new` allocates its plane vectors).
- Commands (release, `--target-dir target/texture-nuke-native-build/cargo`, PATH = `target\texture-nuke-native-build\cargo\native` + `native\descriptor_integration` + `native\diag_trigger` + `G:\msys64\ucrt64\bin`; note: `target\texture-nuke-native-build\native\native\...` holds a stale 2026-12-09 DLL without `wombatvi_wtl_detile_check_v1`, which gives 0xC0000139):
  - `cargo test --release -p wombatvi-gpu --lib`: 518/0/62, exit 0.
  - `--features native-texture-scheduler,hybrid-preload`: 523/0/62, exit 0; clippy same features `--all-targets -D warnings`: exit 0.
  - Hardware (RTX 4070, `WOMBATVI_AGILITY_DIR=target\texture-nuke-native-20261209-152347156\target\release\D3D12`), `-- texture:: pool:: resource:: host::retire --ignored --test-threads=1`: 23/24, the 1 is the relay-flight test (needs its own settings, "relay NOT TESTED"); alone with `VICTORY_RELAY=2 VICTORY_RELAY_COPY=1`: PASS.
  - Logs: `target/texture-nuke-native-build/p03-registry-*-20261211.log`.
- Native code unchanged; ctest not rerun. No bundle built; not run in game. Nothing committed.
- Next: `Staging.layout` (texture.rs ~2365) reduced to its description, with the diagnostics reference walk and hybrid `cached_detile_plan` as the only Rust `Layout` users; then `ahead.rs:1043`.

## 2026-12-11 — P0.3 `Staging.layout` on the Fortran engine; Rust layout only on demand

- `crates/wombatvi-gpu/src/texture.rs`:
  - `Staging.layout` is now `Box<wtl::WtlLayout>` (engine plane 0 from `resource::native_layout` → `wtl::first_plane`, addressable or not); the `native_layout` OnceLock is gone (`Staging::native()` = layout when `pattern != PAT_NONE`).
  - Staging creation: one engine call replaces the Rust `Texture::new` + `wtl::layout(rust desc)` pair; XOR and MSAA refusals read the engine description.
  - `judgement`, `held_levels`, `movie_plane`, detile check/detile, `fill_plane`, log descriptions: engine layout.
  - The Rust `Layout` is made only on first use (`Staging::reference`, `OnceLock`, `cfg(any(hybrid-preload, diagnostics))`): the opt-in hybrid `cached_detile_plan` (`VICTORY_NATIVE_DETILE`/`WOMBATVI_NATIVE`) and a traced texture's reference walk. A normal production run makes no Rust layout for staging.
- `texture/registry.rs`: `WtlDesc::to_rust` (inverse of `of`) for that reference; `WtlDesc::of` now `cfg(test)`.
- `texture/wtl.rs`: `addressable_layout` deleted (no caller); `layout` and its `wombatvi_wtl_layout_v1` import `cfg(test)` (parity tests only).
- Test: `read_from_equals_the_rust_rule` also asserts `ours.desc.to_rust() == Some(plane0.desc)` (16,761 valid; pass).
- Results (same PATH/target dir as the entry above):
  - clippy `--all-targets -D warnings`: default, `native-texture-scheduler,hybrid-preload`, `native-texture-scheduler,hybrid-preload,diagnostics`: exit 0 each.
  - gpu lib default 518/0/62; scheduler+hybrid+diagnostics 578/0/62.
  - Hardware (RTX 4070, Agility 620): `texture:: pool:: resource:: host::retire --ignored --test-threads=1` 23/24 (relay-flight NOT TESTED without its settings; alone with `VICTORY_RELAY=2 VICTORY_RELAY_COPY=1`: PASS). `--features hybrid-preload,diagnostics survive_upload_and_sampling --ignored`: 2/2. `--features native-texture-scheduler,hybrid-preload` with `VICTORY_NATIVE_DETILE=1`, `texture:: --ignored`: 21/22 (the same relay test). Not shown that the plan executor ran in that run (no log line checked).
  - Logs: `target/texture-nuke-native-build/p03-staging-*.log`.
- Not measured (per-staging cost: one `first_plane` call instead of `Texture::new` + `wtl::layout`). Native code unchanged; ctest not rerun. No bundle; not run in game; nothing committed.
- Still Rust `Layout` in production source: `resource.rs` `title_texture` (`render_xor`, texback) and the on-demand reference above. (`texture/ahead.rs:1043` is in a `cfg(test)` hardware test: an independent reference, kept.)
- Next: `title_texture`/`render_xor` needs engine XOR addressing. Porting the Rust `configure_render_xor` to Fortran would be parity with the same addrlib derivation only; an independent XOR source (console capture or published vectors) is still missing (P0.2). Owner decision whether a parity-only port is acceptable.

## 2026-12-11 04:15 — Bundle for the 30 fps measurement (P1) and SKIN/PHONE check

- Bundle `target/texture-nuke-native-20261211-041513844` (56e88aa + uncommitted: P0.3 registry/alias guest layouts and `Staging.layout` on the engine). Same build command as 2026-12-10 16:52 (`-Diagnostics -CheckNumerics`, Agility 620); exit 0; log `target/texture-nuke-native-build/package-20261211-041513844.log`. Features `native-bc7,hybrid-preload,diagnostics,native-texture-scheduler`; native options FORTRAN_RAM, TEXTURE_SCHEDULER, FORTRAN_LAYOUT, DIAGNOSTICS ON.
  - `target\release\wombatvi.exe` 62378BE225D5341067159F43321E5B316176DD360E0FE4942B791EC94E2061B9; `wombatvi_descriptor_live.dll` 1D625B3AD2D0AED241E8C85864F42F05D57A69E01592042B0BA38E6062D31EF5; `wombatvi_diag.dll` 3C66E169… (unchanged).
  - `--help` 0; launcher `-Check -Resolution 1440 -Dlss balanced -Preload FRAN -PreloadCache FRAN -RamOffload FRAN -NoPrepare` 0 (DLSS balanced, frame generation False, RAM cache FRAN). Not run in game.
- Baseline to beat: owner 18:37 (bundle `-182642444`, warm): 25.6–28.1 fps, 35.6–39.1 ms/frame, ~18 ms preparing. 30 fps = 33.3 ms.
- Owner runs (warm cache; run A once first to warm if the shader cache is new): A default, B `VICTORY_TEXTURE_SCHEDULER=1`. Lines to read: `fps, … ms/frame (… preparing: copies …, textures …; … on the GPU …)`, `the card's clock per frame: … (the card about N% busy …), … the card idle behind us …`, `frame times: … median … p95 … p99`.
- Decision rule for P1: if "the card idle behind us" is a large part of the frame, CPU preparation is on the critical path → profile preparing (copies first). If the card is ~100% busy, CPU work will not raise fps.

## 2026-12-11 — P1: the 18:37 warm baseline is GPU-queue bound, not CPU-preparation bound

- New `scripts/Read-WombatFrameLog.ps1` (PowerShell 7, AGPL-3.0-only, read-only): parses the runtime's fps, card-clock and frame-time lines; median/p10/p90 after `-SkipSeconds` (default 60); optional `-Csv` (every window) and `-SummaryCsv`. Policy check passes (ctest `policy` 2/2).
- `pwsh -File scripts/Read-WombatFrameLog.ps1 -Log "<18:37 log>,<18:30 log>"` on the owner logs `%LOCALAPPDATA%\FoxhoundExperimental\victory\logs\wombatvi-20261209-183746-275-40828.log` (warm) and `-183009-837-` (cold), exit 0:
  - 18:37 warm (36 fps windows, 177 clock windows): fps median 26.5 (p10 20.5, p90 28.0), 37.6 ms/frame; CPU preparing 18.6 ms (copies 7.4, textures 0.7); copying back 5.0; **card busy 96%**, **card idle behind us 1.6 ms/frame**, thread waiting for the card 12.8 ms/frame; frame times median 40.4, p95 52.1, p99 58.0.
  - 18:30 cold: 3.5 fps, card busy 14%, idle behind us 21.2 ms — pipeline building, CPU bound (as recorded).
- Reading: in warm play the CPU preparation overlaps the card; the card has work of ours queued ~96% of the frame. Making CPU preparation faster alone is unlikely to reach 33.3 ms/frame. Corrects the 04:15 entry's expectation ("profile preparing, copies first").
- Caveat (not shown): "busy by this count" = work of ours queued, not GPU execution. A queue stalled on a fence wait would count as busy. Next measurement needed: GPU execution time per submission (timestamp queries) vs queued time, before choosing GPU-side work (upload/copy traffic, copy-back syncs, shader cost).
- `%APPDATA%\WOMBATVI\cassandra-gui.ini` (owner's CASSANDRA GUI): Compare script → `G:\fortran\WOMBATVI\scripts\Compare-Foxhound-WOMBATVI-LARP-V3.ps1`, WOMBATVI repo → `G:\fortran\WOMBATVI` (backup `.bak-20261211`). `CASSANDRA.ps1` exists nowhere searched; that GUI button stays unusable. `C:\New folder\CASSANDRA-W32-v2\CASSANDRA.exe` is a process memory monitor, not a report generator.

## 2026-12-11 — P1 diagnostic preflight: card's own stamps (`VICTORY_CARD_SPANS=1`) validated on hardware

- Existing diagnostic (diagnostics builds, `crates/wombatvi-gpu/src/host/spans.rs`): two timestamp-only lists around every drawing-queue submission; per frame line "the card's own stamps per frame: N submissions, working X ms, idle between them Y ms, the longest Z ms". Never run before (no log or checkpoint had it).
- New hardware test `host::spans::tests::card_spans_are_read_back_from_real_submissions` (`#[ignore]`, needs `VICTORY_CARD_SPANS=1`, own process): 552 real submissions through the host queue/fence; RTX 4070: 40 of 40 wrapped slots read back, ~3.1 µs per empty pair, longest 4.1 µs, 1,000,000 ticks/ms; `line()` resets the sums. Without the switch: refuses (FAIL by design, not a pass). clippy (scheduler, hybrid, diagnostics) `-D warnings` 0.
- `scripts/Read-WombatFrameLog.ps1` reads the stamps line too (synthetic log test, exit 0).
- Bundle `-20261211-041513844` already contains this diagnostic (test-only change; no rebuild).
- Owner runs (supersede the 04:15 commands; same settings, add `VICTORY_CARD_SPANS = '1'` to both): A default, B `VICTORY_TEXTURE_SCHEDULER=1`.
- Decision rule: card "working" ≈ ms/frame → real GPU work (next: `VICTORY_GPU_TIMING` per-command costs). "working" well below the queued-busy time with large "idle between them" → the card waits between our submissions (handoff latency of ~40 submissions/frame, synchronous waits): a stall in the submission path; next: batch submissions / remove synchronous waits, as a validated native replacement of that path.

## 2026-12-11 — P0.8 decision input: hybrid plan executor vs Fortran detile (measured; nothing removed)

- `layout_engine::detile_throughput` now also times the opt-in hybrid plan executor (`experimental-memory/native/preload.cpp`, C++ with AVX2 path; runs from Rust `Layout::detile_plan`), byte-checked equal to Fortran first (`hybrid-preload` feature).
- Release, 3 independent runs, median of 9 rounds each, GB/s (Rust walk / Fortran / hybrid plan):
  - RGBA8 2048² mode 9: 10.6–14.0 / 10.8–14.0 / 13.5–18.3; mode 10: 12.8–15.4 / 13.3–15.8 / 17.4–19.2
  - R8 2048² mode 9: 15.4–16.3 / 13.1–14.2 / 16.6–17.6; mode 10: 12.9–13.3 / 11.4–12.0 / 16.7–17.1
  - BC1 4096² mode 9: 18.0–21.4 / 19.9–20.8 / 21.8–22.5; mode 10: 22.8–23.2 / 21.1–22.6 / 22.9–23.5
  - BC3 4096² mode 9: 13.4–14.6 / 13.8–14.9 / 17.0–19.1; mode 10: 15.9–20.0 / 16.0–20.2 / 17.2–23.1
  - RGBA16F 1024² mode 9: 20.1–22.0 / 21.1–21.5 / 22.0–23.6; mode 10: 19.8–23.6 / 21.1–23.6 / 21.1–23.7
  - Byte-equal to Fortran on every shape. Synthetic, not gameplay. Logs `target/texture-nuke-native-build/detile-plan-bench-{1..3}-20261211.log`.
- Decision: do not retire the plan executor (fastest correct). Next (P0.2/P0.8): build its row/run lists from the Fortran engine instead of the Rust `Layout::detile_plan`, then make it the default detile with Fortran as the fallback; owner sign-off because it changes the default path.

## 2026-12-11 — P0.6 status and the owner run set for this bundle

- P0.6 items are coded; what is open is owner evidence: (1) scheduler A/B, (3) reading the backlog/publication-latency lines from a log, (4) RAM cache FRAN vs TILL. Item (2) (DirectStorage/write-watch trace, fallback-to-resident, stale completions) is the remaining agent work.
- Launcher `-Check` with `-RamOffload TILL -RamCacheGB 16 -RamBackend Fortran` on bundle `-20261211-041513844`: exit 0 ("Texture RAM cache TILL (cap 16 GiB, requested backend Fortran)", DLSS balanced, frame generation False). `VICTORY_RAM_STATS` (residency.rs) verified in source.
- Owner run set (warm cache, same scene): A default; B `VICTORY_TEXTURE_SCHEDULER=1`; C `-RamOffload TILL -RamCacheGB 16 -RamBackend Fortran` with `VICTORY_RAM_STATS=1`; all with `VICTORY_CARD_SPANS=1`. Then `scripts/Read-WombatFrameLog.ps1` on the three logs; search C for "texture RAM cache totals", all for "texture upload-ahead queue since the start" and "texture publication latency".

## 2026-12-11 05:20 — P0.6 RAM cache budget: staging and cache no longer counted twice (fix + bundle)

- Defect (source, `native/ram_budget.cpp`, v1): budget = min(cap, (min(AvailPhys, AvailPageFile) − 8 GiB)/2) − staging − io. The sample already lacks the live staging and the cache's own bytes, so when free memory (not the 16 GiB cap) binds, staging is charged twice and the cache shrinks its own budget as it fills. Binding only under memory pressure (< ~40 GiB free); on this 128 GB machine the cap usually binds. Not shown in a gameplay log.
- Fix: `wombatvi_texture_ram_budget_v2(now, cap, cached, staging, io, pressured)` adds `cached` and `staging` back to the sample before halving; the decision is the pure `wombatvi_texture_ram_budget_from_v1` (no system call); v1 = v2 with cached 0 (ABI kept). Rust `residency::texture_ram_budget(cap, cached, io)`; caller `dstorage_preload_cache.rs` passes `cache.stats()[0]` (charged bytes); `dstorage.rs` test updated.
- Tests (RTX 4070 machine; PATH = `target\texture-nuke-native-build\cargo\native` + `native\descriptor_integration` + `native\diag_trigger` + ucrt64):
  - `residency::ram_budget_tests::staging_and_the_cache_are_counted_once` (exact: cap binds 13 GiB; free binds 6 GiB; the old double count would give 3; saturation, pressure, no sample → 0): PASS.
  - `the_sample_adds_back_what_the_cache_holds` (v2, two forced samples, 4 GiB held → budget +2 GiB ± 256 MiB): PASS. Mutation (`cached * 0` in the add-back): caught ("budget rose 0 bytes"); source restored byte-identical, rebuilt, PASS. (A first mutation attempt did not compile under -Werror and a second run had an incomplete PATH, 0xC0000135: both discarded, not counted.)
  - gpu `residency` 4/4; hle `dstorage` 21/0/2 with `VICTORY_RAM_OFFLOAD=1`; clippy gpu+hle `-D warnings` 0 (default and scheduler/hybrid/diagnostics); native ctest 28/28.
- RAM-cache design facts verified (source): entries are keyed by BLAKE3 of the compressed source bytes + decoder flag + size (generation invalidation is inherent: changed bytes never hit an old entry); entries are CPU copies read by copy-out, never referenced by GPU work, so eviction needs no fence.
- Bundle `target/texture-nuke-native-20261211-052033206` (supersedes `-041513844` for owner runs): `wombatvi.exe` FCAEF8F904B0D866A1DC9A0451E362F92E71F3EE8F60C6380DEC138A09410921, `fox_bc7_entropy.dll` 1954F0E9D64928F94114062EB27623F8AFAC5A6AE6C10F8F299A3FF40363884D (exports `wombatvi_texture_ram_budget_v2`), descriptor DLL 1D625B3A… (unchanged); `--help` 0; `-Check` 0 with RAM TILL (16 GiB, Fortran) and RAM FRAN. Not run in game. Nothing committed.

## 2026-12-11 — P0.6 item 1: queue cost measured, scheduler module renamed
- `crates/wombatvi-gpu/src/texture/ahead.rs`: new `#[ignore]` benchmark `upload_queue_cost` (`cargo test --release -p wombatvi-gpu --lib -- --ignored --nocapture upload_queue_cost`, PATH must include `cargo\native\native\descriptor_integration`). C17 queue 8.7–9.2 ns vs replica of the replaced `VecDeque`s 5.6–5.8 ns per push+front+len+pop (5 runs). ~3 ns/job; synthetic.
- `texture/scheduler_shadow.rs` → `texture/scheduler.rs` (git mv); references updated. No behaviour change.
- Tests: gpu lib 525/0/63 (native-texture-scheduler,hybrid-preload), 518/0/63 (default); clippy -D warnings 0 both.
- Next: owner A/B `VICTORY_TEXTURE_SCHEDULER` 1 vs 0 (bundle -20261211-052033206 predates the rename only; behaviour identical). Then P0.6 item 2 (DirectStorage/write-watch trace, stale completions).

## 2026-12-11 — P0.6 item 1: scheduler logic Rust → C17
- New `native/upload_sched/upload_sched.{h,c}` + `upload_sched_check.c` (CMakeLists.txt, under WOMBATVI_TEXTURE_SCHEDULER, in fox_bc7_entropy.dll). Exports `wombatvi_usched_{note,plan,stats,reset}_v1`.
- `crates/wombatvi-gpu/src/texture/scheduler.rs` 428 → 101 lines: Demand/History/plan_arrays/ABI structs/4 tests removed. `ahead.rs` uses `scheduler::demand_noted()`.
- Results: ctest 29/29; mutation caught + restored (hash equal); hardware scheduler test PASS (1 native batch, exact readback); gpu lib 521/0/63 (scheduler+hybrid-preload); clippy 0 both feature sets.
- No bundle rebuilt yet: bundle -20261211-052033206 still has the Rust scheduler logic; the owner A/B of the C17 path needs a new bundle.
- Next: P0.6 item 2.

## 2026-12-11 — P0.8 retirement report (texture area)
- Audit of remaining production Rust with validated native replacements; report written into TEXTURE-NUKE.md P0.8 ("Retirement report").
- Nothing further removed: every remaining production user is blocked (XOR: title_texture, texback, HLE xg.rs), awaits an owner decision (hybrid plan default, BC7 native default), has no native replacement (BC6), or is tied to the Rust D3D12 host (job slab, Staging payload).
- Honest count: uncommitted crates/ diff +4,820/−1,017 lines (mostly tests and FFI wrappers); responsibilities moved, net Rust lines did not drop.
- Done after the report: native_1440p scanout size → Fortran engine (`wombatvi_gpu::texture_extent`); parity test PASS; app 1440p 3/3; clippy 0.
- Next: P0.6 item 2 (DirectStorage/write-watch trace, stale completions).

## 2026-12-11 — P0.8: native BC7 default; XOR/XG/texback layouts on the Fortran engine
- BC7: `crates/wombatvi-formats/src/bcpack_native.rs` `default_on("VICTORY_BC7_NATIVE")`; `scripts/Launch-WOMBATVI-Experimental.ps1` `-Backend` default TILL (BOM kept); README. formats 59/0/9 (+`native_bc7_is_the_default`); FRAN run PASS. compare-reference.ps1 does not build (stale, pre-existing; not fixed).
- Fortran `native/texture_layout/texture_layout.f90`: `tile` + C `wombatvi_wtl_tile_v1`; render XOR (`RX_BITS` from addrlib via Rust `RenderPipeConfig`) + `wombatvi_wtl_render_xor_{offset,detile,tile}_v1`; header updated.
- Rust: `texture/wtl.rs` `TitleLayout`, `TitleMip`, `TitlePlane`, `TitleTexture`, `title_texture` (re-exported from `wombatvi_gpu`); `resource::title_texture` and `texback.rs` on it; `wombatvi-hle/src/modules/xg.rs` fully on it; `resource::texture_layout` `#[cfg(test)]`.
- Evidence: render XOR = Rust for all offsets/both directions/refusals and = XCL golden digests; tile parity 15,212 tiled / 13,000 refused; 2 mutations caught, restored (hash equal); gpu 524/0/63, 521/0/63; hle 184/0/3; app 20/0; clippy workspace 0 (both feature sets).
- Remaining production Rust `Layout`: `Staging::reference` (hybrid `cached_detile_plan` + diagnostics walk) only.
- Not done: new bundle; owner gameplay with native BC7 default.

## 2026-12-11 — compare-reference repaired; hybrid plan lists prepared in Fortran (production not switched)
- Baseline kept untouched: bundle `target/texture-nuke-native-20261211-185447739` (exe F5120984…EE83D, fox_bc7_entropy 3FE05A02…682EC; bundled `-Check` exit 0, "BC7 native TILL").
- `crates/experimental-memory/tests/compare-reference.ps1`: `--cfg` quoting depends on PowerShell version (≥ 7.3 passes quotes natively). `tests/reference_fixtures.inc`: `decode_counted(..., false)` ×4; `expect_native` = `switch::default_on("VICTORY_BC7_NATIVE")`. `src/lib.rs` `native_bc7_requested` = `default_on` (matches production).
  - Results: PowerShell 7: TILL 14/0/2 ("BC7 native on"), FRAN 14/0/2 ("off"), unset 14/0/2 (native asserted). Windows PowerShell 5: TILL 14/0/2.
- Fortran `detile_plan` + C `wombatvi_wtl_detile_plan_v1` (`native/texture_layout/texture_layout.{f90,h}`); Rust `Layout::detile_lists` (formats, ungated reference); test-only wrapper `wtl::detile_plan_lists`.
  - Parity: 16,729 planned (513,669 runs) + 67,255 refused alike vs Rust. Executor on Fortran lists byte-equal to `wtl::detile` (2,981 subresources). Mutations (`− col0`, `tail_y`) caught, restored byte-identical.
  - Benchmark (5 runs, release, ignored test `detile_plan_list_cost`): Fortran 2.36–3.05 µs vs Rust 4.03–4.33 µs per plan.
  - Switch implications (owner decision, not done): cache key from engine fields (Rust key holds a `pattern` pointer) or cache in C++; no per-Staging Rust `Layout` on the hybrid path; two DLL calls per cache miss; rows=height/runs=width capacities; fallback unchanged (Fortran detile).
- Test fix: `copystat::own_tests::a_block_is_counted_while_it_lives` failed deterministically in release with `diagnostics` (also alone; file unchanged since fe6ca60): the unused 8 MiB `vec!` was optimised away, so nothing was counted. Wrapped in `std::hint::black_box`; now passes.
- Results (release): gpu lib 522/0/64 default; 581/0/65 native-texture-scheduler+hybrid-preload+diagnostics; hle (hybrid-preload) 184/0/3; formats 59/0/9 (features), 50/0/5 (default); native ctest 29/29; clippy -D warnings 0 (workspace, both feature sets; gpu with diagnostics).
- Not done: no new bundle; nothing run in game; production hybrid path still uses Rust `cached_detile_plan`.
- Next: owner decision on switching the hybrid plan to `wombatvi_wtl_detile_plan_v1` (then: engine-keyed cache, drop `Staging::reference` from the hybrid path, hardware hybrid sampling tests, bundle). Otherwise P0.6 item 2.
## 2026-12-11 19:48 — P0.8: production hybrid plans on the Fortran engine (opt-in)
- Production: `Staging` plans come from `crates/wombatvi-gpu/src/texture/plans.rs` (Fortran `wombatvi_wtl_detile_plan_v1` lists → C++ `fox_detile_*` executor). Field key `PlanKey` (pattern, element bytes, alignment, block w/h, mip width/height/pitch/tail_x/tail_y, slice base, row pitch); 256-entry FIFO; lock not held while making a plan. No Rust `Layout` on the staging path; `Layout::cached_detile_plan` (pointer key) deleted. Rust stays as reference (`detile`, `detile_lists`, `detile_plan`) and BC7 fallback. Switch unchanged: `VICTORY_NATIVE_DETILE` / launcher `-NativeDetile TILL` (default FRAN).
- Fortran `detile_plan` hardened against layouts not from the engine (element size, pattern, alignment, negative/huge extents, base > 2^62). New `fox_detile_bytes_v1` (executor plan memory).
- Tests (release): new `hybrid_plans` group 6/6 (key coverage 41,723/6,277; key refusals 16,775/86,760; ABI boundaries; 4,616 subresources = Rust walk; sharing/bound; 16-thread concurrency); parity 16,729/67,255 and executor 2,981 unchanged. Mutations: `tail_y` out of key, Fortran overflow guard removed — both caught, restored byte-identical. Hardware: sampling 2/2 on production plans; texture group with `VICTORY_NATIVE_DETILE=1` 24/25, relay PASS alone with `VICTORY_RELAY=2 VICTORY_RELAY_COPY=1` (both switch states). gpu 522/0/64, 587/0/66; formats 59/0/9, 50/0/5; hle 184/0/3; experimental-memory 7/0/0; ctest 29/29; clippy 0.
- Benchmark (synthetic, 2 runs): executor vs direct Fortran detile 0.97–1.41× on large mip 0, 2.1–3.9× on small mip chains; Fortran detile fixed cost ~610 ns/call vs executor 4 ns; miss 2.6–16 µs per texture, hit 0.05 µs; 5–18 KiB per plan. Executor kept.
- Bundle `target/texture-nuke-native-20261211-194824352` (exe 21F97C084E3A7A4247B149A29666A59691401007359C0A9D871A3F612085E21D; log `target/texture-nuke-native-build/package-20261211-194824352.log`); `-Check` 0. Baseline `-20261211-185447739` unchanged (exe F5120984…EE83D). Not run in game.
- Manual A/B (owner): `pwsh -File target\texture-nuke-native-20261211-194824352\Launch-WOMBATVI-Experimental.ps1` vs the same with `-NativeDetile TILL`; warm cache, same scene; check visuals and the log lines "hybrid detile plans (Fortran lists)" and "Native texture detile TILL".
- Next: owner gameplay evidence → decide default-on; optional Fortran detile fixed-cost reduction; P0.6 item 2.- Headless bundle check (2026-12-11, no game launch): bundle DLLs byte-identical to the tested build DLLs; exe imports only the 3 bundled DLLs + Windows/VC++ runtime; with PATH = bundle `target\release` + Windows only: gpu lib (hybrid) 532/0/65, hardware sampling 2/2, relay PASS (`VICTORY_RELAY=2 VICTORY_RELAY_COPY=1`), texture hardware group with `VICTORY_NATIVE_DETILE=1` 12/13: `a_host_copy_that_cannot_be_made_leaves_no_piece_and_nothing_behind` fails in the group only (marked "run alone (process-wide counts)"); alone PASS 4/4 (bundle/build DLLs × switch on/off). `wombatvi.exe --help` exit 0; launcher `-Check` 0 (both `-NativeDetile` states).