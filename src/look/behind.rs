//! Pictures behind a page that take turns.

use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::material::Palette;
use super::pictures::{Source, picture};

/// The corner of the panel that the pages are in.
const CORNER: Pixels = px(20.);

pub struct Behind {
    sources: Vec<Source>,
    at: usize,
    _turning: Task<()>,
}

impl Default for Behind {
    fn default() -> Self {
        Self { sources: Vec::new(), at: 0, _turning: Task::ready(()) }
    }
}

impl Behind {
    #[cfg(test)]
    pub fn at(&self) -> usize {
        self.at
    }

    /// `of`: where the page keeps this.
    pub fn show<T: 'static>(&mut self, sources: Vec<Source>, every: Duration, of: fn(&mut T) -> &mut Behind, cx: &mut Context<T>) {
        if self.sources.iter().map(|s| &s.url).eq(sources.iter().map(|s| &s.url)) {
            return;
        }
        (self.sources, self.at) = (sources, 0);
        self._turning = if self.sources.len() < 2 {
            Task::ready(())
        } else {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(every).await;
                    let turned = this.update(cx, |this, cx| {
                        of(this).at += 1;
                        cx.notify();
                    });
                    if turned.is_err() {
                        break;
                    }
                }
            })
        };
        cx.notify();
    }

    /// The one that is in view now, over the one before it, which it fades in from. `veil`: how
    /// much of the page's own colour lies over them, at the top and at the foot.
    pub fn draw(&self, veil: (f32, f32), p: Palette) -> Option<impl IntoElement + use<>> {
        let many = self.sources.len();
        let now = self.sources.get(self.at.checked_rem(many)?)?.clone();
        let before = (self.at > 0).then(|| self.sources[(self.at - 1) % many].clone());
        let layer = |source: Source| div().absolute().inset_0().child(picture(Some(source), None).corners(CORNER));
        let veil = linear_gradient(180., linear_color_stop(p.surface.opacity(veil.0), 0.), linear_color_stop(p.surface.opacity(veil.1), 1.));
        Some(
            div()
                .id("behind")
                .absolute()
                .inset_0()
                .children(before.map(layer))
                .child(layer(now))
                .child(div().absolute().inset_0().rounded(CORNER).bg(veil))
                .test_support(),
        )
    }
}
