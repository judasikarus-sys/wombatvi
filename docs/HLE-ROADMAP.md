# WOMBATVI — Native HLE Migration Roadmap

## Purpose

Progressively move verified performance-critical HLE implementations into native C++20, retain Fortran RAM infrastructure, and use x86-64 SIMD/ASM only where measurements justify it. The objective is accurate guest behaviour and sustained 30 FPS, not a language rewrite for its own sake.

This is a proposed roadmap based on the reported project state, not an audited source-tree inventory. Use `AGENTS.md` for binding workflow instructions and `docs/MIGRATION-STATUS.md` for current evidence. The original project priority order is retained below.

## Current baseline

| Component | Reported status |
|---|---|
| WOMBATVI rebrand | Built/tested; commit and push not confirmed; GPG signing blocker reported |
| C++20 native BC7 | Operational |
| Native descriptor allocator / occupancy / alias handling | Implemented |
| Native GPU write journal | Implemented |
| Texture refresh scheduling | Implemented; needs refinement |
| Constant-buffer alignment | Partially addressed |
| Fortran RAM cache | Operational |
| Handwritten ASM descriptor kernels | Not confirmed |
| Character textures | Partial recovery |
| Phone | UI sampling correct in latest reported capture; lost in deferred lighting; exact faulty value unknown |
| Resource-state correction | Fixture passed; gameplay A/B showed no visible phone improvement |
| Sustained 30 FPS | Not achieved |
| NVMe offloading | Not implemented |
| Hardware DXR | Incomplete |

Previous logs report substantial CPU preparation and copy overhead relative to GPU execution. They do not establish that a particular HLE routine or language is responsible. Shader-cache counter semantics and texture residency pressure warrant investigation, but not at the expense of the P0 mission.

## Intended architecture

```text
WOMBATVI.EXE
  Guest execution / launcher / compatibility
  Existing Rust bridge and reference implementations
      | stable ABI / explicit ownership
      +-- C++20 native HLE / D3D12 infrastructure
      |     descriptors, resources, scheduling, native decoding
      |     profile-proven x86-64 SIMD / MASM kernels
      +-- Fortran RAM cache / memory infrastructure (C interoperability)
      +-- HLSL / DXIL shader execution via D3D12 / Agility SDK
            DLSS; DXR when verified and enabled
```

Target GPU: RTX 4070, 12 GB VRAM. Host CPU features must be detected, not assumed. Proposed ownership is architectural direction, not an assertion that those migrations are complete. Rust remains where necessary until replacement is validated.

## P0 — Rendering correctness and HLE inventory (current focus)

**Gate: the phone displays correctly in actual gameplay.**

1. Read the latest capture and migration notes. Confirm the binary/configuration that generated them. Do not confuse earlier frames without the phone with a capture of the actual phone sequence.
2. Trace the sampled phone UI through the material output, G-buffer/auxiliary buffers and deferred lighting into HDR. Identify producer/consumer shader hashes, draw/dispatch order, resource subresources, channel values and material classification. Compare within the same frame and pixel region.
3. Determine the first incorrect value, binding, shader operation or missing pass. Check relevant emissive encoding/decoding, constant buffers, stencil/material flags, lighting contributions and resource-state semantics as evidence directs. Exposure/final compositing are not the current leading fault domain; reopen only if new evidence warrants it.
4. Establish whether the defect actually lies in HLE, translated shader semantics, GPU state handling or a missing operation. Do not assume HLE is the cause because a migration is planned.
5. Implement the smallest verified correction. Preserve the previous resource-state correction as an independent issue until its necessity and safety are evaluated separately.
6. Validate with a targeted test and normal release gameplay; compare the same scripted phone sequence with the correction on/off where practical. Check other materials and render-to-texture surfaces for regressions.

### HLE inventory (read-only until a scoped change is justified)

Create a source-backed inventory containing guest export/API, source path and function, current language, calling convention, dependencies, input/output semantics, status (complete/partial/stub/unsupported/unverified), test coverage, call frequency and known failure modes. Mark unmeasured costs as unknown. Prioritize functions on the failing deferred-lighting path; defer a full-tree inventory if it delays the phone investigation.

### Exit criteria

Evidence identifies the fault, targeted tests pass, and the scripted phone renders correctly in a normal gameplay run. Report any remaining rendering errors separately. Do not declare P0 complete without visual/gameplay confirmation.

## P1 — Stable 30 FPS and measured native acceleration

**Gate: sustained gameplay within a 33.33 ms frame-time budget.**

Establish a release baseline using identical scripted scenes, resolution, DLSS Balanced, frame generation off, comparable cache state and no expensive capture diagnostics. Record build hash, settings, sample duration, draw workload, frame-time distribution (median, p95, p99 when available), CPU preparation, copies, GPU work and fence waits. Separate startup/loading from gameplay. Do not infer improvement from unmatched A/B runs.

Investigate redundant buffer copies, descriptor lookups, GPU journal processing, dirty-range detection, allocation churn, locks, FFI overhead, texture streaming and synchronization. Resolve remaining skin/texture corruption as a correctness requirement. Reduce unnecessary work and transfers before optimizing instructions.

### Native HLE foundation for selected hot paths

- Establish a narrow C-compatible interface, fixed-width types, documented ownership, layouts and alignment. Preserve guest ABI semantics through the existing bridge.
- Keep reference Rust implementations and selectable fallback paths where practical. Validate function-level equivalence, error paths, concurrency, lifetime and resource semantics.
- Reuse existing C++20 descriptor, BC7 and GPU journal implementations. Candidate areas (subject to profiling): resource registration, CBV handling, command-list preparation, descriptors, uploads, buffer copies, submission and texture refresh.
- Batch calls to avoid excessive FFI crossings; do not migrate cold code merely for consistency.

### x86-64 ASM / SIMD

Compare current implementation, optimized C++20/compiler vectorization, AVX2 or other supported intrinsics, and handwritten MASM only for profile-proven kernels. Candidate kernels include dirty-range scans, descriptor bitsets, format transformations and data packing. Benchmark against optimized `memcpy`/library primitives where relevant. Detect hardware and OS support; retain fallback paths. Preserve Windows x64 ABI, stack alignment, nonvolatile registers, tails, bounds and memory ordering. Require byte-exact tests for deterministic operations and representative workload benchmarks.

Assembly cannot remove PCIe latency, memory bandwidth limits, redundant work or GPU synchronization on its own.

### Exit criteria

No new rendering or memory regressions; repeated representative gameplay measurements demonstrate sustained 30 FPS with frame generation off. Publish measured improvements and residual stalls. If target is not met, report the gap rather than declaring success.

## P2 — Native HLE and memory architecture expansion

Expand native ownership only after P0/P1 are stable, except narrowly scoped migrations justified by those priorities.

### HLE migration

Use the inventory to prioritize by correctness risk and measured cost. Suggested categories: graphics/resource lifecycle, memory, storage and threading. Preserve guest handles, errors, timeouts, callbacks, thread semantics, structures and calling conventions. Keep Rust implementations until differential tests, integration tests and gameplay validation pass. Prefer the existing repository layout; if needed consider `native/hle/{core,graphics,memory,storage,threading,diagnostics,asm,tests}` as a proposal, not a required new tree.

### Fortran and residency

Keep Fortran operational; define ownership and C interoperability via `ISO_C_BINDING`. Measure memory pressure, cache hits, texture residency, redundant staging and readbacks. Improve prediction only if evidence supports it. Design actual asynchronous NVMe offloading only when justified; measure storage latency, throughput and eviction/reload cost. Do not call RAM caching NVMe offloading.

### Exit criteria

Verified native replacements, documented FFI and ownership contracts, no new compatibility defects and measured improvements where performance was the rationale. NVMe is optional if profiling does not justify it.

## P3 — Shader compatibility

Audit unsupported graphics/compute pipelines, wave64 semantics, constant-buffer interpretation, shader translation and persistent cache counters. Keep default shader widening on and experimental wave64 off until a validated alternative exists. Use targeted shader equivalence tests; do not conflate missing pipelines, intentionally omitted RT passes and compilation backlog. Shader defects blocking P0/P1 may be addressed earlier as scoped fixes.

### Exit criteria

Reduced unsupported operations with verified rendering correctness and no new performance regressions; remaining limitations explicitly documented.

## P4 — Hardware DXR (deferred)

Reuse existing compatible native HLSL/DXIL ray-tracing shaders. Audit guest commands, geometry/material mappings and shader expectations before connecting the native C++20 DXR backend. Complete BLAS/TLAS lifecycle, state objects, shader tables, descriptors, barriers, fences and dispatch integration. Validate ray-traced lighting/reflections against appropriate references. Remove ambient approximations only after replacements are proven. Measure RTX 4070 performance and VRAM use.

### Exit criteria

Verified hardware ray tracing, correct resource lifetimes and rendering, with measured performance and VRAM costs. Do not claim support just because a DLL exists or loads.

## Continuous work — Progressive Rust retirement

Retire individual reference implementations only after ABI, functional, memory, concurrency, rendering, stability and performance gates pass. Keep necessary Rust components; avoid wholesale rewrites. Do not confuse fewer Rust lines with faster or more accurate emulation.

## Build and acceptance discipline

Work on `unstable`, preserve existing user changes, maintain GPL attribution, and keep correctness fixes separate from performance/migration work. Do not change unrelated caches or switches. Follow `AGENTS.md` for Git authorization and signing requirements. Promote to `main` only after relevant validation and authorization.

For each migration record source/function, old/new path, rationale, tests, benchmark configuration/results, known limitations, executable SHA256 and Git status in `docs/MIGRATION-STATUS.md`.

## Immediate Claude assignment

Start with P0: identify the exact deferred-lighting operation/value that loses the already-sampled phone UI. Establish whether HLE is involved before writing a replacement. Deliver a source-backed diagnosis and a targeted tested fix, then request actual gameplay validation. No speculative brightness adjustments, ASM detours, NVMe development, DXR expansion or wholesale Rust migration.
