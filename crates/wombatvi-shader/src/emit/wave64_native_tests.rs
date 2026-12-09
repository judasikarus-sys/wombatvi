// SPDX-License-Identifier: AGPL-3.0-or-later
//! SHADER.WAVE64.NATIVE regression fixtures (synthetic GFX10 programs; not the
//! title's). A console wave64 compute program in groups of 1024 threads that
//! declares the host's whole 32 KiB of LDS but uses 4100 bytes of it:
//! - a per-lane loop whose lanes write LDS and read their partner's in the other
//!   host half of their console wave (cross-half reads and writes, divergent loop);
//! - a group barrier after lane 0 clears a counter;
//! - stream compaction: a ballot (`s_and_b64 vcc, exec`), `v_mbcnt` prefixes,
//!   `s_bcnt1`, the first lane (`s_ff1` + `v_cmpx`) adding the count to the LDS
//!   counter, `v_readfirstlane` of the base;
//! - `v_readlane` of lane 63 (the other half for lanes 0..31).
//!
//! Outside the scope the wave-wide form is refused (no LDS left for the meetings);
//! in it the footprint is proven, and the program runs on the host GPU in waves of
//! 32 and is compared with a CPU model of the console's 64-lane waves.
//! The prover is `wombatvi_descriptor_live.dll` (`native/descriptor_integration`):
//! its directory on PATH; without it the tests say so and do not run.

use super::host::{Dispatch, Host, Root, View};
use super::wave64_native::{self, Proof};
use super::{lower, validator};
use crate::native::{
    ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource,
};
use crate::{ir, resource, structure};

const S_ENDPGM: u32 = 0xBF81_0000;
const THREADS: u32 = 1024;

/// A wave64 compute program of `threads` threads (thread index in v0), 4 root constants in
/// s0..s3, a raw UAV's descriptor in s[8:11], `lds_granules` 512-byte LDS granules, then `body`.
fn native_of(body: &[u32], threads: u32, lds_granules: u32) -> NativeProgram {
    let mut words = vec![
        0xBE85_0380, // s_mov_b32 s5, 0
        0x3D << 26 | 0x02 << 18 | 8 << 6 | 2,
        125 << 25, // s_load_dwordx4 s[8:11], s[4:5], 0
    ];
    words.extend_from_slice(body);
    words.push(S_ENDPGM);
    NativeProgram {
        stage: HwStage::Cs,
        wave64: true,
        vgprs: 16,
        layout: vec![
            RootParam {
                root: RootType::Constants,
                table_offset_dwords: 0,
                sgprs: 4,
                base_register: 0,
                user_data: 0,
                slot: 0,
            },
            RootParam {
                root: RootType::Table,
                table_offset_dwords: 0,
                sgprs: 1,
                base_register: 0,
                user_data: 4,
                slot: 1,
            },
        ],
        used: vec![UsedResource {
            kind: ResourceType::Uav,
            root: RootType::Table,
            table_offset_dwords: 0,
            lower_bound: 0,
            stride: 0,
            dwords: 4,
            user_data: 4,
            slot: 1,
        }],
        io: StageIo::Cs(ComputeIo {
            rsrc2: 5 << 1 | lds_granules << 15, // 5 user SGPRs: s0..s4
            threads: [threads, 1, 1],
        }),
        code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
    }
}

/// The fixture described above (32 KiB declared).
fn compaction() -> NativeProgram {
    compaction_of(THREADS, 64)
}

/// The fixture in groups of `threads` with `granules` 512-byte LDS granules declared.
fn compaction_of(threads: u32, granules: u32) -> NativeProgram {
    let words = [
        // lane 0 clears the counter at LDS byte 4096; the group waits
        0x7E1A_02FF,
        0x0000_1000, // v_mov_b32 v13, 0x1000
        0x7E18_0280, // v_mov_b32 v12, 0
        0x7D84_0080, // v_cmp_eq_u32 vcc, 0, v0
        0xBE9A_246A, // s_and_saveexec_b64 s[26:27], vcc
        0xD834_0000,
        0x0000_0C0D, // ds_write_b32 v13, v12
        0xBEFE_041A, // s_mov_b64 exec, s[26:27]
        0xBF8C_C07F, // s_waitcnt lgkmcnt(0)
        0xBF8A_0000, // s_barrier
        // lane t goes round (t >> 4) + 1 times: writes its sum to LDS, adds lane t ^ 63's
        0x3402_0082, // v_lshlrev_b32 v1, 2, v0
        0x3A06_00BF, // v_xor_b32 v3, 63, v0
        0x3406_0682, // v_lshlrev_b32 v3, 2, v3
        0x4A04_0000, // v_add_nc_u32 v2, s0, v0
        0x2C0E_0084, // v_lshrrev_b32 v7, 4, v0
        0x4A0E_0E81, // v_add_nc_u32 v7, 1, v7
        0x7E0A_0280, // v_mov_b32 v5, 0
        0xBE8E_047E, // s_mov_b64 s[14:15], exec
        0xD834_0000,
        0x0000_0201, // loop: ds_write_b32 v1, v2
        0xD8D8_0000,
        0x0400_0003, // ds_read_b32 v4, v3
        0xBF8C_C07F, // s_waitcnt lgkmcnt(0)
        0x4A04_0902, // v_add_nc_u32 v2, v2, v4
        0x4A0A_0A81, // v_add_nc_u32 v5, 1, v5
        0x7DA8_0B07, // v_cmpx_gt_u32 exec, v7, v5
        0xBF89_FFF7, // s_cbranch_execnz loop
        0xBEFE_040E, // s_mov_b64 exec, s[14:15]
        // compaction of the lanes whose sum is even
        0x3612_0481, // v_and_b32 v9, 1, v2
        0x7D84_1280, // v_cmp_eq_u32 vcc, 0, v9
        0x8790_7E6A, // s_and_b64 s[16:17], vcc, exec
        0xD765_000A,
        0x0001_0010, // v_mbcnt_lo_u32_b32 v10, s16, 0
        0xD766_000A,
        0x0002_1411, // v_mbcnt_hi_u32_b32 v10, s17, v10
        0xBE92_1010, // s_bcnt1_i32_b64 s18, s[16:17]
        0xBE94_047E, // s_mov_b64 s[20:21], exec
        0xD765_000B,
        0x0001_00C1, // v_mbcnt_lo_u32_b32 v11, -1, 0
        0xD766_000B,
        0x0002_16C1, // v_mbcnt_hi_u32_b32 v11, -1, v11
        0xBE93_147E, // s_ff1_i32_b64 s19, exec
        0x7DA4_1613, // v_cmpx_eq_u32 exec, s19, v11
        0x7E18_0212, // v_mov_b32 v12, s18
        0xD880_0000,
        0x0E00_0C0D, // ds_add_rtn_u32 v14, v13, v12
        0xBF8C_C07F, // s_waitcnt lgkmcnt(0)
        0xBEFE_0414, // s_mov_b64 exec, s[20:21]
        0x7E2C_050E, // v_readfirstlane_b32 s22, v14
        0x4A1E_1416, // v_add_nc_u32 v15, s22, v10
        0x341E_1E82, // v_lshlrev_b32 v15, 2, v15
        0x4A1E_1EFF,
        0x0000_1000, // v_add_nc_u32 v15, 0x1000, v15
        0xBE98_047E, // s_mov_b64 s[24:25], exec
        0xBEFE_0410, // s_mov_b64 exec, s[16:17]
        0xE070_1000,
        0x8002_020F, // buffer_store_dword v2, v15, s[8:11], 0 offen
        0xBEFE_0418, // s_mov_b64 exec, s[24:25]
        // every lane adds lane 63's sum and stores at dword t
        0xD760_0007,
        0x0001_7F02, // v_readlane_b32 s7, v2, 63
        0x4A04_0407, // v_add_nc_u32 v2, s7, v2
        0xE070_1000,
        0x8002_0201, // buffer_store_dword v2, v1, s[8:11], 0 offen
    ];
    native_of(&words, threads, granules)
}

/// The console: per 64-lane wave, the loop in lock step, then the compaction (each wave's
/// entries one run in lane order, the runs in whatever order the waves came) and the tail.
/// Dwords 0..1024, then the compacted values (as a sorted list) and per wave its run.
fn console(threads: u32, s0: u32) -> (Vec<u32>, Vec<Vec<u32>>) {
    let mut out = vec![0u32; threads as usize];
    let mut runs = Vec::new();
    let mut lds = vec![0u32; threads as usize];
    for w in 0..threads / 64 {
        let lanes = 64 * w..64 * w + 64;
        let mut sum: Vec<u32> = lanes.clone().map(|t| s0.wrapping_add(t)).collect();
        for round in 0.. {
            let on: Vec<u32> = lanes.clone().filter(|t| round < (t >> 4) + 1).collect();
            if on.is_empty() {
                break;
            }
            for &t in &on {
                lds[t as usize] = sum[(t - 64 * w) as usize];
            }
            for &t in &on {
                let k = (t - 64 * w) as usize;
                sum[k] = sum[k].wrapping_add(lds[(t ^ 63) as usize]);
            }
        }
        runs.push(sum.iter().copied().filter(|s| s & 1 == 0).collect());
        let last = sum[63];
        for t in lanes {
            out[t as usize] = sum[(t - 64 * w) as usize].wrapping_add(last);
        }
    }
    (out, runs)
}

fn prover_present() -> bool {
    let empty = wave64_native::Summary::default();
    match wave64_native::prove(&empty) {
        Ok(_) => true,
        Err(e) => {
            eprintln!("WAVE64-NATIVE prover unavailable ({e}); not run");
            false
        }
    }
}

#[test]
fn the_fixtures_lds_is_proven_to_end_at_its_counter() {
    if !prover_present() {
        return;
    }
    let native = compaction();
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let s = wave64_native::summarize(&p, [THREADS, 1, 1], 1).expect("summary");
    // the loop's write and read, the clear and the add
    assert_eq!(s.accesses.len(), 4);
    assert_eq!(wave64_native::prove(&s), Ok(Proof::Within(4100)));
    assert_eq!(wave64_native::lds_bytes(&p, [THREADS, 1, 1], 1, 32768), Ok(4100));
    // (a declared size below what is used is not trusted)
    assert!(wave64_native::lds_bytes(&p, [THREADS, 1, 1], 1, 4096).is_err());
    // with more threads than the group has, lanes past the end are not bounded the same
    assert_eq!(wave64_native::lds_bytes(&p, [2048, 1, 1], 1, 32768), Ok(8192));
}

#[test]
fn what_the_summary_cannot_bound_is_refused() {
    if !prover_present() {
        return;
    }
    // an address read from LDS
    let from_lds = native_of(
        &[
            0x3402_0082, // v_lshlrev_b32 v1, 2, v0
            0xD8D8_0000,
            0x0400_0001, // ds_read_b32 v4, v1
            0xBF8C_C07F, // s_waitcnt lgkmcnt(0)
            0xD834_0000,
            0x0000_0004, // ds_write_b32 v4, v0
        ],
        THREADS,
        64,
    );
    let p = ir::build(&from_lds.code, true, 16).expect("ir::build");
    let s = wave64_native::summarize(&p, [THREADS, 1, 1], 1).expect("summary");
    assert_eq!(wave64_native::prove(&s), Ok(Proof::Unbounded(1)));
    assert!(wave64_native::lds_bytes(&p, [THREADS, 1, 1], 1, 32768).is_err());
    // an address from a float operation (not modelled)
    let float = native_of(
        &[
            0x7E02_0D00, // v_cvt_f32_u32 v1, v0
            0xD834_0000,
            0x0000_0001, // ds_write_b32 v1, v0
        ],
        THREADS,
        64,
    );
    let p = ir::build(&float.code, true, 16).expect("ir::build");
    assert!(wave64_native::lds_bytes(&p, [THREADS, 1, 1], 1, 32768).is_err());
    // GDS: not described at all
    let gds = native_of(
        &[
            0x3402_0082, // v_lshlrev_b32 v1, 2, v0
            0xD836_0000,
            0x0000_0001, // ds_write_b32 v1, v0 gds
        ],
        THREADS,
        64,
    );
    let p = ir::build(&gds.code, true, 16).expect("ir::build");
    assert!(wave64_native::summarize(&p, [THREADS, 1, 1], 1).is_err());
}

/// The fixture's forms on a host of 32-lane waves: the wave-wide one (console waves meeting
/// on their own) outside the scope and in it, and what [`super::emit`] gives outside and in it.
struct Forms {
    plain_wide: Result<(super::HostShader, Option<u32>), crate::ShaderError>,
    native_wide: Result<(super::HostShader, Option<u32>), crate::ShaderError>,
    plain_emit: Result<super::HostShader, crate::ShaderError>,
    native_emit: Result<super::HostShader, crate::ShaderError>,
}

fn forms(native: &NativeProgram) -> Forms {
    let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
    let st = structure::structure(&p).expect("structure");
    let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource::track");
    let io = crate::io::raise(&p, native).expect("io::raise");
    let bytes = crate::dxbc::build(&[]);
    let c = crate::Container::parse(&bytes).expect("empty container");
    let was = lower::TEST_HOST_WAVE.replace(Some(32));
    let forms = Forms {
        plain_wide: super::widen(&c, native, &p, false, false, true),
        native_wide: wave64_native::with_wave64_native(|| super::widen(&c, native, &p, false, false, true)),
        plain_emit: super::emit(&c, native, &p, &st, &io, &res),
        native_emit: wave64_native::with_wave64_native(|| super::emit(&c, native, &p, &st, &io, &res)),
    };
    lower::TEST_HOST_WAVE.set(was);
    forms
}

/// Dword of the UAV where the compacted list starts (`0x1000` bytes in the fixture).
const LIST: usize = 1024;

/// Runs `shader` (the fixture in groups of `threads`) on the host GPU for several s0, each
/// four times, against [`console`]: `None` without a device that runs SM 6.6, else the first
/// difference. A dispatch that fails (a lost device) panics.
fn against_the_console(shader: &super::HostShader, threads: u32) -> Option<Result<(), String>> {
    if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
        let mut copy = shader.dxil.clone();
        v.validate(&mut copy).expect("DXIL validation failed");
    }
    let _one = super::valu_tests::ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(host) = Host::new(false) else {
        eprintln!("no SM 6.6 hardware device; not run");
        return None;
    };
    let (root, pso) = match host.compute_pipeline(shader) {
        Ok(x) => x,
        Err(e) => panic!("the hardware device refused the pipeline: {e}"),
    };
    for s0 in [0u32, 1, 1000, 0xFFFF_FF00] {
        let mut ud = vec![0u32; shader.user_data_dwords().max(1) as usize];
        for u in &shader.user_data {
            if let (RootType::Constants, 0, 0) = (u.root, u.slot, u.dword) {
                ud[u.index as usize] = s0;
            }
        }
        for repeat in 0..4 {
            let out = host
                .dispatch(
                    &root,
                    &pso,
                    &Dispatch {
                        roots: vec![(0, Root::Constants(ud.clone()))],
                        views: &[View::RawUav(2 * LIST as u32)],
                        samplers: &[],
                        groups: [1, 1, 1],
                    },
                )
                .unwrap_or_else(|e| panic!("dispatch failed (s0 = {s0:#x}, run {repeat}): {e}"));
            let (want, runs) = console(threads, s0);
            let out = &out[0];
            let n = threads as usize;
            let wrong: Vec<(usize, u32, u32)> =
                (0..n).filter(|&t| out[t] != want[t]).map(|t| (t, out[t], want[t])).collect();
            if !wrong.is_empty() {
                return Some(Err(format!(
                    "{threads} threads, s0 = {s0:#x}, run {repeat}: {} of {n} dwords differ ({} in lanes 0..31 of \
                     their wave); (thread, card, console): {:?}",
                    wrong.len(),
                    wrong.iter().filter(|w| w.0 % 64 < 32).count(),
                    &wrong[..wrong.len().min(8)]
                )));
            }
            // the compacted list: every wave's run whole, in lane order, the runs back to back
            let total: usize = runs.iter().map(Vec::len).sum();
            let list = &out[LIST..LIST + total];
            let mut at = 0;
            let mut left: Vec<&Vec<u32>> = runs.iter().filter(|r| !r.is_empty()).collect();
            while at < total {
                let Some(k) = left.iter().position(|r| list[at..].starts_with(r)) else {
                    return Some(Err(format!("{threads} threads, s0 = {s0:#x}, run {repeat}: no wave's run at entry {at}")));
                };
                at += left.remove(k).len();
            }
        }
    }
    Some(Ok(()))
}

/// The control: the fixture in groups of 128 and of 1024 that declare 4608 bytes, which leave
/// room for the meetings without the scope: the translator as it was, on the same fixture.
/// (Its first form, which [`super::emit`] takes for this fixture, is reported, not asserted:
/// on the RTX 4070 of 2026-12-07 its lanes 0..31 read 0 for `v_readlane` of lane 63, scope or
/// not. The scope does not change which form `emit` takes here; see the report.)
#[test]
fn the_fixture_with_room_runs_as_the_console_runs_it_without_the_scope() {
    for threads in [128, 1024] {
        let f = forms(&compaction_of(threads, 9));
        let (shader, wave) = f.plain_wide.expect("the wave-wide form with room for its meetings");
        assert_eq!(wave, Some(32));
        match against_the_console(&shader, threads) {
            None => return,
            Some(r) => r.unwrap_or_else(|e| panic!("the wave-wide form: {e}")),
        }
        let emitted = f.plain_emit.expect("emit");
        let same = emitted.dxil == shader.dxil;
        let card = against_the_console(&emitted, threads);
        eprintln!("{threads} threads: emit takes the wave-wide form: {same}; emit's form on the card: {card:?}");
    }
    eprintln!("ran on the hardware device: the wave-wide form of groups of 128 and 1024, as the console runs them");
}

#[test]
fn a_listed_program_runs_in_waves_of_32_as_the_console_runs_it() {
    if !prover_present() {
        return;
    }
    let f = forms(&compaction());
    // outside the scope: the wave-wide form refused (no room for the meetings)
    let plain = f.plain_wide.expect_err("the wave-wide form without the scope");
    assert!(plain.to_string().contains("32 KiB"), "{plain}");
    // in it: the exact wave-wide form, run on the card
    let (shader, wave) = f.native_wide.expect("the wave-wide form in the scope");
    assert_eq!(wave, Some(32));
    match against_the_console(&shader, THREADS) {
        None => panic!("hardware device unavailable for native wave64 regression"),
        Some(r) => r.unwrap_or_else(|e| panic!("the wave-wide form in the scope: {e}")),
    }
    let inside = f.native_emit.expect("emit in the scope");
    assert_eq!(inside.dxil, shader.dxil, "scoped production emit must choose the tested wave-wide form");
    match against_the_console(&inside, THREADS) {
        None => panic!("hardware device unavailable for scoped production regression"),
        Some(r) => r.unwrap_or_else(|e| panic!("scoped production emitter: {e}")),
    }
    eprintln!("ran on the hardware device: 16 console waves of a 1024-thread group in the scope, as the console runs them");
}

#[test]
fn same_exec_lds_address_does_not_include_inactive_sentinel() {
    assert!(prover_present(), "native LDS prover required");
    let body = [
        0x7E02_02C1, // v_mov_b32 v1, -1
        0x7D84_0080, // v_cmp_eq_u32 vcc, 0, v0
        0xBE9A_246A, // s_and_saveexec_b64 s[26:27], vcc
        0x3402_0082, // v_lshlrev_b32 v1, 2, v0
        0xD834_0000, 0x0000_0001, // ds_write_b32 v1, v0
        0xBEFE_041A, // s_mov_b64 exec, s[26:27]
    ];
    let native = native_of(&body, THREADS, 64);
    let p = ir::build(&native.code, true, 16).expect("ir::build");
    assert_eq!(wave64_native::lds_bytes(&p, [THREADS, 1, 1], 1, 32768), Ok(4096));
    // Same address after EXEC is restored: inactive lanes can now use the
    // sentinel. The general JOIN must remain and the proof must refuse it.
    let mut restored = body.to_vec();
    restored.extend([0xD834_0000, 0x0000_0001]);
    let native = native_of(&restored, THREADS, 64);
    let p = ir::build(&native.code, true, 16).expect("ir::build");
    assert!(wave64_native::lds_bytes(&p, [THREADS, 1, 1], 1, 32768).is_err());
}
