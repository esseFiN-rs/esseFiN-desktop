//! Puts the icon, name and version into the Windows program. Other systems
//! keep theirs beside the program, in files under `packaging/`.
//!
//! Puts mpv's library into it too, if `ESSEFIN_MPV` names the folder with what
//! `packaging/windows/fetch-mpv.py` made. Without, the program looks for a
//! libmpv-2.dll beside itself.

use std::hash::{DefaultHasher, Hasher as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

const TEMPLATE: &str = "packaging/windows/essefin.rc";
const ICON: &str = "packaging/windows/essefin.ico";
const NO_VULKAN: &str = "packaging/windows/no-vulkan.rs";

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={TEMPLATE}");
    println!("cargo::rerun-if-changed={ICON}");
    println!("cargo::rerun-if-changed={NO_VULKAN}");
    println!("cargo::rerun-if-env-changed=ESSEFIN_MPV");
    println!("cargo::rustc-check-cfg=cfg(brings_mpv)");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    // Windows wants the version as four plain numbers, and as text, which can
    // say "-beta" too.
    let [major, minor, patch] =
        ["MAJOR", "MINOR", "PATCH"].map(|part| env::var(format!("CARGO_PKG_VERSION_{part}")).expect("set by Cargo"));
    let version = env::var("CARGO_PKG_VERSION").expect("set by Cargo");
    let resources = fs::read_to_string(TEMPLATE)
        .expect("the resource template is readable")
        .replace("@NUMBERS@", &format!("{major},{minor},{patch},0"))
        .replace("@VERSION@", &version);

    // The icon goes beside it, where every resource compiler looks.
    let out = env::var_os("OUT_DIR").expect("set by Cargo");
    let filled_in = Path::new(&out).join("essefin.rc");
    fs::write(&filled_in, resources).expect("the build folder is writable");
    fs::copy(ICON, Path::new(&out).join("essefin.ico")).expect("the icon can be copied");
    embed_resource::compile(&filled_in, embed_resource::NONE)
        .manifest_required()
        .expect("the Windows resource compiler accepts essefin.rc");

    if let Some(folder) = env::var_os("ESSEFIN_MPV") {
        bring_mpv(Path::new(&folder), Path::new(&out));
    }
}

/// `src/system/library.rs` takes it from here.
fn bring_mpv(folder: &Path, out: &Path) {
    let packed = std::path::absolute(folder.join("libmpv-2.dll.xz")).expect("a path");
    println!("cargo::rerun-if-changed={}", packed.display());
    let content = fs::read(&packed).unwrap_or_else(|e| panic!("ESSEFIN_MPV: {}: {e}", packed.display()));
    // Tells it from that of another version.
    let mut mark = DefaultHasher::new();
    mark.write(&content);
    println!("cargo::rustc-env=ESSEFIN_MPV_MARK={:016x}", mark.finish());
    println!("cargo::rustc-env=ESSEFIN_MPV_XZ={}", packed.display());

    let rustc = env::var_os("RUSTC").map_or_else(|| PathBuf::from("rustc"), PathBuf::from);
    let mut compile = Command::new(rustc);
    compile.args(["--edition=2024", "--crate-type=cdylib", "--crate-name=vulkan_1", "-Cpanic=abort", "-Copt-level=s"]);
    // It needs nothing, not even the C library.
    compile.args(["-Clink-arg=/NOENTRY", "-Clink-arg=/NODEFAULTLIB", "--target"]).arg(env::var("TARGET").expect("set by Cargo"));
    let linker = env::var_os("RUSTC_LINKER").filter(|l| !l.is_empty());
    if let Some(linker) = linker {
        compile.arg("-C").arg(format!("linker={}", linker.display()));
    }
    let done = compile.arg(NO_VULKAN).arg("-o").arg(out.join("vulkan-1.dll")).status().expect("rustc runs");
    assert!(done.success(), "{NO_VULKAN} cannot be compiled");
    println!("cargo::rustc-cfg=brings_mpv");
}
