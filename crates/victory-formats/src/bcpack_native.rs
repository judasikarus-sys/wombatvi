use std::{
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
};

use super::{BUCKETS, DICTIONARY, Error, MODELS, decode_counted};

const CONTROL_OFFSET: usize = MODELS * BUCKETS * 2 + 256 + 64 + 256 + 64 + 64;
const DICTIONARY_BYTES: usize = DICTIONARY * 116;

pub(super) struct Tables {
    frequencies: [u16; MODELS * BUCKETS],
    controls: [u8; 512 * 2],
    dictionary: Box<[u8; DICTIONARY_BYTES]>,
}

impl Tables {
    pub(super) fn from_bytes(bytes: &[u8]) -> Self {
        Self {
            frequencies: std::array::from_fn(|i| {
                u16::from_le_bytes([bytes[i * 2], bytes[i * 2 + 1]])
            }),
            controls: bytes[CONTROL_OFFSET..][..512 * 2].try_into().unwrap(),
            dictionary: bytes[bytes.len() - DICTIONARY_BYTES..]
                .to_vec()
                .into_boxed_slice()
                .try_into()
                .unwrap(),
        }
    }
}

static DECODED: AtomicU64 = AtomicU64::new(0);
static FALLBACKS: AtomicU64 = AtomicU64::new(0);

pub(super) fn counts() -> [u64; 2] {
    [DECODED.load(Relaxed), FALLBACKS.load(Relaxed)]
}

pub(super) fn requested() -> bool {
    static REQUESTED: OnceLock<bool> = OnceLock::new();
    *REQUESTED.get_or_init(|| {
        std::env::var("VICTORY_BC7_NATIVE").is_ok_and(|v| v.eq_ignore_ascii_case("TILL"))
    })
}

pub(super) fn compare_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("VICTORY_BC7_COMPARE").is_ok_and(|v| v.eq_ignore_ascii_case("TILL"))
    })
}

static COMPARED: AtomicU64 = AtomicU64::new(0);
static DIFFERENT: AtomicU64 = AtomicU64::new(0);
static REJECTED: AtomicU64 = AtomicU64::new(0);
static SAMPLED: AtomicU64 = AtomicU64::new(0);

pub(super) fn compare_counts() -> [u64; 3] {
    [
        COMPARED.load(Relaxed),
        DIFFERENT.load(Relaxed),
        REJECTED.load(Relaxed),
    ]
}

pub(super) fn compare(src: &[u8], dst: &mut [u8], tables: &super::Tables) -> Result<(), Error> {
    decode_counted(7, src, dst, tables)?;
    // Limit the work and extra memory of this diagnostic during streamed play.
    if dst.len() <= 8 << 20
        && SAMPLED
            .fetch_update(Relaxed, Relaxed, |n| (n < 1024).then_some(n + 1))
            .is_ok()
    {
        let mut candidate = Vec::new();
        if candidate.try_reserve_exact(dst.len()).is_err() {
            return Ok(());
        }
        candidate.resize(dst.len(), 0);
        if try_decode(src, &mut candidate, tables).is_err() {
            let count = REJECTED.fetch_add(1, Relaxed);
            if count < 8 {
                tracing::warn!(
                    bytes = dst.len(),
                    "BC7 compare: native rejected a Rust-valid request"
                );
            }
        } else {
            if let Some(offset) = dst
                .iter()
                .zip(&candidate)
                .position(|(left, right)| left != right)
            {
                if DIFFERENT.fetch_add(1, Relaxed) < 8 {
                    tracing::warn!(
                        bytes = dst.len(),
                        offset,
                        rust = dst[offset],
                        native = candidate[offset],
                        "BC7 compare: decoded output differs"
                    );
                }
            }
            let checked = COMPARED.fetch_add(1, Relaxed) + 1;
            if checked == 1 || checked.is_multiple_of(64) {
                let [_, different, rejected] = compare_counts();
                tracing::info!(
                    checked,
                    different,
                    rejected,
                    "BC7 compare: Rust output presented"
                );
            }
        }
    }
    Ok(())
}

pub(super) fn decode(src: &[u8], dst: &mut [u8], tables: &super::Tables) -> Result<(), Error> {
    if try_decode(src, dst, tables).is_ok() {
        DECODED.fetch_add(1, Relaxed);
        return Ok(());
    }
    FALLBACKS.fetch_add(1, Relaxed);
    decode_counted(7, src, dst, tables)
}

pub(super) fn try_decode(src: &[u8], dst: &mut [u8], tables: &super::Tables) -> Result<(), Error> {
    let t = &tables.native;
    // SAFETY: all inputs and the disjoint output remain valid for this call.
    // The DLL owns and reuses scratch for the calling thread.
    let status = unsafe {
        fox_bc7_decode_v1(
            src.as_ptr(), src.len() as u64,
            t.frequencies.as_ptr(), t.frequencies.len() as u64,
            t.controls.as_ptr(), t.controls.len() as u64,
            t.dictionary.as_ptr(), t.dictionary.len() as u64,
            dst.as_mut_ptr(), dst.len() as u64,
        )
    };
    (status == 0).then_some(()).ok_or(Error("native BC7 rejected the request"))
}

#[link(name = "fox_bc7_entropy", kind = "raw-dylib")]
unsafe extern "C" {
    fn fox_bc7_decode_v1(
        input: *const u8, input_size: u64,
        frequencies: *const u16, frequency_count: u64,
        controls: *const u8, control_size: u64,
        dictionary: *const u8, dictionary_size: u64,
        output: *mut u8, output_size: u64,
    ) -> i32;
}
