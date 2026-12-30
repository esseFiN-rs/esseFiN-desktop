//! Asset source: GPUI Kit's default component icons plus the extra Lucide icons
//! esseFiN uses. Add an icon here before using it, or it renders blank.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

gpui_kit::assets::icon_assets!(
    AppIcons,
    [
        Antenna,
        BookOpen,
        Check,
        ChevronLeft,
        ChevronRight,
        Clapperboard,
        Disc3,
        Ellipsis,
        Film,
        Folder,
        FolderOpen,
        Heart,
        House,
        Images,
        LayoutGrid,
        LibraryBig,
        ListVideo,
        LogOut,
        MicVocal,
        Music,
        Play,
        Plus,
        Radio,
        RefreshCw,
        Search,
        Server,
        ServerOff,
        Settings,
        Tv,
        UserRound,
        WifiOff,
    ]
);

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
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
