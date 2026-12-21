//! Compiles the thin C layer over libvpx (`src/vp9.c`) and links libvpx, which
//! nix/libvpx.nix builds: `CRM_CHAT_VPX_LIB` and `CRM_CHAT_VPX_INCLUDE`, or
//! the same with the target's name (`CRM_CHAT_VPX_LIB_aarch64_linux_android`).

use std::env;

fn main() {
    println!("cargo:rerun-if-changed=src/vp9.c");
    if env::var("CARGO_CFG_TARGET_FAMILY").is_ok_and(|family| family.contains("wasm")) {
        return;
    }
    let target = env::var("TARGET").expect("TARGET").replace('-', "_");
    let host = env::var("HOST").expect("HOST").replace('-', "_");
    let setting = |name: &str| {
        let own = format!("{name}_{target}");
        println!("cargo:rerun-if-env-changed={own}");
        println!("cargo:rerun-if-env-changed={name}");
        env::var(&own)
            .ok()
            .or_else(|| (target == host).then(|| env::var(name).ok()).flatten())
            .unwrap_or_else(|| panic!("{own} is not set: build in `nix develop` (nix/libvpx.nix)"))
    };
    let library = setting("CRM_CHAT_VPX_LIB");
    let include = setting("CRM_CHAT_VPX_INCLUDE");
    cc::Build::new()
        .file("src/vp9.c")
        .include(include)
        // Its checks of the C library need it, and tests encode video, too.
        .opt_level(2)
        .warnings(true)
        .compile("crm_chat_vp9");
    println!("cargo:rustc-link-search=native={library}");
    println!("cargo:rustc-link-lib=static=vpx");
    println!("cargo:rustc-link-lib=m");
}
