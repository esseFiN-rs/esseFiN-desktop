//! esseFiN's own icon, as the desktop shows it too.

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::{Div, Img, Pixels, Window, div, img};

/// The icon, this wide and high.
pub fn mark(size: Pixels, window: &Window) -> Img {
    img(file(f32::from(size) * window.scale_factor())).flex_none().size(size)
}

/// With the headline of a page before the sign-in.
pub fn large_mark(size: Pixels, window: &Window) -> Div {
    h_flex().child(div().id("large-mark").test_support().child(mark(size, window)))
}

/// The smallest file that needs no enlarging, as in a desktop's icon theme: the small ones are
/// drawn for exactly their size (`packaging/make-icons.sh`).
fn file(pixels: f32) -> &'static str {
    FILES.iter().find(|(size, ..)| pixels <= *size).unwrap_or(&FILES[FILES.len() - 1]).1
}

/// The built-in file with this path.
pub fn load(path: &str) -> Option<&'static [u8]> {
    FILES.iter().find(|(_, name, _)| *name == path).map(|(.., bytes)| *bytes)
}

macro_rules! files {
    ($($size:literal)*) => {
        [$(($size as f32, concat!("essefin/", $size, ".png"), include_bytes!(concat!("../../assets/essefin-", $size, ".png")).as_slice())),*]
    };
}

const FILES: [(f32, &str, &[u8]); 8] = files!(16 24 32 48 64 128 256 512);

#[cfg(test)]
mod tests {
    use gpui_kit::AssetSource as _;

    use super::file;
    use crate::look::assets::AppAssets;

    #[test]
    fn each_size_has_its_own_drawing() {
        for (pixels, name) in [(16., "16"), (24., "24"), (24.1, "32"), (36., "48"), (72., "128"), (144., "256"), (900., "512")] {
            assert_eq!(file(pixels), format!("essefin/{name}.png"), "for {pixels}");
        }
        for pixels in [16., 24., 32., 48., 64., 128., 256., 512.] {
            let bytes = AppAssets.load(file(pixels)).unwrap().expect("it is built in");
            let image = image::load_from_memory(&bytes).unwrap();
            assert_eq!((image.width(), image.height()), (pixels as u32, pixels as u32));
        }
    }
}
