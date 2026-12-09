// SPDX-License-Identifier: AGPL-3.0-or-later
//! SHADER.WAVE64.NATIVE: console wave64 compute programs whose declared LDS
//! leaves no room for the host waves' meetings (`lower::with_pair_meetings`),
//! translated with the LDS they are proven to use.
//!
//! Original WOMBATVI code. Experimental and off by default: only the
//! containers `WOMBATVI_WAVE64_NATIVE` lists (the 16-hex hashes a run's log
//! names shaders by, comma-separated) are translated in its scope
//! ([`with_wave64_native`]). In the scope a program's LDS accesses are
//! described to the native prover (`native/lds_footprint`, exported from
//! `wombatvi_descriptor_live.dll`) as a graph of 32-bit values; when every
//! access is proven to lie below some end inside the declared size, the
//! lowering sizes the program's own LDS to that end, which frees the rest of
//! the host's 32 KiB for the meetings. When anything is not proven (an
//! unmodelled instruction feeding an address, an LDS access the summary
//! cannot describe, a missing DLL) the declared size stays and the program
//! is refused as before. No approximation: the scope also refuses the
//! per-half (APPROXIMATE) forms.
//!
//! This file is outside the translator's cache fingerprint
//! (`wombatvi-gpu/build.rs`): only the listed containers' cache entries are
//! keyed by it.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::OnceLock;

use crate::gfx10::{Fields, Operand};
use crate::ir::{Inst, Program, Reg, Value};

thread_local! {
    static ACTIVE: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` (a translation) with the listed programs' LDS footprint proven
/// and their wave-wide form taken without any approximate fallback.
pub fn with_wave64_native<R>(f: impl FnOnce() -> R) -> R {
    let was = ACTIVE.replace(true);
    let r = f();
    ACTIVE.set(was);
    r
}

pub(crate) fn active() -> bool {
    ACTIVE.get()
}

/// The switch's list: 16 lowercase hex digits each (other entries ignored,
/// reported once).
fn list() -> &'static [String] {
    static LIST: OnceLock<Vec<String>> = OnceLock::new();
    LIST.get_or_init(|| {
        let raw = std::env::var("WOMBATVI_WAVE64_NATIVE").unwrap_or_default();
        let mut out = Vec::new();
        for entry in raw.split(',').map(|e| e.trim().to_ascii_lowercase()).filter(|e| !e.is_empty()) {
            if entry.len() == 16 && entry.bytes().all(|b| b.is_ascii_hexdigit()) {
                out.push(entry);
            } else {
                eprintln!("WAVE64-NATIVE: ignored list entry {entry:?} (16 hex digits expected)");
            }
        }
        out
    })
}

/// Whether `hash` (the container's BLAKE3, the first 16 hex digits) is
/// listed in `WOMBATVI_WAVE64_NATIVE`.
pub fn listed(hash: &str) -> bool {
    let hash = hash.to_ascii_lowercase();
    list().contains(&hash)
}

/// Whether the switch lists anything (callers skip hashing otherwise).
pub fn enabled() -> bool {
    !list().is_empty()
}

// Ops of `native/lds_footprint/lds_footprint.h`.
const UNKNOWN: u32 = 0;
const CONST: u32 = 1;
const RANGE: u32 = 2;
const COPY: u32 = 3;
const ADD: u32 = 4;
const SUB: u32 = 5;
const MUL: u32 = 6;
const AND: u32 = 7;
const OR: u32 = 8;
const XOR: u32 = 9;
const SHL: u32 = 10;
const SHR: u32 = 11;
const MIN_U: u32 = 12;
const MAX_U: u32 = 13;
const MIN_I: u32 = 14;
const MAX_I: u32 = 15;
const JOIN: u32 = 16;
const BFE_U: u32 = 17;
const UNDEFINED: u32 = 18;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Node {
    pub op: u32,
    pub a: u32,
    pub b: u32,
    pub c: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Access {
    pub address: u32,
    pub offset: u32,
    pub bytes: u32,
    pub reserved: u32,
}

/// The graph of a program's values and its LDS accesses.
#[derive(Debug, Default)]
pub(crate) struct Summary {
    pub nodes: Vec<Node>,
    pub args: Vec<u32>,
    pub accesses: Vec<Access>,
}

struct Builder {
    nodes: Vec<Node>,
    args: Vec<u32>,
    /// Per SSA value: the nodes of what may define it.
    defs: Vec<Vec<u32>>,
    consts: HashMap<u32, u32>,
    unknown: u32,
    accesses: Vec<Access>,
    // Only valid for lane-local uses in the same basic block and with the
    // identical incoming EXEC pair. Global SSA definitions still include old lanes.
    local: HashMap<Value, ((Value, Value), u32)>,
    exec: Option<(Value, Value)>,
}

fn exec_pair(i: &Inst) -> Option<(Value, Value)> {
    Some((i.read(Reg::S(crate::ir::EXEC))?, i.read(Reg::S(crate::ir::EXEC + 1))?))
}

impl Builder {
    fn push(&mut self, op: u32, a: u32, b: u32, c: u32) -> u32 {
        self.nodes.push(Node { op, a, b, c });
        (self.nodes.len() - 1) as u32
    }

    fn konst(&mut self, x: u32) -> u32 {
        if let Some(&n) = self.consts.get(&x) {
            return n;
        }
        let n = self.push(CONST, x, 0, 0);
        self.consts.insert(x, n);
        n
    }

    fn join(&mut self, list: &[u32]) -> u32 {
        match list {
            [] => self.unknown,
            [one] => *one,
            _ => {
                let a = self.args.len() as u32;
                self.args.extend_from_slice(list);
                self.push(JOIN, a, list.len() as u32, 0)
            }
        }
    }

    fn bin(&mut self, op: u32, a: u32, b: u32) -> u32 {
        self.push(op, a, b, 0)
    }

    /// The node of a 32-bit source operand (unknown: anything else).
    fn operand(&mut self, inst: &Inst, op: &Operand) -> u32 {
        match *op {
            Operand::Vector { reg, dwords: 1 } => inst.read(Reg::V(reg)).map_or(self.unknown, |v| {
                match (self.exec, self.local.get(&v)) {
                    (Some(mask), Some((written, raw))) if mask == *written => *raw,
                    _ => v.0,
                }
            }),
            Operand::Scalar { code: crate::gfx10::NULL, .. } => self.konst(0),
            Operand::Scalar { code, dwords: 1 } => inst.read(Reg::S(code)).map_or(self.unknown, |v| v.0),
            // integer inline constants only (the float ones are left unknown)
            Operand::Const(c) if (128..=208).contains(&c) => {
                crate::resource::inline(c).map_or(self.unknown, |x| self.konst(x))
            }
            Operand::Literal(x) => self.konst(x),
            _ => self.unknown,
        }
    }

    fn define(&mut self, value: Value, node: u32) {
        self.defs[value.0 as usize].push(node);
    }
}

/// Why a program's LDS is not described: the instruction's offset and what.
pub(crate) type Refusal = (usize, String);

/// Builds the summary of `p`, a compute program whose groups are `threads`
/// with `tid_vgprs` thread id components in v0.. (`NativeCs`).
pub(crate) fn summarize(p: &Program, threads: [u32; 3], tid_vgprs: u8) -> Result<Summary, Refusal> {
    // Every value's node is the value's own number; built nodes follow.
    let mut values = 0u32;
    let mut see = |v: Value| values = values.max(v.0.saturating_add(1));
    for &(_, v) in &p.inputs {
        see(v);
    }
    for b in &p.blocks {
        for phi in &b.phis {
            see(phi.value);
            phi.args.iter().copied().for_each(&mut see);
        }
        for i in &b.insts {
            i.reads.iter().chain(&i.writes).for_each(|&(_, v)| see(v));
        }
    }
    if values == u32::MAX || values as usize > (1 << 21) {
        return Err((0, format!("{values} values: too many to describe")));
    }
    let mut g = Builder {
        nodes: vec![Node { op: UNKNOWN, a: 0, b: 0, c: 0 }; values as usize],
        args: Vec::new(),
        defs: vec![Vec::new(); values as usize],
        consts: HashMap::new(),
        unknown: 0,
        accesses: Vec::new(),
        local: HashMap::new(),
        exec: None,
    };
    g.unknown = g.push(UNKNOWN, 0, 0, 0);
    // Thread ids: what the hardware guarantees. The other VGPRs of a compute program hold
    // nothing on entry: a lane reading one before writing it reads what no instruction put
    // there (undefined on the console too). Such a value adds nothing to a join (a write
    // under EXEC keeps it only in lanes that never wrote the register); an LDS address made
    // of it alone is not proven. (The host's LDS bounds, VICTORY_LDS_BOUNDS, still keep
    // any access past the proven end from the meetings' dwords.)
    for &(reg, v) in &p.inputs {
        if let Reg::V(c) = reg {
            let n = if c < tid_vgprs.min(3) {
                let top = threads[usize::from(c)].max(1) - 1;
                g.push(RANGE, 0, top, 0)
            } else {
                g.push(UNDEFINED, 0, 0, 0)
            };
            g.define(v, n);
        }
    }
    for b in &p.blocks {
        g.local.clear();
        g.exec = None;
        for phi in &b.phis {
            let args: Vec<u32> = phi.args.iter().map(|v| v.0).collect();
            let n = g.join(&args);
            g.define(phi.value, n);
        }
        for i in &b.insts {
            g.exec = None;
            // Never project an SSA value across an unmodelled redefinition.
            for &(_, v) in &i.writes {
                g.local.remove(&v);
            }
            describe(&mut g, i)?;
        }
    }
    // Values written by instructions not modelled: unknown.
    for b in &p.blocks {
        for i in &b.insts {
            for &(_, v) in &i.writes {
                if g.defs[v.0 as usize].is_empty() {
                    let u = g.unknown;
                    g.define(v, u);
                }
            }
        }
    }
    for v in 0..values as usize {
        let defs = std::mem::take(&mut g.defs[v]);
        g.nodes[v] = match defs.as_slice() {
            [] => Node { op: UNKNOWN, a: 0, b: 0, c: 0 },
            [one] => Node { op: COPY, a: *one, b: 0, c: 0 },
            _ => {
                let a = g.args.len() as u32;
                g.args.extend_from_slice(&defs);
                Node { op: JOIN, a, b: defs.len() as u32, c: 0 }
            }
        };
    }
    Ok(Summary { nodes: g.nodes, args: g.args, accesses: g.accesses })
}

/// Bytes of one element of a DS instruction, from its name.
fn ds_width(name: &str) -> Option<u32> {
    name.split('_').find_map(|t| match t {
        "b8" | "u8" | "i8" => Some(1),
        "b16" | "u16" | "i16" | "f16" => Some(2),
        "b32" | "u32" | "i32" | "f32" => Some(4),
        "b64" | "u64" | "i64" | "f64" => Some(8),
        "b96" => Some(12),
        "b128" => Some(16),
        _ => None,
    })
}

fn describe(g: &mut Builder, i: &Inst) -> Result<(), Refusal> {
    let name = i.name();
    let refuse = |what: String| Err((i.machine.offset, what));
    match &i.fields {
        Fields::Ds { addr, offset0, offset1, gds, .. } => {
            if *gds {
                return refuse(format!("{name}: GDS"));
            }
            // no LDS memory
            if matches!(name, "ds_swizzle_b32" | "ds_permute_b32" | "ds_bpermute_b32" | "ds_nop") {
                return Ok(());
            }
            if name.starts_with("ds_gws")
                || matches!(name, "ds_append" | "ds_consume" | "ds_ordered_count")
                || name.contains("addtid")
                || name.contains("src2")
                || name.contains("_pk_")
            {
                return refuse(format!("{name}: an LDS access the summary does not describe"));
            }
            let Some(width) = ds_width(name) else {
                return refuse(format!("{name}: unknown access width"));
            };
            let Some(addr) = addr else {
                return refuse(format!("{name}: no address"));
            };
            // DS memory addresses are evaluated only in the instruction's active lanes.
            g.exec = exec_pair(i);
            let address = g.operand(i, addr);
            g.exec = None;
            let pair = ["ds_write2", "ds_read2", "ds_wrxchg2"].iter().any(|p| name.starts_with(p));
            if pair {
                let unit = width * if name.contains("2st64_") { 64 } else { 1 };
                for off in [*offset0, *offset1] {
                    g.accesses.push(Access { address, offset: u32::from(off) * unit, bytes: width, reserved: 0 });
                }
            } else {
                let offset = u32::from(*offset0) | u32::from(*offset1) << 8;
                g.accesses.push(Access { address, offset, bytes: width, reserved: 0 });
            }
            Ok(())
        }
        Fields::Buffer { lds: true, .. } | Fields::Flat { lds: true, .. } => {
            refuse(format!("{name}: memory loaded into LDS"))
        }
        Fields::Valu(v) => {
            if v.src.contains(&Operand::Const(254)) {
                return refuse(format!("{name}: lds_direct"));
            }
            let plain = v.neg == 0
                && v.abs == 0
                && v.neg_hi == 0
                && v.opsel == 0
                && !v.clamp
                && v.omod == 0
                && v.sdwa.is_none()
                && v.dpp.is_none();
            let (dst_reg, dst_value) = match v.dst {
                Some(Operand::Vector { reg, dwords: 1 }) => (Reg::V(reg), i.write(Reg::V(reg))),
                Some(Operand::Scalar { code, dwords: 1 }) if code != crate::gfx10::NULL => {
                    (Reg::S(code), i.write(Reg::S(code)))
                }
                _ => return Ok(()),
            };
            let Some(dst_value) = dst_value else { return Ok(()) };
            // Cross-lane reads can observe lanes outside this instruction's EXEC.
            // Do not project their source values, or modified VALU operations.
            let lane_local = plain && matches!(dst_reg, Reg::V(_))
                && !matches!(name, "v_readfirstlane_b32" | "v_readlane_b32" | "v_writelane_b32");
            g.exec = if lane_local { exec_pair(i) } else { None };
            let result = if plain { valu(g, i, name, &v.src) } else { None };
            if let (Some(mask), Some(raw)) = (g.exec, result) {
                g.local.insert(dst_value, (mask, raw));
            }
            g.exec = None;
            let result = result.unwrap_or(g.unknown);
            // lanes the instruction leaves alone keep the old value
            let node = match (dst_reg, i.read(dst_reg)) {
                (Reg::V(_), Some(old)) => g.join(&[result, old.0]),
                _ => result,
            };
            g.define(dst_value, node);
            Ok(())
        }
        Fields::Sop { dst, src, imm } => {
            if src.contains(&Operand::Const(254)) {
                return refuse(format!("{name}: lds_direct"));
            }
            let Some(Operand::Scalar { code, dwords: 1 }) = *dst else { return Ok(()) };
            let Some(value) = i.write(Reg::S(code)) else { return Ok(()) };
            let result = if name == "s_movk_i32" {
                imm.map(|k| g.konst(i32::from(k as i16) as u32))
            } else {
                sop(g, i, name, src)
            };
            let node = result.unwrap_or(g.unknown);
            g.define(value, node);
            Ok(())
        }
        _ => Ok(()),
    }
}

fn valu(g: &mut Builder, i: &Inst, name: &str, src: &[Operand]) -> Option<u32> {
    let mut s = |k: usize| -> Option<u32> { src.get(k).map(|o| g.operand(i, o)) };
    let (a, b, c) = (s(0), s(1), s(2));
    let lane_count = |g: &mut Builder| g.push(RANGE, 0, 32, 0);
    let low24 = |g: &mut Builder, x: u32| {
        let m = g.konst(0x00FF_FFFF);
        g.bin(AND, x, m)
    };
    Some(match name {
        "v_mov_b32" | "v_readfirstlane_b32" | "v_readlane_b32" => g.push(COPY, a?, 0, 0),
// why are you broken, shitty ass loop statement... whacamole city ssa 124 bit hough dunno, what fuck it does
// some push statement here on 419 was 420 LMFAO
        "v_add_nc_u32" | "v_add_co_u32" => g.bin(ADD, a?, b?),
        "v_sub_nc_u32" | "v_sub_co_u32" => g.bin(SUB, a?, b?),
        "v_subrev_nc_u32" | "v_subrev_co_u32" => g.bin(SUB, b?, a?),
        "v_and_b32" => g.bin(AND, a?, b?),
        "v_or_b32" => g.bin(OR, a?, b?),
        "v_xor_b32" => g.bin(XOR, a?, b?),
        "v_lshlrev_b32" => g.bin(SHL, b?, a?),
        "v_lshrrev_b32" => g.bin(SHR, b?, a?),
        "v_mul_lo_u32" => g.bin(MUL, a?, b?),
        "v_mul_u32_u24" => {
            let (x, y) = (low24(g, a?), low24(g, b?));
            g.bin(MUL, x, y)
        }
        "v_mad_u32_u24" => {
            let (x, y) = (low24(g, a?), low24(g, b?));
            let m = g.bin(MUL, x, y);
            g.bin(ADD, m, c?)
        }
        "v_lshl_add_u32" => {
            let t = g.bin(SHL, a?, b?);
            g.bin(ADD, t, c?)
        }
        "v_add_lshl_u32" => {
            let t = g.bin(ADD, a?, b?);
            g.bin(SHL, t, c?)
        }
        "v_lshl_or_b32" => {
            let t = g.bin(SHL, a?, b?);
            g.bin(OR, t, c?)
        }
        "v_and_or_b32" => {
            let t = g.bin(AND, a?, b?);
            g.bin(OR, t, c?)
        }
        "v_or3_b32" => {
            let t = g.bin(OR, a?, b?);
            g.bin(OR, t, c?)
        }
        "v_add3_u32" => {
            let t = g.bin(ADD, a?, b?);
            g.bin(ADD, t, c?)
        }
        "v_bfe_u32" => g.push(BFE_U, a?, b?, c?),
        "v_min_u32" => g.bin(MIN_U, a?, b?),
        "v_max_u32" => g.bin(MAX_U, a?, b?),
        "v_min_i32" => g.bin(MIN_I, a?, b?),
        "v_max_i32" => g.bin(MAX_I, a?, b?),
        // a count of lanes (at most 32 per mask dword) added to src1
        "v_mbcnt_lo_u32_b32" | "v_mbcnt_hi_u32_b32" | "v_bcnt_u32_b32" => {
            let n = lane_count(g);
            g.bin(ADD, b?, n)
        }
        "v_cndmask_b32" => g.join(&[a?, b?]),
        _ => return None,
    })
}

fn sop(g: &mut Builder, i: &Inst, name: &str, src: &[Operand]) -> Option<u32> {
    let mut s = |k: usize| -> Option<u32> { src.get(k).map(|o| g.operand(i, o)) };
    let (a, b) = (s(0), s(1));
    let shifted_add = |g: &mut Builder, k: u32| -> Option<u32> {
        let n = g.konst(k);
        let t = g.bin(SHL, a?, n);
        Some(g.bin(ADD, t, b?))
    };
    Some(match name {
        "s_mov_b32" => g.push(COPY, a?, 0, 0),
        "s_add_u32" | "s_add_i32" => g.bin(ADD, a?, b?),
        "s_sub_u32" | "s_sub_i32" => g.bin(SUB, a?, b?),
        "s_and_b32" => g.bin(AND, a?, b?),
        "s_or_b32" => g.bin(OR, a?, b?),
        "s_xor_b32" => g.bin(XOR, a?, b?),
        "s_lshl_b32" => g.bin(SHL, a?, b?),
        "s_lshr_b32" => g.bin(SHR, a?, b?),
        "s_mul_i32" => g.bin(MUL, a?, b?),
        "s_min_u32" => g.bin(MIN_U, a?, b?),
        "s_max_u32" => g.bin(MAX_U, a?, b?),
        "s_min_i32" => g.bin(MIN_I, a?, b?),
        "s_max_i32" => g.bin(MAX_I, a?, b?),
        "s_cselect_b32" => g.join(&[a?, b?]),
        "s_bcnt1_i32_b32" => g.push(RANGE, 0, 32, 0),
        "s_bcnt1_i32_b64" => g.push(RANGE, 0, 64, 0),
        "s_lshl1_add_u32" => shifted_add(g, 1)?,
        "s_lshl2_add_u32" => shifted_add(g, 2)?,
        "s_lshl3_add_u32" => shifted_add(g, 3)?,
        "s_lshl4_add_u32" => shifted_add(g, 4)?,
        _ => return None,
    })
}

/// `wombatvi_lds_footprint_v1` (`native/lds_footprint/lds_footprint.h`).
type Prove = unsafe extern "C" fn(*const Node, u32, *const u32, u32, *const Access, u32, *mut u64, *mut u32) -> i32;

fn prover() -> Option<Prove> {
    static PROVE: OnceLock<Option<usize>> = OnceLock::new();
    let f = (*PROVE.get_or_init(|| {
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryExW};
            let dll: Vec<u16> = "wombatvi_descriptor_live.dll".encode_utf16().chain([0]).collect();
            // SAFETY: a NUL-terminated name. The module the process already
            // has (wombatvi-gpu links it), or the standard search (tests).
            let mut module = unsafe { GetModuleHandleW(dll.as_ptr()) };
            if module.is_null() {
                // SAFETY: as above; the module stays loaded for the process.
                module = unsafe { LoadLibraryExW(dll.as_ptr(), std::ptr::null_mut(), 0) };
            }
            if module.is_null() {
                return None;
            }
            // SAFETY: a loaded module and a NUL-terminated name.
            unsafe { GetProcAddress(module, c"wombatvi_lds_footprint_v1".as_ptr().cast()) }.map(|f| f as usize)
        }
        #[cfg(not(windows))]
        None
    }))?;
    // SAFETY: the export's signature is `lds_footprint.h`'s.
    Some(unsafe { std::mem::transmute::<usize, Prove>(f) })
}

/// What the prover says of a summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Proof {
    /// Every access lies in [0, end) bytes.
    Within(u64),
    /// The access with this index is not bounded.
    Unbounded(u32),
}

pub(crate) fn prove(s: &Summary) -> Result<Proof, String> {
    let Some(prove) = prover() else {
        return Err("wombatvi_descriptor_live.dll (wombatvi_lds_footprint_v1) not available".into());
    };
    let (mut end, mut failed) = (0u64, u32::MAX);
    // SAFETY: the slices outlive the call; counts are their lengths (checked
    // for u32 by the casts' callers: at most 2^21 values plus built nodes).
    let r = unsafe {
        prove(
            s.nodes.as_ptr(),
            u32::try_from(s.nodes.len()).map_err(|_| "too many nodes")?,
            s.args.as_ptr(),
            u32::try_from(s.args.len()).map_err(|_| "too many args")?,
            s.accesses.as_ptr(),
            u32::try_from(s.accesses.len()).map_err(|_| "too many accesses")?,
            &mut end,
            &mut failed,
        )
    };
    match r {
        0 => Ok(Proof::Within(end)),
        1 => Ok(Proof::Unbounded(failed)),
        -1 => Err("the prover rejected the summary as malformed".into()),
        -2 => Err("the prover ran out of memory".into()),
        r => Err(format!("the prover returned {r}")),
    }
}

/// The LDS bytes `p` needs, at most `declared` (`None` and why: keep the
/// declared size, the program stays as refused as it was).
pub(crate) fn lds_bytes(p: &Program, threads: [u32; 3], tid_vgprs: u8, declared: u32) -> Result<u32, String> {
    let s = summarize(p, threads, tid_vgprs).map_err(|(at, what)| format!("at {at:#x}: {what}"))?;
    let proof = prove(&s)?;
    if let Proof::Unbounded(k) = &proof
        && let Some(access) = s.accesses.get(*k as usize)
    {
        {
            let id = access.address;
                        eprintln!("LDS-TRACE access={access:?}");
            let mut pending = vec![id];
            let mut visited = std::collections::HashSet::new();
            while let Some(n) = pending.pop() {
                if visited.len() >= 80 { break; }
                if !visited.insert(n) { continue; }
                let Some(x) = s.nodes.get(n as usize) else { continue };
                eprintln!("LDS-GRAPH {n}: {x:?}");
                for (bi, block) in p.blocks.iter().enumerate() {
                    for phi in &block.phis {
                        if phi.value.0 == n {
                            eprintln!("LDS-PHI B{bi} {n}: {:?} preds={:?} args={:?}", phi.reg, block.preds, phi.args);
                            for &pred in &block.preds {
                                if let Some(pb) = p.blocks.get(pred) {
                                    eprintln!("LDS-EDGE B{pred} -> B{bi}: {:?}", pb.exit);
                                    for inst in pb.insts.iter().rev().take(4).rev() {
                                        eprintln!("LDS-EDGE-INST {:#x} {} fields={:?} reads={:?}", inst.machine.offset, inst.name(), inst.fields, inst.reads);
                                    }
                                }
                            }
                        }
                    }
                    for inst in &block.insts {
                        if inst.writes.iter().any(|(_, v)| v.0 == n) {
                            eprintln!("LDS-DEF B{bi} {n}: {:#x} {} fields={:?}", inst.machine.offset, inst.name(), inst.fields);
                        }
                    }
                }
                match x.op {
                    UNKNOWN | CONST | RANGE | UNDEFINED => {},
                    COPY => pending.push(x.a),
                    JOIN => {
                        for k in x.a..x.a + x.b {
                            if let Some(&v) = s.args.get(k as usize) {
                                pending.push(v);
                            }
                        }
                    },
                    BFE_U => pending.extend([x.a, x.b, x.c]),
                    _ => pending.extend([x.a, x.b]),
                }
            }
            eprintln!("LDS-INPUTS {:?}", p.inputs);
            eprintln!("LDS-TRACE node={:?}", s.nodes.get(id as usize));
            for b in &p.blocks {
                for phi in &b.phis {
                    if phi.value.0 == id {
                        eprintln!("LDS-TRACE phi args={:?}", phi.args);
                    }
                }
                for i in &b.insts {
                    if i.writes.iter().any(|(_, v)| [id, 99, 100].contains(&v.0)) {
                        eprintln!(
                            "LDS-TRACE offset={:#x} opcode={} reads={:?} writes={:?}",
                            i.machine.offset, i.name(), i.reads, i.writes
                        );
                    }
                }
            }
        }
    }
    match proof {
        Proof::Within(end) if end <= u64::from(declared) => Ok(end as u32),
        Proof::Within(end) => Err(format!("accesses reach byte {end}, past the declared {declared}")),
        Proof::Unbounded(k) => Err(format!(
            "LDS access {k} of {} not bounded (node {})",
            s.accesses.len(),
            s.accesses.get(k as usize).map_or(u32::MAX, |a| a.address)
        )),
    }
}
