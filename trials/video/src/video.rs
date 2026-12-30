use crate::mpv::{Event, Mpv};
use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[link(name = "EGL")]
unsafe extern "C" {
    fn eglGetPlatformDisplay(platform: u32, native: *mut c_void, attribs: *const isize) -> *mut c_void;
    fn eglInitialize(d: *mut c_void, major: *mut c_int, minor: *mut c_int) -> u32;
    fn eglBindAPI(api: u32) -> u32;
    fn eglChooseConfig(d: *mut c_void, attribs: *const c_int, configs: *mut *mut c_void, size: c_int, n: *mut c_int) -> u32;
    fn eglCreateContext(d: *mut c_void, c: *mut c_void, share: *mut c_void, attribs: *const c_int) -> *mut c_void;
    fn eglCreatePlatformWindowSurface(d: *mut c_void, c: *mut c_void, win: *mut c_void, attribs: *const isize) -> *mut c_void;
    fn eglMakeCurrent(d: *mut c_void, draw: *mut c_void, read: *mut c_void, ctx: *mut c_void) -> u32;
    fn eglDestroySurface(d: *mut c_void, s: *mut c_void) -> u32;
    fn eglSwapInterval(d: *mut c_void, i: c_int) -> u32;
    fn eglSwapBuffers(d: *mut c_void, s: *mut c_void) -> u32;
    fn eglGetError() -> c_int;
    fn eglGetProcAddress(name: *const c_char) -> *const c_void;
    fn eglQueryString(d: *mut c_void, name: c_int) -> *const c_char;
}
#[link(name = "wayland-egl")]
unsafe extern "C" {
    fn wl_egl_window_create(surface: *mut c_void, w: c_int, h: c_int) -> *mut c_void;
    fn wl_egl_window_resize(win: *mut c_void, w: c_int, h: c_int, dx: c_int, dy: c_int);
    fn wl_egl_window_destroy(win: *mut c_void);
}

#[derive(Default)]
pub struct Shared {
    pub w: AtomicI32, pub h: AtomicI32, pub time_ms: AtomicU32, pub toggle: AtomicBool,
    pub stats: Mutex<String>,
    /// Which window has the video (0 the main one, 1 the small one), and on which it draws by now.
    pub owner: AtomicU32, pub drawn_on: AtomicU32,
    /// The surface to go on with, and whose it is.
    pub next: Mutex<Option<(Ptr, u32)>>,
    wake: (Mutex<bool>, Condvar),
}
pub struct Video { pub shared: Arc<Shared> }
pub struct Ptr(pub *mut c_void);
unsafe impl Send for Ptr {}

impl Video {
    pub fn start(display: *mut c_void, surface: *mut c_void, file: String) -> Self {
        let shared = Arc::new(Shared::default());
        let (d, s, sh) = (Ptr(display), Ptr(surface), shared.clone());
        std::thread::spawn(move || { let (d, s) = (d, s); if let Err(e) = unsafe { run(d.0, s.0, file, sh) } { eprintln!("FAILED video thread: {e:#}") } });
        Video { shared }
    }
}

unsafe fn run(display: *mut c_void, surface: *mut c_void, file: String, sh: Arc<Shared>) -> anyhow::Result<()> { unsafe {
    while sh.w.load(Relaxed) == 0 { std::thread::sleep(Duration::from_millis(5)) }
    let d = eglGetPlatformDisplay(0x31D8, display, std::ptr::null()); // EGL_PLATFORM_WAYLAND_KHR
    let (mut a, mut b) = (0, 0);
    anyhow::ensure!(eglInitialize(d, &mut a, &mut b) != 0, "eglInitialize {:#x}", eglGetError());
    eprintln!("EGL {a}.{b} vendor {:?}", CStr::from_ptr(eglQueryString(d, 0x3053)));
    eglBindAPI(0x30A2); // OpenGL
    let want = [0x3033, 4, 0x3040, 8, 0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3021, 0, 0x3038];
    let (mut config, mut n) = (std::ptr::null_mut(), 0);
    anyhow::ensure!(eglChooseConfig(d, want.as_ptr(), &mut config, 1, &mut n) != 0 && n > 0, "no EGL config");
    let ctx = eglCreateContext(d, config, std::ptr::null_mut(), [0x3098, 3, 0x30FB, 3, 0x3038].as_ptr());
    anyhow::ensure!(!ctx.is_null(), "eglCreateContext {:#x}", eglGetError());
    let (mut w, mut h) = (sh.w.load(Relaxed), sh.h.load(Relaxed));
    let mut win = wl_egl_window_create(surface, w, h);
    let mut es = eglCreatePlatformWindowSurface(d, config, win, std::ptr::null());
    anyhow::ensure!(!es.is_null(), "eglCreatePlatformWindowSurface {:#x}", eglGetError());
    anyhow::ensure!(eglMakeCurrent(d, es, es, ctx) != 0, "eglMakeCurrent {:#x}", eglGetError());
    eglSwapInterval(d, 0);

    let mpv = Mpv::create()?;
    for (k, v) in [("vo", "libmpv"), ("hwdec", "auto-safe"), ("loop-file", "inf"), ("ao", "null"), ("config", "no")] { mpv.set_option(k, v)?; }
    mpv.initialize()?;
    let mut rc = mpv.create_render_context(|n| eglGetProcAddress(n.as_ptr()), None)?;
    let s2 = sh.clone();
    rc.set_update_callback(move || { *s2.wake.0.lock().unwrap() = true; s2.wake.1.notify_one() });
    mpv.command(&["loadfile", &file])?;
    { let m = mpv.clone(); std::thread::spawn(move || loop { if let Some(Event::EndFile { reason, .. }) = m.wait_event(1.0) { eprintln!("end of file: {reason:?}") } }); }

    let (mut frames, mut since, mut worst, mut last) = (0u32, Instant::now(), 0f32, Instant::now());
    loop {
        { let g = sh.wake.0.lock().unwrap(); let (mut g, _) = sh.wake.1.wait_timeout_while(g, Duration::from_millis(100), |ready| !*ready).unwrap(); *g = false; }
        if sh.toggle.swap(false, Relaxed) { mpv.command(&["cycle", "pause"])?; }
        let (nw, nh) = (sh.w.load(Relaxed), sh.h.load(Relaxed));
        let resized = (nw, nh) != (w, h) && nw > 0 && nh > 0;
        if resized { (w, h) = (nw, nh); wl_egl_window_resize(win, w, h, 0, 0); }
        let next = sh.next.lock().unwrap().take();
        let moved = next.is_some();
        if let Some((Ptr(surface), whose)) = next {
            let began = Instant::now();
            let new = wl_egl_window_create(surface, w, h);
            let new_es = eglCreatePlatformWindowSurface(d, config, new, std::ptr::null());
            anyhow::ensure!(!new_es.is_null(), "surface to move to: {:#x}", eglGetError());
            anyhow::ensure!(eglMakeCurrent(d, new_es, new_es, ctx) != 0, "eglMakeCurrent after moving: {:#x}", eglGetError());
            eglSwapInterval(d, 0);
            eglDestroySurface(d, es);
            wl_egl_window_destroy(win);
            (es, win) = (new_es, new);
            sh.drawn_on.store(whose, Relaxed);
            eprintln!("moved to window {whose} in {:.1} ms, at {:.2} s", began.elapsed().as_secs_f32() * 1000., mpv.get_f64("time-pos").unwrap_or(0.));
        }
        if rc.update() || resized || moved {
            rc.render(0, w, h, true)?;
            anyhow::ensure!(eglSwapBuffers(d, es) != 0, "eglSwapBuffers {:#x}", eglGetError());
            rc.report_swap();
            frames += 1; worst = worst.max(last.elapsed().as_secs_f32() * 1000.); last = Instant::now();
        }
        if since.elapsed() > Duration::from_secs(2) {
            let get = |n: &str| mpv.get_property(n).map(|v| v.to_json().to_string()).unwrap_or_else(|e| format!("({e})"));
            sh.time_ms.store((mpv.get_f64("time-pos").unwrap_or(0.) * 1000.) as u32, Relaxed);
            let line = format!("window {} at {:.1} s, paused {}: {w}x{h} {:.1} fps shown, longest gap {worst:.0} ms, hwdec {}, codec {}, dropped {} / late {}", sh.drawn_on.load(Relaxed), mpv.get_f64("time-pos").unwrap_or(0.), get("pause"), frames as f32 / since.elapsed().as_secs_f32(), get("hwdec-current"), get("video-codec"), get("frame-drop-count"), get("vo-delayed-frame-count"));
            eprintln!("{line}"); *sh.stats.lock().unwrap() = line;
            (frames, since, worst) = (0, Instant::now(), 0.);
        }
    }
}}
