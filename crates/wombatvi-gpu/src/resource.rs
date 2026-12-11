//! Heaps, committed and placed resources, and resource sizes.
//!
//! Heaps and resources are host memory and a resource's GPU address is its
//! CPU address, as on the console; textures also get a host copy, and
//! buffers a host copy when a draw reads them (`shadow`).
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::alloc::{Layout, alloc_zeroed, dealloc};
use std::ffi::c_void;
use std::ptr::NonNull;

use wombatvi_formats::texture;

use crate::object::{
    self, E_INVALIDARG, E_OUTOFMEMORY, HEAP, HRESULT, Iid, Object, RESOURCE, S_OK, Table, This,
    guid,
};

/// The interfaces every device child also answers for.
pub(crate) const PAGEABLE_IIDS: [Iid; 3] = [
    guid(
        0x63ee58fb,
        0x1268,
        0x4835,
        [0x86, 0xda, 0xf0, 0x08, 0xce, 0x62, 0xf0, 0xd6],
    ),
    guid(
        0x905db94b,
        0xa00c,
        0x4140,
        [0x9d, 0xf5, 0x2b, 0x64, 0xca, 0x9e, 0xa3, 0x57],
    ),
    guid(
        0xc4fec28f,
        0x7966,
        0x4e95,
        [0x9f, 0x94, 0xf4, 0x31, 0xcb, 0x56, 0xc3, 0xb8],
    ),
];
const HEAP_IIDS: [Iid; 4] = [
    guid(
        0x6b3b2502,
        0x6e51,
        0x45b3,
        [0x90, 0xee, 0x98, 0x84, 0x26, 0x5e, 0x8d, 0xf3],
    ),
    PAGEABLE_IIDS[0],
    PAGEABLE_IIDS[1],
    PAGEABLE_IIDS[2],
];
const RESOURCE_IIDS: [Iid; 4] = [
    guid(
        0x696442be,
        0xa72e,
        0x4059,
        [0xbc, 0x79, 0x5b, 0x5c, 0x98, 0x04, 0x0f, 0xad],
    ),
    PAGEABLE_IIDS[0],
    PAGEABLE_IIDS[1],
    PAGEABLE_IIDS[2],
];

const KIB_64: u64 = 64 << 10;
const MIB_4: u64 = 4 << 20;

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct HeapProperties {
    kind: u32,
    cpu_pages: u32,
    pool: u32,
    creation_nodes: u32,
    visible_nodes: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct HeapDesc {
    size: u64,
    properties: HeapProperties,
    alignment: u64,
    flags: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct ResourceDesc {
    dimension: u32,
    alignment: u64,
    width: u64,
    height: u32,
    depth_or_array_size: u16,
    mip_levels: u16,
    format: u32,
    sample_count: u32,
    sample_quality: u32,
    layout: u32,
    flags: u32,
}

#[cfg(windows)]
impl ResourceDesc {
    /// The texture of this one's levels from `base` on.
    fn level_from(&self, base: u32) -> ResourceDesc {
        let mut d = *self;
        if base > 0 {
            d.width = (d.width >> base).max(1);
            d.height = (d.height >> base).max(1);
            d.mip_levels -= base as u16;
        }
        d
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AllocationInfo {
    size: u64,
    alignment: u64,
}

const _: () = assert!(size_of::<HeapProperties>() == 20);
const _: () = assert!(size_of::<HeapDesc>() == 48);
const _: () = assert!(size_of::<ResourceDesc>() == 56);

const BUFFER: u32 = 1;
const TEXTURE_3D: u32 = 4;

/// Bytes per element and the element's width in texels (4 for block
/// compression), by DXGI format number. `None` for 1-bit and video
/// formats. The console adds 116/117 (10-bit float color), 118-120 (16-bit
/// depth with 8-bit stencil, two planes: 3 bytes per texel), 189 (signed
/// 10-bit color), 190 (two 4-bit channels) and 191 (24/8 color).
/// TEXTURE.NUKE P0.1: the table is native (`native/texture_layout/
/// texture_format.f90`, fixture `rta_texture_format`).
pub(crate) fn element(format: u32) -> Option<(u64, u64)> {
    let format = i32::try_from(format).ok()?;
    let mut out = [0i32; 4];
    // SAFETY: four writable words; the table has no other effect.
    (unsafe { wombatvi_wtl_format_v1(format, &mut out) } == 0).then(|| (out[0] as u64, out[1] as u64))
}

// The native format table: host bytes, texels per edge, console
// first-plane bytes (0: none), separate console stencil plane.
#[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
unsafe extern "C" {
    fn wombatvi_wtl_format_v1(dxgi: i32, out: &mut [i32; 4]) -> i32;
}

/// The native table's console plane, as `wombatvi_formats::texture::format`
/// has it (pinned by `format_table_matches_formats`).
#[cfg(test)]
fn console_plane(format: u32) -> Option<(u32, u32, bool)> {
    let mut out = [0i32; 4];
    // SAFETY: as in `element`.
    let ok = unsafe { wombatvi_wtl_format_v1(format as i32, &mut out) } == 0;
    (ok && out[2] != 0).then(|| (out[2] as u32, out[1] as u32, out[3] != 0))
}

/// A texture's layout in console memory, as the console's layout library
/// gives it (`wombatvi-hle`'s `xg` serves the same): the description's
/// layout field is `0x100 | swizzle mode`, 1 linear, 0 the library's pick.
#[cfg(test)]
pub(crate) fn texture_layout(desc: &ResourceDesc) -> Option<texture::Texture> {
    texture::Texture::new(&texture_desc(desc)?).ok()
}

/// TEXTURE.NUKE P0.3: the Fortran engine's layout of the first data plane
/// of [`texture_layout`] and the number of planes (`wtl::first_plane`); the
/// production source of mip, pitch and read-span arithmetic.
pub(crate) fn native_layout(desc: &ResourceDesc) -> Option<(Box<crate::texture::wtl::WtlLayout>, usize)> {
    crate::texture::wtl::first_plane(&texture_desc(desc)?)
}

/// What the upload can read (`crate::texture` `staging`): a console layout
/// the engine takes, in no XOR mode. TEXTURE.NUKE P0.3: from the engine's
/// plane 0 (was `texture_layout`'s; parity: `read_from_equals_the_rust_rule`).
fn upload_readable(desc: &ResourceDesc) -> bool {
    native_layout(desc).is_some_and(|(l, _)| !texture::Swizzle(l.desc.swizzle).xor())
}

/// The console texture description of a resource description (see
/// [`texture_layout`]), `None` for what has no console layout.
fn texture_desc(desc: &ResourceDesc) -> Option<texture::TextureDesc> {
    use texture::{Dimension, Swizzle, TextureDesc};
    const TEXTURE_1D: u32 = 2;
    const TEXTURE_2D: u32 = 3;
    const RENDER_TARGET: u32 = 1;
    const DEPTH: u32 = 2;
    let dimension = match desc.dimension {
        TEXTURE_1D => Dimension::Tex1d,
        TEXTURE_2D => Dimension::Tex2d,
        TEXTURE_3D => Dimension::Tex3d,
        _ => return None,
    };
    let swizzle = match desc.layout {
        0 if dimension == Dimension::Tex1d => Swizzle::LINEAR,
        0 if desc.flags & DEPTH != 0 => Swizzle::SW_64KB_Z_X,
        0 if desc.flags & RENDER_TARGET != 0 => Swizzle::SW_64KB_R_X,
        0 => Swizzle::SW_4KB_S,
        1 => Swizzle::LINEAR,
        l if l & !0xff == 0x100 => Swizzle(l & 0xff),
        _ => return None,
    };
    Some(TextureDesc {
        dimension,
        width: u32::try_from(desc.width).ok()?,
        height: desc.height,
        depth_or_array: u32::from(desc.depth_or_array_size),
        mips: u32::from(desc.mip_levels),
        format: desc.format,
        samples: desc.sample_count.max(1),
        swizzle,
    })
}

/// Bytes and alignment a resource takes: buffers their width (64 KiB
/// aligned), textures their console layout (formats it does not know:
/// every mip of every array slice and sample, packed, 64 KiB aligned),
/// rounded up to the alignment.
fn footprint(desc: &ResourceDesc) -> Option<AllocationInfo> {
    // TEXTURE.NUKE P0.3: the planes (depth, then the console's separate
    // stencil plane), their total size and alignment come from the Fortran
    // layout engine (`wombatvi_wtl_planes_v1`).
    if desc.dimension != BUFFER
        && let Some((size, layout_alignment)) = texture_desc(desc).and_then(|t| crate::texture::wtl::extent(&t))
    {
        // As the console: the layout's own alignment unless more is asked
        // (4 KiB for 4 KiB modes, where PC says 64 KiB).
        // The title keeps these sizes in its texture tables, and its streaming
        // asserts when they disagree with the streamed layout.
        let alignment = desc.alignment.max(layout_alignment);
        if !alignment.is_power_of_two() {
            return None;
        }
        return Some(AllocationInfo {
            size: size.checked_next_multiple_of(alignment)?,
            alignment,
        });
    }
    let bytes = if desc.dimension == BUFFER {
        desc.width
    } else {
        let (element, block) = element(desc.format)?;
        let (depth, slices) = if desc.dimension == TEXTURE_3D {
            (u64::from(desc.depth_or_array_size), 1)
        } else {
            (1, u64::from(desc.depth_or_array_size))
        };
        let height = u64::from(desc.height);
        let mips = mip_count(desc);
        let mut chain = 0u64;
        for mip in 0..mips.min(64) {
            let w = (desc.width >> mip).max(1).div_ceil(block);
            let h = (height >> mip).max(1).div_ceil(block);
            let d = (depth >> mip).max(1);
            chain = chain.checked_add(w.checked_mul(h)?.checked_mul(d)?.checked_mul(element)?)?;
        }
        chain
            .checked_mul(slices)?
            .checked_mul(u64::from(desc.sample_count.max(1)))?
    };
    if bytes == 0 {
        return None;
    }
    let minimum = if desc.sample_count > 1 { MIB_4 } else { KIB_64 };
    let alignment = desc.alignment.max(minimum);
    if !alignment.is_power_of_two() {
        return None;
    }
    Some(AllocationInfo {
        size: bytes.checked_next_multiple_of(KIB_64)?,
        alignment,
    })
}

/// A format as the host has it. The console's 16-bit depth with stencil
/// (and its typeless views) has no PC format: the 24-bit ones stand in.
pub(crate) fn pc_format(format: u32) -> u32 {
    match format {
        118 => 45,
        119 => 46,
        120 => 47,
        other => other,
    }
}

/// The format of a texture the host GPU renders to or writes as unordered
/// access, for the title's `format`. The console's GPU does both with the
/// 16-bit colour formats B5G5R5A1 (86) and B4G4R4A4 (115), and
/// the title has full-screen targets in both; a host that refuses either use
/// (NVIDIA) refused the whole texture, so every pass that wrote it drew
/// nothing. There 8-bit RGBA stands in: the same channels in the same
/// order, every 4-bit level exact and every 5-bit level within 1/510.
/// The title also renders to R9G9B9E5 (67), which no PC GPU does: 16-bit
/// float RGBA stands in, with at least R9G9B9E5's precision and range.
/// The title's pipelines and views of such targets name the stand-in too
/// ([`view_format`], the host view checks).
/// shortcut: copies between such a target and a texture the title fills
/// itself in the 16-bit format are skipped ([`stands_in`]); convert them
/// if a pass turns out to need one.
pub(crate) fn target_format(format: u32) -> u32 {
    const STAND_INS: [(u32, u32); 3] = [(86, 28), (115, 28), (67, 10)];
    let Some(i) = STAND_INS.iter().position(|&(f, _)| f == format) else {
        return format;
    };
    #[cfg(windows)]
    {
        use windows::Win32::Graphics::Direct3D12::*;
        static REFUSED: std::sync::OnceLock<[bool; 3]> = std::sync::OnceLock::new();
        let refused = REFUSED.get_or_init(|| {
            STAND_INS.map(|(f, to)| {
                let Some(host) = crate::host::host() else {
                    return false;
                };
                let mut support = D3D12_FEATURE_DATA_FORMAT_SUPPORT {
                    Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT(f as i32),
                    ..Default::default()
                };
                // SAFETY: a plain query into our own structure.
                let asked = unsafe {
                    host.device.CheckFeatureSupport(
                        D3D12_FEATURE_FORMAT_SUPPORT,
                        (&raw mut support).cast(),
                        size_of_val(&support) as u32,
                    )
                };
                let both = D3D12_FORMAT_SUPPORT1_RENDER_TARGET.0
                    | D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW.0;
                let refused = asked.is_err() || support.Support1.0 & both != both;
                if refused {
                    tracing::info!(format = f, stand_in = to, "the host does not render to this format: a stand-in is used");
                }
                refused
            })
        });
        if refused[i] {
            return STAND_INS[i].1;
        }
    }
    format
}

/// Whether the host copy of the title texture `this` is in a stand-in
/// format ([`target_format`]): its texels are not laid out as the title's.
#[cfg(windows)]
pub(crate) fn stands_in(this: This) -> bool {
    if this.is_null() {
        return false;
    }
    let own = pc_format(resource(this).desc.format);
    target_format(own) != own
        && host_resource(this)
            // SAFETY: a live resource.
            .is_some_and(|host| unsafe { host.GetDesc() }.Format.0 as u32 == target_format(own))
}

/// TEXTURE.NUKE P0.6: whether `this` is a title texture in a format without
/// alpha (R9G9B9E5, 67) whose host copy is in its stand-in, which has alpha
/// ([`target_format`]).
#[cfg(windows)]
pub(crate) fn stands_in_without_alpha(this: This) -> bool {
    !this.is_null() && pc_format(resource(this).desc.format) == 67 && stands_in(this)
}

/// Depth textures the title also asks unordered access for (the console
/// allows both; the host copy loses the unordered access): how many were
/// made, and how often such a texture was bound as the depth target,
/// cleared as depth, and asked for an unordered access view the host could
/// not give. Measured to decide what such textures need (a colour twin, or
/// to be colour textures altogether).
pub(crate) static DEPTH_UNORDERED: [std::sync::atomic::AtomicU64; 4] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// Whether the title asked for both depth and unordered access for `this`.
#[cfg(windows)]
pub(crate) fn depth_and_unordered(this: This) -> bool {
    !this.is_null() && resource(this).desc.flags & 6 == 6
}

/// The colour twin of a depth texture the title also writes as unordered
/// access. The console allows both on one texture; the host gives a depth
/// texture no unordered access, so shaders write a colour texture of the
/// same size and format family instead, and one is copied into the other
/// when a side is used after the other was written
/// (`HostList::twin_use`).
/// shortcut: whole textures are copied, not the mips and slices written.
/// A depth texture with a stencil plane gets a twin for each plane (
/// the title's tiled lighting writes each pixel's material class into
/// the depth plane and masks into the stencil plane, then draws each class
/// with the depth test "equal"): the stencil plane's is copied through a
/// buffer, the depth plane's is drawn into the plane by a pass of ours
/// (`HostList::pass_plane`). Unordered access views of a multisampled
/// texture stay null.
#[cfg(windows)]
pub(crate) struct Twin {
    /// The colour texture and the state it is in, as a host copy's.
    pub(crate) colour: std::sync::Arc<HostTexture>,
    /// Which side lacks what the other was written last, after the lists
    /// submitted so far: bit 0 the depth texture, bit 1 the twin.
    pub(crate) behind: std::sync::atomic::AtomicU32,
    /// For a depth texture with a stencil plane, `colour` is the twin of
    /// that plane (8 bits a texel) and this the buffer the two are copied
    /// through: no colour format shares a family with a depth-stencil
    /// format, but the host copies between a buffer and one plane.
    /// The native COM owner lives with the twin, including when a recorded
    /// host list retains the twin after the guest resource is released.
    pub(crate) through: Option<NativeTexture>,
    /// For a depth texture with a stencil plane: the twin of its depth
    /// plane, 16 bits a texel for the console's 16-bit depth-stencil
    /// formats and a 32-bit float otherwise. No host colour format holds
    /// the bits of a 24-bit depth plane, so the two are not copied: a pass
    /// draws the twin into the plane.
    pub(crate) plane: Option<std::sync::Arc<HostTexture>>,
}

#[cfg(windows)]
impl Drop for Twin {
    fn drop(&mut self) {
        TWINS[0].fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Colour twins alive, depth textures with unordered access left without
/// one, and the copies recorded into depth textures and into twins since
/// the last frame-rate line.
#[cfg(windows)]
pub(crate) static TWINS: [std::sync::atomic::AtomicU64; 4] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// Depth planes drawn from their twins by the pass since the last
/// frame-rate line; and since the start, how often a depth plane's twin
/// lacked what was written to the plane (not given to it), and how often a
/// depth plane was used in the list that had written its twin, before the
/// pass (which runs when the list closes).
#[cfg(windows)]
pub(crate) static PLANES: [std::sync::atomic::AtomicU64; 3] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 3];

/// The colour twin of title texture `this`, if it has one.
#[cfg(windows)]
pub(crate) fn twin(this: This) -> Option<std::sync::Arc<Twin>> {
    if this.is_null() {
        return None;
    }
    hosted(this, true).and_then(|made| made.1)
}

/// The twin's texture, for the unordered access views of `this`.
#[cfg(windows)]
pub(crate) fn twin_resource<'a>(
    this: This,
) -> Option<&'a windows::Win32::Graphics::Direct3D12::ID3D12Resource> {
    if this.is_null() {
        return None;
    }
    let (_, twin) = hosted(this, true)?;
    // SAFETY: as in `host_resource`: the twin lives as long as the host
    // copy, which a depth texture keeps until the title releases it.
    twin.map(|t| unsafe { &*std::ptr::from_ref(t.colour.texture.as_resource()) })
}

/// The texture of the twin of the depth plane of `this`, a depth texture
/// with a stencil plane, for the unordered access views of that plane.
#[cfg(windows)]
pub(crate) fn twin_plane_resource<'a>(
    this: This,
) -> Option<&'a windows::Win32::Graphics::Direct3D12::ID3D12Resource> {
    if this.is_null() {
        return None;
    }
    let (_, twin) = hosted(this, true)?;
    let twin = twin?;
    // SAFETY: as in `twin_resource`.
    twin.plane
        .as_ref()
        .map(|p| unsafe { &*std::ptr::from_ref(p.texture.as_resource()) })
}

/// The colour twin for a texture described by `desc` whose host copy is
/// `depth`, if the title asks for depth and unordered access both and the
/// host can copy between the two: the same size, mips and slices in the
/// depth format's typeless family (R16 for 16-bit depth, R32 for 32-bit),
/// or R8 for the stencil plane of a format that has one, with unordered
/// access only. A format with a stencil plane gets a twin for its depth
/// plane too, R16 for the console's 16-bit depth-stencil formats and R32
/// otherwise. `VICTORY_DEPTH_TWINS=0` makes none (such views stay null),
/// `VICTORY_DEPTH_TWINS=stencil` only those of formats with a stencil
/// plane, `VICTORY_DEPTH_TWINS=nodepth` none for the depth planes of such
/// formats.
#[cfg(windows)]
fn twin_texture(
    desc: &ResourceDesc,
    depth: &windows::Win32::Graphics::Direct3D12::ID3D12Resource,
) -> Option<std::sync::Arc<Twin>> {
    use std::sync::atomic::Ordering::Relaxed;
    use windows::Win32::Graphics::Direct3D12::*;
    const DEPTH_AND_UNORDERED: u32 = 6;
    const UNORDERED: u32 = 4;
    const UNORDERED_ACCESS: u32 = 0x8;
    // R32 and R16 typeless: the families of the depth formats of one plane.
    const ONE_PLANE: [u32; 2] = [39, 53];
    if desc.dimension == BUFFER || desc.flags & DEPTH_AND_UNORDERED != DEPTH_AND_UNORDERED {
        return None;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| wombatvi_formats::switch::normalized("VICTORY_DEPTH_TWINS").map_or(true, |v| v != "0")) {
        return None;
    }
    // R32G8X24 and R24G8 typeless: depth with a stencil plane, whose twin
    // is R8 typeless.
    const WITH_STENCIL: [u32; 2] = [19, 44];
    const R8_TYPELESS: u32 = 60;
    let typeless = family(pc_format(desc.format));
    let stencil = WITH_STENCIL.contains(&typeless);
    static STENCIL_ONLY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let stencil_only = *STENCIL_ONLY
        .get_or_init(|| std::env::var_os("VICTORY_DEPTH_TWINS").is_some_and(|v| v == "stencil"));
    if !stencil && stencil_only {
        return None;
    }
    if !(stencil || ONE_PLANE.contains(&typeless)) || desc.sample_count > 1 {
        TWINS[1].fetch_add(1, Relaxed);
        return None;
    }
    let host = crate::host::host()?;
    let mut d = *desc;
    d.layout = 0;
    d.alignment = 0;
    d.flags = UNORDERED;
    d.format = if stencil { R8_TYPELESS } else { typeless };
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    let mut texture: Option<ID3D12Resource> = None;
    // SAFETY: the description has the host layout, as in `host_texture`;
    // the out pointer is ours.
    let made = unsafe {
        host.device.CreateCommittedResource(
            &heap,
            crate::host::not_resident(),
            (&raw const d).cast(),
            D3D12_RESOURCE_STATES(UNORDERED_ACCESS as i32),
            None,
            &mut texture,
        )
    };
    if let Err(e) = made {
        tracing::warn!(error = %e, desc = ?d, "no colour twin for a depth texture");
    }
    let Some(texture) = texture else {
        TWINS[1].fetch_add(1, Relaxed);
        return None;
    };
    let _ = crate::host::resident(&host.device, &texture);
    crate::host::name(&texture, || {
        format!("depth twin {}x{} f{}", d.width, d.height, d.format)
    });
    // The buffer a stencil plane and its twin are copied through: as big
    // as the plane's mips and slices laid out for a copy (they follow the
    // depth plane's in the texture's subresources).
    let through = if stencil {
        // SAFETY: a live texture.
        let of = unsafe { depth.GetDesc() };
        let planes = u32::from(of.MipLevels) * u32::from(of.DepthOrArraySize);
        let mut bytes = 0;
        // SAFETY: a plain query; the out pointer is ours.
        unsafe {
            host.device.GetCopyableFootprints(
                &of,
                planes,
                planes,
                0,
                None,
                None,
                None,
                Some(&mut bytes),
            );
        }
        let Some(buffer) = host.uav_buffer(bytes) else {
            TWINS[1].fetch_add(1, Relaxed);
            return None;
        };
        Some(NativeTexture::new(buffer))
    } else {
        None
    };
    // The twin of the depth plane of a format with a stencil plane: R16
    // typeless (53) for the console's 16-bit depth-stencil formats (118 to
    // 120), whose shaders write 16-bit steps, R32 typeless (39) otherwise.
    static NO_PLANE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let no_plane = *NO_PLANE
        .get_or_init(|| std::env::var_os("VICTORY_DEPTH_TWINS").is_some_and(|v| v == "nodepth"));
    let plane = if stencil && !no_plane {
        d.format = if (118..=120).contains(&desc.format) {
            53
        } else {
            39
        };
        let mut texture: Option<ID3D12Resource> = None;
        // SAFETY: as for the first twin.
        let made = unsafe {
            host.device.CreateCommittedResource(
                &heap,
                crate::host::not_resident(),
                (&raw const d).cast(),
                D3D12_RESOURCE_STATES(UNORDERED_ACCESS as i32),
                None,
                &mut texture,
            )
        };
        if let Err(e) = made {
            tracing::warn!(error = %e, desc = ?d, "no twin for a depth plane");
        }
        texture.map(|texture| {
            let _ = crate::host::resident(&host.device, &texture);
            crate::host::name(&texture, || {
                format!("depth plane twin {}x{} f{}", d.width, d.height, d.format)
            });
            std::sync::Arc::new(HostTexture::new(texture, UNORDERED_ACCESS))
        })
    } else {
        None
    };
    TWINS[0].fetch_add(1, Relaxed);
    Some(std::sync::Arc::new(Twin {
        colour: std::sync::Arc::new(HostTexture::new(texture, UNORDERED_ACCESS)),
        behind: std::sync::atomic::AtomicU32::new(0),
        through,
        plane,
    }))
}

/// The typeless format of a format's family (itself if it has none).
pub(crate) fn family(format: u32) -> u32 {
    const FAMILIES: [(u32, u32); 22] = [
        (1, 4),
        (5, 8),
        (9, 14),
        (15, 18),
        (19, 22),
        (23, 25),
        (27, 32),
        (33, 38),
        (39, 43),
        (44, 47),
        (48, 52),
        (53, 59),
        (60, 64),
        (70, 72),
        (73, 75),
        (76, 78),
        (79, 81),
        (82, 84),
        (90, 91),
        (92, 93),
        (94, 96),
        (97, 99),
    ];
    match format {
        87 => 90,
        88 => 92,
        f => FAMILIES
            .iter()
            .find(|&&(first, last)| (first..=last).contains(&f))
            .map_or(f, |&(first, _)| first),
    }
}

/// sRGB formats and their linear twins.
pub(crate) const SRGB: [(u32, u32); 3] = [(29, 28), (91, 87), (93, 88)];

/// Views made in another format than their typed host texture's, since the
/// start ([`note_cast`]).
pub(crate) static CAST_VIEWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Notes a `kind` of view ("render target", "shader resource", ...) whose
/// title format `view` is not its typed host texture's `own`: D3D12 has
/// such a view read or write in the texture's format (shader views are
/// given it, `descriptor::host::fits`) or leaves it to the driver (render
/// targets), so an sRGB view of UNORM memory loses its conversion - linear
/// light stored in 8 bits without it keeps few steps in the dark. Each pair
/// is said once, with what the host allows of format casts.
/// shortcut: instrumentation for the posterised colours on NVIDIA
/// (2026-11-26); typeless host textures and the same format pass silently.
#[cfg(windows)]
pub(crate) fn note_cast(kind: &'static str, own: u32, view: u32) {
    if view == 0 || view == own || target_format(view) == own {
        return;
    }
    let typeless = family(own) == own && family(own + 1) == own;
    if typeless {
        return;
    }
    CAST_VIEWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    static SEEN: std::sync::Mutex<std::collections::BTreeSet<(&'static str, u32, u32)>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.len() < 128 && seen.insert((kind, own, view)) {
        let (fully_typed, relaxed) = casting_support();
        tracing::info!(
            kind,
            texture_format = own,
            view_format = view,
            same_family = family(own) == family(view),
            srgb_pair = SRGB.iter().any(|&(s, l)| (s == view && l == own) || (s == own && l == view)),
            host_casts_fully_typed = fully_typed,
            host_relaxed_casts = relaxed,
            "a view in another format than its typed host texture"
        );
    }
}

/// Whether the host may view a typed texture in another format of its
/// family (`CastingFullyTypedFormatSupported`), and in castable formats
/// named at creation (`RelaxedFormatCastingSupported`).
#[cfg(windows)]
pub(crate) fn casting_support() -> (bool, bool) {
    use windows::Win32::Graphics::Direct3D12::*;
    static SUPPORT: std::sync::OnceLock<(bool, bool)> = std::sync::OnceLock::new();
    *SUPPORT.get_or_init(|| {
        let Some(host) = crate::host::host() else {
            return (false, false);
        };
        let mut o3 = D3D12_FEATURE_DATA_D3D12_OPTIONS3::default();
        let mut o12 = D3D12_FEATURE_DATA_D3D12_OPTIONS12::default();
        // SAFETY: feature structures of their sizes.
        let (a, b) = unsafe {
            (
                host.device.CheckFeatureSupport(
                    D3D12_FEATURE_D3D12_OPTIONS3,
                    (&raw mut o3).cast(),
                    size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS3>() as u32,
                ),
                host.device.CheckFeatureSupport(
                    D3D12_FEATURE_D3D12_OPTIONS12,
                    (&raw mut o12).cast(),
                    size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS12>() as u32,
                ),
            )
        };
        let support = (
            a.is_ok() && o3.CastingFullyTypedFormatSupported.as_bool(),
            b.is_ok() && o12.RelaxedFormatCastingSupported.as_bool(),
        );
        tracing::info!(fully_typed = support.0, relaxed = support.1, "host format casting");
        support
    })
}

/// The format a view of a title texture must name when its host copy is
/// typeless (see [`DEPTH_FORMATS`], [`SRGB`]): the title's own; `None` if
/// the host copy is typed.
pub(crate) fn view_format(this: This) -> Option<u32> {
    // First: a view of no resource (a typed null view) has none.
    let host = host_resource(this)?;
    let own = pc_format(resource(this).desc.format);
    // SAFETY: a live resource.
    let format = unsafe { host.GetDesc() }.Format.0 as u32;
    // A stand-in target is typed.
    (format != own && format != target_format(own)).then_some(own)
}

/// Depth formats with their typeless family: depth textures that shaders
/// read are made typeless on the host, which only allows views of
/// typeless depth resources.
pub(crate) const DEPTH_FORMATS: [(u32, u32); 4] = [(20, 19), (40, 39), (45, 44), (55, 53)];

/// Mip levels, the full chain for 0.
fn mip_count(desc: &ResourceDesc) -> u32 {
    let depth = if desc.dimension == TEXTURE_3D {
        u64::from(desc.depth_or_array_size)
    } else {
        1
    };
    match desc.mip_levels {
        0 => {
            64 - desc
                .width
                .max(u64::from(desc.height))
                .max(depth)
                .max(1)
                .leading_zeros()
        }
        n => u32::from(n),
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlacedFootprint {
    pub(crate) offset: u64,
    format: u32,
    width: u32,
    height: u32,
    depth: u32,
    row_pitch: u32,
}

impl PlacedFootprint {
    /// The bytes it spans in a buffer: every row pitched but the last.
    pub(crate) fn bytes(&self) -> Option<u64> {
        let (element, block) = element(self.format)?;
        let lines = u64::from(self.height).div_ceil(block) * u64::from(self.depth);
        let last = u64::from(self.width).div_ceil(block) * element;
        Some(u64::from(self.row_pitch) * lines.saturating_sub(1) + last)
    }

    /// For a read back through a host buffer: this footprint at offset 0
    /// with its rows pitched as the host wants them (multiples of 256
    /// bytes), then the bytes that buffer needs, the bytes of a row, the
    /// rows, and the title's own pitch.
    pub(crate) fn host_rows(&self) -> Option<(PlacedFootprint, [u64; 4])> {
        let (element, block) = element(self.format)?;
        let lines = (u64::from(self.height).div_ceil(block) * u64::from(self.depth)).max(1);
        let row = u64::from(self.width).div_ceil(block) * element;
        let pitch = row.max(1).next_multiple_of(256);
        let host = PlacedFootprint {
            offset: 0,
            row_pitch: u32::try_from(pitch).ok()?,
            ..*self
        };
        Some((host, [pitch * lines, row, lines, u64::from(self.row_pitch)]))
    }
}
const _: () = assert!(size_of::<PlacedFootprint>() == 32);

const NO_FOOTPRINT: PlacedFootprint = PlacedFootprint {
    offset: u64::MAX,
    format: 0,
    width: 0,
    height: 0,
    depth: 0,
    row_pitch: 0,
};

/// One subresource's upload footprint (offset 0), row count and unpadded row size.
fn subresource(desc: &ResourceDesc, index: u32) -> Option<(PlacedFootprint, u32, u64)> {
    const PITCH: u64 = 256;
    if desc.dimension == BUFFER {
        let footprint = PlacedFootprint {
            offset: 0,
            format: 0,
            width: u32::try_from(desc.width).ok()?,
            height: 1,
            depth: 1,
            row_pitch: u32::try_from(desc.width.next_multiple_of(PITCH)).ok()?,
        };
        return (index == 0).then_some((footprint, 1, desc.width));
    }
    let mips = mip_count(desc);
    let slices = if desc.dimension == TEXTURE_3D {
        1
    } else {
        u32::from(desc.depth_or_array_size).max(1)
    };
    let mip = index % mips;
    let plane = index / mips / slices;
    let depth_stencil = matches!(desc.format, 19..=22 | 44..=47);
    // Each plane contains all the mip levels and array slices. Depth and
    // stencil copies use separate formats and 512-byte row alignment.
    let (format, pitch_alignment) = match (depth_stencil, plane) {
        (true, 0) => (39, 512), // DXGI_FORMAT_R32_TYPELESS
        (true, 1) => (60, 512), // DXGI_FORMAT_R8_TYPELESS
        (false, 0) => (desc.format, PITCH),
        _ => return None,
    };
    let (element, block) = element(format)?;
    let width = (desc.width >> mip).max(1).next_multiple_of(block);
    let height = (u64::from(desc.height) >> mip)
        .max(1)
        .next_multiple_of(block);
    let depth = if desc.dimension == TEXTURE_3D {
        (u32::from(desc.depth_or_array_size) >> mip).max(1)
    } else {
        1
    };
    let row_size = width / block * element;
    let footprint = PlacedFootprint {
        offset: 0,
        format,
        width: u32::try_from(width).ok()?,
        height: u32::try_from(height).ok()?,
        depth,
        row_pitch: u32::try_from(row_size.next_multiple_of(pitch_alignment)).ok()?,
    };
    Some((footprint, u32::try_from(height / block).ok()?, row_size))
}

/// Places subresources at 512-byte boundaries in an upload buffer.
/// Row pitch is aligned to 512 bytes for depth/stencil planes and 256 bytes
/// otherwise. Unknown sizes give the documented all-ones values.
pub(crate) extern "system" fn copyable_footprints(
    _: This,
    desc: *const ResourceDesc,
    first: u32,
    count: u32,
    base: u64,
    layouts: *mut PlacedFootprint,
    rows: *mut u32,
    row_sizes: *mut u64,
    total: *mut u64,
) {
    const PLACEMENT: u64 = 512;
    // SAFETY: the title passes a description (null is tolerated).
    let desc = unsafe { desc.as_ref() };
    let mut end = base;
    let mut known = desc.is_some();
    for i in 0..count {
        let one = desc.and_then(|d| subresource(d, first + i));
        let (layout, row_count, row_size) = match one {
            Some((mut footprint, row_count, row_size)) => {
                footprint.offset = end.next_multiple_of(PLACEMENT);
                let pitch = u64::from(footprint.row_pitch);
                let lines = u64::from(row_count) * u64::from(footprint.depth);
                end = footprint.offset + pitch * lines.saturating_sub(1) + row_size;
                (footprint, row_count, row_size)
            }
            None => {
                known = false;
                (NO_FOOTPRINT, u32::MAX, u64::MAX)
            }
        };
        let i = i as usize;
        // SAFETY: each output is null or holds `count` entries.
        unsafe {
            if !layouts.is_null() {
                layouts.add(i).write(layout);
            }
            if !rows.is_null() {
                rows.add(i).write(row_count);
            }
            if !row_sizes.is_null() {
                row_sizes.add(i).write(row_size);
            }
        }
    }
    if !known {
        tracing::warn!(?desc, "no footprint for this resource");
    }
    if !total.is_null() {
        // SAFETY: checked non-null.
        unsafe { total.write(if known { end - base } else { u64::MAX }) };
    }
}

/// Device method: the footprint of resources placed one after another.
/// Returns a 16-byte value, through a hidden first argument. Invalid input
/// gives the documented size `u64::MAX`.
pub(crate) extern "system" fn allocation_info(
    out: *mut AllocationInfo,
    _: This,
    _visible: u32,
    count: u32,
    descs: *const ResourceDesc,
) -> *mut AllocationInfo {
    let descs = if descs.is_null() {
        &[][..]
    } else {
        // SAFETY: the title passes `count` descriptions.
        unsafe { std::slice::from_raw_parts(descs, count as usize) }
    };
    // SAFETY: the caller passes room for the value.
    unsafe { out.write(place(descs.iter(), |_, _| ())) };
    out
}

/// The newer description: the plain one, then a sampler feedback mip
/// region (width, height, depth).
#[repr(C)]
pub(crate) struct ResourceDesc1 {
    desc: ResourceDesc,
    mip_region: [u32; 3],
}
const _: () = assert!(size_of::<ResourceDesc1>() == 72);

/// Where one resource goes in [`allocation_info2`]'s placement.
#[repr(C)]
pub(crate) struct AllocationInfo1 {
    offset: u64,
    alignment: u64,
    size: u64,
}

/// Device method 0x360 (`ID3D12Device8`): [`allocation_info`] for newer
/// descriptions, also telling where each resource goes.
pub(crate) extern "system" fn allocation_info2(
    out: *mut AllocationInfo,
    _: This,
    _visible: u32,
    count: u32,
    descs: *const ResourceDesc1,
    each: *mut AllocationInfo1,
) -> *mut AllocationInfo {
    let descs = if descs.is_null() {
        &[][..]
    } else {
        // SAFETY: the title passes `count` descriptions.
        unsafe { std::slice::from_raw_parts(descs, count as usize) }
    };
    let total = place(descs.iter().map(|d| &d.desc), |i, info| {
        if !each.is_null() {
            // SAFETY: the title passes room for `count` entries.
            unsafe { each.add(i).write(info) };
        }
    });
    // SAFETY: the caller passes room for the value.
    unsafe { out.write(total) };
    out
}

/// Resources placed one after another: the whole footprint, telling `each`
/// where every resource goes. Unknown sizes give the documented `u64::MAX`.
fn place<'a>(
    descs: impl Iterator<Item = &'a ResourceDesc>,
    mut each: impl FnMut(usize, AllocationInfo1),
) -> AllocationInfo {
    let mut total = AllocationInfo {
        size: 0,
        alignment: KIB_64,
    };
    for (i, desc) in descs.enumerate() {
        let Some(one) = footprint(desc) else {
            tracing::warn!(?desc, "no size for this resource");
            each(
                i,
                AllocationInfo1 {
                    offset: u64::MAX,
                    alignment: 0,
                    size: u64::MAX,
                },
            );
            return AllocationInfo {
                size: u64::MAX,
                alignment: 0,
            };
        };
        tracing::debug!(?desc, ?one, "allocation info");
        let offset = total.size.next_multiple_of(one.alignment);
        each(
            i,
            AllocationInfo1 {
                offset,
                alignment: one.alignment,
                size: one.size,
            },
        );
        total.size = offset + one.size;
        total.alignment = total.alignment.max(one.alignment);
    }
    total
}

/// Zeroed host memory standing in for GPU memory.
pub(crate) struct Memory {
    ptr: NonNull<u8>,
    layout: Layout,
    /// Set when the memory came from the title's allocator, with these
    /// allocation attributes (it goes back there).
    attributes: Option<u64>,
}

pub type AllocRoutine = extern "system" fn(usize, u64) -> *mut c_void;
pub type FreeRoutine = extern "system" fn(*mut c_void, u64);
static ALLOCATOR: std::sync::OnceLock<(AllocRoutine, FreeRoutine)> = std::sync::OnceLock::new();

/// Committed resources get their memory from the title's general
/// allocator, as on the console, where titles hook it to place graphics
/// memory themselves (the title places its back buffers in a
/// block of its own and checks they fill it). The runtime names it before
/// the device exists.
pub fn use_allocator(alloc: AllocRoutine, free: FreeRoutine) {
    let _ = ALLOCATOR.set((alloc, free));
}

/// Maps the physical pages behind one range of title memory at another,
/// `(to, from, len)` (`from` 0 unmaps); false on failure.
pub type PageMapper = fn(u64, u64, u64) -> bool;
static PAGE_MAPPER: std::sync::OnceLock<PageMapper> = std::sync::OnceLock::new();

/// The runtime's page mapper, for the queues' page-mapping copies (memory
/// is the runtime's, as on the console).
pub fn use_page_mapper(mapper: PageMapper) {
    let _ = PAGE_MAPPER.set(mapper);
}

/// As a [`PageMapper`], many at once: `(to, from, len)` each, in order.
pub type ManyPageMapper = fn(&[(u64, u64, u64)]) -> bool;

static MANY_PAGE_MAPPER: std::sync::OnceLock<ManyPageMapper> = std::sync::OnceLock::new();

/// The runtime's mapper of many pages at once.
pub fn use_many_page_mapper(mapper: ManyPageMapper) {
    let _ = MANY_PAGE_MAPPER.set(mapper);
}

pub(crate) fn many_page_mapper() -> Option<ManyPageMapper> {
    MANY_PAGE_MAPPER.get().copied()
}

pub(crate) fn page_mapper() -> Option<PageMapper> {
    PAGE_MAPPER.get().copied()
}

/// Allocation attributes for resource memory: allocator id, page size
/// (bits 14-15: 2 MiB pages from 2 MiB up, else 64 KiB), alignment as log2
/// (bits 24-28) and memory type (bits 29-32: write-combined for GPU-only
/// heaps, cacheable for the CPU-visible ones).
/// shortcut: the console runtime's own choice of page size and memory type
/// is not known; this is the plausible one.
fn resource_attributes(info: AllocationInfo, heap_kind: u32) -> u64 {
    const GRAPHICS_ALLOCATOR: u64 = 128 << 16;
    const DEFAULT_HEAP: u32 = 1;
    let pages: u64 = if info.size >= 2 << 20 { 2 } else { 1 };
    let memory: u64 = if heap_kind == DEFAULT_HEAP { 1 } else { 3 };
    let alignment = u64::from(info.alignment.max(1).trailing_zeros());
    GRAPHICS_ALLOCATOR | pages << 14 | alignment << 24 | memory << 29
}

impl Memory {
    /// A committed resource's memory: from the title's allocator if the
    /// runtime named one, else our own; zeroed either way.
    fn for_resource(info: AllocationInfo, heap_kind: u32) -> Result<Memory, HRESULT> {
        let Some(&(alloc, _)) = ALLOCATOR.get() else {
            return Memory::new(info);
        };
        let layout = Layout::from_size_align(info.size as usize, info.alignment as usize)
            .map_err(|_| E_INVALIDARG)?;
        let attributes = resource_attributes(info, heap_kind);
        let ptr =
            NonNull::new(alloc(layout.size(), attributes).cast::<u8>()).ok_or(E_OUTOFMEMORY)?;
        // SAFETY: the allocator handed out `size` bytes.
        unsafe { ptr.as_ptr().write_bytes(0, layout.size()) };
        Ok(Memory {
            ptr,
            layout,
            attributes: Some(attributes),
        })
    }

    /// `size` zeroed bytes aligned to `alignment` (a power of two).
    pub(crate) fn zeroed(size: u64, alignment: u64) -> Result<Memory, HRESULT> {
        Memory::new(AllocationInfo { size, alignment })
    }

    pub(crate) fn address(&self) -> u64 {
        self.ptr.as_ptr() as u64
    }

    fn new(info: AllocationInfo) -> Result<Memory, HRESULT> {
        let layout = usize::try_from(info.size)
            .ok()
            .zip(usize::try_from(info.alignment).ok())
            .filter(|&(size, _)| size > 0)
            .and_then(|(size, align)| Layout::from_size_align(size, align).ok())
            .ok_or(E_INVALIDARG)?;
        // SAFETY: the size is non-zero.
        let ptr = NonNull::new(unsafe { alloc_zeroed(layout) }).ok_or(E_OUTOFMEMORY)?;
        // The big ones are named in the log: the memory line counts our own
        // allocations by size, and these are the title's memory given out
        // of ours (a heap it made through the device, a descriptor heap).
        if info.size >= 32 << 20 {
            tracing::info!(mb = info.size >> 20, at = ?ptr, "memory for the title from our allocator (a heap or a descriptor heap)");
        }
        Ok(Memory {
            ptr,
            layout,
            attributes: None,
        })
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        match (self.attributes, ALLOCATOR.get()) {
            (Some(attributes), Some(&(_, free))) => free(self.ptr.as_ptr().cast(), attributes),
            // SAFETY: allocated in `new` with this layout.
            _ => unsafe { dealloc(self.ptr.as_ptr(), self.layout) },
        }
    }
}

#[repr(C)]
struct Heap {
    object: Object,
    desc: HeapDesc,
    memory: Memory,
}

/// Memory for the title's resource or heap could not be had: named in the
/// log, the first 8 times and every 64th after (the title's ray-tracing
/// structure builder ended runs with "Failed to allocate upload buffer" and
/// nothing of ours said why, foxhound #9).
fn refused(what: &str, hr: HRESULT, size: u64, heap: u32, dimension: u32) {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static TIMES: AtomicU64 = AtomicU64::new(0);
    let n = TIMES.fetch_add(1, Relaxed);
    if n < 8 || n.is_multiple_of(64) {
        tracing::warn!(
            what,
            hresult = format_args!("{:#x}", hr as u32),
            size,
            heap_kind = heap,
            dimension,
            times = n + 1,
            "memory for the title could not be had: refused (heap kinds: 1 default, 2 upload, 3 read-back, 4 custom)"
        );
    }
}

pub(crate) extern "system" fn create_heap(
    _: This,
    desc: *const HeapDesc,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    // SAFETY: the title passes a description (null is tolerated).
    let Some(&desc) = (unsafe { desc.as_ref() }) else {
        return E_INVALIDARG;
    };
    tracing::debug!(
        size = desc.size,
        kind = desc.properties.kind,
        flags = format_args!("{:#x}", desc.flags),
        "heap"
    );
    if desc.alignment != 0 && !desc.alignment.is_power_of_two() {
        return E_INVALIDARG;
    }
    let info = AllocationInfo {
        size: desc.size,
        alignment: desc.alignment.max(KIB_64),
    };
    let memory = match Memory::new(info) {
        Ok(memory) => memory,
        Err(hr) => {
            refused("a heap", hr, desc.size, desc.properties.kind, 0);
            return hr;
        }
    };
    let heap = Box::new(Heap {
        object: Object::new(&HEAP_FUNCTIONS),
        desc,
        memory,
    });
    object::hand_out(HEAP, heap, iid, &HEAP_IIDS, out)
}

extern "system" fn heap_query(this: This, iid: *const Iid, out: *mut This) -> HRESULT {
    object::answer(HEAP, iid, object::is(iid, &HEAP_IIDS).then_some(this), out)
}
extern "system" fn heap_release(this: This) -> u32 {
    object::release_boxed::<Heap>(this)
}
extern "system" fn heap_desc(this: This, out: *mut HeapDesc) {
    if !out.is_null() {
        // SAFETY: `this` is a heap; the title passes room for a description.
        unsafe { out.write((*this.cast::<Heap>()).desc) };
    }
}

#[cfg(windows)]
#[repr(C)]
struct NativeBacking {
    data: *mut u8,
    owner: *mut c_void,
    release: Option<extern "C" fn(*mut c_void)>,
    generation: u64,
}

#[cfg(windows)]
#[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
unsafe extern "C" {
    fn wombatvi_texreg_placed_find_v1(registry: *mut c_void, address: u64, words: *const u32) -> This;
    fn wombatvi_texreg_placed_insert_v1(
        registry: *mut c_void,
        address: u64,
        words: *const u32,
        guest: *mut c_void,
        release: extern "C" fn(*mut c_void),
    ) -> i32;
    #[cfg(feature = "diagnostics")]
    fn wombatvi_texreg_placed_count_v1(registry: *mut c_void) -> u64;
    #[cfg(test)]
    fn wombatvi_texreg_placed_take_v1(registry: *mut c_void, guest: *mut c_void) -> i32;
    fn wtr_backing_init(
        out: *mut NativeBacking,
        base: *mut u8,
        offset: u64,
        owner: *mut c_void,
        release: Option<extern "C" fn(*mut c_void)>,
    );
    fn wtr_backing_drop(backing: *mut NativeBacking);
    fn wtr_com_init(owner: *mut NativeTexture, object: *mut c_void);
    fn wtr_com_drop(owner: *mut NativeTexture);
}

#[cfg(windows)]
impl NativeBacking {
    fn new(backing: Backing) -> Self {
        extern "C" fn free_memory(owner: *mut c_void) {
            // SAFETY: init receives the sole Box reference.
            drop(unsafe { Box::from_raw(owner.cast::<Memory>()) });
        }
        extern "C" fn release_heap(owner: *mut c_void) {
            heap_release(owner.cast());
        }

        let (base, offset, owner, release): (_, _, _, Option<extern "C" fn(*mut c_void)>) =
            match backing {
                Backing::Committed(memory) => {
                    let base = memory.ptr.as_ptr();
                    (base, 0, Box::into_raw(Box::new(memory)).cast(), Some(free_memory))
                }
                Backing::Placed { heap, offset } => {
                    // SAFETY: creation validated the heap and retained one reference.
                    let base = unsafe { (*heap.cast::<Heap>()).memory.ptr.as_ptr() };
                    (base, offset, heap.cast_mut().cast::<c_void>(), Some(release_heap))
                }
                Backing::Address(at) => (at, 0, std::ptr::null_mut(), None),
            };
        let mut backing = std::mem::MaybeUninit::uninit();
        // SAFETY: the native initializer writes the entire record and takes the owner.
        unsafe {
            wtr_backing_init(backing.as_mut_ptr(), base, offset, owner, release);
            backing.assume_init()
        }
    }
}

#[cfg(windows)]
impl Drop for NativeBacking {
    fn drop(&mut self) {
        // SAFETY: this record owns the reference transferred to init.
        unsafe { wtr_backing_drop(self) };
    }
}

/// A resource's memory: its own, or a range of a heap it holds a reference
/// to.
enum Backing {
    Committed(Memory),
    Placed {
        heap: This,
        offset: u64,
    },
    /// Memory the title mapped itself, at this address.
    Address(*mut u8),
}

#[cfg(not(windows))]
impl Drop for Backing {
    fn drop(&mut self) {
        if let Backing::Placed { heap, .. } = *self {
            heap_release(heap);
        }
    }
}

#[cfg(all(windows, feature = "diagnostics"))]
enum BackingDescription {
    Committed(Option<u64>),
    Placed(u64),
    Address,
}

#[repr(C)]
struct Resource {
    object: Object,
    desc: ResourceDesc,
    heap: HeapProperties,
    heap_flags: u32,
    #[cfg(windows)]
    backing: NativeBacking,
    #[cfg(all(windows, feature = "diagnostics"))]
    backing_description: BackingDescription,
    #[cfg(not(windows))]
    backing: Backing,
    /// Textures also live on the host GPU (decision 0007); buffers do not
    /// yet. With, for a depth texture the title also writes as unordered
    /// access, the colour texture shaders write instead ([`Twin`]).
    #[cfg(windows)]
    host: Hosted,
}

#[cfg(windows)]
#[repr(C)]
pub(crate) struct NativeTexture(*mut c_void);

// SAFETY: ID3D12Resource is free-threaded, and the owner pointer is immutable
// until exclusive destruction.
#[cfg(windows)]
unsafe impl Send for NativeTexture {}
#[cfg(windows)]
unsafe impl Sync for NativeTexture {}

#[cfg(windows)]
impl NativeTexture {
    /// Takes `texture`'s COM reference into the native owner (any
    /// `ID3D12Resource`: host textures, staging buffers).
    pub(crate) fn new(texture: windows::Win32::Graphics::Direct3D12::ID3D12Resource) -> Self {
        use windows::core::Interface;
        let mut owner = std::mem::MaybeUninit::uninit();
        // SAFETY: init takes the owned COM reference and initializes the record.
        unsafe {
            wtr_com_init(owner.as_mut_ptr(), texture.into_raw());
            owner.assume_init()
        }
    }

    pub(crate) fn as_resource(&self) -> &windows::Win32::Graphics::Direct3D12::ID3D12Resource {
        use windows::core::Interface;
        // SAFETY: the native record owns a non-null ID3D12Resource for this borrow.
        unsafe { Interface::from_raw_borrowed(&self.0).unwrap_unchecked() }
    }
}

#[cfg(windows)]
impl std::ops::Deref for NativeTexture {
    type Target = windows::Win32::Graphics::Direct3D12::ID3D12Resource;

    fn deref(&self) -> &Self::Target {
        self.as_resource()
    }
}

#[cfg(windows)]
impl Drop for NativeTexture {
    fn drop(&mut self) {
        // SAFETY: this record owns the reference transferred at initialization.
        unsafe { wtr_com_drop(self) };
    }
}

/// A title texture's host copy and the state it is in. The title's barriers
/// name console states (looser than the host's), so we transition from this
/// one. Lists that use the texture hold it until they are reset: the title
/// may release a resource whose commands it recorded but not yet submitted
/// (console memory outlives the object; a host texture must outlive the
/// lists that name it).
#[cfg(windows)]
pub(crate) struct HostTexture {
    pub(crate) texture: NativeTexture,
    pub(crate) state: std::sync::atomic::AtomicU32,
    /// The bytes the host gives it.
    bytes: u64,
    /// Whether its contents come from title memory ([`fills`]): counted in
    /// [`KINDS`] while it lives.
    filled: bool,
    /// Made without memory of its own (`crate::tiles`): the tiles its
    /// levels have been given. Its `bytes` are 0: what it holds of the card
    /// is counted there.
    pub(crate) tiled: Option<crate::tiles::Tiled>,
    /// The title's level its level 0 is ([`held_only`]): larger levels have
    /// no place in it.
    pub(crate) base: u32,
    /// Tells host copies apart that one texture had one after the other.
    pub(crate) serial: u64,
    /// Made in place of one with fewer levels: the slots that show that one
    /// are made again once this one was filled whole.
    pub(crate) grown: std::sync::atomic::AtomicBool,
    /// What the last submitted upload put in it.
    pub(crate) holds: std::sync::Arc<Holds>,
    /// Who makes its first upload (`crate::texture::ahead`).
    pub(crate) ahead: std::sync::atomic::AtomicU8,
    /// The texture's flags (asked once: the runtime takes 100 ns to say, and
    /// every texture of every draw is asked about).
    flags: u32,
}

/// What a host copy was filled with last: the first level of it and the
/// hash of the title memory it was read from.
#[cfg(windows)]
pub(crate) type Holds = std::sync::Mutex<Option<(u32, crate::texture::Digest)>>;

/// [`HostTexture::serial`] of the last one made.
#[cfg(windows)]
static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// What a title texture has on the host: its host copy and, for a depth
/// texture shaders also write, the colour twin.
#[cfg(windows)]
type Made = (std::sync::Arc<HostTexture>, Option<std::sync::Arc<Twin>>);

/// A title texture's host side. The host copy is made when something first
/// uses the texture, not when the title creates it: the title
/// had created 3,871 textures (9.2 GB on the host) before its world's first
/// frame, of which a frame's lists name some hundreds (run 23), on a card
/// with 12 GB. A title texture is memory the title has either way; its host
/// copy is the card's.
#[cfg(windows)]
struct Hosted {
    /// The host copy (and twin) once made. Taken out again only by
    /// [`let_go_idle`] and when the title releases the resource.
    made: std::sync::Mutex<Option<Made>>,
    /// The state and clear value the title created the texture with.
    state: u32,
    clear: Option<[u32; 5]>,
    /// When the host copy was last asked for (`crate::host::moment`),
    /// written under `made`'s lock.
    used: std::sync::atomic::AtomicU64,
    /// The host refused to make it: not tried again.
    refused: std::sync::atomic::AtomicBool,
    /// Its host copy was let go as idle once.
    gone: std::sync::atomic::AtomicBool,
    /// A texture in the native placed-view cache.
    placed: std::sync::atomic::AtomicBool,
    /// The lowest level a view asked for since it had no host copy
    /// ([`want_level`]; `u32::MAX`: none said).
    wanted: std::sync::atomic::AtomicU32,
    /// The next host copy takes the place of one with fewer levels.
    grown: std::sync::atomic::AtomicBool,
}

/// Whether a texture the title places in memory is read, kept and uploaded
/// from the first level its views show on (`VICTORY_HELD_LEVELS=0`: whole,
/// as before). Such a title describes every level of a texture and views it
/// from the first one it holds; the memory of the larger ones is the next
/// texture's, or nothing. Of two recorded world frames the levels some slot
/// shows are 1.2 and 1.6 GB of the 6.3 and 6.7 GB of such host copies, and
/// most of what was found "changed" and uploaded again was other textures'
/// bytes.
#[cfg(windows)]
pub(crate) fn held_only() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        wombatvi_formats::switch::default_on("VICTORY_HELD_LEVELS") && !crate::tiles::wanted()
    })
}

/// The first level a placed texture's view shows: of views of one 2D
/// texture (the others show whole textures). After victory-amd 4436f8f1.
pub(crate) fn first_mip(view: &[u32]) -> u32 {
    const TEXTURE_2D_VIEW: u32 = 4;
    match *view {
        [_, TEXTURE_2D_VIEW, _, _, first, ..] => first.min(15),
        _ => 0,
    }
}

/// The level from which on a texture of layout `layout` is read for a view
/// that starts at `first`: the smallest levels share a block and are read
/// together; 0 where the larger ones lie between the smaller ones.
/// TEXTURE.NUKE P0.3: on the Fortran engine's layout (it replaced the Rust
/// `Layout`; `read_from_equals_the_rust_rule` pins the two).
pub(crate) fn read_from(layout: &crate::texture::wtl::WtlLayout, first: u32) -> u32 {
    if layout.slices != 1 || layout.mips == 0 {
        return 0;
    }
    let first = first.min(layout.first_tail_mip).min(layout.mips - 1);
    if crate::texture::wtl::bytes_from(layout, first) < layout.size { first } else { 0 }
}

/// The level a host copy begins at for views that start at `first`: one the
/// host can have as a texture's level 0 ([`read_from`]; block-compressed
/// formats in whole blocks).
#[cfg(windows)]
fn base_level(desc: &ResourceDesc, first: u32) -> u32 {
    const TEXTURE_2D: u32 = 3;
    if first == 0
        || !fills(desc)
        || desc.dimension != TEXTURE_2D
        || desc.depth_or_array_size != 1
        || desc.mip_levels <= 1
        || desc.sample_count > 1
    {
        return 0;
    }
    let Some((layout, 1)) = native_layout(desc) else {
        return 0;
    };
    if texture::Swizzle(layout.desc.swizzle).xor() {
        return 0;
    }
    let block = u64::from(layout.desc.texel_block.max(1));
    let mut base = read_from(&layout, first).min(u32::from(desc.mip_levels) - 1);
    let whole = |side: u64| side != 0 && side.is_multiple_of(block);
    while base > 0 && !(whole(desc.width >> base) && whole(u64::from(desc.height) >> base)) {
        base -= 1;
    }
    base
}

/// The bytes of title memory a placed texture with the resource description
/// `desc` is read from for a view that starts at level `first`; `None` as
/// [`placed_bytes`]. Remembered: asked for every slot that is looked at.
#[cfg(windows)]
pub(crate) fn placed_bytes_from(desc: &[u32; 14], first: u32) -> Option<u64> {
    if first == 0 || !held_only() {
        return placed_bytes(desc);
    }
    type Known = std::collections::HashMap<([u32; 14], u32), Option<u64>>;
    thread_local! {
        static KNOWN: std::cell::RefCell<Known> = std::cell::RefCell::default();
    }
    KNOWN.with(|known| {
        *known.borrow_mut().entry((*desc, first)).or_insert_with(|| {
            let whole = placed_bytes(desc)?;
            // SAFETY: 56 bytes in the description's layout.
            let d = unsafe { desc.as_ptr().cast::<ResourceDesc>().read_unaligned() };
            let Some((layout, 1)) = native_layout(&d) else {
                return Some(whole);
            };
            Some(crate::texture::wtl::bytes_from(&layout, read_from(&layout, first)).min(whole))
        })
    })
}

/// Host copies replaced by ones with more levels, for as long as a thread
/// that asked for one may still be about to record its use
/// ([`host_resource`]): when, and the copy.
#[cfg(windows)]
static REPLACED: std::sync::Mutex<Vec<(u64, Made)>> = std::sync::Mutex::new(Vec::new());

/// Since the start: host copies made with a first level other than the
/// title's, and their bytes; host copies replaced by one with more levels;
/// bytes of title memory such copies' textures take whole.
#[cfg(windows)]
pub(crate) static HELD: [std::sync::atomic::AtomicU64; 4] = [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// A view of the placed texture `this` that starts at level `first` is made
/// or brought up to date: a host copy without that level is replaced by one
/// with it (made and filled at the next use; the slots that show the old
/// one go on showing it until that is done).
#[cfg(windows)]
pub(crate) fn want_level(this: This, first: u32) {
    use std::sync::atomic::Ordering::Relaxed;
    if this.is_null() || !held_only() {
        return;
    }
    let r = resource(this);
    if r.desc.dimension == BUFFER || !r.host.placed.load(Relaxed) {
        return;
    }
    let mut made = r.host.made.lock().unwrap_or_else(|e| e.into_inner());
    let Some((host, _)) = made.as_ref() else {
        r.host.wanted.fetch_min(first, Relaxed);
        return;
    };
    if host.base == 0 || host.base <= base_level(&r.desc, first) {
        return;
    }
    r.host.wanted.store(first, Relaxed);
    // Under the lock, as in `let_go_idle`.
    crate::texture::unstage(this);
    r.host.grown.store(true, Relaxed);
    HELD[2].fetch_add(1, Relaxed);
    if let Some(old) = made.take() {
        REPLACED.lock().unwrap_or_else(|e| e.into_inner()).push((crate::host::moment(), old));
    }
}

/// Counts for the memory line: host copies of textures the title fills
/// alive and their bytes; such copies let go as idle since the start and
/// their bytes; made again after that and their bytes; and host copies made
/// since the start.
#[cfg(windows)]
pub(crate) static KINDS: [std::sync::atomic::AtomicU64; 7] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 7];

/// Every title texture alive (not buffers), by address: for the sweep and
/// the memory line. A texture leaves the table before it is freed.
#[cfg(windows)]
static TEXTURES: std::sync::Mutex<std::collections::BTreeSet<usize>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

#[cfg(windows)]
fn textures() -> std::sync::MutexGuard<'static, std::collections::BTreeSet<usize>> {
    TEXTURES.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the native texture registry ([`crate::texture::registry`]) compares
/// of a texture described by `desc`: its alias matching (`alias_of`) and its
/// diagnostics. `element` is bytes * 16 + texels per element (0: unknown).
#[cfg(windows)]
pub(crate) fn registry_shape(desc: &ResourceDesc) -> crate::texture::registry::Shape {
    let element = element(desc.format).map_or(0, |(bytes, texels)| (bytes * 16 + texels) as u32);
    crate::texture::registry::Shape::new(
        desc.dimension,
        desc.width,
        desc.height,
        u32::from(desc.depth_or_array_size),
        u32::from(desc.mip_levels),
        desc.format,
        desc.sample_count,
        desc.flags,
        element,
        target_format(desc.format) == desc.format,
    )
}

/// For `this`, a texture made for a view the title placed in memory
/// ([`texture_at`]): the title texture the host writes that lies in the
/// same memory, if there is one of the same size, levels and layers with
/// texels of the same width. The console reads such a texture through the
/// view as it is
/// (the title packs light as R9G9B9E5 into R32_UINT textures
/// with compute shaders, which cannot write R9G9B9E5, and samples them
/// through R9G9B9E5 views placed at the textures' addresses: the sky, the
/// sky and light probes, the bounced light the lighting pass adds). On the
/// host the two are two textures and what the shaders wrote exists in one
/// of them only: the other was filled from title memory, which nothing
/// writes, so everything read through such a view was black.
/// Textures of several levels or layers count too (the screen probes'
/// light atlas has four levels, the camera's sky light cache six layers,
/// the cloud and sky tables are volumes): only textures of one level and
/// one layer were found at first, and the programs behind the others read
/// the title's unwritten memory - the sky light cache's second stage wrote
/// all zeros from a first stage that held light (run 88).
/// Several targets placed at one address (heap aliasing): the one written
/// last is authoritative (RT.A2; the address map this replaced kept only the
/// newest made, and lost the others once that one was released).
/// RT.A3: a view that is not like the target (fewer or other levels, one
/// layer of an array, placed inside the target's memory, another texel
/// layout) is planned by the Fortran layout engine from both guest layouts:
/// each view level and layer whose guest bytes are exactly a target
/// level's and layer's is copied from it (the native executor,
/// `crate::texture::alias`); the others are filled from title memory (outside
/// the target, where it is the contents) or, over the target's bytes with no
/// exact source, said and counted ([`AliasStats`]): no copy keeps their bits.
/// `VICTORY_ALIAS_COPY=0`: none is found, as before; `=1`: only textures
/// of one level and one layer, as at first. `VICTORY_ALIAS_PLAN=FRAN`: like textures only,
/// as before RT.A3 (`TILL` or unset: on; WOMBAT.BOOL).
#[cfg(windows)]
pub(crate) fn alias_of(this: This) -> Option<Alias> {
    use crate::texture::registry::{self, Plan, WtlCopy};
    use std::sync::atomic::Ordering::Relaxed;
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if this.is_null()
        || !*ON.get_or_init(|| wombatvi_formats::switch::normalized("VICTORY_ALIAS_COPY").map_or(true, |v| v != "0"))
    {
        return None;
    }
    static WHOLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let whole =
        *WHOLE.get_or_init(|| wombatvi_formats::switch::normalized("VICTORY_ALIAS_COPY").map_or(true, |v| v != "1"));
    let r = resource(this);
    // A level count of 0 asks for a full chain: not counted here.
    let one = |d: &ResourceDesc| {
        d.dimension != BUFFER
            && d.mip_levels >= 1
            && d.depth_or_array_size >= 1
            && (whole || (d.mip_levels == 1 && d.depth_or_array_size == 1))
            && d.sample_count <= 1
    };
    if !r.host.placed.load(Relaxed) || !fills(&r.desc) || !one(&r.desc) {
        return None;
    }
    let partial = whole && alias_plans();
    let (start, shape) = (r.data() as u64, registry_shape(&r.desc));
    let mut out = [WtlCopy::default(); ALIAS_ENTRIES];
    // The view's guest layout is worked out only when a target is there
    // and is not like it (the common reads have no target or the identity).
    let mut planned = registry::plan(start, &shape, None, whole, partial, &mut out);
    if partial
        && let Plan::Unplanned = planned
        && let Some(guest) = guest_layout(&r.desc)
    {
        planned = registry::plan(start, &shape, Some(&guest), whole, partial, &mut out);
    }
    let (target, count, matched, engine) = match planned {
        Plan::None => return None,
        Plan::Unplanned => {
            ALIAS_STATS.unplanned.fetch_add(1, Relaxed);
            said_once(this, r, "is not like it and has no copy plan (VICTORY_ALIAS_PLAN off, no guest layout, or the layout engine is not built); it is filled from title memory");
            return None;
        }
        Plan::Found { target, count, matched, engine } => (target, count, matched, engine),
    };
    let copies = &out[..count];
    if engine == registry::PLAN_LAYOUT {
        static FIRST: std::sync::Once = std::sync::Once::new();
        FIRST.call_once(|| tracing::info!(matched, parts = count, "alias copy plans: the Fortran layout engine plans views that are not like their target (VICTORY_ALIAS_PLAN)"));
        let n = ALIAS_STATS.layout_plans.fetch_add(1, Relaxed) + 1;
        if n.is_power_of_two() && n >= 1024 {
            let [identity, layout, entries, unplanned] = registry::plan_stats();
            tracing::info!(identity, layout, entries, unplanned, "alias copy plans so far (identity, by the layout engine, entries it matched, targets without a plan)");
        }
    }
    let conflicts = copies.iter().filter(|c| matches!(c.status, registry::CONFLICT | registry::SUB_UNSUPPORTED)).count();
    if conflicts > 0 {
        ALIAS_STATS.conflict_parts.fetch_add(conflicts as u64, Relaxed);
        said_once(this, r, "has levels or layers over its bytes that no copy reproduces bit for bit (another texel layout, or a partial 3D view); they are filled from title memory");
    }
    if matched == 0 {
        return None;
    }
    Some(Alias {
        source: target as This,
        complete: matched == count,
        copies: copies.into(),
    })
}

/// The most view levels times layers a plan covers.
#[cfg(windows)]
const ALIAS_ENTRIES: usize = 256;

/// RT.A3: the target a view the title placed reads ([`alias_of`]) and how.
#[cfg(windows)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Alias {
    /// The authoritative target.
    pub(crate) source: This,
    /// One entry per view level and layer (D3D12 subresource order).
    pub(crate) copies: Box<[crate::texture::registry::WtlCopy]>,
    /// Every level and layer has an exact source: nothing of the view comes
    /// from title memory.
    pub(crate) complete: bool,
}

/// Counters of [`alias_of`] (RT.A3).
#[cfg(windows)]
pub(crate) struct AliasStats {
    pub(crate) layout_plans: std::sync::atomic::AtomicU64,
    pub(crate) conflict_parts: std::sync::atomic::AtomicU64,
    pub(crate) unplanned: std::sync::atomic::AtomicU64,
}

#[cfg(windows)]
pub(crate) static ALIAS_STATS: AliasStats = AliasStats {
    layout_plans: std::sync::atomic::AtomicU64::new(0),
    conflict_parts: std::sync::atomic::AtomicU64::new(0),
    unplanned: std::sync::atomic::AtomicU64::new(0),
};

/// Whether views unlike their target are planned (`VICTORY_ALIAS_PLAN`: on
/// unless `FRAN`; legacy `0` accepted), said once with whether the DLL has the layout
/// engine (`WOMBATVI_FORTRAN_LAYOUT`; without it no plan is made).
#[cfg(windows)]
fn alias_plans() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = !wombatvi_formats::switch::off("VICTORY_ALIAS_PLAN");
        let engine = crate::texture::registry::layout_engine();
        tracing::info!(plans = wombatvi_formats::switch::spelling(on), fortran_layout_engine = engine, "alias copy plans (VICTORY_ALIAS_PLAN=TILL/FRAN; layout engine built: WOMBATVI_FORTRAN_LAYOUT)");
        on
    })
}

/// The guest layout of a texture's first plane, for the layout engine.
#[cfg(windows)]
pub(crate) fn guest_layout(desc: &ResourceDesc) -> Option<crate::texture::registry::WtlDesc> {
    // TEXTURE.NUKE P0.3: the engine's own plane-0 description (equal to the
    // Rust plane's: `read_from_equals_the_rust_rule`).
    native_layout(desc).map(|(l, _)| l.desc)
}

/// Says once per kind of pair (at most 64) what [`alias_of`] found for a view
/// over a target it cannot read whole.
#[cfg(windows)]
fn said_once(this: This, r: &Resource, what: &str) {
    static SAID: std::sync::Mutex<std::collections::BTreeSet<[u32; 6]>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    // The target's shape as the registry keeps it (the target itself may be
    // let go meanwhile on another thread).
    let o = crate::texture::registry::containing(r.data() as u64, crate::texture::registry::TARGET, false)
        .map(|hit| hit.shape)
        .unwrap_or_default();
    let pair = [r.desc.width as u32, r.desc.height, r.desc.format, o.width as u32, o.height, o.format];
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if said.len() < 64 && said.insert(pair) {
        tracing::warn!(
            view = ?this,
            "a placed texture lies where a texture the host writes does, and {what} (width, height, format of each): {pair:?}, levels {} and {}, layers {} and {}",
            r.desc.mip_levels, o.levels, r.desc.depth_or_array_size, o.layers
        );
    }
}
/// Says (once per kind of pair, at most 64 lines) that the texture the
/// title placed at `address` ([`texture_at`]), `this`, lies inside the
/// memory of a texture the host renders to or writes without starting
/// where that texture starts. [`alias_of`] finds only a view at the very
/// start; one placed further in (a level, a layer, a corner of an atlas) is
/// filled from title memory, which the host's writes never reach: what
/// lay there before (another texture's bytes) or zeros. Diagnostics for
/// textures that read as noise or black where the title rendered them.
/// (Every target whose range holds the address counts, the newest written
/// first: the address map this replaced looked at the nearest start below
/// it alone, RT.A2.)
#[cfg(windows)]
fn placed_inside_target(address: u64, this: This) {
    let Some(hit) = crate::texture::registry::containing(address, crate::texture::registry::TARGET, true) else {
        return;
    };
    let (r, o) = (resource(this), hit.shape);
    static SAID: std::sync::Mutex<std::collections::BTreeSet<[u32; 8]>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    let pair = [
        r.desc.width as u32,
        r.desc.height,
        r.desc.format,
        u32::from(r.desc.mip_levels),
        o.width as u32,
        o.height,
        o.format,
        o.levels,
    ];
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if said.len() < 64 && said.insert(pair) {
        tracing::warn!(
            view = ?this,
            texture = format_args!("{:#x}", hit.id),
            offset = format_args!("{:#x}", address - hit.start),
            target_bytes = hit.bytes,
            target_flags = format_args!("{:#x}", o.flags),
            "a placed texture lies inside the memory of a texture the host writes, not at its start: it is filled from title memory, which the host's writes never reach (width, height, format, levels of each): {pair:?}"
        );
    }
}

/// Whether host copies are made on first use. On by default;
/// `VICTORY_LAZY_TEXTURES=0` makes each when the title creates its texture,
/// as before.
#[cfg(windows)]
fn lazy() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::default_on("VICTORY_LAZY_TEXTURES"))
}

/// Whether a texture described by `desc` takes its contents from title
/// memory: one the host neither renders to nor writes (no target, depth or
/// unordered access flag). Its host copy can be made again from that
/// memory; any other texture's contents exist on the host alone.
#[cfg(windows)]
fn fills(desc: &ResourceDesc) -> bool {
    const TARGET_DEPTH_UNORDERED: u32 = 0x7;
    desc.dimension != BUFFER && desc.flags & TARGET_DEPTH_UNORDERED == 0
}

/// Whether the title fills texture `this` itself ([`fills`]).
#[cfg(windows)]
pub(crate) fn title_fills(this: This) -> bool {
    !this.is_null() && fills(&resource(this).desc)
}

/// Whether a texture described by `desc` gets its host copy when a view of
/// it is written into a view heap, instead of on its first use: one the
/// host writes through unordered access alone (no target or depth flag)
/// whose texels take `most` bytes or fewer.
///
/// A host copy is made when a list names its texture. A target or a depth
/// texture is always named, by the list that binds it. A texture written
/// through unordered access may never be: the title's programs can take
/// both the view they write and the view they read from the view heap by an
/// index they read from a buffer, and then no list names it. The terrain's
/// virtual texture does: its page table (256x256 R16_UINT, six levels) is
/// written by the terrain's page-table update and read
/// by the tessellated terrain's pixel program that way. Its slot
/// waited for a whole run and read as nothing, so every lookup gave page 0:
/// one tile of the atlas repeated over the ground next to water, and
/// changed as the title drew that page again.
///
/// The size keeps this to tables. Of the 39 such textures nothing else had
/// made after 4,200 frames in one place, 33 were under 1 MiB (1.9 MiB
/// together, the page table among them); the other six took 91 MiB.
#[cfg(windows)]
fn made_with_view(desc: &ResourceDesc, most: u64) -> bool {
    const TARGET_DEPTH_UNORDERED: u32 = 0x7;
    const UNORDERED: u32 = 0x4;
    if desc.dimension == BUFFER || desc.flags & TARGET_DEPTH_UNORDERED != UNORDERED {
        return false;
    }
    let Some((bytes, block)) = element(desc.format) else {
        return false;
    };
    let first = desc.width.div_ceil(block)
        * u64::from(desc.height).div_ceil(block)
        * bytes
        * u64::from(desc.depth_or_array_size.max(1))
        * u64::from(desc.sample_count.max(1));
    // (All levels are a third more than the first.)
    let all = if desc.mip_levels == 1 { first } else { first + first / 3 };
    all <= most
}

/// Whether texture `this` gets its host copy when a view of it is written
/// into a view heap ([`made_with_view`]). `VICTORY_UNORDERED_NOW_KB` is the
/// most its texels take, 1024 by default; 0: none does, as before.
#[cfg(windows)]
pub(crate) fn made_with_its_view(this: This) -> bool {
    static MOST: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let most = *MOST.get_or_init(|| {
        std::env::var("VICTORY_UNORDERED_NOW_KB")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(1024)
            << 10
    });
    !this.is_null() && most > 0 && made_with_view(&resource(this).desc, most)
}

/// Whether `this` is a texture whose host copy is not made yet (and may
/// still be): a descriptor slot written with a view of it waits
/// (`crate::descriptor::make_waiting`).
#[cfg(windows)]
pub(crate) fn host_waits(this: This) -> bool {
    if this.is_null() || !lazy() {
        return false;
    }
    let r = resource(this);
    r.desc.dimension != BUFFER
        && !r.host.refused.load(std::sync::atomic::Ordering::Relaxed)
        && r.host.made.lock().unwrap_or_else(|e| e.into_inner()).is_none()
}

/// The host side of title texture `this`: made now if it is not there and
/// `make` says so. `None` for buffers and for textures the host refuses.
#[cfg(windows)]
fn hosted(this: This, make: bool) -> Option<Made> {
    use std::sync::atomic::Ordering::Relaxed;
    let r = resource(this);
    if r.desc.dimension == BUFFER {
        return None;
    }
    let mut made = r.host.made.lock().unwrap_or_else(|e| e.into_inner());
    if made.is_none() {
        if !make || r.host.refused.load(Relaxed) {
            return None;
        }
        let clear = r
            .host
            .clear
            .as_ref()
            .map_or(std::ptr::null(), |c| std::ptr::from_ref(c).cast::<c_void>());
        // Levels on demand (`crate::tiles`): a texture the title places in
        // memory and fills, of a megabyte or more, that does not hold all
        // its levels now, is made without memory and given it level by
        // level. It does not hold them all if its memory is not all
        // mapped, if the next texture starts inside its span, or if a
        // view of it starts below level 0. Every other texture, and this
        // one if the card will not have it so, is made as before.
        const TEXTURE_2D: u32 = 3;
        let mut tiled = None;
        let mut texture = None;
        let shape_fits = fills(&r.desc)
            && r.desc.dimension == TEXTURE_2D
            && r.desc.depth_or_array_size == 1
            && r.desc.mip_levels > 1
            && r.desc.sample_count <= 1;
        if shape_fits && r.host.placed.load(Relaxed) && crate::tiles::wanted() {
            let bytes = footprint(&r.desc).map_or(0, |f| f.size);
            let start = r.data() as u64;
            // What the upload can read: a console layout, no XOR mode
            // (`crate::texture` `staging`).
            let readable = upload_readable(&r.desc);
            let partly = readable
                && bytes >= crate::tiles::floor()
                && (!crate::texture::committed(r.data().cast_const(), bytes as usize)
                    || crate::descriptor::host::next_start(start, start.saturating_add(bytes)).is_some()
                    || crate::descriptor::host::first_viewed(start).is_some_and(|first| first > 0));
            let reserved = if partly { host_texture_as(&r.desc, r.host.state, clear, true) } else { None };
            let cut = reserved
                .as_ref()
                .zip(crate::host::host())
                .and_then(|(t, host)| crate::tiles::Tiled::make(&host.device, t, u32::from(r.desc.mip_levels)));
            // (Both or neither: a reserved texture the card will not cut
            // into tiles is dropped here, and the old kind is made below.)
            if cut.is_some() {
                tiled = cut;
                texture = reserved;
            }
        }
        // The levels views show ([`held_only`]), those of the slots shaders
        // pick by index among them.
        let mut base = 0;
        if shape_fits && r.host.placed.load(Relaxed) && held_only() && alias_of(this).is_none() {
            let wanted = r.host.wanted.load(Relaxed);
            let viewed = crate::descriptor::host::first_viewed(r.data() as u64).unwrap_or(u32::MAX);
            let first = wanted.min(viewed);
            if first != u32::MAX {
                base = base_level(&r.desc, first);
            }
        }
        MADE_IN_PC.set(false);
        let texture = match texture {
            Some(texture) => Some(texture),
            None => host_texture(&r.desc.level_from(base), r.host.state, clear),
        };
        if MADE_IN_PC.replace(false) {
            IN_PC_LIST.lock().unwrap_or_else(|e| e.into_inner()).push(this as usize);
        }
        let Some(texture) = texture else {
            r.host.refused.store(true, Relaxed);
            return None;
        };
        let twin = twin_texture(&r.desc, &texture);
        // One line per depth texture with unordered access: its address is
        // the one target dumps and the captured frame's list of commands
        // name.
        if r.desc.flags & 6 == 6 {
            tracing::info!(
                resource = ?this,
                desc = ?r.desc,
                twin = twin.is_some(),
                "depth texture with unordered access"
            );
        }
        let state = crate::host::legal_state(&texture, crate::host::texture_state(r.host.state));
        let mut host = match tiled {
            Some(tiled) => HostTexture::new_tiled(texture, state, tiled),
            None => HostTexture::new(texture, state),
        };
        host.base = base;
        host.grown.store(r.host.grown.swap(false, Relaxed), Relaxed);
        if base > 0 {
            HELD[0].fetch_add(1, Relaxed);
            HELD[1].fetch_add(host.bytes, Relaxed);
            HELD[3].fetch_add(footprint(&r.desc).map_or(0, |f| f.size), Relaxed);
        }
        host.filled = fills(&r.desc);
        if host.filled {
            KINDS[0].fetch_add(1, Relaxed);
            KINDS[1].fetch_add(host.bytes, Relaxed);
        }
        if r.host.gone.load(Relaxed) {
            KINDS[4].fetch_add(1, Relaxed);
            KINDS[5].fetch_add(host.bytes, Relaxed);
        }
        KINDS[6].fetch_add(1, Relaxed);
        *made = Some((std::sync::Arc::new(host), twin));
        // Slots the title wrote with views of it while it had no host copy
        // are made before the next submission runs.
        crate::descriptor::texture_made(this as usize);
    }
    let now = crate::host::moment();
    if r.host.used.load(Relaxed) != now {
        r.host.used.store(now, Relaxed);
    }
    made.clone()
}

/// The host copy of title texture `this` if it is made, without making it
/// (for diagnostics, which must not count as a use).
#[cfg(all(windows, feature = "diagnostics"))]
pub(crate) fn host_made<'a>(
    this: This,
) -> Option<&'a windows::Win32::Graphics::Direct3D12::ID3D12Resource> {
    if this.is_null() {
        return None;
    }
    let (host, _) = hosted(this, false)?;
    // SAFETY: as in `host_resource`.
    Some(unsafe { &*std::ptr::from_ref(&host.texture) })
}

// PLÅN J.1: native scalar policy only; resource ownership stays here.
#[cfg(all(windows, feature = "hybrid-preload"))]
mod native_admission {
    #[link(name = "fox_bc7_entropy", kind = "raw-dylib")]
    unsafe extern "C" {
        fn wombatvi_texture_floor_v1(budget: u64, known: u32) -> u64;
        fn wombatvi_texture_line_v1(budget: u64) -> u64;
        fn wombatvi_texture_credited_v1(
            used: u64, blocks: u64, buffers: u64, targets: u64, line: u64,
        ) -> u32;
        fn wombatvi_texture_pc_room_v1(budget: u64, used: u64) -> u32;
    }

    pub(super) fn enabled() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| {
            let on = wombatvi_formats::switch::on("VICTORY_NATIVE_RESIDENCY");
            tracing::info!(enabled = on, "WOMBATVI native texture admission v1");
            on
        })
    }

    // SAFETY: these ABI functions accept only scalar values and own no resources.
    pub(super) fn floor(budget: Option<u64>) -> u64 {
        unsafe { wombatvi_texture_floor_v1(budget.unwrap_or(0), u32::from(budget.is_some())) }
    }
    pub(super) fn line(budget: u64) -> u64 {
        unsafe { wombatvi_texture_line_v1(budget) }
    }
    pub(super) fn credited(used: u64, blocks: u64, buffers: u64, targets: u64, line: u64) -> bool {
        unsafe { wombatvi_texture_credited_v1(used, blocks, buffers, targets, line) != 0 }
    }
    pub(super) fn pc_room(budget: u64, used: u64) -> bool {
        unsafe { wombatvi_texture_pc_room_v1(budget, used) != 0 }
    }

    #[cfg(test)]
    #[test]
    fn native_admission_matches_reference() {
        const MIB: u64 = 1 << 20;
        assert_eq!(floor(None), 2 << 30);
        for budget in [0, 1, 3, 4, 99, 100, 4096*MIB, 6144*MIB, 8192*MIB,
                       9728*MIB, 11242*MIB, 12288*MIB, 24000*MIB, 65536*MIB] {
            assert_eq!(floor(Some(budget)), (2u64 << 30).min(budget / 4));
            let expected = budget.saturating_sub((768u64 << 20).max(budget / 20))
                .max(budget / 100 * 90);
            assert_eq!(line(budget), expected);
            let shared_line = budget / 4 * 3;
            for used in [0, shared_line.saturating_sub(1), shared_line,
                         shared_line + 1, budget, budget + MIB] {
                assert_eq!(pc_room(budget, used), budget > 0 && used < shared_line);
                for blocks in [0, 256*MIB, 1536*MIB, used + 1] {
                    for buffers in [0, 512*MIB] {
                        for targets in [0, 3072*MIB] {
                            assert_eq!(credited(used, blocks, buffers, targets, expected),
                                used.saturating_sub(blocks) + buffers + targets < expected);
                        }
                    }
                }
            }
        }
        assert!(!credited(100, 0, 0, 0, 100));
        assert!(credited(99, 0, 0, 0, 100));
    }
}

/// Unconditional host-texture floor for a given local VRAM budget (`None` when
/// the adapter does not report one): up to 2 GiB, capped at a quarter of the
/// reported budget so 4–6 GiB cards do not bypass the budget check early.
#[cfg(any(windows, test))]
fn texture_floor_bytes(vram_budget: Option<u64>) -> u64 {
    #[cfg(all(windows, feature = "hybrid-preload"))]
    if native_admission::enabled() {
        return native_admission::floor(vram_budget);
    }
    const MAX_FLOOR: u64 = 2 << 30;
    match vram_budget {
        Some(budget) => MAX_FLOOR.min(budget / 4),
        None => MAX_FLOOR,
    }
}

/// Whether more host copies of textures the title fills may be made for
/// shaders that pick textures by index (`draw.rs` `heap_textures`): always
/// up to [`texture_floor_bytes`] bytes of them, beyond that while the card's
/// memory in use by this process is under nine tenths of the budget the system
/// gives it ([`room_percent`] says another share; `VICTORY_TEXTURE_BUDGET_MB`
/// sets a limit on those copies' bytes instead). Past the budget the system moves the card's memory into the PC's,
/// which ended runs 20 and 24.
#[cfg(windows)]
pub(crate) fn room(memory: Option<[u64; 4]>) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    const WITHOUT_BUDGET: u64 = 4 << 30;
    static LIMIT: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    let limit = *LIMIT.get_or_init(|| {
        let mb = std::env::var("VICTORY_TEXTURE_BUDGET_MB").ok()?;
        mb.trim().parse::<u64>().ok().map(|mb| mb << 20)
    });
    // (With the tiles of the copies made level by level, whose own bytes
    // count as none: `crate::tiles`.)
    let filled = KINDS[1].load(Relaxed) + crate::tiles::given_total();
    if let Some(limit) = limit {
        return filled < limit;
    }
    let floor = texture_floor_bytes(memory.map(|[budget, ..]| budget));
    if filled < floor {
        return true;
    }
    match memory {
        // What is kept for card copies of title buffers not made yet
        // (`crate::shadow::card_room_kept`) and for the render targets a
        // world makes in its first frame ([`targets_room_kept`]) counts as
        // used.
        Some([budget, used, ..]) => {
            let blocks = crate::pool::texture_room();
            let buffers = crate::shadow::card_room_kept();
            let targets = targets_room_kept();
            let line = room_line(budget);
            #[cfg(feature = "hybrid-preload")]
            let credited = if native_admission::enabled() {
                native_admission::credited(used, blocks, buffers, targets, line)
            } else {
                used.saturating_sub(blocks) + buffers + targets < line
            };
            #[cfg(not(feature = "hybrid-preload"))]
            let credited = used.saturating_sub(blocks) + buffers + targets < line;
            // The card's memory in use as the system counts it, with what
            // lies free in texture blocks (`VICTORY_ROOM_REAL`, on by default;
            // `=0` as before). The room above takes that free space for room,
            // which it is only for a texture that fits a hole: in 20 minutes
            // of play (2026-11-28, RTX 4070 SUPER, a budget of 11,013 MB)
            // the process stood at 11,330 to 11,380 MB in use, 1.1 to 1.9 GB
            // of it free in blocks, "room" all the while, and past its
            // budget the system moves the card's memory into the PC's. With
            // the switch there is no room either while what is in use is
            // within 256 MB of the budget. On by default since 2026-11-29:
            // foxhound #27 and #29 end in device hangs and "out of VRAM" with
            // the card 99-100 % of its budget and "room" still said. On the
            // bench (RTX 4070 SUPER, 12 GB) frame times stayed as they were.
            if credited && used + REAL_MARGIN > budget {
                let n = ROOM_REAL[0].fetch_add(1, Relaxed) + 1;
                let on = crate::toggled!("VICTORY_ROOM_REAL");
                if n == 1 || n.is_multiple_of(20_000) {
                    tracing::info!(
                        times = n,
                        in_use_mb = used >> 20,
                        budget_mb = budget >> 20,
                        free_in_blocks_mb = crate::pool::texture_room() >> 20,
                        refused = on,
                        "room for textures by what lies free in texture blocks alone: the card's memory in use is at its budget (VICTORY_ROOM_REAL, on unless =0, says no room then)"
                    );
                }
                if on {
                    return false;
                }
            }
            credited
        }
        None => filled < WITHOUT_BUDGET,
    }
}

/// How near its budget the card's memory in use may come before
/// `VICTORY_ROOM_REAL` says there is no room ([`room`]).
#[cfg(windows)]
const REAL_MARGIN: u64 = 256 << 20;
/// Since the start: askings of [`room`] that found room by the free space in
/// texture blocks alone, with the card's memory in use at its budget.
#[cfg(windows)]
static ROOM_REAL: [std::sync::atomic::AtomicU64; 1] = [const { std::sync::atomic::AtomicU64::new(0) }; 1];

/// The bytes of the card's memory the texture queue leaves free for
/// render targets and other host copies the host itself writes that are
/// not made yet: `VICTORY_CARD_ROOM_FOR_TARGETS_MB` (3,072; 0: none, as
/// before) less what such copies hold now.
///
/// Measured (runs 193, 197, 198): 652 MB of them before the world, 2,255
/// to 2,352 MB right after its first frame, 2,800 to 3,100 MB two minutes
/// on, none of them idle (run 198's census). They are made with no room
/// test, in the same frame as the card copies of title buffers (762 MB),
/// after the texture queue has filled the card to its line with textures
/// written while the world loaded (7.3 GB of them at the first world frame
/// of run 193, of which 2.3 GB were let go again within 13 seconds). The
/// card then stood at 99 to 100.5 % of its budget, buffer copies were
/// turned down for good (31 of 95 made: the frame 355 ms where 95 give
/// 238), and the queue was refused from the first world frame on. With
/// their room kept, the queue stops that much earlier while the world
/// loads and gets it back as the targets are made.
///
/// Once the world's targets are made (half of the reserve or more) and
/// have not grown by 64 MiB for `VICTORY_CARD_ROOM_FOR_TARGETS_SETTLE_MS`
/// (20,000; 0: kept for the run, as before), nothing is kept: at 1440p the
/// targets level off at 2.1-2.9 GB, and the rest of the 3,072 MB (990 MB
/// at the first world frame, 160-640 MB in play) stayed reserved for
/// targets that never came while thousands of textures waited for room
/// (2026-11-26 diag run 16:28, 10:59:54: 8,722 MB in use + 836 MB kept
/// for targets against a line of 9,527 MB). The reserve comes back when
/// the targets grow by 64 MiB again (a new scene's), for as long again.
#[cfg(windows)]
pub(crate) fn targets_room_kept() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static MOST: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    // Series S: half (run pre5-seriess, 2026-11-28, 6 GB budget: its targets
    // level off at 1,325 MB, under half of 3,072, so the reserve was never
    // given up: 1,745 MB kept for targets that never came, the queue at "no
    // room" for the whole run, 37,000 textures without a host copy and black
    // objects in the cutscenes; the profile cards under 12 GB use).
    let most = *MOST.get_or_init(|| {
        let profile: u64 = if crate::console::current() == crate::console::Console::SeriesS { 1536 } else { 3072 };
        std::env::var("VICTORY_CARD_ROOM_FOR_TARGETS_MB")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map_or(profile << 20, |mb| mb.min(8192) << 20)
    });
    static SETTLE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let settle = *SETTLE.get_or_init(|| {
        std::env::var("VICTORY_CARD_ROOM_FOR_TARGETS_SETTLE_MS")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(20_000)
    });
    // Every host texture's bytes less those of the copies the title fills.
    let targets = HOST_TEXTURES[1].load(Relaxed).saturating_sub(KINDS[1].load(Relaxed));
    // The targets' bytes at their last change of 64 MiB or more, and when
    // they last grew by that much.
    static GREW: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
    let now = crate::host::now_ms();
    let (last, since) = (GREW[0].load(Relaxed), GREW[1].load(Relaxed));
    let (last, since) = targets_seen(last, since, targets, now);
    GREW[0].store(last, Relaxed);
    GREW[1].store(since, Relaxed);
    targets_kept(most, targets, now.saturating_sub(since), settle)
}

/// [`targets_room_kept`]'s record of the targets' bytes (`last`) and of
/// when they last grew by 64 MiB (`since`, ms), with `targets` now: a fall
/// of 64 MiB lowers the record (so that growing back counts as growth), a
/// growth of 64 MiB raises it and restarts the clock.
#[cfg(any(windows, test))]
fn targets_seen(last: u64, since: u64, targets: u64, now: u64) -> (u64, u64) {
    const STEP: u64 = 64 << 20;
    if targets >= last.saturating_add(STEP) {
        (targets, now)
    } else if targets.saturating_add(STEP) <= last {
        (targets, since)
    } else {
        (last, since)
    }
}

/// What [`targets_room_kept`] keeps of `most`: what the targets do not
/// hold yet, or nothing once they hold half of it or more and have not
/// grown for `settle` ms (`still_ms`; `settle` 0: always kept).
#[cfg(any(windows, test))]
fn targets_kept(most: u64, targets: u64, still_ms: u64, settle: u64) -> u64 {
    if settle > 0 && targets >= most / 2 && still_ms >= settle {
        0
    } else {
        most.saturating_sub(targets)
    }
}

/// What [`room`] weighs now, in MB, for the log: the card's budget, its
/// use, the free part of the texture blocks, what is kept for card copies
/// of title buffers and for render targets, and the line. `None` without
/// the system's numbers, or under `VICTORY_TEXTURE_BUDGET_MB` (which
/// weighs the textures' own bytes instead).
#[cfg(windows)]
pub(crate) fn room_terms(memory: Option<[u64; 4]>) -> Option<[u64; 6]> {
    if std::env::var_os("VICTORY_TEXTURE_BUDGET_MB").is_some() {
        return None;
    }
    let [budget, used, ..] = memory?;
    Some(
        [
            budget,
            used,
            crate::pool::texture_room(),
            crate::shadow::card_room_kept(),
            targets_room_kept(),
            room_line(budget),
        ]
        .map(|bytes| bytes >> 20),
    )
}

/// [`room`] as it was at most a tenth of a second ago, for a question
/// asked of many textures a frame ([`room`] asks the system each time).
#[cfg(windows)]
pub(crate) fn room_lately() -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    // The tenth of a second of the last asking, counted from 1, and its
    // answer in the lowest bit.
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tenth = crate::host::now_ms() / 100 + 1;
    let last = LAST.load(Relaxed);
    if last >> 1 == tenth {
        return last & 1 != 0;
    }
    let room = room(crate::host::host().and_then(|h| h.video_memory()));
    LAST.store((tenth << 1) | u64::from(room), Relaxed);
    room
}

/// The share of the card's budget, in percent, up to which host copies of
/// textures picked by index are made ([`room`]): 90 unless
/// `VICTORY_TEXTURE_ROOM_PERCENT` says another (50 to 97). At 90 about a
/// tenth of the budget, 1,020 MB of 10,200, stays unused while thousands of
/// textures wait (runs 170-174); the card copies of title buffers from
/// 1 MiB up take 449 MB more of the card than before (941 against 492),
/// and 94 gives the textures about that much back.
///
/// Unless that switch is set the line is [`line_for`] the budget instead.
#[cfg(windows)]
pub(crate) fn room_percent() -> u64 {
    static PERCENT: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *PERCENT.get_or_init(|| {
        std::env::var("VICTORY_TEXTURE_ROOM_PERCENT")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map_or(90, |percent| percent.clamp(50, 97))
    })
}

/// The line [`room`] weighs the card's use against, in bytes of a budget
/// of `budget`: `VICTORY_TEXTURE_ROOM_PERCENT`'s share of it if set, else
/// [`line_for`] it.
#[cfg(windows)]
pub(crate) fn room_line(budget: u64) -> u64 {
    static SET: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *SET.get_or_init(|| std::env::var_os("VICTORY_TEXTURE_ROOM_PERCENT").is_some()) {
        budget / 100 * room_percent()
    } else {
        line_for(budget)
    }
}

/// The budget less what is left free for the host's own needs that are
/// made with no room test (render target bursts, buffer copies, upload
/// buffers): 768 MiB or a twentieth of the budget, whichever is more; never
/// under 90 % of it. A flat 90 % left 1,060 MB of a 10,600 MB budget unused
/// while new textures waited (2026-11-26 16:52 run: "no room" at 9,526 to
/// 9,881 MB weighed against 9,519 to 9,583); this gives about 290 MB of it
/// to textures there, and keeps 90 % on cards of 7.5 GB or less.
#[cfg(any(windows, test))]
fn line_for(budget: u64) -> u64 {
    #[cfg(all(windows, feature = "hybrid-preload"))]
    if native_admission::enabled() {
        return native_admission::line(budget);
    }
    budget.saturating_sub((768u64 << 20).max(budget / 20)).max(budget / 100 * 90)
}

/// For the card accounting line ([`card_accounting`]): the title texture
/// made for a view of memory at `address` with the resource description
/// `desc`, if there is one ([`texture_at`] makes it; this does not).
#[cfg(windows)]
pub(crate) fn placed_known(address: u64, desc: &[u32; 14]) -> Option<This> {
    // Without the filler words and with them: whichever `texture_at` keeps.
    let mut key = *desc;
    key[1] = 0;
    key[13] = 0;
    cached_placed_view(address, &key).or_else(|| cached_placed_view(address, desc))
}

/// For the card accounting line: whether title texture `this` has a host
/// copy now (2), had one that was let go and not made again (1), or never
/// had one (0); the bytes (its host copy's on the card, or without one
/// what its console layout takes in title memory); and where its title
/// memory is. `None` for buffers. Not a use of the texture.
#[cfg(windows)]
pub(crate) fn copy_state(this: This) -> Option<(u8, u64, u64)> {
    use std::sync::atomic::Ordering::Relaxed;
    if this.is_null() {
        return None;
    }
    let r = resource(this);
    if r.desc.dimension == BUFFER {
        return None;
    }
    let memory = r.data() as u64;
    let made = r.host.made.lock().unwrap_or_else(|e| e.into_inner());
    Some(match made.as_ref() {
        Some((host, _)) => (2, host.bytes, memory),
        None => (u8::from(r.host.gone.load(Relaxed)), footprint(&r.desc).map_or(0, |f| f.size), memory),
    })
}

/// One line of where the card's memory is and what the queue of textures
/// picked by index would need (`VICTORY_CARD_ACCOUNTING=1`; `draw.rs`
/// `card_accounting` says when, and hands over the queue's side: `room`
/// as the pass found it, `due` its counts, `never` and `gone` the memory
/// of the due textures without a host copy). The line holds
/// - the host copies of textures the title fills that are alive: how
///   many, their bytes, and the bytes of the levels whose title memory is
///   not mapped (a host copy is made with every level of the description;
///   a texture streaming in has its small levels only). A copy's bytes
///   are shared out to its levels by their texels, so that part is an
///   estimate;
/// - the due slots: how many, and their textures by what they have on
///   the card (a host copy alive: no card memory needed; never one; one
///   that was let go), with the bytes the last two would need and how
///   much of their memory is mapped now;
/// - the host copies let go, made again and made since the line before.
///
/// The textures are noted under the table's lock (their memory, their
/// description, their copy's bytes: about a millisecond for 18,000) and
/// the kernel is asked about their memory on a thread of its own, after
/// the lock is given back: one question for a texture that is all there
/// (up to 256 pages each; 18,000 textures of 5.5 GB are 1.4 million
/// pages, some 20,000 questions), one per level and array slice more for
/// one that is not. Not measured: a tenth to half a second is expected,
/// and the line says what it took. No line is begun while one is walking.
#[cfg(windows)]
pub(crate) fn card_accounting(room: bool, due: [u64; 5], never: Vec<(u64, u64)>, gone: Vec<(u64, u64)>) {
    use std::sync::atomic::Ordering::Relaxed;
    static WALKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    // Host copies let go and their bytes, made again and their bytes, and
    // made in all, at the line before.
    static BEFORE: [std::sync::atomic::AtomicU64; 5] = [const { std::sync::atomic::AtomicU64::new(0) }; 5];
    if WALKING.swap(true, Relaxed) {
        return;
    }
    let began = std::time::Instant::now();
    // (The last: made level by level, its bytes are those of its tiles.)
    let mut copies: Vec<(usize, ResourceDesc, u64, bool)> = Vec::new();
    // Textures the title fills without a host copy: never one, one let go.
    let mut without = [0u64; 2];
    {
        let all = textures();
        for &at in all.iter() {
            // SAFETY: as in `let_go_idle`.
            let r = unsafe { &*(at as *const Resource) };
            if !fills(&r.desc) {
                continue;
            }
            let made = r.host.made.lock().unwrap_or_else(|e| e.into_inner());
            match made.as_ref() {
                Some((host, _)) => copies.push(match &host.tiled {
                    Some(tiled) => (r.data() as usize, r.desc, tiled.given_bytes(), true),
                    None => (r.data() as usize, r.desc, host.bytes, false),
                }),
                None => without[usize::from(r.host.gone.load(Relaxed))] += 1,
            }
        }
    }
    let kinds = KINDS.each_ref().map(|k| k.load(Relaxed));
    let mut since = [0u64; 5];
    for ((slot, now), before) in since.iter_mut().zip([kinds[2], kinds[3], kinds[4], kinds[5], kinds[6]]).zip(&BEFORE) {
        *slot = now.saturating_sub(before.swap(now, Relaxed));
    }
    let video = crate::host::host().and_then(|h| h.video_memory());
    let noted_us = began.elapsed().as_micros() as u64;
    let walk = move || {
        fn texels(m: &crate::texture::wtl::WtlMip) -> u64 {
            u64::from(m.width) * u64::from(m.height) * u64::from(m.depth)
        }
        let began = std::time::Instant::now();
        // Copies; their bytes; the bytes of levels not mapped; copies with
        // a level not mapped; with the largest level not mapped; with no
        // level mapped; copies without a console layout (not asked).
        let mut c = [0u64; 7];
        // Of the copies: made level by level, and the bytes of their tiles.
        let mut on_demand = [0u64; 2];
        for &(memory, desc, bytes, by_level) in &copies {
            c[0] += 1;
            c[1] += bytes;
            if by_level {
                on_demand[0] += 1;
                on_demand[1] += bytes;
                continue;
            }
            // TEXTURE.NUKE P0.3: the engine's plane-0 layout.
            let Some((layout, _)) = native_layout(&desc) else {
                c[6] += 1;
                continue;
            };
            if layout.size == 0 || crate::texture::committed(memory as *const u8, layout.size as usize) {
                continue;
            }
            c[3] += 1;
            // Every slice holds the whole chain: the levels of the tail in
            // its first block, the others after it from the smallest up
            // (`wombatvi_formats::texture::Layout`).
            let mips = &layout.mip[..(layout.mips as usize).min(layout.mip.len())];
            let tail = (layout.first_tail_mip as usize).min(mips.len());
            let there = |from: u64, to: u64| {
                (0..u64::from(layout.slices)).all(|slice| {
                    let at = memory as u64 + slice * layout.slice_size + from;
                    crate::texture::committed(at as *const u8, (to - from) as usize)
                })
            };
            let all: u64 = mips.iter().map(texels).sum::<u64>().max(1);
            let (mut missing, mut any) = (0u64, false);
            for (level, m) in mips.iter().enumerate().take(tail) {
                let end = if level == 0 { layout.slice_size } else { mips[level - 1].offset };
                if end <= m.offset {
                    continue;
                }
                if there(m.offset, end) {
                    any = true;
                } else {
                    missing += texels(m);
                    c[4] += u64::from(level == 0);
                }
            }
            if tail < mips.len() {
                if there(0, layout.alignment.min(layout.slice_size).max(1)) {
                    any = true;
                } else {
                    missing += mips[tail..].iter().map(texels).sum::<u64>();
                }
            }
            c[2] += (u128::from(bytes) * u128::from(missing) / u128::from(all)) as u64;
            c[5] += u64::from(!any);
        }
        // Of the due textures without a host copy: how many; the bytes of
        // their memory; with all of it mapped, and those bytes; with part
        // of it mapped, and the bytes that are; with none of it mapped.
        let mapped = |list: &[(u64, u64)]| {
            let mut n = [0u64; 7];
            for &(at, len) in list {
                n[0] += 1;
                n[1] += len;
                let there = crate::texture::mapped_bytes(at as *const u8, len as usize);
                if len > 0 && there >= len {
                    n[2] += 1;
                    n[3] += len;
                } else if there > 0 {
                    n[4] += 1;
                    n[5] += there;
                } else {
                    n[6] += 1;
                }
            }
            n
        };
        let (never, gone) = (mapped(&never), mapped(&gone));
        let [budget_mb, used_mb] = video.map_or([0, 0], |v| [v[0] >> 20, v[1] >> 20]);
        let [copies_n, copies_mb, unmapped_mb, partly, largest, nothing, unknown] =
            [c[0], c[1] >> 20, c[2] >> 20, c[3], c[4], c[5], c[6]];
        let [without_never, without_gone] = without;
        let [due_slots, due_uploaded, due_other, alive_n, alive_mb] = [due[0], due[1], due[2], due[3], due[4] >> 20];
        let [never_n, never_mb, never_whole, never_whole_mb, never_part, never_part_mb, never_none] =
            [never[0], never[1] >> 20, never[2], never[3] >> 20, never[4], never[5] >> 20, never[6]];
        let [gone_n, gone_mb, gone_whole, gone_whole_mb, gone_part, gone_part_mb, gone_none] =
            [gone[0], gone[1] >> 20, gone[2], gone[3] >> 20, gone[4], gone[5] >> 20, gone[6]];
        let [let_go, let_go_mb, again, again_mb, made] = [since[0], since[1] >> 20, since[2], since[3] >> 20, since[4]];
        let walk_ms = began.elapsed().as_millis() as u64;
        let [by_level_n, by_level_mb] = [on_demand[0], on_demand[1] >> 20];
        tracing::info!(
            "card accounting: room {room}, the card {used_mb} MB in use of a budget of {budget_mb} MB; host copies of textures the title \
             fills: {copies_n} alive {copies_mb} MB, of which {unmapped_mb} MB are levels whose title memory is not mapped ({partly} copies \
             with such a level, {largest} of them the largest level, {nothing} with no level mapped; {unknown} without a console layout, not \
             asked); title textures without a host copy: {without_never} never had one, {without_gone} had one let go; due slots: \
             {due_slots} ({due_uploaded} uploaded before, {due_other} of nothing the title fills), their textures: {alive_n} with a host \
             copy alive ({alive_mb} MB, no card memory needed); {never_n} that never had one ({never_mb} MB of title memory: {never_whole} \
             all mapped {never_whole_mb} MB, {never_part} in part {never_part_mb} MB mapped, {never_none} not mapped); {gone_n} whose host \
             copy was let go ({gone_mb} MB: {gone_whole} all mapped {gone_whole_mb} MB, {gone_part} in part {gone_part_mb} MB mapped, \
             {gone_none} not mapped); since the line before: {let_go} host copies let go {let_go_mb} MB, {again} made again {again_mb} MB, \
             {made} made in all; noting took {noted_us} us on the frame's thread, the walk {walk_ms} ms on its own; of the host \
             copies {by_level_n} are made level by level and hold {by_level_mb} MB of tiles (in the MB alive, not in the levels not mapped)"
        );
        WALKING.store(false, Relaxed);
    };
    if std::thread::Builder::new().name("card accounting".into()).spawn(walk).is_err() {
        WALKING.store(false, Relaxed);
    }
}

/// Lets go of the host copies of textures the title fills that nothing
/// names any more: placed textures were never released (one host texture
/// per address and description ever viewed: 18,639 of them, 2.5 GB, after
/// nine minutes of run 24), nor those of texture objects before the title
/// released them. A host copy goes when
/// - the title fills the texture ([`fills`]) and the host never copied
///   into it: its contents are in title memory;
/// - only the resource holds it: no list not yet reset names it (a list
///   holds the copies of the textures it uses, `HostList::transition`);
/// - only the host copy holds the host texture: no descriptor slot views
///   it (a slot keeps what it views, `HostHeap::kept`), so no shader can
///   read it through a slot made earlier, by a table or by an index;
/// - nothing asked for it for `IDLE_MS` and `IDLE_FRAMES` frames.
///
/// The next use makes the host copy anew and uploads the title's memory
/// again (its staging state goes with it). The title resource stays: its
/// address is what views and lists name.
/// shortcut: [`host_resource`] hands out the host texture without holding
/// it; a thread that asked for it and has not yet recorded its use (which
/// makes the list or the slot hold it) is protected by that idle time alone.
/// Every caller uses it at once, within the title's call.
/// Called before a submission starts, by the thread that submits.
/// `VICTORY_TEXTURE_SWEEP=0` lets nothing go.
#[cfg(windows)]
pub(crate) fn let_go_idle() {
    use std::sync::atomic::Ordering::Relaxed;
    const IDLE_FRAMES: u64 = 4;
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| wombatvi_formats::switch::normalized("VICTORY_TEXTURE_SWEEP").map_or(true, |v| v != "0")) {
        return;
    }
    // Copies replaced by ones with more levels, as any let go.
    {
        let mut replaced = REPLACED.lock().unwrap_or_else(|e| e.into_inner());
        let (gone, keep): (Vec<_>, Vec<_>) =
            replaced.drain(..).partition(|(at, _)| crate::host::long_ago(*at, 1000, IDLE_FRAMES));
        *replaced = keep;
        drop(replaced);
        for (_, made) in gone {
            crate::host::retire(made);
        }
    }
    let memory = crate::host::host().and_then(|h| h.video_memory());
    static KEEP: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let keep = *KEEP
        .get_or_init(|| !matches!(wombatvi_formats::switch::normalized("VICTORY_TEXTURE_KEEP").as_deref(), Ok("0") | Ok("1")));
    let (idle_ms, most) = match memory {
        Some([budget, used, ..]) if keep => {
            let used = used.saturating_sub(crate::pool::texture_room())
                + crate::shadow::card_room_kept()
                + targets_room_kept();
            crate::host::vram_keep_below(budget, used, room_line(budget))
        }
        _ => (crate::host::vram_idle_ms(memory), u64::MAX),
    };
    // For the trail (`crate::host::trail`): how many went, their bytes,
    // and the first one.
    let (mut went, mut bytes, mut first) = (0u64, 0u64, None);
    let all = textures();
    // With a limit, the longest idle first.
    let mut by_age: Vec<(u64, usize)> = Vec::new();
    if most != u64::MAX {
        for &at in all.iter() {
            // SAFETY: as below.
            let r = unsafe { &*(at as *const Resource) };
            let used = r.host.used.load(Relaxed);
            if used != 0 && fills(&r.desc) && crate::host::long_ago(used, idle_ms, IDLE_FRAMES) {
                by_age.push((used & 0xffff_ffff, at));
            }
        }
        by_age.sort_unstable();
    }
    // Without one, while textures are kept for minutes, a part of them at
    // each look, the next one at the next: a play has over 100,000
    // (`VICTORY_TEXTURE_SWEEP=whole`: all each time, as before).
    const PART: usize = 8192;
    static FROM: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    static WHOLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let whole = *WHOLE.get_or_init(|| std::env::var_os("VICTORY_TEXTURE_SWEEP").is_some_and(|v| v == "whole"));
    let part = if most != u64::MAX {
        0
    } else if whole || idle_ms < 60_000 {
        usize::MAX
    } else {
        PART
    };
    let from = if part == PART { FROM.load(Relaxed) } else { 0 };
    let mut looked = 0;
    let began = std::time::Instant::now();
    for at in all.range(from..).take(part).copied().chain(by_age.iter().map(|&(_, at)| at)) {
        if bytes >= most {
            break;
        }
        looked += 1;
        if part == PART {
            FROM.store(if looked == PART { at + 1 } else { 0 }, Relaxed);
        }
        // SAFETY: a texture leaves the table before it is freed, under the
        // lock held here (`Drop for Resource`).
        let r = unsafe { &*(at as *const Resource) };
        // (Without its lock first: most were used lately or have none.)
        let used = r.host.used.load(Relaxed);
        if used == 0 || !fills(&r.desc) || !crate::host::long_ago(used, idle_ms, IDLE_FRAMES) || crate::texture::host_wrote(at) {
            continue;
        }
        let gone = {
            let mut made = r.host.made.lock().unwrap_or_else(|e| e.into_inner());
            let idle = made.as_ref().is_some_and(|(host, _)| {
                crate::host::long_ago(r.host.used.load(Relaxed), idle_ms, IDLE_FRAMES)
                    && std::sync::Arc::strong_count(host) == 1
                    && crate::host::references(host.texture.as_resource()) == 1
            });
            if idle {
                // Under the lock: the next use must not find the staging
                // state of the texture let go (it says "uploaded").
                crate::texture::unstage(at as This);
                r.host.wanted.store(u32::MAX, Relaxed);
                // Not used since: the looks pass it by (`used == 0`) until
                // a use makes its copy again. Kept, it stayed idle and every
                // look over the line sorted and locked it, finding nothing
                // to let go: a look cost 3 ms after a minute and 14 ms after
                // 30 (issue #12). The next use stamps it under this lock.
                r.host.used.store(0, Relaxed);
                made.take()
            } else {
                None
            }
        };
        if let Some((host, _)) = gone {
            r.host.gone.store(true, Relaxed);
            KINDS[2].fetch_add(1, Relaxed);
            KINDS[3].fetch_add(host.bytes, Relaxed);
            went += 1;
            bytes += host.bytes;
            if first.is_none() {
                first = Some(at);
            }
            crate::host::retire(host);
        }
    }
    back_to_card(&all, memory);
    SWEPT_US[0].fetch_add(1, Relaxed);
    SWEPT_US[1].fetch_add(began.elapsed().as_micros() as u64, Relaxed);
    SWEPT_US[2].fetch_max(began.elapsed().as_micros() as u64, Relaxed);
    if went > 0 {
        crate::host::trail(|| {
            format!(
                "sweep: {went} host copies of textures the title fills let go ({} KiB), each held by its title texture alone (no list, no slot); the first: title texture {:#x}",
                bytes >> 10,
                first.unwrap_or(0)
            )
        });
    }
}

/// Host copies made in the PC's memory while the card had no room
/// ([`textures_in_pc`]) stayed there for good: sampled over the bus for the
/// rest of the session (open item of v0.2.0-pre.5). Here, once the card is
/// under its line again (the headroom [`line_for`] leaves for the host's own
/// needs keeps what comes back from putting it over at once; the gate was a
/// tenth of the budget below the line, which steady play never reached:
/// 11.3 GB in use of an 11.0 GB budget with 24,000 textures in the PC's
/// memory, 2026-11-28), those that nothing holds (no
/// list not yet reset, no descriptor slot: the sweep's own rules, so no
/// shader can be reading them) and that were not used for 2 s and 4 frames
/// are let go, at most 64 MB a look; the next use makes the copy again,
/// in the card's memory as there is room, and uploads the title's bytes.
/// `VICTORY_TEXTURES_BACK=0`: they stay in the PC's memory, as before.
/// Called by [`let_go_idle`] with the table of textures held (a texture
/// leaves it before it is freed).
#[cfg(windows)]
fn back_to_card(all: &std::collections::BTreeSet<usize>, memory: Option<[u64; 4]>) {
    use std::sync::atomic::Ordering::Relaxed;
    const IDLE_MS: u64 = 2_000;
    const IDLE_FRAMES: u64 = 4;
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| wombatvi_formats::switch::default_on("VICTORY_TEXTURES_BACK")) {
        return;
    }
    let Some([budget, used, ..]) = memory else { return };
    if budget == 0 {
        return;
    }
    let used = used.saturating_sub(crate::pool::texture_room()) + crate::shadow::card_room_kept() + targets_room_kept();
    let room = back_room(room_line(budget), used);
    if room == 0 {
        return;
    }
    // Taken out of the list, and the list's lock let go: [`hosted`] takes
    // it while it holds a texture's `made`, which is taken here below.
    let mut list = std::mem::take(&mut *IN_PC_LIST.lock().unwrap_or_else(|e| e.into_inner()));
    if list.is_empty() {
        return;
    }
    let (mut went, mut bytes) = (0u64, 0u64);
    list.retain(|&at| {
        // Freed: out of the list.
        if !all.contains(&at) {
            return false;
        }
        if bytes >= room {
            return true;
        }
        // SAFETY: in the table, held by the caller: not freed meanwhile.
        let r = unsafe { &*(at as *const Resource) };
        let used = r.host.used.load(Relaxed);
        let mut made = r.host.made.lock().unwrap_or_else(|e| e.into_inner());
        let Some((host, _)) = made.as_ref() else {
            // Let go already (the next copy is made where there is room).
            return false;
        };
        if !in_pc_heap(&host.texture) {
            return false;
        }
        let idle = used != 0
            && crate::host::long_ago(used, IDLE_MS, IDLE_FRAMES)
            && !crate::texture::host_wrote(at)
            && std::sync::Arc::strong_count(host) == 1
            && crate::host::references(host.texture.as_resource()) == 1;
        if !idle {
            return true;
        }
        // As the sweep lets one go (`let_go_idle`): its staging state with
        // it, under the lock, so that the next use uploads it again.
        crate::texture::unstage(at as This);
        r.host.wanted.store(u32::MAX, Relaxed);
        r.host.used.store(0, Relaxed);
        if let Some((host, _)) = made.take() {
            r.host.gone.store(true, Relaxed);
            went += 1;
            bytes += host.bytes;
            crate::host::retire(host);
        }
        false
    });
    // Back with those added meanwhile.
    IN_PC_LIST.lock().unwrap_or_else(|e| e.into_inner()).extend(list);
    if went > 0 {
        let n = IN_PC_BACK[0].fetch_add(went, Relaxed) + went;
        IN_PC_BACK[1].fetch_add(bytes, Relaxed);
        if n == went || n / 500 != (n - went) / 500 {
            tracing::info!(
                so_far = n,
                mb = IN_PC_BACK[1].load(Relaxed) >> 20,
                now = went,
                "textures in the PC's memory let go to be made again in the card's memory, the card having room (VICTORY_TEXTURES_BACK=0: they stay)"
            );
        }
    }
}

/// What [`back_to_card`] may let go at one look: up to 64 MB while the
/// card's use, weighed as [`room`] weighs it, is under its line, and nothing
/// at or over the line. The gate was a tenth of the budget below the line,
/// so that what comes back does not put the card over at once; steady play
/// never came that low (11.3 GB in use of an 11.0 GB budget, 2026-11-28),
/// and a copy let go is made again only where [`room`] says there is room,
/// whose own headroom ([`line_for`], `VICTORY_ROOM_REAL`) bounds what comes
/// back.
#[cfg(any(windows, test))]
fn back_room(line: u64, used: u64) -> u64 {
    const MOST: u64 = 64 << 20;
    line.saturating_sub(used).min(MOST)
}

/// Since the start: looks of [`let_go_idle`], their microseconds, and the
/// longest one's.
#[cfg(windows)]
pub(crate) static SWEPT_US: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];

/// For the memory line: the host copies the sweep never lets go
/// ([`let_go_idle`] takes only copies of textures the title fills that the
/// host never copied into), by what would say they are dead weight. A
/// count and the bytes (twins included) of: the copies the host renders to
/// or writes; of them, those whose title memory is not mapped now (its
/// first page); those nothing has used for 30 seconds and 60 frames and
/// that no list and no slot holds; those that are both; the copies of
/// textures the title fills that the host copied into; and, of the first,
/// the placed ones. Render-target copies grew from 2,319 MB at the world's
/// first frame to 3,075 MB 150 s later in run 197 and never shrank, while
/// 26,517 copies of filled textures were let go to stay under the card's
/// line.
#[cfg(all(windows, feature = "diagnostics"))]
pub(crate) fn targets_census() -> [u64; 12] {
    use std::sync::atomic::Ordering::Relaxed;
    let mut c = [0u64; 12];
    let all = textures();
    for &at in all.iter() {
        // SAFETY: as in `let_go_idle`.
        let r = unsafe { &*(at as *const Resource) };
        let made = r.host.made.lock().unwrap_or_else(|e| e.into_inner());
        let Some((host, twin)) = made.as_ref() else {
            continue;
        };
        let copied_into = host.filled && crate::texture::host_wrote(at);
        if host.filled && !copied_into {
            continue;
        }
        let bytes = host.bytes + twin.as_ref().map_or(0, |t| t.colour.bytes);
        let mut add = |i: usize| {
            c[i] += 1;
            c[i + 1] += bytes;
        };
        if copied_into {
            add(8);
            continue;
        }
        add(0);
        let placed = r.host.placed.load(Relaxed);
        // Its first page: what is there of a texture starts there.
        let unmapped = placed && !crate::texture::committed(r.data().cast_const(), 1);
        let idle = crate::host::long_ago(r.host.used.load(Relaxed), 30_000, 60)
            && std::sync::Arc::strong_count(host) == 1
            && crate::host::references(host.texture.as_resource()) == 1;
        if unmapped {
            add(2);
        }
        if idle {
            add(4);
        }
        if unmapped && idle {
            add(6);
        }
        if placed {
            add(10);
        }
    }
    c
}

/// For the memory line: title textures with a host copy the host renders
/// to or writes and those copies' bytes (twins included); title textures
/// without a host copy and the bytes of title memory they are; host copies
/// of textures the title fills and their bytes; of all title textures,
/// the placed ones with a host copy; the bytes of the twins alone (the
/// layer's own: the console has no second texture for a depth texture
/// shaders write); and, of the host copies of placed textures the title
/// fills, the bytes of those whose title memory is not mapped any more and
/// of those a descriptor slot still shows (the card holds a texture the
/// title has given up for as long as a slot shows it). The last two are
/// estimates from every 16th such texture: asking Windows about the memory
/// of all 16,000 takes too long.
#[cfg(all(windows, feature = "diagnostics"))]
pub(crate) fn census() -> [u64; 10] {
    const EVERY: u64 = 16;
    let mut count = [0u64; 10];
    let mut placed_filled = 0u64;
    let all = textures();
    for &at in all.iter() {
        // SAFETY: as in `let_go_idle`.
        let r = unsafe { &*(at as *const Resource) };
        let made = r.host.made.lock().unwrap_or_else(|e| e.into_inner());
        match made.as_ref() {
            Some((host, twin)) => {
                let kind = if host.filled { 4 } else { 0 };
                count[kind] += 1;
                count[kind + 1] += host.bytes + twin.as_ref().map_or(0, |t| t.colour.bytes);
                count[7] += twin.as_ref().map_or(0, |t| t.colour.bytes);
                let placed = r.host.placed.load(std::sync::atomic::Ordering::Relaxed);
                if placed {
                    count[6] += 1;
                }
                if placed && host.filled {
                    placed_filled += 1;
                    // Its first page: a texture's smallest mips lie there,
                    // and are mapped first and unmapped last.
                    if placed_filled.is_multiple_of(EVERY) && !crate::texture::committed(r.data().cast_const(), 1) {
                        count[8] += host.bytes * EVERY;
                        if crate::host::references(host.texture.as_resource()) > 1 {
                            count[9] += host.bytes * EVERY;
                        }
                    }
                }
            }
            None => {
                count[2] += 1;
                count[3] += footprint(&r.desc).map_or(0, |f| f.size);
            }
        }
    }
    count
}

/// Host textures alive (the title's and the twins) and the bytes the host
/// gives them, for the memory line.
#[cfg(windows)]
pub(crate) static HOST_TEXTURES: [std::sync::atomic::AtomicU64; 2] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// The bytes the host allocates for `texture`.
#[cfg(windows)]
fn host_bytes(texture: &windows::Win32::Graphics::Direct3D12::ID3D12Resource) -> u64 {
    let Some(host) = crate::host::host() else {
        return 0;
    };
    // SAFETY: plain queries on a live resource and device.
    unsafe {
        let desc = texture.GetDesc();
        host.device.GetResourceAllocationInfo(0, &[desc]).SizeInBytes
    }
}

#[cfg(windows)]
impl HostTexture {
    pub(crate) fn flags(&self) -> u32 {
        self.flags
    }

    fn new(texture: windows::Win32::Graphics::Direct3D12::ID3D12Resource, state: u32) -> HostTexture {
        use std::sync::atomic::Ordering::Relaxed;
        let bytes = host_bytes(&texture);
        // SAFETY: a live texture.
        let flags = unsafe { texture.GetDesc() }.Flags.0 as u32;
        HOST_TEXTURES[0].fetch_add(1, Relaxed);
        HOST_TEXTURES[1].fetch_add(bytes, Relaxed);
        HostTexture {
            texture: NativeTexture::new(texture),
            state: std::sync::atomic::AtomicU32::new(state),
            bytes,
            filled: false,
            tiled: None,
            base: 0,
            serial: SERIAL.fetch_add(1, Relaxed) + 1,
            grown: Default::default(),
            holds: Default::default(),
            ahead: crate::texture::ahead::fresh(),
            flags,
        }
    }

    /// A texture made without memory of its own (`crate::tiles`): counted
    /// as a host texture of no bytes.
    fn new_tiled(
        texture: windows::Win32::Graphics::Direct3D12::ID3D12Resource,
        state: u32,
        tiled: crate::tiles::Tiled,
    ) -> HostTexture {
        HOST_TEXTURES[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // SAFETY: a live texture.
        let flags = unsafe { texture.GetDesc() }.Flags.0 as u32;
        HostTexture {
            texture: NativeTexture::new(texture),
            state: std::sync::atomic::AtomicU32::new(state),
            bytes: 0,
            filled: false,
            tiled: Some(tiled),
            base: 0,
            serial: SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1,
            grown: Default::default(),
            holds: Default::default(),
            ahead: crate::texture::ahead::fresh(),
            flags,
        }
    }
}

#[cfg(windows)]
impl Drop for HostTexture {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering::Relaxed;
        HOST_TEXTURES[0].fetch_sub(1, Relaxed);
        HOST_TEXTURES[1].fetch_sub(self.bytes, Relaxed);
        if self.filled {
            KINDS[0].fetch_sub(1, Relaxed);
            KINDS[1].fetch_sub(self.bytes, Relaxed);
        }
    }
}

/// How many textures placed in title memory have a resource of ours
/// (never released), for the memory line.
#[cfg(all(windows, feature = "diagnostics"))]
pub(crate) fn placed_textures() -> u64 {
    // SAFETY: the process registry outlives this call.
    unsafe { wombatvi_texreg_placed_count_v1(crate::texture::registry::handle()) }
}

/// Moves the host texture to `wanted` (a host texture state); the host
/// resource and the state it leaves, if that is a change.
#[cfg(windows)]
pub(crate) fn host_transition(this: This, wanted: u32) -> Option<(*mut c_void, u32)> {
    use windows::core::Interface;
    let (host, _) = hosted(this, true)?;
    let before = host
        .state
        .swap(wanted, std::sync::atomic::Ordering::Relaxed);
    (before != wanted).then(|| (host.texture.as_raw(), before))
}

/// The host GPU's copy of a title resource, if it has one: made now if
/// this is the texture's first use ([`Hosted`]). Asking is a use; what must
/// not count as one asks `host_made`.
#[cfg(windows)]
pub(crate) fn host_resource<'a>(
    this: This,
) -> Option<&'a windows::Win32::Graphics::Direct3D12::ID3D12Resource> {
    if this.is_null() {
        return None;
    }
    let (host, _) = hosted(this, true)?;
    // SAFETY: the resource holds the host copy until the title releases it
    // (lists and slots that name the texture hold it past that), or until
    // `let_go_idle` takes it: only from a texture the title fills, that no
    // list and no slot holds and that nothing asked for in seconds (the
    // asking just made is noted under the same lock).
    Some(unsafe { &*std::ptr::from_ref(&host.texture) })
}

/// Whether `this` is a valid title resource created by this runtime.
#[cfg(windows)]
pub(crate) fn is_resource(this: This) -> bool {
    let mut table = [0; size_of::<usize>()];
    crate::host::read_into(this.cast(), &mut table)
        && usize::from_ne_bytes(table) == RESOURCE_FUNCTIONS.0.as_ptr() as usize
}

/// A title texture's host copy, shared, for a list to hold.
#[cfg(windows)]
pub(crate) fn host_copy(this: This) -> Option<std::sync::Arc<HostTexture>> {
    if this.is_null() {
        return None;
    }
    hosted(this, true).map(|made| made.0)
}

/// A title texture's host copy if it is made; not made here.
#[cfg(windows)]
pub(crate) fn made_copy(this: This) -> Option<std::sync::Arc<HostTexture>> {
    if this.is_null() {
        return None;
    }
    hosted(this, false).map(|made| made.0)
}

/// Host copies of textures the title fills, made while the card has no room
/// for them, go into the PC's memory, which the card reads over the bus
/// (`VICTORY_TEXTURES_IN_PC=0`: they wait for room, as before). Run
/// pre5-test4 (Series S, a budget of 6 GB): with the card at its line, the
/// faces and some surfaces of the first scene stayed black while 2,700 textures
/// waited; read from the PC's memory they are slower to sample, not black.
/// Only while the PC's memory shared with the card is under three quarters
/// of the system's budget for it ([`pc_room`]).
#[cfg(windows)]
pub(crate) fn textures_in_pc() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::default_on("VICTORY_TEXTURES_IN_PC"))
}

/// Whether a texture may be made in the PC's memory now ([`textures_in_pc`]):
/// `memory` as [`crate::host::Host::video_memory`] gives it.
#[cfg(windows)]
pub(crate) fn pc_room(memory: Option<[u64; 4]>) -> bool {
    textures_in_pc() && memory.is_some_and(|[_, _, budget, used]| {
        #[cfg(feature = "hybrid-preload")]
        if native_admission::enabled() {
            return native_admission::pc_room(budget, used);
        }
        budget > 0 && used < budget / 4 * 3
    })
}

#[cfg(windows)]
thread_local! {
    static IN_PC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The last host texture this thread made went into the PC's memory
    /// (set by [`host_texture_as`], taken by [`hosted`]).
    static MADE_IN_PC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Title textures (by address) whose host copy was made in the PC's memory
/// ([`textures_in_pc`]): [`back_to_card`] lets those copies go once the card
/// has room again, so that their next use makes them in the card's memory.
#[cfg(windows)]
static IN_PC_LIST: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

/// Since the start: host copies in the PC's memory let go to be made again
/// in the card's memory ([`back_to_card`]), their bytes.
#[cfg(windows)]
pub(crate) static IN_PC_BACK: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// Whether `texture` lies in a custom heap of the PC's memory (as
/// [`host_texture_as`] makes textures [`textures_in_pc`]); a reserved
/// texture (no heap) is not.
#[cfg(windows)]
fn in_pc_heap(texture: &windows::Win32::Graphics::Direct3D12::ID3D12Resource) -> bool {
    use windows::Win32::Graphics::Direct3D12::*;
    let mut props = D3D12_HEAP_PROPERTIES::default();
    // SAFETY: a plain query into a struct of ours.
    unsafe { texture.GetHeapProperties(Some(&raw mut props), None) }
        .is_ok_and(|()| props.Type == D3D12_HEAP_TYPE_CUSTOM && props.MemoryPoolPreference == D3D12_MEMORY_POOL_L0)
}

/// Textures made in the PC's memory ([`in_pc`]) since the start: count, bytes.
#[cfg(windows)]
pub(crate) static IN_PC_MADE: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// While it lives, the host textures this thread makes for textures the title
/// fills go into the PC's memory ([`textures_in_pc`]).
#[cfg(windows)]
pub(crate) struct InPc(bool);

#[cfg(windows)]
impl InPc {
    pub(crate) fn new() -> Self {
        Self(IN_PC.replace(true))
    }
}

#[cfg(windows)]
impl Drop for InPc {
    fn drop(&mut self) {
        IN_PC.set(self.0);
    }
}

/// A host texture like the title's: same description, in GPU memory,
/// without the console's layout and flags.
#[cfg(windows)]
fn host_texture(
    desc: &ResourceDesc,
    state: u32,
    clear: *const c_void,
) -> Option<windows::Win32::Graphics::Direct3D12::ID3D12Resource> {
    host_texture_as(desc, state, clear, false)
}

/// [`host_texture`]; `reserved`: without memory of its own, to be given
/// tiles level by level (`crate::tiles`).
#[cfg(windows)]
fn host_texture_as(
    desc: &ResourceDesc,
    state: u32,
    clear: *const c_void,
    reserved: bool,
) -> Option<windows::Win32::Graphics::Direct3D12::ID3D12Resource> {
    use windows::Win32::Graphics::Direct3D12::*;
    const PC_FLAGS: u32 = 0xf; // render target, depth, UAV, no shader access
    if desc.dimension == BUFFER {
        return None;
    }
    let host = crate::host::host()?;
    let mut d = *desc;
    d.layout = 0;
    d.alignment = 0;
    d.flags &= PC_FLAGS;
    // PC refuses depth targets that are also unordered-access (the console
    // allows both; the title's shadow maps ask for it).
    // The host copy loses the unordered access: shaders write a colour
    // twin instead ([`Twin`]).
    const DEPTH: u32 = 2;
    const UNORDERED: u32 = 4;
    if d.flags & DEPTH != 0 {
        if d.flags & UNORDERED != 0 {
            DEPTH_UNORDERED[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        d.flags &= !UNORDERED;
    }
    d.format = pc_format(d.format);
    const TARGET: u32 = 1;
    if d.flags & (TARGET | UNORDERED) != 0 {
        d.format = target_format(d.format);
    }
    const DENY_SHADER_RESOURCE: u32 = 8;
    if d.flags & DENY_SHADER_RESOURCE == 0
        && let Some(&(_, typeless)) = DEPTH_FORMATS.iter().find(|&&(f, _)| f == d.format)
    {
        d.format = typeless;
    }
    // The host has no sRGB unordered access: such textures are typeless,
    // their unordered access views plain UNORM.
    if d.flags & UNORDERED != 0 && SRGB.iter().any(|&(srgb, _)| srgb == d.format) {
        d.format = family(d.format);
    }
    // The clear value names the format too: format, then color or depth
    // and stencil (5 words).
    let clear_value = (!clear.is_null()).then(|| {
        // SAFETY: the title passes a whole clear value.
        let mut value = unsafe { clear.cast::<[u32; 5]>().read_unaligned() };
        value[0] = pc_format(value[0]);
        if d.flags & (TARGET | UNORDERED) != 0 {
            value[0] = target_format(value[0]);
        }
        value
    });
    // In the PC's memory ([`in_pc`]): a texture the title fills that only
    // shaders read, with no memory given level by level.
    let pc = IN_PC.get() && !reserved && fills(desc) && clear_value.is_none() && d.flags & PC_FLAGS == 0;
    let heap = if pc {
        D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_CUSTOM,
            CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_NOT_AVAILABLE,
            MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
            ..Default::default()
        }
    } else {
        D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        }
    };
    // A texture the title fills, whose every subresource is uploaded before
    // anything reads it: cut from a block (what the piece held before shows
    // in no texel).
    if fills(desc)
        && d.sample_count <= 1
        && clear_value.is_none()
        && upload_readable(desc)
        // SAFETY: the description has the host layout, as below.
        && let Some(t) = unsafe {
            let state = D3D12_RESOURCE_STATES(crate::host::legal_for(d.flags, crate::host::texture_state(state)) as i32);
            // For want of room: free space in card blocks first, which adds
            // nothing to the card's memory in use (`pool::holes_first`).
            let in_holes = if pc && crate::pool::holes_first() {
                crate::pool::texture_in_holes(&host.device, (&raw const d).cast(), state)
            } else {
                None
            };
            match in_holes {
                Some(t) => Some((t, false)),
                None if pc => crate::pool::texture_pc(&host.device, (&raw const d).cast(), state).map(|t| (t, true)),
                None => crate::pool::texture(&host.device, (&raw const d).cast(), state).map(|t| (t, false)),
            }
        }
    {
        let (t, pc) = t;
        if pc {
            note_in_pc(&host.device, &t);
        }
        crate::host::name(&t, || {
            format!(
                "texture {}x{} f{} flags {:#x} ({})",
                d.width,
                d.height,
                d.format,
                d.flags,
                if pc { "in a PC block" } else { "in a block" }
            )
        });
        return Some(t);
    }
    let mut texture: Option<ID3D12Resource> = None;
    let made = if host_copy_fails(2) {
        Err(windows::Win32::Foundation::E_OUTOFMEMORY.into())
    } else if reserved {
        // The card's own layout of 64 KiB tiles, which a reserved texture
        // must have.
        d.layout = D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE.0 as u32;
        // SAFETY: as below; a texture the title fills has no clear value.
        unsafe {
            host.device.CreateReservedResource(
                (&raw const d).cast(),
                D3D12_RESOURCE_STATES(
                    crate::host::legal_for(d.flags, crate::host::texture_state(state)) as i32,
                ),
                None,
                &mut texture,
            )
        }
    } else {
        // SAFETY: the description has the host layout (checked size, same
        // fields); the out pointer is ours.
        unsafe {
            host.device.CreateCommittedResource(
                &heap,
                crate::host::not_resident(),
                (&raw const d).cast(),
                D3D12_RESOURCE_STATES(
                    crate::host::legal_for(d.flags, crate::host::texture_state(state)) as i32,
                ),
                // The same layout: format, then color or depth and stencil.
                clear_value.as_ref().map(|v| std::ptr::from_ref(v).cast()),
                &mut texture,
            )
        }
    };
    if let Err(e) = &made {
        crate::residency::allocation_error(e);
        tracing::warn!(error = %e, desc = ?d, reserved, "no host texture");
    }
    if !reserved
        && made.is_ok()
        && let Some(t) = &texture
        && let Err(e) = crate::host::resident(&host.device, t).and_then(|()| crate::host::mapped(&host.device))
    {
        tracing::warn!(error = %e, desc = ?d, "a host texture is not resident");
        texture = None;
    }
    if let Some(t) = &texture {
        if pc {
            note_in_pc(&host.device, t);
        }
        crate::host::name(t, || {
            format!("texture {}x{} f{} flags {:#x}{}", d.width, d.height, d.format, d.flags, if pc { " (PC memory)" } else { "" })
        });
    }
    texture
}

/// Updates PC-memory texture flags, counters, and periodic totals.
#[cfg(windows)]
fn note_in_pc(
    device: &windows::Win32::Graphics::Direct3D12::ID3D12Device,
    texture: &windows::Win32::Graphics::Direct3D12::ID3D12Resource,
) {
    use std::sync::atomic::Ordering::Relaxed;
    MADE_IN_PC.set(true);
    // SAFETY: a plain query of the texture's size.
    let bytes = unsafe { device.GetResourceAllocationInfo(0, &[texture.GetDesc()]) }.SizeInBytes;
    let n = IN_PC_MADE[0].fetch_add(1, Relaxed) + 1;
    IN_PC_MADE[1].fetch_add(bytes, Relaxed);
    if n == 1 || n.is_multiple_of(1000) {
        tracing::info!(
            so_far = n,
            mb = IN_PC_MADE[1].load(Relaxed) >> 20,
            "textures made in the PC's memory, the card having no room (VICTORY_TEXTURES_IN_PC=0: they wait)"
        );
    }
}

/// The host copy of title texture `this` if it is made and was made
/// without memory of its own (`crate::tiles`); it is not made here.
#[cfg(windows)]
pub(crate) fn host_tiled(this: This) -> Option<OnDemand> {
    if this.is_null() || !crate::tiles::wanted() {
        return None;
    }
    hosted(this, false).map(|(host, _)| host).filter(|host| host.tiled.is_some()).map(OnDemand)
}

/// The first level a view of title texture `this` may show, if its host
/// copy is made level by level and some level is held and has memory
/// (`crate::tiles::Tiled::first_shown`).
#[cfg(windows)]
pub(crate) fn first_shown(this: This) -> Option<u32> {
    host_tiled(this)?.tiled()?.first_shown()
}

/// A host copy made without memory of its own (`crate::tiles`), as a
/// submission-time step of a list holds it.
#[cfg(windows)]
#[derive(Clone)]
pub(crate) struct OnDemand(std::sync::Arc<HostTexture>);

// SAFETY: the host texture is named only in queue calls, which any thread
// may make; what it has been given is behind a lock of its own.
#[cfg(windows)]
unsafe impl Send for OnDemand {}
// SAFETY: as above.
#[cfg(windows)]
unsafe impl Sync for OnDemand {}

#[cfg(windows)]
impl OnDemand {
    pub(crate) fn tiled(&self) -> Option<&crate::tiles::Tiled> {
        self.0.tiled.as_ref()
    }

    /// [`crate::tiles::Tiled::uploaded`]; `memory`: where the texture's
    /// title memory starts (its slots are made again if the first level
    /// they may show changed).
    /// Held levels get tiles only while the card has room ([`room`]).
    /// Returns whether a level is still without its tiles: the caller
    /// records the upload again later.
    pub(crate) fn uploaded(&self, held: u32, memory: u64) -> bool {
        let Some(tiled) = &self.0.tiled else {
            return false;
        };
        let (changed, waiting) = tiled.uploaded(&self.0.texture, held, room(crate::host::host().and_then(|h| h.video_memory())));
        if changed {
            crate::descriptor::host::levels_changed(memory);
        }
        if waiting {
            crate::tiles::STATS[9].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        waiting
    }

    /// [`crate::tiles::Tiled::card_wrote`]; `memory` as above.
    pub(crate) fn card_wrote(&self, levels: u32, memory: u64) {
        if let Some(tiled) = &self.0.tiled
            && tiled.card_wrote(&self.0.texture, levels)
        {
            crate::descriptor::host::levels_changed(memory);
        }
    }
}

/// A texture's console memory and description; `None` for buffers.
pub(crate) fn texture_memory(this: This) -> Option<(*const u8, ResourceDesc)> {
    if this.is_null() {
        return None;
    }
    let r = resource(this);
    (r.desc.dimension != BUFFER).then(|| (r.data().cast_const(), r.desc))
}

/// Whether resource `this` lies in memory the title mapped itself (made at
/// an address): the only resource memory that can be unmapped while the
/// resource lives. A committed resource's memory and a heap's are ours,
/// allocated and zeroed whole when they were made.
pub(crate) fn at_title_address(this: This) -> bool {
    if this.is_null() {
        return false;
    }
    #[cfg(windows)]
    return resource(this).backing.release.is_none();
    #[cfg(not(windows))]
    matches!(resource(this).backing, Backing::Address(_))
}

/// A buffer's host memory and size; `None` for textures.
pub(crate) fn buffer_bytes(this: This) -> Option<(*mut u8, u64)> {
    if this.is_null() {
        return None;
    }
    let r = resource(this);
    (r.desc.dimension == BUFFER).then(|| (r.data(), r.desc.width))
}

impl Resource {
    #[cfg(windows)]
    fn data(&self) -> *mut u8 {
        self.backing.data
    }

    #[cfg(not(windows))]
    fn data(&self) -> *mut u8 {
        match self.backing {
            Backing::Committed(ref memory) => memory.ptr.as_ptr(),
            // SAFETY: placement checked the range lies inside the heap.
            Backing::Placed { heap, offset } => unsafe {
                (*heap.cast::<Heap>())
                    .memory
                    .ptr
                    .as_ptr()
                    .add(offset as usize)
            },
            Backing::Address(at) => at,
        }
    }
}

fn resource<'a>(this: This) -> &'a Resource {
    // SAFETY: called from resource methods only.
    unsafe { &*this.cast::<Resource>() }
}

// The creation methods' own arguments, passed on.
#[allow(clippy::too_many_arguments)]
fn hand_out_resource(
    desc: ResourceDesc,
    heap: HeapProperties,
    heap_flags: u32,
    backing: Backing,
    state: u32,
    clear: *const c_void,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    #[cfg(not(windows))]
    let _ = (state, clear);
    let resource = Box::new(Resource {
        object: Object::new(&RESOURCE_FUNCTIONS),
        desc,
        heap,
        heap_flags,
        #[cfg(all(windows, feature = "diagnostics"))]
        backing_description: match &backing {
            Backing::Committed(memory) => BackingDescription::Committed(memory.attributes),
            Backing::Placed { offset, .. } => BackingDescription::Placed(*offset),
            Backing::Address(_) => BackingDescription::Address,
        },
        #[cfg(windows)]
        backing: NativeBacking::new(backing),
        #[cfg(not(windows))]
        backing,
        #[cfg(windows)]
        host: Hosted {
            made: std::sync::Mutex::new(None),
            state,
            // SAFETY: the title passes a whole clear value (the format,
            // then color or depth and stencil: 5 words) or null.
            clear: (!clear.is_null()).then(|| unsafe { clear.cast::<[u32; 5]>().read_unaligned() }),
            used: std::sync::atomic::AtomicU64::new(0),
            refused: std::sync::atomic::AtomicBool::new(false),
            gone: std::sync::atomic::AtomicBool::new(false),
            placed: std::sync::atomic::AtomicBool::new(false),
            wanted: std::sync::atomic::AtomicU32::new(u32::MAX),
            grown: std::sync::atomic::AtomicBool::new(false),
        },
    });
    // The host copy waits for the texture's first use ([`Hosted`]).
    #[cfg(windows)]
    if desc.dimension != BUFFER {
        let at = std::ptr::from_ref::<Resource>(&resource) as usize;
        textures().insert(at);
        crate::texback::replaced(resource.data() as usize);
        // A texture the host renders to or writes: where it lies, for views
        // the title places in its memory ([`alias_of`], [`placed_inside_target`]).
        if !fills(&desc) {
            let bytes = footprint(&desc).map_or(1, |f| f.size.max(1));
            crate::texture::registry::mark(
                at,
                resource.data() as u64,
                bytes,
                crate::texture::registry::TARGET,
                Some(&registry_shape(&desc)),
            );
            // RT.A3: its guest layout, for plans of views unlike it.
            if let Some(guest) = guest_layout(&desc) {
                crate::texture::registry::describe(at, &guest);
            }
        }
        if !lazy() {
            let _ = hosted(at as This, true);
        }
    }
    #[cfg(windows)]
    if desc.dimension == BUFFER {
        let at = std::ptr::from_ref::<Resource>(&resource) as usize;
        crate::shadow::register(at, resource.data() as u64, desc.width);
    }
    object::hand_out(RESOURCE, resource, iid, &RESOURCE_IIDS, out)
}

#[cfg(windows)]
impl Drop for Resource {
    fn drop(&mut self) {
        // Out of the table of textures first: the sweep looks at the ones
        // in it, under its lock.
        if self.desc.dimension != BUFFER {
            let address = std::ptr::from_ref::<Resource>(self) as usize;
            crate::texback::released(address);
            textures().remove(&address);
            // Before it is freed: no view finds it as the texture it shows.
            crate::texture::registry::forget(address);
        }
        let made = self
            .host
            .made
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        #[cfg(feature = "diagnostics")]
        if made
            .as_ref()
            .is_some_and(|(h, _)| std::sync::Arc::strong_count(h) > 1)
        {
            // Before lists held their textures, this freed a texture that
            // lists not yet run still named (a GPU page fault).
            static OUTLIVED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = OUTLIVED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if n.is_power_of_two() {
                tracing::info!(
                    n,
                    desc = ?self.desc,
                    "a title texture was released while a list not yet reset names its host copy"
                );
            }
        }
        // A running submission may still read the host copy (and a depth
        // texture's colour twin).
        if let Some((host, twin)) = made {
            crate::host::retire(host);
            if let Some(twin) = twin {
                crate::host::retire(twin);
            }
        }
        crate::texture::forget(std::ptr::from_ref::<Resource>(self) as usize);
        crate::descriptor::forget(std::ptr::from_ref::<Resource>(self) as usize);
        if self.desc.dimension == BUFFER {
            crate::shadow::unregister(
                std::ptr::from_ref::<Resource>(self) as usize,
                self.data() as u64,
            );
        }
    }
}

pub(crate) extern "system" fn create_committed(
    _: This,
    heap: *const HeapProperties,
    heap_flags: u32,
    desc: *const ResourceDesc,
    state: u32,
    clear: *const c_void,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    // SAFETY: the title passes both descriptions (null is tolerated).
    let (Some(&heap), Some(&desc)) = (unsafe { (heap.as_ref(), desc.as_ref()) }) else {
        return E_INVALIDARG;
    };
    let Some(info) = footprint(&desc) else {
        tracing::warn!(?desc, "no size for this resource");
        return E_INVALIDARG;
    };
    tracing::debug!(
        dimension = desc.dimension,
        size = info.size,
        heap = heap.kind,
        "committed resource"
    );
    let memory = match Memory::for_resource(info, heap.kind) {
        Ok(memory) => memory,
        Err(hr) => {
            refused("a committed resource", hr, info.size, heap.kind, desc.dimension);
            return hr;
        }
    };
    hand_out_resource(
        desc,
        heap,
        heap_flags,
        Backing::Committed(memory),
        state,
        clear,
        iid,
        out,
    )
}

/// Device method 0x3f8, inferred from the title's calls
/// (title+0x193e1b4: its back buffers, heap flag "allow display"): the
/// committed resource creation of the enhanced-barrier interfaces,
/// `(heap, heap flags, desc1, initial layout, clear value, protected
/// session, castable format count, castable formats, iid, out)`. The host
/// copy starts in the common state, as layouts are not tracked.
#[allow(clippy::too_many_arguments)] // the method's own arguments
pub(crate) extern "system" fn create_committed3(
    this: This,
    heap: *const HeapProperties,
    heap_flags: u32,
    desc: *const ResourceDesc,
    _layout: u32,
    clear: *const c_void,
    _protected: This,
    _castable_count: u32,
    _castable: *const u32,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    const COMMON: u32 = 0;
    create_committed(this, heap, heap_flags, desc, COMMON, clear, iid, out)
}

/// Registered page pools (64 KiB pages the title maps into tiled
/// resources by page index): first address and page count; a handle is an
/// index plus one, a removed pool leaves `None`.
static PAGE_POOLS: std::sync::Mutex<Vec<Option<(u64, u32)>>> = std::sync::Mutex::new(Vec::new());

fn page_pools() -> std::sync::MutexGuard<'static, Vec<Option<(u64, u32)>>> {
    PAGE_POOLS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Device method 0x250: `(address, page count, handle out)`.
pub(crate) extern "system" fn register_page_pool(
    _: This,
    address: u64,
    pages: u32,
    out: *mut usize,
) -> HRESULT {
    if out.is_null() || pages == 0 || !address.is_multiple_of(KIB_64) {
        return E_INVALIDARG;
    }
    tracing::debug!(address = format_args!("{address:#x}"), pages, "page pool");
    let mut pools = page_pools();
    pools.push(Some((address, pages)));
    // SAFETY: checked non-null; the title passes room for a handle.
    unsafe { out.write(pools.len()) };
    S_OK
}

/// Device method 0x258.
pub(crate) extern "system" fn unregister_page_pool(_: This, handle: usize) -> HRESULT {
    match page_pools().get_mut(handle.wrapping_sub(1)) {
        Some(pool @ Some(_)) => {
            *pool = None;
            S_OK
        }
        _ => E_INVALIDARG,
    }
}

/// Device method 0x428, one of the `ID3D12Device9` to `ID3D12Device11`
/// additions. From the title's call: a resource at a virtual
/// address the title mapped itself, `(address, desc1, initial barrier
/// layout, clear value, iid, out)`, as `CreatePlacedResourceX` with
/// enhanced barriers. GPU addresses are CPU addresses, so the resource is
/// a view of that memory. `D3D12_RESOURCE_DESC1` starts like the plain
/// description; its sampler feedback region is not needed.
pub(crate) extern "system" fn create_at_address(
    _: This,
    address: u64,
    desc: *const ResourceDesc,
    layout: u32,
    clear: *const c_void,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    // SAFETY: the title passes a description (null is tolerated).
    let Some(&desc) = (unsafe { desc.as_ref() }) else {
        return E_INVALIDARG;
    };
    if address == 0 {
        return E_INVALIDARG;
    }
    tracing::debug!(
        address = format_args!("{address:#x}"),
        dimension = desc.dimension,
        width = desc.width,
        layout,
        "resource at an address"
    );
    const COMMON: u32 = 0;
    const DEFAULT: HeapProperties = HeapProperties {
        kind: 1,
        cpu_pages: 0,
        pool: 0,
        creation_nodes: 1,
        visible_nodes: 1,
    };
    hand_out_resource(
        desc,
        DEFAULT,
        0,
        Backing::Address(address as *mut u8),
        COMMON,
        clear,
        iid,
        out,
    )
}

/// Textures the title placed in its own memory and views without a
/// resource object (device 0x230, the title's streamed and
/// interface textures), by address and description: a resource at that
/// address, made the first time a draw reads one.
/// The resource is kept for the run (views and lists name its address);
/// its host texture is let go when nothing names it any more
/// ([`let_go_idle`]) and made again on the next use.
#[cfg(windows)]
static PLACED_CREATION: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(windows)]
fn cached_placed_view(address: u64, words: &[u32; 14]) -> Option<This> {
    // SAFETY: native lookup borrows the description only for this call.
    let found = unsafe {
        wombatvi_texreg_placed_find_v1(crate::texture::registry::handle(), address, words.as_ptr())
    };
    (!found.is_null()).then_some(found)
}

/// The placed textures asked for with filler words set, as asked
/// (address and description): for [`PLACED_TWINS`]. Diagnostics builds
/// only: nothing outside `copystat` (itself diagnostics-only) consumes
/// [`placed_filler_twins`], so a build without that feature carries
/// neither this set nor its own mutex, nor the per-call tracking in
/// [`texture_at`] that would otherwise take it on every placed-texture
/// lookup, hit or not.
#[cfg(all(windows, feature = "diagnostics"))]
static PLACED_RAW: std::sync::Mutex<std::collections::BTreeSet<(u64, [u32; 14])>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// Placed textures asked for a second time with other filler words in
/// their description: each was a second resource and host copy before the
/// filler was left out of the key ([`texture_at`]). Diagnostics builds
/// only; see [`PLACED_RAW`].
#[cfg(all(windows, feature = "diagnostics"))]
static PLACED_TWINS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// See [`PLACED_TWINS`].
#[cfg(all(windows, feature = "diagnostics"))]
pub(crate) fn placed_filler_twins() -> u64 {
    PLACED_TWINS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Width, height and format of texture `this` (`None` for a buffer), for
/// `crate::texback`'s kinds.
#[cfg(windows)]
pub(crate) fn texture_kind(this: This) -> Option<(u64, u32, u32)> {
    if this.is_null() {
        return None;
    }
    let r = resource(this);
    const TEXTURE_2D: u32 = 3;
    (r.desc.dimension == TEXTURE_2D && r.desc.sample_count <= 1)
        .then_some((r.desc.width, r.desc.height, r.desc.format))
}

/// Texture `this`'s console layout (one plane), where it lies in title
/// memory and the bytes that layout takes, for `crate::texback`; `None` for
/// a buffer or a texture with planes. An `R32_FLOAT` texture at a 64 KiB
/// boundary in `SW_64KB_R_X` (a water height map) is addressed with the
/// console's pipes and packers. TEXTURE.NUKE P0.8: the Fortran engine
/// (`wtl::TitleLayout`; was the Rust `Layout` with `configure_render_xor`).
#[cfg(windows)]
pub(crate) fn title_texture(this: This) -> Option<(crate::texture::wtl::TitleLayout, usize, usize)> {
    if this.is_null() {
        return None;
    }
    let r = resource(this);
    if r.desc.dimension == BUFFER {
        return None;
    }
    let desc = texture_desc(&r.desc)?;
    let (layout, 1) = crate::texture::wtl::first_plane(&desc)? else {
        return None;
    };
    let (size, _) = crate::texture::wtl::extent(&desc)?;
    let at = r.data() as usize;
    const R32_FLOAT: u32 = 41;
    let pipes = if r.desc.format == R32_FLOAT && at.is_multiple_of(65536) {
        match crate::console::current() {
            crate::console::Console::SeriesS => 8,
            crate::console::Console::SeriesX => 32,
        }
    } else {
        0
    };
    Some((crate::texture::wtl::TitleLayout::new(layout, pipes), at, size as usize))
}
/// The bytes of title memory a texture with the resource description
/// `desc` (as words) takes where the title placed it; `None` for a buffer
/// and for a description without a size.
#[cfg(windows)]
pub(crate) fn placed_bytes(desc: &[u32; 14]) -> Option<u64> {
    // SAFETY: 56 bytes in the description's layout.
    let d = unsafe { desc.as_ptr().cast::<ResourceDesc>().read_unaligned() };
    if d.dimension == BUFFER {
        return None;
    }
    footprint(&d).map(|f| f.size)
}

/// The resource [`texture_at`] made for a texture placed at `address` with
/// the description `desc`, if it has made one: never made here (for the
/// frame listing, which must not count as a use).
#[cfg(all(windows, feature = "diagnostics"))]
pub(crate) fn texture_at_made(address: u64, desc: &[u32; 14]) -> Option<This> {
    placed_known(address, desc)
}

/// PHONE.TRACE (diagnostics): the title memory a texture takes, as the
/// texture registry and [`alias_of`] compare it: its start and its bytes.
/// `None` for a buffer or a texture whose size is not known.
#[cfg(all(windows, feature = "diagnostics"))]
pub(crate) fn guest_span(this: This) -> Option<(u64, u64)> {
    if this.is_null() {
        return None;
    }
    let r = resource(this);
    if r.desc.dimension == BUFFER {
        return None;
    }
    footprint(&r.desc).map(|f| (r.data() as u64, f.size))
}

/// PHONE.TRACE (diagnostics): a resource description given as words, in
/// short (dimension, size, levels, format, layout, flags).
#[cfg(all(windows, feature = "diagnostics"))]
pub(crate) fn describe_words(desc: &[u32; 14]) -> String {
    // SAFETY: 56 bytes in the description's layout.
    let d = unsafe { desc.as_ptr().cast::<ResourceDesc>().read_unaligned() };
    format!(
        "dim {} {}x{}x{} levels {} f{} layout {:#x} flags {:#x}",
        d.dimension, d.width, d.height, d.depth_or_array_size, d.mip_levels, d.format, d.layout, d.flags
    )
}

/// PHONE.TRACE (diagnostics): for a texture made for a placed view, what
/// the host does with it: whether it has a host copy, and which target
/// [`alias_of`] copies it from (whole or in part), if any.
#[cfg(all(windows, feature = "diagnostics"))]
pub(crate) fn placed_fate(this: This) -> String {
    let copy = if made_copy(this).is_some() { "has a host copy" } else { "no host copy yet" };
    match alias_of(this) {
        Some(a) => format!("{copy}; alias of {:?} ({})", a.source, if a.complete { "complete" } else { "partial" }),
        None => format!("{copy}; no alias (filled from title memory)"),
    }
}

/// From which level on the title texture's host copy was filled, and from
/// which bytes (diagnostics).
#[cfg(all(windows, feature = "diagnostics"))]
pub(crate) fn texture_held(resource: This) -> Option<(u32, crate::texture::Digest)> {
    *made_copy(resource)?.holds.lock().unwrap_or_else(|e| e.into_inner())
}

/// The resource for a texture placed at `address` with the resource
/// description `desc` (as words), made on first use.
#[cfg(windows)]
pub(crate) fn texture_at(address: u64, desc: &[u32; 14]) -> Option<This> {
    // Words 1 and 13 of the description are the filler of its layout
    // (after the dimension, and at the end): the title leaves there what
    // its stack held, and two views of one texture that differed only in
    // them each got a resource and a host copy of their own, on a card
    // that fills at world entry. They are not part of what a texture is.
    // `VICTORY_PLACED_FILLER=1`: kept in the key, as before.
    static KEPT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // Only the diagnostics-only filler-twins tracking below reads `raw`;
    // the functional cache key is `key` alone.
    #[cfg(feature = "diagnostics")]
    let raw = *desc;
    let mut key = *desc;
    if !*KEPT.get_or_init(|| wombatvi_formats::switch::on("VICTORY_PLACED_FILLER")) {
        key[1] = 0;
        key[13] = 0;
    }
    let desc = &key;
    let _creation = PLACED_CREATION.lock().unwrap_or_else(|e| e.into_inner());
    // How many resources the filler alone would have added (a count for
    // the log: `placed_filler_twins`). Diagnostics builds only: without
    // that feature this whole block -- its mutex, its set, and its O(seen
    // so far at this address) scan on every new raw description -- does
    // not exist, not just "does nothing"; see `PLACED_RAW`.
    #[cfg(feature = "diagnostics")]
    if raw != key {
        let mut seen = PLACED_RAW.lock().unwrap_or_else(|e| e.into_inner());
        if seen.insert((address, raw)) {
            let others = seen.range((address, [0; 14])..=(address, [u32::MAX; 14])).filter(|(_, r)| {
                let mut blank = *r;
                blank[1] = 0;
                blank[13] = 0;
                blank == key
            });
            if others.count() > 1 {
                PLACED_TWINS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }
    if let Some(view) = cached_placed_view(address, desc) {
        return Some(view);
    }
    // SAFETY: 56 bytes in the description's layout.
    let d = unsafe { desc.as_ptr().cast::<ResourceDesc>().read_unaligned() };
    if d.dimension == BUFFER {
        return None;
    }
    let mut out = std::ptr::null();
    let made = create_at_address(
        std::ptr::null(),
        address,
        &d,
        0,
        std::ptr::null(),
        &RESOURCE_IIDS[0],
        &mut out,
    );
    if made != S_OK {
        return None;
    }
    // PHONE.P0 / SHADOW.ALIAS evidence: textures filled from title memory.
    #[cfg(feature = "diagnostics")]
    if fills(&d)
        && let Some(bytes) = placed_bytes(desc)
    {
        crate::capture::native::placed(out as usize, address, bytes);
    }
    crate::texture::placed_in_host_written(address, desc);
    resource(out)
        .host
        .placed
        .store(true, std::sync::atomic::Ordering::Relaxed);
    // (RT.A3: a view inside a target that has an exact source is copied.)
    if alias_of(out).is_none() {
        placed_inside_target(address, out);
    }
    extern "C" fn release_view(guest: *mut c_void) {
        resource_release(guest.cast());
    }
    // SAFETY: out owns the new guest reference. The registry takes it only
    // on success. PLACED_CREATION serializes the lookup and publication.
    let inserted = unsafe {
        wombatvi_texreg_placed_insert_v1(
            crate::texture::registry::handle(), address, desc.as_ptr(), out.cast_mut().cast(), release_view,
        )
    };
    if inserted != 1 {
        resource_release(out);
        return None;
    }
    Some(out)
}

pub(crate) extern "system" fn create_placed(
    _: This,
    heap: This,
    offset: u64,
    desc: *const ResourceDesc,
    state: u32,
    clear: *const c_void,
    iid: *const Iid,
    out: *mut This,
) -> HRESULT {
    // SAFETY: the title passes a description (null is tolerated).
    let Some(&desc) = (unsafe { desc.as_ref() }) else {
        return E_INVALIDARG;
    };
    if heap.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: the title passes one of our heaps.
    let h = unsafe { &*heap.cast::<Heap>() };
    let fits = footprint(&desc).is_some_and(|info| {
        offset.is_multiple_of(info.alignment)
            && offset
                .checked_add(info.size)
                .is_some_and(|end| end <= h.desc.size)
    });
    if !fits {
        tracing::warn!(
            ?desc,
            offset,
            heap = h.desc.size,
            "placed resource does not fit"
        );
        return E_INVALIDARG;
    }
    object::add_ref(heap);
    let backing = Backing::Placed { heap, offset };
    hand_out_resource(
        desc,
        h.desc.properties,
        h.desc.flags,
        backing,
        state,
        clear,
        iid,
        out,
    )
}

extern "system" fn resource_query(this: This, iid: *const Iid, out: *mut This) -> HRESULT {
    object::answer(
        RESOURCE,
        iid,
        object::is(iid, &RESOURCE_IIDS).then_some(this),
        out,
    )
}
extern "system" fn resource_release(this: This) -> u32 {
    object::release_boxed::<Resource>(this)
}
/// Memory is always mapped (subresources are not told apart yet); a null
/// `out` only asks for residency.
extern "system" fn map(this: This, _sub: u32, _read: *const c_void, out: *mut *mut u8) -> HRESULT {
    if !out.is_null() {
        // SAFETY: checked non-null; the title passes room for a pointer.
        unsafe { out.write(resource(this).data()) };
    }
    S_OK
}
extern "system" fn unmap(_: This, _sub: u32, _written: *const c_void) {}
extern "system" fn resource_desc(this: This, out: *mut ResourceDesc) {
    if !out.is_null() {
        // SAFETY: checked non-null; the title passes room for a description.
        unsafe { out.write(resource(this).desc) };
    }
}
/// Device method `GetCustomHeapProperties`, returning its struct through a
/// hidden first argument: what a standard heap type is as a custom heap.
/// Memory is unified and cache-coherent (as the architecture query says),
/// so every type is in pool L0, default heaps are not CPU-visible and the
/// others are write-back.
pub(crate) extern "system" fn custom_heap_properties(
    out: *mut HeapProperties,
    _: This,
    nodes: u32,
    kind: u32,
) -> *mut HeapProperties {
    const CUSTOM: u32 = 4;
    const NOT_AVAILABLE: u32 = 1;
    const WRITE_BACK: u32 = 3;
    const L0: u32 = 1;
    let nodes = nodes.max(1);
    let cpu_pages = match kind {
        1 => NOT_AVAILABLE,
        2 | 3 => WRITE_BACK,
        _ => 0,
    };
    let properties = HeapProperties {
        kind: CUSTOM,
        cpu_pages,
        pool: if cpu_pages == 0 { 0 } else { L0 },
        creation_nodes: nodes,
        visible_nodes: nodes,
    };
    // SAFETY: the title passes room for the result (null is tolerated).
    if let Some(out) = unsafe { out.as_mut() } {
        *out = properties;
    }
    out
}

extern "system" fn gpu_address(this: This) -> u64 {
    let r = resource(this);
    let at = r.data() as u64;
    // The console's GPU addresses fit in 40 bits; its ray-tracing builder
    // refuses others (diagnostics: which memory breaks that).
    #[cfg(feature = "diagnostics")]
    if at >> 40 != 0 {
        static ONCE: [std::sync::Once; 2] = [std::sync::Once::new(), std::sync::Once::new()];
        #[cfg(windows)]
        let backing = match r.backing_description {
            BackingDescription::Committed(attributes) => format!("committed, attributes {attributes:?}"),
            BackingDescription::Placed(offset) => format!("placed in a heap at {offset:#x}"),
            BackingDescription::Address => "at a title address".into(),
        };
        #[cfg(not(windows))]
        let backing = match r.backing {
            Backing::Committed(ref m) => format!("committed, attributes {:?}", m.attributes),
            Backing::Placed { offset, .. } => format!("placed in a heap at {offset:#x}"),
            Backing::Address(_) => "at a title address".into(),
        };
        ONCE[usize::from(r.desc.dimension == BUFFER)].call_once(|| {
            tracing::warn!(address = format_args!("{at:#x}"), backing, desc = ?r.desc, "a GPU address above 40 bits")
        });
    }
    at
}
extern "system" fn heap_properties(
    this: This,
    properties: *mut HeapProperties,
    flags: *mut u32,
) -> HRESULT {
    let r = resource(this);
    // SAFETY: either pointer may be null; otherwise the title passes room.
    unsafe {
        if let Some(p) = properties.as_mut() {
            *p = r.heap;
        }
        if let Some(f) = flags.as_mut() {
            *f = r.heap_flags;
        }
    }
    S_OK
}

/// IUnknown 3, object 4, device child 1, heap 1.
static HEAP_FUNCTIONS: Table<24> = {
    let mut f = object::d3d12_object(object::missing_table::<HEAP, 24>());
    f[0] = heap_query as *const ();
    f[2] = heap_release as *const ();
    f[7] = object::parent_device as *const (); // 0x38
    f[8] = heap_desc as *const (); // 0x40
    Table(f)
};

/// IUnknown 3, object 4, device child 1, resource 10 (7 as on PC, then 3
/// console ones).
static RESOURCE_FUNCTIONS: Table<32> = {
    let mut f = object::d3d12_object(object::missing_table::<RESOURCE, 32>());
    f[0] = resource_query as *const ();
    f[2] = resource_release as *const ();
    f[7] = object::parent_device as *const (); // 0x38
    f[8] = map as *const (); // 0x40
    f[9] = unmap as *const (); // 0x48
    f[10] = resource_desc as *const (); // 0x50
    f[11] = gpu_address as *const (); // 0x58
    f[14] = heap_properties as *const (); // 0x70
    Table(f)
};

#[cfg(test)]
pub(crate) fn test_buffer(width: u64) -> This {
    let heap = HeapProperties {
        kind: 1,
        cpu_pages: 0,
        pool: 0,
        creation_nodes: 0,
        visible_nodes: 0,
    };
    let desc = ResourceDesc {
        dimension: BUFFER,
        alignment: 0,
        width,
        height: 1,
        depth_or_array_size: 1,
        mip_levels: 1,
        format: 0,
        sample_count: 1,
        sample_quality: 0,
        layout: 1,
        flags: 0,
    };
    let mut out = std::ptr::null();
    let hr = create_committed(
        std::ptr::null(),
        &heap,
        0,
        &desc,
        0,
        std::ptr::null(),
        &RESOURCE_IIDS[0],
        &mut out,
    );
    assert_eq!(hr, S_OK);
    out
}

/// TEXTURE.NUKE P0.7: a title 2D texture made through the title's own
/// `CreateCommittedResource` (as `test_buffer`): DXGI `format`, console
/// layout `0x100 | swizzle`.
#[cfg(test)]
pub(crate) fn test_texture(width: u32, height: u32, mips: u16, format: u32, swizzle: u32) -> This {
    test_texture_with(width, height, mips, format, swizzle, 1, 0)
}

/// [`test_texture`] with a sample count and resource flags (1: render
/// target), as the title would make a multisampled target.
#[cfg(test)]
pub(crate) fn test_texture_with(width: u32, height: u32, mips: u16, format: u32, swizzle: u32, samples: u32, flags: u32) -> This {
    let heap = HeapProperties {
        kind: 1,
        cpu_pages: 0,
        pool: 0,
        creation_nodes: 0,
        visible_nodes: 0,
    };
    let desc = ResourceDesc {
        dimension: 3,
        alignment: 0,
        width: u64::from(width),
        height,
        depth_or_array_size: 1,
        mip_levels: mips,
        format,
        sample_count: samples,
        sample_quality: 0,
        layout: 0x100 | swizzle,
        flags,
    };
    let mut out = std::ptr::null();
    let hr = create_committed(
        std::ptr::null(),
        &heap,
        0,
        &desc,
        0,
        std::ptr::null(),
        &RESOURCE_IIDS[0],
        &mut out,
    );
    assert_eq!(hr, S_OK);
    out
}

#[cfg(test)]
thread_local! {
    /// P0.5 tests: on this thread, host copies cannot be made, as on a card
    /// with no room (E_OUTOFMEMORY): bit 1 placing one in a pool piece (the
    /// piece was taken), bit 2 the committed one made when that fails.
    pub(crate) static HOST_COPY_FAILS: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// [`HOST_COPY_FAILS`] bit `bit` is set on this thread (never outside tests).
#[inline]
pub(crate) fn host_copy_fails(bit: u8) -> bool {
    #[cfg(test)]
    return HOST_COPY_FAILS.get() & bit != 0;
    #[cfg(not(test))]
    {
        let _ = bit;
        false
    }
}

/// Tests only: the title's release of a [`test_texture`] (its last
/// reference frees it, as the title's would).
#[cfg(test)]
pub(crate) fn release_test_texture(this: This) -> u32 {
    resource_release(this)
}

/// Tests only: a [`texture_at`] view out of the placed cache, and the
/// cache's reference released (as `tests::release_cached_view`).
#[cfg(all(test, windows))]
pub(crate) fn release_test_view(view: This) -> u32 {
    // SAFETY: the caller has finished borrowing this view.
    let taken = unsafe { wombatvi_texreg_placed_take_v1(crate::texture::registry::handle(), view.cast_mut().cast()) };
    assert_eq!(taken, 1, "the view was in the placed cache");
    resource_release(view)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// TEXTURE.NUKE P0.1: the native format table gives, for every format
    /// number, what the retired Rust `element` table gave (kept here as the
    /// reference), and the console plane `wombatvi_formats::texture::format`
    /// still has (that duplicate stays until wombatvi-formats links the DLL
    /// unconditionally).
    #[test]
    fn format_table_matches_formats() {
        fn reference(format: u32) -> Option<(u64, u64)> {
            Some(match format {
                1..=4 => (16, 1),
                5..=8 => (12, 1),
                9..=22 => (8, 1),
                23..=47 | 67 | 87..=93 | 116 | 117 | 189 | 191 => (4, 1),
                118..=120 => (3, 1),
                48..=59 | 68 | 69 | 85 | 86 | 115 => (2, 1),
                60..=65 | 190 => (1, 1),
                70..=72 | 79..=81 => (8, 4),
                73..=78 | 82..=84 | 94..=99 => (16, 4),
                _ => return None,
            })
        }
        for f in (0..=300).chain([u32::MAX, i32::MAX as u32, 1 << 31]) {
            assert_eq!(element(f), reference(f), "element({f})");
            let console = wombatvi_formats::texture::format(f).map(|c| (c.bytes, c.block, c.stencil));
            if f <= 300 {
                assert_eq!(console_plane(f), console, "console plane of {f}");
            }
        }
    }

    /// A mipped BC texture in the PC's memory that the card reads
    /// ([`textures_in_pc`]): the runtime takes the heap (custom, no CPU
    /// access, the PC's pool) for a texture of the card's own layout.
    #[cfg(windows)]
    #[test]
    fn a_texture_can_be_made_in_the_pcs_memory() {
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_BC7_UNORM, DXGI_SAMPLE_DESC};
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: plain creation calls with out pointers of ours.
        if unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device) }.is_err() {
            eprintln!("no D3D12 device; not run");
            return;
        }
        let device = device.expect("device");
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_CUSTOM,
            CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_NOT_AVAILABLE,
            MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 2048,
            Height: 2048,
            DepthOrArraySize: 1,
            MipLevels: 12,
            Format: DXGI_FORMAT_BC7_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            ..Default::default()
        };
        let mut texture: Option<ID3D12Resource> = None;
        // SAFETY: as above.
        let made = unsafe {
            device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut texture)
        };
        assert!(made.is_ok(), "{made:?}");
        let texture = texture.expect("texture");
        // The steps of a state prelude for its first upload: to the copy
        // destination and back, with and without the aliasing barrier that
        // textures cut from a block get.
        let record = |aliasing: bool| -> windows::core::Result<()> {
            // SAFETY: a list of our own, recorded and closed, never run.
            unsafe {
                let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
                let list: ID3D12GraphicsCommandList =
                    device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)?;
                if aliasing {
                    list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                        Type: D3D12_RESOURCE_BARRIER_TYPE_ALIASING,
                        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
                        Anonymous: D3D12_RESOURCE_BARRIER_0 {
                            Aliasing: std::mem::ManuallyDrop::new(D3D12_RESOURCE_ALIASING_BARRIER {
                                pResourceBefore: std::mem::ManuallyDrop::new(None),
                                pResourceAfter: std::mem::transmute_copy(&texture),
                            }),
                        },
                    }]);
                }
                let transition = |before, after| D3D12_RESOURCE_BARRIER {
                    Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
                    Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
                    Anonymous: D3D12_RESOURCE_BARRIER_0 {
                        Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                            pResource: std::mem::transmute_copy(&texture),
                            Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                            StateBefore: before,
                            StateAfter: after,
                        }),
                    },
                };
                list.ResourceBarrier(&[transition(D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_COPY_DEST)]);
                list.ResourceBarrier(&[transition(D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE)]);
                list.Close()
            }
        };
        assert!(record(false).is_ok(), "{:?}", record(false));
        // (the runtime refuses an aliasing barrier on a texture of its own
        // allocation, which is why the prelude gives one only to textures in
        // the card's memory, cut from blocks: run pre5-test6)
        assert!(record(true).is_err());
    }
    use crate::object::slot;

    #[test]
    fn a8_unorm_is_not_in_the_r8_typeless_family() {
        // DXGI_FORMAT values: 60 R8_TYPELESS, 61 R8_UNORM, 62 R8_UINT,
        // 63 R8_SNORM, 64 R8_SINT, 65 A8_UNORM. The R8 typeless family is
        // 60..=64; A8_UNORM has no typeless family and cannot be cast to R8,
        // so it must stand alone rather than fold into R8_TYPELESS.
        assert_eq!(family(60), 60);
        for f in 61..=64 {
            assert_eq!(family(f), 60);
        }
        assert_eq!(family(65), 65);
        // Boundaries: 59 belongs to the preceding family, 66 is unmapped.
        assert_eq!(family(59), 53);
        assert_eq!(family(66), 66);
    }

    type Release = extern "system" fn(This) -> u32;
    type Map = extern "system" fn(This, u32, *const c_void, *mut *mut u8) -> HRESULT;
    type Address = extern "system" fn(This) -> u64;

    const PROPERTIES: HeapProperties = HeapProperties {
        kind: 1,
        cpu_pages: 0,
        pool: 0,
        creation_nodes: 0,
        visible_nodes: 0,
    };

    fn buffer(width: u64) -> ResourceDesc {
        ResourceDesc {
            dimension: BUFFER,
            alignment: 0,
            width,
            height: 1,
            depth_or_array_size: 1,
            mip_levels: 1,
            format: 0,
            sample_count: 1,
            sample_quality: 0,
            layout: 1,
            flags: 0,
        }
    }

    /// The terrain's page table (unordered access alone, 175 KiB with its
    /// levels) is made with its view; a target, a depth texture, a texture
    /// the title fills, a buffer and a big unordered-access texture wait
    /// for their first use, and a limit of 0 leaves all to wait.
    #[test]
    fn small_unordered_textures_are_made_with_their_views() {
        const MIB: u64 = 1 << 20;
        let with = |d: ResourceDesc, flags: u32| ResourceDesc { flags, ..d };
        let page_table = with(texture(256, 256, 57, 6), 0x4);
        assert!(made_with_view(&page_table, MIB));
        assert!(!made_with_view(&page_table, 0));
        // 256 x 256 x 2 bytes and a third: over 170 KiB, under 175.
        assert!(!made_with_view(&page_table, 170 << 10));
        assert!(made_with_view(&page_table, 175 << 10));
        // Named by the lists that bind them: target, depth, target with unordered access.
        for flags in [0x1, 0x2, 0x5] {
            assert!(!made_with_view(&with(texture(256, 256, 57, 6), flags), MIB), "flags {flags:#x}");
        }
        // Filled by the title: the texture pass makes it.
        assert!(!made_with_view(&texture(256, 256, 57, 6), MIB));
        assert!(!made_with_view(&with(buffer(4096), 0x4), MIB));
        // A full-screen half-float texture (28.8 MiB at 2560x1440) waits.
        assert!(!made_with_view(&with(texture(2560, 1440, 10, 1), 0x4), MIB));
        // Block-compressed: by blocks (1024x1024 BC1 is 512 KiB).
        assert!(made_with_view(&with(texture(1024, 1024, 71, 1), 0x4), 512 << 10));
        assert!(!made_with_view(&with(texture(1024, 1024, 71, 1), 0x4), (512 << 10) - 1));
    }

    fn texture(width: u64, height: u32, format: u32, mips: u16) -> ResourceDesc {
        ResourceDesc {
            dimension: 3,
            width,
            height,
            format,
            mip_levels: mips,
            layout: 0,
            ..buffer(0)
        }
    }

    #[test]
    #[cfg(windows)]
    fn the_water_height_map_layout_is_addressed_at_a_64_kib_boundary() {
        // SW_4KB_S always; SW_64KB_R_X only at a 64 KiB boundary; SW_64KB_S_X
        // not (no XOR mode but that one has addresses yet).
        for (swizzle, bias, addressable) in [(0x105, 0, true), (0x11b, 0, true),
            (0x11b, 256, false), (0x119, 0, false)] {
            let desc = ResourceDesc { layout: swizzle, flags: 4, ..texture(256, 256, 41, 1) };
            let bytes = footprint(&desc).unwrap().size as usize;
            let memory = vec![0u8; bytes + 65536 + bias];
            let at = (memory.as_ptr() as usize).next_multiple_of(65536) + bias;
            let mut r = std::ptr::null();
            assert_eq!(create_at_address(std::ptr::null(), at as u64, &desc, 0,
                std::ptr::null(), &PAGEABLE_IIDS[0], &mut r), object::S_OK);
            let destination = title_texture(r).map(|(layout, base, extent)| (layout.addressable(), base, extent));
            assert_eq!(destination, Some((addressable, at, bytes)), "layout {swizzle:#x}, {bias} bytes off");
            assert_eq!(resource_release(r), 0);
        }
    }

    fn heap(size: u64) -> This {
        let desc = HeapDesc {
            size,
            properties: PROPERTIES,
            alignment: 0,
            flags: 0,
        };
        let mut heap = std::ptr::null();
        assert_eq!(
            create_heap(std::ptr::null(), &desc, &HEAP_IIDS[0], &mut heap),
            S_OK
        );
        heap
    }

    /// Only a resource made at an address the title mapped can lose its
    /// memory while it lives (`crate::texture::staged` asks only of those).
    #[test]
    fn only_resources_at_a_title_address_may_lose_their_memory() {
        let null = std::ptr::null();
        let committed = test_buffer(256);
        assert!(!at_title_address(committed));
        let heap = heap(KIB_64);
        let mut placed = null;
        assert_eq!(create_placed(null, heap, 0, &texture(64, 64, 28, 1), 0, null.cast(), &RESOURCE_IIDS[0], &mut placed), S_OK);
        assert!(!at_title_address(placed));
        let title = vec![0u8; KIB_64 as usize];
        let mut at = null;
        assert_eq!(
            create_at_address(null, title.as_ptr() as u64, &texture(64, 64, 28, 1), 0, null.cast(), &RESOURCE_IIDS[0], &mut at),
            S_OK
        );
        assert!(at_title_address(at));
        assert!(!at_title_address(null));
        for r in [committed, placed, at, heap] {
            slot::<Release>(r, 0x10)(r);
        }
    }

    #[test]
    fn heaps_are_zeroed_aligned_memory() {
        let heap = heap(1 << 20);
        // SAFETY: a heap we just made.
        let memory = unsafe { &(*heap.cast::<Heap>()).memory };
        assert_eq!(memory.ptr.as_ptr() as u64 % KIB_64, 0);
        let mut back = std::mem::MaybeUninit::<HeapDesc>::uninit();
        slot::<extern "system" fn(This, *mut HeapDesc)>(heap, 0x40)(heap, back.as_mut_ptr());
        // SAFETY: written above.
        assert_eq!(unsafe { back.assume_init() }.size, 1 << 20);
        assert_eq!(slot::<Release>(heap, 0x10)(heap), 0);

        let bad = HeapDesc {
            size: 1 << 20,
            properties: PROPERTIES,
            alignment: 3,
            flags: 0,
        };
        let mut out = std::ptr::null();
        assert_eq!(
            create_heap(std::ptr::null(), &bad, &HEAP_IIDS[0], &mut out),
            E_INVALIDARG
        );
    }

    #[test]
    fn device_setup_heap_properties_and_resources_at_addresses() {
        let device = crate::device::device();
        // GetCustomHeapProperties (0xd0): the struct comes back through the
        // hidden first argument, which is also returned.
        type Custom =
            extern "system" fn(*mut HeapProperties, This, u32, u32) -> *mut HeapProperties;
        let mut p = PROPERTIES;
        let back = slot::<Custom>(device, 0xd0)(&mut p, device, 1, 2);
        assert_eq!(back, &raw mut p);
        assert_eq!(
            (
                p.kind,
                p.cpu_pages,
                p.pool,
                p.creation_nodes,
                p.visible_nodes
            ),
            (4, 3, 1, 1, 1),
            "upload: custom, write-back, L0"
        );
        slot::<Custom>(device, 0xd0)(&mut p, device, 1, 1);
        assert_eq!(p.cpu_pages, 1, "default: not CPU-visible");

        // 0x428: a buffer over memory the title owns, as the title asks.
        type At = extern "system" fn(
            This,
            u64,
            *const ResourceDesc,
            u32,
            *const c_void,
            *const Iid,
            *mut This,
        ) -> HRESULT;
        let memory = vec![0u8; 0x1_0000];
        let address = memory.as_ptr() as u64;
        let mut r = std::ptr::null();
        let create = slot::<At>(device, 0x428);
        let desc = buffer(0x1_0000);
        let null = std::ptr::null();
        assert_eq!(
            create(
                device,
                address,
                &desc,
                u32::MAX,
                null,
                &RESOURCE_IIDS[0],
                &mut r
            ),
            0
        );
        assert_eq!(slot::<Address>(r, 0x58)(r), address);
        assert_eq!(slot::<Release>(r, 0x10)(r), 0);
        // The title's memory is still there after the release.
        assert_eq!(memory[0xffff], 0);
        assert_ne!(
            create(device, 0, &desc, u32::MAX, null, &RESOURCE_IIDS[0], &mut r),
            0
        );
    }

    #[test]
    fn sizes_cover_every_mip() {
        let size = |d: &ResourceDesc| footprint(d).map(|i| i.size);
        assert_eq!(size(&buffer(256)), Some(KIB_64));
        // Textures take their console layout and its alignment (4 KiB
        // standard swizzle when the description leaves it to the library):
        // 512x512 BC7 with 10 mips is 0x56000 bytes, 4 KiB aligned, as on
        // the console.
        let layout = |d: &ResourceDesc| texture_layout(d).unwrap().size;
        let rgba = texture(256, 256, 28, 0);
        assert_eq!(size(&rgba), Some(layout(&rgba).next_multiple_of(4096)));
        let bc7 = footprint(&texture(512, 512, 98, 10));
        let console = AllocationInfo {
            size: 0x56000,
            alignment: 0x1000,
        };
        assert_eq!(bc7, Some(console));
        assert!(layout(&rgba) >= 4 * (256 * 256 * 4) / 3, "every mip");
        // BC1 is 8 bytes per 4x4 block: 1024x1024, one mip = 512 KiB.
        assert_eq!(size(&texture(1024, 1024, 71, 1)), Some(512 << 10));
        assert_eq!(size(&texture(16, 16, 66, 1)), None, "1-bit format");
        // Linear layout (1) and an explicit mode (64 KiB display, 0x10a).
        let linear = ResourceDesc {
            layout: 1,
            ..texture(100, 60, 28, 1)
        };
        assert_eq!(
            texture_layout(&linear).unwrap().planes[0]
                .layout
                .desc
                .swizzle
                .0,
            0
        );
        let display = ResourceDesc {
            layout: 0x10a,
            ..texture(100, 60, 28, 1)
        };
        assert_eq!(
            texture_layout(&display).unwrap().planes[0]
                .layout
                .desc
                .swizzle
                .0,
            10
        );

        let mut info = AllocationInfo {
            size: 0,
            alignment: 0,
        };
        let descs = [buffer(100), texture(256, 256, 28, 0)];
        allocation_info(&mut info, std::ptr::null(), 0, 2, descs.as_ptr());
        assert_eq!(
            info,
            AllocationInfo {
                size: KIB_64 + size(&descs[1]).unwrap(),
                alignment: KIB_64
            }
        );
        allocation_info(&mut info, std::ptr::null(), 0, 1, &texture(1, 1, 999, 1));
        assert_eq!(info.size, u64::MAX);
    }

    #[test]
    fn upload_footprints_follow_the_pc_rules() {
        let null = std::ptr::null();
        let mut layouts = [NO_FOOTPRINT; 2];
        let (mut rows, mut sizes, mut total) = ([0; 2], [0; 2], 0);
        let mut footprints = |desc: &ResourceDesc, first, count| {
            let (l, r, s) = (layouts.as_mut_ptr(), rows.as_mut_ptr(), sizes.as_mut_ptr());
            copyable_footprints(null, desc, first, count, 0, l, r, s, &mut total);
            (layouts, rows, sizes, total)
        };
        // 100x60 RGBA8, 2 mips: 400-byte rows pitched to 512.
        let (l, r, s, t) = footprints(&texture(100, 60, 28, 2), 0, 2);
        assert_eq!((l[0].row_pitch, r[0], s[0]), (512, 60, 400));
        // Mip 1 (50x30, 200-byte rows) starts after 59 pitched rows and one
        // packed row, rounded up to 512.
        assert_eq!(l[1].offset, (512 * 59 + 400u64).next_multiple_of(512));
        assert_eq!((l[1].width, l[1].height, r[1]), (50, 30, 30));
        assert_eq!(t, l[1].offset + 256 * 29 + 200);
        // BC1: rows of 4x4 blocks, 8 bytes each.
        let (_, r, s, _) = footprints(&texture(64, 64, 71, 1), 0, 1);
        assert_eq!((r[0], s[0]), (16, 128));
        let (_, _, _, t) = footprints(&texture(64, 64, 71, 1), 1, 1);
        assert_eq!(t, u64::MAX, "no second subresource");
    }

    #[test]
    fn depth_stencil_footprints_follow_the_pc_plane_order() {
        // Native D3D12 reports the same layout for both depth/stencil families
        // and their view formats. Mips vary fastest, then array slices, then planes.
        let expected = [
            (512, 39, 16, 8),
            (4_608, 39, 8, 4),
            (6_656, 39, 16, 8),
            (10_752, 39, 8, 4),
            (12_800, 60, 16, 8),
            (16_896, 60, 8, 4),
            (18_944, 60, 16, 8),
            (23_040, 60, 8, 4),
        ];
        for format in (19..=22).chain(44..=47) {
            let desc = ResourceDesc {
                depth_or_array_size: 2,
                ..texture(16, 8, format, 2)
            };
            let mut layouts = [NO_FOOTPRINT; 8];
            let (mut rows, mut sizes, mut total) = ([0; 8], [0; 8], 0);
            copyable_footprints(
                std::ptr::null(),
                &desc,
                0,
                8,
                512,
                layouts.as_mut_ptr(),
                rows.as_mut_ptr(),
                sizes.as_mut_ptr(),
                &mut total,
            );

            assert_eq!(
                layouts.map(|l| (l.offset, l.format, l.width, l.height)),
                expected,
                "format {format}"
            );
            assert!(
                layouts.iter().all(|l| l.depth == 1 && l.row_pitch == 512),
                "format {format}"
            );
            assert_eq!(rows, [8, 4, 8, 4, 8, 4, 8, 4], "format {format}");
            assert_eq!(sizes, [64, 32, 64, 32, 16, 8, 16, 8], "format {format}");
            assert_eq!(total, 24_072, "format {format}");
            assert!(subresource(&desc, 8).is_none(), "format {format}");
        }
    }

    /// A 4x4 texture filled from a title buffer through our list and queue,
    /// then read back from the host GPU.
    #[cfg(windows)]
    #[test]
    fn buffer_data_reaches_the_host_texture() {
        use windows::Win32::Graphics::Direct3D12::*;
        let Some(host) = crate::host::host() else {
            return; // no host GPU here
        };
        let null = std::ptr::null();
        let iid = &RESOURCE_IIDS[0];
        const COPY_DEST: u32 = 0x400;
        let (mut image, mut source) = (null, null);
        let rgba = texture(4, 4, 28, 1);
        assert_eq!(
            create_committed(
                null,
                &PROPERTIES,
                0,
                &rgba,
                COPY_DEST,
                null.cast(),
                iid,
                &mut image
            ),
            S_OK
        );
        assert_eq!(
            create_committed(
                null,
                &PROPERTIES,
                0,
                &buffer(1024),
                0,
                null.cast(),
                iid,
                &mut source
            ),
            S_OK
        );
        let (data, _) = buffer_bytes(source).unwrap();
        // SAFETY: the buffer holds 1024 bytes.
        let bytes = unsafe { std::slice::from_raw_parts_mut(data, 1024) };
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = (i % 251) as u8;
        }

        let queue_iid = guid(
            0x0ec870a6,
            0x5d7e,
            0x4c22,
            [0x8c, 0xfc, 0x5b, 0xaa, 0xe0, 0x76, 0x16, 0xed],
        );
        let allocator_iid = guid(
            0x6102dee4,
            0xaf59,
            0x4b09,
            [0xb9, 0x99, 0xb4, 0x4d, 0x73, 0xf0, 0x9b, 0x24],
        );
        let list_iid = guid(
            0x5b160d0f,
            0xac1b,
            0x4185,
            [0x8b, 0xa8, 0xb3, 0xae, 0x42, 0xa5, 0xa4, 0x55],
        );
        let (mut queue, mut allocator, mut list) = (null, null, null);
        let queue_desc = [0u32; 4];
        assert_eq!(
            crate::queue::create(null, queue_desc.as_ptr().cast(), &queue_iid, &mut queue),
            S_OK
        );
        assert_eq!(
            crate::list::create_allocator(null, 0, &allocator_iid, &mut allocator),
            S_OK
        );
        assert_eq!(
            crate::list::create_list(null, 0, 0, allocator, null, &list_iid, &mut list),
            S_OK
        );

        #[repr(C)]
        struct Location {
            resource: This,
            kind: u32,
            footprint: PlacedFootprint,
        }
        let rows = PlacedFootprint {
            offset: 0,
            format: 28,
            width: 4,
            height: 4,
            depth: 1,
            row_pitch: 256,
        };
        let to = Location {
            resource: image,
            kind: 0,
            footprint: PlacedFootprint { offset: 0, ..rows },
        };
        let from = Location {
            resource: source,
            kind: 1,
            footprint: rows,
        };
        type Copy =
            extern "system" fn(This, *const Location, u32, u32, u32, *const Location, *const u8);
        slot::<Copy>(list, 0x80)(list, &to, 0, 0, 0, &from, null.cast());
        slot::<extern "system" fn(This) -> HRESULT>(list, 0x48)(list);
        slot::<extern "system" fn(This, u32, *const This)>(queue, 0x50)(queue, 1, &list);

        // Read the host texture back into a readback buffer.
        let readback_heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_READBACK,
            ..Default::default()
        };
        let readback_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: 1024,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut readback: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a readback buffer.
        unsafe {
            host.device
                .CreateCommittedResource(
                    &readback_heap,
                    D3D12_HEAP_FLAG_NONE,
                    &readback_desc,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut readback,
                )
                .unwrap();
        }
        let readback = readback.unwrap();
        let host_image = host_resource(image).unwrap();
        let back = host.new_list().unwrap();
        let (_, before) = host_transition(image, 0x800).unwrap();
        // The upload list holds the texture until it is reset.
        assert!(std::sync::Arc::strong_count(&host_copy(image).unwrap()) > 2);
        use windows::core::Interface;
        let out_to = Location {
            resource: readback.as_raw().cast_const().cast(),
            kind: 1,
            footprint: rows,
        };
        let out_from = Location {
            resource: host_image.as_raw().cast_const().cast(),
            kind: 0,
            footprint: to.footprint,
        };
        // SAFETY: an open list, live resources, locations in the host layout.
        unsafe {
            back.list.ResourceBarrier(&[crate::host::transition(
                host_image,
                D3D12_RESOURCE_STATES(before as i32),
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )]);
            back.list.CopyTextureRegion(
                (&raw const out_to).cast(),
                0,
                0,
                0,
                (&raw const out_from).cast(),
                None,
            );
        }
        back.close();
        host.execute(&[&back]);
        let mut mapped = std::ptr::null_mut();
        // SAFETY: the copy finished (execute waits); the buffer is 1024 bytes.
        let read = unsafe {
            readback
                .Map(
                    0,
                    Some(&D3D12_RANGE {
                        Begin: 0,
                        End: 1024,
                    }),
                    Some(&mut mapped),
                )
                .unwrap();
            std::slice::from_raw_parts(mapped.cast::<u8>(), 1024)
        };
        for row in 0..4 {
            let at = row * 256;
            assert_eq!(read[at..at + 16], bytes[at..at + 16], "row {row}");
        }
    }

    /// RT.A2: two render targets placed at one heap offset, and a view the
    /// title places there in another format: the view shows the target
    /// written last (the newest made until one is written), and releasing
    /// one leaves the other. (The address map this replaced kept the newest
    /// made alone: once that one was released, the older target was lost
    /// and the view was filled from title memory.)
    #[cfg(windows)]
    #[test]
    fn a_view_shows_the_target_written_last_at_its_address() {
        let null = std::ptr::null();
        let heap = heap(4 * KIB_64);
        let target = ResourceDesc { flags: 0x1, ..texture(64, 64, 28, 1) };
        let place = |desc: &ResourceDesc| {
            let mut out = null;
            assert_eq!(create_placed(null, heap, 0, desc, 0, null.cast(), &RESOURCE_IIDS[0], &mut out), S_OK);
            out
        };
        let (a, b) = (place(&target), place(&target));
        let address = texture_memory(a).unwrap().0 as u64;
        assert_eq!(texture_memory(b).unwrap().0 as u64, address);
        // The view: the same texels as UINT (format 30), filled by the title.
        let view_desc = texture(64, 64, 30, 1);
        // SAFETY: 56 bytes in the description's layout.
        let words = unsafe { std::ptr::from_ref(&view_desc).cast::<[u32; 14]>().read_unaligned() };
        let view = texture_at(address, &words).expect("a placed view");
        assert_eq!(alias_of(view).map(|a| a.source), Some(b), "the newest made");
        assert_eq!(slot::<Release>(b, 0x10)(b), 0);
        assert_eq!(alias_of(view).map(|a| a.source), Some(a), "the other target stays found");
        let c = place(&target);
        assert_eq!(alias_of(view).map(|a| a.source), Some(c));
        crate::texture::host_written(a);
        assert_eq!(alias_of(view).map(|a| a.source), Some(a), "written last");
        assert_eq!(slot::<Release>(a, 0x10)(a), 0);
        assert_eq!(alias_of(view).map(|a| a.source), Some(c));
        assert_eq!(slot::<Release>(c, 0x10)(c), 0);
        assert_eq!(alias_of(view), None);
    }

    /// RT.A5: what [`alias_of`] costs per call on the production path (the
    /// registry lookup, and the Fortran plan for a view unlike its target),
    /// and the executor's measuring pass (`cargo test --release -p
    /// wombatvi-gpu --lib ... -- --ignored alias_planning_cost --nocapture`).
    /// Synthetic: not gameplay.
    #[cfg(windows)]
    #[test]
    #[ignore = "benchmark"]
    fn alias_planning_cost() {
        use std::hint::black_box;
        use std::time::Instant;
        let null = std::ptr::null();
        let target_desc = ResourceDesc { flags: 0x4, depth_or_array_size: 4, ..texture(64, 64, 42, 7) };
        let slice = texture_layout(&target_desc).unwrap().planes[0].layout.slice_size;
        let heap = heap((8 * slice).next_multiple_of(KIB_64));
        let mut target = null;
        assert_eq!(create_placed(null, heap, 0, &target_desc, 0, null.cast(), &RESOURCE_IIDS[0], &mut target), S_OK);
        let start = texture_memory(target).unwrap().0 as u64;
        let words = |d: &ResourceDesc| {
            // SAFETY: 56 bytes in the description's layout.
            unsafe { std::ptr::from_ref(d).cast::<[u32; 14]>().read_unaligned() }
        };
        let cases = [
            ("no target there", 6 * slice, texture(64, 64, 30, 7)),
            ("a target like it (identity)", 0, ResourceDesc { flags: 0, ..texture(64, 64, 42, 7) }),
            ("layout plan, 7 levels at layer 2", 2 * slice, texture(64, 64, 30, 7)),
            ("layout plan, 2 layers past the end", 3 * slice, ResourceDesc { depth_or_array_size: 2, ..texture(64, 64, 30, 7) }),
        ];
        let n = 20_000u32;
        let host = crate::host::host();
        for (name, at, desc) in &cases {
            let view = texture_at(start + at, &words(desc)).expect("a placed view");
            let found = alias_of(view);
            let began = Instant::now();
            for _ in 0..n {
                black_box(alias_of(black_box(view)));
            }
            let plan_ns = began.elapsed().as_nanos() as f64 / f64::from(n);
            let measure_ns = found.as_ref().zip(host).and_then(|(a, host)| {
                let (from, to) = (host_resource(a.source)?, host_resource(view)?);
                let began = Instant::now();
                for _ in 0..n {
                    black_box(crate::texture::registry::alias_copy(&host.device, None, from, to, None, &a.copies));
                }
                Some(began.elapsed().as_nanos() as f64 / f64::from(n))
            });
            let entries = found.as_ref().map_or(0, |a| a.copies.len());
            println!("{name}: alias_of {plan_ns:.0} ns ({entries} entries); executor measuring pass {measure_ns:.0?} ns");
            release_cached_view(view);
        }
        assert_eq!(slot::<Release>(target, 0x10)(target), 0);
        assert_eq!(slot::<Release>(heap, 0x10)(heap), 0);
    }

    /// RT.A3.H / RT.A5: views the title places over a target written on the
    /// GPU are read from it bit for bit through the production path:
    /// [`alias_of`] plans them (the Fortran layout engine for views unlike
    /// the target) and `crate::texture::alias` records the native copies. The
    /// target (R32_UINT, 64x64, 7 levels, 4 layers, unordered access) is
    /// written by a compute shader with a value unique to every level, layer
    /// and texel; each view (RGBA8_UINT) is read back through a shader
    /// resource view and compared word for word with the level and layer its
    /// plan names. Every plan entry is checked against a brute-force model
    /// on the Rust layout (the exact element addresses of both). Covered: the
    /// whole chain of a layer at another layer's offset, a smaller texture
    /// at the start (partial), one level of one layer at its own offset, a
    /// view past the target's end (partial; the outside layer is title
    /// memory), and a view of another swizzle mode (conflict: no copy).
    #[cfg(windows)]
    #[test]
    fn placed_views_read_the_targets_levels_and_layers_exactly() {
        use crate::texture::registry::{CONFLICT, MATCHED, OUTSIDE};
        use std::sync::atomic::Ordering::Relaxed;
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::*;
        use windows::core::s;
        let Some(host) = crate::host::host() else {
            eprintln!("no host GPU (Shader Model 6.6); not run");
            return;
        };
        if !crate::texture::registry::layout_engine() {
            eprintln!("the DLL has no layout engine (WOMBATVI_FORTRAN_LAYOUT=OFF); not run");
            return;
        }
        const LAYERS: u32 = 4;
        const MIPS: u16 = 7;
        let null = std::ptr::null();
        let target_desc = ResourceDesc { flags: 0x4, depth_or_array_size: LAYERS as u16, ..texture(64, 64, 42, MIPS) };
        let layout_of = |d: &ResourceDesc| texture_layout(d).expect("a guest layout").planes.remove(0).layout;
        let target_layout = layout_of(&target_desc);
        let slice = target_layout.slice_size;
        let heap = heap((6 * slice).next_multiple_of(KIB_64));
        let mut target = null;
        assert_eq!(create_placed(null, heap, 0, &target_desc, 0, null.cast(), &RESOURCE_IIDS[0], &mut target), S_OK);
        let start = texture_memory(target).unwrap().0 as u64;
        let target_host = host_resource(target).expect("the target's host copy").clone();

        // One shader-visible heap: the target's level UAVs, then a view's SRV.
        let code = crate::host::compile(include_str!("texture/alias_check.hlsl"), s!("fill"), s!("cs_5_1")).unwrap();
        let read = crate::host::compile(include_str!("texture/alias_check.hlsl"), s!("read"), s!("cs_5_1")).unwrap();
        // SAFETY: plain creation calls with descriptions of ours.
        let (signature, fill_pso, read_pso, descriptors) = unsafe {
            let signature: ID3D12RootSignature = host.device.CreateRootSignature(0, &code[..]).unwrap();
            let pso = |bytes: &[u8]| -> ID3D12PipelineState {
                host.device
                    .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                        pRootSignature: std::mem::transmute_copy(&signature),
                        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() },
                        ..Default::default()
                    })
                    .unwrap()
            };
            let descriptors: ID3D12DescriptorHeap = host
                .device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: 16,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    ..Default::default()
                })
                .unwrap();
            (signature.clone(), pso(&code), pso(&read), descriptors)
        };
        // SAFETY: plain queries of a live heap.
        let (cpu0, gpu0, step) = unsafe {
            (
                descriptors.GetCPUDescriptorHandleForHeapStart().ptr,
                descriptors.GetGPUDescriptorHandleForHeapStart().ptr,
                host.device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV),
            )
        };
        let cpu = |i: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu0 + (i * step) as usize };
        let gpu = |i: u32| D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu0 + u64::from(i * step) };
        let srv = |resource: Option<&ID3D12Resource>, mips: u32, layers: u32| {
            let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R8G8B8A8_UINT,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2DARRAY,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2DArray: D3D12_TEX2D_ARRAY_SRV { MostDetailedMip: 0, MipLevels: mips, FirstArraySlice: 0, ArraySize: layers, PlaneSlice: 0, ResourceMinLODClamp: 0.0 },
                },
            };
            // SAFETY: a live resource (or a null descriptor) and a slot of ours.
            unsafe { host.device.CreateShaderResourceView(resource, Some(&desc), cpu(8)) };
        };
        srv(None, 1, 1);
        let result_bytes = 64 * 64 * 4 * 2 * 4 / 3 + 4096;
        let result = host.uav_buffer(result_bytes).expect("a result buffer");
        // SAFETY: a live buffer.
        let result_va = unsafe { result.GetGPUVirtualAddress() };
        let bind = |l: &ID3D12GraphicsCommandList, pso: &ID3D12PipelineState| {
            // SAFETY: an open list and live objects.
            unsafe {
                l.SetDescriptorHeaps(&[Some(descriptors.clone())]);
                l.SetComputeRootSignature(&signature);
                l.SetPipelineState(pso);
                l.SetComputeRootDescriptorTable(0, gpu(0));
                l.SetComputeRootDescriptorTable(1, gpu(8));
                l.SetComputeRootUnorderedAccessView(3, result_va);
            }
        };

        // The pattern: every level of every layer of the target, on the GPU.
        let fill = host.new_list().unwrap();
        assert!(fill.transition(target, 0x8).is_none(), "the first use: the prelude moves it");
        bind(&fill.list, &fill_pso);
        for mip in 0..u32::from(MIPS) {
            let side = (64u32 >> mip).max(1);
            let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_UINT,
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2DARRAY,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Texture2DArray: D3D12_TEX2D_ARRAY_UAV { MipSlice: mip, FirstArraySlice: 0, ArraySize: LAYERS, PlaneSlice: 0 },
                },
            };
            // SAFETY: as above; one descriptor slot per level.
            unsafe {
                host.device.CreateUnorderedAccessView(&target_host, None::<&ID3D12Resource>, Some(&desc), cpu(mip));
                fill.list.SetComputeRootDescriptorTable(0, gpu(mip));
                let level = [mip, LAYERS, side, side];
                fill.list.SetComputeRoot32BitConstants(2, 4, level.as_ptr().cast(), 0);
                fill.list.Dispatch(side.div_ceil(8), side.div_ceil(8), LAYERS);
            }
        }
        fill.close();
        host.execute(&[&fill]);
        crate::texture::host_written(target);

        let words = |d: &ResourceDesc| {
            // SAFETY: 56 bytes in the description's layout.
            unsafe { std::ptr::from_ref(d).cast::<[u32; 14]>().read_unaligned() }
        };
        let pattern = |mip: u32, layer: u32, x: u32, y: u32| mip << 28 | layer << 24 | y << 12 | x;
        // The plan the brute-force model gives a view subresource: the
        // target level and layer whose every element lies at the address of
        // the view's element of that position.
        let model = |view: &wombatvi_formats::texture::Layout, delta: u64, vm: u32, vl: u32| -> Option<i32> {
            let m = view.mips[vm as usize];
            if view.offset(vm, 0, 0, vl).is_err() {
                return None;
            }
            (0..u32::from(MIPS)).flat_map(|tm| (0..LAYERS).map(move |tl| (tm, tl))).find_map(|(tm, tl)| {
                let t = target_layout.mips[tm as usize];
                let same = t.width == m.width
                    && t.height == m.height
                    && (0..m.height).all(|y| {
                        (0..m.width).all(|x| {
                            target_layout.offset(tm, x, y, tl).ok() == view.offset(vm, x, y, vl).ok().map(|o| o + delta)
                        })
                    });
                same.then_some((tm + tl * u32::from(MIPS)) as i32)
            })
        };

        struct Case {
            name: &'static str,
            at: u64,
            desc: ResourceDesc,
        }
        let rgba = |side: u64, mips: u16, layers: u16| ResourceDesc { depth_or_array_size: layers, ..texture(side, side as u32, 30, mips) };
        let level_1 = target_layout.mips[1].offset;
        let cases = [
            Case { name: "a whole layer at layer 2", at: 2 * slice, desc: rgba(64, MIPS, 1) },
            Case { name: "a smaller texture at the start", at: 0, desc: rgba(32, 6, 1) },
            Case { name: "level 1 of layer 1", at: slice + level_1, desc: rgba(32, 1, 1) },
            Case { name: "two layers from layer 3, past the end", at: 3 * slice, desc: rgba(64, MIPS, 2) },
            Case { name: "another swizzle mode at the start", at: 0, desc: ResourceDesc { layout: 0x106, ..rgba(64, 1, 1) } },
        ];
        let plans_before = crate::texture::registry::plan_stats()[1];
        let conflicts_before = ALIAS_STATS.conflict_parts.load(Relaxed);
        let mut views = Vec::new();
        let (mut compared, mut partial) = (0usize, 0usize);
        for case in &cases {
            let view = texture_at(start + case.at, &words(&case.desc)).expect("a placed view");
            views.push(view);
            let view_layout = layout_of(&case.desc);
            let (vmips, vlayers) = (u32::from(case.desc.mip_levels), u32::from(case.desc.depth_or_array_size));
            let Some(alias) = alias_of(view) else {
                // Only the conflict case has no exact source at all.
                assert_eq!(case.desc.layout, 0x106, "{}: no plan", case.name);
                for vl in 0..vlayers {
                    for vm in 0..vmips {
                        assert_eq!(model(&view_layout, case.at, vm, vl), None, "{}: level {vm} layer {vl}", case.name);
                    }
                }
                assert!(ALIAS_STATS.conflict_parts.load(Relaxed) > conflicts_before, "{}: counted", case.name);
                continue;
            };
            assert_eq!(alias.source, target, "{}", case.name);
            assert_eq!(alias.copies.len() as u32, vmips * vlayers, "{}", case.name);
            // The plan against the model, entry by entry.
            for (i, c) in alias.copies.iter().enumerate() {
                let (vm, vl) = (i as u32 % vmips, i as u32 / vmips);
                assert_eq!(c.view_subresource, i as u32, "{}", case.name);
                let past_end = case.at + view_layout.slice_size * u64::from(vl + 1) > target_layout.size;
                let want = model(&view_layout, case.at, vm, vl);
                match c.status {
                    MATCHED => assert_eq!(Some(c.target_subresource), want, "{}: level {vm} layer {vl}", case.name),
                    OUTSIDE => assert!(past_end && want.is_none(), "{}: level {vm} layer {vl}", case.name),
                    CONFLICT => assert_eq!(want, None, "{}: level {vm} layer {vl}", case.name),
                    other => panic!("{}: level {vm} layer {vl}: status {other}", case.name),
                }
            }
            partial += usize::from(!alias.complete);
            let matched = alias.copies.iter().filter(|c| c.status == MATCHED).count();
            eprintln!("{}: {matched} of {} levels and layers matched", case.name, alias.copies.len());
            if case.at + view_layout.size > target_layout.size {
                assert!(!alias.complete, "{}: a layer outside the target", case.name);
            }

            // The production copy, then a shader reads the view.
            let list = host.new_list().unwrap();
            assert!(crate::texture::alias(&list, view, &alias), "{}: copied", case.name);
            let view_host = host_resource(view).expect("the view's host copy").clone();
            if let Some((texture, before)) = list.transition(view, 0x40) {
                let barrier = crate::host::transition(texture, D3D12_RESOURCE_STATES(before as i32), D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
                // SAFETY: an open list and a live texture.
                unsafe { list.list.ResourceBarrier(&[barrier]) };
            }
            srv(Some(&view_host), vmips, vlayers);
            bind(&list.list, &read_pso);
            let mut regions = Vec::new();
            let mut offset = 0u64;
            // SAFETY: an open list, live objects; the regions fit the buffer.
            unsafe {
                list.list.ResourceBarrier(&[crate::host::transition(&result, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
                for vm in 0..vmips {
                    let side = (case.desc.width as u32 >> vm).max(1);
                    regions.push(offset);
                    list.list.SetComputeRootUnorderedAccessView(3, result_va + offset);
                    let level = [vm, vlayers, side, side];
                    list.list.SetComputeRoot32BitConstants(2, 4, level.as_ptr().cast(), 0);
                    list.list.Dispatch(side.div_ceil(8), side.div_ceil(8), vlayers);
                    offset += u64::from(side * side * vlayers * 4).next_multiple_of(256);
                }
                assert!(offset <= result_bytes);
                list.list.ResourceBarrier(&[crate::host::transition(&result, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            }
            let readback_heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
            let readback_desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: offset,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            };
            let mut readback: Option<ID3D12Resource> = None;
            // SAFETY: plain creation; an open list and live buffers.
            unsafe {
                host.device
                    .CreateCommittedResource(&readback_heap, D3D12_HEAP_FLAG_NONE, &readback_desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut readback)
                    .unwrap();
                list.list.CopyBufferRegion(readback.as_ref().unwrap(), 0, &result, 0, offset);
                list.list.ResourceBarrier(&[crate::host::transition(&result, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COMMON)]);
            }
            list.close();
            host.execute(&[&list]);
            let readback = readback.unwrap();
            let mut mapped = std::ptr::null_mut();
            // SAFETY: the list ran (execute waits); `offset` bytes.
            let read = unsafe {
                readback.Map(0, Some(&D3D12_RANGE { Begin: 0, End: offset as usize }), Some(&mut mapped)).unwrap();
                std::slice::from_raw_parts(mapped.cast::<u32>(), offset as usize / 4)
            };
            for c in alias.copies.iter().filter(|c| c.status == MATCHED) {
                let (vm, vl) = (c.view_subresource % vmips, c.view_subresource / vmips);
                let (tm, tl) = (c.target_subresource as u32 % u32::from(MIPS), c.target_subresource as u32 / u32::from(MIPS));
                let side = (case.desc.width as u32 >> vm).max(1);
                let base = regions[vm as usize] as usize / 4 + (vl * side * side) as usize;
                for y in 0..side {
                    for x in 0..side {
                        let got = read[base + (y * side + x) as usize];
                        assert_eq!(got, pattern(tm, tl, x, y), "{}: view level {vm} layer {vl} texel ({x}, {y}), from level {tm} layer {tl}", case.name);
                    }
                }
                compared += 1;
            }
            // SAFETY: mapped above.
            unsafe { readback.Unmap(0, None) };
        }
        // The production path planned with the Fortran engine: one plan per
        // view unlike the target that has a source (the conflict has none,
        // and is counted as a conflict).
        let plans = crate::texture::registry::plan_stats()[1] - plans_before;
        assert!(plans >= 4, "layout engine plans: {plans}");
        assert!(compared >= MIPS as usize + 2, "subresources compared: {compared}");
        assert!(partial >= 1, "partial plans: {partial}");
        eprintln!("alias GPU check: {compared} subresources exact, {partial} partial plans, {plans} layout-engine plans");
        for v in views {
            release_cached_view(v);
        }
        assert_eq!(slot::<Release>(target, 0x10)(target), 0);
        assert_eq!(slot::<Release>(heap, 0x10)(heap), 0);
    }

    /// RT.A3: the alias copy buffers under memory pressure. Every view the
    /// title places over a GPU-written target with an exact source (checked
    /// against the brute-force model) keeps a device-local copy
    /// buffer of its own (`crate::texture::alias`): one per view, sized to its
    /// plan, made once and reused by later lists. When the card has no room
    /// for one (failure injected on this thread only), the copy is not
    /// recorded and the caller fills the view from title memory, with no
    /// buffer kept; a view that already has its buffer still copies. A
    /// released view gives its buffer back, while the lists that recorded
    /// copies through it hold it until they ran (no use after free on the
    /// card: the device must not be removed). Synthetic: not gameplay.
    #[cfg(windows)]
    #[test]
    fn alias_buffers_are_one_per_view_reused_and_released_under_pressure() {
        use crate::texture::{THROUGH_FAILS, through_of};
        let Some(host) = crate::host::host() else {
            eprintln!("no host GPU (Shader Model 6.6); not run");
            return;
        };
        if !crate::texture::registry::layout_engine() {
            eprintln!("the DLL has no layout engine (WOMBATVI_FORTRAN_LAYOUT=OFF); not run");
            return;
        }
        const MIPS: u16 = 7;
        let null = std::ptr::null();
        let target_desc = ResourceDesc { flags: 0x4, depth_or_array_size: 4, ..texture(64, 64, 42, MIPS) };
        let slice = texture_layout(&target_desc).unwrap().planes[0].layout.slice_size;
        let heap = heap((6 * slice).next_multiple_of(KIB_64));
        let mut target = null;
        assert_eq!(create_placed(null, heap, 0, &target_desc, 0, null.cast(), &RESOURCE_IIDS[0], &mut target), S_OK);
        let start = texture_memory(target).unwrap().0 as u64;
        // Its host copy, written on the host (contents do not matter here).
        host_resource(target).expect("the target's host copy");
        crate::texture::host_written(target);
        let words = |d: &ResourceDesc| {
            // SAFETY: 56 bytes in the description's layout.
            unsafe { std::ptr::from_ref(d).cast::<[u32; 14]>().read_unaligned() }
        };
        let rgba = |side: u64, mips: u16| ResourceDesc { depth_or_array_size: 1, ..texture(side, side as u32, 30, mips) };
        let layout_of = |d: &ResourceDesc| texture_layout(d).expect("a guest layout").planes.remove(0).layout;
        let target_layout = layout_of(&target_desc);
        // The brute-force model (as in the test above): whether a target
        // level and layer has every element at the address of the view
        // level's element of that position.
        let exact = |view: &wombatvi_formats::texture::Layout, delta: u64, vm: u32| {
            let m = view.mips[vm as usize];
            (0..u32::from(MIPS)).flat_map(|tm| (0..4).map(move |tl| (tm, tl))).any(|(tm, tl)| {
                let t = target_layout.mips[tm as usize];
                t.width == m.width
                    && t.height == m.height
                    && (0..m.height).all(|y| (0..m.width).all(|x| target_layout.offset(tm, x, y, tl).ok() == view.offset(vm, x, y, 0).ok().map(|o| o + delta)))
            })
        };

        // The first 1..=7 levels of each of the 4 layers: a copy buffer for
        // every view the model says has exact sources.
        let mut views = Vec::new();
        let mut without = 0;
        for layer in 0..4u64 {
            for mips in 1..=MIPS {
                let view = texture_at(start + layer * slice, &words(&rgba(64, mips))).expect("a placed view");
                let view_layout = layout_of(&rgba(64, mips));
                let sources = (0..u32::from(mips)).filter(|&vm| exact(&view_layout, layer * slice, vm)).count();
                let Some(alias) = alias_of(view) else {
                    // (One or two levels at a layer's start: another guest
                    // layout than the target's chain there.)
                    assert_eq!(sources, 0, "layer {layer}, {mips} levels: no plan, but the model has exact sources");
                    without += 1;
                    release_cached_view(view);
                    continue;
                };
                assert_eq!(sources, usize::from(mips), "layer {layer}, {mips} levels: the model");
                assert!(alias.complete, "layer {layer}, {mips} levels");
                views.push((view, alias));
            }
        }
        let first = host.new_list().unwrap();
        let mut held = Vec::new();
        let mut total = 0u64;
        for (view, alias) in &views {
            assert!(crate::texture::alias(&first, *view, alias), "copied");
            let (bytes, buffer) = through_of(*view).expect("a copy buffer for the view");
            assert!(bytes > 0);
            assert!(held.iter().all(|b| *b != buffer), "a buffer of its own");
            total += bytes;
            held.push(buffer);
        }
        // Again in another list: the same buffers, none made.
        let again = host.new_list().unwrap();
        for ((view, alias), buffer) in views.iter().zip(&held) {
            assert!(crate::texture::alias(&again, *view, alias), "copied again");
            assert_eq!(through_of(*view).map(|t| t.1).as_ref(), Some(buffer), "reused");
        }
        // No room on the card: a new view is not copied and keeps nothing; one
        // with its buffer still copies.
        let pressed = host.new_list().unwrap();
        let late = texture_at(start, &words(&rgba(32, 6))).expect("a placed view");
        let late_alias = alias_of(late).expect("a plan");
        THROUGH_FAILS.set(true);
        let refused = crate::texture::alias(&pressed, late, &late_alias);
        let kept = crate::texture::alias(&pressed, views[0].0, &views[0].1);
        THROUGH_FAILS.set(false);
        assert!(!refused, "no copy without a buffer: the caller fills the view from title memory");
        assert!(through_of(late).is_none(), "nothing kept after the failure");
        assert!(kept, "a view with its buffer needs no new one");
        assert!(crate::texture::alias(&pressed, late, &late_alias), "copied once there is room");
        assert!(through_of(late).is_some());
        // Released before the lists run: the buffers leave the map, the lists
        // hold them until the card is done.
        views.push((late, late_alias));
        for (view, _) in &views {
            release_cached_view(*view);
            assert!(through_of(*view).is_none(), "a released view's buffer is given back");
        }
        drop(held);
        for list in [&first, &again, &pressed] {
            list.close();
        }
        host.execute(&[&first, &again, &pressed]);
        // SAFETY: a plain query of a live device.
        unsafe { host.device.GetDeviceRemovedReason() }.expect("the device after the copies");
        assert!(views.len() >= 16, "views with copy buffers: {}", views.len());
        eprintln!("alias buffers: {} views ({without} without an exact source, as the model says), {} KiB of copy buffers, reused, refused under pressure, released", views.len(), total >> 10);
        assert_eq!(slot::<Release>(target, 0x10)(target), 0);
        assert_eq!(slot::<Release>(heap, 0x10)(heap), 0);
    }

    /// RT.A3: a partial plan through the draw path. A shader resource view the
    /// title placed over the last layer of a GPU-written target and one layer
    /// past its end is prepared by the renderer's own `draw::readable` (as
    /// for a draw), then read by a shader. The layer over the target must be
    /// the target's texels bit for bit, although the upload from title memory
    /// brought zeros there first (the alias copy comes after it: the host's
    /// texels come last); the layer past the end must be title memory's texels.
    /// Synthetic: not gameplay.
    #[cfg(windows)]
    #[test]
    fn a_drawn_partial_view_reads_the_target_and_title_memory_exactly() {
        use crate::texture::registry::{MATCHED, OUTSIDE};
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::*;
        use windows::core::s;
        let Some(host) = crate::host::host() else {
            eprintln!("no host GPU (Shader Model 6.6); not run");
            return;
        };
        if !crate::texture::registry::layout_engine() {
            eprintln!("the DLL has no layout engine (WOMBATVI_FORTRAN_LAYOUT=OFF); not run");
            return;
        }
        const LAYERS: u32 = 4;
        const MIPS: u16 = 7;
        let null = std::ptr::null();
        let target_desc = ResourceDesc { flags: 0x4, depth_or_array_size: LAYERS as u16, ..texture(64, 64, 42, MIPS) };
        let layout_of = |d: &ResourceDesc| texture_layout(d).expect("a guest layout").planes.remove(0).layout;
        let target_layout = layout_of(&target_desc);
        let slice = target_layout.slice_size;
        let heap = heap((6 * slice).next_multiple_of(KIB_64));
        let mut target = null;
        assert_eq!(create_placed(null, heap, 0, &target_desc, 0, null.cast(), &RESOURCE_IIDS[0], &mut target), S_OK);
        let start = texture_memory(target).unwrap().0 as u64;
        let target_host = host_resource(target).expect("the target's host copy").clone();

        let code = crate::host::compile(include_str!("texture/alias_check.hlsl"), s!("fill"), s!("cs_5_1")).unwrap();
        let read = crate::host::compile(include_str!("texture/alias_check.hlsl"), s!("read"), s!("cs_5_1")).unwrap();
        // SAFETY: plain creation calls with descriptions of ours.
        let (signature, fill_pso, read_pso, descriptors) = unsafe {
            let signature: ID3D12RootSignature = host.device.CreateRootSignature(0, &code[..]).unwrap();
            let pso = |bytes: &[u8]| -> ID3D12PipelineState {
                host.device
                    .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                        pRootSignature: std::mem::transmute_copy(&signature),
                        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() },
                        ..Default::default()
                    })
                    .unwrap()
            };
            let descriptors: ID3D12DescriptorHeap = host
                .device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: 16,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    ..Default::default()
                })
                .unwrap();
            (signature.clone(), pso(&code), pso(&read), descriptors)
        };
        // SAFETY: plain queries of a live heap.
        let (cpu0, gpu0, step) = unsafe {
            (
                descriptors.GetCPUDescriptorHandleForHeapStart().ptr,
                descriptors.GetGPUDescriptorHandleForHeapStart().ptr,
                host.device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV),
            )
        };
        let cpu = |i: u32| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu0 + (i * step) as usize };
        let gpu = |i: u32| D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu0 + u64::from(i * step) };
        let result_bytes = 64 * 64 * 4 * 2 * 4 / 3 + 4096;
        let result = host.uav_buffer(result_bytes).expect("a result buffer");
        // SAFETY: a live buffer.
        let result_va = unsafe { result.GetGPUVirtualAddress() };
        let bind = |l: &ID3D12GraphicsCommandList, pso: &ID3D12PipelineState| {
            // SAFETY: an open list and live objects.
            unsafe {
                l.SetDescriptorHeaps(&[Some(descriptors.clone())]);
                l.SetComputeRootSignature(&signature);
                l.SetPipelineState(pso);
                l.SetComputeRootDescriptorTable(0, gpu(0));
                l.SetComputeRootDescriptorTable(1, gpu(8));
                l.SetComputeRootUnorderedAccessView(3, result_va);
            }
        };
        let srv = |resource: Option<&ID3D12Resource>, mips: u32, layers: u32| {
            let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R8G8B8A8_UINT,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2DARRAY,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2DArray: D3D12_TEX2D_ARRAY_SRV { MostDetailedMip: 0, MipLevels: mips, FirstArraySlice: 0, ArraySize: layers, PlaneSlice: 0, ResourceMinLODClamp: 0.0 },
                },
            };
            // SAFETY: a live resource (or a null descriptor) and a slot of ours.
            unsafe { host.device.CreateShaderResourceView(resource, Some(&desc), cpu(8)) };
        };
        srv(None, 1, 1);

        // The target's pattern, written on the GPU.
        let fill = host.new_list().unwrap();
        assert!(fill.transition(target, 0x8).is_none(), "the first use: the prelude moves it");
        bind(&fill.list, &fill_pso);
        for mip in 0..u32::from(MIPS) {
            let side = (64u32 >> mip).max(1);
            let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_UINT,
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2DARRAY,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Texture2DArray: D3D12_TEX2D_ARRAY_UAV { MipSlice: mip, FirstArraySlice: 0, ArraySize: LAYERS, PlaneSlice: 0 },
                },
            };
            // SAFETY: as above; one descriptor slot per level.
            unsafe {
                host.device.CreateUnorderedAccessView(&target_host, None::<&ID3D12Resource>, Some(&desc), cpu(mip));
                fill.list.SetComputeRootDescriptorTable(0, gpu(mip));
                let level = [mip, LAYERS, side, side];
                fill.list.SetComputeRoot32BitConstants(2, 4, level.as_ptr().cast(), 0);
                fill.list.Dispatch(side.div_ceil(8), side.div_ceil(8), LAYERS);
            }
        }
        fill.close();
        host.execute(&[&fill]);
        crate::texture::host_written(target);

        // The view: two layers from the target's last one. Title memory under
        // the target holds what the title left there (zeros: no texel of the
        // target's pattern is 0), past its end texels of its own. (Writing
        // title memory over the target would be the title replacing it.)
        let view_desc = ResourceDesc { depth_or_array_size: 2, ..texture(64, 64, 30, MIPS) };
        let at = 3 * slice;
        let view_layout = layout_of(&view_desc);
        let title = |vm: u32, x: u32, y: u32| 0xF000_0000 | vm << 16 | y << 8 | x;
        {
            let vl = 1;
            for vm in 0..u32::from(MIPS) {
                let side = (64u32 >> vm).max(1);
                for y in 0..side {
                    for x in 0..side {
                        let offset = view_layout.offset(vm, x, y, vl).expect("an element address");
                        assert!(at + offset >= target_layout.size, "past the target");
                        // SAFETY: inside the heap (6 slices; the view ends at 5).
                        unsafe { ((start + at + offset) as *mut u32).write_unaligned(title(vm, x, y)) };
                    }
                }
            }
        }
        let words = {
            // SAFETY: 56 bytes in the description's layout.
            unsafe { std::ptr::from_ref(&view_desc).cast::<[u32; 14]>().read_unaligned() }
        };
        let view = texture_at(start + at, &words).expect("a placed view");
        let plan = alias_of(view).expect("a plan");
        assert!(!plan.complete, "a layer past the end: partial");
        let vmips = u32::from(MIPS);
        for (i, c) in plan.copies.iter().enumerate() {
            let (vm, vl) = (i as u32 % vmips, i as u32 / vmips);
            if vl == 0 {
                assert_eq!((c.status, c.target_subresource), (MATCHED, (vm + 3 * vmips) as i32), "level {vm} of the first layer");
            } else {
                assert_eq!(c.status, OUTSIDE, "level {vm} of the layer past the end");
            }
        }

        // The draw path prepares the view, then a shader reads it.
        let list = host.new_list().unwrap();
        crate::draw::readable(&list, wombatvi_shader::ResourceType::Srv, &crate::descriptor::View::Shader(view as usize, None));
        let view_host = host_resource(view).expect("the view's host copy").clone();
        srv(Some(&view_host), vmips, 2);
        bind(&list.list, &read_pso);
        let mut regions = Vec::new();
        let mut offset = 0u64;
        // SAFETY: an open list, live objects; the regions fit the buffer.
        unsafe {
            list.list.ResourceBarrier(&[crate::host::transition(&result, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
            for vm in 0..vmips {
                let side = (64u32 >> vm).max(1);
                regions.push(offset);
                list.list.SetComputeRootUnorderedAccessView(3, result_va + offset);
                let level = [vm, 2, side, side];
                list.list.SetComputeRoot32BitConstants(2, 4, level.as_ptr().cast(), 0);
                list.list.Dispatch(side.div_ceil(8), side.div_ceil(8), 2);
                offset += u64::from(side * side * 2 * 4).next_multiple_of(256);
            }
            assert!(offset <= result_bytes);
            list.list.ResourceBarrier(&[crate::host::transition(&result, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        }
        let readback_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: offset,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut readback: Option<ID3D12Resource> = None;
        // SAFETY: plain creation; an open list and live buffers.
        unsafe {
            host.device
                .CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &readback_desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut readback)
                .unwrap();
            list.list.CopyBufferRegion(readback.as_ref().unwrap(), 0, &result, 0, offset);
            list.list.ResourceBarrier(&[crate::host::transition(&result, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COMMON)]);
        }
        list.close();
        host.execute(&[&list]);
        let readback = readback.unwrap();
        let mut mapped = std::ptr::null_mut();
        // SAFETY: the list ran (execute waits); `offset` bytes.
        let got = unsafe {
            readback.Map(0, Some(&D3D12_RANGE { Begin: 0, End: offset as usize }), Some(&mut mapped)).unwrap();
            std::slice::from_raw_parts(mapped.cast::<u32>(), offset as usize / 4)
        };
        let pattern = |mip: u32, layer: u32, x: u32, y: u32| mip << 28 | layer << 24 | y << 12 | x;
        let mut texels = [0usize; 2];
        for vl in 0..2u32 {
            for vm in 0..vmips {
                let side = (64u32 >> vm).max(1);
                let base = regions[vm as usize] as usize / 4 + (vl * side * side) as usize;
                for y in 0..side {
                    for x in 0..side {
                        let want = if vl == 0 { pattern(vm, 3, x, y) } else { title(vm, x, y) };
                        assert_eq!(got[base + (y * side + x) as usize], want, "view level {vm} layer {vl} texel ({x}, {y})");
                        texels[vl as usize] += 1;
                    }
                }
            }
        }
        // SAFETY: mapped above.
        unsafe { readback.Unmap(0, None) };
        eprintln!("drawn partial view: {} texels from the target, {} from title memory, exact", texels[0], texels[1]);
        release_cached_view(view);
        assert_eq!(slot::<Release>(target, 0x10)(target), 0);
        assert_eq!(slot::<Release>(heap, 0x10)(heap), 0);
    }
    /// RT.A3: the native texture registry under contention from the host's
    /// own (Rust, Win32) threads: 8 threads each mark their own ids, read them
    /// back and forget them. Every mark must be seen at once. With the
    /// registry's former std::shared_mutex (winpthreads' rwlock on this
    /// toolchain) this deadlocked, crashed or lost entries (4 runs: 2 passed,
    /// 1 hung, 1 access violation; in the GPU tests a target's entry went
    /// missing); the native check with its own threads never showed it.
    #[cfg(windows)]
    #[test]
    fn the_texture_registry_takes_concurrent_host_threads() {
        use crate::texture::registry::{TARGET, flags, forget, mark};
        use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
        static LOST: AtomicU64 = AtomicU64::new(0);
        static LEFT: AtomicU64 = AtomicU64::new(0);
        let (done, finished) = std::sync::mpsc::channel();
        for t in 0..8u64 {
            let done = done.clone();
            std::thread::spawn(move || {
                for i in 0..20_000u64 {
                    let id = (0x7000_0000_0000 + (t << 32) + (i << 8)) as usize;
                    mark(id, 0x6000_0000_0000 + (t << 36) + (i << 16), 4096, TARGET, None);
                    if flags(id) & TARGET == 0 {
                        LOST.fetch_add(1, Relaxed);
                    }
                    forget(id);
                    if flags(id) != 0 {
                        LEFT.fetch_add(1, Relaxed);
                    }
                }
                let _ = done.send(());
            });
        }
        for _ in 0..8 {
            finished.recv_timeout(std::time::Duration::from_secs(60)).expect("registry threads still waiting after 60 s (deadlock)");
        }
        assert_eq!((LOST.load(Relaxed), LEFT.load(Relaxed)), (0, 0), "marks lost, forgotten entries left");
    }
    /// RT.RESIDENCY.1: what the host GPU wrote into a texture is never
    /// replaced by title memory (which it never reached; zeros here). For a
    /// render target and for a texture the title fills that a copy wrote:
    /// three rounds of a new pattern copied in and, in the same list, the
    /// texture copied on as a source (the path that uploads a source the
    /// title fills first). Both host copies must read back as the round's
    /// pattern, and neither texture may be one the sweeps let go and make
    /// again from title memory.
    #[cfg(windows)]
    #[test]
    fn host_written_textures_keep_their_contents() {
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::core::Interface;
        let Some(host) = crate::host::host() else {
            eprintln!("no host GPU (Shader Model 6.6); not run");
            return;
        };
        let null = std::ptr::null();
        let iid = &RESOURCE_IIDS[0];
        const COPY_DEST: u32 = 0x400;
        const COPY_SOURCE: u32 = 0x800;
        #[repr(C)]
        struct Location {
            resource: This,
            kind: u32,
            footprint: PlacedFootprint,
        }
        let rows = PlacedFootprint { offset: 0, format: 28, width: 4, height: 4, depth: 1, row_pitch: 256 };
        let subresource = |resource: This| Location { resource, kind: 0, footprint: PlacedFootprint { offset: 0, ..rows } };
        let make = |desc: &ResourceDesc, state: u32| {
            let mut made = null;
            assert_eq!(create_committed(null, &PROPERTIES, 0, desc, state, null.cast(), iid, &mut made), S_OK);
            made
        };
        let queue_iid = guid(0x0ec870a6, 0x5d7e, 0x4c22, [0x8c, 0xfc, 0x5b, 0xaa, 0xe0, 0x76, 0x16, 0xed]);
        let allocator_iid = guid(0x6102dee4, 0xaf59, 0x4b09, [0xb9, 0x99, 0xb4, 0x4d, 0x73, 0xf0, 0x9b, 0x24]);
        let list_iid = guid(0x5b160d0f, 0xac1b, 0x4185, [0x8b, 0xa8, 0xb3, 0xae, 0x42, 0xa5, 0xa4, 0x55]);
        let mut queue = null;
        let queue_desc = [0u32; 4];
        assert_eq!(crate::queue::create(null, queue_desc.as_ptr().cast(), &queue_iid, &mut queue), S_OK);

        // The host copy of `this`, read back row by row (16 bytes a row).
        let read_back = |this: This| -> Vec<u8> {
            let readback_heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
            let readback_desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: 1024,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            };
            let mut readback: Option<ID3D12Resource> = None;
            // SAFETY: plain creation of a readback buffer.
            unsafe {
                host.device
                    .CreateCommittedResource(&readback_heap, D3D12_HEAP_FLAG_NONE, &readback_desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut readback)
                    .unwrap();
            }
            let readback = readback.unwrap();
            let image = host_resource(this).unwrap();
            let back = host.new_list().unwrap();
            // (None: in the copy source state already, as a copy's source.)
            let before = host_transition(this, COPY_SOURCE).map(|(_, before)| before);
            let out_to = Location { resource: readback.as_raw().cast_const().cast(), kind: 1, footprint: rows };
            let out_from = Location { resource: image.as_raw().cast_const().cast(), ..subresource(this) };
            // SAFETY: an open list, live resources, locations in the host layout.
            unsafe {
                if let Some(before) = before {
                    back.list.ResourceBarrier(&[crate::host::transition(image, D3D12_RESOURCE_STATES(before as i32), D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                }
                back.list.CopyTextureRegion((&raw const out_to).cast(), 0, 0, 0, (&raw const out_from).cast(), None);
            }
            back.close();
            host.execute(&[&back]);
            let mut mapped = std::ptr::null_mut();
            // SAFETY: the copy finished (execute waits); the buffer is 1024 bytes.
            let read = unsafe {
                readback.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 1024 }), Some(&mut mapped)).unwrap();
                std::slice::from_raw_parts(mapped.cast::<u8>(), 1024)
            };
            (0..4).flat_map(|row| read[row * 256..row * 256 + 16].to_vec()).collect()
        };

        // 0: a texture the title fills (a copy writes it); 1: a render target.
        for flags in [0u32, 0x1] {
            let image = make(&ResourceDesc { flags, ..texture(4, 4, 28, 1) }, COPY_DEST);
            let other = make(&texture(4, 4, 28, 1), COPY_DEST);
            let source = make(&buffer(1024), 0);
            let (data, _) = buffer_bytes(source).unwrap();
            for round in 0..3usize {
                // SAFETY: the buffer holds 1024 bytes; no list reads it now.
                let bytes = unsafe { std::slice::from_raw_parts_mut(data, 1024) };
                for (i, b) in bytes.iter_mut().enumerate() {
                    *b = ((i * 7 + round * 31 + 3) % 251) as u8;
                }
                let want: Vec<u8> = (0..4).flat_map(|row| bytes[row * 256..row * 256 + 16].to_vec()).collect();
                let (mut allocator, mut list) = (null, null);
                assert_eq!(crate::list::create_allocator(null, 0, &allocator_iid, &mut allocator), S_OK);
                assert_eq!(crate::list::create_list(null, 0, 0, allocator, null, &list_iid, &mut list), S_OK);
                type Copy = extern "system" fn(This, *const Location, u32, u32, u32, *const Location, *const u8);
                let from_buffer = Location { resource: source, kind: 1, footprint: rows };
                slot::<Copy>(list, 0x80)(list, &subresource(image), 0, 0, 0, &from_buffer, null.cast());
                slot::<Copy>(list, 0x80)(list, &subresource(other), 0, 0, 0, &subresource(image), null.cast());
                slot::<extern "system" fn(This) -> HRESULT>(list, 0x48)(list);
                slot::<extern "system" fn(This, u32, *const This)>(queue, 0x50)(queue, 1, &list);
                assert_eq!(read_back(image), want, "flags {flags:#x}, round {round}: the copied-into texture");
                assert_eq!(read_back(other), want, "flags {flags:#x}, round {round}: the copy of it");
            }
            // The two sweeps (`let_go_idle`, `back_to_card`) and upload-ahead
            // pass by a texture whose contents exist on the host alone.
            let r = resource(image);
            assert!(crate::texture::host_wrote(image as usize), "flags {flags:#x}");
            assert!(!(fills(&r.desc) && !crate::texture::host_wrote(image as usize)), "flags {flags:#x}");
            assert_eq!(crate::texture::title_written(host_resource(image).unwrap()), flags == 0);
            crate::resource::let_go_idle();
            crate::texture::let_go_idle();
            assert!(made_copy(image).is_some(), "flags {flags:#x}: the host copy stays");
        }
    }

    /// A 16-bit depth texture the title also asks unordered access for gets
    /// a colour twin, and the host copies one into the other, both ways: a
    /// pattern put into the twin is copied to the depth texture, the twin
    /// is overwritten with zeros, and the pattern comes back from the depth
    /// texture. A copy the host does not allow ends the test (with the
    /// debug layer's message under `VICTORY_D3D12_DEBUG=1` in a diagnostics
    /// build).
    #[cfg(windows)]
    #[test]
    fn a_depth_texture_and_its_twin_copy_into_each_other() {
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
        let Some(host) = crate::host::host() else {
            return; // no host GPU here
        };
        let null = std::ptr::null();
        const DEPTH_WRITE: u32 = 0x10;
        let desc = ResourceDesc {
            flags: 6,
            ..texture(4, 4, 55, 1)
        };
        let mut depth = null;
        assert_eq!(
            create_committed(
                null,
                &PROPERTIES,
                0,
                &desc,
                DEPTH_WRITE,
                null.cast(),
                &RESOURCE_IIDS[0],
                &mut depth
            ),
            S_OK
        );
        let host_depth = host_resource(depth).unwrap();
        let Some(twin) = twin_resource(depth) else {
            return; // twins are turned off
        };
        // SAFETY: live resources.
        let (d, t) = unsafe { (host_depth.GetDesc(), twin.GetDesc()) };
        // Both R16 typeless: one a depth texture, one with unordered access.
        assert_eq!((d.Format.0, d.Flags.0), (53, 2));
        assert_eq!((t.Format.0, t.Flags.0), (53, 4));

        // Four rows of four 16-bit texels, 256 bytes apart as copies place
        // them: the pattern, then as many zeros.
        let mut pattern = vec![0u8; 1024];
        for row in 0..4 {
            for b in 0..8 {
                pattern[row * 256 + b] = (1 + row * 8 + b) as u8;
            }
        }
        let (upload, data) = host.upload_buffer(2048).unwrap();
        // SAFETY: the buffer's mapping, 2048 bytes.
        unsafe {
            std::ptr::copy_nonoverlapping(pattern.as_ptr(), data, 1024);
            std::ptr::write_bytes(data.add(1024), 0, 1024);
        }
        let readback_heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_READBACK,
            ..Default::default()
        };
        let readback_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: 1024,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut readback: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a readback buffer.
        unsafe {
            host.device
                .CreateCommittedResource(
                    &readback_heap,
                    D3D12_HEAP_FLAG_NONE,
                    &readback_desc,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut readback,
                )
                .unwrap();
        }
        let readback = readback.unwrap();

        // A texture's one subresource; the four rows of a buffer at `offset`.
        let whole = |texture: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        };
        let rows = |buffer: &ID3D12Resource, offset: u64| D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above.
            pResource: unsafe { std::mem::transmute_copy(buffer) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: offset,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: DXGI_FORMAT(53),
                        Width: 4,
                        Height: 4,
                        Depth: 1,
                        RowPitch: 256,
                    },
                },
            },
        };
        let (written, tested, source, dest) = (
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_DEPTH_WRITE,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        let moved = crate::host::transition;
        let list = host.new_list().unwrap();
        // SAFETY: an open list and live resources; the two textures are one
        // size in one format family.
        unsafe {
            let l = &list.list;
            // The pattern into the twin, the twin into the depth texture.
            l.ResourceBarrier(&[moved(twin, written, dest), moved(host_depth, tested, dest)]);
            l.CopyTextureRegion(&whole(twin), 0, 0, 0, &rows(&upload, 0), None);
            l.ResourceBarrier(&[moved(twin, dest, source)]);
            l.CopyResource(host_depth, twin);
            // Zeros over the twin, then the depth texture back into it.
            l.ResourceBarrier(&[moved(twin, source, dest)]);
            l.CopyTextureRegion(&whole(twin), 0, 0, 0, &rows(&upload, 1024), None);
            l.ResourceBarrier(&[moved(host_depth, dest, source)]);
            l.CopyResource(twin, host_depth);
            // The twin read back; both textures to the states they had.
            l.ResourceBarrier(&[moved(twin, dest, source)]);
            l.CopyTextureRegion(&rows(&readback, 0), 0, 0, 0, &whole(twin), None);
            l.ResourceBarrier(&[
                moved(twin, source, written),
                moved(host_depth, source, tested),
            ]);
        }
        list.close();
        host.execute(&[&list]);
        let mut mapped = std::ptr::null_mut();
        // SAFETY: the copies finished (execute waits); the buffer is 1024 bytes.
        let read = unsafe {
            readback
                .Map(
                    0,
                    Some(&D3D12_RANGE {
                        Begin: 0,
                        End: 1024,
                    }),
                    Some(&mut mapped),
                )
                .unwrap();
            std::slice::from_raw_parts(mapped.cast::<u8>(), 1024)
        };
        for row in 0..4 {
            let at = row * 256;
            assert_eq!(read[at..at + 8], pattern[at..at + 8], "row {row}");
        }
    }

    /// A depth texture with a stencil plane that the title also asks
    /// unordered access for gets a twin of the stencil plane, and what
    /// shaders write there is in the stencil plane once the list is closed:
    /// a pattern put into the twin is read back from the plane.
    #[cfg(windows)]
    #[test]
    fn a_stencil_planes_twin_reaches_the_plane() {
        use std::sync::atomic::Ordering::Relaxed;
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
        let Some(host) = crate::host::host() else {
            return; // no host GPU here
        };
        let null = std::ptr::null();
        const DEPTH_WRITE: u32 = 0x10;
        let desc = ResourceDesc {
            flags: 6,
            ..texture(4, 4, 45, 1)
        };
        let mut depth = null;
        assert_eq!(
            create_committed(
                null,
                &PROPERTIES,
                0,
                &desc,
                DEPTH_WRITE,
                null.cast(),
                &RESOURCE_IIDS[0],
                &mut depth
            ),
            S_OK
        );
        let host_depth = host_resource(depth).unwrap();
        let Some(twin) = twin_resource(depth) else {
            return; // twins are turned off
        };
        // SAFETY: live resources.
        let (d, t) = unsafe { (host_depth.GetDesc(), twin.GetDesc()) };
        // R24G8 typeless with depth, R8 typeless with unordered access.
        assert_eq!((d.Format.0, d.Flags.0), (44, 2));
        assert_eq!((t.Format.0, t.Flags.0), (60, 4));

        // Four rows of four texels, 256 bytes apart as copies place them.
        let mut pattern = vec![0u8; 1024];
        for row in 0..4 {
            for b in 0..4 {
                pattern[row * 256 + b] = (1 + row * 4 + b) as u8;
            }
        }
        let (upload, data) = host.upload_buffer(1024).unwrap();
        // SAFETY: the buffer's mapping, 1024 bytes.
        unsafe { std::ptr::copy_nonoverlapping(pattern.as_ptr(), data, 1024) };
        let readback_heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_READBACK,
            ..Default::default()
        };
        let readback_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            // Room for the rows as the host places them (512 bytes apart
            // for the stencil plane on NVIDIA, not 256).
            Width: 4096,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut readback: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a readback buffer.
        unsafe {
            host.device
                .CreateCommittedResource(
                    &readback_heap,
                    D3D12_HEAP_FLAG_NONE,
                    &readback_desc,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut readback,
                )
                .unwrap();
        }
        let readback = readback.unwrap();
        // How the host lays the stencil plane (subresource 1) out in a buffer.
        let mut plane = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
        // SAFETY: a plain query writing one footprint.
        unsafe {
            host.device
                .GetCopyableFootprints(&d, 1, 1, 0, Some(&mut plane), None, None, None);
        }
        let pattern_rows = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
            Offset: 0,
            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                Format: DXGI_FORMAT(60),
                Width: 4,
                Height: 4,
                Depth: 1,
                RowPitch: 256,
            },
        };

        // A subresource of a texture; rows of a buffer.
        let whole = |texture: &ID3D12Resource, index: u32| D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: index,
            },
        };
        let rows = |buffer: &ID3D12Resource, placed: D3D12_PLACED_SUBRESOURCE_FOOTPRINT| {
            D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: as above.
                pResource: unsafe { std::mem::transmute_copy(buffer) },
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: placed,
                },
            }
        };
        let (written, source, dest) = (
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        let moved = crate::host::transition;

        // The pattern into the twin, where a shader would write it.
        let fill = host.new_list().unwrap();
        // SAFETY: an open list and live resources.
        unsafe {
            let l = &fill.list;
            l.ResourceBarrier(&[moved(twin, written, dest)]);
            l.CopyTextureRegion(&whole(twin, 0), 0, 0, 0, &rows(&upload, pattern_rows), None);
            l.ResourceBarrier(&[moved(twin, dest, written)]);
        }
        fill.close();
        host.execute(&[&fill]);

        // A list in which a shader writes the twin: closing it copies the
        // twin into the stencil plane.
        let list = host.new_list().unwrap();
        assert!(list.twin_use(depth, true, true));
        list.twins_written();
        list.close();
        host.execute(&[&list]);

        // The stencil plane read back from the state the list left it in.
        let state = host_copy(depth).unwrap().state.load(Relaxed);
        let state = D3D12_RESOURCE_STATES(state as i32);
        let back = host.new_list().unwrap();
        // SAFETY: an open list and live resources; a whole subresource.
        unsafe {
            let l = &back.list;
            l.ResourceBarrier(&[moved(host_depth, state, source)]);
            let (to, from) = (rows(&readback, plane), whole(host_depth, 1));
            l.CopyTextureRegion(&to, 0, 0, 0, &from, None);
            l.ResourceBarrier(&[moved(host_depth, source, state)]);
        }
        back.close();
        host.execute(&[&back]);
        let mut mapped = std::ptr::null_mut();
        // SAFETY: the copies finished (execute waits); the buffer is 4096 bytes.
        let read = unsafe {
            readback
                .Map(
                    0,
                    Some(&D3D12_RANGE {
                        Begin: 0,
                        End: 4096,
                    }),
                    Some(&mut mapped),
                )
                .unwrap();
            std::slice::from_raw_parts(mapped.cast::<u8>(), 4096)
        };
        let pitch = plane.Footprint.RowPitch as usize;
        for row in 0..4 {
            let (at, from) = (row * pitch, row * 256);
            assert_eq!(read[at..at + 4], pattern[from..from + 4], "row {row}");
        }
    }

    /// The depth plane of a depth-stencil texture is drawn from the plane's
    /// twin when the list that wrote the twin closes: class numbers are put
    /// into the twin of a texture in the console's 16-bit depth-stencil
    /// format, and draws with the depth test "equal" at the depth the
    /// title's lighting computes for a class (the number times the float
    /// nearest 1/65535) then cover the texels of that class and no other.
    #[cfg(windows)]
    #[test]
    fn a_depth_planes_twin_is_drawn_into_the_plane() {
        use std::sync::atomic::Ordering::Relaxed;
        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY;
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
        use windows::core::s;
        let Some(host) = crate::host::host() else {
            return; // no host GPU here
        };
        let null = std::ptr::null();
        const DEPTH_WRITE: u32 = 0x10;
        let desc = ResourceDesc {
            flags: 6,
            ..texture(4, 4, 118, 1)
        };
        let mut depth = null;
        assert_eq!(
            create_committed(
                null,
                &PROPERTIES,
                0,
                &desc,
                DEPTH_WRITE,
                null.cast(),
                &RESOURCE_IIDS[0],
                &mut depth
            ),
            S_OK
        );
        let host_depth = host_resource(depth).unwrap();
        let Some(plane) = twin_plane_resource(depth) else {
            return; // these twins are turned off
        };
        // SAFETY: live resources.
        let (d, t) = unsafe { (host_depth.GetDesc(), plane.GetDesc()) };
        // R24G8 typeless with depth, R16 typeless with unordered access.
        assert_eq!((d.Format.0, d.Flags.0), (44, 2));
        assert_eq!((t.Format.0, t.Flags.0), (53, 4));

        // Four rows of four class numbers (16 bits each), 256 bytes apart
        // as copies place them. 128 and 129 are the classes whose 24-bit
        // depth lies nearest a half step.
        const CLASSES: [u16; 16] = [
            8, 65, 128, 129, 65, 8, 129, 128, 0, 255, 65, 64, 129, 130, 8, 65,
        ];
        let mut pattern = vec![0u8; 1024];
        for (i, class) in CLASSES.into_iter().enumerate() {
            let at = i / 4 * 256 + i % 4 * 2;
            pattern[at..at + 2].copy_from_slice(&class.to_le_bytes());
        }
        let (upload, data) = host.upload_buffer(1024).unwrap();
        // SAFETY: the buffer's mapping, 1024 bytes.
        unsafe { std::ptr::copy_nonoverlapping(pattern.as_ptr(), data, 1024) };
        let buffer = |kind: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES| {
            let heap = D3D12_HEAP_PROPERTIES {
                Type: kind,
                ..Default::default()
            };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: 1024,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            };
            let mut made: Option<ID3D12Resource> = None;
            // SAFETY: plain creation of a buffer.
            unsafe {
                host.device
                    .CreateCommittedResource(
                        &heap,
                        D3D12_HEAP_FLAG_NONE,
                        &desc,
                        state,
                        None,
                        &mut made,
                    )
                    .unwrap();
            }
            made.unwrap()
        };
        let readback = buffer(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);
        // The colour target the draws cover: 4x4, 8 bits a texel.
        let target = {
            let heap = D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                ..Default::default()
            };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: 4,
                Height: 4,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT(61),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
                ..Default::default()
            };
            let mut made: Option<ID3D12Resource> = None;
            // SAFETY: plain creation of a texture.
            unsafe {
                host.device
                    .CreateCommittedResource(
                        &heap,
                        D3D12_HEAP_FLAG_NONE,
                        &desc,
                        D3D12_RESOURCE_STATE_RENDER_TARGET,
                        None,
                        &mut made,
                    )
                    .unwrap();
            }
            made.unwrap()
        };
        let rows_of = |format: i32| D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
            Offset: 0,
            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                Format: DXGI_FORMAT(format),
                Width: 4,
                Height: 4,
                Depth: 1,
                RowPitch: 256,
            },
        };
        // A texture's one subresource; rows of a buffer.
        let whole = |texture: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        };
        let rows = |buffer: &ID3D12Resource, placed: D3D12_PLACED_SUBRESOURCE_FOOTPRINT| {
            D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: as above.
                pResource: unsafe { std::mem::transmute_copy(buffer) },
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: placed,
                },
            }
        };
        let (written, source, dest, tested, drawn) = (
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_DEPTH_WRITE,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        let moved = crate::host::transition;

        // The class numbers into the twin, where a shader would write them.
        let fill = host.new_list().unwrap();
        // SAFETY: an open list and live resources.
        unsafe {
            let l = &fill.list;
            l.ResourceBarrier(&[moved(plane, written, dest)]);
            l.CopyTextureRegion(&whole(plane), 0, 0, 0, &rows(&upload, rows_of(53)), None);
            l.ResourceBarrier(&[moved(plane, dest, written)]);
        }
        fill.close();
        host.execute(&[&fill]);

        // A list in which a shader writes the twins: closing it draws the
        // depth plane's twin into the plane.
        let list = host.new_list().unwrap();
        assert!(list.twin_use(depth, true, true));
        list.twins_written();
        list.close();
        host.execute(&[&list]);

        // The draws: a triangle over the target at the depth of a class,
        // as the title's lighting places its rectangles.
        const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants = 1, b0)"
cbuffer Drawn : register(b0) { uint number; };
[RootSignature(RS)]
float4 corner(uint i : SV_VertexID) : SV_Position {
    float z = float(number) * asfloat(0x37800080);
    return float4(float(i & 1) * 4.0 - 1.0, float(i >> 1) * 4.0 - 1.0, z, 1.0);
}
float4 lit() : SV_Target { return 1.0; }
"#;
        let vs = crate::host::compile(SOURCE, s!("corner"), s!("vs_5_1")).unwrap();
        let ps = crate::host::compile(SOURCE, s!("lit"), s!("ps_5_1")).unwrap();
        let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE {
            pShaderBytecode: bytes.as_ptr().cast(),
            BytecodeLength: bytes.len(),
        };
        let mut blend = D3D12_BLEND_DESC::default();
        blend.RenderTarget[0].RenderTargetWriteMask = 0xf;
        let mut formats = [DXGI_FORMAT(0); 8];
        formats[0] = DXGI_FORMAT(61);
        // SAFETY: plain creation; the description points at live data.
        let (signature, pipeline) = unsafe {
            let signature: ID3D12RootSignature =
                host.device.CreateRootSignature(0, &vs[..]).unwrap();
            let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&signature),
                VS: code(&vs[..]),
                PS: code(&ps[..]),
                BlendState: blend,
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                // As the title's lighting: test "equal", nothing written.
                DepthStencilState: D3D12_DEPTH_STENCIL_DESC {
                    DepthEnable: true.into(),
                    DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ZERO,
                    DepthFunc: D3D12_COMPARISON_FUNC_EQUAL,
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                RTVFormats: formats,
                DSVFormat: DXGI_FORMAT(45),
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                ..Default::default()
            };
            let pipeline: ID3D12PipelineState =
                host.device.CreateGraphicsPipelineState(&desc).unwrap();
            (signature, pipeline)
        };
        let state = host_copy(depth).unwrap().state.load(Relaxed);
        let state = D3D12_RESOURCE_STATES(state as i32);
        let colour = host.rtv(Some(&target), None);
        let depth_view = host.dsv(
            host_depth,
            Some(&D3D12_DEPTH_STENCIL_VIEW_DESC {
                Format: DXGI_FORMAT(45),
                ViewDimension: D3D12_DSV_DIMENSION_TEXTURE2D,
                ..Default::default()
            }),
        );
        let back = host.new_list().unwrap();
        // SAFETY: an open list and live resources and views.
        unsafe {
            let l = &back.list;
            if state != tested {
                l.ResourceBarrier(&[moved(host_depth, state, tested)]);
            }
            l.ClearRenderTargetView(colour, &[0.0; 4], None);
            l.SetGraphicsRootSignature(&signature);
            l.SetPipelineState(&pipeline);
            l.OMSetRenderTargets(1, Some(&colour), false, Some(&depth_view));
            l.RSSetViewports(&[D3D12_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: 4.0,
                Height: 4.0,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]);
            l.RSSetScissorRects(&[RECT {
                left: 0,
                top: 0,
                right: 4,
                bottom: 4,
            }]);
            l.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY(4));
            // Classes 65 and 129 are drawn; the others are not.
            for class in [65u32, 129] {
                l.SetGraphicsRoot32BitConstant(0, class, 0);
                l.DrawInstanced(3, 1, 0, 0);
            }
            l.ResourceBarrier(&[moved(&target, drawn, source)]);
            let (to, from) = (rows(&readback, rows_of(61)), whole(&target));
            l.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        }
        back.close();
        host.execute(&[&back]);
        let mut mapped = std::ptr::null_mut();
        // SAFETY: the copy finished (execute waits); the buffer is 1024 bytes.
        let read = unsafe {
            readback
                .Map(
                    0,
                    Some(&D3D12_RANGE {
                        Begin: 0,
                        End: 1024,
                    }),
                    Some(&mut mapped),
                )
                .unwrap();
            std::slice::from_raw_parts(mapped.cast::<u8>(), 1024)
        };
        for (i, class) in CLASSES.into_iter().enumerate() {
            let covered = read[i / 4 * 256 + i % 4] != 0;
            let drawn = matches!(class, 65 | 129);
            assert_eq!(covered, drawn, "texel {i}, class {class}");
        }
    }

    #[test]
    fn committed_and_placed_resources_map_at_their_gpu_address() {
        let null = std::ptr::null();
        let mut committed = null;
        let hr = create_committed(
            null,
            &PROPERTIES,
            0,
            &buffer(256),
            0,
            null.cast(),
            &RESOURCE_IIDS[0],
            &mut committed,
        );
        assert_eq!(hr, S_OK);
        let mut data = std::ptr::null_mut();
        assert_eq!(
            slot::<Map>(committed, 0x40)(committed, 0, null.cast(), &mut data),
            S_OK
        );
        assert_eq!(slot::<Address>(committed, 0x58)(committed), data as u64);
        // SAFETY: the buffer is at least 256 zeroed bytes.
        assert_eq!(unsafe { *data.add(255) }, 0);
        assert_eq!(slot::<Release>(committed, 0x10)(committed), 0);

        let heap = heap(4 * KIB_64);
        let place = |offset, desc: &ResourceDesc, out: &mut This| {
            create_placed(
                null,
                heap,
                offset,
                desc,
                0,
                null.cast(),
                &RESOURCE_IIDS[0],
                out,
            )
        };
        let mut placed = null;
        assert_eq!(place(KIB_64, &buffer(KIB_64), &mut placed), S_OK);
        // SAFETY: a heap we made.
        let base = unsafe { (*heap.cast::<Heap>()).memory.ptr.as_ptr() } as u64;
        assert_eq!(slot::<Address>(placed, 0x58)(placed), base + KIB_64);
        let mut other = null;
        assert_eq!(
            place(4 * KIB_64, &buffer(1), &mut other),
            E_INVALIDARG,
            "past the end"
        );
        assert_eq!(
            place(100, &buffer(1), &mut other),
            E_INVALIDARG,
            "misaligned"
        );
        // The resource keeps the heap alive.
        assert_eq!(slot::<Release>(heap, 0x10)(heap), 1);
        assert_eq!(slot::<Release>(placed, 0x10)(placed), 0);
    }

    #[test]
    fn texture_floor_scales_with_vram_budget() {
        const GIB: u64 = 1 << 30;
        assert_eq!(texture_floor_bytes(None), 2 * GIB);
        assert_eq!(texture_floor_bytes(Some(4 * GIB)), GIB);
        assert_eq!(texture_floor_bytes(Some(6 * GIB)), 6 * GIB / 4);
        assert_eq!(texture_floor_bytes(Some(8 * GIB)), 2 * GIB);
        assert_eq!(texture_floor_bytes(Some(12 * GIB)), 2 * GIB);
        assert_eq!(texture_floor_bytes(Some(24 * GIB)), 2 * GIB);
        assert_eq!(texture_floor_bytes(Some(32 * GIB)), 2 * GIB);
    }

    /// The texture queue's line: the budget less 768 MiB or 5 %, never under
    /// 90 % of it.
    #[test]
    fn room_line_follows_the_budget() {
        const MIB: u64 = 1 << 20;
        // 10,600 MB: 768 MiB free (92.8 %), not 1,060 MB.
        assert_eq!(line_for(10_600 * MIB), 9_832 * MIB);
        // 24 GB: 5 % free.
        assert_eq!(line_for(24_000 * MIB), 22_800 * MIB);
        // 6 GB: 90 % (768 MiB would be more than a tenth).
        assert_eq!(line_for(6_000 * MIB), 6_000 * MIB / 100 * 90);
        assert_eq!(line_for(0), 0);
    }

    /// L0 copies come back once use is under the line, not a tenth of the
    /// budget below it: steady play stood between the two for whole sessions.
    #[test]
    fn promotion_room_opens_at_the_line() {
        const MIB: u64 = 1 << 20;
        let budget = 11_013 * MIB;
        let line = line_for(budget);
        // Steady play: above the old gate (line − budget/10), under the line.
        assert_eq!(back_room(line, line - budget / 20), 64 * MIB);
        // At or over the line: nothing.
        assert_eq!(back_room(line, line), 0);
        assert_eq!(back_room(line, line + MIB), 0);
        // Less than the cap left: only what is left.
        assert_eq!(back_room(line, line - 32 * MIB), 32 * MIB);
    }

    /// The room kept for render targets goes once the world's targets are
    /// made and have stopped growing, and comes back when they grow again.
    #[test]
    fn room_for_targets_is_given_up_once_they_settle() {
        const MIB: u64 = 1 << 20;
        let most = 3072 * MIB;
        // Before the world: kept, however long.
        assert_eq!(targets_kept(most, 652 * MIB, 60_000, 20_000), 2420 * MIB);
        // The world's first frames: still growing.
        assert_eq!(targets_kept(most, 2083 * MIB, 5_000, 20_000), 989 * MIB);
        // Settled: nothing kept.
        assert_eq!(targets_kept(most, 2432 * MIB, 20_000, 20_000), 0);
        // `VICTORY_CARD_ROOM_FOR_TARGETS_SETTLE_MS=0`: kept as before.
        assert_eq!(targets_kept(most, 2432 * MIB, 600_000, 0), 640 * MIB);

        // Growth of 64 MiB restarts the clock; less does not.
        assert_eq!(targets_seen(2000 * MIB, 1_000, 2050 * MIB, 9_000), (2000 * MIB, 1_000));
        assert_eq!(targets_seen(2000 * MIB, 1_000, 2064 * MIB, 9_000), (2064 * MIB, 9_000));
        // A fall lowers the record without restarting it, so growing back
        // counts as growth.
        let (last, since) = targets_seen(2400 * MIB, 1_000, 1000 * MIB, 9_000);
        assert_eq!((last, since), (1000 * MIB, 1_000));
        assert_eq!(targets_seen(last, since, 2400 * MIB, 30_000), (2400 * MIB, 30_000));

        // Series S (1,536 MB): its targets settle at 1,325 MB and the room is
        // given up; with 3,072 it was kept for good.
        assert_eq!(targets_kept(1536 * MIB, 1325 * MIB, 20_000, 20_000), 0);
        assert_eq!(targets_kept(most, 1325 * MIB, 600_000, 20_000), 1747 * MIB);
    }

    /// A placed texture viewed from a later level has a host copy of that
    /// and the smaller levels; a view from an earlier one gets another.
    #[cfg(windows)]
    #[test]
    fn a_placed_texture_is_kept_from_the_level_viewed() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
        if crate::host::host().is_none() || !held_only() {
            return;
        }
        // 256x256 BC7, nine levels, 4 KiB blocks.
        let desc = [3u32, 0, 0, 0, 256, 0, 256, 0x9_0001, 98, 1, 0, 0x105, 0, 0];
        let whole = placed_bytes(&desc).unwrap();
        let part = placed_bytes_from(&desc, 2).unwrap();
        assert!(part * 8 < whole, "{part} of {whole}");
        assert_eq!(placed_bytes_from(&desc, 0), Some(whole));
        // SAFETY: memory of our own that stays.
        let at = unsafe { VirtualAlloc(std::ptr::null(), whole as usize, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
        let texture = texture_at(at as u64, &desc).unwrap();
        want_level(texture, 2);
        let copy = host_copy(texture).unwrap();
        // SAFETY: a live texture.
        let d = unsafe { copy.texture.GetDesc() };
        assert_eq!((copy.base, d.Width, d.Height, d.MipLevels), (2, 64, 64, 7));
        want_level(texture, 5);
        assert_eq!(host_copy(texture).unwrap().serial, copy.serial);
        want_level(texture, 0);
        let more = host_copy(texture).unwrap();
        // SAFETY: as above.
        let d = unsafe { more.texture.GetDesc() };
        assert_eq!((more.base, d.Width, d.MipLevels), (0, 256, 9));
        assert!(more.serial != copy.serial && more.grown.load(std::sync::atomic::Ordering::Relaxed));
    }
    // The cache owns its guest reference for the run. Tests that tear down
    // a heap must evict its views before releasing that reference.
    #[cfg(windows)]
    fn release_cached_view(view: This) {
        // SAFETY: the fixture has finished borrowing this view.
        let taken = unsafe {
            wombatvi_texreg_placed_take_v1(crate::texture::registry::handle(), view.cast_mut().cast())
        };
        assert_eq!(taken, 1);
        assert_eq!(slot::<Release>(view, 0x10)(view), 0);
    }
}
