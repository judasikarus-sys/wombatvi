//! WOMBATVI on/off environment switches (WOMBAT.BOOL).
//!
//! `TILL` turns a switch on and `FRAN` (or `FRÅN`) turns it off; case and
//! surrounding spaces are ignored. Legacy spellings stay accepted so existing
//! commands keep working, but new configurations, launchers and documents
//! use `TILL`/`FRAN` only: `1`/`0` (all releases), and `on`/`off`,
//! `true`/`false`, `yes`/`no` (accepted since 2026-12-04). An unset or empty
//! variable leaves the switch at its default. Any other value is rejected:
//! it is reported (once per variable, on stderr and through [`set_reporter`])
//! and the switch keeps its default, instead of a typo silently turning a
//! feature on or off.
//!
//! Since WOMBAT.BOOL.2 the inherited upstream switches are read through this
//! parser too (directly, or through `wombatvi-gpu`'s `switch` module and its
//! `toggled!`/`asked_for!` macros), so `FRAN` never turns anything on.
//! Multistate and numeric settings keep their own parsing.
//!
//! `experimental-memory` compiles this same file (it cannot depend on this
//! crate), so it must stay free of other crate items.

use std::sync::Mutex;

/// The canonical on value.
pub const TILL: &str = "TILL";
/// The canonical off value.
pub const FRAN: &str = "FRAN";

/// The spelling of a value written for a switch: `TILL` or `FRAN`.
pub fn spelling(on: bool) -> &'static str {
    if on { TILL } else { FRAN }
}

/// A switch value that is neither on, off nor empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid(pub String);

/// Reads a switch value: `Ok(Some(true))` on, `Ok(Some(false))` off,
/// `Ok(None)` empty (the default applies), `Err` anything else.
pub fn parse(value: &str) -> Result<Option<bool>, Invalid> {
    let v = value.trim();
    if v.is_empty() {
        return Ok(None);
    }
    // Unicode case folding for `Å`/`å`; the others are ASCII.
    let lower = v.to_lowercase();
    match lower.as_str() {
        "till" | "1" | "on" | "true" | "yes" => Ok(Some(true)),
        "fran" | "från" | "0" | "off" | "false" | "no" => Ok(Some(false)),
        _ => Err(Invalid(v.to_owned())),
    }
}

/// Whether the value of a switch turns it on (rejected values do not).
pub fn value_on(value: &str) -> bool {
    parse(value) == Ok(Some(true))
}

/// Whether the value of a switch turns it off (rejected values do not).
pub fn value_off(value: &str) -> bool {
    parse(value) == Ok(Some(false))
}

/// What environment variable `name` asks for: `None` when unset, empty or
/// rejected (reported).
pub fn get(name: &str) -> Option<bool> {
    decide(name, std::env::var_os(name).as_deref())
}

fn decide(name: &str, value: Option<&std::ffi::OsStr>) -> Option<bool> {
    let value = value?;
    let Some(text) = value.to_str() else {
        report(name, &value.to_string_lossy());
        return None;
    };
    match parse(text) {
        Ok(asked) => asked,
        Err(Invalid(v)) => {
            report(name, &v);
            None
        }
    }
}

/// Whether `name` is set to an off value (for switches on by default).
pub fn off(name: &str) -> bool {
    get(name) == Some(false)
}

/// Whether `name` is set to an on value (for switches off by default).
pub fn on(name: &str) -> bool {
    get(name) == Some(true)
}

/// For multistate and numeric settings that also take on/off values: the
/// variable's value with an on spelling (`TILL`, legacy `1`, ...) given as
/// `"1"` and an off spelling (`FRAN`, `FRÅN`, legacy `0`, ...) as `"0"`, so
/// their `"1"`/`"0"` arms read the canonical spellings too; any other value
/// trimmed and unchanged (not rejected: such settings have values of their
/// own). `Err` when unset, as `std::env::var`.
pub fn normalized(name: &str) -> Result<String, std::env::VarError> {
    std::env::var(name).map(|value| normalize(&value))
}

fn normalize(value: &str) -> String {
    match parse(value) {
        Ok(Some(true)) => "1".to_owned(),
        Ok(Some(false)) => "0".to_owned(),
        _ => value.trim().to_owned(),
    }
}

/// Whether a switch that is on by default stays on: unset, empty, on, or a
/// rejected value (reported) leave it on; only an off value turns it off.
pub fn default_on(name: &str) -> bool {
    get(name) != Some(false)
}

/// The first of `names` that is set (and not empty) decides, as [`on`] does;
/// a rejected value there leaves the switch off.
pub fn first_on(names: &[&str]) -> bool {
    names
        .iter()
        .find_map(|n| std::env::var_os(n).filter(|v| !v.is_empty()).map(|v| (n, v)))
        .is_some_and(|(n, v)| decide(n, Some(&v)) == Some(true))
}

/// Rejected values, and the reporter that logs them.
struct Rejections {
    /// (variable, value), the first rejected value of each variable.
    seen: Vec<(String, String)>,
    reporter: Option<fn(&str)>,
}

static REJECTED: Mutex<Rejections> = Mutex::new(Rejections { seen: Vec::new(), reporter: None });

fn message(name: &str, value: &str) -> String {
    format!("{name}={value:?} is not an on/off value: use {TILL} or {FRAN} (legacy 1/0 accepted); the switch keeps its default")
}

fn report(name: &str, value: &str) {
    let mut rejected = REJECTED.lock().unwrap_or_else(|e| e.into_inner());
    if rejected.seen.iter().any(|(n, _)| n == name) {
        return;
    }
    rejected.seen.push((name.to_owned(), value.to_owned()));
    let text = message(name, value);
    eprintln!("WOMBATVI: {text}");
    if let Some(reporter) = rejected.reporter {
        reporter(&text);
    }
}

/// Sends every rejected value (those found so far, then each new one) to
/// `reporter`, such as a log.
pub fn set_reporter(reporter: fn(&str)) {
    let mut rejected = REJECTED.lock().unwrap_or_else(|e| e.into_inner());
    rejected.reporter = Some(reporter);
    for (name, value) in &rejected.seen {
        reporter(&message(name, value));
    }
}

/// The values rejected so far (variable, value).
pub fn rejected() -> Vec<(String, String)> {
    REJECTED.lock().unwrap_or_else(|e| e.into_inner()).seen.clone()
}

#[cfg(test)]
mod tests {
    use super::{Invalid, decide, normalize, parse, rejected, spelling, value_off, value_on};
    use std::ffi::OsStr;

    #[test]
    fn canonical_spellings() {
        for v in ["TILL", "till", "Till", "tIlL", " TILL ", "\tTILL\n"] {
            assert_eq!(parse(v), Ok(Some(true)), "{v:?}");
        }
        for v in ["FRAN", "fran", "Fran", "fRaN", " FRAN ", "FRÅN", "från", "Från", "fRåN", " FRÅN\t"] {
            assert_eq!(parse(v), Ok(Some(false)), "{v:?}");
        }
        assert_eq!((spelling(true), spelling(false)), ("TILL", "FRAN"));
    }

    #[test]
    fn legacy_spellings() {
        for v in ["1", " 1 ", "on", "ON", "true", "True", "yes", "YES"] {
            assert_eq!(parse(v), Ok(Some(true)), "{v:?}");
        }
        for v in ["0", " 0 ", "off", "OFF", "false", "False", "no", "NO"] {
            assert_eq!(parse(v), Ok(Some(false)), "{v:?}");
        }
    }

    #[test]
    fn empty_is_the_default() {
        for v in ["", " ", "\t"] {
            assert_eq!(parse(v), Ok(None), "{v:?}");
        }
    }

    #[test]
    fn other_values_are_rejected() {
        for v in ["2", "00", "01", "10", "-1", "TIL", "TILLL", "FRANN", "FRA", "FR AN", "enabled", "disabled", "y", "n", "t", "f", "TILL1", "FRANÅ", "FRÄN"] {
            assert_eq!(parse(v), Err(Invalid(v.trim().to_owned())), "{v:?}");
            assert!(!value_on(v) && !value_off(v), "{v:?}");
        }
    }

    #[test]
    fn multistate_values_are_normalized_not_rejected() {
        for (v, want) in [("TILL", "1"), (" till ", "1"), ("1", "1"), ("FRAN", "0"), ("FRÅN", "0"), ("från", "0"), ("0", "0"), ("off", "0")] {
            assert_eq!(normalize(v), want, "{v:?}");
        }
        // A setting's own values pass through trimmed, and are not reported.
        for (v, want) in [("2", "2"), (" light ", "light"), ("whole", "whole"), ("0.01,1000,1000", "0.01,1000,1000"), ("", "")] {
            assert_eq!(normalize(v), want, "{v:?}");
        }
        assert!(rejected().iter().all(|(_, v)| v != "light" && v != "whole"));
    }

    #[test]
    fn variables_are_read_and_rejections_reported_once() {
        let name = "WOMBATVI_SWITCH_TEST_ONLY_A";
        assert_eq!(decide(name, None), None);
        assert_eq!(decide(name, Some(OsStr::new("TILL"))), Some(true));
        assert_eq!(decide(name, Some(OsStr::new("FRÅN"))), Some(false));
        assert_eq!(decide(name, Some(OsStr::new(""))), None);
        assert_eq!(decide(name, Some(OsStr::new("enabled"))), None);
        assert_eq!(decide(name, Some(OsStr::new("maybe"))), None);
        let ours: Vec<_> = rejected().into_iter().filter(|(n, _)| n == name).collect();
        assert_eq!(ours, vec![(name.to_owned(), "enabled".to_owned())]);
    }
}
