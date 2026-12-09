fn main() {
    println!("cargo:rerun-if-changed=../../native/hle/registry.cpp");
    println!("cargo:rerun-if-changed=../../native/hle/registry.h");
    cc::Build::new()
        .cpp(true)
        .std("c++20")
        .file("../../native/hle/registry.cpp")
        .compile("wombatvi_hle_native");
}
