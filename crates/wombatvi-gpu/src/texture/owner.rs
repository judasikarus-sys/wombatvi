// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 WOMBATVI contributors
//
//! TEXTURE.NUKE P0.5: title textures' staging records, owned by the C17
//! staging owner (`native/staging_pool/staging_owner.c`, in
//! `wombatvi_descriptor_live`). It owns the table from a title texture to its
//! current staging record, every record's reference count (the table's, each
//! recorded list's, each upload-ahead job's), the release window (the
//! title's release waits for a read of the texture's memory under way, and
//! no read follows), the accounting of records alive and their bytes, and
//! the idle sweep. The [`Staging`] payload (footprints, layout, detile
//! state, the natively owned staging buffer and its pool piece) is dropped
//! by the owner at the last release. The Rust `Mutex<HashMap<usize,
//! Arc<Staging>>>`, the `Arc` counts, the `STAGED` counters and the
//! `released` flag this replaces are in Git history.

use std::ffi::c_void;
use std::ptr::NonNull;

use super::Staging;

const OK: i32 = 0;

type Drop_ = unsafe extern "C" fn(*mut c_void);
type Keep = unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32;
#[cfg(test)]
type Visit = unsafe extern "C" fn(u64, *mut c_void, *mut c_void);

#[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
unsafe extern "C" {
    fn wombatvi_wso_create_v1() -> *mut c_void;
    fn wombatvi_wso_make_v1(owner: *mut c_void, payload: *mut c_void, drop: Drop_, bytes: u64) -> *mut c_void;
    fn wombatvi_wso_publish_v1(owner: *mut c_void, key: u64, record: *mut c_void) -> i32;
    fn wombatvi_wso_find_v1(owner: *mut c_void, key: u64, out: *mut *mut c_void) -> i32;
    fn wombatvi_wso_unstage_v1(owner: *mut c_void, key: u64) -> i32;
    fn wombatvi_wso_forget_v1(owner: *mut c_void, key: u64) -> i32;
    fn wombatvi_wso_retain_v1(record: *mut c_void);
    fn wombatvi_wso_release_v1(record: *mut c_void);
    fn wombatvi_wso_payload_v1(record: *const c_void) -> *mut c_void;
    #[cfg(test)]
    fn wombatvi_wso_refs_v1(record: *const c_void) -> u64;
    fn wombatvi_wso_read_begin_v1(record: *mut c_void) -> i32;
    fn wombatvi_wso_read_end_v1(record: *mut c_void);
    #[cfg(test)]
    fn wombatvi_wso_released_v1(record: *const c_void) -> i32;
    fn wombatvi_wso_sweep_v1(owner: *mut c_void, keep: Keep, context: *mut c_void, bytes: *mut u64) -> u64;
    fn wombatvi_wso_stats_v1(owner: *const c_void, out: *mut u64);
    #[cfg(test)]
    fn wombatvi_wso_each_v1(owner: *mut c_void, visit: Visit, context: *mut c_void) -> u64;
}

/// The process's owner, made at first use and never given up.
fn owner() -> *mut c_void {
    static OWNER: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *OWNER.get_or_init(|| {
        // SAFETY: plain constructor.
        let made = unsafe { wombatvi_wso_create_v1() };
        assert!(!made.is_null(), "the native staging owner could not be made (no memory)");
        made as usize
    }) as *mut c_void
}

/// Drops a payload made by [`make`]: the owner calls it once, at the last
/// release.
unsafe extern "C" fn drop_staging(payload: *mut c_void) {
    // SAFETY: the box `make` gave up, dropped once.
    drop(unsafe { Box::from_raw(payload.cast::<Staging>()) });
}

/// One reference to a staging record: what `Arc<Staging>` was. Cloning
/// takes another reference from the owner, dropping lets one go; the last
/// drops the [`Staging`].
pub(crate) struct Staged {
    record: NonNull<c_void>,
    /// The record's payload (cached: it never changes).
    staging: NonNull<Staging>,
}

// SAFETY: the record's count is atomic in the owner, and `Staging` is Send
// and Sync (`texture.rs`).
unsafe impl Send for Staged {}
// SAFETY: as above.
unsafe impl Sync for Staged {}

impl Staged {
    /// Takes over a reference the owner gave (`make`, `find`).
    ///
    /// # Safety
    /// `record` is a live record of the owner whose reference the caller
    /// gives up.
    unsafe fn adopt(record: *mut c_void) -> Option<Staged> {
        let record = NonNull::new(record)?;
        // SAFETY: a live record.
        let staging = NonNull::new(unsafe { wombatvi_wso_payload_v1(record.as_ptr()) }.cast::<Staging>())?;
        Some(Staged { record, staging })
    }

    /// Whether `a` and `b` are the same record (`Arc::ptr_eq`).
    pub(crate) fn ptr_eq(a: &Staged, b: &Staged) -> bool {
        a.record == b.record
    }

    /// The payload's address (`Arc::as_ptr`).
    pub(crate) fn as_ptr(this: &Staged) -> *const Staging {
        this.staging.as_ptr()
    }

    /// References held now: the table's (if it is there), and every holder's.
    #[cfg(test)]
    pub(crate) fn refs(this: &Staged) -> u64 {
        // SAFETY: a live record.
        unsafe { wombatvi_wso_refs_v1(this.record.as_ptr()) }
    }
}

impl Clone for Staged {
    fn clone(&self) -> Staged {
        // SAFETY: a live record we hold a reference to.
        unsafe { wombatvi_wso_retain_v1(self.record.as_ptr()) };
        Staged { record: self.record, staging: self.staging }
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        // SAFETY: the reference this value holds, given back once.
        unsafe { wombatvi_wso_release_v1(self.record.as_ptr()) };
    }
}

impl std::ops::Deref for Staged {
    type Target = Staging;

    fn deref(&self) -> &Staging {
        // SAFETY: alive while this reference is held.
        unsafe { self.staging.as_ref() }
    }
}

/// A record for `staging` (`bytes` counted while it lives), not in the
/// table yet; `None` (nothing counted, `staging` dropped) on no memory.
pub(super) fn make(staging: Staging, bytes: u64) -> Option<Staged> {
    let payload = Box::into_raw(Box::new(staging));
    // SAFETY: an owned box, given to the owner with its drop function.
    let record = unsafe { wombatvi_wso_make_v1(owner(), payload.cast(), drop_staging, bytes) };
    if record.is_null() {
        // SAFETY: not taken: still ours.
        drop(unsafe { Box::from_raw(payload) });
        return None;
    }
    // The payload's way back to its record, for the read gate. Set before
    // anyone else can see it (`publish` takes the table's lock after this).
    // SAFETY: the payload is ours alone until published.
    unsafe { (*payload).record.store(record, std::sync::atomic::Ordering::Relaxed) };
    // SAFETY: the reference `make` gave.
    unsafe { Staged::adopt(record) }
}

/// Puts `staged` in the table under `resource`; one there before leaves it
/// (not released: lists holding it still upload from it). False if the
/// table could not grow (nothing changed).
pub(super) fn publish(resource: usize, staged: &Staged) -> bool {
    // SAFETY: a live record of this owner.
    unsafe { wombatvi_wso_publish_v1(owner(), resource as u64, staged.record.as_ptr()) == OK }
}

/// `resource`'s staging record, if it has one.
pub(super) fn find(resource: usize) -> Option<Staged> {
    let mut out = std::ptr::null_mut();
    // SAFETY: an out pointer for one record.
    if unsafe { wombatvi_wso_find_v1(owner(), resource as u64, &mut out) } != OK {
        return None;
    }
    // SAFETY: the reference `find` gave.
    unsafe { Staged::adopt(out) }
}

/// Takes `resource`'s record out of the table, not released.
pub(super) fn unstage(resource: usize) -> bool {
    // SAFETY: plain call.
    unsafe { wombatvi_wso_unstage_v1(owner(), resource as u64) == OK }
}

/// The title released `resource`: its record leaves the table, waits for a
/// read of the memory under way, and no read follows.
pub(super) fn forget(resource: usize) -> bool {
    // SAFETY: plain call (it may wait for a read under way; no lock of ours
    // is held by the callers).
    unsafe { wombatvi_wso_forget_v1(owner(), resource as u64) == OK }
}

/// Records alive (in the table or held by a list), their bytes, and table
/// entries.
pub(super) fn stats() -> [u64; 3] {
    let mut out = [0u64; 3];
    // SAFETY: room for three.
    unsafe { wombatvi_wso_stats_v1(owner(), out.as_mut_ptr()) };
    out
}

/// Takes out of the table the records only the table holds that `idle`
/// says are idle; returns how many went, and their bytes. `idle` runs under
/// the owner's table lock: it must not call back into this module.
pub(super) fn sweep<F: FnMut(&Staging) -> bool>(mut idle: F) -> (u64, u64) {
    unsafe extern "C" fn keep<G: FnMut(&Staging) -> bool>(payload: *mut c_void, context: *mut c_void) -> i32 {
        // SAFETY: the closure below and a live payload (the table holds it).
        let (idle, staging) = unsafe { (&mut *context.cast::<G>(), &*payload.cast::<Staging>()) };
        i32::from(!idle(staging))
    }
    let mut bytes = 0;
    // SAFETY: the context is the closure, alive for the call.
    let went = unsafe { wombatvi_wso_sweep_v1(owner(), keep::<F>, std::ptr::from_mut(&mut idle).cast(), &mut bytes) };
    (went, bytes)
}

/// Every table entry (resource, staging), under the owner's table lock:
/// `visit` must not call back into this module.
#[cfg(test)]
pub(super) fn each<F: FnMut(usize, &Staging)>(mut visit: F) -> u64 {
    unsafe extern "C" fn one<G: FnMut(usize, &Staging)>(key: u64, record: *mut c_void, context: *mut c_void) {
        // SAFETY: the closure below; a live record (the table holds it).
        let (visit, staging) =
            unsafe { (&mut *context.cast::<G>(), &*wombatvi_wso_payload_v1(record).cast::<Staging>()) };
        visit(key as usize, staging);
    }
    // SAFETY: the context is the closure, alive for the call.
    unsafe { wombatvi_wso_each_v1(owner(), one::<F>, std::ptr::from_mut(&mut visit).cast()) }
}

/// A read of a texture's memory under way ([`Staging::read_gate`]): the
/// title's release waits for it to end.
pub(super) struct ReadGate(*mut c_void);

impl Drop for ReadGate {
    fn drop(&mut self) {
        // SAFETY: the gate `read_begin` let us hold.
        unsafe { wombatvi_wso_read_end_v1(self.0) };
    }
}

/// [`Staging::read_gate`] for `record`: `None` once the texture was released.
pub(super) fn read_begin(record: *mut c_void) -> Option<ReadGate> {
    if record.is_null() {
        // Every `Staging` is made through `make`, which sets its record
        // before anyone can read it; without one, refuse (no read).
        return None;
    }
    // SAFETY: a live record (its payload, the caller, is alive).
    // `then`, not `then_some`: the gate must exist only when it is held (a
    // refused one dropped would end a read that never began).
    (unsafe { wombatvi_wso_read_begin_v1(record) } == OK).then(|| ReadGate(record))
}

/// Whether `record`'s texture was released.
#[cfg(test)]
pub(super) fn released(record: *const c_void) -> bool {
    // SAFETY: a live record.
    !record.is_null() && unsafe { wombatvi_wso_released_v1(record) } != 0
}

#[cfg(test)]
mod bench {
    //! STAGING.NATIVE cost against a replica of the replaced Rust ownership
    //! (`Mutex<HashMap<usize, Arc<_>>>`, `Arc` counts, a `Mutex` + flag per
    //! read). Release build: `cargo test --release -p wombatvi-gpu --lib --
    //! --ignored --nocapture owner::bench`.
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    const KEYS: u64 = 1024;
    const OPS: u64 = 4_000_000;

    #[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
    unsafe extern "C" {
        fn wombatvi_wso_destroy_v1(owner: *mut c_void);
    }

    unsafe extern "C" fn nothing(_: *mut c_void) {}

    struct Old {
        last: Mutex<u64>,
        released: AtomicBool,
    }

    fn best<F: FnMut() -> u64>(mut f: F) -> f64 {
        (0..5)
            .map(|_| {
                let t = Instant::now();
                std::hint::black_box(f());
                t.elapsed().as_nanos() as f64
            })
            .fold(f64::MAX, f64::min)
    }

    fn native_table() -> (*mut c_void, Vec<*mut c_void>) {
        // SAFETY: a private owner; dummy payloads with a no-op drop.
        unsafe {
            let owner = wombatvi_wso_create_v1();
            let records = (1..=KEYS)
                .map(|k| {
                    let r = wombatvi_wso_make_v1(owner, k as usize as *mut c_void, nothing, 1);
                    assert_eq!(wombatvi_wso_publish_v1(owner, k * 4096, r), OK);
                    r
                })
                .collect();
            (owner, records)
        }
    }

    fn old_table() -> Mutex<HashMap<usize, Arc<Old>>> {
        Mutex::new((1..=KEYS).map(|k| ((k * 4096) as usize, Arc::new(Old { last: Mutex::new(0), released: AtomicBool::new(false) }))).collect())
    }

    #[test]
    #[ignore = "benchmark; run in release"]
    fn staging_ownership_cost_against_the_replaced_rust() {
        let (owner, records) = native_table();
        let table = old_table();
        let olds: Vec<Arc<Old>> = (1..=KEYS).map(|k| table.lock().unwrap()[&((k * 4096) as usize)].clone()).collect();
        let per = |ns: f64| ns / OPS as f64;
        // find + drop (every list's lookup).
        let new_find = per(best(|| {
            let mut n = 0;
            for i in 0..OPS {
                let mut out = std::ptr::null_mut();
                // SAFETY: the private owner.
                unsafe {
                    wombatvi_wso_find_v1(owner, (i % KEYS + 1) * 4096, &mut out);
                    n += wombatvi_wso_payload_v1(out) as u64;
                    wombatvi_wso_release_v1(out);
                }
            }
            n
        }));
        let old_find = per(best(|| {
            let mut n = 0;
            for i in 0..OPS {
                let s = table.lock().unwrap().get(&(((i % KEYS + 1) * 4096) as usize)).cloned();
                n += u64::from(s.is_some());
            }
            n
        }));
        // clone + drop (a list or job taking a reference).
        let new_clone = per(best(|| {
            for i in 0..OPS {
                let r = records[(i % KEYS) as usize];
                // SAFETY: live records.
                unsafe {
                    wombatvi_wso_retain_v1(r);
                    wombatvi_wso_release_v1(r);
                }
            }
            OPS
        }));
        let old_clone = per(best(|| {
            for i in 0..OPS {
                drop(std::hint::black_box(olds[(i % KEYS) as usize].clone()));
            }
            OPS
        }));
        // A read's release-window synchronization (begin + end).
        let new_gate = per(best(|| {
            let mut n = 0;
            for i in 0..OPS {
                let r = records[(i % KEYS) as usize];
                // SAFETY: live records.
                unsafe {
                    if wombatvi_wso_read_begin_v1(r) == OK {
                        n += 1;
                        wombatvi_wso_read_end_v1(r);
                    }
                }
            }
            n
        }));
        let old_gate = per(best(|| {
            let mut n = 0;
            for i in 0..OPS {
                let o = &olds[(i % KEYS) as usize];
                let g = o.last.lock().unwrap();
                n += u64::from(!o.released.load(Ordering::Relaxed)) + *g;
            }
            n
        }));
        // Contended find + drop: 8 threads, 1M each.
        let threads = 8u64;
        let each = 1_000_000u64;
        let new_c = best(|| {
            let o = owner as usize;
            std::thread::scope(|s| {
                for t in 0..threads {
                    s.spawn(move || {
                        for i in 0..each {
                            let mut out = std::ptr::null_mut();
                            // SAFETY: the private owner.
                            unsafe {
                                wombatvi_wso_find_v1(o as *mut c_void, ((i + t * 131) % KEYS + 1) * 4096, &mut out);
                                wombatvi_wso_release_v1(out);
                            }
                        }
                    });
                }
            });
            0
        }) / (threads * each) as f64;
        let old_c = best(|| {
            std::thread::scope(|s| {
                for t in 0..threads {
                    let table = &table;
                    s.spawn(move || {
                        for i in 0..each {
                            drop(std::hint::black_box(table.lock().unwrap().get(&((((i + t * 131) % KEYS + 1) * 4096) as usize)).cloned()));
                        }
                    });
                }
            });
            0
        }) / (threads * each) as f64;
        eprintln!(
            "STAGING.NATIVE ns/op (native vs replaced Rust): find+drop {new_find:.2} vs {old_find:.2}; clone+drop {new_clone:.2} vs {old_clone:.2}; read gate {new_gate:.2} vs {old_gate:.2}; contended find+drop x{threads} (wall/op) {new_c:.2} vs {old_c:.2}"
        );
        drop(olds);
        // SAFETY: give the private owner back.
        unsafe {
            for r in records {
                wombatvi_wso_release_v1(r);
            }
            for k in 1..=KEYS {
                wombatvi_wso_unstage_v1(owner, k * 4096);
            }
            assert_eq!({ let mut s = [0u64; 3]; wombatvi_wso_stats_v1(owner, s.as_mut_ptr()); s }, [0, 0, 0]);
            wombatvi_wso_destroy_v1(owner);
        }
    }
}
