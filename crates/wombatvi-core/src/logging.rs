//! One tracing setup for every binary.
//!
//! Filter with `VICTORY_LOG` (falls back to `RUST_LOG`), e.g.
//! `VICTORY_LOG=wombatvi_loader=trace,info`. Debug and trace output exist
//! only in builds with the `diagnostics` feature; a plain release build
//! logs info and above whatever the filter asks for.

use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// The most verbose level this build can log.
const CAP: LevelFilter = if cfg!(feature = "diagnostics") {
    LevelFilter::TRACE
} else {
    LevelFilter::INFO
};

/// PHONE.P0: in diagnostics builds every line's time is followed by
/// `f=<n>`, the frame being built, from the native frame clock
/// (`native/diag_trigger`, `wombatvi_diag.dll`, which such builds load).
#[cfg(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64"))]
mod frame_stamp {
    use tracing_subscriber::fmt::format::Writer;
    use tracing_subscriber::fmt::time::{FormatTime, SystemTime};

    #[link(name = "wombatvi_diag", kind = "raw-dylib")]
    unsafe extern "C" {
        fn wdg_frame_v1() -> u64;
    }

    pub(super) struct Stamp;

    impl FormatTime for Stamp {
        fn format_time(&self, w: &mut Writer<'_>) -> std::fmt::Result {
            SystemTime.format_time(w)?;
            // SAFETY: reads an atomic counter.
            write!(w, " f={}", unsafe { wdg_frame_v1() })
        }
    }
}

#[cfg(all(test, feature = "diagnostics", target_env = "msvc", target_arch = "x86_64"))]
mod tests {
    use tracing_subscriber::fmt::format::Writer;
    use tracing_subscriber::fmt::time::FormatTime;

    /// Needs wombatvi_diag.dll on PATH. Nothing is presented in a test, so
    /// the frame being built is 1.
    #[test]
    fn lines_are_stamped_with_the_frame_being_built() {
        let mut line = String::new();
        super::frame_stamp::Stamp.format_time(&mut Writer::new(&mut line)).unwrap();
        assert!(line.ends_with("Z f=1"), "{line}");
    }
}

pub fn init(default_level: &str) {
    let filter = std::env::var("VICTORY_LOG")
        .or_else(|_| std::env::var("RUST_LOG"))
        .ok()
        .and_then(|v| EnvFilter::try_new(v).ok())
        .unwrap_or_else(|| EnvFilter::new(default_level));
    let layer = tracing_subscriber::fmt::layer()
        .with_target(true)
        .with_writer(std::io::stderr);
    #[cfg(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64"))]
    let layer = layer.with_timer(frame_stamp::Stamp);
    let _ = tracing_subscriber::registry()
        .with(CAP)
        .with(filter)
        .with(layer)
        .try_init();
}
