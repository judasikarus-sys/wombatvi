// SPDX-License-Identifier: AGPL-3.0-or-later (original WOMBATVI code)
//! TEXTURE.NUKE P0.2: production bindings to the Fortran guest texture
//! layout engine (`native/texture_layout/texture_layout.f90`, in
//! `wombatvi_descriptor_live.dll`): the engine's layout of a description and
//! its detile, the only production detile of title textures into staging.
//! XOR/MSAA layouts have no addressing pattern in either engine and are
//! refused. (The VICTORY_FORTRAN_DETILE switch and the Rust fallback were
//! removed 2026-12-09.)

use super::registry::WtlDesc;
#[cfg(test)]
use wombatvi_formats::texture::Desc;
use wombatvi_formats::texture::Error;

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
/// The largest extent the engine plans (`MAX_EXTENT` in the Fortran).
#[cfg(any(test, feature = "hybrid-preload"))]
pub(crate) const PLAN_EXTENT: u32 = 16384;

#[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
unsafe extern "C" {
    #[cfg(test)]
    fn wombatvi_wtl_layout_v1(desc: *const WtlDesc, layout: *mut WtlLayout) -> i32;
    fn wombatvi_wtl_planes_v1(
        texture: *const WtlTextureDesc,
        out: *mut WtlPlane,
        capacity: i32,
        count: *mut i32,
        size: *mut u64,
        alignment: *mut u64,
    ) -> i32;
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
    fn wombatvi_wtl_detile_check_v1(
        layout: *const WtlLayout,
        mip: i32,
        slice: i32,
        src_len: i64,
        dst_len: i64,
        row_pitch: i64,
        depth_pitch: i64,
    ) -> i32;
    fn wombatvi_wtl_bytes_from_v1(layout: *const WtlLayout, first: i32) -> i64;
    fn wombatvi_wtl_offset_v1(layout: *const WtlLayout, mip: i32, x: i32, y: i32, z: i32, at: *mut i64) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn wombatvi_wtl_tile_v1(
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
    #[cfg(any(test, feature = "hybrid-preload"))]
    #[allow(clippy::too_many_arguments)]
    fn wombatvi_wtl_detile_plan_v1(
        layout: *const WtlLayout,
        mip: i32,
        slice: i32,
        rows: *mut u64,
        rows_cap: i32,
        runs: *mut u64,
        runs_cap: i32,
        n_rows: *mut i32,
        n_runs: *mut i32,
    ) -> i32;
    fn wombatvi_wtl_render_xor_offset_v1(layout: *const WtlLayout, pipes: i32, x: i32, y: i32, z: i32, at: *mut i64) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn wombatvi_wtl_render_xor_detile_v1(
        layout: *const WtlLayout,
        pipes: i32,
        mip: i32,
        slice: i32,
        src: *const u8,
        src_len: i64,
        dst: *mut u8,
        dst_len: i64,
        row_pitch: i64,
    ) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn wombatvi_wtl_render_xor_tile_v1(
        layout: *const WtlLayout,
        pipes: i32,
        mip: i32,
        slice: i32,
        src: *const u8,
        src_len: i64,
        dst: *mut u8,
        dst_len: i64,
        row_pitch: i64,
    ) -> i32;
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct WtlTextureDesc {
    dimension: u32,
    width: u32,
    height: u32,
    depth_or_array: u32,
    mips: u32,
    format: u32,
    samples: u32,
    swizzle: u32,
}

/// One data plane of a texture (`wtl_plane`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WtlPlane {
    /// From the start of the texture.
    pub(crate) offset: u64,
    /// 1 for the console's separate stencil plane.
    pub(crate) stencil: u32,
    reserved: u32,
    pub(crate) layout: WtlLayout,
}

const _: () = assert!(size_of::<WtlTextureDesc>() == 32 && size_of::<WtlPlane>() == 880);

/// TEXTURE.NUKE P0.3: every data plane of a texture as the console places
/// it (depth, then a separate stencil plane where the console keeps one),
/// the end of the last and the largest alignment. (Production asks only
/// [`extent`]; the planes themselves serve the tests.)
#[cfg(test)]
pub(crate) struct Planes {
    pub(crate) planes: Box<[WtlPlane; 2]>,
    pub(crate) count: usize,
    pub(crate) size: u64,
    pub(crate) alignment: u64,
}

#[cfg(test)]
impl Planes {
    pub(crate) fn planes(&self) -> &[WtlPlane] {
        &self.planes[..self.count]
    }
}

/// The engine's planes of `desc` (`wombatvi_wtl_planes_v1`), `None` if it
/// refuses the description (unknown format, refused extent).
#[cfg(test)]
pub(crate) fn planes(desc: &wombatvi_formats::texture::TextureDesc) -> Option<Planes> {
    let texture = texture_desc(desc);
    let mut out = Planes { planes: Box::default(), count: 0, size: 0, alignment: 0 };
    let mut count = 0i32;
    // SAFETY: a borrowed description, room for two planes and out values.
    let rc = unsafe {
        wombatvi_wtl_planes_v1(&texture, out.planes.as_mut_ptr(), 2, &mut count, &mut out.size, &mut out.alignment)
    };
    if rc != OK {
        return None;
    }
    out.count = usize::try_from(count).ok().filter(|&n| (1..=2).contains(&n))?;
    Some(out)
}

/// The total size and largest alignment of `desc`'s planes (what
/// [`planes`] gives), with no allocation: `resource::footprint` asks this at
/// every allocation-size question.
pub(crate) fn extent(desc: &wombatvi_formats::texture::TextureDesc) -> Option<(u64, u64)> {
    let texture = texture_desc(desc);
    let mut room = std::mem::MaybeUninit::<[WtlPlane; 2]>::uninit();
    let (mut count, mut size, mut alignment) = (0i32, 0u64, 0u64);
    // SAFETY: a borrowed description and room for two planes, which the
    // engine only writes (never reads); nothing here reads them.
    let rc = unsafe { wombatvi_wtl_planes_v1(&texture, room.as_mut_ptr().cast(), 2, &mut count, &mut size, &mut alignment) };
    (rc == OK).then_some((size, alignment))
}

/// TEXTURE.NUKE P0.3: the engine's layout of the first data plane of `desc`
/// and how many planes it has (2 where the console keeps stencil apart), as
/// `Texture::new(desc).planes[0].layout` and `planes.len()` (parity:
/// `fortran_planes_equal_the_rust_texture_for_random_descriptions`).
pub(crate) fn first_plane(desc: &wombatvi_formats::texture::TextureDesc) -> Option<(Box<WtlLayout>, usize)> {
    let texture = texture_desc(desc);
    let mut room = [WtlPlane::default(); 2];
    let (mut count, mut size, mut alignment) = (0i32, 0u64, 0u64);
    // SAFETY: a borrowed description and room for two planes.
    let rc = unsafe { wombatvi_wtl_planes_v1(&texture, room.as_mut_ptr(), 2, &mut count, &mut size, &mut alignment) };
    let count = usize::try_from(count).ok().filter(|&n| rc == OK && (1..=2).contains(&n))?;
    Some((Box::new(room[0].layout), count))
}

fn texture_desc(desc: &wombatvi_formats::texture::TextureDesc) -> WtlTextureDesc {
    use wombatvi_formats::texture::Dimension;
    WtlTextureDesc {
        dimension: match desc.dimension {
            Dimension::Tex1d => 1,
            Dimension::Tex2d => 2,
            Dimension::Tex3d => 3,
        },
        width: desc.width,
        height: desc.height,
        depth_or_array: desc.depth_or_array,
        mips: desc.mips,
        format: desc.format,
        samples: desc.samples,
        swizzle: desc.swizzle.0,
    }
}

/// The engine's layout of a Rust plane description (addressable or not),
/// `None` if it refuses it. Tests only: production takes the engine's own
/// plane (`first_plane`, TEXTURE.NUKE P0.3).
#[cfg(test)]
pub(crate) fn layout(desc: &Desc) -> Option<Box<WtlLayout>> {
    let mut layout = Box::<WtlLayout>::default();
    // SAFETY: a borrowed description and an out value of ours.
    let rc = unsafe { wombatvi_wtl_layout_v1(&WtlDesc::of(desc), &mut *layout) };
    (rc == OK).then_some(layout)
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
    status(rc)
}

/// TEXTURE.NUKE P0.3: what [`detile`] would refuse before writing, for a
/// texture of `tiled` bytes into `linear` bytes, by the engine with no
/// buffers (`wombatvi_wtl_detile_check_v1`, which the detile itself runs
/// first). Replaces the Rust `Layout::detile_check` in production.
pub(crate) fn detile_check(
    layout: &WtlLayout,
    tiled: usize,
    mip: u32,
    slice: u32,
    linear: usize,
    row_pitch: usize,
    depth_pitch: usize,
) -> Result<(), Error> {
    let (Ok(mip), Ok(slice)) = (i32::try_from(mip), i32::try_from(slice)) else {
        return Err(Error::Invalid);
    };
    let len = |n: usize| i64::try_from(n).unwrap_or(i64::MAX);
    // SAFETY: a borrowed layout; only lengths are passed.
    let rc = unsafe {
        wombatvi_wtl_detile_check_v1(layout, mip, slice, len(tiled), len(linear), len(row_pitch), len(depth_pitch))
    };
    status(rc)
}

/// TEXTURE.NUKE P0.3: the bytes of the texture from the start of level
/// `first` to its end (the guest memory a host copy from that level reads),
/// by the engine; as `Layout::bytes_from`: the whole size for level 0, a
/// level outside, arrays, 3D, thick and multisampled layouts.
pub(crate) fn bytes_from(layout: &WtlLayout, first: u32) -> u64 {
    let first = i32::try_from(first).unwrap_or(i32::MAX);
    // SAFETY: a borrowed layout.
    u64::try_from(unsafe { wombatvi_wtl_bytes_from_v1(layout, first) }).unwrap_or(layout.size)
}

fn status(rc: i32) -> Result<(), Error> {
    match rc {
        OK => Ok(()),
        INVALID => Err(Error::Invalid),
        UNSUPPORTED => Err(Error::Unsupported),
        CAPACITY => Err(Error::TooSmall),
        _ => Err(Error::Invalid),
    }
}

fn len(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// TEXTURE.NUKE P0.8: one plane of a title texture as the Fortran engine
/// addresses it, for copies between title memory and linear rows (texture
/// readback, `xg_xs.dll`). With the console's pipe count (8 Series S, 32
/// Series X) the one render XOR layout is addressed too (a 256x256 R32
/// `SW_64KB_R_X` plane; Rust `Layout::configure_render_xor`); for any other
/// layout the pipes are ignored, as there.
pub struct TitleLayout {
    pub(crate) layout: Box<WtlLayout>,
    pipes: i32,
}

impl TitleLayout {
    pub(crate) fn new(layout: Box<WtlLayout>, pipes: u32) -> Self {
        let mut this = TitleLayout { layout, pipes: 0 };
        let pipes = i32::try_from(pipes).unwrap_or(0);
        let mut at = 0i64;
        // SAFETY: a borrowed layout and an out value.
        if pipes != 0 && unsafe { wombatvi_wtl_render_xor_offset_v1(&*this.layout, pipes, 0, 0, 0, &mut at) } == OK {
            this.pipes = pipes;
        }
        this
    }

    /// Whether [`Self::offset`] and the copies work (as Rust `addressable`).
    pub fn addressable(&self) -> bool {
        self.pipes != 0 || self.layout.pattern != PAT_NONE
    }

    /// Whether this is the render XOR layout.
    pub fn render_xor(&self) -> bool {
        self.pipes != 0
    }

    /// Byte offset of element (`x`, `y`) of `mip` in slice or depth `z`.
    pub fn offset(&self, mip: u32, x: u32, y: u32, z: u32) -> Result<u64, Error> {
        let c = |v: u32| i32::try_from(v).map_err(|_| Error::Invalid);
        let (mip, x, y, z) = (c(mip)?, c(x)?, c(y)?, c(z)?);
        let mut at = 0i64;
        // SAFETY: a borrowed layout and an out value.
        let rc = unsafe {
            if self.pipes != 0 {
                if mip != 0 {
                    return Err(Error::Invalid);
                }
                wombatvi_wtl_render_xor_offset_v1(&*self.layout, self.pipes, x, y, z, &mut at)
            } else {
                wombatvi_wtl_offset_v1(&*self.layout, mip, x, y, z, &mut at)
            }
        };
        status(rc).map(|()| at as u64)
    }

    /// Subresource (`mip`, `slice`) of `tiled` (the plane from its start)
    /// into linear rows (as Rust `Layout::detile`).
    pub fn detile(&self, tiled: &[u8], mip: u32, slice: u32, linear: &mut [u8], row_pitch: usize, depth_pitch: usize) -> Result<(), Error> {
        if self.pipes == 0 {
            return detile(&self.layout, tiled, mip, slice, linear, row_pitch, depth_pitch);
        }
        let (Ok(mip), Ok(slice)) = (i32::try_from(mip), i32::try_from(slice)) else {
            return Err(Error::Invalid);
        };
        // SAFETY: borrowed buffers with their lengths; the engine reads `tiled` only.
        status(unsafe {
            wombatvi_wtl_render_xor_detile_v1(&*self.layout, self.pipes, mip, slice, tiled.as_ptr(), len(tiled.len()),
                linear.as_mut_ptr(), len(linear.len()), len(row_pitch))
        })
    }

    /// Linear rows into subresource (`mip`, `slice`) of `tiled` (as Rust
    /// `Layout::tile`); bytes the subresource does not cover are kept.
    pub fn tile(&self, tiled: &mut [u8], mip: u32, slice: u32, linear: &[u8], row_pitch: usize, depth_pitch: usize) -> Result<(), Error> {
        let (Ok(mip), Ok(slice)) = (i32::try_from(mip), i32::try_from(slice)) else {
            return Err(Error::Invalid);
        };
        // SAFETY: borrowed buffers with their lengths; the engine checks every
        // copy against them and reads `linear` only.
        status(unsafe {
            if self.pipes != 0 {
                wombatvi_wtl_render_xor_tile_v1(&*self.layout, self.pipes, mip, slice, linear.as_ptr(), len(linear.len()),
                    tiled.as_mut_ptr(), len(tiled.len()), len(row_pitch))
            } else {
                wombatvi_wtl_tile_v1(&*self.layout, mip, slice, linear.as_ptr(), len(linear.len()), tiled.as_mut_ptr(),
                    len(tiled.len()), len(row_pitch), len(depth_pitch))
            }
        })
    }
}
/// One mip of a [`TitleLayout`] (as Rust `texture::Mip`): extent in
/// elements, pitch, padded rows and depth, offset, and where a tail mip lies
/// in the tail block (`tail`: offset, x, y).
#[derive(Clone, Copy, Debug)]
pub struct TitleMip {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub pitch: u32,
    pub rows: u32,
    pub depth_pitch: u32,
    pub offset: u64,
    pub tail: Option<(u32, u32, u32)>,
}

impl TitleLayout {
    pub fn size(&self) -> u64 {
        self.layout.size
    }
    pub fn alignment(&self) -> u64 {
        self.layout.alignment
    }
    pub fn slice_size(&self) -> u64 {
        self.layout.slice_size
    }
    pub fn slices(&self) -> u32 {
        self.layout.slices
    }
    /// Block extent in elements (x, y, z).
    pub fn block(&self) -> [u32; 3] {
        self.layout.block
    }
    pub fn thick(&self) -> bool {
        self.layout.thick != 0
    }
    pub fn first_tail_mip(&self) -> u32 {
        self.layout.first_tail_mip
    }
    pub fn element_bytes(&self) -> u32 {
        self.layout.desc.element_bytes
    }
    /// Texels per element side (4 for BC).
    pub fn texel_block(&self) -> u32 {
        self.layout.desc.texel_block
    }
    pub fn samples(&self) -> u32 {
        self.layout.desc.samples
    }
    pub fn swizzle(&self) -> u32 {
        self.layout.desc.swizzle
    }
    pub fn mip_count(&self) -> u32 {
        self.layout.mips.min(16)
    }
    pub fn mip(&self, i: u32) -> Option<TitleMip> {
        (i < self.mip_count()).then(|| {
            let m = self.layout.mip[i as usize];
            TitleMip {
                width: m.width,
                height: m.height,
                depth: m.depth,
                pitch: m.pitch,
                rows: m.rows,
                depth_pitch: m.depth_pitch,
                offset: m.offset,
                tail: (m.in_tail != 0).then_some((m.tail_offset, m.tail_x, m.tail_y)),
            }
        })
    }
}

/// One plane of a [`TitleTexture`]: from the texture's start; `stencil`
/// for the console's separate stencil plane.
pub struct TitlePlane {
    pub offset: u64,
    pub stencil: bool,
    pub layout: TitleLayout,
}

/// TEXTURE.NUKE P0.8: a title texture as the console lays it out, by the
/// Fortran engine (`wombatvi_wtl_planes_v1`; as Rust `Texture::new`, parity:
/// `fortran_planes_equal_the_rust_texture_for_random_descriptions`).
pub struct TitleTexture {
    pub size: u64,
    pub alignment: u64,
    pub planes: Vec<TitlePlane>,
}

/// [`TitleTexture`] of `desc`, `None` where the engine refuses it.
pub fn title_texture(desc: &wombatvi_formats::texture::TextureDesc) -> Option<TitleTexture> {
    let texture = texture_desc(desc);
    let mut room = [WtlPlane::default(); 2];
    let (mut count, mut size, mut alignment) = (0i32, 0u64, 0u64);
    // SAFETY: a borrowed description and room for two planes.
    let rc = unsafe { wombatvi_wtl_planes_v1(&texture, room.as_mut_ptr(), 2, &mut count, &mut size, &mut alignment) };
    let count = usize::try_from(count).ok().filter(|&n| rc == OK && (1..=2).contains(&n))?;
    let planes = room[..count]
        .iter()
        .map(|p| TitlePlane { offset: p.offset, stencil: p.stencil != 0, layout: TitleLayout::new(Box::new(p.layout), 0) })
        .collect();
    Some(TitleTexture { size, alignment, planes })
}
/// TEXTURE.NUKE P0.8: the hybrid detile executor's row and run lists for
/// (`mip`, `slice`) by the Fortran engine (`wombatvi_wtl_detile_plan_v1`),
/// as Rust `Layout::detile_lists`; `None` where it makes no plan.
/// The production source of the opt-in hybrid plan (`texture::plans`),
/// 2026-12-11; Rust `detile_lists` is the test reference.
#[cfg(any(test, feature = "hybrid-preload"))]
pub(crate) fn detile_plan_lists(layout: &WtlLayout, mip: u32, slice: u32) -> Option<(Vec<u64>, Vec<[u64; 2]>)> {
    let m = layout.mip.get(mip as usize)?;
    // The engine refuses extents over 16384 (as Rust `detile_geometry`):
    // refused here too, before any room is allocated for them.
    if m.width > PLAN_EXTENT || m.height > PLAN_EXTENT {
        return None;
    }
    let (mip, slice) = (i32::try_from(mip).ok()?, i32::try_from(slice).ok()?);
    // Capacity only: the engine writes the first `n_rows`/`n_runs` entries
    // and nothing is read before that (no zeroing of unused room). The
    // capacities passed are the requested ones (at most 16384), not
    // `capacity()`, which may be larger.
    let (rows_cap, runs_cap) = (m.height.max(1), m.width.max(1));
    let mut rows: Vec<u64> = Vec::with_capacity(rows_cap as usize);
    let mut runs: Vec<[u64; 2]> = Vec::with_capacity(runs_cap as usize);
    let (mut n_rows, mut n_runs) = (0i32, 0i32);
    // SAFETY: a borrowed layout; the pointers have room for the capacities passed.
    let rc = unsafe {
        wombatvi_wtl_detile_plan_v1(layout, mip, slice, rows.as_mut_ptr(), rows_cap as i32, runs.as_mut_ptr().cast(),
            runs_cap as i32, &mut n_rows, &mut n_runs)
    };
    let (n_rows, n_runs) = (usize::try_from(n_rows).ok()?, usize::try_from(n_runs).ok()?);
    if rc != OK || n_rows > rows_cap as usize || n_runs > runs_cap as usize {
        return None;
    }
    // SAFETY: the engine wrote exactly these many entries (checked against the room).
    unsafe {
        rows.set_len(n_rows);
        runs.set_len(n_runs);
    }
    Some((rows, runs))
}

/// The plan ABI called with caller-chosen capacities (P0.8 boundary tests):
/// (status, rows written, runs written, rows, runs). Room beyond the
/// capacities passed is filled with a guard value the engine must not touch.
#[cfg(all(test, feature = "hybrid-preload"))]
pub(crate) fn detile_plan_raw(layout: &WtlLayout, mip: i32, slice: i32, rows_cap: i32, runs_cap: i32) -> (i32, i32, i32, Vec<u64>, Vec<[u64; 2]>) {
    const GUARD: u64 = 0xdead_beef_feed_f00d;
    let mut rows = vec![GUARD; rows_cap.max(0) as usize + 8];
    let mut runs = vec![[GUARD; 2]; runs_cap.max(0) as usize + 8];
    let (mut n_rows, mut n_runs) = (-7i32, -7i32);
    // SAFETY: each array has room for more than the capacity passed.
    let rc = unsafe {
        wombatvi_wtl_detile_plan_v1(layout, mip, slice, rows.as_mut_ptr(), rows_cap, runs.as_mut_ptr().cast(), runs_cap, &mut n_rows, &mut n_runs)
    };
    (rc, n_rows, n_runs, rows, runs)
}
