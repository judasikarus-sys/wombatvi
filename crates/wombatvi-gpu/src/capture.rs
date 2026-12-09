//! Presented frames written to PNG files, to see what reaches the screen:
//! with `VICTORY_CAPTURE=<folder>`, every frame whose number is a power of
//! two (the frames the log reports) is saved as `frame-<n>.png`, at half
//! size. Only in builds with diagnostics.

use std::path::PathBuf;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// The folder frames go to, if capturing.
pub(crate) fn folder() -> Option<&'static PathBuf> {
    static FOLDER: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    FOLDER
        .get_or_init(|| std::env::var_os("VICTORY_CAPTURE").map(PathBuf::from))
        .as_ref()
}

/// Frames listed in `VICTORY_CAPTURE_FRAMES` (comma-separated): saved
/// too, and their draws traced at debug level.
pub(crate) fn listed(n: u64) -> bool {
    if once_on() {
        let first = FIRST_CAPTURE_FRAME.load(std::sync::atomic::Ordering::Acquire);
        return first != 0 && n == first;
    }
    static LIST: std::sync::OnceLock<Vec<u64>> = std::sync::OnceLock::new();
    let named = LIST
        .get_or_init(|| {
            let list = std::env::var("VICTORY_CAPTURE_FRAMES").unwrap_or_default();
            list.split(',')
                .filter_map(|f| f.trim().parse().ok())
                .collect()
        })
        .contains(&n);
    // `VICTORY_CAPTURE_WORLD`: also the 2nd and the 6th frame after the first
    // one that ran 500 draws or more (a title's first 3D frames: their
    // numbers depend on how long the menus were shown), and the 30th and
    // the 80th (the title opens with a cutscene made in the
    // engine: later shots of it, in case the first is dark by design).
    //
    // `VICTORY_CAPTURE_WORLD_ALSO` (comma-separated): more frames counted
    // from that first one (the title's blue patches show from
    // about the 118th frame on, when the window's model has arrived and
    // the reflections hold values: none of the four above has them).
    static ALSO: std::sync::OnceLock<Vec<u64>> = std::sync::OnceLock::new();
    let also = ALSO.get_or_init(|| {
        let list = std::env::var("VICTORY_CAPTURE_WORLD_ALSO").unwrap_or_default();
        list.split(',')
            .filter_map(|f| f.trim().parse().ok())
            .collect()
    });
    let first = WORLD.load(std::sync::atomic::Ordering::Relaxed);
    let after = n.wrapping_sub(first);
    named || native::listed(n) || first != u64::MAX && ([2, 6, 30, 80].contains(&after) || also.contains(&after))
}

static FIRST_CAPTURE_FRAME: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn once_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("VICTORY_CAPTURE_ONCE"))
}

/// PHONE.P0: the native rendering diagnostics DLL (`native/diag_trigger`,
/// `wombatvi_diag.dll`): the frame clock the log is stamped with, capture
/// windows by frame range or key (`VICTORY_DIAG_FRAMES`, `VICTORY_DIAG_KEY`,
/// `VICTORY_DIAG_WINDOW`; see `diag_trigger.h`), and the null-slot
/// substitution sink. Linked only in diagnostics builds; elsewhere these do
/// nothing.
#[cfg(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64"))]
pub(crate) mod native {
    #[link(name = "wombatvi_diag", kind = "raw-dylib")]
    unsafe extern "C" {
        fn wdg_presented_v1(presented: u64) -> u64;
        fn wdg_listed_v1(frame: u64) -> i32;
        fn wdg_null_v1(index: u32, reason: u32, kind: u32);
        fn wdg_report_v1(out: *mut u8, capacity: u32) -> u32;
        fn wdg_placed_v1(id: u64, start: u64, bytes: u64);
        fn wdg_placed_gone_v1(id: u64);
        fn wdg_landed_v1(at: u64, len: u64);
    }

    /// Why a slot holds a null view (`diag_trigger.h`'s `WDG_NULL_*`).
    pub(crate) const UNMADE: u32 = 1;
    pub(crate) const MAKE_FAILED: u32 = 2;
    pub(crate) const WAITING: u32 = 3;
    pub(crate) const MIRROR_FAILED: u32 = 4;
    pub(crate) const NEUTRAL: u32 = 5;
    pub(crate) const HIGH: u32 = 6;

    /// A texture the title placed at `[start, start + bytes)` and fills
    /// from that memory (SHADOW.ALIAS evidence).
    pub(crate) fn placed(id: usize, start: u64, bytes: u64) {
        // SAFETY: plain values.
        unsafe { wdg_placed_v1(id as u64, start, bytes) }
    }

    /// Resource `id` was released.
    pub(crate) fn placed_gone(id: usize) {
        // SAFETY: a plain value.
        unsafe { wdg_placed_gone_v1(id as u64) }
    }

    /// What shaders wrote goes into title memory at `[at, at + len)`.
    pub(crate) fn landed(at: usize, len: usize) {
        // SAFETY: plain values.
        unsafe { wdg_landed_v1(at as u64, len as u64) }
    }

    /// The present that made the count `presented`; the first frame of a
    /// capture window this armed, if it armed one.
    pub(crate) fn presented(presented: u64) -> Option<u64> {
        // SAFETY: plain values; the DLL serializes its state.
        let first = unsafe { wdg_presented_v1(presented) };
        (first != 0).then_some(first)
    }

    /// Whether frame `n` is in a native capture window.
    pub(crate) fn listed(n: u64) -> bool {
        // SAFETY: a plain value.
        unsafe { wdg_listed_v1(n) != 0 }
    }

    /// A null view put in view slot `index` of a host heap for `view`.
    pub(crate) fn null(index: u32, reason: u32, view: &crate::descriptor::View) {
        use crate::descriptor::View;
        let kind = match view {
            View::Shader(..) => 1,
            View::Placed(false, ..) => 2,
            View::Placed(true, ..) => 3,
            View::Unordered(..) => 4,
            View::Constant(..) => 5,
            _ => 0,
        };
        // SAFETY: plain values.
        unsafe { wdg_null_v1(index, reason, kind) }
    }

    /// What the DLL noted since the last report, as log lines.
    pub(crate) fn report() -> Vec<String> {
        let mut out = vec![0u8; 1 << 20];
        // SAFETY: a buffer of that capacity.
        let n = unsafe { wdg_report_v1(out.as_mut_ptr(), out.len() as u32) } as usize;
        out.truncate(n.min(out.len()));
        String::from_utf8_lossy(&out).lines().map(str::to_owned).collect()
    }
}

/// Without the diagnostics DLL: nothing is captured or noted.
#[cfg(not(all(feature = "diagnostics", target_env = "msvc", target_arch = "x86_64")))]
#[allow(dead_code)]
pub(crate) mod native {
    pub(crate) const UNMADE: u32 = 1;
    pub(crate) const MAKE_FAILED: u32 = 2;
    pub(crate) const WAITING: u32 = 3;
    pub(crate) const MIRROR_FAILED: u32 = 4;
    pub(crate) const NEUTRAL: u32 = 5;
    pub(crate) const HIGH: u32 = 6;
    pub(crate) fn placed(_: usize, _: u64, _: u64) {}
    pub(crate) fn placed_gone(_: usize) {}
    pub(crate) fn landed(_: usize, _: usize) {}
    pub(crate) fn presented(_: u64) -> Option<u64> {
        None
    }
    pub(crate) fn listed(_: u64) -> bool {
        false
    }
    pub(crate) fn null(_: u32, _: u32, _: &crate::descriptor::View) {}
    pub(crate) fn report() -> Vec<String> {
        Vec::new()
    }
}

/// With a capture folder, for the frames [`listed`]: `what` is added to
/// the frame's `frame-<n>-ops.txt`, one line per draw, dispatch, copy or
/// drop in the order recorded (the title records on several threads, so
/// lines of different lists interleave; each names its list). The file
/// says which pass writes which target, to find the pass whose output
/// stays empty.
#[cfg(feature = "diagnostics")]
pub(crate) fn op(list: usize, what: impl FnOnce() -> String) {
    use std::io::Write;
    let frame = crate::queue::presented() + 1;
    if !listed(frame) {
        // Before the world: the last lines are kept, and written out when
        // it starts (`before-world-ops.txt`): what the title drew just
        // before (the title shows a title card there, whose text
        // did not show).
        if world_on() && WORLD.load(std::sync::atomic::Ordering::Relaxed) == u64::MAX {
            // At most 300 lines of a frame: the world's first frame alone
            // (thousands of operations, recorded before it is known to be
            // the world's) pushed everything before it out.
            static IN_FRAME: std::sync::Mutex<(u64, u32)> = std::sync::Mutex::new((0, 0));
            {
                let mut in_frame = IN_FRAME.lock().unwrap_or_else(|e| e.into_inner());
                if in_frame.0 != frame {
                    *in_frame = (frame, 0);
                }
                in_frame.1 += 1;
                if in_frame.1 > 300 {
                    return;
                }
            }
            let what = what();
            let mut ring = RING.lock().unwrap_or_else(|e| e.into_inner());
            if ring.len() >= RING_LINES {
                ring.pop_front();
            }
            ring.push_back(format!("frame {frame} list {list:#x} {what}"));
        }
        return;
    }
    let Some(folder) = folder() else {
        return;
    };
    static FILE: std::sync::Mutex<Option<(u64, u64, std::fs::File)>> = std::sync::Mutex::new(None);
    let what = what();
    let mut file = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if file.as_ref().is_none_or(|f| f.0 != frame) {
        let path = folder.join(format!("frame-{frame}-ops.txt"));
        let made = match std::fs::File::create(&path) {
            Ok(made) => made,
            Err(e) => {
                note_file(&path, Err(e.to_string()));
                return;
            }
        };
        note_file(&path, Ok(()));
        *file = Some((frame, 0, made));
    }
    if let Some((_, n, f)) = file.as_mut() {
        *n += 1;
        if !once_on() || *n <= 16_384 {
            let what = if once_on() { {
    let mut end = what.len().min(4096);
    while !what.is_char_boundary(end) {
        end -= 1;
    }
    &what[..end]
} } else { &what };
            let _ = writeln!(f, "{n} list {list:#x} {what}");
        }
    }
}

/// The last lines of [`op`] before the world.
#[cfg(feature = "diagnostics")]
static RING: std::sync::Mutex<std::collections::VecDeque<String>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());
#[cfg(feature = "diagnostics")]
const RING_LINES: usize = 6000;

/// Whether `VICTORY_CAPTURE_WORLD` is set.
fn world_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::on("VICTORY_CAPTURE_WORLD"))
}

/// The first frame that ran 500 draws or more (`VICTORY_CAPTURE_WORLD`).
static WORLD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);

/// At the present of `frame`: the draws run on the host so far.
pub(crate) fn frame_drew(frame: u64, drawn: u64) {
    use std::sync::atomic::Ordering::Relaxed;
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let before = LAST.swap(drawn, Relaxed);
    if world_on()
        && drawn.saturating_sub(before) >= 500
        && WORLD.compare_exchange(u64::MAX, frame, Relaxed, Relaxed).is_ok()
    {
        tracing::info!(frame, "the first frame of 500 draws or more: frames {} and {} are captured", frame + 2, frame + 6);
        #[cfg(feature = "diagnostics")]
        if let Some(folder) = folder() {
            let lines: Vec<String> = std::mem::take(&mut *RING.lock().unwrap_or_else(|e| e.into_inner())).into();
            let _ = std::fs::write(folder.join("before-world-ops.txt"), lines.join("
"));
        }
    }
}

/// Whether frame `n` is saved.
pub(crate) fn wanted(n: u64) -> bool {
    // Before the world, with `VICTORY_CAPTURE_WORLD`: every 16th frame too
    // (small pictures of menus, loading screens and title cards).
    let before_world = world_on() && n.is_multiple_of(16) && WORLD.load(std::sync::atomic::Ordering::Relaxed) == u64::MAX;
    // In the world: every 8th frame's picture, a timeline of the first scene
    // cutscene (its shots do not fall on the same frame numbers from run to
    // run, so single frames cannot be compared between runs).
    let first = WORLD.load(std::sync::atomic::Ordering::Relaxed);
    let in_world = world_on() && first != u64::MAX && n > first && (n - first).is_multiple_of(8);
    if once_on() { return folder().is_some() && listed(n); }
    folder().is_some() && (n.is_power_of_two() || listed(n) || before_world || in_world)
}

/// Saves 8-bit RGBA or BGRA rows (`pitch` bytes apart) as frame `n`.
pub(crate) fn save(n: u64, width: u32, height: u32, pitch: usize, bgra: bool, rows: &[u8]) {
    save_as(&format!("frame-{n}"), width, height, pitch, bgra, rows);
}

/// Saves 8-bit RGBA or BGRA rows as `<name>.png`, at half size.
fn save_as(name: &str, width: u32, height: u32, pitch: usize, bgra: bool, rows: &[u8]) {
    let Some(folder) = folder() else { return };
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    // Filter byte 0 per row, then RGB of every other pixel of every other row.
    let mut raw = Vec::with_capacity((w as usize * 3 + 1) * h as usize);
    for y in 0..h as usize {
        raw.push(0);
        let row = &rows[(2 * y).min(height as usize - 1) * pitch..];
        for x in 0..w as usize {
            let p = &row[(2 * x).min(width as usize - 1) * 4..][..3];
            if bgra {
                raw.extend([p[2], p[1], p[0]]);
            } else {
                raw.extend_from_slice(p);
            }
        }
    }
    write_png(folder, name, encode(w, h, 2, &raw));
}

fn write_png(folder: &std::path::Path, name: &str, png: Vec<u8>) -> bool {
    let path = folder.join(format!("{name}.png"));
    match std::fs::write(&path, png) {
        Ok(()) => {
            tracing::info!(path = %path.display(), "frame saved");
            note_file(&path, Ok(()));
            true
        }
        Err(e) => {
            tracing::warn!(error = %e, path = %path.display(), "frame not saved");
            note_file(&path, Err(e.to_string()));
            false
        }
    }
}

/// CAPTURE.PREFLIGHT: the files the capture wrote, and the ones it failed
/// to write, since the last [`finished`] report.
static FILES: std::sync::Mutex<(Vec<String>, Vec<String>)> = std::sync::Mutex::new((Vec::new(), Vec::new()));

/// Notes a capture file written (or not: the error).
fn note_file(path: &std::path::Path, result: Result<(), String>) {
    let mut files = FILES.lock().unwrap_or_else(|e| e.into_inner());
    match result {
        Ok(()) => files.0.push(path.display().to_string()),
        Err(e) => files.1.push(format!("{} ({e})", path.display())),
    }
}

/// The files written and failed since the last call.
fn take_files() -> (Vec<String>, Vec<String>) {
    std::mem::take(&mut *FILES.lock().unwrap_or_else(|e| e.into_inner()))
}

/// CAPTURE.PREFLIGHT: once, at the first present: what the capture will
/// do in this process, from the controls it actually sees (a launcher may
/// clear the window's variables: `Launch-WOMBATVI-Experimental.ps1` passes
/// only its own settings and `-More`). The capture folder is made and a
/// probe file written and removed, so an unusable folder is reported here
/// and not after a gameplay run.
pub(crate) fn preflight() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let dump_asked = crate::switch::on("VICTORY_DUMP_TARGETS");
        let frames = std::env::var("VICTORY_CAPTURE_FRAMES").unwrap_or_default();
        let Some(folder) = folder() else {
            if dump_asked || !frames.is_empty() {
                tracing::warn!(
                    dump_targets_asked = dump_asked,
                    frames = %frames,
                    "capture preflight: VICTORY_CAPTURE is not set in this process: no frame or target is written, whatever key is pressed (through the experimental launcher, pass it with -More)"
                );
            } else {
                tracing::info!("capture preflight: VICTORY_CAPTURE is not set in this process: no frame or target is written");
            }
            return;
        };
        match probe_folder(folder) {
            Ok(()) if once_on() => tracing::info!(
                folder = %folder.display(),
                dump_targets = dump_on(),
                hdr_draws = crate::switch::on("VICTORY_BLEND_TRACE"),
                "capture preflight: writable; Pause captures one frame"
            ),
            Ok(()) => tracing::info!(
                folder = %folder.display(),
                dump_targets = dump_on(),
                frames = %frames,
                world = world_on(),
                "capture preflight: the capture folder is writable; frames whose number is a power of two are saved there, and the frames listed (VICTORY_CAPTURE_FRAMES, the diagnostic capture key or frame ranges) with their targets when dump_targets is true"
            ),
            Err(e) => tracing::warn!(
                folder = %folder.display(),
                error = %e,
                "capture preflight: the capture folder cannot be written: nothing will be saved"
            ),
        }
    });
}

/// Makes `folder` and writes and removes a probe file in it.
fn probe_folder(folder: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let probe = folder.join(".wombatvi-capture-probe");
    std::fs::write(&probe, b"probe")?;
    std::fs::remove_file(&probe)
}

/// CAPTURE.PREFLIGHT: the diagnostic capture key was seen at present
/// `frame`; frames from `first` on are captured.
pub(crate) fn armed(frame: u64, first: u64) {
    if once_on() {
        if FIRST_CAPTURE_FRAME.compare_exchange(
            0, first, std::sync::atomic::Ordering::AcqRel, std::sync::atomic::Ordering::Acquire,
        ).is_err() {
            return;
        }
        tracing::info!(frame, first, "one-frame diagnostic capture activated");
        return;
    }
    match folder() {
        Some(folder) if dump_on() => tracing::info!(
            frame,
            first,
            folder = %folder.display(),
            "diagnostic capture key detected: capturing frames and targets from frame {first} (VICTORY_DIAG_WINDOW frames, 4 unless set)"
        ),
        Some(folder) => tracing::warn!(
            frame,
            first,
            folder = %folder.display(),
            "diagnostic capture key detected: frames from {first} are captured, but VICTORY_DUMP_TARGETS is off: no targets are dumped"
        ),
        None => tracing::warn!(
            frame,
            first,
            "diagnostic capture key detected, but VICTORY_CAPTURE is not set in this process: nothing is written"
        ),
    }
}

/// CAPTURE.PREFLIGHT: after the targets of listed frame `frame` were
/// dumped: the files written since the last report, by name, and the ones
/// that could not be.
pub(crate) fn finished(frame: u64) {
    let (written, failed) = take_files();
    if once_on() && folder().is_none() {
        tracing::info!(frame, "texture trace capture marker completed; see the texture trace stage records");
        return;
    }
    const SHOWN: usize = 64;
    let names = |v: &[String]| {
        let mut s = v.iter().take(SHOWN).map(String::as_str).collect::<Vec<_>>().join(", ");
        if v.len() > SHOWN {
            s += &format!(" and {} more", v.len() - SHOWN);
        }
        s
    };
    if written.is_empty() {
        tracing::warn!(
            frame,
            failed = failed.len(),
            failures = %names(&failed),
            capture_folder = folder().is_some(),
            dump_targets = dump_on(),
            "capture of frame {frame} complete: no file written"
        );
    } else {
        tracing::info!(
            frame,
            written = written.len(),
            failed = failed.len(),
            files = %names(&written),
            failures = %names(&failed),
            "capture of frame {frame} complete"
        );
    }
}

/// A PNG of `width * height` pixels of 8-bit RGB.
pub(crate) fn png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let row = width as usize * 3;
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for line in rgb.chunks_exact(row.max(1)) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    encode(width, height, 2, &raw)
}

fn rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let row = width as usize * 4;
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for line in rgba.chunks_exact(row.max(1)) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    encode(width, height, 6, &raw)
}

/// A PNG of unfiltered rows of 8-bit RGB or RGBA.
fn encode(w: u32, h: u32, color_type: u8, raw: &[u8]) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend(w.to_be_bytes());
    header.extend(h.to_be_bytes());
    header.extend([8, color_type, 0, 0, 0]);
    chunk(&mut png, b"IHDR", &header);
    let mut compressed = vec![0u8; zlib_rs::compress_bound(raw.len())];
    let (idat, rc) = zlib_rs::compress_slice(&mut compressed, raw, zlib_rs::DeflateConfig::new(3));
    debug_assert_eq!(rc, zlib_rs::ReturnCode::Ok);
    chunk(&mut png, b"IDAT", idat);
    chunk(&mut png, b"IEND", &[]);
    png
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend((data.len() as u32).to_be_bytes());
    let start = png.len();
    png.extend(kind);
    png.extend(data);
    let crc = crc32(&png[start..]);
    png.extend(crc.to_be_bytes());
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

/// Records a copy of `texture` (in the copy-source state) into a
/// readback buffer.
pub(crate) fn read_back(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    texture: &ID3D12Resource,
) -> Option<(ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)> {
    read_back_of(device, list, texture, 0)
}

/// As [`read_back`], of subresource `sub` (the stencil plane of a
/// one-level, one-slice depth-stencil texture is subresource 1).
fn read_back_of(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    texture: &ID3D12Resource,
    sub: u32,
) -> Option<(ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)> {
    let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
    let mut total = 0;
    // SAFETY: a live texture; outputs for one subresource.
    unsafe {
        let desc = texture.GetDesc();
        device.GetCopyableFootprints(
            &desc,
            sub,
            1,
            0,
            Some(&mut footprint),
            None,
            None,
            Some(&mut total),
        );
    }
    // Existing image readers span the full pitch, including the final
    // row. The size reported by D3D12 can omit that row's padding.
    let total = total.max(u64::from(footprint.Footprint.RowPitch) * u64::from(footprint.Footprint.Height));
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_READBACK,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: total,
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
    let mut buffer: Option<ID3D12Resource> = None;
    // SAFETY: plain creation; an open list; locations naming live resources.
    unsafe {
        if let Err(e) = device.CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            D3D12_RESOURCE_STATE_COPY_DEST,
            None,
            &mut buffer,
        ) {
            tracing::warn!(error = %e, bytes = total, sub, "capture: read-back buffer not made: this texture is not saved");
            return None;
        }
        let buffer = buffer?;
        let to = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&buffer),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: footprint,
            },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(texture),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: sub,
            },
        };
        list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        Some((buffer, footprint))
    }
}

// Draw snapshots are tied to the recording and are mapped by the existing
// submission completion path. Closing or discarding an unsubmitted list
// never makes its readback eligible for CPU access.
const HDR_SHADERS: [&str; 4] = [
    "ebe3cfbb7f589b5a", "bf05ff89f149bb54", "53d5053666960035", "4eb407bd8e8d0223",
];

pub(crate) fn hdr_shader(pipeline: &crate::pipeline::host::HostPipeline) -> Option<usize> {
    if !crate::switch::on("VICTORY_BLEND_TRACE")
        || pipeline.compute
        || !listed(crate::queue::presented() + 1)
        || folder().is_none()
    {
        return None;
    }
    let pixel = pipeline.stages.get(1)?.shader.hash.as_str();
    HDR_SHADERS.iter().position(|&candidate| pixel.starts_with(candidate))
}

type Readback = (ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT);

pub(crate) struct HdrReadback {
    name: String,
    target: std::sync::Arc<crate::resource::HostTexture>,
    before: Readback,
    after: Option<Readback>,
    metadata: String,
}

fn copy_hdr(list: &crate::host::HostList, texture: &ID3D12Resource) -> Option<Readback> {
    let host = crate::host::host()?;
    let rt = D3D12_RESOURCE_STATE_RENDER_TARGET;
    let src = D3D12_RESOURCE_STATE_COPY_SOURCE;
    // SAFETY: the draw binding prepared this single-subresource target in RT
    // state. Both barriers are on the recording that uses it and restore RT.
    unsafe {
        list.list.ResourceBarrier(&[crate::host::transition(texture, rt, src)]);
        let copy = read_back(&host.device, &list.list, texture);
        list.list.ResourceBarrier(&[crate::host::transition(texture, src, rt)]);
        copy
    }
}

#[derive(Default)]
struct HdrBudget {
    draws: [u32; 4],
    bytes: u64,
}

impl HdrBudget {
    fn reserve(&mut self, shader: usize, bytes: u64) -> Option<u32> {
        const MAX_BYTES: u64 = 384 << 20;
        let draws = &mut self.draws[shader];
        if *draws >= 4 || bytes > MAX_BYTES - self.bytes {
            return None;
        }
        *draws += 1;
        self.bytes += bytes;
        Some(*draws)
    }
}

pub(crate) fn hdr_before(
    list: &crate::host::HostList, shader: usize, targets: &[usize],
) -> Option<HdrReadback> {
    let frame = crate::queue::presented() + 1;
    let resource = *targets.first()?;
    let target = crate::resource::host_copy(resource as crate::object::This)?;
    // SAFETY: the Arc holds the target through recording.
    let desc = unsafe { target.texture.GetDesc() };
    if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
        || !matches!(desc.Format.0, 9 | 10)
        || desc.SampleDesc.Count != 1
        || desc.MipLevels != 1
        || desc.DepthOrArraySize != 1
    {
        return None;
    }
    static BUDGET: std::sync::Mutex<HdrBudget> = std::sync::Mutex::new(HdrBudget {
        draws: [0; 4], bytes: 0,
    });
    let bytes = (desc.Width * 8).next_multiple_of(256) * u64::from(desc.Height) * 2;
    let sequence = BUDGET.lock().unwrap_or_else(|e| e.into_inner()).reserve(shader, bytes)?;
    let name = format!("frame-{frame}-hdr-{}-{sequence}-{resource:#x}", HDR_SHADERS[shader]);
    let before = copy_hdr(list, &target.texture)?;
    Some(HdrReadback { name, target, before, after: None, metadata: String::new() })
}

pub(crate) fn hdr_after(list: &crate::host::HostList, mut readback: HdrReadback, metadata: String) {
    readback.after = copy_hdr(list, &readback.target.texture);
    readback.metadata = metadata;
    // Keep both buffers alive until reset even if the same recording is
    // submitted again after the capture has already been written.
    list.keep(&readback.before.0);
    if let Some((buffer, _)) = &readback.after {
        list.keep(buffer);
    }
    list.hdr_readbacks.lock().unwrap_or_else(|e| e.into_inner()).push(readback);
}

fn write_texel_rows(path: &std::path::Path, rows: &[u8], pitch: usize, row_bytes: usize) -> Result<(), String> {
    use std::io::Write;
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut writer = std::io::BufWriter::new(file);
    for row in rows.chunks(pitch) {
        writer.write_all(&row[..row_bytes]).map_err(|e| e.to_string())?;
    }
    writer.flush().map_err(|e| e.to_string())
}

pub(crate) fn save_hdr(list: &crate::host::HostList) {
    let Some(folder) = folder() else { return };
    let captures = std::mem::take(&mut *list.hdr_readbacks.lock().unwrap_or_else(|e| e.into_inner()));
    for capture in captures {
        for (phase, read) in [("before", Some(&capture.before)), ("after", capture.after.as_ref())] {
            let Some((buffer, footprint)) = read else {
                tracing::warn!(capture = %capture.name, phase, "HDR readback unavailable");
                continue;
            };
            let f = footprint.Footprint;
            let row_bytes = f.Width as usize * 8;
            let name = format!("{}-{phase}-{}x{}-p{row_bytes}-f{}.bin", capture.name, f.Width, f.Height, f.Format.0);
            let path = folder.join(name);
            let mut data = std::ptr::null_mut();
            // SAFETY: the submission has completed. D3D12's allocation is
            // only guaranteed to include the logical bytes of the final row.
            let result = unsafe {
                buffer.Map(0, None, Some(&mut data)).map_err(|e| e.to_string()).and_then(|()| {
                    let len = f.RowPitch as usize * (f.Height as usize - 1) + f.Width as usize * 8;
                    let rows = std::slice::from_raw_parts(data.cast::<u8>(), len);
                    let result = write_texel_rows(&path, rows, f.RowPitch as usize, row_bytes);
                    buffer.Unmap(0, None);
                    result
                })
            };
            tracing::info!(file = %path.display(), ?result, "HDR draw readback completed");
            note_file(&path, result);
        }
        let path = folder.join(format!("{}.txt", capture.name));
        let result = std::fs::write(&path, capture.metadata).map_err(|e| e.to_string());
        note_file(&path, result);
    }
}

/// Saves a frame read back by [`read_back`] (8-bit color only).
pub(crate) fn save_read_back(
    frame: u64,
    buffer: &ID3D12Resource,
    footprint: &D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
) {
    let f = footprint.Footprint;
    let bgra = match f.Format {
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => false,
        DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => true,
        other => {
            tracing::warn!(format = other.0, "frame not saved: not 8-bit color");
            return;
        }
    };
    let mut data = std::ptr::null_mut();
    // SAFETY: the copy finished (every submission is waited for); the
    // mapping spans the footprint's rows.
    unsafe {
        if let Err(e) = buffer.Map(0, None, Some(&mut data)) {
            tracing::warn!(frame, error = %e, "frame not saved: its read-back could not be mapped");
            return;
        }
        let len = f.RowPitch as usize * f.Height as usize;
        let rows = std::slice::from_raw_parts(data.cast::<u8>(), len);
        save(frame, f.Width, f.Height, f.RowPitch as usize, bgra, rows);
        buffer.Unmap(0, None);
    }
}

/// With `VICTORY_DUMP_TARGETS` set: title textures the frames listed in
/// `VICTORY_CAPTURE_FRAMES` render to or write, in first-use order, saved
/// at that frame's present as `frame-<n>-<i>-<resource>-<w>x<h>-f<format>.png`
/// (what each holds at the end of the frame; formats normalized to show
/// structure: floats scaled by their largest value, depth by its range).
/// The host copies are held: the title may release a target before the
/// frame is presented.
static TARGETS: std::sync::Mutex<Vec<(usize, std::sync::Arc<crate::resource::HostTexture>)>> =
    std::sync::Mutex::new(Vec::new());

fn dump_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| folder().is_some() && crate::switch::on("VICTORY_DUMP_TARGETS"))
}

/// Notes a title texture the frame being built renders to or writes.
pub(crate) fn note_target(resource: crate::object::This) {
    if resource.is_null() || !dump_on() || !listed(crate::queue::presented() + 1) {
        return;
    }
    let mut targets = TARGETS.lock().unwrap_or_else(|e| e.into_inner());
    if (!crate::switch::on("VICTORY_BLEND_TRACE") || targets.len() < 96)
        && !targets.iter().any(|&(r, _)| r == resource as usize)
        && let Some(copy) = crate::resource::host_copy(resource)
    {
        targets.push((resource as usize, copy));
    }
}

/// Reserve a conservative upper bound covering readback planes and image
/// output, including row alignment. The unified session uses one shared cap.
fn reserve_target_bytes(desc: &D3D12_RESOURCE_DESC) -> bool {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static BYTES: AtomicU64 = AtomicU64::new(0);
    const MAX_BYTES: u64 = 768 << 20;
    let bytes = (desc.Width * 16).next_multiple_of(256) * u64::from(desc.Height) * 2;
    BYTES.fetch_update(Relaxed, Relaxed, |used| {
        used.checked_add(bytes).filter(|&total| total <= MAX_BYTES)
    }).is_ok()
}

/// At the present of frame `frame`: saves the noted targets.
pub(crate) fn dump_targets(frame: u64) {
    use std::sync::atomic::Ordering::Relaxed;
    let targets = std::mem::take(&mut *TARGETS.lock().unwrap_or_else(|e| e.into_inner()));
    let Some(host) = crate::host::host() else { return };
    // PHONE.LIGHTING: 24-bit depth planes first, so that a classification
    // plane (few distinct values: a material class per texel) is known when
    // the colour targets of its size are dumped ([`ClassPlane`]).
    let mut order: Vec<usize> = (0..targets.len()).collect();
    order.sort_by_key(|&i| {
        // SAFETY: a live resource.
        let f = unsafe { targets[i].1.texture.GetDesc() }.Format.0;
        !matches!(f, 44..=47)
    });
    let mut planes: Vec<ClassPlane> = Vec::new();
    for i in order {
        let (resource, copy) = &targets[i];
        let texture = &copy.texture;
        // SAFETY: a live resource.
        let d = unsafe { texture.GetDesc() };
        if d.SampleDesc.Count > 1 || d.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D {
            continue;
        }
        // Every submission has run; the dump's list moves it there and back.
        if crate::switch::on("VICTORY_BLEND_TRACE") && !reserve_target_bytes(&d) {
            continue;
        }
        let state = copy.state.load(Relaxed);
        if let Some(plane) = dump_one(host, texture, state, frame, i, *resource as crate::object::This, &d, &planes) {
            planes.push(plane);
        }
    }
    indirect_arguments(host, frame);
    // PHONE.TRACE: the title memory each saved target takes, and the view
    // slots that read it (shaders take those by index: the frame listing
    // does not name them).
    #[cfg(windows)]
    {
        let spans: Vec<(usize, u64, u64)> = targets
            .iter()
            .filter_map(|(resource, _)| {
                crate::resource::guest_span(*resource as crate::object::This).map(|(start, bytes)| (*resource, start, bytes))
            })
            .collect();
        for (i, (resource, start, bytes)) in spans.iter().enumerate() {
            tracing::info!(frame, i, resource = format_args!("{resource:#x}"), start = format_args!("{start:#x}"), bytes, "target in title memory");
        }
        let lines = crate::descriptor::slots_reading(&spans, 512);
        tracing::info!(frame, slots = lines.len(), "view slots that read the saved targets (at most 512)");
        for line in lines {
            tracing::info!(frame, "{line}");
        }
    }
}

/// PHONE.LIGHTING: a 24-bit depth plane of at most [`CLASSES`] distinct
/// values (the title's deferred lighting draws each material class's tiles
/// at its own depth and tests for equality): the value of every texel.
struct ClassPlane {
    resource: crate::object::This,
    width: usize,
    height: usize,
    values: Vec<u32>,
}

/// At most this many distinct values make a depth plane a classification.
const CLASSES: usize = 64;

/// Per class of `plane`: of a colour target's texels (8-bit RGBA as
/// dumped, so float targets scaled as in their picture), how many, how
/// many are not black, and their mean colour. Says per pass which class's
/// texels a pass left black.
fn class_stats(frame: u64, resource: crate::object::This, format: u32, plane: &ClassPlane, rgba: &[u8]) {
    let mut by: std::collections::BTreeMap<u32, [u64; 5]> = std::collections::BTreeMap::new();
    for (t, &class) in plane.values.iter().enumerate() {
        let Some(p) = rgba.get(t * 4..t * 4 + 4) else { break };
        let e = by.entry(class).or_default();
        e[0] += 1;
        e[1] += u64::from(u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]) > 3);
        e[2] += u64::from(p[0]);
        e[3] += u64::from(p[1]);
        e[4] += u64::from(p[2]);
    }
    let text: Vec<String> = by
        .iter()
        .map(|(class, e)| {
            let n = e[0].max(1);
            format!(
                "{class:#x}: {} texels, {:.1}% not black, mean rgb {} {} {}",
                e[0],
                100.0 * e[1] as f64 / n as f64,
                e[2] / n,
                e[3] / n,
                e[4] / n
            )
        })
        .collect();
    tracing::info!(frame, ?resource, format, plane = ?plane.resource, "per class: {}", text.join("; "));
}

/// The alpha bytes of an 8-bit RGBA target:
/// lowest, highest, mean and share of zero. PHONE.P0: a lighting pass reads
/// such a G-buffer texel as one packed word, its exponent in alpha's top
/// five bits.
fn alpha_stats(resource: crate::object::This, format: u32, w: usize, h: usize, pitch: usize, rows: &[u8]) {
    let (mut low, mut high, mut sum, mut zero) = (255u8, 0u8, 0u64, 0u64);
    for y in 0..h {
        for x in 0..w {
            let Some(&a) = rows.get(y * pitch + x * 4 + 3) else { return };
            low = low.min(a);
            high = high.max(a);
            sum += u64::from(a);
            zero += u64::from(a == 0);
        }
    }
    let n = (w * h).max(1) as u64;
    tracing::info!(?resource, format, low, high, mean = sum / n, zero_percent = 100 * zero / n, "target alpha");
}

/// Per class of `plane`, an 8-bit RGBA target's texels read as one packed
/// word each (bytes in order, little-endian), as a lighting pass reads its
/// emissive channel: 9-bit mantissas at bits 1-8, 10-17, 19-26 (`& 0x1fe`
/// after shifts 0, 9, 18), exponent bits 27-31 (scale 2^(e-24)), and a
/// 3-bit index from bits 0, 9 and 18. Logs per class the mean alpha, the
/// most common exponents and indices, and the mean decoded value.
fn class_packed(frame: u64, resource: crate::object::This, format: u32, plane: &ClassPlane, pitch: usize, rows: &[u8]) {
    #[derive(Default)]
    struct Class {
        n: u64,
        alpha: u64,
        exps: [u64; 32],
        index: [u64; 8],
        rgb: [f64; 3],
    }
    let mut by: std::collections::BTreeMap<u32, Class> = std::collections::BTreeMap::new();
    for (t, &class) in plane.values.iter().enumerate() {
        let (x, y) = (t % plane.width, t / plane.width);
        let Some(b) = rows.get(y * pitch + x * 4..y * pitch + x * 4 + 4) else { break };
        let w = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let e = (w >> 27) as i32;
        let scale = 2f64.powi(e - 24);
        let c = by.entry(class).or_default();
        c.n += 1;
        c.alpha += u64::from(b[3]);
        c.exps[e as usize] += 1;
        c.index[((w & 1) | (w >> 8 & 2) | (w >> 16 & 4)) as usize] += 1;
        for (k, shift) in [0u32, 9, 18].into_iter().enumerate() {
            c.rgb[k] += f64::from(w >> shift & 0x1fe) * scale;
        }
    }
    let top = |counts: &[u64]| {
        let mut v: Vec<(usize, u64)> = counts.iter().copied().enumerate().filter(|e| e.1 != 0).collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.1));
        v.truncate(4);
        v
    };
    let text: Vec<String> = by
        .iter()
        .map(|(class, c)| {
            let n = c.n.max(1) as f64;
            format!(
                "{class:#x}: {} texels, mean alpha {:.0}, exponents {:?}, indices {:?}, mean decoded {:.4} {:.4} {:.4}",
                c.n,
                c.alpha as f64 / n,
                top(&c.exps),
                top(&c.index),
                c.rgb[0] / n,
                c.rgb[1] / n,
                c.rgb[2] / n
            )
        })
        .collect();
    tracing::info!(frame, ?resource, format, plane = ?plane.resource, "per class as packed light: {}", text.join("; "));
}

#[allow(clippy::too_many_arguments)]
fn dump_one(
    host: &crate::host::Host,
    texture: &ID3D12Resource,
    state: u32,
    frame: u64,
    i: usize,
    resource: crate::object::This,
    d: &D3D12_RESOURCE_DESC,
    planes: &[ClassPlane],
) -> Option<ClassPlane> {
    let mut found = None;
    let Ok(list) = host.new_list() else { return None };
    let state = D3D12_RESOURCE_STATES(crate::host::legal_state(texture, state) as i32);
    let copy = D3D12_RESOURCE_STATE_COPY_SOURCE;
    // SAFETY: an open list of ours and a live texture.
    let read = unsafe {
        if state != copy {
            list.list
                .ResourceBarrier(&[crate::host::transition(texture, state, copy)]);
        }
        let read = read_back(&host.device, &list.list, texture);
        // The stencil plane of a depth-stencil target, which the title's
        // lighting reads (material class in the low bits; 0x08 "inside a
        // room", which the lamps of a room are multiplied by): the plane
        // after the depth plane of a one-level, one-slice texture.
        let stencil = (matches!(d.Format.0, 19..=22 | 44..=47)
            && d.MipLevels == 1
            && d.DepthOrArraySize == 1)
            .then(|| read_back_of(&host.device, &list.list, texture, 1))
            .flatten();
        if state != copy {
            list.list
                .ResourceBarrier(&[crate::host::transition(texture, copy, state)]);
        }
        (read, stencil)
    };
    let (read, stencil) = read;
    list.close();
    host.execute(&[&list]);
    if let Some((buffer, footprint)) = stencil {
        stencil_values(&buffer, &footprint, frame, resource);
    }
    let (buffer, footprint) = read?;
    let f = footprint.Footprint;
    let mut data = std::ptr::null_mut();
    // SAFETY: the copy finished; the mapping spans the footprint's rows.
    unsafe {
        if let Err(e) = buffer.Map(0, None, Some(&mut data)) {
            tracing::warn!(frame, ?resource, error = %e, "target not dumped: its read-back could not be mapped");
            return None;
        }
        let pitch = f.RowPitch as usize;
        let rows = std::slice::from_raw_parts(data.cast::<u8>(), pitch * f.Height as usize);
        // A 24-bit depth plane comes back as 32-bit words: which depth values
        // (low 24 bits) and which top bytes it holds, the most common first.
        if matches!(d.Format.0, 44..=47) {
            let mut depths = std::collections::HashMap::<u32, u32>::new();
            let mut tops = std::collections::HashMap::<u32, u32>::new();
            for y in 0..f.Height as usize {
                for x in 0..f.Width as usize {
                    let at = y * pitch + x * 4;
                    let w = u32::from_le_bytes(rows[at..at + 4].try_into().unwrap_or([0; 4]));
                    *depths.entry(w & 0xff_ffff).or_default() += 1;
                    *tops.entry(w >> 24).or_default() += 1;
                }
            }
            let most = |m: std::collections::HashMap<u32, u32>| {
                let mut v: Vec<(u32, u32)> = m.into_iter().collect();
                v.sort_by_key(|e| std::cmp::Reverse(e.1));
                (v.len(), v.into_iter().take(12).collect::<Vec<_>>())
            };
            if depths.len() <= CLASSES {
                let (w, h) = (f.Width as usize, f.Height as usize);
                let mut values = Vec::with_capacity(w * h);
                for y in 0..h {
                    for x in 0..w {
                        let at = y * pitch + x * 4;
                        values.push(u32::from_le_bytes(rows[at..at + 4].try_into().unwrap_or([0; 4])) & 0xff_ffff);
                    }
                }
                found = Some(ClassPlane { resource, width: w, height: h, values });
            }
            tracing::info!(?resource, depths = ?most(depths), top_bytes = ?most(tops), "24-bit depth plane values (value, texels)");
        }
        let name = format!(
            "frame-{frame}-{i:02}-{resource:?}-{}x{}-f{}",
            d.Width, d.Height, d.Format.0
        );
        if crate::switch::on("VICTORY_BLEND_TRACE")
            && matches!(f.Format.0, 9 | 10 | 27..=32 | 42)
            && let Some(folder) = folder()
        {
            let pixel_bytes = if matches!(f.Format.0, 9 | 10) { 8 } else { 4 };
            let row_bytes = f.Width as usize * pixel_bytes;
            let path = folder.join(format!("{name}-p{row_bytes}.bin"));
            let result = write_texel_rows(&path, rows, pitch, row_bytes);
            note_file(&path, result);
        }
        if let Some(rgba) = to_rgba(f.Format.0 as u32, f.Width as usize, f.Height as usize, pitch, rows) {
            let rgba8 = matches!(f.Format.0, 27..=32);
            if rgba8 {
                if let Some(folder) = folder() {
                    write_png(folder, &name, rgba_png(f.Width, f.Height, &rgba));
                }
                alpha_stats(resource, f.Format.0 as u32, f.Width as usize, f.Height as usize, pitch, rows);
            } else {
                save_as(&name, f.Width, f.Height, f.Width as usize * 4, false, &rgba);
            }
            if !matches!(d.Format.0, 44..=47) {
                for plane in planes.iter().filter(|p| p.width == f.Width as usize && p.height == f.Height as usize) {
                    class_stats(frame, resource, f.Format.0 as u32, plane, &rgba);
                    if rgba8 {
                        class_packed(frame, resource, f.Format.0 as u32, plane, pitch, rows);
                    }
                }
            }
        } else {
            tracing::info!(format = f.Format.0, ?resource, "target not dumped: format");
        }
        buffer.Unmap(0, None);
    }
    found
}

/// PHONE.LIGHTING: the argument records of the listed frame's indirect
/// executions ([`note_indirect`]), by title address.
static INDIRECT: std::sync::Mutex<Vec<(u64, u64)>> = std::sync::Mutex::new(Vec::new());

/// An indirect execution of a listed frame reads `bytes` of arguments at
/// title address `address` (at most 1,024 kept a frame).
pub(crate) fn note_indirect(address: u64, bytes: u64) {
    if !listed(crate::queue::presented() + 1) {
        return;
    }
    let mut all = INDIRECT.lock().unwrap_or_else(|e| e.into_inner());
    if all.len() < 1024 && !all.iter().any(|e| e.0 == address) {
        all.push((address, bytes.clamp(4, 64)));
    }
}

/// At the dump: what the host's copy of each noted argument record holds
/// (what the card read: the title's GPU passes write these), and what
/// title memory holds there, as dwords.
fn indirect_arguments(host: &crate::host::Host, frame: u64) {
    let all = std::mem::take(&mut *INDIRECT.lock().unwrap_or_else(|e| e.into_inner()));
    if all.is_empty() {
        return;
    }
    let Ok(list) = host.new_list() else { return };
    let total: u64 = all.iter().map(|e| e.1).sum();
    let Some(back) = host.read_back_buffer(total) else { return };
    let mut at = 0u64;
    let mut placed = Vec::with_capacity(all.len());
    for &(address, bytes) in &all {
        let shadow = crate::shadow::find(address, bytes);
        if let Some(s) = &shadow {
            // SAFETY: an open list of ours; every submission has run, so the
            // buffer is back in the common state (promoted to copy source).
            unsafe { list.list.CopyBufferRegion(&back, at, &s.buffer, s.offset(address), bytes) };
        }
        placed.push((address, bytes, at, shadow.is_some()));
        at += bytes;
    }
    list.close();
    host.execute(&[&list]);
    let mut data = std::ptr::null_mut();
    // SAFETY: the copies finished; the mapping spans `total` bytes.
    unsafe {
        if back.Map(0, None, Some(&mut data)).is_err() {
            return;
        }
        let bytes_of = std::slice::from_raw_parts(data.cast::<u8>(), total as usize);
        for (address, bytes, at, copied) in placed {
            let words = |b: &[u8]| -> Vec<u32> { b.chunks_exact(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect() };
            let host_words = copied.then(|| words(&bytes_of[at as usize..(at + bytes) as usize]));
            let mut title = vec![0u8; bytes as usize];
            let title_words = crate::host::read_into(address as *const u8, &mut title).then(|| words(&title));
            tracing::info!(frame, address = format_args!("{address:#x}"), host = ?host_words, title = ?title_words, "indirect arguments");
        }
        back.Unmap(0, None);
    }
}

/// Logs which values a stencil plane read back by [`read_back_of`] holds
/// (the most common first), how many texels have each of its bits, and the
/// box of the texels with bit 3 (0x08).
fn stencil_values(
    buffer: &ID3D12Resource,
    footprint: &D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    frame: u64,
    resource: crate::object::This,
) {
    let f = footprint.Footprint;
    let (w, h, pitch) = (f.Width as usize, f.Height as usize, f.RowPitch as usize);
    let mut data = std::ptr::null_mut();
    // SAFETY: the copy finished; the mapping spans the footprint's rows of
    // one byte a texel, the last row without its padding.
    unsafe {
        if h == 0 || w == 0 || buffer.Map(0, None, Some(&mut data)).is_err() {
            return;
        }
        let rows = std::slice::from_raw_parts(data.cast::<u8>(), pitch * (h - 1) + w);
        let mut values = [0u32; 256];
        let mut bits = [0u32; 8];
        // Left, top, right, bottom of the texels with bit 3.
        let mut inside = [u32::MAX, u32::MAX, 0, 0];
        for y in 0..h {
            for (x, &v) in rows[y * pitch..y * pitch + w].iter().enumerate() {
                values[usize::from(v)] += 1;
                for (bit, count) in bits.iter_mut().enumerate() {
                    *count += u32::from(v >> bit & 1);
                }
                if v & 8 != 0 {
                    inside = [
                        inside[0].min(x as u32),
                        inside[1].min(y as u32),
                        inside[2].max(x as u32),
                        inside[3].max(y as u32),
                    ];
                }
            }
        }
        let mut most: Vec<(usize, u32)> = values
            .iter()
            .copied()
            .enumerate()
            .filter(|v| v.1 != 0)
            .collect();
        most.sort_by_key(|v| std::cmp::Reverse(v.1));
        most.truncate(16);
        tracing::info!(
            frame,
            ?resource,
            width = w,
            height = h,
            values = ?most,
            texels_with_bit = ?bits,
            bit3_box = ?inside,
            "stencil plane values (value, texels)"
        );
        buffer.Unmap(0, None);
    }
}

fn half(h: u16) -> f32 {
    let (sign, exp, man) = ((h >> 15) as u32, ((h >> 10) & 0x1f) as i32, (h & 0x3ff) as f32);
    let v = match exp {
        0 => man * 2f32.powi(-24),
        31 => f32::INFINITY,
        e => (1.0 + man / 1024.0) * 2f32.powi(e - 15),
    };
    if sign == 1 { -v } else { v }
}

/// A float packed in `bits` with a 5-bit exponent and `man` mantissa bits
/// (the 11- and 10-bit floats of R11G11B10).
fn small_float(bits: u32, man: u32) -> f32 {
    let (exp, m) = ((bits >> man) & 0x1f, (bits & ((1 << man) - 1)) as f32);
    match exp {
        0 => m / (1 << man) as f32 * 2f32.powi(-14),
        31 => f32::INFINITY,
        e => (1.0 + m / (1 << man) as f32) * 2f32.powi(e as i32 - 15),
    }
}

/// Rows of a host format as 8-bit RGBA: 8-bit color as is, everything else
/// as channel values scaled so the largest finite one is white (single
/// channels: lowest black, highest white, as grey). `None` for formats not
/// handled.
fn to_rgba(format: u32, w: usize, h: usize, pitch: usize, rows: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(w * h * 4);
    let px = |x: usize, y: usize, n: usize| &rows[y * pitch + x * n..][..n];
    let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[2 * i], b[2 * i + 1]]);
    let u32_at = |b: &[u8], i: usize| u32::from_le_bytes(b[4 * i..4 * i + 4].try_into().unwrap_or([0; 4]));
    // Channel values as floats, then scaled.
    type Decode = Box<dyn Fn(&[u8]) -> [f32; 3]>;
    let (n, decode): (usize, Decode) = match format {
        27..=32 => {
            for y in 0..h {
                for x in 0..w {
                    let p = px(x, y, 4);
                    out.extend_from_slice(p);
                }
            }
            return Some(out);
        }
        // B8G8R8A8 and B8G8R8X8 (89 is R10G10B10_XR_BIAS_A2, below).
        87 | 88 | 90..=93 => {
            for y in 0..h {
                for x in 0..w {
                    let p = px(x, y, 4);
                    out.extend([p[2], p[1], p[0], 255]);
                }
            }
            return Some(out);
        }
        23..=25 | 89 => (4, Box::new(move |b| {
            let v = u32_at(b, 0);
            [(v & 0x3ff) as f32, (v >> 10 & 0x3ff) as f32, (v >> 20 & 0x3ff) as f32]
        })),
        26 => (4, Box::new(move |b| {
            let v = u32_at(b, 0);
            [small_float(v & 0x7ff, 6), small_float(v >> 11 & 0x7ff, 6), small_float(v >> 22, 5)]
        })),
        9..=10 => (8, Box::new(move |b| [half(u16_at(b, 0)), half(u16_at(b, 1)), half(u16_at(b, 2))])),
        11..=14 => (8, Box::new(move |b| [0, 1, 2].map(|i| f32::from(u16_at(b, i))))),
        33..=34 => (4, Box::new(move |b| [half(u16_at(b, 0)), half(u16_at(b, 1)), 0.0])),
        1..=2 => (16, Box::new(move |b| {
            [0, 1, 2].map(|i| f32::from_bits(u32_at(b, i)))
        })),
        15..=16 => (8, Box::new(move |b| [f32::from_bits(u32_at(b, 0)), f32::from_bits(u32_at(b, 1)), 0.0])),
        35..=38 => (4, Box::new(move |b| [f32::from(u16_at(b, 0)), f32::from(u16_at(b, 1)), 0.0])),
        48..=52 => (2, Box::new(move |b| [f32::from(b[0]), f32::from(b[1]), 0.0])),
        // Single channels (and depth planes): shown as grey.
        39..=43 => (4, Box::new(move |b| [f32::from_bits(u32_at(b, 0)); 3])),
        19..=22 => (8, Box::new(move |b| [f32::from_bits(u32_at(b, 0)); 3])),
        44..=47 => (4, Box::new(move |b| [(u32_at(b, 0) & 0xff_ffff) as f32; 3])),
        53..=54 => (2, Box::new(move |b| [half(u16_at(b, 0)); 3])),
        55..=59 => (2, Box::new(move |b| [f32::from(u16_at(b, 0)); 3])),
        60..=65 => (1, Box::new(move |b| [f32::from(b[0]); 3])),
        _ => return None,
    };
    let values: Vec<[f32; 3]> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| decode(px(x, y, n)))
        .collect();
    let grey = matches!(format, 19..=22 | 39..=47 | 53..=65);
    let finite = values.iter().flatten().copied().filter(|v| v.is_finite());
    let (low, high) = if grey {
        finite.fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(v), h.max(v)))
    } else {
        (0.0, finite.fold(0.0f32, f32::max))
    };
    let range = (high - low).max(1e-20);
    // How much of the target holds anything: a lit scene and one bright
    // lamp on black have the same highest value.
    let above = values.iter().filter(|v| v.iter().any(|c| c.is_finite() && *c > low)).count();
    let nonzero_percent = above as f32 * 100.0 / values.len().max(1) as f32;
    tracing::info!(format, low, high, nonzero_percent, "target values");
    // Small float colour targets (the 1x1 luminance and exposure targets):
    // every texel's four channels as numbers. The picture has no alpha and
    // eight bits a channel.
    if matches!(format, 1..=2 | 9..=10) && w * h <= 16 {
        for y in 0..h {
            for x in 0..w {
                let b = px(x, y, n);
                let texel: [f32; 4] = if n == 16 {
                    [0, 1, 2, 3].map(|i| f32::from_bits(u32_at(b, i)))
                } else {
                    [0, 1, 2, 3].map(|i| half(u16_at(b, i)))
                };
                tracing::info!(format, x, y, ?texel, "target texel");
            }
        }
    }
    // R32_UINT targets hold packed light (the title reads them back as
    // R9G9B9E5): as floats their low, high and share above the lowest say
    // nothing. How many texels hold any bit, and the highest channel value
    // of the packed reading.
    if format == 42 {
        let (mut set, mut packed_high) = (0usize, 0f32);
        for y in 0..h {
            for x in 0..w {
                let v = u32_at(px(x, y, 4), 0);
                set += usize::from(v != 0);
                let scale = 2f32.powi((v >> 27) as i32 - 24);
                for k in 0..3 {
                    packed_high = packed_high.max((v >> (9 * k) & 0x1ff) as f32 * scale);
                }
            }
        }
        let nonzero_bits_percent = set as f32 * 100.0 / (w * h).max(1) as f32;
        tracing::info!(format, nonzero_bits_percent, packed_high, "target values as packed light");
        // The same words as plain numbers, by class. Tables of indices and
        // masks say nothing as floats or as packed light: in the title's
        // shadow-mask table 0 is a block in full shadow, a word up to 255
        // one value for the block, above that a block of the atlas, and all
        // ones a texel never written.
        let mut classes = [0usize; 6];
        let mut highest_below_ones = 0u32;
        for y in 0..h {
            for x in 0..w {
                let v = u32_at(px(x, y, 4), 0);
                classes[match v {
                    0 => 0,
                    1..=15 => 1,
                    16..=255 => 2,
                    256..=0x00ff_ffff => 3,
                    u32::MAX => 5,
                    _ => 4,
                }] += 1;
                if v != u32::MAX {
                    highest_below_ones = highest_below_ones.max(v);
                }
            }
        }
        tracing::info!(
            format,
            width = w,
            height = h,
            zero = classes[0],
            one_to_15 = classes[1],
            to_255 = classes[2],
            to_24_bits = classes[3],
            larger = classes[4],
            all_ones = classes[5],
            highest_below_ones,
            "target values as words"
        );
    }
    // Float colours (scene light) go through a cube root: scaled linearly,
    // a night scene under one lamp of 50 units came out all black.
    let curved = matches!(format, 1..=2 | 9..=10 | 26);
    for v in values {
        let c = v.map(|c| {
            let t = ((c - low) / range).clamp(0.0, 1.0);
            ((if curved { t.cbrt() } else { t }) * 255.0) as u8
        });
        out.extend([c[0], c[1], c[2], 255]);
    }
    Some(out)
}

/// Pixels per side of the grid [`probe`] reads.
const GRID: u32 = 4;
/// Bytes between the grid's pixels in the readback buffer (placement
/// alignment).
const SLOT: u64 = 512;

/// Records copies of a grid of pixels of `texture` (8-bit color, in the
/// copy-source state) into a readback buffer, to tell black frames.
pub(crate) fn probe(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    texture: &ID3D12Resource,
) -> Option<ID3D12Resource> {
    // SAFETY: a live resource.
    let d = unsafe { texture.GetDesc() };
    if !matches!(d.Format.0, 27..=29 | 87 | 90 | 91) {
        return None;
    }
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: SLOT * u64::from(GRID * GRID),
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
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_READBACK,
        ..Default::default()
    };
    let mut buffer: Option<ID3D12Resource> = None;
    // SAFETY: plain creation; an open list; locations naming live resources.
    unsafe {
        device
            .CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut buffer,
            )
            .ok()?;
        let buffer = buffer?;
        for i in 0..GRID * GRID {
            let (x, y) = (
                (2 * (i % GRID) + 1) * d.Width as u32 / (2 * GRID),
                (2 * (i / GRID) + 1) * d.Height / (2 * GRID),
            );
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&buffer),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: SLOT * u64::from(i),
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: d.Format,
                            Width: 1,
                            Height: 1,
                            Depth: 1,
                            RowPitch: 256,
                        },
                    },
                },
            };
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(texture),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    SubresourceIndex: 0,
                },
            };
            let pixel = D3D12_BOX {
                left: x,
                top: y,
                front: 0,
                right: x + 1,
                bottom: y + 1,
                back: 1,
            };
            list.CopyTextureRegion(&to, 0, 0, 0, &from, Some(&pixel));
        }
        Some(buffer)
    }
}

/// Whether every pixel [`probe`] read is (near) black.
pub(crate) fn black(buffer: &ID3D12Resource) -> bool {
    let mut data = std::ptr::null_mut();
    // SAFETY: the copies finished (every submission is waited for).
    unsafe {
        if buffer.Map(0, None, Some(&mut data)).is_err() {
            return false;
        }
        let bytes =
            std::slice::from_raw_parts(data.cast::<u8>(), (SLOT * u64::from(GRID * GRID)) as usize);
        let level = bytes
            .chunks(SLOT as usize)
            .flat_map(|pixel| pixel[..3].iter().copied())
            .max()
            .unwrap_or(0);
        buffer.Unmap(0, None);
        let mut levels = LEVELS.lock().unwrap_or_else(|e| e.into_inner());
        if levels.len() == 12 {
            levels.pop_front();
        }
        levels.push_back(level);
        level < 8
    }
}

/// The brightest probed channel of the last frames, oldest first: a fade
/// darkens over several, a glitch drops at once.
static LEVELS: std::sync::Mutex<std::collections::VecDeque<u8>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());

pub(crate) fn recent_levels() -> Vec<u8> {
    let levels = LEVELS.lock().unwrap_or_else(|e| e.into_inner());
    levels.iter().copied().collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn hdr_budget_caps_each_shader_and_the_combined_bytes() {
        let mut budget = super::HdrBudget::default();
        for draw in 1..=4 {
            assert_eq!(budget.reserve(0, 32 << 20), Some(draw));
        }
        assert_eq!(budget.reserve(0, 1), None);
        assert_eq!(budget.reserve(1, 257 << 20), None);
        assert_eq!(budget.reserve(1, 256 << 20), Some(1));
        assert_eq!(budget.reserve(2, 1), None);
    }

    #[test]
    fn raw_hdr_writer_keeps_half_words_and_excludes_row_padding() {
        let path = std::env::temp_dir().join(format!("wombatvi-raw-hdr-{}.bin", std::process::id()));
        let before = [1, 0, 0xff, 0x7b, 0, 0x80, 1, 0x7e];
        let after = [0, 0x7c, 0, 0xfc, 0, 0x3c, 1, 0x80];
        let rows = [before.as_slice(), &[0xff; 8], after.as_slice()].concat();
        super::write_texel_rows(&path, &rows, 16, 8).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), [before, after].concat());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn rgba8_dump_preserves_packed_light_bytes_across_padded_rows() {
        let rows = [17, 34, 51, 192, 255, 255, 255, 255, 68, 85, 102, 7];
        let rgba = super::to_rgba(28, 1, 2, 8, &rows).unwrap();
        assert_eq!(rgba, [17, 34, 51, 192, 68, 85, 102, 7]);
        let exponent = |bytes: &[u8]| {
            (u32::from_le_bytes(bytes.try_into().unwrap()) >> 27) as i32 - 24
        };
        assert_eq!(exponent(&rgba[..4]), 0);
        assert_eq!(exponent(&rgba[4..]), -24);
        let png = super::rgba_png(1, 2, &rgba);
        assert_eq!(png[25], 6);
        let len = u32::from_be_bytes(png[33..37].try_into().unwrap()) as usize;
        let mut raw = [0; 10];
        let (decoded, rc) = zlib_rs::decompress_slice(&mut raw, &png[41..41 + len], Default::default());
        assert_eq!(rc, zlib_rs::ReturnCode::Ok);
        assert_eq!(decoded, [0, 17, 34, 51, 192, 0, 68, 85, 102, 7]);
    }

    /// CAPTURE.PREFLIGHT: the writer the dumps use records what it wrote and
    /// what it failed to write, and the probe tells a usable folder from one
    /// that cannot be made.
    #[test]
    fn capture_writer_records_written_and_failed_files() {
        let dir = std::env::temp_dir().join(format!("wombatvi-capture-fixture-{}", std::process::id()));
        super::probe_folder(&dir).expect("a temporary folder is writable");
        assert!(!dir.join(".wombatvi-capture-probe").exists(), "the probe file is removed");
        let png = super::rgba_png(1, 1, &[1, 2, 3, 4]);
        assert!(super::write_png(&dir, "fixture-ok", png.clone()));
        let missing = dir.join("no-such-folder");
        assert!(!super::write_png(&missing, "fixture-fail", png.clone()));
        let (written, failed) = super::take_files();
        let ok = dir.join("fixture-ok.png");
        assert!(written.contains(&ok.display().to_string()), "{written:?}");
        assert!(failed.iter().any(|f| f.contains("fixture-fail.png")), "{failed:?}");
        assert_eq!(std::fs::read(&ok).unwrap(), png);
        assert!(std::fs::read(&ok).unwrap().starts_with(b"\x89PNG\r\n\x1a\n"));
        // A path under a file cannot be a folder.
        assert!(super::probe_folder(&ok.join("sub")).is_err());
        std::fs::remove_file(&ok).unwrap();
        std::fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn crc_matches_the_png_check_value() {
        assert_eq!(super::crc32(b"IEND"), 0xae42_6082);
    }

    /// R16G16B16A16_UNORM is integers, not half floats; 89 is 10:10:10:2,
    /// not B8G8R8A8.
    #[test]
    fn unorm16_and_xr_bias_targets_decode_as_their_formats() {
        // Red 0x8000 (a half-float -0), green 0x4000, blue 0.
        let unorm16 = [0x00, 0x80, 0x00, 0x40, 0, 0, 0xff, 0xff];
        assert_eq!(super::to_rgba(11, 1, 1, 8, &unorm16), Some(vec![255, 127, 0, 255]));
        // Red 0x3ff, green 0x1ff, blue 0, alpha 3.
        let xr = (0x3ffu32 | 0x1ff << 10 | 3 << 30).to_le_bytes();
        assert_eq!(super::to_rgba(89, 1, 1, 4, &xr), Some(vec![255, 127, 0, 255]));
        // B8G8R8A8 still swaps to RGBA.
        assert_eq!(super::to_rgba(87, 1, 1, 4, &[1, 2, 3, 4]), Some(vec![3, 2, 1, 255]));
    }
}
