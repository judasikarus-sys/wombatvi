// wombatvi.exe exports `D3D12SDKVersion` and `D3D12SDKPath` (src/agility.rs):
// Direct3D 12 reads them from the process's executable to load Microsoft's
// newer runtime from `D3D12\` beside it (Windows 10). An executable exports
// nothing by itself, so the linker is told to. `d3d12.dll` is delay-loaded:
// imported the usual way it loads before `main`, and would read the version
// before `agility::match_d3d12_core` has set it (Windows 11 without the
// folder would then be asked for a runtime it does not have).
//
// The Git revision (and whether tracked files differed from it) is recorded
// for `src/identity.rs`, which prints it at the start of every run. Limit:
// this runs again on a commit, checkout or staged change, not on an unstaged
// edit, so "uncommitted changes" can be missed; the executable's SHA-256
// (also printed) is the exact identity.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKVersion,DATA");
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKPath,DATA");
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:d3d12.dll");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
        icon();
    }
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
    };
    let revision = git(&["rev-parse", "HEAD"]).unwrap_or_else(|| "unknown".to_owned());
    let dirty = match git(&["status", "--porcelain", "--untracked-files=no"]) {
        Some(s) if s.is_empty() => "0",
        Some(_) => "1",
        None => "?",
    };
    println!("cargo:rustc-env=VICTORY_GIT_REVISION={revision}");
    println!("cargo:rustc-env=VICTORY_GIT_DIRTY={dirty}");
    // A new commit, a staged change or a checkout runs this again.
    if let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        println!("cargo:rerun-if-changed={dir}/HEAD");
        println!("cargo:rerun-if-changed={dir}/index");
        if let Some(head) = git(&["symbolic-ref", "-q", "HEAD"]) {
            println!("cargo:rerun-if-changed={dir}/{head}");
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
}

/// res/wombatvi.ico as resource 1 (a resource script written to OUT_DIR) compiled with the Windows SDK's
/// rc.exe and linked into the executable. rc.exe is `RC` if set, else the
/// one on PATH, else the newest in the Windows 10/11 SDK's bin folder. None
/// found: a warning, and an executable without an icon (the windows then
/// keep the default one).
fn icon() {
    use std::path::PathBuf;
    println!("cargo:rerun-if-changed=res/wombatvi.ico");
    println!("cargo:rerun-if-env-changed=RC");
    let found = |name: &str| {
        std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths)
                .map(|p| p.join(name))
                .find(|p| p.is_file())
        })
    };
    let sdk = || {
        let kits = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
        let mut versions: Vec<PathBuf> = std::fs::read_dir(&kits)
            .ok()?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.join(r"x64\rc.exe").is_file())
            .collect();
        versions.sort();
        versions.pop().map(|p| p.join(r"x64\rc.exe"))
    };
    let Some(rc) = std::env::var_os("RC").map(PathBuf::from).or_else(|| found("rc.exe")).or_else(sdk) else {
        println!("cargo:warning=rc.exe not found (set RC): wombatvi.exe is built without its icon");
        return;
    };
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
    let dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let ico = manifest.join(r"res\wombatvi.ico");
    if !ico.is_file() {
        println!("cargo:warning={} not found: wombatvi.exe is built without its icon", ico.display());
        return;
    }
    // The resource script is written here, not kept in the repository
    // (`.rc` is not a type the asset policy allows).
    let script = dir.join("wombatvi.rc");
    let text = format!("1 ICON \"{}\"\n", ico.display().to_string().replace('\\', "\\\\"));
    if let Err(e) = std::fs::write(&script, text) {
        println!("cargo:warning={} not written ({e}): wombatvi.exe is built without its icon", script.display());
        return;
    }
    let out = dir.join("wombatvi.res");
    let status = std::process::Command::new(&rc)
        .args(["/nologo", "/fo"])
        .arg(&out)
        .arg(&script)
        .status();
    match status {
        Ok(s) if s.success() => println!("cargo:rustc-link-arg-bins={}", out.display()),
        other => println!("cargo:warning={} failed ({other:?}): wombatvi.exe is built without its icon", rc.display()),
    }
}
