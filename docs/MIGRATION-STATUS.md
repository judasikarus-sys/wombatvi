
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
