# WOMBATVI — Claude Code project instructions







agents/claude md :hmmm:
BROOOOO 💀🦘 YES. AGENTS.md AND CLAUDE.md.

That's exactly where your hardware-testing policy belongs, rather than having to tell Claude and Codex every single session.

I'd put a shared policy in docs/GPU-TESTING.md, then reference it from both agent files so they can't drift apart.

Suggested agent instructions
Then add to both AGENTS.md and CLAUDE.md:

Hardware-backed GPU testing is governed by
docs/GPU-TESTING.md. Follow it for all GPU work.
One set of engineering rules. Two coding agents. One RTX 4070.

No more "GPU validation pending" when a safe, runnable hardware fixture is sitting right there. 😭🏎️

Hardware-backed GPU validation — WOMBATVI
This development machine has an NVIDIA RTX 4070, Intel i7-14700KF, 128 GiB RAM and Windows 10 IoT LTSC.

Real GPU test fixtures are authorized. Do not substitute CPU-only or mocked tests when actual hardware validation is feasible.

Prefer the RTX 4070 for D3D12 integration, resource-lifetime, GPU upload, fence, readback, HLSL sampling and performance tests.

Use Microsoft WARP where it provides an independent reference, particularly for supported standard-swizzle layouts.

Explicitly distinguish hardware PASS, WARP PASS, SKIPPED, FAILED and NOT TESTED.

Record adapter, shader model, Agility SDK version, exact commands, exit codes and reproducible evidence.

Validate production callers and real submission paths, not just standalone native fixtures.

Never interpret synthetic throughput improvements as gameplay FPS improvements.

Preserve existing test fixtures, source files, uncommitted changes and licensing.

Authorization boundaries:

GPU test executables and isolated fixtures: authorized.

Actual game launches, game saves, driver updates, system configuration changes, security exclusions and destructive repository operations: require explicit owner approval.

Stop and report device removal, GPU hangs or unexpected hardware errors rather than repeatedly retrying.

Update docs/MIGRATION-STATUS.md and TEXTURE-NUKE.md with test evidence, remaining limitations and the next engineering action.

## Licensing, original WOMBATVI development and upstream attribution — mandatory

WOMBATVI's original development is licensed under the GNU Affero General Public License v3.0 (AGPL-3.0-only).

All original WOMBATVI implementations, native subsystems, numerical kernels, infrastructure, tools and independently developed replacements must use AGPL-3.0-only where WOMBATVI holds the necessary copyright or licensing rights.

- Preserve the original FOXHOUND license, copyright notices and upstream attribution.
- Preserve WOMBATVI's own AGPL-3.0 license and copyright notices.
- Preserve licenses belonging to inherited components, daughter projects, forks, native libraries and third-party dependencies.
- Apply AGPL-3.0-only to original WOMBATVI development in Fortran, C17/C23, C++, AMD64 assembly and HLSL.
- Where inherited licensing permits, distribute modified and combined WOMBATVI implementations under AGPL-3.0 while retaining required upstream notices.
- Independently developed native replacements should be licensed under WOMBATVI's AGPL-3.0 policy.
- Distinguish original implementations from translations or adaptations of inherited copyrighted code.
- Maintain attribution and modification notices where required.
- Verify license compatibility before incorporating external implementations.
- Preserve applicable source-distribution and AGPL network-source obligations.
- Include required license texts and notices in distributed release bundles.
- Do not silently relicense third-party components without the necessary rights.
- Preserve the Swedish daughter licensing notice alongside the authoritative English license.

The long-term objective is a predominantly original, native WOMBATVI implementation under AGPL-3.0, with all remaining inherited licensing obligations respected.

Licensing and attribution requirements apply throughout all migration milestones, including complete retirement of Rust, Python and Cargo.

Official AGPL-3.0 license:
https://www.gnu.org/licenses/agpl-3.0.txt
## Mission and current priority

WOMBATVI is a native-first emulator migration. The current assignment is **TEXTURE.NUKE**: establish byte-exact texture processing with authoritative Fortran numerical kernels and C-family resource ownership, retire redundant production Rust processing only after validation, and locate the first incorrect texture stage in SKIN and PHONE.

Correctness precedes speed. Goals, not measured achievements: approximately 40% higher sustained gameplay FPS than original FOXHOUND at equivalent quality, and sustained 30 FPS at 1440p. Language choice alone is not evidence of correctness or speed.

## Repository and working environment

- Repository: `G:\fortran\WOMBATVI`; active branch: `unstable`.
- Windows / PowerShell 7; i7-14700KF, RTX 4070 (12 GB VRAM), 128 GB system RAM.
- Mandatory Fortran, C17/C23-first infrastructure, justified C++20/23, C ABI, HLSL/DXIL and measured AMD64/AVX2. See the language policy below.
- CMake/Ninja for native components; Cargo for remaining Rust host code. Verify the actual compatible compiler and runtime paths (GNU UCRT64 Fortran, previously under `G:\msys64\ucrt64\bin`). Do not silently substitute a Fortran stub.
- Read root `AGENTS.md` and the relevant latest checkpoint in `docs/MIGRATION-STATUS.md`. This owner-provided direction resolves the previously reported obsolete branch/optional-Fortran guidance; surface any new conflict rather than silently overriding safety constraints.
- No branch switches, automatic commits, pushes, destructive cleanup, system/security changes or game launches without explicit owner authorization. Preserve staged, unstaged and untracked work, licensing, assets, saves, existing caches and reference bundles.

## Context and execution budget

1. Start with branch verification, bounded `git status --short` and `git diff --stat`, plus the latest relevant migration checkpoint. Do not repeat discovery after compaction.
2. Use scoped `git ls-files -- <path>` and `git grep -n -m 10 -e '<pattern>' -- <path>`; no recursive root listing. Exclude `.git`, `target`, build/dist, caches, generated and historical files from discovery. Limit discovery output to 100 lines per operation.
3. Work on one independently testable production subsystem at a time. Inspect actual call sites before adding interfaces. Redirect verbose build/test output to logs; read bounded tails and specific errors. Record exit codes.
4. After three unproductive operations, change approach or document the exact blocker. Avoid repeated planning, full-file dumps and broad refactors. Do not manufacture progress by creating unused libraries.
5. Checkpoint in `docs/MIGRATION-STATUS.md` after each milestone and before compaction: changed paths, actual production call sites, commands/results, remaining blockers, next action. Resume from that checkpoint.

## Rendering evidence — hypotheses, not conclusions

- PHONE: casing and cracked glass render; screen remains black. Owner observed app content during incomplete texture streaming. Glass transmittance, packed emissive input, texture replacement and descriptor/view semantics remain competing explanations.
- SKIN: rectangular black/red patches, checkerboard artifacts and streaks on face/neck/arm; clothing largely intact. Skin appearance varied in four controlled runs; phone appeared approximately unchanged. This motivates byte-integrity and timing checks, not a conclusion that Rust is defective.
- Four `phone-alpha` runs used matching executable/DLL hashes with BC7/detile FRAN/FRAN, TILL/FRAN, FRAN/TILL, TILL/TILL. Native BC7 activity was reported in enabled runs; native detile invocation frequency was not established. Shared descriptor failures persisted. Do not treat these runs as proof of visual parity, a root cause, or a rigorous FPS benchmark.
- Preserve `target/phone-alpha` (diagnostic reference, not a known bug-free build) and `target/capture-preflight`. The newer native migration may have progressed since those binaries; verify current source and production integration rather than assume previous assignments were completed.

## Native architecture — C FAMILY / FORTRAN FIRST

- Final production target: a native WOMBATVI executable built with CMake/Ninja, without Rust, Cargo or Python production/build dependencies. Rust is transitional; Python is not a target implementation language. Existing development-only scripts may remain temporarily for diagnostics, reference tests and tooling; migrate required tooling to PowerShell 7, C-family or Fortran as justified, without breaking reproducibility. Do not require Python for the final production build, packaging or runtime. No language-only performance claims.
- Mandatory Fortran (`ISO_C_BINDING`) for suitable numerical processing, texture decoding, exact packed bits, address/layout mathematics, batched validation, DSP, prediction and budget calculations. A missing compiler/runtime is a build blocker, not permission to use a stub.
- C17 is the preferred portable infrastructure baseline; C23 where the verified compiler supports it. Prefer C for core runtime, memory management, allocators, registries, HLE, queues, scheduling and explicit ABI interfaces where appropriate.
- C++20/23 is permitted where justified by existing integration, D3D12/COM, RAII, resource lifetime or other concrete engineering advantages. C++23 is not a universal requirement. Do not rewrite correct C++ solely to rename its language.
- AMD64 ASM, AVX2 intrinsics and compiler vectorization for measured hot paths; FMA only when compatible with guest semantics. No AVX-512 requirement. HLSL/DXIL for GPU execution and validated DXR.
- Prefer data-oriented design, contiguous buffers, predictable allocation, explicit ownership, fixed-width types, checked bounds and coarse-grained versioned C ABI calls. Preserve guest precision, rounding, signedness, bit widths and byte order. Avoid unnecessary virtual dispatch, template complexity, copies and allocations in hot paths; retain the fastest correct implementation consistent with native architecture.
- Use CMake/Ninja for native builds; Cargo only while transitional Rust components remain. Verify Windows x64 ABI, compatible toolchains, actual Fortran linkage/execution and transitive runtime dependencies. No cross-ABI exceptions or allocator mismatches.
- C-family resource owners manage COM references, synchronization, concurrency, staging, generation publication and fence retirement. Fortran operates on bounded interoperable arrays; it does not independently free foreign-owned memory. Avoid waits while holding registry locks.

## Native authority and ABI

| Layer | Authoritative responsibility |
|---|---|
| Fortran | Exact packed-bit operations, verified layout/address math, mip/layer/slice offsets, batched transformations, validation, numerical priority and budget calculations |
| C family (C preferred; C++ where justified) | Texture/backing identity, allocation, staging, streaming queues, generation publication, D3D12 COM ownership, resource pins, multi-queue fence retirement |
| HLSL | Actual sampling and material calculations; GPU validation fixtures |
| Transitional Rust | Existing callers and thin versioned ABI integration until replaced; no redundant authoritative transformations or ownership state |

Reuse existing components; verify paths and callers first: `native/texture_layout`, `native/texture_alias`, `native/texture_registry`, `native/descriptor_allocator`, `native/descriptor_virtual`, `native/descriptor_integration`, `native/rnr_native`, existing native BC7, texture scheduler/priority/budget and RAM budget modules. Inspect scoped texture/layout/upload/resource/trace code in `crates/wombatvi-gpu`, format code in `crates/wombatvi-formats`, and relevant DirectStorage/write notifications in HLE and experimental-memory. Do not introduce a second permanent registry or shadow scheduler.

Use fixed-width interoperable types, explicit lengths, checked bounds and arithmetic, status codes, ABI versions, and coarse-grained batches. No exceptions across C ABI, dangling pointers or cross-language allocator mismatches. The C-family resource owner manages COM objects and allocations. Fortran works on bounded interoperable buffers. Keep asynchronous behavior and avoid waits under registry locks.

## TEXTURE.NUKE — detailed technical guidance

The numbered P0.1–P0.8 checklist in `TEXTURE-NUKE.md` is the sole progress numbering. The following thematic guidance supplements it, not a separate roadmap.

### Bits and independent layout truth (P0.1–P0.3)

- Inventory supported guest formats and their actual semantics. Preserve little-endian bytes, signedness, field width, channel order, UNORM/SNORM, typeless views and sRGB distinctions. Use `IAND`, `IOR`, `IEOR`, `IBITS`, `SHIFTL`, `SHIFTR` where appropriate; avoid signed overflow and invalid shifts. Do not widen packed fields indiscriminately.
- Distinguish entropy decompression, BC block encoding, detiling, format conversion and GPU decoding. Preserve compressed blocks when the GPU expects them; do not expand BC data into RGBA unnecessarily. Do not rewrite a correct native BC7 implementation without evidence.
- Extend the existing Fortran layout engine for actual supported guest tiling modes, block coordinates, packed mip tails, non-power-of-two sizes, arrays, volume slices, cube faces, row/slice pitch and alignment. Never invent an Xbox tiling formula. Verify against independent expected-address/byte fixtures; native/reference agreement or inverse roundtrips alone can share a bug.
- Use actual D3D12 `GetCopyableFootprints` results for host uploads. Guest pitch is not host pitch. Check overflow and all subresource bounds. Test unique block values, odd/small dimensions, mip chains, padded rows, nonzero offsets, guard bytes and invalid input.
- Integrate validated native calculation in production and remove only the superseded Rust arithmetic. Benchmark equivalent correct release kernels; choose measured implementations, not assembly for its own sake.

### Locate the first wrong byte (P0.4, P0.7)

Reuse the native texture trace where present: the recorder in `wombatvi_diag.dll` (`native/diag_trigger/texture_trace.{h,cpp}`, reached through the thin `crates/wombatvi-gpu/src/texture_trace.rs` shim) and the analyzer `wombatvi_texture_trace_report.exe`. Trace selected resources only, preserving existing capture limits:

`S0 source -> S1 entropy-decoded -> S2 guest tiled -> S3 linear subresource -> S4 staging -> S5 GPU readback -> S6 shader sample`.

Record identity/backing, generation, format, mip, layer, pitch, comparable byte ranges, frame, queue/fence and write-in-progress state. Hashes screen for mismatches; exact byte comparisons decide. Strip readback padding before comparison. For BC textures compare compressed subresource bytes, then independently validate sampled texels. Compare equivalent stages for the same generation, not unrelated payloads.

Prove actual GPU execution on Windows: deterministic upload/readback/sample fixtures for BC1/BC4/BC7, RGBA8/BGRA8 and supported packed formats, mip chains, arrays, aliasing and fallback-to-resident transitions. Include negative controls. An unavailable GPU/shader model is SKIPPED, never PASS. Preserve raw alpha and all packed channels.

### Streaming, ownership and publication (P0.5–P0.6)

Investigate source writes racing staging, incomplete dirty notifications, old/new generations mixed, stale upload completions, staging reuse before fence retirement and incorrect subresource availability. Trace the actual DirectStorage/write-watch path; do not assume a race is proven.

Reuse current native resource/descriptor/watch migration. Establish correct backing alias identity, recording/submission pins, multi-queue lifetime, allocation rollback and generation-aware publication. Publish resident subresources only when their upload dependency is satisfied; reject stale completions. Preserve fallback format/view metadata only while the fallback is actually selected. Test concurrency, stale handles, aliasing, multiple queues, failure paths and deferred retirement.

Fortran owns batched numerical scheduling/budget math; C-family infrastructure owns queues and allocations. Avoid per-block FFI and indiscriminate synchronization. Measure backlog, bytes, completion/publication latency, stale rejection, eviction and memory use.

### Focused PHONE and SKIN investigation (cross-cutting)

- SKIN: identify actual corrupted material/texture and its generation. Find the first incorrect stage in S0–S6. If sampled values are correct, narrow the investigation to material baking/shader output rather than rewriting texture math again.
- PHONE: trace the rendered UI, consumer view, glass draw and emissive inputs through streaming replacement. Prior diagnostic shader candidate `ebe3cfbb7f589b5a` uses a packed RGBA8 word with exponent bits 27–31; verify the actual shader/CBV values before using this clue. Alpha can carry packed lighting bits rather than transparency. Never globally force alpha to 192/255 or disable glass; never claim a candidate draw is the phone without evidence.
- Capture actual pre/post suspect draw results where feasible. End-frame dumps and synthetic fixtures alone do not prove gameplay correctness. Preserve diagnostic trigger and raw-alpha fixes. Record unresolved hypotheses explicitly.

### RAM cache and surgical Rust retirement (P0.6, P0.8)

Keep the experimental RAM texture cache FRAN by default; owner-selectable TILL only through verified launcher controls. Initial cap 16 GiB (17179869184 bytes), allocated on demand. Cache reusable immutable payloads; active sampled textures belong in GPU-resident resources subject to real memory budgets. Count in-flight staging and cache bytes without double counting. Use generation-aware invalidation and fence-aware eviction. Do not enable speculative NVMe offload, preload or prefetch automatically.

After production integration and parity, remove redundant Rust numerical/layout/ownership/scheduler logic surgically. Retain thin ABI callers and reference test fixtures as needed. Do not wildcard-delete `wombatvi-gpu/src`. Continue other device, draw, queue, replay, diagnostics, HLE, audio, DXR and shader milestones when authorized and dependencies permit; no indefinite deferrals or unrelated changes within an atomic texture milestone.

## Verification and packaging gates

- Per milestone: focused native and differential tests, applicable Rust integration tests, CTest, actual Windows GPU fixtures when relevant, and release host build. Stop dependent changes on functional regression. Record skipped/ignored/failed tests honestly.
- Prior repository-policy test failed for existing workspace artifacts. Verify current baseline; preserve existing files, never weaken the checker, and introduce no new violations. An unchanged documented policy failure may allow local engineering but blocks a release validation claim.
- Verify actual Fortran compilation/linkage/execution, compiler ABI compatibility, DLL exports/imports and transitive dependencies. Prior errors: `0xC0000135` missing DLL/dependency; `0xC0000139` missing import. Use process-local PATH, not system modifications.
- Package using actual existing scripts into `target/texture-nuke-native` or a timestamped sibling. Never mix DLLs from incompatible builds or overwrite reference bundles. Verify launcher `-Check` and executable `--help` where supported; record exact executable/launcher paths, SHA256s, revision/dirty state, native backend activation.
- Reuse existing V4/V5 benchmark infrastructure; record actual equivalent release inputs, flags, samples and independent repetitions. Missing gameplay replay must not prevent standalone CPU benchmarks. Zero samples is not a benchmark. A fast kernel does not establish faster gameplay.
- No automatic gameplay for this assignment. Provide verified manual commands. Game: `H:\Games\GTA6.Xbox.v1.0.2.1-CYBERLEEK`; cache: `H:\FoxhoundExperimentalCache` (verify compatibility; isolate incompatible cache, never delete); Streamline: `C:\Users\Koltin\Downloads\streamline-sdk-v2.14.16\bin\x64`. Correctness baseline: 1440p, DLSS Balanced if actually available, framegen/RAM/preload/DXR FRAN. Verify actual parser/options; pass diagnostics via `-More` where supported because the launcher clears inherited VICTORY/WOMBATVI variables. Do not invent flags or imply standalone DXR probes establish gameplay support.

## Completion report

State changed paths, authoritative native production callers, exact Fortran/C-family responsibilities, retired and remaining Rust code, tests/exit codes, GPU readback/sample evidence, comparable benchmark samples, policy status, bundle identity and exact next action. Mark PHONE and SKIN separately as unresolved, proven cause, correction implemented, or gameplay verified. If context or time runs out, leave a small tested checkpoint rather than an unvalidated broad rewrite.


## Continuous migration — PLÅN RUST.FRÅN

- Continue through the assigned roadmap in dependency order; validate and checkpoint each independently testable milestone, then advance without unnecessary permission checkpoints or indefinite deferrals. Do not automatically expand beyond the owner's authorized scope.
- `TEXTURE-NUKE.md` is the authoritative active P0.1–P0.8 checklist; `ROADMAP.md` tracks the broader architecture and `docs/MIGRATION-STATUS.md` records evidence. Inspect the first unfinished dependency, not the entire repository. If an older roadmap conflicts with this policy, use the current owner direction and record the conflict.
- Update checklist status after actual validation; strike through completed subtasks, not partial milestones. Record the exact next action before compaction or token exhaustion. Resume rather than repeat completed work.
- No indefinite deferrals of native HLE, memory, GPU, shader, ASM, NVMe, DXR or other authorized work: resolve dependencies and proceed when justified. Unresolved PHONE/SKIN do not block independently verifiable migration work. Do not enable experimental features automatically or claim unsupported gameplay capabilities.
- Stop on an unresolved regression blocking dependent work, unavailable prerequisite, required owner authorization, completed assigned scope, or exhausted context budget; leave a tested checkpoint. Independent authorized work may continue when safe and the blocker is recorded.
- For each subsystem establish reference correctness, implement native replacement, integrate actual production callers, verify correctness and performance, retire superseded production Rust/dependency edges, update roadmap. Keep reference fixtures/licensing and necessary transitional callers; no permanent duplicate authoritative pipelines or blanket source deletion.
- Final exit gate: clean reproducible CMake/Ninja production build with mandatory Fortran, no Rust/Cargo or Python production/build/runtime dependency, verified packaging, regression tests, equivalent-quality gameplay verification and documented remaining development-only tools. Historical reference fixtures are not production dependencies.

## Superseded wording from the previous CLAUDE.md (struck through; not instructions)

Kept for history when `docs/CLAUDE.md` was retired to `docs/CLAUDE.md.bak` (2026-12-09). The current sections above take precedence.

- ~~WOMBATVI is a native-first emulator migration. The current assignment is **TEXTURE.NUKE**: establish byte-exact texture processing with authoritative Fortran numerical kernels and C++23 resource ownership, retire redundant production Rust processing only after validation, and locate the first incorrect texture stage in SKIN and PHONE.~~
- ~~Mandatory Fortran (`ISO_C_BINDING`), C++23, C17 interoperable ABI, HLSL/DXIL; AMD64 assembly and AVX2 for measured hot paths. No AVX-512 requirement.~~
- ~~C++23: Texture/backing identity, allocation, staging, streaming queues, generation publication, D3D12 COM ownership, resource pins, multi-queue fence retirement~~ (authority table row)
- ~~Use fixed-width interoperable types, explicit lengths, checked bounds and arithmetic, status codes, ABI versions, and coarse-grained batches. No exceptions across C ABI, dangling pointers or cross-language allocator mismatches. C++ owns COM objects and allocations. Fortran works on bounded interoperable buffers. Keep asynchronous behavior and avoid waits under registry locks.~~
- ~~TEXTURE.NUKE — execution order~~ (heading)
- ~~P0.1 — Bits and independent layout truth~~ (heading)
- ~~P0.2 — Locate the first wrong byte~~ (heading)
- ~~P0.3 — Streaming, ownership and publication~~ (heading)
- ~~Fortran owns batched numerical scheduling/budget math; C++ owns queues and allocations. Avoid per-block FFI and indiscriminate synchronization. Measure backlog, bytes, completion/publication latency, stale rejection, eviction and memory use.~~
- ~~P0.4 — Focused PHONE and SKIN investigation~~ (heading)
- ~~P0.5 — RAM cache and surgical Rust retirement~~ (heading)
- ~~After production integration and parity, remove redundant Rust numerical/layout/ownership/scheduler logic surgically. Retain thin ABI callers and reference test fixtures as needed. Do not wildcard-delete `wombatvi-gpu/src` or touch unrelated device, draw, queue, replay, diagnostics, HLE, audio, DXR or shader-decoder subsystems.~~
- ~~State changed paths, authoritative native production callers, exact Fortran/C++ responsibilities, retired and remaining Rust code, tests/exit codes, GPU readback/sample evidence, comparable benchmark samples, policy status, bundle identity and exact next action. Mark PHONE and SKIN separately as unresolved, proven cause, correction implemented, or gameplay verified. If context or time runs out, leave a small tested checkpoint rather than an unvalidated broad rewrite.~~
- ~~Implement. Integrate. Verify every bit. Package. Report.~~
- ~~Long-term architecture — PLÅN RUST.FRÅN~~ (heading)
- ~~The final WOMBATVI production architecture must not depend on Rust or Cargo.~~
- ~~Rust is a transitional implementation and correctness reference during migration, not the permanent runtime architecture.~~
- ~~Mandatory target languages:~~
- ~~Fortran for numerical processing, texture transformations, decoding, DSP and budget calculations.~~
- ~~C++23 for application infrastructure, GPU resources, memory ownership, scheduling, HLE and native runtime management.~~
- ~~C17 for interoperable low-level interfaces.~~
- ~~AMD64 ASM and AVX2 for validated performance-critical routines.~~
- ~~HLSL/DXIL for GPU execution.~~
- ~~Migrate complete production responsibilities, not merely isolated functions.~~
- ~~For every migrated subsystem:~~
1. ~~Establish reference correctness.~~
2. ~~Implement native replacement.~~
3. ~~Integrate actual production callers.~~
4. ~~Verify correctness and performance.~~
5. ~~Remove superseded production Rust logic.~~
6. ~~Remove obsolete Rust dependencies.~~
7. ~~Update the migration roadmap.~~
- ~~Do not maintain permanent duplicate implementations.~~
- ~~Preserve reference tests and licensing.~~
- ~~Do not delete Rust functionality before its native replacement passes validation.~~
- ~~The final completion criteria are a native WOMBATVI executable built through CMake/Ninja, no Rust production source dependencies, no Rust runtime components and no Cargo requirement for the production build.~~
- ~~Continue the active TEXTURE-NUKE.md roadmap before beginning unrelated subsystem migrations.~~
