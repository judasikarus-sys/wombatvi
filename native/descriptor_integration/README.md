# DESC.NUKE — native dynamic descriptor allocation

On Windows x64 MSVC, the C++20 allocator is mandatory for view heaps. The old
Rust occupancy, cursor, free-run search and batched release are compiled only
for unsupported targets (the pure search reference also remains in tests).
Sampler heaps have no dynamic allocator. AVX2 is selected with packed scalar
fallback on CPUs without AVX2. The legacy Cargo feature `native-descriptors`
is a compatibility no-op, and `WOMBATVI_NATIVE_DESCRIPTORS` no longer selects
an allocator on Windows x64 MSVC. Native allocation failure never switches to
Rust. Existing Rust list-completion and COM resource ownership are unchanged.

The root CMake project now includes the `wombatvi_descriptor_live` target.
Build it with Windows x64 GNU UCRT64, C++20, -O2, no LTO. Example (PowerShell):

```powershell
$ucrt = 'G:\msys64\ucrt64\bin'
$env:PATH = "$ucrt;$env:PATH"
cmake -S . -B target/desc-native -G Ninja -DCMAKE_BUILD_TYPE=Release "-DCMAKE_C_COMPILER=$ucrt\gcc.exe" "-DCMAKE_CXX_COMPILER=$ucrt\g++.exe" "-DCMAKE_ASM_COMPILER=$ucrt\gcc.exe" -DCMAKE_INTERPROCEDURAL_OPTIMIZATION=OFF -DBUILD_TESTING=ON
cmake --build target/desc-native --target wombatvi_descriptor_live desc5a_query_check desc5a_allocator_check
ctest --test-dir target/desc-native -R '^desc5a_(query|allocator)$' --no-tests=error --output-on-failure
```

Check each command's exit status. The DLL is in
`target/desc-native/native/descriptor_integration/wombatvi_descriptor_live.dll`.
Package it next to each newly built `victory.exe` or Windows x64 MSVC GPU test
executable, with its required UCRT64 runtime DLLs (or UCRT64 on PATH). This is
now a mandatory runtime dependency even when the old Cargo feature is absent.
Existing release binaries and launchers are not automatically updated by the
migration installer. Do not deploy a newly built executable without its DLL.

DESC.2–4 virtual mappings, retirement and shader lookup remain isolated
fixtures. Guest descriptor remapping, production fence/list integration and
shader translation are not integrated by DESC.NUKE. No gameplay validation or
FPS claim. The one-million physical heap limit is unchanged.
