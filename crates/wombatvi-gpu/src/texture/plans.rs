// SPDX-License-Identifier: AGPL-3.0-only (original WOMBATVI code)
//! TEXTURE.NUKE P0.8: the opt-in hybrid detile plans (`VICTORY_NATIVE_DETILE`
//! / `WOMBATVI_NATIVE`, `hybrid-preload` feature), made from the Fortran
//! engine's row and run lists (`wombatvi_wtl_detile_plan_v1`) and executed
//! by the C++ executor (`fox_detile_*`, `experimental-memory`).
//!
//! Plans are shared process-wide by a key of plain values: every input the
//! engine's `detile_plan` reads, plus the staging row pitch the executor
//! writes with. Two subresources with equal keys get identical lists
//! (asserted field by field in `layout_engine`), so a plan made for one
//! texture serves every texture of the same geometry. The previous Rust
//! cache (`Layout::cached_detile_plan`) keyed on the address of a pattern
//! table and needed a Rust `Layout` per staging buffer; both are gone from
//! production. Rust `Layout::detile_lists` stays as the test reference.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, LazyLock, Mutex};

use wombatvi_formats::texture::DetilePlan;

use super::wtl::{self, PAT_NONE, PLAN_EXTENT, WtlLayout};

/// Plans kept; the oldest goes first. Each plan is also charged against the
/// executor's 64 MiB budget, where a refusal means "no plan" (the Fortran
/// detile is used instead).
pub(crate) const CAPACITY: usize = 256;

/// Everything the engine's plan of one subresource depends on (the
/// Fortran `detile_plan`'s reads), and the executor's row pitch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PlanKey {
    pattern: i32,
    element_bytes: u32,
    /// The whole value: the engine reads its log2 for the address bits.
    alignment: u64,
    /// Block width and height (`block(1)`, `block(2)`).
    block: [u32; 2],
    width: u32,
    height: u32,
    /// Elements per row of the mip in title memory.
    pitch: u32,
    tail_x: u32,
    tail_y: u32,
    /// `slice * slice_size + mip offset`: the only way slice, slice size and
    /// mip offset enter the lists.
    base: u64,
    /// The staging row pitch in bytes.
    row_pitch: u64,
}

/// The largest slice base the engine plans (2**62, `detile_plan`).
const BASE_LIMIT: u64 = 1 << 62;

/// The key of (`mip`, `slice`), or `None` where the engine makes no plan for
/// a reason the key does not hold (mip or slice outside, no addressing
/// pattern, 3D, depth, extent, offsets near the 64-bit limit). The checks
/// are the engine's own, in the same order.
pub(crate) fn key(layout: &WtlLayout, mip: u32, slice: u32, row_pitch: usize) -> Option<PlanKey> {
    if layout.mips < 1 || mip >= layout.mips || mip as usize >= layout.mip.len() || slice > i32::MAX as u32 {
        return None;
    }
    if layout.pattern == PAT_NONE || layout.desc.dimension == 3 || slice >= layout.slices {
        return None;
    }
    let m = &layout.mip[mip as usize];
    if m.depth != 1 || m.width > PLAN_EXTENT || m.height > PLAN_EXTENT {
        return None;
    }
    // The engine's signed tests: a value at or over 2**63 is negative there.
    if layout.slice_size > i64::MAX as u64 || m.offset > BASE_LIMIT {
        return None;
    }
    if slice > 0 && layout.slice_size > (BASE_LIMIT - m.offset) / u64::from(slice) {
        return None;
    }
    let base = u64::from(slice) * layout.slice_size + m.offset;
    Some(PlanKey {
        pattern: layout.pattern,
        element_bytes: layout.desc.element_bytes,
        alignment: layout.alignment,
        block: [layout.block[0], layout.block[1]],
        width: m.width,
        height: m.height,
        pitch: m.pitch,
        tail_x: m.tail_x,
        tail_y: m.tail_y,
        base,
        row_pitch: row_pitch as u64,
    })
}

struct Cache {
    plans: HashMap<PlanKey, Arc<DetilePlan>>,
    order: VecDeque<PlanKey>,
}

static PLANS: LazyLock<Mutex<Cache>> =
    LazyLock::new(|| Mutex::new(Cache { plans: HashMap::with_capacity(CAPACITY), order: VecDeque::with_capacity(CAPACITY) }));

/// Hits, misses, misses without a plan (engine or executor refused),
/// plans evicted.
static STATS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// A plan for (`mip`, `slice`) written at `row_pitch`, uncached: the engine's
/// lists handed to the executor (which copies them).
pub(crate) fn make(layout: &WtlLayout, mip: u32, slice: u32, row_pitch: usize) -> Option<DetilePlan> {
    let (rows, runs) = wtl::detile_plan_lists(layout, mip, slice)?;
    DetilePlan::new(&rows, &runs, row_pitch)
}

/// The shared plan for (`mip`, `slice`) at `row_pitch`; made on first use.
/// The lock is not held while the plan is made: two threads missing the
/// same key both make one, and the second keeps the first's.
pub(crate) fn cached(layout: &WtlLayout, mip: u32, slice: u32, row_pitch: usize) -> Option<Arc<DetilePlan>> {
    let key = key(layout, mip, slice, row_pitch)?;
    if let Some(plan) = PLANS.lock().unwrap_or_else(|e| e.into_inner()).plans.get(&key).cloned() {
        STATS[0].fetch_add(1, Relaxed);
        return Some(plan);
    }
    STATS[1].fetch_add(1, Relaxed);
    let Some(plan) = make(layout, mip, slice, row_pitch) else {
        STATS[2].fetch_add(1, Relaxed);
        return None;
    };
    let plan = Arc::new(plan);
    let mut cache = PLANS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = cache.plans.get(&key) {
        return Some(existing.clone());
    }
    if cache.plans.len() >= CAPACITY
        && let Some(oldest) = cache.order.pop_front()
    {
        cache.plans.remove(&oldest);
        STATS[3].fetch_add(1, Relaxed);
    }
    cache.plans.insert(key, plan.clone());
    cache.order.push_back(key);
    Some(plan)
}

/// [hits, misses, misses without a plan, evicted] since start.
pub(crate) fn stats() -> [u64; 4] {
    STATS.each_ref().map(|s| s.load(Relaxed))
}

/// Plans held by the cache now.
#[cfg(test)]
pub(crate) fn held() -> usize {
    PLANS.lock().unwrap_or_else(|e| e.into_inner()).plans.len()
}
