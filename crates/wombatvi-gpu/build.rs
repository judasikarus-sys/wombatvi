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
    // The test executables export the Agility SDK request themselves
    // (src/agility_test.rs, any features); the runtime goes beside them.
    let here = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let crates = here.join("..");
    let root = crates.join("..");
    deploy_agility(&root);
    // The translator, what it is built from, and the form entries are kept in.
    let mut all = vec![
        crates.join("wombatvi-shader/Cargo.toml"),
        here.join("src/shader_cache.rs"),
        root.join("Cargo.lock"),
        root.join("rust-toolchain.toml"),
    ];
    let source = crates.join("wombatvi-shader/src");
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
        let bytes = legacy_names(&name, bytes);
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
        bytes = legacy_names(&name, bytes);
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

/// AGILITY.TEST: puts the Agility SDK runtime the test executables ask for
/// (`src/agility_test.rs`, 1.620) in `deps\D3D12` beside them. Taken from
/// `WOMBATVI_AGILITY_DIR` (a folder holding `D3D12Core.dll`, or a `D3D12`
/// folder holding it), else the repository's `agility\D3D12`
/// (scripts/get-d3d12.ps1), else `target\release\D3D12`; only a file whose
/// version is 1.620. Copied only when the copy there differs (through a
/// temporary name: two crates' build scripts may run at once). Without one,
/// a warning: the GPU tests then fail on Windows 10 (`agility_test`).
fn deploy_agility(root: &Path) {
    const SDK: u32 = 620;
    println!("cargo:rerun-if-env-changed=WOMBATVI_AGILITY_DIR");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
        || std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("x86_64")
    {
        return;
    }
    let mut folders = Vec::new();
    if let Some(dir) = std::env::var_os("WOMBATVI_AGILITY_DIR").map(PathBuf::from) {
        folders.push(dir.join("D3D12"));
        folders.push(dir);
    }
    folders.push(root.join("agility").join("D3D12"));
    folders.push(root.join("target").join("release").join("D3D12"));
    let version = |dll: &[u8]| -> Option<u32> {
        // VS_FIXEDFILEINFO: file version 1.<sdk>.<patch>.0.
        let at = dll.windows(4).position(|w| w == 0xFEEF_04BD_u32.to_le_bytes())?;
        let most = u32::from_le_bytes(dll.get(at + 8..at + 12)?.try_into().ok()?);
        (most >> 16 == 1).then_some(most & 0xffff)
    };
    let mut chosen = None;
    for folder in &folders {
        let dll = folder.join("D3D12Core.dll");
        println!("cargo:rerun-if-changed={}", dll.display());
        if let Ok(bytes) = std::fs::read(&dll) {
            match version(&bytes) {
                Some(SDK) => {
                    chosen = Some((folder.clone(), bytes));
                    break;
                }
                v => println!("cargo:warning={} is Agility SDK {v:?}, not {SDK}: not used", dll.display()),
            }
        }
    }
    let Some(out) = std::env::var_os("OUT_DIR").map(PathBuf::from) else { return };
    // OUT_DIR is <target>/<profile>/build/<package>-<hash>/out.
    let Some(profile) = out.ancestors().nth(3) else { return };
    let to = profile.join("deps").join("D3D12");
    let Some((from, bytes)) = chosen else {
        println!(
            "cargo:warning=no D3D12Core.dll 1.{SDK} for the GPU tests (WOMBATVI_AGILITY_DIR, agility\\D3D12 or target\\release\\D3D12): \
             run scripts\\get-d3d12.ps1; {} keeps what it holds",
            to.display()
        );
        return;
    };
    let _ = std::fs::create_dir_all(&to);
    let mut files = vec![("D3D12Core.dll", bytes)];
    for extra in ["d3d12SDKLayers.dll", "LICENSE.txt"] {
        if let Ok(b) = std::fs::read(from.join(extra)) {
            files.push((extra, b));
        }
    }
    for (name, bytes) in files {
        let target = to.join(name);
        if std::fs::read(&target).is_ok_and(|have| have == bytes) {
            continue;
        }
        let temporary = to.join(format!("{name}.{}.tmp", std::process::id()));
        let copied = std::fs::write(&temporary, &bytes).and_then(|()| std::fs::rename(&temporary, &target));
        if let Err(e) = copied {
            let _ = std::fs::remove_file(&temporary);
            // Another build script may have put the same file there.
            if !std::fs::read(&target).is_ok_and(|have| have == bytes) {
                println!("cargo:warning=could not put {name} in {}: {e}", to.display());
            }
        }
    }
}
/// WOMBATVI.REBRAND: the crates were renamed from `victory-*` to
/// `wombatvi-*` (and the application from `victory` to `wombatvi`). A name
/// is not part of a translation, so the fingerprint is taken over the bytes
/// as they were under the old names: every `wombatvi-<crate>` and
/// `wombatvi_<crate>` is read as `victory-<crate>` / `victory_<crate>`,
/// `apps/wombatvi/` as `apps/victory/`, and
/// in `Cargo.lock` the renamed packages go back to the places their old names
/// sort to. Cached translations therefore stay served across the rename.
const RENAMED: [&str; 9] = ["core", "pe", "loader", "hle", "gpu", "shader", "formats", "pipeline", "game"];

fn legacy_names(name: &str, bytes: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    'scan: while i < bytes.len() {
        // The application's folder, as source comments name it.
        if bytes[i..].starts_with(b"apps/wombatvi/") {
            out.extend_from_slice(b"apps/victory/");
            i += b"apps/wombatvi/".len();
            continue;
        }
        if bytes[i..].starts_with(b"wombatvi") && matches!(bytes.get(i + 8), Some(b'-' | b'_')) {
            let sep = bytes[i + 8];
            for krate in RENAMED {
                let end = i + 9 + krate.len();
                let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
                if bytes[i + 9..].starts_with(krate.as_bytes()) && !bytes.get(end).is_some_and(|&b| word(b)) {
                    out.extend_from_slice(b"victory");
                    out.push(sep);
                    out.extend_from_slice(krate.as_bytes());
                    i = end;
                    continue 'scan;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    if name == "Cargo.lock" { legacy_lock(&out) } else { out }
}

/// `Cargo.lock` (old names already restored) with the application's package
/// named `victory` again and the renamed packages, and the renamed entries of
/// each `dependencies` list, merged back into name order among the others,
/// whose own order is kept as Cargo wrote it.
fn legacy_lock(text: &[u8]) -> Vec<u8> {
    let Ok(text) = std::str::from_utf8(text) else { return text.to_vec() };
    let text = text.replace("\nname = \"wombatvi\"\n", "\nname = \"victory\"\n");
    let renamed = |n: &str| n == "victory" || RENAMED.iter().any(|k| n.strip_prefix("victory-") == Some(*k));
    const MARK: &str = "\n[[package]]\n";
    let mut parts = text.split(MARK);
    let head = parts.next().unwrap_or_default().to_string();
    let blocks: Vec<String> = parts.map(legacy_dependencies).collect();
    let block_name = |b: &String| {
        b.lines().find_map(|l| l.strip_prefix("name = \"")).and_then(|l| l.strip_suffix('"')).unwrap_or_default().to_string()
    };
    // Every block ends in one newline: before the next mark's, or at the end of the file.
    let mut out = head;
    for block in merge_by_name(blocks, block_name, &renamed) {
        out.push_str(MARK);
        out.push_str(&block);
        out.push('\n');
    }
    out.into_bytes()
}

/// One package block with the renamed entries of its `dependencies` merged
/// back into name order. Its trailing text is normalized to no newline (the
/// separator restores it).
fn legacy_dependencies(block: &str) -> String {
    let renamed = |n: &str| n == "victory" || RENAMED.iter().any(|k| n.strip_prefix("victory-") == Some(*k));
    let Some(start) = block.find("dependencies = [\n") else { return block.trim_end_matches('\n').to_string() };
    let body = start + "dependencies = [\n".len();
    let Some(len) = block[body..].find("\n]") else { return block.trim_end_matches('\n').to_string() };
    let entries: Vec<String> = block[body..body + len].split('\n').map(str::to_string).collect();
    let entry_name = |e: &String| e.trim().trim_start_matches('"').split([' ', '"']).next().unwrap_or_default().to_string();
    let entries = merge_by_name(entries, entry_name, &renamed);
    let mut out = block[..body].to_string();
    out.push_str(&entries.join("\n"));
    out.push_str(&block[body + len..]);
    out.trim_end_matches('\n').to_string()
}

/// `items` with those whose name is `renamed` taken out and merged back, in
/// name order, among the others (whose order is kept).
fn merge_by_name(items: Vec<String>, name: impl Fn(&String) -> String, renamed: &impl Fn(&str) -> bool) -> Vec<String> {
    let (mut moved, kept): (Vec<String>, Vec<String>) = items.into_iter().partition(|i| renamed(&name(i)));
    moved.sort_by_key(|i| name(i));
    let mut out = Vec::with_capacity(moved.len() + kept.len());
    let mut moved = moved.into_iter().peekable();
    for item in kept {
        while moved.peek().is_some_and(|m| name(m) < name(&item)) {
            out.extend(moved.next());
        }
        out.push(item);
    }
    out.extend(moved);
    out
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
