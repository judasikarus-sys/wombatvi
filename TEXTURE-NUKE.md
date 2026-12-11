# WOMBATVI — PLÅN TEXTURE.NUKE

**Living master roadmap | 2026-12-09 | branch `unstable`**

Shared execution and handover record for Claude Code and Codex. Read `CLAUDE.md`, `AGENTS.md` and the latest relevant `docs/MIGRATION-STATUS.md` checkpoint. This roadmap uses the owner's original P0.1–P0.8 numbering (the older CLAUDE.md groups some of these differently); use this numbering for progress reports.

## START HERE — next action

1. **Owner gameplay evidence.**
   - Received: 18:30 (cold pipeline cache, 1.5–6.6 fps after loading) and 18:37 (warm, 25.6–28.1 fps settled) on bundle `-182642444`. Detile failures 0 and P0.3 misfits 0 in both. Visual SKIN/PHONE result not yet reported.
   - Still wanted: a visual SKIN/PHONE report. (The P0.2 detile A/B is no longer possible: the Rust fallback and `VICTORY_FORTRAN_DETILE` were removed 2026-12-10 by owner decision.) Use bundle `-20261211-023245866` (adds the P0.3 staging path on the Fortran engine, 2026-12-11, and the MSAA staging refusal, 2026-12-10 18:39, to `-20261210-171157824`: native C17 staging ownership and release window, 16:50; Fortran depth/stencil planes for allocation sizes, 17:05; and, as in `-015123460`: a released texture's memory is never read again; stale upload-ahead jobs dropped, only with `VICTORY_UPLOAD_AHEAD`; staging buffer COM reference owned natively; C17 upload queue and Fortran-predicted plan under `VICTORY_TEXTURE_SCHEDULER=1`; pool reuse also fenced; Rust detile fallback and scheduler shadow removed; failed submission waits fixed; C17 recording pins; sharded C17 retirement queue; C17 generation state; publication latency and detile-failure counts logged; native C17 staging pool; detile checked before any write; R9G9B9E5 stand-in alpha = 1; native scheduler available, off). A/Bs, warm cache: `-More @{ VICTORY_STAND_IN_ALPHA = '0' }` against the default, and `-More @{ VICTORY_TEXTURE_SCHEDULER = '1' }` against the default. Commands are in MIGRATION-STATUS.
   - **New (2026-12-11 19:48):** bundle `target/texture-nuke-native-20261211-194824352`: hybrid detile plans now from the Fortran engine (no Rust `Layout` on the staging path), still opt-in. A/B wanted: `-NativeDetile TILL` against the default, warm cache, same scene; report visuals and the "hybrid detile plans (Fortran lists)" log line. Baseline `-20261211-185447739` kept.
   - The shader cache moved to `<cache>\shader-native-p0-v1` in 66e1c98, so the first run of any build from that commit is cold. Do not compare its fps with older warm runs.
2. **P0.5:** `Staging` generation state is C17 (`staging_generation.c`, 2026-12-09 20:36); deferred destruction and fence retirement are C17 (`retire_queue.c`, 21:19); a list's recording pins are C17 (`pin_set.c`, 23:35). Alias-reuse audited and the pool rest fenced (2026-12-10 00:18). The staging buffer's COM reference is native (00:55). Concurrency, stale handles (address reuse), the upload-ahead copy queue, staging failures and aliasing are hardware-validated with exact final ownership (01:33). That found and fixed a stale upload-ahead job being copied. Since 01:51 the release window is closed (a released texture's memory is never read again), and host-copy failures, relay flights and native pins are validated. The 6 relay failures were inherited from 56e88aa (stale test settings) and are fixed in the tests; relay execution is now positively asserted (02:40). Since 16:50 the staging ownership itself is native C17 (`staging_owner.c`: table, references, release window, accounting, sweep), validated on hardware with mutation controls and benchmarked. The item stays PARTIAL. Left: the GPU.RESOURCE/WATCH/DESCRIPTOR completion audit; more timelines only if a copy/compute submission stops waiting synchronously; owner A/B `VICTORY_CARD_ALL=1`; a bundle from this state. Failed submission waits fixed (23:43). P0.6 measurements are coded; the owner tests are pending.
3. **P0.4: payload integrity and generation validation** (next open P0.4 items). Run the real SKIN trace with `wombatvi_texture_trace_report.exe` and establish the first wrong S0–S6 stage.
4. **P0.3, left open:**
   - ~~depth/stencil second planes~~ done 2026-12-10 17:05 (Fortran `wombatvi_wtl_planes_v1`, production `resource::footprint`; parity, spec tile footprints and D3D12 plane-slice footprints validated);
   - ~~MSAA layouts~~ done 2026-12-10 18:39 (shapes confirmed against D3D12 and the D3D11.3 divisors; multisampled title memory refused before staging, which fixed a host-failure abort);
   - **PARTIAL (2026-12-11 02:33):** the staging upload path no longer uses the Rust `Layout` arithmetic (pre-check, levels/bytes read, movie planes, `read_from`/`placed_bytes_from`/`base_level`; Fortran `wombatvi_wtl_detile_check_v1`, `wtl::first_plane`). Bundle `-20261211-023245866`. Left: ~~the registry/alias guest layouts~~ (engine, 2026-12-11, with the upload-readable checks and the memory-report walk), XOR/`render_xor` in `resource.rs` `title_texture`, ~~`Staging.layout`~~ (engine, 2026-12-11; Rust layout made only on demand for the opt-in hybrid plan and traced textures). (`texture/ahead.rs:1043` is a test reference, kept.) `render_xor` needs XOR addressing in the engine; no independent XOR source yet, so a port would be parity-only: owner decision. The A/B is no longer possible (Rust detile fallback removed); owner gameplay on the new bundle replaces it.
5. **P0.2, left open:** 2D `SW_64KB_S` is now independently confirmed for every element size and BC1/BC3 (WARP oracle, 2026-12-10). Still without independent truth: 3D, D, 4 KB/256 B, XOR modes and mip tails. Do not extrapolate.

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
| P0.1 | Packed texture bits and format interpretation | Fortran / C17 (C++ only for D3D12 fixtures) | CPU side DONE — BC1/3/4/5 decode fully Fortran (10–19% faster); format inventory recorded (no CPU pixel conversion); native format table authoritative for `resource::element`. Open: GPU channel semantics → P0.7 |
| P0.2 | Block addressing and detiling | Fortran / AVX2 | PARTIAL — Fortran detile byte-equal to the Rust walk and production default for addressable layouts (parity speed; R8 5–13% slower); independent address fixtures, gameplay check and remaining callers pending |
| P0.3 | Mip offsets, array layers and pitch | Fortran | PARTIAL — guest mips/pitch/slices proven against D3D12 footprints (68,525 subresources) and on the GPU (copy readback + HLSL Load); production misfit counter; depth/stencil planes in Fortran (`wombatvi_wtl_planes_v1`), authoritative for allocation size/alignment, validated against D3D12 plane-slice footprints; MSAA block shapes confirmed (D3D12 4x, D3D11.3 divisors 2x/8x) and multisampled title memory never staged; Rust retirement open |
| P0.4 | Payload integrity and generation validation | Fortran / C17 | PARTIAL — reconstruction parity; trace tooling native (C++, pre-dates the C-family policy); failed-detile stale bytes no longer published (generation gate); actual SKIN trace run pending |
| P0.5 | Texture registry, staging and ownership | C17/C23 (C++ where D3D12/COM justifies it) | PARTIAL — staging audited fence-safe; the block pool (ranges, resting, ripe, back-off, reclaim) is native C17 in production; `Staging` generation state, staging ownership (table, references, release window), recording pins and fence retirement are native C17; the staging buffer's COM reference is native; only the `Staging` payload data (footprints, layout, detile state) is Rust. Open: completion audit, owner A/B |
| P0.6 | Streaming, residency and GPU uploads | Fortran / C17 (C++ for D3D12 queues) | PARTIAL — C17 upload queue in production; Fortran-predicted native plan behind `VICTORY_TEXTURE_SCHEDULER` (off by default); stand-in alpha fix; measurements coded; gameplay A/B pending |
| P0.7 | Actual GPU readback and sampling verification | C++ (D3D12) / HLSL | PARTIAL — known-block test reported passed |
| P0.8 | Retire superseded Rust texture processing | Native ABI | PARTIAL — reconstruction no longer default Rust path; Rust staging pool algorithm removed (C17 owns it) |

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
  - Progress, 2026-12-09: `rta_texture_layout` `independent_standard_swizzle()`. Microsoft's D3D12_TEXTURE_LAYOUT reference publishes one standard-swizzle table: 2D 32 bpp, 64 KB, `xBytesMask = 1010 1010 1000 1111`, `yMask = 0101 0101 0111 0000`, with pages in linear, row-major order.
    - Result: the engine's `SW_64KB_S` (mode 9) addresses equal those masks for all 256,994 elements of 128², 256×384, 300×200, 1024×64 and 130×129 (single mip).
    - Inference, labelled in the test: a tile row holds ceil(width/128) tiles.
    - Negative control: `SW_64KB_D` differs at 32,768 of 65,536 addresses.
    - Because detile is checked element-for-element against the same `offset`, detile is now independently validated for this case.
  - Progress, 2026-12-09 22:55: `independent_tile_shapes()` in `native/texture_layout/texture_layout_check.cpp` (ctest `rta_texture_layout`).
    - Source: the D3D11.3 functional spec, section 5.9.2.8.2, publishes the 64 KB 2D tile shape per element size: 8 bpp 256x256, 16 bpp 256x128, 32 bpp 128x128, 64 bpp 128x64, 128 bpp 64x64, BC1/4 512x256, BC2/3/5/6/7 256x256. Section 5.9.2.8 leaves the layout inside a tile to the implementation, and 5.9.2.8.3's 3D shapes are only "for consideration".
    - Checked for SW_64KB_S, whole 2x2-tile textures and odd sizes with partial tiles: every element lies in its tile's 64 KiB page (row-major), element-aligned, each slot once, and whole tiles fill their page.
    - Result: all 7 shapes pass (18,595 to 295,555 elements each). Negative control: the 16 bpp tile turned (128x256) gives 393,216 mismatches.
    - So for every 2D element size and BC class the tile footprint and page order are independently checked; the layout inside a tile only for 32 bpp.
  - Progress, 2026-12-10 00:40: Microsoft's implementation as an oracle. New `native/texture_layout/standard_swizzle_warp_check.cpp` (ctest `rta_standard_swizzle_warp`; AGPL; C++ for D3D12/COM). WARP reports `StandardSwizzle64KBSupported=1`. A `D3D12_TEXTURE_LAYOUT_64KB_STANDARD_SWIZZLE` texture in a CPU-visible custom heap is filled with a unique ID per element by Microsoft's `WriteToSubresource` and read raw through `Map`; where each ID lands is Microsoft's address. Compared with the engine's `wombatvi_wtl_offset_v1` (relative to the engine's mip start) for every element of every mip that is standard on D3D12 and not in the engine's tail.
    - 2D `SW_64KB_S`, all equal: R8 512×300 (3 mips) 192,000; R16 300×260 (3 mips) 97,500; R32 300×200 75,000; R32G32 200×130 32,500; R32G32B32A32 130×70 11,375; BC1 1024×520 41,600; BC3 512×260 10,432. In total 460,407 element addresses, odd sizes, partial tiles, mips 0–1 (mip 2 of R8/R16 is in the engine's tail: not compared).
    - So the in-tile layout of 2D `SW_64KB_S` is now independently confirmed for 1/2/4/8/16-byte elements and 8/16-byte BC blocks, not only 32 bpp.
    - Negative control: R32 as `SW_64KB_D` gives 37,496 of 75,000 addresses different. (At 16 bpp `D` and `S` coincide for 2D, so that is no control.)
    - 3D: the engine's 3D `SW_64KB_S` differs from D3D's 3D standard swizzle in all 5 volumes (R8 to R128; e.g. R8 x=4 is byte 64 in the engine, 4 on D3D: the engine uses small thick micro-blocks, D3D keeps x contiguous). Reported, not asserted. No source says the console's 3D S mode is D3D's 3D standard swizzle, so this neither confirms nor refutes the engine for volumes. The engine refuses every other 64 KiB mode for volumes.
    - Not covered by this oracle: mip tails (D3D packs them differently by design), D, 4 KB and 256 B modes, XOR modes, 3D.  - Not independently covered (no public source found):
    - 3D/thick (D3D's 3D standard swizzle is a different layout, see above), the D modes, 256 B/4 KB modes, mip tails, XOR modes. (In-tile layout for 2D S is now covered for every element size by the WARP oracle.)
    - The D3D11.3 functional spec says the in-tile layout is implementation-chosen. The "Default Texture Mapping" page has no tables.
    - A GPU oracle (driver-written standard-swizzle bytes) is unavailable: this RTX 4070 reports `StandardSwizzle64KBSupported=0`, `TiledResourcesTier=3` (scratch query; nothing launched).
    - Those modes rest on addrlib-derived vectors and the hand-checked tail/volume addresses only. Item stays open: another independent source (hardware dumps from a console capture, or a GPU with standard swizzle) is needed.
- [x] ~~Validate batched Fortran tiled-to-linear output with unique per-block patterns, bounds/uniqueness where applicable, guard bytes and nonzero offsets. Inverse roundtrip alone is insufficient.~~ `wombatvi_wtl_detile_v1` (texture_layout.f90 `detile`), 2026-12-09.
  - Rust `fortran_detile_equals_the_rust_walk`: 6,000 random layouts (every mode, small/odd/huge extents, tails, arrays, 3D, MSAA). Result: 23,336 subresources byte-equal (15.6 MB), with padded rows and depth slices, a nonzero destination offset and guard bytes. 10,830 calls refused alike: short source, destination or pitch, slice/mip outside, unaddressed.
  - `fortran_detile_equals_the_rust_walk_for_wide_rows`: 16384-wide rows, which exercise the more-than-2048-runs fallback.
  - C `rta_texture_layout` `detile()`: 222 subresources equal to the engine's per-element `wombatvi_wtl_offset_v1`. Lead, guard and row-padding bytes are untouched, 189 XOR/MSAA layouts are refused UNSUPPORTED, and the refusal codes are checked. The first run's 40 padding failures were a test bug: the check overlapped the next 3D depth slice. Fixed in the test, not in the engine.
  - Not independent of the addrlib derivation; see the next item.
- [x] ~~Compare optimized Fortran, C, AVX2 and existing ASM where warranted; avoid per-block FFI. Make correct native numerical processing authoritative at production callers.~~
  - One call per subresource. The runs are computed once per call from the engine's addresses. There is one bounds check per row, and uniform 4–64-byte runs are copied with literal-length moves. `-O3` (descriptor_integration/CMakeLists.txt).
  - Release `detile_throughput`, mip 0, median of 9 rounds, 3 independent runs (GB/s, Rust walk vs Fortran):

    | Texture | Mode 9 | Mode 10 |
    |---|---|---|
    | RGBA8 2048² | 13.3–14.0 vs 13.8–14.5 | 14.9–16.7 vs 15.5–16.5 |
    | R8 2048² | 16.3–16.5 vs 14.3–14.4 | 13.3–13.5 vs 12.1–12.6 |
    | BC1 4096² | 21.3–21.7 vs 20.3–21.2 | 22.9–23.4 vs 22.5–22.7 |
    | BC3 4096² | 12.1–16.0 vs 11.1–16.3 | 17.8–20.0 vs 17.3–19.6 |
    | RGBA16F 1024² | 21.6–22.0 vs 21.2–21.5 | 23.2–24.2 vs 22.6–23.3 |

    The first version (memcpy per run, per-run checks, -O2) was 30–50% slower.
  - Result: parity within noise, except R8 at 5–13% slower. C++/AVX2 not tried: the copy runs at memory speed and the gap is small.
  - Production: `crates/wombatvi-gpu/src/texture.rs` `detile_into_staging` → `texture::wtl::detile` for every layout the engine addresses. The engine layout is cached per staging texture. The opt-in `DetilePlan` executor keeps its precedence. Rust `walk` handles XOR/MSAA and any refusal.
  - Default on; `VICTORY_FORTRAN_DETILE=0` (or `WOMBATVI_FORTRAN_DETILE=0`) turns it off. The startup log line names the setting.
- [ ] Remove redundant Rust layout transformations only after parity and actual integration; record tested coverage and unknown modes. Pending: owner gameplay check of the Fortran detile. ~~The other `Layout::detile` callers (texture.rs:1177/1189, tiles.rs:1728)~~: `fill_plane` moved to the engine 2026-12-11; the `tiles.rs` calls are test references (all in `mod tests`). Unknown/unaddressed: every `_X`/`_T` XOR mode except the one `render_xor` layout, and MSAA.

## P0.3 — Mip offsets, array layers and pitch

- [ ] Verify actual guest metadata and native computations for mip/block dimensions, arrays, volume slices, cube faces, planes, packed tails, logical row size, physical row/slice pitch, alignment and total bounds. Progress 2026-12-09 (everything except planes):
  - New Fortran `upload_check` / `wombatvi_wtl_upload_check_v1` (texture_layout.f90). One batched call per staging texture checks every guest subresource of the engine's layout against the host footprint D3D12 gave. Statuses:
    - 1 row bytes vs RowPitch;
    - 2 rows;
    - 3 depth;
    - 4 width in elements;
    - 5 Offset % 512 / RowPitch % 256;
    - 6 bounds and overlap with the next subresource;
    - 7 mip/slice outside;
    - 8 host format elements ≠ guest (stand-in, via the native format table).
  - `d3d12_footprints_hold_the_guest_subresources` (Rust, real D3D12 device): 3,536 random textures, 68,525 subresources, all held. The test covered:
    - RGBA8/UINT, RGBA16F, RGBA32F, R8, RG8, BC1/3/4/7;
    - 1–8 and up to 300 texels, plus 2048–16384;
    - arrays of 1/2/3/6/12, so cubes; volumes up to 9 deep; partial chains;
    - host copies from a later guest level, as `base_level` makes them.
  - Negative control: 3,536 forced stand-in formats were caught (status 8).
  - ~~Not covered: MSAA.~~ Covered 2026-12-10 18:41 (below). ~~Depth/stencil second planes~~ covered 2026-12-10 17:05 (below).
  - **MSAA (2026-12-10 18:41).** Both engines take the multisampled 64 KiB block from addrlib `ComputeThinBlockDimension`: the block keeps 64 KiB, the samples take elements from it, height first for 2x/8x and width first for 1x/4x. MSAA is valid only for single-mip 2D tiled layouts, and neither engine addresses it (pattern NONE). Production uses it only for the title's allocation size and alignment (`resource::footprint` → Fortran `wtl::extent`).
    - Independent, on hardware: `msaa_block_shapes_equal_d3d12_standard_tile_shapes` (RTX 4070). D3D12's standard tile shape of a reserved multisampled texture (`GetResourceTiling`) equals the engine block for 1x and 4x at every element size (1 B 256×256/128×128 … 16 B 64×64/32×32): 40 textures, 4 sizes each. The tile count equals the engine's size for the 28 that D3D does not pack (a subresource smaller than a tile in either direction is a packed mip on D3D). D3D12 refuses 2x and 8x reserved textures (E_INVALIDARG): SKIPPED, not passed.
    - Independent, published: `msaa_block_shapes_equal_the_d3d11_3_published_divisors`. D3D11.3 functional spec 5.9.2.8.2 divides the one-sample tile by 2×1, 2×2 and 4×2 for 2, 4 and 8 samples. It says only 1 and 4 are required for tiled resources ("2, 8, and 16 are shown for future consideration"; no 128 bpp with MSAA). Both engines' blocks and sizes match for 68 layouts (element sizes 1–8 B × 1/2/4/8 samples, 16 B × 1; modes S, D, Z, R). Labelled assumptions: that the console's multisampled tile is D3D's standard multisampled tile, and that D/Z/R share the S shape (addrlib's thin-block rule). 16 samples are refused by both engines.
    - Parity: the 40,000-description planes test already draws MSAA (1 in 5, including invalid 3 and 16 samples): same refusals, sizes and alignment.
    - **Defect found and fixed (production, `texture.rs` `staging_with_budget`).** A multisampled title texture sampled by a list got a staging buffer, and a buffer-to-texture copy was recorded into its multisampled host copy, which D3D12 forbids. The list failed to close (E_INVALIDARG, "host GPU failure") and the process aborted (0xC0000409). It now refuses like XOR: logged once ("multisampled texture contents not uploaded"), no staging buffer, no copy; the host copy keeps what the host renders. The upload-ahead path goes through the same function. Test `sampled_tests::a_multisampled_title_texture_is_never_staged_or_copied_from_title_memory` (4x RGBA8 render targets, `SW_64KB_S`/`_D`, 2 lists each): no staging, no copy, no detile refused, device alive, ownership back at baseline. It passes with `VICTORY_PRELUDE_UPLOADS` 0 and 1, and it aborted the process before the fix. Not shown that the title reaches this path: a host-rendered target returns earlier (`host_wrote`).
    - Mutations (Fortran, rebuilt, restored byte-identical and touched): 2x/8x made width-first (caught: the 2x block); the sample factor dropped from the size (caught: the published and the D3D12 tile counts).
    - Results: clippy `-D warnings` 0; gpu lib 517/0/62 default (one run had `descriptor::tests::records_copied_as_bytes_are_made_at_the_next_sync` fail; 3/3 alone and 2/2 full runs then passed, so it is recorded as a parallel flake, in code this change does not touch), 522/0/62 scheduler + hybrid-preload; hardware group 87/0; ctest 17/17.
    - Bundle `target/texture-nuke-native-20261210-183958224`: exe 3ABA901A…, descriptor DLL ED08F46F…; `--help` 0, `-Check` 0. Not run in game.
  - **Depth/stencil second planes (2026-12-10 17:05).** New Fortran `wombatvi_wtl_planes_v1` (`texture_layout.f90`, `wtl_texture_desc`/`wtl_plane` in `texture_layout.h`). It builds every data plane of a title texture: the first plane in the console element size from the native format table, then for formats whose stencil the console keeps apart (19–22, 44–47, 118–120) a 1-byte stencil plane of the same extent, mips and mode, at the next multiple of its alignment. It returns the total size and the largest alignment; mips 0 means the full chain.
    - Parity: `fortran_planes_equal_the_rust_texture_for_random_descriptions` (40,000 random descriptions; 16,647 valid, 9,467 with a stencil plane). Same refusals, plane count, stencil flags, offsets, size and alignment as `Texture::new`, every layout field, and element addresses for 3,492 small planes. The allocation-free `extent` is checked too. Not independent: both derive from addrlib.
    - Independent footprint: `depth_and_stencil_planes_are_whole_64k_tiles_of_the_spec_shapes`. 3,000 D32S8, D24S8 and D16S8 textures (2D, arrays, single mip larger than half a tile) in every 64 KiB mode the engine takes (9, 10, 24–27). Each plane is whole D3D11.3 tiles (32 bpp 128×128, 16 bpp 256×128, 8 bpp 256×256); the stencil starts at the depth end rounded to 64 KiB; the alignment is 64 KiB. Labelled assumption: the 64 KiB block shape depends only on element size for the Z/D/R modes (addrlib), as the spec shows for standard swizzle. Plain Z (8) and R (11) are refused by both engines.
    - Host: `d3d12_plane_footprints_hold_the_guest_depth_and_stencil_planes` (real D3D12 device, RTX 4070). For 1,500 textures, D3D12's footprints of plane slice 0 (R32_TYPELESS, format 39) and plane slice 1 (R8_TYPELESS, format 60) of the host D32S8/D24S8 hold all 34,910 guest plane subresources (`upload_check`). Console D16+S8 (118, hosted as D24S8) has its stencil plane held and its 2-byte depth plane refused with status 8 (500 of 500), as documented: the host renders those planes and nothing uploads them.
    - Mutations: a 2-byte stencil plane was caught by all three tests. The stencil offset without rounding survived: no valid description in more than 21,000 tried has a depth plane size that is not already a multiple of the stencil alignment. That mutation is equivalent on reachable inputs; recorded, not hidden.
    - Production: `resource.rs` `footprint()` (the title's allocation size and alignment, asked at creation and by the memory counts) now takes size and alignment from `wtl::extent` (Fortran, no allocation). The Rust `Texture::new` stays for `texture_layout` callers, which use only `planes[0]`. It is retired together with the P0.2 walk.
    - Cost (`planes_cost`, release, best of 5, 5 runs), Rust `Texture::new` vs Fortran `extent`: 1920×1080 D24S8 75–82 vs 49–51 ns; 2048² BC7 chain 112–123 vs 89–90 ns; 512² RGBA8 ×6 109–118 vs 83–85 ns. That is 24–35% less; synthetic. The full plane set (`planes`, test only) is at parity (78–119 ns).
- [x] ~~Use D3D12 `GetCopyableFootprints` for host footprints; never equate guest layout to host layout. Check overflow before allocations/pointer arithmetic.~~
  - Production already took host footprints from `GetCopyableFootprints` (texture.rs staging). Guest layout is separate: the engine's mips and pitch.
  - `detile` checks every copy against the buffer lengths.
  - `upload_check` uses 64-bit arithmetic and validates Offset/RowPitch alignment and bounds before any write.
  - Staging pieces are 512-aligned (`pool.rs`).
- [x] ~~Test every subresource independently, including 1x1/2x2/3x3, odd/non-square and large dimensions, full chains, compressed small mips, padded source/destination rows, nonzero offsets and exact allocation boundaries.~~
  - GPU fixture `rta_upload_gpu` (`native/texture_layout/upload_gpu_check.cpp`; C++ for D3D12/COM, FXC cs_5_0, default ctest, no device = SKIPPED 77). Covered:
    - RGBA8 37×23 ×6 mips and 3×5 ×3 mips;
    - array 3 of 50×31, cube 32×32 ×6 mips, volume 19×13×7 ×3 mips;
    - linear 33×17;
    - BC1 68×44 ×7 mips (down to 1×1 blocks), BC3 array 2 of 64×40 ×5 mips;
    - RGBA16 33×17.
  - Each texture is detiled by Fortran into the D3D12 footprints, 1536 bytes into an upload buffer, copied to a texture, and read back. Results on the RTX 4070: every row equal; the six RGBA8 cases also equal through HLSL `Load` on every mip, slice and depth slice; row padding and leading bytes untouched; tampered footprints refused with the expected status (1, 2, 3, 4, 5, 6, 7, 8, INVALID).
  - Negative control: one subresource detiled 4 bytes late gives 24 mismatches.
  - Two failures during development were test bugs, fixed in the test: the volume shader lacked a depth bound, so threads raced into the next mip's output; a scripted edit dropped a line.
  - Exact allocation bounds: `detile` gets `total - Offset` and the last row is unpadded; `upload_check` status 6 is exercised.
  - BC is checked by compressed-byte readback, not sampling: decoding stays with the GPU.
- [ ] Integrate verified native calculations in production; remove superseded Rust arithmetic; benchmark equivalent inputs.
  - Integrated, 2026-12-09: `texture.rs` staging creation runs `wtl::upload_check` once per staging texture. Misfits are counted in `texture::wtl::UPLOAD_MISFITS` and logged once per status ("P0.3: a host upload footprint does not hold its guest subresource"). The upload is unchanged (evidence, not a correction). The same engine layout seeds the detile cache, so there is no second layout build.
  - ~~Open: retiring the Rust `Layout` mip/pitch arithmetic. It still serves `read_from`/`bytes_from`, the walk fallback and the other callers, and is retired together with the P0.2 walk after the owner's detile A/B.~~ Superseded 2026-12-11:
  - **PARTIAL (2026-12-11 02:33), staging upload path on the engine.** New Fortran `detile_check` (`wombatvi_wtl_detile_check_v1`; `detile` runs it first, so they cannot drift). Production moved off the Rust `Layout`: the pre-write check in `detile_into_staging`; staging creation (levels and bytes read, footprint check, detile cache from one engine layout); `fill_plane` (movie planes, `wtl::detile`); `unchanged`, `title_span`, `resource::read_from` (takes the engine layout), `base_level`, `placed_bytes_from` (`resource::native_layout` → `wtl::first_plane`, `wtl::bytes_from`).
    - Evidence: `read_from_equals_the_rust_rule` (40,000 random descriptions, 16,761 valid; plane 0 field for field, plane count, refusals, `read_from` and bytes for view starts 0..=17); `fortran_detile_equals_the_rust_walk` asserts the native check gives the detile's own code for all 34,166 calls and short sources; mutation (short-source refusal dropped from the check) caught. gpu lib 518/0/62 and 523/0/62; clippy 0; hardware texture/pool/resource/retire 23/24 + relay-flight PASS in its own configuration.
    - Still Rust: ~~`Staging.layout` (description)~~ (engine, 2026-12-11; a Rust `Layout` is made on demand only for the diagnostics reference walk and the hybrid `cached_detile_plan`); ~~`resource.rs` registry/alias guest layouts~~; XOR/`render_xor` (`title_texture`, texback); ~~`texture/ahead.rs:1043`~~ (a `cfg(test)` reference, kept); test references. `fill_plane` has no direct test beyond detile parity; `first_plane` cost not measured.
  - [x] ~~resource.rs registry/alias guest layouts, upload-readable checks and memory-report walk on the engine (2026-12-11).~~
  - [x] ~~`Staging.layout` on the engine; Rust `Layout` only on demand (2026-12-11).~~
  - [ ] `title_texture`/texback (`render_xor`): BLOCKED, no independent XOR source; parity-only port is an owner decision.
  - [ ] Hybrid plan executor: fastest measured detile (C++/AVX2, byte-equal to Fortran); its runs from the engine instead of Rust `Layout::detile_plan`, then default with owner sign-off.
  - **PARTIAL (2026-12-11 19:48), production hybrid plans on the Fortran engine (opt-in; owner gameplay pending).** `Staging` now asks `texture::plans::cached` (new `crates/wombatvi-gpu/src/texture/plans.rs`) for its plans: Fortran lists (`wombatvi_wtl_detile_plan_v1`) → C++ executor (`fox_detile_create_v1`). **No Rust `Layout` is made on the staging path** (`Staging::reference` and `WtlDesc::to_rust` are now `diagnostics`/test only). The pointer-keyed Rust cache `Layout::cached_detile_plan` is **deleted**; Rust `detile_plan`/`detile_lists`/`detile` stay as the test and diagnostics reference, Rust BC7 stays the fallback. Still opt-in: `VICTORY_NATIVE_DETILE` (launcher `-NativeDetile TILL`, default FRAN) with the `hybrid-preload` feature.
    - Key (`PlanKey`): pattern, element bytes, alignment, block width/height, mip width/height/pitch/tail_x/tail_y, slice base (`slice*slice_size + mip offset`, checked ≤ 2^62) and staging row pitch, i.e. every value the Fortran `detile_plan` reads. Refusals the key does not hold (mip/slice outside, PAT_NONE, 3D, depth ≠ 1, extent > 16384, offsets near 2^63) are checked first, in the engine's order. FIFO of 256 plans, lock not held while a plan is made, poison-tolerant; stats (hits/misses/refused/evicted, executor bytes via new `fox_detile_bytes_v1`) logged with the publication-latency line when the switch is on.
    - Hardening: Fortran `detile_plan` now refuses layouts not from the engine (element size not 1–16 power of two, pattern outside S/D/thick/linear, alignment not a power of two in 256..65536, negative or huge extents/tails/pitch, slice base past 2^62) before indexing its bit tables; the Rust wrapper refuses extents > 16384 before allocating and passes the requested capacities, not `capacity()`.
    - Evidence (release): `plan_key_covers_every_input_the_engine_reads` (3,000 subresources × 16 single-field changes: 41,723 new keys, 6,277 same key with identical lists; 7 unread fields change neither); `plan_key_refuses_only_where_the_engine_does` (16,775 keyed, 86,760 refused, none hiding a plan); `plan_abi_boundaries_are_refused` (exact capacities, short/negative capacities, guard words untouched, bad mips/slices, 14 corrupt layouts, 2^62 base); `cached_plans_equal_the_rust_reference_walk` (4,616 subresources byte-equal to the independent Rust walk); `plan_cache_shares_by_key_and_is_bounded`; `plan_cache_is_safe_under_concurrency` (16 threads × 400 lookups, bytes checked); parity 16,729/67,255 and executor 2,981 unchanged after the hardening. Mutations caught and restored byte-identical: `tail_y` dropped from the key (caught by the key test **and** end-to-end by the Rust-walk test); Fortran slice-overflow guard removed (boundary test). Hardware (RTX 4070): `known_blocks_survive…` and `odd_sizes_and_array…` 2/2 on the production plans; texture hardware group with `VICTORY_NATIVE_DETILE=1` 24/25 + relay test PASS alone with its required `VICTORY_RELAY=2 VICTORY_RELAY_COPY=1` (with and without the switch).
    - Benchmark `hybrid_production_path_cost` (ignored; 2 runs, medians of 9; warm, synthetic): executor vs direct Fortran detile, mip 0 of 2048²/4096² textures 0.97–1.41× (memory-bound; one run of RGBA8 2048² mode 1 had the executor 4% slower); small mip chains (256² ×9, BC1 1024² ×11) executor 5.7–11.4 µs vs Fortran 13.1–31.8 µs per chain (2.1–3.9×). 1×1 call: executor 4 ns vs Fortran detile ~610 ns (fixed per-call cost of the Fortran detile: the gap on small mips). Miss (lists + create + drop) 2.6–7.1 µs per large texture, 13–16 µs per 64 KB-mode mip chain; hit 0.05 µs per subresource; plan memory 5–18 KiB per texture (≤ ~192 KiB for a 16384-wide subresource; 64 MiB executor budget, refusal falls back to the Fortran detile).
    - Decision recorded: the C++ executor **stays** (measurably faster, never slower beyond run-to-run noise). Optional follow-up: cut the Fortran detile's ~0.6 µs fixed cost, then re-measure; only then could the executor be reconsidered.
    - Bundle `target/texture-nuke-native-20261211-194824352` (56e88aa + uncommitted; `-Diagnostics -CheckNumerics`; exe 21F97C08…E21D, fox_bc7_entropy 86254D4B…CA0E6C, descriptor_live D0670DCB…65A9; exports `fox_detile_bytes_v1`, `wombatvi_wtl_detile_plan_v1` verified; bundled `-Check` exit 0, "Native texture detile FRAN"; with `-NativeDetile TILL` "TILL"). Baseline `-20261211-185447739` untouched (exe F5120984…EE83D). Not run in game.  - **PARTIAL (2026-12-11), hybrid plan lists in Fortran, prepared, production NOT switched.** New `texture_layout.f90` `detile_plan` / C ABI `wombatvi_wtl_detile_plan_v1` (header documented): caller-owned `rows(height)` and `runs(2, width)` arrays, no allocation in Fortran; refuses like Rust `detile_geometry` (INVALID bad mip; UNSUPPORTED PAT_NONE, 3D, depth ≠ 1, slice outside, extent > 16384, block > 1024 or not a power of two; CAPACITY when the arrays are short). Rows = Rust `base + row(y)` (= engine `address(0,y) − col0`, `tail_y` included), runs = absolute `column(x)` merged when contiguous. Rust `Layout::detile_lists` (ungated, `doc(hidden)`) is the reference; `detile_plan` uses it.
    - Evidence: `fortran_detile_plan_lists_equal_the_rust_lists` (8,000 random descriptions, every mip, slices 0/1/last/outside): 16,729 planned (513,669 runs) and 67,255 refused alike. `the_executor_on_fortran_lists_equals_the_fortran_detile` (`hybrid-preload`): the C++ executor fed Fortran lists is byte-equal to `wtl::detile` on 2,981 subresources. Mutations caught (`− col0` removed; `tail_y` removed), each restored byte-identical. Benchmark `detile_plan_list_cost` (ignored, 5 runs, release): Fortran 2.36–3.05 µs vs Rust 4.03–4.33 µs per plan (first Fortran version was 10.1 µs; fixed with a per-texture row table and no zero-fill in the wrapper).
    - Implications before switching (owner decision): (1) the Rust `cached_detile_plan` key includes a `pattern` pointer, so the cache needs a key from engine fields or moves to the C++ executor; (2) the per-`Staging` Rust `Layout` (`Staging::reference`) would no longer be made on the hybrid path, only for the diagnostics walk; (3) a cache miss makes two DLL calls (Fortran lists, then C++ `fox_detile_create_v1`) instead of one; the lists are copied once into the executor's 64 MiB budget, as now; (4) capacities rows = height, runs = width remove the Rust `MAX_RUNS` limit dependence; (5) failure stays safe: no plan or a refused `execute` falls back to the Fortran detile. Rust stays the independent reference and test oracle.
  - **PARTIAL (2026-12-11), resource.rs on the engine.** `guest_layout` (registry/alias plans) takes the engine's plane-0 `WtlDesc`; new `upload_readable` replaces both `texture_layout(..).is_some_and(!xor)` checks (tiled partial upload, block-cut placement); the memory-report walk reads the engine layout. `read_from_equals_the_rust_rule` now asserts the engine description equals the Rust plane's (16,761 valid). gpu lib 518/0/62 and 523/0/62; clippy 0; hardware texture/pool/resource/retire 23/24 + relay-flight PASS alone. Not measured; no bundle; not run in game.
  - **PARTIAL (2026-12-11), `Staging.layout` on the engine.** `Staging.layout` is the engine plane-0 `WtlLayout`; creation makes one engine call; levels, sizes, movie-plane test, detile and logs read it. The Rust `Layout` is made only on first use (`Staging::reference`) for the opt-in hybrid plan and a traced texture's reference walk. `wtl::addressable_layout` deleted; `wtl::layout`/`WtlDesc::of` test-only. Round-trip `WtlDesc::to_rust` asserted (16,761). clippy 0 on three feature sets; gpu lib 518/0/62 and 578/0/62; hardware 23/24 + relay alone PASS; hybrid sampling 2/2; texture hardware with `VICTORY_NATIVE_DETILE=1` 21/22 (relay). Left: `title_texture` (`render_xor`).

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
  - **PARTIAL (2026-12-09): failed-detile stale bytes.** Mechanism (source): `detile_into_staging` set `dirty` first; a walk failure returned with `dirty` still set, so the submission check (`claim_upload`) copied a partly written staging buffer — the failed and later subresources held whatever the buffer held before (for a pool piece, another texture's bytes).
  - Fix (`crates/wombatvi-gpu/src/texture.rs`): `Staging::incomplete`. A failure sets it and clears `dirty`; `claim_published` refuses to claim it at submission, and the record-time path does not record the copy. The host texture keeps its last complete generation; the first complete detile is still the first upload. Counted in `DETILE_FAILED`; the warning now carries the descriptor.
  - Test: `prelude_upload_tests::an_incomplete_generation_is_never_published` (fail → nothing claimed twice; success → first upload; later failure → nothing; success → reupload). wombatvi-gpu lib 503/0/42.
  - Not shown: that SKIN/PHONE hit this path. A texture that never detiles now shows the host copy's initial contents instead of foreign bytes. Owner log: count "texture not detiled: this generation is not uploaded".
  - Correction (P0.5 audit): pool pieces are zeroed when reused (`pool.rs` `staging`, `again`), so the stale bytes are this texture's previous generation or zeros, not another texture's.
  - ~~Gap: a copy already recorded at record time, followed by a failed refresh at submission, still runs on the mixed buffer (old/new generations).~~ **Closed (2026-12-09 20:03):**
    - Every subresource is now checked before any is written (`Layout::detile_check` in wombatvi-formats). It is the same `bounds` function the walk runs first, so the two cannot drift.
    - A refusal leaves the buffer whole (last complete generation, or zeros) and does not store the on-demand level judgement. A copy already recorded therefore uploads one consistent generation.
    - Tests:
      - `detile_check_refuses_exactly_what_detile_refuses`: 2D, arrays and 3D; LINEAR, 64KB_S, 4KB_S and XOR; short source, destination and pitch; slices or mips outside. A refused detile writes nothing.
      - `fortran_detile_equals_the_rust_walk` now also asserts that the check agrees with the Fortran path, which production tries first.
      - formats 56/0/7, gpu 501/0/42.
    - Bundle `-200319102`. Owner logs 18:30 and 18:37 (bundle `-182642444`, 1,273 + 6,054 frames): 0 detile failures, so not the SKIN mechanism in those runs.
  - Open: concurrent-write fixtures, dirty-range invalidation, publication before dependencies.
- [ ] Identify actual SKIN and PHONE resources and first wrong stage. Do not hardcode capture-specific addresses. If input already wrong, inspect source/storage; if layout wrong, correct layout; if staging/GPU differs, investigate copies and synchronization; if bytes correct but samples wrong, investigate views/format; if samples correct, narrow to material/shader.

## P0.5 — Texture registry, staging and ownership

- [x] ~~Audit actual GPU.RESOURCE/WATCH/DESCRIPTOR completion; reuse authoritative existing registry, alias and descriptor infrastructure. No second permanent ownership database.~~ Audit 2026-12-10 17:10 (source; no roadmap defines these as named milestones, so the three layers were audited as they stand):
  - **RESOURCE: partly native.** Native: the texture registry (`native/texture_registry`, C++; host-written flags, placement and alias identity, guest layouts, copy plans, GPU journal; only textures the host renders to or writes are marked, `resource.rs` ~3699); placed views (`wombatvi_texreg_placed_*`); title backing memory (`wtr_backing_*`); host-copy and staging-buffer COM references (`wtr_com_*`); staging records, generations, pool, pins and fence retirement (C17); layout, planes and format math (Fortran). Still Rust: the `Resource` object (title-facing COM wrapper: description, heap, `Hosted` host-copy state and its idle let-go), the `TEXTURES` set of every live texture (`resource.rs` ~1650; the sweeps walk it under its lock, and `Drop` removes a texture before it is freed), `REPLACED`, and the `HELD`/`KINDS` counters.
  - **WATCH: Rust.** `watch.rs` (about 6,000 lines: write-watch through ntdll, title-memory guards and faults, `title_memory_reading`) has no native counterpart yet.
  - **DESCRIPTOR: occupancy native, ownership Rust.** `descriptor/host/native_allocator.rs` (DESC.NUKE: C++ occupancy allocator) and `guest_map.rs` are native. `descriptor/host.rs` (about 9,000 lines) keeps slot, resource and list ownership and its own tables (spans, flips, pending and waiting sets), as its module doc says.
  - **No second permanent ownership database.** TEXTURE.NUKE's native tables replaced Rust ones and hold facts nothing else holds: the staging owner (texture → staging record) replaced the Rust `STAGING` map, and the pool, generation and retire queues replaced their Rust originals. `TEXTURES` and the native registry are different sets (all textures vs those the host writes), removed together in `Drop for Resource`.
  - Next candidates (not P0.5 texture staging; recorded for P0.8 and RUST.FRÅN): the `TEXTURES` index, as a native registry flag for every texture with a snapshot-and-retain walk, so no sweep runs under a native lock; the write-watch (C17); descriptor slot ownership.
- [ ] Establish C17/C23 (C++ only where D3D12/COM justifies it) identity/generation, physical backing, native staging ownership, COM reference ownership, recording/submission pins, multi-queue fence retirement, deferred destruction, rollback and alias reuse safety.
  - **PARTIAL (2026-12-09 21:19), deferred destruction and fence retirement in C17:**
    - New `native/retire_queue/retire_queue.{h,c}` (in `wombatvi_descriptor_live`). Since 21:37 it is sharded: each retiring thread owns a shard, adopted again after the thread exits. A shard holds one single-producer line of 4096-entry segments per timeline (up to 16; one used now, the host submission numbers). Retire takes no lock: it writes entries and publishes them with a release store. take_due takes the queue's lock (SRWLOCK; pthreads elsewhere), copies runs of published, due entries, and hands segments it has read to the end back on a lock-free spares stack, so a steady state allocates nothing. The queue also makes the "release now or wait" decision (no lag and `started <= finished`), the lag arithmetic (saturating) and the counts.
    - The queue never touches an object. Each comes with its release function (a COM Release, a Rust drop), which runs outside the lock.
    - Production callers: `host.rs` `retire`/`retire_resource`/`retire_resources` (every deferred release of title-freed textures and descriptor slots' old resources, about 20,000 a frame) and `bury` (three call sites, unchanged) through `host/retire.rs`. `bury`'s helper thread, the `VICTORY_BURY_ASIDE`/`BURY_MOST` policy and the diagnostics timing are kept. Due items release on drop, as the `Vec` did.
    - Replaced Rust: the `RETIRED` `VecDeque`, the `Retired` enum and its `Send` impl, and the `RETIREMENTS` counters (the device-removal line now reads the queue's stats, plus "still waiting").
    - Evidence:
      - ctest `retire_queue`: hand cases; 30 x 4000 random operations against a plain model of the replaced Rust queue; ring growth and wrap; destroy releasing what is left; 2 retiring threads and 1 taking, 400,000 objects each released exactly once.
      - Rust test `host::retire::tests::retired_values_are_dropped_when_their_submission_finished` (a private queue).
      - Negative control `value <= due` → `<`: both fail.
      - The first try of that control hung both consumers ("more" with nothing given). Both now stop: the C check counts it as a failure; production `take_due` logs once and leaves it for the next submission. `n` is clamped to the room given.
    - Measured (21:37, sharded): 5.4–5.5 ns per object (retire 3.7–3.8 + take/release 1.7) against 10.1–10.7 ns for the replaced Rust `Mutex<VecDeque>` (retire 7.9–8.3 + 2.1–2.4). That is 47–50% less time, about 1.9× the throughput, or about 0.11 ms against 0.21 ms per 20,000-object frame. Release build, single thread, uncontended, best of 5, 4M objects, 3 runs. This supersedes the 21:25 mutex version (13.2 ns, +26%). Not measured under contention or in gameplay.
    - Semantic change: order is kept within a thread's shard, but no longer across threads. Nothing is ever released before its submission finished (checked by the concurrent test and the model differential).
    - Queue-timeline audit (2026-12-09 22:10). The copy queues are: upload-ahead workers (`texture/ahead.rs` `Worker::copy`), the relay fetch (`host.rs` ~5960), the aside copy (`host.rs` ~290) and the descriptor one-shot (`descriptor/host.rs` ~452). The compute queue is `host/awake.rs`. Each of them signals its own fence and waits for it on the submitting thread before releasing anything. Upload-ahead jobs hold their texture, staging and pool lease (`Arc<Job>`) until then. No deferred release depends on a non-graphics queue today, so the retire queue's 16 timelines stay unused beyond the graphics one. A per-queue timeline becomes necessary only when one of these submissions stops waiting synchronously; it is not built speculatively.
  - **PARTIAL (2026-12-09 23:35), recording pins in C17:**
    - New `native/retire_queue/pin_set.{h,c}` (in `wombatvi_descriptor_live`; `wombatvi_wps_{create,pin,release_all,count,destroy}_v1`). A growable array of (object, release function) pairs; it owns one reference per pin and releases them in pin order. Its storage is kept across `release_all`. Single recorder at a time (the list's lock), no internal lock.
    - Production callers: `host/pins.rs` `Pins` (FFI; COM references released through `IUnknown` from the raw pointer). `host.rs` `Deferred.pins` replaces `Deferred.kept` (`HostList::keep`, `bind_pipeline`'s pipeline and root signature) and `Deferred.uploads` (`hold_upload`; only a count stays for `ALIVE`). `HostList::reset` releases the pins (same point as before: after the list's last submission finished) and keeps the native set for the next recording.
    - Replaced Rust: the `Vec<IUnknown>` and `Vec<ID3D12Resource>` holders and the `cast::<IUnknown>` QueryInterface per kept object (now one AddRef).
    - Evidence: ctest `pin_set` (refusals, pin order across growth, reuse, destroy of a non-empty set, 200,000-step model differential, exactly-once release); Rust `host::pins::tests` (order; real COM reference counts with a DXGI factory). Negative control (release in reverse order): both fail; source restored byte-identical. `production_upload_tests` on the card passes.
    - Measured (`pins_cost`, release, 64 objects per list, best of 5, 3 runs): with real COM references 9.7–9.9 ns per object against 10.5 ns for the replaced Rust (5–7% less time). Container mechanics alone: reused set 2.7 ns vs `Vec` 2.8 ns; a fresh set per list would be 4.8 ns (hence the reuse).
  - **Fixed (2026-12-09 23:43), failed submission waits:** in the synchronous submit (`host.rs`, the `groups` loop) and in the settle of flights sent ahead, a failed `Signal`/`SetEventOnCompletion` only warned, then `FINISHED` was stored and the lists landed or reset as if the card had finished. Retired objects, pins and staging could then be released or reused while the card still ran the lists. New `finished_after_failed_wait`: device removed → nothing more runs; signal queued (event failed) → poll the fence to its value; signal failed on a live device → `fail` (the end cannot be known). Test `host::failed_wait_tests` (real device; CPU-signalled fence 60 ms later; refusal without a signal); mutation (return before polling) caught, restored byte-identical. The other paths already `fail` on these errors (`?` into `fail`). Not injectable in the real `ExecuteCommandLists` path without a fault hook; not seen in gameplay logs.
  - **PARTIAL (2026-12-10 00:18), alias-reuse safety:**
    - Audit (source). Every memory reuse path is released by COM reference or `Arc`, and lists hold those until their last submission finished:
      - pooled host textures: the piece comes back when the texture's last reference goes (`pool.rs` `Reclaim`); lists pin the texture (`Deferred.pins`), descriptor slots retire through the C17 queue;
      - staging pieces: `StagingPiece` drops with the `Staging` `Arc` the lists hold until reset;
      - alias copy buffers (`texture.rs` `THROUGH`): one per placed view, reused across lists, pinned by `list.keep`; `forget` only drops the map's reference. Reuse across lists on the one graphics queue is ordered by the executor's buffer barriers.
      No reuse-before-retirement found. The one weak rule: a piece given back was free again after a fixed 2.5 s (`REST`), by time only.
    - Change: the pool's rest is also fenced. New C17 `wombatvi_wsp_give_v2` (the submissions begun at give), `wombatvi_wsp_reclaim_v2` (frees a piece only when rested by time AND `finished >= fence`; FIFO, so later pieces wait behind it) and `wombatvi_wsp_fence_waits_v2`. v1 stays as v2 with fence 0 / nothing running. The three production pools (`TEXTURES`, `PC_TEXTURES`, `STAGING`) are `fenced()`; pool unit tests keep time only. Each held reuse logs "pool: pieces rested by time were held for their submissions' fence" (first and powers of two): that line in a gameplay log would be direct evidence of the hazard the time rule left.
    - Evidence: ctest `staging_pool` new fenced cases (held at the time boundary, held however long, freed at the fence, FIFO, v1 equivalence); mutation (hold disabled) caught, source restored byte-identical; Rust `pool::tests` 9/0 incl. `the_production_pools_are_fenced` and the real-device give-back test; gpu lib 510/0/47 twice; clippy `-D warnings` 0.
    - Cost: one atomic load per give and per reclaim (not measured separately).
  - **PARTIAL (2026-12-10 00:55), `Staging` COM ownership:** `Staging::buffer` (`texture.rs`) is now `crate::resource::NativeTexture`: the staging buffer's `ID3D12Resource` reference is owned by the existing native C++ owner (`wtr_com_init`/`wtr_com_drop`, `native/texture_registry`, already used for host textures; no second mechanism). Rust borrows it for `record_upload` and the two copy locations (`texture.rs` prelude copy, `texture/ahead.rs` upload-ahead copy, now passing the interface itself). Removed: the Rust COM destructor for that reference. Evidence: hardware PASS `staging_com_tests::a_staging_buffer_reference_is_held_natively_and_given_back` (exactly one reference held, same interface, released on drop; mutation without the native release caught, restored byte-identical); hardware PASS `production_upload_tests` and the odd-size/array and BC6H/cube/volume upload fixtures; gpu lib 511/0/47 default, 516/0/47 scheduler + hybrid-preload, 566/0/47 diagnostics serial; clippy `-D warnings` 0. Still Rust: the `Staging` struct itself (footprints, layout, detile state, atomics read on hot paths), its lifetime (`Arc`, held by lists until reset) and the pool piece handle (the pool is C17).
    - Not done: more timelines (needed only once a copy/compute submission stops waiting synchronously, see the audit), the COM ownership of `Staging` itself. Other `Deferred` holders (`guest_maps`, `backs`, pooled and plane uploads) stay Rust: they carry Rust-side state, not just a reference. No gameplay run.
- [ ] Use versioned C ABI with explicit lengths and status; the C-family owner (C17/C23; C++ where COM requires) owns allocations, Fortran receives bounded arrays. No exceptions crossing ABI or allocator/lifetime mismatches. Avoid fence waits under registry locks.
- [x] ~~Validate concurrent allocation/release, stale handles, aliasing, multiple queues/lists, in-flight pins, failures and exact final ownership counts. Integrate real callers; retire equivalent Rust ownership only after validation.~~ (2026-12-10 16:50: validated on hardware and natively; Rust staging ownership retired, see the STAGING.NATIVE entry below.)
  - **PARTIAL (2026-12-10), concurrency and final ownership on hardware:** new `texture::production_upload_tests::concurrent_uploads_and_releases_give_every_reference_back_exactly_once` (`#[ignore]`, hardware; run serially). It uses 4 threads × 16 title textures (64×64 RGBA8, 3 levels, `SW_64KB_S`) through the production `upload_from`. Each texture takes one of four paths:
    - an abandoned list;
    - two generations;
    - released by the title while a recorded list still names it, and the list then runs;
    - two lists recording it, run in reverse order.

    Every read-back was byte-exact. Afterwards the retirement queue is drained, and the following return to baseline: staging entries, `STAGED` count and bytes, pool `HELD` bytes, and each host copy's and staging buffer's COM reference count (exactly the probe's own, plus the pool block's).
    - Hardware PASS: alone 3/3, then 2/2 with the other texture hardware tests, then 2/2 in the texture/pool/resource/retire hardware group (70/0).
    - Mutations caught, sources restored byte-identical:
      - `forget` keeping the staging entry;
      - one extra `Arc<Staging>` kept by `defer_texture` (`STAGED` [64, 1822720] ≠ [0, 0]);
      - one extra host-copy `Arc` kept in the list's states (refs 2 ≠ 1).
    - Mutations not caught, so this test does not cover them:
      - the prelude upload path: off by default, `VICTORY_PRELUDE_UPLOADS`;
      - `Pins`: these lists hold textures through `Deferred` `Arc`s, not the pin set.
    - Test-only helpers added: `host::drain_retired`, `pool::held_bytes`, `resource::release_test_texture`. The existing single-texture test now releases its texture.
    - Not covered yet: stale handles, multiple queues (only the host's synchronous submissions), failure injection and aliasing under concurrency. *(Superseded by the entry below.)*
  - **PARTIAL (2026-12-10 01:33): stale handles, second queue, failures and aliasing on hardware.** The shared checks are `production_upload_tests::{baseline, settle}`. Four new `#[ignore]` hardware tests, run serially:
    - **Stale handles** (`a_texture_made_where_a_released_one_was_inherits_nothing_of_it`): the registry, the staging table and the lists key a texture by its address. 8 address reuses were made (141 textures made in all). The new texture inherits none of the following from the released one: its host-written registry flag (which would stop every upload), its staging entry, its host copy or its serial. The released texture's recorded list runs before or after the new texture's upload and writes only the old host copy. Read-back is byte-exact.
    - **Second queue** (`texture::ahead::tests::an_upload_ahead_of_a_released_texture_never_lands_in_the_one_on_its_address`): 8 copy-queue jobs race a host list on their texture, byte-exact. 6 stale jobs are sent before or after the new texture's first upload: they are not copied, `there()` stays false and the new contents are intact.
      - **Defect found and fixed.** In the default (non-hybrid) worker, a job whose texture was released was still refreshed from the released texture's title memory and copied into a host copy nobody uses, and it reported success (`Ok(true)`). Only the hybrid path checked `current()`.
      - Fix (`texture/ahead.rs` worker): the non-hybrid batch also keeps only `current()` jobs; stale ones are finished as not copied, before the refresh.
      - The new texture's contents were never at risk: the job writes only the host copy it holds.
      - Only with `VICTORY_UPLOAD_AHEAD` on, which is off by default.
      - Residual: a release between the `current()` check and the refresh is still possible. The job holds its `Staging` but not the resource.
    - **Failures** (`a_staging_buffer_that_cannot_be_had_leaves_nothing_and_the_next_upload_is_exact`): test-only thread-local `STAGING_FAILS` in `texture.rs`; bit 1 is the pool piece, bit 2 a buffer of its own. It is compiled out of non-test builds through `staging_fails()`. Covered with 4 threads × 12 textures:
      - with both failing, the upload is left out, nothing is kept, and the next list is byte-exact;
      - with the pool failing, 16 buffers of their own are made and given back;
      - a texture released after a failed upload was recorded leaves nothing.
    - **Aliasing** (`two_textures_over_one_title_memory_upload_at_once_and_give_everything_back`): 8 title memories, each with a UNORM and an sRGB `texture_at` view (two resources and two host copies). Both views are uploaded at once from two threads for 3 generations, byte-exact; then one is released while the other is still used. Test-only `resource::release_test_view` added.
    - Every test ends with the counts back at baseline: staging entries, `STAGED`, pool `HELD` bytes, and exact COM counts.
    - Mutations caught, all restored byte-identical:
      - registry record kept after release (flags 2 ≠ 0);
      - ahead fix removed (`Ok(true)`);
      - a failed own buffer leaking a staging count ([32, 0]);
      - a released view keeping its staging entry (16 ≠ 0).
    - Hardware PASS, RTX 4070:
      - each test alone;
      - the second-queue test 3/3;
      - the texture/pool/resource/retire group 74/0, three times.
    - gpu lib default 511/0/52 (one flake, below); scheduler + hybrid-preload 516/0/52; diagnostics serial 566/0/52; clippy `-D warnings` 0.
    - Not covered yet:
      - host-copy creation failure;
      - the relay copy queue (`VICTORY_RELAY_COPY`);
      - native `Pins` under these paths (lists hold textures through `Deferred` `Arc`s);
      - the residual window above.

      The `Staging` struct itself remains Rust.
  - **PARTIAL (2026-12-10 01:51): the rest of the validation — release window, host-copy failures, relay flights, pins. Validation of every listed case now exists on hardware. The item stays open: the `Staging` struct's ownership is still Rust, and 6 relay tests fail (below).**
    - **Release window closed (production change, `texture.rs`).** `Staging` gains `released`. `forget` (the title's release) sets it under the buffer's `last` lock, outside the `STAGING` table lock. Every read of the title memory for that buffer holds `last`: `refresh_timed` and `plane_unchanged` return without reading once it is set. A read under way therefore ends before the memory can go, and no read follows, on the upload-ahead path and at a recorded list's submission alike.
      - Test `a_release_waits_for_a_read_under_way_and_no_read_follows` holds `last` (a read under way) and releases the texture on another thread. The release waits 250 ms, then `refresh_now` reads 0 bytes.
      - Mutations caught:
        - refresh ignoring the flag read 65,536 bytes of the released texture's memory, which shows the window was real;
        - release not waiting for the lock.
      - Cost: one mutex lock per release of a texture that had staging (not measured).
    - **Host-copy failures** (`a_host_copy_that_cannot_be_made_leaves_no_piece_and_nothing_behind`). Test-only `resource::HOST_COPY_FAILS` injects E_OUTOFMEMORY on a thread: bit 1 is the pool placement (`pool.rs`, after the piece was taken), bit 2 the committed fallback. 4 threads × 9 textures:
      - 12 controls (in a pool block);
      - 12 where placement fails (committed copy, byte-exact);
      - 12 refused (no host copy, nothing staged).

      New invariant `pool::texture_bytes_unaccounted`: block bytes taken, minus resting bytes, minus `HELD`, is unchanged. A mutation where the failed placement does not give its piece back was caught (589,824 bytes).
    - **Relay flights** (`uploads_in_the_relays_flights_survive_releases_in_the_air_and_give_everything_back`): `#[ignore]`, wants `VICTORY_RELAY=2 VICTORY_RELAY_COPY=1` and a process of its own. Uploads are sent as flights through test-only `host::execute_flight`/`settle_flights` (`execute_own`, not waited for). 2 threads × 16; 32 flights. Half the textures are released while their flight is in the air; half are read back byte-exact after landing. Counts come back.
      - It also passes with the relay off: flights exist without the relay, so this does not prove the relay changed anything.
      - The relay's copy queue carries card-written buffer fetches, not texture uploads.
    - **Relay's own tests**, run in their documented configuration, each in its own process:
      - 5 pass: `copies_stand_where_the_list_has_them_{on_the_card,mixed,in_pc_memory}`, `copy_draw_copy_draw`, `card_steps::a_copy_behind_a_flight_reads_what_the_flight_wrote`.
      - 6 FAIL: `a_result_caught_in_between_is_put_right`, `the_check_finds_an_undeclared_write_undone`, `writes_through_picked_views_come_back`, `declared_writes_beside_the_titles_own_stay` ("the copy is in the card's memory"), and `each_submission_reads_its_own_copy_{on_the_card,in_pc_memory}`.

      They fail with `VICTORY_UPCOPY_CHECK=1` as well. These are shadow-buffer placement preconditions. No uncommitted change touches `shadow.rs`, `inplace.rs`, `upcheck.rs` or the `host.rs` calls they use. A HEAD baseline was not established: the HEAD worktree build had no native DLLs. Not P0.5 texture ownership; recorded, not fixed.
    - **Pins** (`a_lists_pins_hold_one_reference_each_until_reset_or_drop`): native `pin_set.c` through `HostList::keep` on real lists and COM objects.
      - One thread, exact: +3 held through a submission, 0 after the reset, +1 each after re-pinning, 0 on drop.
      - Then 4 threads × 64 lists, 869 pins over 8 shared buffers, with lists reset and reused, submitted, or dropped: every reference back to the owner's.
      - The two earlier-surviving mutations are now caught: reset without `release_all` (4 ≠ 1) and drop without destroy ([2, 2] ≠ [1, 1]).
    - Results:
      - texture/pool/resource/retire hardware group 77/0 twice;
      - relay-flight test 3/3;
      - gpu lib 511/0/56 default, 516/0/56 scheduler + hybrid, 566/0/56 diagnostics serial;
      - native ctest 16/16;
      - clippy `-D warnings` 0.
  - **Relay regression traced (2026-12-10 02:40): no code defect, inherited from 56e88aa. Relay execution now positively asserted.**
    - Baseline: detached worktree `G:\fortran\WOMBATVI-baseline-56e88aa` (the last commit), with its own native DLLs (CMake/Ninja, the same options as `texture-nuke-native-build`) and its own Rust test binary. Each test runs in its own process with the same settings (scratch runner `relay11.ps1`).
    - A first baseline "11/11 PASS" was empty. Without `WOMBATVI_AGILITY_DIR` the baseline had no D3D12Core 1.620, `host()` was `None`, and every test returned at once (0.00 s). With Agility, the baseline fails the same 6 tests at the same lines as the current tree. So the failures are inherited, not introduced.
    - Cause: the tests' `ignore` text named stale settings.
      - Their copies are 4 MiB, but `card_limits` puts copies on the card only from 16 MiB on a ≤12 GiB budget (the RTX 4070's 11,788 MB). Measured: `card_room_for size=4194304 least=16777216`. Fix: `VICTORY_CARD_BUFFERS_MIN_MB=4`, which is the default on 16 GB cards.
      - `a_result_caught_in_between_is_put_right` also needs `VICTORY_FETCH_CHECK=1` (its own assert says so). Without it, 11 of 12 results are wrong.
      - `writes_through_picked_views_come_back` needs `VICTORY_PICKED_WRITES=2` (stage 2 lands; 1 only declares). With it, the writes are found from round 4.
      - `each_submission_reads_its_own_copy_in_pc_memory` passes with `VICTORY_CARD_ALL=1`.
    - With the corrected settings: baseline 56e88aa 11/11; current tree 12/12 three times (36/36, the texture relay-flight test included).
    - **Positive relay evidence.** New test-only `host::relayed()` returns the relay thread's landings and flights landed (`RELAY_STATS`, not reset in a test process), plus fetches run on the relay copy queue (`RELAY_COPY_FETCHES`, `#[cfg(test)]`). `host::relay_ran(before, copy)` asserts that flights landed and, with `copy`, that a copy-queue fetch ran. All 12 relay tests end with it. Copy-queue fetches are required in 6 tests: `a_result_caught…` 23, picked views 9, `copies_stand…{on_the_card,mixed}` 324–382, `copy_draw_copy_draw` 1, `declared_writes…` 1,311–1,318.
      - Control: the texture relay-flight test with `VICTORY_RELAY=0` now FAILS: `[0,0,0] -> [0,0,0]`, "relay NOT TESTED". Before, it passed with the relay off.
    - **Open, not a pass:** with `VICTORY_CARD_ALL` off (the default), a one-sided copy in PC memory is read by every submission in the air after the title's copies were put in at preparing. 12 of 18 reads return the last submission's bytes, at 56e88aa as well. This is `card_all`'s documented limit. Fixing it means changing a production default (doubling small copies) or the preparation order, and it needs an owner gameplay A/B (`-More @{ VICTORY_CARD_ALL = '1' }`). Not changed.
    - Results after the edits (test-only, plus one `#[cfg(test)]` counter in `relay_card_back`): gpu lib 511/0/56; clippy `-D warnings` 0.
  - **STAGING.NATIVE validated (2026-12-10 16:50): native staging ownership is authoritative.**
    - C17 `native/staging_pool/staging_owner.{h,c}` owns the table from a title texture to its staging record, every record's reference count (table, lists, upload-ahead jobs), accounting (records, bytes, entries), the idle sweep and the release window. Rust `texture/owner.rs` `Staged` is a thin handle (retain/release). Retired Rust: the `STAGING` map, `STAGED`, `Arc<Staging>` holders, the `released` flag. The `Staging` payload (footprints, layout, detile state) stays Rust data, dropped by the owner at the last release. Generation state (`staging_generation.c`), pool (`staging_pool.c`), pins and fence retirement were already C17.
    - Release window: an atomic reader count per record (seq_cst). `forget` marks the record released, then waits for reads under way; a read begun later is refused. Rust takes the gate only right before a title-memory read.
    - Defect found and fixed during validation: an eager `then_some(ReadGate(..))` ended a read never begun (0xC0000264 under gdb, 0xC0000374 outside).
    - Acceptance evidence:
      - No premature reuse: pool rest fenced (00:18), retirement C17 and fence-gated, counts back at baseline in every hardware test.
      - No reads after release: hardware release-window test (refresh after release reads 0 bytes; read during the wait refused); native `release_race` (400 releases, ~76 M racing reads, 0 overlaps).
      - No lost or duplicated ownership: exact staging records/bytes, pool `HELD`, COM counts back at baseline (concurrent, stale-handle, second-queue, failure, aliasing, host-copy-failure, pins tests).
      - Exact GPU readbacks: byte-exact in all of those tests.
      - Relay execution positively verified: 12 relay tests × 3 = 36/36 with relay counts asserted.
    - Mutations caught: native (forget not waiting; check before counting) and Rust (forget only unstaging; `Staged` drop leaking; refresh ignoring the gate).
    - Results: hardware group 77/0 ×2; ctest 17/17; gpu lib 511/0/57, 516/0/57, 566/0/57; clippy `-D warnings` 0.
    - Benchmark (release, 5 runs, synthetic; native vs replica of the replaced Rust): find+drop 17.3–17.6 vs 17.3 ns; clone+drop 9.1 vs 8.7 ns; read gate 9.1–9.2 vs 6.6–6.7 ns (paid only before an actual memory read); 8-thread contended find+drop 72–82 vs 122–133 ns (38–45% less). Uncontended operations are slightly slower; recorded.
    - Build hygiene: restoring a mutated file with its old timestamp can leave ninja/cargo outputs stale; files are touched after every restore now.
    - Still open in P0.5: the GPU.RESOURCE/WATCH/DESCRIPTOR completion audit; extra queue timelines (only if a submission stops waiting synchronously); `VICTORY_CARD_ALL` owner A/B. No bundle, no gameplay yet.

## P0.6 — Streaming, residency and GPU uploads

- [ ] Integrate existing Fortran priority/budget/prediction calculations and C17 scheduler/queue ownership (C++ only for D3D12 queue objects) into production; no permanent shadow scheduler. Verify current paths and call sites before adding code.
  - **PARTIAL (2026-12-09 20:16), coded; gameplay test deferred by the owner ("code now, test later"):**
    - The native plan (`fox_texture_plan_adaptive_v1`: Fortran `texture_priority.f90`/`texture_budget.f90`, C++ planner, AVX2 filter) can now choose each upload-ahead batch in production. `texture/ahead.rs` `Worker::work` calls `scheduler_shadow::select` under the queue lock.
    - Selection: the first 1,024 jobs (urgent, then ordinary), by priority (urgent, then age) within `BATCH` (16 MiB, 64 jobs), in plan order. An empty or invalid plan, or a refused call, falls back to the queue's order. A first job bigger than the batch is still taken that way, so there is no starvation.
    - Switch `VICTORY_TEXTURE_SCHEDULER`: default 0 (queue order, as before); logged at first use.
    - Counters `PLANNED` [native, fallback] are logged with the upload-ahead totals when on.
    - The bundle build now enables Cargo feature `native-texture-scheduler` whenever the DLL side is built (`WOMBATVI_TEXTURE_SCHEDULER`, default ON). Everything the feature adds stays off until switched on.
    - Tests: `select_tests::urgent_first_then_oldest_within_the_bytes_and_count` (real native call) and `planned_jobs_leave_the_queues_in_the_plans_order`. The gpu lib with the feature passes 507/0/42.
    - Not done:
      - gameplay A/B (`VICTORY_TEXTURE_SCHEDULER` 1 vs 0);
      - ~~the shadow observer (`VICTORY_TEXTURE_SCHEDULER_SHADOW`)~~ removed 2026-12-10 (owner), with its stamped half (`VICTORY_TEXTURE_NATIVE`, `native_p1p2::texture_on`) and the K.5 compare test;
      - ~~the Fortran prediction bridge (`fox_texture_plan_predicted_v1`) is not used~~ integrated 2026-12-10 (below);
      - ~~the queue itself is still Rust~~ C17 since 2026-12-10 (below).
  - **PARTIAL (2026-12-10 00:32), Fortran prediction and the C17 upload queue:**
    - Queue: new `native/staging_pool/upload_queue.{h,c}` (C17, AGPL, in `wombatvi_descriptor_live.dll`, `wombatvi_wuq_{create,destroy,push,front,pop,len,window,take}_v1`). It owns the order (urgent first, FIFO per class) and each job's asked time, two costs and demand key; `window` lays the first 1,024 out as the plan's arrays, `take` removes the chosen ones (validated: distinct, in range, window unchanged; refusal takes nothing). `texture/ahead.rs` `JobQueue` keeps only a slab of `Arc<Job>` by handle; push refusal (no memory) fails the job through `finish` (a list uploads the texture). Removed Rust: the two `VecDeque`s and `take_planned` (with its test; the C17 check replaces it).
    - Prediction: `scheduler_shadow.rs` keeps one native K.6 demand history (`k67_shadow.cpp`). Real demand only: `texture.rs` `upload_from` notes a texture when a draw reads it through a table (`PICKING` unset; never the by-index pass or uploads ahead), key = (title address, `HostTexture::serial`), only when `VICTORY_TEXTURE_SCHEDULER=1`. `select` plans with `fox_texture_plan_predicted_v1` (Fortran `wombatvi_texture_predict_v1` raises demand, then the adaptive plan); with no history it equals the adaptive plan. No new switch. Count `demand_noted` added to the plan log line.
    - Evidence: ctest `upload_queue` (hand cases; 200,000-step model differential) PASS; descriptor ctest 16/16. Rust `demanded_textures_are_planned_before_others_of_the_same_age` (demanded texture first; new lifetime starts cold; short keys fall back) PASS; mutation (prediction branch disabled) caught, restored byte-identical. Hardware PASS (RTX 4070, SM 6.6, Agility 620): `a_placed_texture_is_filled_ahead_of_the_lists` with `VICTORY_TEXTURE_SCHEDULER=1` asserts the native plan chose the batch (1 planned, 0 queue order) and reads back level 0 exactly; also PASS with the default order. gpu lib 515/0/47 (scheduler + hybrid-preload), 510/0/47 (default); clippy `-D warnings` 0 (workspace; gpu scheduler + hybrid-preload + diagnostics).
    - NOT TESTED: gameplay (owner A/B `VICTORY_TEXTURE_SCHEDULER` 1 vs 0).
  - **2026-12-11:**
    - [x] ~~Per-operation cost of the FFI queue~~: `ahead.rs` `upload_queue_cost` (`#[ignore]`, release, 5 runs × 2 M push+front+len+pop at depth 64): C17 8.7–9.2 ns vs `VecDeque` replica 5.6–5.8 ns, ~3 ns more per job (jobs are milliseconds of copying). Synthetic, not gameplay.
    - [x] ~~No permanent shadow~~: module renamed `scheduler_shadow.rs` → `texture/scheduler.rs` (it is authoritative when on; the shadow observer was already removed). gpu lib 525/0/63 (scheduler + hybrid-preload), 518/0/63 (default); clippy `-D warnings` 0 both.
    - [x] ~~Rust scheduler logic retired to C17~~: new `native/upload_sched/upload_sched.{h,c}` (C17, AGPL-3.0-only, in `fox_bc7_entropy.dll`) owns the demand history, its frame batching and lock (SRWLOCK), the Fortran priority/budget/prediction plan call and the validation of the chosen jobs. Removed Rust: `Demand`, `History`, `plan_arrays`, the plan/limit/result/key ABI structs, `DEMANDED`, and their 4 tests (ported to C `upload_sched_check`). `texture/scheduler.rs` (428 → 101 lines) is the switch, one plan call between the queue's window and take, and the claimed handles. Evidence: ctest 29/29; `upload_sched_check` mutation (prediction disabled) caught, restored byte-identical; hardware `a_placed_texture_is_filled_ahead_of_the_lists` with `VICTORY_TEXTURE_SCHEDULER=1`: native plan chose 1 batch, 0 queue order, exact readback; gpu lib 521/0/63; clippy `-D warnings` 0 (both feature sets).
    - Still Rust here: the switch/log line, the job slab (`Arc<Job>`, tied to the Rust D3D12 host) and the worker threads. They go with the GPU host migration, not before.
    - Open: making the native plan the default needs the owner A/B (`-More @{ VICTORY_TEXTURE_SCHEDULER = '1' }` vs default).
- [ ] Trace DirectStorage/write-watch notifications, fallback-to-resident transitions, exact required subresources, format/view metadata, generation-aware completion and dependency-safe publication. Reject stale completions; preserve asynchronous operation, not indiscriminate serialization.
  - **PARTIAL (2026-12-09 20:07), format/view metadata of stand-ins:**
    - Owner log 18:37: stand-ins active on the RTX 4070 (86→28, 115→28, 67→10). 0 P0.3 misfits (no title-memory upload into a stand-in). 0 "copy between a stand-in target and title-format texels skipped" (also 0 in the 15:00 log).
    - Found: views of an R9G9B9E5 (67) texture stored in its 16-bit float RGBA stand-in kept the title's component mapping, so they read the stored alpha. The format has no alpha, and the console (like D3D12 for alpha-less formats) returns 1.
    - Fix: shader views of such textures map every alpha selector to FORCE_VALUE_1 (`descriptor/host.rs` `without_alpha`, `resource::stands_in_without_alpha`). Switch `VICTORY_STAND_IN_ALPHA` (default 1; 0 restores the stored alpha) is logged at the first view. `ALPHA_ABSENT` counts forced views and default views that could not be forced (warned once).
    - Test: `a_stand_in_without_alpha_reads_alpha_as_one`.
    - Not shown that SKIN/PHONE read this alpha; owner A/B 1 vs 0.
  - Known and unchanged: B5G5R5A1/B4G4R4A4 (86/115) in RGBA8 keep 8-bit precision where the console quantizes (1-bit alpha, 4/5-bit colour). Exact emulation needs shader-side quantization; not done.
- [ ] Measure backlog, actual upload bytes/completions, stale rejections, publication latency, hits/misses, evictions and in-flight bytes.
  - **PARTIAL (2026-12-09 20:18), coded; read from owner logs later:**
    - Already logged before: completed jobs, MB uploaded, mean and longest job latency, turned down, waited for by lists (upload-ahead totals); hybrid-preload GPU totals (prepare/copy/fence/list waits, rejected, failed_or_stale, superseded); the RAM trial window (`residency.rs`).
    - New (`texture/ahead.rs` `BACKLOG`), one line "texture upload-ahead queue since the start" with the totals: ready backlog (latest, most), batches, jobs per batch, bytes in flight, superseded, failed or stale. Scheduler plan/fallback counts are logged when `VICTORY_TEXTURE_SCHEDULER=1`.
    - New (2026-12-09 20:28): publication latency. `Staging.ready_us` is stamped at a complete detile and consumed when a list claims the generation or an upload-ahead job publishes it. Logged with `DETILE_FAILED` (never logged before) on the 1st publication and every 5,000th: "texture publication latency (complete detile to upload recorded) since the start". Test `publication_latency_is_timed_from_the_detile`.
    - RAM-cache hits, misses and evictions were already in one line ("texture RAM cache totals", `dstorage_preload_cache.rs`, `VICTORY_RAM_STATS=1`).
    - Not yet: read from an owner log; the latency ends when the upload is recorded, not when a descriptor first samples it.
- [ ] Validate experimental RAM cache FRAN/TILL separately (FRAN default; 16 GiB / 17179869184-byte on-demand cap). Cache reusable immutable payloads in RAM; active sampled resources remain GPU-resident subject to budgets. Count cache, staging and allocator overhead without double counting; generation invalidation and fence-safe eviction. No speculative preload/prefetch/NVMe offload by default. Verify actual runtime switches and capacity.
  - [x] ~~Count cache and staging without double counting~~ (2026-12-11 05:20): `native/ram_budget.cpp` v2 adds the cache's charged bytes and the live staging back to the sampled free memory; exact test + sampling test + mutation caught. (Allocator overhead is not in the count: not done.)
  - [x] ~~Generation invalidation~~ (source, 2026-12-11): entries keyed by BLAKE3 of the compressed source + decoder flag + size; changed bytes never hit an old entry.
  - [x] ~~Fence-safe eviction~~ (source, 2026-12-11): entries are CPU copies read by copy-out, never referenced by GPU work; no fence is involved.
  - [x] ~~Runtime switches and capacity verified~~: launcher `-RamOffload TILL -RamCacheGB 16 -RamBackend Fortran` → `-Check` 0 ("cap 16 GiB, requested backend Fortran"); `VICTORY_RAM_OFFLOAD`/`VICTORY_RAM_CACHE_GB` (cap clamped to 16) and `VICTORY_RAM_STATS` in source. Default FRAN.
  - [ ] Owner FRAN vs TILL gameplay run on bundle `-20261211-052033206` (run C), read "texture RAM cache totals".

## P0.7 — Actual GPU readback and sampling verification

- [x] ~~Pass existing GPU known-block test at the reconstruction checkpoint (reported).~~
- [ ] Verify Windows adapter, shader model, actual execution and relevant production-equivalent upload path. Unavailable hardware/shader model = SKIPPED, not PASS.
  - **PARTIAL (2026-12-09 20:55):** both hardware fixtures print the adapter and the highest shader model (`tiles.rs` `Rig::new`). Run here: "NVIDIA GeForce RTX 4070, highest shader model 6.6 (asked up to 6.6)", tiled resources tier 4, D3D12 debug layer not installed. Execution is real (D3D12 device on the card, fence-waited lists, read-back).
    - A format the adapter cannot load is reported SKIPPED, never passed (`D3D12_FEATURE_FORMAT_SUPPORT`: 2D, mip and shader load). None were skipped on this card.
    - Not production-equivalent yet: the fixtures use the production detile paths (Rust walk and native Fortran plan) and the card's own footprints. They do not use the production `Staging`/`record_upload`/prelude-upload path or the staging pool.
- [ ] Deterministic source -> native layout -> actual footprint -> upload -> fence -> readback -> exact subresource comparison -> HLSL sample -> expected values. Cover BC1/3/4/5/7 and supported packed formats, RGBA8/BGRA8, mips, arrays, odd dimensions, padded rows, aliasing and fallback-to-resident transitions. Include deliberate bad inputs and preserve alpha.
  - **PARTIAL (2026-12-09 20:55), `crates/wombatvi-gpu/src/tiles.rs`, both `#[ignore]` (hardware), run with `cargo test -p wombatvi-gpu --lib --features hybrid-preload -- --ignored --nocapture known_blocks_survive odd_sizes_and_array`:**
    - `known_blocks_survive_tiling_upload_and_sampling` now covers 10 formats, at 64x64 with 4 levels: BC1, BC3, BC4, BC5, BC7 mode 6, RGBA8, BGRA8, B5G6R5, B5G5R5A1, B4G4R4A4.
      - BC1/BC3/BC4/BC5 come from the production serializer.
      - Each texel is checked against a decoder written from the format definition (BC3 colour always 4-colour; BC5 blue 0, alpha 1; packed channel order).
      - Exact values must match. Ranged values: BC interpolants must lie between their endpoints (worst 6), and 4/5/6-bit fields may be the exact UNORM value or the bit-repeated widening (worst 1).
    - Finding: the RTX 4070 widens 5/6-bit fields by repeating their bits (5-bit 28 loads as 231; the exact UNORM is 230). Both values are accepted, and nothing between or beyond.
    - New `odd_sizes_and_array_slices_survive_upload_and_sampling`, through a `Texture2DArray` with the card's footprints for every subresource and padding stripped:
      - RGBA8 37x23, 6 levels x 3 slices;
      - B5G5R5A1 13x7, 4 x 2;
      - BC1 44x12, 3 x 3;
      - BC7 mode 6 52x20, 4 x 2 (partial blocks at 13x5 and 6x2).
    - Controls:
      - built in: a changed byte, a changed texel, and slice 0's texel offered as slice 1's;
      - mutations (applied, run, restored byte-identical): BGRA8 read without the R/B swap, B5G6R5 with red and blue exchanged, and the shader always reading slice 0. Each fails.
  - **PARTIAL (2026-12-09 22:10), BC2, sRGB, BC6H, cube and 3D in `tiles.rs` (hardware, `#[ignore]`):**
    - `known_blocks_survive_tiling_upload_and_sampling` now covers 12 formats, adding:
      - BC2: random bytes; explicit 4-bit alpha (a * 17) exact; colour in four-colour mode;
      - RGBA8 sRGB: decoded to linear by IEC 61966-2-1, one quantization step allowed (worst 1).
    - New `bc6h_cube_and_volume_textures_survive_upload_and_sampling`, using shader `FLOAT_LOOK` (Texture2D/Texture3D load, TextureCube point-sampled at texel centres; half floats returned as bits):
      - BC6H UF16 mode 11, 40x24, 4 levels: unquantize/interpolate/finish from the format definition. Endpoints exact. 1,093 interpolants all equal the definition's exact value on the RTX 4070.
      - RGBA8 cube 16x16, 3 levels x 6 faces: exact.
      - BC1 cube 32x32, 3 x 6: exact values exact. 2,293 of 2,945 interpolants differ from the textbook rounding but stay within their endpoints, as in the 2D BC1 case.
      - RGBA8 volume 13x9x5, 3 levels: every depth slice of every level read back byte-exact and loaded exactly.
      - All four were tiled SW_64KB_S and detiled by the production layout engine (Rust walk; the native plan is not called in this test). The test stages linear and reports SKIPPED tiling if the engine refuses a shape.
    - Controls:
      - built in: layer or depth 0's texel refused as layer 1's; a BC6H texel with one alpha bit changed refused;
      - mutations (applied, run, restored byte-identical): BC6H endpoint weights swapped → fails at texel (8, 0); sRGB decode without the 2.4 power → fails at texel (0, 0).
    - ~~Not covered: aliasing, fallback-to-resident, cross-queue synchronization.~~ All covered by 2026-12-10 18:00 (below); ~~SNORM views~~ 17:20; ~~BC7 modes other than 6~~ 17:27; ~~other BC6H modes and SF16~~ 17:48. Still open in this item: real SKIN/PHONE resources (separate item).
  - **PARTIAL (2026-12-10 18:00), aliasing, fallback to resident and cross-queue, sampled on the host's own device (hardware PASS, RTX 4070).** New `crates/wombatvi-gpu/src/texture/sampled_tests.rs` (`#[ignore]`, run with `--test-threads=1`). `upload_and_sample` records the production `upload_from`, the production state change to a shader resource (`list::ensure_state`) and an HLSL `Load` of every texel of every level through a view of the given format. It submits on the graphics queue with `execute_sync_internal`. Every test ends with the ownership counts back at baseline (`settle`).
    - **Cross-queue** (`textures_the_copy_queue_filled_are_sampled_exact_on_the_graphics_queue`): 12 RGBA8 64×64×3 textures taken by the upload-ahead copy queue (test hook `ahead::claim_for_test`). 6 landed before the list (`there()`; the list records nothing, so the copy queue's bytes are what is sampled). In 6 the list was sent while the job was on its way (`listed` waits or takes over). Every texel is exact.
    - **Fallback to resident** (`an_upload_ahead_that_fails_falls_back_to_the_list_and_samples_exact`): 8 jobs failed through the production failure path (`finish(.., false)`, as a refused queue does; hook `ahead::fail_for_test`). The job reports failure, `there()` is false, a second asking is turned down, and the list uploads: exact. An asking once resident is turned down too.
    - **Aliasing** (`two_formats_over_one_title_memory_sample_as_their_own_formats`): 4 title memories, each with an R8G8B8A8_UNORM and an _SRGB `texture_at` texture (two host copies), sampled through their own formats in 2 generations, in both orders. UNORM is exact. sRGB is the IEC 61966-2-1 decode within one step with alpha exact (128,052 colour values moved by the decode), and the sRGB host copy's bytes are exact.
    - **Finding: the one-list lag after a title write, measured.** By default a staging buffer that a list sampled is re-read only by the check at submission, and the *next* list uploads what it finds (`upload_from`'s documented frame of lag; `VICTORY_PRELUDE_UPLOADS=1` removes it, off by default). The tests now require that the first list after a write shows the whole new or the whole previous generation (never a mix) and the next list the new one; with prelude uploads the first list must show it.
      - Default: textures first filled by the copy queue lagged 12 of 12; list-uploaded textures 0 of 8; aliased views 4 of 8.
      - `VICTORY_PRELUDE_UPLOADS=1`: 0 lag in all three (12/12, 8/8, 8/8 on the first list).
      - Not changed: it is a production default, and the copy queue is off by default (`VICTORY_UPLOAD_AHEAD`). It is a candidate for the owner's flicker/stale-texture A/B (`-More @{ VICTORY_PRELUDE_UPLOADS = '1' }`), not evidence about SKIN/PHONE.
    - Mutations (restored byte-identical, files touched): a failed job marked done (caught: "a failed job is not there"); the copy job copying only level 0 (caught: level 1 byte 0 is 0x00); the sRGB view sampled as UNORM (caught). **Survived:** removing the copy queue's CPU fence wait before publication. 64×64 copies finish before the graphics list runs, so this race is not observable here; recorded, not covered.
    - Results: clippy `-D warnings` 0; gpu lib 515/0/61 default, 520/0/61 scheduler + hybrid-preload; hardware group (texture/pool/resource/retire) 84/0.
  - **PARTIAL (2026-12-10 17:48), BC6H every mode, UF16 and SF16 (hardware PASS, RTX 4070, SM 6.6).** `bc6h_cube_and_volume_textures_survive_upload_and_sampling` adds "BC6H UF16 all modes 128x64" and "BC6H SF16 all modes 128x64": block k is mode k % 15 (1–14, 0 = a reserved code); every other bit is random; tiled SW_64KB_S, 4 levels.
    - Test decoder `bc6h_texel` (it replaces `bc6h_mode11_texel`), written from the format definition: per-mode header runs; signed and delta sign extension; deltas wrapped to endpoint 0's width; unquantize; interpolate; UF16/SF16 finish. It asserts header lengths of 82 or 65 and an end at bit 128. The two-region partitions reuse the BC7 tables.
    - Result: every texel is exact. Interpolants are now checked exactly (0 off-formula before the range was removed). Reserved codes give (0, 0, 0, 1.0). With and without `hybrid-preload`.
    - Finding: modes 13 and 14 store endpoint 0's high bits highest first (D3D order); the card refuses ascending order. `wombatvi-formats` `bcpack.rs` `BC6_LAYOUT` writes them ascending ("what the console's packer does"). That is a BCPack record convention: a round trip with the console encoder restores the original bytes, so this is **not** evidence of a bcpack defect. Unverified either way; a check would decode a title's mode 13/14 blocks both ways and compare them with their neighbours.
    - Mutations caught (restored, file touched): ascending high bits; SF16 finish >> 6; no width wrap after delta; reserved alpha 0x3c01; mode 10 treated as transformed; the UF16 max-code test off by one.
    - Results: clippy `-D warnings` 0; gpu lib 515/0/58.
  - **PARTIAL (2026-12-10 17:27), BC7 all modes (hardware PASS, RTX 4070, SM 6.6).** `known_blocks_survive_tiling_upload_and_sampling` now covers 17 cases. New: "BC7 all modes" (block k is mode k % 9, 8 = reserved low byte 0) and "BC7 every partition" (alternating modes 1 and 2, partition (k / 2) % 64, so all 64 two-subset and 64 three-subset rows reach the card).
    - Test decoder `bc7_texel`, written from the format definition: mode table; partition, rotation, index selection; endpoint and shared p-bits; anchors one bit shorter; bit-replication widening; ((64 − w)·e0 + w·e1 + 32) >> 6; rotation last. It asserts that every mode consumes exactly 128 bits.
    - Tables: two-subset masks and three-subset rows from the format definition; anchors from `crates/experimental-memory/native/bc7_blocks.cpp`. `bc7_anchors_lie_in_their_subsets` checks that the tables agree.
    - Result: every texel of every level is byte-exact (no tolerance), with and without `hybrid-preload`.
    - Mutations caught (restored, file touched): weight table w3[1] 9 → 10; rotation 1 swapping G instead of R; partition 17 mask bit 0 (anchor check); partition 0 mask bit 5 and three-subset row 0 digit 8 (card fixture, both anchor-consistent).
    - Results: clippy `-D warnings` 0; gpu lib 515/0/58.
  - **PARTIAL (2026-12-10 17:20), SNORM views (hardware PASS, RTX 4070, SM 6.6).** `known_blocks_survive_tiling_upload_and_sampling` now covers 15 formats, adding RGBA8 SNORM, BC4 SNORM and BC5 SNORM.
    - Readout: the shader reads SNORM texels as round(v × 127) + 128, a fourth root constant, so the sign and the −128 → −1.0 clamp are visible. UNORM readout is unchanged.
    - Decoders are written from the format definitions:
      - SNORM8: two's complement, −128 and −127 both read −1.0.
      - BC4/BC5 SNORM: signed endpoints with −128 clamped to −127; eight values when red_0 > red_1, otherwise six plus −1.0 and +1.0.
    - Block data: every byte random. Forced 0x80 endpoints in every 5th and 7th block, and −127/−128 pairs in every 11th, so the clamp and the mode choice are always met.
    - Result: every texel of every level matches. Endpoints and constants are exact; 3,330 (BC4) and 4,672 (BC5) interpolants lie within their endpoints. With `hybrid-preload` (native plan and Rust walk) and without.
    - Finding: with raw endpoints −127 and −128, the RTX 4070 picks the six-value mode, so index 7 reads +1.0. It compares the endpoints after the clamp, not the raw bytes. Checked both ways: exact +1.0 passes, exact −1.0 fails at texel (2, 0). The test allows either answer for that one case, since the format text does not settle it.
    - Mutations caught (restored byte-identical, file touched): the SNORM decode without the −128 clamp (RGBA8 SNORM texel (45, 4): 0 vs the card's 1); the shader reading SNORM as UNORM (texel (0, 0)).
    - Results: clippy `-D warnings` 0; gpu lib 514/0/58.
  - **PARTIAL (2026-12-09 22:40), the production upload path on the card:** `texture.rs` `production_upload_tests::a_title_texture_reaches_the_card_through_the_production_upload_path` (`#[ignore]`, hardware).
    - Setup: a title texture made through the title's own `CreateCommittedResource` (`resource::test_texture`, RGBA8 64x64, 3 levels, SW_64KB_S), with its title memory written tiled.
    - Steps, all production code: `upload_from` on a real host list (host copy, `Staging`, pooled staging, C17 generation claim, `record_upload`), submitted with `execute_sync_internal`. The host copy is then read back whole and compared byte-exact on every level.
    - Also covered: a list that recorded the upload and was abandoned (closed, never submitted) leaves a later list with the full upload; a second generation written by the title replaces the first on the card.
    - Controls (applied, run, restored byte-identical): no `upload_from` → zeros on the card, fails; C17 `wombatvi_wsg_mark_dirty_v1` made a no-op → generation 1 never arrives, fails.
    - Not covered yet: a failed submission (device error) and a detile refused part-way on this path. Both are covered at the unit level: `an_incomplete_generation_is_never_published` and the C17 state check.
- [ ] Trace real SKIN/PHONE selected resources and sampled values; distinguish synthetic GPU parity from real gameplay verification.

## P0.8 — Retire superseded Rust texture processing

- [x] ~~Make validated Fortran reconstruction the default native release path for BC1/3/4/5; retain diagnostic/reference/non-native Rust implementation.~~
- [x] ~~Make the whole BC1/3/4/5 decode (entropy + reconstruction) one Fortran call in native release builds.~~ Rust `lanes`/`plain` no longer run for BC1/3/4/5 in those builds.
  - They remain for BC6 (lanes), the BC7 fallback, `decode_reference` (diagnostic trace) and non-native builds, so nothing is deleted yet.
  - Candidate later consolidation: the C++ BC7 entropy decoder (crates/experimental-memory/native/bc7_entropy.cpp) duplicates the lane schedule with fixed widths. It could use `wombatvi_bcpack_lanes_v1`, but only as a separately validated BC7 milestone.
- [ ] After each validated production replacement, surgically remove redundant Rust numerical/layout/payload/ownership/scheduler code and obsolete duplicate paths where appropriate. Preserve necessary reference fixtures and compatibility paths until explicitly retired.
- [ ] Keep transitional Rust ABI callers thin and batched. Report removed production lines/responsibilities, remaining dependencies and actual native call sites. Do not count renamed/generated files as migration.
- [ ] No wildcard deletion of `wombatvi-gpu/src`; do not remove unrelated device, draw, queues, replay, shader translation, HLE, audio, DXR, diagnostics or Streamline code.
- **Retirement report (2026-12-11), texture area.** Standing rules above stay open; this is the evidence at this date.
  - **Retired production Rust (responsibility → native owner):**
    - staging table, reference counts, idle sweep, release window (`STAGING`, `STAGED`, `Arc<Staging>` holders) → C17 `staging_owner.c`;
    - staging pool, free ranges, generation state, fence retirement, pins → C17 `staging_pool.c`, `staging_ranges.c`, `staging_generation.c`, `retire_queue.c`, `pin_set.c`;
    - upload-ahead queue order (two `VecDeque`s, `take_planned`) → C17 `upload_queue.c`;
    - upload-ahead batch choice (demand history, `plan_arrays`, plan ABI structs) → C17 `upload_sched.c` + Fortran priority/budget/prediction (`scheduler.rs` 428 → 101 lines; 4 tests ported to `upload_sched_check`);
    - production detile, staging layout, guest layouts, upload checks → Fortran `texture_layout.f90` (`wtl::detile`, `detile_check`, `first_plane`, `bytes_from`);
    - BC1/3/4/5 entropy + reconstruction in release → Fortran `bcpack_bits.f90` (`wombatvi_bcpack_decode_v1`);
    - RAM-cache budget → C++ `ram_budget.cpp` v2.
  - **Line counts, honestly:** uncommitted Rust under `crates/` is +4,820 / −1,017 (20 files), mostly hardware and differential tests plus thin FFI wrappers (`owner.rs` 438, `retire.rs` 427, `pins.rs` 243, `generation.rs` 147, `sampled_tests.rs` 436). Production Rust in this area did **not** shrink in net lines this cycle; it shrank in responsibilities. The `scheduler_shadow.rs` → `scheduler.rs` rename is not counted.
  - **Native call sites from Rust (extern fns, by file):** `wombatvi_descriptor_live.dll`: registry.rs 18, owner.rs 17, pool.rs 12, ahead.rs 8, generation.rs 8, retire.rs 7, wtl.rs 6, native_allocator.rs 6, pins.rs 5, bcpack.rs 4, tiles.rs 1, resource.rs (with fox_bc7_entropy) 13; `fox_bc7_entropy.dll`: preload.rs 13, scheduler.rs 3, residency.rs 2, bcpack_native.rs 1. All are per-batch or per-texture calls, except `scheduler::demanded`, one call per demanded texture per draw (only with `VICTORY_TEXTURE_SCHEDULER=1`).
  - **Remaining production Rust with no removable duplicate yet (reason):**
    - ~~`Layout` XOR / `render_xor`: `resource::title_texture`, `texback.rs`, HLE `xg.rs`~~ (2026-12-11, owner "fix also that"): Rust addressed only one XOR layout (256x256 R32 `SW_64KB_R_X`, 8 or 32 pipes); every other XOR mode was size-only in Rust as in Fortran. Ported to Fortran (`texture_layout.f90` `rx_config`/`rx_offset`/`rx_copy`, `wombatvi_wtl_render_xor_{offset,detile,tile}_v1`), plus a general `tile` (`wombatvi_wtl_tile_v1`, inverse of detile). Rust `wtl::TitleLayout`/`TitleTexture` (public, re-exported) now serve `title_texture`, `texback` and all of `xg.rs`; `resource::texture_layout` is test-only. Evidence: `render_xor_equals_the_rust_layout` (all 65,536 offsets × 2 consoles, both directions, padded rows, refusals) **and the XCL 85e3826 golden digests** (0xc0e94c4e1b16af25 / 0x49527ce701b6e325: the independent reference); `fortran_tile_equals_the_rust_tile` (15,212 subresources tiled, 13,000 refused alike, untouched bytes kept, round trip); mutations caught (one XOR table bit; last tile run dropped), restored byte-identical; water-map selection test PASS; XG 4/4; gpu lib 524/0/63 and 521/0/63; hle 184/0/3; app 20/0; clippy workspace 0 both feature sets.
    - ~~`Layout::detile_plan` run lists / `cached_detile_plan` in production~~ (2026-12-11 19:48): the hybrid path takes Fortran lists through `texture::plans` (field key); `cached_detile_plan` deleted; no Rust `Layout` on the staging path. Default-on for the hybrid executor is an owner decision after gameplay.
    - ~~BC7 Rust decode default~~ (2026-12-11, owner "make default"): `VICTORY_BC7_NATIVE` is on unless `FRAN` (`bcpack_native.rs` `default_on`); launcher `-Backend` default `TILL`; README. Rust BC7 stays as the fallback on a native refusal and as `decode_reference`. Tests: formats 59/0/9 incl. `native_bc7_is_the_default`, `native_bc7_workspace_matches_reference`; also PASS with `VICTORY_BC7_NATIVE=FRAN`. `crates/experimental-memory/tests/compare-reference.ps1` repaired 2026-12-11 (stale fixture: `decode_counted` 4th argument `false`; `--cfg` quoting for PowerShell ≥ 7.3; fixture `expect_native` and `native_bc7_requested` follow `default_on`): 14/0/2 with `TILL` ("BC7 native on"), `FRAN` ("off") and unset, PowerShell 7; 14/0/2 with `TILL` under Windows PowerShell 5.
    - BC6: no native decoder.
    - ~~`apps/wombatvi/src/native_1440p.rs` `Texture::new`~~ (2026-12-11): the scanout size now comes from the Fortran engine (`wombatvi_gpu::texture_extent` → `wombatvi_wtl_planes_v1`); test `scanout_extent_equals_the_rust_texture` (widths 1, 127, 129, 1920, 2560, 3440, 3840, 5120 at 1440, RGBA8 `SW_64KB_D_X`: size and alignment equal); app 1440p tests 3/3 (the retail-image test checks nothing without `VICTORY_DISPLAY_PROFILE_TEST_IMAGE`); clippy 0 both feature sets. The app now depends on `wombatvi-gpu` directly.
    - Upload-ahead job slab and workers, `Staging` payload: tied to the Rust D3D12 host; they move with it.
    - Reference only (kept): `decode_reference`, diagnostics walk (`Staging::reference`), test references.

## Rendering correctness tracks (both OPEN)

### SKIN — first wrong byte

Owner reports black/red rectangular patches, checkerboard and streaks; skin appearance varied across A/B configurations. Both native and reference paths exhibited defects. Neither Rust nor native BC7/detile is established as cause. Shared layout assumptions, partial writes, material baking, view semantics and descriptor/resource freshness remain possible.

P0.3 evidence, 2026-12-09:
- Guest mip, pitch and slice arithmetic matches D3D12's footprints for 68,525 random subresources: arrays, cubes, volumes, BC small mips, 2048–16384 extents and later base levels.
- On the GPU, upload and readback are byte-exact, including HLSL Load.
- A wrong mip offset or pitch in the upload path is therefore unlikely as the SKIN cause within the tested space. It is not excluded for depth/stencil planes, MSAA, XOR modes or untested formats.
- Remaining upload-side mechanisms that gameplay logs can now show:
  - a stand-in host format receiving raw guest bytes (`upload_check` status 8; 86/115 → RGBA8, 67 R9G9B9E5 → RGBA16F);
  - a staged texture whose detile fails: `detile_into_staging` logs "texture not detiled" and returns, so the remaining subresources keep stale bytes.
- Look for "P0.3: a host upload footprint does not hold its guest subresource" and "texture not detiled" in a SKIN/PHONE log. These are hypotheses, not findings.

- [ ] Capture affected texture/material and exact generation; establish first demonstrably wrong S0–S6 stage.
- [ ] Correct proven cause; add a reproducer and regression test.
- [ ] Owner verifies matching gameplay scene across configurations; record screenshot/capture provenance.

### PHONE — glass / packed emissive / texture replacement

Owner reports persistent black display with casing/cracks visible; UI content appeared during incomplete streaming. Four A/B runs looked approximately unchanged for phone. Prior candidate shader `ebe3cfbb7f589b5a` reads packed RGBA8 with exponent bits 27–31; this is a diagnostic clue, not proven phone consumer. Shared descriptor failures were reported. Do not globally force alpha to 192/255, suppress glass or increase emissive brightness.

- [ ] Trace UI through replacement/residency, view/format/component mapping, mip availability, packed emissive values and glass opacity/transmittance. Verify actual shader/CBV bindings and precise pre/post draw evidence.
- [ ] Verify capture directory, trigger activation, target writes and raw-alpha/packed-light statistics; end-frame captures alone are insufficient.
- [ ] Establish cause, implement focused correction, add regression fixture; owner verifies actual gameplay display.

## Shared engineering gates (repeat each milestone)

Native architecture: mandatory Fortran (`ISO_C_BINDING`, fixed-width interoperable types, checked bounds), C17/C23 infrastructure and versioned C ABI, C++20/23 only where justified (D3D12/COM, RAII of existing integration), HLSL/DXIL actual GPU sampling; measured AVX2/AMD64 ASM only, no AVX-512 requirement. CMake/Ninja and transitional Cargo. Verify actual GNU UCRT64 Fortran/compiler paths and C++/Rust ABI. No silent Fortran stub.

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

### 2026-12-09 17:30 — P0.2 Fortran detile, production default

- Changed:
  - `native/texture_layout/texture_layout.f90` (`detile`, `wombatvi_wtl_detile_v1`), `texture_layout.h`, `texture_layout_check.cpp` (`detile()`);
  - `native/descriptor_integration/CMakeLists.txt` (-O3 for texture_layout.f90);
  - `crates/wombatvi-gpu/src/texture/wtl.rs` (new production bindings), `texture/layout_engine.rs` (shared structs, parity tests, benchmark), `texture.rs` (`native_layout`, detile path).
- Tests:
  - ctest 18/19: policy now reports 3 findings; the 7 owner-excluded files are ignored, and the checker is unchanged;
  - `wombatvi-gpu` lib: 501 passed / 0 failed / 42 ignored;
  - formats with `native-bc7`: 55/0/7;
  - clippy: no new warnings.
- Bundle `target/texture-nuke-native-20261209-173043796`: exe FBF69F83…, descriptor DLL 0498241C…, `-Check` 0, `--help` 0. It ships LICENSE, LICENSE-GPL-3.0, LICENSE-EXPERIMENTAL(.txt, _SV.md) and THIRD_PARTY_NOTICES. Not run in game.

### 2026-12-09 18:15 — P0.3 upload footprints and GPU fixture

- Changed:
  - `native/texture_layout/texture_layout.f90` (`upload_check`, `wtl_footprint`, `wombatvi_wtl_upload_check_v1`; uses the native format table), `texture_layout.h`, `upload_gpu_check.cpp` (new);
  - `native/descriptor_integration/CMakeLists.txt` (`rta_upload_gpu`);
  - `crates/wombatvi-gpu/src/texture/wtl.rs` (`layout`, `upload_check`, `UPLOAD_MISFITS`), `texture/layout_engine.rs` (footprint property test), `texture.rs` (staging check, detile cache seeded).
- Tests:
  - ctest 19/20 (policy only, 3 findings);
  - `rta_upload_gpu` passes on the RTX 4070;
  - wombatvi-gpu lib 502/0/42.
  - The first full run had 1 failure, `watch::tests::faults_that_take_no_lock_tell_the_same`. watch.rs is unchanged; the test passed 5/5 alone and in a second full run, so it is recorded as a parallel-timing flake.
  - clippy: no new warnings.
- Bundle `target/texture-nuke-native-20261209-181024270` (revision 66e1c98 + uncommitted): exe D0A3EC5D…, descriptor DLL 753A53D4…, `-Check` 0, `--help` 0. Not run in game.

### 2026-12-11 19:48 — P0.8 production hybrid plans on the Fortran engine

- Changed: `crates/wombatvi-gpu/src/texture/plans.rs` (new), `texture.rs` (plans from the engine; `reference` diagnostics-only; plan stats log), `texture/wtl.rs` (`detile_plan_lists` production under `hybrid-preload`, extent pre-check, `PLAN_EXTENT`, test-only `detile_plan_raw`), `texture/registry.rs` (`to_rust` not for hybrid), `texture/layout_engine.rs` (`hybrid_plans` tests + benchmark), `tiles.rs` (hardware sampling tests on the production plans), `copystat.rs` (`black_box` test fix), `native/texture_layout/texture_layout.f90` (plan refusals for untrusted layouts and 2^62 base), `crates/wombatvi-formats/src/texture.rs` (`cached_detile_plan` deleted; tests adjusted), `crates/experimental-memory/native/preload.{h,cpp}` + `src/preload.rs` (`fox_detile_bytes_v1` / `DetilePlan::live_bytes`).
- Tests: gpu lib 522/0/64 default, 587/0/66 scheduler+hybrid+diagnostics; formats 59/0/9 (native-bc7+hybrid), 50/0/5; hle 184/0/3; experimental-memory 7/0/0; ctest 29/29; clippy -D warnings 0 (workspace, default and gpu features); hardware as above.
- Exact next action: owner gameplay on bundle `-20261211-194824352`, A/B `-NativeDetile TILL` against the default (warm cache, same scene), with visual check and the "hybrid detile plans (Fortran lists)" log line; then decide default-on. Independently: P0.6 item 2.
