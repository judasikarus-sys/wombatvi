//! Texture contents the title writes itself (decision 0007, "Texture
//! memory"): streamed pages, layout-library copies, movie frames, glyph
//! atlases. Such a texture lives in console memory in its tiled layout;
//! before a submission samples its host copy, the memory is detiled into a
//! staging buffer when its content changed, and the staging buffer is
//! copied into the host texture.
//!
//! "Changed" means a page of the memory was written since the last detiling
//! ([`crate::watch`]), in write-watched memory; in physical-page views,
//! which cannot be watched, a content hash of the whole memory at every
//! submission that samples it.
//!
//! shortcut: a change detiles the whole texture, not the pages written.
//! Only textures read through descriptor tables are brought up to date
//! (directly indexed views are not known per draw); plane 0 is uploaded
//! (every mip and array slice), depth and stencil planes are not.

pub(crate) mod ahead;
pub(crate) mod generation;
pub(crate) mod owner;
#[cfg(feature = "hybrid-preload")]
pub(crate) mod plans;
pub(crate) mod registry;
#[cfg(test)]
mod layout_engine;
#[cfg(test)]
mod sampled_tests;
pub(crate) mod wtl;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use windows::Win32::Graphics::Direct3D12::*;

use crate::host::{HostList, host};
use crate::object::This;

macro_rules! once {
    ($($arg:tt)*) => {{
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| tracing::warn!($($arg)*));
    }};
}

/// A texture's upload state: the staging buffer laid out as the host
/// texture's subresources, and what was last detiled.
pub(crate) struct Staging {
    /// A buffer of its own, or the block [`Staging::piece`] is part of. Its
    /// COM reference is owned natively (P0.5: `wtr_com_init`/`wtr_com_drop`,
    /// `native/texture_registry`), as the host textures' are; Rust borrows it.
    buffer: crate::resource::NativeTexture,
    /// Where in `buffer` it begins (the footprints count from there).
    base: u64,
    /// Back in the pool with the last list that names it.
    _piece: Option<crate::pool::StagingPiece>,
    /// Its bytes.
    #[cfg(feature = "diagnostics")]
    size: u64,
    data: *mut u8,
    footprints: Vec<D3D12_PLACED_SUBRESOURCE_FOOTPRINT>,
    #[cfg(feature = "hybrid-preload")]
    detile_plans: std::sync::OnceLock<Vec<Option<Arc<wombatvi_formats::texture::DetilePlan>>>>,
    rows: Vec<u32>,
    /// TEXTURE.NUKE P0.3: the Fortran engine's layout of the title texture's
    /// first plane (`resource::native_layout`), addressable or not
    /// ([`Staging::native`]). The production source of sizes, levels, the
    /// description and the detile.
    layout: Box<wtl::WtlLayout>,
    /// The Rust layout of the same plane, made on first use only for a
    /// traced texture's reference walk (diagnostics). The hybrid plan is
    /// made by the Fortran engine ([`plans`], TEXTURE.NUKE P0.8).
    #[cfg(feature = "diagnostics")]
    reference: std::sync::OnceLock<Option<wombatvi_formats::texture::Layout>>,
    /// Mips per array slice, of the title's texture.
    mips: u32,
    /// The first of them that is read and uploaded
    /// (`crate::resource::held_only`), the one the host copy begins at, and
    /// the bytes of title memory read.
    first: u32,
    level0: u32,
    read: usize,
    /// Which host copy it uploads into, and what that is told to hold.
    serial: u64,
    holds: Arc<crate::resource::Holds>,
    /// Made by the pass over textures picked by index, for one upload
    /// ([`once`]): read when the list is submitted, and never looked at again.
    once: std::sync::atomic::AtomicBool,
    /// The staging buffer's bytes (counted by the native owner while its
    /// record lives: `owner::stats`).
    bytes: u64,
    memory: *const u8,
    last: Mutex<Last>,
    /// Whether the staging buffer was detiled since a submitted list last
    /// uploaded it, and whether one has uploaded it at all: a list records
    /// the upload only then. (Every list that sampled a title texture
    /// uploaded all of it again, changed or not: 5,411 subresource copies
    /// of 1,120 textures in one frame of run 18.)
    ///
    /// TEXTURE.NUKE P0.5: with whether the last detile failed part-way (then
    /// no complete generation is held and nothing is published), one word
    /// changed only by the C17 state machine ([`generation`]).
    generation: generation::Generation,
    /// TEXTURE.NUKE P0.6: when the last complete detile finished
    /// ([`publication_now_us`], never 0; 0: none waiting to be claimed).
    ready_us: std::sync::atomic::AtomicU64,
    /// When a list last recorded a use of it (`crate::host::moment`).
    used: std::sync::atomic::AtomicU64,
    /// How many bytes of the texture's memory were mapped when a list last
    /// recorded an upload of it ([`fill_unlocked`]; 0: not asked).
    expected: std::sync::atomic::AtomicU64,
    /// Levels on demand (`crate::tiles`): the texture's host copy was made
    /// without memory of its own when the staging buffer was made.
    on_demand: bool,
    /// For such a texture: the levels that were the title's at the last
    /// detiling (a bit a level; the staging buffer holds zeros for the
    /// others), and what that was judged by ([`Staging::judgement`]).
    detiled: std::sync::atomic::AtomicU32,
    judged: [std::sync::atomic::AtomicU64; 2],
    /// For such a texture: when an upload last left a held level without
    /// tiles (`crate::host::moment`, never 0; 0: none did). The upload is
    /// recorded again about a second later if the card has room by then
    /// ([`upload`]).
    waiting: std::sync::atomic::AtomicU64,
    /// Recorded for a one-shot decoration bake (`BAKING`): submission-time
    /// refresh must wait for title memory to stop remapping
    /// (`title_memory_reading`) instead of taking `no_wait()` /
    /// `refresh_unlocked()` or the 30-frame partial-read throttle.
    exact: std::sync::atomic::AtomicBool,
    /// TEXTURE.NUKE P0.5: its record in the C17 staging owner (`owner`),
    /// which owns this value: set once by `owner::make` before anyone else
    /// sees it, never changed. The owner's gate on it is the release window:
    /// every read of the title memory for this buffer holds it shared
    /// ([`Staging::read_gate`]), the title's release ([`forget`]) holds it
    /// exclusively and marks the record released, so a read under way ends
    /// before the memory can go and no read follows.
    record: std::sync::atomic::AtomicPtr<std::ffi::c_void>,
}

impl Staging {
    fn record(&self) -> *mut std::ffi::c_void {
        self.record.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// A read of the texture's memory begins: held until the value drops;
    /// `None` once the title released the texture (no read follows).
    fn read_gate(&self) -> Option<owner::ReadGate> {
        owner::read_begin(self.record())
    }

    /// Whether the title released the texture.
    #[cfg(test)]
    fn gone(&self) -> bool {
        owner::released(self.record())
    }
}

/// What a texture's staging buffer holds: the hash of the memory detiled
/// (memory not watched), or the write-watch asking it was detiled after.
#[derive(Default)]
struct Last {
    hash: Option<Digest>,
    asked: u64,
    /// The frame a partly mapped texture was last read in.
    partial: Option<u64>,
    /// Until this frame a guarded texture is hashed at every check: its
    /// first checks, and after the hash found a change the guard had not
    /// seen ([`hot_textures`]). 0: not checked under the guard yet.
    hot_until: u64,
    /// Linear planes the CPU writes ([`Staging::movie_plane`]): the digest of
    /// the memory at the last asking ([`Staging::plane_unchanged`]), the frame
    /// of that asking and what it found, how many askings in a row found it
    /// changed, and the frame until which it is taken as changing unasked.
    plane: Option<Digest>,
    plane_frame: u64,
    plane_same: bool,
    plane_changes: u32,
    plane_trust_until: u64,
}

/// Whether a linear plane the CPU writes is uploaded again only when its
/// memory changed (`VICTORY_PLANE_SAME=0`: by every list that uses it, every
/// frame, as before).
///
/// Every single-level linear R8 texture counts as such a plane (a video's
/// frames are), and each list that used one filled an upload buffer with all
/// of it when it was submitted, changed or not: in the profile of run
/// opt3-prof2 (a world cutscene, no video) a fifth of the submitting thread's
/// samples were `fill_plane`, and the frame line had 19 ms and 25 MB of
/// textures a frame.
fn plane_same() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::default_on("VICTORY_PLANE_SAME"))
}

/// Since the start: uploads of such planes recorded, uploads left out as the
/// memory was what the last asking found, and their bytes.
static PLANES: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];

/// Frames a guarded texture is hashed at every check from its first check,
/// and after the hash found a change the guard did not see.
const HOT_FRAMES: u64 = 64;

/// Whether a guarded texture whose memory the hash found changed although
/// the guard saw no write is hashed at every check for a while
/// ([`HOT_FRAMES`]), not every eighth frame. A title that writes such a
/// texture through another view of its pages (the guard sees none of it)
/// every frame, a video's frames in a ring of three, showed each one up
/// to eight frames late and in turns: the boot logo video and the loading
/// animation flickered between old and new pictures (fx-flicker run 1441:
/// the presented picture cycled through three, a new one every eight
/// frames). A texture also starts hot, for the ones written that way from
/// the start (the six-star screen of the first seconds, which the hash
/// never caught changing). `VICTORY_TEXTURE_HOT=0`: every eighth frame
/// only, as before.
fn hot_textures() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::default_on("VICTORY_TEXTURE_HOT"))
}

// SAFETY: the staging mapping is written only at submission, under
// `last`'s lock; the title memory is only read.
unsafe impl Send for Staging {}
// SAFETY: as above.
unsafe impl Sync for Staging {}

/// The buffer a texture the host writes is copied through into the texture
/// of a view the title placed in its memory ([`alias`]), by the view's
/// texture. Its size grows to the largest plan seen for that view.
struct Through {
    buffer: ID3D12Resource,
    bytes: u64,
}

// SAFETY: a device-local buffer only lists record copies with.
unsafe impl Send for Through {}
// SAFETY: as above.
unsafe impl Sync for Through {}

/// The copy buffers of [`alias`], by the placed view's texture.
static THROUGH: Mutex<Option<HashMap<usize, Arc<Through>>>> = Mutex::new(None);

/// RT.A3 tests: the copy buffer [`alias`] keeps for `placed` (its size, the buffer).
#[cfg(test)]
pub(crate) fn through_of(placed: This) -> Option<(u64, ID3D12Resource)> {
    let map = THROUGH.lock().unwrap_or_else(|e| e.into_inner());
    map.as_ref()?.get(&(placed as usize)).map(|t| (t.bytes, t.buffer.clone()))
}

#[cfg(test)]
thread_local! {
    /// RT.A3 tests: on this thread, a copy buffer [`alias`] has to make is
    /// not made, as on a card with no room left.
    pub(crate) static THROUGH_FAILS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// P0.5 tests: on this thread, staging buffers fail as on a card with
    /// no room: bit 1 the pool's piece, bit 2 a buffer of its own.
    pub(crate) static STAGING_FAILS: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

/// [`STAGING_FAILS`] bit `bit` is set on this thread (never outside tests).
#[inline]
fn staging_fails(bit: u8) -> bool {
    #[cfg(test)]
    return STAGING_FAILS.get() & bit != 0;
    #[cfg(not(test))]
    {
        let _ = bit;
        false
    }
}

/// Brings `placed`, the texture of a view the title placed in the memory of
/// `alias.source` (`crate::resource::alias_of`), up to date with what the
/// host wrote to that texture: every view level and layer the plan matched
/// is copied bit for bit from its target level and layer, through a buffer
/// (the host copies between two formats of one element size in no other
/// way), by the native executor (RT.A3.C, `native/texture_alias`). Recorded
/// the first time the list reads the view and again whenever the list used
/// the source in another way since (wrote it, or read it itself). A plan
/// that is not complete is recorded after the list's upload of the view from
/// title memory (the caller's order), so the host's texels come last. Leaves
/// `placed` in the copy destination state, as [`upload`] does. False if no
/// copy can be made: the caller fills the texture from title memory.
pub(crate) fn alias(list: &HostList, placed: This, alias: &crate::resource::Alias) -> bool {
    const TARGET_OR_UNORDERED: u32 = 0x4 | 0x8;
    const COPY_DEST: u32 = 0x400;
    const COPY_SOURCE: u32 = 0x800;
    let source = alias.source;
    // (All of its levels: the copy is level by level.)
    crate::resource::want_level(placed, 0);
    let (Some(to), Some(from)) = (crate::resource::host_resource(placed), crate::resource::host_resource(source)) else {
        return false;
    };
    let Some(host) = host() else { return false };
    let Some(measured) = registry::alias_copy(&host.device, None, from, to, None, &alias.copies) else {
        return false;
    };
    if measured.rejected > 0 {
        static SAID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        if SAID.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 16 {
            tracing::warn!(view = ?placed, texture = ?source, rejected = measured.rejected, copies = measured.copies, "alias copy: planned levels or layers the host textures cannot copy as planned (footprints differ, multisampled or depth); they keep what they had");
        }
    }
    if measured.copies == 0 {
        return false;
    }
    let through = {
        let mut map = THROUGH.lock().unwrap_or_else(|e| e.into_inner());
        let map = map.get_or_insert_with(HashMap::new);
        match map.get(&(placed as usize)) {
            Some(through) if through.bytes >= measured.bytes => through.clone(),
            _ => {
                #[cfg(test)]
                if THROUGH_FAILS.get() {
                    return false;
                }
                let Some(buffer) = host.uav_buffer(measured.bytes) else {
                    return false;
                };
                crate::host::name(&buffer, || format!("alias copy {placed:?} from {source:?}"));
                tracing::info!(
                    view = ?placed,
                    texture = ?source,
                    copies = measured.copies,
                    parts = alias.copies.len(),
                    bytes = measured.bytes,
                    "a view placed in the memory of a texture the host writes: read from that texture by a copy on the host"
                );
                let through = Arc::new(Through { buffer, bytes: measured.bytes });
                map.insert(placed as usize, through.clone());
                through
            }
        }
    };
    // Its own key: the view's upload from title memory takes the view's
    // first use in the list.
    let first = list.first_use(1 << 62 | (placed as usize) << 4);
    // The source's first use in the list records nothing (its prelude
    // brings it to the state); a use in another way since the last copy
    // shows as a change of state.
    let before = list.transition(source, COPY_SOURCE).map(|(texture, before)| {
        let state = crate::host::legal_state(texture, COPY_SOURCE);
        let barrier = crate::host::transition(texture, D3D12_RESOURCE_STATES(before as i32), D3D12_RESOURCE_STATES(state as i32));
        // SAFETY: an open list and a live texture.
        unsafe { list.list.ResourceBarrier(&[barrier]) };
        before
    });
    if !first && before.is_none() {
        return true;
    }
    card_writes(list, placed, to, None);
    crate::list::ensure_state(list, placed, COPY_DEST);
    #[cfg(feature = "diagnostics")]
    list.note_op(|| format!("alias copy of {source:?} into {placed:?}"));
    let recorded = registry::alias_copy(&host.device, Some(&list.list), from, to, Some((&through.buffer, through.bytes)), &alias.copies);
    list.keep(&through.buffer);
    // A draw that also writes the source (a view of it handled before
    // this one) needs it in that state again; the next read of the alias
    // then copies once more, as it must after a write.
    if let Some(before) = before
        && before & TARGET_OR_UNORDERED != 0
    {
        crate::list::ensure_state(list, source, before);
    }
    recorded.is_some_and(|r| r.copies > 0)
}
/// Whether a texture refresh that finds the runtime remapping title memory
/// goes on without waiting for it (`VICTORY_TEXTURE_NO_WAIT=1`; off by
/// default).
///
/// A texture whose memory is all mapped is read in place, under a lock
/// the runtime takes alone while it changes a mapping
/// (`crate::watch::title_memory_reading`), so that no page goes away under
/// the read. While the world streams in the runtime remaps all the time,
/// and each of the frame's 150-360 refreshes waited for it: runs 99-101
/// have 4, 15 and 16 frame lines with over 300 ms of "textures", up to
/// 3,708 ms, and on every one of them the wait for this lock is the whole
/// of it (1,345 of 1,381 ms; 3,630 of 3,708; the write-watch askings 3-12
/// ms, the texture's own lock 0).
///
/// With the switch the refresh asks for the lock without waiting. If the
/// runtime has it, the texture is read through the kernel instead, which
/// needs no lock: it fails if a page is not there, and then the texture is
/// left as it is and read at its next refresh, a frame later. A read
/// through the kernel costs about 0.6 ms a megabyte against 0.3 in place.
///
/// What changes for the picture: a texture that arrives while the runtime
/// is remapping may show a frame later. A staging buffer that holds nothing
/// yet is filled with what is there all the same ([`fill_unlocked`]): a list
/// has recorded the upload from it by then.
fn no_wait() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::on("VICTORY_TEXTURE_NO_WAIT"))
}

/// Whether a refresh that does not wait ([`no_wait`]) and finds a page
/// missing fills a staging buffer that was never filled from the pages that
/// are there (`VICTORY_TEXTURE_FILL=0`: it was left as it was made).
///
/// Left for the next refresh, it was uploaded as it was: the upload is
/// recorded before the refresh, and a texture picked by index has no next
/// refresh (its staging buffer goes with the upload). A texture the title
/// holds only the smaller levels of is never all there, so whenever the
/// runtime was remapping at that moment, its levels became zeros on the
/// card, good ones too: of 16,135 textures a recorded frame's slots show,
/// 2,382 had zeros in the first level shown; 137 of that frame's 787 repeated
/// uploads put zeros over a filled level (run pic1-1; 68,700 refreshes left
/// in the 150 s of world of run play1).
fn fill_unlocked() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::default_on("VICTORY_TEXTURE_FILL"))
}

/// Since the last frame-rate line, with [`no_wait`]: refreshes that read
/// through the kernel because title memory was being remapped, and those
/// left for the next refresh because a page was not there; staging buffers
/// filled from the pages there ([`fill_unlocked`]), and of them those that
/// got less than was mapped (their slots are looked at again).
pub(crate) static UNLOCKED: [std::sync::atomic::AtomicU64; 4] = [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// Since the last frame-rate line, exact refreshes (for a bake) that found
/// the runtime remapping title memory ([`exact_unlocked`]): read whole
/// through the kernel without waiting, and those that had to wait (a page
/// was not there).
pub(crate) static EXACT_UNLOCKED: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// Whether an exact refresh (the uploads before a bake, `BAKING`) that
/// finds the runtime remapping title memory first reads the texture whole
/// through the kernel, and waits for the remapping to end only if a page of
/// it is not there (`VICTORY_EXACT_NO_WAIT=0`: it always waits, as before).
/// A read through the kernel that succeeds got every byte as title memory
/// holds it at that moment, which is what waiting gave; it fails, rather
/// than reading something else, where a page is away. Waiting made the
/// texture refreshes of a cutscene second 866 ms a frame, 808 of them
/// waiting for title memory to hold still (diag run of 2026-11-26 15:58,
/// with `VICTORY_TEXTURE_NO_WAIT=1`, where only exact refreshes wait).
fn exact_unlocked() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::default_on("VICTORY_EXACT_NO_WAIT"))
}

/// Since the last frame-rate line, of texture refreshes on every thread, in
/// microseconds: waiting for the texture's own lock (another thread is
/// refreshing the same texture), asking the write watch and the guards,
/// waiting for title memory to hold still (the lock the runtime takes
/// alone while it remaps, `crate::watch::title_memory_reading`), and the
/// refreshes in all.
///
/// While the world streams in, the frame line's "textures" is seconds a
/// frame in some runs and tenths in others for the same megabytes (2,566
/// ms for 110 MB in run 93, 314 ms for 132 MB in run 91; before these
/// counters, runs 81, 83, 85 and 94 each had lines of 1.5-2.9 s), and the
/// submitting thread is not running while it lasts (run 93: 240-310 ms of
/// its own time a frame beside 1,100-1,800 ms of "textures"): it waits.
/// These say for what.
pub(crate) static REFRESH_WAITS: [std::sync::atomic::AtomicU64; 6] = [const { std::sync::atomic::AtomicU64::new(0) }; 6];
pub(crate) static DIRECT_WATCHED_BYTES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// `f`'s result, its time added to [`REFRESH_WAITS`]' place `slot`.
fn waited<T>(slot: usize, f: impl FnOnce() -> T) -> T {
    let started = std::time::Instant::now();
    let out = f();
    REFRESH_WAITS[slot].fetch_add(started.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
    out
}

thread_local! {
    /// Room to read a texture's memory into: one buffer per submitting
    /// thread. Each texture kept its own, a second copy in memory of every
    /// write-watched or partly mapped texture ever sampled, for the run.
    static READ: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

thread_local! {
    static TEXTURE_WRITES: std::cell::RefCell<Vec<(usize, u64)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

// A sparse all-zero read leaves staging alone. Publishing that digest would
// cause an identical fully mapped read to skip replacing the old bytes.
fn note_partial_bytes(last: &mut Option<Digest>, hash: Digest, bytes: &[u8]) -> bool {
    if *last == Some(hash) || bytes.iter().all(|&byte| byte == 0) {
        return false;
    }
    *last = Some(hash);
    true
}

fn texture_writes_since(start: usize, size: usize, guarded: bool, after: u64) -> Option<(u64, bool)> {
    TEXTURE_WRITES.with_borrow_mut(|written| {
        let now = crate::watch::writes_into(start, start + size, guarded, written)?;
        let changed = written.iter().any(|&(_, stamp)| stamp > after);
        if written.capacity() > 4096 {
            *written = Vec::new();
        }
        Some((now, changed))
    })
}

fn refresh_profile() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::on("VICTORY_TEXTURE_REFRESH_PROFILE"))
}

fn refresh_phase<T>(slot: usize, f: impl FnOnce() -> T) -> T {
    if refresh_profile() { waited(slot, f) } else { f() }
}

/// Calls `f` with `size` bytes of this thread's read buffer (their
/// contents are whatever the last texture left).
fn with_read<R>(size: usize, f: impl FnOnce(&mut [u8]) -> R) -> R {
    READ.with(|read| {
        let mut read = read.borrow_mut();
        if read.len() < size {
            read.resize(size, 0);
        }
        f(&mut read[..size])
    })
}

/// Whether a texture all of whose memory is mapped is read through the
/// kernel's copy instead of in place (`VICTORY_TEXTURE_COPY=1`; off by
/// default). Round 3 of the memory work read every such texture that way
/// to be safe from pages taken away under the read; it cost 0.6 ms per MB
/// against 0.3 in place (90-105 ms a frame while the world streams in, runs
/// 72 and 73, against 20-40), and both runs with it lost the graphics
/// device, for a reason not found. The read in place is safe now for
/// another reason (`crate::watch::title_memory_reading`); this switch is
/// left to tell whether the copy was what lost the device.
fn through_copy() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::on("VICTORY_TEXTURE_COPY"))
}

/// Calls `f` with the `size` bytes of title memory at `memory`, read
/// through the kernel into this thread's read buffer; pages that are not
/// there read as zeros. The bytes are those a read in place would see.
fn with_title<R>(memory: *const u8, size: usize, f: impl FnOnce(&[u8]) -> R) -> R {
    with_read(size, |read| {
        refresh_phase(4, || crate::host::copy_mapped(read.as_mut_ptr(), memory, size, false));
        f(read)
    })
}

/// Reads directly from committed guest pages while the runtime cannot remap them.
fn with_pinned_source<R>(memory: *const u8, size: usize, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
    if memory.is_null() || size == 0 {
        return None;
    }
    let _mapped = waited(2, crate::watch::title_memory_reading_now)?;
    if !crate::watch::soft_runs(memory as usize, size).is_empty()
        || !committed_there(memory, size)
    {
        return None;
    }
    // SAFETY: the committed guest bytes stay mapped under the read guard.
    Some(f(unsafe { std::slice::from_raw_parts(memory, size) }))
}

/// The bytes of staging buffers alive (also those only a list still holds),
/// as the C17 staging owner counts them ([`owner`]).
pub(crate) fn live_staging_bytes() -> u64 {
    owner::stats()[1]
}

#[cfg(feature = "hybrid-preload")]
pub(crate) static RAM_UPLOAD_STATS: [std::sync::atomic::AtomicU64; 2] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// For the memory line: staging buffers alive, their bytes, and how many
/// of them their texture still has (the others wait for a list's reset).
#[cfg(feature = "diagnostics")]
pub(crate) fn memory() -> [u64; 3] {
    owner::stats()
}

/// Staging buffers let go as idle since the start, and their bytes.
static LET_GO: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// For the memory line: staging buffers let go as idle, and their bytes.
#[cfg(feature = "diagnostics")]
pub(crate) fn let_go() -> [u64; 2] {
    use std::sync::atomic::Ordering::Relaxed;
    [LET_GO[0].load(Relaxed), LET_GO[1].load(Relaxed)]
}

/// Lets go of the staging buffers no list recorded a use of for `IDLE_MS`
/// and `IDLE_FRAMES` frames and no list holds: a staging buffer is system memory the size of its
/// texture, kept so that an unchanged texture is not uploaded again, and
/// those of textures no longer sampled were kept for the run (2,246 of
/// them, 2.1 GB, at the end of run 24). The next list that samples such a
/// texture makes a staging buffer anew, detiles and uploads once more.
/// Called before a submission starts, by the thread that submits.
pub(crate) fn let_go_idle() {
    use std::sync::atomic::Ordering::Relaxed;
    const IDLE_FRAMES: u64 = 4;
    if owner::stats()[2] == 0 {
        return;
    }
    let idle_ms = crate::host::ram_idle_ms(crate::residency::headroom());
    // A list that recorded an upload or a check holds the staging until it
    // is reset: one only the table holds is named by no list, recorded or
    // running (the C17 owner looks at its count under the table's lock).
    let (went, bytes) = owner::sweep(|s| crate::host::long_ago(s.used.load(Relaxed), idle_ms, IDLE_FRAMES));
    LET_GO[0].fetch_add(went, Relaxed);
    LET_GO[1].fetch_add(bytes, Relaxed);
    if went > 0 {
        crate::host::trail(|| format!("sweep: {went} staging buffers of textures let go ({} KiB), held by no list", bytes >> 10));
    }
}

/// A host copy or resolve writes `resource`: its contents are on the host,
/// not in title memory, which stays as it was. Recorded in the native
/// registry ([`registry`]) with where its title memory is, for placed views
/// the title reads that memory through ([`placed_in_host_written`]), and a
/// new write epoch.
pub(crate) fn host_written(resource: This) {
    let id = resource as usize;
    if registry::flags(id) & registry::HOST_WRITTEN == 0 {
        let (start, bytes, shape) = crate::resource::texture_memory(resource)
            .map(|(at, desc)| {
                // SAFETY: 56 bytes in the description's layout.
                let words = unsafe { std::ptr::from_ref(&desc).cast::<[u32; 14]>().read_unaligned() };
                let bytes = if at.is_null() { 0 } else { crate::resource::placed_bytes(&words).unwrap_or(0) };
                (at as u64, bytes, Some(crate::resource::registry_shape(&desc)))
            })
            .unwrap_or((0, 0, None));
        registry::mark(id, start, bytes, registry::HOST_WRITTEN, shape.as_ref());
    }
    registry::wrote(id);
    // An upload ahead of older title bytes must not land after this write.
    ahead::written(resource);
}

/// A texture the title placed at `address` (description words `desc`) was
/// made: says so once if it lies in the memory of a texture the host
/// copied into ([`host_written`]; the newest written when several do). Its
/// own host copy is filled from title memory, which the copy never reached:
/// the copied texels are on the card in the other texture, where no shader
/// that reads this view finds them.
pub(crate) fn placed_in_host_written(address: u64, desc: &[u32; 14]) {
    if let Some(hit) = registry::containing(address, registry::HOST_WRITTEN, false) {
        static SAID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        if SAID.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 200 {
            let s = hit.shape;
            tracing::warn!(
                view_address = format_args!("{address:#x}"),
                view_offset = address - hit.start,
                view_width = desc[4],
                view_height = desc[6],
                view_layers_levels = format_args!("{:#x}", desc[7]),
                view_format = desc[8],
                copied_address = format_args!("{:#x}", hit.start),
                copied_bytes = hit.bytes,
                copied_width = s.width,
                copied_height = s.height,
                copied_layers = s.layers,
                copied_levels = s.levels,
                copied_format = s.format,
                "HERO LEAD: a placed texture view lies in the memory of a texture the host copied into: it is filled from title memory, which the copy never reached"
            );
        }
    }
}

/// Whether the host GPU wrote `resource` by a copy or resolve
/// ([`host_written`]): its host copy cannot be made again from title
/// memory.
pub(crate) fn host_wrote(resource: usize) -> bool {
    registry::flags(resource) & registry::HOST_WRITTEN != 0
}

/// The title released a resource. (Its registry records went first, in
/// `Drop for Resource`: its memory may be given to other textures now; run
/// 177's "HERO LEAD" lines were mostly views in memory a released texture
/// had held.)
pub(crate) fn forget(resource: usize) {
    #[cfg(feature = "diagnostics")]
    crate::capture::native::placed_gone(resource);
    // The C17 owner takes the record out of its table, waits for a read of
    // the memory under way (outside the table's lock), and no read follows.
    owner::forget(resource);
    let mut through = THROUGH.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(through) = through.as_mut() {
        through.remove(&resource);
    }
}

/// Whether `resource`'s host copy takes its contents from title memory:
/// a texture the host GPU does not render to or write.
pub(crate) fn title_written(texture: &ID3D12Resource) -> bool {
    const TARGET_DEPTH_UNORDERED: i32 = 0x7;
    // SAFETY: a live resource.
    unsafe { texture.GetDesc() }.Flags.0 & TARGET_DEPTH_UNORDERED == 0
}

/// Records, once per list, the copy of `resource`'s staging buffer into
/// its host copy, and the detiling that refreshes the staging buffer at
/// submission if the memory changed. Leaves the texture in the copy
/// destination state.
pub(crate) fn upload(list: &HostList, resource: This, _texture: &ID3D12Resource) {
    upload_from(list, resource, 0);
}

thread_local! {
    /// The thread records uploads for a draw that bakes from them.
    pub(crate) static BAKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The thread records the upload of a texture picked by index, of which
    /// that many bytes were found mapped just now (`u64::MAX`: not asked).
    pub(crate) static PICKING: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// Whether a staging buffer made for one upload of a texture picked by index
/// is filled without asking the write watch and the guards
/// (`VICTORY_TEXTURE_ONCE=0`: with, as before). What they say is for the next
/// refresh, and there is none: the buffer goes with the upload. Asking guards
/// the texture's blocks (a change of protection, under the lock every other
/// refresh wants), and the title's next write there faults to open them.
fn once() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::default_on("VICTORY_TEXTURE_ONCE"))
}

/// A 128-bit digest of `bytes`, to tell a texture's memory changed: four
/// lanes of folded multiplications over 64 bytes at a time. (Not a
/// cryptographic one, which took 0.27 ms a megabyte, four times the detiling
/// it was to spare; nobody makes up textures to collide.)
pub(crate) fn digest(bytes: &[u8]) -> Digest {
    const K: [u64; 8] = [
        0xa076_1d64_78bd_642f,
        0xe703_7ed1_a0b4_28db,
        0x8ebc_6af0_9c88_c6e3,
        0x5899_65cc_7537_4cc3,
        0x1d8e_4e27_c47d_124f,
        0xeb44_acca_b455_d165,
        0x9e37_79b9_7f4a_7c15,
        0xc2b2_ae3d_27d4_eb4f,
    ];
    let fold = |a: u64, b: u64| {
        let p = u128::from(a) * u128::from(b);
        p as u64 ^ (p >> 64) as u64
    };
    let word = |b: &[u8]| {
        let mut w = [0; 8];
        w[..b.len()].copy_from_slice(b);
        u64::from_le_bytes(w)
    };
    let mut lanes = [K[0], K[1], K[2], K[3]];
    let mut step = |block: &[u8; 64]| {
        for (i, lane) in lanes.iter_mut().enumerate() {
            let a = word(&block[16 * i..16 * i + 8]);
            let b = word(&block[16 * i + 8..16 * i + 16]);
            // (What went in is added again: a product with a factor of zero
            // forgets neither the lane nor the block.)
            *lane = fold(a ^ K[4 + i], b ^ *lane).wrapping_add(a.rotate_left(23) ^ lane.rotate_left(41)) ^ b;
        }
    };
    let mut blocks = bytes.chunks_exact(64);
    for block in &mut blocks {
        step(block.try_into().unwrap_or(&[0; 64]));
    }
    let rest = blocks.remainder();
    let mut last = [0u8; 64];
    last[..rest.len()].copy_from_slice(rest);
    step(&last);
    let len = bytes.len() as u64;
    let low = fold(lanes[0] ^ K[1], lanes[1] ^ len) ^ fold(lanes[2] ^ K[3], lanes[3] ^ K[5]);
    let high = fold(lanes[0].rotate_left(32) ^ K[6], lanes[2] ^ len) ^ fold(lanes[1].rotate_left(32) ^ K[7], lanes[3] ^ K[2]);
    Digest(u128::from(low) << 64 | u128::from(high))
}

/// See [`digest`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Digest(u128);

/// [`upload`] of the levels from `first` on, the ones a view shows: of a
/// texture the title placed there may be no memory of the larger ones, and
/// what lies there is another texture's. (After victory-amd 4436f8f1.)
/// Whether `list` has recorded [`upload_from`]'s upload of `resource`
/// from level `first` (or been asked to: see [`UPLOAD_STAGED`]).
pub(crate) fn upload_listed(list: &HostList, resource: This, first: u32) -> bool {
    let first = if crate::resource::held_only() { first } else { 0 };
    list.used(upload_key(resource, first))
}

/// The key [`upload_from`] asks `HostList::first_use` with.
fn upload_key(resource: This, first: u32) -> usize {
    1 << 63 | (resource as usize) << 4 | first as usize & 15
}

thread_local! {
    /// Set by [`upload_from`] when it found or made the texture's staging
    /// buffer (its upload is recorded or checked at submission): for a
    /// caller that must know the upload happened.
    pub(crate) static UPLOAD_STAGED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn upload_from(list: &HostList, resource: This, first: u32) {
    let first = if crate::resource::held_only() { first } else { 0 };
    // shortcut: a texture the host copied into keeps the host's contents
    // even if the title later writes its memory too.
    if host_wrote(resource as usize) {
        return;
    }
    // Once a list for each first level; not again for one that the list's
    // upload of larger ones held too.
    if !list.first_use(upload_key(resource, first)) {
        return;
    }
    if !list.first_use(resource as usize) && staged_from(resource) <= first {
        return;
    }
    let Some(copy) = crate::resource::host_copy(resource) else {
        return;
    };
    let texture = &copy.texture;
    ahead::listed(&copy);
    let Some(staging) = staging(resource, &copy, first) else {
        return;
    };
    UPLOAD_STAGED.set(true);
    use std::sync::atomic::Ordering::Relaxed;
    let baking = BAKING.get();
    if baking {
        staging.exact.store(true, Relaxed);
    }
    let picking = PICKING.get();
    if picking.is_none() {
        // A draw samples it through a table: kept and checked from here on.
        staging.once.store(false, Relaxed);
        // Real demand for the native plan's prediction (P0.6).
        ahead::demanded(resource as usize, copy.serial);
    }
    staging.used.store(crate::host::moment(), Relaxed);
    // Levels on demand: a view of the texture now starts at another
    // level, or another texture now starts inside its span, with no byte
    // of its memory changed. The levels are judged anew: detiled again at
    // this list's submission, and uploaded by this list.
    if staging.on_demand && staging.judgement() != staging.judged() {
        staging.forget();
        staging.generation.mark_dirty();
    }
    // Levels on demand: the last upload left a held level without tiles
    // (the card had no room, or no heap could be had), and nothing else
    // would record an upload again until the title writes the texture: the
    // level stayed empty, the texture blurred or black. Asked again about
    // once a second, and only when the card has room; the staging buffer
    // still holds the level's bytes.
    if staging.on_demand {
        let since = staging.waiting.load(Relaxed);
        if since != 0 && crate::host::long_ago(since, 1000, 2) {
            if crate::resource::room_lately() {
                staging.waiting.store(0, Relaxed);
                staging.generation.mark_dirty();
                crate::tiles::STATS[10].fetch_add(1, Relaxed);
            } else {
                staging.waiting.store(crate::host::moment().max(1), Relaxed);
            }
        }
    }
    // The video decoder cycles CPU-written linear plane buffers. Keep a
    // dedicated per-list upload buffer through the list's GPU fence so
    // concurrent frames never overwrite each other or stall on staging hashes.
    if staging.movie_plane() {
        let (at, len) = staging.memory();
        let footprint = staging.footprints[0].Footprint;
        let pitch = footprint.RowPitch as usize;
        let bytes = pitch * staging.rows[0] as usize;
        // Its memory is what it was when a list last recorded its upload:
        // the host copy holds these bytes.
        if plane_same() && staging.generation.uploaded() && staging.plane_unchanged() {
            let n = PLANES[1].fetch_add(1, Relaxed) + 1;
            PLANES[2].fetch_add(bytes as u64, Relaxed);
            if n == 1 || n.is_multiple_of(20_000) {
                tracing::info!(
                    left_out = n,
                    mb = PLANES[2].load(Relaxed) >> 20,
                    uploaded = PLANES[0].load(Relaxed),
                    "linear planes the CPU writes: uploads left out as their memory had not changed (VICTORY_PLANE_SAME=0: all made)"
                );
            }
            return;
        }
        PLANES[0].fetch_add(1, Relaxed);
        let plane = staging.clone();
        let Some(source) = list.plane_upload(bytes as u64, (at, len), move |dst| {
            fill_plane(plane.native(), at, len, dst, bytes, pitch);
        }) else {
            once!("no upload buffer for a CPU-written movie plane");
            return;
        };
        record_upload(list, resource, texture, &staging, &source, 0);
        staging.generation.plane_uploaded();
        return;
    }
    // With `VICTORY_PRELUDE_UPLOADS=1`: whether to upload is decided when
    // the list is submitted, after the check that refreshes the staging
    // buffer, and the copy goes on the list's prelude ([`PreludeUpload`]).
    if prelude_uploads() && !baking {
        if no_wait() && fill_unlocked() {
            let there = match picking {
                Some(there) if there != u64::MAX => there,
                _ => mapped_bytes(staging.memory, staging.read),
            };
            staging.expected.store(there, Relaxed);
        }
        let on_demand = if staging.on_demand { crate::resource::host_tiled(resource) } else { None };
        list.defer_prelude_upload(PreludeUpload { staging, copy, on_demand });
        return;
    }
    // The host texture has the staging buffer's contents: only the check
    // at submission is left, and what it finds changed the next list that
    // samples the texture uploads (a frame late where every list of the
    // frame was recorded before that check). During a one-shot bake we
    // always record the copy so any change found at submission lands in
    // VRAM before the bake draw executes.
    // An incomplete generation (a detile failed part-way) is never copied;
    // the check at submission refreshes the buffer, and a list that uses the
    // texture after a complete detile uploads it.
    if staging.generation.skip_record(baking) {
        #[cfg(feature = "diagnostics")]
        crate::copystat::add(crate::copystat::C::TexSkipped, 1);
        list.defer_texture(staging);
        return;
    }
    #[cfg(feature = "diagnostics")]
    crate::copystat::add(crate::copystat::C::TexUploads, 1);
    if no_wait() && fill_unlocked() {
        let there = match picking {
            Some(there) if there != u64::MAX => there,
            _ => mapped_bytes(staging.memory, staging.read),
        };
        staging.expected.store(there, Relaxed);
    }
    record_upload(list, resource, texture, &staging, &staging.buffer, staging.base);
    // When the list is submitted, its copy takes what the staging buffer
    // holds by then: noted before the check below, which sets `dirty`
    // again if it detiles (the next list then uploads once more).
    {
        let staging = staging.clone();
        list.defer_host(move || {
            staging.generation.published();
        });
    }
    // A host copy that took the place of one with fewer levels: the slots
    // that show that one are made again once this upload has run.
    if staging.first == staging.level0 && copy.grown.swap(false, Relaxed) {
        let start = staging.memory as u64;
        list.defer_host(move || crate::descriptor::host::levels_changed_after(start));
    }
    let noted = staging.clone();
    // Levels on demand (`crate::tiles`): after the check below, in the
    // order of this list's steps, and before the list is executed, the
    // levels the staging buffer holds as the title's are given the card's
    // memory if they have none. The list copies every level, so each one
    // given here is written whole by it (the rest are copies into no
    // memory, which the card drops).
    let on_demand = if staging.on_demand { crate::resource::host_tiled(resource) } else { None };
    let Some(on_demand) = on_demand else {
        // Once per submission however many of its lists sample the texture.
        list.defer_texture(staging);
        // Then what the list's copy puts in the host copy is known.
        list.defer_host(move || noted.note_held());
        return;
    };
    list.defer_texture(staging.clone());
    list.defer_host(move || {
        let waiting = on_demand.uploaded(staging.detiled.load(Relaxed), staging.memory as u64);
        staging.waiting.store(if waiting { crate::host::moment().max(1) } else { 0 }, Relaxed);
        // A texture picked by index has no staging buffer after this
        // upload: its slots are made due again by the texture pass.
        if waiting {
            crate::descriptor::host::levels_waiting(staging.memory as u64);
        }
    });
}

/// Whether title textures that lists sample are uploaded on each list's
/// prelude at submission, when the check that refreshes the staging buffer
/// has run, if it changed or was never uploaded (`VICTORY_PRELUDE_UPLOADS=1`;
/// off: the list records the upload when it samples the texture, if the
/// staging buffer was changed then, as before; bakes and movie planes keep
/// that either way).
///
/// Ported from Belobug/VIctory-Belobug-AMD 5d6bd84 ("Upload title textures
/// in submission prelude to fix frame-order & flickering"), where it is the
/// only way. Recorded when the list samples a texture, an upload is left out
/// if the staging buffer held what the host copy holds at that moment; the
/// check at submission may then find the memory changed and detile it, and
/// only the next list that samples the texture uploads that: a frame late
/// when every list of the frame was recorded before the check (a ring of
/// video buffers then shows an old picture, a texture streamed in shows the
/// last one for a frame). Decided at submission, the copy takes what the
/// check found, in the submission that samples it. A candidate of the
/// flicker at scene loads (analysis 6.12).
pub(crate) fn prelude_uploads() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::on("VICTORY_PRELUDE_UPLOADS"))
}

/// A title texture a list samples, its upload decided at the list's
/// submission ([`prelude_uploads`]): its staging buffer, its host copy (both
/// held by the list until it is reset), and its levels on demand. (Ported
/// from Belobug/VIctory-Belobug-AMD 5d6bd84, without its texture store's
/// prefill, which this tree does not have.)
#[derive(Clone)]
pub(crate) struct PreludeUpload {
    staging: owner::Staged,
    pub(crate) copy: Arc<crate::resource::HostTexture>,
    on_demand: Option<crate::resource::OnDemand>,
}

impl PreludeUpload {
    /// The staging buffer, for the submission's check (`Step::Texture`).
    pub(crate) fn staging(&self) -> owner::Staged {
        self.staging.clone()
    }

    /// On the submitting thread, once the check that refreshes the staging
    /// buffer has run for this submission: `Some(first upload)` if the
    /// list's prelude records the copy into the host texture, with what the
    /// list's own upload noted when it was recorded (a host copy grown, the
    /// levels on demand given memory, what the host copy holds).
    pub(crate) fn finish_refresh(&self) -> Option<bool> {
        use std::sync::atomic::Ordering::Relaxed;
        let Some(first_upload) = self.staging.generation.claim() else {
            #[cfg(feature = "diagnostics")]
            crate::copystat::add(crate::copystat::C::TexSkipped, 1);
            return None;
        };
        note_publication(self.staging.ready_us.swap(0, Relaxed));
        #[cfg(feature = "hybrid-preload")]
        if !first_upload && crate::residency::texture_ram_stats_enabled() {
            RAM_UPLOAD_STATS[1].fetch_add(1, Relaxed);
        }
        #[cfg(feature = "diagnostics")]
        crate::copystat::add(crate::copystat::C::TexUploads, 1);
        // A host copy that took the place of one with fewer levels: the slots
        // that show that one are made again once this upload has run.
        if self.staging.first == self.staging.level0 && self.copy.grown.swap(false, Relaxed) {
            crate::descriptor::host::levels_changed_after(self.staging.memory as u64);
        }
        // Levels on demand (`crate::tiles`): the held levels the staging
        // buffer holds as the title's are given the card's memory before the
        // prelude copies into them; else what the host copy now holds is
        // noted.
        match &self.on_demand {
            Some(on_demand) => {
                let waiting = on_demand.uploaded(self.staging.detiled.load(Relaxed), self.staging.memory as u64);
                self.staging.waiting.store(if waiting { crate::host::moment().max(1) } else { 0 }, Relaxed);
                // A texture picked by index has no staging buffer after this
                // upload: its slots are made due again by the texture pass.
                if waiting {
                    crate::descriptor::host::levels_waiting(self.staging.memory as u64);
                }
            }
            None => self.staging.note_held(),
        }
        Some(first_upload)
    }

    /// Records the copy of the staging buffer into the host texture on
    /// `list` (the prelude), the host texture in the copy destination state.
    pub(crate) fn record(&self, list: &ID3D12GraphicsCommandList) {
        let texture = &self.copy.texture;
        #[cfg(feature = "hybrid-preload")]
        if crate::residency::texture_ram_stats_enabled() {
            RAM_UPLOAD_STATS[0].fetch_add(self.staging.bytes, std::sync::atomic::Ordering::Relaxed);
        }
        // The staging buffer lives as long as `self.staging`, which the
        // list's steps hold until it is reset.
        for (i, footprint) in self.staging.footprints.iter().enumerate() {
            let to = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: a borrowed pointer the location never releases.
                pResource: unsafe { std::mem::transmute_copy(texture) },
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    SubresourceIndex: self.staging.first - self.staging.level0 + i as u32,
                },
            };
            let from = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: as above.
                pResource: unsafe { std::mem::transmute_copy(&*self.staging.buffer) },
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: self.staging.base + footprint.Offset,
                        ..*footprint
                    },
                },
            };
            // SAFETY: an open list; both locations name live resources.
            unsafe { list.CopyTextureRegion(&to, 0, 0, 0, &from, None) };
        }
    }
}

fn record_upload(
    list: &HostList,
    resource: This,
    texture: &ID3D12Resource,
    staging: &Staging,
    source: &ID3D12Resource,
    base: u64,
) {
    const COPY_DEST: u32 = 0x400;
    // A texture cut from a block may lie where another did: what the card
    // holds of that one is done with before the first upload into this one.
    // (Not one in the PC's memory: `crate::host::in_card_heap`.)
    if crate::pool::on() && !staging.generation.uploaded() && crate::host::in_card_heap(texture) {
        let aliasing = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_ALIASING,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Aliasing: std::mem::ManuallyDrop::new(D3D12_RESOURCE_ALIASING_BARRIER {
                    pResourceBefore: std::mem::ManuallyDrop::new(None),
                    // SAFETY: a borrowed pointer the barrier never releases.
                    pResourceAfter: unsafe { std::mem::transmute_copy(texture) },
                }),
            },
        };
        // SAFETY: an open list and a live texture.
        unsafe { list.list.ResourceBarrier(&[aliasing]) };
    }
    crate::list::ensure_state(list, resource, COPY_DEST);
    // The staging/plane upload buffer lives until the list is reset.
    for (i, footprint) in staging.footprints.iter().enumerate() {
        #[cfg(feature = "diagnostics")]
        {
            let f = footprint.Footprint;
            // SAFETY: live resources.
            let (gpu, d) = unsafe { (source.GetGPUVirtualAddress(), texture.GetDesc()) };
            let len = u64::from(f.RowPitch) * u64::from(staging.rows[i]) * u64::from(f.Depth);
            list.note_read(
                || {
                    format!(
                        "texture upload {resource:?} ({}x{}x{} f{} mips {}) sub {i} of {} from staging {gpu:#x}+{:#x}: offset {:#x} {}x{}x{} pitch {}",
                        d.Width,
                        d.Height,
                        d.DepthOrArraySize,
                        d.Format.0,
                        d.MipLevels,
                        staging.footprints.len(),
                        staging.size,
                        base + footprint.Offset,
                        f.Width,
                        f.Height,
                        f.Depth,
                        f.RowPitch
                    )
                },
                (gpu + base + footprint.Offset, len),
            );
        }
        let to = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: staging.first - staging.level0 + i as u32,
            },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above.
            pResource: unsafe { std::mem::transmute_copy(source) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: base + footprint.Offset,
                    ..*footprint
                },
            },
        };
        // SAFETY: an open list; both locations name live resources.
        unsafe { list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None) };
    }
}

/// TEXTURE.NUKE P0.3: on the Fortran engine's layout (`None`: not
/// addressable, refused as the Rust walk it replaced refused it).
fn fill_plane(
    layout: Option<&wtl::WtlLayout>,
    at: usize,
    len: usize,
    dst: usize,
    bytes: usize,
    pitch: usize,
) {
    // SAFETY: the list owns this full upload allocation until its GPU work completes.
    let out = unsafe { std::slice::from_raw_parts_mut(dst as *mut u8, bytes) };
    let Some(layout) = layout else {
        out.fill(0);
        once!("could not copy the linear plane into the list's upload buffer: no addressable layout");
        return;
    };
    let detile = |read: &[u8], out: &mut [u8]| wtl::detile(layout, read, 0, 0, out, pitch, bytes);
    let mip = &layout.mip[0];
    let straight = mip.offset == 0 && mip.pitch as usize * layout.desc.element_bytes as usize == pitch && bytes <= len;
    // First without the runtime's lock on its mappings: a read that has
    // every page is the plane's bytes whether a mapping changes meanwhile
    // or not (a page that stays shows the same memory after the change), and
    // one that misses a page fails and is made again below, with the lock.
    // The submitting thread waited for that lock here behind the title's
    // XMemMapPhysicalPages, 85 to 375 calls a frame while a scene streams in:
    // 19 waits and 4.9 ms a frame (timeline opt8 tl.70).
    // `VICTORY_PLANE_PIN=1`: always with the lock, as before.
    static PIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*PIN.get_or_init(|| wombatvi_formats::switch::on("VICTORY_PLANE_PIN")) {
        let read = if straight {
            crate::host::read_into(at as *const _, out)
        } else {
            with_read(len, |read| crate::host::read_into(at as *const _, read) && detile(read, out).is_ok())
        };
        if read {
            return;
        }
    }
    let _pin = crate::watch::title_memory_reading();
    if straight && crate::host::read_into(at as *const _, out) {
        return;
    }
    with_read(len, |read| {
        crate::host::copy_mapped(read.as_mut_ptr(), at as *const u8, len, false);
        if let Err(error) = detile(read, out) {
            out.fill(0);
            once!("could not copy the linear plane into the list's upload buffer: {error:?}");
        }
    });
}

/// Levels on demand: the levels a list claimed for its zeros
/// (`crate::tiles::Tiled::claim`), held by the list's submission-time
/// step. A list that is reset without having been submitted gives the
/// claim up, or the next list that writes those levels would send no zeros
/// and what its write does not cover would be what the tiles' last owner
/// left.
struct Claimed {
    on_demand: crate::resource::OnDemand,
    fresh: u32,
    ran: std::sync::atomic::AtomicBool,
}

impl Drop for Claimed {
    fn drop(&mut self) {
        if self.fresh != 0
            && !*self.ran.get_mut()
            && let Some(tiled) = self.on_demand.tiled()
        {
            tiled.unclaim(self.fresh);
        }
    }
}

/// Records copies of zeros into every subresource of `texture`, which is in
/// the copy destination state.
pub(crate) fn zeros(list: &HostList, host: &crate::host::Host, texture: &ID3D12Resource) {
    // SAFETY: a live resource.
    let d = unsafe { texture.GetDesc() };
    let layers = if d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D { 1 } else { u32::from(d.DepthOrArraySize) };
    let count = u32::from(d.MipLevels) * layers;
    let mut footprints = vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); count as usize];
    let mut bytes = 0u64;
    // SAFETY: outputs for `count` subresources.
    unsafe {
        host.device
            .GetCopyableFootprints(&d, 0, count, 0, Some(footprints.as_mut_ptr()), None, None, Some(&mut bytes));
    }
    if bytes == 0 || bytes == u64::MAX {
        return;
    }
    let Some((buffer, data)) = list.upload(host, bytes) else {
        return;
    };
    // SAFETY: a mapped buffer of `bytes` bytes, just made.
    unsafe { std::ptr::write_bytes(data, 0, bytes as usize) };
    for (i, footprint) in footprints.iter().enumerate() {
        let to = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: i as u32 },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above; the list holds the buffer until it is reset.
            pResource: unsafe { std::mem::transmute_copy(&buffer) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: *footprint },
        };
        // SAFETY: an open list; both locations name live resources.
        unsafe { list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None) };
    }
}

/// Levels on demand (`crate::tiles`): the card itself is about to write
/// title texture `resource` in `list` (a copy or a resolve into level
/// `level`, or into every level). If its host copy `texture` was made
/// without memory, the levels written get theirs when the list is
/// submitted, ahead of it on the queue; the ones that have none yet are
/// first written with zeros, here in the same list, so that what the
/// card's write does not cover is not what the tiles' last owner left.
/// To be called before the list is brought to the state of that write.
/// shortcut: two lists that write the same new level, submitted in the
/// other order than recorded, lose the first one's write under the zeros
/// of the other; so does an upload recorded and not yet submitted.
pub(crate) fn card_writes(list: &HostList, resource: This, texture: &ID3D12Resource, level: Option<u32>) {
    let Some(on_demand) = crate::resource::host_tiled(resource) else {
        return;
    };
    let Some(tiled) = on_demand.tiled() else {
        return;
    };
    let levels = match level {
        Some(level) => tiled.with_level(level),
        None => tiled.every_level(),
    };
    if levels == 0 {
        return;
    }
    let fresh = tiled.claim(levels);
    // Of them, the ones whose zeros could not be recorded.
    let mut unzeroed = if host().is_none() { fresh } else { 0 };
    if fresh != 0
        && let Some(host) = host()
    {
        const COPY_DEST: u32 = 0x400;
        crate::list::ensure_state(list, resource, COPY_DEST);
        // SAFETY: a live resource.
        let d = unsafe { texture.GetDesc() };
        for level in (0..u32::from(d.MipLevels).min(32)).filter(|&level| fresh & (1u32 << level) != 0) {
            let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
            let mut bytes = 0u64;
            // SAFETY: outputs for one subresource.
            unsafe {
                host.device
                    .GetCopyableFootprints(&d, level, 1, 0, Some(&mut footprint), None, None, Some(&mut bytes));
            }
            let Some((buffer, data)) = list.upload(host, bytes) else {
                // (With the levels that share its tiles, if it is one of
                // the small ones.)
                unzeroed |= tiled.with_level(level);
                continue;
            };
            // SAFETY: a mapped buffer of `bytes` bytes, just made.
            unsafe { std::ptr::write_bytes(data, 0, bytes as usize) };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: a borrowed pointer the location never releases.
                pResource: unsafe { std::mem::transmute_copy(texture) },
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: level },
            };
            let from = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: as above; the list holds the buffer until it is reset.
                pResource: unsafe { std::mem::transmute_copy(&buffer) },
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
            };
            // SAFETY: an open list; both locations name live resources.
            unsafe { list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None) };
        }
    }
    // A new level without its zeros gets no tiles from this list: the
    // card's write into it is lost (the level reads zeros, as before the
    // write), which is less wrong than a part write over what the tiles'
    // last owner left. The next list that writes it claims it again.
    unzeroed &= fresh;
    if unzeroed != 0 {
        tiled.unclaim(unzeroed);
    }
    let levels = levels & !unzeroed;
    if levels == 0 {
        return;
    }
    let memory = crate::resource::texture_memory(resource).map_or(0, |(memory, _)| memory as u64);
    let step = Claimed {
        on_demand,
        fresh: fresh & !unzeroed,
        ran: std::sync::atomic::AtomicBool::new(false),
    };
    list.defer_host(move || {
        step.ran.store(true, std::sync::atomic::Ordering::Relaxed);
        step.on_demand.card_wrote(levels, memory);
    });
}

impl Staging {
    /// Levels on demand: what says, beside the mapping, which levels of
    /// the texture are the title's now. First the lowest level a live view
    /// of the texture shows (0 without a view that says): the title's own
    /// word, a texture it holds from level 3 on is viewed from level 3.
    /// Then where the next texture placed in this one's span starts, in
    /// bytes from this one's start (`u64::MAX`: none does): for a texture
    /// viewed from level 0 although a neighbour sits where its large
    /// levels would be.
    fn judgement(&self) -> [u64; 2] {
        let start = self.memory as u64;
        let first = crate::descriptor::host::first_viewed(start).map_or(0, u64::from);
        let limit = crate::descriptor::host::next_start(start, start.saturating_add(self.layout.size))
            .map_or(u64::MAX, |at| at - start);
        [first, limit]
    }

    /// What [`Staging::judgement`] said at the last detiling.
    fn judged(&self) -> [u64; 2] {
        use std::sync::atomic::Ordering::Relaxed;
        [self.judged[0].load(Relaxed), self.judged[1].load(Relaxed)]
    }

    /// Levels on demand: the levels that are the title's now, a bit a
    /// level. A level is held if no view starts above it, its bytes end
    /// before the next texture starts, and all of them are mapped. The
    /// smallest levels share the texture's first block and are held
    /// together. (The console layout: that block first, then the other
    /// levels from the smallest up, level 0 last:
    /// `wombatvi_formats::texture::Layout`.) A texture this cannot tell
    /// the levels of holds them all.
    fn held_levels(&self, [first, limit]: [u64; 2]) -> u32 {
        let mips = &self.layout.mip[..(self.layout.mips as usize).min(self.layout.mip.len())];
        if self.layout.slices != 1 || mips.is_empty() || mips.len() > 32 {
            return u32::MAX;
        }
        let tail = (self.layout.first_tail_mip as usize).min(mips.len());
        let there = |from: u64, to: u64| {
            to > from && to <= limit && committed(self.memory.wrapping_add(from as usize), (to - from) as usize)
        };
        let mut held = 0u32;
        for (level, m) in mips.iter().enumerate().take(tail) {
            let end = if level == 0 { self.layout.slice_size } else { mips[level - 1].offset };
            if level as u64 >= first && there(m.offset, end) {
                held |= 1 << level;
            }
        }
        if tail < mips.len() && there(0, self.layout.alignment.min(self.layout.slice_size)) {
            for level in tail..mips.len() {
                if level as u64 >= first {
                    held |= 1 << level;
                }
            }
        }
        held
    }

    /// Forgets what the staging buffer was last filled from: the next
    /// refresh detiles anew, whether the memory changed or not.
    fn forget(&self) {
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Last::default();
    }

    /// The title memory the texture is read from: address and bytes.
    pub(crate) fn memory(&self) -> (usize, usize) {
        (self.memory as usize, self.read)
    }

    /// The title's level and the array slice of the staging buffer's part
    /// `i`.
    fn part(&self, i: usize) -> (u32, u32) {
        let mips = self.mips - self.first;
        (self.first + i as u32 % mips, i as u32 / mips)
    }

    /// The host copy holds what the staging buffer was filled from
    /// ([`unchanged`]).
    fn note_held(&self) {
        let hash = self.last.lock().unwrap_or_else(|e| e.into_inner()).hash;
        *self.holds.lock().unwrap_or_else(|e| e.into_inner()) = hash.map(|hash| (self.first, hash));
    }

    /// Detiles the texture memory into the staging buffer if it changed
    /// since the last time (and is mapped at all).
    pub(crate) fn refresh(&self) {
        use std::sync::atomic::Ordering::Relaxed;
        let started = std::time::Instant::now();
        let _texture = crate::timeline::span("a texture's refresh");
        let read = self.refresh_now();
        let preparing = &crate::host::PREPARING;
        preparing[2].fetch_add(started.elapsed().as_micros() as u64, Relaxed);
        preparing[3].fetch_add(read as u64, Relaxed);
    }

    /// The engine layout when the engine addresses it (not XOR or MSAA).
    fn native(&self) -> Option<&wtl::WtlLayout> {
        (self.layout.pattern != wtl::PAT_NONE).then_some(&*self.layout)
    }

    /// The Rust layout of the same plane, made on first use (a traced
    /// texture's reference walk); `None` if it refuses.
    #[cfg(feature = "diagnostics")]
    fn reference(&self) -> Option<&wombatvi_formats::texture::Layout> {
        self.reference
            .get_or_init(|| self.layout.desc.to_rust().and_then(|d| wombatvi_formats::texture::Layout::new(&d).ok()))
            .as_ref()
    }

    fn movie_plane(&self) -> bool {
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8_UNORM;
        let desc = &self.layout.desc;
        !self.on_demand
            && desc.dimension == 2
            && desc.swizzle == 0
            && desc.depth == 1
            && desc.mips == 1
            && desc.samples == 1
            && self.footprints.len() == 1
            && self.footprints[0].Offset == 0
            && self.footprints[0].Footprint.Format == DXGI_FORMAT_R8_UNORM
    }

    /// Whether a linear plane's memory ([`Staging::movie_plane`]) is what the
    /// asking before this one found, of an earlier frame ([`plane_same`]).
    /// Asked once a frame: every list of the frame gets that answer, so a
    /// plane that changes is uploaded by each list that uses it, as before.
    /// One that changed at four askings in a row is a video: taken as
    /// changing for the next 30 frames without reading it.
    fn plane_unchanged(&self) -> bool {
        const VIDEO: u32 = 4;
        const TRUST: u64 = 30;
        let frame = crate::frame::current();
        // The release window (C17 owner): released, not read, nothing to
        // upload; else the title's release waits for this read to end.
        let Some(_reading) = self.read_gate() else {
            return true;
        };
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if frame < last.plane_trust_until {
            return false;
        }
        if last.plane.is_some() && last.plane_frame == frame {
            return last.plane_same;
        }
        let (at, len) = self.memory();
        let now = with_title(at as *const u8, len, digest);
        let same = last.plane == Some(now);
        last.plane = Some(now);
        last.plane_frame = frame;
        last.plane_same = same;
        if same {
            last.plane_changes = 0;
        } else {
            last.plane_changes += 1;
            if last.plane_changes >= VIDEO {
                last.plane_changes = 0;
                last.plane_trust_until = frame + TRUST;
            }
        }
        same
    }

    /// Returns the bytes of title memory read.
    fn refresh_now(&self) -> usize {
        let whole = std::time::Instant::now();
        let read = self.refresh_timed();
        REFRESH_WAITS[3].fetch_add(whole.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
        read
    }

    fn refresh_timed(&self) -> usize {
        let size = self.read;
        let start = self.memory as usize;
        // The release window (C17 owner) is entered just before the memory
        // is read (below, twice): no read once the title released the
        // texture, and its release waits for one under way to end. The
        // answers without a read (unchanged) take no gate. It never blocks,
        // so it may be taken under `last`.
        let mut last = waited(0, || self.last.lock().unwrap_or_else(|e| e.into_inner()));
        let last = &mut *last;
        let exact = self.exact.swap(false, std::sync::atomic::Ordering::Relaxed);
        let alone = self.once.load(std::sync::atomic::Ordering::Relaxed);
        if alone && !exact && last.hash.is_some() {
            return 0;
        }
        if !alone && let Some((now, changed)) = waited(1, || texture_writes_since(start, size, false, last.asked)) {
            if !exact && last.asked != 0 && !changed {
                return 0;
            }
            let Some(_reading) = self.read_gate() else {
                return 0;
            };
            last.asked = now;
            // Read through the copy, which stands unmapped pages: memory of
            // big pools is too slow to ask page by page.
            static DIRECT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            let direct = *DIRECT.get_or_init(|| wombatvi_formats::switch::on("VICTORY_TEXTURE_DIRECT_WATCHED"));
            if direct && with_pinned_source(self.memory, size, |bytes| self.detile(bytes)).is_some() {
                DIRECT_WATCHED_BYTES.fetch_add(size as u64, std::sync::atomic::Ordering::Relaxed);
            } else {
                with_title(self.memory, size, |read| self.detile(read));
            }
            #[cfg(feature = "diagnostics")]
            crate::copystat::add(crate::copystat::C::TexWatched, size as u64);
            return size;
        }
        // View memory has no write-watch, and a texture there was hashed
        // whole at every check: 229 MB and 51 ms a frame in a gameplay view
        // where two textures change (run 58). It is guarded now, as buffers
        // in view memory are: a write of the title's to it faults once and
        // is noted, a mapping is announced by the runtime. While neither
        // happened the texture is as it was. What the guard cannot see (a
        // write to the same pages through another view) is still found by
        // the hash, which is taken every eighth frame only, by the
        // texture's address, so the textures take turns.
        // `VICTORY_TEXTURE_GUARD=0` hashes at every check, as before.
        static GUARD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        // The guard saw no write: a change the hash finds came another way.
        let mut blind = false;
        if !alone
            && *GUARD.get_or_init(|| wombatvi_formats::switch::default_on("VICTORY_TEXTURE_GUARD"))
            && let Some((now, changed)) = waited(1, || texture_writes_since(start, size, true, last.asked))
        {
            const HASH_EVERY: u64 = 8;
            let unwritten = last.asked != 0 && !changed;
            last.asked = now;
            let frame = crate::frame::current();
            let turn = frame
                .wrapping_add((start >> 16) as u64)
                .is_multiple_of(HASH_EVERY);
            // A texture starts hot: one written that way from its first
            // frames on changes before the hash has ever caught it.
            if last.hot_until == 0 {
                last.hot_until = frame + HOT_FRAMES;
            }
            let hot = hot_textures() && frame < last.hot_until;
            if !exact && unwritten && !turn && !hot {
                return 0;
            }
            blind = unwritten;
        }
        let Some(_reading) = self.read_gate() else {
            return 0;
        };
        // A change the guard did not see: hashed at every check for a while.
        let found_blind = |last: &mut Last| {
            if blind && hot_textures() {
                last.hot_until = crate::frame::current() + HOT_FRAMES;
                #[cfg(feature = "diagnostics")]
                crate::copystat::add(crate::copystat::C::TexHot, 1);
            }
        };
        // From here on the texture's memory may be read in place. Held until
        // that read is done: the runtime changes what title memory shows
        // only with this taken alone, so what `committed` finds mapped
        // stays mapped (see `crate::watch::title_memory_reading`; without
        // it a page went between the asking and the read in runs 71 and
        // 74).
        let _mapped = if no_wait() && !exact {
            // Not waited for: while the runtime remaps title memory the
            // texture is read through the kernel instead, whole or not at
            // all (`no_wait`).
            let Some(mapped) = waited(2, crate::watch::title_memory_reading_now) else {
                return self.refresh_unlocked(last, size);
            };
            mapped
        } else if exact && exact_unlocked() {
            match waited(2, crate::watch::title_memory_reading_now) {
                Some(mapped) => mapped,
                None => match self.refresh_exact_unlocked(last, size) {
                    Some(read) => {
                        if read {
                            found_blind(last);
                        }
                        return size;
                    }
                    None => waited(2, crate::watch::title_memory_reading),
                },
            }
        } else {
            waited(2, crate::watch::title_memory_reading)
        };
        if !committed(self.memory, size) {
            // Partly mapped: a streamed texture with only some mips' pages
            // there, the usual state while it streams in. Read through the
            // copy, which stands unmapped pages (zeros), and upload what
            // is there; nothing at all mapped changes nothing.
            // shortcut: read again at most every 30 frames (reading around
            // unmapped pages is slow, and nothing tells us when pages
            // arrive): a mip that streams in shows up to 30 frames late.
            let frame = crate::frame::current();
            if !exact && last.partial.is_some_and(|at| frame < at + 30) {
                return 0;
            }
            last.partial = Some(frame);
            #[cfg(feature = "diagnostics")]
            crate::copystat::add(crate::copystat::C::TexHashed, size as u64);
            let changed = with_read(size, |read| {
                refresh_phase(4, || crate::host::copy_mapped(read.as_mut_ptr(), self.memory, size, false));
                let hash = digest(read);
                if !note_partial_bytes(&mut last.hash, hash, read) {
                    return false;
                }
                self.detile(read);
                true
            });
            #[cfg(feature = "diagnostics")]
            if changed {
                crate::copystat::add(crate::copystat::C::TexChanged, size as u64);
            }
            if changed {
                found_blind(last);
            }
            return size;
        }
        // (A texture with pages in views the runtime keeps in its books
        // alone, `VICTORY_SOFT_VIEWS`, has no memory to read in place: its
        // bytes come from the pages, through the copy. `_mapped` is held: no
        // view becomes one of those before the read in place below is done.)
        if through_copy() || !crate::watch::soft_runs(start, size).is_empty() {
            return with_title(self.memory, size, |tiled| {
                let hash = digest(tiled);
                #[cfg(feature = "diagnostics")]
                crate::copystat::add(crate::copystat::C::TexHashed, size as u64);
                if last.hash == Some(hash) {
                    return size;
                }
                last.hash = Some(hash);
                found_blind(last);
                self.detile(tiled);
                #[cfg(feature = "diagnostics")]
                crate::copystat::add(crate::copystat::C::TexChanged, size as u64);
                size
            });
        }
        // SAFETY: committed memory of the texture's layout size, and it
        // stays committed while `_mapped` is held.
        let tiled = unsafe { std::slice::from_raw_parts(self.memory, size) };
        let hash = digest(tiled);
        #[cfg(feature = "diagnostics")]
        crate::copystat::add(crate::copystat::C::TexHashed, size as u64);
        if last.hash == Some(hash) {
            return size;
        }
        last.hash = Some(hash);
        found_blind(last);
        self.detile(tiled);
        #[cfg(feature = "diagnostics")]
        crate::copystat::add(crate::copystat::C::TexChanged, size as u64);
        size
    }

    /// A refresh while the runtime is remapping title memory ([`no_wait`]):
    /// the texture is read through the kernel, which fails if a page of it
    /// is not there at this moment. Then a staging buffer that was filled
    /// before keeps what it holds and the texture is looked at again at its
    /// next refresh (what was learnt about writes to it is forgotten, so
    /// that it is not passed over as unwritten); one never filled takes the
    /// pages that are there ([`Staging::fill`]). Returns the bytes read.
    fn refresh_unlocked(&self, last: &mut Last, size: usize) -> usize {
        use std::sync::atomic::Ordering::Relaxed;
        let read = with_read(size, |read| {
            if !refresh_phase(4, || crate::host::read_into(self.memory, read)) {
                return false;
            }
            let hash = digest(read);
            if last.hash != Some(hash) {
                last.hash = Some(hash);
                self.detile(read);
            }
            true
        });
        if read {
            UNLOCKED[0].fetch_add(1, Relaxed);
            size
        } else if last.hash.is_none() && fill_unlocked() {
            self.fill(last, size)
        } else {
            UNLOCKED[1].fetch_add(1, Relaxed);
            last.asked = 0;
            0
        }
    }

    /// An exact refresh (for a bake) that finds the runtime remapping
    /// title memory ([`exact_unlocked`]): the texture is read whole through
    /// the kernel, which needs no lock and fails if a page of it is not
    /// there; read, it is what title memory holds now, as a read under the
    /// lock would be. `Some(changed)` if read (and detiled if it changed),
    /// `None` if a page was missing: then the refresh waits for the lock
    /// as before.
    fn refresh_exact_unlocked(&self, last: &mut Last, size: usize) -> Option<bool> {
        use std::sync::atomic::Ordering::Relaxed;
        let mut changed = false;
        let read = with_read(size, |read| {
            if !refresh_phase(4, || crate::host::read_into(self.memory, read)) {
                return false;
            }
            let hash = digest(read);
            if last.hash != Some(hash) {
                last.hash = Some(hash);
                self.detile(read);
                changed = true;
            }
            true
        });
        EXACT_UNLOCKED[usize::from(!read)].fetch_add(1, Relaxed);
        read.then_some(changed)
    }

    /// The first filling of the staging buffer while the runtime is
    /// remapping title memory, of a texture not all of which can be read:
    /// with the pages that are there, zeros for the others, as a partly
    /// mapped texture is filled under the lock. Pages that are away only
    /// for the moment of a change (the runtime unmaps the rest of a view to
    /// change one page of it) are read when that change is over. If less
    /// was read than was mapped when the upload was recorded, or is mapped
    /// now, the texture's slots are looked at again.
    fn fill(&self, last: &mut Last, size: usize) -> usize {
        use std::sync::atomic::Ordering::Relaxed;
        let start = self.memory as u64;
        let mut there = 0;
        let got = with_read(size, |read| {
            let mut got = 0;
            for _ in 0..4 {
                got = refresh_phase(4, || crate::host::read_there(self.memory, read)) as u64;
                there = mapped_bytes(self.memory, size);
                if got >= there.max(self.expected.load(Relaxed)) {
                    break;
                }
                crate::watch::change_over();
            }
            if got != 0 {
                last.hash = Some(digest(read));
                self.detile(read);
            }
            got
        });
        last.partial = Some(crate::frame::current());
        UNLOCKED[2].fetch_add(1, Relaxed);
        if got < there.max(self.expected.load(Relaxed)) {
            UNLOCKED[3].fetch_add(1, Relaxed);
            last.asked = 0;
            crate::descriptor::host::read_short(start);
        } else {
            crate::descriptor::host::read_all(start);
        }
        size
    }

    /// Detiles `tiled` (the texture's memory) into the staging buffer.
    fn detile(&self, tiled: &[u8]) {
        refresh_phase(5, || self.detile_into_staging(tiled));
    }

    fn detile_into_staging(&self, tiled: &[u8]) {
        // Levels on demand: which levels are the title's is judged here,
        // once, for what the staging buffer holds from now on. The step
        // that gives levels their memory goes by this answer.
        let judged = self.on_demand.then(|| self.judgement());
        let held = judged.map_or(u32::MAX, |judged| self.held_levels(judged));
        // TEXTURE.NUKE P0.4: every subresource is checked before any is
        // written. A refusal leaves the buffer as it was (its last complete
        // generation, or zeros), so no copy, not even one a list recorded
        // already, uploads a mix of two generations; and none is claimed
        // (`incomplete`) until a detile succeeds. P0.3: the check is the
        // Fortran engine's (`wtl::detile_check`, the same function its
        // detile runs first), not the Rust `Layout::detile_check`.
        let native = self.native();
        for (i, (footprint, &rows)) in self.footprints.iter().zip(&self.rows).enumerate() {
            let (mip, slice) = self.part(i);
            if mip < 32 && held & (1 << mip) == 0 {
                continue;
            }
            let f = footprint.Footprint;
            let pitch = f.RowPitch as usize;
            let len = (pitch * rows as usize * f.Depth as usize).min(self.bytes.saturating_sub(footprint.Offset) as usize);
            let checked = native.map_or(Err(wombatvi_formats::texture::Error::Unsupported), |native| {
                wtl::detile_check(native, tiled.len(), mip, slice, len, pitch, pitch * rows as usize)
            });
            if let Err(e) = checked {
                DETILE_FAILED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                tracing::warn!(
                    ?e, mip, slice, tiled = tiled.len(), desc = ?self.layout.desc,
                    "texture not detiled: this generation is not uploaded (the buffer is left as it was)"
                );
                self.generation.detile_failed();
                return;
            }
        }
        self.generation.mark_dirty();
        if let Some(judged) = judged {
            use std::sync::atomic::Ordering::Relaxed;
            self.judged[0].store(judged[0], Relaxed);
            self.judged[1].store(judged[1], Relaxed);
            self.detiled.store(held, Relaxed);
        }
        #[cfg(feature = "diagnostics")]
        if tiled.iter().all(|&b| b == 0) {
            tracing::debug!(
                memory = ?self.memory,
                desc = ?self.layout.desc,
                "a sampled texture's memory is all zero (not streamed yet, or a failed BCPack read)"
            );
        }
        // RENDERING.CORRECTNESS: a traced texture's bytes before and after
        // detiling (`crate::texture_trace`).
        #[cfg(feature = "diagnostics")]
        let traced = crate::texture_trace::is_traced(self.memory as u64);
        #[cfg(feature = "diagnostics")]
        if traced {
            let format = self.footprints.first().map_or(0, |f| f.Footprint.Format.0);
            crate::texture_trace::staged(self.memory as u64, tiled, format);
        }
        #[cfg(feature = "hybrid-preload")]
        let plans = (!self.on_demand && wombatvi_formats::texture::DetilePlan::requested()).then(|| {
            // TEXTURE.NUKE P0.8: the lists come from the Fortran engine
            // (`wombatvi_wtl_detile_plan_v1`); no Rust layout is made here.
            self.detile_plans.get_or_init(|| {
                self.footprints.iter().enumerate().map(|(i, footprint)| {
                    let (mip, slice) = self.part(i);
                    plans::cached(&self.layout, mip, slice, footprint.Footprint.RowPitch as usize)
                }).collect()
            })
        });
        for (i, (footprint, &rows)) in self.footprints.iter().zip(&self.rows).enumerate() {
            let (mip, slice) = self.part(i);
            let f = footprint.Footprint;
            let pitch = f.RowPitch as usize;
            // The last row of the last subresource is not padded to its pitch
            // (VIctory 4fc9d70): to the end of the buffer at most, where a
            // block of the pool goes on with another texture's.
            let len = (pitch * rows as usize * f.Depth as usize)
                .min(self.bytes.saturating_sub(footprint.Offset) as usize);
            // SAFETY: the subresource's part of the mapped staging buffer.
            let linear = unsafe {
                std::slice::from_raw_parts_mut(self.data.add(footprint.Offset as usize), len)
            };
            #[cfg(feature = "diagnostics")]
            let trace = |linear: &[u8], reference: Option<&[u8]>, path: &str| {
                if traced {
                    crate::texture_trace::detiled(
                        self.memory as u64, mip, slice, linear, reference, pitch, f.Width, f.Height, f.Format.0, path,
                    );
                }
            };
            if mip < 32 && held & (1 << mip) == 0 {
                // Not the title's: zeros, not what lies in that memory.
                linear.fill(0);
                #[cfg(feature = "diagnostics")]
                trace(linear, None, "level not held: zeros");
                continue;
            }
            #[cfg(feature = "hybrid-preload")]
            if plans.and_then(|plans| plans[i].as_ref()).is_some_and(|plan| plan.execute(tiled, linear)) {
                // The reference walk over the same bytes, for a traced texture.
                #[cfg(feature = "diagnostics")]
                if traced {
                    let mut reference = vec![0u8; linear.len()];
                    let walked = self.reference().is_some_and(|r| r.detile(tiled, mip, slice, &mut reference, pitch, pitch * rows as usize).is_ok());
                    trace(linear, walked.then_some(&reference[..]), "native plan");
                }
                continue;
            }
            // TEXTURE.NUKE P0.2: the Fortran engine is the only detile here
            // (byte-equal to the Rust walk it replaced: layout_engine tests;
            // that walk refuses the same layouts, XOR and MSAA, which the
            // check above already turned away). The Rust fallback and its
            // switch VICTORY_FORTRAN_DETILE were removed 2026-12-09 (owner).
            let detiled = match native {
                Some(native) => wtl::detile(native, tiled, mip, slice, linear, pitch, pitch * rows as usize),
                None => Err(wombatvi_formats::texture::Error::Unsupported),
            };
            if let Err(e) = detiled {
                // TEXTURE.NUKE P0.4: not expected (the same checks passed
                // above, before any write). Should it happen, this and the
                // later subresources hold the previous generation: not
                // claimed again until a detile succeeds.
                DETILE_FAILED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                tracing::warn!(?e, mip, slice, desc = ?self.layout.desc, "texture not detiled: this generation is not uploaded");
                self.generation.detile_failed();
                return;
            }
            // The Rust walk over the same bytes as an independent reference,
            // for a traced texture only (diagnostics).
            #[cfg(feature = "diagnostics")]
            if traced {
                let mut reference = vec![0u8; linear.len()];
                let walked = self.reference().is_some_and(|r| r.detile(tiled, mip, slice, &mut reference, pitch, pitch * rows as usize).is_ok());
                trace(linear, walked.then_some(&reference[..]), "fortran detile");
            }
        }
        // Complete: publishable again (`dirty` was set at the start).
        self.generation.detile_complete();
        self.ready_us.store(publication_now_us(), std::sync::atomic::Ordering::Relaxed);
    }
}

/// Detiles that failed part-way (their generation was not uploaded).
pub(crate) static DETILE_FAILED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// TEXTURE.NUKE P0.6: publication latency, from a complete detile into a
/// staging buffer to the submission that claims it for the host texture
/// ([`PreludeUpload::finish_refresh`]): [claims, sum µs, longest µs]. Only
/// the latest detile before a claim is timed (a newer one replaces it).
static PUBLICATION: [std::sync::atomic::AtomicU64; 3] = [const { std::sync::atomic::AtomicU64::new(0) }; 3];

/// Microseconds since the first call, never 0.
fn publication_now_us() -> u64 {
    static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    (EPOCH.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64).max(1)
}

/// Records one claim whose detile finished at `ready_us` (0: not timed).
fn note_publication(ready_us: u64) {
    use std::sync::atomic::Ordering::Relaxed;
    if ready_us == 0 {
        return;
    }
    let us = publication_now_us().saturating_sub(ready_us);
    let n = PUBLICATION[0].fetch_add(1, Relaxed) + 1;
    let sum = PUBLICATION[1].fetch_add(us, Relaxed) + us;
    let most = PUBLICATION[2].fetch_max(us, Relaxed).max(us);
    if n == 1 || n.is_multiple_of(5000) {
        tracing::info!(
            published = n,
            mean_ms = sum as f64 / n as f64 / 1e3,
            longest_ms = most as f64 / 1e3,
            detile_failed = DETILE_FAILED.load(Relaxed),
            "texture publication latency (complete detile to upload recorded) since the start"
        );
        // TEXTURE.NUKE P0.8: the opt-in hybrid plans (Fortran lists, C++ executor).
        #[cfg(feature = "hybrid-preload")]
        if wombatvi_formats::texture::DetilePlan::requested() {
            let [hits, misses, refused, evicted] = plans::stats();
            tracing::info!(
                hits, misses, refused, evicted,
                plan_bytes = wombatvi_formats::texture::DetilePlan::live_bytes(),
                "hybrid detile plans (Fortran lists) since the start"
            );
        }
    }
}

/// [claims timed, sum µs, longest µs] since the start.
#[cfg(test)]
fn publication_latency() -> [u64; 3] {
    use std::sync::atomic::Ordering::Relaxed;
    PUBLICATION.each_ref().map(|a| a.load(Relaxed))
}

/// Lets go of a title texture's staging buffer (lists that recorded an
/// upload from it hold it until they have run); the next upload makes one
/// anew.
pub(crate) fn unstage(resource: This) {
    owner::unstage(resource as usize);
}

/// Where a staged title texture's memory is: address and bytes.
pub(crate) fn staged_memory(resource: This) -> Option<(u64, u64)> {
    let (at, len) = owner::find(resource as usize)?.memory();
    Some((at as u64, len as u64))
}

/// A fingerprint of the title memory `[at, at + len)`, never 0: of all of
/// it up to 48 KiB, else of 16 KiB at its start, its middle and its end
/// (a texture streams in whole mips; the small ones lie first). Read
/// through the kernel, so pages not there count as zeros.
pub(crate) fn fingerprint(at: u64, len: u64) -> u64 {
    const WINDOW: usize = 16 << 10;
    thread_local! {
        static READ: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let len = len as usize;
    let mut print = 0u128;
    READ.with(|read| {
        let mut read = read.borrow_mut();
        read.resize(3 * WINDOW, 0);
        let mut take = |from: usize, bytes: usize| {
            read[..bytes].fill(0);
            crate::host::copy_mapped(read.as_mut_ptr(), (at as usize + from) as *const u8, bytes, false);
            print = print.rotate_left(37) ^ digest(&read[..bytes]).0;
        };
        if len <= 3 * WINDOW {
            take(0, len);
        } else {
            take(0, WINDOW);
            take((len / 2) & !0xfff, WINDOW);
            take(len - WINDOW, WINDOW);
        }
    });
    let first = (print as u64 ^ (print >> 64) as u64).to_le_bytes();
    u64::from_le_bytes(first) | 1
}

/// Whether a title texture has a staging buffer: a list recorded its
/// upload, and the lists that sample it check it at submission.
/// For the frame listing: whether a list has uploaded `resource`'s staging
/// buffer, and whether it was detiled since. None: it has none.
#[cfg(feature = "diagnostics")]
pub(crate) fn staged_state(resource: This) -> Option<(bool, bool)> {
    let staging = owner::find(resource as usize)?;
    Some((staging.generation.uploaded(), staging.generation.dirty()))
}

/// The first level a title texture's staging buffer holds; `u32::MAX`
/// without one.
fn staged_from(resource: This) -> u32 {
    owner::find(resource as usize).map_or(u32::MAX, |s| s.first)
}

/// Whether the levels from `first` on of `resource`'s host copy were filled
/// from the bytes title memory holds now: an upload would bring nothing new.
/// (Of 787 repeated uploads of a frame that streams 398 were equal in every
/// byte, and a texture uploaded again costs a staging buffer, a detiling and
/// a copy more than this look.) `VICTORY_TEXTURE_SAME=0`: not asked.
pub(crate) fn unchanged(resource: This, first: u32) -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| wombatvi_formats::switch::default_on("VICTORY_TEXTURE_SAME")) {
        return false;
    }
    let Some(copy) = crate::resource::made_copy(resource) else {
        return false;
    };
    let Some((from, held)) = *copy.holds.lock().unwrap_or_else(|e| e.into_inner()) else {
        return false;
    };
    let Some((memory, desc)) = crate::resource::texture_memory(resource) else {
        return false;
    };
    let Some((layout, _)) = crate::resource::native_layout(&desc) else {
        return false;
    };
    if from > crate::resource::read_from(&layout, first).max(copy.base) {
        return false;
    }
    let size = wtl::bytes_from(&layout, from) as usize;
    with_read(size, |read| {
        if crate::host::read_there(memory, read) == 0 {
            return false;
        }
        digest(read) == held
    })
}

/// Where the levels from `first` on of a title texture are: address and
/// bytes.
pub(crate) fn title_span(resource: This, first: u32) -> Option<(u64, u64)> {
    let (memory, desc) = crate::resource::texture_memory(resource)?;
    let (layout, _) = crate::resource::native_layout(&desc)?;
    Some((memory as u64, wtl::bytes_from(&layout, crate::resource::read_from(&layout, first))))
}

pub(crate) fn is_staged(resource: This) -> bool {
    owner::find(resource as usize).is_some()
}

/// The bytes of a title texture's memory, and whether all of it is mapped,
/// if the texture has been staged for upload.
/// (Whether it is mapped is asked only if `ask`; else it counts as mapped.)
/// Only of a texture at an address the title mapped
/// ([`crate::resource::at_title_address`]): the memory of any other is all
/// there while it lives. The pass over textures picked by index asked it of
/// every texture object it took, 20,000-57,000 every 5 seconds, most of them
/// read through tables (a question per 256 pages: 18-111 us for 1-16 MB,
/// milliseconds when the pages had left the working set, and each such page
/// read back into it), for 66 found not all there in a whole run
/// (coolfox-20261126-223059); the pass's unattributed time went with their
/// count, 13 us each. Of one at a title address, the runtime's views of
/// physical pages answer where they cover the memory ([`all_there`]: one
/// look, under a microsecond), as they do for placed textures
/// ([`mapped_bytes`]). `VICTORY_STAGED_ASK_ALL=1`: Windows is asked of every
/// texture, as before.
pub(crate) fn staged(resource: This, ask: bool) -> Option<(u64, bool)> {
    static ALL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let s = owner::find(resource as usize)?;
    let whole = !ask
        || if *ALL.get_or_init(|| wombatvi_formats::switch::on("VICTORY_STAGED_ASK_ALL")) {
            committed(s.memory, s.read)
        } else {
            !crate::resource::at_title_address(resource) || all_there(s.memory, s.read)
        };
    Some((s.read as u64, whole))
}

/// Whether all of `[at, at + len)` is mapped: by the runtime's views of
/// physical pages where any lies there (as [`mapped_bytes`] asks), else by
/// asking Windows ([`committed`]).
fn all_there(at: *const u8, len: usize) -> bool {
    match by_views().then(|| crate::inplace::shown_bytes(at as usize, len)).flatten() {
        Some(there) => there >= len as u64,
        None => committed(at, len),
    }
}

/// Whether how much of title memory is mapped is asked of the runtime's
/// views of physical pages first (`VICTORY_MAPPED_BY_VIEWS=0`: of Windows).
fn by_views() -> bool {
    static BY_VIEWS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *BY_VIEWS.get_or_init(|| wombatvi_formats::switch::default_on("VICTORY_MAPPED_BY_VIEWS"))
}

/// Whether `[at, at + len)` is committed memory (streamed textures may be
/// unmapped until their pages arrive).
pub(crate) fn committed(at: *const u8, len: usize) -> bool {
    if crate::watch::soft().is_some() {
        // Views the runtime keeps in its books alone (`VICTORY_SOFT_VIEWS`)
        // are committed as far as the title goes, and stay as they are;
        // Windows is asked about what lies between them.
        let runs = crate::watch::soft_runs(at as usize, len);
        if runs.is_empty() {
            return committed_there(at, len);
        }
        let (mut from, end) = (at as usize, at as usize + len);
        for (run, bytes) in runs {
            if run > from && !committed_there(from as *const u8, run - from) {
                return false;
            }
            from = run + bytes;
        }
        return from >= end || committed_there(from as *const u8, end - from);
    }
    // Memory the runtime mapped lazily is committed as far as the title
    // goes: made real before Windows is asked.
    crate::watch::materialize(at as usize, len);
    committed_there(at, len)
}

/// [`committed`], of memory the host has mapped or has not.
fn committed_there(at: *const u8, len: usize) -> bool {
    if by_query() {
        return committed_by_query(at, len);
    }
    if len == 0 {
        return true;
    }
    let (there, of) = readable(at as usize, len, true);
    there == of
}

/// Whether the two questions above and below are put to `VirtualQuery`, as
/// they were (`VICTORY_COMMITTED_QUERY=1`). `VirtualQuery` answers with the
/// length of the run of pages in the same state, which it finds by walking
/// the page tables to the run's end: 8.8 ms for one question in the title's
/// 1.1 GB block (round 6). The pass over the heap's views asks three or
/// more of them for every texture slot that is due, 3,000 slots a frame
/// when the card has no room (run 75): that pass then ran 208-264 ms, and
/// while it ran the submitting thread's write-watch askings waited behind
/// the walks (run 76: 8-22 askings a frame of 6-21 ms each, 46-172 ms).
fn by_query() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::on("VICTORY_COMMITTED_QUERY"))
}

/// Of the kernel's pages that hold `[at, at + len)` (`len > 0`): how many
/// can be read, and how many there are; with `all`, it stops at the first
/// that cannot. One question to the kernel for up to 256 pages at once
/// (`QueryWorkingSetEx`: the state of each page asked about, no walk); a
/// page not in the working set may still be there (never touched, or
/// trimmed), and a one-byte read through the kernel says.
/// A page that is committed and may not be read counts as not there, which
/// is what the callers ask for: they read or write the memory next.
fn readable(at: usize, len: usize, all: bool) -> (usize, usize) {
    use windows_sys::Win32::System::ProcessStatus::{K32QueryWorkingSetEx, PSAPI_WORKING_SET_EX_INFORMATION};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    const KERNEL_PAGE: usize = 4096;
    let (first, last) = (at / KERNEL_PAGE, at.saturating_add(len - 1) / KERNEL_PAGE);
    let of = last - first + 1;
    let mut there = 0;
    // SAFETY: plain data.
    let mut info: [PSAPI_WORKING_SET_EX_INFORMATION; 256] = unsafe { std::mem::zeroed() };
    let mut page = first;
    while page <= last {
        let n = (last - page + 1).min(info.len());
        for (i, entry) in info[..n].iter_mut().enumerate() {
            entry.VirtualAddress = ((page + i) * KERNEL_PAGE) as *mut _;
        }
        // SAFETY: `n` entries of the size given; our own process.
        let asked = unsafe {
            K32QueryWorkingSetEx(
                GetCurrentProcess(),
                info.as_mut_ptr().cast(),
                (n * size_of::<PSAPI_WORKING_SET_EX_INFORMATION>()) as u32,
            )
        } != 0;
        for (i, entry) in info[..n].iter().enumerate() {
            // Bit 0 of the answer: the page is in the working set.
            // SAFETY: plain data the query filled in.
            let valid = asked && unsafe { entry.VirtualAttributes.Flags } & 1 != 0;
            let mut byte = [0u8];
            if valid || crate::host::read_into(((page + i) * KERNEL_PAGE) as *const u8, &mut byte) {
                there += 1;
            } else if all {
                return (there, of);
            }
        }
        page += n;
    }
    (there, of)
}

fn committed_by_query(at: *const u8, len: usize) -> bool {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, VirtualQuery};
    let mut p = at as usize;
    let end = p + len;
    while p < end {
        // SAFETY: plain data filled in by the query.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        let n = unsafe { VirtualQuery(p as *const _, &mut info, size_of_val(&info)) };
        if n == 0 || info.State != MEM_COMMIT {
            return false;
        }
        p = info.BaseAddress as usize + info.RegionSize;
    }
    true
}

/// How many bytes of `[at, at + len)` are committed memory: all of a
/// texture that is there, some of one streaming in (its smaller mips lie
/// at the start of its memory, and their pages are mapped first), none of
/// one not there. With neither the first nor the last page committed the
/// answer is none without a look at the pages between (two queries for the
/// slots whose texture is away, which are asked again and again).
pub(crate) fn mapped_bytes(at: *const u8, len: usize) -> u64 {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEMORY_BASIC_INFORMATION, VirtualQuery};
    if len == 0 {
        return 0;
    }
    let start = at as usize;
    let end = start.saturating_add(len);
    // Streamed textures lie in views of physical pages, of which the runtime
    // knows which are there: one look, where the host was asked for every
    // 64 KiB of the texture (and once more for each that is not there).
    // `VICTORY_MAPPED_BY_VIEWS=0`: the host is asked, as before.
    if by_views()
        && let Some(there) = crate::inplace::shown_bytes(start, len)
    {
        return there;
    }
    if !committed(at, 1) && !committed((end - 1) as *const u8, 1) {
        return 0;
    }
    if !by_query() {
        static BY_PAGE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *BY_PAGE.get_or_init(|| wombatvi_formats::switch::on("VICTORY_MAPPED_BY_PAGE")) {
            // By page, without the walk: whole pages, cut to the range.
            let (there, _) = readable(start, len, false);
            return (there as u64 * 4096).min(len as u64);
        }
        // By 64 KiB block, one page asked of each: the title's memory is
        // mapped in blocks of that size (the console's page), and the
        // answer is a measure of how much of a texture has arrived, not a
        // promise that every byte can be read (the upload reads through the
        // kernel). By page, a texture half there cost a failed kernel read
        // for each of its missing pages, every frame it stayed due: 1,663
        // textures "uploaded in part" kept the pass over the heap's views at
        // 90-160 ms a frame (run 81). `VICTORY_MAPPED_BY_PAGE=1`: by page.
        const BLOCK: usize = 64 << 10;
        let mut there = 0u64;
        let mut block = start & !(BLOCK - 1);
        while block < end {
            let (lo, hi) = (block.max(start), block.saturating_add(BLOCK).min(end));
            if readable(lo, 1, true).0 == 1 {
                there += (hi - lo) as u64;
            }
            block = block.saturating_add(BLOCK);
        }
        return there;
    }
    let (mut p, mut there) = (start, 0u64);
    while p < end {
        // SAFETY: plain data filled in by the query.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        let n = unsafe { VirtualQuery(p as *const _, &mut info, size_of_val(&info)) };
        let next = (info.BaseAddress as usize).saturating_add(info.RegionSize).min(end);
        if n == 0 || next <= p {
            break;
        }
        if info.State == MEM_COMMIT {
            there += (next - p) as u64;
        }
        p = next;
    }
    there
}

/// The staging state of a title texture, made on first use.
fn staging(resource: This, copy: &crate::resource::HostTexture, first: u32) -> Option<owner::Staged> {
    staging_with_budget(resource, copy, first, |_, _| true)
}

fn staging_with_budget(
    resource: This,
    copy: &crate::resource::HostTexture,
    first: u32,
    admit: impl FnOnce(u64, u64) -> bool,
) -> Option<owner::Staged> {
    let texture = &copy.texture;
    // Asked before the table is locked: the sweep lets go of a staging
    // buffer with its texture's host side locked, in that order.
    let on_demand = crate::resource::host_tiled(resource).is_some();
    // One maker at a time, as when the table's own lock was held across
    // making (one staging buffer per texture, never two raced in); finds
    // go to the C17 owner without it.
    static MAKING: Mutex<()> = Mutex::new(());
    let _making = MAKING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = owner::find(resource as usize)
        && s.first <= first.max(copy.base)
        && s.serial == copy.serial
    {
        return admit(s.read as u64, s.bytes).then_some(s);
    }
    let (memory, desc) = crate::resource::texture_memory(resource)?;
    // TEXTURE.NUKE P0.3: the Fortran engine's layout of the first plane
    // (`wtl::first_plane`) gives the levels read, the bytes read, the
    // footprint check and the detile; it refuses what the Rust `Texture`
    // refused (`read_from_equals_the_rust_rule`). The Rust layout is made
    // only on demand (`Staging::reference`).
    let Some((native, _)) = crate::resource::native_layout(&desc) else {
        once!(
            ?desc,
            "texture contents without a console layout not uploaded"
        );
        return None;
    };
    if wombatvi_formats::texture::Swizzle(native.desc.swizzle).xor() {
        once!(?desc, "texture contents in an XOR mode not uploaded");
        return None;
    }
    // TEXTURE.NUKE P0.3, MSAA: neither engine addresses a multisampled
    // layout (no sample pattern), and D3D12 copies no buffer into a
    // multisampled texture: the recorded copy made the list fail to close
    // (E_INVALIDARG), a host failure. Its host copy keeps what the host
    // renders, as for XOR. (`sampled_tests` MSAA test.)
    if native.desc.samples > 1 {
        once!(?desc, "multisampled texture contents not uploaded (no console sample layout; D3D12 copies no buffer into MSAA)");
        return None;
    }
    let host = host()?;
    // SAFETY: a live resource.
    let d = unsafe { texture.GetDesc() };
    let level0 = copy.base;
    let mips = level0 + u32::from(d.MipLevels);
    let first = crate::resource::read_from(&native, first).max(level0).min(mips - 1);
    let read = wtl::bytes_from(&native, first) as usize;
    let count = if d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE3D {
        mips - first
    } else {
        (mips - first) * u32::from(d.DepthOrArraySize)
    };
    let mut footprints = vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); count as usize];
    let mut rows = vec![0u32; count as usize];
    let mut total = 0;
    // SAFETY: outputs for `count` subresources.
    unsafe {
        host.device.GetCopyableFootprints(
            &d,
            first - level0,
            count,
            0,
            Some(footprints.as_mut_ptr()),
            Some(rows.as_mut_ptr()),
            None,
            Some(&mut total),
        );
    }
    // TEXTURE.NUKE P0.3: the footprints D3D12 gave must hold the guest
    // subresources (the Fortran engine's layout; one batched check). A
    // misfit is counted and logged once per kind; the upload goes on as
    // before (evidence for SKIN/PHONE, not a correction).
    if let Some((i, status)) = wtl::upload_check(&native, first, mips - first, &footprints, &rows, total) {
        static LOGGED: [std::sync::Once; 9] = [const { std::sync::Once::new() }; 9];
        LOGGED[status.clamp(0, 8) as usize].call_once(|| {
            tracing::warn!(
                status,
                subresource = i,
                host_format = d.Format.0,
                ?desc,
                "P0.3: a host upload footprint does not hold its guest subresource (1 row bytes, 2 rows, 3 depth, 4 width, 5 alignment, 6 bounds, 7 mip/slice, 8 stand-in format); every one is counted"
            );
        });
    }
    if !admit(read as u64, total) {
        return None;
    }
    let pooled = if staging_fails(1) { None } else { crate::pool::staging(host, total) };
    let (piece, buffer, base, data) = match pooled {
        Some((piece, buffer, base, data)) => (Some(piece), buffer, base, data),
        None => {
            if staging_fails(2) {
                return None;
            }
            let speculative = PICKING.get().is_some() && !BAKING.get();
            if crate::residency::upload_refused()
                || (speculative && !crate::residency::allow_staging_growth(false))
            {
                crate::residency::note_staging_deferred();
                return None;
            }
            let (buffer, data) = host.upload_buffer(total)?;
            crate::host::name(&buffer, || {
                format!(
                    "staging of {resource:?} {}x{}x{} f{}",
                    d.Width, d.Height, d.DepthOrArraySize, d.Format.0
                )
            });
            (None, buffer, 0, data)
        }
    };
    tracing::debug!(?desc, total, "texture contents uploaded from title memory");
    let s = owner::make(Staging {
        buffer: crate::resource::NativeTexture::new(buffer),
        base,
        _piece: piece,
        #[cfg(feature = "diagnostics")]
        size: total,
        data,
        footprints,
        #[cfg(feature = "hybrid-preload")]
        detile_plans: std::sync::OnceLock::new(),
        #[cfg(feature = "diagnostics")]
        reference: std::sync::OnceLock::new(),
        rows,
        layout: native,
        mips,
        first,
        level0,
        read,
        serial: copy.serial,
        holds: copy.holds.clone(),
        once: std::sync::atomic::AtomicBool::new(once() && !on_demand && PICKING.get().is_some()),
        bytes: total,
        memory,
        last: Mutex::default(),
        generation: generation::Generation::new(),
        ready_us: std::sync::atomic::AtomicU64::new(0),
        used: std::sync::atomic::AtomicU64::new(crate::host::moment()),
        expected: std::sync::atomic::AtomicU64::new(0),
        on_demand,
        detiled: std::sync::atomic::AtomicU32::new(0),
        judged: [const { std::sync::atomic::AtomicU64::new(0) }; 2],
        waiting: std::sync::atomic::AtomicU64::new(0),
        exact: std::sync::atomic::AtomicBool::new(BAKING.get()),
        record: std::sync::atomic::AtomicPtr::new(std::ptr::null_mut()),
    }, total)?;
    if !owner::publish(resource as usize, &s) {
        once!("staging: the native owner's table could not grow; the upload goes on unpublished");
    }
    Some(s)
}

#[cfg(test)]
mod title_memory_tests {
    use super::{digest, note_partial_bytes, with_pinned_source, with_title};

    #[test]
    fn skipped_sparse_zero_read_does_not_claim_staging_contents() {
        let old = digest(&[1; 16]);
        let zero = digest(&[0; 16]);
        let mut last = Some(old);
        assert!(!note_partial_bytes(&mut last, zero, &[0; 16]));
        assert_ne!(last, Some(zero));
        let changed = digest(&[2; 16]);
        assert!(note_partial_bytes(&mut last, changed, &[2; 16]));
        assert_eq!(last, Some(changed));
    }

    /// Whether memory is all there is answered by the runtime's views of
    /// physical pages where they lie, and by Windows where none does.
    #[test]
    fn all_there_asks_the_views_where_they_lie() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree};
        const BLOCK: usize = 64 << 10;
        // SAFETY: a reservation of our own, its first two blocks committed.
        let at = unsafe {
            let at = VirtualAlloc(std::ptr::null(), 4 * BLOCK, MEM_RESERVE, PAGE_READWRITE);
            VirtualAlloc(at, 2 * BLOCK, MEM_COMMIT, PAGE_READWRITE);
            at as usize
        };
        let there = |len| super::all_there(at as *const u8, len);
        assert!(there(2 * BLOCK));
        assert!(!there(3 * BLOCK));
        // The runtime's views of the first two blocks answer for them.
        for block in 0..2 {
            crate::title_memory_view(at + block * BLOCK, BLOCK, 9, 0);
        }
        assert!(there(2 * BLOCK));
        assert!(!there(3 * BLOCK));
        crate::inplace::views_gone(at, 4 * BLOCK);
        // SAFETY: our reservation, released whole.
        unsafe { VirtualFree(at as *mut _, 0, MEM_RELEASE) };
    }

    /// Title memory whose tail is reserved and not committed reads through
    /// the copy as its bytes and then zeros, without a fault; so does
    /// memory a page of which is taken away between two reads, and the
    /// zeros are zeros whatever the read buffer held before.
    #[test]
    fn an_uncommitted_tail_reads_as_zeros() {
        use windows_sys::Win32::System::Memory::*;
        const HEAD: usize = 0xb_0000;
        const SIZE: usize = 0x20_0000;
        // SAFETY: a private reservation of our own; only committed pages
        // are written in place, and nothing else reads them in place.
        unsafe {
            // The read buffer holds something else first.
            let other = vec![0x77u8; SIZE];
            with_title(other.as_ptr(), SIZE, |bytes| assert!(bytes.iter().all(|&b| b == 0x77)));
            let base = VirtualAlloc(std::ptr::null(), SIZE, MEM_RESERVE, PAGE_NOACCESS).cast::<u8>();
            assert!(!base.is_null());
            assert_eq!(VirtualAlloc(base.cast(), HEAD, MEM_COMMIT, PAGE_READWRITE), base.cast());
            base.write_bytes(0x5a, HEAD);
            // (`None` too while a parallel test holds the mapping lock: it does not wait.)
            let pinned = (0..1000).find_map(|_| {
                let r = with_pinned_source(base, HEAD, digest);
                if r.is_none() {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                r
            });
            assert_eq!(pinned, Some(digest(&vec![0x5a; HEAD])));
            assert!(with_pinned_source(base, SIZE, |_| ()).is_none());
            with_title(base, SIZE, |bytes| {
                assert!(bytes[..HEAD].iter().all(|&b| b == 0x5a), "what is mapped");
                assert!(bytes[HEAD..].iter().all(|&b| b == 0), "what is not: zeros");
            });
            // The title takes a page in the middle away: zeros from then
            // on, the rest as before.
            assert_ne!(VirtualFree(base.add(0x4_0000).cast(), 0x1_0000, MEM_DECOMMIT), 0);
            with_title(base, SIZE, |bytes| {
                assert!(bytes[..0x4_0000].iter().all(|&b| b == 0x5a));
                assert!(bytes[0x4_0000..0x5_0000].iter().all(|&b| b == 0));
                assert!(bytes[0x5_0000..HEAD].iter().all(|&b| b == 0x5a));
                assert!(bytes[HEAD..].iter().all(|&b| b == 0));
            });
            assert_ne!(VirtualFree(base.cast(), 0, MEM_RELEASE), 0);
        }
    }

    /// The texture both device-loss runs named last (16 texels wide, 4 or 8
    /// high, format 10, layout 0x100, console flags 0x300000; its memory
    /// began 0x300 into a page in run 73 and 0x700 in run 72, and here also
    /// 0xf00, so that a page line runs through it): what the detiling is
    /// given and what it writes are the same read in place and read through
    /// the copy, and the rows it writes end where the staging buffer the
    /// host sizes for it ends (896 bytes for 4 rows of 128 bytes 256 apart,
    /// 1,920 for 8).
    #[test]
    fn the_small_texture_of_runs_72_and_73_detiles_the_same_both_ways() {
        use windows_sys::Win32::System::Memory::*;
        for (height, within) in [(4u32, 0x300usize), (8, 0x700), (4, 0xf00), (8, 0xf00)] {
            // The description as the log printed it, word for word.
            let words: [u32; 14] = [3, 0, 0, 0, 16, 0, height, 65537, 10, 1, 0, 256, 3_145_728, 0];
            // SAFETY: fourteen words are a resource description (56 bytes,
            // plain numbers).
            let desc: crate::resource::ResourceDesc = unsafe { std::mem::transmute(words) };
            let layout = crate::resource::texture_layout(&desc)
                .expect("a console layout")
                .planes[0]
                .layout
                .clone();
            let size = layout.size as usize;
            let (row, pitch) = (16 * 8, 256usize);
            assert!(size >= row * height as usize, "the layout holds every texel");
            // Committed pages and a reserved one after them; the texture
            // begins `within` bytes into the first, as the title placed it.
            // SAFETY: our own reservation; the committed part is written
            // and read in place, by this thread alone.
            unsafe {
                let pages = size.div_ceil(4096) + 1;
                let base = VirtualAlloc(std::ptr::null(), (pages + 1) * 4096, MEM_RESERVE, PAGE_NOACCESS).cast::<u8>();
                assert!(!base.is_null());
                assert_eq!(VirtualAlloc(base.cast(), pages * 4096, MEM_COMMIT, PAGE_READWRITE), base.cast());
                for i in 0..pages * 4096 {
                    base.add(i).write((i * 7 + i / 251) as u8);
                }
                let memory = base.add(within);
                let in_place = std::slice::from_raw_parts(memory, size);
                // The bytes: the same in place and through the copy.
                with_title(memory, size, |copied| assert_eq!(copied, in_place));
                // What the detiling writes: the same, and inside the bytes
                // the host's staging buffer for this texture has.
                let staged = (height as usize - 1) * pitch + row;
                assert_eq!(staged, if height == 4 { 896 } else { 1920 });
                let detile = |tiled: &[u8]| {
                    // The slice `Staging::detile` hands over: whole rows.
                    let mut linear = vec![0xeeu8; pitch * height as usize];
                    layout
                        .detile(tiled, 0, 0, &mut linear, pitch, pitch * height as usize)
                        .expect("detiled");
                    linear
                };
                let direct = detile(in_place);
                let through = with_title(memory, size, |copied| detile(copied));
                assert_eq!(direct, through);
                for y in 0..height as usize {
                    assert!(direct[y * pitch..][..row].iter().any(|&b| b != 0xee), "row {y} written");
                    assert!(direct[y * pitch + row..(y + 1) * pitch].iter().all(|&b| b == 0xee), "nothing past row {y}");
                }
                // A buffer of exactly the staged bytes is enough.
                let mut exact = vec![0u8; staged];
                layout
                    .detile(in_place, 0, 0, &mut exact, pitch, pitch * height as usize)
                    .expect("the staging buffer's bytes are enough");
                assert_ne!(VirtualFree(base.cast(), 0, MEM_RELEASE), 0);
            }
        }
    }
}

/// Claims through the C17 state machine ([`generation`]; ported from
/// Belobug/VIctory-Belobug-AMD 5d6bd84's `claim_upload`).
#[cfg(test)]
mod prelude_upload_tests {
    use super::generation::Generation;

    /// The first upload is claimed, a second list of the submission skips,
    /// an unchanged texture skips, a changed one is claimed in the same
    /// submission, every time it changes.
    #[test]
    fn first_upload_clean_skip_and_immediate_same_frame_reupload() {
        let g = Generation::new();
        assert_eq!(g.claim(), Some(true));
        assert_eq!(g.claim(), None);
        assert_eq!(g.claim(), None);
        g.mark_dirty();
        assert_eq!(g.claim(), Some(false));
        g.mark_dirty();
        assert_eq!(g.claim(), Some(false));
    }

    /// TEXTURE.NUKE P0.6: a claim is timed from its detile, an untimed one
    /// (0) is not counted. (Totals are process-wide: compared, not equal.)
    #[test]
    fn publication_latency_is_timed_from_the_detile() {
        let before = super::publication_latency();
        let ready = super::publication_now_us();
        std::thread::sleep(std::time::Duration::from_millis(3));
        super::note_publication(ready);
        let after = super::publication_latency();
        assert!(after[0] > before[0]);
        assert!(after[1] >= before[1] + 3000);
        assert!(after[2] >= 3000);
    }

    /// TEXTURE.NUKE P0.5: a detile that fails part-way (`detile_into_staging`
    /// marks dirty, then on failure `detile_failed`) is never claimed,
    /// neither as a first upload nor as a reupload; the next complete detile
    /// is, and a first upload that never happened is still first.
    #[test]
    fn an_incomplete_generation_is_never_published() {
        let g = Generation::new();
        let detile = |ok: bool| {
            g.mark_dirty();
            if ok {
                g.detile_complete();
            } else {
                g.detile_failed();
            }
        };
        detile(false);
        assert_eq!(g.claim(), None);
        assert_eq!(g.claim(), None);
        detile(true);
        assert_eq!(g.claim(), Some(true));
        assert_eq!(g.claim(), None);
        // A later failure keeps the last complete generation on the host.
        detile(false);
        assert_eq!(g.claim(), None);
        detile(true);
        assert_eq!(g.claim(), Some(false));
    }

    /// A ring of three buffers written in turn (a video's) never shows a
    /// picture older than the one its buffer holds, a held picture
    /// included.
    #[test]
    fn three_buffer_ring_never_displays_stale_frame() {
        let ring: [Generation; 3] = std::array::from_fn(|_| Generation::new());
        let mut shown = [0u32; 3];
        let schedule = [
            (0, 1, true),
            (1, 2, true),
            (2, 3, true),
            (0, 4, true),
            (1, 5, true),
            (1, 5, false),
            (2, 6, true),
            (0, 7, true),
            (1, 8, true),
            (2, 9, true),
            (0, 10, true),
            (1, 11, true),
        ];
        for (slot, picture, changed) in schedule {
            let g = &ring[slot];
            if changed {
                g.mark_dirty();
            }
            if g.claim().is_some() {
                shown[slot] = picture;
            }
            assert_eq!(shown[slot], picture, "slot {slot} shows picture {} instead of {picture}", shown[slot]);
        }
    }
}

/// How long this PC's card takes to make the allocations a staged texture needs, for
/// `cargo test -p wombatvi-gpu allocation_costs -- --ignored --nocapture`.
#[cfg(test)]
mod allocation_costs {
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;

    fn texture(size: u32) -> D3D12_RESOURCE_DESC {
        D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(size),
            Height: size,
            DepthOrArraySize: 1,
            MipLevels: 0,
            Format: DXGI_FORMAT_BC7_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        }
    }

    fn buffer(size: u64) -> D3D12_RESOURCE_DESC {
        D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: size,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        }
    }

    fn committed(device: &ID3D12Device, kind: D3D12_HEAP_TYPE, flags: D3D12_HEAP_FLAGS, desc: &D3D12_RESOURCE_DESC) -> ID3D12Resource {
        let heap = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
        let state = if kind == D3D12_HEAP_TYPE_UPLOAD { D3D12_RESOURCE_STATE_GENERIC_READ } else { D3D12_RESOURCE_STATE_COMMON };
        let mut out = None;
        // SAFETY: plain creation.
        unsafe { device.CreateCommittedResource(&heap, flags, desc, state, None, &mut out) }.expect("committed");
        out.unwrap()
    }

    fn timed(what: &str, n: usize, threads: usize, make: &(dyn Fn(usize) -> ID3D12Resource + Sync)) {
        let began = std::time::Instant::now();
        let all: Vec<_> = std::thread::scope(|s| {
            (0..threads)
                .map(|t| s.spawn(move || (t..n).step_by(threads).map(make).collect::<Vec<_>>()))
                .collect::<Vec<_>>()
                .into_iter()
                .flat_map(|h| h.join().unwrap())
                .collect()
        });
        let took = began.elapsed().as_secs_f64() * 1e3;
        println!("{what}, {threads} thread(s): {n} in {took:.1} ms, {:.0} us each", took * 1e3 / n as f64);
        drop(all);
    }

    /// What a look at how much of a texture is there costs: by questions to
    /// the host, and by the runtime's record of its views.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn look_costs() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
        const BLOCK: usize = 64 << 10;
        for (name, blocks, there) in [("350 KB, all there", 6, 6), ("22 MB, all there", 350, 350), ("22 MB, 1 MB there", 350, 16)] {
            let make = || {
                // SAFETY: a reservation of our own, of which the first part
                // is committed and touched.
                unsafe {
                    let at = VirtualAlloc(std::ptr::null(), blocks * BLOCK, MEM_RESERVE, PAGE_READWRITE);
                    VirtualAlloc(at, there * BLOCK, MEM_COMMIT, PAGE_READWRITE);
                    std::ptr::write_bytes(at.cast::<u8>(), 1, there * BLOCK);
                    at as usize
                }
            };
            let (asked, noted) = (make(), make());
            for block in 0..there {
                crate::title_memory_view(noted + block * BLOCK, BLOCK, 9, 0);
            }
            for (how, at) in [("asking the host", asked), ("by the views", noted)] {
                const N: u32 = 200;
                let began = std::time::Instant::now();
                for _ in 0..N {
                    assert_eq!(super::mapped_bytes(at as *const u8, blocks * BLOCK), (there * BLOCK) as u64);
                }
                println!("{name}, {how}: {:.1} us a look", began.elapsed().as_secs_f64() * 1e6 / f64::from(N));
            }
            crate::inplace::views_gone(noted, blocks * BLOCK);
        }
    }

    /// What the pass over textures picked by index pays per slot outside its
    /// timed parts (2026-11-26): asking whether a staged texture's memory is
    /// all there (`staged(_, true)`, a question per 256 pages), and the
    /// fingerprint of 48 KiB made after each upload and each texture found
    /// the same. For `cargo test -p wombatvi-gpu --release --lib pass_costs --
    /// --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn pass_costs() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
        use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        for mb in [1usize, 4, 16] {
            let len = mb << 20;
            // SAFETY: memory of our own, committed and touched.
            let at = unsafe {
                let at = VirtualAlloc(std::ptr::null(), len, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
                std::ptr::write_bytes(at.cast::<u8>(), 1, len);
                at as usize
            };
            const N: u32 = 200;
            let began = std::time::Instant::now();
            for _ in 0..N {
                assert!(super::committed(at as *const u8, len));
            }
            println!("{mb} MB, all in the working set: whether it is all there, {:.1} us", began.elapsed().as_secs_f64() * 1e6 / f64::from(N));
            // Pages out of the working set (trimmed, as Windows does to a
            // process under pressure) are asked again by a read of a byte.
            let mut worst = 0f64;
            for _ in 0..5 {
                // SAFETY: our own process.
                unsafe { K32EmptyWorkingSet(GetCurrentProcess()) };
                let began = std::time::Instant::now();
                assert!(super::committed(at as *const u8, len));
                worst = worst.max(began.elapsed().as_secs_f64() * 1e6);
            }
            println!("{mb} MB, just trimmed from the working set: {worst:.1} us");
            let began = std::time::Instant::now();
            for _ in 0..N {
                std::hint::black_box(super::fingerprint(at as u64, len as u64));
            }
            println!("{mb} MB: a fingerprint, {:.1} us", began.elapsed().as_secs_f64() * 1e6 / f64::from(N));
        }
    }

    /// The digest tells every length and every changed byte apart, zeros
    /// among them.
    #[test]
    fn a_digest_tells_bytes_apart() {
        use super::digest;
        let zeros = [0u8; 400];
        let mut seen: Vec<super::Digest> = (0..400).map(|n| digest(&zeros[..n])).collect();
        for at in 0..400 {
            for value in [1u8, 0x80, 0xff] {
                let mut bytes = zeros;
                bytes[at] = value;
                seen.push(digest(&bytes));
            }
        }
        let text: Vec<u8> = (0..400u32).map(|i| ((i * 37) >> 2) as u8).collect();
        for at in 0..399 {
            let mut bytes = text.clone();
            bytes.swap(at, at + 1);
            if bytes != text {
                seen.push(digest(&bytes));
            }
        }
        seen.push(digest(&text));
        let n = seen.len();
        seen.sort_unstable_by_key(|d| d.0);
        seen.dedup();
        assert_eq!(seen.len(), n);
        assert_eq!(digest(&text), digest(&text.clone()));
    }

    /// What a texture met for the first time costs, by step, in
    /// milliseconds a megabyte on one thread: for whether a store of
    /// detiled copies on disk could be worth it (its key is a hash of the
    /// title's bytes, so reading and hashing them stay; `VICTORY_BENCH_FILE`
    /// is a big file to read past the system's cache).
    #[test]
    #[ignore = "a measurement, not a check"]
    fn cold_texture_costs() {
        let Some(host) = crate::host::host() else { return };
        let desc = [3u32, 0, 0, 0, 1024, 0, 1024, 0xb_0001, 98, 1, 0, 0x105, 0, 0];
        // SAFETY: 56 bytes in the description's layout.
        let desc = unsafe { desc.as_ptr().cast::<crate::resource::ResourceDesc>().read_unaligned() };
        let layout = crate::resource::texture_layout(&desc).unwrap().planes[0].layout.clone();
        let size = layout.size as usize;
        let title: Vec<u8> = (0..size).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
        let (_buffer, up) = host.upload_buffer(2 * layout.size).unwrap();
        // SAFETY: the mapping.
        let up = unsafe { std::slice::from_raw_parts_mut(up, 2 * size) };
        let mut read = vec![0u8; size];
        const N: u32 = 200;
        let per_mb = |t: std::time::Duration| t.as_secs_f64() * 1e3 / (f64::from(N) * size as f64 / 1e6);
        let timed = |what: &str, f: &mut dyn FnMut()| {
            f();
            let started = std::time::Instant::now();
            (0..N).for_each(|_| f());
            println!("{what}: {:.3} ms/MB", per_mb(started.elapsed()));
        };
        timed("read through the kernel or a safe copy", &mut || {
            std::hint::black_box(crate::host::read_into(title.as_ptr(), &mut read));
        });
        timed("blake3", &mut || {
            std::hint::black_box(blake3::hash(&title));
        });
        timed("digest", &mut || {
            std::hint::black_box(super::digest(&title));
        });
        timed("detiled into upload memory", &mut || {
            let mut at = 0;
            for (mip, m) in layout.mips.iter().enumerate() {
                let pitch = (m.width as usize * 16).next_multiple_of(256);
                let len = pitch * m.height as usize;
                layout.detile(&title, mip as u32, 0, &mut up[at..at + len], pitch, len).unwrap();
                at += len.next_multiple_of(512);
            }
        });
        timed("copied into upload memory", &mut || up[..size].copy_from_slice(&title));
        if let Some(file) = std::env::var_os("VICTORY_BENCH_FILE") {
            use std::os::windows::fs::{FileExt, OpenOptionsExt};
            const NO_BUFFERING: u32 = 0x2000_0000;
            let file = std::fs::OpenOptions::new().read(true).custom_flags(NO_BUFFERING).open(file).unwrap();
            let len = file.metadata().unwrap().len();
            let mut block = vec![0u8; size + 4096];
            let skew = block.as_ptr().align_offset(4096);
            let n = size / 4096 * 4096;
            let mut at = 0u64;
            timed("read from the disk, one request at a time", &mut || {
                at = (at + 7919 * 4096 * 64) % (len - n as u64) / 4096 * 4096;
                file.seek_read(&mut block[skew..skew + n], at).unwrap();
            });
        }
    }

    #[test]
    #[ignore = "a measurement, not a check"]
    fn allocation_costs() {
        let Some(host) = crate::host::host() else { return };
        let device = &host.device;
        let not_zeroed = D3D12_HEAP_FLAG_CREATE_NOT_ZEROED;
        const N: usize = 1000;
        for size in [128u32, 512, 1024] {
            let (t, b) = (texture(size), buffer(u64::from(size * size) * 4 / 3 + 65536));
            println!("-- BC7 {size}x{size}");
            for threads in [1, 4, 8] {
                timed("texture committed", N, threads, &|_| committed(device, D3D12_HEAP_TYPE_DEFAULT, D3D12_HEAP_FLAG_NONE, &t));
                timed("texture committed not zeroed", N, threads, &|_| committed(device, D3D12_HEAP_TYPE_DEFAULT, not_zeroed, &t));
                let mapped = |flags| {
                    let b = &b;
                    move |_| {
                        let r = committed(device, D3D12_HEAP_TYPE_UPLOAD, flags, b);
                        let mut data = std::ptr::null_mut();
                        // SAFETY: a live upload buffer.
                        unsafe { r.Map(0, None, Some(&mut data)) }.unwrap();
                        // SAFETY: the first byte of the mapping (its first touch).
                        unsafe { data.cast::<u8>().write_volatile(1) };
                        r
                    }
                };
                timed("staging committed and mapped", N, threads, &mapped(D3D12_HEAP_FLAG_NONE));
                timed("staging committed and mapped, not zeroed", N, threads, &mapped(not_zeroed));
            }
            // SAFETY: plain query.
            let info = unsafe { device.GetResourceAllocationInfo(0, &[t]) };
            let per_heap = ((64u64 << 20) / info.SizeInBytes).max(1) as usize;
            let heaps: Vec<ID3D12Heap> = (0..N.div_ceil(per_heap))
                .map(|_| {
                    let desc = D3D12_HEAP_DESC {
                        SizeInBytes: per_heap as u64 * info.SizeInBytes,
                        Properties: D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES | not_zeroed,
                        ..Default::default()
                    };
                    let mut heap = None;
                    // SAFETY: plain creation.
                    unsafe { device.CreateHeap(&desc, &mut heap) }.expect("heap");
                    heap.unwrap()
                })
                .collect();
            let place = |i: usize| {
                let mut out: Option<ID3D12Resource> = None;
                let at = (i % per_heap) as u64 * info.SizeInBytes;
                // SAFETY: a part of a live heap no other texture has.
                unsafe { device.CreatePlacedResource(&heaps[i / per_heap], at, &t, D3D12_RESOURCE_STATE_COMMON, None, &mut out) }.expect("placed");
                out.unwrap()
            };
            timed("texture placed in 64 MB heaps", N, 1, &place);
            timed("texture placed in 64 MB heaps", N, 8, &place);
        }
    }
}

/// TEXTURE.NUKE P0.7: the production upload path on the card, not a
/// fixture of its parts: a title texture made through the title's own
/// `CreateCommittedResource`, its memory written in the console layout
/// (SW_64KB_S), `upload_from` on a host list (host copy, `Staging`, pooled
/// staging, generation claim, `record_upload`), submitted, and the host
/// copy read back whole and compared byte for byte with the known texels.
/// Also: a list that recorded the upload and was abandoned (closed, never
/// submitted) must not leave a later list without the upload, and a new
/// generation the title wrote must replace the old one on the card.
/// TEXTURE.NUKE P0.5: a staging buffer's COM reference in the native owner
/// (`Staging::buffer`): exactly one reference held, the same interface
/// borrowed, and given back when the owner goes.
#[cfg(test)]
mod staging_com_tests {
    use windows::core::{IUnknown_Vtbl, Interface};

    /// The object's reference count (AddRef then Release).
    pub(super) fn references(resource: &windows::Win32::Graphics::Direct3D12::ID3D12Resource) -> u32 {
        let raw = resource.as_raw();
        // SAFETY: a live COM object; the vtable's first entries are IUnknown's.
        unsafe {
            let vtable = *(raw as *const *const IUnknown_Vtbl);
            ((*vtable).AddRef)(raw);
            ((*vtable).Release)(raw)
        }
    }

    #[test]
    fn a_staging_buffer_reference_is_held_natively_and_given_back() {
        let Some(host) = crate::host::host() else {
            println!("no host GPU, skipped");
            return;
        };
        let (buffer, _data) = host.upload_buffer(1 << 16).expect("an upload buffer");
        let before = references(&buffer);
        let owned = crate::resource::NativeTexture::new(buffer.clone());
        assert_eq!(references(&buffer), before + 1, "the native owner holds one reference");
        assert_eq!(owned.as_raw(), buffer.as_raw(), "the same interface is borrowed");
        drop(owned);
        assert_eq!(references(&buffer), before, "given back when the owner goes");
    }
}

#[cfg(test)]
mod production_upload_tests {
    use super::*;

    pub(crate) const SIDE: u32 = 64;
    pub(crate) const MIPS: u16 = 3;
    const COPY_SOURCE: u32 = 0x800;

    pub(crate) fn known(seed: &mut u32) -> Vec<Vec<u8>> {
        (0..u32::from(MIPS))
            .map(|level| {
                let side = (SIDE >> level) as usize;
                (0..side * side * 4)
                    .map(|_| {
                        *seed ^= *seed << 13;
                        *seed ^= *seed >> 17;
                        *seed ^= *seed << 5;
                        *seed as u8
                    })
                    .collect()
            })
            .collect()
    }

    /// Records `upload_from` and a read-back of every level of the host
    /// copy, submits, and gives the levels' bytes (padding stripped).
    pub(crate) fn upload_and_read(host: &crate::host::Host, this: This) -> Vec<Vec<u8>> {
        let copy = crate::resource::host_copy(this).expect("the host copy");
        // SAFETY: a live resource.
        let d = unsafe { copy.texture.GetDesc() };
        let parts = u32::from(d.MipLevels);
        let mut footprints = vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); parts as usize];
        let mut rows = vec![0u32; parts as usize];
        let mut total = 0u64;
        // SAFETY: outputs for `parts` subresources.
        unsafe {
            host.device.GetCopyableFootprints(&d, 0, parts, 0, Some(footprints.as_mut_ptr()), Some(rows.as_mut_ptr()), None, Some(&mut total));
        }
        // SAFETY: plain object creation; mapped for reading after the fence.
        let back: (ID3D12Resource, *const u8) = unsafe {
            let mut made: Option<ID3D12Resource> = None;
            host.device
                .CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() },
                    D3D12_HEAP_FLAG_NONE,
                    &D3D12_RESOURCE_DESC {
                        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                        Width: total,
                        Height: 1,
                        DepthOrArraySize: 1,
                        MipLevels: 1,
                        SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                        ..Default::default()
                    },
                    D3D12_RESOURCE_STATE_COPY_DEST,
                    None,
                    &mut made,
                )
                .expect("a read-back buffer");
            let made = made.expect("a read-back buffer");
            let mut data = std::ptr::null_mut();
            made.Map(0, None, Some(&mut data)).expect("mapped");
            (made, data.cast::<u8>().cast_const())
        };
        let list = host.new_list().expect("a host list");
        upload_from(&list, this, 0);
        crate::list::ensure_state(&list, this, COPY_SOURCE);
        for (i, f) in footprints.iter().enumerate() {
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::ManuallyDrop::new(Some(back.0.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: *f },
            };
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::ManuallyDrop::new(Some((*copy.texture).clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: i as u32 },
            };
            // SAFETY: an open list; both resources outlive its run.
            unsafe { list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None) };
            std::mem::drop(std::mem::ManuallyDrop::into_inner(to.pResource));
            std::mem::drop(std::mem::ManuallyDrop::into_inner(from.pResource));
        }
        list.close();
        host.execute_sync_internal(&list);
        footprints
            .iter()
            .zip(&rows)
            .map(|(f, &rows)| {
                let row = f.Footprint.Width as usize * 4;
                (0..rows as usize)
                    // SAFETY: the mapped read-back buffer, `total` bytes, after the fence.
                    .flat_map(|r| unsafe { std::slice::from_raw_parts(back.1.add(f.Offset as usize + r * f.Footprint.RowPitch as usize), row) }.to_vec())
                    .collect()
            })
            .collect()
    }

    #[test]
    #[ignore = "requires a hardware D3D12 adapter"]
    fn a_title_texture_reaches_the_card_through_the_production_upload_path() {
        let host = crate::host::host().expect("hardware D3D12 host");
        // DXGI 28 (R8G8B8A8_UNORM), SW_64KB_S (9).
        let this = crate::resource::test_texture(SIDE, SIDE, MIPS, 28, 9);
        let (memory, desc) = crate::resource::texture_memory(this).expect("title memory");
        let layout = crate::resource::texture_layout(&desc).expect("a console layout").planes[0].layout.clone();
        let write = |levels: &[Vec<u8>]| {
            // SAFETY: the texture's own title memory, `layout.size` bytes.
            let tiled = unsafe { std::slice::from_raw_parts_mut(memory.cast_mut(), layout.size as usize) };
            for (level, packed) in levels.iter().enumerate() {
                layout.tile(tiled, level as u32, 0, packed, (SIDE as usize >> level) * 4, 0).expect("tiling the known texels");
            }
        };
        let mut seed = 0x5bd1_e995u32;
        let first = known(&mut seed);
        write(&first);

        // An abandoned list: the upload recorded, the list closed and
        // dropped, never submitted.
        {
            let abandoned = host.new_list().expect("a host list");
            upload_from(&abandoned, this, 0);
            abandoned.close();
        }
        let read = upload_and_read(host, this);
        for (level, (got, want)) in read.iter().zip(&first).enumerate() {
            if let Some(at) = got.iter().zip(want).position(|(g, w)| g != w) {
                panic!("generation 1 level {level}: byte {at} on the card is {:#04x}, the title wrote {:#04x} (after an abandoned list)", got[at], want[at]);
            }
        }
        let state = super::owner::find(this as usize).map(|s| s.generation.uploaded());
        assert_eq!(state, Some(true), "generation 1 published");

        // A new generation: the title writes the texture again.
        let second = known(&mut seed);
        write(&second);
        let read = upload_and_read(host, this);
        for (level, (got, want)) in read.iter().zip(&second).enumerate() {
            if let Some(at) = got.iter().zip(want).position(|(g, w)| g != w) {
                let old = first[level][at];
                panic!("generation 2 level {level}: byte {at} on the card is {:#04x}, the title wrote {:#04x} (generation 1 had {old:#04x})", got[at], want[at]);
            }
        }
        eprintln!(
            "production upload path: {SIDE}x{SIDE} RGBA8, {MIPS} levels, SW_64KB_S title memory -> upload_from -> submitted -> read back byte-exact; abandoned list harmless; generation 2 replaced generation 1"
        );
        assert_eq!(crate::resource::release_test_texture(this), 0, "the title's last reference");
    }

    /// Writes `levels` into the title memory of `this` (SW_64KB_S).
    pub(crate) fn write_levels(this: This, levels: &[Vec<u8>]) {
        let (memory, desc) = crate::resource::texture_memory(this).expect("title memory");
        let layout = crate::resource::texture_layout(&desc).expect("a console layout").planes[0].layout.clone();
        // SAFETY: the texture's own title memory, `layout.size` bytes; one
        // thread writes it, while no list of it runs.
        let tiled = unsafe { std::slice::from_raw_parts_mut(memory.cast_mut(), layout.size as usize) };
        for (level, packed) in levels.iter().enumerate() {
            layout.tile(tiled, level as u32, 0, packed, (SIDE as usize >> level) * 4, 0).expect("tiling the known texels");
        }
    }

    pub(crate) fn same(read: &[Vec<u8>], want: &[Vec<u8>], what: &str) {
        for (level, (got, want)) in read.iter().zip(want).enumerate() {
            if let Some(at) = got.iter().zip(want).position(|(g, w)| g != w) {
                panic!("{what} level {level}: byte {at} on the card is {:#04x}, the title wrote {:#04x}", got[at], want[at]);
            }
        }
    }

    /// A probe of a texture: its host copy's COM object and its staging
    /// buffer's (if it has one), each with a reference of the probe's own,
    /// and whether the staging buffer is a pool block (the pool keeps one
    /// reference to a block).
    pub(crate) type Probe = (ID3D12Resource, Option<ID3D12Resource>, bool);

    pub(crate) fn probe(this: This) -> Probe {
        let copy = crate::resource::host_copy(this).expect("the host copy");
        let host_copy = (*copy.texture).clone();
        drop(copy);
        let staging = super::owner::find(this as usize);
        (host_copy, staging.as_ref().map(|s| (*s.buffer).clone()), staging.as_ref().is_some_and(|s| s._piece.is_some()))
    }

    /// The staging entry kept for the texture at `id`, as an address.
    pub(crate) fn staging_at(id: usize) -> Option<usize> {
        super::owner::find(id).map(|s| super::owner::Staged::as_ptr(&s) as usize)
    }

    /// Table entries in the C17 staging owner.
    fn kept() -> usize {
        super::owner::stats()[2] as usize
    }

    /// Staging records alive and their bytes (the C17 owner's counts).
    fn staged() -> [u64; 2] {
        let [alive, bytes, _] = super::owner::stats();
        [alive, bytes]
    }

    /// The process's ownership counts before a test, with nothing waiting
    /// for retirement.
    pub(crate) struct Baseline {
        staged: [u64; 2],
        held: u64,
        kept: usize,
    }

    pub(crate) fn baseline() -> Baseline {
        crate::host::drain_retired();
        Baseline { staged: staged(), held: crate::pool::held_bytes(), kept: kept() }
    }

    /// With every texture of the test released and the card idle: drains
    /// retirement, then requires every count back at `before` and every
    /// probed COM object held by the probes alone (and the pool, for a pool
    /// block): nothing kept, nothing released twice (a second release would
    /// take a probe's own reference away, or fault). Then the probes go,
    /// and the host copies' pool pieces must be back. Gives the staging pool
    /// blocks and the buffers of their own seen.
    pub(crate) fn settle(before: &Baseline, probes: Vec<Probe>, what: &str) -> (usize, usize) {
        use windows::core::Interface;
        let raw = |r: &ID3D12Resource| r.as_raw() as usize;
        crate::host::drain_retired();
        assert_eq!(kept(), before.kept, "{what}: no released texture keeps a staging entry");
        assert_eq!(staged(), before.staged, "{what}: every staging buffer given back");
        let held_by_probes = crate::pool::held_bytes();
        let mut copies: HashMap<usize, u32> = HashMap::new();
        let mut buffers: HashMap<usize, u32> = HashMap::new();
        for (copy, staging, _) in &probes {
            *copies.entry(raw(copy)).or_default() += 1;
            if let Some(staging) = staging {
                *buffers.entry(raw(staging)).or_default() += 1;
            }
        }
        // Textures other tests left alive may have pieces of the same pool
        // block: each of their staging entries holds one reference too.
        super::owner::each(|_, s| {
            if let Some(n) = buffers.get_mut(&raw(&s.buffer)) {
                *n += 1;
            }
        });
        for (i, (copy, staging, pooled)) in probes.iter().enumerate() {
            assert_eq!(super::staging_com_tests::references(copy), copies[&raw(copy)], "{what}, texture {i}: only the probes hold its host copy");
            if let Some(staging) = staging {
                let want = buffers[&raw(staging)] + u32::from(*pooled);
                assert_eq!(super::staging_com_tests::references(staging), want, "{what}, texture {i}: only the probes (and its pool block) hold its staging buffer");
            }
        }
        let blocks = probes.iter().filter(|p| p.2).filter_map(|p| p.1.as_ref().map(raw)).collect::<std::collections::HashSet<_>>().len();
        let own = probes.iter().filter(|p| !p.2 && p.1.is_some()).count();
        // The probes' references are the last: a placed host copy gives its
        // pool piece back when they go.
        drop(probes);
        assert_eq!(crate::pool::held_bytes(), before.held, "{what}: every pool piece of the host copies given back (the probes' last references held {held_by_probes} bytes)");
        (blocks, own)
    }

    /// TEXTURE.NUKE P0.5, the last item: concurrent allocation and release
    /// across threads and lists, abandoned lists, a texture released while
    /// a recorded list still names it, two lists recording one texture, and
    /// the exact final ownership ([`settle`]).
    /// Checks process-wide counts: run it alone, `--test-threads=1`.
    #[test]
    #[ignore = "requires a hardware D3D12 adapter; run alone (process-wide counts)"]
    fn concurrent_uploads_and_releases_give_every_reference_back_exactly_once() {
        const THREADS: u32 = 4;
        const ROUNDS: u32 = 16;
        let host = crate::host::host().expect("hardware D3D12 host");
        let before = baseline();

        let probes: Vec<Probe> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..THREADS)
                .map(|t| {
                    scope.spawn(move || {
                        let mut seed = 0x9e37_79b9u32 ^ (t + 1).wrapping_mul(0x85eb_ca6b);
                        let mut probes = Vec::new();
                        for round in 0..ROUNDS {
                            let this = crate::resource::test_texture(SIDE, SIDE, MIPS, 28, 9);
                            let first = known(&mut seed);
                            write_levels(this, &first);
                            let what = format!("thread {t} round {round}");
                            match round % 4 {
                                // An abandoned list first.
                                0 => {
                                    let abandoned = host.new_list().expect("a host list");
                                    upload_from(&abandoned, this, 0);
                                    abandoned.close();
                                    drop(abandoned);
                                    same(&upload_and_read(host, this), &first, &what);
                                }
                                // Two generations.
                                1 => {
                                    same(&upload_and_read(host, this), &first, &what);
                                    let second = known(&mut seed);
                                    write_levels(this, &second);
                                    same(&upload_and_read(host, this), &second, &format!("{what} generation 2"));
                                }
                                // Released by the title while a recorded list
                                // still names it; the list then runs.
                                2 => {
                                    same(&upload_and_read(host, this), &first, &what);
                                    let second = known(&mut seed);
                                    write_levels(this, &second);
                                    let list = host.new_list().expect("a host list");
                                    upload_from(&list, this, 0);
                                    list.close();
                                    probes.push(probe(this));
                                    assert_eq!(crate::resource::release_test_texture(this), 0, "{what}: the title's last reference");
                                    host.execute_sync_internal(&list);
                                    continue;
                                }
                                // Two lists record it; the later runs first.
                                _ => {
                                    let a = host.new_list().expect("a host list");
                                    let b = host.new_list().expect("a host list");
                                    upload_from(&a, this, 0);
                                    upload_from(&b, this, 0);
                                    a.close();
                                    b.close();
                                    host.execute_sync_internal(&b);
                                    host.execute_sync_internal(&a);
                                    same(&upload_and_read(host, this), &first, &what);
                                }
                            }
                            probes.push(probe(this));
                            assert_eq!(crate::resource::release_test_texture(this), 0, "{what}: the title's last reference");
                        }
                        probes
                    })
                })
                .collect();
            workers.into_iter().flat_map(|w| w.join().expect("a worker")).collect()
        });
        assert_eq!(probes.len(), (THREADS * ROUNDS) as usize);
        let staged_before = before.staged;
        let held_before = before.held;
        let (blocks, own) = settle(&before, probes, "concurrency");
        eprintln!(
            "P0.5 concurrency: {THREADS} threads x {ROUNDS} textures ({SIDE}x{SIDE} RGBA8, {MIPS} levels, SW_64KB_S), abandoned lists, two generations, released while a recorded list names it, two lists per texture: \
             read back byte-exact; staging in {blocks} pool block(s) and {own} buffer(s) of their own; staging buffers {staged_before:?} -> same, pool bytes held {held_before} -> same, every host copy and staging buffer COM reference given back exactly once"
        );
    }

    /// TEXTURE.NUKE P0.5, stale handles: the registry, the staging table and
    /// the lists know a texture by its address, which the next texture made
    /// may take. A texture made where a released one was inherits nothing
    /// of it: not its registry flags (it had been written by the host, which
    /// would stop every upload of the new one), not its staging buffer, not
    /// its host copy; and the released texture's recorded list, run after
    /// the new texture is on the card, writes only the old host copy.
    #[test]
    #[ignore = "requires a hardware D3D12 adapter; run alone (process-wide counts)"]
    fn a_texture_made_where_a_released_one_was_inherits_nothing_of_it() {
        const WANTED: u32 = 8;
        let host = crate::host::host().expect("hardware D3D12 host");
        let before = baseline();
        let mut seed = 0x2545_f491u32;
        let (mut attempts, mut reused) = (0u32, 0u32);
        let mut probes = Vec::new();
        while reused < WANTED && attempts < 4096 {
            attempts += 1;
            let old = crate::resource::test_texture(SIDE, SIDE, MIPS, 28, 9);
            let old_data = known(&mut seed);
            write_levels(old, &old_data);
            same(&upload_and_read(host, old), &old_data, "the released texture, before");
            // A new generation recorded on a list that has not run.
            write_levels(old, &known(&mut seed));
            let pending = host.new_list().expect("a host list");
            upload_from(&pending, old, 0);
            pending.close();
            let old_serial = crate::resource::host_copy(old).expect("the host copy").serial;
            let old_staging = staging_at(old as usize);
            probes.push(probe(old));
            // Then written by the host (a registry flag).
            host_written(old);
            let at = old as usize;
            assert!(host_wrote(at));
            assert_eq!(crate::resource::release_test_texture(old), 0, "the title's last reference");
            assert_eq!(registry::flags(at), 0, "the released texture's registry record is gone");
            assert_eq!(staging_at(at), None, "the released texture's staging entry is gone");
            let new = crate::resource::test_texture(SIDE, SIDE, MIPS, 28, 9);
            if new as usize != at {
                host.execute_sync_internal(&pending);
                assert_eq!(crate::resource::release_test_texture(new), 0);
                continue;
            }
            reused += 1;
            let what = format!("address {at:#x}, reuse {reused}");
            assert!(!host_wrote(at), "{what}: the new texture inherited the released one's host-written flag");
            assert_eq!(staging_at(at), None, "{what}: a staging entry before the new texture's first use");
            let new_data = known(&mut seed);
            write_levels(new, &new_data);
            // Odd reuses: the released texture's list runs before the new
            // texture's first upload; even: after it.
            if reused % 2 == 1 {
                host.execute_sync_internal(&pending);
            }
            same(&upload_and_read(host, new), &new_data, &format!("{what}: the new texture"));
            let copy = crate::resource::host_copy(new).expect("the host copy");
            assert_ne!(copy.serial, old_serial, "{what}: a host copy of its own");
            drop(copy);
            let new_staging = staging_at(at);
            assert!(new_staging.is_some() && new_staging != old_staging, "{what}: a staging buffer of its own");
            if reused % 2 == 0 {
                host.execute_sync_internal(&pending);
            }
            same(&upload_and_read(host, new), &new_data, &format!("{what}: the new texture after the released one's list ran"));
            probes.push(probe(new));
            assert_eq!(crate::resource::release_test_texture(new), 0, "{what}: the title's last reference");
        }
        assert!(reused > 0, "no address was taken again in {attempts} attempts: stale handles NOT TESTED");
        let (blocks, own) = settle(&before, probes, "stale handles");
        eprintln!(
            "P0.5 stale handles: {reused} textures made where a released one was ({attempts} made in all), host-written flag, staging entry, host copy and serial not inherited; \
             the released texture's recorded list run before or after the new one's upload; read back byte-exact; staging in {blocks} pool block(s), {own} of their own; ownership counts back"
        );
    }

    /// TEXTURE.NUKE P0.5, the release window: a read of a texture's title
    /// memory under way (the C17 owner's read gate held, as `refresh` holds
    /// it) when the title releases the texture. The release waits for
    /// the read to end before the memory can go, and no later read (an
    /// upload ahead's or a recorded list's refresh) touches the memory.
    #[test]
    #[ignore = "requires a hardware D3D12 adapter; run alone (process-wide counts)"]
    fn a_release_waits_for_a_read_under_way_and_no_read_follows() {
        use std::sync::atomic::{AtomicBool, Ordering::Acquire, Ordering::Release};
        let host = crate::host::host().expect("hardware D3D12 host");
        let before = baseline();
        let this = crate::resource::test_texture(SIDE, SIDE, MIPS, 28, 9);
        let mut seed = 0x7f4a_7c15u32;
        let data = known(&mut seed);
        write_levels(this, &data);
        same(&upload_and_read(host, this), &data, "before the release");
        // A list recorded, to run after the release (its refresh at submission).
        write_levels(this, &known(&mut seed));
        let pending = host.new_list().expect("a host list");
        upload_from(&pending, this, 0);
        pending.close();
        let staging = super::owner::find(this as usize).expect("its staging");
        let probes = vec![probe(this)];
        let reading = staging.read_gate().expect("a read may begin");
        let refs = super::owner::Staged::refs(&staging);
        let released = AtomicBool::new(false);
        let id = this as usize;
        std::thread::scope(|s| {
            s.spawn(|| {
                assert_eq!(crate::resource::release_test_texture(id as This), 0, "the title's last reference");
                released.store(true, Release);
            });
            std::thread::sleep(std::time::Duration::from_millis(250));
            assert!(!released.load(Acquire), "the release did not wait for the read under way");
            // Marked released at once (it waits only for the read under way):
            // a read beginning now is refused.
            assert!(staging.gone() && staging.read_gate().is_none(), "a read began while the release waited");
            drop(reading);
        });
        assert!(released.load(Acquire) && staging.gone(), "released once the read ended");
        assert_eq!(super::owner::Staged::refs(&staging), refs - 1, "the release let go of the table's reference only");
        assert!(super::owner::find(id).is_none(), "out of the owner's table");
        assert_eq!(staging.refresh_now(), 0, "a read after the release");
        host.execute_sync_internal(&pending);
        drop(pending);
        drop(staging);
        settle(&before, probes, "release window");
        eprintln!("P0.5 release window: the release waited 250 ms for a read under way; afterwards a refresh read nothing, and the recorded list's submission ran; ownership counts back");
    }

    /// TEXTURE.NUKE P0.5, in-flight pins: the native pin set
    /// (`native/retire_queue/pin_set.c`) a host list keeps the objects its
    /// commands name in (`HostList::keep`: alias copy buffers, large scratch).
    /// Each pin holds one reference until the list is reset (and used again)
    /// or dropped, on real lists and real COM objects, from four threads at
    /// once, through submissions; in the end each object is back to its
    /// owner's reference alone.
    #[test]
    #[ignore = "requires a hardware D3D12 adapter; run alone (process-wide counts)"]
    fn a_lists_pins_hold_one_reference_each_until_reset_or_drop() {
        use super::staging_com_tests::references;
        const OBJECTS: usize = 8;
        const THREADS: u32 = 4;
        const ROUNDS: u32 = 64;
        let host = crate::host::host().expect("hardware D3D12 host");
        let objects: Vec<ID3D12Resource> = (0..OBJECTS).map(|_| host.upload_buffer(1 << 16).expect("an upload buffer").0).collect();
        let owned: Vec<u32> = objects.iter().map(references).collect();

        // Exact, on one thread.
        let list = host.new_list().expect("a host list");
        for _ in 0..3 {
            list.keep(&objects[0]);
        }
        assert_eq!(references(&objects[0]), owned[0] + 3, "three pins, three references");
        list.close();
        host.execute_sync_internal(&list);
        assert_eq!(references(&objects[0]), owned[0] + 3, "held through the submission");
        list.reset();
        assert_eq!(references(&objects[0]), owned[0], "given back at the reset");
        list.keep(&objects[0]);
        list.keep(&objects[1]);
        assert_eq!([references(&objects[0]), references(&objects[1])], [owned[0] + 1, owned[1] + 1], "pinned again after the reset");
        list.close();
        drop(list);
        assert_eq!([references(&objects[0]), references(&objects[1])], [owned[0], owned[1]], "given back when the list goes");

        // Four threads, lists reset and used again, submitted, or dropped.
        let objects = &objects;
        let pinned = std::sync::atomic::AtomicU64::new(0);
        std::thread::scope(|scope| {
            for t in 0..THREADS {
                let pinned = &pinned;
                scope.spawn(move || {
                    let mut seed = 0x51ed_270bu32 ^ (t + 1).wrapping_mul(0x2c1b_3c6d);
                    let mut next = move || {
                        seed ^= seed << 13;
                        seed ^= seed >> 17;
                        seed ^= seed << 5;
                        seed
                    };
                    let mut list = host.new_list().expect("a host list");
                    for round in 0..ROUNDS {
                        for _ in 0..1 + next() % 6 {
                            list.keep(&objects[next() as usize % OBJECTS]);
                            pinned.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                        list.close();
                        match round % 3 {
                            0 => list.reset(),
                            1 => {
                                host.execute_sync_internal(&list);
                                list.reset();
                            }
                            _ => list = host.new_list().expect("a host list"),
                        }
                    }
                    list.close();
                });
            }
        });
        for (i, object) in objects.iter().enumerate() {
            assert_eq!(references(object), owned[i], "object {i}: every pin given back exactly once");
        }
        eprintln!(
            "P0.5 pins: exact +3 / reset / +1 / drop on one thread; then {THREADS} threads x {ROUNDS} lists, {} pins over {OBJECTS} shared buffers, lists reset and reused, submitted, or dropped: every reference given back exactly once",
            pinned.into_inner()
        );
    }

    /// TEXTURE.NUKE P0.5, the relay's line of flights: uploads sent as
    /// flights (not waited for, landed with the others, as the title's
    /// submissions are with the relay on), from two threads; half the
    /// textures released by the title while their flight is in the air,
    /// half read back after landing. Exact, and every count comes back.
    #[test]
    #[ignore = "wants VICTORY_RELAY=2 VICTORY_RELAY_COPY=1 and a process of its own"]
    fn uploads_in_the_relays_flights_survive_releases_in_the_air_and_give_everything_back() {
        const THREADS: u32 = 2;
        const ROUNDS: u32 = 16;
        let host = crate::host::host().expect("hardware D3D12 host");
        let before = baseline();
        let relayed = crate::host::relayed();
        let flown = std::sync::atomic::AtomicU32::new(0);
        let probes: Vec<Probe> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..THREADS)
                .map(|t| {
                    let flown = &flown;
                    scope.spawn(move || {
                        let mut seed = 0x0bad_5eedu32 ^ (t + 1).wrapping_mul(0x9e37_79b1);
                        let mut probes = Vec::new();
                        let mut lists = Vec::new();
                        let mut later = Vec::new();
                        for round in 0..ROUNDS {
                            let this = crate::resource::test_texture(SIDE, SIDE, MIPS, 28, 9);
                            let data = known(&mut seed);
                            write_levels(this, &data);
                            let list = host.new_list().expect("a host list");
                            upload_from(&list, this, 0);
                            list.close();
                            if crate::host::execute_flight(host, &list) != 0 {
                                flown.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            }
                            lists.push(list);
                            probes.push(probe(this));
                            if round % 2 == 0 {
                                // Released while its flight is in the air.
                                assert_eq!(crate::resource::release_test_texture(this), 0, "thread {t} round {round}: the title's last reference");
                            } else {
                                later.push((this as usize, data));
                            }
                        }
                        crate::host::settle_flights();
                        drop(lists);
                        for (i, (id, data)) in later.into_iter().enumerate() {
                            same(&upload_and_read(host, id as This), &data, &format!("thread {t} texture {i} after its flight landed"));
                            assert_eq!(crate::resource::release_test_texture(id as This), 0);
                        }
                        probes
                    })
                })
                .collect();
            workers.into_iter().flat_map(|w| w.join().expect("a worker")).collect()
        });
        crate::host::settle_flights();
        let flown = flown.into_inner();
        assert!(flown > 0, "no upload went as a flight (flights NOT TESTED)");
        // The relay thread, not only a switch, landed them.
        crate::host::relay_ran(relayed, false);
        let (blocks, own) = settle(&before, probes, "relay flights");
        eprintln!(
            "P0.5 relay flights: {THREADS} threads x {ROUNDS} uploads, {flown} sent as flights not waited for; half released in the air, half read back byte-exact after landing; staging in {blocks} pool block(s), {own} of their own; ownership counts back"
        );
    }

    /// TEXTURE.NUKE P0.5, host-copy failures (E_OUTOFMEMORY injected on one
    /// thread): placing a host copy in a pool piece fails after the piece
    /// was taken (the piece goes back; a committed copy is made and uploads
    /// byte-exact), or that fails too (the texture is refused: nothing
    /// recorded, nothing kept). No pool piece is left neither held nor
    /// resting, and every count comes back.
    #[test]
    #[ignore = "requires a hardware D3D12 adapter; run alone (process-wide counts)"]
    fn a_host_copy_that_cannot_be_made_leaves_no_piece_and_nothing_behind() {
        use crate::resource::HOST_COPY_FAILS;
        const THREADS: u32 = 4;
        const ROUNDS: u32 = 9;
        let host = crate::host::host().expect("hardware D3D12 host");
        let before = baseline();
        let unaccounted = crate::pool::texture_bytes_unaccounted();
        let counts = [const { std::sync::atomic::AtomicU32::new(0) }; 3];
        let probes: Vec<Probe> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..THREADS)
                .map(|t| {
                    let counts = &counts;
                    scope.spawn(move || {
                        let mut seed = 0x4f1b_bcdcu32 ^ (t + 1).wrapping_mul(0x1656_67b1);
                        let mut probes = Vec::new();
                        for round in 0..ROUNDS {
                            let mode = round % 3;
                            let what = format!("thread {t} round {round} mode {mode}");
                            HOST_COPY_FAILS.set([0, 1, 3][mode as usize]);
                            let this = crate::resource::test_texture(SIDE, SIDE, MIPS, 28, 9);
                            // Made now if not when the texture was (lazily).
                            let made = crate::resource::host_copy(this).is_some();
                            HOST_COPY_FAILS.set(0);
                            let data = known(&mut seed);
                            write_levels(this, &data);
                            if mode == 2 {
                                assert!(!made && crate::resource::host_copy(this).is_none(), "{what}: no host copy could be made, nor later");
                                let list = host.new_list().expect("a host list");
                                upload_from(&list, this, 0);
                                list.close();
                                host.execute_sync_internal(&list);
                                assert_eq!(staging_at(this as usize), None, "{what}: nothing staged for a refused texture");
                            } else {
                                let copy = crate::resource::host_copy(this).expect("a host copy");
                                assert_eq!(crate::pool::fresh(&copy.texture), mode == 0, "{what}: in a pool block only when placing did not fail");
                                drop(copy);
                                same(&upload_and_read(host, this), &data, &what);
                                probes.push(probe(this));
                            }
                            counts[mode as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            assert_eq!(crate::resource::release_test_texture(this), 0, "{what}: the title's last reference");
                        }
                        probes
                    })
                })
                .collect();
            workers.into_iter().flat_map(|w| w.join().expect("a worker")).collect()
        });
        let (blocks, own) = settle(&before, probes, "host-copy failures");
        assert_eq!(crate::pool::texture_bytes_unaccounted(), unaccounted, "a pool piece neither held nor resting (taken for a host copy that failed, not given back)");
        // The injected E_OUTOFMEMORY holds uploads back for 500 ms
        // (`residency::allocation_error`): over before the next test.
        std::thread::sleep(std::time::Duration::from_millis(600));
        let counts = counts.map(|c| c.into_inner());
        eprintln!(
            "P0.5 host-copy failures: {THREADS} threads, {} control, {} placement failed (committed copy, byte-exact), {} refused (nothing staged); no pool piece unaccounted; staging in {blocks} pool block(s), {own} of their own; ownership counts back",
            counts[0], counts[1], counts[2]
        );
    }

    /// TEXTURE.NUKE P0.5, failures: staging buffers that cannot be had (the
    /// pool's piece, or a buffer of its own, injected on one thread). The
    /// upload is left out and nothing is kept; the next list uploads the
    /// texture byte-exact; a pool that fails gives a buffer of its own; a
    /// texture released after a failed upload was recorded leaves nothing.
    #[test]
    #[ignore = "requires a hardware D3D12 adapter; run alone (process-wide counts)"]
    fn a_staging_buffer_that_cannot_be_had_leaves_nothing_and_the_next_upload_is_exact() {
        const THREADS: u32 = 4;
        const ROUNDS: u32 = 12;
        let host = crate::host::host().expect("hardware D3D12 host");
        let before = baseline();
        let probes: Vec<Probe> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..THREADS)
                .map(|t| {
                    scope.spawn(move || {
                        let mut seed = 0x6c07_8965u32 ^ (t + 1).wrapping_mul(0x27d4_eb2f);
                        let mut probes = Vec::new();
                        for round in 0..ROUNDS {
                            let this = crate::resource::test_texture(SIDE, SIDE, MIPS, 28, 9);
                            let data = known(&mut seed);
                            write_levels(this, &data);
                            let what = format!("thread {t} round {round}");
                            let failed_list = || {
                                STAGING_FAILS.set(3);
                                let list = host.new_list().expect("a host list");
                                upload_from(&list, this, 0);
                                list.close();
                                STAGING_FAILS.set(0);
                                list
                            };
                            match round % 3 {
                                // Nothing to be had: no upload, nothing kept;
                                // the next list's upload is exact.
                                0 => {
                                    let list = failed_list();
                                    host.execute_sync_internal(&list);
                                    drop(list);
                                    assert_eq!(staging_at(this as usize), None, "{what}: a failed staging buffer is not kept");
                                    same(&upload_and_read(host, this), &data, &format!("{what}: after a failed upload"));
                                }
                                // The pool fails: a buffer of its own.
                                1 => {
                                    STAGING_FAILS.set(1);
                                    let read = upload_and_read(host, this);
                                    STAGING_FAILS.set(0);
                                    same(&read, &data, &format!("{what}: in a buffer of its own"));
                                    let p = probe(this);
                                    assert!(p.1.is_some() && !p.2, "{what}: the pool failed, so a buffer of its own");
                                    probes.push(p);
                                    assert_eq!(crate::resource::release_test_texture(this), 0);
                                    continue;
                                }
                                // Released after a failed upload was recorded.
                                _ => {
                                    let list = failed_list();
                                    probes.push(probe(this));
                                    assert_eq!(crate::resource::release_test_texture(this), 0);
                                    host.execute_sync_internal(&list);
                                    continue;
                                }
                            }
                            probes.push(probe(this));
                            assert_eq!(crate::resource::release_test_texture(this), 0);
                        }
                        probes
                    })
                })
                .collect();
            workers.into_iter().flat_map(|w| w.join().expect("a worker")).collect()
        });
        let (blocks, own) = settle(&before, probes, "failures");
        assert!(own > 0, "no buffer of its own was made: the pool failure path NOT TESTED");
        eprintln!(
            "P0.5 failures: {THREADS} threads x {ROUNDS} textures; staging injected to fail (pool, own buffer, both) on its thread: upload left out, nothing kept, next upload byte-exact; \
             {own} buffer(s) of their own after a pool failure, {blocks} pool block(s); released after a failed upload: nothing left; ownership counts back"
        );
    }

    /// TEXTURE.NUKE P0.5, aliasing: two textures over one title memory (a
    /// UNORM and an sRGB view of the same bytes, each a resource and a host
    /// copy of its own), uploaded at once from two threads for three
    /// generations, then one released while the other is still used.
    #[test]
    #[ignore = "requires a hardware D3D12 adapter; run alone (process-wide counts)"]
    fn two_textures_over_one_title_memory_upload_at_once_and_give_everything_back() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree};
        const REGIONS: u32 = 8;
        let host = crate::host::host().expect("hardware D3D12 host");
        let before = baseline();
        // DXGI 28 (R8G8B8A8_UNORM) and 29 (its sRGB), SW_64KB_S.
        let unorm = [3u32, 0, 0, 0, SIDE, 0, SIDE, (u32::from(MIPS) << 16) | 1, 28, 1, 0, 0x109, 0, 0];
        let srgb = {
            let mut d = unorm;
            d[8] = 29;
            d
        };
        let whole = crate::resource::placed_bytes(&unorm).expect("a placed size") as usize;
        let regions: Vec<usize> = (0..REGIONS)
            .map(|_| {
                // SAFETY: a plain allocation, freed below once no texture is over it.
                let at = unsafe { VirtualAlloc(std::ptr::null(), whole, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
                assert!(!at.is_null());
                at as usize
            })
            .collect();
        let probes: Vec<Probe> = std::thread::scope(|scope| {
            let workers: Vec<_> = regions
                .iter()
                .enumerate()
                .map(|(r, &at)| {
                    scope.spawn(move || {
                        let views = [unorm, srgb].map(|d| {
                            let v = crate::resource::texture_at(at as u64, &d).expect("a placed texture");
                            crate::resource::want_level(v, 0);
                            v as usize
                        });
                        assert_ne!(views[0], views[1], "two resources over one memory");
                        let mut seed = 0x1b87_3593u32 ^ (r as u32 + 1).wrapping_mul(0xcc9e_2d51);
                        for generation in 0..3 {
                            let data = known(&mut seed);
                            write_levels(views[0] as This, &data);
                            std::thread::scope(|inner| {
                                for v in views {
                                    let data = &data;
                                    inner.spawn(move || same(&upload_and_read(host, v as This), data, &format!("region {r} generation {generation} view {v:#x}")));
                                }
                            });
                        }
                        let mut probes = vec![probe(views[0] as This)];
                        assert_eq!(crate::resource::release_test_view(views[0] as This), 0, "region {r}: the cache's last reference");
                        let data = known(&mut seed);
                        write_levels(views[1] as This, &data);
                        same(&upload_and_read(host, views[1] as This), &data, &format!("region {r}: the other view after one was released"));
                        probes.push(probe(views[1] as This));
                        assert_eq!(crate::resource::release_test_view(views[1] as This), 0, "region {r}: the cache's last reference");
                        probes
                    })
                })
                .collect();
            workers.into_iter().flat_map(|w| w.join().expect("a worker")).collect()
        });
        let (blocks, own) = settle(&before, probes, "aliasing");
        for at in regions {
            // SAFETY: our allocation; no texture is over it any more.
            unsafe { VirtualFree(at as *mut _, 0, MEM_RELEASE) };
        }
        eprintln!(
            "P0.5 aliasing: {REGIONS} title memories, each with a UNORM and an sRGB texture ({SIDE}x{SIDE}, {MIPS} levels, SW_64KB_S) uploaded at once from two threads, 3 generations: byte-exact; \
             one released while the other is used; staging in {blocks} pool block(s), {own} of their own; ownership counts back"
        );
    }
}
