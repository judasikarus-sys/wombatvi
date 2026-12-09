//! RTX.2: synthetic scene on the actual renderer's device and direct queue.
//! This module is test-only; no guest command, shader, or draw path changes.
#![allow(non_upper_case_globals)]
use super::*;
use std::ffi::c_void;
use std::time::Instant;

#[cfg(wombatvi_dxr_test_agility)]
#[unsafe(no_mangle)]
#[used]
static D3D12SDKVersion: u32 = 620;
#[cfg(wombatvi_dxr_test_agility)]
#[repr(transparent)]
struct SdkPath(*const std::ffi::c_char);
// SAFETY: points to an immutable static C string.
#[cfg(wombatvi_dxr_test_agility)]
unsafe impl Sync for SdkPath {}
#[cfg(wombatvi_dxr_test_agility)]
#[unsafe(no_mangle)]
#[used]
static D3D12SDKPath: SdkPath = SdkPath(c".\\D3D12\\".as_ptr());

#[repr(C)]
#[derive(Default, Debug)]
struct SceneResult {
    hits: [u32; 4],
    ticks: [u64; 4],
    blas_bytes: u64,
    tlas_bytes: u64,
    scratch_bytes: u64,
    update_scratch_bytes: u64,
}
const _: () = assert!(std::mem::size_of::<SceneResult>() == 80);
const _: () = assert!(std::mem::offset_of!(SceneResult, ticks) == 16);
const _: () = assert!(std::mem::offset_of!(SceneResult, blas_bytes) == 48);

#[link(name = "wombatvi_dxr_scene", kind = "raw-dylib")]
unsafe extern "C" {
    fn wombatvi_dxr_scene_tier_v1(device: *mut c_void, tier: *mut u32) -> i32;
    fn wombatvi_dxr_scene_record_v1(device: *mut c_void, list: *mut c_void, out: *mut *mut c_void) -> i32;
    fn wombatvi_dxr_scene_readback_v1(scene: *mut c_void, out: *mut SceneResult) -> i32;
    fn wombatvi_dxr_scene_destroy_v1(scene: *mut c_void);
    fn wombatvi_dxr_cache_create_v1(device: *mut c_void, fence: *mut c_void, out: *mut *mut c_void) -> i32;
    fn wombatvi_dxr_cache_record_v1(cache: *mut c_void, list: *mut c_void, target: u64, mesh: *const Mesh) -> i32;
    fn wombatvi_dxr_cache_read_v1(cache: *mut c_void, out: *mut CacheResult) -> i32;
    fn wombatvi_dxr_cache_destroy_v1(cache: *mut c_void);
    fn wombatvi_dxr_cache_set_budget_v1(cache: *mut c_void, cap: u64, reserve: u64) -> i32;
    fn wombatvi_dxr_cache_get_stats_v1(cache: *mut c_void, out: *mut BudgetStats) -> i32;
}
struct Scene(*mut c_void);
impl Drop for Scene {
    fn drop(&mut self) {
        // SAFETY: uniquely owned handle; either never submitted or fence completed.
        unsafe { wombatvi_dxr_scene_destroy_v1(self.0) };
    }
}
fn check(hr: i32, what: &str) {
    assert!(hr >= 0, "{what}: HRESULT 0x{:08x}", hr as u32);
}
fn fatal_after_submit(what: &str) -> ! {
    eprintln!("RTX.2 FAIL: {what}; GPU completion unknown, terminating isolated test process");
    std::process::exit(1);
}

#[test]
#[ignore = "requires hardware DXR and the native scene DLL; run alone in a fresh process"]
fn renderer_dxr_scene() {
    assert!(wombatvi_formats::switch::on("WOMBATVI_DXR"), "set WOMBATVI_DXR=TILL");
    let host = host().expect("RTX.2: renderer host unavailable");
    assert!(!host.software, "RTX.2: software renderer is not a hardware pass");
    let mut tier = 0;
    const E_POINTER: i32 = 0x8000_4003_u32 as i32;
    // SAFETY: deliberately null arguments; native ABI promises to reject them.
    unsafe {
        assert_eq!(wombatvi_dxr_scene_tier_v1(std::ptr::null_mut(), &mut tier), E_POINTER);
        let mut empty = std::ptr::null_mut();
        assert_eq!(wombatvi_dxr_scene_record_v1(host.device.as_raw(), std::ptr::null_mut(), &mut empty), E_POINTER);
        assert!(empty.is_null());
        let mut result = SceneResult::default();
        assert_eq!(wombatvi_dxr_scene_readback_v1(std::ptr::null_mut(), &mut result), E_POINTER);
        wombatvi_dxr_scene_destroy_v1(std::ptr::null_mut());
    }
    // SAFETY: live host COM pointer, borrowed for this call; valid output.
    check(unsafe { wombatvi_dxr_scene_tier_v1(host.device.as_raw(), &mut tier) }, "DXR tier");
    assert!(tier >= 10, "RTX.2: DXR unsupported (tier {tier})");
    // SAFETY: plain queries on the actual host device and its direct queue.
    let (luid, frequency) = unsafe {
        (host.device.GetAdapterLuid(), host.queue.GetTimestampFrequency().expect("timestamp frequency"))
    };
    assert!(frequency > 0);
    println!("RTX.2 renderer DXR tier {tier}; adapter LUID {:08x}:{:08x}", luid.HighPart as u32, luid.LowPart);
    let list = host.new_list().expect("renderer list");
    let mut raw = std::ptr::null_mut();
    let record_start = Instant::now();
    // SAFETY: live device, compatible open renderer list, valid output.
    let hr = unsafe { wombatvi_dxr_scene_record_v1(host.device.as_raw(), list.list.as_raw(), &mut raw) };
    let scene = Scene(raw);
    check(hr, "record native scene");
    assert!(!scene.0.is_null());
    // SAFETY: this fresh list contains only native scene commands.
    unsafe { list.list.Close() }.expect("close renderer list");
    let record_end = Instant::now();
    let command: ID3D12CommandList = list.list.cast().expect("command list interface");
    // Use the actual renderer queue, fence, event and submission lock. This
    // isolated test does NOT enter the title's normal submit/retirement path.
    // Require an idle fresh process; never interleave with live title work.
    let mut submitted = host.submitted.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(*submitted, 0, "run RTX.2 alone in a fresh process");
    // SAFETY: query of the renderer's fence, under its submission lock.
    assert_eq!(unsafe { host.fence.GetCompletedValue() }, 0);
    *submitted += 1;
    let target = *submitted;
    let submit_start = Instant::now();
    // SAFETY: closed list and live scene resources, same device, exclusive
    // submission lock. After submission any failure exits without unwinding.
    unsafe {
        host.queue.ExecuteCommandLists(&[Some(command)]);
        if host.queue.Signal(&host.fence, target).is_err() {
            fatal_after_submit("Signal failed");
        }
    }
    let submit_end = Instant::now();
    // SAFETY: the existing event and fence are protected by submitted.
    unsafe {
        if host.fence.SetEventOnCompletion(target, host.event).is_err()
            || WaitForSingleObject(host.event, 30_000).0 != 0
            || host.fence.GetCompletedValue() != target
            || host.device.GetDeviceRemovedReason().is_err()
        {
            fatal_after_submit("fence failed, timed out, or device removed");
        }
    }
    let wait_end = Instant::now();
    drop(submitted);
    let mut result = SceneResult::default();
    // SAFETY: fence completion proven; scene and output live.
    check(unsafe { wombatvi_dxr_scene_readback_v1(scene.0, &mut result) }, "native readback");
    assert_eq!(result.hits, [1, 2, 2, 1]);
    assert!(result.ticks.windows(2).all(|p| p[0] <= p[1]));
    assert!(result.ticks[3] > result.ticks[0]);
    let scale = 1e6 / frequency as f64;
    let us = |a: Instant, b: Instant| (b-a).as_secs_f64()*1e6;
    println!("RTX.2 renderer hit/miss, then miss/hit. GPU us: build {:.3}, trace {:.3}, update and trace {:.3}.",
        (result.ticks[1]-result.ticks[0]) as f64*scale,
        (result.ticks[2]-result.ticks[1]) as f64*scale,
        (result.ticks[3]-result.ticks[2]) as f64*scale);
    println!("RTX.2 AS logical bytes: BLAS {}, TLAS {}, scratch {}, update scratch {}.",
        result.blas_bytes, result.tlas_bytes, result.scratch_bytes, result.update_scratch_bytes);
    println!("RTX.2 CPU us: prepare+record+close {:.3}, submit+signal {:.3}, fence wait {:.3}.",
        us(record_start, record_end), us(submit_start, submit_end), us(submit_end, wait_end));
    println!("RTX.2 renderer validation PASS");
}

// RTX.3-5 normalized fixture: not a decoded guest descriptor. One cache slot
// retained across renderer-owned submissions. All data copied by record().
#[repr(C)]
struct Mesh {
    identity: u64,
    lifetime: u64,
    generation: u64,
    xyz: *const f32,
    indices: *const u32,
    vertices: u32,
    index_count: u32,
    transform: [f32; 12],
}
#[repr(C)]
#[derive(Default, Debug)]
struct CacheResult {
    hits: [u32; 2],
    blas_action: u32,
    tlas_action: u32,
    ticks: [u64; 3],
    blas_address: u64,
    tlas_address: u64,
    logical_bytes: u64,
}
const _: () = assert!(std::mem::size_of::<Mesh>() == 96);
const _: () = assert!(std::mem::offset_of!(Mesh, transform) == 48);
const _: () = assert!(std::mem::size_of::<CacheResult>() == 64);
const _: () = assert!(std::mem::offset_of!(CacheResult, ticks) == 16);

#[repr(C)]
#[derive(Default, Debug)]
struct BudgetStats {
    cap: u64, reserve: u64, local_budget: u64, local_usage: u64, requested: u64, allocated_estimate: u64,
    scratch_address: u64, scratch_logical: u64, scratch_separate_logical: u64,
    admissions: u64, rejects: u64,
    blas_builds: u64, blas_updates: u64, blas_reuses: u64, tlas_builds: u64, tlas_updates: u64, tlas_reuses: u64,
}
const _: () = assert!(std::mem::size_of::<BudgetStats>() == 136);
fn budget_stats(cache: &Cache) -> BudgetStats {
    let mut stats = BudgetStats::default();
    check(unsafe { wombatvi_dxr_cache_get_stats_v1(cache.0, &mut stats) }, "cache stats");
    stats
}
struct Cache(*mut c_void);
impl Drop for Cache {
    fn drop(&mut self) {
        // Only used before submission or after fence completion. Unknown GPU
        // completion terminates this isolated test process instead of unwinding.
        unsafe { wombatvi_dxr_cache_destroy_v1(self.0) };
    }
}
#[test]
#[ignore = "requires hardware DXR; run alone in a fresh process"]
fn renderer_dxr_persistent_cache() { persistent_cache_case(1); }
#[test]
#[ignore = "requires hardware DXR; run alone in a fresh process"]
fn renderer_dxr_budget_stress() { persistent_cache_case(4096); }
fn persistent_cache_case(triangles: usize) {
    assert!(wombatvi_formats::switch::on("WOMBATVI_DXR"), "set WOMBATVI_DXR=TILL");
    let host = host().expect("RTX.345 renderer unavailable");
    assert!(!host.software);
    let mut raw = std::ptr::null_mut();
    check(unsafe { wombatvi_dxr_cache_create_v1(host.device.as_raw(), host.fence.as_raw(), &mut raw) }, "create persistent cache");
    let cache = Cache(raw);
    assert!(!cache.0.is_null());
    let frequency = unsafe { host.queue.GetTimestampFrequency().expect("timestamp frequency") };
    assert!(frequency > 0);
    let mut xyz = vec![-0.5_f32,-0.5,0.0,0.0,0.5,0.0,0.5,-0.5,0.0];
    // Extra non-overlapping triangles far from both fixture rays.
    for i in 1..triangles {
        let x = 100.0 + 2.0*i as f32;
        xyz.extend_from_slice(&[x-0.5,-0.5,0.0,x,0.5,0.0,x+0.5,-0.5,0.0]);
    }
    let mut indices: Vec<u32> = (0..(triangles*3) as u32).collect();
    let count = indices.len() as u32;
    const CAP: u64 = 64*1024*1024;
    const RESERVE: u64 = 256*1024*1024;
    const E_OUTOFMEMORY: i32 = 0x8007_000e_u32 as i32;
    check(unsafe { wombatvi_dxr_cache_set_budget_v1(cache.0, 1, RESERVE) }, "deny first allocation");
    let mut scratch_address = 0;
    let mut transform = [1.0_f32,0.0,0.0,0.0,0.0,1.0,0.0,0.0,0.0,0.0,1.0,0.0];
    let mut addresses = (0,0);
    let mut previous = 0_u64;
    let mut lifetime = 1_u64;
    let mut generation = 1_u64;
    const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;
    const E_PENDING: i32 = 0x8000_000a_u32 as i32;
    const E_UNEXPECTED: i32 = 0x8000_ffff_u32 as i32;
    println!("RTX.345 persistent renderer test starting");
    // Each phase is a separate renderer command list and fence completion.
    // Action codes: 0 reuse, 1 build, 2 refit.
    for (step, (name, expected_actions, expected_hits)) in [
        ("cold", [1,1], [1,2]),
        ("unchanged", [0,0], [1,2]),
        ("transform", [0,2], [2,1]),
        ("deform", [2,2], [1,2]),
        ("topology", [1,1], [1,2]),
        ("lifetime", [1,1], [1,2]),
        ("warm", [0,0], [1,2]),
    ].into_iter().enumerate() {
        match step {
            2 => { transform[3] = 2.0; generation += 1; }
            3 => { for v in xyz.chunks_exact_mut(3) { v[0] -= 2.0; } generation += 1; }
            4 => { indices.swap(1,2); generation += 1; }
            5 => { lifetime += 1; generation = 1; }
            _ => {}
        }
        let mut mesh = Mesh { identity: 1, lifetime, generation, xyz: xyz.as_ptr(), indices: indices.as_ptr(), vertices: count, index_count: count, transform };
        let list = host.new_list().expect("persistent renderer list");
        let mut submitted = host.submitted.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(*submitted, previous, "fresh isolated process only");
        assert_eq!(unsafe { host.fence.GetCompletedValue() }, previous);
        let target = previous + 1;
        if step == 0 {
            mesh.index_count = 2;
            assert_eq!(unsafe { wombatvi_dxr_cache_record_v1(cache.0,list.list.as_raw(),target,&mesh) }, E_INVALIDARG);
            mesh.index_count = count;
            assert_eq!(unsafe { wombatvi_dxr_cache_record_v1(cache.0,list.list.as_raw(),target,&mesh) }, E_OUTOFMEMORY);
            let denied = budget_stats(&cache);
            assert_eq!((denied.admissions, denied.rejects, denied.allocated_estimate, denied.scratch_address), (0,1,0,0));
            assert!(denied.requested > 1 && denied.local_budget > 0);
            println!("RTX.7 denied cap=1; requested {} bytes; no AS/scratch allocated", denied.requested);
            check(unsafe { wombatvi_dxr_cache_set_budget_v1(cache.0, CAP, u64::MAX) }, "deny headroom");
            assert_eq!(unsafe { wombatvi_dxr_cache_record_v1(cache.0,list.list.as_raw(),target,&mesh) }, E_OUTOFMEMORY);
            let pressure = budget_stats(&cache);
            assert_eq!((pressure.admissions, pressure.rejects, pressure.allocated_estimate, pressure.scratch_address), (0,2,0,0));
            assert!(pressure.requested <= CAP && pressure.local_budget > 0);
            println!("RTX.7 denied headroom; requested {} bytes; no AS/scratch allocated", pressure.requested);
            check(unsafe { wombatvi_dxr_cache_set_budget_v1(cache.0, CAP, RESERVE) }, "restore budget");
        }
        if step == 3 {
            mesh.generation -= 1; // changed bytes without a new generation
            assert_eq!(unsafe { wombatvi_dxr_cache_record_v1(cache.0,list.list.as_raw(),target,&mesh) }, E_INVALIDARG);
            mesh.generation += 1;
        }
        let start = Instant::now();
        check(unsafe { wombatvi_dxr_cache_record_v1(cache.0,list.list.as_raw(),target,&mesh) }, "record persistent cache");
        let mut result = CacheResult::default();
        assert_eq!(unsafe { wombatvi_dxr_cache_read_v1(cache.0,&mut result) }, E_PENDING);
        assert_eq!(unsafe { wombatvi_dxr_cache_set_budget_v1(cache.0, 0, RESERVE) }, E_UNEXPECTED);
        assert_eq!(unsafe { wombatvi_dxr_cache_record_v1(cache.0,list.list.as_raw(),target,&mesh) }, E_UNEXPECTED);
        unsafe { list.list.Close() }.expect("close persistent list");
        let record_us = start.elapsed().as_secs_f64()*1e6;
        let command: ID3D12CommandList = list.list.cast().expect("command interface");
        *submitted = target;
        unsafe {
            host.queue.ExecuteCommandLists(&[Some(command)]);
            if host.queue.Signal(&host.fence,target).is_err()
                || host.fence.SetEventOnCompletion(target,host.event).is_err()
                || WaitForSingleObject(host.event,30_000).0 != 0
                || host.fence.GetCompletedValue()!=target
                || host.device.GetDeviceRemovedReason().is_err() {
                fatal_after_submit("persistent cache fence failed");
            }
        }
        previous = target;
        drop(submitted);
        check(unsafe { wombatvi_dxr_cache_read_v1(cache.0,&mut result) }, "persistent readback");
        assert_eq!([result.blas_action,result.tlas_action], expected_actions, "{name}");
        assert_eq!(result.hits, expected_hits, "{name}");
        let stats = budget_stats(&cache);
        assert_eq!((stats.admissions,stats.rejects), (1,2));
        assert_eq!(stats.allocated_estimate,stats.requested);
        assert!(stats.allocated_estimate >= result.logical_bytes && stats.allocated_estimate <= CAP);
        assert!(stats.allocated_estimate <= stats.local_budget.saturating_sub(stats.local_usage).saturating_sub(RESERVE));
        assert!(stats.scratch_logical > 0 && stats.scratch_separate_logical > stats.scratch_logical);
        assert_ne!(stats.scratch_address,0);
        if step == 0 { scratch_address=stats.scratch_address; }
        else { assert_eq!(scratch_address,stats.scratch_address,"scratch reallocated"); }
        let pair = (result.blas_address,result.tlas_address);
        assert!(pair.0 != 0 && pair.1 != 0 && pair.0 != pair.1 && result.logical_bytes > 0);
        if step == 0 { addresses = pair; } else { assert_eq!(addresses,pair,"persistent AS allocation changed"); }
        assert!(result.ticks.windows(2).all(|p| p[0] <= p[1]));
        let scale=1e6/frequency as f64;
        println!("RTX.345 phase {name}: BLAS {} TLAS {} hits {:?}; AS+scratch logical bytes {}; record {:.3} us; GPU build/refit {:.3} us trace {:.3} us",
            result.blas_action,result.tlas_action,result.hits,result.logical_bytes,record_us,
            (result.ticks[1]-result.ticks[0]) as f64*scale,(result.ticks[2]-result.ticks[1]) as f64*scale);
    }
    let stats = budget_stats(&cache);
    assert_eq!([stats.blas_builds,stats.blas_updates,stats.blas_reuses], [3,1,3]);
    assert_eq!([stats.tlas_builds,stats.tlas_updates,stats.tlas_reuses], [3,2,2]);
    println!("RTX.7 budget triangles {triangles}: cap {} reserve {} local budget {} local usage {} AS+scratch allocation estimate {} scratch logical {} separate logical {} admissions {} rejects {}",
        stats.cap,stats.reserve,stats.local_budget,stats.local_usage,stats.allocated_estimate,stats.scratch_logical,stats.scratch_separate_logical,stats.admissions,stats.rejects);
    println!("RTX.8 fixture triangles {triangles} PASS");
    println!("RTX.345 PERSISTENT CACHE HARDWARE PASS (normalized fixture only)");
}
