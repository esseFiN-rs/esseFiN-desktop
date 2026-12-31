//! mpv's library, which the programs for Windows and the Mac have inside themselves. So they play
//! videos wherever they lie: put there by the installer, by an update, or as they were downloaded.

use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::Context as _;

/// The library and the others it needs, each packed by itself.
struct Packed {
    /// What tells it from that of another version.
    mark: &'static str,
    /// The name of the one that is mpv.
    library: &'static str,
    files: &'static [(&'static str, &'static [u8])],
}

/// The library, unpacked into `folder` with all it needs, as far as that is not there yet.
///
/// Nothing else is touched there but the libraries of other versions: this is among the program's
/// folders, and on Windows the user's own files for mpv are too.
fn unpacked(packed: &Packed, folder: &Path) -> anyhow::Result<PathBuf> {
    let own = folder.join(packed.mark);
    for (name, xz) in packed.files {
        let file = own.join(name);
        if file.is_file() {
            continue;
        }
        std::fs::create_dir_all(&own).with_context(|| own.display().to_string())?;
        // It gets its name when it is whole. (Two may do this at the same time.)
        let part = own.join(format!("{}.part", std::process::id()));
        let written = write(xz, &part).and_then(|()| Ok(std::fs::rename(&part, &file)?));
        if let Err(e) = written {
            _ = std::fs::remove_file(&part);
            // The other one was quicker, and uses it already.
            if !file.is_file() {
                return Err(e.context(file.display().to_string()));
            }
        }
    }
    for old in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = old.file_name();
        if name != packed.mark && name.to_str().is_some_and(is_mark) {
            // (Where it is still used it stays until next time.)
            _ = std::fs::remove_dir_all(old.path());
        }
    }
    Ok(own.join(packed.library))
}

fn write(xz: &[u8], to: &Path) -> anyhow::Result<()> {
    let mut file = std::fs::File::create(to)?;
    let mut reader = lzma_rust2::XzReader::new(xz, false);
    let mut piece = vec![0; 1 << 20];
    loop {
        let n = reader.read(&mut piece)?;
        if n == 0 {
            break;
        }
        std::io::Write::write_all(&mut file, &piece[..n])?;
    }
    Ok(file.sync_all()?)
}

/// As `build.rs` makes them.
fn is_mark(name: &str) -> bool {
    name.len() == 16 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Lets the player use it. It is unpacked right away, so that the first film need not wait for it.
#[cfg(brings_mpv)]
pub fn bring(cache: &Path) {
    use std::sync::OnceLock;
    static PACKED: Packed = include!(concat!(env!("OUT_DIR"), "/library.rs"));
    static LIBRARY: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    let folder = cache.join("library");
    let library = move || {
        let made = || {
            #[cfg(windows)]
            vulkan(&folder)?;
            unpacked(&PACKED, &folder)
        };
        LIBRARY.get_or_init(|| made().map_err(|e| format!("{e:#}"))).clone().map_err(anyhow::Error::msg)
    };
    let first = library.clone();
    std::thread::spawn(move || {
        if let Err(e) = first() {
            log::warn!("mpv's library: {e:#}");
        }
    });
    essefin_engine::program::bring_mpv(library);
}

/// (This one was built without: `ESSEFIN_MPV` in `build.rs`.)
#[cfg(all(any(windows, target_os = "macos"), not(brings_mpv)))]
pub fn bring(_: &Path) {}

/// Sees to it that there is a vulkan-1.dll, see `packaging/windows/no-vulkan.rs`.
#[cfg(all(windows, brings_mpv))]
fn vulkan(folder: &Path) -> anyhow::Result<()> {
    use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library};
    const NAME: &str = "vulkan-1.dll";
    static NONE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vulkan-1.dll"));
    // SAFETY: the system's own, or the one below, which does nothing when it is loaded.
    if let Ok(there) = unsafe { Library::load_with_flags(NAME, LOAD_LIBRARY_SEARCH_SYSTEM32) } {
        std::mem::forget(there);
        return Ok(());
    }
    log::info!("this computer has no Vulkan");
    let ours = folder.join("no-vulkan").join(NAME);
    if std::fs::read(&ours).ok().as_deref() != Some(NONE) {
        std::fs::create_dir_all(folder.join("no-vulkan"))?;
        std::fs::write(&ours, NONE).with_context(|| ours.display().to_string())?;
    }
    // Whoever asks for one of this name gets it from now on.
    std::mem::forget(unsafe { Library::new(&ours) }.with_context(|| ours.display().to_string())?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "as mpv's library would be", packed by `xz`.
    const XZ: &[u8] = include_bytes!("../../tests/library.xz");
    const NEW: Packed = Packed { mark: "00112233445566ff", library: "libmpv", files: &[("libass", XZ), ("libmpv", XZ)] };

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("essefin-library-{name}-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn it_is_unpacked_once_with_all_it_needs() {
        let folder = folder("once");
        let library = unpacked(&NEW, &folder).unwrap();
        assert_eq!(library, folder.join("00112233445566ff/libmpv"));
        let own = library.parent().unwrap();
        for name in ["libass", "libmpv"] {
            assert_eq!(std::fs::read_to_string(own.join(name)).unwrap(), "as mpv's library would be");
        }
        assert_eq!(std::fs::read_dir(own).unwrap().count(), 2, "nothing is left over");
        std::fs::write(&library, "the same file").unwrap();
        // Somebody cleaned up, but not everything.
        std::fs::remove_file(own.join("libass")).unwrap();
        assert_eq!(std::fs::read_to_string(unpacked(&NEW, &folder).unwrap()).unwrap(), "the same file");
        assert!(own.join("libass").is_file());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn that_of_another_version_goes_and_everything_else_stays() {
        let folder = folder("versions");
        let old = folder.join("ffffffffffffffff");
        for d in [&old, &folder.join("mpv"), &folder.join("no-vulkan")] {
            std::fs::create_dir_all(d).unwrap();
            std::fs::write(d.join("mpv.conf"), "").unwrap();
        }
        unpacked(&NEW, &folder).unwrap();
        assert!(!old.exists());
        assert!(folder.join("mpv/mpv.conf").exists() && folder.join("no-vulkan/mpv.conf").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn half_of_it_never_gets_its_name() {
        let folder = folder("half");
        const HALF: &[u8] = XZ.split_at(XZ.len() - 20).0;
        let half = Packed { files: &[("libmpv", HALF)], ..NEW };
        assert!(unpacked(&half, &folder).is_err());
        assert_eq!(std::fs::read_dir(folder.join(NEW.mark)).unwrap().count(), 0);
        assert!(unpacked(&NEW, &folder).is_ok(), "the next time it works");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
