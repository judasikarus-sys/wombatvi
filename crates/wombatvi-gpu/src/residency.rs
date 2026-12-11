//! Host-memory admission for speculative texture work and reusable upload storage.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;
static PRESSURED: AtomicBool = AtomicBool::new(false);
static HEADROOM: AtomicU64 = AtomicU64::new(u64::MAX);

fn memory_status() -> Option<MEMORYSTATUSEX> {
    // SAFETY: the API initializes the fields of a correctly sized structure.
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status)
}

#[cfg(feature = "hybrid-preload")]
#[link(name = "fox_bc7_entropy", kind = "raw-dylib")]
unsafe extern "C" {
    fn wombatvi_texture_ram_budget_v2(
        now_ms: u64,
        configured: u64,
        cached: u64,
        staging: u64,
        io_in_flight: u64,
        pressured: u32,
    ) -> u64;
    #[cfg(test)]
    fn wombatvi_texture_ram_budget_from_v1(
        free_without_us: u64,
        configured: u64,
        staging: u64,
        io_in_flight: u64,
        pressured: u32,
    ) -> u64;
}

/// Caps optional CPU texture storage before active staging and I/O charges.
/// `cached`: the bytes the RAM cache holds now (TEXTURE.NUKE P0.6: the native
/// budget adds them and the live staging back to the sampled free memory, so
/// neither is counted twice; `native/ram_budget.h`).
#[cfg(feature = "hybrid-preload")]
pub fn texture_ram_budget(configured: u64, cached: u64, io_in_flight: u64) -> u64 {
    // SAFETY: the native budget takes only scalar snapshots and owns its state.
    unsafe {
        wombatvi_texture_ram_budget_v2(
            crate::host::coarse_ms(),
            configured,
            cached,
            crate::texture::live_staging_bytes(),
            io_in_flight,
            u32::from(pressured()),
        )
    }
}

#[cfg(all(test, feature = "hybrid-preload"))]
mod ram_budget_tests {
    use super::{GIB, wombatvi_texture_ram_budget_from_v1 as from};

    /// TEXTURE.NUKE P0.6: the budget's arithmetic, exactly (no system call).
    /// Free memory is given as if we held nothing; staging and I/O are
    /// charged once.
    #[test]
    fn staging_and_the_cache_are_counted_once() {
        // SAFETY: scalar arguments only.
        let b = |free, cap, staging, io, pressured| unsafe { from(free, cap, staging, io, pressured) };
        // Plenty free: the 16 GiB cap binds; staging and I/O come off it.
        assert_eq!(b(100 * GIB, 16 * GIB, 2 * GIB, GIB, 0), 13 * GIB);
        // Free binds: (24 - 8) / 2 = 8 GiB, then staging once.
        assert_eq!(b(24 * GIB, 16 * GIB, 2 * GIB, 0, 0), 6 * GIB);
        // The v1 rule on the same machine state: the sample lacks the 2 GiB
        // of staging and 4 GiB the cache holds (free 18), and staging came
        // off again: (18 - 8) / 2 - 2 = 3 GiB, not 6.
        assert_eq!(b(18 * GIB, 16 * GIB, 2 * GIB, 0, 0), 3 * GIB);
        // Saturation, pressure, no sample.
        assert_eq!(b(9 * GIB, 16 * GIB, 2 * GIB, 0, 0), 0);
        assert_eq!(b(100 * GIB, 16 * GIB, 0, 0, 1), 0);
        assert_eq!(b(u64::MAX, 16 * GIB, 0, 0, 0), 0);
        assert_eq!(b(100 * GIB, 16 * GIB, 20 * GIB, 0, 0), 0);
    }

    /// The sampling half of v2: bytes the cache holds are added back to the
    /// sampled free memory (half of them reach the budget, uncapped). Two
    /// fresh samples (the clock argument is ours) a moment apart; the
    /// machine's own free memory may move a little between them.
    #[test]
    fn the_sample_adds_back_what_the_cache_holds() {
        use super::wombatvi_texture_ram_budget_v2 as v2;
        let at = 1u64 << 60;
        // SAFETY: scalar arguments only.
        let none = unsafe { v2(at, u64::MAX, 0, 0, 0, 0) };
        let held = unsafe { v2(at + 1_000, u64::MAX, 4 * GIB, 0, 0, 0) };
        if none == 0 {
            println!("less than 8 GiB free: the add-back is not visible here (SKIPPED, not passed)");
            return;
        }
        let gained = held as i128 - none as i128;
        let want = (2 * GIB) as i128;
        assert!((gained - want).abs() < (256 << 20), "budget rose {gained} bytes for 4 GiB held, want about {want}");
    }
}

#[cfg(feature = "hybrid-preload")]
pub fn texture_ram_stats_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| wombatvi_formats::switch::on("VICTORY_RAM_STATS"))
}

#[cfg(feature = "hybrid-preload")]
pub(crate) fn log_texture_ram_window() {
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if !texture_ram_stats_enabled() {
        return;
    }
    let mut process = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: the process is current and the output structure is sized.
    let working = (unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut process, process.cb) } != 0)
        .then_some(process.WorkingSetSize);
    let video = crate::host::host().and_then(|host| host.video_memory_groups());
    let headroom = memory_status().map(|s| (s.ullAvailPhys, s.ullAvailPageFile));
    let [footprint, reuploads] = crate::texture::RAM_UPLOAD_STATS.each_ref()
        .map(|counter| counter.swap(0, Ordering::Relaxed));
    tracing::info!(
        dxgi_local_budget_used = ?video.map(|groups| [groups[0][0], groups[0][1]]),
        dxgi_nonlocal_budget_used = ?video.map(|groups| [groups[1][0], groups[1][1]]),
        free_physical_and_commit_bytes = ?headroom,
        process_working_set_bytes = ?working,
        staging_bytes = crate::texture::live_staging_bytes(),
        recorded_texture_footprint_bytes = footprint,
        texture_refresh_reuploads = reuploads,
        allocation_backoff = upload_refused(),
        "texture RAM trial window"
    );
}

// The texture sweep may run for seconds inside a single submitted frame.
static NEXT_COMMIT_SAMPLE: AtomicU64 = AtomicU64::new(0);
static AVAILABLE_COMMIT: AtomicU64 = AtomicU64::new(u64::MAX);
static RETRY_UPLOAD_AT: AtomicU64 = AtomicU64::new(0);

pub(crate) fn allocation_error(error: &windows::core::Error) {
    if error.code() == windows::Win32::Foundation::E_OUTOFMEMORY {
        RETRY_UPLOAD_AT.fetch_max(crate::host::coarse_ms().saturating_add(500), Ordering::Relaxed);
    }
}

thread_local! {
    static STAGING_DEFERRED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn note_staging_deferred() {
    STAGING_DEFERRED.set(true);
}

pub(crate) fn take_staging_deferred() -> bool {
    STAGING_DEFERRED.replace(false)
}

pub(crate) fn upload_refused() -> bool {
    crate::host::coarse_ms() < RETRY_UPLOAD_AT.load(Ordering::Relaxed)
}

fn sample_commit(now: u64) -> u64 {
    let next = NEXT_COMMIT_SAMPLE.load(Ordering::Relaxed);
    if now >= next
        && NEXT_COMMIT_SAMPLE
            .compare_exchange(next, now.saturating_add(32), Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        && let Some(status) = memory_status()
    {
        AVAILABLE_COMMIT.store(status.ullAvailPageFile, Ordering::Relaxed);
    }
    AVAILABLE_COMMIT.load(Ordering::Relaxed)
}

fn has_upload_reserve(commit: u64, bake: bool) -> bool {
    // Keep a protective floor against Rust/game OOM aborts without starving
    // bindless world textures or one-shot ped decoration bakes when steady-state
    // commit headroom sits in the 1-4 GiB range on 32 GiB hosts.
    commit >= if bake { 256 * MIB } else { 512 * MIB }
}

fn has_growth_reserve(commit: u64, bake: bool) -> bool {
    // Growing a fresh 64 MiB upload block for speculative bindless prefetch
    // requires more headroom than reusing slices already committed inside the
    // staging pool.
    commit >= if bake { 256 * MIB } else { 1024 * MIB }
}

/// Leave commit for game allocations and submissions already in flight while
/// still letting bindless textures and one-shot material bakes upload.
pub(crate) fn admit_texture_pass(bake: bool) -> bool {
    let now = crate::host::coarse_ms();
    if now < RETRY_UPLOAD_AT.load(Ordering::Relaxed) {
        return false;
    }
    has_upload_reserve(sample_commit(now), bake)
}

/// Whether the staging allocator may commit a brand-new OS upload buffer
/// (reusing existing free ranges in already-committed pool blocks stays open
/// whenever `admit_texture_pass` is true).
pub(crate) fn allow_staging_growth(bake: bool) -> bool {
    let now = crate::host::coarse_ms();
    if now < RETRY_UPLOAD_AT.load(Ordering::Relaxed) {
        return false;
    }
    has_growth_reserve(sample_commit(now), bake)
}

/// The budgets of a smaller PC: with 32 GiB of RAM or less, or forced with
/// `VICTORY_RESIDENCY_LIMITED=1` (`=0` forces them off). On a 48 GiB PC with
/// a 12 GB RDNA2 card the driver still lost the device as the world streamed
/// in until these were forced on (Belobug fix loop, iterations 17-18).
pub(crate) fn limited_host_ram() -> bool {
    static LIMITED: OnceLock<bool> = OnceLock::new();
    *LIMITED.get_or_init(|| {
        let forced = std::env::var("VICTORY_RESIDENCY_LIMITED").ok();
        let limited = match forced.as_deref() {
            Some("1") => true,
            Some("0") => false,
            _ => memory_status().is_some_and(|s| s.ullTotalPhys <= 32 * GIB),
        };
        if forced.is_some() {
            tracing::info!(limited, "host-memory budgets of a smaller PC (VICTORY_RESIDENCY_LIMITED)");
        }
        limited
    })
}

fn next_pressure(was: bool, physical: u64, commit: u64) -> bool {
    if was {
        physical < 5 * GIB || commit < 6 * GIB
    } else {
        physical <= 3 * GIB || commit <= 4 * GIB
    }
}

/// Called by the once-per-second submission sweep. A failed sample keeps the last good state.
pub(crate) fn refresh() {
    let Some(status) = memory_status() else { return };
    let (physical, commit) = (status.ullAvailPhys, status.ullAvailPageFile);
    HEADROOM.store(physical.min(commit), Ordering::Relaxed);
    let was = pressured();
    let pressure = next_pressure(was, physical, commit);
    if pressure != was {
        PRESSURED.store(pressure, Ordering::Relaxed);
        if pressure {
            tracing::warn!(
                pid = std::process::id(),
                frame = crate::frame::current(),
                physical_free_mib = physical >> 20,
                available_commit_mib = commit >> 20,
                buffer_mirror_span_mib = crate::shadow::live_span_bytes() >> 20,
                texture_staging_mib = crate::texture::live_staging_bytes() >> 20,
                spare_scratch_mib = crate::host::ALIVE[4].load(Ordering::Relaxed) >> 20,
                game_filled_gpu_texture_mib = crate::resource::KINDS[1].load(Ordering::Relaxed) >> 20,
                "host memory pressure: limiting texture prefetch and idle upload storage"
            );
        } else {
            tracing::info!(physical_free_mib = physical >> 20, available_commit_mib = commit >> 20, "host memory pressure cleared");
        }
    }
}

pub(crate) fn headroom() -> Option<u64> {
    let bytes = HEADROOM.load(Ordering::Relaxed);
    (bytes != u64::MAX).then_some(bytes)
}

pub(crate) fn pressured() -> bool {
    PRESSURED.load(Ordering::Relaxed)
}

/// True when OS commit headroom is critically low (< 1.5 GiB) or an allocation
/// just failed with `E_OUTOFMEMORY`, requiring emergency throttling.
pub(crate) fn critical_commit() -> bool {
    let now = crate::host::coarse_ms();
    now < RETRY_UPLOAD_AT.load(Ordering::Relaxed) || sample_commit(now) < 1536 * MIB
}

/// A soft per-frame admission limit. A single texture can cross it. The
/// queue retains unserved slots so they can be retried on later frames.
pub(crate) fn prefetch_limit(bytes: u64, pressure: bool, critical: bool, limited: bool, staging: u64) -> u64 {
    if critical {
        bytes.min(16 << 20)
    } else if pressure || (limited && staging >= GIB) {
        bytes.min(64 << 20)
    } else {
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bake_and_lookahead_leave_room_for_live_game_allocations() {
        for (commit, bake, lookahead, growth) in [
            (128 * MIB, false, false, false),
            (256 * MIB, true, false, false),
            (512 * MIB, true, true, false),
            (768 * MIB, true, true, false),
            (1024 * MIB, true, true, true),
        ] {
            assert_eq!(has_upload_reserve(commit, true), bake);
            assert_eq!(has_upload_reserve(commit, false), lookahead);
            assert_eq!(has_growth_reserve(commit, false), growth);
        }
    }

    #[test]
    fn either_constraint_enters_pressure_and_both_must_recover() {
        assert!(next_pressure(false, 12 * GIB, 4 * GIB));
        assert!(next_pressure(false, 3 * GIB, 16 * GIB));
        assert!(next_pressure(true, 4 * GIB, 7 * GIB));
        assert!(next_pressure(true, 6 * GIB, 5 * GIB));
        assert!(!next_pressure(true, 5 * GIB, 6 * GIB));
        assert!(!next_pressure(false, 4 * GIB, 5 * GIB));
    }

    #[test]
    fn prefetch_respects_existing_budgets_and_resumes_after_recovery() {
        assert_eq!(prefetch_limit(512 << 20, false, false, true, GIB), 64 << 20);
        assert_eq!(prefetch_limit(512 << 20, false, false, true, GIB - 1), 512 << 20);
        assert_eq!(prefetch_limit(512 << 20, false, false, false, 2 * GIB), 512 << 20);
        assert_eq!(prefetch_limit(0, true, true, false, 0), 0);
        assert_eq!(prefetch_limit(8 << 20, true, true, false, 0), 8 << 20);
        assert_eq!(prefetch_limit(512 << 20, true, false, false, 0), 64 << 20);
        assert_eq!(prefetch_limit(512 << 20, true, true, false, 0), 16 << 20);
        assert_eq!(prefetch_limit(192 << 20, false, false, false, 0), 192 << 20);
    }
}
