//! Levels on demand: host copies of title textures that take the card's
//! memory level by level, as the title holds the levels.
//!
//! The title places a texture's whole chain of levels in its address space
//! and holds only some of them: the smallest first, at the start of the
//! texture's memory. The memory of the larger ones is either not mapped,
//! or belongs to the next texture, which the title packs where they would
//! be (run 188). A host copy was a committed texture: every level of it
//! took the card's memory from the first upload on. Run 189's accounting
//! line counted 2.2 to 3.0 GB of 4.3 to 5.5 GB of host copies in levels
//! whose title memory was not mapped, on some 1,600 copies; with about
//! 2.2 to 3.1 GB of render targets that filled the card, and textures
//! that needed a new host copy waited for room (the main character's face
//! among them, runs 188 and 189).
//!
//! Here such a texture is a reserved one (`CreateReservedResource`): it has
//! every level, so level numbers and sizes are what they were, but no
//! memory. The rules:
//! - A level is given tiles of a heap of ours (`UpdateTileMappings`, on the
//!   queue) only in a submission-time step of a list that also writes all
//!   of that level: the upload of the texture (`texture.rs` `upload`, which
//!   copies every level from the staging buffer every time), or, before
//!   the card itself writes the texture (a copy, a resolve), an upload of
//!   every level with every level given (`texture.rs` `make_whole`). The
//!   step runs when the list is submitted, before the list is executed, so
//!   the mapping is ahead of the copy on the queue. Tiles hold what their
//!   last owner left; no level is shown before it is written whole.
//! - Which levels are held is said by one function, at the moment the
//!   staging buffer is filled (`Staging::held_levels`): the levels whose
//!   title memory is mapped and lies before the start of the next texture
//!   placed in this one's span. The staging buffer holds zeros for the
//!   others, and the step gives tiles by that same answer.
//! - The small levels the card packs into shared tiles are given together
//!   when any of them is held; the upload writes all of them (zeros for
//!   the ones not held).
//! - A shader must not reach a level without memory (it reads zeros: a
//!   black texture). The host view of a slot is made from the first level
//!   that is held and has tiles ([`show_from`], `descriptor/host.rs`
//!   `make`), and the slots of a texture are made again when that level
//!   changes (`HostHeap::texture_views_remade`).
//! - shortcut: tiles are not taken back while the host copy lives. A level
//!   the title lets go of, or that turns out to be the next texture's,
//!   keeps its tiles; it is hidden by the views and written with zeros at
//!   the next upload. Its tiles go back when the host copy does.
//!
//! Only for a texture the title places in memory and fills, two-dimensional,
//! one layer, more than one level, of [`floor`] bytes or more, whose memory
//! is not all its own when the host copy is made (`resource.rs` `hosted`);
//! every other texture is made as before. Off unless
//! `VICTORY_LEVELS_ON_DEMAND=1`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D12::*;

use crate::host::host;

/// The card's tile: 64 KiB.
const TILE: u64 = 64 << 10;

/// Tiles in one heap of the pool (64 MiB). The largest level given is a
/// 4096x4096 one of one byte a texel: 256 tiles.
const HEAP_TILES: u32 = 1024;

/// Since the start, or now: such textures alive; the bytes all their
/// levels would take; the bytes of the tiles given to them; the bytes of
/// the pool's heaps; such textures made in all; levels given; calls of
/// `UpdateTileMappings`; their microseconds; heaps given back to the card;
/// uploads that left a held level without tiles (the card had no room, or
/// no heap could be had); uploads recorded again for such a level.
pub(crate) static STATS: [AtomicU64; 11] = [const { AtomicU64::new(0) }; 11];

/// Whether textures are made this way: the switch
/// (`VICTORY_LEVELS_ON_DEMAND=1`; off by default), and a card that reads
/// zeros from, and drops writes to, levels without memory (tiled resources
/// tier 2).
pub(crate) fn wanted() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        if !wombatvi_formats::switch::on("VICTORY_LEVELS_ON_DEMAND") {
            return false;
        }
        let Some(host) = host() else {
            return false;
        };
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
        // SAFETY: a plain query into a struct of its own size.
        let asked = unsafe {
            host.device.CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS,
                (&raw mut options).cast(),
                size_of_val(&options) as u32,
            )
        };
        let tier = options.TiledResourcesTier.0;
        let on = asked.is_ok() && tier >= 2;
        tracing::info!(
            tier,
            on,
            floor_kb = floor() >> 10,
            "host copies of title textures take the card's memory level by level (VICTORY_LEVELS_ON_DEMAND=1)"
        );
        on
    })
}

fn parse_floor(value: Option<&str>) -> u64 {
    value
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map_or(1 << 20, |kb| kb.max(64).saturating_mul(1024))
}

/// The bytes from which a texture is made this way: a megabyte, or
/// `VICTORY_LEVELS_MIN_KB`. (The accounting of run 189: the levels not
/// held are 1.9 MB a copy on some 1,600 copies; a 512x512 texture has six
/// tiles at most, and most of the calls for nothing.)
pub(crate) fn floor() -> u64 {
    static BYTES: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *BYTES.get_or_init(|| parse_floor(std::env::var("VICTORY_LEVELS_MIN_KB").ok().as_deref()))
}

/// The bytes of the tiles given to textures now: the card's memory they
/// hold (`resource.rs` `room` counts it with the other host copies).
pub(crate) fn given_total() -> u64 {
    STATS[2].load(Ordering::Relaxed)
}

/// One heap of the pool and its free runs of tiles (first tile, tiles), in
/// order, no two touching.
struct Heap {
    heap: ID3D12Heap,
    free: Vec<(u32, u32)>,
}

// SAFETY: a heap of the device, named only in queue and device calls, which
// any thread may make; its free runs are plain numbers behind `POOL`'s lock.
unsafe impl Send for Heap {}

impl Heap {
    fn free_tiles(&self) -> u32 {
        self.free.iter().map(|run| run.1).sum()
    }
}

/// The pool's heaps by place; a place is empty after its heap went back to
/// the card (a texture names its heaps by place).
static POOL: Mutex<Vec<Option<Heap>>> = Mutex::new(Vec::new());

/// `count` tiles of one heap, in as many runs as it takes, the lowest free
/// tiles first (single free tiles are used up before a long run is cut):
/// the heap, its place in the pool and the runs (first tile, tiles). A new
/// heap is made when no heap has that many free.
fn take(device: &ID3D12Device, count: u32) -> Option<(ID3D12Heap, usize, Vec<(u32, u32)>)> {
    if count == 0 || count > HEAP_TILES {
        return None;
    }
    let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
    let found = pool.iter().position(|h| h.as_ref().is_some_and(|h| h.free_tiles() >= count));
    let index = match found {
        Some(index) => index,
        None => {
            let desc = D3D12_HEAP_DESC {
                SizeInBytes: u64::from(HEAP_TILES) * TILE,
                Properties: D3D12_HEAP_PROPERTIES {
                    Type: D3D12_HEAP_TYPE_DEFAULT,
                    ..Default::default()
                },
                Alignment: 0,
                Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_NON_RT_DS_TEXTURES,
            };
            let mut made: Option<ID3D12Heap> = None;
            // SAFETY: plain creation; the out pointer is ours.
            if let Err(e) = unsafe { device.CreateHeap::<ID3D12Heap>(&raw const desc, &raw mut made) } {
                tracing::warn!(error = %e, "no heap for texture levels given on demand: those levels stay empty");
                return None;
            }
            let fresh = Heap {
                heap: made?,
                free: vec![(0, HEAP_TILES)],
            };
            STATS[3].fetch_add(u64::from(HEAP_TILES) * TILE, Ordering::Relaxed);
            match pool.iter().position(Option::is_none) {
                Some(index) => {
                    pool[index] = Some(fresh);
                    index
                }
                None => {
                    pool.push(Some(fresh));
                    pool.len() - 1
                }
            }
        }
    };
    let h = pool[index].as_mut()?;
    let mut runs = Vec::new();
    let mut left = count;
    while left > 0 {
        let &(start, tiles) = h.free.first()?;
        let part = tiles.min(left);
        runs.push((start, part));
        if part == tiles {
            h.free.remove(0);
        } else {
            h.free[0] = (start + part, tiles - part);
        }
        left -= part;
    }
    Some((h.heap.clone(), index, runs))
}

/// Gives the runs `runs` of the pool's heap at `index` back; runs that
/// touch become one. A heap with every tile free goes back to the card,
/// unless it is the pool's only one. (Called when the texture that held
/// the tiles is dropped: nothing on the card reads through its mappings
/// any more, as for any host texture that is dropped.)
fn give_back(index: usize, runs: &[(u32, u32)]) {
    let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
    let Some(Some(h)) = pool.get_mut(index) else {
        return;
    };
    h.free.extend_from_slice(runs);
    h.free.sort_unstable();
    let mut joined: Vec<(u32, u32)> = Vec::with_capacity(h.free.len());
    for &(from, tiles) in &h.free {
        match joined.last_mut() {
            Some(last) if last.0 + last.1 == from => last.1 += tiles,
            _ => joined.push((from, tiles)),
        }
    }
    h.free = joined;
    let all_free = h.free_tiles() == HEAP_TILES;
    if all_free && pool.iter().flatten().count() > 1 {
        pool[index] = None;
        STATS[3].fetch_sub(u64::from(HEAP_TILES) * TILE, Ordering::Relaxed);
        STATS[8].fetch_add(1, Ordering::Relaxed);
    }
}

/// What is given so far to one texture.
struct Given {
    /// Per level with tiles of its own: whether it has them.
    levels: Vec<bool>,
    /// Whether the small levels the card packs together have theirs.
    packed: bool,
    /// The runs taken: the heap's place, first tile, tiles.
    runs: Vec<(usize, u32, u32)>,
}

/// A host texture made without memory, and the tiles its levels have been
/// given.
pub(crate) struct Tiled {
    /// Tiles of each level that has tiles of its own (level 0 first).
    standard: Vec<u32>,
    /// The tiles of the levels the card packs together (0: there are none);
    /// they are the levels from `standard.len()` on.
    packed: u32,
    /// Levels in all.
    levels: u32,
    /// The bytes all its tiles would take.
    pub(crate) full: u64,
    given: Mutex<Given>,
    /// The first level a view of the texture may show: the first one that
    /// is held or was written by the card and has tiles (`u32::MAX`: none
    /// yet).
    shown: AtomicU32,
    /// The levels held at the last upload (a bit a level).
    held: AtomicU32,
    /// The levels the card itself wrote, in lists submitted so far.
    card: AtomicU32,
    /// The levels a recorded list of the card's own writes has already
    /// written with zeros first ([`Tiled::claim`]).
    claimed: AtomicU32,
}

impl Tiled {
    /// For `texture`, just made reserved with `levels` levels and one
    /// layer: how the card cuts it into tiles. `None` if the card will not
    /// say, or cuts it in a way this does not handle; the caller then makes
    /// the texture the old way.
    pub(crate) fn make(device: &ID3D12Device, texture: &ID3D12Resource, levels: u32) -> Option<Tiled> {
        if levels == 0 || levels > 16 {
            return None;
        }
        let mut total = 0u32;
        let mut packed = D3D12_PACKED_MIP_INFO::default();
        let mut shape = D3D12_TILE_SHAPE::default();
        let mut count = levels;
        let mut tilings = vec![D3D12_SUBRESOURCE_TILING::default(); levels as usize];
        // SAFETY: outputs of our own, `count` tilings of them.
        unsafe {
            device.GetResourceTiling(
                texture,
                Some(&raw mut total),
                Some(&raw mut packed),
                Some(&raw mut shape),
                Some(&raw mut count),
                0,
                tilings.as_mut_ptr(),
            );
        }
        let standard_levels = u32::from(packed.NumStandardMips);
        if total == 0 || standard_levels + u32::from(packed.NumPackedMips) != levels || standard_levels > count {
            return None;
        }
        let mut standard = Vec::with_capacity(standard_levels as usize);
        for tiling in &tilings[..standard_levels as usize] {
            let tiles = tiling
                .WidthInTiles
                .checked_mul(u32::from(tiling.HeightInTiles))
                .and_then(|n| n.checked_mul(u32::from(tiling.DepthInTiles)))
                .unwrap_or(0);
            if tiles == 0 || tiles > HEAP_TILES || tiling.StartTileIndexInOverallResource == D3D12_PACKED_TILE {
                return None;
            }
            standard.push(tiles);
        }
        let packed_tiles = if packed.NumPackedMips > 0 { packed.NumTilesForPackedMips } else { 0 };
        if (packed.NumPackedMips > 0 && packed_tiles == 0) || packed_tiles > HEAP_TILES {
            return None;
        }
        let full = u64::from(total) * TILE;
        STATS[0].fetch_add(1, Ordering::Relaxed);
        STATS[1].fetch_add(full, Ordering::Relaxed);
        STATS[4].fetch_add(1, Ordering::Relaxed);
        Some(Tiled {
            given: Mutex::new(Given {
                levels: vec![false; standard.len()],
                packed: false,
                runs: Vec::new(),
            }),
            standard,
            packed: packed_tiles,
            levels,
            full,
            shown: AtomicU32::new(u32::MAX),
            held: AtomicU32::new(0),
            card: AtomicU32::new(0),
            claimed: AtomicU32::new(0),
        })
    }

    /// At the submission of a list that uploads every level of `texture`
    /// from its staging buffer, of which `held` are the title's now (the
    /// others are zeros there): tiles for the held ones that have none.
    /// `room`: whether the card has room for more host copies
    /// (`resource.rs` `room`). Without room no held level gets tiles: the
    /// list still brings the levels that have theirs up to date (which
    /// takes none of the card's memory), and its copies into the others go
    /// nowhere. (An upload of a host copy that exists passes the full
    /// card's gate in `draw.rs` on the ground that it takes no memory;
    /// with tiles given here regardless, the line would not bound these
    /// textures.)
    /// Returns whether the first level a view may show changed, and
    /// whether a level named is still without tiles (no room, or no heap
    /// could be had): the caller has the upload recorded again later, or
    /// the level would stay empty until the title writes the texture.
    pub(crate) fn uploaded(&self, texture: &ID3D12Resource, held: u32, room: bool) -> (bool, bool) {
        match host() {
            Some(host) => self.uploaded_on(host.queue(), &host.device, texture, held, room),
            None => (false, false),
        }
    }

    /// [`Tiled::uploaded`] on a queue and a device.
    pub(crate) fn uploaded_on(
        &self,
        queue: &ID3D12CommandQueue,
        device: &ID3D12Device,
        texture: &ID3D12Resource,
        held: u32,
        room: bool,
    ) -> (bool, bool) {
        let held = held & self.every_level();
        let mut given = self.given.lock().unwrap_or_else(|e| e.into_inner());
        self.held.store(held, Ordering::Relaxed);
        let card = self.card.load(Ordering::Relaxed);
        let named = held | card;
        // The levels the card itself writes are few and are not kept
        // waiting: a write of the card's into no memory is lost.
        let changed = self.give_locked(&mut given, queue, device, texture, named, if room { named } else { card });
        let missing = self.without_locked(&given, named) != 0;
        (changed, missing)
    }

    /// At the submission of a list in which the card itself writes the
    /// levels `levels` of `texture` (after zeros, if they were new:
    /// [`Tiled::claim`]): tiles for those that have none. Returns whether
    /// the first level a view may show changed.
    /// Only the levels this list writes get tiles here: a held level that
    /// is waiting for room is written by no copy of this list, and tiles
    /// hold what their last owner left.
    pub(crate) fn card_wrote(&self, texture: &ID3D12Resource, levels: u32) -> bool {
        match host() {
            Some(host) => self.card_wrote_on(host.queue(), &host.device, texture, levels),
            None => false,
        }
    }

    /// [`Tiled::card_wrote`] on a queue and a device.
    pub(crate) fn card_wrote_on(
        &self,
        queue: &ID3D12CommandQueue,
        device: &ID3D12Device,
        texture: &ID3D12Resource,
        levels: u32,
    ) -> bool {
        let levels = levels & self.every_level();
        let mut given = self.given.lock().unwrap_or_else(|e| e.into_inner());
        let prev = self.card.load(Ordering::Relaxed);
        let changed = self.give_locked(
            &mut given,
            queue,
            device,
            texture,
            prev | levels | self.held.load(Ordering::Relaxed),
            levels,
        );
        // Only levels that actually received tiles (or already had them) saw
        // the card's write; a level that got no tiles saw its zeros and write
        // dropped, so neither `card` nor `claimed` should keep it.
        let without = self.without_locked(&given, levels);
        let backed = levels & !without;
        if backed != 0 {
            self.card.fetch_or(backed, Ordering::Relaxed);
        }
        if without != 0 {
            self.unclaim(without);
        }
        changed
    }

    /// The bits of the levels that get their tiles with level `level`:
    /// itself, or every level the card packs together if it is one of them.
    pub(crate) fn with_level(&self, level: u32) -> u32 {
        let first_packed = self.standard.len() as u32;
        if level < first_packed {
            1 << level
        } else if level < self.levels {
            self.every_level() & !((1u32 << first_packed) - 1)
        } else {
            0
        }
    }

    /// Of `levels`, the ones that have no tiles now and that no list
    /// recorded before has claimed: the caller's list writes them with
    /// zeros before the card's own write, so that what the write does not
    /// cover is not what the tiles' last owner left.
    pub(crate) fn claim(&self, levels: u32) -> u32 {
        let fresh = self.without(levels);
        fresh & !self.claimed.fetch_or(fresh, Ordering::Relaxed)
    }

    /// Gives up the claim on `levels` ([`Tiled::claim`]): the zeros of the
    /// list that claimed them never reached tiles of theirs (the list was
    /// reset without being submitted, the zeros could not be recorded, or
    /// no tiles could be had), so the next list that writes them sends its
    /// own.
    /// shortcut: a second list recorded between the claim and this sends
    /// no zeros; if it is the first whose write gets tiles, what that
    /// write does not cover is what the tiles' last owner left.
    pub(crate) fn unclaim(&self, levels: u32) {
        self.claimed.fetch_and(!levels, Ordering::Relaxed);
    }

    /// Of `levels` (a bit a level), the ones that have no tiles now.
    pub(crate) fn without(&self, levels: u32) -> u32 {
        let given = self.given.lock().unwrap_or_else(|e| e.into_inner());
        self.without_locked(&given, levels)
    }

    fn without_locked(&self, given: &Given, levels: u32) -> u32 {
        let first_packed = self.standard.len() as u32;
        let mut without = 0;
        for level in 0..self.levels.min(32) {
            let has = if level < first_packed { given.levels[level as usize] } else { given.packed };
            if !has {
                without |= 1 << level;
            }
        }
        levels & without
    }

    /// Gives tiles to the levels of `texture` that both `named` and `may`
    /// name (a bit a level, level 0 the lowest) and that have none yet;
    /// the levels the card packs together get theirs when any of them is
    /// so named. `named`: the levels that are the title's or the card's
    /// own, by which the first level a view may show is told; `may`: the
    /// ones of them that may get tiles in this call. To be called only
    /// from a submission-time step of a list that writes every level of
    /// `may`, whole: the call is ahead of that list on `queue`, and tiles
    /// hold what their last owner left.
    /// Returns whether the first level a view may show changed
    /// ([`Tiled::first_shown`]): the caller has the texture's slots made
    /// again.
    #[cfg(test)]
    pub(crate) fn give_on(
        &self,
        queue: &ID3D12CommandQueue,
        device: &ID3D12Device,
        texture: &ID3D12Resource,
        named: u32,
        may: u32,
    ) -> bool {
        let mut given = self.given.lock().unwrap_or_else(|e| e.into_inner());
        self.give_locked(&mut given, queue, device, texture, named, may)
    }

    fn give_locked(
        &self,
        given: &mut Given,
        queue: &ID3D12CommandQueue,
        device: &ID3D12Device,
        texture: &ID3D12Resource,
        named: u32,
        may: u32,
    ) -> bool {
        let has = |level: u32| level < 32 && named & (1 << level) != 0;
        let now = |level: u32| level < 32 && named & may & (1 << level) != 0;
        let first_packed = self.standard.len() as u32;
        // (subresource, tiles, the level if it has tiles of its own) to map now.
        let mut wanted: Vec<(u32, u32, Option<usize>)> = Vec::new();
        for level in 0..first_packed {
            if !given.levels[level as usize] && now(level) {
                wanted.push((level, self.standard[level as usize], Some(level as usize)));
            }
        }
        if self.packed > 0 && !given.packed && (first_packed..self.levels).any(now) {
            wanted.push((first_packed, self.packed, None));
        }
        for (subresource, tiles, level) in wanted {
            let Some((heap, index, runs)) = take(device, tiles) else {
                continue;
            };
            let at = D3D12_TILED_RESOURCE_COORDINATE {
                X: 0,
                Y: 0,
                Z: 0,
                Subresource: subresource,
            };
            let size = D3D12_TILE_REGION_SIZE {
                NumTiles: tiles,
                ..Default::default()
            };
            // One region, the subresource's tiles in order, on as many
            // ranges of the heap as the runs taken.
            let flags = vec![D3D12_TILE_RANGE_FLAG_NONE; runs.len()];
            let starts: Vec<u32> = runs.iter().map(|run| run.0).collect();
            let counts: Vec<u32> = runs.iter().map(|run| run.1).collect();
            let began = std::time::Instant::now();
            // SAFETY: a live reserved texture and a live heap of ours; one
            // region of `tiles` tiles from the subresource's first tile;
            // `runs.len()` ranges whose counts add up to `tiles`, in three
            // arrays of that length that live through the call.
            unsafe {
                queue.UpdateTileMappings(
                    texture,
                    1,
                    Some(&raw const at),
                    Some(&raw const size),
                    &heap,
                    runs.len() as u32,
                    Some(flags.as_ptr()),
                    Some(starts.as_ptr()),
                    Some(counts.as_ptr()),
                    D3D12_TILE_MAPPING_FLAG_NONE,
                );
            }
            STATS[6].fetch_add(1, Ordering::Relaxed);
            STATS[7].fetch_add(began.elapsed().as_micros() as u64, Ordering::Relaxed);
            crate::host::tiles_mapped_on(queue);
            match level {
                Some(level) => given.levels[level] = true,
                None => given.packed = true,
            }
            for &(start, count) in &runs {
                given.runs.push((index, start, count));
            }
            STATS[2].fetch_add(u64::from(tiles) * TILE, Ordering::Relaxed);
            STATS[5].fetch_add(1, Ordering::Relaxed);
        }
        let with_tiles = |level: u32| {
            if level < first_packed {
                given.levels[level as usize]
            } else {
                given.packed
            }
        };
        let shown = (0..self.levels).find(|&level| has(level) && with_tiles(level)).unwrap_or(u32::MAX);
        self.shown.swap(shown, Ordering::Relaxed) != shown
    }

    /// The first level a view of the texture may show; `None` while no
    /// level is both held and given (the views are then as the title made
    /// them, and read zeros).
    pub(crate) fn first_shown(&self) -> Option<u32> {
        let shown = self.shown.load(Ordering::Relaxed);
        (shown != u32::MAX).then_some(shown)
    }

    /// Whether level `level` has tiles.
    #[cfg(test)]
    fn has_tiles(&self, level: u32) -> bool {
        let given = self.given.lock().unwrap_or_else(|e| e.into_inner());
        match given.levels.get(level as usize) {
            Some(&has) => has,
            None => level < self.levels && given.packed,
        }
    }

    /// Whether every level has tiles.
    #[cfg(test)]
    fn whole(&self) -> bool {
        let given = self.given.lock().unwrap_or_else(|e| e.into_inner());
        given.levels.iter().all(|&has| has) && (self.packed == 0 || given.packed)
    }

    /// A bit for every level of the texture.
    pub(crate) fn every_level(&self) -> u32 {
        if self.levels >= 32 { u32::MAX } else { (1 << self.levels) - 1 }
    }

    /// The bytes of the tiles it has now.
    pub(crate) fn given_bytes(&self) -> u64 {
        let given = self.given.lock().unwrap_or_else(|e| e.into_inner());
        given.runs.iter().map(|run| u64::from(run.2) * TILE).sum()
    }
}

impl Drop for Tiled {
    fn drop(&mut self) {
        let given = self.given.get_mut().unwrap_or_else(|e| e.into_inner());
        let mut bytes = 0;
        let mut by_heap: std::collections::BTreeMap<usize, Vec<(u32, u32)>> = std::collections::BTreeMap::new();
        for &(index, start, tiles) in &given.runs {
            by_heap.entry(index).or_default().push((start, tiles));
            bytes += u64::from(tiles) * TILE;
        }
        for (index, runs) in by_heap {
            give_back(index, &runs);
        }
        STATS[0].fetch_sub(1, Ordering::Relaxed);
        STATS[1].fetch_sub(self.full, Ordering::Relaxed);
        STATS[2].fetch_sub(bytes, Ordering::Relaxed);
    }
}

/// Keeps a two-dimensional shader view (2D or 2D array) from the levels
/// before `first` of a texture of `levels` levels: it starts at `first` if
/// it started before it, shows as many levels fewer (clamped to the
/// remaining levels), and reduces `ResourceMinLODClamp` by the same shift so
/// the effective minimum LOD stays at the same resource level.
pub(crate) fn show_from(desc: &mut D3D12_SHADER_RESOURCE_VIEW_DESC, first: u32, levels: u32) {
    let clamp = |most: &mut u32, mips: &mut u32, min_lod: &mut f32| {
        // SAFETY: three distinct, initialized fields of the selected SRV member.
        unsafe { wombatvi_srv_mip_window_v1(first, levels, most, mips, min_lod) };
    };
    match desc.ViewDimension {
        D3D12_SRV_DIMENSION_TEXTURE2D => {
            // SAFETY: `ViewDimension` selects `Texture2D`.
            let view = unsafe { &mut desc.Anonymous.Texture2D };
            clamp(&mut view.MostDetailedMip, &mut view.MipLevels, &mut view.ResourceMinLODClamp);
        }
        D3D12_SRV_DIMENSION_TEXTURE2DARRAY => {
            // SAFETY: `ViewDimension` selects `Texture2DArray`.
            let view = unsafe { &mut desc.Anonymous.Texture2DArray };
            clamp(&mut view.MostDetailedMip, &mut view.MipLevels, &mut view.ResourceMinLODClamp);
        }
        _ => {}
    }
}

#[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
unsafe extern "C" {
    fn wombatvi_srv_mip_window_v1(
        first: u32,
        levels: u32,
        most: *mut u32,
        count: *mut u32,
        min_lod: *mut f32,
    );
}

/// For the log, with the texture queue's line: what this saves, and what
/// the mapping calls cost since the line before.
pub(crate) fn status() {
    static BEFORE: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
    let s: Vec<u64> = STATS.iter().map(|s| s.load(Ordering::Relaxed)).collect();
    if s[4] == 0 {
        return;
    }
    let calls = s[6] - BEFORE[0].swap(s[6], Ordering::Relaxed);
    let micros = s[7] - BEFORE[1].swap(s[7], Ordering::Relaxed);
    tracing::info!(
        "textures with levels on demand: {} alive ({} made so far), {} MB of the card given to {} levels in all, \
         {} MB of the card not allocated for levels the title does not hold ({} MB if every level had memory); \
         the pool's heaps {} MB ({} given back to the card so far); since the line before: {} calls of \
         UpdateTileMappings in {} microseconds; in all {} calls, {} microseconds; {} uploads left a held \
         level without memory (no room on the card, or no heap), {} uploads were recorded again for one",
        s[0],
        s[4],
        s[2] >> 20,
        s[5],
        s[1].saturating_sub(s[2]) >> 20,
        s[1] >> 20,
        s[3] >> 20,
        s[8],
        calls,
        micros,
        s[6],
        s[7],
        s[9],
        s[10],
    );
}

/// On the card, without the title: what levels on demand relies on, with
/// the pool and the mapping call of this module on a device of the test's
/// own. One test, one device: the pool is one for the process, and its
/// heaps belong to the device that made them.
///
/// Run by name, alone, no game needed:
/// `cargo test -p wombatvi-gpu --release -- --ignored levels_on_demand --nocapture`
///
/// It runs on the SOFTWARE adapter unless `VICTORY_TILES_TEST_CARD=1`: on
/// that adapter nothing reaches the card or its driver, so nothing it does
/// can reset the driver or touch the screen. Wherever it runs, the debug
/// layer is switched on if Windows has it (the optional feature "Graphics
/// Tools"), its messages are printed after every step, and the test stops
/// at the first error or lost device with the step's name, before
/// anything else is sent. On the card it does not run without the layer,
/// and no wait is longer than 1.5 s. The focused SRV readback also
/// runs without the debug layer when it is unavailable.
#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    use windows::core::{Interface, s};

    use super::*;
    use crate::host::{compile, transition, warp_adapter};

    const SIDE: u32 = 1024;
    const LEVELS: u16 = 11;

    /// Two views of one texture read at the same place and level: the
    /// first as the layer makes it for a texture whose level 0 has no
    /// memory, the second as the title asked.
    const LOOK: &str = r#"
#define RS "DescriptorTable(SRV(t0, numDescriptors = 2)), UAV(u0), StaticSampler(s0, filter = FILTER_MIN_MAG_MIP_POINT)"
Texture2D<float4> clamped : register(t0);
Texture2D<float4> whole : register(t1);
SamplerState nearest : register(s0);
RWByteAddressBuffer words : register(u0);
[RootSignature(RS)]
[numthreads(1, 1, 1)]
void look() {
    float4 a = clamped.SampleLevel(nearest, float2(0.3, 0.3), 0);
    float4 b = whole.SampleLevel(nearest, float2(0.3, 0.3), 0);
    words.Store4(0, uint4(a * 255.0 + 0.5));
    words.Store4(16, uint4(b * 255.0 + 0.5));
}
"#;

    /// Where each level of a texture lies in a buffer of all of them: its
    /// place, its rows, the bytes of a row that are the level's own, and
    /// the buffer's bytes.
    struct Laid {
        footprints: Vec<D3D12_PLACED_SUBRESOURCE_FOOTPRINT>,
        rows: Vec<u32>,
        wide: Vec<u64>,
        total: u64,
    }

    struct Rig {
        device: ID3D12Device,
        queue: ID3D12CommandQueue,
        allocator: ID3D12CommandAllocator,
        list: ID3D12GraphicsCommandList,
        fence: ID3D12Fence,
        event: HANDLE,
        submitted: u64,
        /// The debug layer's messages, if Windows has the layer.
        messages: Option<ID3D12InfoQueue>,
        /// What the test is doing, for the message when it stops.
        step: &'static str,
        /// On the card, not on the software adapter.
        card: bool,
    }

    impl Rig {
        /// The software adapter, or the default one with
        /// `VICTORY_TILES_TEST_CARD=1`; `None` without one, without tiled
        /// resources of tier 2, or on the card without the debug layer.
        fn new(card: bool, require_debug: bool) -> Option<Rig> {
            // SAFETY: plain object creation on a device of our own.
            unsafe {
                // The debug layer, before the device is made: a call that
                // is not well formed is then refused and named by the
                // runtime, not handed to the driver.
                let mut layer: Option<ID3D12Debug> = None;
                let layered = D3D12GetDebugInterface(&mut layer).is_ok() && layer.is_some();
                layer.iter().for_each(|l| l.EnableDebugLayer());
                if card && require_debug && !layered {
                    eprintln!("no D3D12 debug layer (Windows optional feature \"Graphics Tools\"): not run on the card without it");
                    return None;
                }
                let mut device: Option<ID3D12Device> = None;
                if card {
                    D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device).ok()?;
                } else {
                    let adapter = warp_adapter().ok()?;
                    D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device).ok()?;
                }
                let device = device?;
                let messages = device.cast::<ID3D12InfoQueue>().ok();
                let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
                device
                    .CheckFeatureSupport(
                        D3D12_FEATURE_D3D12_OPTIONS,
                        (&raw mut options).cast(),
                        size_of_val(&options) as u32,
                    )
                    .ok()?;
                eprintln!(
                    "levels on demand, {}: tiled resources tier {}, debug layer {}",
                    if card { "ON THE CARD" } else { "on the software adapter" },
                    options.TiledResourcesTier.0,
                    if messages.is_some() { "on" } else { "not installed" }
                );
                // TEXTURE.NUKE P0.7: which adapter and shader model ran it.
                let mut model = D3D12_FEATURE_DATA_SHADER_MODEL { HighestShaderModel: D3D_SHADER_MODEL_6_6 };
                let model = device
                    .CheckFeatureSupport(D3D12_FEATURE_SHADER_MODEL, (&raw mut model).cast(), size_of_val(&model) as u32)
                    .ok()
                    .map(|()| model.HighestShaderModel.0);
                let name = windows::Win32::Graphics::Dxgi::CreateDXGIFactory1::<windows::Win32::Graphics::Dxgi::IDXGIFactory4>()
                    .ok()
                    .and_then(|f| f.EnumAdapterByLuid::<windows::Win32::Graphics::Dxgi::IDXGIAdapter1>(device.GetAdapterLuid()).ok())
                    .and_then(|a| a.GetDesc1().ok())
                    .map(|d| String::from_utf16_lossy(&d.Description).trim_end_matches('\0').to_string());
                eprintln!(
                    "adapter {}, highest shader model {} (asked up to 6.6)",
                    name.as_deref().unwrap_or("unknown"),
                    model.map_or_else(|| "unknown".to_string(), |m| format!("{}.{}", m >> 4, m & 15))
                );
                if options.TiledResourcesTier.0 < 2 {
                    return None;
                }
                let queue: ID3D12CommandQueue = device
                    .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                        Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                        ..Default::default()
                    })
                    .ok()?;
                let allocator: ID3D12CommandAllocator =
                    device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).ok()?;
                let list: ID3D12GraphicsCommandList = device
                    .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
                    .ok()?;
                let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).ok()?;
                let event = CreateEventW(None, false, false, None).ok()?;
                Some(Rig {
                    device,
                    queue,
                    allocator,
                    list,
                    fence,
                    event,
                    submitted: 0,
                    messages,
                    step: "making the device",
                    card,
                })
            }
        }

        /// Prints what the debug layer said since the last call; the first
        /// error among it (as `host.rs` `log_messages` reads them).
        fn said(&self) -> Option<String> {
            let queue = self.messages.as_ref()?;
            let mut first_error = None;
            // SAFETY: each message is read into a buffer of the size the
            // queue reports, then the queue is emptied.
            unsafe {
                for i in 0..queue.GetNumStoredMessages() {
                    let mut size = 0;
                    if queue.GetMessage(i, None, &mut size).is_err() || size == 0 {
                        continue;
                    }
                    let mut buffer = vec![0u64; size.div_ceil(8)];
                    let message = buffer.as_mut_ptr().cast::<D3D12_MESSAGE>();
                    if queue.GetMessage(i, Some(message), &mut size).is_ok() {
                        let m = &*message;
                        let text = std::slice::from_raw_parts(m.pDescription, m.DescriptionByteLength);
                        let text = String::from_utf8_lossy(text);
                        let text = text.trim_end_matches('\0');
                        eprintln!("D3D12 says (severity {}, id {}): {text}", m.Severity.0, m.ID.0);
                        if m.Severity.0 <= D3D12_MESSAGE_SEVERITY_ERROR.0 && first_error.is_none() {
                            first_error = Some(text.to_owned());
                        }
                    }
                }
                queue.ClearStoredMessages();
            }
            first_error
        }

        /// Stops the test, naming the step, if the device is lost or the
        /// debug layer reported an error: nothing more is sent after it.
        fn check(&self, what: &str) {
            let error = self.said();
            // SAFETY: a plain query.
            let removed = unsafe { self.device.GetDeviceRemovedReason() };
            assert!(removed.is_ok(), "{}, {what}: the device is lost: {removed:?}", self.step);
            assert!(error.is_none(), "{}, {what}: the debug layer reports an error: {}", self.step, error.unwrap_or_default());
        }

        /// Gives tiles as a submission would, and stops if the mapping
        /// call was refused.
        fn give(&self, tiled: &Tiled, texture: &ID3D12Resource, levels: u32) {
            tiled.give_on(&self.queue, &self.device, texture, levels, levels);
            self.check("tiles given");
        }

        /// Records with `record`, runs the list behind what is already on
        /// the queue (tile mappings among it), waits for the card and
        /// opens the list again.
        fn run(&mut self, record: impl FnOnce(&ID3D12GraphicsCommandList)) {
            record(&self.list);
            self.submitted += 1;
            // SAFETY: our list, queue and fence; the allocator is reset
            // only after the card finished everything recorded from it.
            unsafe {
                self.list.Close().unwrap();
                let run: ID3D12CommandList = self.list.cast().unwrap();
                self.queue.ExecuteCommandLists(&[Some(run)]);
                self.queue.Signal(&self.fence, self.submitted).unwrap();
                self.fence.SetEventOnCompletion(self.submitted, self.event).unwrap();
                // Never without end: a step is a few copies of a few
                // megabytes. On the card the limit stays under Windows' own
                // two seconds; the software adapter, which compiles its
                // shader on first use and resets nothing, gets longer.
                let limit = if self.card { 1500 } else { 20_000 };
                let waited = WaitForSingleObject(self.event, limit);
                self.check("a submission");
                assert!(
                    waited == WAIT_OBJECT_0,
                    "{}: a submission did not finish within {limit} ms; stopped before another is sent",
                    self.step
                );
                self.allocator.Reset().unwrap();
                self.list.Reset(&self.allocator, None).unwrap();
            }
        }

        fn buffer(&self, kind: D3D12_HEAP_TYPE, flags: D3D12_RESOURCE_FLAGS, state: D3D12_RESOURCE_STATES, bytes: u64) -> ID3D12Resource {
            let heap = D3D12_HEAP_PROPERTIES {
                Type: kind,
                ..Default::default()
            };
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: bytes,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                Flags: flags,
                ..Default::default()
            };
            let mut out: Option<ID3D12Resource> = None;
            // SAFETY: plain buffer creation.
            unsafe {
                self.device
                    .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut out)
                    .unwrap();
            }
            out.unwrap()
        }

        /// A square texture description of `side` texels and `levels`
        /// levels; `reserved`: in the layout a texture without memory of
        /// its own must have.
        fn desc(format: DXGI_FORMAT, side: u32, levels: u16, reserved: bool) -> D3D12_RESOURCE_DESC {
            D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(side),
                Height: side,
                DepthOrArraySize: 1,
                MipLevels: levels,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: if reserved { D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE } else { D3D12_TEXTURE_LAYOUT_UNKNOWN },
                ..Default::default()
            }
        }

        /// A texture without memory, in the state copies into it need, and
        /// how the card cuts it.
        fn reserved(&self, desc: &D3D12_RESOURCE_DESC) -> (ID3D12Resource, Tiled) {
            let mut made: Option<ID3D12Resource> = None;
            // SAFETY: plain creation; a texture that is no target has no clear value.
            let asked = unsafe {
                self.device
                    .CreateReservedResource(desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut made)
            };
            // The layer's reason first, if it refused.
            self.check("a texture without memory made");
            asked.expect("a reserved texture");
            let texture = made.expect("a reserved texture");
            let tiled = Tiled::make(&self.device, &texture, u32::from(desc.MipLevels)).expect("the card says how it cuts the texture");
            (texture, tiled)
        }

        fn footprints(&self, desc: &D3D12_RESOURCE_DESC) -> Laid {
            let levels = usize::from(desc.MipLevels);
            let mut footprints = vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); levels];
            let mut rows = vec![0u32; levels];
            let mut wide = vec![0u64; levels];
            let mut total = 0u64;
            // SAFETY: outputs for `levels` subresources.
            unsafe {
                self.device.GetCopyableFootprints(
                    desc,
                    0,
                    levels as u32,
                    0,
                    Some(footprints.as_mut_ptr()),
                    Some(rows.as_mut_ptr()),
                    Some(wide.as_mut_ptr()),
                    Some(&mut total),
                );
            }
            Laid {
                footprints,
                rows,
                wide,
                total,
            }
        }

        /// An upload buffer of `total` bytes in which the bytes of each
        /// level are `byte(level)`.
        fn filled(&self, layout: &Laid, byte: impl Fn(usize) -> u8) -> ID3D12Resource {
            let (footprints, rows) = (&layout.footprints, &layout.rows);
            let upload = self.buffer(D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_GENERIC_READ, layout.total);
            // SAFETY: the buffer is `total` bytes; each level's rows lie inside it.
            unsafe {
                let mut data = std::ptr::null_mut();
                upload.Map(0, None, Some(&mut data)).unwrap();
                for (level, f) in footprints.iter().enumerate() {
                    let len = rows[level] as usize * f.Footprint.RowPitch as usize;
                    std::slice::from_raw_parts_mut(data.cast::<u8>().add(f.Offset as usize), len).fill(byte(level));
                }
                upload.Unmap(0, None);
            }
            upload
        }

        /// Copies every level of `texture` from `upload`, then every level
        /// back, and gives for each level the first sixteen bytes read of
        /// its first row and of the row and column half way (another tile
        /// of a level of several).
        fn round_trip(
            &mut self,
            texture: &ID3D12Resource,
            layout: &Laid,
            upload: Option<&ID3D12Resource>,
        ) -> Vec<[Vec<u8>; 2]> {
            let (footprints, rows) = (&layout.footprints, &layout.rows);
            let back = self.buffer(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST, layout.total);
            self.run(|list| {
                // SAFETY: an open list; the texture and buffers outlive the run.
                unsafe {
                    if let Some(upload) = upload {
                        for (level, f) in footprints.iter().enumerate() {
                            list.CopyTextureRegion(&sub(texture, level as u32), 0, 0, 0, &placed(upload, *f), None);
                        }
                    }
                    list.ResourceBarrier(&[transition(texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                    for (level, f) in footprints.iter().enumerate() {
                        list.CopyTextureRegion(&placed(&back, *f), 0, 0, 0, &sub(texture, level as u32), None);
                    }
                    list.ResourceBarrier(&[transition(texture, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST)]);
                }
            });
            let mut read = Vec::new();
            // SAFETY: a read-back buffer of `total` bytes the finished list copied into.
            unsafe {
                let mut data = std::ptr::null_mut();
                back.Map(0, None, Some(&mut data)).unwrap();
                for (level, f) in footprints.iter().enumerate() {
                    let pitch = f.Footprint.RowPitch as usize;
                    let len = rows[level] as usize * pitch;
                    let bytes = std::slice::from_raw_parts(data.cast::<u8>().cast_const().add(f.Offset as usize), len);
                    // The bytes of a row that are the level's own (its
                    // blocks or texels; the rest of the pitch is padding).
                    let own = layout.wide[level] as usize;
                    let wide = own.min(len).min(16);
                    let first = bytes[..wide].to_vec();
                    let middle = (rows[level] as usize / 2) * pitch + ((own / 2) & !15);
                    let far = if rows[level] >= 2 && own >= 32 && middle + wide <= len {
                        bytes[middle..middle + wide].to_vec()
                    } else {
                        first.clone()
                    };
                    read.push([first, far]);
                }
                back.Unmap(0, None);
            }
            read
        }
    }

    fn sub(texture: &ID3D12Resource, index: u32) -> D3D12_TEXTURE_COPY_LOCATION {
        D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: index },
        }
    }

    fn placed(buffer: &ID3D12Resource, footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT) -> D3D12_TEXTURE_COPY_LOCATION {
        D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above.
            pResource: unsafe { std::mem::transmute_copy(buffer) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
        }
    }

    fn all(bytes: &[Vec<u8>; 2], want: u8) -> bool {
        bytes.iter().all(|part| part.iter().all(|&b| b == want))
    }

    /// The levels from `first` on, a bit a level.
    fn from_level(first: u32) -> u32 {
        (u32::MAX << first) & ((1 << u32::from(LEVELS)) - 1)
    }

    /// (i) Levels arrive one by one: after each step every level with
    /// tiles reads back its own bytes and every level without reads zeros.
    fn levels_arrive(rig: &mut Rig, format: DXGI_FORMAT) {
        rig.step = if format == DXGI_FORMAT_BC7_UNORM { "step 1, levels arrive (BC7)" } else { "step 1, levels arrive (BC3)" };
        let desc = Rig::desc(format, SIDE, LEVELS, true);
        let (texture, tiled) = rig.reserved(&desc);
        // (The card packs the levels smaller than a tile into shared
        // tiles; the software adapter may give each its own.)
        eprintln!(
            "format {}: {} levels with tiles of their own ({:?} tiles), {} tiles for the packed ones",
            format.0,
            tiled.standard.len(),
            tiled.standard,
            tiled.packed
        );
        assert!(!rig.card || tiled.packed > 0, "on the card a 1024 texture has levels smaller than a tile");
        let layout = rig.footprints(&desc);
        let upload = rig.filled(&layout, |level| level as u8 + 1);
        for first in [3u32, 1, 0] {
            // Ahead of the list on the queue, as at a submission.
            rig.give(&tiled, &texture, from_level(first));
            let read = rig.round_trip(&texture, &layout, Some(&upload));
            for (level, bytes) in read.iter().enumerate() {
                let want = if tiled.has_tiles(level as u32) { level as u8 + 1 } else { 0 };
                assert!(all(bytes, want), "format {} from level {first}: level {level} reads {bytes:?}, wanted {want}", format.0);
            }
        }
        assert!(tiled.whole());
        assert_eq!(tiled.first_shown(), Some(0));
    }

    /// (ii) A copy on the card into a level without tiles is dropped; the
    /// same copy in a list that runs after the level was given lands.
    fn a_card_copy_lands_after_the_give(rig: &mut Rig) {
        rig.step = "step 2, a copy on the card into a level without tiles";
        let format = DXGI_FORMAT_BC7_UNORM;
        let desc = Rig::desc(format, SIDE, LEVELS, true);
        let (texture, tiled) = rig.reserved(&desc);
        let layout = rig.footprints(&desc);
        // The last level with tiles of its own, and a texture of its size
        // with every byte 0x5a to copy from.
        let level = tiled.standard.len() as u32 - 1;
        let source_desc = Rig::desc(format, SIDE >> level, 1, false);
        let source_layout = rig.footprints(&source_desc);
        let source_bytes = rig.filled(&source_layout, |_| 0x5a);
        let mut made: Option<ID3D12Resource> = None;
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        // SAFETY: plain texture creation.
        unsafe {
            rig.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &source_desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut made)
                .unwrap();
        }
        let source = made.unwrap();
        rig.run(|list| {
            // SAFETY: an open list and live resources.
            unsafe {
                list.CopyTextureRegion(&sub(&source, 0), 0, 0, 0, &placed(&source_bytes, source_layout.footprints[0]), None);
                list.ResourceBarrier(&[transition(&source, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                // No tiles yet: this copy goes nowhere.
                list.CopyTextureRegion(&sub(&texture, level), 0, 0, 0, &sub(&source, 0), None);
            }
        });
        let before = rig.round_trip(&texture, &layout, None);
        assert!(all(&before[level as usize], 0), "a copy into a level without tiles left {:?}", before[level as usize]);
        // As `texture.rs` `card_writes` has it: the give at the list's
        // submission, the copy in the list.
        assert_ne!(tiled.claim(tiled.with_level(level)), 0, "the level is new");
        rig.give(&tiled, &texture, tiled.with_level(level));
        rig.run(|list| {
            // SAFETY: as above.
            unsafe { list.CopyTextureRegion(&sub(&texture, level), 0, 0, 0, &sub(&source, 0), None) };
        });
        let after = rig.round_trip(&texture, &layout, None);
        assert!(all(&after[level as usize], 0x5a), "the copy after the give left {:?}", after[level as usize]);
        assert_eq!(tiled.claim(tiled.with_level(level)), 0, "claimed once");
    }

    /// (iii) Tiles a texture gave back go to the next one, which reads
    /// what was written into it and zeros where it has no tiles; what a
    /// level given and not written reads is printed (the reason no level
    /// is given outside a list that writes it).
    fn a_reused_tile_reads_as_written(rig: &mut Rig) {
        rig.step = "step 3, a reused tile";
        let desc = Rig::desc(DXGI_FORMAT_BC7_UNORM, SIDE, LEVELS, true);
        let layout = rig.footprints(&desc);
        let (first, first_tiles) = rig.reserved(&desc);
        let level = first_tiles.standard.len() as u32 - 1;
        rig.give(&first_tiles, &first, 1 << level);
        let upload = rig.filled(&layout, |_| 0xa5);
        let read = rig.round_trip(&first, &layout, Some(&upload));
        assert!(all(&read[level as usize], 0xa5));
        let runs = first_tiles.given.lock().unwrap().runs.clone();
        drop(first_tiles);
        drop(first);
        let (second, second_tiles) = rig.reserved(&desc);
        rig.give(&second_tiles, &second, 1 << level);
        let reused = second_tiles.given.lock().unwrap().runs == runs;
        let unwritten = rig.round_trip(&second, &layout, None);
        eprintln!(
            "a level given tiles and not written reads {:?} (its tiles are the first texture's: {reused})",
            &unwritten[level as usize][0][..4]
        );
        let upload = rig.filled(&layout, |_| 0x3c);
        let read = rig.round_trip(&second, &layout, Some(&upload));
        assert!(all(&read[level as usize], 0x3c), "the reused level reads {:?}", read[level as usize]);
        assert!(all(&read[0], 0), "level 0 has no tiles and reads {:?}", read[0]);
    }

    /// (iv) A level whose tiles come from several runs of the heap (single
    /// free tiles between taken ones) reads as written in every tile.
    fn a_level_on_several_ranges(rig: &mut Rig) {
        rig.step = "step 4, a level on several ranges of the heap";
        // Three single tiles; the first and the last go back, the middle
        // one stays taken.
        let singles: Vec<_> = (0..3).map(|_| take(&rig.device, 1).expect("a tile")).collect();
        give_back(singles[0].1, &singles[0].2);
        give_back(singles[2].1, &singles[2].2);
        let desc = Rig::desc(DXGI_FORMAT_BC7_UNORM, SIDE, LEVELS, true);
        let layout = rig.footprints(&desc);
        let (texture, tiled) = rig.reserved(&desc);
        // Level 1 of a 1024 texture: four tiles.
        assert!(tiled.standard.len() > 1 && tiled.standard[1] >= 2);
        rig.give(&tiled, &texture, 1 << 1);
        let runs = tiled.given.lock().unwrap().runs.len();
        eprintln!("level 1 ({} tiles) was mapped on {runs} ranges", tiled.standard[1]);
        assert!(runs >= 2, "the single free tiles were not used first");
        let upload = rig.filled(&layout, |_| 0x77);
        let read = rig.round_trip(&texture, &layout, Some(&upload));
        assert!(all(&read[1], 0x77), "level 1 reads {:?}", read[1]);
        give_back(singles[1].1, &singles[1].2);
    }

    /// (v) A view made by [`show_from`] of a texture whose level 0 has no
    /// tiles returns level 1's colour for a sample at level 0; the view as
    /// the title asked returns zero.
    fn the_view_starts_at_the_first_level_with_tiles(rig: &mut Rig) -> Option<()> {
        rig.step = "step 5, the view from the first level with tiles";
        let cs = compile(LOOK, s!("look"), s!("cs_5_1")).ok()?;
        let format = DXGI_FORMAT_R8G8B8A8_UNORM;
        let desc = Rig::desc(format, SIDE, LEVELS, true);
        let layout = rig.footprints(&desc);
        let (texture, tiled) = rig.reserved(&desc);
        // Every level but the largest; each level's bytes are sixteen
        // times its number plus one.
        rig.give(&tiled, &texture, from_level(1));
        assert_eq!(tiled.first_shown(), Some(1));
        let upload = rig.filled(&layout, |level| (level as u8 + 1) * 16);
        // Put distinct RGBA bytes in the resident mip, including row padding.
        let mip = layout.footprints[1];
        let bytes = (mip.Footprint.RowPitch * layout.rows[1]) as usize;
        let start = mip.Offset as usize;
        // SAFETY: the copyable footprint's rows lie in the mapped upload buffer.
        unsafe {
            let mut data = std::ptr::null_mut();
            let no_reads = D3D12_RANGE { Begin: 0, End: 0 };
            upload.Map(0, Some(&no_reads), Some(&mut data)).unwrap();
            let data = std::slice::from_raw_parts_mut(data.cast::<u8>().add(start), bytes);
            for pixel in data.chunks_exact_mut(4) {
                pixel.copy_from_slice(&[17, 31, 63, 127]);
            }
            let written = D3D12_RANGE { Begin: start, End: start + bytes };
            upload.Unmap(0, Some(&written));
        }
        rig.round_trip(&texture, &layout, Some(&upload));
        // SAFETY: plain object creation; the views are made in a heap
        // that lives to the end of the function, of a live texture.
        let (root, pipeline, views, words, back) = unsafe {
            let root: ID3D12RootSignature = rig.device.CreateRootSignature(0, &cs[..]).ok()?;
            let pipeline: ID3D12PipelineState = rig
                .device
                .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE {
                        pShaderBytecode: cs.as_ptr().cast(),
                        BytecodeLength: cs.len(),
                    },
                    ..Default::default()
                })
                .ok()?;
            let views: ID3D12DescriptorHeap = rig
                .device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: 2,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .ok()?;
            let as_asked = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: format,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: 5768,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_SRV {
                        MostDetailedMip: 0,
                        MipLevels: u32::MAX,
                        PlaneSlice: 0,
                        ResourceMinLODClamp: 0.0,
                    },
                },
            };
            let mut shown = as_asked;
            // B, R, constant one, constant zero.
            shown.Shader4ComponentMapping = (1 << 12) | 2 | (5 << 6) | (4 << 9);
            show_from(&mut shown, tiled.first_shown()?, u32::from(LEVELS));
            assert_eq!(shown.Anonymous.Texture2D.MostDetailedMip, 1);
            let step = rig.device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
            let mut at = views.GetCPUDescriptorHandleForHeapStart();
            rig.device.CreateShaderResourceView(&texture, Some(&raw const shown), at);
            at.ptr += step;
            rig.device.CreateShaderResourceView(&texture, Some(&raw const as_asked), at);
            let words = rig.buffer(
                D3D12_HEAP_TYPE_DEFAULT,
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                256,
            );
            let back = rig.buffer(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST, 256);
            (root, pipeline, views, words, back)
        };
        // Before the one dispatch: the pipeline and both views are sound.
        rig.check("the pipeline and the views made");
        rig.run(|list| {
            // SAFETY: an open list and live objects.
            unsafe {
                list.ResourceBarrier(&[transition(&texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
                list.SetDescriptorHeaps(&[Some(views.clone())]);
                list.SetComputeRootSignature(&root);
                list.SetPipelineState(&pipeline);
                list.SetComputeRootDescriptorTable(0, views.GetGPUDescriptorHandleForHeapStart());
                list.SetComputeRootUnorderedAccessView(1, words.GetGPUVirtualAddress());
                list.Dispatch(1, 1, 1);
                list.ResourceBarrier(&[transition(&words, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                list.CopyBufferRegion(&back, 0, &words, 0, 32);
            }
        });
        // SAFETY: a read-back buffer the finished list copied 32 bytes into.
        let read = unsafe {
            let mut data = std::ptr::null_mut();
            let range = D3D12_RANGE { Begin: 0, End: 32 };
            back.Map(0, Some(&range), Some(&mut data)).unwrap();
            let read = std::slice::from_raw_parts(data.cast::<u32>(), 8).to_vec();
            back.Unmap(0, None);
            read
        };
        assert_eq!(&read[..4], &[63, 17, 255, 0], "the resident mip and SRV swizzle");
        assert_eq!(&read[4..], &[0; 4], "the level without tiles");
        Some(())
    }

    fn a_full_card_keeps_new_levels_waiting(rig: &mut Rig) {
        rig.step = "step 6, no room on the card: held levels wait, and get their tiles when asked again";
        let desc = Rig::desc(DXGI_FORMAT_BC7_UNORM, SIDE, LEVELS, true);
        let (texture, tiled) = rig.reserved(&desc);
        let layout = rig.footprints(&desc);
        let upload = rig.filled(&layout, |level| level as u8 + 1);
        let read_as_given = |rig: &mut Rig, what: &str| {
            let read = rig.round_trip(&texture, &layout, Some(&upload));
            for (level, bytes) in read.iter().enumerate() {
                let want = if tiled.has_tiles(level as u32) { level as u8 + 1 } else { 0 };
                assert!(all(bytes, want), "{what}: level {level} reads {bytes:?}, wanted {want}");
            }
        };
        // No room: nothing is given, the held levels are said to wait,
        // nothing is shown, every level reads zeros.
        let (changed, waiting) = tiled.uploaded_on(&rig.queue, &rig.device, &texture, from_level(3), false);
        rig.check("an upload without room");
        assert!(!changed && waiting, "without room: changed {changed}, waiting {waiting}");
        assert_eq!(tiled.given_bytes(), 0, "without room no tile is given");
        assert_eq!(tiled.first_shown(), None);
        read_as_given(rig, "without room");
        // Asked again with room: the same levels get theirs.
        let (changed, waiting) = tiled.uploaded_on(&rig.queue, &rig.device, &texture, from_level(3), true);
        rig.check("the upload again, with room");
        assert!(changed && !waiting, "with room: changed {changed}, waiting {waiting}");
        assert!(tiled.has_tiles(3) && !tiled.has_tiles(2));
        assert_eq!(tiled.first_shown(), Some(3));
        read_as_given(rig, "with room");
        // More levels held and no room again: the ones that have tiles
        // are brought up to date, the new ones wait, the view stays.
        let before = tiled.given_bytes();
        let (changed, waiting) = tiled.uploaded_on(&rig.queue, &rig.device, &texture, from_level(1), false);
        rig.check("more levels held, without room");
        assert!(!changed && waiting, "more levels without room: changed {changed}, waiting {waiting}");
        assert_eq!(tiled.given_bytes(), before);
        assert_eq!(tiled.first_shown(), Some(3));
        read_as_given(rig, "more levels without room");
        // The card's own write is not kept waiting, and brings only its
        // own level: level 1 still waits although it is held.
        assert_eq!(tiled.claim(1 << 0), 1 << 0);
        let changed = tiled.card_wrote_on(&rig.queue, &rig.device, &texture, 1 << 0);
        rig.check("the card's own write, without room");
        assert!(changed && tiled.has_tiles(0) && !tiled.has_tiles(1) && !tiled.has_tiles(2));
        assert_eq!(tiled.first_shown(), Some(0));
        assert_eq!(tiled.claim(1 << 0), 0, "a level with tiles is not claimed again");
        // With room everything held gets its tiles.
        let (_, waiting) = tiled.uploaded_on(&rig.queue, &rig.device, &texture, from_level(1), true);
        rig.check("the last upload, with room");
        assert!(!waiting && tiled.whole());
        read_as_given(rig, "everything given");
    }

    fn a_claim_given_up_is_made_again(rig: &mut Rig) {
        rig.step = "step 7, a claim whose zeros never landed is given up";
        let desc = Rig::desc(DXGI_FORMAT_BC7_UNORM, SIDE, LEVELS, true);
        let (_texture, tiled) = rig.reserved(&desc);
        let level = tiled.with_level(2);
        assert_eq!(tiled.claim(level), level, "the level is new");
        assert_eq!(tiled.claim(level), 0, "claimed once");
        // The list that claimed it was reset without being submitted.
        tiled.unclaim(level);
        assert_eq!(tiled.claim(level), level, "claimed again after it was given up");
        // The small levels the card packs together are claimed together.
        let small = tiled.with_level(u32::from(LEVELS) - 1);
        assert!(!rig.card || small.count_ones() > 1, "on the card a 1024 texture has several levels in one tile");
        assert_eq!(tiled.claim(1 << (u32::from(LEVELS) - 1)), 1 << (u32::from(LEVELS) - 1));
        tiled.unclaim(small);
        assert_eq!(tiled.claim(small), small);
    }

    /// On the software adapter unless `VICTORY_TILES_TEST_CARD=1`.
    #[test]
    #[ignore = "on the card: run it by name with --ignored --nocapture"]
    fn levels_on_demand_on_the_card() {
        let card = wombatvi_formats::switch::on("VICTORY_TILES_TEST_CARD");
        let Some(mut rig) = Rig::new(card, true) else {
            eprintln!("no adapter with tiled resources of tier 2, or no debug layer for a run on the card; skipped");
            return;
        };
        rig.check("the device made");
        levels_arrive(&mut rig, DXGI_FORMAT_BC7_UNORM);
        levels_arrive(&mut rig, DXGI_FORMAT_BC3_UNORM);
        a_card_copy_lands_after_the_give(&mut rig);
        a_reused_tile_reads_as_written(&mut rig);
        a_level_on_several_ranges(&mut rig);
        a_full_card_keeps_new_levels_waiting(&mut rig);
        a_claim_given_up_is_made_again(&mut rig);
        if the_view_starts_at_the_first_level_with_tiles(&mut rig).is_none() {
            eprintln!("the view test's shader or objects could not be made; that part was skipped");
        }
        rig.step = "the end";
        rig.check("every step done");
        eprintln!(
            "all steps passed {}",
            if rig.card { "ON THE CARD" } else { "on the software adapter; VICTORY_TILES_TEST_CARD=1 is the run on the card" }
        );
        let s: Vec<u64> = STATS.iter().map(|s| s.load(Ordering::Relaxed)).collect();
        eprintln!(
            "{} calls of UpdateTileMappings took {} microseconds in all ({} a call); the pool's heaps {} MB, {} given back",
            s[6],
            s[7],
            s[7] / s[6].max(1),
            s[3] >> 20,
            s[8]
        );
    }

    #[test]
    #[ignore = "requires a hardware D3D12 adapter with tiled resources tier 2"]
    fn native_mip_window_gpu_readback() {
        let mut rig = Rig::new(true, false).expect("hardware D3D12 tiled-resource fixture unavailable");
        the_view_starts_at_the_first_level_with_tiles(&mut rig)
            .expect("hardware mip fixture shader or pipeline unavailable");
        eprintln!("hardware resident mip and SRV swizzle matched all eight readback words");
    }

    const BLOCK_LOOK: &str = r#"
#define RS "DescriptorTable(SRV(t0)), UAV(u0), RootConstants(num32BitConstants = 4, b0)"
Texture2D<float4> texels : register(t0);
RWByteAddressBuffer words : register(u0);
cbuffer Level : register(b0) { uint level; uint side; uint base; uint signed_view; };
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void look(uint3 id : SV_DispatchThreadID) {
    if (id.x >= side || id.y >= side) return;
    float4 t = texels.Load(int3(id.xy, level));
    // UNORM: 0..1 as 0..255. SNORM: -1..1 as round(v * 127) + 128 (1..255),
    // so the sign and the -128 -> -1.0 clamp are seen.
    uint4 u = signed_view != 0 ? uint4(clamp(round(t * 127.0), -127.0, 127.0) + 128.0) : uint4(saturate(t) * 255.0 + 0.5);
    words.Store(base + (id.y * side + id.x) * 4, u.r | (u.g << 8) | (u.b << 16) | (u.a << 24));
}
"#;

    /// What a texel of a block format decodes to by the format's own
    /// definition, and whether every decoder must give it exactly
    /// (endpoints, constants) or the card rounds it (interpolants).
    /// Interpolants come with the per-channel endpoint range they must lie in.
    type Texel = fn(&[u8], usize, usize) -> ([u8; 4], Range);
    type Range = Option<([u8; 4], [u8; 4])>;

    /// Per-channel range of two endpoints, alpha fixed.
    fn between(a: [f32; 3], b: [f32; 3], alpha: u8) -> Range {
        let lo = [0, 1, 2].map(|i| a[i].min(b[i]) as u8);
        let hi = [0, 1, 2].map(|i| a[i].max(b[i]) as u8);
        Some(([lo[0], lo[1], lo[2], alpha], [hi[0], hi[1], hi[2], alpha]))
    }

    fn rgb565(v: u16) -> [f32; 3] {
        let (r, g, b) = ((v >> 11) & 31, (v >> 5) & 63, v & 31);
        [f32::from((r << 3 | r >> 2) as u8), f32::from((g << 2 | g >> 4) as u8), f32::from((b << 3 | b >> 2) as u8)]
    }

    fn bc1_texel(block: &[u8], x: usize, y: usize) -> ([u8; 4], Range) {
        let (v0, v1) = (u16::from_le_bytes([block[0], block[1]]), u16::from_le_bytes([block[2], block[3]]));
        let (a, b) = (rgb565(v0), rgb565(v1));
        let selector = (u32::from_le_bytes([block[4], block[5], block[6], block[7]]) >> (2 * (y * 4 + x))) & 3;
        let mix = |wa: f32, wb: f32, d: f32| [0, 1, 2].map(|i| ((a[i] * wa + b[i] * wb) / d).round() as u8);
        let (rgb, exact) = match (selector, v0 > v1) {
            (0, _) => (a.map(|v| v as u8), None),
            (1, _) => (b.map(|v| v as u8), None),
            (2, true) => (mix(2.0, 1.0, 3.0), between(a, b, 255)),
            (3, true) => (mix(1.0, 2.0, 3.0), between(a, b, 255)),
            (2, false) => (mix(1.0, 1.0, 2.0), between(a, b, 255)),
            _ => return ([0, 0, 0, 0], None),
        };
        ([rgb[0], rgb[1], rgb[2], 255], exact)
    }

    fn bc4_texel(block: &[u8], x: usize, y: usize) -> ([u8; 4], Range) {
        let (r0, r1) = (f32::from(block[0]), f32::from(block[1]));
        let bits = u64::from_le_bytes([block[2], block[3], block[4], block[5], block[6], block[7], 0, 0]);
        let s = ((bits >> (3 * (y * 4 + x))) & 7) as u8;
        let range = between([r0, 0.0, 0.0], [r1, 0.0, 0.0], 255);
        let (v, range) = match (s, block[0] > block[1]) {
            (0, _) => (r0, None),
            (1, _) => (r1, None),
            (s, true) => ((r0 * f32::from(8 - s) + r1 * f32::from(s - 1)) / 7.0, range),
            (6, false) => (0.0, None),
            (7, false) => (255.0, None),
            (s, false) => ((r0 * f32::from(6 - s) + r1 * f32::from(s - 1)) / 5.0, range),
        };
        ([v.round() as u8, 0, 0, 255], range)
    }

    /// BC7 mode 6 with every index 0: endpoint 0 with its p-bit, exactly.
    fn bc7_mode6_texel(block: &[u8], _: usize, _: usize) -> ([u8; 4], Range) {
        let v = u128::from_le_bytes(block.try_into().expect("16 bytes"));
        assert_eq!(v & 0x7f, 0x40, "a mode 6 block");
        let p0 = ((v >> 63) & 1) as u8;
        let end0 = |at: u32| (((v >> at) & 0x7f) as u8) << 1 | p0;
        ([end0(7), end0(21), end0(35), end0(49)], None)
    }

    /// TEXTURE.NUKE P0.7: BC7 two-subset partitions (D3D11.3 19.5.10), as
    /// 16-bit masks: bit i set puts texel i in subset 1.
    const BC7_P2: [u16; 64] = [
        0xCCCC, 0x8888, 0xEEEE, 0xECC8, 0xC880, 0xFEEC, 0xFEC8, 0xEC80, 0xC800, 0xFFEC, 0xFE80, 0xE800, 0xFFE8, 0xFF00, 0xFFF0, 0xF000,
        0xF710, 0x008E, 0x7100, 0x08CE, 0x008C, 0x7310, 0x3100, 0x8CCE, 0x088C, 0x3110, 0x6666, 0x366C, 0x17E8, 0x0FF0, 0x718E, 0x399C,
        0xAAAA, 0xF0F0, 0x5A5A, 0x33CC, 0x3C3C, 0x55AA, 0x9696, 0xA55A, 0x73CE, 0x13C8, 0x324C, 0x3BDC, 0x6996, 0xC33C, 0x9966, 0x0660,
        0x0272, 0x04E4, 0x4E40, 0x2720, 0xC936, 0x936C, 0x39C6, 0x639C, 0x9336, 0x9CC6, 0x817E, 0xE718, 0xCCF0, 0x0FCC, 0x7744, 0xEE22,
    ];
    /// Three-subset partitions: texel i's subset is digit i.
    const BC7_P3: [&str; 64] = [
        "0011001102212222", "0001001122112221", "0000200122112211", "0222002200110111",
        "0000000011221122", "0011001100220022", "0022002211111111", "0011001122112211",
        "0000000011112222", "0000111111112222", "0000111122222222", "0012001200120012",
        "0112011201120112", "0122012201220122", "0011011211221222", "0011200122002220",
        "0001001101121122", "0111001120012200", "0000112211221122", "0022002200221111",
        "0111011102220222", "0001000122212221", "0000001101220122", "0000110022102210",
        "0122012200110000", "0012001211222222", "0110122112210110", "0000011012211221",
        "0022110211020022", "0110011020022222", "0011012201220011", "0000200022112221",
        "0000000211221222", "0222002200120011", "0011001200220222", "0120012001200120",
        "0000111122220000", "0120120120120120", "0120201212010120", "0011220011220011",
        "0011112222000011", "0101010122222222", "0000000021212121", "0022112200221122",
        "0022001100220011", "0220122102201221", "0101222222220101", "0000212121212121",
        "0101010101012222", "0222011102220111", "0002111200021112", "0000211221122112",
        "0222011101110222", "0002111211120002", "0110011001102222", "0000000021122112",
        "0110011022222222", "0022001100110022", "0022112211220022", "0000000000002112",
        "0002000100020001", "0222122202221222", "0101222222222222", "0111201122012220",
    ];
    /// Anchor texels (`crates/experimental-memory/native/bc7_blocks.cpp`,
    /// the public tables): subset 1 of two; subsets 1 and 2 of three.
    const BC7_A2: [u8; 64] = [
        15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 2, 8, 2, 2, 8, 8, 15, 2, 8, 2, 2, 8, 8, 2, 2,
        15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6, 6, 2, 6, 8, 15, 15, 2, 2, 15, 15, 15, 15, 15, 2, 2, 15,
    ];
    const BC7_A3A: [u8; 64] = [
        3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3, 3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5, 15, 15,
        8, 15, 3, 5, 6, 10, 8, 15, 15, 3, 15, 5, 15, 15, 15, 15, 3, 15, 5, 5, 5, 8, 5, 10, 5, 10, 8, 13, 15, 12, 3, 3,
    ];
    const BC7_A3B: [u8; 64] = [
        15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8, 15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6, 10, 15, 15, 10, 8,
        15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8, 15, 3, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8,
    ];

    /// Which subset texel `i` of `partition` belongs to.
    fn bc7_subset(subsets: usize, partition: usize, i: usize) -> usize {
        match subsets {
            1 => 0,
            2 => usize::from(BC7_P2[partition] >> i & 1 == 1),
            _ => usize::from(BC7_P3[partition].as_bytes()[i] - b'0'),
        }
    }

    /// Whether texel `i` is an anchor (its index has one bit less).
    fn bc7_anchor(subsets: usize, partition: usize, i: usize) -> bool {
        i == 0
            || match subsets {
                2 => i == usize::from(BC7_A2[partition]),
                3 => i == usize::from(BC7_A3A[partition]) || i == usize::from(BC7_A3B[partition]),
                _ => false,
            }
    }

    /// TEXTURE.NUKE P0.7: every BC7 mode by the format definition (D3D11.3
    /// 19.5.10): mode from the lowest set bit (none: reserved, all 0);
    /// partition, rotation, index selection; colour then alpha endpoints;
    /// endpoint or shared p-bits; indices with anchors one bit shorter;
    /// endpoints widened by bit replication; interpolation
    /// ((64 - w) * e0 + w * e1 + 32) >> 6; channel rotation last. Exact:
    /// the definition fixes the integer arithmetic.
    fn bc7_texel(block: &[u8], x: usize, y: usize) -> ([u8; 4], Range) {
        // (subsets, partition bits, rotation bits, index selection bits,
        // colour bits, alpha bits, endpoint p-bits, shared p-bits, index
        // bits, second index bits)
        const MODES: [[u32; 10]; 8] = [
            [3, 4, 0, 0, 4, 0, 1, 0, 3, 0],
            [2, 6, 0, 0, 6, 0, 0, 1, 3, 0],
            [3, 6, 0, 0, 5, 0, 0, 0, 2, 0],
            [2, 6, 0, 0, 7, 0, 1, 0, 2, 0],
            [1, 0, 2, 1, 5, 6, 0, 0, 2, 3],
            [1, 0, 2, 0, 7, 8, 0, 0, 2, 2],
            [1, 0, 0, 0, 7, 7, 1, 0, 4, 0],
            [2, 6, 0, 0, 5, 5, 1, 0, 2, 0],
        ];
        const W2: [u32; 4] = [0, 21, 43, 64];
        const W3: [u32; 8] = [0, 9, 18, 27, 37, 46, 55, 64];
        const W4: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
        let v = u128::from_le_bytes(block.try_into().expect("16 bytes"));
        let mode = v.trailing_zeros() as usize;
        if mode >= 8 {
            return ([0, 0, 0, 0], None);
        }
        let [ns, pb, rb, isb, cb, ab, epb, spb, ib, ib2] = MODES[mode];
        let mut at = mode as u32 + 1;
        let mut take = |n: u32| -> u32 {
            let got = ((v >> at) & ((1u128 << n) - 1)) as u32;
            at += n;
            got
        };
        let partition = take(pb) as usize;
        let rotation = take(rb);
        let selection = take(isb);
        let ns = ns as usize;
        // endpoint[subset * 2 + k][channel]
        let mut e = [[0u32; 4]; 6];
        for c in 0..3 {
            for end in e.iter_mut().take(ns * 2) {
                end[c] = take(cb);
            }
        }
        for end in e.iter_mut().take(ns * 2) {
            end[3] = if ab > 0 { take(ab) } else { 255 };
        }
        let (mut cbits, mut abits) = (cb, ab);
        if epb > 0 || spb > 0 {
            let pbits: Vec<u32> = if epb > 0 { (0..ns * 2).map(|_| take(1)).collect() } else { (0..ns).flat_map(|_| { let p = take(1); [p, p] }).collect() };
            for (end, p) in e.iter_mut().zip(&pbits) {
                for c in 0..3 {
                    end[c] = end[c] << 1 | p;
                }
                if ab > 0 {
                    end[3] = end[3] << 1 | p;
                }
            }
            cbits += 1;
            if ab > 0 {
                abits += 1;
            }
        }
        let widen = |value: u32, bits: u32| (value << (8 - bits)) | (value >> (2 * bits - 8));
        for end in e.iter_mut().take(ns * 2) {
            for c in 0..3 {
                end[c] = widen(end[c], cbits);
            }
            if ab > 0 {
                end[3] = widen(end[3], abits);
            }
        }
        let texel = y * 4 + x;
        let mut index = [0u32; 2];
        for i in 0..16 {
            let n = ib - u32::from(bc7_anchor(ns, partition, i));
            let got = take(n);
            if i == texel {
                index[0] = got;
            }
        }
        if ib2 > 0 {
            for i in 0..16 {
                let n = ib2 - u32::from(i == 0);
                let got = take(n);
                if i == texel {
                    index[1] = got;
                }
            }
        }
        assert_eq!(at, 128, "BC7 mode {mode} uses all 128 bits");
        let weights = |bits: u32| -> &'static [u32] {
            match bits {
                2 => &W2,
                3 => &W3,
                _ => &W4,
            }
        };
        let subset = bc7_subset(ns, partition, texel);
        let (e0, e1) = (e[subset * 2], e[subset * 2 + 1]);
        // Colour and alpha indices (mode 4's selection swaps them).
        let ((ci, cbits_i), (ai, abits_i)) = match (ib2, selection) {
            (0, _) => ((index[0], ib), (index[0], ib)),
            (_, 0) => ((index[0], ib), (index[1], ib2)),
            _ => ((index[1], ib2), (index[0], ib)),
        };
        let mix = |a: u32, b: u32, w: u32| ((64 - w) * a + w * b + 32) >> 6;
        let cw = weights(cbits_i)[ci as usize];
        let aw = weights(abits_i)[ai as usize];
        let mut out = [mix(e0[0], e1[0], cw), mix(e0[1], e1[1], cw), mix(e0[2], e1[2], cw), mix(e0[3], e1[3], aw)];
        match rotation {
            1 => out.swap(0, 3),
            2 => out.swap(1, 3),
            3 => out.swap(2, 3),
            _ => {}
        }
        (out.map(|c| c as u8), None)
    }

    /// The partition and anchor tables agree: every anchor lies in its own
    /// subset (a check of the transcribed tables, before the card's).
    #[test]
    fn bc7_anchors_lie_in_their_subsets() {
        for p in 0..64 {
            assert_eq!(bc7_subset(2, p, usize::from(BC7_A2[p])), 1, "two subsets, partition {p}");
            assert_eq!(bc7_subset(3, p, usize::from(BC7_A3A[p])), 1, "three subsets, partition {p}, subset 1");
            assert_eq!(bc7_subset(3, p, usize::from(BC7_A3B[p])), 2, "three subsets, partition {p}, subset 2");
            assert_eq!(bc7_subset(2, p, 0), 0, "texel 0 is in subset 0");
            assert_eq!(bc7_subset(3, p, 0), 0, "texel 0 is in subset 0");
            assert!(BC7_P3[p].len() == 16 && BC7_P3[p].bytes().all(|b| (b'0'..=b'2').contains(&b)), "partition {p}");
        }
    }

    fn rgba8_texel(texel: &[u8], _: usize, _: usize) -> ([u8; 4], Range) {
        ([texel[0], texel[1], texel[2], texel[3]], None)
    }

    /// TEXTURE.NUKE P0.7: B, G, R, A in memory; read as R, G, B, A.
    fn bgra8_texel(texel: &[u8], _: usize, _: usize) -> ([u8; 4], Range) {
        ([texel[2], texel[1], texel[0], texel[3]], None)
    }

    /// An n-bit UNORM field read by the shader (`saturate(v) * 255 + 0.5`):
    /// exactly round(v * 255 / max) by the D3D conversion rule (never within
    /// 0.01 of a half for 4, 5 or 6 bits), or the field widened to 8 bits by
    /// repeating its bits, as the RTX 4070 does (seen: 5-bit 28 loads as 231,
    /// not 230). Either is accepted, nothing between or beyond; the span is
    /// `None` when both agree.
    fn unorm(v: u16, bits: u32) -> (u8, Option<(u8, u8)>) {
        let max = (1u32 << bits) - 1;
        let exact = ((u32::from(v) * 255 * 2 + max) / (2 * max)) as u8;
        let mut wide = 0u32;
        let mut have = 0;
        while have < 8 {
            wide = wide << bits | u32::from(v);
            have += bits;
        }
        let repeated = (wide >> (have - 8)) as u8;
        (exact, (exact != repeated).then(|| (exact.min(repeated), exact.max(repeated))))
    }

    /// Fields (value, bits) in R, G, B, A order; `None` alpha: 1.
    fn packed(fields: [(u16, u32); 3], alpha: Option<(u16, u32)>) -> ([u8; 4], Range) {
        let [r, g, b] = fields.map(|(v, bits)| unorm(v, bits));
        let a = alpha.map_or((255, None), |(v, bits)| unorm(v, bits));
        let want = [r.0, g.0, b.0, a.0];
        (want, ranges(want, [r.1, g.1, b.1, a.1]))
    }

    /// B5G6R5: blue bits 0-4, green 5-10, red 11-15; alpha 1.
    fn b5g6r5_texel(texel: &[u8], _: usize, _: usize) -> ([u8; 4], Range) {
        let v = u16::from_le_bytes([texel[0], texel[1]]);
        packed([(v >> 11, 5), ((v >> 5) & 63, 6), (v & 31, 5)], None)
    }

    /// B5G5R5A1: blue 0-4, green 5-9, red 10-14, alpha bit 15.
    fn b5g5r5a1_texel(texel: &[u8], _: usize, _: usize) -> ([u8; 4], Range) {
        let v = u16::from_le_bytes([texel[0], texel[1]]);
        packed([((v >> 10) & 31, 5), ((v >> 5) & 31, 5), (v & 31, 5)], Some((v >> 15, 1)))
    }

    /// B4G4R4A4: blue 0-3, green 4-7, red 8-11, alpha 12-15.
    fn b4g4r4a4_texel(texel: &[u8], _: usize, _: usize) -> ([u8; 4], Range) {
        let v = u16::from_le_bytes([texel[0], texel[1]]);
        packed([((v >> 8) & 15, 4), ((v >> 4) & 15, 4), (v & 15, 4)], Some((v >> 12, 4)))
    }

    /// One BC4-style channel (8 bytes): its value, and its endpoint range
    /// when it is an interpolant.
    fn bc4_channel(block: &[u8], x: usize, y: usize) -> (u8, Option<(u8, u8)>) {
        let (r0, r1) = (f32::from(block[0]), f32::from(block[1]));
        let bits = u64::from_le_bytes([block[2], block[3], block[4], block[5], block[6], block[7], 0, 0]);
        let s = ((bits >> (3 * (y * 4 + x))) & 7) as u8;
        let span = Some((block[0].min(block[1]), block[0].max(block[1])));
        match (s, block[0] > block[1]) {
            (0, _) => (block[0], None),
            (1, _) => (block[1], None),
            (s, true) => (((r0 * f32::from(8 - s) + r1 * f32::from(s - 1)) / 7.0).round() as u8, span),
            (6, false) => (0, None),
            (7, false) => (255, None),
            (s, false) => (((r0 * f32::from(6 - s) + r1 * f32::from(s - 1)) / 5.0).round() as u8, span),
        }
    }

    /// TEXTURE.NUKE P0.7, SNORM8 by the format definition (D3D11.3 3.2.3.3):
    /// the byte is two's complement; -128 and -127 both read as -1.0; v / 127
    /// otherwise. Encoded as the fixture's shader writes it: round(v * 127) +
    /// 128.
    fn snorm8(b: u8) -> u8 {
        (i16::from((b as i8).max(-127)) + 128) as u8
    }

    fn snorm_encoded(v: f32) -> u8 {
        (v.round() as i16 + 128) as u8
    }

    fn rgba8_snorm_texel(texel: &[u8], _: usize, _: usize) -> ([u8; 4], Range) {
        ([snorm8(texel[0]), snorm8(texel[1]), snorm8(texel[2]), snorm8(texel[3])], None)
    }

    /// A BC4 SNORM channel (D3D11.3 19.5.5): endpoints signed, -128 clamped
    /// to -127; eight values when red_0 > red_1 (signed), else six with -1.0
    /// and 1.0 as indices 6 and 7. When the raw endpoints are -127 and -128,
    /// the raw comparison says eight values and the clamped one six; index 7
    /// is then -1.0 or 1.0 by which the card compares, so it is allowed
    /// either (the only ambiguity; counted as a range).
    fn bc4_snorm_channel(block: &[u8], x: usize, y: usize) -> (u8, Option<(u8, u8)>) {
        let (raw0, raw1) = (block[0] as i8, block[1] as i8);
        let (e0, e1) = (f32::from(raw0.max(-127)), f32::from(raw1.max(-127)));
        let bits = u64::from_le_bytes([block[2], block[3], block[4], block[5], block[6], block[7], 0, 0]);
        let s = ((bits >> (3 * (y * 4 + x))) & 7) as u8;
        let span = Some((snorm_encoded(e0.min(e1)), snorm_encoded(e0.max(e1))));
        if raw0 == -127 && raw1 == -128 && s == 7 {
            return (snorm_encoded(-127.0), Some((snorm_encoded(-127.0), snorm_encoded(127.0))));
        }
        match (s, raw0 > raw1) {
            (0, _) => (snorm_encoded(e0), None),
            (1, _) => (snorm_encoded(e1), None),
            (s, true) => (snorm_encoded((e0 * f32::from(8 - s) + e1 * f32::from(s - 1)) / 7.0), span),
            (6, false) => (snorm_encoded(-127.0), None),
            (7, false) => (snorm_encoded(127.0), None),
            (s, false) => (snorm_encoded((e0 * f32::from(6 - s) + e1 * f32::from(s - 1)) / 5.0), span),
        }
    }

    /// BC4 SNORM: red; green and blue 0, alpha 1.
    fn bc4_snorm_texel(block: &[u8], x: usize, y: usize) -> ([u8; 4], Range) {
        let (r, span) = bc4_snorm_channel(block, x, y);
        let want = [r, 128, 128, 255];
        (want, ranges(want, [span, None, None, None]))
    }

    /// BC5 SNORM: two BC4 SNORM channels, red then green; blue 0, alpha 1.
    fn bc5_snorm_texel(block: &[u8], x: usize, y: usize) -> ([u8; 4], Range) {
        let (r, r_span) = bc4_snorm_channel(&block[..8], x, y);
        let (g, g_span) = bc4_snorm_channel(&block[8..], x, y);
        let want = [r, g, 128, 255];
        (want, ranges(want, [r_span, g_span, None, None]))
    }

    /// Per-channel ranges: an exact channel's range is its own value.
    fn ranges(want: [u8; 4], spans: [Option<(u8, u8)>; 4]) -> Range {
        if spans.iter().all(Option::is_none) {
            return None;
        }
        let lo = [0, 1, 2, 3].map(|c| spans[c].map_or(want[c], |s| s.0));
        let hi = [0, 1, 2, 3].map(|c| spans[c].map_or(want[c], |s| s.1));
        Some((lo, hi))
    }

    /// BC3: a BC4 alpha block, then a BC1 colour block always read with
    /// four colours (the BC2/BC3 rule, whatever the endpoints' order).
    fn bc3_texel(block: &[u8], x: usize, y: usize) -> ([u8; 4], Range) {
        let (alpha, alpha_span) = bc4_channel(&block[..8], x, y);
        let c = &block[8..];
        let (a, b) = (rgb565(u16::from_le_bytes([c[0], c[1]])), rgb565(u16::from_le_bytes([c[2], c[3]])));
        let selector = (u32::from_le_bytes([c[4], c[5], c[6], c[7]]) >> (2 * (y * 4 + x))) & 3;
        let mix = |wa: f32, wb: f32| [0, 1, 2].map(|i| ((a[i] * wa + b[i] * wb) / 3.0).round() as u8);
        let (rgb, interpolated) = match selector {
            0 => (a.map(|v| v as u8), false),
            1 => (b.map(|v| v as u8), false),
            2 => (mix(2.0, 1.0), true),
            _ => (mix(1.0, 2.0), true),
        };
        let span = |i: usize| interpolated.then(|| (a[i].min(b[i]) as u8, a[i].max(b[i]) as u8));
        let want = [rgb[0], rgb[1], rgb[2], alpha];
        (want, ranges(want, [span(0), span(1), span(2), alpha_span]))
    }

    /// BC5: two BC4 channels, red then green; blue 0, alpha 1.
    fn bc5_texel(block: &[u8], x: usize, y: usize) -> ([u8; 4], Range) {
        let (r, r_span) = bc4_channel(&block[..8], x, y);
        let (g, g_span) = bc4_channel(&block[8..], x, y);
        let want = [r, g, 0, 255];
        (want, ranges(want, [r_span, g_span, None, None]))
    }

    /// TEXTURE.NUKE P0.7: BC2: sixteen explicit 4-bit alphas (texel k at
    /// bits 4k, widened exactly: a * 17), then a BC1 colour block always
    /// read with four colours.
    fn bc2_texel(block: &[u8], x: usize, y: usize) -> ([u8; 4], Range) {
        let k = y * 4 + x;
        let alpha = (block[k / 2] >> (4 * (k % 2))) & 15;
        let c = &block[8..];
        let (a, b) = (rgb565(u16::from_le_bytes([c[0], c[1]])), rgb565(u16::from_le_bytes([c[2], c[3]])));
        let selector = (u32::from_le_bytes([c[4], c[5], c[6], c[7]]) >> (2 * k)) & 3;
        let mix = |wa: f32, wb: f32| [0, 1, 2].map(|i| ((a[i] * wa + b[i] * wb) / 3.0).round() as u8);
        let (rgb, interpolated) = match selector {
            0 => (a.map(|v| v as u8), false),
            1 => (b.map(|v| v as u8), false),
            2 => (mix(2.0, 1.0), true),
            _ => (mix(1.0, 2.0), true),
        };
        let span = |i: usize| interpolated.then(|| (a[i].min(b[i]) as u8, a[i].max(b[i]) as u8));
        let want = [rgb[0], rgb[1], rgb[2], alpha * 17];
        (want, ranges(want, [span(0), span(1), span(2), None]))
    }

    /// TEXTURE.NUKE P0.7: an sRGB-encoded RGBA8 texel as the shader loads
    /// it: colour channels decoded to linear (IEC 61966-2-1), quantized as
    /// the load shader does; D3D allows the decode a small tolerance, so
    /// one step either way is accepted. Alpha is linear and exact.
    fn rgba8_srgb_texel(texel: &[u8], _: usize, _: usize) -> ([u8; 4], Range) {
        let linear = |v: u8| {
            let c = f64::from(v) / 255.0;
            let l = if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
            (l * 255.0 + 0.5).floor() as u8
        };
        let want = [linear(texel[0]), linear(texel[1]), linear(texel[2]), texel[3]];
        let step = |v: u8| Some((v.saturating_sub(1), v.saturating_add(1)));
        (want, ranges(want, [step(want[0]), step(want[1]), step(want[2]), None]))
    }

    /// The first byte where the level's own bytes of each row in
    /// `rows` (at `pitch`) differ from the packed rows: `None` if none.
    fn first_wrong_byte(rows: &[u8], pitch: usize, packed: &[u8], row_bytes: usize) -> Option<(usize, u8, u8)> {
        packed.chunks_exact(row_bytes).enumerate().find_map(|(row, want)| {
            let got = &rows[row * pitch..][..row_bytes];
            got.iter().zip(want).position(|(g, w)| g != w).map(|i| (row * row_bytes + i, got[i], want[i]))
        })
    }

    struct BlockCase {
        name: &'static str,
        format: DXGI_FORMAT,
        element_bytes: u32,
        block: u32,
        texel: Texel,
        /// Each level's elements, packed row after row.
        levels: Vec<Vec<u8>>,
    }

    const CASE_SIDE: u32 = 64;
    const CASE_LEVELS: u32 = 4;

    fn xorshift(seed: &mut u32) -> u32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 17;
        *seed ^= *seed << 5;
        *seed
    }

    /// Elements across level `level` of the case's texture.
    fn across(case: &BlockCase, level: u32) -> usize {
        (CASE_SIDE >> level).max(1).div_ceil(case.block) as usize
    }

    /// The cases: BC1 and BC4 from the production serializer (native
    /// Fortran with `wombatvi-formats/native-bc7`), BC7 mode 6 and RGBA8
    /// from known bytes. Every level has its own values.
    fn block_cases() -> Vec<BlockCase> {
        let mut seed = 0x2f6b_91d3u32;
        let mut cases = Vec::new();
        for (name, bc, format) in [("BC1", 1u8, DXGI_FORMAT_BC1_UNORM), ("BC4", 4, DXGI_FORMAT_BC4_UNORM)] {
            let mut case = BlockCase { name, format, element_bytes: 8, block: 4, texel: if bc == 1 { bc1_texel } else { bc4_texel }, levels: Vec::new() };
            for level in 0..CASE_LEVELS {
                let n = across(&case, level).pow(2);
                let fields: Vec<([u8; 8], [u8; 32])> = (0..n)
                    .map(|_| {
                        let mut ep = [0u8; 8];
                        let masks: &[u32] = if bc == 1 { &[31, 63, 31, 31, 63, 31] } else { &[255, 255] };
                        for (e, &mask) in ep.iter_mut().zip(masks) {
                            *e = (xorshift(&mut seed) & mask) as u8;
                        }
                        let mut ix = [0u8; 32];
                        for i in &mut ix[..16] {
                            *i = (xorshift(&mut seed) & if bc == 1 { 3 } else { 7 }) as u8;
                        }
                        (ep, ix)
                    })
                    .collect();
                let mut packed = vec![0u8; n * 8];
                wombatvi_formats::bcpack::serialize_fixture_blocks(bc, &fields, &mut packed).expect("the production serializer");
                case.levels.push(packed);
            }
            cases.push(case);
        }
        let mut bc7 = BlockCase { name: "BC7 mode 6", format: DXGI_FORMAT_BC7_UNORM, element_bytes: 16, block: 4, texel: bc7_mode6_texel, levels: Vec::new() };
        let mut rgba8 = BlockCase { name: "RGBA8", format: DXGI_FORMAT_R8G8B8A8_UNORM, element_bytes: 4, block: 1, texel: rgba8_texel, levels: Vec::new() };
        for level in 0..CASE_LEVELS {
            let n = across(&bc7, level).pow(2);
            let mut packed = Vec::with_capacity(n * 16);
            for _ in 0..n {
                // Mode 6, eight 7-bit endpoints, p-bits; indices 0.
                let mut v: u128 = 0x40;
                for k in 0..8 {
                    v |= u128::from(xorshift(&mut seed) & 0x7f) << (7 + 7 * k);
                }
                v |= u128::from(xorshift(&mut seed) & 3) << 63;
                packed.extend_from_slice(&v.to_le_bytes());
            }
            bc7.levels.push(packed);
            let n = across(&rgba8, level).pow(2);
            rgba8.levels.push((0..n * 4).map(|_| xorshift(&mut seed) as u8).collect());
        }
        cases.push(bc7);
        cases.push(rgba8);
        // TEXTURE.NUKE P0.7: BC3 and BC5 from the production serializer
        // (BC3: colour endpoints ep[0..6], alpha ep[6..8], alpha indices
        // ix[0..16], colour ix[16..32]; BC5: red ep[0..2] ix[0..16], green
        // ep[2..4] ix[16..32]), decoded by the format definitions above.
        for (name, bc, format, texel) in [
            ("BC3", 3u8, DXGI_FORMAT_BC3_UNORM, bc3_texel as Texel),
            ("BC5", 5, DXGI_FORMAT_BC5_UNORM, bc5_texel as Texel),
        ] {
            let mut case = BlockCase { name, format, element_bytes: 16, block: 4, texel, levels: Vec::new() };
            for level in 0..CASE_LEVELS {
                let n = across(&case, level).pow(2);
                let fields: Vec<([u8; 8], [u8; 32])> = (0..n)
                    .map(|_| {
                        let masks: [u32; 8] = if bc == 3 { [31, 63, 31, 31, 63, 31, 255, 255] } else { [255, 255, 255, 255, 0, 0, 0, 0] };
                        let ep = masks.map(|mask| (xorshift(&mut seed) & mask) as u8);
                        let mut ix = [0u8; 32];
                        for (k, i) in ix.iter_mut().enumerate() {
                            *i = (xorshift(&mut seed) & if bc == 3 && k >= 16 { 3 } else { 7 }) as u8;
                        }
                        (ep, ix)
                    })
                    .collect();
                let mut packed = vec![0u8; n * 16];
                wombatvi_formats::bcpack::serialize_fixture_blocks(bc, &fields, &mut packed).expect("the production serializer");
                case.levels.push(packed);
            }
            cases.push(case);
        }
        // Uncompressed: every element random, every byte value.
        for (name, format, element_bytes, texel) in [
            ("BGRA8", DXGI_FORMAT_B8G8R8A8_UNORM, 4u32, bgra8_texel as Texel),
            ("B5G6R5", DXGI_FORMAT_B5G6R5_UNORM, 2, b5g6r5_texel as Texel),
            ("B5G5R5A1", DXGI_FORMAT_B5G5R5A1_UNORM, 2, b5g5r5a1_texel as Texel),
            ("B4G4R4A4", DXGI_FORMAT_B4G4R4A4_UNORM, 2, b4g4r4a4_texel as Texel),
            ("RGBA8 sRGB", DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, 4, rgba8_srgb_texel as Texel),
        ] {
            let mut case = BlockCase { name, format, element_bytes, block: 1, texel, levels: Vec::new() };
            for level in 0..CASE_LEVELS {
                let n = across(&case, level).pow(2) * element_bytes as usize;
                case.levels.push((0..n).map(|_| xorshift(&mut seed) as u8).collect());
            }
            cases.push(case);
        }
        // TEXTURE.NUKE P0.7: BC2, every byte random (explicit alpha, colour
        // in four-colour mode whatever the endpoints' order).
        let mut bc2 = BlockCase { name: "BC2", format: DXGI_FORMAT_BC2_UNORM, element_bytes: 16, block: 4, texel: bc2_texel, levels: Vec::new() };
        for level in 0..CASE_LEVELS {
            let n = across(&bc2, level).pow(2) * 16;
            bc2.levels.push((0..n).map(|_| xorshift(&mut seed) as u8).collect());
        }
        cases.push(bc2);
        // TEXTURE.NUKE P0.7: SNORM views. Every byte random; in the block
        // formats every 5th block's first endpoint and every 7th block's
        // second are -128 (0x80), and every 11th block has -127 and -128,
        // so the clamp and the signed mode choice are always met.
        let rgba8_snorm = BlockCase { name: "RGBA8 SNORM", format: DXGI_FORMAT_R8G8B8A8_SNORM, element_bytes: 4, block: 1, texel: rgba8_snorm_texel, levels: Vec::new() };
        let bc4_snorm = BlockCase { name: "BC4 SNORM", format: DXGI_FORMAT_BC4_SNORM, element_bytes: 8, block: 4, texel: bc4_snorm_texel, levels: Vec::new() };
        let bc5_snorm = BlockCase { name: "BC5 SNORM", format: DXGI_FORMAT_BC5_SNORM, element_bytes: 16, block: 4, texel: bc5_snorm_texel, levels: Vec::new() };
        // TEXTURE.NUKE P0.7: BC7, every mode. Block k is mode k % 9 (8: the
        // reserved mode, low byte 0); every other bit random.
        let mut bc7_all = BlockCase { name: "BC7 all modes", format: DXGI_FORMAT_BC7_UNORM, element_bytes: 16, block: 4, texel: bc7_texel, levels: Vec::new() };
        for level in 0..CASE_LEVELS {
            let n = across(&bc7_all, level).pow(2);
            let mut packed = Vec::with_capacity(n * 16);
            for k in 0..n {
                let mut v = (0..4).fold(0u128, |v, _| v << 32 | u128::from(xorshift(&mut seed)));
                let mode = k % 9;
                v &= !((1u128 << (mode.min(7) + 1)) - 1);
                if mode < 8 {
                    v |= 1 << mode;
                } else {
                    v &= !0xff;
                }
                packed.extend_from_slice(&v.to_le_bytes());
            }
            bc7_all.levels.push(packed);
        }
        cases.push(bc7_all);
        // Every partition on the card: blocks alternate mode 1 (two subsets)
        // and mode 2 (three), partition (k / 2) % 64, so each 64-block run
        // pair covers all 128 table rows.
        let mut bc7_parts = BlockCase { name: "BC7 every partition", format: DXGI_FORMAT_BC7_UNORM, element_bytes: 16, block: 4, texel: bc7_texel, levels: Vec::new() };
        for level in 0..CASE_LEVELS {
            let n = across(&bc7_parts, level).pow(2);
            let mut packed = Vec::with_capacity(n * 16);
            for k in 0..n {
                let mut v = (0..4).fold(0u128, |v, _| v << 32 | u128::from(xorshift(&mut seed)));
                let mode = 1 + k % 2;
                v &= !((1u128 << (mode + 1 + 6)) - 1);
                v |= 1 << mode | ((k / 2 % 64) as u128) << (mode + 1);
                packed.extend_from_slice(&v.to_le_bytes());
            }
            bc7_parts.levels.push(packed);
        }
        cases.push(bc7_parts);
        for mut case in [rgba8_snorm, bc4_snorm, bc5_snorm] {
            for level in 0..CASE_LEVELS {
                let elem = case.element_bytes as usize;
                let n = across(&case, level).pow(2);
                let mut bytes: Vec<u8> = (0..n * elem).map(|_| xorshift(&mut seed) as u8).collect();
                if case.block == 4 {
                    for (k, element) in bytes.chunks_mut(elem).enumerate() {
                        for half in element.chunks_mut(8) {
                            if k % 5 == 0 {
                                half[0] = 0x80;
                            }
                            if k % 7 == 0 {
                                half[1] = 0x80;
                            }
                            if k % 11 == 0 {
                                half[0] = 0x81;
                                half[1] = 0x80;
                            }
                        }
                    }
                }
                case.levels.push(bytes);
            }
            cases.push(case);
        }
        cases
    }

    /// TEXTURE.NUKE P0.2/P0.7 end to end, for each case's four-level
    /// 64x64 texture: tiled in a GFX10 layout (SW_64KB_S; the XOR modes have
    /// no address pattern here, and the layout's addresses are checked
    /// against addrlib by `texture_layout_check`), detiled at the card's
    /// pitches by the production paths (native plan with `hybrid-preload`,
    /// and the Rust walk), uploaded, read back whole, and every texel of
    /// every level loaded by a shader. Negative controls: one changed byte
    /// is found by the byte comparison, one changed texel by the texel one.
    #[test]
    #[ignore = "requires a hardware D3D12 adapter"]
    fn known_blocks_survive_tiling_upload_and_sampling() {
        use wombatvi_formats::texture::{Desc, Dimension, Layout, Swizzle};
        let mut rig = Rig::new(true, false).expect("hardware D3D12 fixture unavailable");
        rig.step = "TEXTURE.NUKE known blocks end to end";
        let cs = compile(BLOCK_LOOK, s!("look"), s!("cs_5_1")).expect("the load shader");
        let (root, pipeline): (ID3D12RootSignature, ID3D12PipelineState) = unsafe {
            // SAFETY: plain object creation from the compiled shader.
            let root: ID3D12RootSignature = rig.device.CreateRootSignature(0, &cs[..]).expect("the root signature");
            let pipeline = rig
                .device
                .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE {
                        pShaderBytecode: cs.as_ptr().cast(),
                        BytecodeLength: cs.len(),
                    },
                    ..Default::default()
                })
                .expect("the load pipeline");
            (root, pipeline)
        };
        let mut negative_done = false;
        let mut skipped = Vec::new();
        for case in block_cases() {
            // TEXTURE.NUKE P0.7: a format the adapter cannot load in a
            // shader is SKIPPED (reported), never passed.
            let mut support = D3D12_FEATURE_DATA_FORMAT_SUPPORT { Format: case.format, ..Default::default() };
            // SAFETY: the structure the feature names, with its own size.
            let queried = unsafe {
                rig.device.CheckFeatureSupport(
                    D3D12_FEATURE_FORMAT_SUPPORT,
                    (&raw mut support).cast(),
                    std::mem::size_of::<D3D12_FEATURE_DATA_FORMAT_SUPPORT>() as u32,
                )
            };
            let needed = D3D12_FORMAT_SUPPORT1_TEXTURE2D.0 | D3D12_FORMAT_SUPPORT1_SHADER_LOAD.0 | D3D12_FORMAT_SUPPORT1_MIP.0;
            if queried.is_err() || support.Support1.0 & needed != needed {
                eprintln!("{}: SKIPPED (the adapter does not report 2D, mip and shader-load support)", case.name);
                skipped.push(case.name);
                continue;
            }
            // S2: the title's tiled bytes.
            let layout = Layout::new(&Desc {
                dimension: Dimension::Tex2d,
                width: CASE_SIDE,
                height: CASE_SIDE,
                depth: 1,
                mips: CASE_LEVELS,
                element_bytes: case.element_bytes,
                block: case.block,
                samples: 1,
                swizzle: Swizzle::SW_64KB_S,
            })
            .expect("a GFX10 layout");
            let mut tiled = vec![0u8; layout.size as usize];
            for (level, packed) in case.levels.iter().enumerate() {
                let row = across(&case, level as u32) * case.element_bytes as usize;
                layout.tile(&mut tiled, level as u32, 0, packed, row, 0).expect("tiling the known elements");
            }
            // S3/S4: detiled into staging at the card's footprints.
            let desc = Rig::desc(case.format, CASE_SIDE, CASE_LEVELS as u16, false);
            let laid = rig.footprints(&desc);
            let mut staging = vec![0xa5u8; laid.total as usize];
            for level in 0..CASE_LEVELS as usize {
                let f = laid.footprints[level];
                let (pitch, rows) = (f.Footprint.RowPitch as usize, laid.rows[level] as usize);
                let row = across(&case, level as u32) * case.element_bytes as usize;
                // The last row of the last level is not padded to the pitch (as in production).
                let len = (pitch * rows).min(staging.len() - f.Offset as usize);
                let part = &mut staging[f.Offset as usize..][..len];
                layout.detile(&tiled, level as u32, 0, part, pitch, 0).expect("the Rust detile walk");
                if let Some((at, got, want)) = first_wrong_byte(part, pitch, &case.levels[level], row) {
                    panic!("{} level {level}: staged byte {at} is {got:#04x}, the known value {want:#04x}", case.name);
                }
                #[cfg(feature = "hybrid-preload")]
                {
                    // P0.8: the production plan (Fortran lists, field-keyed cache).
                    let engine = crate::texture::wtl::layout(&layout.desc).expect("the engine layout");
                    let plan = crate::texture::plans::cached(&engine, level as u32, 0, pitch).expect("a native detile plan");
                    let mut planned = vec![0x5au8; pitch * rows];
                    assert!(plan.execute(&tiled, &mut planned), "{} level {level}: the native plan ran", case.name);
                    if let Some((at, got, want)) = first_wrong_byte(&planned, pitch, &case.levels[level], row) {
                        panic!("{} level {level}: native plan byte {at} is {got:#04x}, the known value {want:#04x}", case.name);
                    }
                }
            }
            // S5/S6: upload, whole read-back, every texel loaded.
            let snorm = u32::from(matches!(case.format, DXGI_FORMAT_R8G8B8A8_SNORM | DXGI_FORMAT_BC4_SNORM | DXGI_FORMAT_BC5_SNORM));
            let heap = D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT,
                ..Default::default()
            };
            let upload = rig.buffer(D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_GENERIC_READ, laid.total);
            let back = rig.buffer(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST, laid.total);
            let bases: Vec<u32> = (0..CASE_LEVELS).scan(0u32, |at, level| {
                let here = *at;
                *at += ((CASE_SIDE >> level).pow(2)) * 4;
                Some(here)
            }).collect();
            let texel_bytes = u64::from(bases[CASE_LEVELS as usize - 1] + (CASE_SIDE >> (CASE_LEVELS - 1)).pow(2) * 4);
            let words = rig.buffer(D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, texel_bytes);
            let seen = rig.buffer(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST, texel_bytes);
            // SAFETY: plain object creation; the staging bytes fill the
            // mapped upload buffer; the view's heap outlives the run.
            let (texture, views) = unsafe {
                let mut texture: Option<ID3D12Resource> = None;
                rig.device
                    .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut texture)
                    .expect("the texture");
                let texture = texture.expect("the texture");
                let mut data = std::ptr::null_mut();
                upload.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut data)).unwrap();
                std::slice::from_raw_parts_mut(data.cast::<u8>(), staging.len()).copy_from_slice(&staging);
                upload.Unmap(0, None);
                let views: ID3D12DescriptorHeap = rig
                    .device
                    .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                        Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                        NumDescriptors: 1,
                        Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                        NodeMask: 0,
                    })
                    .expect("a view heap");
                rig.device.CreateShaderResourceView(&texture, None, views.GetCPUDescriptorHandleForHeapStart());
                (texture, views)
            };
            rig.check("the texture and its view made");
            rig.run(|list| {
                // SAFETY: an open list; every object outlives the run.
                unsafe {
                    for (level, f) in laid.footprints.iter().enumerate() {
                        list.CopyTextureRegion(&sub(&texture, level as u32), 0, 0, 0, &placed(&upload, *f), None);
                    }
                    list.ResourceBarrier(&[transition(&texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                    for (level, f) in laid.footprints.iter().enumerate() {
                        list.CopyTextureRegion(&placed(&back, *f), 0, 0, 0, &sub(&texture, level as u32), None);
                    }
                    list.ResourceBarrier(&[transition(&texture, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
                    list.SetDescriptorHeaps(&[Some(views.clone())]);
                    list.SetComputeRootSignature(&root);
                    list.SetPipelineState(&pipeline);
                    list.SetComputeRootDescriptorTable(0, views.GetGPUDescriptorHandleForHeapStart());
                    list.SetComputeRootUnorderedAccessView(1, words.GetGPUVirtualAddress());
                    for level in 0..CASE_LEVELS {
                        let side = CASE_SIDE >> level;
                        let constants = [level, side, bases[level as usize], snorm];
                        list.SetComputeRoot32BitConstants(2, 4, constants.as_ptr().cast(), 0);
                        list.Dispatch(side.div_ceil(8), side.div_ceil(8), 1);
                    }
                    list.ResourceBarrier(&[transition(&words, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                    list.CopyBufferRegion(&seen, 0, &words, 0, texel_bytes);
                }
            });
            // SAFETY: read-back buffers the finished list copied into.
            let (read, loaded) = unsafe {
                let mut data = std::ptr::null_mut();
                back.Map(0, Some(&D3D12_RANGE { Begin: 0, End: laid.total as usize }), Some(&mut data)).unwrap();
                let read = std::slice::from_raw_parts(data.cast::<u8>(), laid.total as usize).to_vec();
                back.Unmap(0, None);
                seen.Map(0, Some(&D3D12_RANGE { Begin: 0, End: texel_bytes as usize }), Some(&mut data)).unwrap();
                let loaded = std::slice::from_raw_parts(data.cast::<u8>(), texel_bytes as usize).to_vec();
                seen.Unmap(0, None);
                (read, loaded)
            };
            let (mut interpolated, mut worst) = (0usize, 0u8);
            for level in 0..CASE_LEVELS as usize {
                let f = laid.footprints[level];
                let pitch = f.Footprint.RowPitch as usize;
                let row = across(&case, level as u32) * case.element_bytes as usize;
                let part = &read[f.Offset as usize..];
                if let Some((at, got, want)) = first_wrong_byte(part, pitch, &case.levels[level], row) {
                    panic!("{} level {level}: read-back byte {at} is {got:#04x}, the known value {want:#04x}", case.name);
                }
                if !negative_done {
                    // Negative control: the same comparison finds one changed byte.
                    let mut wrong = part[..(pitch * laid.rows[level] as usize).min(part.len())].to_vec();
                    wrong[pitch + 3] ^= 0x10;
                    assert!(first_wrong_byte(&wrong, pitch, &case.levels[level], row).is_some(), "the byte comparison finds a changed byte");
                }
                let side = (CASE_SIDE >> level) as usize;
                let per = across(&case, level as u32);
                let elem = case.element_bytes as usize;
                let mut check = |x: usize, y: usize, got: [u8; 4], counted: bool| -> Result<(), String> {
                    let (bx, by) = (x / case.block as usize, y / case.block as usize);
                    let element = &case.levels[level][(by * per + bx) * elem..][..elem];
                    let (want, range) = (case.texel)(element, x % case.block as usize, y % case.block as usize);
                    let d = (0..4).map(|c| want[c].abs_diff(got[c])).max().unwrap_or(0);
                    if range.is_some() && counted {
                        interpolated += 1;
                        worst = worst.max(d);
                    }
                    // Endpoints and constants exactly; interpolants (whose
                    // precision D3D leaves to the card) between their
                    // endpoints, the deviation measured and reported.
                    let fits = match range {
                        None => d == 0,
                        Some((lo, hi)) => (0..4).all(|c| lo[c] <= got[c] && got[c] <= hi[c]),
                    };
                    // (Alpha is in the range: exact unless it is itself an
                    // interpolant, as BC3's can be.)
                    if !fits {
                        return Err(format!("{} level {level} texel ({x}, {y}): loaded {got:?}, the format gives {want:?} (element {element:02x?})", case.name));
                    }
                    Ok(())
                };
                for y in 0..side {
                    for x in 0..side {
                        let at = bases[level] as usize + (y * side + x) * 4;
                        let got: [u8; 4] = loaded[at..at + 4].try_into().unwrap();
                        if let Err(e) = check(x, y, got, true) {
                            panic!("{e}");
                        }
                    }
                }
                if !negative_done {
                    // Negative control: the same check refuses a changed texel.
                    let at = bases[level] as usize;
                    let mut got: [u8; 4] = loaded[at..at + 4].try_into().unwrap();
                    got[3] ^= 0x40;
                    assert!(check(0, 0, got, false).is_err(), "the texel check refuses a changed texel");
                    negative_done = true;
                }
            }
            eprintln!(
                "{}: {CASE_LEVELS} levels tiled, detiled{}, uploaded, read back byte-exact, every texel loaded (exact values exact; {interpolated} texels within their allowed range (BC interpolants, or 4-6-bit fields widened by repeating bits), at most {worst} from the exact UNORM value)",
                case.name,
                if cfg!(feature = "hybrid-preload") { " (native plan and Rust walk)" } else { " (Rust walk)" }
            );
        }
        assert!(negative_done);
        if !skipped.is_empty() {
            eprintln!("SKIPPED formats (not passed): {skipped:?}");
        }
    }

    const ARRAY_LOOK: &str = r#"
#define RS "DescriptorTable(SRV(t0)), UAV(u0), RootConstants(num32BitConstants = 5, b0)"
Texture2DArray<float4> texels : register(t0);
RWByteAddressBuffer words : register(u0);
cbuffer Part : register(b0) { uint level; uint slice; uint width; uint height; uint base; };
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void look(uint3 id : SV_DispatchThreadID) {
    if (id.x >= width || id.y >= height) return;
    uint4 u = uint4(saturate(texels.Load(int4(id.xy, slice, level))) * 255.0 + 0.5);
    words.Store(base + (id.y * width + id.x) * 4, u.r | (u.g << 8) | (u.b << 16) | (u.a << 24));
}
"#;

    /// TEXTURE.NUKE P0.7: odd and non-power-of-two sizes, partial blocks in
    /// small levels, padded rows and array slices, end to end: known
    /// elements tiled (SW_64KB_S) per slice and level, detiled at the card's
    /// own footprints (`GetCopyableFootprints`, every subresource), uploaded,
    /// read back byte-exact (padding stripped), and every texel of every
    /// slice and level loaded through a `Texture2DArray`. The tiled layout
    /// is the production engine's; its addresses are checked against addrlib
    /// elsewhere (`texture_layout_check`), not here.
    #[test]
    #[ignore = "requires a hardware D3D12 adapter"]
    fn odd_sizes_and_array_slices_survive_upload_and_sampling() {
        use wombatvi_formats::texture::{Desc, Dimension, Layout, Swizzle};
        struct Shape {
            name: &'static str,
            format: DXGI_FORMAT,
            element_bytes: u32,
            block: u32,
            texel: Texel,
            width: u32,
            height: u32,
            levels: u32,
            slices: u32,
        }
        let shapes = [
            Shape { name: "RGBA8 37x23", format: DXGI_FORMAT_R8G8B8A8_UNORM, element_bytes: 4, block: 1, texel: rgba8_texel, width: 37, height: 23, levels: 6, slices: 3 },
            Shape { name: "B5G5R5A1 13x7", format: DXGI_FORMAT_B5G5R5A1_UNORM, element_bytes: 2, block: 1, texel: b5g5r5a1_texel, width: 13, height: 7, levels: 4, slices: 2 },
            Shape { name: "BC1 44x12", format: DXGI_FORMAT_BC1_UNORM, element_bytes: 8, block: 4, texel: bc1_texel, width: 44, height: 12, levels: 3, slices: 3 },
            Shape { name: "BC7 mode 6 52x20", format: DXGI_FORMAT_BC7_UNORM, element_bytes: 16, block: 4, texel: bc7_mode6_texel, width: 52, height: 20, levels: 4, slices: 2 },
        ];
        let mut rig = Rig::new(true, false).expect("hardware D3D12 fixture unavailable");
        rig.step = "TEXTURE.NUKE odd sizes and array slices";
        let cs = compile(ARRAY_LOOK, s!("look"), s!("cs_5_1")).expect("the load shader");
        // SAFETY: plain object creation from the compiled shader.
        let (root, pipeline): (ID3D12RootSignature, ID3D12PipelineState) = unsafe {
            let root: ID3D12RootSignature = rig.device.CreateRootSignature(0, &cs[..]).expect("the root signature");
            let pipeline = rig
                .device
                .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr().cast(), BytecodeLength: cs.len() },
                    ..Default::default()
                })
                .expect("the load pipeline");
            (root, pipeline)
        };
        let mut seed = 0x6c07_e5a1u32;
        let mut negative_done = false;
        for shape in shapes {
            let w = |level: u32| (shape.width >> level).max(1);
            let h = |level: u32| (shape.height >> level).max(1);
            let across = |level: u32| w(level).div_ceil(shape.block) as usize;
            let down = |level: u32| h(level).div_ceil(shape.block) as usize;
            let elem = shape.element_bytes as usize;
            let parts = (shape.levels * shape.slices) as usize;
            // Known elements, subresource order (level fastest, as D3D12 counts).
            let known: Vec<Vec<u8>> = (0..parts as u32)
                .map(|i| {
                    let level = i % shape.levels;
                    let n = across(level) * down(level);
                    if shape.format == DXGI_FORMAT_BC1_UNORM {
                        let fields: Vec<([u8; 8], [u8; 32])> = (0..n)
                            .map(|_| {
                                let mut ep = [0u8; 8];
                                for (e, mask) in ep.iter_mut().zip([31u32, 63, 31, 31, 63, 31]) {
                                    *e = (xorshift(&mut seed) & mask) as u8;
                                }
                                let mut ix = [0u8; 32];
                                for i in &mut ix[..16] {
                                    *i = (xorshift(&mut seed) & 3) as u8;
                                }
                                (ep, ix)
                            })
                            .collect();
                        let mut packed = vec![0u8; n * 8];
                        wombatvi_formats::bcpack::serialize_fixture_blocks(1, &fields, &mut packed).expect("the production serializer");
                        packed
                    } else if shape.format == DXGI_FORMAT_BC7_UNORM {
                        (0..n)
                            .flat_map(|_| {
                                let mut v: u128 = 0x40;
                                for k in 0..8 {
                                    v |= u128::from(xorshift(&mut seed) & 0x7f) << (7 + 7 * k);
                                }
                                v |= u128::from(xorshift(&mut seed) & 3) << 63;
                                v.to_le_bytes()
                            })
                            .collect()
                    } else {
                        (0..n * elem).map(|_| xorshift(&mut seed) as u8).collect()
                    }
                })
                .collect();
            let layout = Layout::new(&Desc {
                dimension: Dimension::Tex2d,
                width: shape.width,
                height: shape.height,
                depth: shape.slices,
                mips: shape.levels,
                element_bytes: shape.element_bytes,
                block: shape.block,
                samples: 1,
                swizzle: Swizzle::SW_64KB_S,
            })
            .unwrap_or_else(|e| panic!("{}: no GFX10 layout ({e:?})", shape.name));
            let mut tiled = vec![0u8; layout.size as usize];
            for (i, packed) in known.iter().enumerate() {
                let (level, slice) = (i as u32 % shape.levels, i as u32 / shape.levels);
                layout.tile(&mut tiled, level, slice, packed, across(level) * elem, 0).expect("tiling the known elements");
            }
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(shape.width),
                Height: shape.height,
                DepthOrArraySize: shape.slices as u16,
                MipLevels: shape.levels as u16,
                Format: shape.format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            let mut footprints = vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); parts];
            let mut rows = vec![0u32; parts];
            let mut total = 0u64;
            // SAFETY: outputs for `parts` subresources.
            unsafe {
                rig.device.GetCopyableFootprints(&desc, 0, parts as u32, 0, Some(footprints.as_mut_ptr()), Some(rows.as_mut_ptr()), None, Some(&mut total));
            }
            let mut staging = vec![0xa5u8; total as usize];
            for i in 0..parts {
                let (level, slice) = (i as u32 % shape.levels, i as u32 / shape.levels);
                let (f, pitch) = (footprints[i], footprints[i].Footprint.RowPitch as usize);
                assert_eq!(rows[i] as usize, down(level), "{}: the card's rows of subresource {i}", shape.name);
                let len = (pitch * rows[i] as usize).min(staging.len() - f.Offset as usize);
                let part = &mut staging[f.Offset as usize..][..len];
                layout.detile(&tiled, level, slice, part, pitch, 0).expect("the Rust detile walk");
                if let Some((at, got, want)) = first_wrong_byte(part, pitch, &known[i], across(level) * elem) {
                    panic!("{} level {level} slice {slice}: staged byte {at} is {got:#04x}, the known value {want:#04x}", shape.name);
                }
                #[cfg(feature = "hybrid-preload")]
                {
                    // P0.8: the production plan (Fortran lists, field-keyed cache).
                    let engine = crate::texture::wtl::layout(&layout.desc).expect("the engine layout");
                    let plan = crate::texture::plans::cached(&engine, level, slice, pitch).expect("a native detile plan");
                    let mut planned = vec![0x5au8; pitch * rows[i] as usize];
                    assert!(plan.execute(&tiled, &mut planned), "{} level {level} slice {slice}: the native plan ran", shape.name);
                    if let Some((at, got, want)) = first_wrong_byte(&planned, pitch, &known[i], across(level) * elem) {
                        panic!("{} level {level} slice {slice}: native plan byte {at} is {got:#04x}, the known value {want:#04x}", shape.name);
                    }
                }
            }
            let bases: Vec<u32> = (0..parts as u32)
                .scan(0u32, |at, i| {
                    let here = *at;
                    *at += w(i % shape.levels) * h(i % shape.levels) * 4;
                    Some(here)
                })
                .collect();
            let texel_bytes = u64::from(bases[parts - 1] + w(shape.levels - 1) * h(shape.levels - 1) * 4);
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let upload = rig.buffer(D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_GENERIC_READ, total);
            let back = rig.buffer(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST, total);
            let words = rig.buffer(D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, texel_bytes);
            let seen = rig.buffer(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST, texel_bytes);
            // SAFETY: plain object creation; the staging bytes fill the
            // mapped upload buffer; the view's heap outlives the run.
            let (texture, views) = unsafe {
                let mut texture: Option<ID3D12Resource> = None;
                rig.device
                    .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut texture)
                    .expect("the texture");
                let texture = texture.expect("the texture");
                let mut data = std::ptr::null_mut();
                upload.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut data)).unwrap();
                std::slice::from_raw_parts_mut(data.cast::<u8>(), staging.len()).copy_from_slice(&staging);
                upload.Unmap(0, None);
                let views: ID3D12DescriptorHeap = rig
                    .device
                    .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                        Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                        NumDescriptors: 1,
                        Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                        NodeMask: 0,
                    })
                    .expect("a view heap");
                rig.device.CreateShaderResourceView(&texture, None, views.GetCPUDescriptorHandleForHeapStart());
                (texture, views)
            };
            rig.check("the array texture and its view made");
            rig.run(|list| {
                // SAFETY: an open list; every object outlives the run.
                unsafe {
                    for (i, f) in footprints.iter().enumerate() {
                        list.CopyTextureRegion(&sub(&texture, i as u32), 0, 0, 0, &placed(&upload, *f), None);
                    }
                    list.ResourceBarrier(&[transition(&texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                    for (i, f) in footprints.iter().enumerate() {
                        list.CopyTextureRegion(&placed(&back, *f), 0, 0, 0, &sub(&texture, i as u32), None);
                    }
                    list.ResourceBarrier(&[transition(&texture, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
                    list.SetDescriptorHeaps(&[Some(views.clone())]);
                    list.SetComputeRootSignature(&root);
                    list.SetPipelineState(&pipeline);
                    list.SetComputeRootDescriptorTable(0, views.GetGPUDescriptorHandleForHeapStart());
                    list.SetComputeRootUnorderedAccessView(1, words.GetGPUVirtualAddress());
                    for i in 0..parts as u32 {
                        let level = i % shape.levels;
                        let constants = [level, i / shape.levels, w(level), h(level), bases[i as usize]];
                        list.SetComputeRoot32BitConstants(2, 5, constants.as_ptr().cast(), 0);
                        list.Dispatch(w(level).div_ceil(8), h(level).div_ceil(8), 1);
                    }
                    list.ResourceBarrier(&[transition(&words, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                    list.CopyBufferRegion(&seen, 0, &words, 0, texel_bytes);
                }
            });
            // SAFETY: read-back buffers the finished list copied into.
            let (read, loaded) = unsafe {
                let mut data = std::ptr::null_mut();
                back.Map(0, Some(&D3D12_RANGE { Begin: 0, End: total as usize }), Some(&mut data)).unwrap();
                let read = std::slice::from_raw_parts(data.cast::<u8>(), total as usize).to_vec();
                back.Unmap(0, None);
                seen.Map(0, Some(&D3D12_RANGE { Begin: 0, End: texel_bytes as usize }), Some(&mut data)).unwrap();
                let loaded = std::slice::from_raw_parts(data.cast::<u8>(), texel_bytes as usize).to_vec();
                seen.Unmap(0, None);
                (read, loaded)
            };
            let mut ranged = 0usize;
            for i in 0..parts {
                let (level, slice) = (i as u32 % shape.levels, i as u32 / shape.levels);
                let pitch = footprints[i].Footprint.RowPitch as usize;
                let part = &read[footprints[i].Offset as usize..];
                if let Some((at, got, want)) = first_wrong_byte(part, pitch, &known[i], across(level) * elem) {
                    panic!("{} level {level} slice {slice}: read-back byte {at} is {got:#04x}, the known value {want:#04x}", shape.name);
                }
                let check = |x: usize, y: usize, got: [u8; 4]| -> Result<bool, String> {
                    let (bx, by) = (x / shape.block as usize, y / shape.block as usize);
                    let element = &known[i][(by * across(level) + bx) * elem..][..elem];
                    let (want, range) = (shape.texel)(element, x % shape.block as usize, y % shape.block as usize);
                    let fits = match range {
                        None => want == got,
                        Some((lo, hi)) => (0..4).all(|c| lo[c] <= got[c] && got[c] <= hi[c]),
                    };
                    if !fits {
                        return Err(format!("{} level {level} slice {slice} texel ({x}, {y}): loaded {got:?}, the format gives {want:?} (element {element:02x?})", shape.name));
                    }
                    Ok(range.is_some())
                };
                let side = w(level) as usize;
                for y in 0..h(level) as usize {
                    for x in 0..side {
                        let at = bases[i] as usize + (y * side + x) * 4;
                        let got: [u8; 4] = loaded[at..at + 4].try_into().unwrap();
                        ranged += usize::from(check(x, y, got).unwrap_or_else(|e| panic!("{e}")));
                    }
                }
                if !negative_done && slice == 1 {
                    // Negative control: a texel of slice 0 is not slice 1's.
                    let other = bases[level as usize] as usize;
                    let got: [u8; 4] = loaded[other..other + 4].try_into().unwrap();
                    assert!(check(0, 0, got).is_err(), "{}: slice 0's texel passes as slice 1's", shape.name);
                    negative_done = true;
                }
            }
            eprintln!(
                "{}: {} levels x {} slices tiled, detiled{}, uploaded at the card's footprints, read back byte-exact, every texel loaded ({ranged} within their allowed range)",
                shape.name,
                shape.levels,
                shape.slices,
                if cfg!(feature = "hybrid-preload") { " (native plan and Rust walk)" } else { " (Rust walk)" }
            );
        }
        assert!(negative_done);
    }

    /// Loads (2D, 3D) or point-samples at texel centres (cube) every texel
    /// of one plane: as 8-bit UNORM, or as the four half floats' bits.
    const FLOAT_LOOK: &str = r#"
#define RS "DescriptorTable(SRV(t0)), UAV(u0), RootConstants(num32BitConstants = 6, b0), StaticSampler(s0, filter = FILTER_MIN_MAG_MIP_POINT, addressU = TEXTURE_ADDRESS_CLAMP, addressV = TEXTURE_ADDRESS_CLAMP, addressW = TEXTURE_ADDRESS_CLAMP)"
#if KIND == 0
Texture2D<float4> texels : register(t0);
#elif KIND == 1
Texture3D<float4> texels : register(t0);
#else
TextureCube<float4> texels : register(t0);
#endif
SamplerState nearest : register(s0);
RWByteAddressBuffer words : register(u0);
cbuffer Plane : register(b0) { uint level; uint layer; uint width; uint height; uint base; uint halves; };
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void look(uint3 id : SV_DispatchThreadID) {
    if (id.x >= width || id.y >= height) return;
#if KIND == 0
    float4 c = texels.Load(int3(id.xy, level));
#elif KIND == 1
    float4 c = texels.Load(int4(id.xy, layer, level));
#else
    // The direction through the centre of texel (x, y) of face `layer`
    // (the D3D cube face selection, faces +X -X +Y -Y +Z -Z).
    float u = 2.0 * (id.x + 0.5) / width - 1.0;
    float v = 2.0 * (id.y + 0.5) / height - 1.0;
    float3 d = layer == 0 ? float3(1, -v, -u)
             : layer == 1 ? float3(-1, -v, u)
             : layer == 2 ? float3(u, 1, v)
             : layer == 3 ? float3(u, -1, -v)
             : layer == 4 ? float3(u, -v, 1)
             : float3(-u, -v, -1);
    float4 c = texels.SampleLevel(nearest, d, level);
#endif
    uint at = base + (id.y * width + id.x) * 8;
    if (halves != 0) {
        uint4 h = f32tof16(c);
        words.Store2(at, uint2(h.r | (h.g << 16), h.b | (h.a << 16)));
    } else {
        uint4 q = uint4(saturate(c) * 255.0 + 0.5);
        words.Store2(at, uint2(q.r | (q.g << 8) | (q.b << 16) | (q.a << 24), 0));
    }
}
"#;

    /// BC6H 4-bit index weights.
    const BC6H_WEIGHTS: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

    /// A random BC6H mode 11 block (one region, 10-bit endpoints, no
    /// transform): mode 0b00011 in bits 0-4, endpoint 0 (R, G, B) in bits
    /// 5-34, endpoint 1 in 35-64, a 3-bit anchor index then fifteen 4-bit.
    fn bc6h_mode11_block(seed: &mut u32) -> [u8; 16] {
        let mut v: u128 = 0x03;
        for k in 0..6 {
            v |= u128::from(xorshift(seed) & 0x3ff) << (5 + 10 * k);
        }
        let indices = (u128::from(xorshift(seed)) | u128::from(xorshift(seed)) << 32) & ((1u128 << 63) - 1);
        v |= indices << 65;
        v.to_le_bytes()
    }

    /// BC6H mode codes (modes 1-14), and their widths: modes 1 and 2 use two
    /// bits, the rest five. Codes 19, 23, 27 and 31 are reserved.
    const BC6H_CODE: [(u32, u32); 15] = [(0, 0), (0, 2), (1, 2), (2, 5), (6, 5), (10, 5), (14, 5), (18, 5), (22, 5), (26, 5), (30, 5), (3, 5), (7, 5), (11, 5), (15, 5)];
    /// Bits of endpoint 0, then of the other endpoints' R, G, B.
    const BC6H_BITS: [[u32; 4]; 15] = [
        [0; 4], [10, 5, 5, 5], [7, 6, 6, 6], [11, 5, 4, 4], [11, 4, 5, 4], [11, 4, 4, 5], [9, 5, 5, 5], [8, 6, 5, 5],
        [8, 5, 6, 5], [8, 5, 5, 6], [6, 6, 6, 6], [10, 10, 10, 10], [11, 9, 9, 9], [12, 8, 8, 8], [16, 4, 4, 4],
    ];
    /// The header after the mode bits (D3D11.3 19.5.9), as runs (channel,
    /// endpoint, first bit, length); channel 3 is the partition. Adapted
    /// from `wombatvi-formats` `bcpack.rs` `BC6_LAYOUT`, except that modes
    /// 13 and 14 read endpoint 0's high bits highest first, as the D3D
    /// definition stores them (the RTX 4070 refuses ascending order,
    /// 2026-12-10). `BC6_LAYOUT` keeps them ascending as a BCPack record
    /// convention: a round trip with the console encoder restores the
    /// original bytes either way, so this is not evidence against it.
    #[rustfmt::skip]
    const BC6H_RUNS: [&[(u8, u8, u8, u8)]; 15] = [
        &[],
        &[(1,2,4,1),(2,2,4,1),(2,3,4,1),(0,0,0,10),(1,0,0,10),(2,0,0,10),(0,1,0,5),(1,3,4,1),(1,2,0,4),(1,1,0,5),(2,3,0,1),(1,3,0,4),(2,1,0,5),(2,3,1,1),(2,2,0,4),(0,2,0,5),(2,3,2,1),(0,3,0,5),(2,3,3,1),(3,0,0,5)],
        &[(1,2,5,1),(1,3,4,1),(1,3,5,1),(0,0,0,7),(2,3,0,1),(2,3,1,1),(2,2,4,1),(1,0,0,7),(2,2,5,1),(2,3,2,1),(1,2,4,1),(2,0,0,7),(2,3,3,1),(2,3,5,1),(2,3,4,1),(0,1,0,6),(1,2,0,4),(1,1,0,6),(1,3,0,4),(2,1,0,6),(2,2,0,4),(0,2,0,6),(0,3,0,6),(3,0,0,5)],
        &[(0,0,0,10),(1,0,0,10),(2,0,0,10),(0,1,0,5),(0,0,10,1),(1,2,0,4),(1,1,0,4),(1,0,10,1),(2,3,0,1),(1,3,0,4),(2,1,0,4),(2,0,10,1),(2,3,1,1),(2,2,0,4),(0,2,0,5),(2,3,2,1),(0,3,0,5),(2,3,3,1),(3,0,0,5)],
        &[(0,0,0,10),(1,0,0,10),(2,0,0,10),(0,1,0,4),(0,0,10,1),(1,3,4,1),(1,2,0,4),(1,1,0,5),(1,0,10,1),(1,3,0,4),(2,1,0,4),(2,0,10,1),(2,3,1,1),(2,2,0,4),(0,2,0,4),(2,3,0,1),(2,3,2,1),(0,3,0,4),(1,2,4,1),(2,3,3,1),(3,0,0,5)],
        &[(0,0,0,10),(1,0,0,10),(2,0,0,10),(0,1,0,4),(0,0,10,1),(2,2,4,1),(1,2,0,4),(1,1,0,4),(1,0,10,1),(2,3,0,1),(1,3,0,4),(2,1,0,5),(2,0,10,1),(2,2,0,4),(0,2,0,4),(2,3,1,1),(2,3,2,1),(0,3,0,4),(2,3,4,1),(2,3,3,1),(3,0,0,5)],
        &[(0,0,0,9),(2,2,4,1),(1,0,0,9),(1,2,4,1),(2,0,0,9),(2,3,4,1),(0,1,0,5),(1,3,4,1),(1,2,0,4),(1,1,0,5),(2,3,0,1),(1,3,0,4),(2,1,0,5),(2,3,1,1),(2,2,0,4),(0,2,0,5),(2,3,2,1),(0,3,0,5),(2,3,3,1),(3,0,0,5)],
        &[(0,0,0,8),(1,3,4,1),(2,2,4,1),(1,0,0,8),(2,3,2,1),(1,2,4,1),(2,0,0,8),(2,3,3,1),(2,3,4,1),(0,1,0,6),(1,2,0,4),(1,1,0,5),(2,3,0,1),(1,3,0,4),(2,1,0,5),(2,3,1,1),(2,2,0,4),(0,2,0,6),(0,3,0,6),(3,0,0,5)],
        &[(0,0,0,8),(2,3,0,1),(2,2,4,1),(1,0,0,8),(1,2,5,1),(1,2,4,1),(2,0,0,8),(1,3,5,1),(2,3,4,1),(0,1,0,5),(1,3,4,1),(1,2,0,4),(1,1,0,6),(1,3,0,4),(2,1,0,5),(2,3,1,1),(2,2,0,4),(0,2,0,5),(2,3,2,1),(0,3,0,5),(2,3,3,1),(3,0,0,5)],
        &[(0,0,0,8),(2,3,1,1),(2,2,4,1),(1,0,0,8),(2,2,5,1),(1,2,4,1),(2,0,0,8),(2,3,5,1),(2,3,4,1),(0,1,0,5),(1,3,4,1),(1,2,0,4),(1,1,0,5),(2,3,0,1),(1,3,0,4),(2,1,0,6),(2,2,0,4),(0,2,0,5),(2,3,2,1),(0,3,0,5),(2,3,3,1),(3,0,0,5)],
        &[(0,0,0,6),(1,3,4,1),(2,3,0,1),(2,3,1,1),(2,2,4,1),(1,0,0,6),(1,2,5,1),(2,2,5,1),(2,3,2,1),(1,2,4,1),(2,0,0,6),(1,3,5,1),(2,3,3,1),(2,3,5,1),(2,3,4,1),(0,1,0,6),(1,2,0,4),(1,1,0,6),(1,3,0,4),(2,1,0,6),(2,2,0,4),(0,2,0,6),(0,3,0,6),(3,0,0,5)],
        &[(0,0,0,10),(1,0,0,10),(2,0,0,10),(0,1,0,10),(1,1,0,10),(2,1,0,10)],
        &[(0,0,0,10),(1,0,0,10),(2,0,0,10),(0,1,0,9),(0,0,10,1),(1,1,0,9),(1,0,10,1),(2,1,0,9),(2,0,10,1)],
        &[(0,0,0,10),(1,0,0,10),(2,0,0,10),(0,1,0,8),(0,0,10,2),(1,1,0,8),(1,0,10,2),(2,1,0,8),(2,0,10,2)],
        &[(0,0,0,10),(1,0,0,10),(2,0,0,10),(0,1,0,4),(0,0,10,6),(1,1,0,4),(1,0,10,6),(2,1,0,4),(2,0,10,6)],
    ];

    /// Whether D3D reads this run's bits highest first (endpoint 0's high
    /// bits in modes 13 and 14).
    fn bc6h_reversed(mode: usize, run: (u8, u8, u8, u8)) -> bool {
        mode >= 13 && run.1 == 0 && run.2 == 10 && run.3 > 1
    }

    /// The mode (1-14) of a BC6H block; 0 for a reserved code.
    fn bc6h_mode(v: u128) -> usize {
        if v & 2 == 0 {
            return 1 + (v & 1) as usize;
        }
        BC6H_CODE.iter().position(|&(code, width)| width == 5 && u128::from(code) == v & 0x1f).unwrap_or(0)
    }

    /// A random BC6H block of `mode` (1-14; 0: a reserved code), every
    /// other bit random.
    fn bc6h_block(seed: &mut u32, mode: usize) -> [u8; 16] {
        let mut v = (0..4).fold(0u128, |v, _| v << 32 | u128::from(xorshift(seed)));
        let (code, width) = if mode == 0 { (19 + 4 * (xorshift(seed) % 4), 5) } else { BC6H_CODE[mode] };
        v = v & !((1u128 << width) - 1) | u128::from(code);
        v.to_le_bytes()
    }

    /// Half-float bits in value order (for range checks of signed halves).
    fn half_order(h: u16) -> u32 {
        if h & 0x8000 != 0 { 0x8000 - u32::from(h & 0x7fff) } else { 0x8000 + u32::from(h) }
    }

    /// TEXTURE.NUKE P0.7: a texel of a BC6H block (UF16 or SF16), every mode,
    /// by the format's definition (D3D11.3 19.5.9): endpoints from the
    /// mode's layout; sign extension (signed format, or deltas); deltas
    /// added to endpoint 0 and wrapped to its width; unquantize;
    /// ((64 - w) * a + w * b + 32) >> 6; finish (UF16 times 31 / 64, SF16
    /// times 31 / 32 with the sign apart). Returns half-float bits (the
    /// definition's value, lowest, highest allowed), all exact (a zero's
    /// sign aside: value order puts -0 and +0 together). Reserved codes
    /// decode to 0 (alpha 1.0).
    fn bc6h_texel(block: &[u8], x: usize, y: usize, signed: bool) -> ([u16; 4], [u16; 4], [u16; 4]) {
        let v = u128::from_le_bytes(block.try_into().expect("16 bytes"));
        let mode = bc6h_mode(v);
        if mode == 0 {
            let zero = [0, 0, 0, 0x3c00];
            return (zero, zero, zero);
        }
        let mut at = BC6H_CODE[mode].1;
        let mut e = [[0i32; 3]; 4];
        let mut partition = 0usize;
        for &run in BC6H_RUNS[mode] {
            let (ch, ep, first, len) = (usize::from(run.0), usize::from(run.1), u32::from(run.2), u32::from(run.3));
            let mut got = ((v >> at) & ((1u128 << len) - 1)) as u32;
            if bc6h_reversed(mode, run) {
                got = got.reverse_bits() >> (32 - len);
            }
            at += len;
            if ch == 3 {
                partition = got as usize;
            } else {
                e[ep][ch] |= (got << first) as i32;
            }
        }
        let regions = if mode <= 10 { 2 } else { 1 };
        assert_eq!(at, if regions == 2 { 82 } else { 65 }, "BC6H mode {mode} header");
        let bits = BC6H_BITS[mode];
        let transformed = mode != 10 && mode != 11;
        let extend = |value: i32, n: u32| (value << (32 - n)) >> (32 - n);
        for (k, end) in e.iter_mut().enumerate().take(regions * 2) {
            for (c, value) in end.iter_mut().enumerate() {
                let n = if k == 0 { bits[0] } else { bits[c + 1] };
                if signed || (k > 0 && transformed) {
                    *value = extend(*value, n);
                }
            }
        }
        if transformed {
            for k in 1..regions * 2 {
                for c in 0..3 {
                    let sum = (e[0][c] + e[k][c]) & ((1 << bits[0]) - 1);
                    e[k][c] = if signed { extend(sum, bits[0]) } else { sum };
                }
            }
        }
        let unquantize = |c: i32| -> i32 {
            let n = bits[0] as i32;
            if !signed {
                if n >= 15 || c == 0 {
                    c
                } else if c == (1 << n) - 1 {
                    0xffff
                } else {
                    ((c << 16) + 0x8000) >> n
                }
            } else if n >= 16 {
                c
            } else {
                let magnitude = c.abs();
                let u = if magnitude == 0 {
                    0
                } else if magnitude >= (1 << (n - 1)) - 1 {
                    0x7fff
                } else {
                    ((magnitude << 15) + 0x4000) >> (n - 1)
                };
                if c < 0 { -u } else { u }
            }
        };
        let finish = |c: i32| -> u16 {
            if !signed {
                ((c * 31) >> 6) as u16
            } else if c < 0 {
                0x8000 | (((-c) * 31) >> 5) as u16
            } else {
                ((c * 31) >> 5) as u16
            }
        };
        let texel = y * 4 + x;
        let subset = if regions == 2 { bc7_subset(2, partition, texel) } else { 0 };
        let ib = if regions == 2 { 3 } else { 4 };
        let mut index = 0u32;
        for i in 0..16 {
            let anchor = i == 0 || (regions == 2 && i == usize::from(BC7_A2[partition]));
            let n = ib - u32::from(anchor);
            if i == texel {
                index = ((v >> at) & ((1u128 << n) - 1)) as u32;
            }
            at += n;
        }
        assert_eq!(at, 128, "BC6H mode {mode} indices");
        let w = if ib == 3 { [0, 9, 18, 27, 37, 46, 55, 64][index as usize] } else { BC6H_WEIGHTS[index as usize] as i32 };
        let (mut want, mut lo, mut hi) = ([0x3c00u16; 4], [0x3c00u16; 4], [0x3c00u16; 4]);
        for c in 0..3 {
            let (a, b) = (unquantize(e[subset * 2][c]), unquantize(e[subset * 2 + 1][c]));
            want[c] = finish(((64 - w) * a + w * b + 32) >> 6);
            // Exact: the RTX 4070 matched the definition for every texel
            // of every mode, UF16 and SF16 (2026-12-10).
            (lo[c], hi[c]) = (want[c], want[c]);
        }
        (want, lo, hi)
    }

    /// TEXTURE.NUKE P0.7: BC6H (UF16, mode 11), a cube (6 faces) and a 3D
    /// texture (odd sizes, every depth slice of every level), end to end:
    /// known elements tiled (SW_64KB_S, when the production layout engine
    /// supports the shape; otherwise staged linear and reported), detiled
    /// at the card's footprints, uploaded, read back byte-exact (padding
    /// stripped, every depth slice), and every texel loaded (2D, 3D) or
    /// point-sampled at its centre through a `TextureCube` view. BC6H
    /// comes back as half floats, compared by bits. Negative controls: a
    /// neighbouring face's or depth slice's texel is refused, and so is a
    /// BC6H texel with its alpha's bits changed.
    #[test]
    #[ignore = "requires a hardware D3D12 adapter"]
    fn bc6h_cube_and_volume_textures_survive_upload_and_sampling() {
        use wombatvi_formats::texture::{Desc, Dimension, Layout, Swizzle};
        #[derive(Clone, Copy, PartialEq)]
        enum Kind {
            Plain = 0,
            Volume = 1,
            Cube = 2,
        }
        struct Shape {
            name: &'static str,
            format: DXGI_FORMAT,
            kind: Kind,
            width: u32,
            height: u32,
            /// Depth (volume), else 1; a cube has 6 faces.
            depth: u32,
            levels: u32,
            element_bytes: u32,
            block: u32,
            halves: bool,
            /// BC6H blocks: 0 none, 1 mode 11 only, 2 every mode and a reserved code.
            bc6: u8,
        }
        let shapes = [
            Shape { name: "BC6H UF16 mode 11 40x24", format: DXGI_FORMAT_BC6H_UF16, kind: Kind::Plain, width: 40, height: 24, depth: 1, levels: 4, element_bytes: 16, block: 4, halves: true, bc6: 1 },
            Shape { name: "BC6H UF16 all modes 128x64", format: DXGI_FORMAT_BC6H_UF16, kind: Kind::Plain, width: 128, height: 64, depth: 1, levels: 4, element_bytes: 16, block: 4, halves: true, bc6: 2 },
            Shape { name: "BC6H SF16 all modes 128x64", format: DXGI_FORMAT_BC6H_SF16, kind: Kind::Plain, width: 128, height: 64, depth: 1, levels: 4, element_bytes: 16, block: 4, halves: true, bc6: 2 },
            Shape { name: "RGBA8 cube 16x16", format: DXGI_FORMAT_R8G8B8A8_UNORM, kind: Kind::Cube, width: 16, height: 16, depth: 1, levels: 3, element_bytes: 4, block: 1, halves: false, bc6: 0 },
            Shape { name: "BC1 cube 32x32", format: DXGI_FORMAT_BC1_UNORM, kind: Kind::Cube, width: 32, height: 32, depth: 1, levels: 3, element_bytes: 8, block: 4, halves: false, bc6: 0 },
            Shape { name: "RGBA8 volume 13x9x5", format: DXGI_FORMAT_R8G8B8A8_UNORM, kind: Kind::Volume, width: 13, height: 9, depth: 5, levels: 3, element_bytes: 4, block: 1, halves: false, bc6: 0 },
        ];
        let mut rig = Rig::new(true, false).expect("hardware D3D12 fixture unavailable");
        rig.step = "TEXTURE.NUKE BC6H, cube and volume textures";
        let mut seed = 0x1b6c_3e95u32;
        let (mut negative_planes, mut negative_bits) = (0usize, false);
        let mut skipped = Vec::new();
        for shape in shapes {
            let w = |level: u32| (shape.width >> level).max(1);
            let h = |level: u32| (shape.height >> level).max(1);
            let d = |level: u32| if shape.kind == Kind::Volume { (shape.depth >> level).max(1) } else { 1 };
            let across = |level: u32| w(level).div_ceil(shape.block) as usize;
            let down = |level: u32| h(level).div_ceil(shape.block) as usize;
            let elem = shape.element_bytes as usize;
            let layers = if shape.kind == Kind::Cube { 6 } else { 1 };
            let parts = (shape.levels * layers) as usize;
            // TEXTURE.NUKE P0.7: unsupported on the adapter = SKIPPED.
            let mut support = D3D12_FEATURE_DATA_FORMAT_SUPPORT { Format: shape.format, ..Default::default() };
            // SAFETY: the structure the feature names, with its own size.
            let queried = unsafe {
                rig.device.CheckFeatureSupport(
                    D3D12_FEATURE_FORMAT_SUPPORT,
                    (&raw mut support).cast(),
                    std::mem::size_of::<D3D12_FEATURE_DATA_FORMAT_SUPPORT>() as u32,
                )
            };
            let needed = D3D12_FORMAT_SUPPORT1_MIP.0
                | match shape.kind {
                    Kind::Plain => D3D12_FORMAT_SUPPORT1_TEXTURE2D.0 | D3D12_FORMAT_SUPPORT1_SHADER_LOAD.0,
                    Kind::Volume => D3D12_FORMAT_SUPPORT1_TEXTURE3D.0 | D3D12_FORMAT_SUPPORT1_SHADER_LOAD.0,
                    Kind::Cube => D3D12_FORMAT_SUPPORT1_TEXTURECUBE.0 | D3D12_FORMAT_SUPPORT1_SHADER_SAMPLE.0,
                };
            if queried.is_err() || support.Support1.0 & needed != needed {
                eprintln!("{}: SKIPPED (the adapter does not report the dimension, mip and shader support)", shape.name);
                skipped.push(shape.name);
                continue;
            }
            // Known elements per subresource (level fastest), volume
            // levels with all their depth slices, packed.
            let known: Vec<Vec<u8>> = (0..parts as u32)
                .map(|i| {
                    let level = i % shape.levels;
                    let n = across(level) * down(level) * d(level) as usize;
                    if shape.bc6 == 1 {
                        (0..n).flat_map(|_| bc6h_mode11_block(&mut seed)).collect()
                    } else if shape.bc6 == 2 {
                        (0..n).flat_map(|k| bc6h_block(&mut seed, k % 15)).collect()
                    } else {
                        (0..n * elem).map(|_| xorshift(&mut seed) as u8).collect()
                    }
                })
                .collect();
            let desc = D3D12_RESOURCE_DESC {
                Dimension: if shape.kind == Kind::Volume { D3D12_RESOURCE_DIMENSION_TEXTURE3D } else { D3D12_RESOURCE_DIMENSION_TEXTURE2D },
                Width: u64::from(shape.width),
                Height: shape.height,
                DepthOrArraySize: if shape.kind == Kind::Volume { shape.depth as u16 } else { layers as u16 },
                MipLevels: shape.levels as u16,
                Format: shape.format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            let mut footprints = vec![D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default(); parts];
            let mut rows = vec![0u32; parts];
            let mut total = 0u64;
            // SAFETY: outputs for `parts` subresources.
            unsafe {
                rig.device.GetCopyableFootprints(&desc, 0, parts as u32, 0, Some(footprints.as_mut_ptr()), Some(rows.as_mut_ptr()), None, Some(&mut total));
            }
            // S2 -> S3/S4: tiled by the production layout engine and detiled
            // at the card's pitches, when it supports the shape.
            let layout = Layout::new(&Desc {
                dimension: if shape.kind == Kind::Volume { Dimension::Tex3d } else { Dimension::Tex2d },
                width: shape.width,
                height: shape.height,
                depth: if shape.kind == Kind::Volume { shape.depth } else { layers },
                mips: shape.levels,
                element_bytes: shape.element_bytes,
                block: shape.block,
                samples: 1,
                swizzle: Swizzle::SW_64KB_S,
            });
            let mut tiled = layout.as_ref().ok().map(|l| vec![0u8; l.size as usize]);
            let mut tiling = String::from("tiled SW_64KB_S and detiled (Rust walk)");
            if let (Ok(l), Some(t)) = (&layout, tiled.as_mut()) {
                for (i, packed) in known.iter().enumerate() {
                    let (level, layer) = (i as u32 % shape.levels, i as u32 / shape.levels);
                    let row = across(level) * elem;
                    if let Err(e) = l.tile(t, level, layer, packed, row, row * down(level)) {
                        tiling = format!("staged linear: tiling SKIPPED, the layout engine refused level {level} ({e:?})");
                        break;
                    }
                }
            } else if let Err(e) = &layout {
                tiling = format!("staged linear: tiling SKIPPED, no layout ({e:?})");
            }
            let tiled_ok = tiling.starts_with("tiled");
            let mut staging = vec![0xa5u8; total as usize];
            for i in 0..parts {
                let level = i as u32 % shape.levels;
                let layer = i as u32 / shape.levels;
                let (f, pitch) = (footprints[i], footprints[i].Footprint.RowPitch as usize);
                assert_eq!(rows[i] as usize, down(level), "{}: the card's rows of subresource {i}", shape.name);
                assert_eq!(f.Footprint.Depth, d(level), "{}: the card's depth of subresource {i}", shape.name);
                let (row, slice_bytes, slice_pitch) = (across(level) * elem, across(level) * elem * down(level), pitch * down(level));
                let len = (slice_pitch * d(level) as usize).min(staging.len() - f.Offset as usize);
                let part = &mut staging[f.Offset as usize..][..len];
                match (&layout, &tiled) {
                    (Ok(l), Some(t)) if tiled_ok => l.detile(t, level, layer, part, pitch, slice_pitch).expect("the Rust detile walk"),
                    _ => {
                        for z in 0..d(level) as usize {
                            for r in 0..down(level) {
                                part[z * slice_pitch + r * pitch..][..row].copy_from_slice(&known[i][z * slice_bytes + r * row..][..row]);
                            }
                        }
                    }
                }
                for z in 0..d(level) as usize {
                    if let Some((at, got, want)) = first_wrong_byte(&part[z * slice_pitch..], pitch, &known[i][z * slice_bytes..][..slice_bytes], row) {
                        panic!("{} level {level} layer {layer} depth {z}: staged byte {at} is {got:#04x}, the known value {want:#04x}", shape.name);
                    }
                }
            }
            // The planes the shader writes: (subresource, level, layer or
            // depth slice, base byte), 8 bytes a texel.
            let mut planes = Vec::new();
            let mut texel_bytes = 0u32;
            for i in 0..parts {
                let level = i as u32 % shape.levels;
                for z in 0..d(level) {
                    let layer = if shape.kind == Kind::Volume { z } else { i as u32 / shape.levels };
                    planes.push((i, level, layer, texel_bytes));
                    texel_bytes += w(level) * h(level) * 8;
                }
            }
            let source = format!("#define KIND {}\n{FLOAT_LOOK}", shape.kind as u32);
            let cs = compile(&source, s!("look"), s!("cs_5_1")).expect("the load shader");
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let upload = rig.buffer(D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_GENERIC_READ, total);
            let back = rig.buffer(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST, total);
            let words = rig.buffer(D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, u64::from(texel_bytes));
            let seen = rig.buffer(D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST, u64::from(texel_bytes));
            // SAFETY: plain object creation from the compiled shader; the
            // staging bytes fill the mapped upload buffer; the view's heap
            // outlives the run.
            let (root, pipeline, texture, views) = unsafe {
                let root: ID3D12RootSignature = rig.device.CreateRootSignature(0, &cs[..]).expect("the root signature");
                let pipeline: ID3D12PipelineState = rig
                    .device
                    .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                        pRootSignature: std::mem::transmute_copy(&root),
                        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: cs.as_ptr().cast(), BytecodeLength: cs.len() },
                        ..Default::default()
                    })
                    .expect("the load pipeline");
                let mut texture: Option<ID3D12Resource> = None;
                rig.device
                    .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut texture)
                    .expect("the texture");
                let texture = texture.expect("the texture");
                let mut data = std::ptr::null_mut();
                upload.Map(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }), Some(&mut data)).unwrap();
                std::slice::from_raw_parts_mut(data.cast::<u8>(), staging.len()).copy_from_slice(&staging);
                upload.Unmap(0, None);
                let views: ID3D12DescriptorHeap = rig
                    .device
                    .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                        Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                        NumDescriptors: 1,
                        Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                        NodeMask: 0,
                    })
                    .expect("a view heap");
                if shape.kind == Kind::Cube {
                    let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
                        Format: shape.format,
                        ViewDimension: D3D12_SRV_DIMENSION_TEXTURECUBE,
                        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                            TextureCube: D3D12_TEXCUBE_SRV { MostDetailedMip: 0, MipLevels: shape.levels, ResourceMinLODClamp: 0.0 },
                        },
                    };
                    rig.device.CreateShaderResourceView(&texture, Some(&view), views.GetCPUDescriptorHandleForHeapStart());
                } else {
                    rig.device.CreateShaderResourceView(&texture, None, views.GetCPUDescriptorHandleForHeapStart());
                }
                (root, pipeline, texture, views)
            };
            rig.check("the texture and its view made");
            rig.run(|list| {
                // SAFETY: an open list; every object outlives the run.
                unsafe {
                    for (i, f) in footprints.iter().enumerate() {
                        list.CopyTextureRegion(&sub(&texture, i as u32), 0, 0, 0, &placed(&upload, *f), None);
                    }
                    list.ResourceBarrier(&[transition(&texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                    for (i, f) in footprints.iter().enumerate() {
                        list.CopyTextureRegion(&placed(&back, *f), 0, 0, 0, &sub(&texture, i as u32), None);
                    }
                    list.ResourceBarrier(&[transition(&texture, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
                    list.SetDescriptorHeaps(&[Some(views.clone())]);
                    list.SetComputeRootSignature(&root);
                    list.SetPipelineState(&pipeline);
                    list.SetComputeRootDescriptorTable(0, views.GetGPUDescriptorHandleForHeapStart());
                    list.SetComputeRootUnorderedAccessView(1, words.GetGPUVirtualAddress());
                    for &(_, level, layer, base) in &planes {
                        let constants = [level, layer, w(level), h(level), base, u32::from(shape.halves)];
                        list.SetComputeRoot32BitConstants(2, 6, constants.as_ptr().cast(), 0);
                        list.Dispatch(w(level).div_ceil(8), h(level).div_ceil(8), 1);
                    }
                    list.ResourceBarrier(&[transition(&words, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                    list.CopyBufferRegion(&seen, 0, &words, 0, u64::from(texel_bytes));
                }
            });
            // SAFETY: read-back buffers the finished list copied into.
            let (read, loaded) = unsafe {
                let mut data = std::ptr::null_mut();
                back.Map(0, Some(&D3D12_RANGE { Begin: 0, End: total as usize }), Some(&mut data)).unwrap();
                let read = std::slice::from_raw_parts(data.cast::<u8>(), total as usize).to_vec();
                back.Unmap(0, None);
                seen.Map(0, Some(&D3D12_RANGE { Begin: 0, End: texel_bytes as usize }), Some(&mut data)).unwrap();
                let loaded = std::slice::from_raw_parts(data.cast::<u8>(), texel_bytes as usize).to_vec();
                seen.Unmap(0, None);
                (read, loaded)
            };
            // S5: every subresource and depth slice read back byte-exact.
            for i in 0..parts {
                let level = i as u32 % shape.levels;
                let pitch = footprints[i].Footprint.RowPitch as usize;
                let (row, slice_bytes, slice_pitch) = (across(level) * elem, across(level) * elem * down(level), pitch * down(level));
                for z in 0..d(level) as usize {
                    let part = &read[footprints[i].Offset as usize + z * slice_pitch..];
                    if let Some((at, got, want)) = first_wrong_byte(part, pitch, &known[i][z * slice_bytes..][..slice_bytes], row) {
                        panic!("{} subresource {i} depth {z}: read-back byte {at} is {got:#04x}, the known value {want:#04x}", shape.name);
                    }
                }
            }
            // S6: every texel, by the format's definition.
            let expect = |i: usize, z: usize, level: u32, x: usize, y: usize| -> ([u16; 4], [u16; 4], [u16; 4]) {
                let (bx, by) = (x / shape.block as usize, y / shape.block as usize);
                let at = (z * across(level) * down(level) + by * across(level) + bx) * elem;
                let element = &known[i][at..][..elem];
                let (bxi, byi) = (x % shape.block as usize, y % shape.block as usize);
                if shape.halves {
                    return bc6h_texel(element, bxi, byi, shape.format == DXGI_FORMAT_BC6H_SF16);
                }
                let (want, range) = if shape.format == DXGI_FORMAT_BC1_UNORM { bc1_texel(element, bxi, byi) } else { rgba8_texel(element, bxi, byi) };
                let (lo, hi) = range.unwrap_or((want, want));
                (want.map(u16::from), lo.map(u16::from), hi.map(u16::from))
            };
            let texel = |base: u32, level: u32, x: usize, y: usize| -> [u16; 4] {
                let at = base as usize + (y * w(level) as usize + x) * 8;
                let (a, b) = (u32::from_le_bytes(loaded[at..at + 4].try_into().unwrap()), u32::from_le_bytes(loaded[at + 4..at + 8].try_into().unwrap()));
                if shape.halves {
                    [a as u16, (a >> 16) as u16, b as u16, (b >> 16) as u16]
                } else {
                    a.to_le_bytes().map(u16::from)
                }
            };
            let order = |h: u16| if shape.halves { half_order(h) } else { u32::from(h) };
            let fits = |got: [u16; 4], lo: [u16; 4], hi: [u16; 4]| (0..4).all(|c| order(lo[c]) <= order(got[c]) && order(got[c]) <= order(hi[c]));
            let (mut ranged, mut off_formula) = (0usize, 0usize);
            for &(i, level, layer, base) in &planes {
                let z = if shape.kind == Kind::Volume { layer as usize } else { 0 };
                for y in 0..h(level) as usize {
                    for x in 0..w(level) as usize {
                        let got = texel(base, level, x, y);
                        let (want, lo, hi) = expect(i, z, level, x, y);
                        if !fits(got, lo, hi) {
                            panic!("{} level {level} layer {layer} texel ({x}, {y}): loaded {got:04x?}, the format gives {want:04x?} (allowed {lo:04x?}..={hi:04x?})", shape.name);
                        }
                        ranged += usize::from(lo != hi);
                        off_formula += usize::from(lo != hi && got != want);
                    }
                }
                // Negative control: face or depth slice 0's texel (0, 0) of
                // the same level is refused as layer 1's (a shader reading
                // the wrong plane would be caught).
                if layer == 1 && shape.kind != Kind::Plain {
                    let other = planes.iter().find(|q| q.1 == level && q.2 == 0).expect("layer 0 of the level");
                    let (_, lo, hi) = expect(i, z, level, 0, 0);
                    if !fits(texel(other.3, level, 0, 0), lo, hi) {
                        negative_planes += 1;
                    }
                }
            }
            if shape.halves {
                // Negative control: alpha (1.0, exact) with one bit changed.
                let (_, lo, hi) = expect(0, 0, 0, 0, 0);
                let mut got = texel(planes[0].3, 0, 0, 0);
                got[3] ^= 0x0001;
                assert!(!fits(got, lo, hi), "a BC6H texel with a changed bit passes");
                negative_bits = true;
            }
            eprintln!(
                "{}: {} levels x {} layers ({tiling}), uploaded at the card's footprints, read back byte-exact (every depth slice), every texel {} ({ranged} within their allowed range, {off_formula} of those not equal to the definition's exact value)",
                shape.name,
                shape.levels,
                if shape.kind == Kind::Volume { shape.depth } else { layers },
                if shape.kind == Kind::Cube { "point-sampled at its centre through a cube view" } else { "loaded" }
            );
        }
        assert!(negative_planes > 0, "no neighbouring-plane negative control refused a wrong plane");
        assert!(negative_bits || skipped.contains(&"BC6H UF16 mode 11 40x24"), "the BC6H negative control did not run");
        if !skipped.is_empty() {
            eprintln!("SKIPPED formats (not passed): {skipped:?}");
        }
    }

    #[test]
    fn floor_saturates_instead_of_wrapping() {
        assert_eq!(parse_floor(None), 1 << 20);
        assert_eq!(parse_floor(Some("0")), 64 << 10);
        assert_eq!(parse_floor(Some("2048")), 2048 << 10);
        assert_eq!(parse_floor(Some(&(1u64 << 54).to_string())), u64::MAX);
        assert_eq!(parse_floor(Some(&u64::MAX.to_string())), u64::MAX);
    }

    #[test]
    fn show_from_clamps_2d_and_2d_array_and_adjusts_min_lod() {
        let mut srv2d = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: 5768,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 12,
                    PlaneSlice: 0,
                    ResourceMinLODClamp: 3.5,
                },
            },
        };
        show_from(&mut srv2d, 3, 11);
        // SAFETY: `ViewDimension` is `TEXTURE2D`.
        let v2d = unsafe { srv2d.Anonymous.Texture2D };
        assert_eq!(v2d.MostDetailedMip, 3);
        // Clamped to remaining levels (11 - 3 = 8), not 12 - 3 = 9.
        assert_eq!(v2d.MipLevels, 8);
        assert_eq!(v2d.ResourceMinLODClamp, 0.5);

        let mut srv_arr = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2DARRAY,
            Shader4ComponentMapping: 5768,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2DArray: D3D12_TEX2D_ARRAY_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 6,
                    FirstArraySlice: 0,
                    ArraySize: 1,
                    PlaneSlice: 0,
                    ResourceMinLODClamp: 1.5,
                },
            },
        };
        show_from(&mut srv_arr, 2, 11);
        // SAFETY: `ViewDimension` is `TEXTURE2DARRAY`.
        let varr = unsafe { srv_arr.Anonymous.Texture2DArray };
        assert_eq!(varr.MostDetailedMip, 2);
        assert_eq!(varr.MipLevels, 4);
        assert_eq!(varr.ResourceMinLODClamp, 0.0);
    }

    #[test]
    fn native_mip_window_matches_reference() {
        for levels in [0, 1, 4, 16, u32::MAX] {
            for first in [0u32, 1, 3, 15, 16, u32::MAX - 1, u32::MAX] {
                for most in [0, 1, 3, 16, u32::MAX] {
                    for count in [0u32, 1, 4, 16, u32::MAX] {
                        for lod in [-0.0f32, 0.0, -1.0, 0.25, 5.75, f32::INFINITY, f32::NAN] {
                            let expected = if first < levels && first > most {
                                let skip = first - most;
                                let count = if count == u32::MAX {
                                    count
                                } else {
                                    count.saturating_sub(skip).clamp(1, levels - first)
                                };
                                let lod = if lod > 0.0 {
                                    (lod - skip as f32).max(0.0)
                                } else {
                                    lod
                                };
                                (first, count, lod.to_bits())
                            } else {
                                (most, count, lod.to_bits())
                            };
                            let (mut start, mut mips, mut clamp) = (most, count, lod);
                            // SAFETY: all three pointers are to distinct mutable locals.
                            unsafe {
                                wombatvi_srv_mip_window_v1(first, levels, &mut start, &mut mips, &mut clamp)
                            };
                            assert_eq!((start, mips, clamp.to_bits()), expected);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn card_wrote_failure_does_not_poison_card_mask() {
        let Some(host) = host() else {
            return;
        };
        // A dummy live resource (never mapped because `take()` rejects `HEAP_TILES + 1`).
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        let desc = Rig::desc(DXGI_FORMAT_R8G8B8A8_UNORM, 64, 2, false);
        let mut tex: Option<ID3D12Resource> = None;
        // SAFETY: plain texture creation on the host device.
        unsafe {
            host.device
                .CreateCommittedResource(
                    &heap,
                    D3D12_HEAP_FLAG_NONE,
                    &desc,
                    D3D12_RESOURCE_STATE_COMMON,
                    None,
                    &mut tex,
                )
                .unwrap();
        }
        let tex = tex.unwrap();
        STATS[0].fetch_add(1, Ordering::Relaxed);
        STATS[1].fetch_add(TILE, Ordering::Relaxed);
        let mut tiled = Tiled {
            // Level 0 demands > HEAP_TILES so `take()` fails deterministically.
            standard: vec![HEAP_TILES + 1, 1],
            packed: 0,
            levels: 2,
            full: TILE,
            given: Mutex::new(Given {
                levels: vec![false, false],
                packed: false,
                runs: Vec::new(),
            }),
            shown: AtomicU32::new(u32::MAX),
            held: AtomicU32::new(0),
            card: AtomicU32::new(0),
            claimed: AtomicU32::new(0),
        };
        assert_eq!(tiled.claim(1 << 0), 1 << 0);
        let changed = tiled.card_wrote_on(host.queue(), &host.device, &tex, 1 << 0);
        assert!(!changed);
        assert_eq!(tiled.card.load(Ordering::Relaxed), 0, "failed tile allocation must not poison `card`");
        assert_eq!(tiled.first_shown(), None);
        assert_eq!(tiled.claim(1 << 0), 1 << 0, "failed level must be unclaimed");
        // Even if level 0 later becomes allocatable, an upload with `room == false`
        // that does not hold level 0 must not treat level 0 as card-owned.
        tiled.standard[0] = 1;
        let (changed, waiting) = tiled.uploaded_on(host.queue(), &host.device, &tex, 1 << 1, false);
        assert!(!changed && waiting);
        assert!(!tiled.has_tiles(0));
        assert_eq!(tiled.given_bytes(), 0);
    }
}
