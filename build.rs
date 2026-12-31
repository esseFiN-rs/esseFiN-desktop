//! Puts the icon, name and version into the Windows program. Other systems
//! keep theirs beside the program, in files under `packaging/`.
//!
//! Puts mpv's library into the programs for Windows and the Mac, if
//! `ESSEFIN_MPV` names the folder with what `packaging/windows/fetch-mpv.py` or
//! `packaging/macos/fetch-mpv.py` made. Without, the program looks for one
//! beside itself and in the system.

use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hasher as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

/// The library itself, for each system that is brought one.
const WINDOWS: &str = "libmpv-2.dll";
const MAC: &str = "libmpv.2.dylib";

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
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("set by Cargo"));
    let mpv = env::var_os("ESSEFIN_MPV").map(PathBuf::from);
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("windows") => {}
        Ok("macos") => {
            if let Some(folder) = mpv {
                bring_mpv(MAC, &folder, &out);
            }
            return;
        }
        _ => return,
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
    let filled_in = out.join("essefin.rc");
    fs::write(&filled_in, resources).expect("the build folder is writable");
    fs::copy(ICON, out.join("essefin.ico")).expect("the icon can be copied");
    embed_resource::compile(&filled_in, embed_resource::NONE)
        .manifest_required()
        .expect("the Windows resource compiler accepts essefin.rc");

    if let Some(folder) = mpv {
        bring_mpv(WINDOWS, &folder, &out);
        no_vulkan(&out);
    }
}

/// `src/system/library.rs` takes it from here: every packed file of the folder.
fn bring_mpv(library: &str, folder: &Path, out: &Path) {
    let folder = std::path::absolute(folder).expect("a path");
    println!("cargo::rerun-if-changed={}", folder.display());
    let listed = fs::read_dir(&folder).unwrap_or_else(|e| panic!("ESSEFIN_MPV: {}: {e}", folder.display()));
    let mut files: Vec<_> = listed.map(|f| f.expect("the folder is readable").path()).filter(|f| f.extension().is_some_and(|e| e == "xz")).collect();
    files.sort();
    let names: Vec<_> = files.iter().map(|f| f.file_stem().and_then(|n| n.to_str()).expect("a plain name")).collect();
    assert!(names.contains(&library), "ESSEFIN_MPV: {} has no {library}.xz", folder.display());

    // Tells it from that of another version.
    let mut mark = DefaultHasher::new();
    let mut list = String::new();
    for (file, name) in files.iter().zip(&names) {
        println!("cargo::rerun-if-changed={}", file.display());
        mark.write(name.as_bytes());
        mark.write(&fs::read(file).unwrap_or_else(|e| panic!("{}: {e}", file.display())));
        writeln!(list, "({name:?}, include_bytes!({:?})),", file.to_str().expect("a plain path")).expect("room for it");
    }
    let mark = mark.finish();
    let packed = format!("Packed {{ mark: \"{mark:016x}\", library: {library:?}, files: &[\n{list}] }}\n");
    fs::write(out.join("library.rs"), packed).expect("the build folder is writable");
    println!("cargo::rustc-cfg=brings_mpv");
}

/// The file that `src/system/library.rs` puts in the place of a missing vulkan-1.dll.
fn no_vulkan(out: &Path) {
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
}
