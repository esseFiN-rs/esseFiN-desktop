//! Asset source: GPUI Kit's default component icons plus the extra Lucide icons
//! esseFiN uses. Add an icon here before using it, or it renders blank.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

gpui_kit::assets::icon_assets!(
    AppIcons,
    [
        Antenna,
        ArrowDown,
        ArrowDownToLine,
        ArrowDownUp,
        ArrowLeft,
        ArrowUp,
        ArrowUpToLine,
        BookOpen,
        Captions,
        Check,
        CheckCheck,
        ChevronDown,
        ChevronLeft,
        ChevronRight,
        ChevronUp,
        ChevronsUpDown,
        CircleCheck,
        CircleMinus,
        CircleX,
        Clapperboard,
        CodeXml,
        Copy,
        Disc3,
        Download,
        Ellipsis,
        EllipsisVertical,
        ExternalLink,
        Eye,
        EyeOff,
        FileText,
        Film,
        Folder,
        FolderOpen,
        FunnelX,
        GalleryHorizontal,
        Github,
        Globe,
        GripVertical,
        Heart,
        House,
        Images,
        Info,
        Keyboard,
        KeyboardMusic,
        Layers,
        LayoutGrid,
        LibraryBig,
        List,
        ListChecks,
        ListFilter,
        ListPlus,
        ListStart,
        ListVideo,
        ListX,
        LogOut,
        MicVocal,
        MonitorPlay,
        Mouse,
        Music,
        Package,
        Palette,
        Pencil,
        Pin,
        Play,
        Plus,
        Puzzle,
        Radio,
        RefreshCw,
        RotateCcw,
        RotateCcwClock,
        Save,
        Scale,
        Search,
        Server,
        ServerOff,
        Settings,
        Shapes,
        Shuffle,
        SlidersHorizontal,
        Sparkles,
        Split,
        Star,
        ThumbsDown,
        ThumbsUp,
        Trash,
        TriangleAlert,
        Tv,
        Undo2,
        UserRound,
        Users,
        WifiOff,
        X,
    ]
);

/// The marks of those the About page thanks. Whose each is, `licenses.txt` says.
macro_rules! credits {
    ($($name:literal)*) => {
        [$((concat!("credits/", $name, ".png"), include_bytes!(concat!("../../assets/credits/", $name, ".png")).as_slice())),*]
    };
}

const CREDITS: [(&str, &[u8]); 11] = credits!("github" "google-fonts" "gpui" "gpui-kit" "jellyfin" "lindera" "lucide" "mpv" "rust" "sudachidict" "symphh");

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = super::mark::load(path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        if let Some((_, bytes)) = CREDITS.iter().find(|(name, _)| *name == path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        if let Some(bytes) = AppIcons.load(path)? {
            return Ok(Some(bytes));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(AppIcons.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui_kit::AssetSource as _;

    use super::AppAssets;

    /// "UserRound" is in "icons/user-round.svg", "Disc3" in "icons/disc-3.svg".
    fn path(name: &str) -> String {
        let mut file = String::new();
        for c in name.chars() {
            if (c.is_ascii_uppercase() || c.is_ascii_digit()) && !file.is_empty() {
                file.push('-');
            }
            file.push(c.to_ascii_lowercase());
        }
        format!("icons/{file}.svg")
    }

    #[test]
    fn every_icon_in_the_code_is_bundled() {
        let mut files = Vec::new();
        crate::words::tests::find(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
        let code: String = files.iter().map(|file| std::fs::read_to_string(file).unwrap()).collect();
        let mut names: Vec<&str> = code.split("Lucide::").skip(1).filter_map(|s| s.split(|c: char| !c.is_ascii_alphanumeric()).next()).collect();
        names.retain(|name| name.starts_with(|c: char| c.is_ascii_uppercase()));
        assert!(names.len() > 20, "only {names:?}");
        names.retain(|name| !AppAssets.load(&path(name)).is_ok_and(|icon| icon.is_some()));
        assert!(names.is_empty(), "{names:?}");
    }
}
