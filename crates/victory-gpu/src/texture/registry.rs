//! RT.A1/A2: bindings to the native texture ownership registry
//! (`native/texture_registry`, in `wombatvi_descriptor_live.dll`): which
//! textures hold contents only the host GPU wrote, where they lie in title
//! memory, and which of overlapping ones is authoritative (the newest write).
//! Ids are title resource addresses, forgotten in `Drop for Resource`.
//! RT.A3: per target its guest layout, and copy plans for views placed in
//! a target's memory (identity, or the Fortran layout engine), executed by
//! the native C++ copy executor (`native/texture_alias`).

/// Rendered to, depth or unordered access (the host's contents only).
pub(crate) const TARGET: u32 = 1;
/// A host copy or resolve wrote it.
pub(crate) const HOST_WRITTEN: u32 = 2;

/// What alias matching compares (`wtr_shape`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shape {
    pub(crate) width: u64,
    pub(crate) dimension: u32,
    pub(crate) height: u32,
    pub(crate) layers: u32,
    pub(crate) levels: u32,
    pub(crate) format: u32,
    pub(crate) samples: u32,
    pub(crate) flags: u32,
    /// Bytes per element * 16 + texels per element (0: unknown).
    pub(crate) element: u32,
    /// The format is its own render-target format.
    pub(crate) canonical: u32,
    reserved: u32,
}

/// A registered range holding an address (`wtr_hit`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Hit {
    pub(crate) id: u64,
    pub(crate) start: u64,
    pub(crate) bytes: u64,
    pub(crate) epoch: u64,
    pub(crate) shape: Shape,
}

/// A guest texture plane for the layout engine (`wtl_desc`,
/// native/texture_layout): `victory_formats::texture::Desc` in C.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WtlDesc {
    pub(crate) dimension: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) depth: u32,
    pub(crate) mips: u32,
    pub(crate) element_bytes: u32,
    pub(crate) texel_block: u32,
    pub(crate) samples: u32,
    pub(crate) swizzle: u32,
    pub(crate) reserved: u32,
}

impl WtlDesc {
    pub(crate) fn of(d: &victory_formats::texture::Desc) -> Self {
        use victory_formats::texture::Dimension;
        Self {
            dimension: match d.dimension {
                Dimension::Tex1d => 1,
                Dimension::Tex2d => 2,
                Dimension::Tex3d => 3,
            },
            width: d.width,
            height: d.height,
            depth: d.depth,
            mips: d.mips,
            element_bytes: d.element_bytes,
            texel_block: d.block,
            samples: d.samples,
            swizzle: d.swizzle.0,
            reserved: 0,
        }
    }
}

/// One view subresource of a plan (`wtl_copy`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WtlCopy {
    pub(crate) view_subresource: u32,
    /// -1: none.
    pub(crate) target_subresource: i32,
    pub(crate) status: u32,
    pub(crate) reserved: u32,
}

/// A bit-exact source subresource.
#[cfg(test)]
pub(crate) const MATCHED: u32 = 1;
/// Outside every target: title memory holds it.
#[cfg(test)]
pub(crate) const OUTSIDE: u32 = 2;
/// Over a target's bytes without an exact source.
pub(crate) const CONFLICT: u32 = 3;
/// Not planned (partial 3D views).
pub(crate) const SUB_UNSUPPORTED: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct RawPlan {
    target: u64,
    target_start: u64,
    matched: i32,
    count: i32,
    engine: u32,
    reserved: u32,
}

/// The Fortran layout engine planned it (`WTR_PLAN_LAYOUT`; 1,
/// `WTR_PLAN_IDENTITY`, is a target like the view at its start).
pub(crate) const PLAN_LAYOUT: u32 = 2;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CopyResult {
    pub(crate) bytes: u64,
    pub(crate) copies: i32,
    pub(crate) rejected: i32,
}

const _: () = assert!(
    std::mem::size_of::<Shape>() == 48
        && std::mem::size_of::<Hit>() == 80
        && std::mem::size_of::<WtlDesc>() == 40
        && std::mem::size_of::<WtlCopy>() == 16
        && std::mem::size_of::<RawPlan>() == 32
        && std::mem::size_of::<CopyResult>() == 16
);

#[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
unsafe extern "C" {
    fn wombatvi_texreg_create_v1() -> *mut std::ffi::c_void;
    fn wombatvi_texreg_mark_v1(r: *mut std::ffi::c_void, id: u64, start: u64, bytes: u64, flags: u32, shape: *const Shape) -> i32;
    fn wombatvi_texreg_wrote_v1(r: *mut std::ffi::c_void, id: u64) -> u64;
    fn wombatvi_texreg_flags_v1(r: *mut std::ffi::c_void, id: u64) -> u32;
    fn wombatvi_texreg_epoch_v1(r: *mut std::ffi::c_void, id: u64) -> u64;
    fn wombatvi_texreg_forget_v1(r: *mut std::ffi::c_void, id: u64);
    fn wombatvi_texreg_containing_v1(r: *mut std::ffi::c_void, address: u64, mask: u32, strict: u32, hit: *mut Hit) -> i32;
    fn wombatvi_texreg_describe_v1(r: *mut std::ffi::c_void, id: u64, guest: *const WtlDesc) -> i32;
    #[allow(clippy::too_many_arguments)]
    fn wombatvi_texreg_plan_v1(
        r: *mut std::ffi::c_void,
        start: u64,
        view: *const Shape,
        guest: *const WtlDesc,
        whole: u32,
        partial: u32,
        out: *mut WtlCopy,
        capacity: i32,
        plan: *mut RawPlan,
    ) -> i32;
    fn wombatvi_texreg_plan_stats_v1(r: *mut std::ffi::c_void, out: *mut [u64; 4]);
    fn wombatvi_wtl_available_v1() -> i32;
    #[allow(clippy::too_many_arguments)]
    fn wombatvi_alias_copy_v1(
        device: *mut std::ffi::c_void,
        list: *mut std::ffi::c_void,
        target: *mut std::ffi::c_void,
        view: *mut std::ffi::c_void,
        buffer: *mut std::ffi::c_void,
        buffer_bytes: u64,
        entries: *const WtlCopy,
        count: i32,
        result: *mut CopyResult,
    ) -> i32;
}

impl Shape {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(dimension: u32, width: u64, height: u32, layers: u32, levels: u32, format: u32, samples: u32, flags: u32, element: u32, canonical: bool) -> Self {
        Self { width, dimension, height, layers, levels, format, samples, flags, element, canonical: u32::from(canonical), reserved: 0 }
    }
}

/// The process's registry (made on first use, kept for the process).
fn handle() -> *mut std::ffi::c_void {
    static HANDLE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    // SAFETY: no arguments; a null result makes every call below a no-op.
    *HANDLE.get_or_init(|| unsafe { wombatvi_texreg_create_v1() } as usize) as *mut std::ffi::c_void
}

/// Adds `flags` to texture `id`; `bytes > 0` places it at `start`.
pub(crate) fn mark(id: usize, start: u64, bytes: u64, flags: u32, shape: Option<&Shape>) {
    let shape = shape.map_or(std::ptr::null(), std::ptr::from_ref);
    // SAFETY: plain values and a borrowed shape the call copies.
    let rc = unsafe { wombatvi_texreg_mark_v1(handle(), id as u64, start, bytes, flags, shape) };
    if rc != 0 {
        tracing::error!(rc, id = format_args!("{id:#x}"), "texture registry: mark refused");
    }
}

/// A host write into `id` was recorded now: its new epoch (0: unknown id).
pub(crate) fn wrote(id: usize) -> u64 {
    // SAFETY: plain values.
    unsafe { wombatvi_texreg_wrote_v1(handle(), id as u64) }
}

pub(crate) fn flags(id: usize) -> u32 {
    // SAFETY: plain values.
    unsafe { wombatvi_texreg_flags_v1(handle(), id as u64) }
}

pub(crate) fn epoch(id: usize) -> u64 {
    // SAFETY: plain values.
    unsafe { wombatvi_texreg_epoch_v1(handle(), id as u64) }
}

/// The resource is released.
pub(crate) fn forget(id: usize) {
    // SAFETY: plain values.
    unsafe { wombatvi_texreg_forget_v1(handle(), id as u64) }
}

/// RT.A3: keeps the guest layout of target `id`'s first plane for plans
/// (laid out by the Fortran engine; refused or unavailable: no layout).
pub(crate) fn describe(id: usize, guest: &WtlDesc) {
    // SAFETY: a borrowed description the call copies.
    unsafe { wombatvi_texreg_describe_v1(handle(), id as u64, guest) };
}

/// What a view placed at `start` reads of the texture the host writes there
/// ([`plan`]).
pub(crate) enum Plan {
    /// Entries `out[..count]` against target `target`, `matched` of them
    /// with an exact source; `engine` [`PLAN_IDENTITY`] or [`PLAN_LAYOUT`].
    Found { target: usize, count: usize, matched: usize, engine: u32 },
    /// A target holds `start` but nothing plans the view (no guest layout,
    /// partial plans off, engine refused or unavailable, too many parts).
    Unplanned,
    None,
}

/// RT.A3: the copy plan of a view of shape `view` (guest layout `guest`)
/// placed at `start` (native/texture_registry `plan_v1`).
pub(crate) fn plan(start: u64, view: &Shape, guest: Option<&WtlDesc>, whole: bool, partial: bool, out: &mut [WtlCopy]) -> Plan {
    let mut raw = RawPlan::default();
    let guest = guest.map_or(std::ptr::null(), std::ptr::from_ref);
    let capacity = i32::try_from(out.len()).unwrap_or(i32::MAX);
    // SAFETY: borrowed inputs; `out` holds `capacity` entries.
    let rc = unsafe {
        wombatvi_texreg_plan_v1(handle(), start, view, guest, u32::from(whole), u32::from(partial), out.as_mut_ptr(), capacity, &mut raw)
    };
    match rc {
        1 => Plan::Found {
            target: raw.target as usize,
            count: raw.count.max(0) as usize,
            matched: raw.matched.max(0) as usize,
            engine: raw.engine,
        },
        0 => Plan::Unplanned,
        _ => Plan::None,
    }
}

/// Plans made: identity, by the layout engine, layout-engine entries
/// matched, targets found without a plan.
pub(crate) fn plan_stats() -> [u64; 4] {
    let mut out = [0; 4];
    // SAFETY: an out array of ours.
    unsafe { wombatvi_texreg_plan_stats_v1(handle(), &mut out) };
    out
}

/// Whether the DLL holds the Fortran layout engine (WOMBATVI_FORTRAN_LAYOUT).
pub(crate) fn layout_engine() -> bool {
    // SAFETY: no arguments.
    unsafe { wombatvi_wtl_available_v1() == 1 }
}

/// RT.A3.C: measures (`list` None) or records the copies of a plan's
/// MATCHED entries (native/texture_alias). The caller has `target` in
/// COPY_SOURCE and `view` in COPY_DEST, `buffer` in COMMON, and keeps it until
/// the list ran.
pub(crate) fn alias_copy(
    device: &windows::Win32::Graphics::Direct3D12::ID3D12Device,
    list: Option<&windows::Win32::Graphics::Direct3D12::ID3D12GraphicsCommandList>,
    target: &windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    view: &windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    buffer: Option<(&windows::Win32::Graphics::Direct3D12::ID3D12Resource, u64)>,
    entries: &[WtlCopy],
) -> Option<CopyResult> {
    use windows::core::Interface;
    let mut result = CopyResult::default();
    let (buffer, bytes) = buffer.map_or((std::ptr::null_mut(), 0), |(b, n)| (b.as_raw(), n));
    // SAFETY: borrowed live COM objects (not released by the callee) and a
    // slice of ours; an open list when one is given.
    let rc = unsafe {
        wombatvi_alias_copy_v1(
            device.as_raw(),
            list.map_or(std::ptr::null_mut(), Interface::as_raw),
            target.as_raw(),
            view.as_raw(),
            buffer,
            bytes,
            entries.as_ptr(),
            i32::try_from(entries.len()).ok()?,
            &mut result,
        )
    };
    (rc == 0).then_some(result)
}

/// The newest-epoch texture with any of `mask` whose range holds `address`
/// (`strict`: one that starts before it).
pub(crate) fn containing(address: u64, mask: u32, strict: bool) -> Option<Hit> {
    let mut hit = Hit::default();
    // SAFETY: an out value of ours.
    (unsafe { wombatvi_texreg_containing_v1(handle(), address, mask, u32::from(strict), &mut hit) } == 1).then_some(hit)
}
