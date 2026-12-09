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
            eprintln!("{name} mode {swizzle}: rust {rust_gbs:.2} GB/s, fortran {fortran_gbs:.2} GB/s");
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