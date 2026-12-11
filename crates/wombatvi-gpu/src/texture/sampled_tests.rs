// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 WOMBATVI contributors
//
//! TEXTURE.NUKE P0.7: production textures sampled by an HLSL shader on the
//! host's own device after the transitions the copy tests do not sample:
//! an upload ahead on the copy queue read on the graphics queue
//! (cross-queue), an upload ahead that fails or is turned down and falls
//! back to the list (fallback to resident), and two views of different
//! formats over one title memory (aliasing). Every texel of every level is
//! compared with what the title wrote, through the view's format.

use super::ahead::{self, Taken};
use super::production_upload_tests::{MIPS, Probe, SIDE, baseline, known, probe, same, settle, upload_and_read, write_levels};
use super::{This, upload_from};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC};
use windows::core::s;

/// Loads every texel of one level as 8-bit UNORM (sRGB views decode to
/// linear first, by the card).
const LOOK: &str = r#"
#define RS "DescriptorTable(SRV(t0)), UAV(u0), RootConstants(num32BitConstants = 3, b0)"
Texture2D<float4> texels : register(t0);
RWByteAddressBuffer words : register(u0);
cbuffer Level : register(b0) { uint level; uint side; uint base; };
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void look(uint3 id : SV_DispatchThreadID) {
    if (id.x >= side || id.y >= side) return;
    uint4 q = uint4(saturate(texels.Load(int3(id.xy, level))) * 255.0 + 0.5);
    words.Store(base + (id.y * side + id.x) * 4, q.r | (q.g << 8) | (q.b << 16) | (q.a << 24));
}
"#;

/// Bytes of all levels, packed.
fn level_bytes() -> Vec<usize> {
    (0..u32::from(MIPS)).map(|l| ((SIDE >> l) * (SIDE >> l) * 4) as usize).collect()
}

fn buffer(device: &ID3D12Device, kind: D3D12_HEAP_TYPE, flags: D3D12_RESOURCE_FLAGS, state: D3D12_RESOURCE_STATES, size: u64) -> ID3D12Resource {
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain object creation.
    unsafe {
        device
            .CreateCommittedResource(
                &D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() },
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                    Width: size,
                    Height: 1,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                    Flags: flags,
                    ..Default::default()
                },
                state,
                None,
                &mut made,
            )
            .expect("a buffer");
    }
    made.expect("a buffer")
}

/// Records the production `upload_from` of `this` (nothing, when an upload
/// ahead already filled it), the production state change to a shader
/// resource, and the shader's load of every texel of every level through a
/// view of `format`; submits on the graphics queue and gives the levels'
/// texels.
fn upload_and_sample(host: &crate::host::Host, this: This, format: u32) -> Vec<Vec<u8>> {
    let copy = crate::resource::host_copy(this).expect("the host copy");
    let sizes = level_bytes();
    let total: usize = sizes.iter().sum();
    let cs = crate::host::compile(LOOK, s!("look"), s!("cs_5_1")).expect("the load shader");
    let words = buffer(&host.device, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, total as u64);
    let back = buffer(&host.device, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST, total as u64);
    // SAFETY: plain object creation from the compiled shader; the view's
    // heap and the texture outlive the run.
    let (root, pipeline, views) = unsafe {
        let root: ID3D12RootSignature = host.device.CreateRootSignature(0, &cs[..]).expect("the root signature");
        let pipeline: ID3D12PipelineState = host
            .device
            .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr().cast(), BytecodeLength: cs.len() },
                ..Default::default()
            })
            .expect("the load pipeline");
        let views: ID3D12DescriptorHeap = host
            .device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: 1,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
            .expect("a view heap");
        let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT(format as i32),
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV { MostDetailedMip: 0, MipLevels: u32::from(MIPS), PlaneSlice: 0, ResourceMinLODClamp: 0.0 },
            },
        };
        assert_ne!(view.Format, DXGI_FORMAT_UNKNOWN);
        host.device.CreateShaderResourceView(&*copy.texture, Some(&view), views.GetCPUDescriptorHandleForHeapStart());
        (root, pipeline, views)
    };
    let list = host.new_list().expect("a host list");
    upload_from(&list, this, 0);
    // D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, by the host's tracking.
    crate::list::ensure_state(&list, this, 0x40);
    // SAFETY: an open list; every object outlives its synchronous run.
    unsafe {
        let l = &list.list;
        l.SetDescriptorHeaps(&[Some(views.clone())]);
        l.SetComputeRootSignature(&root);
        l.SetPipelineState(&pipeline);
        l.SetComputeRootDescriptorTable(0, views.GetGPUDescriptorHandleForHeapStart());
        l.SetComputeRootUnorderedAccessView(1, words.GetGPUVirtualAddress());
        let mut base = 0u32;
        for (level, size) in sizes.iter().enumerate() {
            let side = SIDE >> level;
            let constants = [level as u32, side, base];
            l.SetComputeRoot32BitConstants(2, 3, constants.as_ptr().cast(), 0);
            l.Dispatch(side.div_ceil(8), side.div_ceil(8), 1);
            base += *size as u32;
        }
        l.ResourceBarrier(&[crate::host::transition(&words, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        l.CopyBufferRegion(&back, 0, &words, 0, total as u64);
    }
    list.close();
    host.execute_sync_internal(&list);
    drop(list);
    // SAFETY: the read-back buffer after its list's fence.
    let all = unsafe {
        let mut data = std::ptr::null_mut();
        back.Map(0, Some(&D3D12_RANGE { Begin: 0, End: total }), Some(&mut data)).expect("mapped");
        let all = std::slice::from_raw_parts(data.cast::<u8>(), total).to_vec();
        back.Unmap(0, None);
        all
    };
    let mut at = 0;
    sizes
        .iter()
        .map(|n| {
            at += n;
            all[at - n..at].to_vec()
        })
        .collect()
}

/// The sRGB transfer (IEC 61966-2-1) of one stored byte, to the nearest
/// 8-bit linear value.
fn linear(byte: u8) -> f64 {
    let c = f64::from(byte) / 255.0;
    255.0 * if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Sampled through an sRGB view: colour decoded (one quantization step
/// allowed), alpha as stored. Gives how many colour values the decode moved.
fn same_srgb(read: &[Vec<u8>], stored: &[Vec<u8>], what: &str) -> usize {
    let mut moved = 0;
    for (level, (got, want)) in read.iter().zip(stored).enumerate() {
        for (i, (&g, &w)) in got.iter().zip(want).enumerate() {
            if i % 4 == 3 {
                assert_eq!(g, w, "{what} level {level}: texel {} alpha", i / 4);
                continue;
            }
            let exact = linear(w);
            assert!((f64::from(g) - exact).abs() <= 1.0, "{what} level {level}: texel {} channel {}: sampled {g}, stored {w}, sRGB decodes to {exact:.2}", i / 4, i % 4);
            moved += usize::from(g != w);
        }
    }
    moved
}

/// Whether `read` is `want` through a view (`srgb`: decoded colour within
/// one step, alpha as stored; else byte-exact).
fn shows(read: &[Vec<u8>], want: &[Vec<u8>], srgb: bool) -> bool {
    read.iter().zip(want).all(|(got, want)| {
        got.iter().zip(want).enumerate().all(|(i, (&g, &w))| if srgb && i % 4 != 3 { (f64::from(g) - linear(w)).abs() <= 1.0 } else { g == w })
    })
}

/// Lists to a title write's arrival: 0 or 1.
static LAGS: [std::sync::atomic::AtomicUsize; 2] = [const { std::sync::atomic::AtomicUsize::new(0) }; 2];

/// After the title wrote `new` over `old`: by default the first list that
/// samples the texture may still show the whole previous generation (the
/// check at its submission finds the write; the next list uploads it,
/// `upload_from`'s documented frame of lag), never a mix of the two; the
/// next list shows `new`. With `VICTORY_PRELUDE_UPLOADS=1` the first list
/// must show `new`.
fn sample_new_generation(host: &crate::host::Host, this: This, format: u32, new: &[Vec<u8>], old: &[Vec<u8>], what: &str) -> Vec<Vec<u8>> {
    let srgb = format == 29;
    let first = upload_and_sample(host, this, format);
    if shows(&first, new, srgb) {
        LAGS[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        return first;
    }
    assert!(!super::prelude_uploads(), "{what}: with prelude uploads the first list after the write must show it");
    assert!(shows(&first, old, srgb), "{what}: the first list after the write shows neither generation whole (a mix, or neither)");
    LAGS[1].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let second = upload_and_sample(host, this, format);
    if srgb {
        same_srgb(&second, new, &format!("{what}, the next list"));
    } else {
        same(&second, new, &format!("{what}, the next list"));
    }
    second
}

fn lags() -> [usize; 2] {
    LAGS.each_ref().map(|n| n.load(std::sync::atomic::Ordering::Relaxed))
}

/// Cross-queue: textures filled by the upload-ahead copy queue, then
/// sampled on the graphics queue, three ways: the job landed before the
/// list (the list records nothing: the texture must already be there), the
/// list sent while the job is still on its way (the list waits for it or
/// takes it over), and a second generation after the job (the list
/// uploads it).
#[test]
#[ignore = "requires a hardware D3D12 adapter; run alone (process-wide counts)"]
fn textures_the_copy_queue_filled_are_sampled_exact_on_the_graphics_queue() {
    let host = crate::host::host().expect("hardware D3D12 host");
    let before = baseline();
    let wait = std::time::Duration::from_secs(20);
    let mut seed = 0x7f4a_7c15u32;
    let (mut landed, mut raced, mut declined) = (0, 0, 0);
    let mut probes: Vec<Probe> = Vec::new();
    for round in 0..12 {
        let this = crate::resource::test_texture(SIDE, SIDE, MIPS, 28, 9);
        let data = known(&mut seed);
        write_levels(this, &data);
        let what = format!("round {round}");
        match ahead::claim_for_test(this) {
            Some(Taken::New(job)) if round % 2 == 0 => {
                let (told, heard) = std::sync::mpsc::channel();
                job.then(move |ok| told.send(ok).unwrap());
                ahead::send(&job);
                assert_eq!(heard.recv_timeout(wait), Ok(true), "{what}: the copy queue copied it");
                assert!(ahead::there(this), "{what}: filled ahead");
                same(&upload_and_sample(host, this, 28), &data, &format!("{what}, landed on the copy queue, sampled"));
                landed += 1;
            }
            Some(Taken::New(job)) => {
                let (told, heard) = std::sync::mpsc::channel();
                job.then(move |ok| told.send(ok).unwrap());
                let id = this as usize;
                let sampled = std::thread::scope(|s| {
                    s.spawn(|| ahead::send(&job));
                    s.spawn(move || upload_and_sample(host, id as This, 28)).join().unwrap()
                });
                same(&sampled, &data, &format!("{what}, sampled while on the copy queue"));
                assert!(heard.recv_timeout(wait).is_ok(), "{what}: the job finished");
                raced += 1;
            }
            _ => {
                same(&upload_and_sample(host, this, 28), &data, &format!("{what}, not taken ahead"));
                declined += 1;
            }
        }
        let second = known(&mut seed);
        write_levels(this, &second);
        sample_new_generation(host, this, 28, &second, &data, &format!("{what} generation 2"));
        probes.push(probe(this));
        assert_eq!(crate::resource::release_test_texture(this), 0, "{what}: the title's last reference");
    }
    assert!(landed > 0 && raced > 0, "the copy queue took too few ({landed} landed, {raced} raced, {declined} declined): NOT TESTED");
    settle(&before, probes, "cross-queue sampling");
    eprintln!("cross-queue: {landed} filled on the copy queue then sampled, {raced} sampled while on it, {declined} not taken; every texel of every level exact; generation 2 exact after [first list, next list] {:?} (prelude uploads {})", lags(), super::prelude_uploads());
}

/// Fallback to resident: an upload ahead that fails (as a refused queue
/// fails it) or is turned down leaves the texture to the list, which
/// uploads it; sampled exact. A failed job must not count as there.
#[test]
#[ignore = "requires a hardware D3D12 adapter; run alone (process-wide counts)"]
fn an_upload_ahead_that_fails_falls_back_to_the_list_and_samples_exact() {
    let host = crate::host::host().expect("hardware D3D12 host");
    let before = baseline();
    let wait = std::time::Duration::from_secs(20);
    let mut seed = 0x2545_f491u32;
    let (mut failed, mut turned_down) = (0, 0);
    let mut probes: Vec<Probe> = Vec::new();
    for round in 0..8 {
        let this = crate::resource::test_texture(SIDE, SIDE, MIPS, 28, 9);
        let data = known(&mut seed);
        write_levels(this, &data);
        let what = format!("round {round}");
        if let Some(Taken::New(job)) = ahead::claim_for_test(this) {
            let (told, heard) = std::sync::mpsc::channel();
            job.then(move |ok| told.send(ok).unwrap());
            ahead::fail_for_test(job);
            assert_eq!(heard.recv_timeout(wait), Ok(false), "{what}: the job failed");
            assert!(!ahead::there(this), "{what}: a failed job is not there");
            // Now the list's: a second asking is turned down.
            assert!(ahead::claim_for_test(this).is_none(), "{what}: asked again after failing");
            same(&upload_and_sample(host, this, 28), &data, &format!("{what}, after a failed upload ahead"));
            failed += 1;
        } else {
            same(&upload_and_sample(host, this, 28), &data, &format!("{what}, turned down"));
        }
        // The texture is resident now: a later asking is turned down too,
        // and a new generation still arrives by the list.
        assert!(ahead::claim_for_test(this).is_none(), "{what}: asked again once resident");
        turned_down += 1;
        let second = known(&mut seed);
        write_levels(this, &second);
        sample_new_generation(host, this, 28, &second, &data, &format!("{what} generation 2"));
        probes.push(probe(this));
        assert_eq!(crate::resource::release_test_texture(this), 0, "{what}: the title's last reference");
    }
    assert!(failed > 0, "no upload ahead was taken to fail: NOT TESTED");
    settle(&before, probes, "fallback to resident");
    eprintln!("fallback to resident: {failed} failed uploads ahead and {turned_down} turned-down askings fell back to the list; every texel of every level sampled exact; generation 2 exact after [first list, next list] {:?}", lags());
}

/// Aliasing: a UNORM and an sRGB texture over one title memory, each with
/// its own host copy, sampled through their own formats in two
/// generations: the UNORM view gives the stored bytes, the sRGB view their
/// decode (and the decode must move values, or the view did not decode).
#[test]
#[ignore = "requires a hardware D3D12 adapter; run alone (process-wide counts)"]
fn two_formats_over_one_title_memory_sample_as_their_own_formats() {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree};
    let host = crate::host::host().expect("hardware D3D12 host");
    let before = baseline();
    let unorm = [3u32, 0, 0, 0, SIDE, 0, SIDE, (u32::from(MIPS) << 16) | 1, 28, 1, 0, 0x109, 0, 0];
    let mut srgb = unorm;
    srgb[8] = 29;
    let whole = crate::resource::placed_bytes(&unorm).expect("a placed size") as usize;
    let mut seed = 0x6a09_e667u32;
    let mut moved = 0;
    let mut probes: Vec<Probe> = Vec::new();
    for region in 0..4 {
        // SAFETY: a plain allocation, freed below once no texture is over it.
        let at = unsafe { VirtualAlloc(std::ptr::null(), whole, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
        assert!(!at.is_null());
        let views = [unorm, srgb].map(|d| {
            let v = crate::resource::texture_at(at as u64, &d).expect("a placed texture");
            crate::resource::want_level(v, 0);
            v
        });
        assert_ne!(views[0], views[1], "two resources over one memory");
        let mut old: Option<Vec<Vec<u8>>> = None;
        for generation in 0..2 {
            let data = known(&mut seed);
            write_levels(views[0], &data);
            let what = format!("region {region} generation {generation}");
            // The sRGB view first in odd regions: no order is assumed.
            let order = if region % 2 == 0 { [0, 1] } else { [1, 0] };
            for v in order {
                let sampled = match &old {
                    Some(old) => sample_new_generation(host, views[v], [28, 29][v], &data, old, &format!("{what}, view {v}")),
                    None => upload_and_sample(host, views[v], [28, 29][v]),
                };
                if v == 0 {
                    same(&sampled, &data, &format!("{what}, UNORM view"));
                } else {
                    moved += same_srgb(&sampled, &data, &format!("{what}, sRGB view"));
                }
            }
            // Byte-exact copies too: one memory, two host copies, same bytes.
            same(&upload_and_read(host, views[1]), &data, &format!("{what}, sRGB host copy bytes"));
            old = Some(data);
        }
        for v in views {
            probes.push(probe(v));
            assert_eq!(crate::resource::release_test_view(v), 0, "region {region}: the title's last reference");
        }
        // SAFETY: no texture is over it any more.
        unsafe { VirtualFree(at, 0, MEM_RELEASE) };
    }
    assert!(moved > 0, "the sRGB view never decoded");
    settle(&before, probes, "aliasing");
    eprintln!("aliasing: 4 title memories, UNORM and sRGB textures over each, 2 generations; UNORM samples exact, sRGB samples the decode ({moved} colour values moved), host copy bytes exact; later generations after [first list, next list] {:?}", lags());
}

/// TEXTURE.NUKE P0.3, MSAA: a multisampled title texture's memory has no
/// layout either engine addresses (no sample pattern), and D3D12 copies no
/// buffer into a multisampled texture. Sampled by a list, it must make no
/// staging buffer, record no copy (no detile refused at submission) and
/// leave the device alive; its host copy keeps what the host renders.
#[test]
#[ignore = "requires a hardware D3D12 adapter; run alone (process-wide counts)"]
fn a_multisampled_title_texture_is_never_staged_or_copied_from_title_memory() {
    use std::sync::atomic::Ordering::Relaxed;
    let host = crate::host::host().expect("hardware D3D12 host");
    let before = baseline();
    let failed = super::DETILE_FAILED.load(Relaxed);
    let mut probes: Vec<Probe> = Vec::new();
    let mut with_copy = 0;
    // R8G8B8A8_UNORM render targets, 4 samples: SW_64KB_S and SW_64KB_D.
    for (round, swizzle) in [9u32, 10, 9, 10].into_iter().enumerate() {
        let this = crate::resource::test_texture_with(256, 128, 1, 28, swizzle, 4, 1);
        let mut seed = 0x0bad_5eedu32 ^ round as u32;
        // Title bytes in its memory (what a CPU write would leave there).
        if let Some((memory, desc)) = crate::resource::texture_memory(this) {
            let size = crate::resource::texture_layout(&desc).map_or(0, |t| t.planes[0].layout.size as usize);
            // SAFETY: the texture's own title memory, `size` bytes.
            let bytes = unsafe { std::slice::from_raw_parts_mut(memory.cast_mut(), size) };
            for b in bytes.iter_mut() {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                *b = seed as u8;
            }
        }
        let has_copy = crate::resource::host_copy(this).is_some();
        with_copy += usize::from(has_copy);
        for _ in 0..2 {
            let list = host.new_list().expect("a host list");
            upload_from(&list, this, 0);
            list.close();
            host.execute_sync_internal(&list);
        }
        // SAFETY: a plain query.
        assert!(unsafe { host.device.GetDeviceRemovedReason() }.is_ok(), "round {round}: the device was removed");
        assert!(super::owner::find(this as usize).is_none(), "round {round}: a multisampled texture got a staging buffer");
        if has_copy {
            probes.push(probe(this));
        }
        assert_eq!(crate::resource::release_test_texture(this), 0, "round {round}: the title's last reference");
    }
    assert_eq!(super::DETILE_FAILED.load(Relaxed), failed, "a detile was refused at submission");
    assert!(with_copy > 0, "no multisampled host copy was made: NOT TESTED");
    settle(&before, probes, "multisampled title textures");
    eprintln!("MSAA: {with_copy} multisampled title textures with host copies sampled by 2 lists each: no staging, no copy, no detile refused, device alive");
}