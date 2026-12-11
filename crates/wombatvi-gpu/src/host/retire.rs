// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 WOMBATVI contributors
//
//! TEXTURE.NUKE P0.5: deferred destruction through the C17 retirement
//! queue (`native/retire_queue/retire_queue.c`, in
//! `wombatvi_descriptor_live`). The queue keeps retired objects in order by
//! the submission they wait for, decides "release now or wait", applies the
//! lag and counts; this side only hands objects over (a COM reference, or a
//! boxed Rust value) with the function that releases them, and runs those
//! functions on what the queue says is due. The Rust `VecDeque` queue this
//! replaces is in Git history.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
use windows::core::Interface;

const OK: i32 = 0;
const NOW: i32 = 1;
const MORE: i32 = 2;

/// The one timeline used now: the host's submission numbers.
const SUBMISSIONS: u32 = 0;

type Release = unsafe extern "C" fn(*mut c_void);

#[repr(C)]
#[derive(Clone, Copy)]
struct Object {
    object: *mut c_void,
    release: Release,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Entry {
    value: u64,
    object: *mut c_void,
    release: Release,
}

#[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
unsafe extern "C" {
    fn wombatvi_wrq_create_v1(timelines: u32) -> *mut c_void;
    #[cfg(test)]
    fn wombatvi_wrq_destroy_v1(q: *mut c_void);
    fn wombatvi_wrq_shard_v1(q: *mut c_void) -> *mut c_void;
    fn wombatvi_wrq_shard_leave_v1(s: *mut c_void);
    fn wombatvi_wrq_retire_v1(
        s: *mut c_void,
        timeline: u32,
        started: u64,
        finished: u64,
        lag: u64,
        objects: *const Object,
        count: u32,
    ) -> i32;
    fn wombatvi_wrq_take_due_v1(
        q: *mut c_void,
        timeline: u32,
        finished: u64,
        lag: u64,
        out: *mut Entry,
        capacity: u32,
        count: *mut u32,
    ) -> i32;
    fn wombatvi_wrq_stats_v1(q: *mut c_void, out: *mut u64);
}

struct Queue(NonNull<c_void>);
// SAFETY: the C queue takes its own lock where threads meet (shards are
// per thread, take_due and stats are locked).
unsafe impl Send for Queue {}
unsafe impl Sync for Queue {}

fn queue() -> Option<&'static Queue> {
    static QUEUE: OnceLock<Option<Queue>> = OnceLock::new();
    QUEUE
        // SAFETY: plain creation; never destroyed (the process ends first).
        .get_or_init(|| NonNull::new(unsafe { wombatvi_wrq_create_v1(1) }).map(Queue))
        .as_ref()
}

/// This thread's shard of the process-wide queue, left (for another thread
/// to take) when the thread ends.
struct Held(std::cell::Cell<*mut c_void>);

impl Drop for Held {
    fn drop(&mut self) {
        let s = self.0.get();
        if !s.is_null() {
            // SAFETY: this thread's shard, left once.
            unsafe { wombatvi_wrq_shard_leave_v1(s) };
        }
    }
}

thread_local! {
    static SHARD: Held = const { Held(std::cell::Cell::new(std::ptr::null_mut())) };
}

/// Retires through this thread's shard: kept per thread, taken at the
/// first retirement. While the thread ends (its shard already left), one is
/// taken for the call and left again.
fn with_shard(f: impl FnOnce(Option<NonNull<c_void>>)) {
    match queue() {
        Some(q) => with_shard_of(&SHARD, q, f),
        None => f(None),
    }
}

/// [`with_shard`] for queue `q`, whose shard this thread keeps in `key`.
fn with_shard_of(key: &'static std::thread::LocalKey<Held>, q: &Queue, f: impl FnOnce(Option<NonNull<c_void>>)) {
    let mut f = Some(f);
    let done = key.try_with(|held| {
        let mut s = held.0.get();
        if s.is_null() {
            // SAFETY: a shard for this thread alone.
            s = unsafe { wombatvi_wrq_shard_v1(q.0.as_ptr()) };
            held.0.set(s);
        }
        (f.take().expect("once"))(NonNull::new(s));
    });
    if done.is_err() {
        // SAFETY: taken for this call only, then left.
        let s = unsafe { wombatvi_wrq_shard_v1(q.0.as_ptr()) };
        (f.take().expect("once"))(NonNull::new(s));
        if !s.is_null() {
            // SAFETY: as above.
            unsafe { wombatvi_wrq_shard_leave_v1(s) };
        }
    }
}

/// Releases a COM reference given up by [`resource`]. (A panic here aborts:
/// `extern "C"` does not unwind.)
unsafe extern "C" fn release_resource(object: *mut c_void) {
    // SAFETY: the reference `into_raw` gave up, released once.
    drop(unsafe { ID3D12Resource::from_raw(object) });
}

/// Drops a value boxed by [`any`].
unsafe extern "C" fn release_any(object: *mut c_void) {
    // SAFETY: the pointer `Box::into_raw` made, dropped once.
    drop(unsafe { Box::from_raw(object.cast::<Box<dyn std::any::Any>>()) });
}

fn resource(object: ID3D12Resource) -> Object {
    Object { object: object.into_raw(), release: release_resource }
}

fn any<T: 'static>(object: T) -> Object {
    let boxed: Box<dyn std::any::Any> = Box::new(object);
    Object { object: Box::into_raw(Box::new(boxed)).cast(), release: release_any }
}

/// Hands `objects` to shard `s`: released now if nothing running can use
/// them, else when submission `started` has finished (less `lag`). If there
/// is no shard or it cannot take them (no memory) they are never released:
/// a leak, not a page fault.
fn retire_all(s: Option<NonNull<c_void>>, objects: &[Object], started: u64, finished: u64, lag: u64) {
    for part in objects.chunks(u32::MAX as usize) {
        let got = match s {
            // SAFETY: this thread's shard; `part` is valid for its length
            // and the queue keeps copies.
            Some(s) => unsafe {
                wombatvi_wrq_retire_v1(s.as_ptr(), SUBMISSIONS, started, finished, lag, part.as_ptr(), part.len() as u32)
            },
            None => -1,
        };
        match got {
            NOW => {
                for o in part {
                    // SAFETY: each object is released once, here.
                    unsafe { (o.release)(o.object) };
                }
            }
            OK => {}
            _ => {
                static ONCE: std::sync::Once = std::sync::Once::new();
                ONCE.call_once(|| {
                    tracing::error!(status = got, "the retirement queue refused objects: they are kept for good (leaked), not released early");
                });
            }
        }
    }
}

pub(super) fn retire<T: 'static>(object: T, started: u64, finished: u64, lag: u64) {
    let object = any(object);
    with_shard(|s| retire_all(s, &[object], started, finished, lag));
}

pub(super) fn retire_resource(object: ID3D12Resource, started: u64, finished: u64, lag: u64) {
    let object = resource(object);
    with_shard(|s| retire_all(s, &[object], started, finished, lag));
}

pub(super) fn retire_resources(objects: Vec<ID3D12Resource>, started: u64, finished: u64, lag: u64) {
    let objects: Vec<Object> = objects.into_iter().map(resource).collect();
    with_shard(|s| retire_all(s, &objects, started, finished, lag));
}

/// What is due at `finished` less `lag`, oldest first, for the caller to
/// release ([`Due::release`]).
pub(super) fn take_due(finished: u64, lag: u64) -> Due {
    take_due_in(queue(), finished, lag)
}

fn take_due_in(q: Option<&Queue>, finished: u64, lag: u64) -> Due {
    let mut done: Vec<Entry> = Vec::new();
    let Some(q) = q else { return Due(done) };
    loop {
        done.reserve(done.capacity().max(4096));
        let spare = (done.capacity() - done.len()).min(u32::MAX as usize) as u32;
        let mut n = 0u32;
        // SAFETY: room for `spare` entries past the initialised ones; the
        // queue writes `n` of them.
        let got = unsafe {
            let got = wombatvi_wrq_take_due_v1(q.0.as_ptr(), SUBMISSIONS, finished, lag, done.as_mut_ptr().add(done.len()), spare, &mut n);
            // Never past the room given, whatever the queue says.
            done.set_len(done.len() + n.min(spare) as usize);
            got
        };
        if got != MORE {
            return Due(done);
        }
        if n == 0 {
            // "More is due" with nothing given: a queue bug; not a spin.
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| tracing::error!("the retirement queue said more was due and gave nothing; left for the next submission"));
            return Due(done);
        }
    }
}

/// Objects the queue found due, not yet released: released when dropped,
/// oldest first, or one by one through [`Due::each`].
pub(super) struct Due(Vec<Entry>);
// SAFETY: what is retired is D3D12 objects (free-threaded) and the
// reference-counted wrappers holding them, released once (as before).
unsafe impl Send for Due {}

impl Due {
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Each object, oldest first; each is released when its item is dropped.
    #[cfg_attr(not(any(test, feature = "diagnostics")), allow(dead_code))]
    pub(super) fn each(mut self) -> impl Iterator<Item = Pending> {
        std::mem::take(&mut self.0).into_iter().map(Pending)
    }
}

impl Drop for Due {
    fn drop(&mut self) {
        std::mem::take(&mut self.0).into_iter().for_each(|e| drop(Pending(e)));
    }
}

/// One due object, released when dropped.
pub(super) struct Pending(Entry);

impl Pending {
    /// A descriptor slot's resource reference (else another value).
    #[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
    pub(super) fn is_resource(&self) -> bool {
        std::ptr::fn_addr_eq(self.0.release, release_resource as Release)
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        // SAFETY: each entry is wrapped once and released once, here.
        unsafe { (self.0.release)(self.0.object) };
    }
}

/// [released at once, kept until a running submission finished, waiting
/// now, released after waiting], since the start.
pub(super) fn stats() -> [u64; 4] {
    let mut out = [0u64; 4];
    if let Some(q) = queue() {
        // SAFETY: room for four.
        unsafe { wombatvi_wrq_stats_v1(q.0.as_ptr(), out.as_mut_ptr()) };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    struct Counted(Arc<AtomicUsize>);
    impl Drop for Counted {
        fn drop(&mut self) {
            self.0.fetch_add(1, Relaxed);
        }
    }

    /// A queue of the test's own (the process-wide one holds what other
    /// tests' submissions still use), destroyed at the end.
    struct Own(Queue);
    impl Drop for Own {
        fn drop(&mut self) {
            // SAFETY: made below, destroyed once; releases what is left.
            unsafe { wombatvi_wrq_destroy_v1(self.0.0.as_ptr()) };
        }
    }

    unsafe extern "C" fn release_nothing(_: *mut c_void) {}

    /// Cost of the queue against the replaced Rust one (a `Mutex<VecDeque>`
    /// push per object, drained from the front), both queuing (a submission
    /// runs) and taking every object, in batches of 20,000 (one frame of
    /// slot references). `cargo test --release -p wombatvi-gpu --lib
    /// retire_cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement"]
    fn retire_cost() {
        const FRAME: usize = 20_000;
        const FRAMES: usize = 200;
        // SAFETY: plain creation.
        let own = Own(Queue(NonNull::new(unsafe { wombatvi_wrq_create_v1(1) }).expect("a queue")));
        let q = Some(&own.0);
        // The production path: this thread's shard from a thread-local, as
        // `with_shard` keeps it (cleared before the test's queue goes, so the
        // thread's end leaves nothing of a destroyed queue).
        thread_local! {
            static BENCH: Held = const { Held(std::cell::Cell::new(std::ptr::null_mut())) };
        }
        let object = Object { object: std::ptr::null_mut(), release: release_nothing };
        // [C17 retire, C17 take + release, Rust retire, Rust take + release], best of 5.
        let mut best = [f64::MAX; 4];
        for _ in 0..5 {
            let mut spent = [0f64; 4];
            for frame in 0..FRAMES as u64 {
                let began = std::time::Instant::now();
                for _ in 0..FRAME {
                    with_shard_of(&BENCH, &own.0, |s| retire_all(s, std::slice::from_ref(&object), frame + 10, frame, 2));
                }
                let middle = std::time::Instant::now();
                let due = take_due_in(q, frame + 12, 2);
                assert_eq!(due.len(), FRAME);
                drop(due);
                spent[0] += (middle - began).as_secs_f64();
                spent[1] += middle.elapsed().as_secs_f64();
            }
            let old: std::sync::Mutex<std::collections::VecDeque<(u64, Object)>> = std::sync::Mutex::new(std::collections::VecDeque::new());
            for frame in 0..FRAMES as u64 {
                let began = std::time::Instant::now();
                for _ in 0..FRAME {
                    old.lock().unwrap().push_back((frame + 10, object));
                }
                let middle = std::time::Instant::now();
                let finished = (frame + 12).saturating_sub(2);
                let done: Vec<(u64, Object)> = {
                    let mut retired = old.lock().unwrap();
                    let n = retired.iter().take_while(|(at, _)| *at <= finished).count();
                    retired.drain(..n).collect()
                };
                assert_eq!(done.len(), FRAME);
                for (_, o) in done {
                    // SAFETY: a function that does nothing.
                    unsafe { (o.release)(o.object) };
                }
                spent[2] += (middle - began).as_secs_f64();
                spent[3] += middle.elapsed().as_secs_f64();
            }
            for (b, s) in best.iter_mut().zip(spent) {
                *b = b.min(s);
            }
        }
        BENCH.with(|held| held.0.set(std::ptr::null_mut()));
        let per = |s: f64| s * 1e9 / (FRAME * FRAMES) as f64;
        let (c, r) = (per(best[0]) + per(best[1]), per(best[2]) + per(best[3]));
        eprintln!(
            "best of 5, {} objects, ns each: C17 queue retire {:.1} + take/release {:.1} = {c:.1} ({:.3} ms a 20,000-object frame); replaced Rust Mutex<VecDeque> retire {:.1} + take/release {:.1} = {r:.1} ({:.3} ms); C17 {:+.0}%",
            FRAME * FRAMES,
            per(best[0]),
            per(best[1]),
            c * FRAME as f64 / 1e6,
            per(best[2]),
            per(best[3]),
            r * FRAME as f64 / 1e6,
            (c / r - 1.0) * 100.0
        );
    }

    /// Through the real C queue: released at once when nothing runs, else
    /// only once the submission (less the lag) finished, exactly once, in
    /// order; what is left is released when the queue goes.
    #[test]
    fn retired_values_are_dropped_when_their_submission_finished() {
        // SAFETY: plain creation.
        let own = Own(Queue(NonNull::new(unsafe { wombatvi_wrq_create_v1(1) }).expect("a queue")));
        let q = Some(&own.0);
        // SAFETY: a shard of the test's queue, for this thread.
        let s = NonNull::new(unsafe { wombatvi_wrq_shard_v1(own.0.0.as_ptr()) });
        let dropped = Arc::new(AtomicUsize::new(0));
        retire_all(s, &[any(Counted(dropped.clone()))], 3, 5, 0);
        assert_eq!(dropped.load(Relaxed), 1, "nothing ran: dropped at once");
        retire_all(s, &[any(Counted(dropped.clone()))], 10, 5, 4);
        retire_all(s, &[any(Counted(dropped.clone())), any(Counted(dropped.clone()))], 11, 5, 4);
        retire_all(s, &[any(Counted(dropped.clone()))], 30, 5, 4);
        drop(take_due_in(q, 13, 4));
        assert_eq!(dropped.load(Relaxed), 1, "submission 10 not finished less the lag");
        let due = take_due_in(q, 15, 4);
        assert_eq!(due.len(), 3);
        for p in due.each() {
            assert!(!p.is_resource());
        }
        assert_eq!(dropped.load(Relaxed), 4);
        assert!(take_due_in(q, 15, 4).is_empty(), "each dropped once");
        drop(own);
        assert_eq!(dropped.load(Relaxed), 5, "the queue's end releases what waited");
    }
}
