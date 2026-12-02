# WOMBATVI — J.6 / J.7 headless benchmark

Date: 2026-12-02. J.7 revision: `54673d79735bf91b492534e10419d59bc9be8f91`.

Compiler: GCC C++20, `-O2 -fno-lto`. Native DLL SHA-256 (J.6D and J.7):
`BE879B4C17E1D8A342275596D1601BF56438DF948D11BD8B9169E0B97C64DA31`.

## J.7 matched bulk BC7

| Decoder | MB/s | ns/block |
|---|---:|---:|
| Rust reference | 55.56 | 288.08 |
| Optimised C++ | 76.12 | 210.42 |

**37.01% higher throughput**, mean of five repetitions per decoder.
200 timed native calls, zero reported fallbacks.
Each call decodes 16,384 blocks.

## J.7 HLE / RAM latency

Mean ns per request; ten samples per mode/configuration.

| Decoder + RAM backend | Off | Cold | Warm |
|---|---:|---:|---:|
| Rust + Reference | 1240.31 | 2171.97 | 185.04 |
| C++ + Reference | 742.13 | 1430.84 | 184.96 |
| Rust + Fortran | 1258.85 | 3492.75 | 184.22 |
| C++ + Fortran | 723.59 | 2059.18 | 185.55 |

Reference RAM: C++ reduced cache-off latency by 40.17% and cold-cache latency by 34.12%.
20,480 warm hits across all configurations; 120 RAM timing samples.

## J.6 cumulative optimisation stages

| Stage | MB/s | ns/block | Off ns | Cold ns | Warm ns |
|---|---:|---:|---:|---:|---:|
| A — Original O2 | 74.78 | 214.04 | 15582.27 | 16498.79 | 182.50 |
| B — Persistent entropy | 70.44 | 227.18 | 854.06 | 1553.83 | 183.75 |
| C — Persistent history | 70.10 | 228.24 | 751.45 | 1375.39 | 184.45 |
| D — Direct mode-6 packing | 79.98 | 200.12 | 730.08 | 1358.55 | 177.81 |

J.6D reduced single-block latency by 95.31% and cold-cache latency by 91.77% relative to J.6A.
J.6D bulk throughput was 41.91% above the earlier J.5 Rust mean (56.36 MB/s), a cross-session comparison.
J.7's 37.01% is the matched result and should be preferred for comparison.
The J.7 48% target is 82.229 MB/s.

## Validation and limitations

- J.6: 800 timed native bulk calls, zero reported fallbacks; final BCpack suite 12 passed, 2 ignored; HLE queue and both RAM backend tests passed.
- J.7: 19 successful test invocations; native differential test passed.
- The executed J.7 test binary still printed J6_NATIVE counters despite expected restoration of instrumentation; fresh test build recommended.
- HLE native fallback counters not independently verified.
- Synthetic repeated-stream workloads only; not gameplay, first-use latency or a separately compiled Foxhound comparison.
- Broader native mode, changed-table and concurrent decoding validation remain pending.
- Data source: local J.6 and J.7 benchmark logs dated 2026-12-02.
- Development assisted by OpenAI GPT-6.2.
