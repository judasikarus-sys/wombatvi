//! AGILITY.TEST: every test executable of this crate (`cargo test`, any
//! features) asks Direct3D 12 for the Agility SDK runtime 1.620 from the
//! `D3D12` folder beside it, as wombatvi.exe does (apps/wombatvi/src/agility.rs).
//! Windows 10's built-in runtime stops at Shader Model 6.5 and refuses
//! the directly indexed descriptor heaps every translated shader uses; with
//! it, `host()` is `None` and the GPU tests pass without running.
//!
//! The exports are linker directives carried by this module's own object
//! (`.drectve`), so only executables that hold this module export them: the
//! examples and integration tests of the crate are linked without. `build.rs`
//! puts a verified `D3D12Core.dll` 1.620 in `deps\D3D12` beside the test
//! executables ([`deployed`] checks it was loaded).
#![allow(non_upper_case_globals)]

/// The Agility SDK version the tests ask for (= scripts/get-d3d12.ps1's).
pub(crate) const SDK: u32 = 620;

#[unsafe(no_mangle)]
#[used]
static D3D12SDKVersion: u32 = SDK;

#[repr(transparent)]
struct SdkPath(*const std::ffi::c_char);
// SAFETY: points to an immutable static C string.
unsafe impl Sync for SdkPath {}

#[unsafe(no_mangle)]
#[used]
static D3D12SDKPath: SdkPath = SdkPath(c".\\D3D12\\".as_ptr());

/// The exports, as `/EXPORT` directives to the linker in this object.
#[used]
#[unsafe(link_section = ".drectve")]
static EXPORTS: [u8; 56] = *b" /EXPORT:D3D12SDKVersion,DATA /EXPORT:D3D12SDKPath,DATA ";

/// Where Direct3D 12's core runtime was loaded from, once a device exists.
pub(crate) fn loaded_core() -> Option<std::path::PathBuf> {
    use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
    use windows::core::w;
    // SAFETY: a module name; the handle is only read.
    let module = unsafe { GetModuleHandleW(w!("D3D12Core.dll")) }.ok()?;
    let mut path = [0u16; 1024];
    // SAFETY: writes at most `path.len()` characters.
    let n = unsafe { GetModuleFileNameW(Some(module), &mut path) } as usize;
    (n > 0 && n < path.len()).then(|| std::path::PathBuf::from(String::from_utf16_lossy(&path[..n])))
}

/// The `D3D12\D3D12Core.dll` beside this test executable.
pub(crate) fn deployed() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join("D3D12").join("D3D12Core.dll"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Direct3D::*;
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::*;

    /// On a PC with a hardware adapter: the device runs Shader Model 6.6 or
    /// higher, makes a root signature with directly indexed descriptor heaps,
    /// and the runtime it uses is the deployed 1.620 one (on Windows 11 the
    /// built-in runtime may be as new: then it is used, which is fine).
    #[test]
    fn test_runtime_runs_shader_model_6_6_with_direct_heaps() {
        // SAFETY: plain DXGI and D3D12 creation and queries on our own objects.
        unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).expect("DXGI factory");
            let mut adapter = None;
            for i in 0.. {
                let Ok(a) = factory.EnumAdapters1(i) else { break };
                let desc = a.GetDesc1().expect("adapter description");
                if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0 {
                    adapter = Some(a);
                    break;
                }
            }
            let Some(adapter) = adapter else {
                eprintln!("test_runtime_runs_shader_model_6_6_with_direct_heaps: no hardware adapter, skipped");
                return;
            };
            let mut device: Option<ID3D12Device> = None;
            if let Err(e) = D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device) {
                panic!(
                    "no D3D12 device ({e}): the Agility SDK {SDK} runtime the test asks for is missing or refused. \
                     Deployed copy: {:?} (exists: {}). Set WOMBATVI_AGILITY_DIR to a folder with a Microsoft-signed \
                     D3D12Core.dll 1.{SDK}.x (scripts/get-d3d12.ps1) and rebuild.",
                    deployed(),
                    deployed().is_some_and(|p| p.exists())
                );
            }
            let device = device.expect("device");
            let mut model = D3D12_FEATURE_DATA_SHADER_MODEL { HighestShaderModel: D3D_SHADER_MODEL_6_6 };
            let asked =
                device.CheckFeatureSupport(D3D12_FEATURE_SHADER_MODEL, (&raw mut model).cast(), size_of_val(&model) as u32);
            let core = loaded_core();
            assert!(
                asked.is_ok() && model.HighestShaderModel.0 >= D3D_SHADER_MODEL_6_6.0,
                "highest shader model {:#x} < 6.6 with runtime {core:?}: the deployed Agility runtime ({:?}) was not used",
                model.HighestShaderModel.0,
                deployed()
            );
            let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
            device
                .CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS, (&raw mut options).cast(), size_of_val(&options) as u32)
                .expect("options");
            assert_eq!(options.ResourceBindingTier, D3D12_RESOURCE_BINDING_TIER_3, "directly indexed heaps need binding tier 3");
            assert!(crate::host::root_with_direct_heaps(&device), "a root signature with directly indexed heaps was refused");
            // The runtime in use: the deployed one when there is one.
            if let (Some(core), Some(deployed)) = (&core, deployed())
                && deployed.exists()
            {
                assert!(
                    core.to_string_lossy().eq_ignore_ascii_case(&deployed.to_string_lossy()) || core.canonicalize().ok() == deployed.canonicalize().ok(),
                    "Direct3D 12 loaded {core:?}, not the deployed {deployed:?}"
                );
            }
            eprintln!(
                "test runtime: {core:?}, shader model {:#x}, binding tier 3, direct heaps",
                model.HighestShaderModel.0
            );
        }
    }
}
