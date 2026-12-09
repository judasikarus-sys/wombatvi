//! Submission-owned guest map. Native owns physical allocation and pins;
//! Rust owns the resources referenced by each published descriptor version.
//! Only the high guest overlay is versioned; low identity slots are unchanged.
use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
#[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
use {super::native_allocator::NativeAllocator, std::{collections::HashMap, ffi::c_void, ptr::NonNull, sync::{Arc, Mutex, MutexGuard}}};

#[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
#[repr(C)]
struct Config { guest_count: u32, physical_count: u32, pool_first: u32, pool_count: u32, null_slot: u32, backend: u32 }
#[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
#[repr(C)]
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Ticket { heap: u64, generation: u64, guest: u32, pub(super) physical: u32 }
#[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
const _: () = assert!(std::mem::size_of::<Ticket>() == 24 && std::mem::size_of::<Config>() == 24);
#[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
#[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
unsafe extern "C" {
    fn wdv_create_shared_v3(id: u64, config: *const Config, allocator: *mut c_void, prefix: u32, out: *mut *mut c_void) -> i32;
    fn wdv_destroy_v1(map: *mut c_void) -> i32;
    fn wdv_begin_overlay_v3(map: *mut c_void, out: *mut u32, count: u32, token: *mut u64) -> i32;
    fn wdv_submit_many_v2(map: *mut c_void, tokens: *const u64, count: u32, fence: u64) -> i32;
    fn wdv_collect_v1(map: *mut c_void, fence: u64) -> i32;
    fn wdv_reserve_v1(map: *mut c_void, guest: u32, out: *mut Ticket) -> i32;
    fn wdv_publish_v1(map: *mut c_void, ticket: *const Ticket) -> i32;
    fn wdv_discard_v1(map: *mut c_void, ticket: *const Ticket) -> i32;
    fn wdv_erase_v1(map: *mut c_void, ticket: *const Ticket) -> i32;
    #[cfg(test)] fn wdv_cancel_v2(map: *mut c_void, token: u64) -> i32;
}

/// The COM resource alone is not sufficient for a tiled texture or an
/// in-place shadow: their Rust owners hold the backing allocation/mapping.
#[derive(Default)]
pub(super) struct VersionHold {
    pub(super) resource: Option<ID3D12Resource>,
    pub(super) shadow: Option<std::sync::Arc<crate::shadow::Shadow>>,
    pub(super) texture: Option<std::sync::Arc<crate::resource::HostTexture>>,
}

#[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
struct Version {
    ticket: Ticket,
    hold: VersionHold,
    // A typed null for a view waiting for its host copy. Avoid allocating
    // another version for identical pending writes (not a real made view).
    pending_key: Option<u64>,
}
#[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
#[derive(Default)]
struct Ownership {
    live: HashMap<u32, Arc<Version>>,
    // C uses a single upload address, so only one frozen submission per map.
    frozen: Option<(u64, Vec<Arc<Version>>)>,
}

pub(crate) struct GuestMap {
    pub(crate) buffer: ID3D12Resource,
    pub(crate) gpu: u64,
    #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
    native: NonNull<c_void>,
    #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
    _allocator: Arc<NativeAllocator>,
    #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
    ownership: Mutex<Ownership>,
}
// SAFETY: native calls serialize their state; ownership serializes publication
// with snapshot capture. CPU upload writes occur only under Host::submitted,
// after all previous synchronous GPU work completed.
unsafe impl Send for GuestMap {}
unsafe impl Sync for GuestMap {}

// A reservation is invisible to GPU snapshots until publish. A failed make
// or unwind returns it to the same native allocator, never to a Rust pool.
#[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
struct Reservation<'a> { map: &'a GuestMap, ticket: Ticket, published: bool }
#[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        if !self.published && unsafe { wdv_discard_v1(self.map.native.as_ptr(), &self.ticket) } != 0 {
            stop("discard failed");
        }
    }
}

impl GuestMap {
    #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(host: &crate::host::Host, id: u64, guests: u32, prefix: u32, extra: u32, size: u32, null: u32, allocator: Arc<NativeAllocator>) -> Option<Self> {
        let entries = wombatvi_shader::emit::GUEST_MAP_COUNT;
        if guests >= entries { return None; }
        let (buffer, data) = host.upload_buffer(u64::from(entries)*4)?;
        let ok = unsafe { super::native_allocator::identity_map(data.cast(), entries, prefix, null) };
        unsafe { buffer.Unmap(0, None) };
        if !ok { return None; }
        let config = Config { guest_count: guests, physical_count: size, pool_first: prefix, pool_count: extra, null_slot: null, backend: 2 };
        let mut native = std::ptr::null_mut();
        let rc = unsafe { wdv_create_shared_v3(id, &config, allocator.handle(), prefix, &mut native) };
        if rc != 0 { tracing::error!(rc, id, "DESC5BCD-D shared map creation failed"); return None; }
        let gpu = unsafe { buffer.GetGPUVirtualAddress() };
        crate::host::name(&buffer, || "submission guest descriptor map".into());
        Some(Self { buffer, gpu, native: NonNull::new(native)?, _allocator: allocator, ownership: Mutex::default() })
    }

    #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
    fn ownership(&self) -> MutexGuard<'_, Ownership> {
        self.ownership.lock().unwrap_or_else(|_| stop("ownership lock poisoned"))
    }
    #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
    fn reserve(&self, guest: u32) -> Ticket {
        let mut t = Ticket::default();
        let rc = unsafe { wdv_reserve_v1(self.native.as_ptr(), guest, &mut t) };
        if rc != 0 {
            tracing::error!(rc, guest, "DESC5BCD-D guest reservation failed (1 = shared pool exhausted)");
            stop("no safe guest slot; no eviction or alias fallback");
        }
        t
    }
    #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
    fn publish(&self, ticket: Ticket, hold: VersionHold, pending_key: Option<u64>) {
        let version = Arc::new(Version { ticket, hold, pending_key });
        let old = {
            let mut own = self.ownership();
            // Keep native map and COM ownership in the same publication
            // critical section. Snapshot sees both old or both new.
            if unsafe { wdv_publish_v1(self.native.as_ptr(), &ticket) } != 0 { stop("publish failed"); }
            own.live.insert(ticket.guest, version)
        };
        // If frozen, the snapshot still owns the old version. If not, the
        // native slot is already safe to release. Never clear its bytes here:
        // the shared allocator may have handed it to a physical table.
        drop(old);
    }
    /// Called under the guest's Made lock. The closure writes the primary,
    /// raw twin and stride at the reserved PHYSICAL index before publishing.
    /// None discards a failed make; Some(default hold) publishes a known null view.
    pub(super) fn replace(&self, guest: u32, pending_key: Option<u64>, write: impl FnOnce(u32) -> Option<VersionHold>) -> bool {
        #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
        {
            let mut reservation = Reservation { map: self, ticket: self.reserve(guest), published: false };
            let Some(hold) = write(reservation.ticket.physical) else { return false; };
            self.publish(reservation.ticket, hold, pending_key);
            reservation.published = true;
            true
        }
        #[cfg(not(all(windows, target_env = "msvc", target_arch = "x86_64")))]
        { let _ = (guest, pending_key, write); stop("unsupported guest map target") }
    }
    pub(super) fn erase(&self, guest: u32) -> bool {
        #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
        {
            let old = {
                let mut own = self.ownership();
                let Some(version) = own.live.get(&guest) else { return false; };
                if unsafe { wdv_erase_v1(self.native.as_ptr(), &version.ticket) } != 0 { stop("erase failed"); }
                own.live.remove(&guest)
            };
            drop(old);
            true
        }
        #[cfg(not(all(windows, target_env = "msvc", target_arch = "x86_64")))]
        { let _ = guest; stop("unsupported guest map target") }
    }
    pub(super) fn has(&self, guest: u32) -> bool {
        #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
        { self.ownership().live.contains_key(&guest) }
        #[cfg(not(all(windows, target_env = "msvc", target_arch = "x86_64")))]
        { let _ = guest; false }
    }
    #[cfg(feature = "diagnostics")]
    pub(super) fn live_count(&self) -> usize {
        #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
        { self.ownership().live.len() }
        #[cfg(not(all(windows, target_env = "msvc", target_arch = "x86_64")))]
        { 0 }
    }
    pub(super) fn pending(&self, guest: u32, key: u64) -> bool {
        #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
        { self.ownership().live.get(&guest).is_some_and(|v| v.pending_key == Some(key)) }
        #[cfg(not(all(windows, target_env = "msvc", target_arch = "x86_64")))]
        { let _ = (guest, key); false }
    }
    pub(super) fn kept(&self, guest: u32) -> Option<ID3D12Resource> {
        #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
        { self.ownership().live.get(&guest)?.hold.resource.clone() }
        #[cfg(not(all(windows, target_env = "msvc", target_arch = "x86_64")))]
        { let _ = guest; None }
    }
    /// Called once per unique map after heap sync, under the submission lock.
    pub(crate) fn freeze(&self) -> u64 {
        #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
        {
            let mut own = self.ownership();
            if own.frozen.is_some() { stop("overlapping upload snapshot"); }
            let versions: Vec<_> = own.live.values().cloned().collect();
            let mut data = std::ptr::null_mut();
            let mut token = 0;
            if unsafe { self.buffer.Map(0, None, Some(&mut data)) }.is_err() { stop("upload map failed"); }
            let rc = unsafe { wdv_begin_overlay_v3(self.native.as_ptr(), data.cast(), wombatvi_shader::emit::GUEST_MAP_COUNT, &mut token) };
            unsafe { self.buffer.Unmap(0, None) };
            if rc != 0 || token == 0 { stop("native snapshot failed"); }
            own.frozen = Some((token, versions));
            token
        }
        #[cfg(not(all(windows, target_env = "msvc", target_arch = "x86_64")))]
        { stop("unsupported guest map target") }
    }
    /// Register the last actual successful queue signal, then collect only
    /// after the corresponding event wait and completed-value verification.
    pub(crate) fn complete(&self, token: u64, fence: u64) {
        #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
        {
            let frozen = {
                let mut own = self.ownership();
                if own.frozen.as_ref().map(|f| f.0) != Some(token) { stop("wrong snapshot completion"); }
                if unsafe { wdv_submit_many_v2(self.native.as_ptr(), &token, 1, fence) } != 0 { stop("snapshot fence registration failed"); }
                if unsafe { wdv_collect_v1(self.native.as_ptr(), fence) } != 0 { stop("snapshot collection failed"); }
                own.frozen.take()
            };
            drop(frozen);
        }
        #[cfg(not(all(windows, target_env = "msvc", target_arch = "x86_64")))]
        { let _ = (token, fence); stop("unsupported guest map target"); }
    }
    #[cfg(all(test, windows, target_env = "msvc", target_arch = "x86_64"))]
    pub(super) fn test_reserve(&self, guest: u32) -> Ticket { self.reserve(guest) }
    #[cfg(all(test, windows, target_env = "msvc", target_arch = "x86_64"))]
    pub(super) fn test_publish(&self, t: &Ticket) { self.publish(*t, VersionHold::default(), None); }
    #[cfg(all(test, windows, target_env = "msvc", target_arch = "x86_64"))]
    pub(super) fn test_erase(&self, t: &Ticket) {
        assert_eq!(self.test_ticket(t.guest), Some(*t));
        assert!(self.erase(t.guest));
    }
    #[cfg(all(test, windows, target_env = "msvc", target_arch = "x86_64"))]
    pub(super) fn test_ticket(&self, guest: u32) -> Option<Ticket> {
        Some(self.ownership().live.get(&guest)?.ticket)
    }
    /// Test only: no execution occurred. Production uses complete().
    #[cfg(all(test, windows, target_env = "msvc", target_arch = "x86_64"))]
    pub(super) fn test_cancel(&self, token: u64) {
        let frozen = {
            let mut own = self.ownership();
            assert_eq!(own.frozen.as_ref().map(|f| f.0), Some(token));
            assert_eq!(unsafe { wdv_cancel_v2(self.native.as_ptr(), token) }, 0);
            own.frozen.take()
        };
        drop(frozen);
    }
}
impl Drop for GuestMap {
    fn drop(&mut self) {
        #[cfg(all(windows, target_env = "msvc", target_arch = "x86_64"))]
        if unsafe { wdv_destroy_v1(self.native.as_ptr()) } != 0 { stop("destroy with outstanding native ownership"); }
    }
}
fn stop(reason: &str) -> ! {
    tracing::error!(reason, "DESC5BCD-D fail-stop; no descriptor reuse");
    std::process::abort()
}
