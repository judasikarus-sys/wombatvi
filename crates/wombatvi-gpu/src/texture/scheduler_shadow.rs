//! K.5 observational scheduler. No resource or queue ownership crosses the ABI.
use super::{JobQueue, BATCH, PREPARED, QUEUED};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::OnceLock;

#[repr(C)]
#[derive(Clone, Copy)]
struct Batch {
    n: i32,
    flags: *const i32,
    age: *const i32,
    demand: *const i32,
    upload_bytes: *const i64,
    new_local_bytes: *const i64,
}
#[repr(C)]
struct Limits {
    local_budget: i64,
    local_used: i64,
    reserve: i64,
    pending_local: i64,
    staging_free: i64,
    transfer_cap: i64,
}
#[repr(C)]
#[derive(Default, Debug, PartialEq, Eq)]
struct ResultV1 {
    transfer_limit: i64,
    local_limit: i64,
    transfer_selected: i64,
    local_selected: i64,
    selected: i32,
}
#[link(name = "fox_bc7_entropy", kind = "raw-dylib")]
unsafe extern "C" {
    fn fox_texture_plan_v1(backend: i32, batch: *const Batch, limits: *const Limits,
        out: *mut i32, capacity: i32, result: *mut ResultV1) -> i32;
    fn fox_texture_plan_adaptive_v1(backend: i32, filter: i32, batch: *const Batch,
        limits: *const Limits, out: *mut i32, capacity: i32, result: *mut ResultV1,
        strategy: *mut i32, asm_used: *mut i32) -> i32;
}

#[derive(Clone, Copy)]
struct Candidate { flags: i32, age: i32, bytes: i64 }

#[cfg(feature = "native-p1p2")]
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp { lifetime: u64, generation: u64 }
#[cfg(feature = "native-p1p2")]
#[link(name = "wombatvi_p1p2", kind = "raw-dylib")]
unsafe extern "C" {
    fn wb_texture_plan_stamped(batch:*const Batch, limits:*const Limits, expected:*const Stamp,
        observed:*const Stamp, out:*mut i32, capacity:i32, result:*mut ResultV1,
        strategy:*mut i32, asm_used:*mut i32)->i32;
}

pub(super) struct Snapshot {
    candidates: Vec<Candidate>,
    depth: usize,
    #[cfg(feature = "native-p1p2")]
    jobs: Option<Vec<std::sync::Arc<super::Job>>>,
}

// Disabled by default; sample at most every 128 nonempty batches.
static BATCHES: AtomicU64 = AtomicU64::new(0);
static ENABLED: OnceLock<bool> = OnceLock::new();
pub(super) fn sample(queue: &JobQueue) -> Option<Snapshot> {
    if !*ENABLED.get_or_init(|| wombatvi_formats::switch::on("VICTORY_TEXTURE_SCHEDULER_SHADOW")) { return None; }
    if !BATCHES.fetch_add(1, Relaxed).is_multiple_of(128) { return None; }
    let depth = queue.urgent.len() + queue.ordinary.len();
    let now = std::time::Instant::now();
    let candidates = queue.urgent.iter().chain(queue.ordinary.iter()).take(1024)
        .map(|job| {
            let phase = job.phase.load(Relaxed);
            // Only provisional readiness. This is NOT a resource/fence validation.
            let ready = if job.hybrid { phase == PREPARED } else { phase == QUEUED };
            let cost = if job.hybrid { job.charge } else { job.staging.read as u64 };
            Candidate {
                flags: if ready { 14 | i32::from(job.hybrid && job.urgent) } else { 0 },
                age: now.saturating_duration_since(job.asked).as_millis().min(65535) as i32,
                bytes: cost.min(i64::MAX as u64) as i64,
            }
        }).collect();
    #[cfg(feature = "native-p1p2")]
    let jobs = crate::native_p1p2::texture_on().then(|| queue.urgent.iter().chain(queue.ordinary.iter()).take(1024).cloned().collect());
    Some(Snapshot { candidates, depth,
        #[cfg(feature = "native-p1p2")]
        jobs,
    })
}

// Deliberately uses zero additional local bytes: ready-queue resources are already
// allocated. BATCH.0 is a proxy charge limit, not a measurement of PCIe traffic.
fn compare(candidates: &[Candidate]) -> Result<(ResultV1, i32, i32, u128, u128), &'static str> {
    let n = i32::try_from(candidates.len()).map_err(|_| "batch too large")?;
    let flags: Vec<i32> = candidates.iter().map(|c| c.flags).collect();
    let age: Vec<i32> = candidates.iter().map(|c| c.age).collect();
    let demand = vec![0i32; candidates.len()];
    let bytes: Vec<i64> = candidates.iter().map(|c| c.bytes).collect();
    let local = vec![0i64; candidates.len()];
    let batch = Batch { n, flags: flags.as_ptr(), age: age.as_ptr(), demand: demand.as_ptr(),
        upload_bytes: bytes.as_ptr(), new_local_bytes: local.as_ptr() };
    let limits = Limits { local_budget: 0, local_used: 0, reserve: 0, pending_local: 0,
        staging_free: BATCH.0 as i64, transfer_cap: BATCH.0 as i64 };
    let mut reference = ResultV1::default();
    let mut native = ResultV1::default();
    let mut a = vec![0i32; candidates.len()];
    let mut b = vec![0i32; candidates.len()];
    let (mut strategy, mut asm_used) = (0, 0);
    let started = std::time::Instant::now();
    // SAFETY: all borrowed arrays have n entries and remain live until return;
    // output arrays are disjoint, writable, and have capacity n.
    let rc = unsafe { fox_texture_plan_v1(0, &batch, &limits, a.as_mut_ptr(), n, &mut reference) };
    let reference_ns = started.elapsed().as_nanos();
    let started = std::time::Instant::now();
    // SAFETY: same validated buffers; diagnostics point to distinct i32 values.
    let nc = unsafe { fox_texture_plan_adaptive_v1(1, 1, &batch, &limits, b.as_mut_ptr(), n,
        &mut native, &mut strategy, &mut asm_used) };
    let native_ns = started.elapsed().as_nanos();
    if rc != 0 || nc != 0 { return Err("native ABI rejected batch"); }
    if reference.selected < 0 || reference.selected > n || native.selected < 0 || native.selected > n {
        return Err("invalid selection count");
    }
    if reference != native || a[..reference.selected as usize] != b[..native.selected as usize] {
        return Err("reference/native plan mismatch");
    }
    Ok((native, strategy, asm_used, reference_ns, native_ns))
}

pub(super) fn observe(snapshot: Snapshot, actual_count: usize) {
    let count = snapshot.candidates.len();
    #[cfg(feature = "native-p1p2")]
    if let Some(jobs) = &snapshot.jobs {
        match compare_stamped(&snapshot.candidates, jobs) {
            Ok((selected, stale)) => tracing::info!(selected, stale, "TEXTURE.NATIVE stamped shadow (no execution)"),
            Err(error) => tracing::warn!(error, "TEXTURE.NATIVE stamped shadow rejected (no execution)"),
        }
    }
    match compare(&snapshot.candidates) {
        Ok((r, strategy, asm_used, reference_ns, native_ns)) => tracing::info!(
            queue_depth = snapshot.depth, sampled = count, actual_count,
            proposed_count = r.selected, proposed_charge_bytes = r.transfer_selected,
            strategy, asm_used, reference_ns = reference_ns as u64, native_ns = native_ns as u64,
            "K5 texture scheduler shadow (no execution)"),
        Err(error) => tracing::warn!(error, "K5 texture scheduler shadow rejected (no execution)"),
    }
}

// Outside the queue lock. We borrow retained jobs and take provisional observations;
// this must never choose or submit real work. Worker::work retains its original checks.
#[cfg(feature = "native-p1p2")]
fn compare_stamped(candidates:&[Candidate],jobs:&[std::sync::Arc<super::Job>])->Result<(i32,usize), &'static str> {
    if candidates.len()!=jobs.len(){return Err("snapshot length mismatch");}
    let n=i32::try_from(jobs.len()).map_err(|_|"batch too large")?;
    let flags:Vec<_>=candidates.iter().map(|c|c.flags).collect();
    let age:Vec<_>=candidates.iter().map(|c|c.age).collect();
    let demand=vec![0i32;jobs.len()];
    let bytes:Vec<_>=candidates.iter().map(|c|c.bytes).collect();
    let local=vec![0i64;jobs.len()];
    let expected:Vec<_>=jobs.iter().map(|j|Stamp{lifetime:j.copy.serial,generation:j.epoch}).collect();
    let observed:Vec<_>=jobs.iter().map(|j|Stamp{
        // If staging identity or generation is invalid, force a mismatch. Ordinary
        // jobs retain the existing epoch-only check (no hybrid staging claim).
        lifetime:if !j.hybrid || j.current(){j.copy.serial}else{j.copy.serial^1},
        generation:super::super::registry::epoch(j.resource),
    }).collect();
    let stale=expected.iter().zip(&observed).filter(|(e,o)|e!=o).count();
    let masked:Vec<_>=flags.iter().zip(expected.iter().zip(&observed)).map(|(&f,(e,o))|if e==o{f}else{0}).collect();
    let batch=Batch{n,flags:flags.as_ptr(),age:age.as_ptr(),demand:demand.as_ptr(),upload_bytes:bytes.as_ptr(),new_local_bytes:local.as_ptr()};
    let ref_batch=Batch{flags:masked.as_ptr(),..batch};
    let limits=Limits{local_budget:0,local_used:0,reserve:0,pending_local:0,staging_free:BATCH.0 as i64,transfer_cap:BATCH.0 as i64};
    let mut a=vec![0i32;jobs.len()];let mut b=vec![0i32;jobs.len()];
    let(mut r,mut z)=(ResultV1::default(),ResultV1::default());
    let(mut strategy,mut asm_used)=(0,0);
    // SAFETY: all arrays have n entries, output buffers are disjoint, and no pointer is retained.
    let rc=unsafe{fox_texture_plan_v1(0,&ref_batch,&limits,a.as_mut_ptr(),n,&mut r)};
    // SAFETY: same stable arrays, stamps are C-layout with n entries.
    let nc=unsafe{wb_texture_plan_stamped(&batch,&limits,expected.as_ptr(),observed.as_ptr(),b.as_mut_ptr(),n,&mut z,&mut strategy,&mut asm_used)};
    if rc!=0||nc!=0||r!=z||r.selected<0||r.selected>n{return Err("stamped plan mismatch");}
    if a[..r.selected as usize]!=b[..z.selected as usize]{return Err("stamped order mismatch");}
    Ok((z.selected,stale))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn k5_scheduler_shadow_abi() {
        // Assert the exact Windows x64 ABI layout as well as functional equivalence.
        assert_eq!(std::mem::size_of::<Batch>(), 48);
        assert_eq!(std::mem::size_of::<Limits>(), 48);
        assert_eq!(std::mem::size_of::<ResultV1>(), 40);
        for n in [0, 1, 7, 8, 256, 1024, 4096, 16384] {
            let c: Vec<_> = (0..n).map(|i| Candidate {
                flags: if i % 7 == 0 { 0 } else { 14 | i32::from(i % 5 == 0) },
                age: (i * 37) % 65536, bytes: (4096 + (i % 127) * 8192) as i64,
            }).collect();
            let (result, strategy, asm, _, _) = compare(&c).expect("K5 ABI comparison");
            assert!(result.transfer_selected <= BATCH.0 as i64);
            assert_eq!(result.local_selected, 0);
            if n > 1 { assert!(result.selected > 0); }
            println!("K5_ABI n={n} selected={} strategy={strategy} asm={asm}", result.selected);
        }
    }
}


// K.6 ABI validation. Live history must be supplied by a real demand observer;
// queue residence in milliseconds is NOT a prediction age in frames.
#[cfg(test)]
mod k6_prediction_tests {
    use super::{Batch, Limits, ResultV1, fox_texture_plan_adaptive_v1};
    use std::ffi::c_void;
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Key { id: u64, lifetime: u64 }
    #[link(name = "fox_bc7_entropy", kind = "raw-dylib")]
    unsafe extern "C" {
        fn wombatvi_k6_history_create_v1(capacity: u32) -> *mut c_void;
        fn wombatvi_k6_history_destroy_v1(history: *mut c_void);
        fn wombatvi_k6_observe_v1(history: *mut c_void, frame: u64, n: u32, keys: *const Key) -> i32;
        fn fox_texture_plan_predicted_v1(backend: i32, filter: i32, history: *mut c_void,
            frame: u64, keys: *const Key, batch: *const Batch, limits: *const Limits,
            out: *mut i32, capacity: i32, result: *mut ResultV1,
            strategy: *mut i32, asm_used: *mut i32) -> i32;
    }
    struct History(*mut c_void);
    impl Drop for History {
        fn drop(&mut self) {
            // SAFETY: uniquely owned opaque native context.
            unsafe { wombatvi_k6_history_destroy_v1(self.0) };
        }
    }
    #[test]
    fn k6_prediction_bridge_abi() {
        // SAFETY: create an independent context; all arrays below have 3 entries.
        let history = History(unsafe { wombatvi_k6_history_create_v1(65536) });
        assert!(!history.0.is_null());
        assert_eq!(std::mem::size_of::<Key>(), 16);
        let mut keys = [Key { id: 1, lifetime: 1 }, Key { id: 2, lifetime: 1 }, Key { id: 3, lifetime: 1 }];
        let age = [0i32; 3];
        let demand = [0i32; 3];
        let bytes = [4096i64; 3];
        let local = [0i64; 3];
        let limits = Limits { local_budget: 0, local_used: 0, reserve: 0, pending_local: 0,
            staging_free: 4096, transfer_cap: 4096 };
        let mut out = [0i32; 3];
        let mut result = ResultV1::default();
        let run = |frame: u64, backend: i32, flags: &[i32; 3], keys: &[Key; 3]| {
            let batch = Batch { n: 3, flags: flags.as_ptr(), age: age.as_ptr(), demand: demand.as_ptr(),
                upload_bytes: bytes.as_ptr(), new_local_bytes: local.as_ptr() };
            let mut chosen = [0i32; 3];
            let mut r = ResultV1::default();
            // SAFETY: context is uniquely owned, calls are serial, buffers are valid and disjoint.
            let rc = unsafe { fox_texture_plan_predicted_v1(backend, 1, history.0, frame,
                keys.as_ptr(), &batch, &limits, chosen.as_mut_ptr(), 3, &mut r,
                std::ptr::null_mut(), std::ptr::null_mut()) };
            (rc, r, chosen)
        };
        let flags = [14i32; 3];
        let batch = Batch { n: 3, flags: flags.as_ptr(), age: age.as_ptr(), demand: demand.as_ptr(),
            upload_bytes: bytes.as_ptr(), new_local_bytes: local.as_ptr() };
        // SAFETY: all arrays live for the call, output capacity equals n.
        assert_eq!(unsafe { fox_texture_plan_adaptive_v1(1, 1, &batch, &limits,
            out.as_mut_ptr(), 3, &mut result, std::ptr::null_mut(), std::ptr::null_mut()) }, 0);
        let (rc, cold, cold_out) = run(0, 1, &flags, &keys);
        assert_eq!(rc, 0);
        assert_eq!(cold, result);
        assert_eq!(cold_out[0], out[0]);
        // SAFETY: one valid key, serial calls with increasing frame numbers.
        assert_eq!(unsafe { wombatvi_k6_observe_v1(history.0, 1, 1, &keys[1]) }, 0);
        assert_eq!(unsafe { wombatvi_k6_observe_v1(history.0, 9, 1, &keys[1]) }, 0);
        for backend in [0, 1] {
            let (rc, r, chosen) = run(17, backend, &flags, &keys);
            assert_eq!((rc, r.selected, chosen[0]), (0, 1, 1));
        }
        assert_eq!(run(17, 1, &[14, 14, 15], &keys).2[0], 2);
        assert_eq!(run(17, 1, &[14, 0, 14], &keys).2[0], 0);
        keys[1].lifetime = 2;
        assert_eq!(run(17, 1, &flags, &keys).2[0], 0);
        assert_ne!(run(16, 1, &flags, &keys).0, 0);
        println!("K6_PREDICTION_BRIDGE_PASS: no GPU calls; demand remains observational");
    }
}
