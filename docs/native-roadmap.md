# WOMBATVI native roadmap

Order of work. Detail and evidence live in MIGRATION-STATUS.md; this file
holds only what comes next and what is blocked on what.

## Release blockers (P0) — nothing else until these are closed

| Defect | State | Blocked on |
|---|---|---|
| SKIN.NATIVE: character skin corruption | Native BC7 decoder excluded as sole cause (owner A/B, 2026-12-09); first bad stage unknown | Owner trace run with target/texture-trace on the face texture's address |
| PHONE.NATIVE: scripted phone screen dark | Narrowed to deferred lighting, class 24 | Owner capture with target/texture-trace (or rendering-correctness) |

Neither is fixed. Neither is to be called fixed until gameplay shows it.

### SKIN.NATIVE — revised suspect order (2026-12-09)
Symptom: scattered single magenta/red/dark texel blocks on one character's face and neck only. Owner A/B: the same with the native BC7 decoder and with the Rust decoder shown (-CompareBc7). No log of the A/B runs was found on disk, so the compare-mode mismatch lines are unread.

What both decoder paths share, most likely first:
1. Memory freshness and write notification. DirectStorage page destinations are written through a host view of the physical pages (`xmem::page_window`), and the GPU side is told only afterwards (`pages_written` → `kernel_will_write`), and only at title addresses `SHOWN` records.
   - An upload during the write reads part old, part new blocks. A texture address missing from `SHOWN` is never told.
   - All 102 "changed after its upload" textures had pages mapped elsewhere.
   - The safety-net recheck (`texture::fingerprint`) samples only 3 × 16 KiB of a texture over 48 KiB, so it misses most changes to a 2 MiB face texture.
2. Write-generation tracking. Re-staging is driven by notices and digests; the trace logs every notice, staging and title CPU write fault for the texture.
3. Shared reference decoding.
   - The native and Rust BCPack decoders share the format tables and design, so they are not independent of each other. No independent BCPack decoder exists.
   - The RAM cache is bypassed in compare mode, so it is not the sole cause.
   - The trace re-decodes each traced request with the Rust reference.
4. Texture layout and native detile.
   - The trace checks each subresource with a test that uses no tiling code: every block of the detiled output must occur in the memory it was detiled from.
   - It also checks native plan against Rust walk byte for byte.
5. Mip and array-layer selection: the title's views of the texture are logged.
6. Stale material bakes: a GPU-written (baked) texture shows GPU-landing notices and no decode lines. Bakes are currently corrected before baking (failed=0).

Method: `VICTORY_TEXTURE_TRACE=0x<address>` (diagnostics build), then `scripts/texture-trace.py`.
- It reports the first stage whose bytes differ: decoder output → title memory at upload → detiled staging.
- Pillow (independent C BCn decoder) renders each stage.
- The GPU copy from staging to texture (D3D12 CopyTextureRegion) is not traced yet. It is next only if every earlier stage is clean.

Fix only at the stage the trace names. Shortening recheck delays or forcing re-uploads is not a fix.

Also open (lower):
- view-creation failures ("views the host could not make");
- the upload backlog (peak ~23k waiting);
- skin shader translation.

Done: native BC7/BCPack equals the reference on the built-in fixtures; layout tests pass.

### PHONE.NATIVE, in order
1. From one capture: read "per class" for class 0x1800 in HDR 0x…c40 and G-buffer 0x…8e0, and "indirect arguments" of the class-24 lighting draws (all three vertex families). Addresses are per run: take them from the run's ops file.
   - No tiles → the fault is in classification or the tile lists.
   - Tiles but black → the fault is in the class-24 lighting shader inputs: emissive decoding, CBVs, bound views.
2. Stencil/depth EQUAL against the 24-bit class plane: classes 7 and 29 are lit, so the general path works.
3. CBV alignment: the root and table paths are aligned; only the eager mirror warns.

## After P0

- Shared lighting:
  - screen-probe lighting and HDR before exposure, checked against the reference build;
  - native DXR compatibility (keep the probe as is; probe success is not runtime ray tracing).
- 6b82bc7d22016cb5 wave64 compute: no wave32 lowering (WOMBATVI_WAVE64_NATIVE is the experimental route).
- Guest map (DESC.5BCD), off by default: guest slots above the 606,783 mirrored ones.
- Performance (40 % target, unmeasured): only after correctness. Assembly, NVMe and DXR expansion wait.

## Standing constraints

Native code stays title-independent. Fortran stays optional. Nothing artificially brightened. Nothing hidden behind DLSS. The shader-cache key is not changed in passing.
