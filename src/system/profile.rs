//! Where the app keeps its things.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Context as _;
use essefin_engine::jellyfin::tokens::{FileTokens, Keychain, TokenStore};
use essefin_engine::program::Folders;

/// The app's own folders and where its sign-ins are.
pub struct Profile {
    pub config: PathBuf,
    pub data: PathBuf,
    pub cache: PathBuf,
    pub tokens: Arc<dyn TokenStore>,
}

impl Profile {
    /// `ESSEFIN_PROFILE=<folder>` keeps everything in that folder, the sign-ins too, for trying the
    /// app without touching one's own.
    pub fn find() -> anyhow::Result<Self> {
        Self::from(|name| std::env::var_os(name), dirs::config_dir(), dirs::data_local_dir(), dirs::cache_dir())
    }

    fn from(
        var: impl Fn(&str) -> Option<OsString>,
        config: Option<PathBuf>,
        data: Option<PathBuf>,
        cache: Option<PathBuf>,
    ) -> anyhow::Result<Self> {
        if let Some(folder) = var("ESSEFIN_PROFILE").filter(|v| !v.is_empty()) {
            let config = std::path::absolute(folder)?;
            let (data, cache) = (config.join("data"), config.join("cache"));
            let tokens = Arc::new(FileTokens(config.clone()));
            return Ok(Self { config, data, cache, tokens });
        }
        let own = |folder: Option<PathBuf>, kind| {
            folder.map(|f| f.join("essefin")).with_context(|| format!("no {kind} folder on this system"))
        };
        let (config, data, cache) = (own(config, "settings")?, own(data, "data")?, own(cache, "cache")?);
        Ok(Self { config, data, cache, tokens: Arc::new(Keychain) })
    }

    pub fn folders(&self) -> Folders {
        Folders { config: self.config.clone(), data: self.data.clone(), cache: self.cache.clone() }
    }
}

/// `ESSEFIN_WINDOW=1280x720`: the size the window opens at, for taking screenshots.
pub fn window_size(said: Option<&str>) -> (f32, f32) {
    let side = |s: &str| s.parse::<u16>().ok().filter(|v| *v > 0).map(f32::from);
    said.and_then(|s| s.split_once('x')).and_then(|(w, h)| side(w).zip(side(h))).unwrap_or((1200., 800.))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system() -> [Option<PathBuf>; 3] {
        ["/c", "/d", "/x"].map(|d| Some(PathBuf::from(d)))
    }

    fn found(profile: Option<&str>) -> Profile {
        let [config, data, cache] = system();
        Profile::from(|name| profile.filter(|_| name == "ESSEFIN_PROFILE").map(OsString::from), config, data, cache).unwrap()
    }

    #[test]
    fn by_itself_it_uses_the_systems_folders() {
        for said in [None, Some("")] {
            let p = found(said);
            assert_eq!([p.config, p.data, p.cache], ["/c/essefin", "/d/essefin", "/x/essefin"].map(PathBuf::from));
        }
    }

    #[test]
    fn a_folder_of_its_own_holds_everything() {
        let dir = std::env::temp_dir().join(format!("essefin-profile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = found(dir.to_str());
        assert_eq!([&p.config, &p.data, &p.cache], [&dir, &dir.join("data"), &dir.join("cache")]);
        // The sign-ins as well, and not in the keychain.
        p.tokens.set("server", "token").unwrap();
        assert!(std::fs::read_to_string(dir.join("tokens.json")).unwrap().contains("token"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_folder_named_from_here_stays_the_same_one() {
        // The working folder may change; what was named does not.
        assert!(found(Some("trial")).config.is_absolute());
    }

    #[test]
    fn a_system_without_folders_is_an_error_and_no_guess() {
        assert!(Profile::from(|_| None, None, None, None).is_err());
    }

    #[test]
    fn the_window_opens_at_the_size_asked_for() {
        assert_eq!(window_size(Some("1280x720")), (1280., 720.));
        for said in [None, Some(""), Some("big"), Some("0x700"), Some("1280x"), Some("-1x-1"), Some("NaNxinf")] {
            assert_eq!(window_size(said), (1200., 800.), "{said:?}");
        }
    }
}
