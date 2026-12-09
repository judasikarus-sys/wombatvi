<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# WOMBATVI DESC.1 - isolated native descriptor allocator

Source reference: `crates/wombatvi-gpu/src/descriptor/host.rs`, audited at
`21d67e400e52e0cb32ae7520d61148796cfa2c27`, SHA256
`B43822459532B27416C1C64DB44007DD4B60A3138EFD4608466123A7FE5A79BF`.
The reference Rust search functions retain their inherited licensing; preserve
repository LICENSE and upstream attribution. The Rust replay fixture is test-only.

The C ABI owns a mutex, occupancy bitmap, cursor, free count, failed-run threshold
and counters. It implements the inherited next-fit order with the extended second
search, including runs crossing the cursor, but never wrapping the physical heap.
Release clips to the dynamic region, counts only occupied bits, and resets the
failed-run threshold only when bits were cleared. Arithmetic is deliberately
hardened against overflow. The ABI rejects invalid arguments and catches C++
exceptions. Heap ID guards heap replacement, not stale releases of a reallocated
range within the same heap; callers must preserve their existing list ownership
and fence-completion discipline. Destroy must not race any other call.

Backend 0: byte-array C++ reference. 1: packed scalar. 2: packed with AVX2 intrinsics.
3: packed with handwritten AMD64 AVX2 scan. 2/3 fall back to 1 without AVX2.
The benchmark measures synthetic release/allocation pairs, including mutex and ABI,
with one warmup and five measured repetitions per workload and variant. It is not a
Rust renderer or FPS benchmark. No backend is selected for production yet.

Build with GNU x64 CMake/Ninja, C++20, O2, no LTO. Run ctest, then compile
`descriptor_reference.rs` with rustc -C opt-level=2 -C lto=off -C overflow-checks=yes
and replay the generated desc1-trace.txt. Run wombatvi_desc_bench. The fixture
compares returned indices and free/cursor/threshold/search/refusal state against
inherited Rust search functions and a standalone adaptation of its allocator logic.

No renderer, shader, D3D12 heap, texture, DXR, fence, or production Rust changes.
The DLL is not imported by Victory. Next: review Windows results, select a backend,
and validate a thin integration bridge against actual list ownership before enabling
it. Virtual descriptor addressing is a separate milestone.

## P1 descriptor batch API
`wombatvi_desc_allocate_many_v1` is an additive ABI: ordered partial-success
allocations under one mutex. The old ABI and backend selection remain unchanged.
Callers must inspect every result and retain list/fence ownership. No rollback,
no interleaving between the requests, no GPU calls. It is not wired to Rust yet.
The standalone test compares per-request results and allocator stats against
individual calls; `wombatvi_desc_batch_bench` compares 1/8/32/128-request groups
including matching release batches, with alternating order and five measured runs.
The benchmark reports CPU ns per requested allocation including release/checksum,
not FPS. Backend IDs report requested and actual (including scalar fallback).
