#![recursion_limit = "256"]
// A released Windows build is a window, not a console program.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// Other systems show no video yet, so what belongs to it is not used there.
#![cfg_attr(not(any(target_os = "linux", target_os = "freebsd")), allow(dead_code))]

mod debug;
mod look;
mod notes;
mod pages;
mod places;
mod player;
mod shell;
mod shortcuts;
mod system;
mod together;
#[cfg(test)]
mod trial;
mod window;
mod words;

use essefin_engine::dictionaries::Dictionaries;
use essefin_engine::jellyfin::session::device_info;
use essefin_engine::jellyfin::sign_in::{Options, SignIn};
use essefin_engine::runtime;
use essefin_engine::settings::app::AppSettings;
use essefin_engine::settings::desktop::DesktopSettings;
use essefin_engine::settings::storage::Storage;
use gpui_kit::component::TitleBar;
use gpui_kit::*;

use look::material;
use look::pictures::Gallery;
use system::profile::{Profile, window_size};

/// The app's name to the operating system.
const APP_IDENTITY: &str = "io.github.essefin-rs.essefin";
/// What a Linux desktop finds the menu entry and the icon by.
const APP_ID: &str = "essefin";
const NAME: &str = "esseFiN";

/// Have the system's allocator give large blocks of memory back when they are freed.
///
/// glibc hands out a block above a threshold as memory of its own, which goes back to the system
/// when it is freed. But each time such a block is freed it raises that threshold, up to 32 MB,
/// and blocks below it come out of pools that it keeps for good, one for every thread. A
/// threshold that has been set stays where it is. At this one an unpacked picture is a block of
/// its own.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn give_large_blocks_back() {
    use std::ffi::c_int;
    const M_MMAP_THRESHOLD: c_int = -3;
    unsafe extern "C" {
        fn mallopt(param: c_int, value: c_int) -> c_int;
    }
    // SAFETY: it sets one number inside the allocator, before any other thread exists.
    unsafe {
        mallopt(M_MMAP_THRESHOLD, 256 * 1024);
    }
}

fn main() -> anyhow::Result<()> {
    // A new version is asked for this before it takes the place of the old one.
    if std::env::args_os().nth(1).is_some_and(|first| first == "--version") {
        println!("{NAME} {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    give_large_blocks_back();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    // Below this the web socket writes down every word of its greeting, the access token too.
    log::set_max_level(log::max_level().min(log::LevelFilter::Debug));
    let profile = Profile::find()?;
    // Before anything else of the engine is used.
    essefin_engine::program::set_up(NAME, env!("CARGO_PKG_VERSION"), profile.folders());
    let of_the_program = DesktopSettings::load_from_dir(&profile.config)?;
    essefin_engine::program::reach_servers(&of_the_program);
    let updates = system::updates::find(&profile.cache);
    if system::updates::begin(&updates, &of_the_program) {
        return Ok(());
    }
    #[cfg(any(windows, target_os = "macos"))]
    system::library::bring(&profile.cache);
    let storage = Storage::load_from_dir(&profile.config);
    let settings = AppSettings::new(storage.clone());
    let dictionaries = Dictionaries::new(settings.clone());
    dictionaries.start();
    let device = device_info(&storage, NAME, env!("CARGO_PKG_VERSION"));
    // For trying the app without asking the local network who is there.
    let look_for_servers = std::env::var_os("ESSEFIN_NO_SEARCH").is_none();
    let sign_in = SignIn::with(storage, profile.tokens, device, Options { look_for_servers, home_pages: Some(profile.cache.join("home")), ..Options::default() });
    let pictures = profile.cache.join("pictures");
    let desk = player::Desk {
        app: settings.clone(),
        settings: of_the_program,
        config: profile.config.clone(),
        folder: profile.data.clone(),
        cache: profile.cache.join("video"),
        dictionaries: dictionaries.clone(),
        pictures: dirs::picture_dir(),
        drawn: true,
        mpv: Vec::new(),
        bus: system::bus(),
    };
    gpui_kit::application().with_assets(look::assets::AppAssets).run(move |cx| {
        // Windows wants to know before the first window opens.
        cx.set_app_identity(APP_IDENTITY, NAME);
        gpui_kit::init(cx);
        cx.text_system()
            .add_fonts(vec![
                include_bytes!("../assets/fonts/Rubik-Regular.ttf").as_slice().into(),
                include_bytes!("../assets/fonts/Rubik-Medium.ttf").as_slice().into(),
                include_bytes!("../assets/fonts/Rubik-SemiBold.ttf").as_slice().into(),
                include_bytes!("../assets/fonts/Gabarito-Regular.ttf").as_slice().into(),
                include_bytes!("../assets/fonts/Gabarito-Medium.ttf").as_slice().into(),
                include_bytes!("../assets/fonts/Gabarito-SemiBold.ttf").as_slice().into(),
                include_bytes!("../assets/fonts/MaterialIcons-Regular.ttf").as_slice().into(),
                // Subtitles look like this.
                essefin_engine::video::subtitle_look::FONT.into(),
                essefin_engine::video::subtitle_look::JAPANESE_FONTS[0].into(),
                essefin_engine::video::subtitle_look::JAPANESE_FONTS[1].into(),
            ])
            .expect("bundled fonts load");
        shell::bind_keys(cx);
        Gallery::open(&pictures, settings.picture_store_mb(), cx);
        material::set_source(material::Source::Palette(settings.palette().1), settings.color_style(), settings.theme(), None, cx);
        shell::finish_at_the_end(sign_in.clone(), cx);
        shell::end_when(runtime::asked_to_end(), |cx| cx.quit(), cx);

        let window_bounds = match window_size(std::env::var("ESSEFIN_WINDOW").ok().as_deref()) {
            Some((width, height)) => WindowBounds::centered(None, size(px(width), px(height)), cx),
            None => window::opens(&desk.settings, cx),
        };
        let options = WindowOptions {
            window_bounds: Some(window_bounds),
            window_min_size: Some(window::LEAST),
            app_id: Some(APP_ID.into()),
            titlebar: Some(TitlebarOptions { title: Some(NAME.into()), ..TitleBar::title_bar_options() }),
            ..TitleBar::window_options()
        };
        gpui_kit::open_window(options, cx, move |window, cx| {
            let shell = cx.new(|cx| shell::Shell::new(settings, dictionaries, updates, sign_in, desk, window, cx));
            notes::over(shell, window, cx)
        }).detach_and_log_err(cx);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    // Not everything: GPUI has a `test` attribute of its own.
    use super::{APP_ID, APP_IDENTITY, NAME};

    fn packaging(file: &str) -> String {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging").join(file);
        std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
    }

    /// The installers and the app name the same things in two places.
    #[test]
    fn the_installers_agree_with_the_app() {
        let windows = packaging("windows/essefin.iss");
        let shortcuts: Vec<&str> = windows.lines().filter(|line| line.starts_with(r#"Name: "{auto"#)).collect();
        assert_eq!(shortcuts.len(), 2, "the Start menu and desktop shortcuts");
        for shortcut in shortcuts {
            assert!(shortcut.contains(r##"AppUserModelID: "{#AppIdentity}""##), "{shortcut}");
        }
        assert!(windows.contains(&format!(r##"#define AppIdentity "{APP_IDENTITY}""##)));
        assert!(packaging("macos/Info.plist").contains(&format!("<string>{APP_IDENTITY}</string>")));

        let listed = crate::system::updates::LISTED;
        let app = windows.lines().find_map(|line| line.strip_prefix("AppId={")).unwrap();
        assert!(listed.ends_with(&format!(r"\{app}_is1")), "{app}");
        let menu = packaging("linux/essefin.desktop");
        for line in [format!("Name={NAME}"), format!("StartupWMClass={APP_ID}"), format!("Icon={APP_ID}")] {
            assert!(menu.lines().any(|l| l == line), "{line}");
        }
    }

    /// Windows draws the program's icon from the program itself.
    #[test]
    fn the_windows_program_gets_its_icon_and_name() {
        let build = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("build.rs")).unwrap_or_default();
        assert!(build.contains("packaging/windows/essefin.rc") && build.contains("embed_resource::compile"));
        let resources = packaging("windows/essefin.rc");
        assert!(resources.contains(r#"1 ICON "essefin.ico""#) && resources.contains(&format!(r#"VALUE "ProductName", "{NAME}""#)));
        assert!(Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging/windows/essefin.ico").is_file());
    }
}
