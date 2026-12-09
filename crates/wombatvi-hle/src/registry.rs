//! The table of everything we implement.

use std::sync::OnceLock;

use crate::modules;

/// One function we implement, under the name the title imports (`#n` for an
/// ordinal).
#[derive(Debug, Clone, Copy)]
pub struct HleExport {
    pub name: &'static str,
    pub address: usize,
}

/// A group of implementations and the DLL names they answer for.
#[derive(Debug)]
pub struct HleModule {
    /// Human-readable name, e.g. "kernel".
    pub name: &'static str,
    /// Lower-case DLL names served. A trailing `*` matches a prefix, which
    /// covers versioned API sets (`api-ms-win-core-libraryloader-l1-2-0.dll`).
    pub dlls: &'static [&'static str],
    pub exports: Vec<HleExport>,
}

#[cfg(test)]
impl HleModule {
    pub fn serves(&self, dll: &str) -> bool {
        let dll = dll.to_ascii_lowercase();
        self.dlls
            .iter()
            .any(|pattern| match pattern.strip_suffix('*') {
                Some(prefix) => dll.starts_with(prefix),
                None => dll == *pattern,
            })
    }
}

/// Declares an export whose Rust name equals the imported name.
#[macro_export]
macro_rules! hle_export {
    ($f:ident) => {
        $crate::HleExport {
            name: stringify!($f),
            address: $f as *const () as usize,
        }
    };
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Text {
    bytes: *const u8,
    size: usize,
}

impl Text {
    fn from_str(text: &str) -> Self {
        Self {
            bytes: text.as_ptr(),
            size: text.len(),
        }
    }
}

#[repr(C)]
struct Export {
    name: Text,
    address: usize,
}

#[repr(C)]
struct Module {
    name: Text,
    patterns: *const Text,
    pattern_count: usize,
    exports: *const Export,
    export_count: usize,
}

unsafe extern "C" {
    fn wombatvi_hle_init_v1(modules: *const Module, count: usize) -> std::ffi::c_int;
    fn wombatvi_hle_module_v1(dll: Text) -> usize;
    fn wombatvi_hle_module_name_v1(handle: usize, name: *mut Text) -> std::ffi::c_int;
    fn wombatvi_hle_module_export_v1(handle: usize, name: Text) -> usize;
    fn wombatvi_hle_allows_v1(dll: Text, allow: *const Text, count: usize) -> std::ffi::c_int;
    fn wombatvi_hle_resolve_v1(
        dll: Text,
        symbol: Text,
        allow: *const Text,
        count: usize,
        address: *mut usize,
    ) -> std::ffi::c_int;
}

fn initialize() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| {
        let modules = modules::all();
        let declarations: Vec<_> = modules
            .iter()
            .map(|module| {
                let patterns: Vec<_> =
                    module.dlls.iter().map(|p| Text::from_str(p)).collect();
                let exports: Vec<_> = module
                    .exports
                    .iter()
                    .map(|entry| Export {
                        name: Text::from_str(entry.name),
                        address: entry.address,
                    })
                    .collect();
                (Text::from_str(module.name), patterns, exports)
            })
            .collect();
        let native: Vec<_> = declarations
            .iter()
            .map(|(name, patterns, exports)| Module {
                name: *name,
                patterns: patterns.as_ptr(),
                pattern_count: patterns.len(),
                exports: exports.as_ptr(),
                export_count: exports.len(),
            })
            .collect();
        // SAFETY: Native code copies the tables and strings before returning.
        assert_eq!(unsafe { wombatvi_hle_init_v1(native.as_ptr(), native.len()) }, 1);
    });
}

pub fn serves(dll: &str) -> bool {
    module(dll).is_some()
}

pub(crate) fn module(dll: &str) -> Option<usize> {
    initialize();
    // SAFETY: The DLL name is borrowed only for the call.
    let handle = unsafe { wombatvi_hle_module_v1(Text::from_str(dll)) };
    (handle != 0).then_some(handle)
}

pub(crate) fn module_name(handle: usize) -> Option<&'static str> {
    initialize();
    let mut name = Text::from_str("");
    // SAFETY: Native code validates the handle and fills the output on success.
    if unsafe { wombatvi_hle_module_name_v1(handle, &mut name) } == 0 {
        return None;
    }
    // SAFETY: Native code owns this immutable copy of a Rust string for the process lifetime.
    Some(unsafe { std::str::from_utf8_unchecked(std::slice::from_raw_parts(name.bytes, name.size)) })
}

pub(crate) fn module_export(handle: usize, name: &str) -> usize {
    // SAFETY: Native code validates the handle and borrows the name only for the call.
    unsafe { wombatvi_hle_module_export_v1(handle, Text::from_str(name)) }
}

pub(crate) fn lookup(dll: &str, name: &str) -> Option<usize> {
    match route(dll, name, &[]) {
        Route::Guest(address) => Some(address),
        _ => None,
    }
}

pub(crate) fn allows(dll: &str, allow: &[String]) -> bool {
    let patterns: Vec<_> = allow.iter().map(|p| Text::from_str(p)).collect();
    // SAFETY: The strings and pattern table are borrowed only for the call.
    unsafe { wombatvi_hle_allows_v1(Text::from_str(dll), patterns.as_ptr(), patterns.len()) != 0 }
}

pub(crate) enum Route {
    Missing,
    Guest(usize),
    Host,
}

pub(crate) fn route(dll: &str, symbol: &str, allow: &[String]) -> Route {
    initialize();
    let patterns: Vec<_> = allow.iter().map(|p| Text::from_str(p)).collect();
    let mut address = 0;
    // SAFETY: Both strings, the pattern table and the output live through the call.
    let result = unsafe {
        wombatvi_hle_resolve_v1(
            Text::from_str(dll),
            Text::from_str(symbol),
            patterns.as_ptr(),
            patterns.len(),
            &mut address,
        )
    };
    match result {
        0 => Route::Missing,
        1 => Route::Guest(address),
        2 => Route::Host,
        _ => unreachable!("invalid native HLE resolver result"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_names_are_unique_per_dll_pattern() {
        for module in modules::all() {
            let mut names: Vec<_> = module.exports.iter().map(|e| e.name).collect();
            names.sort_unstable();
            let before = names.len();
            names.dedup();
            assert_eq!(
                before,
                names.len(),
                "duplicate export in module {}",
                module.name
            );
        }
    }

    #[test]
    fn native_addresses_match_reference_registration_order() {
        let modules = modules::all();
        for module in &modules {
            for pattern in module.dlls {
                let dll = pattern.replace('*', "l1-1-0.dll").to_ascii_uppercase();
                for export in &module.exports {
                    let expected = modules.iter().filter(|m| m.serves(&dll))
                        .flat_map(|m| &m.exports).find(|e| e.name == export.name)
                        .map(|e| e.address);
                    assert_eq!(lookup(&dll, export.name), expected, "{dll}: {}", export.name);
                }
                assert_eq!(lookup(&dll, "__missing_export__"), None);
            }
        }
    }

    #[test]
    fn api_set_prefix_matching() {
        let m = HleModule {
            name: "t",
            dlls: &["api-ms-win-core-libraryloader-*"],
            exports: vec![],
        };
        assert!(m.serves("API-MS-WIN-CORE-LIBRARYLOADER-L1-2-0.dll"));
        assert!(!m.serves("api-ms-win-core-file-l1-1-0.dll"));
    }
}
