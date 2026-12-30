// THROWAWAY: does mpv play in a Wayland subsurface between GPUI's base and its overlay?
#[allow(dead_code, unused)]
mod mpv;
mod video;

use gpui_kit::*;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

struct Demo { video: Option<video::Video>, surface: Option<WindowCompositionSurface>, draws: u32, clicks: u32, failed: Option<String> }

impl Demo {
    fn start(&mut self, window: &mut Window) -> anyhow::Result<()> {
        use raw_window_handle::{HasDisplayHandle, RawDisplayHandle, RawWindowHandle};
        let RawDisplayHandle::Wayland(display) = HasDisplayHandle::display_handle(window).map_err(|e| anyhow::anyhow!("{e}"))?.as_raw()
            else { anyhow::bail!("not on Wayland") };
        let surface = window.enable_window_composition()?.create_native_surface()?;
        let handle = surface.platform_surface()?.platform_handle()?;
        let Some(RawWindowHandle::Wayland(handle)) = handle.downcast_ref::<RawWindowHandle>() else { anyhow::bail!("no wl_surface") };
        self.video = Some(video::Video::start(display.display.as_ptr(), handle.surface.as_ptr(), std::env::args().nth(1).expect("a file")));
        self.surface = Some(surface);
        Ok(())
    }
}

impl Render for Demo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.video.is_none() && self.failed.is_none() && let Err(e) = self.start(window) {
            eprintln!("FAILED: {e:#}");
            self.failed = Some(format!("{e:#}"));
        }
        self.draws += 1;
        let (surface, size_to) = (self.surface.clone(), self.video.as_ref().map(|v| v.shared.clone()));
        let (time, stats) = self.video.as_ref().map(|v| (v.shared.time_ms.load(Relaxed) as f32 / 1000., v.shared.stats.lock().unwrap().clone())).unwrap_or_default();
        div().size_full().bg(rgb(0x16121b))
            .child(canvas(move |bounds, window, _| {
                let (Some(surface), Some(shared)) = (&surface, &size_to) else { return };
                let scale = window.scale_factor();
                let device = bounds.map(|v| DevicePixels((f32::from(v) * scale).round() as i32));
                shared.w.store(device.size.width.0, Relaxed);
                shared.h.store(device.size.height.0, Relaxed);
                if let Ok(s) = surface.platform_surface() { let _ = s.set_bounds(device); }
            }, |_, _, _, _| {}).absolute().size_full())
            .child(deferred(
                div().absolute().left(px(24.)).right(px(24.)).bottom(px(24.)).p(px(16.)).rounded(px(24.))
                    .bg(hsla(0.75, 0.2, 0.12, 0.72)).text_color(rgb(0xe8e0f0)).flex().flex_col().gap(px(8.))
                    .child(format!("GPUI over mpv: {time:.1} s, UI draws {}, clicks {}", self.draws, self.clicks))
                    .child(div().text_sm().child(stats))
                    .child(div().id("pause").px(px(20.)).py(px(8.)).w(px(140.)).rounded_full().bg(rgb(0x83d6a9)).text_color(rgb(0x003822))
                        .hover(|s| s.bg(rgb(0xb0f1cc))).child("Play / pause")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.clicks += 1;
                            if let Some(v) = &this.video { v.shared.toggle.store(true, Relaxed) }
                            cx.notify();
                        }))),
            ))
    }
}

fn main() {
    env_logger::init();
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        let options = WindowOptions { window_bounds: Some(WindowBounds::centered(None, size(px(1280.), px(720.)), cx)), app_id: Some("essefin-video-spike".into()), ..Default::default() };
        let options = if std::env::var_os("MINI").is_some() {
            use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds { origin: point(px(0.), px(0.)), size: size(px(480.), px(270.)) })),
                titlebar: None,
                kind: WindowKind::LayerShell(LayerShellOptions { namespace: "essefin-mini".into(), layer: Layer::Top, anchor: Anchor::BOTTOM | Anchor::RIGHT,
                    margin: Some((px(0.), px(24.), px(24.), px(0.))), keyboard_interactivity: KeyboardInteractivity::OnDemand, ..Default::default() }),
                ..Default::default()
            }
        } else { options };
        cx.open_window(options, |_, cx| cx.new(|cx: &mut Context<Demo>| {
            cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() { break }
            }).detach();
            Demo { video: None, surface: None, draws: 0, clicks: 0, failed: None }
        })).detach_and_log_err(cx);
    });
}
