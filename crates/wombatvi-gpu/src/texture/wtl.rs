// SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code)
//! TEXTURE.NUKE P0.2: production bindings to the Fortran guest texture
//! layout engine (`native/texture_layout/texture_layout.f90`, in
//! `wombatvi_descriptor_live.dll`): the engine's layout of a description and
//! its detile, authoritative for every layout it addresses. XOR/MSAA layouts
//! (no addressing pattern there) stay with `wombatvi_formats::texture::Layout`.
//! Off with VICTORY_FORTRAN_DETILE=0 (WOMBATVI_FORTRAN_DETILE=0).

use super::registry::WtlDesc;
use wombatvi_formats::texture::{Desc, Error};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WtlMip {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) depth: u32,
    pub(crate) pitch: u32,
    pub(crate) rows: u32,
    pub(crate) depth_pitch: u32,
    pub(crate) offset: u64,
    pub(crate) in_tail: u32,
    pub(crate) tail_offset: u32,
    pub(crate) tail_x: u32,
    pub(crate) tail_y: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WtlLayout {
    pub(crate) desc: WtlDesc,
    pub(crate) block: [u32; 3],
    pub(crate) thick: u32,
    pub(crate) slices: u32,
    pub(crate) first_tail_mip: u32,
    pub(crate) mips: u32,
    pub(crate) pattern: i32,
    pub(crate) slice_size: u64,
    pub(crate) size: u64,
    pub(crate) alignment: u64,
    pub(crate) mip: [WtlMip; 16],
}

const _: () = assert!(size_of::<WtlMip>() == 48 && size_of::<WtlLayout>() == 864);

pub(crate) const OK: i32 = 0;
pub(crate) const INVALID: i32 = -1;
pub(crate) const UNSUPPORTED: i32 = -2;
pub(crate) const CAPACITY: i32 = -3;
/// The engine's pattern for layouts it cannot address (XOR, MSAA).
pub(crate) const PAT_NONE: i32 = -1;

#[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
unsafe extern "C" {
    fn wombatvi_wtl_layout_v1(desc: *const WtlDesc, layout: *mut WtlLayout) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn wombatvi_wtl_upload_check_v1(
        layout: *const WtlLayout,
        first: i32,
        mips: i32,
        count: i32,
        footprints: *const u8,
        rows: *const u32,
        total: i64,
        status: *mut i32,
    ) -> i32;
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
}

/// Whether production detiles through the engine (default on).
pub(crate) fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = wombatvi_formats::switch::default_on("VICTORY_FORTRAN_DETILE");
        tracing::info!(
            fortran_detile = wombatvi_formats::switch::spelling(on),
            "texture detile (VICTORY_FORTRAN_DETILE=1/0): the Fortran layout engine for addressable layouts, the Rust walk for XOR/MSAA"
        );
        on
    })
}

/// The engine's layout of `desc` (addressable or not), `None` if it refuses
/// the description.
pub(crate) fn layout(desc: &Desc) -> Option<Box<WtlLayout>> {
    let mut layout = Box::<WtlLayout>::default();
    // SAFETY: a borrowed description and an out value of ours.
    let rc = unsafe { wombatvi_wtl_layout_v1(&WtlDesc::of(desc), &mut *layout) };
    (rc == OK).then_some(layout)
}

/// The engine's layout of `desc`, `None` when it has no addressing for it
/// (XOR, MSAA) or refuses the description.
pub(crate) fn addressable_layout(desc: &Desc) -> Option<Box<WtlLayout>> {
    layout(desc).filter(|l| l.pattern != PAT_NONE)
}

/// TEXTURE.NUKE P0.3: host upload footprints that cannot hold their guest
/// subresource, by status (index 1..=8, see texture_layout.h
/// `wombatvi_wtl_upload_check_v1`): row bytes over RowPitch, rows, depth,
/// width, alignment, bounds/overlap, mip/slice outside, stand-in format.
pub(crate) static UPLOAD_MISFITS: [std::sync::atomic::AtomicU64; 9] = [const { std::sync::atomic::AtomicU64::new(0) }; 9];

/// Checks the footprints D3D12 gave (`GetCopyableFootprints`) for guest mips
/// `first..first + mips` of every slice; returns the first misfit
/// (subresource, status), counting every one in [`UPLOAD_MISFITS`].
pub(crate) fn upload_check(
    layout: &WtlLayout,
    first: u32,
    mips: u32,
    footprints: &[windows::Win32::Graphics::Direct3D12::D3D12_PLACED_SUBRESOURCE_FOOTPRINT],
    rows: &[u32],
    total: u64,
) -> Option<(usize, i32)> {
    const _: () = assert!(size_of::<windows::Win32::Graphics::Direct3D12::D3D12_PLACED_SUBRESOURCE_FOOTPRINT>() == 32);
    let count = footprints.len().min(rows.len());
    let (Ok(first), Ok(mips), Ok(n), Ok(total)) = (i32::try_from(first), i32::try_from(mips), i32::try_from(count), i64::try_from(total)) else {
        return Some((0, INVALID));
    };
    let mut status = vec![0i32; count];
    // SAFETY: `count` footprints (the same 32-byte layout as wtl_footprint),
    // rows and statuses.
    let bad = unsafe {
        wombatvi_wtl_upload_check_v1(layout, first, mips, n, footprints.as_ptr().cast(), rows.as_ptr(), total, status.as_mut_ptr())
    };
    if bad < 0 {
        return Some((0, bad));
    }
    let mut misfit = None;
    for (i, &s) in status.iter().enumerate() {
        if let Some(counter) = usize::try_from(s).ok().filter(|&s| s > 0).and_then(|s| UPLOAD_MISFITS.get(s)) {
            counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            misfit.get_or_insert((i, s));
        }
    }
    misfit
}

/// Subresource (mip, slice) of `tiled` (the texture from its start) into
/// linear rows: as `Layout::detile`, by the engine.
pub(crate) fn detile(
    layout: &WtlLayout,
    tiled: &[u8],
    mip: u32,
    slice: u32,
    linear: &mut [u8],
    row_pitch: usize,
    depth_pitch: usize,
) -> Result<(), Error> {
    let (Ok(mip), Ok(slice)) = (i32::try_from(mip), i32::try_from(slice)) else {
        return Err(Error::Invalid);
    };
    // SAFETY: borrowed buffers with their lengths; the engine checks every
    // copy against them.
    let rc = unsafe {
        wombatvi_wtl_detile_v1(
            layout,
            mip,
            slice,
            tiled.as_ptr(),
            tiled.len() as i64,
            linear.as_mut_ptr(),
            linear.len() as i64,
            i64::try_from(row_pitch).unwrap_or(i64::MAX),
            i64::try_from(depth_pitch).unwrap_or(i64::MAX),
        )
    };
    match rc {
        OK => Ok(()),
        INVALID => Err(Error::Invalid),
        UNSUPPORTED => Err(Error::Unsupported),
        CAPACITY => Err(Error::TooSmall),
        _ => Err(Error::Invalid),
    }
}
