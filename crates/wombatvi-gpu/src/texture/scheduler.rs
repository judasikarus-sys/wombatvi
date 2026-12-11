//! TEXTURE.NUKE P0.6: the native batch choice for uploads ahead
//! (`VICTORY_TEXTURE_SCHEDULER`). The demand history, the Fortran
//! priority/budget/prediction plan and its validation are C17
//! (`native/upload_sched/upload_sched.c`, in `fox_bc7_entropy.dll`); the
//! queue is C17 (`upload_queue.c`). Rust only reads the switch, passes the
//! window from one to the other and claims the chosen jobs by handle.
use super::{JobQueue, BATCH};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::OnceLock;

#[link(name = "fox_bc7_entropy", kind = "raw-dylib")]
unsafe extern "C" {
    fn wombatvi_usched_note_v1(frame: u64, id: u64, lifetime: u64) -> i32;
    fn wombatvi_usched_plan_v1(frame: u64, n: u32, flags: *const i32, age: *const i32, bytes: *const i64,
        keys: *const u64, cap: u64, most: u32, out: *mut i32, count: *mut u32) -> i32;
    fn wombatvi_usched_stats_v1(out: *mut u64);
}
const OK: i32 = 0;
const MOST: usize = 1024;

/// TEXTURE.NUKE P0.6: a draw read the texture at title address `id`, host copy
/// `serial`, through a table (real demand; the caller excludes the by-index
/// pass). Recorded only when the native plan chooses the batches.
pub(crate) fn demanded(id: usize, serial: u64) {
    if !authoritative() || id == 0 || serial == 0 {
        return;
    }
    // SAFETY: plain values.
    unsafe { wombatvi_usched_note_v1(crate::frame::current(), id as u64, serial) };
}

/// Demand observations noted since the start (native count).
pub(super) fn demand_noted() -> u64 {
    let mut s = [0u64; 4];
    // SAFETY: four slots.
    unsafe { wombatvi_usched_stats_v1(s.as_mut_ptr()) };
    s[0]
}

/// TEXTURE.NUKE P0.6: whether the native plan chooses each batch of uploads
/// ahead (`VICTORY_TEXTURE_SCHEDULER`, default off: the queue's order, urgent first).
pub(super) fn authoritative() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = wombatvi_formats::switch::on("VICTORY_TEXTURE_SCHEDULER");
        tracing::info!(
            "uploads ahead: batches chosen by {} (VICTORY_TEXTURE_SCHEDULER={})",
            if on { "the native plan (priority by urgency and age, within the batch's bytes)" } else { "the queue's order" },
            wombatvi_formats::switch::spelling(on)
        );
        on
    })
}

/// Batches chosen by the native plan, and those it left to the queue's order
/// (an empty plan or a refused call), since the start.
pub(super) static PLANNED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Takes a batch out of `queue` as the native plan chooses it (C17
/// `wombatvi_usched_plan_v1` over the window the C17 queue lays out, then
/// `take`). `None`: nothing taken; the caller takes the queue's order.
pub(super) fn select(queue: &mut JobQueue, hybrid: bool) -> Option<Vec<std::sync::Arc<super::Job>>> {
    let q = queue.native.as_ref()?.0.as_ptr();
    let mut flags = [0i32; MOST];
    let mut age = [0i32; MOST];
    let mut bytes = [0i64; MOST];
    let mut keys = [0u64; 2 * MOST];
    let (mut n, mut split) = (0u32, 0u32);
    // SAFETY: a live queue under the caller's lock; every array holds MOST
    // (keys: MOST pairs of u64).
    let rc = unsafe {
        super::native_queue::wombatvi_wuq_window_v1(q, MOST as u32, crate::host::now_us(), u32::from(!hybrid),
            flags.as_mut_ptr(), age.as_mut_ptr(), bytes.as_mut_ptr(), keys.as_mut_ptr(), &mut n, &mut split)
    };
    if rc != super::native_queue::OK || n == 0 {
        return None;
    }
    let mut chosen = [0i32; MOST];
    let mut count = 0u32;
    // SAFETY: the arrays hold n <= MOST entries (keys n pairs); `chosen` holds MOST.
    let rc = unsafe {
        wombatvi_usched_plan_v1(crate::frame::current(), n, flags.as_ptr(), age.as_ptr(), bytes.as_ptr(), keys.as_ptr(),
            BATCH.0, BATCH.1 as u32, chosen.as_mut_ptr(), &mut count)
    };
    if rc != OK || count == 0 {
        PLANNED[1].fetch_add(1, Relaxed);
        return None;
    }
    let mut handles = vec![0u64; count as usize];
    // SAFETY: as above; `chosen` (validated distinct and < n by the native plan)
    // and `handles` hold `count`; the window is the one just laid out (same lock).
    let rc = unsafe { super::native_queue::wombatvi_wuq_take_v1(q, n, split, chosen.as_ptr(), count, handles.as_mut_ptr()) };
    if rc != super::native_queue::OK {
        PLANNED[1].fetch_add(1, Relaxed);
        return None;
    }
    PLANNED[0].fetch_add(1, Relaxed);
    Some(handles.into_iter().filter_map(|h| queue.claim(h)).collect())
}
