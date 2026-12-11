// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2026 WOMBATVI contributors
//
//! TEXTURE.NUKE P0.5: a command list's recording pins through the C17 pin
//! set (`native/retire_queue/pin_set.c`, in `wombatvi_descriptor_live`).
//! The set owns one reference to each object the list's commands name
//! (pipelines, root signatures, heaps, upload buffers) and releases them in
//! pin order when the list is reset, which happens only after its last
//! submission finished. The Rust `Vec<IUnknown>`/`Vec<ID3D12Resource>` this
//! replaces is in Git history.

use std::ffi::c_void;

use windows::core::{IUnknown, Interface};

const OK: i32 = 0;

type Release = unsafe extern "C" fn(*mut c_void);

#[link(name = "wombatvi_descriptor_live", kind = "raw-dylib")]
unsafe extern "C" {
    fn wombatvi_wps_create_v1() -> *mut c_void;
    fn wombatvi_wps_pin_v1(set: *mut c_void, object: *mut c_void, release: Release) -> i32;
    fn wombatvi_wps_release_all_v1(set: *mut c_void) -> u64;
    fn wombatvi_wps_count_v1(set: *const c_void) -> u64;
    fn wombatvi_wps_destroy_v1(set: *mut c_void);
}

/// Releases one COM reference (any interface: `Release` is the same slot).
unsafe extern "C" fn release_com(object: *mut c_void) {
    // SAFETY: the reference `into_raw` gave up, released once.
    drop(unsafe { IUnknown::from_raw(object) });
}

/// The pins of one recording. Made empty (no native set until the first
/// pin); dropping it releases every pinned object.
pub(super) struct Pins {
    set: *mut c_void,
}

impl Default for Pins {
    fn default() -> Self {
        Pins { set: std::ptr::null_mut() }
    }
}

// SAFETY: the set is owned by this value alone and used only through `&mut`
// (or `&` for the count); it has no thread affinity.
unsafe impl Send for Pins {}

impl Pins {
    /// Keeps one reference to `object` until the pins are dropped.
    pub(super) fn pin<I: Interface>(&mut self, object: I) {
        let raw = object.into_raw();
        // SAFETY: `raw` is an owned COM reference; `release_com` releases it.
        unsafe { self.pin_raw(raw, release_com) }
    }

    /// Takes over `object`, released by `release` when the pins drop.
    ///
    /// # Safety
    /// `release(object)` must be sound to call once, from any thread.
    pub(super) unsafe fn pin_raw(&mut self, object: *mut c_void, release: Release) {
        if self.set.is_null() {
            // SAFETY: plain constructor.
            self.set = unsafe { wombatvi_wps_create_v1() };
        }
        // SAFETY: a set from create (or null, which the call refuses).
        let status = if self.set.is_null() { -3 } else { unsafe { wombatvi_wps_pin_v1(self.set, object, release) } };
        if status != OK {
            // Releasing now could free what a recorded command names: keep
            // it (leak) rather than release it early.
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                tracing::error!(status, "recording pins: the native pin set refused an object; it is kept for good");
            });
        }
    }

    /// How many objects are pinned.
    pub(super) fn len(&self) -> u64 {
        if self.set.is_null() {
            0
        } else {
            // SAFETY: a set from create.
            unsafe { wombatvi_wps_count_v1(self.set) }
        }
    }

    /// Releases every pinned object (in pin order) and keeps the set's
    /// storage for the next recording.
    pub(super) fn release_all(&mut self) {
        if !self.set.is_null() {
            // SAFETY: a set from create.
            unsafe { wombatvi_wps_release_all_v1(self.set) };
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Drop for Pins {
    fn drop(&mut self) {
        if !self.set.is_null() {
            // SAFETY: a set from create, destroyed once; it releases what it holds.
            unsafe { wombatvi_wps_destroy_v1(self.set) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static LOG: Mutex<Vec<usize>> = Mutex::new(Vec::new());

    unsafe extern "C" fn note(object: *mut c_void) {
        LOG.lock().unwrap().push(object as usize);
    }

    #[test]
    fn pins_are_released_once_in_pin_order_when_dropped() {
        LOG.lock().unwrap().clear();
        let mut pins = Pins::default();
        assert!(pins.is_empty());
        for i in 1..=1000usize {
            // SAFETY: `note` only records the value.
            unsafe { pins.pin_raw(i as *mut c_void, note) };
        }
        assert_eq!(pins.len(), 1000);
        assert!(LOG.lock().unwrap().is_empty(), "nothing is released while pinned");
        drop(pins);
        assert_eq!(*LOG.lock().unwrap(), (1..=1000).collect::<Vec<_>>());
    }

    #[test]
    fn com_references_are_held_and_given_back() {
        // A COM object that needs no device: DXGI's factory.
        let factory: windows::Win32::Graphics::Dxgi::IDXGIFactory1 =
            unsafe { windows::Win32::Graphics::Dxgi::CreateDXGIFactory1() }.unwrap();
        let count = |f: &windows::Win32::Graphics::Dxgi::IDXGIFactory1| {
            // SAFETY: AddRef then Release; returns the count after Release.
            unsafe {
                let raw = f.as_raw();
                let vtable = *(raw as *const *const windows::core::IUnknown_Vtbl);
                ((*vtable).AddRef)(raw);
                ((*vtable).Release)(raw)
            }
        };
        let before = count(&factory);
        let mut pins = Pins::default();
        for _ in 0..5 {
            pins.pin(factory.clone());
        }
        assert_eq!(count(&factory), before + 5);
        drop(pins);
        assert_eq!(count(&factory), before);
    }

    /// Cost of pinning and releasing one recording's objects, native set
    /// against the replaced `Vec` (container mechanics only: the release
    /// function is a no-op in both, the COM reference count is the same
    /// either way). `cargo test --release -p wombatvi-gpu --lib pins_cost --
    /// --ignored --nocapture`.
    #[test]
    #[ignore]
    fn pins_cost() {
        unsafe extern "C" fn nothing(_: *mut c_void) {}
        const N: usize = 64; // objects one list typically pins
        const ROUNDS: usize = 200_000;
        let best = |f: &mut dyn FnMut()| {
            (0..5)
                .map(|_| {
                    let t = std::time::Instant::now();
                    f();
                    t.elapsed().as_nanos() as f64 / (N * ROUNDS) as f64
                })
                .fold(f64::MAX, f64::min)
        };
        let native = best(&mut || {
            for _ in 0..ROUNDS {
                let mut pins = Pins::default();
                for i in 1..=N {
                    // SAFETY: no-op release.
                    unsafe { pins.pin_raw(std::hint::black_box(i as *mut c_void), nothing) };
                }
                drop(std::hint::black_box(pins));
            }
        });
        // The same set reused (release_all keeps its storage).
        let mut reused = Pins::default();
        let native_reused = best(&mut || {
            for _ in 0..ROUNDS {
                for i in 1..=N {
                    // SAFETY: no-op release.
                    unsafe { reused.pin_raw(std::hint::black_box(i as *mut c_void), nothing) };
                }
                reused.release_all();
            }
        });
        let rust = best(&mut || {
            for _ in 0..ROUNDS {
                let mut kept: Vec<(*mut c_void, Release)> = Vec::new();
                for i in 1..=N {
                    kept.push((std::hint::black_box(i as *mut c_void), nothing));
                }
                for (o, r) in std::hint::black_box(kept) {
                    // SAFETY: no-op.
                    unsafe { r(o) };
                }
            }
        });
        // With real COM references (AddRef at pin, Release at reset), as
        // production pins them.
        let factory: windows::Win32::Graphics::Dxgi::IDXGIFactory1 =
            unsafe { windows::Win32::Graphics::Dxgi::CreateDXGIFactory1() }.unwrap();
        let mut com_pins = Pins::default();
        let native_com = best(&mut || {
            for _ in 0..ROUNDS {
                for _ in 0..N {
                    com_pins.pin(factory.clone());
                }
                com_pins.release_all();
            }
        });
        let rust_com = best(&mut || {
            for _ in 0..ROUNDS {
                let mut kept: Vec<IUnknown> = Vec::new();
                for _ in 0..N {
                    kept.push(factory.cast::<IUnknown>().unwrap());
                }
                drop(std::hint::black_box(kept));
            }
        });
        println!("pins_cost COM: native reused {native_com:.2} ns/object, replaced Rust (cast + Vec) {rust_com:.2} ns/object");
        println!(
            "pins_cost: native new set {native:.2} ns/object, native reused {native_reused:.2} ns/object, Rust Vec {rust:.2} ns/object"
        );
    }
}
