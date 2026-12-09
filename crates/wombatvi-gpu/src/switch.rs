//! The `VICTORY_*` on/off switches (`VICTORY_D3D12_DEBUG=TILL` and its siblings).
//!
//! WOMBAT.BOOL.2: read by the shared WOMBATVI parser
//! ([`wombatvi_formats::switch`]): `TILL` on, `FRAN`/`FRÅN` off, legacy `1`/`0`
//! (and on/off, true/false, yes/no) accepted, unset or empty the default, any
//! other value rejected (reported once) and the default kept. Upstream this
//! module took any set value but `0` as on, so `FRAN` turned a switch on;
//! values such as `2` or `x` that used to switch on are now rejected.

/// Whether the environment variable `name` switches something on (off by
/// default).
pub(crate) fn on(name: &str) -> bool {
    wombatvi_formats::switch::on(name)
}

/// A switch that is on unless turned off (`FRAN`, legacy `0`), read once;
/// with `VICTORY_AB` naming it (diagnostics builds, `crate::ab`), on and off
/// while the title runs.
#[cfg(windows)]
#[macro_export]
#[doc(hidden)]
macro_rules! toggled {
    // A setting that also takes values of its own (a number, a word): on
    // unless off (`FRAN`, legacy `0`); its other values are not rejected.
    ($name:literal, values) => {{
        #[cfg(feature = "diagnostics")]
        {
            static BIT: std::sync::OnceLock<Result<bool, u32>> = std::sync::OnceLock::new();
            match BIT.get_or_init(|| match $crate::ab::bit($name) {
                Some(bit) => Err(bit),
                None => Ok(::wombatvi_formats::switch::normalized($name).map_or(true, |v| v != "0")),
            }) {
                Ok(on) => *on,
                Err(bit) => $crate::ab::on(*bit),
            }
        }
        #[cfg(not(feature = "diagnostics"))]
        {
            static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            *ON.get_or_init(|| ::wombatvi_formats::switch::normalized($name).map_or(true, |v| v != "0"))
        }
    }};
    ($name:literal) => {{
        #[cfg(feature = "diagnostics")]
        {
            static BIT: std::sync::OnceLock<Result<bool, u32>> = std::sync::OnceLock::new();
            match BIT.get_or_init(|| match $crate::ab::bit($name) {
                Some(bit) => Err(bit),
                None => Ok(::wombatvi_formats::switch::default_on($name)),
            }) {
                Ok(on) => *on,
                Err(bit) => $crate::ab::on(*bit),
            }
        }
        #[cfg(not(feature = "diagnostics"))]
        {
            static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            *ON.get_or_init(|| ::wombatvi_formats::switch::default_on($name))
        }
    }};
}

/// A switch that is off unless turned on (`TILL`, legacy `1`), read once;
/// with `VICTORY_AB` naming it (diagnostics builds), on and off while the
/// title runs.
#[cfg(windows)]
#[macro_export]
#[doc(hidden)]
macro_rules! asked_for {
    ($name:literal) => {{
        static ASKED: std::sync::OnceLock<Result<bool, u32>> = std::sync::OnceLock::new();
        let asked = ASKED.get_or_init(|| {
            #[cfg(feature = "diagnostics")]
            if let Some(bit) = $crate::ab::bit($name) {
                return Err(bit);
            }
            Ok(::wombatvi_formats::switch::on($name))
        });
        match *asked {
            Ok(on) => on,
            #[cfg(feature = "diagnostics")]
            Err(bit) => $crate::ab::on(bit),
            #[cfg(not(feature = "diagnostics"))]
            Err(_) => false,
        }
    }};
}

#[cfg(test)]
mod tests {
    use wombatvi_formats::switch::{parse, value_off, value_on};

    #[test]
    fn documented_values_keep_their_meaning() {
        // Documented upstream as `=1` (on) and `=0` (off): unchanged.
        assert!(value_on("1") && value_off("0"));
        assert!(value_on("TILL") && value_off("FRAN") && value_off("FRÅN"));
    }

    #[test]
    fn fran_never_switches_on() {
        // Upstream took any value but `0` as on.
        for v in ["FRAN", "fran", "FRÅN", "från"] {
            assert!(!value_on(v), "{v:?}");
            assert!(value_off(v), "{v:?}");
        }
    }

    #[test]
    fn other_values_are_rejected_not_on() {
        // These switched on upstream; now rejected: the switch keeps its default.
        for v in ["2", "00", "x", "enabled"] {
            assert!(parse(v).is_err() && !value_on(v) && !value_off(v), "{v:?}");
        }
    }
}
