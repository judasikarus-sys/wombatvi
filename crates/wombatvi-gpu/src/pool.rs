//! Host memory for the textures the title fills, and for their staging
//! buffers, cut from blocks made once.
//!
//! Each such texture had an allocation of its own and its staging buffer
//! another. On an RX 7900 XTX an allocation takes about 310 microseconds
//! whatever its size, on one thread (`texture::allocation_costs`), and a
//! texture cut from a block 6: the pass that makes the textures shaders
//! pick by index (`draw.rs` `heap_textures`) got through 350-500 of the
//! 24,000 queued when the world loads in each of its 250 ms turns, some
//! forty seconds of a world without its textures.
//! `VICTORY_TEXTURE_POOL=0` makes every one an allocation of its own again.
//!
//! A piece given back is used again only two seconds later (nothing the card
//! was told before that is still running: Windows resets a card that takes
//! that long over one submission), and by then no list names it (the owners' rule, as for allocations of their own): a
//! texture's piece comes back when the last reference to the host texture
//! goes (an object of ours the texture holds says so), a staging buffer's
//! when the last list that recorded its copy is reset.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::{GUID, HRESULT, IUnknown, Interface};

/// Bytes of a block; pieces of more than half of one are not pooled (with
/// blocks made ahead, [`ahead`]: of more than one). Texture blocks in the
/// card's memory take [`texture_block`] instead.
const BLOCK: u64 = 64 << 20;

/// Bytes of a texture block in the card's memory: `VICTORY_TEXTURE_BLOCK_MB`
/// (a power of two from 8 to 256; 64, [`BLOCK`], unless given).
///
/// A block goes back to the card only when no texture is left in it. In 20
/// minutes of play (2026-11-28, RTX 4070 SUPER, budget 11,013 MB) 1.1 to 1.9
/// GB lay free inside texture blocks while the card stood past its budget and
/// 24,000 textures were made in the PC's memory: smaller blocks empty sooner
/// (an experiment; pieces over half a block are allocations of their own).
fn texture_block() -> u64 {
    static SIZE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *SIZE.get_or_init(|| {
        std::env::var("VICTORY_TEXTURE_BLOCK_MB")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .filter(|mb| mb.is_power_of_two() && (8..=256).contains(mb))
            .map_or(BLOCK, |mb| mb << 20)
    })
}

/// Whether a piece is cut from the fullest block it fits in, not the first
/// (`VICTORY_POOL_PACK=1`; off unless asked for): the emptiest blocks are
/// left to drain, so that they go back whole ([`texture_block`]'s reason).
fn pack() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::on("VICTORY_POOL_PACK"))
}
/// Bytes of a PC-memory texture block; smaller so commit pressure does not
/// block pooling or force individual committed allocations.
const PC_BLOCK: u64 = 16 << 20;
/// Blocks with nothing in them that are kept.
const SPARE: usize = 2;
/// The same while the card has room ([`room`]): 4 GiB of them.
const SPARE_KEPT: usize = 64;
/// The same of blocks of staging buffers, which are the PC's memory: run
/// crash-1 held 5.2 GB of them.
const STAGING_KEPT: usize = 8;
/// How many are kept now.
static SPARES: AtomicUsize = AtomicUsize::new(SPARE);

/// Sets how many empty blocks stay, by the card's memory (budget and use):
/// [`SPARE_KEPT`] below 85 % ([`crate::host::keep_freed`]), else [`SPARE`].
/// Asked once a second.
pub(crate) fn room(memory: Option<[u64; 4]>) {
    let pressure = crate::residency::pressured();
    let limit = spares(memory, crate::host::keep_freed() && !pressure);
    SPARES.store(limit, Ordering::Relaxed);
    let tick = now();
    // A full pool can become idle while another subsystem needs the VRAM.
    // A busy allocator observes the new limit on its next allocation or tick.
    if let Ok(mut pool) = TEXTURES.try_lock() {
        pool.reclaim(tick, limit, true);
    }
    if let Ok(mut pool) = STAGING.try_lock() {
        let staging_limit = if crate::residency::critical_commit() {
            0
        } else if pressure {
            1
        } else {
            limit
        };
        pool.reclaim(tick, staging_limit, true);
    }
    if let Ok(mut pool) = PC_TEXTURES.try_lock() {
        let pc_limit = if crate::residency::critical_commit() {
            0
        } else if pressure {
            1
        } else {
            limit
        };
        pool.reclaim(tick, pc_limit, true);
    }
}

fn spares(memory: Option<[u64; 4]>, keep: bool) -> usize {
    match memory {
        Some([budget, used, ..]) if keep && u128::from(used) * 100 < u128::from(budget) * 85 => SPARE_KEPT,
        _ => SPARE,
    }
}

/// Milliseconds until a piece given back is used again. (It was three
/// frames, a tenth of a second while the title shows a loading screen at 30
/// a second, with up to 18 submissions in the air.)
const REST: u64 = 2500;

fn now() -> u64 {
    crate::host::now_ms()
}

pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::default_on("VICTORY_TEXTURE_POOL"))
}

/// How many blocks of textures are made ahead, so that one has been there
/// for a while when its first piece is taken (`VICTORY_RIPE_BLOCKS`, 12;
/// 0: none, and new blocks are used at once, as before).
///
/// A page fault of lists already on the card, in a texture made the same
/// tenth of a second as the first piece of a block made for it, lost the
/// device in runs n08 and n11 (2026-11-25): the title gives a slot that
/// those lists read by index a new texture. Why the card does not have the
/// new block's addresses yet is not known (n11 waited for `MakeResident`;
/// `indirect::tests::new_blocks_under_readers` never loses it). A block that
/// every submission begun before its making has left behind ([`Ripe`]) has
/// no such lists: pieces are cut from those first.
fn ahead() -> usize {
    static AHEAD: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *AHEAD.get_or_init(|| std::env::var("VICTORY_RIPE_BLOCKS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(12))
}

/// Submissions begun and finished ([`crate::host::submissions`]), and how
/// many blocks to make ahead (0: every block is ripe at once).
#[derive(Clone, Copy)]
struct Ripe {
    started: u64,
    finished: u64,
    ahead: usize,
}

impl Ripe {
    const ALL: Ripe = Ripe { started: 0, finished: 0, ahead: 0 };

    fn now() -> Ripe {
        let (started, finished) = crate::host::submissions();
        // Not more than are kept ([`room`]): they would go and be made again.
        Ripe { started, finished, ahead: ahead().min(SPARES.load(Ordering::Relaxed)) }
    }
}

/// Pieces cut from blocks that were not ripe, for want of a ripe one.
static UNRIPE: AtomicU64 = AtomicU64::new(0);

/// TEXTURE.NUKE P0.5: the native block pool (`native/staging_pool`, C17, in
/// `wombatvi_descriptor_live.dll`): free ranges, resting queue, ripe blocks,
/// growth back-off and kept empty blocks. Rust keeps only the memory objects.
mod native {
    #[repr(C)]
    pub(super) struct Wsp {
        _private: [u8; 0],
    }
    pub(super) const OK: i32 = 0;
    pub(super) const NEED_BLOCK: i32 = 2;
    #[repr(C)]
    #[derive(Default)]
    pub(super) struct Request {
        pub(super) len: u64,
        pub(super) align: u64,
        pub(super) now: u64,
        pub(super) started: u64,
        pub(super) finished: u64,
        pub(super) ahead: u64,
        pub(super) pack: u32,
        pub(super) reserved: u32,
    }
    #[repr(C)]
    #[derive(Default)]
    pub(super) struct Result {
        pub(super) status: i32,
        pub(super) unripe: u32,
        pub(super) block: u64,
        pub(super) start: u64,
        pub(super) again: u32,
        pub(super) want_ahead: u32,
    }
    #[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
    unsafe extern "C" {
        pub(super) fn wombatvi_wsp_create_v1(block_size: u64, most: u64, rest_ms: u64) -> *mut Wsp;
        pub(super) fn wombatvi_wsp_destroy_v1(p: *mut Wsp);
        pub(super) fn wombatvi_wsp_take_v1(p: *mut Wsp, q: *const Request, out: *mut Result) -> i32;
        pub(super) fn wombatvi_wsp_take_from_v1(p: *mut Wsp, block: u64, q: *const Request, out: *mut Result) -> i32;
        pub(super) fn wombatvi_wsp_grow_allowed_v1(p: *const Wsp, now: u64) -> i32;
        pub(super) fn wombatvi_wsp_grow_failed_v1(p: *mut Wsp, now: u64);
        pub(super) fn wombatvi_wsp_add_v1(p: *mut Wsp, made: u64, since: u64) -> i64;
        pub(super) fn wombatvi_wsp_give_v2(p: *mut Wsp, block: u64, start: u64, len: u64, now: u64, fence: u64) -> i32;
        pub(super) fn wombatvi_wsp_fence_waits_v2(p: *const Wsp) -> u64;
        pub(super) fn wombatvi_wsp_reclaim_v2(
            p: *mut Wsp,
            now: u64,
            finished: u64,
            limit: u64,
            sweep: u32,
            released: *mut u64,
            capacity: u64,
            count: *mut u64,
        ) -> i32;
        pub(super) fn wombatvi_wsp_block_v1(p: *const Wsp, block: u64, out: *mut u64);
        pub(super) fn wombatvi_wsp_stats_v1(p: *const Wsp, out: *mut u64);
    }
}

/// A part of a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Piece {
    block: usize,
    start: u64,
    len: u64,
}

/// What the native pool tells of a block.
#[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
#[derive(Clone, Copy, Default)]
struct BlockInfo {
    made: u64,
    since: u64,
    free: u64,
    longest: u64,
    whole: bool,
}

/// The native pool's handle (owned alone; made on first use).
struct Native(std::ptr::NonNull<native::Wsp>);

// SAFETY: owned alone and used through the pool's Mutex only; the C side has
// no thread affinity.
unsafe impl Send for Native {}

impl Drop for Native {
    fn drop(&mut self) {
        // SAFETY: made by create, dropped once.
        unsafe { native::wombatvi_wsp_destroy_v1(self.0.as_ptr()) };
    }
}

struct Pool<B> {
    native: Option<Native>,
    /// The memory of each block number the native pool uses; `None`: let go.
    memory: Vec<Option<B>>,
    most: usize,
    block_size: u64,
    /// A piece given back is free only once the submissions begun before it
    /// was given back have finished, as well as after [`REST`] (P0.5; the
    /// production pools). Off: time alone (unit tests of the pool's choices).
    fenced: bool,
    /// Reclaims the fence held so far, as last logged.
    fence_waits: u64,
}

impl<B: Clone> Pool<B> {
    /// `block_size` 0: [`texture_block`].
    const fn new(most: usize, block_size: u64) -> Pool<B> {
        Pool { native: None, memory: Vec::new(), most, block_size, fenced: false, fence_waits: 0 }
    }

    /// The same, fenced (see the field).
    const fn fenced(mut self) -> Pool<B> {
        self.fenced = true;
        self
    }

    fn size(&self) -> u64 {
        if self.block_size == 0 { texture_block() } else { self.block_size }
    }

    fn handle(&mut self) -> *mut native::Wsp {
        if self.native.is_none() {
            // SAFETY: plain values in; null only for no memory.
            let p = unsafe { native::wombatvi_wsp_create_v1(self.size(), self.most as u64, REST) };
            self.native = Some(Native(std::ptr::NonNull::new(p).expect("staging pool: no memory for the native pool")));
        }
        self.native.as_ref().map_or(std::ptr::null_mut(), |n| n.0.as_ptr())
    }

    fn stats(&self) -> [u64; 4] {
        let mut out = [0; 4];
        if let Some(n) = &self.native {
            // SAFETY: a live handle; four slots.
            unsafe { native::wombatvi_wsp_stats_v1(n.0.as_ptr(), out.as_mut_ptr()) };
        }
        out
    }

    #[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
    fn block(&self, i: usize) -> Option<BlockInfo> {
        let n = self.native.as_ref()?;
        let mut out = [0u64; 7];
        // SAFETY: a live handle; seven slots.
        unsafe { native::wombatvi_wsp_block_v1(n.0.as_ptr(), i as u64, out.as_mut_ptr()) };
        (out[0] == 1).then_some(BlockInfo { made: out[1], since: out[2], free: out[4], longest: out[5], whole: out[6] == 1 })
    }

    /// Bytes of the pieces resting.
    fn resting_bytes(&self) -> u64 {
        self.stats()[2]
    }

    /// Pieces resting.
    #[cfg_attr(not(test), allow(dead_code))]
    fn resting_len(&self) -> usize {
        self.stats()[1] as usize
    }

    /// A piece of `len` bytes and the memory it lies in, and whether that
    /// part was ever used before; `make` makes a block when none has room.
    fn take(&mut self, len: u64, align: u64, now: u64, make: impl FnMut() -> Option<B>) -> Option<(Piece, B, bool)> {
        self.take_ripe(len, align, now, Ripe::ALL, make)
    }

    /// The same from a block that is ripe, if one has room; `make` makes one
    /// ahead too, when few are empty.
    fn take_ripe(
        &mut self,
        len: u64,
        align: u64,
        now: u64,
        ripe: Ripe,
        mut make: impl FnMut() -> Option<B>,
    ) -> Option<(Piece, B, bool)> {
        self.rested(now);
        let p = self.handle();
        let q = native::Request {
            len,
            align,
            now,
            started: ripe.started,
            finished: ripe.finished,
            ahead: ripe.ahead as u64,
            pack: u32::from(pack()),
            reserved: 0,
        };
        let mut r = native::Result::default();
        // SAFETY: a live handle; the request and result outlive the call.
        let status = unsafe { native::wombatvi_wsp_take_v1(p, &q, &mut r) };
        if status == native::NEED_BLOCK {
            // A failed block must not trigger another driver call for each
            // small texture (the native pool backs off 500 ms).
            let Some(memory) = make() else {
                // SAFETY: a live handle.
                unsafe { native::wombatvi_wsp_grow_failed_v1(p, now) };
                return None;
            };
            let i = self.add(memory, ripe.started);
            // SAFETY: as above.
            if unsafe { native::wombatvi_wsp_take_from_v1(p, i as u64, &q, &mut r) } != native::OK {
                return None;
            }
        } else if status != native::OK {
            return None;
        }
        if r.unripe != 0 {
            let n = UNRIPE.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_power_of_two() {
                tracing::info!("textures cut from blocks made while lists ran that still run: {n}");
            }
        }
        let block = r.block as usize;
        // SAFETY: as above.
        if r.want_ahead != 0 && unsafe { native::wombatvi_wsp_grow_allowed_v1(p, now) } != 0 {
            match make() {
                Some(memory) => {
                    self.add(memory, ripe.started);
                }
                // SAFETY: as above.
                None => unsafe { native::wombatvi_wsp_grow_failed_v1(p, now) },
            }
        }
        let memory = self.memory.get(block)?.clone()?;
        Some((Piece { block, start: r.start, len }, memory, r.again != 0))
    }

    fn add(&mut self, memory: B, made: u64) -> usize {
        let p = self.handle();
        // SAFETY: a live handle.
        let i = unsafe { native::wombatvi_wsp_add_v1(p, made, crate::host::now_ms()) };
        let i = usize::try_from(i).expect("staging pool: no memory to add a block");
        if self.memory.len() <= i {
            self.memory.resize_with(i + 1, || None);
        }
        self.memory[i] = Some(memory);
        i
    }

    fn give(&mut self, piece: Piece, now: u64) {
        let p = self.handle();
        let fence = if self.fenced { crate::host::submissions().0 } else { 0 };
        // SAFETY: a live handle.
        let status = unsafe { native::wombatvi_wsp_give_v2(p, piece.block as u64, piece.start, piece.len, now, fence) };
        if status != native::OK {
            tracing::error!(?piece, status, "staging pool: a piece could not be given back (no memory)");
        }
    }

    /// Makes the pieces that rested long enough free, and lets go of empty
    /// blocks past [`SPARE`].
    fn rested(&mut self, now: u64) {
        self.reclaim(now, SPARES.load(Ordering::Relaxed), false);
    }

    fn reclaim(&mut self, now: u64, limit: usize, sweep: bool) {
        let Some(n) = &self.native else { return };
        let mut released = vec![0u64; self.memory.len()];
        let mut count = 0u64;
        // SAFETY: a live handle; `released` has a slot per block number.
        let status = unsafe {
            native::wombatvi_wsp_reclaim_v2(
                n.0.as_ptr(),
                now,
                if self.fenced { crate::host::submissions().1 } else { u64::MAX },
                limit as u64,
                u32::from(sweep),
                released.as_mut_ptr(),
                released.len() as u64,
                &mut count,
            )
        };
        for &i in &released[..count as usize] {
            self.memory[i as usize] = None;
        }
        // SAFETY: a live handle.
        let waits = unsafe { native::wombatvi_wsp_fence_waits_v2(n.0.as_ptr()) };
        if waits != self.fence_waits {
            if waits.is_power_of_two() || self.fence_waits == 0 {
                // Each is a reuse the time rule alone would have made while a
                // submission that may read the piece still ran.
                tracing::warn!(waits, rest_ms = REST, "pool: pieces rested by time were held for their submissions' fence");
            }
            self.fence_waits = waits;
        }
        if status != native::OK {
            static REFUSED: AtomicU64 = AtomicU64::new(0);
            if REFUSED.fetch_add(1, Ordering::Relaxed) == 0 {
                tracing::error!(status, "staging pool: a piece given back overlapped free space (given twice?)");
            }
            debug_assert!(false, "staging pool reclaim: {status}");
        }
    }

    fn blocks(&self) -> usize {
        self.stats()[0] as usize
    }
}

/// A mapped upload buffer's memory.
#[derive(Clone)]
struct Upload(ID3D12Resource, *mut u8);
// SAFETY: the mapping is written by the owners of its pieces, each its own.
unsafe impl Send for Upload {}

static TEXTURES: Mutex<Pool<ID3D12Heap>> = Mutex::new(Pool::new(SPARE_KEPT, 0).fenced());
static PC_TEXTURES: Mutex<Pool<ID3D12Heap>> = Mutex::new(Pool::new(STAGING_KEPT, PC_BLOCK).fenced());
static STAGING: Mutex<Pool<Upload>> = Mutex::new(Pool::new(STAGING_KEPT, BLOCK).fenced());

fn lock<T>(m: &'static Mutex<T>) -> std::sync::MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Bytes of the pieces textures hold now.
static HELD: AtomicU64 = AtomicU64::new(0);

/// Tests only: [`HELD`].
#[cfg(test)]
pub(crate) fn held_bytes() -> u64 {
    HELD.load(Ordering::Relaxed)
}

/// Tests only: bytes of the texture blocks taken (not free) that are
/// neither held by a texture ([`HELD`]) nor resting: pieces no one will
/// give back. Constant while nothing leaks.
#[cfg(test)]
pub(crate) fn texture_bytes_unaccounted() -> i128 {
    let pool = lock(&TEXTURES);
    let size = pool.size();
    let taken: u64 = (0..pool.memory.len()).filter_map(|i| pool.block(i)).map(|b| size.saturating_sub(b.free)).sum();
    i128::from(taken) - i128::from(pool.resting_bytes()) - i128::from(HELD.load(Ordering::Relaxed))
}

/// Bytes of the texture blocks no texture holds and no piece lies resting
/// in: the card's memory in use by us that new textures take first. Resting
/// pieces are not counted: they are free only once each has rested ([`REST`]),
/// and crediting them as room let the queue fill the card past its budget
/// while the holes they left could not be taken yet.
pub(crate) fn texture_room() -> u64 {
    let pool = lock(&TEXTURES);
    (pool.blocks() as u64 * texture_block())
        .saturating_sub(HELD.load(Ordering::Relaxed))
        .saturating_sub(pool.resting_bytes())
}

/// For the frame-rate line: the texture blocks in the card's memory and what
/// lies free in them ([`texture_block`], [`pack`]).
pub(crate) fn log() {
    let (blocks, empty, resting, free, longest, thin) = {
        let pool = lock(&TEXTURES);
        let size = pool.size();
        let live: Vec<BlockInfo> = (0..pool.memory.len()).filter_map(|i| pool.block(i)).collect();
        let empty = live.iter().filter(|b| b.whole).count();
        let free: u64 = live.iter().map(|b| b.free).sum();
        let longest = live.iter().map(|b| b.longest).sum::<u64>() / live.len().max(1) as u64;
        // Blocks under a quarter used and not empty: what keeps a block from
        // going back.
        let thin = live.iter().filter(|b| !b.whole && b.free > size / 4 * 3).count();
        (live.len(), empty, pool.resting_bytes(), free, longest, thin)
    };
    tracing::info!(
        "texture blocks: {blocks} of {} MB ({}), {} MB held by textures, {} MB free in them and {} MB resting before reuse; {empty} blocks \
         empty, {thin} under a quarter used; longest free range {} KB a block on average; since the start {} textures put in free \
         space of card blocks for want of room, {} found none (VICTORY_PC_HOLES={})",
        texture_block() >> 20,
        if pack() { "pieces from the fullest block, VICTORY_POOL_PACK=1" } else { "pieces from the first block with room" },
        HELD.load(Ordering::Relaxed) >> 20,
        free >> 20,
        resting >> 20,
        longest >> 10,
        HOLES_USED[0].load(Ordering::Relaxed),
        HOLES_USED[1].load(Ordering::Relaxed),
        u8::from(holes_first()),
    );
}

/// For the memory line: blocks of textures and of staging buffers, in MiB.
#[cfg(feature = "diagnostics")]
pub(crate) fn memory() -> [u64; 2] {
    [lock(&TEXTURES).blocks() as u64 * (texture_block() >> 20), lock(&STAGING).blocks() as u64 * (BLOCK >> 20)]
}

/// Part of a block of mapped upload memory, back in the pool when dropped.
pub(crate) struct StagingPiece(Piece);

impl Drop for StagingPiece {
    fn drop(&mut self) {
        lock(&STAGING).give(self.0, now());
    }
}

/// `bytes` of upload memory, all zeros: the buffer it lies in, where in
/// that buffer, and its mapping. `None`: not pooled.
pub(crate) fn staging(host: &crate::host::Host, bytes: u64) -> Option<(StagingPiece, ID3D12Resource, u64, *mut u8)> {
    if !on() {
        return None;
    }
    // Copies from a buffer begin at multiples of 512.
    let bytes = bytes.next_multiple_of(512);
    let (piece, memory, again) = lock(&STAGING).take(bytes, 512, now(), || {
        // Only gate speculative bindless prefetch on staging-pool growth
        // headroom; table-bound textures and decoration bakes are sampled
        // immediately and would otherwise read uninitialized/reused VRAM.
        let speculative = crate::texture::PICKING.get().is_some() && !crate::texture::BAKING.get();
        if speculative && !crate::residency::allow_staging_growth(false) {
            return None;
        }
        let (buffer, data) = host.upload_buffer(BLOCK)?;
        crate::host::name(&buffer, || "staging of textures (a block)".into());
        Some(Upload(buffer, data))
    })?;
    let owned = StagingPiece(piece);
    // SAFETY: the piece lies in the block's mapping.
    let data = unsafe { memory.1.add(piece.start as usize) };
    if again {
        // What is not detiled into it (an unmapped texture) uploads zeros,
        // as from a buffer of its own.
        // SAFETY: the piece is ours alone.
        unsafe { std::ptr::write_bytes(data, 0, bytes as usize) };
    }
    Some((owned, memory.0, piece.start, data))
}

/// An object the host texture holds and releases when it goes: its piece
/// is free then.
#[repr(C)]
struct Reclaim {
    methods: &'static [*const (); 3],
    references: AtomicU32,
    piece: Piece,
    pc: bool,
}

struct Methods([*const (); 3]);
// SAFETY: function addresses only.
unsafe impl Sync for Methods {}

static RECLAIM: Methods = Methods([query as *const (), add_ref as *const (), release as *const ()]);

unsafe extern "system" fn query(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    const E_NOINTERFACE: HRESULT = HRESULT(0x8000_4002_u32 as i32);
    // SAFETY: COM's arguments.
    unsafe {
        if out.is_null() {
            return HRESULT(0x8000_4003_u32 as i32);
        }
        if iid.as_ref().is_some_and(|iid| *iid == IUnknown::IID) {
            add_ref(this);
            *out = this;
            return HRESULT(0);
        }
        *out = std::ptr::null_mut();
    }
    E_NOINTERFACE
}

unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
    // SAFETY: one of ours, alive while a reference to it is.
    unsafe { (*this.cast::<Reclaim>()).references.fetch_add(1, Ordering::Relaxed) + 1 }
}

unsafe extern "system" fn release(this: *mut c_void) -> u32 {
    // SAFETY: as above; the last reference frees the box it was made as.
    unsafe {
        let left = (*this.cast::<Reclaim>()).references.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            let gone = Box::from_raw(this.cast::<Reclaim>());
            if gone.pc {
                lock(&PC_TEXTURES).give(gone.piece, now());
            } else {
                HELD.fetch_sub(gone.piece.len, Ordering::Relaxed);
                lock(&TEXTURES).give(gone.piece, now());
            }
        }
        left
    }
}

/// Whether textures of 64 KiB and less are placed at multiples of 4 KiB in
/// their block, where the host allows it (as before; `VICTORY_POOL_SMALL=0`:
/// at multiples of 64 KiB, as every other texture).
///
/// Ported from Belobug/VIctory-Belobug-AMD c278f0d, where 64 KiB multiples
/// are the default: the two device losses of the night of 2026-11-25 with
/// the pool in that fork's report (runs steps-ab2 and start-3) faulted in
/// the same kind of texture: 256x256, block-compressed, 7 levels, placed at
/// a 4 KiB multiple that is no 64 KiB one (offsets 0x406000 and 0x3fe6000 of
/// their blocks), never used before, read by the card the moment its slot
/// was made; the descriptor's base of both lies 0xa000 into the piece, on a
/// 64 KiB multiple, and its first level of 32 KiB from there ends 0x2000
/// past the piece. Why the card faulted there is not proven; textures at
/// 64 KiB multiples have none of that, for some memory (at most 60 KiB a
/// small texture).
fn small_placement() -> bool {
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_POOL_SMALL") {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::default_on("VICTORY_POOL_SMALL"))
}

/// Diagnostics: whether the card reads a pooled texture inside the piece it
/// was placed in. A block's address is taken as the lowest of its textures'
/// descriptor bases less their pieces' starts (a texture's first level may
/// lie past its piece's start, never before it); a texture whose first level
/// the card would read from past its piece's end is said loudly. (Ported
/// from Belobug/VIctory-Belobug-AMD c278f0d.)
#[cfg(feature = "diagnostics")]
fn where_the_card_reads(heap: &ID3D12Heap, texture: &ID3D12Resource, piece: Piece) {
    static BLOCKS: Mutex<Vec<(usize, u64)>> = Mutex::new(Vec::new());
    static SAID: AtomicU64 = AtomicU64::new(0);
    let Some(base) = crate::book::address(texture) else { return };
    let Some(seen) = base.checked_sub(piece.start) else { return };
    let raw = heap.as_raw() as usize;
    let block = {
        let mut blocks = BLOCKS.lock().unwrap_or_else(|e| e.into_inner());
        match blocks.iter_mut().find(|b| b.0 == raw) {
            Some(b) => {
                b.1 = b.1.min(seen);
                b.1
            }
            None => {
                if blocks.len() >= 4096 {
                    blocks.remove(0);
                }
                blocks.push((raw, seen));
                seen
            }
        }
    };
    let into = base - block - piece.start;
    // SAFETY: a live texture.
    let desc = unsafe { texture.GetDesc() };
    // The first level's bytes, as a copy would have them.
    let mut level = 0u64;
    if let Some(host) = crate::host::made_host() {
        // SAFETY: plain query of a valid description.
        unsafe { host.device.GetCopyableFootprints(&desc, 0, 1, 0, None, None, None, Some(&raw mut level)) };
    }
    if into + level > piece.len {
        let n = SAID.fetch_add(1, Ordering::Relaxed) + 1;
        if n <= 50 || n.is_power_of_two() {
            tracing::error!(
                times = n,
                base = format_args!("{base:#x}"),
                piece_start = format_args!("{:#x}", piece.start),
                piece_len = format_args!("{:#x}", piece.len),
                into = format_args!("{into:#x}"),
                first_level_bytes = format_args!("{level:#x}"),
                width = desc.Width,
                height = desc.Height,
                levels = desc.MipLevels,
                format = desc.Format.0,
                "POOL: the card reads a pooled texture's first level past the end of the piece it was placed in"
            );
        }
    }
    // Every placement offset and where the first level lies, a few of them.
    static SHOWN: AtomicU64 = AtomicU64::new(0);
    if into > 0 && SHOWN.fetch_add(1, Ordering::Relaxed) < 40 {
        tracing::info!(
            into = format_args!("{into:#x}"),
            piece_start = format_args!("{:#x}", piece.start),
            piece_len = format_args!("{:#x}", piece.len),
            width = desc.Width,
            height = desc.Height,
            levels = desc.MipLevels,
            format = desc.Format.0,
            alignment = desc.Alignment,
            "pool: a texture's first level lies past its piece's start"
        );
    }
}

/// Textures made in the last second ([`fresh`]), and when.
static RECENT: Mutex<VecDeque<(usize, u64)>> = Mutex::new(VecDeque::new());

/// Whether `texture` was made in a block in the last second.
pub(crate) fn fresh(texture: &ID3D12Resource) -> bool {
    let raw = texture.as_raw() as usize;
    let since = now().saturating_sub(1000);
    RECENT.lock().unwrap_or_else(|e| e.into_inner()).iter().rev().take_while(|r| r.1 >= since).any(|r| r.0 == raw)
}

fn made_now(texture: &ID3D12Resource) {
    let now = now();
    let raw = texture.as_raw() as usize;
    {
        let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
        while recent.front().is_some_and(|r| r.1 + 1000 < now) {
            recent.pop_front();
        }
        recent.push_back((raw, now));
    }
    if !crate::descriptor::host::show_new_later() {
        return;
    }
    let begun = crate::host::submissions().0;
    NEWEST_BEGUN.fetch_max(begun, Ordering::Relaxed);
    let mut unseen = UNSEEN.lock().unwrap_or_else(|e| e.into_inner());
    let finished = crate::host::submissions().1;
    // Those every submission begun before them has left behind are no
    // one's concern any more (and a raw pointer may come again).
    unseen.retain(|_, b| *b > finished);
    unseen.insert(raw, begun);
}

/// Pooled textures made while submissions begun before them may still run:
/// the submissions begun when each was made (with
/// `crate::descriptor::host::show_new_later` only). Ported from
/// Belobug/VIctory-Belobug-AMD 4cd2d13.
static UNSEEN: std::sync::LazyLock<Mutex<std::collections::HashMap<usize, u64>>> = std::sync::LazyLock::new(Default::default);
/// The newest of those numbers (nothing to look up once it has finished).
static NEWEST_BEGUN: AtomicU64 = AtomicU64::new(0);

/// Whether a texture was made in a block while a submission begun before
/// it may still run ([`begun_before`]).
fn any_unseen() -> bool {
    NEWEST_BEGUN.load(Ordering::Relaxed) > crate::host::submissions().1
}

/// The submissions begun when `texture` was made in a block, if one of
/// those may still be on the card: lists already sent then must not find it
/// in a slot they read by index (`crate::descriptor::host::show_new_later`).
/// Every device loss with the pool in the report of
/// Belobug/VIctory-Belobug-AMD (runs n08, n11, n15, steps-ab2, start-3 and a
/// user's play-1125-2107) was a page fault at the first byte of a texture
/// made that very millisecond, its title slot changed "at once" while lists
/// sent before it read that slot by index.
pub(crate) fn begun_before(texture: &ID3D12Resource) -> Option<u64> {
    if !any_unseen() {
        return None;
    }
    let finished = crate::host::submissions().1;
    let raw = texture.as_raw() as usize;
    let unseen = UNSEEN.lock().unwrap_or_else(|e| e.into_inner());
    unseen.get(&raw).copied().filter(|&begun| begun > finished)
}

/// The private data of a texture cut from a block ([`give_back_with`]).
const KEY: GUID = GUID::from_u128(0x6f0e2f0c_5a59_4b1e_9a3f_7f4d2c9be713);

/// Whether `texture` was cut from a block (a placed resource), not an
/// allocation of its own: only those may get an aliasing barrier.
pub(crate) fn pooled(texture: &ID3D12Resource) -> bool {
    let mut size = 0u32;
    // SAFETY: a size query of private data, nothing written but `size`.
    unsafe { texture.GetPrivateData(&KEY, &mut size, None) }.is_ok()
}

/// Makes `texture` give `piece` back when the last reference to it goes.
fn give_back_with(texture: &ID3D12Resource, piece: Piece, pc: bool) {
    let made = Box::into_raw(Box::new(Reclaim { methods: &RECLAIM.0, references: AtomicU32::new(1), piece, pc }));
    // SAFETY: a COM object of ours with one reference, which this takes and
    // drops at the end; the texture takes its own.
    unsafe {
        let object = IUnknown::from_raw(made.cast());
        if texture.SetPrivateDataInterface(&KEY, &object).is_err() {
            // Never given back: the piece stays taken, nothing is reused
            // under a texture that may be alive.
            std::mem::forget(object);
        }
    }
}

/// A texture of `desc` (no target, depth or unordered access) in a block;
/// `None`: not pooled, or the host refused.
///
/// # Safety
/// `desc` is a valid description.
pub(crate) unsafe fn texture(
    device: &ID3D12Device,
    desc: *const D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
) -> Option<ID3D12Resource> {
    let heap_props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    // SAFETY: caller's contract.
    unsafe { texture_in(&TEXTURES, heap_props, false, device, desc, state) }
}

/// Like [`texture`], but only in free space of blocks already made: no
/// block is made for it, so the card's memory in use does not grow. For a
/// texture that would go to the PC's memory for want of room
/// ([`holes_first`]). `None`: no block has a place for it.
///
/// # Safety
/// `desc` is a valid description.
pub(crate) unsafe fn texture_in_holes(
    device: &ID3D12Device,
    desc: *const D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
) -> Option<ID3D12Resource> {
    let heap_props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    // SAFETY: caller's contract.
    let made = unsafe { texture_in_with(&TEXTURES, heap_props, false, false, device, desc, state) };
    HOLES_USED[usize::from(made.is_none())].fetch_add(1, Ordering::Relaxed);
    made
}

/// Textures that went into free space of card blocks in place of the PC's
/// memory, and those that found no place there ([`texture_in_holes`]).
pub(crate) static HOLES_USED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Whether a texture the card has no room for tries the free space in card
/// blocks before the PC's memory (`VICTORY_PC_HOLES=0`: straight to the
/// PC's memory, as before).
///
/// "No room" is about the card's memory in use, which a texture put in a
/// block already made does not change. In a 21-minute session (2026-11-30,
/// RTX 4070 SUPER, budget 10,891 MB, a city drive at the end) the card stood
/// at 11.0-11.7 GB with 91 texture blocks, of which 4.0-4.2 GB were free and
/// 1.6-1.8 GB held, while 407,000 textures (43 GB in all) were made in the
/// PC's memory: the card read them over the bus, its time a frame rose from
/// 0-2 to 50-75 ms, and the frame rate fell from 27 to 10.
pub(crate) fn holes_first() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| wombatvi_formats::switch::default_on("VICTORY_PC_HOLES"))
}

/// Like [`texture`], but backed by PC system memory (L0) when card VRAM is full.
///
/// # Safety
/// `desc` is a valid description.
pub(crate) unsafe fn texture_pc(
    device: &ID3D12Device,
    desc: *const D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
) -> Option<ID3D12Resource> {
    let heap_props = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_CUSTOM,
        CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_NOT_AVAILABLE,
        MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
        ..Default::default()
    };
    // SAFETY: caller's contract.
    unsafe { texture_in(&PC_TEXTURES, heap_props, true, device, desc, state) }
}

/// Allocates a placed texture from `pool` using `heap_props`.
///
/// # Safety
/// `desc` is a valid description.
unsafe fn texture_in(
    pool: &'static Mutex<Pool<ID3D12Heap>>,
    heap_props: D3D12_HEAP_PROPERTIES,
    pc: bool,
    device: &ID3D12Device,
    desc: *const D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
) -> Option<ID3D12Resource> {
    // SAFETY: caller's contract.
    unsafe { texture_in_with(pool, heap_props, pc, true, device, desc, state) }
}

/// [`texture_in`]; `grow`: a block may be made when none has a place.
///
/// # Safety
/// `desc` is a valid description.
unsafe fn texture_in_with(
    pool: &'static Mutex<Pool<ID3D12Heap>>,
    heap_props: D3D12_HEAP_PROPERTIES,
    pc: bool,
    grow: bool,
    device: &ID3D12Device,
    desc: *const D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
) -> Option<ID3D12Resource> {
    if !on() {
        return None;
    }
    // Small textures lie at multiples of 4 KiB where the host allows it
    // (the top mip is 64 KiB at most) and [`small_placement`] says so: 64 KiB
    // each otherwise.
    // SAFETY: the caller's description.
    let mut d = unsafe { *desc };
    d.Alignment = if small_placement() { u64::from(D3D12_SMALL_RESOURCE_PLACEMENT_ALIGNMENT) } else { 0 };
    // SAFETY: plain queries.
    let mut info = unsafe { device.GetResourceAllocationInfo(0, &[d]) };
    if info.SizeInBytes == u64::MAX || info.Alignment != d.Alignment {
        d.Alignment = 0;
        info = unsafe { device.GetResourceAllocationInfo(0, &[d]) };
    }
    if info.SizeInBytes == u64::MAX {
        return None;
    }
    let ripe = if pc { Ripe::ALL } else { Ripe::now() };
    let block_size = if pc { PC_BLOCK } else { texture_block() };
    #[cfg_attr(not(feature = "diagnostics"), allow(unused_variables))]
    let (piece, heap, again) = lock(pool).take_ripe(info.SizeInBytes, info.Alignment.max(1), now(), ripe, || {
        if !grow {
            return None;
        }
        if pc && crate::residency::upload_refused() {
            return None;
        }
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: block_size,
            Properties: heap_props,
            Alignment: 0,
            Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES | crate::host::not_resident(),
        };
        let mut heap: Option<ID3D12Heap> = None;
        // SAFETY: plain creation.
        if let Err(e) = unsafe { device.CreateHeap(&desc, &mut heap) } {
            crate::residency::allocation_error(&e);
            tracing::warn!(error = %e, pc, "no block of texture memory");
        }
        if let Some(h) = &heap
            && let Err(e) = crate::host::resident(device, h).and_then(|()| crate::host::mapped(device))
        {
            tracing::warn!(error = %e, pc, "a block of texture memory is not resident");
            return None;
        }
        heap
    })?;
    let mut made: Option<ID3D12Resource> = None;
    let result = if crate::resource::host_copy_fails(1) {
        Err(windows::Win32::Foundation::E_OUTOFMEMORY.into())
    } else {
        // SAFETY: the piece is no one else's; the heap lives while a piece
        // of it is taken.
        unsafe { device.CreatePlacedResource(&heap, piece.start, &d, state, None, &mut made) }
    };
    match (result, made) {
        (Ok(()), Some(made)) => {
            if !pc {
                HELD.fetch_add(piece.len, Ordering::Relaxed);
            }
            give_back_with(&made, piece, pc);
            made_now(&made);
            #[cfg(feature = "diagnostics")]
            {
                crate::book::made(&made, || if pc { "a texture in a PC block" } else { "a texture in a block" }.into());
                where_the_card_reads(&heap, &made, piece);
                crate::book::block(&heap, &made, piece.start, block_size);
                crate::book::note(made.as_raw() as usize, || {
                    let block = lock(pool).block(piece.block).map(|b| (b.made, b.since));
                    let (submission, since) = block.unwrap_or_default();
                    format!(
                        "; piece {:#x}+{:#x} of block {} {:#x} made {:.1} s before it at submission {submission}, used before: {again}, made at submissions {:?}",
                        piece.start,
                        piece.len,
                        piece.block,
                        heap.as_raw() as usize,
                        now().saturating_sub(since) as f64 / 1e3,
                        crate::host::submissions()
                    )
                });
            }
            Some(made)
        }
        (err, _) => {
            static FAILED: AtomicU64 = AtomicU64::new(0);
            let n = FAILED.fetch_add(1, Ordering::Relaxed) + 1;
            if n <= 8 || n.is_power_of_two() {
                tracing::warn!(
                    error = ?err,
                    pc,
                    size = info.SizeInBytes,
                    align = info.Alignment,
                    offset = piece.start,
                    state = ?state,
                    "CreatePlacedResource failed in pool"
                );
            }
            lock(pool).give(piece, now());
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pieces resting are not room: they are free only once each has rested.
    #[test]
    fn resting_pieces_are_not_room_until_they_have_rested() {
        let mut pool: Pool<u32> = Pool::new(SPARE, BLOCK);
        let (p, _, _) = pool.take(BLOCK / 4, 1, 0, || Some(1)).unwrap();
        assert_eq!(pool.resting_bytes(), 0);
        pool.give(p, 0);
        assert_eq!(pool.resting_bytes(), BLOCK / 4);
        pool.reclaim(REST - 1, SPARE, false);
        assert_eq!(pool.resting_bytes(), BLOCK / 4);
        pool.reclaim(REST, SPARE, false);
        assert_eq!(pool.resting_bytes(), 0);
    }

    #[test]
    fn empty_blocks_stay_while_the_card_has_room() {
        assert_eq!(spares(Some([100, 84, 0, 0]), true), SPARE_KEPT);
        assert_eq!(spares(Some([100, 85, 0, 0]), true), SPARE);
        assert_eq!(spares(Some([100, 10, 0, 0]), false), SPARE);
        assert_eq!(spares(None, true), SPARE);
    }

    #[test]
    fn a_failed_block_is_not_retried_for_each_small_upload() {
        let mut pool: Pool<u32> = Pool::new(2, BLOCK);
        let calls = std::cell::Cell::new(0);
        let refuse = || { calls.set(calls.get() + 1); None };
        for size in [704008, 179720, 179720, 24080, 48648, 524288, 89616, 351760] {
            assert!(pool.take(size, 512, 12, refuse).is_none());
        }
        assert_eq!(calls.get(), 1);
        assert!(pool.take(24080, 512, 1012, || Some(1)).is_some());
    }

    #[test]
    fn budget_tick_reclaims_idle_blocks_without_reusing_live_or_resting_pieces() {
        let mut pool = Pool::new(STAGING_KEPT, BLOCK);
        let (held, _, _) = pool.take(BLOCK / 2, 1, 0, || Some(1)).unwrap();
        let (resting, _, _) = pool.take(BLOCK / 2, 1, 0, || Some(2)).unwrap();
        pool.give(resting, 0);
        for i in 0..12 {
            pool.add(i, 0);
        }
        pool.reclaim(0, SPARE_KEPT, true);
        assert_eq!(pool.blocks(), STAGING_KEPT + 1);
        pool.reclaim(REST - 1, SPARE, true);
        assert_eq!(pool.blocks(), SPARE + 1);
        assert_eq!(pool.resting_len(), 1);
        pool.reclaim(REST, 0, true);
        assert_eq!(pool.blocks(), 1);
        assert_eq!(pool.resting_len(), 0);
        pool.give(held, REST);
        pool.reclaim(2 * REST, 0, true);
        assert_eq!(pool.blocks(), 0);
    }

    /// P0.5: the production pools wait for the fence as well as the time
    /// (the fenced rule itself: `native/staging_pool/staging_pool_check.c`).
    #[test]
    fn the_production_pools_are_fenced() {
        assert!(lock(&TEXTURES).fenced && lock(&PC_TEXTURES).fenced && lock(&STAGING).fenced);
        assert!(!Pool::<u32>::new(SPARE, BLOCK).fenced);
    }

    #[test]
    fn pieces_never_overlap_and_rest_before_they_are_used_again() {
        let mut pool: Pool<u32> = Pool::new(SPARE, BLOCK);
        let made = std::cell::Cell::new(0);
        let make = || {
            made.set(made.get() + 1);
            Some(made.get())
        };
        let mut taken: Vec<Piece> = Vec::new();
        for i in 0..500u64 {
            let (p, _, again) = pool.take(65536 * (1 + i % 7), 65536, 0, make).unwrap();
            assert!(!again);
            assert!(taken.iter().all(|q| q.block != p.block || p.start + p.len <= q.start || q.start + q.len <= p.start));
            taken.push(p);
        }
        let blocks = pool.blocks();
        assert!(blocks >= 2);
        // Given back at 10: not used again before 10 + REST.
        let first = taken[0];
        pool.give(first, 10);
        let (p, _, _) = pool.take(first.len, 65536, 10 + REST - 1, make).unwrap();
        assert_ne!((p.block, p.start), (first.block, first.start));
        let (q, _, again) = pool.take(first.len, 65536, 10 + REST, make).unwrap();
        assert_eq!((q.block, q.start, again), (first.block, first.start, true));
        // Everything back: the empty blocks past the spare ones go.
        for p in taken.drain(1..).chain([p, q]) {
            pool.give(p, 20);
        }
        pool.rested(20 + REST);
        assert_eq!(pool.blocks(), blocks.min(SPARE));
        // Too big for a block, and a block that cannot be made.
        assert!(pool.take(BLOCK, 65536, 30, make).is_none());
        let mut none: Pool<u32> = Pool::new(SPARE, BLOCK);
        assert!(none.take(65536, 65536, 0, || None).is_none());
    }

    #[test]
    fn pieces_come_from_blocks_older_than_the_lists_that_run() {
        let mut pool: Pool<u64> = Pool::new(SPARE_KEPT, BLOCK);
        let made = std::cell::Cell::new(0);
        let make = || {
            made.set(made.get() + 1);
            Some(made.get())
        };
        let at = |started, finished| Ripe { started, finished, ahead: 2 };
        let take = |pool: &mut Pool<u64>, ripe| pool.take_ripe(BLOCK / 2, 65536, 0, ripe, make).unwrap().1;
        // Nothing runs: at once, and two are made ahead, one a time.
        assert_eq!(take(&mut pool, at(0, 0)), 1);
        assert_eq!(made.get(), 2);
        assert_eq!(take(&mut pool, at(0, 0)), 1);
        assert_eq!(made.get(), 3);
        // 4 is made while submission 5 runs.
        assert_eq!(take(&mut pool, at(5, 4)), 2);
        assert_eq!(made.get(), 4);
        assert_eq!(take(&mut pool, at(5, 4)), 2);
        assert_eq!(take(&mut pool, at(6, 4)), 3);
        assert_eq!(take(&mut pool, at(6, 4)), 3);
        // None is ripe: the oldest; it is ripe once 5 has finished.
        assert_eq!(take(&mut pool, at(7, 4)), 4);
        assert_eq!(take(&mut pool, at(7, 5)), 4);
        // A whole block's worth too.
        assert_eq!(pool.take_ripe(BLOCK, 65536, 0, at(8, 7), make).unwrap().1, 5);
        // Off: the first with room, whatever its age, none ahead.
        let n = made.get();
        assert_eq!(pool.take(BLOCK / 2, 65536, 0, make).unwrap().1, 6);
        assert_eq!(made.get(), n);
        assert!(pool.take(BLOCK, 65536, 0, make).is_none());
    }

    /// A pooled texture's piece comes back when its last reference goes, not
    /// before; its staging piece begins as zeros.
    #[test]
    fn a_texture_gives_its_piece_back_when_it_goes() {
        let Some(host) = crate::host::host() else { return };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 256,
            Height: 256,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        // SAFETY: a valid description.
        let Some(t) = (unsafe { texture(&host.device, &desc, D3D12_RESOURCE_STATE_COMMON) }) else { return };
        assert_eq!(crate::host::references(&t), 1, "what the texture holds is no reference to it");
        assert!(pooled(&t) && crate::host::in_card_heap(&t), "cut from a block: may get an aliasing barrier");
        // An allocation of its own in the card's memory may not (the runtime
        // refuses the barrier: run exp1-vram).
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let mut own: Option<ID3D12Resource> = None;
        // SAFETY: plain creation.
        unsafe { host.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut own) }.unwrap();
        let own = own.unwrap();
        assert!(!pooled(&own) && !crate::host::in_card_heap(&own), "an allocation of its own");
        // A texture for want of room goes into free space of a block made
        // already (the one `t` lies in has room), never a new block.
        // SAFETY: a valid description.
        let blocks = lock(&TEXTURES).blocks();
        let in_hole = unsafe { texture_in_holes(&host.device, &desc, D3D12_RESOURCE_STATE_COMMON) };
        assert!(in_hole.as_ref().is_some_and(pooled), "placed in free space of a card block");
        assert_eq!(lock(&TEXTURES).blocks(), blocks, "no block made for it");
        drop(in_hole);
        let resting = || lock(&TEXTURES).resting_len();
        let before = resting();
        let other = t.clone();
        drop(t);
        assert_eq!(resting(), before);
        drop(other);
        assert_eq!(resting(), before + 1);
        // SAFETY: the piece's mapping, 4096 bytes of it ours.
        unsafe {
            let (piece, _, at, data) = staging(host, 4096).unwrap();
            assert!(at.is_multiple_of(512));
            std::ptr::write_bytes(data, 0xAB, 4096);
            drop(piece);
            lock(&STAGING).rested(u64::MAX);
            let (_piece, _, _, data) = staging(host, 4096).unwrap();
            assert!((0..4096).all(|i| *data.add(i) == 0));
            // SAFETY: plain query.
            assert!(host.device.GetDeviceRemovedReason().is_ok());
        }
    }

    #[test]
    fn a_pc_texture_gives_its_piece_back_when_it_goes() {
        let Some(host) = crate::host::host() else { return };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 256,
            Height: 256,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            ..Default::default()
        };
        let held_before = HELD.load(Ordering::Relaxed);
        let resting = || lock(&PC_TEXTURES).resting_len();
        let before = resting();
        // SAFETY: a valid description.
        let t = unsafe { texture_pc(&host.device, &desc, D3D12_RESOURCE_STATE_COMMON) }
            .expect("texture_pc must allocate from PC_TEXTURES pool");
        assert_eq!(crate::host::references(&t), 1, "what the PC texture holds is no reference to it");
        assert_eq!(HELD.load(Ordering::Relaxed), held_before, "PC texture must not increment VRAM HELD");
        let other = t.clone();
        drop(t);
        assert_eq!(resting(), before);
        drop(other);
        assert_eq!(resting(), before + 1);
        // SAFETY: plain query.
        assert!(unsafe { host.device.GetDeviceRemovedReason() }.is_ok());
    }
}
