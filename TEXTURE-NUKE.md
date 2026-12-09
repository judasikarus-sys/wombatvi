# WOMBATVI — PLÅN TEXTURE.NUKE

**Living master roadmap | 2026-12-09 | branch `unstable`**

Shared execution and handover record for Claude Code and Codex. Read `CLAUDE.md`, `AGENTS.md` and the latest relevant `docs/MIGRATION-STATUS.md` checkpoint. This roadmap uses the owner's original P0.1–P0.8 numbering (the older CLAUDE.md groups some of these differently); use this numbering for progress reports.

## START HERE — next action

**P0.2: batched Fortran detile, byte-exact against `Layout::detile`** (see the P0.2 audit).
1. Add `wombatvi_wtl_detile_v1` to `native/texture_layout/texture_layout.f90`: one subresource per call, bounded src/dst with explicit lengths, row/depth pitch, and status codes. Base it on the engine's existing `offset`/row/column addressing, with no new tiling formulas.
2. Add a C fixture with guard bytes, and a Rust differential test (unique per-element bytes; addrlib vector layouts, small/odd mips, tails, arrays).
3. Benchmark against `walk` and `DetilePlan`.
4. Integrate in `crates/wombatvi-gpu/src/texture.rs` `detile_into_staging` for the supported (non-XOR, non-MSAA) layouts.

Completed START HERE items, 2026-12-09:
- ~~Format inventory: guest format → host DXGI format/view, CPU conversion (none), signedness, sRGB/typeless, channel order; code paths recorded under P0.1 "Format inventory".~~
- ~~Independent expected-value fixture for the format table (`rta_texture_format`); no CPU-converted formats exist, so no conversion kernels were written.~~
- ~~Specialized reconstruction, with reconstruction-only bundle `target/texture-nuke-native-20261209-161007245`.~~
- ~~Fortran entropy lanes.~~
- ~~One-call stream ABI.~~
- ~~Five-run benchmarks.~~
- ~~Bundle `target/texture-nuke-native-20261209-161751580`.~~

Evidence is under P0.1 and in the handover log.

## How to maintain this file

- `[x] ~~Task~~` = completed with recorded evidence; `[ ] Task` = open. Mark partially implemented work **PARTIAL**, blocked work **BLOCKED** with cause. Never strike through a parent milestone until every required child and integration gate passes.
- The initial completed entries below are **reported by the previous coding agent**, not independently source-audited. Reconcile if verification contradicts them. A test pass is scoped to the tested functionality, not the whole rendering pipeline.
- After each milestone update this file and `docs/MIGRATION-STATUS.md`: actual changed paths/call sites, commands and exit codes, benchmarks, residual Rust responsibilities, blockers, bundle identity, next task. Move START HERE to the next unfinished dependency. Checkpoint before compaction or safe stop.
- No recursive root enumeration, generated-tree scans or repeated discovery. Use scoped `git ls-files`, `git grep`, bounded status/diff and logs (<=100 discovery lines per operation). One testable subsystem at a time. After three fruitless operations, change approach or document blocker.
- Preserve staged, unstaged and untracked work. No automatic commit/push, branch switch, stash/reset/clean, wildcard deletion, game launch, system changes or modifications to assets/saves. Preserve licensing.

## Master status

| Priority | Subsystem | Native authority | Status |
|---|---|---|---|
| P0.1 | Packed texture bits and format interpretation | Fortran / C++23 | CPU side DONE — BC1/3/4/5 decode fully Fortran (10–19% faster); format inventory recorded (no CPU pixel conversion); native format table authoritative for `resource::element`. Open: GPU channel semantics → P0.7 |
| P0.2 | Block addressing and detiling | Fortran / AVX2 | Existing infrastructure; integration/independent truth audit pending |
| P0.3 | Mip offsets, array layers and pitch | Fortran | Existing infrastructure; full validation pending |
| P0.4 | Payload integrity and generation validation | Fortran / C++23 | PARTIAL — reconstruction parity; trace tooling native (C++23); actual SKIN trace run pending |
| P0.5 | Texture registry, staging and ownership | C++23 | Existing infrastructure; authoritative production scope unverified |
| P0.6 | Streaming, residency and GPU uploads | Fortran / C++23 | Existing infrastructure; authoritative production scope unverified |
| P0.7 | Actual GPU readback and sampling verification | C++23 / HLSL | PARTIAL — known-block test reported passed |
| P0.8 | Retire superseded Rust texture processing | Native ABI | PARTIAL — reconstruction no longer default Rust path |

## P0.1 — Packed texture bits and format interpretation

### BC1/3/4/5 reconstruction checkpoint (reported 2026-12-09)

- [x] ~~Move post-entropy reconstruction of BC1/3/4/5 blocks to `bcpack_bits.f90`, including dictionary/history references and final compressed block output.~~
- [x] ~~Use one Fortran call per stream for this reconstruction stage; default native release path with the existing native feature.~~
- [x] ~~Retain Rust reconstruction as diagnostic reference and fallback for builds without the native feature.~~
- [x] ~~Add randomized differential byte comparison covering all byte values, 1–700 blocks and history wrap past 256 blocks; refuse malformed sizes.~~
- [x] ~~Pass existing whole-stream comparison through Fortran and formats suite (53 passed, 0 failed).~~
- [x] ~~Improve initial 35–90% latency regression by reducing work per block and applying file-specific `-O3` in `native/descriptor_integration/CMakeLists.txt`.~~
- [x] ~~Record three-run synthetic whole-decode medians (includes Rust entropy stage).~~

| Format | Rust ns/block | Fortran ns/block | Native latency delta |
|---|---:|---:|---:|
| BC1 | 80.0 | 84.9 | +6.13% |
| BC3 | 145.4 | 152.3 | +4.75% |
| BC4 | 79.1 | 83.9 | +6.07% |
| BC5 | 152.5 | 157.0 | +2.95% |

Superseded by the specialized kernels (2026-12-09). Stage only (`plain_stage_throughput`: 16,384 random-record blocks, median of 31 passes per run, 5 independent runs; logs target/texture-nuke-native-build/stage-bench-inl-{1..5}.log):

| Format | Rust median ns/block (5 runs) | Fortran median ns/block (5 runs) | Speed-up |
|---|---|---|---:|
| BC1 | 17.22, 17.38, 17.67, 17.75, 24.89 (outlier) | 4.24, 4.27, 4.27, 4.27, 4.27 | 4.1x |
| BC3 | 22.14, 22.24, 22.36, 22.42, 22.81 | 7.89, 7.89, 7.90, 7.91, 7.93 | 2.8x |
| BC4 | 9.52, 9.52, 9.52, 9.53, 9.58 | 4.24, 4.27, 4.27, 4.27, 4.27 | 2.2x |
| BC5 | 21.23, 21.25, 21.40, 21.44, 21.51 | 7.97, 7.98, 7.98, 7.99, 8.01 | 2.7x |

Whole decode with Rust entropy lanes (`bcpack_throughput`, one run before the inlining step), reference vs production ns/block: BC1 79.2 vs 67.0, BC3 152.5 vs 139.4, BC4 78.9 vs 72.7, BC5 148.8 vs 137.3. The entropy lanes are now ~90% of the decode cost. The table above it is the earlier, superseded measurement. All are synthetic results, not gameplay. Native CTest 13/14 (known policy check, same 10 files); known-block GPU test passed. Bundle not rebuilt, gameplay not tested, nothing committed at this checkpoint. Build without `native-bc7` reportedly selects Rust; verify current feature wiring. Entropy, BC6 and BC7 were not migrated by this change.

### Remaining P0.1 work

- [x] ~~Implement independent specialized reconstruction loops for BC1, BC3, BC4, BC5; benchmark optimized Fortran against optimized Rust, measure stage-specific and end-to-end throughput.~~ (`run_bc1/3/4/5`; packed 64-bit block words with bit-parallel modular adds; table below.)
- [x] ~~Hoist invariant branches/masks/dictionary metadata; reduce redundant loads and integer conversions; check history wrap and compiler output.~~ Format dispatch is once per call; masks are compile-time parameters; the rank tables are spread once per call; dictionary entries are packed on use; the history is a 256-entry ring indexed `iand(i,255)`. In the -O3 assembly the hot loops contain no calls after `color_residual` was split into the inlinable `endpoint_residual`. Remaining: one sign-extend+mask per byte read (minor). No AVX2/ASM: not justified, as the loop is a serial dependency through the history ring.
- [x] ~~Re-run differential/whole-stream tests, negative cases and focused integration tests; save isolated reconstruction-only bundle with build identity and loader checks.~~ (formats 53/0/6; ctest 13/14 known policy; bundle below. The GPU known-block fixture was not re-run: it exercises the unchanged serializer.)
- [x] ~~Migrate entropy decoding into Fortran as a separate milestone; preserve malformed/truncated stream behavior, bit order, dictionary state, sequential dependencies and exact output.~~
  - `wombatvi_bcpack_lanes_v1` in bcpack_bits.f90 is a generic 1–16-lane rANS decoder. It follows the Rust schedule exactly (8 bytes per round, stall and wait rules, refusal after 4 idle rounds) and is not vectorized.
  - `native_lanes_match_reference`: 6 layouts including BC6/BC7, synthetic and built-in tables, valid streams, every truncation point of short streams, flipped bits and noise. Results: same accept/refuse and identical records; bad arguments are refused.
  - Lanes alone, 5 runs (lanes-bench-{1..5}.log), median ns/block, Rust vs Fortran: BC1 64.3–66.0 vs 57.7–62.1; BC3 126.4–129.7 vs 119.7–124.4; BC4 65.5–66.7 vs 59.8–62.6; BC5 131.3–133.8 vs 121.1–131.0; BC7 layout 181.8–188.8 vs 166.5–176.4.
- [x] ~~Combine entropy and reconstruction into one coarse-grained stream ABI.~~ `wombatvi_bcpack_decode_v1` (`decode_stream`): the lane layout is per format in Fortran.
  - Status codes: -1 format, -2 sizes, -3 dictionary, -4 truncated/corrupt.
  - `decode_counted` → `native_stream` for BC1/3/4/5 when Windows + native-bc7.
  - The records scratch is still allocated by Rust (the owner), but as uninitialised capacity: the per-call 12–24 bytes/block zero-fill is gone. The lanes write every record before the Fortran reconstruction reads it.
  - Full fusion (no records buffer) is not done; it is not justified while records stay in L2 for typical streams.
  - `native_stream_matches_reference`: valid, truncated, flipped and noise streams through `decode_counted` native vs Rust; same accept/refuse, blocks and reference counts.
  - Whole decode, 5 runs (stream-bench-{1..5}.log), reference vs production ns/block: BC1 80.0–84.7 vs 64.8–72.3; BC3 146.9–153.8 vs 128.3–134.6; BC4 75.9–81.7 vs 67.5–71.7; BC5 150.5–160.6 vs 130.9–136.3. BC7 is unchanged (275.9–283.3 vs 275.2–289.0, its separate C++ path).
- [x] ~~Audit `native-bc7` feature naming now that it governs additional formats.~~ Defined in apps/wombatvi/Cargo.toml and crates/wombatvi-formats/Cargo.toml, passed by scripts/build-wombatvi-experimental.ps1:133, reported by apps/wombatvi/src/identity.rs:58. The name is inaccurate (it also gates the Fortran BCPack BC1/3/4/5 decoder). Owner decision 2026-12-09: keep `native-bc7`; no rename. BC6/BC7 unchanged.
- [x] ~~Inventory supported guest packed formats and real semantics: RGBA8/BGRA8, R8/RG8, R16/RG16, packed 10-bit, half, UNORM/SNORM, UINT/SINT, sRGB/typeless views, supported BC formats. Verify little endian, signedness, masks, shifts, channel mapping and overflow.~~ See "Format inventory" below.
- [x] ~~Add independent expected-value fixtures (field boundaries, distinct channels, signed/unsigned, all supported layouts, invalid input). Integrate validated numerical processing in production.~~ Production does no CPU pixel conversion, so there are no CPU channel fields to fixture. The CPU-side format authority (element sizes, console planes) is now native, with an independent fixture. Channel, sign and sRGB semantics are decided by the host GPU; they are verified by the P0.7 upload/readback/sample fixtures (still open).

### Format inventory (2026-12-09)

**Upload path.**
- Guest texels are uploaded as raw bytes: entropy decode (BCPack, Fortran), then detile (native/Rust `tiles.rs`), then a copy into the host resource.
- No CPU format conversion, channel swizzle, sign or sRGB processing happens in production. A `git grep` for conversion terms in `crates/wombatvi-gpu/src` and `crates/wombatvi-formats/src` finds conversions only in:
  - `capture.rs::to_rgba`: diagnostic dumps;
  - `replay/play/pixel.rs`: the replay tool;
  - `primitive.rs`: vertex formats, not textures.
- Therefore channel order, UNORM/SNORM, UINT/SINT, half and packed-10-bit decoding are host-GPU sampling semantics, chosen by the host DXGI format and view.

**Guest → host format (`crates/wombatvi-gpu/src/resource.rs`).**
- The host format is the guest DXGI number, with three exceptions.
- `pc_format`: 118/119/120 (console D16+S8 and its typeless views) → 45/46/47 (D24S8). The depth bit width differs; these are render targets, not uploaded payloads.
- `target_format`: only when the host refuses RT+typed-UAV support, which is queried per format through `CheckFeatureSupport`. The stand-ins are 86 B5G5R5A1 → 28, 115 B4G4R4A4 → 28, and 67 R9G9B9E5 → 10.
  - `stands_in()` marks these.
  - Copies between a stand-in target and a title-filled 16-bit texture are skipped (a documented shortcut).
- `DEPTH_FORMATS`: (20,19), (40,39), (45,44), (55,53). Shader-read depth is created typeless.
- `SRGB`: (29,28), (91,87), (93,88). sRGB textures with UAV are created typeless, and their UAVs are plain UNORM.
- `family()` gives the typeless family; `view_format()` gives the view format for typeless host copies.

**Known semantic gap.** `descriptor/host.rs::fits` has a documented shortcut: a view of a *typed* host texture in another format of the same family takes the texture's format. For example, an sRGB view of UNORM memory reads without the sRGB conversion. `resource::CAST_VIEWS` counts such views. This is a candidate cause of colour errors, but it is not evidence: check `CAST_VIEWS` / `note_cast` log lines in a SKIN/PHONE run before touching it.

**Unmapped console formats.** 116/117 (10-bit float colour), 189 (R10G10B10 SNORM A2), 190 (R4G4) and 191 have host element sizes but no host format mapping or stand-in. A host resource in those numbers would be refused. No evidence yet that the title uploads them.

**Duplicated tables.**
- Before this milestone there were two Rust tables:
  - `resource::element` gave the host element;
  - `wombatvi_formats::texture::format` gave the console plane, with depth in its own plane plus stencil (19–22: 4+stencil, 44–47: 4+stencil, 118–120: 2+stencil). It has no 5–8, 68/69 or 189–191.
- The differences are deliberate (host combined vs console plane), not a bug.
- Both are now one native table: `native/texture_layout/texture_format.f90`, `wombatvi_wtl_format_v1`, in the mandatory `wombatvi_descriptor_live.dll`.
  - `resource::element` calls it in production; the Rust match is kept only as the test reference.
  - `texture::format` remains in Rust because wombatvi-formats links the DLL only with `native-bc7`. `format_table_matches_formats` pins it to the native table for 0–300.
- `replay/play/{look,pixel}.rs` have their own `texel_bytes` (tooling, not production upload).

**Dead source.** `native/texture_layout/texture_layout_stub.cpp` is no longer built: CMake refuses `WOMBATVI_FORTRAN_LAYOUT=OFF`. Deleting it is cleanup awaiting owner approval.

**Fixture and results.**
- `rta_texture_format` (`texture_format_check.cpp`) derives host sizes from DXGI channel widths. Console-only rows 116–120 and 189–191 come from the repository's description, labelled as not independent.
- Result: 107 known, 154 refused, plus out-of-range and negative controls; 0 failures.
- `cargo test -p wombatvi-gpu --lib`: 499 passed / 0 failed / 41 ignored.
- ctest 18/19: only `wombatvi_policy_repository`, with the same 10 known findings.
- Clippy: only the pre-existing `host.rs:12567` warning.
- Bundle `target/texture-nuke-native-20261209-164753743`:
  - `wombatvi.exe` 84E5D7AB…;
  - `wombatvi_descriptor_live.dll` D95E3171… (exports `wombatvi_wtl_format_v1`);
  - `wombatvi_diag.dll` 3C66E169…;
  - launcher `-Check` 0; `--help` 0.
  - Not run in game.

## P0.2 — Block addressing and detiling

- [x] ~~Audit existing `native/texture_layout` and actual production call sites; identify remaining shared assumptions and Rust arithmetic. Do not invent Xbox tiling formulas.~~ Audit, 2026-12-09:
  - **Production detile is still Rust.**
    - `crates/wombatvi-gpu/src/texture.rs` `detile_into_staging` calls `wombatvi_formats::texture::Layout::detile` → `walk`, which is the Rust addrlib port.
    - Other callers: texture.rs:1177/1189 and `tiles.rs:1728` (tiled resources).
    - The optional native executor `DetilePlan` (`crates/experimental-memory/native/preload.cpp`, gated by `WOMBATVI_NATIVE`/`VICTORY_NATIVE_DETILE` plus the `hybrid-preload` feature, off by default) only executes row and run lists. Those lists are still computed by Rust (`Layout::detile_plan`: `row`, `column_runs`).
  - **The Fortran engine** (`texture_layout.f90`, `wombatvi_wtl_*`) computes layouts, offsets, footprints and alias plans. Production reaches it only through `registry::plan` (alias copy plans, `VICTORY_ALIAS_PLAN`); it never moves texel bytes.
  - **Coverage.** Fortran returns UNSUPPORTED for pipe/bank-XOR and MSAA patterns (`PAT_NONE`). Rust additionally handles `render_xor` (`configure_render_xor`, render-target pipe XOR).
    - Fortran matches the Rust layouts on the addrlib vectors (`rta_texture_layout`, `layout_engine.rs` differential tests). Fortran and Rust share their derivation (both are addrlib ports), so agreement between them is not independent truth.
    - The independent truth is the addrlib vectors plus the hand-checked tail and volume addresses.
  - **Host pitch.** Upload footprints come from D3D12 (`self.footprints`, `Footprint.RowPitch`). Guest and host pitch are separate (relevant to P0.3).
  - **Shared assumptions to keep.** The last subresource row is not padded to the pitch (VIctory 4fc9d70). `detile_geometry` refuses 3D, depth > 1, XOR and extents above 16384, so those go through `walk`.
  - **Next implementation step** (the following items):
    - add a batched Fortran detile `wombatvi_wtl_detile_v1` (layout, mip, slice, bounded src/dst with lengths, row and depth pitch) on the engine's own addressing;
    - byte-exact differential tests against `Layout::detile` with unique per-element patterns, guard bytes, nonzero offsets, odd/small mips, tails and arrays;
    - then make it authoritative in `detile_into_staging` for the modes Fortran supports, keeping `walk` only for XOR/MSAA until independent vectors exist.
- [ ] Establish independent expected block-address fixtures for supported tiling modes, micro/macrotiles, small mips, tails, odd and non-power-of-two dimensions, plane/slice/array/cube addressing, edge blocks and alignment.
- [ ] Validate batched Fortran tiled-to-linear output with unique per-block patterns, bounds/uniqueness where applicable, guard bytes and nonzero offsets. Inverse roundtrip alone is insufficient.
- [ ] Compare optimized Fortran, C++23, AVX2 and existing ASM where warranted; avoid per-block FFI. Make correct native numerical processing authoritative at production callers.
- [ ] Remove redundant Rust layout transformations only after parity and actual integration; record tested coverage and unknown modes.

## P0.3 — Mip offsets, array layers and pitch

- [ ] Verify actual guest metadata and native computations for mip/block dimensions, arrays, volume slices, cube faces, planes, packed tails, logical row size, physical row/slice pitch, alignment and total bounds.
- [ ] Use D3D12 `GetCopyableFootprints` for host footprints; never equate guest layout to host layout. Check overflow before allocations/pointer arithmetic.
- [ ] Test every subresource independently, including 1x1/2x2/3x3, odd/non-square and large dimensions, full chains, compressed small mips, padded source/destination rows, nonzero offsets and exact allocation boundaries.
- [ ] Integrate verified native calculations in production; remove superseded Rust arithmetic; benchmark equivalent inputs.

## P0.4 — Payload integrity and generation validation

- [x] ~~Establish byte-exact native/Rust BC1/3/4/5 reconstruction parity for reported randomized and whole-stream fixtures.~~
- [x] ~~Move the texture trace out of Rust and Python: native recorder and analyzer, not a duplicate trace system; bounded capture limits preserved; no dumping of all textures.~~ (2026-12-09)
  - Recorder: C++23 `native/diag_trigger/texture_trace.{h,cpp}` in wombatvi_diag.dll (diagnostics builds only).
    - It owns the address list, overlap checks, the lock-free/allocation-free fault counter, FNV-1a 64, the 512-file / 2 GiB / 64 MiB-manifest bounds and the byte files.
    - It writes `trace-manifest.tsv`, a structured event per line, so the analyzer no longer scrapes log lines.
  - `crates/wombatvi-gpu/src/texture_trace.rs` is now only a thin raw-dylib shim with the same API. Callers in watch.rs, texture.rs, descriptor/host.rs and wombatvi-hle dstorage.rs are unchanged. The Rust recording logic is gone.
  - Analyzer: C++23 `wombatvi_texture_trace_report.exe <capture folder> 0x<address> [out]`, shipped in diagnostics bundles. It runs the same checks as the Python script (integrity, decoded vs staged memory model, detiled blocks present in staged memory, native vs reference walk).
    - Pillow PNGs are replaced by standard DX10 `.dds` files in the original DXGI format, for any independent decoder or viewer (texconv, RenderDoc, DDS viewers), plus `.pgm` change masks. No Python is needed.
  - Tests:
    - `wombatvi_texture_trace_check`: FNV vectors, controls, overlaps, faults, view de-duplication, bounds, manifest.
    - Three analyzer tests on a fixture with planted faults, each expecting its exact first-incorrect-stage verdict.
  - ~~`scripts/texture-trace.py`~~ deleted with owner approval, 2026-12-09. It was untracked, so no copy exists in git history.
- [ ] Run the native trace on the actual SKIN texture (owner run; commands in docs/MIGRATION-STATUS.md, "native texture trace").
- [ ] Trace matched texture identity/backing, generation, format, mip/layer, pitch, byte range, frame, queue/fence and write-in-progress across S0 source, S1 entropy-decoded, S2 guest tiled, S3 linear, S4 staging, S5 GPU readback, S6 sampled values. Compare comparable bytes only; strip padding. Hashes screen; exact comparisons decide.
- [ ] Investigate partial writes, stale generations, dirty-range invalidation, publication before dependencies complete and staging reuse. Construct deterministic concurrent-write and negative fixtures.
- [ ] Identify actual SKIN and PHONE resources and first wrong stage. Do not hardcode capture-specific addresses. If input already wrong, inspect source/storage; if layout wrong, correct layout; if staging/GPU differs, investigate copies and synchronization; if bytes correct but samples wrong, investigate views/format; if samples correct, narrow to material/shader.

## P0.5 — Texture registry, staging and ownership

- [ ] Audit actual GPU.RESOURCE/WATCH/DESCRIPTOR completion; reuse authoritative existing registry, alias and descriptor infrastructure. No second permanent ownership database.
- [ ] Establish C++23 identity/generation, physical backing, native staging ownership, COM reference ownership, recording/submission pins, multi-queue fence retirement, deferred destruction, rollback and alias reuse safety.
- [ ] Use versioned C ABI with explicit lengths and status; C++ owns allocations, Fortran receives bounded arrays. No exceptions crossing ABI or allocator/lifetime mismatches. Avoid fence waits under registry locks.
- [ ] Validate concurrent allocation/release, stale handles, aliasing, multiple queues/lists, in-flight pins, failures and exact final ownership counts. Integrate real callers; retire equivalent Rust ownership only after validation.

## P0.6 — Streaming, residency and GPU uploads

- [ ] Integrate existing Fortran priority/budget/prediction calculations and C++ scheduler/queue ownership into production; no permanent shadow scheduler. Verify current paths and call sites before adding code.
- [ ] Trace DirectStorage/write-watch notifications, fallback-to-resident transitions, exact required subresources, format/view metadata, generation-aware completion and dependency-safe publication. Reject stale completions; preserve asynchronous operation, not indiscriminate serialization.
- [ ] Measure backlog, actual upload bytes/completions, stale rejections, publication latency, hits/misses, evictions and in-flight bytes.
- [ ] Validate experimental RAM cache FRAN/TILL separately (FRAN default; 16 GiB / 17179869184-byte on-demand cap). Cache reusable immutable payloads in RAM; active sampled resources remain GPU-resident subject to budgets. Count cache, staging and allocator overhead without double counting; generation invalidation and fence-safe eviction. No speculative preload/prefetch/NVMe offload by default. Verify actual runtime switches and capacity.

## P0.7 — Actual GPU readback and sampling verification

- [x] ~~Pass existing GPU known-block test at the reconstruction checkpoint (reported).~~
- [ ] Verify Windows adapter, shader model, actual execution and relevant production-equivalent upload path. Unavailable hardware/shader model = SKIPPED, not PASS.
- [ ] Deterministic source -> native layout -> actual footprint -> upload -> fence -> readback -> exact subresource comparison -> HLSL sample -> expected values. Cover BC1/3/4/5/7 and supported packed formats, RGBA8/BGRA8, mips, arrays, odd dimensions, padded rows, aliasing and fallback-to-resident transitions. Include deliberate bad inputs and preserve alpha.
- [ ] Trace real SKIN/PHONE selected resources and sampled values; distinguish synthetic GPU parity from real gameplay verification.

## P0.8 — Retire superseded Rust texture processing

- [x] ~~Make validated Fortran reconstruction the default native release path for BC1/3/4/5; retain diagnostic/reference/non-native Rust implementation.~~
- [x] ~~Make the whole BC1/3/4/5 decode (entropy + reconstruction) one Fortran call in native release builds.~~ Rust `lanes`/`plain` no longer run for BC1/3/4/5 in those builds.
  - They remain for BC6 (lanes), the BC7 fallback, `decode_reference` (diagnostic trace) and non-native builds, so nothing is deleted yet.
  - Candidate later consolidation: the C++ BC7 entropy decoder (crates/experimental-memory/native/bc7_entropy.cpp) duplicates the lane schedule with fixed widths. It could use `wombatvi_bcpack_lanes_v1`, but only as a separately validated BC7 milestone.
- [ ] After each validated production replacement, surgically remove redundant Rust numerical/layout/payload/ownership/scheduler code and obsolete duplicate paths where appropriate. Preserve necessary reference fixtures and compatibility paths until explicitly retired.
- [ ] Keep transitional Rust ABI callers thin and batched. Report removed production lines/responsibilities, remaining dependencies and actual native call sites. Do not count renamed/generated files as migration.
- [ ] No wildcard deletion of `wombatvi-gpu/src`; do not remove unrelated device, draw, queues, replay, shader translation, HLE, audio, DXR, diagnostics or Streamline code.

## Rendering correctness tracks (both OPEN)

### SKIN — first wrong byte

Owner reports black/red rectangular patches, checkerboard and streaks; skin appearance varied across A/B configurations. Both native and reference paths exhibited defects. Neither Rust nor native BC7/detile is established as cause. Shared layout assumptions, partial writes, material baking, view semantics and descriptor/resource freshness remain possible.

- [ ] Capture affected texture/material and exact generation; establish first demonstrably wrong S0–S6 stage.
- [ ] Correct proven cause; add a reproducer and regression test.
- [ ] Owner verifies matching gameplay scene across configurations; record screenshot/capture provenance.

### PHONE — glass / packed emissive / texture replacement

Owner reports persistent black display with casing/cracks visible; UI content appeared during incomplete streaming. Four A/B runs looked approximately unchanged for phone. Prior candidate shader `ebe3cfbb7f589b5a` reads packed RGBA8 with exponent bits 27–31; this is a diagnostic clue, not proven phone consumer. Shared descriptor failures were reported. Do not globally force alpha to 192/255, suppress glass or increase emissive brightness.

- [ ] Trace UI through replacement/residency, view/format/component mapping, mip availability, packed emissive values and glass opacity/transmittance. Verify actual shader/CBV bindings and precise pre/post draw evidence.
- [ ] Verify capture directory, trigger activation, target writes and raw-alpha/packed-light statistics; end-frame captures alone are insufficient.
- [ ] Establish cause, implement focused correction, add regression fixture; owner verifies actual gameplay display.

## Shared engineering gates (repeat each milestone)

Native architecture: mandatory Fortran (`ISO_C_BINDING`, fixed-width interoperable types, checked bounds), C++23 resource ownership, C17 ABI where needed, HLSL/DXIL actual GPU sampling; measured AVX2/AMD64 ASM only, no AVX-512 requirement. CMake/Ninja and transitional Cargo. Verify actual GNU UCRT64 Fortran/compiler paths and C++/Rust ABI. No silent Fortran stub.

Reuse existing `native/texture_layout`, `native/texture_alias`, `native/texture_registry`, `native/descriptor_allocator`, `native/descriptor_virtual`, `native/descriptor_integration`, `native/rnr_native`, BC7, scheduler/priority/budget and trace code. Verify exact paths/callers first. No unrelated rewrites or duplicate authoritative state.

- [ ] Per milestone: focused native tests, independent expected fixtures, differential tests, relevant Rust integration tests, applicable CTest/GPU fixtures and release host compilation. Record exact commands, exits and skipped/ignored tests. Stop dependent work on functional failure.
- [ ] Known policy baseline: reported 13/14 CTest, same ten flagged files. Recheck unchanged baseline; never weaken checker or delete owner files. Local engineering may continue against unchanged documented baseline; policy failure remains release/publication blocker.
- [ ] Benchmarks: reuse V4/V5 tooling; equivalent release inputs/flags, >=5 independent repetitions for new CPU comparisons, cold/warm separated, actual activation and sample counts, report regressions. CPU benchmarks independent of gameplay replay availability. No zero-sample success claims.
- [ ] Package isolated `target/texture-nuke-native` or timestamped sibling; reconstruction-only checkpoint separately. Verify actual packaging arguments, executable/DLL hashes, revision/dirty state, Fortran linkage, imports/exports and transitive DLLs, launcher `-Check`, executable `--help`. Prior loader errors 0xC0000135 (missing dependency) and 0xC0000139 (missing import). Process-local PATH only; preserve old bundles and caches.
- [ ] Provide verified manual launch commands: 1440p, DLSS Balanced when actually active, framegen/RAM/preload/DXR FRAN baseline; RAM TILL separate. Use actual launcher parser, `-More` for diagnostics where supported; inherited VICTORY/WOMBATVI switches may be cleared. Standalone DXR probe does not prove gameplay DXR. No automatic gameplay.
- [ ] Owner verifies actual gameplay and quality-matched performance before declaring rendering fixes or speed targets achieved. Goals: sustained 30 FPS at 1440p and ~40% gain over original FOXHOUND at equivalent quality, not measured achievements.

## Environment / reference

- Repo: `G:\fortran\WOMBATVI` | Windows PowerShell 7 | branch `unstable`.
- i7-14700KF, RTX 4070 12 GiB VRAM, 128 GiB RAM. Verify actual device/toolchain; earlier UCRT64 path `G:\msys64\ucrt64\bin`.
- Game: `H:\Games\GTA6.Xbox.v1.0.2.1-CYBERLEEK`.
- Cache: `H:\FoxhoundExperimentalCache` (verify compatibility; isolate incompatible namespace, never delete existing cache).
- Streamline: `C:\Users\Koltin\Downloads\streamline-sdk-v2.14.16\bin\x64`.
- Preserve `target/phone-alpha` (diagnostic reference, not bug-free) and `target/capture-preflight`.

## Handover log

### 2026-12-09 — reported BCPack reconstruction checkpoint

`bcpack_bits.f90`: native post-entropy reconstruction BC1/3/4/5 default with existing native feature; Rust remains reference/non-native fallback. File-specific `-O3` in `native/descriptor_integration/CMakeLists.txt`. Formats 53/53; GPU known-block passed; CTest 13/14 with known policy baseline. Synthetic latency +2.95–6.13%; no new release bundle, gameplay verification or commit reported. Exact commands, source revision and binary hashes for this new implementation not provided. Next: specialized loops, equivalent performance tests, reconstruction-only bundle, then separate entropy migration.

### Next checkpoint (agent fills in)

- Date / revision / dirty state: 2026-12-09 16:10, fe6ca600 with uncommitted changes (nothing committed).
- Milestone / actual native production callers: P0.1 specialized reconstruction. `decode_counted` → `native_plain` → `wombatvi_bcpack_plain_v1` (`run_bc1/3/4/5`) when Windows + native-bc7 (all release bundles).
- Changed files / retired Rust: native/texture_layout/bcpack_bits.f90 (kernel rewrite); crates/wombatvi-formats/src/bcpack.rs (`plain_stage_throughput` benchmark); native/descriptor_integration/CMakeLists.txt (-O3 comment). No Rust retired: `plain` remains the reference and non-native fallback.
- Commands / exit codes / skipped tests:
  - `cmake --build target\texture-nuke-native-build\cargo\native` exit 0. This must run before `cargo test`, which does not rebuild the native DLL.
  - `cargo test --release -p wombatvi-formats --features native-bc7 --lib` exit 0: 53 passed, 6 ignored (benchmarks and external-data tests).
  - `ctest --test-dir target\texture-nuke-native-build\cargo\native` exit 8: 13/14.
- Byte and GPU parity evidence: `native_plain_records_match_reference` (random records, every byte value, 1–700 blocks, history wrap; identical reference counts; wrong sizes refused), `native_plain_streams_match_reference_across_batches`, `noise_never_panics`. GPU known-block fixture not re-run (serializer unchanged).
- Benchmark samples / flags / results: see the P0.1 table. -O3 for bcpack_bits.f90 (-O2 measured 10–35% slower for BC3/4/5); release Cargo profile.
- Policy status / blockers: same 10 baseline findings (wombatvi_policy_repository); no new violations.
- Bundle path / hashes / verified activation: target/texture-nuke-native-20261209-161007245 (reconstruction-only; built with `scripts/build-wombatvi-experimental.ps1 -AgilityDir target/texture-nuke-native-20261209-152347156/target/release/D3D12 -Diagnostics -CheckNumerics -BuildDir target/texture-nuke-native-build/cargo -BundleDir <bundle>`).
  - wombatvi.exe 944085BD60D36F9EF78A31673EA27B80A25D56CBEC29660FEE8DCE6F23DD6677;
  - wombatvi_descriptor_live.dll B038BD4793EDA84040E772960E7E14CF96D563E59069D11220F8CE9F58A701F1: identical to the tested DLL, and it exports wombatvi_bcpack_plain_v1;
  - launcher -Check exit 0; --help exit 0; not run in game.
  - The intermediate bundle target/texture-nuke-native-20261209-160118595 predates the inlining step.
- SKIN / PHONE status: both unresolved. Decoder parity is not gameplay evidence.
- Exact next action: START HERE (entropy lanes in Fortran). Superseded by the entry below.

### 2026-12-09 16:18 — BC1/3/4/5 entropy + reconstruction in one Fortran call

- Revision: fe6ca600 with uncommitted changes; nothing committed.
- Production caller: `decode_counted` → `native_stream` → `wombatvi_bcpack_decode_v1` (lanes, then `plain_blocks`). wombatvi.exe imports wombatvi_bcpack_decode_v1 and wombatvi_bcpack_serialize_v1.
- Changed:
  - native/texture_layout/bcpack_bits.f90: `lanes_decode` / `wombatvi_bcpack_lanes_v1`, `decode_stream` / `wombatvi_bcpack_decode_v1`;
  - crates/wombatvi-formats/src/bcpack.rs: `native_stream`, `plain_tables`, `add_counted`; `native_lanes`/`native_plain` are test-only now; tests `native_lanes_match_reference` and `native_stream_matches_reference`; benchmark `lanes_throughput`; one clippy fix in an existing test.
  - No Rust deleted.
- Commands:
  - `cmake --build target\texture-nuke-native-build\cargo\native` 0;
  - `cargo test --release -p wombatvi-formats --features native-bc7 --lib`: 55 passed, 0 failed, 7 ignored (benchmarks and external-data tests);
  - `cargo clippy --release -p wombatvi-formats --features native-bc7 --all-targets` 0 with 0 warnings;
  - `cargo build --release -p wombatvi-formats` (no native feature) 0;
  - ctest 13/14, the same 10 policy findings.
- GPU fixture not re-run: the serializer and upload path are unchanged.
- Bundle target/texture-nuke-native-20261209-161751580:
  - wombatvi.exe 22DFDFEE22AC8A65F9ADB897B500045DCE802E5AFE80DF2B1AEB4F10DF4DCCC1;
  - wombatvi_descriptor_live.dll 44219C9820BB25A492710BFC5A0F0863FB5FAF14F95A4FFED2FF1C735CF49BA7, identical to the tested DLL;
  - -Check 0, --help 0; not run in game.
- SKIN / PHONE: unresolved.
- Next: START HERE (format inventory).

**IMPLEMENT. INTEGRATE. VERIFY EVERY BIT. RETIRE. PACKAGE. UPDATE THIS FILE.**

### 2026-12-09 16:48 — P0.1 format inventory + native format table

- Changed: `native/texture_layout/texture_format.{f90,h}`, `texture_format_check.cpp` (new, AGPL-3.0-only); `native/descriptor_integration/CMakeLists.txt` (source, check, ctest `rta_texture_format`); `crates/wombatvi-gpu/src/resource.rs` (`element` → native, `format_table_matches_formats`).
- Production caller: `resource::element` → `wombatvi_wtl_format_v1` (every descriptor/resource size path that called it).
- Tests: see P0.1 "Format inventory". Bundle `target/texture-nuke-native-20261209-164753743`.
- Residual Rust: `wombatvi_formats::texture::format` (pinned by test), `replay` texel tables (tooling).
- Next: START HERE (P0.2 audit).

### 2026-12-09 — licence headers and bundle notices (owner-directed)

- `native-bc7` kept (owner: no rename).
- New `texture_format.{f90,h}`/`texture_format_check.cpp` changed to AGPL-3.0-or-later, matching the existing original files. AGPL-3.0-or-later SPDX headers were added to the 10 unlabelled original files (`native/hle/*`, `native/qsv_native/*`, `native/rnr_native/CMakeLists.txt`). The 13 GPL-3.0-or-later upstream-derived files are untouched.
- Bundles were missing the Swedish notice, the GPL-3.0 text and the addrlib MIT notice. `scripts/build-wombatvi-experimental.ps1` now copies `crates/experimental-memory/license_SV.md` → `LICENSE-EXPERIMENTAL_SV.md` and `LICENSE-GPL-3.0`. `THIRD_PARTY_NOTICES.md` gains an AMD addrlib section. The script parses (0 errors); no new bundle was built yet, so the existing bundles still lack these files.
- Native rebuild 0; ctest 18/19 (policy only, unchanged).
