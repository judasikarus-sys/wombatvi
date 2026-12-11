// SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code)
//! RT.A3.F/A5: bindings to the Fortran guest texture layout engine
//! (`native/texture_layout`, in `wombatvi_descriptor_live.dll`) and its
//! differential tests against `wombatvi_formats::texture::Layout`, the
//! verified addrlib port it reproduces. Production reaches the engine
//! through the registry's plans (`registry::plan`, RT.A3.C).

use super::registry::{CONFLICT, MATCHED, OUTSIDE, WtlCopy, WtlDesc};
use wombatvi_formats::texture::{Desc, Dimension, Error, Layout, Swizzle};

use super::wtl::{CAPACITY, INVALID, OK, UNSUPPORTED, WtlLayout};

#[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
unsafe extern "C" {
    fn wombatvi_wtl_available_v1() -> i32;
    fn wombatvi_wtl_layout_v1(desc: *const WtlDesc, layout: *mut WtlLayout) -> i32;
    fn wombatvi_wtl_layout_batch_v1(n: i32, desc: *const WtlDesc, layout: *mut WtlLayout, status: *mut i32) -> i32;
    fn wombatvi_wtl_offset_v1(layout: *const WtlLayout, mip: i32, x: i32, y: i32, z: i32, at: *mut i64) -> i32;
    fn wombatvi_wtl_bytes_from_v1(layout: *const WtlLayout, first: i32) -> i64;
    #[allow(clippy::too_many_arguments)]
    fn wombatvi_wtl_detile_v1(
        layout: *const WtlLayout,
        mip: i32,
        slice: i32,
        src: *const u8,
        src_len: i64,
        dst: *mut u8,
        dst_len: i64,
        row_pitch: i64,
        depth_pitch: i64,
    ) -> i32;
    fn wombatvi_wtl_plan_v1(
        target: *const WtlLayout,
        target_start: i64,
        view: *const WtlLayout,
        view_start: i64,
        out: *mut WtlCopy,
        capacity: i32,
        count: *mut i32,
    ) -> i32;
}

fn wtl_desc(d: &Desc) -> WtlDesc {
    WtlDesc::of(d)
}

fn layout(d: &Desc) -> Result<WtlLayout, i32> {
    let mut l = WtlLayout::default();
    // SAFETY: a borrowed description and an out value of ours.
    match unsafe { wombatvi_wtl_layout_v1(&wtl_desc(d), &mut l) } {
        OK => Ok(l),
        rc => Err(rc),
    }
}

fn offset(l: &WtlLayout, mip: u32, x: u32, y: u32, z: u32) -> Result<u64, i32> {
    let mut at = 0i64;
    // SAFETY: a borrowed layout and an out value of ours.
    match unsafe { wombatvi_wtl_offset_v1(l, mip as i32, x as i32, y as i32, z as i32, &mut at) } {
        OK => Ok(at as u64),
        rc => Err(rc),
    }
}

fn plan(target: &WtlLayout, target_start: u64, view: &WtlLayout, view_start: u64) -> (i32, Vec<WtlCopy>) {
    let mut count = 0;
    // SAFETY: borrowed layouts; capacity 0 writes nothing to `out`.
    let rc = unsafe { wombatvi_wtl_plan_v1(target, target_start as i64, view, view_start as i64, std::ptr::null_mut(), 0, &mut count) };
    assert!(rc == CAPACITY || count == 0, "rc {rc} count {count}");
    let mut out = vec![WtlCopy::default(); count as usize];
    // SAFETY: `out` holds `count` entries.
    let rc = unsafe { wombatvi_wtl_plan_v1(target, target_start as i64, view, view_start as i64, out.as_mut_ptr(), count, &mut count) };
    (rc, out)
}

/// A small deterministic generator (no test dependency needed).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u32) -> u32 {
        (self.next() % u64::from(n)) as u32
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u32) as usize]
    }
}

fn random_desc(r: &mut Rng, small: bool) -> Desc {
    let extent = |r: &mut Rng| match r.below(16) {
        0 => r.pick(&[0, 16384, 16385, 1 << 20]),
        _ if small => 1 + r.below(70),
        1..=3 => 1 + r.below(16384),
        _ => 1 + r.below(300),
    };
    Desc {
        dimension: r.pick(&[Dimension::Tex1d, Dimension::Tex2d, Dimension::Tex2d, Dimension::Tex3d]),
        width: extent(r),
        height: if r.below(4) == 0 { 1 } else { extent(r) },
        depth: if r.below(3) == 0 { 1 } else if small { 1 + r.below(5) } else { extent(r) },
        mips: if r.below(20) == 0 { r.pick(&[0, 17]) } else { 1 + r.below(16) },
        element_bytes: r.pick(&[1, 2, 4, 8, 16, 1, 2, 4, 8, 16, 0, 3, 32]),
        block: r.pick(&[1, 1, 4, 2]),
        samples: if r.below(5) == 0 { r.pick(&[2, 4, 8, 3, 16]) } else { 1 },
        swizzle: Swizzle(if r.below(10) == 0 { r.below(32) } else { r.pick(&[0, 1, 2, 5, 6, 9, 10, 17, 18, 21, 22, 23, 24, 25, 26, 27]) }),
    }
}

/// Every field of the layout, mip records and element addresses equal.
fn assert_same(d: &Desc, rust: &Layout, ours: &WtlLayout, addresses: bool) {
    let what = format!("{d:?}");
    assert_eq!(ours.block, rust.block, "{what}");
    assert_eq!(ours.thick != 0, rust.thick, "{what}");
    assert_eq!((ours.slices, ours.slice_size, ours.size, ours.alignment), (rust.slices, rust.slice_size, rust.size, rust.alignment), "{what}");
    assert_eq!((ours.first_tail_mip, ours.mips as usize), (rust.first_tail_mip, rust.mips.len()), "{what}");
    assert_eq!(ours.pattern != -1, rust.addressable(), "{what}");
    for (i, m) in rust.mips.iter().enumerate() {
        let o = ours.mip[i];
        let tail = m.tail.map_or((0, 0, 0, 0), |t| (1, t.offset, t.x, t.y));
        assert_eq!(
            (o.width, o.height, o.depth, o.pitch, o.rows, o.depth_pitch, o.offset, (o.in_tail, o.tail_offset, o.tail_x, o.tail_y)),
            (m.width, m.height, m.depth, m.pitch, m.rows, m.depth_pitch, m.offset, tail),
            "{what} mip {i}"
        );
    }
    for first in 0..=d.mips {
        // SAFETY: a borrowed layout.
        assert_eq!(unsafe { wombatvi_wtl_bytes_from_v1(ours, first as i32) } as u64, rust.bytes_from(first), "{what} from {first}");
    }
    if !addresses {
        return;
    }
    for (mip, m) in (0..).zip(&rust.mips) {
        let slices = if d.dimension == Dimension::Tex3d { m.depth } else { rust.slices };
        for z in 0..slices {
            for y in 0..m.height {
                for x in 0..m.width {
                    let expect = rust.offset(mip, x, y, z).map_err(|e| match e {
                        Error::Invalid => INVALID,
                        _ => UNSUPPORTED,
                    });
                    assert_eq!(offset(ours, mip, x, y, z), expect, "{what} mip {mip} ({x},{y},{z})");
                }
            }
        }
        // Outside the mip.
        assert_eq!(offset(ours, mip, m.width, 0, 0), Err(INVALID), "{what}");
    }
}

/// Whether the DLL holds the engine; the parity tests below skip (and say so)
/// without it, while [the_engine_is_built] fails, as a DLL built with
/// `WOMBATVI_FORTRAN_LAYOUT=OFF` is a choice that must not pass unnoticed.
fn built(test: &str) -> bool {
    // SAFETY: no arguments.
    let built = unsafe { wombatvi_wtl_available_v1() } == 1;
    if !built {
        eprintln!("{test}: no layout engine in the DLL (WOMBATVI_FORTRAN_LAYOUT=OFF); not run");
    }
    built
}

#[test]
fn the_engine_is_built() {
    // SAFETY: no arguments.
    assert_eq!(unsafe { wombatvi_wtl_available_v1() }, 1, "rebuild wombatvi_descriptor_live with WOMBATVI_FORTRAN_LAYOUT=ON");
}

fn fortran_detile(l: &WtlLayout, mip: u32, slice: u32, src: &[u8], dst: &mut [u8], row: usize, depth: usize) -> i32 {
    // SAFETY: borrowed buffers with their lengths.
    unsafe {
        wombatvi_wtl_detile_v1(l, mip as i32, slice as i32, src.as_ptr(), src.len() as i64, dst.as_mut_ptr(), dst.len() as i64, row as i64, depth as i64)
    }
}

/// The production check (`wtl::detile_check`) as a status code.
fn native_check(l: &WtlLayout, src: usize, mip: u32, slice: u32, dst: usize, row: usize, depth: usize) -> i32 {
    match super::wtl::detile_check(l, src, mip, slice, dst, row, depth) {
        Ok(()) => OK,
        Err(Error::Invalid) => INVALID,
        Err(Error::Unsupported) => UNSUPPORTED,
        Err(Error::TooSmall) => CAPACITY,
    }
}

fn rust_detile(l: &Layout, mip: u32, slice: u32, src: &[u8], dst: &mut [u8], row: usize, depth: usize) -> i32 {
    match l.detile(src, mip, slice, dst, row, depth) {
        Ok(()) => OK,
        Err(Error::Invalid) => INVALID,
        Err(Error::Unsupported) => UNSUPPORTED,
        Err(Error::TooSmall) => CAPACITY,
    }
}

/// Distinct bytes for every position (a wrong source offset shows).
fn pattern(len: usize, seed: u64) -> Vec<u8> {
    let mut r = Rng(seed | 1);
    (0..len).map(|_| (r.next() >> 24) as u8).collect()
}

/// TEXTURE.NUKE P0.2: the Fortran detile copies exactly what the Rust walk
/// copies, for every mip and slice of random layouts (every mode, small and
/// odd extents, tails, arrays, 3D, padded rows and depth slices, a nonzero
/// destination offset), leaves row padding and guard bytes alone, and
/// accepts and refuses the same calls (bad mip/slice, short buffers and
/// pitches, MSAA/XOR without addressing).
#[test]
fn fortran_detile_equals_the_rust_walk() {
    if !built("fortran_detile_equals_the_rust_walk") {
        return;
    }
    const GUARD: usize = 64;
    const OFFSET: usize = 24;
    let mut r = Rng(0x5eed_7e57_d371_1e00);
    let (mut copied, mut refused, mut bytes) = (0usize, 0usize, 0usize);
    for i in 0..6_000 {
        let d = random_desc(&mut r, i % 3 != 0);
        let (Ok(rust), Ok(ours)) = (Layout::new(&d), layout(&d)) else {
            continue;
        };
        if rust.size > 1 << 20 {
            continue;
        }
        let src = pattern(rust.size as usize + GUARD, i);
        let slices = if d.dimension == Dimension::Tex3d { 1 } else { rust.slices };
        for (mip, m) in (0..).zip(&rust.mips) {
            let n = d.element_bytes as usize;
            let row = m.width as usize * n + 4 * r.below(3) as usize;
            let slice_bytes = (m.height as usize - 1) * row + m.width as usize * n;
            let depth = slice_bytes + 8 * r.below(2) as usize;
            let need = (m.depth as usize - 1) * depth + slice_bytes;
            for slice in 0..slices {
                let mut a = vec![0xa5u8; OFFSET + need + GUARD];
                let mut b = a.clone();
                let ra = rust_detile(&rust, mip, slice, &src, &mut a[OFFSET..OFFSET + need], row, depth);
                let rb = fortran_detile(&ours, mip, slice, &src, &mut b[OFFSET..OFFSET + need], row, depth);
                assert_eq!(rb, ra, "{d:?} mip {mip} slice {slice}");
                assert!(a == b, "{d:?} mip {mip} slice {slice}: bytes differ");
                // TEXTURE.NUKE P0.4: the check before any write refuses
                // exactly what the Fortran path refuses.
                assert_eq!(
                    rust.detile_check(src.len(), mip, slice, need, row, depth).is_ok(),
                    rb == OK,
                    "{d:?} mip {mip} slice {slice}: detile_check"
                );
                // P0.3: the native check production runs gives the detile's
                // own code (every refusal is made before a write).
                assert_eq!(
                    native_check(&ours, src.len(), mip, slice, need, row, depth),
                    rb,
                    "{d:?} mip {mip} slice {slice}: wtl::detile_check"
                );
                if ra == OK {
                    copied += 1;
                    bytes += need;
                } else {
                    refused += 1;
                }
            }
            // Refusals: a short source, a short destination, a short row
            // pitch, a slice and a mip outside the texture.
            let tiled = rust.bytes_from(mip) as usize;
            let mut dst = vec![0u8; need];
            if tiled > 0 {
                let short = &src[..tiled - 1];
                assert_eq!(
                    fortran_detile(&ours, mip, 0, short, &mut dst, row, depth),
                    rust_detile(&rust, mip, 0, short, &mut dst, row, depth),
                    "{d:?} short source"
                );
                assert!(rust.detile_check(short.len(), mip, 0, need, row, depth).is_err(), "{d:?} short source checked");
                assert_eq!(
                    native_check(&ours, short.len(), mip, 0, need, row, depth),
                    fortran_detile(&ours, mip, 0, short, &mut dst, row, depth),
                    "{d:?} short source, native check"
                );
            }
            let short = &mut vec![0u8; need - 1][..];
            assert_eq!(
                fortran_detile(&ours, mip, 0, &src, short, row, depth),
                rust_detile(&rust, mip, 0, &src, short, row, depth),
                "{d:?} short destination"
            );
            if m.width as usize * n > 0 {
                let thin = m.width as usize * n - 1;
                assert_eq!(
                    fortran_detile(&ours, mip, 0, &src, &mut dst, thin, depth),
                    rust_detile(&rust, mip, 0, &src, &mut dst, thin, depth),
                    "{d:?} short row pitch"
                );
            }
            assert_eq!(
                fortran_detile(&ours, mip, slices, &src, &mut dst, row, depth),
                rust_detile(&rust, mip, slices, &src, &mut dst, row, depth),
                "{d:?} slice outside"
            );
        }
        let mut dst = vec![0u8; 16];
        let past = rust.mips.len() as u32;
        assert_eq!(fortran_detile(&ours, past, 0, &src, &mut dst, 4, 4), INVALID, "{d:?} mip outside");
    }
    eprintln!("detile parity: {copied} subresources copied ({bytes} bytes), {refused} refused alike");
    assert!(copied > 2_000, "copied {copied}");
}

/// TEXTURE.NUKE P0.3: for random guest textures (formats incl. BC, odd and
/// small extents, arrays, cubes, volumes, partial mip chains, host copies
/// that begin at a later guest level as `resource::base_level` makes them),
/// D3D12's own footprints (`GetCopyableFootprints`, the independent host
/// reference) hold every guest subresource by the Fortran check, and a host
/// format with other elements (a stand-in) is caught. No device: skipped.
#[cfg(windows)]
#[test]
fn d3d12_footprints_hold_the_guest_subresources() {
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: plain creation with an out pointer of ours.
    if unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut device) }.is_err() {
        eprintln!("d3d12_footprints_hold_the_guest_subresources: no D3D12 device; SKIPPED");
        return;
    }
    let device = device.unwrap();
    // DXGI format, bytes per element, block.
    const FORMATS: [(i32, u32, u32); 10] =
        [(28, 4, 1), (30, 4, 1), (10, 8, 1), (2, 16, 1), (61, 1, 1), (49, 2, 1), (71, 8, 4), (77, 16, 4), (98, 16, 4), (80, 8, 4)];
    let mut r = Rng(0x0b0a_7e5f_f007);
    let (mut checked, mut subresources, mut stand_ins) = (0, 0usize, 0);
    for _ in 0..4_000 {
        let (format, element_bytes, block) = r.pick(&FORMATS);
        let volume = r.below(5) == 0;
        let side = |r: &mut Rng| match r.below(8) {
            0 | 1 => 1 + r.below(8),
            2 if !volume => r.pick(&[2048, 4095, 4096, 8191, 16384]),
            _ => 1 + r.below(300),
        };
        let (mut width, mut height) = (side(&mut r), side(&mut r));
        if block == 4 {
            // D3D12 wants whole blocks at level 0.
            width = width.next_multiple_of(4);
            height = height.next_multiple_of(4);
        }
        let layers = if volume { 1 + r.below(9) } else { r.pick(&[1, 1, 2, 3, 6, 12]) };
        let full = 32 - width.max(height).max(if volume { layers } else { 1 }).leading_zeros();
        let mips = 1 + r.below(full);
        let swizzle = Swizzle(r.pick(&[0, 1, 2, 5, 6, 9, 10]));
        let d = Desc {
            dimension: if volume { Dimension::Tex3d } else { Dimension::Tex2d },
            width,
            height,
            depth: layers,
            mips,
            element_bytes,
            block,
            samples: 1,
            swizzle,
        };
        let Ok(guest) = layout(&d) else { continue };
        // A host copy from a later guest level (2D, one layer, whole blocks).
        let mut base = 0;
        if !volume && layers == 1 && mips > 1 && r.below(3) == 0 {
            base = r.below(mips);
            while base > 0 && ((width >> base) % block != 0 || (height >> base) % block != 0 || width >> base == 0 || height >> base == 0) {
                base -= 1;
            }
        }
        let host = D3D12_RESOURCE_DESC {
            Dimension: if volume { D3D12_RESOURCE_DIMENSION_TEXTURE3D } else { D3D12_RESOURCE_DIMENSION_TEXTURE2D },
            Width: u64::from((width >> base).max(1)),
            Height: (height >> base).max(1),
            DepthOrArraySize: layers as u16,
            MipLevels: (mips - base) as u16,
            Format: DXGI_FORMAT(format),
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        let count = (mips - base) * if volume { 1 } else { layers };
        let mut footprints = vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); count as usize];
        let mut rows = vec![0u32; count as usize];
        let mut total = 0u64;
        // SAFETY: outputs for `count` subresources.
        unsafe { device.GetCopyableFootprints(&host, 0, count, 0, Some(footprints.as_mut_ptr()), Some(rows.as_mut_ptr()), None, Some(&mut total)) };
        assert_eq!(
            super::wtl::upload_check(&guest, base, mips - base, &footprints, &rows, total),
            None,
            "{d:?} base {base}: {host:?}"
        );
        checked += 1;
        subresources += count as usize;
        // Negative control: the same footprints said to be of a format with
        // other elements (R16G16B16A16 for 4-byte ones, else RGBA8).
        let other = if element_bytes == 8 && block == 1 { 28 } else { 10 };
        footprints[0].Footprint.Format = DXGI_FORMAT(other);
        assert_eq!(super::wtl::upload_check(&guest, base, mips - base, &footprints, &rows, total).map(|m| m.1), Some(8), "{d:?}");
        stand_ins += 1;
    }
    eprintln!("footprints: {checked} textures, {subresources} subresources held; {stand_ins} stand-in formats caught");
    assert!(checked > 2_000, "checked {checked}");
}

/// The Fortran detile's fallback for rows of more runs than its table
/// holds (16384-wide textures of small elements), in every tiled mode.
#[test]
fn fortran_detile_equals_the_rust_walk_for_wide_rows() {
    if !built("fortran_detile_equals_the_rust_walk_for_wide_rows") {
        return;
    }
    let mut checked = 0;
    for swizzle in [1, 2, 5, 6, 9, 10, 17, 18, 21, 22, 23, 24, 25, 26, 27] {
        for (element_bytes, block) in [(1, 1), (4, 1), (8, 4)] {
            let d = Desc {
                dimension: Dimension::Tex2d,
                width: 16384,
                height: 6,
                depth: 1,
                mips: 2,
                element_bytes,
                block,
                samples: 1,
                swizzle: Swizzle(swizzle),
            };
            let (Ok(rust), Ok(ours)) = (Layout::new(&d), layout(&d)) else {
                continue;
            };
            let src = pattern(rust.size as usize, u64::from(swizzle) << 8 | u64::from(element_bytes));
            for (mip, m) in (0..).zip(&rust.mips) {
                let row = m.width as usize * element_bytes as usize + 4;
                let need = (m.height as usize - 1) * row + m.width as usize * element_bytes as usize;
                let (mut a, mut b) = (vec![0x5au8; need], vec![0x5au8; need]);
                let ra = rust_detile(&rust, mip, 0, &src, &mut a, row, need);
                assert_eq!(fortran_detile(&ours, mip, 0, &src, &mut b, row, need), ra, "{d:?} mip {mip}");
                assert!(a == b, "{d:?} mip {mip}: bytes differ");
                checked += usize::from(ra == OK);
            }
        }
    }
    assert!(checked > 20, "checked {checked}");
}

/// TEXTURE.NUKE P0.2 benchmark: mip 0 of common texture shapes, Rust walk
/// vs Fortran detile, median of 9 timed rounds after a warm-up, GB/s of
/// linear output. Run with --release --ignored --nocapture.
#[test]
#[ignore = "benchmark"]
fn detile_throughput() {
    if !built("detile_throughput") {
        return;
    }
    let shapes = [("RGBA8 2048^2", 2048, 4, 1), ("R8 2048^2", 2048, 1, 1), ("BC1 4096^2", 4096, 8, 4), ("BC3 4096^2", 4096, 16, 4), ("RGBA16F 1024^2", 1024, 8, 1)];
    for (name, size, element_bytes, block) in shapes {
        for swizzle in [9, 10, 25, 26, 27] {
            let d = Desc {
                dimension: Dimension::Tex2d,
                width: size,
                height: size,
                depth: 1,
                mips: 1,
                element_bytes,
                block,
                samples: 1,
                swizzle: Swizzle(swizzle),
            };
            let (Ok(rust), Ok(ours)) = (Layout::new(&d), layout(&d)) else {
                continue;
            };
            if !rust.addressable() {
                continue;
            }
            let m = rust.mips[0];
            let row = m.width as usize * element_bytes as usize;
            let need = m.height as usize * row;
            let src = pattern(rust.size as usize, 7);
            let mut dst = vec![0u8; need];
            let mut time = |f: &mut dyn FnMut(&mut [u8]) -> i32| {
                assert_eq!(f(&mut dst), OK);
                let mut samples: Vec<f64> = (0..9)
                    .map(|_| {
                        let t = std::time::Instant::now();
                        for _ in 0..5 {
                            f(&mut dst);
                        }
                        t.elapsed().as_secs_f64() / 5.0
                    })
                    .collect();
                samples.sort_by(f64::total_cmp);
                need as f64 / samples[4] / 1e9
            };
            let rust_gbs = time(&mut |dst| rust_detile(&rust, 0, 0, &src, dst, row, need));
            let fortran_gbs = time(&mut |dst| fortran_detile(&ours, 0, 0, &src, dst, row, need));
            // P0.8: the opt-in hybrid plan executor (C++/AVX2 on Rust-made
            // runs, `VICTORY_NATIVE_DETILE`) on the same inputs, before any
            // decision to retire it. Byte-checked against Fortran first.
            #[cfg(feature = "hybrid-preload")]
            let plan_gbs = rust.detile_plan(0, 0, row).map(|plan| {
                let mut want = vec![0u8; need];
                fortran_detile(&ours, 0, 0, &src, &mut want, row, need);
                let mut got = vec![0u8; need];
                assert!(plan.execute(&src, &mut got), "{name} mode {swizzle}: plan refused");
                assert!(got == want, "{name} mode {swizzle}: plan bytes differ from Fortran");
                time(&mut |dst| if plan.execute(&src, dst) { OK } else { INVALID })
            });
            #[cfg(not(feature = "hybrid-preload"))]
            let plan_gbs: Option<f64> = None;
            let plan = plan_gbs.map_or("n/a".to_string(), |g| format!("{g:.2} GB/s"));
            eprintln!("{name} mode {swizzle}: rust {rust_gbs:.2} GB/s, fortran {fortran_gbs:.2} GB/s, hybrid plan {plan}");
        }
    }
}

/// RT.A5: the Fortran layouts equal the Rust ones for random descriptions,
/// valid and not (huge extents, odd element sizes, MSAA, every mode).
#[test]
fn layouts_equal_the_rust_layout_for_random_descriptions() {
    if !built("layouts_equal_the_rust_layout_for_random_descriptions") {
        return;
    }
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    let (mut valid, mut addressed) = (0, 0);
    for i in 0..60_000 {
        let d = random_desc(&mut r, i % 4 == 0);
        let (rust, ours) = (Layout::new(&d), layout(&d));
        match (&rust, &ours) {
            (Err(_), Err(rc)) => assert_eq!(*rc, INVALID, "{d:?}"),
            (Ok(rust), Ok(ours)) => {
                valid += 1;
                let small = rust.size <= 1 << 18;
                addressed += usize::from(small && rust.addressable());
                assert_same(&d, rust, ours, small);
            }
            _ => panic!("{d:?}: rust {:?}, fortran {:?}", rust.as_ref().err(), ours.as_ref().err()),
        }
    }
    assert!(valid > 15_000 && addressed > 2_000, "valid {valid}, addressed {addressed}");
}

#[test]
fn batched_layouts_equal_single_ones() {
    if !built("batched_layouts_equal_single_ones") {
        return;
    }
    let mut r = Rng(42);
    let descs: Vec<Desc> = (0..512).map(|_| random_desc(&mut r, false)).collect();
    let raw: Vec<WtlDesc> = descs.iter().map(wtl_desc).collect();
    let mut out = vec![WtlLayout::default(); raw.len()];
    let mut status = vec![0i32; raw.len()];
    // SAFETY: three arrays of `raw.len()` entries.
    let valid = unsafe { wombatvi_wtl_layout_batch_v1(raw.len() as i32, raw.as_ptr(), out.as_mut_ptr(), status.as_mut_ptr()) };
    assert_eq!(valid as usize, status.iter().filter(|&&s| s == OK).count());
    for (i, d) in descs.iter().enumerate() {
        match layout(d) {
            Ok(one) => {
                assert_eq!(status[i], OK);
                assert_eq!((one.size, one.mip), (out[i].size, out[i].mip));
            }
            Err(rc) => assert_eq!(status[i], rc),
        }
    }
}

/// RT.A5: alias plans against an independent brute-force model built on
/// the Rust layout's element addresses. MATCHED: the view subresource reads
/// exactly the target subresource's elements; OUTSIDE: no target element;
/// and every view subresource the model finds identical to a target one
/// is MATCHED, so the plan misses no exact copy (also across swizzle
/// modes, which coincide on small regions; counted).
#[test]
fn alias_plans_match_a_brute_force_model() {
    if !built("alias_plans_match_a_brute_force_model") {
        return;
    }
    use std::collections::HashSet;
    let mut r = Rng(0xdead_beef_1234_5678);
    let (mut pairs, mut matched, mut conflicts, mut cross_mode) = (0, 0, 0, 0);
    while pairs < 700 {
        let swizzle = Swizzle(r.pick(&[0, 1, 2, 5, 6, 9, 10]));
        let (element_bytes, block) = (r.pick(&[1, 2, 4, 8, 16]), r.pick(&[1, 4]));
        let (w, h, depth) = (1 + r.below(48), 1 + r.below(48), 1 + r.below(4));
        let target = Desc { dimension: Dimension::Tex2d, width: w, height: h, depth, mips: 1 + r.below(7), element_bytes, block, samples: 1, swizzle };
        let shift = r.below(3);
        let view = Desc {
            width: (w >> shift).max(1),
            height: (h >> shift).max(1),
            depth: 1 + r.below(depth),
            mips: 1 + r.below(5),
            // Sometimes another mode over the same bytes.
            swizzle: if r.below(6) == 0 { Swizzle(r.pick(&[0, 1, 2, 5, 6, 9, 10])) } else { swizzle },
            ..target
        };
        let (Ok(rt), Ok(rv)) = (Layout::new(&target), Layout::new(&view)) else { continue };
        let (t, v) = (layout(&target).unwrap(), layout(&view).unwrap());
        let ts = 0x40000u64;
        let vs = ts + if r.below(3) == 0 { u64::from(r.below(depth)) * rt.slice_size } else { u64::from(r.below(4)) * rt.alignment };
        let (rc, entries) = plan(&t, ts, &v, vs);
        assert!(rc >= 0, "{target:?} {view:?}: {rc}");
        pairs += 1;
        let elements = |l: &Layout, start: u64, mip: u32, z: u32| -> Vec<u64> {
            let m = l.mips[mip as usize];
            (0..m.height).flat_map(|y| (0..m.width).map(move |x| (x, y))).map(|(x, y)| start + l.offset(mip, x, y, z).unwrap()).collect()
        };
        let mut target_elements = HashSet::new();
        let mut target_subs = vec![];
        for z in 0..rt.slices {
            for mip in 0..target.mips {
                let e = elements(&rt, ts, mip, z);
                target_elements.extend(e.iter().copied());
                target_subs.push((mip + z * target.mips, rt.mips[mip as usize], e));
            }
        }
        assert_eq!(entries.len() as u32, view.mips * rv.slices);
        for e in &entries {
            let (mip, z) = (e.view_subresource % view.mips, e.view_subresource / view.mips);
            let vm = rv.mips[mip as usize];
            let ve = elements(&rv, vs, mip, z);
            let identical = |s: &&(u32, wombatvi_formats::texture::Mip, Vec<u64>)| (s.1.width, s.1.height) == (vm.width, vm.height) && s.2 == ve;
            let exact: Vec<u32> = target_subs.iter().filter(identical).map(|s| s.0).collect();
            let what = format!("{target:?} at {ts:#x}, {view:?} at {vs:#x}, view sub {}", e.view_subresource);
            match e.status {
                MATCHED => {
                    matched += 1;
                    cross_mode += usize::from(view.swizzle != target.swizzle);
                    assert!(exact.contains(&(e.target_subresource as u32)), "{what}: matched {} not identical", e.target_subresource);
                }
                OUTSIDE => {
                    assert!(ve.iter().all(|a| !target_elements.contains(a)), "{what}: outside but overlaps");
                    assert!(exact.is_empty(), "{what}");
                }
                CONFLICT => {
                    conflicts += 1;
                    assert!(exact.is_empty(), "{what}: conflict but identical to {exact:?}");
                }
                s => panic!("{what}: status {s}"),
            }
        }
    }
    println!("pairs {pairs}, matched {matched}, conflicts {conflicts} (across modes {cross_mode})");
    assert!(matched > 400 && conflicts > 50, "matched {matched}, conflicts {conflicts}");
}

/// Layout and plan cost, Rust against Fortran (`cargo test --release ...
/// -- --ignored layout_engine_cost --nocapture`). Synthetic: not gameplay.
#[test]
#[ignore = "benchmark"]
fn layout_engine_cost() {
    use std::hint::black_box;
    use std::time::Instant;
    let mut r = Rng(7);
    let descs: Vec<Desc> = (0..4096).map(|_| random_desc(&mut r, false)).filter(|d| Layout::new(d).is_ok()).collect();
    let raw: Vec<WtlDesc> = descs.iter().map(wtl_desc).collect();
    let rounds = 50;
    let time = |name: &str, f: &mut dyn FnMut()| {
        f();
        let start = Instant::now();
        for _ in 0..rounds {
            f();
        }
        let ns = start.elapsed().as_nanos() as f64 / (rounds * descs.len()) as f64;
        println!("{name}: {ns:.0} ns per layout");
    };
    time("rust Layout::new", &mut || {
        for d in &descs {
            black_box(Layout::new(black_box(d)).ok());
        }
    });
    time("fortran layout (one call each)", &mut || {
        for d in &descs {
            black_box(layout(black_box(d)).ok());
        }
    });
    let mut out = vec![WtlLayout::default(); raw.len()];
    let mut status = vec![0i32; raw.len()];
    time("fortran layout (batch)", &mut || {
        // SAFETY: three arrays of `raw.len()` entries.
        black_box(unsafe { wombatvi_wtl_layout_batch_v1(raw.len() as i32, raw.as_ptr(), out.as_mut_ptr(), status.as_mut_ptr()) });
    });
    // A 2048x2048 BC7 chain in 64 KiB D, and a view of its last 11 levels.
    let target = Desc { dimension: Dimension::Tex2d, width: 2048, height: 2048, depth: 1, mips: 12, element_bytes: 16, block: 4, samples: 1, swizzle: Swizzle(10) };
    let view = Desc { width: 1024, height: 1024, mips: 11, ..target };
    let (t, v) = (layout(&target).unwrap(), layout(&view).unwrap());
    let start = Instant::now();
    let n = 10_000;
    let mut matched = 0;
    for _ in 0..n {
        matched = black_box(plan(black_box(&t), 0x10_0000, black_box(&v), 0x10_0000)).0;
    }
    println!("plan (2048^2 BC7, 11-level view): {:.0} ns, {matched} of 11 matched", start.elapsed().as_nanos() as f64 / f64::from(n));
}
/// A random title texture description, weighted to depth/stencil formats.
fn random_texture(r: &mut Rng) -> wombatvi_formats::texture::TextureDesc {
    let small = r.below(3) == 0;
    let d = random_desc(r, small);
    wombatvi_formats::texture::TextureDesc {
        dimension: d.dimension,
        width: d.width,
        height: d.height,
        depth_or_array: d.depth,
        mips: if r.below(4) == 0 { 0 } else { d.mips },
        // Depth with a separate stencil (19-22, 44-47, 118-120), depth
        // without (40, 55), colour, BC, unknown and out-of-range numbers.
        format: if r.below(2) == 0 {
            r.pick(&[19, 20, 21, 22, 44, 45, 46, 47, 118, 119, 120])
        } else {
            r.pick(&[40, 55, 28, 10, 2, 61, 71, 77, 98, 24, 0, 1, 116, 189, 300, 1000])
        },
        samples: d.samples,
        swizzle: d.swizzle,
    }
}

/// TEXTURE.NUKE P0.3: the Fortran planes (`wombatvi_wtl_planes_v1`) equal
/// `wombatvi_formats::texture::Texture::new`: the same refusals, plane
/// count, stencil flags, offsets, total size and alignment, and every field
/// of each plane's layout (element addresses for small ones). Both derive
/// from the addrlib port, so this is parity, not independent truth (see the
/// next test for that).
#[test]
fn fortran_planes_equal_the_rust_texture_for_random_descriptions() {
    use wombatvi_formats::texture::Texture;
    if !built("fortran_planes_equal_the_rust_texture_for_random_descriptions") {
        return;
    }
    let mut r = Rng(0x0005_eed0_f57e_4c11);
    let (mut valid, mut two, mut addressed) = (0, 0, 0);
    for _ in 0..40_000 {
        let t = random_texture(&mut r);
        let (rust, ours) = (Texture::new(&t), super::wtl::planes(&t));
        match (&rust, &ours) {
            (Err(_), None) => assert_eq!(super::wtl::extent(&t), None, "{t:?} extent"),
            (Ok(rust), Some(ours)) => {
                valid += 1;
                two += usize::from(rust.planes.len() == 2);
                assert_eq!(ours.planes().len(), rust.planes.len(), "{t:?}");
                assert_eq!((ours.size, ours.alignment), (rust.size, rust.alignment), "{t:?}");
                assert_eq!(super::wtl::extent(&t), Some((rust.size, rust.alignment)), "{t:?} extent");
                for (p, q) in rust.planes.iter().zip(ours.planes()) {
                    assert_eq!((q.offset, q.stencil != 0), (p.offset, p.stencil), "{t:?}");
                    let small = p.layout.size <= 1 << 16;
                    addressed += usize::from(small && p.layout.addressable());
                    assert_same(&p.layout.desc, &p.layout, &q.layout, small);
                }
            }
            _ => panic!("{t:?}: rust {:?}, fortran {}", rust.as_ref().err(), if ours.is_some() { "planes" } else { "refused" }),
        }
    }
    eprintln!("planes parity: {valid} valid textures, {two} with a stencil plane, {addressed} small planes address-checked");
    assert!(valid > 8_000 && two > 4_000 && addressed > 1_000, "valid {valid}, two planes {two}, addressed {addressed}");
}

/// TEXTURE.NUKE P0.8: the 1440p scanout buffers (`apps/wombatvi`
/// `native_1440p.rs`, RGBA8 `SW_64KB_D_X`) are sized by the engine as the
/// Rust `Texture::new` sized them, for every output width the app offers.
#[test]
fn scanout_extent_equals_the_rust_texture() {
    use wombatvi_formats::texture::{Dimension, Swizzle, Texture, TextureDesc};
    for width in [1920u32, 2560, 3440, 3840, 1, 127, 129, 5120] {
        let t = TextureDesc { dimension: Dimension::Tex2d, width, height: 1440, depth_or_array: 1, mips: 1, format: 28, samples: 1, swizzle: Swizzle::SW_64KB_D_X };
        let rust = Texture::new(&t).ok().map(|r| (r.size, r.alignment));
        assert!(rust.is_some(), "{width}");
        assert_eq!(crate::texture_extent(&t), rust, "{width}x1440");
    }
}

/// TEXTURE.NUKE P0.3: the production read span on the Fortran engine
/// (`wtl::first_plane`, `resource::read_from`, `wtl::bytes_from`) equals the
/// Rust rule it replaced, applied to `Texture::new`'s first plane, for every
/// view start 0..=17 of random title textures; and `first_plane` is that
/// plane, field for field, with the same plane count and refusals.
#[test]
fn read_from_equals_the_rust_rule() {
    use wombatvi_formats::texture::Texture;
    if !built("read_from_equals_the_rust_rule") {
        return;
    }
    // The replaced rule (resource.rs before P0.3), on the Rust layout.
    let rust_read_from = |layout: &Layout, first: u32| -> u32 {
        if layout.slices != 1 || layout.mips.is_empty() {
            return 0;
        }
        let first = first.min(layout.first_tail_mip).min(layout.mips.len() as u32 - 1);
        if layout.bytes_from(first) < layout.size { first } else { 0 }
    };
    let mut r = Rng(0x0000_7ead_f705_0003);
    let (mut valid, mut partial) = (0usize, 0usize);
    for _ in 0..40_000 {
        let t = random_texture(&mut r);
        match (Texture::new(&t), super::wtl::first_plane(&t)) {
            (Err(_), None) => {}
            (Ok(rust), Some((ours, count))) => {
                valid += 1;
                assert_eq!(count, rust.planes.len(), "{t:?}");
                let layout = &rust.planes[0].layout;
                assert_same(&layout.desc, layout, &ours, false);
                // `resource::guest_layout` and `upload_readable` take the
                // engine's own description (registry/alias plans, XOR test).
                assert_eq!(ours.desc, WtlDesc::of(&layout.desc), "{t:?} plane-0 description");
                // `Staging`'s lazily made Rust reference layout comes back
                // from the engine's description.
                assert_eq!(ours.desc.to_rust(), Some(layout.desc), "{t:?} description round trip");
                for first in 0..=17 {
                    let (a, b) = (rust_read_from(layout, first), crate::resource::read_from(&ours, first));
                    assert_eq!(b, a, "{t:?} read_from({first})");
                    assert_eq!(super::wtl::bytes_from(&ours, b), layout.bytes_from(a), "{t:?} bytes from {first}");
                    partial += usize::from(b != 0);
                }
            }
            (rust, ours) => panic!("{t:?}: rust {:?}, fortran {}", rust.err(), if ours.is_some() { "a plane" } else { "refused" }),
        }
    }
    eprintln!("read_from parity: {valid} valid textures, {partial} view starts read from a later level");
    assert!(valid > 8_000 && partial > 1_000, "valid {valid}, partial {partial}");
}

/// TEXTURE.NUKE P0.3, independent footprint of depth/stencil planes. The
/// D3D11.3 functional spec (5.9.2.8.2) gives the 64 KiB 2D tile shape per
/// element size: 16 bpp 256x128, 32 bpp 128x128, 8 bpp 256x256. With one
/// mip larger than half a tile (no mip tail) and no MSAA, a plane of a
/// 64 KiB mode is whole tiles: ceil(w / tw) * ceil(h / th) * 64 KiB per
/// slice. The stencil plane (1 byte) starts at the depth plane's end
/// rounded to 64 KiB, and the texture ends at the stencil plane's end.
/// Assumption, labelled: the 64 KiB block shape depends only on the element
/// size for every 64 KiB mode the engine takes (S, D, and the Z/S/D/R X variants; plain Z and R are refused), as for the
/// standard swizzle the spec describes; this is not independent of addrlib
/// for the Z/D/R modes.
#[test]
fn depth_and_stencil_planes_are_whole_64k_tiles_of_the_spec_shapes() {
    use wombatvi_formats::texture::TextureDesc;
    if !built("depth_and_stencil_planes_are_whole_64k_tiles_of_the_spec_shapes") {
        return;
    }
    const TILE: u64 = 65_536;
    let shape = |bytes: u32| match bytes {
        1 => (256u64, 256u64),
        2 => (256, 128),
        4 => (128, 128),
        _ => unreachable!(),
    };
    let mut r = Rng(0xde97_5e1c_11ed);
    let mut checked = 0;
    for _ in 0..3_000 {
        // 20 D32S8 (4 + stencil), 45 D24S8 (4 + stencil), 118 D16S8 (2 + stencil).
        let (format, depth_bytes) = r.pick(&[(20u32, 4u32), (45, 4), (118, 2)]);
        let (tw, th) = shape(depth_bytes);
        let width = tw as u32 / 2 + 1 + r.below(4000);
        let height = th as u32 / 2 + 1 + r.below(3000);
        let slices = 1 + r.below(6);
        let swizzle = Swizzle(r.pick(&[9, 10, 24, 25, 26, 27]));
        let t = TextureDesc {
            dimension: Dimension::Tex2d,
            width,
            height,
            depth_or_array: slices,
            mips: 1,
            format,
            samples: 1,
            swizzle,
        };
        let planes = super::wtl::planes(&t).unwrap_or_else(|| panic!("refused {t:?}"));
        let [depth, stencil] = planes.planes() else { panic!("{t:?}: not two planes") };
        let tiles = |w: u64, h: u64, (tw, th): (u64, u64)| w.div_ceil(tw) * h.div_ceil(th) * TILE;
        let (w, h, s) = (u64::from(width), u64::from(height), u64::from(slices));
        let what = format!("{t:?}");
        assert_eq!((depth.offset, depth.stencil), (0, 0), "{what}");
        assert_eq!(depth.layout.size, s * tiles(w, h, (tw, th)), "{what} depth plane");
        assert_eq!(stencil.stencil, 1, "{what}");
        assert_eq!(stencil.offset, depth.layout.size.next_multiple_of(TILE), "{what} stencil offset");
        assert_eq!(stencil.layout.size, s * tiles(w, h, shape(1)), "{what} stencil plane");
        assert_eq!(planes.size, stencil.offset + stencil.layout.size, "{what} total");
        assert_eq!(planes.alignment, TILE, "{what} alignment");
        checked += 1;
    }
    // Negative control: a colour format has one plane.
    let colour = TextureDesc { dimension: Dimension::Tex2d, width: 300, height: 300, depth_or_array: 1, mips: 1, format: 28, samples: 1, swizzle: Swizzle(9) };
    assert_eq!(super::wtl::planes(&colour).map(|p| p.count), Some(1));
    eprintln!("depth/stencil planes: {checked} textures equal the spec's 64 KiB tile footprints");
}

/// TEXTURE.NUKE P0.3, host side of depth/stencil planes: for every guest
/// depth plane and separate stencil plane the engine gives
/// (`wombatvi_wtl_planes_v1`), D3D12's own footprints of the host texture's
/// plane slice 0 and 1 (`GetCopyableFootprints` from subresource
/// `plane * mips * slices`) hold every guest subresource (`upload_check`).
/// Console D16+S8 (118) is hosted as D24S8 (`resource::pc_format`): its
/// stencil plane holds, its 2-byte depth plane does not fit the 4-byte host
/// plane (status 8), as documented (the host renders those planes; nothing
/// uploads them). No device: SKIPPED.
#[cfg(windows)]
#[test]
fn d3d12_plane_footprints_hold_the_guest_depth_and_stencil_planes() {
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: plain creation with an out pointer of ours.
    if unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut device) }.is_err() {
        eprintln!("d3d12_plane_footprints_hold_the_guest_depth_and_stencil_planes: no D3D12 device; SKIPPED");
        return;
    }
    let device = device.unwrap();
    let mut r = Rng(0x57e4_c11d_ee95);
    let (mut textures, mut subresources, mut caught) = (0, 0usize, 0);
    let mut formats_seen = std::collections::BTreeSet::new();
    for i in 0..1_500 {
        // Guest format, host format.
        let (guest, host_format) = [(20u32, 20i32), (45, 45), (118, 45)][i % 3];
        let side = |r: &mut Rng| match r.below(6) {
            0 => 1 + r.below(8),
            1 => r.pick(&[1920, 2560, 4096, 8191]),
            _ => 1 + r.below(700),
        };
        let (width, height) = (side(&mut r), side(&mut r));
        let slices = r.pick(&[1, 1, 2, 6]);
        let full = 32 - width.max(height).leading_zeros();
        let mips = 1 + r.below(full);
        let t = wombatvi_formats::texture::TextureDesc {
            dimension: Dimension::Tex2d,
            width,
            height,
            depth_or_array: slices,
            mips,
            format: guest,
            samples: 1,
            swizzle: Swizzle(r.pick(&[0, 1, 2, 5, 6, 9, 10, 24, 25, 26])),
        };
        let Some(planes) = super::wtl::planes(&t) else { continue };
        assert_eq!(planes.count, 2, "{t:?}");
        let host = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(width),
            Height: height,
            DepthOrArraySize: slices as u16,
            MipLevels: mips as u16,
            Format: DXGI_FORMAT(host_format),
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
            ..Default::default()
        };
        let count = mips * slices;
        for (plane, guest_plane) in planes.planes().iter().enumerate() {
            let mut footprints = vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); count as usize];
            let mut rows = vec![0u32; count as usize];
            let mut total = 0u64;
            // SAFETY: outputs for `count` subresources of one plane.
            unsafe {
                device.GetCopyableFootprints(&host, plane as u32 * count, count, 0, Some(footprints.as_mut_ptr()), Some(rows.as_mut_ptr()), None, Some(&mut total))
            };
            formats_seen.insert((host_format, plane, footprints[0].Footprint.Format.0));
            let misfit = super::wtl::upload_check(&guest_plane.layout, 0, mips, &footprints, &rows, total);
            if guest == 118 && plane == 0 {
                assert_eq!(misfit.map(|m| m.1), Some(8), "{t:?}: the 2-byte console depth in the 4-byte host plane");
                caught += 1;
            } else {
                assert_eq!(misfit, None, "{t:?} plane {plane}: {host:?}");
                subresources += count as usize;
            }
        }
        textures += 1;
    }
    eprintln!(
        "plane footprints: {textures} depth/stencil textures, {subresources} plane subresources held, {caught} console D16 planes refused as expected; host plane formats {formats_seen:?}"
    );
    assert!(textures > 1_000, "textures {textures}");
}

/// TEXTURE.NUKE P0.3, MSAA: the engine's multisampled 64 KiB block shape
/// (addrlib `ComputeThinBlockDimension`: the block keeps 64 KiB, the sample
/// count takes elements from it, alternating width and height) against an
/// independent source, D3D12's standard tile shape of a multisampled
/// reserved texture (`GetResourceTiling`, from the driver; for one sample
/// the console's `SW_64KB_S` is D3D's standard swizzle, confirmed on WARP).
/// Also the tile count: the engine's size of an odd-sized texture in whole
/// tiles, against D3D12's `NumTilesForEntireResource`. Labelled assumption:
/// that the console's multisampled `_S` tile is D3D's multisampled standard
/// tile. A shape the adapter refuses is SKIPPED, not passed.
#[test]
fn msaa_block_shapes_equal_d3d12_standard_tile_shapes() {
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: plain creation with an out pointer of ours.
    if unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_11_0, &mut device) }.is_err() {
        eprintln!("msaa_block_shapes_equal_d3d12_standard_tile_shapes: no D3D12 device; SKIPPED");
        return;
    }
    let device = device.unwrap();
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
    // SAFETY: the structure the feature names, with its own size.
    let tiled = unsafe { device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS, (&raw mut options).cast(), size_of_val(&options) as u32) }.is_ok()
        && options.TiledResourcesTier.0 >= D3D12_TILED_RESOURCES_TIER_2.0;
    if !tiled {
        eprintln!("msaa_block_shapes_equal_d3d12_standard_tile_shapes: tiled resources tier < 2; SKIPPED");
        return;
    }
    // (DXGI format, element bytes): R8, R16, RGBA8, RGBA16F, RGBA32F.
    let formats = [(61, 1u32), (56, 2), (28, 4), (10, 8), (2, 16)];
    let sizes = [(300u32, 200u32), (128, 128), (1920, 1080), (33, 517)];
    let (mut compared, mut sized, mut skipped) = (0, 0, Vec::new());
    let mut shapes = Vec::new();
    for (format, element_bytes) in formats {
        for samples in [1u32, 2, 4, 8] {
            let mut quality = D3D12_FEATURE_DATA_MULTISAMPLE_QUALITY_LEVELS { Format: DXGI_FORMAT(format), SampleCount: samples, ..Default::default() };
            // SAFETY: as above.
            let ok = unsafe { device.CheckFeatureSupport(D3D12_FEATURE_MULTISAMPLE_QUALITY_LEVELS, (&raw mut quality).cast(), size_of_val(&quality) as u32) }.is_ok();
            if !ok || quality.NumQualityLevels == 0 {
                skipped.push((format, samples));
                continue;
            }
            for (width, height) in sizes {
                let desc = D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                    Width: u64::from(width),
                    Height: height,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Format: DXGI_FORMAT(format),
                    SampleDesc: DXGI_SAMPLE_DESC { Count: samples, Quality: 0 },
                    Layout: D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE,
                    Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                    ..Default::default()
                };
                let mut reserved: Option<ID3D12Resource> = None;
                // SAFETY: plain creation; no memory is mapped to it.
                if let Err(e) = unsafe { device.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COMMON, None, &mut reserved) } {
                    eprintln!("x{samples} format {format}: the reserved texture was refused ({e}); SKIPPED");
                    skipped.push((format, samples));
                    break;
                }
                let reserved = reserved.unwrap();
                let (mut tiles, mut packed, mut shape) = (0u32, D3D12_PACKED_MIP_INFO::default(), D3D12_TILE_SHAPE::default());
                let mut count = 1u32;
                let mut sub = D3D12_SUBRESOURCE_TILING::default();
                // SAFETY: outputs for one subresource.
                unsafe { device.GetResourceTiling(&reserved, Some(&mut tiles), Some(&mut packed), Some(&mut shape), Some(&mut count), 0, &mut sub) };
                let guest = Desc { dimension: Dimension::Tex2d, width, height, depth: 1, mips: 1, element_bytes, block: 1, samples, swizzle: Swizzle(9) };
                let engine = super::wtl::layout(&guest).unwrap_or_else(|| panic!("the engine refused {guest:?}"));
                let rust = Layout::new(&guest).expect("the Rust layout");
                assert_eq!(rust.block, engine.block, "{guest:?}: the two engines' blocks");
                assert_eq!(
                    (engine.block[0], engine.block[1]),
                    (shape.WidthInTexels, shape.HeightInTexels),
                    "{guest:?}: the engine's 64 KiB block against D3D12's standard tile shape ({shape:?})"
                );
                // D3D12 packs a subresource smaller than a tile in either
                // direction (packed mips): its tile count is D3D's own then.
                if packed.NumPackedMips == 0 {
                    assert_eq!(engine.size, u64::from(tiles) << 16, "{guest:?}: the engine's size against D3D12's {tiles} tiles");
                    sized += 1;
                }
                assert_eq!(engine.alignment, 1 << 16, "{guest:?}");
                compared += 1;
                if (width, height) == sizes[0] {
                    shapes.push(format!("{element_bytes}B x{samples} {}x{}", shape.WidthInTexels, shape.HeightInTexels));
                }
            }
        }
    }
    eprintln!("MSAA tile shapes: {compared} textures with D3D12's shape, {sized} of them (not packed) also its tile count; shapes {shapes:?}; SKIPPED (format, samples) {skipped:?}");
    assert!(compared > 0 && sized > 0, "nothing compared");
}

/// TEXTURE.NUKE P0.3, MSAA, the published shapes: D3D11.3 functional spec
/// 5.9.2.8.2 ("Texture2D[Array] Subresource Tiling") gives the 64 KiB tile
/// per element size for one sample (8 bpp 256x256 ... 128 bpp 64x64) and
/// divides it by 2x1, 2x2, 4x2 for 2, 4, 8 samples. Only 1 and 4 are
/// required for tiled resources ("2, 8, and 16 are shown for future
/// consideration"; no 128 bpp with MSAA), so 2x and 8x here are checked
/// against the published divisors only (the RTX 4070 refuses those reserved
/// textures: `msaa_block_shapes_equal_d3d12_standard_tile_shapes`). Both
/// engines' blocks, and the size of a whole-tile texture.
#[test]
fn msaa_block_shapes_equal_the_d3d11_3_published_divisors() {
    let base = [(1u32, [256u32, 256]), (2, [256, 128]), (4, [128, 128]), (8, [128, 64]), (16, [64, 64])];
    let divide = [(1u32, [1u32, 1]), (2, [2, 1]), (4, [2, 2]), (8, [4, 2])];
    let mut checked = 0;
    for (element_bytes, [w, h]) in base {
        for (samples, [dw, dh]) in divide {
            if samples > 1 && element_bytes == 16 {
                continue;
            }
            let want = [w / dw, h / dh, 1];
            for swizzle in [9u32, 10, 24, 26] {
                let guest = Desc { dimension: Dimension::Tex2d, width: want[0] * 3, height: want[1] * 2, depth: 1, mips: 1, element_bytes, block: 1, samples, swizzle: Swizzle(swizzle) };
                let engine = super::wtl::layout(&guest).unwrap_or_else(|| panic!("the engine refused {guest:?}"));
                let rust = Layout::new(&guest).expect("the Rust layout");
                assert_eq!(engine.block, want, "{guest:?}: the engine's block against the published shape");
                assert_eq!(rust.block, want, "{guest:?}: the Rust block against the published shape");
                assert_eq!(engine.size, 6 << 16, "{guest:?}: 3x2 whole tiles");
                assert_eq!(engine.size, rust.size, "{guest:?}");
                checked += 1;
            }
        }
    }
    eprintln!("MSAA published shapes: {checked} layouts (4 element sizes x 1/2/4/8 samples, 128 bpp x1; modes S, D, Z, R)");
}

/// Cost of a texture's planes (what `resource::footprint` asks at every
/// allocation-size question): Fortran `wombatvi_wtl_planes_v1` against the
/// Rust `Texture::new` it replaces there. Release:
/// `cargo test --release -p wombatvi-gpu --lib -- --ignored --nocapture planes_cost`.
#[test]
#[ignore = "benchmark; run in release"]
fn planes_cost() {
    use std::hint::black_box;
    use std::time::Instant;
    use wombatvi_formats::texture::{Texture, TextureDesc};
    let cases = [
        ("1920x1080 D24S8 Z_X", TextureDesc { dimension: Dimension::Tex2d, width: 1920, height: 1080, depth_or_array: 1, mips: 1, format: 45, samples: 1, swizzle: Swizzle(24) }),
        ("2048^2 BC7 full chain", TextureDesc { dimension: Dimension::Tex2d, width: 2048, height: 2048, depth_or_array: 1, mips: 0, format: 98, samples: 1, swizzle: Swizzle(9) }),
        ("512^2 RGBA8 x6 4KB_S", TextureDesc { dimension: Dimension::Tex2d, width: 512, height: 512, depth_or_array: 6, mips: 10, format: 28, samples: 1, swizzle: Swizzle(5) }),
    ];
    let n = 200_000u32;
    for (name, t) in &cases {
        let best = |f: &dyn Fn() -> u64| {
            (0..5)
                .map(|_| {
                    let s = Instant::now();
                    let mut x = 0;
                    for _ in 0..n {
                        x ^= f();
                    }
                    black_box(x);
                    s.elapsed().as_nanos() as f64 / f64::from(n)
                })
                .fold(f64::MAX, f64::min)
        };
        let rust = best(&|| Texture::new(black_box(t)).map_or(0, |x| x.size ^ x.alignment));
        let ours = best(&|| super::wtl::planes(black_box(t)).map_or(0, |x| x.size ^ x.alignment));
        let extent = best(&|| super::wtl::extent(black_box(t)).map_or(0, |(s, a)| s ^ a));
        assert_eq!(super::wtl::extent(t), Texture::new(t).ok().map(|x| (x.size, x.alignment)), "{name}");
        println!("planes {name}: Rust Texture::new {rust:.0} ns, Fortran planes {ours:.0} ns, Fortran extent (production) {extent:.0} ns");
    }
}

fn code(r: Result<(), Error>) -> i32 {
    match r {
        Ok(()) => OK,
        Err(Error::Invalid) => INVALID,
        Err(Error::Unsupported) => UNSUPPORTED,
        Err(Error::TooSmall) => CAPACITY,
    }
}

/// TEXTURE.NUKE P0.8: the Fortran `tile` writes exactly what Rust
/// `Layout::tile` writes into a texture already holding other bytes (so
/// bytes a subresource does not cover must stay), for every mip and slice
/// of random layouts, padded rows and depth slices; and refuses alike
/// (short source, short texture, short pitch, slice and mip outside,
/// MSAA/XOR).
#[test]
fn fortran_tile_equals_the_rust_tile() {
    use super::wtl::TitleLayout;
    if !built("fortran_tile_equals_the_rust_tile") {
        return;
    }
    let mut r = Rng(0x7117_e000_5eed_0001);
    let (mut copied, mut refused) = (0usize, 0usize);
    for i in 0..6_000u64 {
        let d = random_desc(&mut r, i % 3 != 0);
        let (Ok(rust), Ok(ours)) = (Layout::new(&d), layout(&d)) else {
            continue;
        };
        if rust.size > 1 << 20 {
            continue;
        }
        let ours = TitleLayout::new(Box::new(ours), 0);
        assert_eq!(ours.addressable(), rust.addressable(), "{d:?} addressable");
        let before = pattern(rust.size as usize + 64, i ^ 0xabc);
        let slices = if d.dimension == Dimension::Tex3d { 1 } else { rust.slices };
        for (mip, m) in (0..).zip(&rust.mips) {
            let n = d.element_bytes as usize;
            let row = m.width as usize * n + 4 * r.below(3) as usize;
            let slice_bytes = (m.height as usize - 1) * row + m.width as usize * n;
            let depth = slice_bytes + 8 * r.below(2) as usize;
            let need = (m.depth as usize - 1) * depth + slice_bytes;
            let linear = pattern(need, i * 31 + u64::from(mip));
            for slice in 0..slices {
                let (mut a, mut b) = (before.clone(), before.clone());
                let ra = code(rust.tile(&mut a, mip, slice, &linear, row, depth));
                let rb = code(ours.tile(&mut b, mip, slice, &linear, row, depth));
                assert_eq!(rb, ra, "{d:?} mip {mip} slice {slice}");
                assert!(a == b, "{d:?} mip {mip} slice {slice}: bytes differ");
                if ra == OK {
                    copied += 1;
                    // Round trip through the engine's own detile.
                    let mut back = vec![0u8; need];
                    assert_eq!(code(ours.detile(&b, mip, slice, &mut back, row, depth)), OK);
                    for y in 0..(m.depth as usize * m.height as usize) {
                        let (z, yy) = (y / m.height as usize, y % m.height as usize);
                        let at = z * depth + yy * row;
                        let w = m.width as usize * n;
                        assert_eq!(back[at..at + w], linear[at..at + w], "{d:?} round trip");
                    }
                } else {
                    refused += 1;
                }
            }
            let mut tiled = before.clone();
            let tiled_need = rust.bytes_from(mip) as usize;
            for (what, tl, ll, rp, s) in [
                ("short texture", tiled_need.saturating_sub(1), need, row, 0),
                ("short source", tiled.len(), need - 1, row, 0),
                ("short pitch", tiled.len(), need, (m.width as usize * n).saturating_sub(1), 0),
                ("slice outside", tiled.len(), need, row, slices),
            ] {
                let mut copy = tiled[..tl].to_vec();
                let ra = code(rust.tile(&mut copy, mip, s, &linear[..ll], rp, depth));
                let rb = code(ours.tile(&mut tiled[..tl], mip, s, &linear[..ll], rp, depth));
                assert_eq!(rb, ra, "{d:?} mip {mip}: {what}");
                tiled.copy_from_slice(&before);
            }
        }
        let mut t = before.clone();
        assert_eq!(code(ours.tile(&mut t, rust.mips.len() as u32, 0, &[0; 16], 4, 4)), INVALID, "{d:?} mip outside");
    }
    eprintln!("tile parity: {copied} subresources tiled, {refused} refused alike");
    assert!(copied > 2_000, "copied {copied}");
}

/// TEXTURE.NUKE P0.8: the render XOR layout (256x256 R32 `SW_64KB_R_X`) on
/// the Fortran engine equals Rust `configure_render_xor` for both consoles:
/// every element's offset, both copy directions (padded rows), the hashes
/// the Rust test pins (matched against the console's library by XCL), and
/// the refusals: other pipe counts, other layouts, mip and slice outside.
#[test]
fn render_xor_equals_the_rust_layout() {
    use super::wtl::TitleLayout;
    use wombatvi_formats::texture::RenderPipeConfig;
    if !built("render_xor_equals_the_rust_layout") {
        return;
    }
    let d = Desc { dimension: Dimension::Tex2d, width: 256, height: 256, depth: 1, mips: 1, element_bytes: 4, block: 1, samples: 1,
        swizzle: Swizzle::SW_64KB_R_X };
    for (pipes, cfg) in [(8u32, RenderPipeConfig::Pipes8Packers4), (32, RenderPipeConfig::Pipes32Packers8)] {
        let mut rust = Layout::new(&d).unwrap();
        let plain = TitleLayout::new(Box::new(layout(&d).unwrap()), 0);
        assert!(!plain.addressable() && !rust.addressable(), "XOR without pipes is not addressed");
        rust.configure_render_xor(cfg);
        let ours = TitleLayout::new(Box::new(layout(&d).unwrap()), pipes);
        assert!(ours.render_xor() && ours.addressable());
        for y in 0..256 {
            for x in 0..256 {
                assert_eq!(ours.offset(0, x, y, 0), rust.offset(0, x, y, 0), "{pipes} pipes ({x}, {y})");
            }
        }
        assert_eq!(ours.offset(0, 256, 0, 0), rust.offset(0, 256, 0, 0));
        assert_eq!(ours.offset(1, 0, 0, 0), rust.offset(1, 0, 0, 0));
        for row in [1024usize, 1024 + 64] {
            let linear = pattern(255 * row + 1024, u64::from(pipes) + row as u64);
            let before = pattern(262_144 + 32, 77);
            let (mut a, mut b) = (before.clone(), before.clone());
            assert_eq!(code(ours.tile(&mut b, 0, 0, &linear, row, 0)), code(rust.tile(&mut a, 0, 0, &linear, row, 0)));
            assert!(a == b, "{pipes} pipes, row {row}: tile bytes differ");
            let (mut la, mut lb) = (vec![0x5au8; linear.len()], vec![0x5au8; linear.len()]);
            assert_eq!(code(ours.detile(&b, 0, 0, &mut lb, row, 0)), code(rust.detile(&a, 0, 0, &mut la, row, 0)));
            assert!(la == lb, "{pipes} pipes, row {row}: detile bytes differ");
            // Refusals alike: short texture, short rows, slice outside.
            let mut short = vec![0u8; 262_143];
            assert_eq!(code(ours.tile(&mut short, 0, 0, &linear, row, 0)), code(rust.tile(&mut short.clone(), 0, 0, &linear, row, 0)));
            assert_eq!(code(ours.tile(&mut b, 0, 0, &linear[..linear.len() - 1], row, 0)), code(rust.tile(&mut a, 0, 0, &linear[..linear.len() - 1], row, 0)));
            assert_eq!(code(ours.tile(&mut b, 0, 1, &linear, row, 0)), code(rust.tile(&mut a, 0, 1, &linear, row, 0)));
        }
    }
    // The independent reference: FNV-1a digests of every tiled byte from XCL
    // 85e3826's GFX10 tiler (the values the Rust test pins), each texel
    // holding its own linear index, rows padded to 1040 bytes.
    let pitch = 1040usize;
    let mut linear = vec![0xfeu8; 255 * pitch + 1024];
    for y in 0..256usize {
        for x in 0..256usize {
            let at = y * pitch + 4 * x;
            linear[at..at + 4].copy_from_slice(&((y * 256 + x) as u32).to_le_bytes());
        }
    }
    for (pipes, expected) in [(8u32, 0xc0e9_4c4e_1b16_af25u64), (32, 0x4952_7ce7_01b6_e325)] {
        let ours = TitleLayout::new(Box::new(layout(&d).unwrap()), pipes);
        let mut tiled = vec![0xbcu8; 262_144];
        assert_eq!(code(ours.tile(&mut tiled, 0, 0, &linear, pitch, 256 * pitch)), OK);
        let digest = tiled.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
        assert_eq!(digest, expected, "{pipes} pipes: XCL digest");
    }
    // Other pipe counts and layouts: not the render XOR layout, as in Rust.
    assert!(!TitleLayout::new(Box::new(layout(&d).unwrap()), 16).render_xor());
    for other in [Desc { mips: 2, ..d }, Desc { width: 128, ..d }, Desc { swizzle: Swizzle::SW_64KB_D_X, ..d }, Desc { element_bytes: 8, ..d }] {
        let Ok(l) = layout(&other) else { continue };
        let mut rust = Layout::new(&other).unwrap();
        rust.configure_render_xor(RenderPipeConfig::Pipes32Packers8);
        let ours = TitleLayout::new(Box::new(l), 32);
        assert_eq!(ours.addressable(), rust.addressable(), "{other:?}");
        assert!(!ours.render_xor(), "{other:?}");
    }
}
/// TEXTURE.NUKE P0.8: the Fortran plan lists equal the Rust lists the
/// hybrid executor is fed (`Layout::detile_lists`), for every mip and
/// slice of random layouts (every mode, tails, arrays, padded extents),
/// including which subresources get no plan (XOR, MSAA, 3D, slice outside).
#[test]
fn fortran_detile_plan_lists_equal_the_rust_lists() {
    if !built("fortran_detile_plan_lists_equal_the_rust_lists") {
        return;
    }
    let mut r = Rng(0x91a7_1157_5eed_0002);
    let (mut planned, mut none, mut runs_total) = (0usize, 0usize, 0usize);
    for i in 0..8_000 {
        let d = random_desc(&mut r, i % 4 != 0);
        let (Ok(rust), Ok(ours)) = (Layout::new(&d), layout(&d)) else {
            continue;
        };
        for mip in 0..=rust.mips.len() as u32 {
            for slice in [0, 1, rust.slices.saturating_sub(1), rust.slices] {
                let want = rust.detile_lists(mip, slice);
                let got = super::wtl::detile_plan_lists(&ours, mip, slice);
                assert_eq!(got, want, "{d:?} mip {mip} slice {slice}");
                match want {
                    Some((_, runs)) => {
                        planned += 1;
                        runs_total += runs.len();
                    }
                    None => none += 1,
                }
            }
        }
    }
    eprintln!("plan lists: {planned} planned ({runs_total} runs), {none} without a plan, alike");
    assert!(planned > 5_000 && none > 1_000, "planned {planned}, none {none}");
}

/// TEXTURE.NUKE P0.8: plan-list cost, Rust `detile_lists` (what production
/// runs on a plan-cache miss) against the Fortran generator, same
/// subresources. Synthetic; release only:
/// `cargo test --release -p wombatvi-gpu --lib -- --ignored --nocapture detile_plan_list_cost`.
#[test]
#[ignore = "benchmark"]
fn detile_plan_list_cost() {
    use std::hint::black_box;
    let mut r = Rng(0x0c05_7000_0000_0003);
    let mut cases = Vec::new();
    while cases.len() < 2_000 {
        let d = random_desc(&mut r, false);
        if let (Ok(rust), Ok(ours)) = (Layout::new(&d), layout(&d))
            && rust.detile_lists(0, 0).is_some()
        {
            cases.push((rust, ours));
        }
    }
    for run in 0..5 {
        let t = std::time::Instant::now();
        for (rust, _) in &cases {
            black_box(rust.detile_lists(0, 0));
        }
        let rust_us = t.elapsed().as_secs_f64() * 1e6 / cases.len() as f64;
        let t = std::time::Instant::now();
        for (_, ours) in &cases {
            black_box(super::wtl::detile_plan_lists(ours, 0, 0));
        }
        let fortran_us = t.elapsed().as_secs_f64() * 1e6 / cases.len() as f64;
        eprintln!("run {run}: per plan  Rust {rust_us:.2} us  Fortran {fortran_us:.2} us");
    }
}
/// TEXTURE.NUKE P0.8: the hybrid executor (C++/AVX2) fed the Fortran lists
/// writes what the Fortran detile writes, byte for byte (padded pitches),
/// for random 2D layouts.
#[cfg(feature = "hybrid-preload")]
#[test]
fn the_executor_on_fortran_lists_equals_the_fortran_detile() {
    use wombatvi_formats::texture::DetilePlan;
    if !built("the_executor_on_fortran_lists_equals_the_fortran_detile") {
        return;
    }
    let mut r = Rng(0xe8ec_0000_5eed_0004);
    let mut executed = 0usize;
    for i in 0..4_000u64 {
        let d = random_desc(&mut r, true);
        let Ok(ours) = layout(&d) else { continue };
        if ours.size > 1 << 20 {
            continue;
        }
        let src = pattern(ours.size as usize, i);
        for mip in 0..ours.mips {
            let Some((rows, runs)) = super::wtl::detile_plan_lists(&ours, mip, 0) else { continue };
            let m = ours.mip[mip as usize];
            let pitch = (m.width * d.element_bytes) as usize + 4 * r.below(3) as usize;
            let len = (m.height as usize - 1) * pitch + (m.width * d.element_bytes) as usize;
            let Some(plan) = DetilePlan::new(&rows, &runs, pitch) else { continue };
            let (mut a, mut b) = (vec![0x33u8; len], vec![0x33u8; len]);
            assert!(plan.execute(&src, &mut a), "{d:?} mip {mip}: executor refused");
            super::wtl::detile(&ours, &src, mip, 0, &mut b, pitch, len).unwrap();
            assert!(a == b, "{d:?} mip {mip}: executor bytes differ");
            executed += 1;
        }
    }
    eprintln!("executor on Fortran lists: {executed} subresources byte-equal");
    assert!(executed > 2_000, "executed {executed}");
}

/// TEXTURE.NUKE P0.8: the production hybrid plans (`texture::plans`):
/// Fortran lists, a key of plain values, the C++ executor.
#[cfg(feature = "hybrid-preload")]
mod hybrid_plans {
    use super::super::plans;
    use super::super::wtl::{self, WtlLayout};
    use super::*;
    use wombatvi_formats::texture::DetilePlan;

    fn lists(l: &WtlLayout, mip: u32, slice: u32) -> Option<(Vec<u64>, Vec<[u64; 2]>)> {
        wtl::detile_plan_lists(l, mip, slice)
    }

    /// Random layouts the engine plans, with a subresource that has a plan.
    fn planned(r: &mut Rng, n: usize) -> Vec<(Desc, WtlLayout, u32, u32)> {
        let mut out = Vec::new();
        while out.len() < n {
            let small = r.below(3) != 0;
            let d = random_desc(r, small);
            let Ok(l) = layout(&d) else { continue };
            if l.mips == 0 {
                continue;
            }
            let mip = r.below(l.mips);
            let slice = r.below(l.slices.max(1));
            if lists(&l, mip, slice).is_some() {
                out.push((d, l, mip, slice));
            }
        }
        out
    }

    /// Every value the engine's plan reads is in the key: a layout changed
    /// in any one of them either gets another key or the same lists; values
    /// it does not read leave both alone. (A field left out of the key is
    /// caught here: mutation-tested.)
    #[test]
    fn plan_key_covers_every_input_the_engine_reads() {
        if !built("plan_key_covers_every_input_the_engine_reads") {
            return;
        }
        type Change = fn(&mut WtlLayout, usize);
        let read: [(&str, Change); 16] = [
            ("pattern", |l, _| l.pattern = (l.pattern + 1) % 4),
            ("element_bytes up", |l, _| l.desc.element_bytes *= 2),
            ("element_bytes down", |l, _| l.desc.element_bytes = (l.desc.element_bytes / 2).max(1)),
            ("alignment up", |l, _| l.alignment *= 16),
            ("alignment down", |l, _| l.alignment = (l.alignment / 16).max(256)),
            ("block width", |l, _| l.block[0] = (l.block[0] * 2).min(1024)),
            ("block height", |l, _| l.block[1] = (l.block[1] / 2).max(1)),
            ("width", |l, m| l.mip[m].width += 1),
            ("height", |l, m| l.mip[m].height = l.mip[m].height.saturating_sub(1).max(1)),
            ("pitch", |l, m| l.mip[m].pitch += l.block[0].max(1)),
            ("tail_x", |l, m| l.mip[m].tail_x += 1),
            ("tail_y", |l, m| l.mip[m].tail_y += 1),
            ("tail_y up a block", |l, m| l.mip[m].tail_y += l.block[1].max(1)),
            ("mip offset", |l, m| l.mip[m].offset += 4096),
            ("slice size", |l, _| l.slice_size += 65536),
            ("pattern linear", |l, _| l.pattern = 3),
        ];
        let unread: [(&str, Change); 7] = [
            ("desc width", |l, _| l.desc.width += 1),
            ("desc mips", |l, _| l.desc.mips += 1),
            ("size", |l, _| l.size += 1),
            ("first tail mip", |l, _| l.first_tail_mip += 1),
            ("rows", |l, m| l.mip[m].rows += 1),
            ("depth pitch", |l, m| l.mip[m].depth_pitch += 1),
            ("tail offset", |l, m| l.mip[m].tail_offset += 1),
        ];
        let mut r = Rng(0x0e1d_5eed_0000_0005);
        let (mut changed_keys, mut same_keys) = (0usize, 0usize);
        for (d, l, mip, slice) in planned(&mut r, 3_000) {
            let key = plans::key(&l, mip, slice, 4096).expect("a planned subresource has a key");
            let want = lists(&l, mip, slice);
            for (what, change) in read {
                let mut c = l;
                change(&mut c, mip as usize);
                if plans::key(&c, mip, slice, 4096) == Some(key) {
                    same_keys += 1;
                    assert_eq!(lists(&c, mip, slice), want, "{d:?} mip {mip} slice {slice}: {what} changed the lists, not the key");
                } else {
                    changed_keys += 1;
                }
            }
            for (what, change) in unread {
                let mut c = l;
                change(&mut c, mip as usize);
                assert_eq!(plans::key(&c, mip, slice, 4096), Some(key), "{d:?}: {what} is not read");
                assert_eq!(lists(&c, mip, slice), want, "{d:?} mip {mip} slice {slice}: {what} changed the lists");
            }
            // The slice enters through the base only; another slice of an
            // array has another key.
            if slice + 1 < l.slices && l.slice_size > 0 {
                assert_ne!(plans::key(&l, mip, slice + 1, 4096), Some(key), "{d:?}");
            }
            // The executor's row pitch is part of the key.
            assert_ne!(plans::key(&l, mip, slice, 4096 + 256), Some(key));
        }
        eprintln!("plan key: {changed_keys} changes gave another key, {same_keys} the same key with the same lists");
        assert!(changed_keys > 30_000, "changed {changed_keys}");
    }

    /// The key refuses only where the engine refuses: no plan is hidden by
    /// the key, and every refusal of the key is one of the engine's.
    #[test]
    fn plan_key_refuses_only_where_the_engine_does() {
        if !built("plan_key_refuses_only_where_the_engine_does") {
            return;
        }
        let mut r = Rng(0x0e1d_5eed_0000_0006);
        let (mut keyed, mut refused) = (0usize, 0usize);
        for i in 0..8_000 {
            let d = random_desc(&mut r, i % 3 != 0);
            let Ok(l) = layout(&d) else { continue };
            for mip in 0..=l.mips {
                for slice in [0, 1, l.slices.saturating_sub(1), l.slices, u32::MAX] {
                    let key = plans::key(&l, mip, slice, 1024);
                    let got = lists(&l, mip, slice);
                    if key.is_none() {
                        refused += 1;
                        assert!(got.is_none(), "{d:?} mip {mip} slice {slice}: the key hides a plan");
                    } else {
                        keyed += 1;
                    }
                }
            }
        }
        eprintln!("plan key: {keyed} keyed, {refused} refused by the key (none with an engine plan)");
        assert!(keyed > 10_000 && refused > 10_000, "keyed {keyed}, refused {refused}");
    }

    /// Bad layouts over the ABI (not from the engine), offsets near the
    /// 64-bit limit, and short arrays: refused, nothing written past the
    /// capacities, nothing allocated for huge extents.
    #[test]
    fn plan_abi_boundaries_are_refused() {
        if !built("plan_abi_boundaries_are_refused") {
            return;
        }
        const GUARD: u64 = 0xdead_beef_feed_f00d;
        let d = Desc { dimension: Dimension::Tex2d, width: 300, height: 70, depth: 1, mips: 3, element_bytes: 4, block: 1, samples: 1, swizzle: Swizzle(9) };
        let l = layout(&d).unwrap();
        let (h, w) = (l.mip[0].height as i32, l.mip[0].width as i32);
        // Exactly enough room: OK, nothing past it.
        let (rc, nr, nn, rows, runs) = wtl::detile_plan_raw(&l, 0, 0, h, w);
        assert_eq!(rc, OK);
        assert_eq!(nr, h);
        assert!(nn >= 1 && nn <= w);
        assert!(rows[h as usize..].iter().all(|&v| v == GUARD));
        assert!(runs[nn as usize..].iter().all(|&v| v == [GUARD; 2]));
        // One row short; no run room; negative capacities.
        for (rows_cap, runs_cap) in [(h - 1, w), (h, 0), (-1, w), (h, -5)] {
            let (rc, nr, nn, rows, runs) = wtl::detile_plan_raw(&l, 0, 0, rows_cap, runs_cap);
            // Negative capacities are turned away by the C wrapper (INVALID).
            assert_eq!(rc, if rows_cap < 0 || runs_cap < 0 { INVALID } else { CAPACITY }, "caps {rows_cap} {runs_cap}");
            assert_eq!((nr, nn), (0, 0));
            assert!(rows[rows_cap.max(0) as usize..].iter().all(|&v| v == GUARD));
            assert!(runs[runs_cap.max(0) as usize..].iter().all(|&v| v == [GUARD; 2]));
        }
        // Runs room too small for a row of many runs (D mode, narrow tiles).
        let (rc, _, nn, ..) = wtl::detile_plan_raw(&l, 0, 0, h, 1);
        assert!(rc == CAPACITY && nn == 0 || rc == OK && nn == 1, "rc {rc} runs {nn}");
        // Bad mips and slices.
        for (mip, slice, want) in [(-1, 0, INVALID), (3, 0, INVALID), (i32::MAX, 0, INVALID), (0, -1, INVALID), (0, 1, UNSUPPORTED), (0, i32::MAX, UNSUPPORTED)] {
            assert_eq!(wtl::detile_plan_raw(&l, mip, slice, h, w).0, want, "mip {mip} slice {slice}");
        }
        // Layouts not from the engine.
        type Bad = fn(&mut WtlLayout);
        let bad: [(&str, Bad); 14] = [
            ("element 0", |l| l.desc.element_bytes = 0),
            ("element 3", |l| l.desc.element_bytes = 3),
            ("element 32", |l| l.desc.element_bytes = 32),
            ("element huge", |l| l.desc.element_bytes = u32::MAX),
            ("alignment 0", |l| l.alignment = 0),
            ("alignment odd", |l| l.alignment = 4097),
            ("alignment huge", |l| l.alignment = 1 << 40),
            ("pattern 7", |l| l.pattern = 7),
            ("pattern -5", |l| l.pattern = -5),
            ("width huge", |l| l.mip[0].width = u32::MAX),
            ("tail_x huge", |l| l.mip[0].tail_x = u32::MAX),
            ("pitch huge", |l| l.mip[0].pitch = 1 << 30),
            ("offset near 2^63", |l| l.mip[0].offset = (1 << 63) - 1),
            ("slice size negative", |l| { l.slice_size = u64::MAX; l.slices = 4 }),
        ];
        for (what, f) in bad {
            let mut c = l;
            f(&mut c);
            let (rc, nr, nn, ..) = wtl::detile_plan_raw(&c, 0, if what.starts_with("slice") { 1 } else { 0 }, h, w);
            assert_ne!(rc, OK, "{what}");
            assert_eq!((nr, nn), (0, 0), "{what}");
            assert!(lists(&c, 0, 0).is_none() || !what.starts_with("width"), "{what}");
        }
        // Slice bases past 2**62 are refused by both the key and the engine.
        let mut big = l;
        big.slices = 1 << 20;
        big.slice_size = 1 << 50;
        assert!(plans::key(&big, 0, (1 << 12) + 1, 1200).is_none());
        assert_ne!(wtl::detile_plan_raw(&big, 0, (1 << 12) + 1, h, w).0, OK);
        assert!(plans::key(&big, 0, 1 << 11, 1200).is_some());
        // A huge extent: refused before any room is allocated.
        let mut huge = l;
        huge.mip[0].height = u32::MAX;
        assert!(lists(&huge, 0, 0).is_none());
        assert!(plans::key(&huge, 0, 0, 1200).is_none());
    }

    /// The production plan (cached, Fortran lists, C++ executor) writes
    /// what the independent Rust walk writes, for every mip and slice of
    /// random layouts at padded pitches.
    #[test]
    fn cached_plans_equal_the_rust_reference_walk() {
        if !built("cached_plans_equal_the_rust_reference_walk") {
            return;
        }
        let mut r = Rng(0x0e1d_5eed_0000_0007);
        let mut executed = 0usize;
        for i in 0..3_000u64 {
            let d = random_desc(&mut r, true);
            let (Ok(rust), Ok(ours)) = (Layout::new(&d), layout(&d)) else { continue };
            if ours.size > 1 << 20 {
                continue;
            }
            let src = pattern(ours.size as usize, i);
            for mip in 0..ours.mips {
                for slice in [0, ours.slices.saturating_sub(1)] {
                    let m = ours.mip[mip as usize];
                    let row = (m.width * d.element_bytes) as usize;
                    let pitch = row + 256 * r.below(2) as usize;
                    let len = (m.height as usize).saturating_sub(1) * pitch + row;
                    let Some(plan) = plans::cached(&ours, mip, slice, pitch) else {
                        if let Some((rows, runs)) = rust.detile_lists(mip, slice) {
                            assert!(DetilePlan::new(&rows, &runs, pitch).is_none(), "{d:?} mip {mip} slice {slice}: no production plan where Rust's lists make one");
                        }
                        continue;
                    };
                    let (mut a, mut b) = (vec![0x33u8; len], vec![0x33u8; len]);
                    assert!(plan.execute(&src, &mut a), "{d:?} mip {mip}: executor refused");
                    assert_eq!(rust_detile(&rust, mip, slice, &src, &mut b, pitch, len), OK, "{d:?} mip {mip}");
                    assert!(a == b, "{d:?} mip {mip} slice {slice}: production plan bytes differ from the Rust walk");
                    executed += 1;
                }
            }
        }
        eprintln!("production plans: {executed} subresources byte-equal to the Rust walk");
        assert!(executed > 2_000, "executed {executed}");
    }

    /// One plan per key: the same geometry in two textures shares it (also
    /// when they differ in what the plan does not read), another row pitch
    /// or slice does not; the cache is bounded.
    #[test]
    fn plan_cache_shares_by_key_and_is_bounded() {
        if !built("plan_cache_shares_by_key_and_is_bounded") {
            return;
        }
        // Unusual extents, so other tests' plans do not collide with these.
        let d = Desc { dimension: Dimension::Tex2d, width: 4093, height: 37, depth: 1, mips: 1, element_bytes: 4, block: 1, samples: 1, swizzle: Swizzle(9) };
        let a = layout(&d).unwrap();
        // Another texture of the same geometry (its own layout record).
        let b = layout(&d).unwrap();
        let pitch = 4093 * 4 + 12;
        let first = plans::cached(&a, 0, 0, pitch).unwrap();
        let again = plans::cached(&a, 0, 0, pitch).unwrap();
        let other_texture = plans::cached(&b, 0, 0, pitch).unwrap();
        let padded = plans::cached(&a, 0, 0, pitch + 256).unwrap();
        assert!(std::sync::Arc::ptr_eq(&first, &again));
        assert!(std::sync::Arc::ptr_eq(&first, &other_texture), "same geometry: one plan");
        assert!(!std::sync::Arc::ptr_eq(&first, &padded));
        // Bounded: more keys than room leaves at most CAPACITY plans.
        for extra in 0..(plans::CAPACITY as u32 + 40) {
            let _ = plans::cached(&a, 0, 0, pitch + 1024 + extra as usize * 4);
        }
        assert!(plans::held() <= plans::CAPACITY, "held {}", plans::held());
        let [hits, misses, _, evicted] = plans::stats();
        assert!(hits >= 2 && misses >= plans::CAPACITY as u64 && evicted >= 40, "hits {hits} misses {misses} evicted {evicted}");
    }

    /// Many threads asking for overlapping keys at once: every plan they
    /// get writes the right bytes; no deadlock; one plan per key kept.
    #[test]
    fn plan_cache_is_safe_under_concurrency() {
        if !built("plan_cache_is_safe_under_concurrency") {
            return;
        }
        let shapes: Vec<(Layout, WtlLayout, Vec<u8>, usize)> = (0..48u32)
            .filter_map(|i| {
                let d = Desc { dimension: Dimension::Tex2d, width: 509 + i, height: 29 + i, depth: 1, mips: 1, element_bytes: [1, 2, 4, 8, 16][i as usize % 5], block: 1, samples: 1, swizzle: Swizzle([9, 10, 5, 6, 1, 2, 0][i as usize % 7]) };
                let (rust, ours) = (Layout::new(&d).unwrap(), layout(&d).unwrap());
                let src = pattern(ours.size as usize, u64::from(i) + 99);
                let pitch = ((d.width * d.element_bytes) as usize).next_multiple_of(256);
                (rust.addressable() && ours.pattern != wtl::PAT_NONE).then_some((rust, ours, src, pitch))
            })
            .collect();
        assert!(shapes.len() >= 24, "shapes {}", shapes.len());
        let expected: Vec<Vec<u8>> = shapes
            .iter()
            .map(|(rust, ours, src, pitch)| {
                let len = (ours.mip[0].height as usize - 1) * pitch + (ours.mip[0].width * ours.desc.element_bytes) as usize;
                let mut out = vec![0u8; len];
                assert_eq!(rust_detile(rust, 0, 0, src, &mut out, *pitch, len), OK);
                out
            })
            .collect();
        std::thread::scope(|s| {
            for t in 0..16usize {
                let (shapes, expected) = (&shapes, &expected);
                s.spawn(move || {
                    for k in 0..400usize {
                        let i = (k * 7 + t * 3) % shapes.len();
                        let (_, ours, src, pitch) = &shapes[i];
                        let plan = plans::cached(ours, 0, 0, *pitch).expect("a plan");
                        let mut out = vec![0u8; expected[i].len()];
                        assert!(plan.execute(src, &mut out));
                        assert!(out == expected[i], "thread {t} shape {i}: wrong bytes");
                    }
                });
            }
        });
        // After the race, each key has one plan.
        for (_, ours, _, pitch) in &shapes {
            let a = plans::cached(ours, 0, 0, *pitch).unwrap();
            let b = plans::cached(ours, 0, 0, *pitch).unwrap();
            assert!(std::sync::Arc::ptr_eq(&a, &b));
        }
    }

    /// The complete production path, synthetic, release only:
    /// `cargo test --release -p wombatvi-gpu --lib --features hybrid-preload -- --ignored --nocapture hybrid_production_path_cost`.
    /// Per shape: plan made on a miss (Fortran lists + C++ create + drop),
    /// Fortran lists alone, a cache hit, the plan's memory, and the copy
    /// itself: C++ executor against the direct Fortran detile, mip 0 and
    /// whole mip chain; then the per-call cost of a 1-texel copy.
    #[test]
    #[ignore = "benchmark"]
    fn hybrid_production_path_cost() {
        use std::hint::black_box;
        use std::time::Instant;
        fn median(mut f: impl FnMut(), reps: u32) -> f64 {
            f();
            let mut s: Vec<f64> = (0..9)
                .map(|_| {
                    let t = Instant::now();
                    for _ in 0..reps {
                        f();
                    }
                    t.elapsed().as_secs_f64() * 1e6 / f64::from(reps)
                })
                .collect();
            s.sort_by(f64::total_cmp);
            s[4]
        }
        let shapes = [
            ("RGBA8 2048^2", 2048, 4, 1, 1),
            ("R8 2048^2", 2048, 1, 1, 1),
            ("BC1 4096^2", 4096, 8, 4, 1),
            ("BC3 4096^2", 4096, 16, 4, 1),
            ("RGBA16F 1024^2", 1024, 8, 1, 1),
            ("RGBA8 256^2 x9 mips", 256, 4, 1, 9),
            ("BC1 1024^2 x11 mips", 1024, 8, 4, 11),
        ];
        for (name, size, eb, block, mips) in shapes {
            for swizzle in [9u32, 10, 25, 26, 1] {
                let d = Desc { dimension: Dimension::Tex2d, width: size, height: size, depth: 1, mips, element_bytes: eb, block, samples: 1, swizzle: Swizzle(swizzle) };
                let Ok(l) = layout(&d) else { continue };
                if l.pattern == wtl::PAT_NONE {
                    continue;
                }
                let src = pattern(l.size as usize, 5);
                let (mut ex_us, mut fo_us, mut miss_us, mut lists_us, mut hit_us, mut bytes, mut planned) = (0.0, 0.0, 0.0, 0.0, 0.0, 0u64, 0);
                let mut mip0 = (0.0, 0.0, 0usize);
                for mip in 0..l.mips {
                    let m = l.mip[mip as usize];
                    let row = (m.width * eb) as usize;
                    let pitch = row.next_multiple_of(256);
                    let len = (m.height as usize - 1) * pitch + row;
                    let mut dst = vec![0u8; len];
                    let before = DetilePlan::live_bytes();
                    let Some(plan) = plans::make(&l, mip, 0, pitch) else { continue };
                    bytes += DetilePlan::live_bytes() - before;
                    planned += 1;
                    let reps = (64 << 20) / len.max(4096) as u32 + 1;
                    let reps = reps.min(2000);
                    let e = median(|| assert!(plan.execute(black_box(&src), black_box(&mut dst))), reps);
                    let f = median(|| assert_eq!(fortran_detile(&l, mip, 0, black_box(&src), black_box(&mut dst), pitch, len), OK), reps);
                    ex_us += e;
                    fo_us += f;
                    if mip == 0 {
                        mip0 = (e, f, len);
                    }
                    miss_us += median(|| drop(black_box(plans::make(&l, mip, 0, pitch))), 20);
                    lists_us += median(|| drop(black_box(wtl::detile_plan_lists(&l, mip, 0))), 20);
                    let _ = plans::cached(&l, mip, 0, pitch);
                    hit_us += median(|| drop(black_box(plans::cached(&l, mip, 0, pitch))), 2000);
                }
                if planned == 0 {
                    continue;
                }
                let (e0, f0, len0) = mip0;
                eprintln!(
                    "{name} mode {swizzle}: mip0 executor {e0:.1} us ({:.2} GB/s) vs Fortran {f0:.1} us ({:.2} GB/s); chain of {planned}: executor {ex_us:.1} us vs Fortran {fo_us:.1} us; per chain miss {miss_us:.1} us (lists {lists_us:.1}), hit {hit_us:.2} us; plan memory {} KiB",
                    len0 as f64 / e0 / 1e3,
                    len0 as f64 / f0 / 1e3,
                    bytes >> 10
                );
            }
        }
        // Per-call cost: a 1x1 texel, executor vs Fortran detile.
        let d = Desc { dimension: Dimension::Tex2d, width: 1, height: 1, depth: 1, mips: 1, element_bytes: 4, block: 1, samples: 1, swizzle: Swizzle(9) };
        let l = layout(&d).unwrap();
        let src = pattern(l.size as usize, 3);
        let mut dst = [0u8; 4];
        let plan = plans::make(&l, 0, 0, 4).unwrap();
        let e = median(|| assert!(plan.execute(black_box(&src), black_box(&mut dst))), 200_000);
        let f = median(|| assert_eq!(fortran_detile(&l, 0, 0, black_box(&src), black_box(&mut dst), 4, 4), OK), 200_000);
        eprintln!("1x1 RGBA8 per call: executor {:.0} ns, Fortran detile {:.0} ns", e * 1e3, f * 1e3);
    }
}
