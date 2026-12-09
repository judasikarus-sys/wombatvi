//! DESC.NUKE: mandatory native occupancy on Windows x64 MSVC. Rust retains descriptor/resource/list ownership.
use std::ffi::c_void;
use std::ptr::NonNull;

#[repr(C)]
#[derive(Clone, Copy)]
struct Range { first: u32, count: u32 }
#[repr(C)]
#[derive(Default)]
struct Stats {
    capacity: u32, free_slots: u32, cursor: u32, too_long: u32, backend: u32, reserved: u32,
    occupancy_bytes: u64, searches: u64, refused: u64,
}
const _: () = assert!(std::mem::size_of::<Range>() == 8);
const _: () = assert!(std::mem::size_of::<Stats>() == 48);

#[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
unsafe extern "C" {
    fn wdv_identity_map_v1(out: *mut u32, count: u32, mirrored: u32, null_slot: u32) -> i32;
    fn wombatvi_desc_create_v1(id: u64, base: u32, capacity: u32, backend: u32, out: *mut *mut c_void) -> i32;
    fn wombatvi_desc_destroy_v1(a: *mut c_void);
    fn wombatvi_desc_allocate_v1(a: *mut c_void, n: u32, first: *mut u32) -> i32;
    fn wombatvi_desc_release_many_v1(a: *mut c_void, id: u64, ranges: *const Range, count: u32, released: *mut u32) -> i32;
    fn wombatvi_desc_stats_v1(a: *mut c_void, out: *mut Stats) -> i32;
    #[cfg(any(test, feature = "diagnostics"))]
    fn wombatvi_desc_taken_v1(a: *mut c_void, first: u32, out: *mut u32) -> i32;
}

pub(super) struct NativeAllocator(NonNull<c_void>);
// SAFETY: native handle is uniquely owned; native mutex serializes all operations.
unsafe impl Send for NativeAllocator {}
// SAFETY: no borrowed native memory escapes, all shared operations are locked.
unsafe impl Sync for NativeAllocator {}
impl Drop for NativeAllocator {
    fn drop(&mut self) {
        // SAFETY: exclusive ownership at drop; no outstanding calls can borrow self.
        unsafe { wombatvi_desc_destroy_v1(self.0.as_ptr()) };
    }
}
impl NativeAllocator {
    pub(super) fn handle(&self) -> *mut c_void { self.0.as_ptr() }
    pub(super) fn new(id: u64, base: u32, capacity: u32) -> Option<Self> {
        let mut p = std::ptr::null_mut();
        // SAFETY: writable out pointer, native validates parameters.
        let rc = unsafe { wombatvi_desc_create_v1(id, base, capacity, 2, &mut p) };
        if rc != 0 { tracing::error!(rc, id, "DESC5A native allocator creation failed"); return None; }
        let a = Self(NonNull::new(p)?);
        let s = a.stats()?;
        if s.capacity != capacity || s.free_slots != capacity || !matches!(s.backend, 1 | 2) { return None; }
        tracing::info!(id, base, capacity, backend = s.backend, occupancy_bytes = s.occupancy_bytes, "DESC5A native dynamic allocator active");
        Some(a)
    }
    pub(super) fn allocate(&self, n: u32) -> Option<u32> {
        let mut first = u32::MAX;
        // SAFETY: handle is live, native serializes allocation, out pointer is writable.
        let rc = unsafe { wombatvi_desc_allocate_v1(self.0.as_ptr(), n, &mut first) };
        match rc { 0 => Some(first), 1 => None, _ => { tracing::error!(rc, n, "DESC5A allocation failed"); None } }
    }
    pub(super) fn release_many(&self, id: u64, ranges: &[(u32, u32)]) {
        // Rust tuple layout is not a C ABI. Convert explicitly, stack for small batches.
        let mut stack = [Range { first: 0, count: 0 }; 32];
        let heap;
        let input = if ranges.len() <= stack.len() {
            for (dst, &(first, count)) in stack.iter_mut().zip(ranges) { *dst = Range { first, count }; }
            &stack[..ranges.len()]
        } else {
            heap = ranges.iter().map(|&(first, count)| Range { first, count }).collect::<Vec<_>>();
            heap.as_slice()
        };
        let Ok(count) = u32::try_from(input.len()) else { tracing::error!("DESC5A oversized release batch"); return; };
        let mut released = 0;
        // SAFETY: caller retains inherited list-completion responsibility; slice lives through call.
        let rc = unsafe { wombatvi_desc_release_many_v1(self.0.as_ptr(), id, input.as_ptr(), count, &mut released) };
        if rc != 0 && rc != 2 { tracing::error!(rc, id, "DESC5A release failed; no Rust fallback"); }
    }
    fn stats(&self) -> Option<Stats> {
        let mut s = Stats::default();
        // SAFETY: live handle, writable C-layout result.
        (unsafe { wombatvi_desc_stats_v1(self.0.as_ptr(), &mut s) } == 0).then_some(s)
    }
    #[cfg(test)]
    pub(super) fn free(&self) -> u32 { self.stats().expect("native allocator stats").free_slots }
    #[cfg(test)]
    pub(super) fn backend(&self) -> u32 { self.stats().expect("native allocator stats").backend }
    #[cfg(any(test, feature = "diagnostics"))]
    pub(super) fn taken(&self, first: u32) -> Option<bool> {
        let mut value = 0;
        // SAFETY: live handle, writable result, bounds checked by native code.
        (unsafe { wombatvi_desc_taken_v1(self.0.as_ptr(), first, &mut value) } == 0).then_some(value != 0)
    }
}

/// SAFETY: out must point to count writable aligned u32s, with no concurrent access.
pub(super) unsafe fn identity_map(out: *mut u32, count: u32, mirrored: u32, null_slot: u32) -> bool {
    // SAFETY: caller provides the complete mapped upload allocation.
    unsafe { wdv_identity_map_v1(out, count, mirrored, null_slot) == 0 }
}
