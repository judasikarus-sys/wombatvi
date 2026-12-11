// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 WOMBATVI contributors
//
//! TEXTURE.NUKE P0.5: a staging buffer's generation state (dirty, uploaded,
//! incomplete), one word changed only by the C17 state machine in
//! `native/staging_pool/staging_generation.c` (in `wombatvi_descriptor_live`).
//! The word lives in the `Staging`; every call passes its address and is one
//! atomic operation there. The Rust `claim_upload`/`claim_published` logic
//! this replaces is in Git history.

use std::sync::atomic::AtomicU32;

pub(crate) const DIRTY: u32 = 1;
pub(crate) const UPLOADED: u32 = 2;
#[cfg(test)]
pub(crate) const INCOMPLETE: u32 = 4;
/// A staging buffer just made: detiled, never uploaded.
pub(crate) const NEW: u32 = DIRTY;

#[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
unsafe extern "C" {
    fn wombatvi_wsg_load_v1(word: *const u32) -> u32;
    fn wombatvi_wsg_mark_dirty_v1(word: *mut u32);
    fn wombatvi_wsg_detile_failed_v1(word: *mut u32);
    fn wombatvi_wsg_detile_complete_v1(word: *mut u32);
    fn wombatvi_wsg_claim_v1(word: *mut u32) -> i32;
    fn wombatvi_wsg_published_v1(word: *mut u32);
    fn wombatvi_wsg_uploaded_v1(word: *mut u32);
    fn wombatvi_wsg_skip_record_v1(word: *const u32, baking: i32) -> i32;
}

/// The generation state of one staging buffer.
#[derive(Debug)]
pub(crate) struct Generation(AtomicU32);

// SAFETY (every call below): the pointer is the address of this
// `AtomicU32`, 4-byte aligned and alive for the call; the C side accesses it
// only through C11 atomics of the same size, as Rust atomics do.
impl Generation {
    pub(crate) const fn new() -> Self {
        Self(AtomicU32::new(NEW))
    }

    pub(crate) fn bits(&self) -> u32 {
        unsafe { wombatvi_wsg_load_v1(self.0.as_ptr()) }
    }

    pub(crate) fn uploaded(&self) -> bool {
        self.bits() & UPLOADED != 0
    }

    #[cfg(feature = "diagnostics")]
    pub(crate) fn dirty(&self) -> bool {
        self.bits() & DIRTY != 0
    }

    /// Changed, or to be detiled again: published by the next claim.
    pub(crate) fn mark_dirty(&self) {
        unsafe { wombatvi_wsg_mark_dirty_v1(self.0.as_ptr()) }
    }

    /// A detile was refused or failed part-way: nothing is published.
    pub(crate) fn detile_failed(&self) {
        unsafe { wombatvi_wsg_detile_failed_v1(self.0.as_ptr()) }
    }

    /// A detile wrote every held subresource.
    pub(crate) fn detile_complete(&self) {
        unsafe { wombatvi_wsg_detile_complete_v1(self.0.as_ptr()) }
    }

    /// Whether this submission's prelude copies the staging buffer into the
    /// host texture: `Some(first upload)`, or `None` (nothing new, or the
    /// generation is incomplete). One of any racing claims wins.
    pub(crate) fn claim(&self) -> Option<bool> {
        match unsafe { wombatvi_wsg_claim_v1(self.0.as_ptr()) } {
            1 => Some(true),
            0 => Some(false),
            _ => None,
        }
    }

    /// Uploaded outside a claim (recorded at sampling, or an upload-ahead job).
    pub(crate) fn published(&self) {
        unsafe { wombatvi_wsg_published_v1(self.0.as_ptr()) }
    }

    /// A movie plane uploaded from its own buffer (`dirty` left as it is).
    pub(crate) fn plane_uploaded(&self) {
        unsafe { wombatvi_wsg_uploaded_v1(self.0.as_ptr()) }
    }

    /// At record time: whether the list leaves the upload out.
    pub(crate) fn skip_record(&self, baking: bool) -> bool {
        unsafe { wombatvi_wsg_skip_record_v1(self.0.as_ptr(), i32::from(baking)) != 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The C state machine through the Rust wrapper, the sequences of the
    /// callers (full table: `staging_generation_check`).
    #[test]
    fn claims_follow_the_generations() {
        let g = Generation::new();
        assert!(!g.skip_record(false));
        assert_eq!(g.claim(), Some(true));
        assert_eq!(g.claim(), None);
        assert!(g.skip_record(false));
        assert!(!g.skip_record(true));
        g.mark_dirty();
        g.detile_failed();
        assert_eq!(g.bits(), UPLOADED | INCOMPLETE);
        assert_eq!(g.claim(), None);
        assert!(g.skip_record(true));
        g.mark_dirty();
        g.detile_complete();
        assert_eq!(g.claim(), Some(false));
        g.mark_dirty();
        g.published();
        assert_eq!(g.bits(), UPLOADED);
        let p = Generation(AtomicU32::new(0));
        p.plane_uploaded();
        assert!(p.uploaded());
    }

    /// Racing claims of one generation: exactly one publishes it.
    #[test]
    fn one_of_racing_claims_wins() {
        let g = std::sync::Arc::new(Generation::new());
        for _ in 0..200 {
            g.mark_dirty();
            let wins: usize = (0..4)
                .map(|_| {
                    let g = g.clone();
                    std::thread::spawn(move || usize::from(g.claim().is_some()))
                })
                .collect::<Vec<_>>()
                .into_iter()
                .map(|t| t.join().unwrap())
                .sum();
            assert_eq!(wins, 1);
        }
    }
}
