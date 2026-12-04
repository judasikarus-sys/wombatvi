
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