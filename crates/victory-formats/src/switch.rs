//! On/off environment switches.
//!
//! `1`, `on`, `true` and `yes` turn a switch on; `0`, `off`, `false`, `no`,
//! an unset variable and anything unrecognised leave it off. Case and
//! surrounding spaces are ignored. The older `TILL` (on) and `FRAN`/`FRÅN`
//! (off) spellings are still accepted so existing commands keep working.
//!
//! `experimental-memory` compiles this same file (it cannot depend on this
//! crate), so it must stay free of other crate items.

/// Whether the value of a switch turns it on.
pub fn value_on(value: &str) -> bool {
    let v = value.trim();
    ["1", "on", "true", "yes", "till"].iter().any(|on| v.eq_ignore_ascii_case(on))
}

/// Whether environment variable `name` is set to an on value.
pub fn on(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| v.to_str().is_some_and(value_on))
}

/// The first of `names` that is set decides, as [`on`] does.
pub fn first_on(names: &[&str]) -> bool {
    names
        .iter()
        .find_map(std::env::var_os)
        .is_some_and(|v| v.to_str().is_some_and(value_on))
}

#[cfg(test)]
mod tests {
    use super::value_on;

    #[test]
    fn on_values() {
        for v in ["1", "on", "ON", "true", "True", "yes", " 1 ", "TILL", "till"] {
            assert!(value_on(v), "{v:?}");
        }
    }

    #[test]
    fn off_values() {
        for v in ["0", "off", "false", "no", "", "FRAN", "FRÅN", "fran", "2", "enabled", "11"] {
            assert!(!value_on(v), "{v:?}");
        }
    }
}
