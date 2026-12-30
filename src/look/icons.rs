//! Icons for libraries and items. The engine names Google's, as Kurara does; here they are Lucide's.

use gpui_kit::assets::IconName as Lucide;

pub fn icon_for(name: &str) -> Lucide {
    match name {
        "movie" | "theaters" | "ondemand_video" => Lucide::Film,
        "tv" => Lucide::Tv,
        "live_tv" => Lucide::Antenna,
        "music_note" | "audiotrack" => Lucide::Music,
        "album" => Lucide::Disc3,
        "music_video" => Lucide::MicVocal,
        "photo" | "photo_album" => Lucide::Images,
        "book" => Lucide::BookOpen,
        "video_library" => Lucide::LibraryBig,
        "queue" => Lucide::ListVideo,
        "videocam" => Lucide::Radio,
        "person" => Lucide::UserRound,
        _ => Lucide::Folder,
    }
}

#[cfg(test)]
mod tests {
    use essefin_engine::jellyfin::images::library_icon;
    use gpui_kit::AssetSource as _;

    use super::icon_for;

    /// One that is not bundled would be drawn as nothing.
    #[test]
    fn every_kind_of_library_has_an_icon_that_is_bundled() {
        let kinds = ["movies", "tvshows", "music", "homevideos", "livetv", "trailers", "musicvideos", "books", "boxsets", "playlists", "channels", "x"];
        for kind in kinds.map(Some).into_iter().chain([None]) {
            let icon = icon_for(library_icon(kind));
            assert!(crate::look::assets::AppAssets.load(&icon.path()).is_ok_and(|a| a.is_some()), "{kind:?}");
        }
        for name in ["album", "audiotrack", "person", "photo_album"] {
            assert!(crate::look::assets::AppAssets.load(&icon_for(name).path()).is_ok_and(|a| a.is_some()), "{name}");
        }
    }
}
