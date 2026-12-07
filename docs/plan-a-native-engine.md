# WOMBATVI Plan A architecture and dependency audit

Audited clean source revision `b4cf8ba633206377d18405f4cdbd709b642b639b`. The Cargo workspace builds the Windows host and its Rust reference paths. The optional `experimental-memory` crate is a separate AGPL workspace pulled in by Cargo features. The experimental PowerShell packager builds its GNU DLL, stages compiler runtime dependencies, and packages the MSVC Rust executable with a signed side-by-side Agility runtime. Cargo build scripts export the Agility configuration on the executable and fingerprint the shader translator for cache invalidation.

| Technology | Owner and dependency | Preservation and validation |
| --- | --- | --- |
| BC7 entropy and reconstruction | `memory.c`, `bc7_entropy.cpp`, `bc7_blocks.cpp`, Rust `victory-formats` BCPack | Keep the existing DLL name and exports, runtime CPU dispatch, and Rust decoding and differential samples. |
| AVX2 endpoints and Fortran analytics | `resources.cpp`, `cache_analytics.f90`, `bc7_check.c` | Keep the standalone numerical comparator. The experimental runtime links the BC7 block kernels separately. |
| Detiling | `preload.cpp` and `experimental-memory/src/preload.rs` own versioned opaque handles. Rust `victory-formats/src/texture.rs` computes copy runs. | Keep plan bounds checks, metadata budgets, Rust fallback and D3D12 readback tests. |
| RAM and cache kernels | `texture_ram.f90`, `preload.cpp`, `texture_ram_keys.asm`, `resource_admin.asm`, `preload_cache.cpp` | Keep the optional Fortran cache and C++ reference. The key comparator is a separate benchmark variant. The resource assembly is part of the packaged DLL. The archived Fortran resource implementation is retained for provenance. |
| DirectStorage | `victory-hle/src/modules/dstorage.rs` and preload/cache modules feed Rust GPU staging | Keep priority lanes, admission, status ordering, zlib and BCPack fallback, cache keys and positional reads. |
| Resource ownership and submission | `victory-gpu` resource, pool, residency, upload, texture/ahead, host, descriptor and queue modules | Rust owns D3D12 resources, fences, descriptor provenance and submission ordering. Retain replay and readback checks. |
| Presentation and DLSS | `victory-gpu/src/streamline.rs` and its ABI modules intercept presentation and manage Streamline resource tags and retirement | Keep queue and swap-chain integration and preserve existing optional SDK loading. Isolate the independent DXR test from presentation. |
| Pipelines, shader translation and guest loading | `victory-pipeline`, `victory-shader`, `victory-gpu` pipeline and shader cache, `victory-pe`, `victory-loader`, `victory-hle` | Preserve cache keys, shader differential tests, loader fixtures, guest state and HLE semantics. |

No files were selected for removal. Existing Cargo CI, standalone kernel checks and replay fixtures remain the reference validation graph. See [Plan E](plan-e-native-engine.md) for the existing detile migration and tuning results.

## Migration order

Start at resource allocation and retirement. Measure reservation, recycling and fence pressure, then compare a small native lifetime component against Rust across completion, reuse, stale generations and failure cases. Move texture and buffer preparation next, then residency, transfers, descriptors, recording and submission, pipelines, shader translation, and finally loading and HLE. Preserve caller ownership of GPU objects across initial ABI boundaries. Use versioned C entry points, opaque handles, fixed-width fields, explicit failures, and ownership and threading contracts. Require differential testing and equivalent workloads before replacing a reference implementation.

## DXR validation boundary

First prove an independent triangle hit and miss with readback. The standalone work should cover adapter capability, BLAS and TLAS build and update, a shader table, ray generation, closest hit and miss, and timestamps from the submitting queue. Keep input, scratch, shader table and acceleration structure resources alive through that queue's fence. The guest continues on its existing compute implementation until scene validation and guest equivalence are established.

The existing ray path translates compute traversal and emulates the guest's per-node intersection instruction in DXIL, with a Rust intersection reference. The codebase documents console-format prebuilt BVHs and dynamic builder shaders. DXR consumes geometry and uses driver-owned acceleration structures. A guest mapping needs provenance for static and dynamic geometry, instance transforms and masks, ordering and update semantics, and equivalence against the guest intersection path. See [the existing ray tracing notes](fork-ray-tracing.md).

The post-scene source review identified three boundaries for guest integration.

- `victory-shader/src/emit/intersect.rs` lowers both guest BVH instructions inline. Its reference in `victory-shader/src/bvh.rs` exposes node addresses, packed child ordering and the guest triangle outputs. A whole-ray DXR dispatch does not expose those per-node results, so this instruction path still needs the software implementation.
- `victory-gpu/src/pipeline.rs` gates the compute builder as a group and suppresses dependent stages after incomplete builds. Any native acceleration structure path needs a geometry feed and equivalent update and visibility guarantees before the guest can consume its output.
- The replay command-list table lists the DXR methods among unsupported recording calls. Guest DXR integration needs an explicit capture and replay design so current differential tests can verify it.

## Licensing

The root [GPLv3 text](../LICENSE), [experimental AGPLv3 text](../crates/experimental-memory/license), source notices and [third-party notices](../THIRD_PARTY_NOTICES.md) remain in place. GPLv3 Section 13 and AGPLv3 Section 13 permit linking or combining the covered works and conveying the resulting work. Each covered portion retains its license. The AGPLv3 remote-network interaction requirements apply to the combination as specified in Section 13, including the corresponding-source scope described there. Preserve upstream attribution and both license texts when packaging. SDK redistributables retain their own terms.

## Build and runtime switches

With GNU UCRT64 and Ninja on PATH, configure the C++20 native library and optional standalone checks from the repository root.

```powershell
cmake -S . -B target/plan-a-native -G Ninja `
    -DCMAKE_C_COMPILER=gcc -DCMAKE_CXX_COMPILER=g++ -DCMAKE_ASM_COMPILER=gcc `
    -DCMAKE_Fortran_COMPILER=gfortran -DWOMBATVI_FORTRAN_RAM=ON `
    -DWOMBATVI_NUMERICAL_CHECK=ON -DWOMBATVI_DXR_PROBE=ON
cmake --build target/plan-a-native
$env:WOMBATVI_DXR = 'TILL'
ctest --test-dir target/plan-a-native --output-on-failure
```

CMake 3.20 and Ninja 1.10.2 were used on the target host. The DXR scene needs DXC on PATH or an explicit `-DWOMBATVI_DXC=<path-to-dxc.exe>`. The optional targets default to off. The normal native output is `fox_bc7_entropy.dll`, which can be used with the existing Cargo features and versioned C ABI. The inherited packaging script remains the path for staging runtime dependencies and the Agility SDK with the Rust executable.

| Environment variable | Effect |
| --- | --- |
| `WOMBATVI_NATIVE=TILL/FRAN` | Selects native detiling in a hybrid-preload build. Falls back to `VICTORY_NATIVE_DETILE` when unset. |
| `WOMBATVI_RAM_OFFLOAD=TILL/FRAN` | Selects the existing RAM texture cache in a hybrid-preload build. Falls back to `VICTORY_RAM_OFFLOAD` when unset. |
| `WOMBATVI_RAM_CACHE_GB=16` | Requests up to 16 GiB. Falls back to `VICTORY_RAM_CACHE_GB` when unset and defaults to 16 GiB. The inherited dynamic budget still applies. |
| `WOMBATVI_DXR=TILL/FRAN` | Enables or skips the standalone DXR scene. Unset, `FRAN`, and unsupported hardware produce a CTest skip; any other value fails the probe (rejected). Guest rendering continues through the inherited path. |

## Validation and measurements

The [Excel 2007-compatible workbook](benchmarks/wombatvi-plan-a-baseline.xlsx) contains 300 fresh RAM-cache measurements from the clean baseline revision. It compares C++ reference, Fortran and assembly-assisted Fortran across five buffer sizes, two worker counts and two hit ratios, with five independent repetitions per combination. To rerun the CPU benchmark, use `scripts/bench-texture-ram.ps1 -OutputDir target/plan-a-baseline`. The workbook records the raw samples, medians, variation in mixed-operation latency, build flags and SHA-256 hashes. These measurements cover the synthetic RAM-cache workload.

The RTX 4070 reported DXR tier 1.1 through the Windows system D3D12 runtime. Five independent scene runs verified hit/miss readback before a TLAS update and miss/hit after moving the instance. Median GPU times were 116.736 microseconds for the two initial builds, 12.288 for the first trace, and 17.408 for the update plus second trace. These are standalone scene timings. The existing guest executable uses its own Agility SDK setup. Capability is queried through Options5. [Microsoft D3D12 capability documentation](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/ns-d3d12-d3d12_feature_data_d3d12_options5)

Both CMake DLL configurations built. The optional numerical CTest and enabled DXR CTest passed. With the Fortran-enabled DLL and the native detile switch on, the Rust formats suite passed 45 tests, with seven fixture or benchmark tests ignored. The HLE RAM-cache test passed against the Fortran backend, covering concurrent writes, capacity enforcement and eviction. The application also passed Cargo check with native BC7 and hybrid preload enabled. Resource allocation and retirement measurements, subsequent Rust host migrations, and guest DXR equivalence remain open.
