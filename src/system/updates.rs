//! Which releases the program is updated from, and how it goes over to a new version.

use std::path::{Path, PathBuf};

use essefin_engine::preferences::updates::by_itself;
use essefin_engine::runtime;
use essefin_engine::settings::desktop::DesktopSettings;
use essefin_engine::updates::{self, Program, Updates, on_github};
use gpui_kit::{App, Global};

const REPOSITORY: &str = "esseFiN-rs/esseFiN-desktop";
pub const PAGE: &str = "https://github.com/esseFiN-rs/esseFiN-desktop/releases";
/// The start comes first.
const AFTER_START: std::time::Duration = std::time::Duration::from_secs(5);
/// Where the Windows installer lists the program among the installed apps: its `AppId` in
/// `packaging/windows/essefin.iss`, and `_is1` from Inno Setup.
#[cfg(any(windows, test))]
pub const LISTED: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{F5FA147E-2D1C-4502-B19E-9B189219E39D}_is1";

/// What the release workflow calls the bare program for this system.
fn file() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("essefin-linux-x86_64"),
        ("macos", "aarch64") => Some("essefin-macos-arm64"),
        ("windows", "x86_64") => Some("essefin-windows-x86_64.exe"),
        _ => None,
    }
}

pub fn find(cache: &Path) -> Updates {
    let releases = on_github(REPOSITORY);
    // For trying all of it without publishing anything. A released program always asks GitHub.
    #[cfg(debug_assertions)]
    let releases = std::env::var("ESSEFIN_UPDATE_URL").unwrap_or(releases);
    let program = Program { releases, name: crate::NAME.into(), version: env!("CARGO_PKG_VERSION").into(), file: file(), folder: cache.join("update") };
    let exe = updates::own_file().inspect_err(|e| log::info!("this copy is not updated from here: {e:#}")).ok();
    Updates::new(program, exe)
}

/// At the very start: a version that waits goes in, and else a newer one is looked for. True: the
/// new version was started, and this one has nothing to do any more.
pub fn begin(updates: &Updates, settings: &DesktopSettings) -> bool {
    if let Some(exe) = updates.exe() {
        updates::clean_up(exe);
    }
    #[cfg(windows)]
    if let Err(e) = list_version() {
        log::warn!("the version in the list of installed apps: {e:#}");
    }
    if !by_itself(settings) {
        return false;
    }
    let started = updates.put_in().and_then(|new| match updates.exe() {
        Some(exe) if new => Ok(updates::start(exe).map(|()| true)?),
        _ => Ok(false),
    });
    match started {
        Ok(true) => return true,
        Ok(false) => {}
        Err(e) => log::warn!("update: {e:#}"),
    }
    let updates = updates.clone();
    runtime::handle().spawn(async move {
        tokio::time::sleep(AFTER_START).await;
        updates.look();
    });
    false
}

/// The installer wrote it, and an update since then replaced the program alone.
#[cfg(windows)]
fn list_version() -> anyhow::Result<()> {
    let mut access = windows_registry::CURRENT_USER.options();
    // None: this copy did not come from the installer.
    let Ok(entry) = access.read().write().open(LISTED) else { return Ok(()) };
    let exe = std::env::current_exe()?.canonicalize()?;
    let installed = Path::new(&entry.get_string("InstallLocation")?).canonicalize()?;
    let version = env!("CARGO_PKG_VERSION");
    // It may be about another copy than this one.
    if exe.parent() == Some(&installed) && entry.get_string("DisplayVersion")? != version {
        entry.set_string("DisplayVersion", version)?;
    }
    Ok(())
}

/// What is started when everything else of this run is over.
struct Again(PathBuf);

impl Global for Again {}

/// The program ends, because somebody wants the new version now, and comes again.
pub fn restart(updates: &Updates, cx: &mut App) {
    if let Some(exe) = updates.exe() {
        cx.set_global(Again(exe.to_owned()));
    }
    cx.quit();
}

/// To be called last of all.
pub fn start_again(cx: &mut App) {
    if let Some(Again(exe)) = cx.try_global::<Again>()
        && let Err(e) = updates::start(exe)
    {
        log::error!("the new version does not start: {e}");
    }
}
