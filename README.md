# WOMBATVI

### Native-first Xbox Series compatibility research for Windows x64

**C++ · C · Fortran · AMD64 Assembly · Direct3D 12 · NVIDIA RTX**

WOMBATVI is an experimental, open-source compatibility layer derived from FOXHOUNDC, Foxhound and VIctory, designed to execute supported Xbox Series titles natively on Windows using legally obtained, user-supplied files.

The project focuses on native resource processing, efficient memory management, hardware acceleration and a gradual migration towards a C++-first architecture.

WOMBATVI inherits existing compatibility technology rather than rebuilding the entire platform from scratch.

> **Development status: Experimental.** WOMBATVI is undergoing architectural migration. Hardware ray tracing, complete rendering correctness and stable performance remain development objectives.

## Project philosophy

The project selects programming languages according to their technical suitability and measured performance.

- C++ for native resource management, graphics infrastructure and performance-critical execution.
- C for low-level interfaces and compact native routines.
- Fortran for numerical processing and experimental memory management.
- AMD64 assembly for targeted, measurable CPU optimisations.
- HLSL for GPU-side processing.
- Rust for inherited compatibility infrastructure during the architectural transition.

No implementation is considered faster solely because of its programming language. Optimisations must demonstrate measurable improvements without compromising correctness.

## Architecture

| Subsystem | Implementation | Status |
|---|---|---|
| Compatibility infrastructure | Rust / C++ | Inherited, migration planned |
| BC7 entropy decoding | C/C++ | Inherited experimental backend |
| BC7 endpoint reconstruction | C++ / AVX2 | Native kernel available |
| Texture detiling | C++ / AVX2 | Implemented |
| Dynamic RAM texture cache | Fortran / C++ | Experimental |
| Numerical analytics | Fortran / C++ | Implemented |
| Resource administration | AMD64 assembly | Implemented |
| Graphics backend | Direct3D 12 | Inherited |
| Shader translation | Rust / future C++ | Migration planned |
| GPU residency management | C++ / D3D12 | Under development |
| Hardware ray tracing | DXR / HLSL | Planned |
| DLSS Super Resolution | NVIDIA Streamline | Inherited integration |
| Frame Generation | NVIDIA Streamline | Inherited integration |
| Build infrastructure | Cargo / native compilers | CMake migration planned |

## Native engine

WOMBATVI incorporates experimental native components developed within FOXHOUNDC.

### BC7 resource processing

- Native C/C++ BC7 decoding.
- Endpoint reconstruction using scalar and AVX2 implementations.
- Reference decoder retained for differential correctness testing.
- Optional native acceleration with fallback behaviour.
- Resource processing instrumentation.

### Texture processing

- Reusable native detiling plans.
- Runtime AVX2 capability detection.
- Optimised fixed-width texture transfers.
- Reduced repeated layout calculations.
- Existing Direct3D 12 upload infrastructure.

### Dynamic RAM engine

The experimental RAM engine uses available system memory to cache eligible decoded texture resources.

Features include:

- Configurable capacity up to 16 GiB.
- Fortran-based cache implementation.
- C++ reference backend.
- Hash-based resource identification.
- Least-recently-used eviction.
- Optional adaptive replacement policy.
- Dynamic memory budget calculations.
- Allocation safeguards and pressure detection.
- Cache statistics and diagnostic reporting.
- Experimental AMD64 key-comparison acceleration.

System RAM is not treated as a direct replacement for dedicated GPU memory. Resource transfers, PCIe bandwidth, synchronization and GPU residency remain important constraints.

## NVIDIA RTX development

WOMBATVI is primarily developed and tested against NVIDIA RTX hardware.

The inherited graphics infrastructure includes NVIDIA Streamline integration for:

- DLSS Super Resolution.
- DLAA.
- DLSS Frame Generation on supported GPUs.
- NVIDIA Reflex where supported.
- Swap-chain presentation integration.

### Hardware ray tracing

Hardware-accelerated ray tracing is a major development objective for WOMBATVI.

The proposed implementation will investigate:

- DirectX Raytracing capability detection.
- Bottom-level acceleration structures (BLAS).
- Top-level acceleration structures (TLAS).
- Acceleration structure creation, updates and residency.
- Guest BVH representation and translation.
- Ray-generation, intersection, hit and miss shaders.
- Shader binding tables.
- GPU-side acceleration structure processing.
- Ray-traced lighting, shadows and reflections.
- GPU timestamp instrumentation.
- Resource lifetime and fence synchronization.

**Hardware ray tracing is not currently considered a working WOMBATVI feature.**

The inherited renderer disables the title's original ray-tracing workload by default and uses approximations for indirect lighting and reflections.

Experimental DXR implementations must pass standalone validation before integration into the compatibility renderer.

## Development hardware

The primary WOMBATVI development environment is:

| Component | Specification |
|---|---|
| CPU | Intel Core i7-14700KF |
| GPU | NVIDIA GeForce RTX 4070 12 GB |
| System RAM | 128 GB |
| Storage | NVMe SSD |
| Operating system | Windows 10 IoT Enterprise LTSC, build 19044 |
| Architecture | AMD64 / x86-64 |
| SIMD | AVX2 |
| Graphics API | Direct3D 12 / Agility SDK |
| Native toolchain | GNU C++, GNU C and GNU Fortran |

This configuration represents the development platform, not a universal minimum hardware requirement.

## Build requirements

The inherited build currently requires:

- Git.
- Rust and Cargo.
- Visual Studio C++ Build Tools.
- Windows SDK.
- GNU C/C++ toolchain.
- GNU Fortran.
- Direct3D 12 Agility SDK where required.

CMake and Ninja are intended to become the foundation of the future native engine.

The Rust toolchain remains necessary until the relevant inherited components have been migrated and validated.

### Experimental build

The inherited experimental build script is currently located at:

```powershell
.\scripts\build-wombatvi-experimental.ps1
```

Example:

```powershell
.\scripts\build-wombatvi-experimental.ps1 `
    -AgilityDir 'D:\SDK\D3D12' `
    -FortranRam `
    -CheckNumerics `
    -BuildDir 'target/wombatvi-build' `
    -BundleDir 'target/wombatvi-package'
```

Adjust the Agility SDK path to match your installation.

The executable is `wombatvi.exe` (`cargo build --release -p wombatvi`), built from `apps/wombatvi` and the `crates/wombatvi-*` crates. Some inherited internal identifiers remain where changing them would change behaviour or invalidate caches (see docs/MIGRATION-STATUS.md, WOMBATVI.REBRAND).

## Runtime configuration

`WOMBATVI_<NAME>` is the canonical name of every switch; the inherited `VICTORY_<NAME>` stays accepted. When both are set, `WOMBATVI_<NAME>` wins. Values are unchanged (`TILL`/`FRAN`/`FRÅN`, `1`/`0` and the legacy booleans keep their meaning), and the shader cache's key does not depend on which name was used.

Runtime folders: `%LOCALAPPDATA%\WOMBATVI` (caches, saves, logs, mods), `%LOCALAPPDATA%\WOMBATVI-Launcher` (launcher settings) and `%LOCALAPPDATA%\WOMBATVI-Experimental` (the experimental launcher). While only the legacy `victory`, `foxhound` or `FoxhoundExperimental` folder exists, it stays in use; nothing is moved or overwritten.

NVMe texture offloading has no runtime backend; its former `VICTORY_NVME_OFFLOAD` setting was removed from the launchers.

| Environment variable | Purpose |
|---|---|
| `VICTORY_BC7_NATIVE` | Native BC7 decoder (on unless `FRAN`) |
| `VICTORY_NATIVE_DETILE` | Native texture detiling |
| `VICTORY_RAM_OFFLOAD` | Dynamic RAM texture cache |
| `VICTORY_RAM_CACHE_GB` | Configured cache capacity |
| `VICTORY_RAM_BACKEND` | REFERENCE or FORTRAN |
| `VICTORY_RAM_STATS` | RAM engine diagnostics |
| `VICTORY_HYBRID_PRELOAD` | Experimental hybrid preloading |
| `VICTORY_PRELOAD_CACHE` | Experimental persistent BC7 cache |
| `VICTORY_DSTORAGE_WORKERS` | DirectStorage worker count |
| `VICTORY_STREAMLINE_PRESENT` | Streamline presentation hook |
| `VICTORY_DLSS_MODE` | DLSS operating mode |
| `VICTORY_STREAMLINE_DIR` | External Streamline SDK location |

### On/off switches (WOMBAT.BOOL)

WOMBATVI's on/off switches use `TILL` (on) and `FRAN` (off; `FRÅN` is accepted too). Case and surrounding spaces are ignored. They are `VICTORY_BC7_NATIVE`, `VICTORY_BC7_COMPARE`, `VICTORY_HYBRID_PRELOAD`, `VICTORY_PRELOAD_CACHE`, `VICTORY_NATIVE_DETILE`/`WOMBATVI_NATIVE`, `VICTORY_RAM_OFFLOAD`/`WOMBATVI_RAM_OFFLOAD`, `VICTORY_RAM_STATS`, `VICTORY_NATIVE_RESIDENCY`, `VICTORY_TEXTURE_SCHEDULER`, `VICTORY_TEXTURE_DIRECT_WATCHED`, `VICTORY_TEXTURE_REFRESH_PROFILE`, `VICTORY_GUEST_MAP`, `VICTORY_ALIAS_PLAN` (on unless `FRAN`) and `WOMBATVI_DXR`.

- On: `TILL`. Off: `FRAN` or `FRÅN`. Unset or empty: the switch's default.
- Legacy values still work but are not for new configurations: `1`/`0`, `on`/`off`, `true`/`false`, `yes`/`no`.
- Any other value is rejected: it is reported once (on the console and in the log) and the switch keeps its default.

The same rules are implemented in `wombatvi_formats::switch` (Rust), `native/common/wombat_switch.h` (C/C++) and `scripts/WombatSwitch.ps1` (PowerShell). The launchers write `TILL`/`FRAN` for these switches.

Since WOMBAT.BOOL.2 the inherited upstream `VICTORY_*` on/off switches are read by the same parser, so `FRAN`/`FRÅN` never turn one on and their documented `1`/`0` values keep their meaning. The launchers still write `1`/`0` for them. Fallback behaviour:

- A rejected value leaves the switch at its default: off for most switches, on for those that are on unless turned off. Upstream, any value other than `0` (`2`, `x`, `FRAN`) turned many of these on. Such a value is now reported and has no effect.
- Values are trimmed, so ` 0` is off (upstream read it as on).
- A switch that upstream turned on merely by being set (for example `VICTORY_D3D12_DEBUG`, `VICTORY_GPU_TIMING`, `VICTORY_CAPTURE_WORLD`) now needs an on value.
- `VICTORY_ROOT_SRV_DIRECT`: `TILL` (legacy `1`) selects root descriptors. `FRAN` keeps the bounded default; upstream, any set value selected root descriptors.
- Multistate and numeric settings keep their own values and are never rejected. Examples: `VICTORY_STALE_TEXTURES`, `VICTORY_LATE_WAIT`, `VICTORY_PAGE_WRITES`, `VICTORY_DEPTH_TWINS=stencil`, `VICTORY_D3D12_DRED=light`, `VICTORY_WALLS_TRACE=2`, `VICTORY_RELAY=2`, `VICTORY_GUARD_REST=<µs>`, `VICTORY_HDR_INFO=<a,b,c>`, `VICTORY_FG_RECT`. `TILL`/`FRAN` stand for their `1`/`0` arms there. Purely numeric or text settings (`VICTORY_TEXTURE_BUDGET_MB`, `VICTORY_REPLAY_STEPS`, `VICTORY_REPLAY_VENDOR`, `VICTORY_HELPER_PRIORITY`, ...) are unchanged.

Compatibility with older builds, checked from source at commits f0d17fe, a97f785 and 82a7d07: those builds read the launcher-written WOMBATVI switches as on only for `TILL` (82a7d07 also for `1`/`on`/`true`/`yes`), and as off for everything else. `TILL`/`FRAN` therefore mean the same to them. Legacy `1` does not turn these switches on before 82a7d07, so use `TILL`.

## NVIDIA Streamline setup

NVIDIA Streamline is an external dependency and is not redistributed with this project.

Download the SDK directly from NVIDIA:

https://github.com/NVIDIA-RTX/Streamline/releases

Extract it outside the repository and configure the path to its `bin\x64` directory.

```powershell
$env:VICTORY_STREAMLINE_DIR = 'D:\SDK\Streamline\bin\x64'
```

DLSS and Frame Generation availability depend on the GPU, driver, SDK and runtime configuration.

## Performance and benchmarks

WOMBATVI does not publish inherited FOXHOUNDC or Foxhound benchmark figures as its own performance results.

A new benchmark programme will establish measurements against the current source revision and native architecture.

### Benchmark categories

| Category | Measurements |
|---|---|
| BC7 decoding | Reference versus native throughput |
| Endpoint reconstruction | Scalar versus AVX2 |
| Texture detiling | Reference versus native |
| RAM engine | C++ versus Fortran versus assembly-assisted |
| Memory transfers | CPU throughput and GPU upload latency |
| Shader processing | Cold and warm translation |
| Graphics submission | CPU preparation and submission cost |
| GPU execution | GPU timestamps and execution latency |
| Ray tracing | BLAS, TLAS and ray-dispatch costs |
| Gameplay | Frame times, stalls and memory consumption |
| Correctness | Byte comparisons and rendering validation |

Benchmark reports should include:

- Exact Git revision.
- Compiler versions and optimisation flags.
- Hardware and operating system configuration.
- SHA-256 hashes of tested binaries.
- At least five repetitions where practical.
- Raw measurements.
- Mean, median and standard deviation.
- Matched reference and experimental configurations.
- Correctness validation results.

Consolidated performance reports are intended to be published in Excel 2007-compatible `.xlsx` format alongside raw CSV measurements.

No performance claims are made without supporting measurements.

## Development roadmap

### Phase A — Foundation

- [x] Audit inherited source and dependencies.
- [x] Consolidate redundant files.
- [x] Preserve native FOXHOUNDC implementations.
- [x] Generate fresh baseline benchmarks.
- [x] Introduce CMake-based native engine infrastructure.
- [x] Establish functional CMake/Ninja and Cargo integration.
- [x] Implement native DLL packaging and binary verification.
- [ ] Establish fully reproducible release builds.

### Phase B — Native resource engine

- [x] Integrate proven SIMD kernels where beneficial.
- [x] Implement native C/C++ BC7 decoding.
- [x] Implement native C++ BC7 workspace management.
- [x] Implement AVX2 endpoint reconstruction.
- [x] Implement native texture detiling.
- [x] Expand dynamic memory management.
- [x] Implement adaptive 16 GiB RAM-cache budgeting.
- [x] Implement experimental C++ and Fortran RAM-cache backends.
- [x] Implement native Windows memory availability sampling.
- [x] Achieve 30.1% higher native BC7 decoding throughput.
- [x] Reproduce the native BC7 throughput advantage at 29.9%.
- [x] Complete 10/10 PLÅN J.1 BC7 regression benchmark runs.
- [x] Validate DirectStorage configuration with 20 workers.
- [ ] Consolidate remaining C/C++ resource processing.
- [ ] Further improve CPU memory transfer efficiency.
- [ ] Optimise parallel cache architecture.
- [ ] Reduce resource preparation and submission overhead.
- [ ] Improve effective RAM-cache utilisation.
- [ ] Integrate dedicated NVMe cold-cache offloading.
- [ ] Achieve 40% higher native BC7 decoding throughput.

### Phase C — Graphics infrastructure

- [x] Begin migration of selected graphics subsystems to C++.
- [x] Implement native texture admission calculations (PLÅN J.1).
- [x] Integrate native admission into the compatibility host.
- [x] Implement experimental native residency backend switching.
- [x] Investigate inherited system-memory texture allocation.
- [x] Investigate inherited texture promotion infrastructure.
- [x] Identify unnecessary mip-level memory allocations.
- [x] Identify inherited on-demand tiled texture infrastructure.
- [x] Execute 4K DLSS Quality stress testing.
- [x] Identify texture admission and VRAM pressure problems.
- [ ] Complete native/reference residency differential validation.
- [ ] Validate on-demand mip allocation (PLÅN J.2).
- [ ] Develop native descriptor management.
- [ ] Improve graphics and copy queue scheduling.
- [ ] Implement enhanced fence-safe resource residency.
- [ ] Implement adaptive DLSS memory headroom.
- [ ] Implement native texture coherence management.
- [ ] Improve guest memory alias tracking and invalidation.
- [ ] Reduce redundant texture uploads.
- [ ] Eliminate texture flickering and stale texture contents.
- [ ] Eliminate DLSS out-of-VRAM failures.
- [ ] Coordinate VRAM, system RAM and NVMe resource management.
- [ ] Validate rendering against inherited reference implementations.
- [ ] Remove redundant Rust implementations after native validation.

### Phase D — RTX and DXR

- [x] Implement standalone DXR capability tests.
- [x] Validate hardware DXR support on the NVIDIA RTX 4070.
- [x] Render a native ray-traced test scene.
- [x] Implement standalone BLAS and TLAS creation.
- [x] Validate acceleration structure updates.
- [x] Validate hardware ray dispatch.
- [x] Validate hit and miss shader execution.
- [x] Validate GPU readback results.
- [x] Implement GPU timestamp instrumentation.
- [x] Measure standalone ray-tracing performance.
- [ ] Implement integrated acceleration structure management.
- [ ] Investigate guest BVH representation and translation.
- [ ] Develop native ray-tracing shader translation.
- [ ] Implement acceleration structure residency and reuse.
- [ ] Integrate experimental hardware ray tracing into the compatibility renderer.
- [ ] Validate lighting, shadows and reflections.
- [ ] Measure integrated gameplay ray-tracing performance.

### Phase E — Stabilisation

- [x] Establish synthetic native/reference performance benchmarks.
- [x] Establish repeatable headless benchmark procedures.
- [x] Validate native BC7 regression benchmarks.
- [x] Compile and validate the experimental compatibility host.
- [x] Establish SHA-256 binary verification.
- [x] Establish GPU and system memory diagnostic reporting.
- [x] Establish experimental 1440p and 4K gameplay testing.
- [x] Investigate initial driver and runtime compatibility issues.
- [x] Establish experimental release packaging infrastructure.
- [ ] Resolve outstanding shader translation failures.
- [ ] Validate complete texture and geometry correctness.
- [ ] Resolve texture streaming and residency problems.
- [ ] Resolve DLSS memory exhaustion under sustained GPU pressure.
- [ ] Expand driver and hardware compatibility testing.
- [ ] Complete reproducible native/reference gameplay comparisons.
- [ ] Validate sustained performance and memory stability.
- [ ] Achieve 40% higher sustained gameplay performance.
- [ ] Publish consolidated benchmark reports and raw measurements.
- [ ] Prepare documented public release packages.
## Known limitations

WOMBATVI inherits limitations from its predecessor projects.

These may include:

- Incomplete shader translation.
- Texture and material rendering defects.
- Incorrect or missing geometry.
- Pipeline compilation stutter.
- CPU submission bottlenecks.
- High system and graphics memory consumption.
- Driver-dependent behaviour.
- Experimental frame-rate modifications.
- Incomplete lighting and reflections.
- Unsupported hardware ray-tracing operations.
- Runtime and validator compatibility issues.

A successful launch is not equivalent to complete compatibility.

Rendering correctness takes priority over artificial performance improvements caused by skipped or missing workloads.

## Source code and asset policy

This repository contains compatibility-layer source code only.

It does not distribute:

- Commercial game files.
- Original game source code.
- Proprietary game shaders or textures.
- Audio assets.
- Encryption keys.
- Commercial executable images.
- NVIDIA proprietary SDK binaries without redistribution permission.

Users must supply their own legally obtained files.

Requests for commercial game files or unauthorised downloads are outside the scope of this project.

See [docs/asset-policy.md](docs/asset-policy.md) for the inherited asset policy.

## Licensing

### GNU GPLv3 and GNU AGPLv3

WOMBATVI is derived from software originally distributed under the GNU General Public License version 3 or later.

Inherited Foxhound and VIctory source code retains its applicable GPL-3.0-or-later licensing, copyright notices and attribution.

Independently authored experimental components designated as AGPL-3.0-only retain their applicable GNU Affero General Public License version 3 licensing.

### Section 13 — GPLv3 and AGPLv3 interoperability

Section 13 of GNU GPLv3 expressly permits linking or combining GPLv3-covered works with works licensed under GNU AGPLv3 and conveying the resulting combined work.

Section 13 of GNU AGPLv3 provides corresponding permission for combining AGPLv3-covered works with GPLv3-covered works.

The respective licensing terms remain applicable to the covered components. The AGPLv3 requirements concerning remote network interaction apply to the combination as specified by the licenses.

WOMBATVI preserves the distinction between inherited GPL-covered source and independently authored AGPL-covered components.

This does not constitute blanket relicensing of inherited source code, removal of upstream copyright notices or permission to disregard other applicable licensing obligations.

Official GNU license references:

- [GNU GPLv3 — Section 13](https://www.gnu.org/licenses/gpl-3.0.html#section13)
- [GNU AGPLv3 — Section 13](https://www.gnu.org/licenses/agpl-3.0.html#section13)
- [GNU Licensing FAQ](https://www.gnu.org/licenses/gpl-faq.html)
- [GNU License Compatibility](https://www.gnu.org/licenses/license-compatibility.html)

Consult the individual source files, crate manifests, accompanying license texts and third-party notices for component-specific licensing information.

## Project lineage and credits

WOMBATVI builds upon substantial work from the open-source compatibility-layer community.

Its development lineage includes:

- [VIctory](https://github.com/Marvisak/VIctory) — Marvisak and contributors.
- [Foxhound](https://github.com/readmet3xt-lab/foxhound) — inherited NVIDIA-oriented compatibility infrastructure.
- [fxceless/victory-fork](https://github.com/fxceless/victory-fork).
- [avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX).
- [codec-d/cool_fox](https://github.com/codec-d/cool_fox).
- [DexNom/VIctory](https://github.com/DexNom/VIctory).
- [Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD).
- [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA).
- [FQY55kai/ZJOU-VICTORY](https://github.com/FQY55kai/ZJOU-VICTORY).
- [myokex/victory-amd](https://github.com/myokex/victory-amd).
- [Microsoft silicon-rans](https://github.com/microsoft/silicon-rans) — MIT-licensed rANS probability models.

Additional inherited contributions include work by Yve, Ahyildiz, lichenlang89, LucaruluDev, Grein, Dastano, Ingenioeren, Joshua Odom, Geckomacabre, cxy0072019-sketch and numerous other contributors documented in the upstream projects.

XCL was referenced historically for compatibility behaviour; the inherited documentation states that its source code was not incorporated.

Original authorship, detailed contributor attribution and third-party licensing notices must be preserved throughout development.

NVIDIA Streamline, DLSS, Reflex and RTX technologies belong to NVIDIA.

## Contributing

Contributions are welcome in the following areas:

- Native C/C++ development.
- Fortran numerical and memory processing.
- AMD64 SIMD and assembly optimisation.
- Direct3D 12 graphics programming.
- HLSL and shader translation.
- DirectX Raytracing.
- Resource residency management.
- Compatibility research.
- Correctness testing.
- Reproducible performance benchmarking.

Optimisation proposals should include measurable results and demonstrate that rendering correctness is preserved.

Do not submit proprietary game assets or extracted commercial code.

## Disclaimer

WOMBATVI is an independent experimental research project.

It is not affiliated with, sponsored by or endorsed by Microsoft, Xbox, NVIDIA, AMD or any commercial game developer or publisher.

The software is distributed without warranty, subject to its applicable open-source licenses.

---

**WOMBATVI — Native architecture. Hardware acceleration. Measured performance.**

*Developed from FOXHOUNDC. Built upon VIctory. Moving forward with C++, Fortran and AMD64.*
