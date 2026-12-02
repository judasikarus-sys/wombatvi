# WOMBATVI Rust migration progress

Base revision `b4cf8ba633206377d18405f4cdbd709b642b639b`, with the Plan A working-tree changes present at the start of this pass. The DXR scene sources and target were preserved.

## Runtime changes

- **BC7 decoding workspace.** The production native path now allocates, grows and releases its per-thread entropy workspace in C++. The Rust caller borrows immutable tables and supplies an output buffer via `fox_bc7_decode_v1`, using fixed-width lengths. The existing C entropy/reconstruction entry point remains available to older callers. The Rust decoder remains usable through FRAN, diagnostic compare mode, or native decode failure. The BC7-only feature no longer depends on the `experimental-memory` Rust crate. Hybrid preload still uses that crate for its detile and caching bindings.
- **RAM-cache admission.** Native C++ now owns Windows physical/commit sampling, the 250 ms sample throttle and the saturating budget policy through `wombatvi_texture_ram_budget_v1`. Rust supplies scalar snapshots of staging, in-flight I/O, and pressure. Rust still owns the D3D12 staging objects, the general pressure policy and the DirectStorage request lifecycle.
- **Native build.** The experimental packager now builds the native DLL through CMake and Ninja, then builds the host through Cargo. The packager continues to stage the signed Agility runtime and the DLL's non-system dependencies. The current host executable needs the matching DLL for the two new imports.

Plan A already supplied native detile copying, BC7 entropy and block reconstruction, RAM cache storage, and disk-cache I/O. The current pass retains those implementations. Rust still builds the detile run geometry, computes cache keys and checksums, and schedules DirectStorage requests. Fortran remains optional. In Plan A's 20 matched mixed-workload cases, the plain Fortran cache had lower latency in 11, with deltas ranging from 10.5% lower to 13.2% higher. The numerical comparator in the current build also measured Fortran at 0.138 ms per million demand estimates and C++ at 0.161 ms, while C++ had lower endpoint latency. Backend selection remains workload-dependent.

## Remaining Rust graph

There are **221,401 physical Rust lines in 249 files**, including tests, fixtures and build scripts. Plan A had 221,377 using the same count. The added differential test accounts for the net increase. Cargo still selects **11 project packages and 77 external package versions** for Windows x64 `victory` with both native features enabled, traversing normal and build edges. The BC7-only formats graph lost one local package edge. No external dependency was removed from the full host graph.

| Rust crate | Lines | Direct local dependencies |
| --- | ---: | --- |
| victory-gpu | 123,340 | formats, pipeline, shader |
| victory-shader | 51,435 | — |
| victory-hle | 27,033 | core, formats, gpu, loader, pe |
| victory-formats | 6,294 | experimental-memory for hybrid preload |
| victory-loader | 5,715 | core, pe |
| victory | 4,160 | core, formats, game, hle, loader, pe, shader |
| victory-pe | 1,635 | — |
| victory-core | 456 | — |
| experimental-memory | 307 | — |
| victory-pipeline | 277 | core |
| victory-game | 243 | — |
| xtask | 379 | — |
| hle-probe fixture | 127 | Outside the host build |

Direct external dependencies across the host are `anyhow`, `blake3`, `clap`, `memchr`, `mimalloc`, `object`, `opus-pure`, `serde`, `thiserror`, `toml`, `tracing`, `tracing-subscriber`, `walkdir`, `windows`, `windows-core`, `windows-sys`, and `zlib-rs`. Cargo.lock pins the full transitive graph. Reproduce the active graph with `cargo tree --offline --locked -p victory --features native-bc7,hybrid-preload --edges normal,build`.

### Independent replacement candidates

| Candidate | Dependency and validation boundary |
| --- | --- |
| experimental-memory | Leaf binding crate. Its remaining preload bindings serve formats and indirectly GPU and HLE. Removing that crate from the hybrid feature alone would relocate Rust FFI. The next functional target is native ownership of detile plan construction or cache operations. |
| victory-formats | Leaf in the non-experimental build. Detile run geometry is separable from audio and other BC formats. A native geometry path must match Rust across layouts, row padding, arrays, mip tails, partial mappings and D3D12 readback. |
| victory-game | Small independent format reader with memchr and zlib-rs. Preserve raw-deflate boundaries, file-scan behavior and fixtures. This alone would leave zlib-rs in HLE, shader and GPU. |
| victory-pe | Independent PE/COFF parser over object. Loader and HLE consume its output. A native parser needs matching import, relocation, malformed-input and guest loader fixtures. |
| victory-core | Local leaf used for configuration and shared host utilities. Its configuration schema and cache paths cross several callers. |
| victory-shader | Local leaf by Cargo edges. Guest ISA, DXIL emission, Windows bindings and cache fingerprints give it a much larger validation surface than the other leaves. |

## Plan A comparison

BC7 timing uses the same synthetic 16,384-block case and 40 decode iterations per process, with native mode enabled and compare mode off. Five fresh processes per backend were interleaved. Process memory covers the whole benchmark executable, which also runs BC1 and BC4. Working set is the peak value reported while the process was live, and private bytes are the largest live sample on a nominal 10 ms polling interval.

| Measure | Plan A | Candidate |
| --- | ---: | ---: |
| BC7 median ns/block | 208.8 | 207.7 |
| Median peak working set, bytes | 9,125,888 | 8,880,128 |
| Median max sampled private bytes | 23,674,880 | 23,408,640 |
| Release host EXE, bytes | 11,468,288 | 11,467,264 |
| Fortran-enabled native DLL, bytes | 647,934 | 654,164 |
| EXE plus DLL, bytes | 12,116,222 | 12,121,428 |
| Cold Cargo release compile, seconds | 68.08 | 53.17 |

The measured BC7 latency shifted by about 0.5%. The five-run ranges overlap, so the result does not establish a repeatable speedup. The candidate's last private-memory sample exceeded the Plan A range. The DLL grew by 6,230 bytes and the pair grew by 5,206 bytes. Compile times are one cold build per configuration on the same host, with uncontrolled background activity. The candidate package took 60.30 seconds including native configure/build, numerical validation, Cargo and file staging. Full-game latency and memory remain unmeasured.

| Run | Plan A ns/block | Candidate ns/block | Plan A working / private bytes | Candidate working / private bytes |
| ---: | ---: | ---: | --- | --- |
| 1 | 213.9 | 206.6 | 9428992 / 23674880 | 9125888 / 23425024 |
| 2 | 207.0 | 207.7 | 8785920 / 23371776 | 8822784 / 23400448 |
| 3 | 208.8 | 207.7 | 9166848 / 23793664 | 8880128 / 23408640 |
| 4 | 207.2 | 211.2 | 8896512 / 23453696 | 8880128 / 23408640 |
| 5 | 210.0 | 208.1 | 9125888 / 23683072 | 9285632 / 24920064 |

Rust 1.98.1 used the workspace release profile for both configurations. MSYS2 UCRT64 GNU 16.2.0 used `-O2 -fno-lto -Wall -Wextra -Werror` for native C/C++, with C17 and C++20. The Fortran DLL option uses GNU Fortran 2018, `-cpp -O2 -Wall -Wextra -Werror`. SHA-256 values below identify the measured binaries.

| Binary | Plan A | Candidate |
| --- | --- | --- |
| Formats test EXE | `A4811864E96410BD26370A2628B25C9DD2BD9EF5BAB3D80D31E092EF37684009` | `57B0089ABE459AF3D4AC63930F536A15DC4DB4A739043F2EC25282F574CEB9C0` |
| DLL used for timing | `96C9888C30E0F152C9536A15D32A53AA9881900BC4774A9993BE71E49598BF54` | `63D58E0AA227EFCCAA20C93AA93C84912BA614E967A56E7F430B962EED5EA970` |
| Release host EXE | `566ECD92DAFA592CDD9B47E219F4CADB923A4BAF5BA39E96FD0083AAC2951130` | `B19B5C3C67DC9D03A618116263C34AF924E2424AF5330BA6A7D62A5C1B9F1F2A` |

## Validation and blockers

The formats suite passed 46 tests with seven ignored. The added test compares every output byte against the Rust reference on two threads with growing and shrinking requests, and verifies recovery after rejection. The native numerical check, DirectStorage tests and signed Agility packaging passed. Retail BC7 fixtures and a controlled game run were outside these measurements.

A Rust-free runtime still needs native guest executable loading and HLE, guest graphics and shader translation, DirectStorage queue and status semantics, and D3D12 allocation, descriptor, submission and fence ownership. Large Rust dependencies such as Windows bindings, zlib-rs and BLAKE3 have multiple live consumers. These need staged replacements plus suitable replay and asset-free fixtures before retiring the corresponding code. The existing native kernels and Rust references remain available for those comparisons.
