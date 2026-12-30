// THROWAWAY: does mpv play in a Wayland subsurface between GPUI's base and its overlay,
// do clicks reach the overlay, and can the playing video go to another window and back?
#[allow(dead_code, unused)]
mod mpv;
mod video;

use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui_kit::*;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;
use video::{Ptr, Shared};

struct Stage(Option<Arc<Shared>>);
impl Global for Stage {}

/// One of the two windows: 0 the main one, 1 the small one.
struct Demo { me: u32, surface: Option<WindowCompositionSurface>, clicks: u32, failed: Option<String> }

impl Demo {
    fn take(&mut self, window: &mut Window, cx: &mut App) -> anyhow::Result<()> {
        use raw_window_handle::{HasDisplayHandle, RawDisplayHandle, RawWindowHandle};
        let RawDisplayHandle::Wayland(display) = HasDisplayHandle::display_handle(window).map_err(|e| anyhow::anyhow!("{e}"))?.as_raw()
            else { anyhow::bail!("not on Wayland") };
        let surface = window.enable_window_composition()?.create_native_surface()?;
        let handle = surface.platform_surface()?.platform_handle()?;
        let Some(RawWindowHandle::Wayland(handle)) = handle.downcast_ref::<RawWindowHandle>() else { anyhow::bail!("no wl_surface") };
        let wl = handle.surface.as_ptr();
        if let Some(shared) = &cx.global::<Stage>().0 {
            *shared.next.lock().unwrap() = Some((Ptr(wl), self.me));
        } else {
            let video = video::Video::start(display.display.as_ptr(), wl, std::env::args().nth(1).expect("a file"));
            cx.global_mut::<Stage>().0 = Some(video.shared);
        }
        self.surface = Some(surface);
        Ok(())
    }

    fn open(me: u32, options: WindowOptions, cx: &mut App) {
        cx.open_window(options, move |_, cx| cx.new(|cx: &mut Context<Demo>| {
            cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() { break }
            }).detach();
            Demo { me, surface: None, clicks: 0, failed: None }
        })).detach_and_log_err(cx);
    }
}

fn button(id: &'static str, label: &'static str) -> Stateful<Div> {
    div().id(id).px(px(20.)).py(px(8.)).w(px(140.)).rounded_full().bg(rgb(0x83d6a9)).text_color(rgb(0x003822)).hover(|s| s.bg(rgb(0xb0f1cc))).child(label)
}

impl Render for Demo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (owner, drawn_on) = cx.global::<Stage>().0.as_ref().map(|s| (s.owner.load(Relaxed), s.drawn_on.load(Relaxed))).unwrap_or_default();
        if owner == self.me && self.surface.is_none() && self.failed.is_none() && let Err(e) = self.take(window, cx) {
            eprintln!("FAILED: {e:#}");
            self.failed = Some(format!("{e:#}"));
        }
        // Given away, and drawn on the other one by now.
        if owner != self.me && drawn_on != self.me && let Some(surface) = self.surface.take() {
            let gone = window.enable_window_composition().and_then(|c| c.remove_surface(surface.id()));
            eprintln!("window {} let go of its surface: {gone:?}", self.me);
            if self.me == 1 { window.remove_window(); }
        }
        let shared = cx.global::<Stage>().0.clone();
        let (time, stats) = shared.as_ref().map(|s| (s.time_ms.load(Relaxed) as f32 / 1000., s.stats.lock().unwrap().clone())).unwrap_or_default();
        let (surface, size_to, mine) = (self.surface.clone(), shared, owner == self.me);
        div().size_full().bg(rgb(0x16121b))
            .child(canvas(move |bounds, window, _| {
                let (Some(surface), Some(shared), true) = (&surface, &size_to, mine) else { return };
                let scale = window.scale_factor();
                let device = bounds.map(|v| DevicePixels((f32::from(v) * scale).round() as i32));
                shared.w.store(device.size.width.0, Relaxed);
                shared.h.store(device.size.height.0, Relaxed);
                if let Ok(s) = surface.platform_surface() { let _ = s.set_bounds(device); }
            }, |_, _, _, _| {}).absolute().size_full())
            .child(deferred(
                div().absolute().left(px(24.)).right(px(24.)).bottom(px(24.)).p(px(16.)).rounded(px(24.))
                    .bg(hsla(0.75, 0.2, 0.12, 0.72)).text_color(rgb(0xe8e0f0)).flex().flex_col().gap(px(8.))
                    .child(format!("Window {}: {time:.1} s, clicks {}{}", self.me, self.clicks, if mine { "" } else { ", playing in the small window" }))
                    .child(div().text_sm().child(stats))
                    .child(div().flex().gap(px(8.))
                        .child(button("pause", "Play / pause").on_click(cx.listener(|this, _, _, cx| {
                            this.clicks += 1;
                            eprintln!("window {}: click {}", this.me, this.clicks);
                            if let Some(s) = &cx.global::<Stage>().0 { s.toggle.store(true, Relaxed) }
                            cx.notify();
                        })))
                        .child(button("move", "Move").on_click(cx.listener(|this, _, _, cx| {
                            let other = 1 - this.me;
                            eprintln!("window {}: move", this.me);
                            if let Some(s) = &cx.global::<Stage>().0 { s.owner.store(other, Relaxed) }
                            if other == 1 {
                                let options = WindowOptions {
                                    window_bounds: Some(WindowBounds::Windowed(Bounds { origin: point(px(0.), px(0.)), size: size(px(480.), px(270.)) })),
                                    titlebar: None,
                                    kind: WindowKind::LayerShell(LayerShellOptions { namespace: "essefin-mini".into(), layer: Layer::Top, anchor: Anchor::BOTTOM | Anchor::RIGHT,
                                        margin: Some((px(0.), px(24.), px(24.), px(0.))), keyboard_interactivity: KeyboardInteractivity::OnDemand, ..Default::default() }),
                                    ..Default::default()
                                };
                                Demo::open(1, options, cx);
                            }
                            cx.notify();
                        })))),
            ))
    }
}

fn main() {
    env_logger::init();
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        cx.set_global(Stage(None));
        let options = WindowOptions { window_bounds: Some(WindowBounds::centered(None, size(px(1280.), px(720.)), cx)), app_id: Some("essefin-video-spike".into()), ..Default::default() };
        Demo::open(0, options, cx);
    });
}
