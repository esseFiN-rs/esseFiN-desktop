//! `packaging/linux/install.sh` says what is missing here, and how to get it.
#![cfg(target_os = "linux")]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs, process};

const ARCH: &str = "NAME=\"Arch Linux\"\nID=arch\n";
const UBUNTU_24: &str = "ID=ubuntu\nID_LIKE=debian\nVERSION_ID=\"24.04\"\nUBUNTU_CODENAME=noble\n";
const MINT_21: &str = "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\nVERSION_ID=\"21.3\"\nUBUNTU_CODENAME=jammy\n";
const NOBARA: &str = "ID=nobara\nID_LIKE='rhel centos fedora'\n";
const TUMBLEWEED: &str = "ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n";

const ALL_THERE: &str = "\tlibxkbcommon.so.0 => /usr/lib/libxkbcommon.so.0 (0x1)\n\tlibxkbcommon-x11.so.0 => /usr/lib/libxkbcommon-x11.so.0 (0x2)\n\tlibxcb.so.1 => /usr/lib/libxcb.so.1 (0x3)\n";
const NO_X11: &str = "\tlibxkbcommon.so.0 => /usr/lib/libxkbcommon.so.0 (0x1)\n\tlibxkbcommon-x11.so.0 => not found\n\tlibxcb.so.1 => not found\n";
const TOO_OLD: &str = "./essefin: /lib/x86_64-linux-gnu/libc.so.6: version `GLIBC_2.35' not found (required by ./essefin)\n";
const MPV: &str = "\tlibmpv.so.2 (libc6,x86-64) => /usr/lib/libmpv.so.2\n";

/// A home, the unpacked archive, and tools that say what a test wants of this system.
struct Place(PathBuf);

impl Place {
    fn new(name: &str, release: &str, ldd: &str, ldconfig: &str) -> Self {
        let place = Self(env::temp_dir().join(format!("essefin-installer-{}-{name}", process::id())));
        let from = Path::new(env!("CARGO_MANIFEST_DIR"));
        for folder in ["home", "tools", "archive/icons"] {
            fs::create_dir_all(place.0.join(folder)).unwrap();
        }
        for (file, to) in [("packaging/linux/install.sh", "install.sh"), ("packaging/linux/essefin.desktop", "essefin.desktop")] {
            fs::copy(from.join(file), place.0.join("archive").join(to)).unwrap();
        }
        fs::write(place.0.join("archive/essefin"), "the program").unwrap();
        for icon in ["16.png", "24.png", "32.png", "48.png", "64.png", "128.png", "256.png", "512.png"] {
            fs::write(place.0.join("archive/icons").join(format!("essefin-{icon}")), "").unwrap();
        }
        fs::write(place.0.join("archive/icons/essefin.svg"), "").unwrap();
        fs::write(place.0.join("os-release"), release).unwrap();
        for (tool, says) in [("ldd", ldd), ("ldconfig", ldconfig), ("update-desktop-database", ""), ("gtk-update-icon-cache", "")] {
            let tool = place.0.join("tools").join(tool);
            fs::write(&tool, format!("#!/bin/sh\ncat <<'END'\n{says}END\n")).unwrap();
            fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        }
        place
    }

    fn install(&self) -> Output {
        let path = format!("{}:/usr/bin:/bin", self.0.join("tools").display());
        let mut sh = Command::new("sh");
        sh.arg(self.0.join("archive/install.sh")).env_clear();
        sh.env("PATH", path).env("HOME", self.0.join("home")).env("OS_RELEASE", self.0.join("os-release")).output().unwrap()
    }

    /// What it says when it did install.
    fn says(&self) -> String {
        let out = self.install();
        let said = String::from_utf8(out.stdout).unwrap();
        assert!(out.status.success(), "{said}{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stderr), "");
        assert!(self.0.join("home/.local/bin/essefin").exists());
        said
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn nothing_is_said_where_nothing_is_missing() {
    let said = Place::new("whole", ARCH, ALL_THERE, MPV).says();
    assert!(said.contains("esseFiN is installed. Start it"), "{said}");
    assert_eq!(said.lines().count(), 1, "{said}");
}

#[test]
fn it_names_what_the_program_cannot_start_without() {
    for (name, release, command) in [
        ("arch", ARCH, "sudo pacman -S libxkbcommon-x11 libxcb"),
        ("ubuntu", UBUNTU_24, "sudo apt install libxkbcommon-x11-0 libxcb1"),
        ("nobara", NOBARA, "sudo dnf install libxkbcommon-x11 libxcb"),
        ("suse", TUMBLEWEED, "sudo zypper install libxkbcommon-x11-0 libxcb1"),
    ] {
        let said = Place::new(name, release, NO_X11, MPV).says();
        assert!(said.contains("cannot start yet"), "{said}");
        assert!(!said.contains("Start it from"), "{said}");
        assert!(said.contains("libxkbcommon-x11.so.0") && said.contains("libxcb.so.1"), "{said}");
        assert!(said.lines().any(|l| l.trim() == command), "{command}: {said}");
        assert!(!said.contains("libmpv"), "{said}");
    }
}

#[test]
fn one_command_gets_all_of_it() {
    let said = Place::new("both", UBUNTU_24, NO_X11, "").says();
    assert!(said.contains("libmpv.so.2"), "{said}");
    assert!(said.lines().any(|l| l.trim() == "sudo apt install libxkbcommon-x11-0 libxcb1 libmpv2"), "{said}");
}

#[test]
fn without_mpv_it_starts_but_plays_nothing() {
    for (name, release, command) in [
        ("mpv-arch", ARCH, "sudo pacman -S mpv"),
        ("mpv-ubuntu", UBUNTU_24, "sudo apt install libmpv2"),
        ("mpv-nobara", NOBARA, "sudo dnf install mpv-libs"),
        ("mpv-suse", TUMBLEWEED, "sudo zypper install libmpv2"),
    ] {
        let said = Place::new(name, release, ALL_THERE, "").says();
        assert!(said.contains("Start it from") && said.contains("To play videos"), "{said}");
        assert!(said.lines().any(|l| l.trim() == command), "{command}: {said}");
    }
}

#[test]
fn an_unknown_system_hears_the_names_of_the_libraries() {
    let said = Place::new("unknown", "ID=void\n", NO_X11, "").says();
    for library in ["libxkbcommon-x11.so.0", "libxcb.so.1", "libmpv.so.2"] {
        assert!(said.contains(library), "{said}");
    }
    assert!(!said.contains("sudo"), "{said}");
}

#[test]
fn a_system_whose_mpv_is_too_old_gets_no_command_that_fails() {
    // (What it has is version 1.)
    let old = "\tlibmpv.so.1 (libc6,x86-64) => /usr/lib/x86_64-linux-gnu/libmpv.so.1\n";
    let said = Place::new("old-mpv", MINT_21, ALL_THERE, old).says();
    assert!(said.contains("Start it from"), "{said}");
    assert!(said.contains("older") && said.contains("Ubuntu 24.04") && said.contains("Linux Mint 22"), "{said}");
    assert!(!said.contains("libmpv2") && !said.contains("sudo"), "{said}");
    // The rest it can have.
    let said = Place::new("old-mpv-and-x11", MINT_21, NO_X11, old).says();
    assert!(said.lines().any(|l| l.trim() == "sudo apt install libxkbcommon-x11-0 libxcb1"), "{said}");
}

#[test]
fn a_system_that_is_too_old_is_left_as_it_was() {
    let place = Place::new("too-old", "ID=debian\nVERSION_ID=\"11\"\n", TOO_OLD, "");
    let out = place.install();
    assert_eq!(out.status.code(), Some(1));
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(said.contains("too old") && said.contains("glibc 2.35"), "{said}");
    assert!(said.contains("Nothing was installed"), "{said}");
    assert_eq!(fs::read_dir(place.0.join("home")).unwrap().count(), 0);
}
