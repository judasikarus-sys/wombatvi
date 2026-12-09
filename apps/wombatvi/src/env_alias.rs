//! WOMBATVI.REBRAND: `WOMBATVI_*` is the canonical namespace of the
//! environment switches; the inherited `VICTORY_*` names stay accepted.
//!
//! Every switch is still read under its `VICTORY_*` name (by the Rust code,
//! the native libraries and the shader cache's key), so before anything else
//! runs each `WOMBATVI_<NAME>` is copied over `VICTORY_<NAME>`: the canonical
//! name wins when both are set, and a run that sets only the legacy name is
//! unchanged. Values are copied as they are, so the WOMBAT.BOOL spellings
//! (TILL/FRAN/FRÅN, 1/0 and the legacy booleans) keep their meaning, and a key
//! made from the `VICTORY_*` values stays the same whichever name was used.
//!
//! Original WOMBATVI code (AGPL-3.0-or-later).

use std::ffi::{OsStr, OsString};

const CANONICAL: &str = "WOMBATVI_";
const LEGACY: &str = "VICTORY_";

/// The legacy name a canonical one stands for, if it is one.
pub fn legacy_name(name: &OsStr) -> Option<OsString> {
    let name = name.to_str()?;
    let rest = name.get(..CANONICAL.len()).filter(|p| p.eq_ignore_ascii_case(CANONICAL)).map(|_| &name[CANONICAL.len()..])?;
    (!rest.is_empty()).then(|| OsString::from(format!("{LEGACY}{rest}")))
}

/// The pairs to set: each canonical switch's legacy name and value.
pub fn aliases(vars: impl IntoIterator<Item = (OsString, OsString)>) -> Vec<(OsString, OsString)> {
    vars.into_iter().filter_map(|(k, v)| legacy_name(&k).map(|legacy| (legacy, v))).collect()
}

/// Copies every `WOMBATVI_*` switch over its `VICTORY_*` name. Call first in
/// `main`, before any thread starts. Returns how many were copied.
pub fn apply() -> usize {
    let pairs = aliases(std::env::vars_os());
    for (name, value) in &pairs {
        // SAFETY: called at the start of `main`, before any other thread of
        // this process exists or reads the environment.
        unsafe { std::env::set_var(name, value) };
        #[cfg(windows)]
        crt_put(name, value);
    }
    pairs.len()
}

/// Also into the C runtime's own copy of the environment, which `getenv` in
/// native code that shares this process's UCRT reads (it is made at start-up,
/// before `main`, and is not updated by `SetEnvironmentVariableW`).
#[cfg(windows)]
fn crt_put(name: &OsStr, value: &OsStr) {
    use std::os::windows::ffi::OsStrExt;
    unsafe extern "C" {
        fn _wputenv_s(name: *const u16, value: *const u16) -> i32;
    }
    let wide = |s: &OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let (name, value) = (wide(name), wide(value));
    // SAFETY: two NUL-terminated wide strings that live through the call;
    // still before any other thread.
    let _ = unsafe { _wputenv_s(name.as_ptr(), value.as_ptr()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        list.iter().map(|(k, v)| (OsString::from(k), OsString::from(v))).collect()
    }

    #[test]
    fn canonical_names_map_to_legacy_ones() {
        assert_eq!(legacy_name(OsStr::new("WOMBATVI_GPU_JOURNAL")), Some(OsString::from("VICTORY_GPU_JOURNAL")));
        assert_eq!(legacy_name(OsStr::new("wombatvi_ram_offload")), Some(OsString::from("VICTORY_ram_offload")));
        assert_eq!(legacy_name(OsStr::new("WOMBATVI_")), None);
        assert_eq!(legacy_name(OsStr::new("VICTORY_GPU_JOURNAL")), None);
        assert_eq!(legacy_name(OsStr::new("WOMBAT_X")), None);
    }

    #[test]
    fn values_are_copied_unchanged() {
        let got = aliases(pairs(&[
            ("WOMBATVI_RAM_OFFLOAD", "TILL"),
            ("WOMBATVI_NATIVE_DETILE", "FRÅN"),
            ("VICTORY_GPU_JOURNAL", "1"),
            ("PATH", "x"),
        ]));
        assert_eq!(got, pairs(&[("VICTORY_RAM_OFFLOAD", "TILL"), ("VICTORY_NATIVE_DETILE", "FRÅN")]));
    }
}
