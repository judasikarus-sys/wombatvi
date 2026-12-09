//! What actually runs: printed at the start of `victory run` so that a log
//! names the emulator executable (path, SHA-256, the revision it was built
//! from), the native WOMBATVI DLLs the process loaded, and how every
//! `VICTORY_*` value given reads as an on/off switch. A log of an old build,
//! or of a switch an old build reads differently, is then visible as such.
//!
//! SHA-256 (not BLAKE3) so the hashes compare with `Get-FileHash` and the
//! deployment manifests.

use std::path::{Path, PathBuf};

/// The native DLLs WOMBATVI binds (raw-dylib imports: loaded with the process).
/// (`wombatvi_diag.dll`: diagnostics builds only, PHONE.P0.)
const NATIVE: [&str; 4] = ["fox_bc7_entropy.dll", "wombatvi_descriptor_live.dll", "wombatvi_dxr_scene.dll", "wombatvi_diag.dll"];

/// Prints the identity block.
pub fn report() {
    match std::env::current_exe() {
        Ok(exe) => println!("emulator       {} SHA-256 {}", exe.display(), file_sha256(&exe)),
        Err(e) => println!("emulator       path unknown ({e})"),
    }
    println!(
        "built from     {}{} (features: {})",
        env!("VICTORY_GIT_REVISION"),
        match env!("VICTORY_GIT_DIRTY") {
            "0" => "",
            "?" => ", working tree state unknown",
            _ => " with uncommitted changes",
        },
        features()
    );
    for name in NATIVE {
        match loaded_path(name) {
            Some(path) => println!("native dll     {} SHA-256 {}", path.display(), file_sha256(&path)),
            None => println!("native dll     {name} not loaded"),
        }
    }
    let mut vars: Vec<(String, String)> = std::env::vars().filter(|(k, _)| k.starts_with("VICTORY_")).collect();
    vars.sort();
    for (name, value) in vars {
        println!("switch         {name}={value} -> {}", reading(&value));
    }
}

/// How an on/off reader takes `value` (multistate and numeric settings are
/// read by their own parsers; they show as values).
fn reading(value: &str) -> &'static str {
    match wombatvi_formats::switch::parse(value) {
        Ok(Some(true)) => "on",
        Ok(Some(false)) => "off",
        Ok(None) => "unset",
        Err(_) => "a value (not an on/off spelling)",
    }
}

fn features() -> String {
    let all = [
        ("native-bc7", cfg!(feature = "native-bc7")),
        ("native-texture-scheduler", cfg!(feature = "native-texture-scheduler")),
        ("hybrid-preload", cfg!(feature = "hybrid-preload")),
        ("diagnostics", cfg!(feature = "diagnostics")),
    ];
    let on: Vec<&str> = all.iter().filter(|(_, on)| *on).map(|(n, _)| *n).collect();
    if on.is_empty() { "none".to_owned() } else { on.join(", ") }
}

#[cfg(windows)]
fn loaded_path(name: &str) -> Option<PathBuf> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // SAFETY: `wide` is NUL-terminated; GetModuleHandleW takes no reference.
    let module = unsafe { GetModuleHandleW(wide.as_ptr()) };
    if module.is_null() {
        return None;
    }
    let mut buf = vec![0u16; 32768];
    // SAFETY: `buf` holds `buf.len()` u16s; `module` is a loaded module.
    let n = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

#[cfg(not(windows))]
fn loaded_path(_: &str) -> Option<PathBuf> {
    None
}

fn file_sha256(path: &Path) -> String {
    match std::fs::read(path) {
        Ok(bytes) => sha256(&bytes).iter().map(|b| format!("{b:02X}")).collect(),
        Err(e) => format!("unreadable ({e})"),
    }
}

/// FIPS 180-4 SHA-256.
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] =
        [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut tail = data[data.len() / 64 * 64..].to_vec();
    tail.push(0x80);
    while tail.len() % 64 != 56 {
        tail.push(0);
    }
    tail.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in data[..data.len() / 64 * 64].chunks_exact(64).chain(tail.chunks_exact(64)) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 32];
    for (i, x) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(d: [u8; 32]) -> String {
        d.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn sha256_matches_the_standard_vectors() {
        assert_eq!(hex(sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(
            hex(sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // 55, 56 and 64 bytes: the padding's edge cases.
        assert_eq!(hex(sha256(&[b'a'; 55])), "9f4390f8d30c2dd92ec9f095b65e2b9ae9b0a925a5258e241c9f1e910f734318");
        assert_eq!(hex(sha256(&[b'a'; 56])), "b35439a4ac6f0948b6d6f9e3c6af0f5f590ce20f1bde7090ef7970686ec6738a");
        assert_eq!(hex(sha256(&[b'a'; 64])), "ffe054fe7ae0cb6dc65c3af9b61d5209f439851db43d0ba5997337df154668eb");
    }

    #[test]
    fn values_read_as_the_shared_parser_reads_them() {
        assert_eq!(reading("FRAN"), "off");
        assert_eq!(reading("FR\u{c5}N"), "off");
        assert_eq!(reading("TILL"), "on");
        assert_eq!(reading("1"), "on");
        assert_eq!(reading("0"), "off");
        assert_eq!(reading(""), "unset");
        assert_eq!(reading("balanced"), "a value (not an on/off spelling)");
    }
}
