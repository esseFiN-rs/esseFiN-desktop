//! The app's texts, in the user's language.

use std::sync::LazyLock;

use essefin_engine::text::Texts;
use gpui_kit::SharedString;

pub static TEXTS: LazyLock<Texts> = LazyLock::new(|| Texts::new(None));

pub fn tr(key: &str) -> SharedString {
    TEXTS.tr(key).into()
}

pub fn tr_with(key: &str, args: &[&str]) -> SharedString {
    TEXTS.tr_args(key, args).into()
}

#[cfg(test)]
pub mod tests {
    use std::path::{Path, PathBuf};

    use essefin_engine::text::is_known;

    /// A text that is not there would show its key.
    #[test]
    fn every_text_the_app_asks_for_is_there() {
        let own = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = vec![own.join("src/shell.rs"), own.join("src/shortcuts.rs"), own.join("src/together/mod.rs")];
        find(&own.join("src/shell"), &mut files);
        find(&own.join("src/pages"), &mut files);
        find(&own.join("src/player"), &mut files);
        find(&own.join("src/look"), &mut files);
        // (Tests have names of the server and of the desktop's bus, which are no texts.)
        files.retain(|file| !file.file_name().unwrap().to_string_lossy().ends_with("tests.rs"));
        let mut asked = Vec::new();
        for file in files {
            let code = std::fs::read_to_string(file).unwrap();
            // (These are names, and no texts.)
            asked.extend(code.split('"').skip(1).step_by(2).filter(|s| looks_like_a_key(s) && !["OpenGL", "UserRound", "GitHub", "SudachiDict"].contains(s)).map(str::to_owned));
            asked.extend(code.split("tr(\"").skip(1).filter_map(|s| s.split_once('"')).map(|(key, _)| key.to_owned()));
        }
        assert!(asked.len() > 20, "only {asked:?}");
        asked.retain(|key| !is_known(key));
        assert!(asked.is_empty(), "{asked:?}");
    }

    /// As "ButtonSignIn": letters only, and a capital after a small one.
    fn looks_like_a_key(s: &str) -> bool {
        let b = s.as_bytes();
        b.first().is_some_and(u8::is_ascii_uppercase)
            && b.iter().all(u8::is_ascii_alphanumeric)
            && b.windows(2).any(|w| w[0].is_ascii_lowercase() && w[1].is_ascii_uppercase())
    }

    pub fn find(folder: &Path, files: &mut Vec<PathBuf>) {
        for path in std::fs::read_dir(folder).unwrap().flatten().map(|e| e.path()) {
            if path.is_dir() { find(&path, files) } else { files.push(path) }
        }
    }
}
