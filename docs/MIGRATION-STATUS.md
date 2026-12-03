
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
