//! mpv's library, which the Windows program has inside itself. So it plays videos wherever it lies:
//! put there by the installer, by an update, or as it was downloaded.

use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::Context as _;

const NAME: &str = "libmpv-2.dll";

/// Packed, and what tells it from that of another version.
struct Packed {
    mark: &'static str,
    xz: &'static [u8],
}

/// The library, unpacked into `folder` if it is not there yet.
///
/// Nothing else is touched there but the libraries of other versions: this is among the program's
/// folders, and on Windows the user's own files for mpv are too.
fn unpacked(packed: &Packed, folder: &Path) -> anyhow::Result<PathBuf> {
    let own = folder.join(packed.mark);
    let library = own.join(NAME);
    if !library.is_file() {
        std::fs::create_dir_all(&own).with_context(|| own.display().to_string())?;
        // It gets its name when it is whole. (Two may do this at the same time.)
        let part = own.join(format!("{}.part", std::process::id()));
        let written = write(packed.xz, &part).and_then(|()| Ok(std::fs::rename(&part, &library)?));
        if let Err(e) = written {
            _ = std::fs::remove_file(&part);
            // The other one was quicker, and uses it already.
            if !library.is_file() {
                return Err(e.context(library.display().to_string()));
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
    Ok(library)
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
    static PACKED: Packed = Packed { mark: env!("ESSEFIN_MPV_MARK"), xz: include_bytes!(env!("ESSEFIN_MPV_XZ")) };
    static LIBRARY: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    let folder = cache.join("library");
    let library = move || {
        let made = || vulkan(&folder).and_then(|()| unpacked(&PACKED, &folder)).map_err(|e| format!("{e:#}"));
        LIBRARY.get_or_init(made).clone().map_err(anyhow::Error::msg)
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
#[cfg(all(windows, not(brings_mpv)))]
pub fn bring(_: &Path) {}

/// Sees to it that there is a vulkan-1.dll, see `packaging/windows/no-vulkan.rs`.
#[cfg(brings_mpv)]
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
    const NEW: Packed = Packed { mark: "00112233445566ff", xz: XZ };

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("essefin-library-{name}-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn it_is_unpacked_once() {
        let folder = folder("once");
        let library = unpacked(&NEW, &folder).unwrap();
        assert_eq!(library, folder.join("00112233445566ff/libmpv-2.dll"));
        assert_eq!(std::fs::read_to_string(&library).unwrap(), "as mpv's library would be");
        assert_eq!(std::fs::read_dir(library.parent().unwrap()).unwrap().count(), 1, "nothing is left over");
        std::fs::write(&library, "the same file").unwrap();
        assert_eq!(std::fs::read_to_string(unpacked(&NEW, &folder).unwrap()).unwrap(), "the same file");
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
        let half = Packed { mark: NEW.mark, xz: &XZ[..XZ.len() - 20] };
        assert!(unpacked(&half, &folder).is_err());
        assert_eq!(std::fs::read_dir(folder.join(NEW.mark)).unwrap().count(), 0);
        assert!(unpacked(&NEW, &folder).is_ok(), "the next time it works");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
