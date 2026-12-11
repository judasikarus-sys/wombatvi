//! First uploads of textures picked by index on a copy queue of their own
//! (`VICTORY_UPLOAD_AHEAD`): read, detiled and copied by threads of ours as
//! soon as the texture pass has made them, and the slots that wait for them
//! shown when the copy has run. Recorded into the pass's list, as every other
//! upload is, the copy ran with the frame that needs it, so a slot that shows
//! its texture only after its upload ([`crate::descriptor::host::show_after`])
//! was black or grey in that frame, and in the next.
//!
//! Only a texture that no list has used is taken: made in the last second,
//! in the common state, and never asked for an upload before
//! ([`crate::resource::HostTexture::ahead`]). It stays in the common state
//! (a copy queue's copies leave it there), from which the card's shaders read
//! it as any texture.

#[cfg(feature = "native-texture-scheduler")]
#[path = "scheduler.rs"]
mod scheduler;

/// TEXTURE.NUKE P0.6: real demand for the native plan's prediction: a draw
/// read the texture at title address `resource` (host copy `serial`) through
/// a table. Nothing unless the native plan chooses the batches.
#[inline]
pub(crate) fn demanded(resource: usize, serial: u64) {
    #[cfg(feature = "native-texture-scheduler")]
    scheduler::demanded(resource, serial);
    #[cfg(not(feature = "native-texture-scheduler"))]
    let _ = (resource, serial);
}
use std::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use super::owner::Staged;
use crate::object::This;
use crate::resource::HostTexture;

/// [`HostTexture::ahead`]: no upload was asked for yet; one is on its way
/// here; it has run; one was recorded into a list.
pub(crate) const NONE: u8 = 0;
const PENDING: u8 = 1;
const DONE: u8 = 2;
pub(crate) const LISTED: u8 = 3;

const QUEUED: u8 = 0;
const PREPARING: u8 = 1;
const PREPARED: u8 = 2;
const COPYING: u8 = 3;
const CANCELLED: u8 = 4;

/// Bytes of title memory on their way at most: past it uploads go into the
/// lists, as before.
const MOST: u64 = 96 << 20;
/// Bytes and textures of one submission at most.
const BATCH: (u64, usize) = (16 << 20, 64);
/// Retained read scratch across all preparation threads.
const IDLE_READ_BYTES: usize = 32 << 20;

/// Whether it is on (`VICTORY_UPLOAD_AHEAD`; off).
pub(crate) fn on() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_UPLOAD_AHEAD") {
        return on;
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::on("VICTORY_UPLOAD_AHEAD"))
}

/// An upload on its way.
pub(crate) struct Job {
    staging: Staged,
    copy: Arc<HostTexture>,
    asked: std::time::Instant,
    prepared_at: OnceLock<std::time::Instant>,
    charge: u64,
    resource: usize,
    /// The texture's write epoch in the registry when the job was taken
    /// (`super::registry`, 0: never written by the host): a newer host write
    /// supersedes the job (RT.A4).
    epoch: u64,
    urgent: bool,
    hybrid: bool,
    phase: AtomicU8,
    success: std::sync::atomic::AtomicBool,
    /// Completion callbacks. `None` means the outcome is available.
    then: Mutex<Option<Vec<Box<dyn FnOnce(bool) + Send>>>>,
}

impl Job {
    pub(crate) fn generation(&self) -> Option<(usize, u64)> {
        self.hybrid.then_some((self.resource, self.copy.serial))
    }

    /// Reports whether the copy completed for the current resource generation.
    pub(crate) fn then(&self, f: impl FnOnce(bool) + Send + 'static) {
        let mut then = self.then.lock().unwrap_or_else(|e| e.into_inner());
        match then.as_mut() {
            Some(then) => then.push(Box::new(f)),
            None => {
                drop(then);
                f(self.success.load(Relaxed));
            }
        }
    }
}

/// What a texture asked for here gets.
pub(crate) enum Taken {
    /// A job of its own, to be [`send`] once what follows it is added.
    New(Arc<Job>),
    /// One already on its way, or that has run.
    Known(Arc<Job>),
}

/// TEXTURE.NUKE P0.6: the C17 queue of uploads ahead
/// (`native/staging_pool/upload_queue.c`, in `wombatvi_descriptor_live.dll`):
/// order (urgent first, FIFO in each class) and what choosing a batch reads.
/// Rust keeps the jobs themselves, by handle.
pub(super) mod native_queue {
    #[repr(C)]
    pub(crate) struct Wuq {
        _private: [u8; 0],
    }
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    pub(crate) struct Entry {
        pub(crate) handle: u64,
        pub(crate) asked_us: u64,
        pub(crate) cost: [u64; 2],
        pub(crate) key_id: u64,
        pub(crate) key_lifetime: u64,
        pub(crate) urgent: u32,
        pub(crate) reserved: u32,
    }
    pub(crate) const OK: i32 = 0;
    #[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
    unsafe extern "C" {
        pub(crate) fn wombatvi_wuq_create_v1() -> *mut Wuq;
        pub(crate) fn wombatvi_wuq_destroy_v1(q: *mut Wuq);
        pub(crate) fn wombatvi_wuq_push_v1(q: *mut Wuq, job: *const Entry) -> i32;
        pub(crate) fn wombatvi_wuq_front_v1(q: *const Wuq, out: *mut Entry) -> i32;
        pub(crate) fn wombatvi_wuq_pop_v1(q: *mut Wuq, out: *mut Entry) -> i32;
        pub(crate) fn wombatvi_wuq_len_v1(q: *const Wuq, out: *mut u64);
        #[allow(dead_code)] // the native plan's only (feature native-texture-scheduler)
        pub(crate) fn wombatvi_wuq_window_v1(
            q: *const Wuq,
            most: u32,
            now_us: u64,
            which: u32,
            flags: *mut i32,
            age_ms: *mut i32,
            bytes: *mut i64,
            keys: *mut u64,
            n: *mut u32,
            split: *mut u32,
        ) -> i32;
        #[allow(dead_code)] // as above
        pub(crate) fn wombatvi_wuq_take_v1(q: *mut Wuq, window: u32, split: u32, chosen: *const i32, count: u32, handles: *mut u64) -> i32;
    }
}

/// The native queue's handle (owned alone; made on first use).
struct NativeQueue(std::ptr::NonNull<native_queue::Wuq>);

// SAFETY: owned alone and used under the queue's Mutex only; no thread affinity.
unsafe impl Send for NativeQueue {}

impl Drop for NativeQueue {
    fn drop(&mut self) {
        // SAFETY: made by create, dropped once.
        unsafe { native_queue::wombatvi_wuq_destroy_v1(self.0.as_ptr()) };
    }
}

#[derive(Default)]
struct JobQueue {
    native: Option<NativeQueue>,
    /// The queued jobs by handle (slot); `None`: free.
    jobs: Vec<Option<Arc<Job>>>,
    free: Vec<usize>,
    preparing: usize,
    batches: usize,
    starved_since: Option<std::time::Instant>,
}

impl JobQueue {
    fn handle(&mut self) -> *mut native_queue::Wuq {
        if self.native.is_none() {
            // SAFETY: no arguments; null only for no memory.
            let q = unsafe { native_queue::wombatvi_wuq_create_v1() };
            self.native = Some(NativeQueue(std::ptr::NonNull::new(q).expect("upload queue: no memory for the native queue")));
        }
        self.native.as_ref().map_or(std::ptr::null_mut(), |n| n.0.as_ptr())
    }

    /// Queues `job`; gives it back if the native queue has no memory for it.
    fn push(&mut self, job: Arc<Job>) -> Result<(), Arc<Job>> {
        let q = self.handle();
        let slot = self.free.pop().unwrap_or(self.jobs.len());
        let asked_us = crate::host::now_us().saturating_sub(job.asked.elapsed().as_micros() as u64);
        let entry = native_queue::Entry {
            handle: slot as u64,
            asked_us,
            cost: [job.charge, job.staging.read as u64],
            key_id: job.resource as u64,
            key_lifetime: job.copy.serial,
            urgent: u32::from(job.hybrid && job.urgent),
            reserved: 0,
        };
        // SAFETY: a live handle; the entry outlives the call.
        if unsafe { native_queue::wombatvi_wuq_push_v1(q, &entry) } != native_queue::OK {
            if slot < self.jobs.len() {
                self.free.push(slot);
            }
            return Err(job);
        }
        if slot == self.jobs.len() {
            self.jobs.push(Some(job));
        } else {
            self.jobs[slot] = Some(job);
        }
        Ok(())
    }

    /// The job behind a handle the native queue gave out, freeing its slot.
    fn claim(&mut self, handle: u64) -> Option<Arc<Job>> {
        let slot = usize::try_from(handle).ok()?;
        let job = self.jobs.get_mut(slot)?.take();
        if job.is_some() {
            self.free.push(slot);
        }
        job
    }

    /// The first job's cost (by charge with `hybrid`, else by the bytes read).
    fn front_cost(&self, hybrid: bool) -> Option<u64> {
        let n = self.native.as_ref()?;
        let mut e = native_queue::Entry::default();
        // SAFETY: a live handle.
        (unsafe { native_queue::wombatvi_wuq_front_v1(n.0.as_ptr(), &mut e) } == native_queue::OK).then_some(e.cost[usize::from(!hybrid)])
    }

    fn len(&self) -> u64 {
        let mut out = [0u64; 2];
        if let Some(n) = &self.native {
            // SAFETY: a live handle; two slots.
            unsafe { native_queue::wombatvi_wuq_len_v1(n.0.as_ptr(), out.as_mut_ptr()) };
        }
        out[0] + out[1]
    }

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn sample_starvation(&mut self) {
        if self.preparing != 0 && self.batches == 0 && self.is_empty() {
            self.starved_since.get_or_insert_with(std::time::Instant::now);
        } else if let Some(since) = self.starved_since.take() {
            GPU_IDLE_US.fetch_add(since.elapsed().as_micros() as u64, Relaxed);
        }
    }

    fn pop(&mut self) -> Option<Arc<Job>> {
        let n = self.native.as_ref()?;
        let mut e = native_queue::Entry::default();
        // SAFETY: a live handle.
        if unsafe { native_queue::wombatvi_wuq_pop_v1(n.0.as_ptr(), &mut e) } != native_queue::OK {
            return None;
        }
        self.claim(e.handle)
    }
}

type Queue = (Mutex<JobQueue>, Condvar);
static PREPARE: std::sync::LazyLock<Queue> = std::sync::LazyLock::new(Queue::default);
static READY: std::sync::LazyLock<Queue> = std::sync::LazyLock::new(Queue::default);
static PREP_US: AtomicU64 = AtomicU64::new(0);
static PREP_WAIT_US: AtomicU64 = AtomicU64::new(0);
static COPY_READY_US: AtomicU64 = AtomicU64::new(0);
static GPU_IDLE_US: AtomicU64 = AtomicU64::new(0);
static PEAK_DEPTH: AtomicUsize = AtomicUsize::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);
/// Jobs dropped before their copy because the host wrote the texture since
/// they were taken (RT.A4).
static SUPERSEDED: AtomicU64 = AtomicU64::new(0);
/// Those on their way, by host copy ([`HostTexture::serial`]).
static ON_THEIR_WAY: Mutex<Vec<(u64, Arc<Job>)>> = Mutex::new(Vec::new());
static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);
static LANDED: Condvar = Condvar::new();
static BYTES: AtomicU64 = AtomicU64::new(0);
static COPY_FENCE_US: AtomicU64 = AtomicU64::new(0);
static LIST_WAIT_US: AtomicU64 = AtomicU64::new(0);
static LIST_HANDOFFS: AtomicU64 = AtomicU64::new(0);
static GPU_REJECTED: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "native-texture-scheduler")]
static K7_KNOWN_REQUESTS: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "native-texture-scheduler")]
static K7_LATE_CLAIM_LOSSES: AtomicU64 = AtomicU64::new(0);
/// TEXTURE.NUKE P0.6: jobs ready to copy left after the latest batch was
/// taken, the most ever left, jobs taken in batches, and batches.
static BACKLOG: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// Completed jobs, uploaded bytes, total and maximum job latency, refused
/// requests, and list waits.
static STATS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

/// Takes the first upload of `resource`'s levels from `first` on, `there` of
/// whose bytes are mapped (`u64::MAX`: not known). `None`: the list's.
pub(crate) fn take(resource: This, first: u32, there: u64) -> Option<Taken> {
    if on() { claim(resource, first, there) } else { None }
}

fn claim(resource: This, first: u32, there: u64) -> Option<Taken> {
    workers()?;
    let turned_down = || {
        STATS[4].fetch_add(1, Relaxed);
        None
    };
    let copy = crate::resource::host_copy(resource)?;
    if copy.ahead.load(Relaxed) == PENDING {
        let way = ON_THEIR_WAY.lock().unwrap_or_else(|e| e.into_inner());
        let known = way.iter().find(|(serial, _)| *serial == copy.serial).map(|(_, job)| Taken::Known(job.clone()));
        #[cfg(feature = "native-texture-scheduler")]
        if known.is_some() { K7_KNOWN_REQUESTS.fetch_add(1, Relaxed); }
        return known;
    }
    let mut most = if crate::residency::limited_host_ram() { 32 << 20 } else { MOST };
    let hybrid = wombatvi_formats::preload::enabled();
    if hybrid {
        most = most.min(wombatvi_formats::preload::upload_limit(
            IN_FLIGHT.load(Relaxed).min(u32::MAX as usize) as u32,
            crate::residency::pressured(),
            crate::resource::room_lately(),
            first == 0,
        ));
    }
    if !crate::residency::allow_staging_growth(false)
        || BYTES.load(Relaxed) >= most
        || copy.flags() & 0x7 != 0
        || copy.state.load(Relaxed) != 0
        || copy.grown.load(Relaxed)
        || copy.tiled.is_some()
        || copy.holds.lock().unwrap_or_else(|e| e.into_inner()).is_some()
        || !crate::pool::fresh(&copy.texture)
        || super::host_wrote(resource as usize)
        || crate::resource::alias_of(resource).is_some()
    {
        return turned_down();
    }
    if copy.ahead.load(Relaxed) != NONE {
        return turned_down();
    }
    let mut reserved = 0;
    super::PICKING.set(Some(there));
    let staging = super::staging_with_budget(resource, &copy, first, |source, staging| {
        if !hybrid {
            return true;
        }
        let charge = wombatvi_formats::preload::charge(source, staging);
        if BYTES.fetch_update(Relaxed, Relaxed, |used| used.checked_add(charge).filter(|&n| n <= most)).is_err() {
            GPU_REJECTED.fetch_add(1, Relaxed);
            return false;
        }
        reserved = charge;
        true
    });
    super::PICKING.set(None);
    let Some(staging) = staging.filter(|s| {
        !s.on_demand && s.first == s.level0 && !s.generation.uploaded() && s.once.load(Relaxed)
    }) else {
        BYTES.fetch_sub(reserved, Relaxed);
        return turned_down();
    };
    let expected = (super::no_wait() && super::fill_unlocked()).then(|| {
        if there == u64::MAX { super::mapped_bytes(staging.memory, staging.read) } else { there }
    });
    let mut way = ON_THEIR_WAY.lock().unwrap_or_else(|e| e.into_inner());
    if copy.ahead.compare_exchange(NONE, PENDING, Relaxed, Relaxed).is_err() {
        #[cfg(feature = "native-texture-scheduler")]
        K7_LATE_CLAIM_LOSSES.fetch_add(1, Relaxed);
        BYTES.fetch_sub(reserved, Relaxed);
        return turned_down();
    }
    if let Some(expected) = expected {
        staging.expected.store(expected, Relaxed);
    }
    let charge = if hybrid {
        reserved
    } else {
        BYTES.fetch_add(staging.read as u64, Relaxed);
        staging.read as u64
    };
    let job = Arc::new(Job {
        staging,
        copy,
        asked: std::time::Instant::now(),
        prepared_at: OnceLock::new(),
        charge,
        resource: resource as usize,
        epoch: super::registry::epoch(resource as usize),
        urgent: first == 0,
        hybrid,
        phase: AtomicU8::new(QUEUED),
        success: false.into(),
        then: Mutex::new(Some(Vec::new())),
    });
    way.push((job.copy.serial, job.clone()));
    IN_FLIGHT.store(way.len(), std::sync::atomic::Ordering::Release);
    PEAK_DEPTH.fetch_max(way.len(), Relaxed);
    Some(Taken::New(job))
}

/// TEXTURE.NUKE P0.7 tests: [`take`] whatever `VICTORY_UPLOAD_AHEAD` says.
#[cfg(test)]
pub(crate) fn claim_for_test(resource: This) -> Option<Taken> {
    claim(resource, 0, u64::MAX)
}

/// TEXTURE.NUKE P0.7 tests: a job fails as a refused queue fails it
/// ([`enqueue`]): not copied, its texture left to the lists.
#[cfg(test)]
pub(crate) fn fail_for_test(job: Arc<Job>) {
    finish(vec![job], false);
}

/// Sends a job of [`take`] on its way.
pub(crate) fn send(job: &Arc<Job>) {
    if job.hybrid {
        {
            let mut ready = READY.0.lock().unwrap_or_else(|e| e.into_inner());
            ready.preparing += 1;
            ready.sample_starvation();
        }
        enqueue(&PREPARE, job.clone());
    } else {
        enqueue(&READY, job.clone());
    }
}

fn enqueue(queue: &Queue, job: Arc<Job>) {
    let refused = queue.0.lock().unwrap_or_else(|e| e.into_inner()).push(job);
    match refused {
        Ok(()) => queue.1.notify_one(),
        Err(job) => {
            tracing::error!("upload queue: no memory to queue an upload ahead; it fails (a list uploads the texture)");
            finish(vec![job], false);
        }
    }
}

fn prepare(idle_read_limit: usize) {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    // SAFETY: this worker changes its own priority.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
    loop {
        let job = {
            let mut queue = PREPARE.0.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(job) = queue.pop() {
                    break job;
                }
                queue = PREPARE.1.wait(queue).unwrap_or_else(|e| e.into_inner());
            }
        };
        let start = std::time::Instant::now();
        PREP_WAIT_US.fetch_add(job.asked.elapsed().as_micros() as u64, Relaxed);
        let valid = job.advance(QUEUED, PREPARING) && job.current();
        if valid {
            job.staging.refresh();
            super::READ.with_borrow_mut(|read| {
                if read.capacity() > idle_read_limit {
                    *read = Vec::new();
                }
            });
            PREP_US.fetch_add(start.elapsed().as_micros() as u64, Relaxed);
        }
        let mut ready = READY.0.lock().unwrap_or_else(|e| e.into_inner());
        ready.preparing -= 1;
        if valid {
            {
                let _way = ON_THEIR_WAY.lock().unwrap_or_else(|e| e.into_inner());
                job.phase.store(PREPARED, Relaxed);
                LANDED.notify_all();
            }
            let _ = job.prepared_at.set(std::time::Instant::now());
            let refused = ready.push(job);
            ready.sample_starvation();
            if let Err(job) = refused {
                drop(ready);
                tracing::error!("upload queue: no memory to queue a prepared upload ahead; it fails (a list uploads the texture)");
                finish(vec![job], false);
            } else {
                READY.1.notify_one();
            }
        } else {
            ready.sample_starvation();
            drop(ready);
            finish(vec![job], false);
        }
    }
}

/// Waits until every upload currently on its way here has finished copying
/// and run its completion callbacks (queuing slot flips into `FLIPS`).
/// Returns how many jobs were waited for.
pub(crate) fn drain() -> usize {
    if IN_FLIGHT.load(std::sync::atomic::Ordering::Acquire) == 0 {
        return 0;
    }
    let mut way = ON_THEIR_WAY.lock().unwrap_or_else(|e| e.into_inner());
    let waiting = way.len();
    let started = std::time::Instant::now();
    while !way.is_empty() && started.elapsed().as_millis() < 2000 {
        way = LANDED
            .wait_timeout(way, std::time::Duration::from_millis(50))
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
    waiting
}

/// A list is about to record an upload into `copy`. It can take over before
/// submission, or wait for work already touching the staging or texture.
pub(crate) fn listed(copy: &HostTexture) {
    if copy.ahead.compare_exchange(NONE, LISTED, Relaxed, Relaxed) != Err(PENDING) {
        return;
    }
    let mut way = ON_THEIR_WAY.lock().unwrap_or_else(|e| e.into_inner());
    let started = std::time::Instant::now();
    let mut waited = false;
    while copy.ahead.load(Relaxed) == PENDING {
        if way.iter().any(|(serial, job)| {
            *serial == copy.serial && job.hybrid
                && (job.advance(QUEUED, CANCELLED) || job.advance(PREPARED, CANCELLED))
        }) {
            copy.ahead.store(LISTED, Relaxed);
            LIST_HANDOFFS.fetch_add(1, Relaxed);
            LANDED.notify_all();
            break;
        }
        waited = true;
        way = LANDED.wait(way).unwrap_or_else(|e| e.into_inner());
    }
    drop(way);
    if waited {
        STATS[5].fetch_add(1, Relaxed);
        if wombatvi_formats::preload::enabled() {
            LIST_WAIT_US.fetch_add(started.elapsed().as_micros() as u64, Relaxed);
        }
    }
}

/// A list records a host write (copy or resolve) into `resource` (RT.A4),
/// after the registry gave it a new epoch: a job for it not yet copying is
/// cancelled or dropped as superseded, and one copying already is waited for
/// until its fence completes, so that its older bytes land before the write
/// and never over it.
pub(crate) fn written(resource: This) {
    if let Some(copy) = crate::resource::made_copy(resource) {
        listed(&copy);
    }
}


/// The copy queue and its threads, made on first use.
fn workers() -> Option<&'static ID3D12CommandQueue> {
    /// Free-threaded.
    struct CopyQueue(ID3D12CommandQueue);
    // SAFETY: a command queue is free-threaded.
    unsafe impl Send for CopyQueue {}
    // SAFETY: as above.
    unsafe impl Sync for CopyQueue {}
    static WORKERS: OnceLock<Option<CopyQueue>> = OnceLock::new();
    WORKERS
        .get_or_init(|| {
            let host = crate::host::host()?;
            // SAFETY: plain object creation.
            let queue: ID3D12CommandQueue = unsafe {
                host.device
                    .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                        Type: D3D12_COMMAND_LIST_TYPE_COPY,
                        ..Default::default()
                    })
                    .ok()?
            };
            let hybrid = wombatvi_formats::preload::enabled();
            if hybrid {
                let workers = wombatvi_formats::preload::workers().max(1);
                let idle_read_limit = (IDLE_READ_BYTES / workers as usize).min(4 << 20);
                let started = (0..workers)
                    .filter(|n| {
                        std::thread::Builder::new()
                            .name(format!("preload CPU {n}"))
                            .spawn(move || prepare(idle_read_limit))
                            .is_ok()
                    })
                    .count();
                if started == 0 {
                    return None;
                }
                tracing::info!(workers = started, "texture preload CPU workers");
            }
            for n in 0..2 {
                let worker = Worker::new(&host.device, queue.clone()).ok()?;
                std::thread::Builder::new().name(format!("uploads ahead {n}")).spawn(move || worker.work(hybrid)).ok()?;
            }
            Some(CopyQueue(queue))
        })
        .as_ref()
        .map(|q| &q.0)
}

struct Worker {
    queue: ID3D12CommandQueue,
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
}

// SAFETY: a worker's objects are its thread's own; the queue is free-threaded.
unsafe impl Send for Worker {}

impl Worker {
    fn new(device: &ID3D12Device, queue: ID3D12CommandQueue) -> windows::core::Result<Worker> {
        // SAFETY: plain object creation.
        unsafe {
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_COPY)?;
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_COPY, &allocator, None)?;
            list.Close()?;
            Ok(Worker { queue, allocator, list, fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE)? })
        }
    }

    fn work(self, hybrid: bool) {
        let mut value = 0;
        loop {
            let mut jobs = Vec::new();
            {
                let mut queue = READY.0.lock().unwrap_or_else(|e| e.into_inner());
                while queue.is_empty() {
                    queue = READY.1.wait(queue).unwrap_or_else(|e| e.into_inner());
                }
                // TEXTURE.NUKE P0.6: the native plan chooses the batch when
                // asked (`VICTORY_TEXTURE_SCHEDULER`); else, or should it
                // choose nothing, the queue's order below.
                #[cfg(feature = "native-texture-scheduler")]
                if scheduler::authoritative()
                    && let Some(planned) = scheduler::select(&mut queue, hybrid)
                {
                    jobs = planned;
                }
                let planned = !jobs.is_empty();
                let mut bytes = 0u64;
                while !planned
                    && jobs.len() < BATCH.1
                    && let Some(cost) = queue.front_cost(hybrid)
                {
                    if !jobs.is_empty() && bytes.saturating_add(cost) > BATCH.0 {
                        break;
                    }
                    bytes += cost;
                    let Some(job) = queue.pop() else { break };
                    jobs.push(job);
                }
                queue.batches += 1;
                // TEXTURE.NUKE P0.6: the backlog left once a batch is taken.
                let left = queue.len();
                BACKLOG[0].store(left, Relaxed);
                BACKLOG[1].fetch_max(left, Relaxed);
                BACKLOG[2].fetch_add(jobs.len() as u64, Relaxed);
                BACKLOG[3].fetch_add(1, Relaxed);
            }
            // A host write recorded since a job was taken supersedes it; one
            // recorded later waits for its fence (`written`).
            jobs.retain(|job| {
                let stale = job.superseded();
                if stale {
                    SUPERSEDED.fetch_add(1, Relaxed);
                    finish(vec![job.clone()], false);
                }
                !stale
            });
            if hybrid {
                jobs.retain(|job| {
                    if job.advance(PREPARED, COPYING) && job.current() {
                        if let Some(prepared) = job.prepared_at.get() {
                            COPY_READY_US.fetch_add(prepared.elapsed().as_micros() as u64, Relaxed);
                        }
                        true
                    } else {
                        finish(vec![job.clone()], false);
                        false
                    }
                });
            } else {
                // TEXTURE.NUKE P0.5: a job whose texture the title released
                // since it was taken (or whose staging was replaced) is not
                // refreshed or copied, as in the hybrid path above: its title
                // memory may be gone, and its host copy is no texture's.
                jobs.retain(|job| {
                    let current = job.current();
                    if !current {
                        finish(vec![job.clone()], false);
                    }
                    current
                });
                for job in &jobs {
                    job.staging.refresh();
                }
            }
            if !jobs.is_empty() {
                value += 1;
                let result = self.copy(&jobs, value);
                if let Err(e) = &result {
                    tracing::warn!(error = %e, "uploads ahead did not run");
                }
                finish(jobs, result.is_ok());
            }
            let mut queue = READY.0.lock().unwrap_or_else(|e| e.into_inner());
            queue.batches -= 1;
            queue.sample_starvation();
        }
    }

    fn copy(&self, jobs: &[Arc<Job>], value: u64) -> windows::core::Result<()> {
        // SAFETY: this worker reuses its allocator only after its last fence.
        // Jobs retain both resources and the staging pool lease through completion.
        unsafe {
            self.allocator.Reset()?;
            self.list.Reset(&self.allocator, None)?;
            for job in jobs {
                job.record(&self.list);
            }
            self.list.Close()?;
            let copy_started = std::time::Instant::now();
            self.queue.ExecuteCommandLists(&[Some(self.list.cast()?)]);
            if let Err(error) = self.queue.Signal(&self.fence, value) {
                let removed = self.fence.GetCompletedValue() == u64::MAX
                    || crate::host::host().is_some_and(|host| host.device.GetDeviceRemovedReason().is_err());
                if !removed {
                    // Without a fence or confirmed device removal, releasing these
                    // suballocations could allow the GPU to read recycled staging.
                    tracing::error!(%error, "copy submission has no completion fence");
                    std::process::abort();
                }
                return Err(error);
            }
            if self.fence.GetCompletedValue() < value
                && self.fence.SetEventOnCompletion(value, windows::Win32::Foundation::HANDLE::default()).is_err()
            {
                while self.fence.GetCompletedValue() < value {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            }
            if self.fence.GetCompletedValue() == u64::MAX {
                return Err(windows::core::Error::from_hresult(
                    windows::Win32::Graphics::Dxgi::DXGI_ERROR_DEVICE_REMOVED,
                ));
            }
            if wombatvi_formats::preload::enabled() {
                COPY_FENCE_US.fetch_add(copy_started.elapsed().as_micros() as u64, Relaxed);
            }
        }
        Ok(())
    }
}

impl Job {
    fn advance(&self, from: u8, to: u8) -> bool {
        use std::sync::atomic::Ordering::AcqRel;
        self.phase.compare_exchange(from, to, AcqRel, Relaxed).is_ok()
    }

    /// The host wrote the texture since the job was taken: its title bytes
    /// are older than what the texture holds and must not be copied over it.
    fn superseded(&self) -> bool {
        super::registry::epoch(self.resource) != self.epoch
    }

    fn current(&self) -> bool {
        let (serial, same_staging) = {
            super::owner::find(self.resource)
                .map_or((None, false), |current| (Some(current.serial), Staged::ptr_eq(&current, &self.staging)))
        };
        let current = same_staging && serial == Some(self.copy.serial);
        if !current {
            tracing::debug!(
                resource = self.resource,
                copied_generation = self.copy.serial,
                current_generation = ?serial,
                same_staging,
                phase = self.phase.load(Relaxed),
                "upload-ahead staging generation changed"
            );
        }
        current
    }

    /// # Safety
    /// `list` is an open copy list, and the job lives until it has run.
    unsafe fn record(&self, list: &ID3D12GraphicsCommandList) {
        let (s, texture) = (&self.staging, &self.copy.texture);
        for (i, footprint) in s.footprints.iter().enumerate() {
            let to = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: a borrowed pointer the location never releases.
                pResource: unsafe { std::mem::transmute_copy(texture) },
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: s.first - s.level0 + i as u32 },
            };
            let from = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: as above.
                pResource: unsafe { std::mem::transmute_copy(&*s.buffer) },
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: s.base + footprint.Offset, ..*footprint },
                },
            };
            // SAFETY: the caller's.
            unsafe { list.CopyTextureRegion(&to, 0, 0, 0, &from, None) };
        }
    }
}

/// The jobs' copies have run.
fn finish(jobs: Vec<Arc<Job>>, copied: bool) {
    for job in &jobs {
        let success = copied && (!job.hybrid || job.current());
        if success {
            job.staging.generation.published();
            // TEXTURE.NUKE P0.6: published here, not by a list's claim.
            super::note_publication(job.staging.ready_us.swap(0, Relaxed));
            job.staging.note_held();
        } else {
            FAILED.fetch_add(1, Relaxed);
        }
        job.success.store(success, Relaxed);
        {
            // Synchronize with a list that needs to write this same copy.
            let _way = ON_THEIR_WAY.lock().unwrap_or_else(|e| e.into_inner());
            job.copy.ahead.store(if success { DONE } else { LISTED }, Relaxed);
            LANDED.notify_all();
        }
        BYTES.fetch_sub(job.charge, Relaxed);
        let us = job.asked.elapsed().as_micros() as u64;
        let n = STATS[0].fetch_add(1, Relaxed) + 1;
        let uploaded_bytes = if success { job.staging.read as u64 } else { 0 };
        let bytes = STATS[1].fetch_add(uploaded_bytes, Relaxed) + uploaded_bytes;
        let all = STATS[2].fetch_add(us, Relaxed) + us;
        let most = STATS[3].fetch_max(us, Relaxed).max(us);
        if n == 1 || n.is_multiple_of(5000) {
            #[cfg(feature = "native-texture-scheduler")]
            tracing::info!(known_requests = K7_KNOWN_REQUESTS.load(Relaxed),
                late_claim_losses = K7_LATE_CLAIM_LOSSES.load(Relaxed),
                "K7 existing upload coalescing (no additional copies suppressed)");
            if job.hybrid {
                tracing::info!(
                    in_flight = IN_FLIGHT.load(Relaxed),
                    peak_depth = PEAK_DEPTH.load(Relaxed),
                    reserved_bytes = BYTES.load(Relaxed),
                    preparation_wait_us = PREP_WAIT_US.load(Relaxed),
                    preparation_us = PREP_US.load(Relaxed),
                    ready_empty_wall_us = GPU_IDLE_US.load(Relaxed),
                    copy_ready_wait_us = COPY_READY_US.load(Relaxed),
                    copy_fence_wall_us = COPY_FENCE_US.load(Relaxed),
                    list_wait_us = LIST_WAIT_US.load(Relaxed),
                    list_handoffs = LIST_HANDOFFS.load(Relaxed),
                    rejected = GPU_REJECTED.load(Relaxed),
                    failed_or_stale = FAILED.load(Relaxed),
                    superseded_by_host_writes = SUPERSEDED.load(Relaxed),
                    "hybrid preload GPU totals"
                );
            }
            tracing::info!(
                "texture upload-ahead (VICTORY_UPLOAD_AHEAD read as {}, hybrid preload {}), since the start: {n} completed jobs, {} MB uploaded, {:.1} ms mean job latency, {:.0} ms longest; {} turned down, {} waited for by lists",
                wombatvi_formats::switch::spelling(on()),
                wombatvi_formats::switch::spelling(wombatvi_formats::preload::enabled()),
                bytes >> 20,
                all as f64 / n as f64 / 1e3,
                most as f64 / 1e3,
                STATS[4].load(Relaxed),
                STATS[5].load(Relaxed)
            );
            // TEXTURE.NUKE P0.6: backlog, batches, bytes in flight, and jobs a
            // host write superseded or that failed or went stale.
            let batches = BACKLOG[3].load(Relaxed);
            tracing::info!(
                ready_backlog = BACKLOG[0].load(Relaxed),
                ready_backlog_most = BACKLOG[1].load(Relaxed),
                batches,
                jobs_per_batch = BACKLOG[2].load(Relaxed) as f64 / batches.max(1) as f64,
                in_flight_mb = BYTES.load(Relaxed) >> 20,
                superseded = SUPERSEDED.load(Relaxed),
                failed_or_stale = FAILED.load(Relaxed),
                "texture upload-ahead queue since the start"
            );
            // TEXTURE.NUKE P0.6: how the batches were chosen.
            #[cfg(feature = "native-texture-scheduler")]
            if scheduler::authoritative() {
                tracing::info!(
                    planned = scheduler::PLANNED[0].load(Relaxed),
                    queue_order = scheduler::PLANNED[1].load(Relaxed),
                    demand_noted = scheduler::demand_noted(),
                    superseded = SUPERSEDED.load(Relaxed),
                    "texture upload-ahead batches chosen by the native plan, and left to the queue's order, since the start"
                );
            }
        }
        let then = job.then.lock().unwrap_or_else(|e| e.into_inner()).take();
        for f in then.into_iter().flatten() {
            f(success);
        }
    }
    // Remove from `ON_THEIR_WAY` only after `job.then` callbacks have queued
    // their `FLIPS` entries so `drain()` observes every flip ready to apply.
    {
        let mut way = ON_THEIR_WAY.lock().unwrap_or_else(|e| e.into_inner());
        way.retain(|(serial, _)| !jobs.iter().any(|job| job.copy.serial == *serial));
        IN_FLIGHT.store(way.len(), std::sync::atomic::Ordering::Release);
        LANDED.notify_all();
    }
    crate::descriptor::host::flip_now();
}

/// Whether `resource`'s host copy was filled here: no list still brings what
/// it shows.
pub(crate) fn there(resource: This) -> bool {
    crate::resource::made_copy(resource).is_some_and(|copy| copy.ahead.load(Relaxed) == DONE)
}

/// The state of [`HostTexture::ahead`] of a new host copy.
pub(crate) fn fresh() -> AtomicU8 {
    AtomicU8::new(NONE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P0.6 item 1: per-operation cost of the C17 upload queue against a
    /// replica of the two `VecDeque`s it replaced (urgent first, FIFO per
    /// class), same entries, same steady-state depth. Synthetic; release only:
    /// `cargo test --release -p wombatvi-gpu -- --ignored --nocapture upload_queue_cost`.
    #[test]
    #[ignore = "benchmark; run alone in release"]
    fn upload_queue_cost() {
        use std::collections::VecDeque;
        use std::hint::black_box;
        const DEPTH: u64 = 64;
        const OPS: u64 = 2_000_000;
        let entry = |i: u64| native_queue::Entry {
            handle: i,
            asked_us: i,
            cost: [i * 4096, i * 2048],
            key_id: i,
            key_lifetime: 1,
            urgent: u32::from(i.is_multiple_of(5)),
            reserved: 0,
        };
        for run in 0..5 {
            // SAFETY: test-owned queue, destroyed below.
            let q = unsafe { native_queue::wombatvi_wuq_create_v1() };
            assert!(!q.is_null());
            for i in 0..DEPTH {
                // SAFETY: live queue.
                assert_eq!(unsafe { native_queue::wombatvi_wuq_push_v1(q, &entry(i)) }, native_queue::OK);
            }
            let t = std::time::Instant::now();
            let mut sum = 0u64;
            for i in DEPTH..DEPTH + OPS {
                let mut e = native_queue::Entry::default();
                let mut n = [0u64; 2];
                // SAFETY: live queue; out-pointers valid.
                unsafe {
                    native_queue::wombatvi_wuq_push_v1(q, &entry(i));
                    native_queue::wombatvi_wuq_front_v1(q, &mut e);
                    sum = sum.wrapping_add(e.cost[0]);
                    native_queue::wombatvi_wuq_len_v1(q, n.as_mut_ptr());
                    native_queue::wombatvi_wuq_pop_v1(q, &mut e);
                }
                sum = sum.wrapping_add(e.handle + n[0] + n[1]);
            }
            let native_ns = t.elapsed().as_nanos() as f64 / OPS as f64;
            // SAFETY: made above, destroyed once.
            unsafe { native_queue::wombatvi_wuq_destroy_v1(q) };
            black_box(sum);

            let mut dq: [VecDeque<native_queue::Entry>; 2] = Default::default();
            for i in 0..DEPTH {
                let e = entry(i);
                dq[usize::from(e.urgent == 0)].push_back(e);
            }
            let t = std::time::Instant::now();
            let mut sum = 0u64;
            for i in DEPTH..DEPTH + OPS {
                let e = black_box(entry(i));
                dq[usize::from(e.urgent == 0)].push_back(e);
                let front = dq[0].front().or_else(|| dq[1].front()).map_or(0, |e| e.cost[0]);
                let n = black_box(dq[0].len() + dq[1].len()) as u64;
                let e = dq[0].pop_front().or_else(|| dq[1].pop_front()).unwrap();
                sum = sum.wrapping_add(front + n + e.handle);
            }
            let rust_ns = t.elapsed().as_nanos() as f64 / OPS as f64;
            black_box(sum);
            eprintln!("run {run}: push+front+len+pop  C17 {native_ns:.1} ns  VecDeque replica {rust_ns:.1} ns");
        }
    }

    /// RT.A4: an upload ahead taken before the host wrote its texture is
    /// dropped, not copied: its title bytes are older than what the texture
    /// holds. (A write recorded while a job is copying waits for the job's
    /// fence instead: [`written`].)
    #[test]
    fn an_upload_ahead_superseded_by_a_host_write_is_not_copied() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
        if crate::host::host().is_none() {
            eprintln!("no host GPU (Shader Model 6.6); not run");
            return;
        }
        // 256x256 BC7, nine levels, in memory of our own that stays.
        let desc = [3u32, 0, 0, 0, 256, 0, 256, 0x9_0001, 98, 1, 0, 0x105, 0, 0];
        let whole = crate::resource::placed_bytes(&desc).unwrap() as usize;
        // SAFETY: a plain allocation.
        let at = unsafe { VirtualAlloc(std::ptr::null(), whole, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) }.cast::<u8>();
        assert!(!at.is_null());
        // SAFETY: as above.
        unsafe { (0..whole).for_each(|i| at.add(i).write((i * 7 + i / 311) as u8)) };
        let texture = crate::resource::texture_at(at as u64, &desc).unwrap();
        crate::resource::want_level(texture, 0);
        let copy = crate::resource::host_copy(texture).unwrap();
        if !crate::pool::fresh(&copy.texture) {
            eprintln!("host copy not made in a block; not run");
            return;
        }
        let Some(Taken::New(job)) = claim(texture, 0, u64::MAX) else { panic!("not taken") };
        // A host write recorded now. (`texture::host_written` would also wait
        // for this job, which is not sent yet.)
        let id = texture as usize;
        super::super::registry::mark(id, 0, 0, super::super::registry::HOST_WRITTEN, None);
        assert!(super::super::registry::wrote(id) > job.epoch);
        let before = SUPERSEDED.load(Relaxed);
        let (told, heard) = std::sync::mpsc::channel();
        job.then(move |ok| told.send(ok).unwrap());
        send(&job);
        assert_eq!(heard.recv_timeout(std::time::Duration::from_secs(20)), Ok(false), "a superseded job does not copy");
        assert!(SUPERSEDED.load(Relaxed) > before);
        assert!(!there(texture));
    }

    /// The texels of a placed texture arrive by the copy queue, all levels of
    /// them, and what waits for them is called then; a second asking finds the
    /// first on its way, and a later one is the list's.
    #[test]
    fn a_placed_texture_is_filled_ahead_of_the_lists() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
        let Some(host) = crate::host::host() else { return };
        let direct = wombatvi_formats::switch::on("VICTORY_TEXTURE_DIRECT_WATCHED");
        const MEM_WRITE_WATCH: u32 = 0x20_0000;
        let allocation = MEM_RESERVE | MEM_COMMIT | if direct { MEM_WRITE_WATCH } else { 0 };
        // 256x256 BC7, nine levels.
        let desc = [3u32, 0, 0, 0, 256, 0, 256, 0x9_0001, 98, 1, 0, 0x105, 0, 0];
        let whole = crate::resource::placed_bytes(&desc).unwrap() as usize;
        // SAFETY: memory of our own that stays.
        let allocated = if direct { whole.next_multiple_of(crate::watch::PAGE) } else { whole };
        let at = unsafe { VirtualAlloc(std::ptr::null(), allocated, allocation, PAGE_READWRITE) }.cast::<u8>();
        assert!(!at.is_null());
        // SAFETY: as above.
        unsafe { (0..whole).for_each(|i| at.add(i).write((i * 13 + i / 509) as u8)) };
        let texture = crate::resource::texture_at(at as u64, &desc).unwrap();
        crate::resource::want_level(texture, 0);
        let copy = crate::resource::host_copy(texture).unwrap();
        if !crate::pool::fresh(&copy.texture) {
            return;
        }
        assert!(!there(texture));
        let Some(Taken::New(job)) = claim(texture, 0, u64::MAX) else { panic!("not taken") };
        let (told, heard) = std::sync::mpsc::channel();
        let also = told.clone();
        let Some(Taken::Known(same)) = claim(texture, 0, u64::MAX) else { panic!("not known") };
        assert!(Arc::ptr_eq(&job, &same));
        job.then(move |ok| { assert!(ok); told.send(1).unwrap(); });
        same.then(move |ok| { assert!(ok); also.send(2).unwrap(); });
        let before = super::super::DIRECT_WATCHED_BYTES.load(Relaxed);
        if direct {
            // Exercise the watched path before the copy queue reads the result.
            job.staging.once.store(false, Relaxed);
        }
        send(&job);
        let wait = std::time::Duration::from_secs(20);
        assert_eq!((heard.recv_timeout(wait), heard.recv_timeout(wait)), (Ok(1), Ok(2)));
        assert!(there(texture) && claim(texture, 0, u64::MAX).is_none());
        // P0.6: with the native plan on, it (not the queue's order) chose a
        // batch: C17 window -> Fortran plan -> C17 take.
        #[cfg(feature = "native-texture-scheduler")]
        if scheduler::authoritative() {
            assert!(scheduler::PLANNED[0].load(Relaxed) > 0, "no batch chosen by the native plan: {:?}", scheduler::PLANNED);
            println!("native plan chose {} batch(es); queue order {}", scheduler::PLANNED[0].load(Relaxed), scheduler::PLANNED[1].load(Relaxed));
        }
        #[cfg(feature = "hybrid-preload")]
        if wombatvi_formats::texture::DetilePlan::requested() {
            assert!(job.staging.detile_plans.get().is_some_and(|plans| plans[0].is_some()));
        }
        if direct {
            assert!(super::super::DIRECT_WATCHED_BYTES.load(Relaxed) > before);
        }
        // Level 0 as the card has it, and as the layout says.
        let layout = crate::resource::texture_memory(texture)
            .and_then(|(_, d)| crate::resource::texture_layout(&d).map(|t| t.planes[0].layout.clone()))
            .unwrap();
        let (pitch, rows) = (1024usize, 64usize);
        let mut expected = vec![0u8; pitch * rows];
        // SAFETY: the memory above.
        let tiled = unsafe { std::slice::from_raw_parts(at, whole) };
        layout.detile(tiled, 0, 0, &mut expected, pitch, pitch * rows).unwrap();
        let back = host.read_back_buffer((pitch * rows) as u64).unwrap();
        let list = host.new_list().unwrap();
        list.close();
        list.reset();
        let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
            Offset: 0,
            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT(98),
                Width: 256,
                Height: 256,
                Depth: 1,
                RowPitch: pitch as u32,
            },
        };
        let to = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(&back) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above.
            pResource: unsafe { std::mem::transmute_copy(&copy.texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        // SAFETY: an open list, live resources; the mapping spans the buffer.
        unsafe {
            list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
            list.close();
            host.execute(&[&list]);
            let mut data = std::ptr::null_mut();
            back.Map(0, None, Some(&mut data)).unwrap();
            let seen = std::slice::from_raw_parts(data.cast::<u8>(), pitch * rows);
            assert!(seen == expected.as_slice(), "level 0's blocks");
            back.Unmap(0, None);
        }
    }

    /// TEXTURE.NUKE P0.5, stale handles on the second queue: an upload
    /// ahead taken for a texture the title then releases, sent while a new
    /// texture has its address (before the new one's first upload, or
    /// after), is not copied, does not count as the new texture's, and
    /// leaves the new texture's contents alone; the copy queue's jobs and
    /// the host lists race on the same textures; ownership counts come back.
    #[test]
    #[ignore = "requires a hardware D3D12 adapter; run alone (process-wide counts)"]
    fn an_upload_ahead_of_a_released_texture_never_lands_in_the_one_on_its_address() {
        use super::super::production_upload_tests as t;
        const WANTED: u32 = 6;
        let host = crate::host::host().expect("hardware D3D12 host");
        let before = t::baseline();
        let wait = std::time::Duration::from_secs(20);
        let mut seed = 0x3c6e_f372u32;
        let (mut attempts, mut reused, mut raced) = (0u32, 0u32, 0u32);
        let mut probes = Vec::new();
        // The copy queue and a host list race on one texture first.
        for _ in 0..8 {
            let this = crate::resource::test_texture(t::SIDE, t::SIDE, t::MIPS, 28, 9);
            let data = t::known(&mut seed);
            t::write_levels(this, &data);
            if let Some(Taken::New(job)) = claim(this, 0, u64::MAX) {
                raced += 1;
                let (told, heard) = std::sync::mpsc::channel();
                job.then(move |ok| told.send(ok).unwrap());
                let id = this as usize;
                std::thread::scope(|s| {
                    s.spawn(|| send(&job));
                    s.spawn(|| t::same(&t::upload_and_read(host, id as This), &data, "a list racing the copy queue"));
                });
                assert!(heard.recv_timeout(wait).is_ok(), "the job finished");
                t::same(&t::upload_and_read(host, this), &data, "after the race");
            }
            probes.push(t::probe(this));
            assert_eq!(crate::resource::release_test_texture(this), 0);
        }
        while reused < WANTED && attempts < 4096 {
            attempts += 1;
            let old = crate::resource::test_texture(t::SIDE, t::SIDE, t::MIPS, 28, 9);
            t::write_levels(old, &t::known(&mut seed));
            let Some(Taken::New(job)) = claim(old, 0, u64::MAX) else {
                assert_eq!(crate::resource::release_test_texture(old), 0);
                continue;
            };
            let (told, heard) = std::sync::mpsc::channel();
            job.then(move |ok| told.send(ok).unwrap());
            probes.push(t::probe(old));
            let at = old as usize;
            assert_eq!(crate::resource::release_test_texture(old), 0, "the title's last reference");
            let new = crate::resource::test_texture(t::SIDE, t::SIDE, t::MIPS, 28, 9);
            if new as usize != at {
                send(&job);
                assert!(heard.recv_timeout(wait).is_ok(), "the job finished");
                assert_eq!(crate::resource::release_test_texture(new), 0);
                continue;
            }
            reused += 1;
            let what = format!("address {at:#x}, reuse {reused}");
            let data = t::known(&mut seed);
            t::write_levels(new, &data);
            // Odd reuses: the stale job lands before the new texture's first
            // upload; even: after it.
            if reused % 2 == 1 {
                send(&job);
                assert_eq!(heard.recv_timeout(wait), Ok(false), "{what}: a stale job is not copied");
            }
            t::same(&t::upload_and_read(host, new), &data, &format!("{what}: the new texture"));
            if reused % 2 == 0 {
                send(&job);
                assert_eq!(heard.recv_timeout(wait), Ok(false), "{what}: a stale job is not copied");
            }
            assert!(!there(new), "{what}: the stale job counted as the new texture's");
            t::same(&t::upload_and_read(host, new), &data, &format!("{what}: the new texture after the stale job"));
            probes.push(t::probe(new));
            assert_eq!(crate::resource::release_test_texture(new), 0, "{what}: the title's last reference");
        }
        drain();
        assert!(raced > 0, "no upload ahead was taken: the copy-queue race NOT TESTED");
        assert!(reused > 0, "no address was taken again in {attempts} attempts: stale jobs NOT TESTED");
        let (blocks, own) = t::settle(&before, probes, "second queue");
        eprintln!(
            "P0.5 second queue: {raced} copy-queue jobs raced a host list on their texture, byte-exact; {reused} stale jobs ({attempts} textures made) sent before or after the new texture's upload: \
             not copied, not counted, new contents intact; staging in {blocks} pool block(s), {own} of their own; ownership counts back"
        );
    }

    fn small_test_texture() -> This {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
        let desc = [3u32, 0, 0, 0, 128, 0, 128, 0x8_0001, 98, 1, 0, 0x105, 0, 0];
        let whole = crate::resource::placed_bytes(&desc).unwrap() as usize;
        // SAFETY: memory of our own that stays for the test.
        let at = unsafe { VirtualAlloc(std::ptr::null(), whole, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) }.cast::<u8>();
        assert!(!at.is_null());
        // SAFETY: as above.
        unsafe { std::ptr::write_bytes(at, 0x5a, whole) };
        let texture = crate::resource::texture_at(at as u64, &desc).unwrap();
        crate::resource::want_level(texture, 0);
        texture
    }

    #[test]
    fn drain_waits_until_then_callbacks_have_run() {
        use std::sync::atomic::AtomicBool;
        let Some(_host) = crate::host::host() else { return };
        let texture = small_test_texture();
        let copy = crate::resource::host_copy(texture).unwrap();
        if !crate::pool::fresh(&copy.texture) {
            return;
        }
        let Some(Taken::New(job)) = claim(texture, 0, u64::MAX) else { panic!("not taken") };
        let ran = Arc::new(AtomicBool::new(false));
        let flag = ran.clone();
        job.then(move |ok| flag.store(ok, std::sync::atomic::Ordering::Release));
        send(&job);
        assert!(drain() >= 1);
        assert!(ran.load(std::sync::atomic::Ordering::Acquire), "job.then callback must run before drain() returns");
        assert_eq!(drain(), 0);
    }
    #[test]
    fn hybrid_discards_a_listed_or_replaced_job_without_publishing() {
        if !wombatvi_formats::preload::enabled() {
            return;
        }
        assert!(crate::host::host().is_some());
        for replaced in [false, true] {
            let texture = small_test_texture();
            let Some(Taken::New(job)) = claim(texture, 0, u64::MAX) else { panic!("not taken") };
            let (told, heard) = std::sync::mpsc::channel();
            job.then(move |success| told.send(success).unwrap());
            if replaced {
                super::super::forget(texture as usize);
                assert!(!job.current());
            } else {
                listed(&job.copy);
                assert_eq!(job.phase.load(Relaxed), CANCELLED);
            }
            send(&job);
            assert_eq!(heard.recv_timeout(std::time::Duration::from_secs(20)), Ok(false));
            assert!(!there(texture));
            assert!(!job.staging.generation.uploaded());
        }
        drain();
        println!(
            "standalone preload totals: jobs={}, preparation={} us, preparation wait={} us, peak depth={}, ready empty={} us, copy fences={} us, longest job={} us",
            STATS[0].load(Relaxed),
            PREP_US.load(Relaxed),
            PREP_WAIT_US.load(Relaxed),
            PEAK_DEPTH.load(Relaxed),
            GPU_IDLE_US.load(Relaxed),
            COPY_FENCE_US.load(Relaxed),
            STATS[3].load(Relaxed),
        );
    }

}
