//! RENDERING.CORRECTNESS / TEXTURE.NUKE P0.4: one texture's bytes, stage by
//! stage. A thin shim over the native recorder in `wombatvi_diag.dll`
//! (`native/diag_trigger/texture_trace.{h,cpp}`), linked only in diagnostics
//! builds; elsewhere every call here does nothing.
//!
//! `VICTORY_TEXTURE_TRACE=0x<address>[,0x<address>…]` names placed textures
//! by the title address their memory starts at, as a capture's ops file
//! lists them; files go to `VICTORY_TEXTURE_TRACE_DIR`, else
//! `VICTORY_CAPTURE` (at most 512 byte files and 2 GiB per run). Pass them
//! with the launcher's `-More` (it clears inherited VICTORY_* variables).
//! The recorder writes `trace-manifest.tsv` and `trace-<address>-….bin`
//! there; `wombatvi_texture_trace_report.exe <folder> 0x<address>` finds the
//! first stage whose bytes differ. Stages:
//!
//! - `decoded`: what a DirectStorage request decoded into the texture's
//!   memory, and what title memory holds there right after.
//! - `notified`: each notice of a write into the texture's memory.
//! - `staged`: the texture's whole memory as read for an upload.
//! - `detiled`: each subresource as it went into the staging buffer, and
//!   whether the reference walk gives the same bytes.
//! - `view`: the title's placed views of it, as mirrored.

#[cfg(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64"))]
mod native {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

    #[link(name = "wombatvi_diag", kind = "raw-dylib")]
    unsafe extern "C" {
        fn wtt_active_v1() -> i32;
        fn wtt_is_traced_v1(at: u64) -> i32;
        fn wtt_hits_v1(at: u64, len: u64, texture: *mut u64, lo: *mut u64, hi: *mut u64, capacity: u32) -> u32;
        fn wtt_fnv1a64_v1(bytes: *const u8, len: u64) -> u64;
        fn wtt_faulted_v1(at: u64);
        fn wtt_notified_v1(at: u64, len: u64, who: *const u8, who_len: u32);
        fn wtt_decoded_v1(
            texture: u64, offset: u64, bytes: *const u8, len: u64, now: *const u8, source: u64, bc: u32,
            how: *const u8, how_len: u32,
        );
        fn wtt_staged_v1(at: u64, tiled: *const u8, len: u64, format: i32);
        fn wtt_detiled_v1(
            at: u64, mip: u32, slice: u32, linear: *const u8, len: u64, reference: *const u8, reference_len: u64,
            pitch: u64, width: u32, height: u32, format: i32, path: *const u8, path_len: u32,
        );
        fn wtt_view_v1(at: u64, resource: *const u32, resource_words: u32, view: *const u32, view_words: u32, made: i32);
        fn wtt_status_v1(out: *mut u64);
        fn wtt_describe_v1(out: *mut u8, capacity: u32) -> u32;
    }

    /// Whether any texture is traced; logs the controls once.
    pub(super) fn active() -> bool {
        static ON: OnceLock<bool> = OnceLock::new();
        *ON.get_or_init(|| {
            // SAFETY: no arguments.
            let on = unsafe { wtt_active_v1() } != 0;
            if on {
                let mut text = [0u8; 512];
                // SAFETY: the buffer is writable for its length.
                let n = unsafe { wtt_describe_v1(text.as_mut_ptr(), text.len() as u32) } as usize;
                tracing::info!(
                    controls = %String::from_utf8_lossy(&text[..n]),
                    "texture trace: on (VICTORY_TEXTURE_TRACE); manifest trace-manifest.tsv in the folder"
                );
            }
            on
        })
    }

    pub(super) fn is_traced(at: u64) -> bool {
        // SAFETY: plain value.
        active() && unsafe { wtt_is_traced_v1(at) } != 0
    }

    /// The traced textures `[at, at + len)` overlaps: (texture, lo, hi).
    pub(super) fn hits(at: u64, len: u64) -> Vec<(u64, u64, u64)> {
        if !active() {
            return Vec::new();
        }
        let (mut t, mut lo, mut hi) = ([0u64; 16], [0u64; 16], [0u64; 16]);
        // SAFETY: three writable arrays of the capacity passed.
        let n = unsafe { wtt_hits_v1(at, len, t.as_mut_ptr(), lo.as_mut_ptr(), hi.as_mut_ptr(), 16) } as usize;
        (0..n.min(16)).map(|i| (t[i], lo[i], hi[i])).collect()
    }

    pub(super) fn fnv(bytes: &[u8]) -> u64 {
        // SAFETY: the slice covers the length passed.
        unsafe { wtt_fnv1a64_v1(bytes.as_ptr(), bytes.len() as u64) }
    }

    pub(super) fn faulted(at: u64) {
        // SAFETY: lock-free, allocation-free on the native side.
        unsafe { wtt_faulted_v1(at) }
    }

    pub(super) fn notified(at: u64, len: u64, who: &str) {
        // SAFETY: the string covers the length passed.
        unsafe { wtt_notified_v1(at, len, who.as_ptr(), who.len() as u32) }
    }

    pub(super) fn decoded(texture: u64, offset: u64, bytes: &[u8], now: &[u8], source: u64, bc: u8, how: &str) {
        debug_assert_eq!(bytes.len(), now.len());
        // SAFETY: both slices cover `bytes.len()`; the string its length.
        unsafe {
            wtt_decoded_v1(
                texture, offset, bytes.as_ptr(), bytes.len() as u64, now.as_ptr(), source, u32::from(bc), how.as_ptr(),
                how.len() as u32,
            )
        }
    }

    pub(super) fn staged(at: u64, tiled: &[u8], format: i32) {
        // SAFETY: the slice covers the length passed.
        unsafe { wtt_staged_v1(at, tiled.as_ptr(), tiled.len() as u64, format) };
        report(at, "staged", tiled.len());
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn detiled(
        at: u64, mip: u32, slice: u32, linear: &[u8], reference: Option<&[u8]>, pitch: usize, width: u32, height: u32,
        format: i32, path: &str,
    ) {
        let (r, r_len) = reference.map_or((std::ptr::null(), 0), |r| (r.as_ptr(), r.len() as u64));
        // SAFETY: each slice or string covers the length passed with it; null means none.
        unsafe {
            wtt_detiled_v1(
                at, mip, slice, linear.as_ptr(), linear.len() as u64, r, r_len, pitch as u64, width, height, format,
                path.as_ptr(), path.len() as u32,
            )
        };
        report(at, "detiled", linear.len());
    }

    pub(super) fn view(at: u64, resource: &[u32], desc: &[u32], made: bool) {
        // SAFETY: both slices cover the word counts passed.
        unsafe {
            wtt_view_v1(at, resource.as_ptr(), resource.len() as u32, desc.as_ptr(), desc.len() as u32, i32::from(made))
        }
    }

    /// A log line per recorded upload stage (the evidence that the trace
    /// ran), and one warning when a bound or a write first fails.
    fn report(at: u64, stage: &str, bytes: usize) {
        static WARNED: AtomicBool = AtomicBool::new(false);
        let mut s = [0u64; 5];
        // SAFETY: five writable counters.
        unsafe { wtt_status_v1(s.as_mut_ptr()) };
        tracing::info!(
            texture = format_args!("{at:#x}"),
            stage,
            bytes,
            events = s[0],
            files = s[1],
            file_bytes = s[2],
            dropped = s[3],
            failed = s[4],
            "texture trace: recorded"
        );
        if (s[3] != 0 || s[4] != 0) && !WARNED.swap(true, Relaxed) {
            tracing::warn!(dropped = s[3], failed = s[4], "texture trace: a bound was reached or a write failed; later bytes are missing");
        }
    }
}

/// The FNV-1a 64 of `bytes`, computed natively; 0 in builds without the
/// recorder (where nothing asks: [`overlaps`] is always false there).
pub fn fnv(bytes: &[u8]) -> u64 {
    #[cfg(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64"))]
    {
        native::fnv(bytes)
    }
    #[cfg(not(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64")))]
    {
        let _ = bytes;
        0
    }
}

/// Whether any texture is traced (cheap; false in other builds).
pub fn active() -> bool {
    #[cfg(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64"))]
    {
        native::active()
    }
    #[cfg(not(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64")))]
    {
        false
    }
}

/// Whether a request destination overlaps a traced texture.
pub fn overlaps(at: u64, len: u64) -> bool {
    #[cfg(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64"))]
    {
        !native::hits(at, len).is_empty()
    }
    #[cfg(not(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64")))]
    {
        let _ = (at, len);
        false
    }
}

/// A DirectStorage request decoded `output` (BCn `bc`, 0: none) and it went
/// into title memory at `title_at` (one of the addresses showing its pages),
/// from packed bytes whose FNV-1a 64 is `source`; `how` names the decoder.
pub fn decoded(title_at: u64, output: &[u8], source: u64, bc: u8, how: &str) {
    #[cfg(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64"))]
    for (texture, lo, hi) in native::hits(title_at, output.len() as u64) {
        let part = &output[(lo - title_at) as usize..(hi - title_at) as usize];
        // What title memory holds there right after (pages not there: zeros).
        let mut now = vec![0u8; part.len()];
        crate::host::copy_mapped(now.as_mut_ptr(), lo as *const u8, part.len(), false);
        native::decoded(texture, lo - texture, part, &now, source, bc, how);
    }
    #[cfg(not(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64")))]
    let _ = (title_at, output, source, bc, how);
}

/// The GPU side was told of a write into title memory `[at, at + len)`.
pub(crate) fn notified(at: usize, len: usize, who: &str) {
    #[cfg(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64"))]
    if native::active() {
        native::notified(at as u64, len as u64, who);
    }
    #[cfg(not(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64")))]
    let _ = (at, len, who);
}

/// A title CPU write at `at` faulted on a guard (from the fault handler: the
/// native side takes no lock, allocates nothing and does no I/O).
pub(crate) fn faulted(at: usize) {
    #[cfg(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64"))]
    native::faulted(at as u64);
    #[cfg(not(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64")))]
    let _ = at;
}

/// An upload read the texture's whole memory at `at` as `tiled`.
#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
pub(crate) fn staged(at: u64, tiled: &[u8], format: i32) {
    #[cfg(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64"))]
    if native::is_traced(at) {
        native::staged(at, tiled, format);
    }
    #[cfg(not(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64")))]
    let _ = (at, tiled, format);
}

/// Whether the texture whose memory starts at `at` is traced.
#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
pub(crate) fn is_traced(at: u64) -> bool {
    #[cfg(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64"))]
    {
        native::is_traced(at)
    }
    #[cfg(not(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64")))]
    {
        let _ = at;
        false
    }
}

/// Subresource (`mip`, `slice`) of the traced texture at `at`, as staged
/// (`linear`, rows `pitch` bytes apart, `width`×`height` texels of DXGI
/// `format`), and the reference walk's bytes for it (`reference`: None if
/// the reference made it, or could not).
#[allow(clippy::too_many_arguments)]
#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
pub(crate) fn detiled(
    at: u64,
    mip: u32,
    slice: u32,
    linear: &[u8],
    reference: Option<&[u8]>,
    pitch: usize,
    width: u32,
    height: u32,
    format: i32,
    path: &str,
) {
    #[cfg(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64"))]
    if native::is_traced(at) {
        native::detiled(at, mip, slice, linear, reference, pitch, width, height, format, path);
    }
    #[cfg(not(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64")))]
    let _ = (at, mip, slice, linear, reference, pitch, width, height, format, path);
}

/// The title's placed view of the traced texture at `at`, mirrored: its
/// resource and view words (each distinct one recorded once, natively).
#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
pub(crate) fn view(at: u64, resource: &[u32], desc: &[u32], made: bool) {
    #[cfg(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64"))]
    if native::is_traced(at) {
        native::view(at, resource, desc, made);
    }
    #[cfg(not(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64")))]
    let _ = (at, resource, desc, made);
}
