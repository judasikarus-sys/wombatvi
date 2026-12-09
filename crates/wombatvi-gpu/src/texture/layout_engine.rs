// SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code)
//! RT.A3.F/A5: bindings to the Fortran guest texture layout engine
//! (`native/texture_layout`, in `wombatvi_descriptor_live.dll`) and its
//! differential tests against `wombatvi_formats::texture::Layout`, the
//! verified addrlib port it reproduces. Production reaches the engine
//! through the registry's plans (`registry::plan`, RT.A3.C).

use super::registry::{CONFLICT, MATCHED, OUTSIDE, WtlCopy, WtlDesc};
use wombatvi_formats::texture::{Desc, Dimension, Error, Layout, Swizzle};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct WtlMip {
    width: u32,
    height: u32,
    depth: u32,
    pitch: u32,
    rows: u32,
    depth_pitch: u32,
    offset: u64,
    in_tail: u32,
    tail_offset: u32,
    tail_x: u32,
    tail_y: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct WtlLayout {
    desc: WtlDesc,
    block: [u32; 3],
    thick: u32,
    slices: u32,
    first_tail_mip: u32,
    mips: u32,
    pattern: i32,
    slice_size: u64,
    size: u64,
    alignment: u64,
    mip: [WtlMip; 16],
}

const _: () = assert!(size_of::<WtlMip>() == 48 && size_of::<WtlLayout>() == 864);

const OK: i32 = 0;
const INVALID: i32 = -1;
const UNSUPPORTED: i32 = -2;
const CAPACITY: i32 = -3;

#[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
unsafe extern "C" {
    fn wombatvi_wtl_available_v1() -> i32;
    fn wombatvi_wtl_layout_v1(desc: *const WtlDesc, layout: *mut WtlLayout) -> i32;
    fn wombatvi_wtl_layout_batch_v1(n: i32, desc: *const WtlDesc, layout: *mut WtlLayout, status: *mut i32) -> i32;
    fn wombatvi_wtl_offset_v1(layout: *const WtlLayout, mip: i32, x: i32, y: i32, z: i32, at: *mut i64) -> i32;
    fn wombatvi_wtl_bytes_from_v1(layout: *const WtlLayout, first: i32) -> i64;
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