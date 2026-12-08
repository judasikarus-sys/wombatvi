//! Fingerprints the shader translator, so that cached translations
//! (`src/shader_cache.rs`) last until the translator itself changes and not
//! only until the next build of anything.

use std::path::{Path, PathBuf};

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn main() {
    // Only the isolated RTX.2 lib-test build opts into the fixed 620 SDK.
    // Normal application builds keep their own existing Agility exports.
    println!("cargo:rerun-if-env-changed=WOMBATVI_DXR_TEST_AGILITY");
    println!("cargo:rustc-check-cfg=cfg(wombatvi_dxr_test_agility)");
    if std::env::var_os("CARGO_FEATURE_NATIVE_DXR_TEST").is_some()
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
        && std::env::var("WOMBATVI_DXR_TEST_AGILITY").as_deref() == Ok("620")
    {
        println!("cargo:rustc-cfg=wombatvi_dxr_test_agility");
        println!("cargo:rustc-link-arg=/EXPORT:D3D12SDKVersion,DATA");
        println!("cargo:rustc-link-arg=/EXPORT:D3D12SDKPath,DATA");
    }
    let here = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let crates = here.join("..");
    let root = crates.join("..");
    // The translator, what it is built from, and the form entries are kept in.
    let mut all = vec![
        crates.join("victory-shader/Cargo.toml"),
        here.join("src/shader_cache.rs"),
        root.join("Cargo.lock"),
        root.join("rust-toolchain.toml"),
    ];
    let source = crates.join("victory-shader/src");
    println!("cargo:rerun-if-changed={}", source.display());
    files(&source, &mut all);
    all.sort();
    // SHADER.WAVE64.NATIVE: its files, and its regions of the others, are
    // fingerprinted apart (`VICTORY_WAVE64_NATIVE`): they only key the cache
    // entries of the programs `WOMBATVI_WAVE64_NATIVE` lists, so that the
    // other entries stay served.
    let mut wave64 = blake3::Hasher::new();
    let native = root.join("native/lds_footprint");
    println!("cargo:rerun-if-changed={}", native.display());
    let mut native_files = Vec::new();
    files(&native, &mut native_files);
    native_files.sort();
    for path in &native_files {
        println!("cargo:rerun-if-changed={}", path.display());
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let bytes: Vec<u8> = std::fs::read(path).unwrap_or_default().into_iter().filter(|&b| b != 13).collect();
        wave64.update(name.as_bytes());
        wave64.update(&(bytes.len() as u64).to_le_bytes());
        wave64.update(&bytes);
    }
    let mut hash = blake3::Hasher::new();
    for path in &all {
        println!("cargo:rerun-if-changed={}", path.display());
        // Names and line endings as they are in every checkout.
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut bytes: Vec<u8> = std::fs::read(path).unwrap_or_default().into_iter().filter(|&b| b != 13).collect();
        if matches!(name.as_str(), "wave64_native.rs" | "wave64_native_tests.rs") {
            wave64.update(name.as_bytes());
            wave64.update(&(bytes.len() as u64).to_le_bytes());
            wave64.update(&bytes);
            continue;
        }
        let (kept, apart) = wave64_regions(&name, &bytes);
        if !apart.is_empty() {
            wave64.update(name.as_bytes());
            wave64.update(&(apart.len() as u64).to_le_bytes());
            wave64.update(&apart);
        }
        bytes = kept;
        if name == "shader_cache.rs" {
            // Offline scheduling and publication reuse the existing key and encoding.
            let boundary = b"// Offline shader preparation (outside the translation fingerprint).";
            if let Some(at) = bytes.windows(boundary.len()).position(|window| window == boundary) {
                bytes.truncate(at);
            }
        }
        hash.update(name.as_bytes());
        hash.update(&(bytes.len() as u64).to_le_bytes());
        hash.update(&bytes);
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-env=VICTORY_TRANSLATOR={}", hash.finalize().to_hex());
    println!("cargo:rustc-env=VICTORY_WAVE64_NATIVE={}", wave64.finalize().to_hex());
}

/// `bytes` (a file without CRs) split into the lines outside the
/// SHADER.WAVE64.NATIVE regions and those inside, markers included. A region
/// is the lines from one whose text is `// WAVE64.NATIVE {` to one whose text
/// is `// WAVE64.NATIVE }` (leading spaces aside). Regions do not nest;
/// a marker out of place stops the build.
fn wave64_regions(name: &str, bytes: &[u8]) -> (Vec<u8>, Vec<u8>) {
    const OPEN: &[u8] = b"// WAVE64.NATIVE {";
    const CLOSE: &[u8] = b"// WAVE64.NATIVE }";
    let (mut kept, mut apart) = (Vec::with_capacity(bytes.len()), Vec::new());
    let mut inside = false;
    for line in bytes.split_inclusive(|&b| b == b'\n') {
        let text = line.strip_suffix(b"\n").unwrap_or(line);
        let start = text.iter().position(|&b| b != b' ').unwrap_or(text.len());
        let text = &text[start..];
        if text == OPEN {
            assert!(!inside, "{name}: `// WAVE64.NATIVE {{` inside a region");
            inside = true;
            apart.extend_from_slice(line);
        } else if text == CLOSE {
            assert!(inside, "{name}: `// WAVE64.NATIVE }}` outside a region");
            inside = false;
            apart.extend_from_slice(line);
        } else if inside {
            apart.extend_from_slice(line);
        } else {
            assert!(
                !text.windows(OPEN.len() - 2).any(|w| w == &OPEN[..OPEN.len() - 2]),
                "{name}: a WAVE64.NATIVE marker that is not a line of its own"
            );
            kept.extend_from_slice(line);
        }
    }
    assert!(!inside, "{name}: a `// WAVE64.NATIVE {{` region left open");
    (kept, apart)
}
