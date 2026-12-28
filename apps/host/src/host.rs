//! Turning surfaces into windows.

use crate::page;
use gesso_api::*;
use gesso_core::layout::{self, Rect};
use gesso_core::{Caller, Host, Shell, SurfaceOp};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tauri::webview::NewWindowResponse;
use tauri::{
    AppHandle, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};

const MANAGER: &str = "manager";

pub struct AppHost {
    app: AppHandle,
    pub shell: Arc<Shell>,
    data: PathBuf,
    me: Weak<AppHost>,
    /// Goes up when the UI changes, so windows of the old one can be told apart.
    generation: AtomicU32,
    /// Heights set with `surface.resize`.
    heights: Mutex<HashMap<SurfaceName, u32>>,
    /// Surfaces on screen, or that would be if no full-screen app covered them.
    open: Mutex<BTreeMap<SurfaceName, bool>>,
    /// When the launcher closed by losing focus. See [`AppHost::surface`].
    launcher_blurred: Mutex<Option<Instant>>,
    fullscreen: AtomicBool,
}

impl AppHost {
    pub fn new(app: AppHandle, shell: Arc<Shell>, data: PathBuf) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            app,
            shell,
            data,
            me: me.clone(),
            generation: AtomicU32::new(0),
            heights: Mutex::default(),
            open: Mutex::default(),
            launcher_blurred: Mutex::default(),
            fullscreen: AtomicBool::new(false),
        })
    }

    pub fn start(&self) {
        self.apply_taskbar(&self.shell.config());
        self.build();

        let me = self.me.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(500));
            let Some(me) = me.upgrade() else { return };
            me.on_main(|me| me.hold_bar());
        });
    }

    // ---- Identity ----

    fn label(&self, name: SurfaceName) -> String {
        format!("ui-{}-{}", self.generation.load(Ordering::SeqCst), name.as_str())
    }

    fn surface_of(&self, label: &str) -> Option<SurfaceName> {
        SurfaceName::ALL.into_iter().find(|n| self.label(*n) == label)
    }

    /// Who a window belongs to. None for windows of a UI that was switched away from.
    pub fn caller(&self, label: &str) -> Option<Caller> {
        if label == MANAGER {
            return Some(Caller::manager());
        }
        self.surface_of(label).map(|name| self.shell.caller(name))
    }

    fn window(&self, name: SurfaceName) -> Option<WebviewWindow> {
        self.app.get_webview_window(&self.label(name))
    }

    /// Do something on the main thread, where windows have to be made and moved.
    fn on_main(&self, work: impl FnOnce(&AppHost) + Send + 'static) {
        let me = self.me.clone();
        let _ = self.app.run_on_main_thread(move || {
            if let Some(me) = me.upgrade() {
                work(&me);
            }
        });
    }

    // ---- Windows ----

    /// (Re)build every surface for the active UI.
    fn build(&self) {
        self.on_main(|me| {
            let old = me.generation.fetch_add(1, Ordering::SeqCst);
            for (label, window) in me.app.webview_windows() {
                if label.starts_with(&format!("ui-{old}-")) {
                    #[cfg(windows)]
                    if let Ok(hwnd) = window.hwnd() {
                        gesso_win::taskbar::release(hwnd.0 as isize);
                    }
                    let _ = window.destroy();
                }
            }
            me.heights.lock().unwrap().clear();
            me.open.lock().unwrap().clear();

            let manifest = me.shell.manifest();
            for (name, surface) in &manifest.surfaces {
                if let Err(e) = me.build_surface(*name, surface, &manifest) {
                    eprintln!("gesso: can't open {}: {e}", name.as_str());
                }
            }
            me.watch_for_broken_bar();
        });
    }

    fn builder<'a>(
        &'a self,
        label: &str,
        page: &str,
        surface: Option<&str>,
        profile: &str,
    ) -> tauri::Result<WebviewWindowBuilder<'a, tauri::Wry, AppHandle>> {
        let url = format!("gesso://localhost/{page}").parse().map_err(tauri::Error::InvalidUrl)?;
        Ok(WebviewWindowBuilder::new(&self.app, label, WebviewUrl::CustomProtocol(url))
            .initialization_script(page::client(surface))
            // Its own profile, so one UI can't read what another one stored.
            .data_directory(self.data.join("webview").join(profile))
            // A page may only ever show its own files.
            .on_navigation(|url| {
                url.scheme() == "gesso"
                    || (cfg!(windows) && url.scheme() == "http" && url.host_str() == Some("gesso.localhost"))
            })
            .on_new_window(|_, _| NewWindowResponse::Deny)
            .on_download(|_, _| false))
    }

    fn build_surface(&self, name: SurfaceName, s: &Surface, manifest: &Manifest) -> tauri::Result<()> {
        let label = self.label(name);
        let screen = self.screen().map_or(Rect { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 }, |s| s.0);
        let r = layout::place(name, s, &manifest.surfaces[&SurfaceName::Bar], screen, None);
        let window = self
            .builder(&label, &s.entry, Some(name.as_str()), &manifest.id)?
            .title(format!("Gesso {}", name.as_str()))
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .inner_size(r.width, r.height)
            .position(r.x, r.y)
            // GTK refuses to resize a fixed window, even from code.
            .resizable(!cfg!(windows))
            .skip_taskbar(true)
            .visible(false)
            .focused(false)
            // The bar never takes focus: the app you were using has to stay the active one.
            .focusable(name != SurfaceName::Bar);
        // One or the other: setting either of these, even to false, clears the other.
        let window = if name == SurfaceName::Widgets {
            window.always_on_bottom(true)
        } else {
            window.always_on_top(true)
        }
        .build()?;
        self.place(name);

        let me = self.me.clone();
        window.on_window_event(move |event| {
            let Some(me) = me.upgrade() else { return };
            match event {
                WindowEvent::Focused(false) if name == SurfaceName::Launcher => {
                    if me.is_open(name) {
                        *me.launcher_blurred.lock().unwrap() = Some(Instant::now());
                        me.close_launcher_if_left();
                    }
                }
                // Alt+F4 on a surface shouldn't leave you without it.
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    if name == SurfaceName::Launcher {
                        me.set_open(name, false);
                    }
                }
                WindowEvent::ScaleFactorChanged { .. } => me.on_main(move |me| me.place(name)),
                _ => {}
            }
        });

        let show = match name {
            SurfaceName::Bar => true,
            SurfaceName::Launcher => false,
            SurfaceName::Widgets => self.shell.config().show_widgets,
        };
        if show {
            self.set_open(name, true);
        }
        Ok(())
    }

    /// The launcher closes when you go elsewhere. While it opens, focus also passes between the
    /// window and the page inside it, which looks the same, so see where it ended up.
    fn close_launcher_if_left(&self) {
        let me = self.me.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            let Some(me) = me.upgrade() else { return };
            #[cfg(windows)]
            if let Some(Ok(hwnd)) = me.window(SurfaceName::Launcher).map(|w| w.hwnd()) {
                if gesso_win::windows_list::in_front(hwnd.0 as isize) {
                    return;
                }
            }
            me.set_open(SurfaceName::Launcher, false);
        });
    }

    /// The main screen in logical pixels, and its scale.
    fn screen(&self) -> Option<(Rect, f64)> {
        let monitor = self.app.primary_monitor().ok()??;
        let scale = monitor.scale_factor();
        let position = monitor.position().to_logical::<f64>(scale);
        let size = monitor.size().to_logical::<f64>(scale);
        Some((Rect { x: position.x, y: position.y, width: size.width, height: size.height }, scale))
    }

    /// Where a surface belongs right now, in logical pixels, and the screen's scale.
    fn spot(&self, name: SurfaceName) -> Option<(Rect, f64)> {
        let manifest = self.shell.manifest();
        let (screen, scale) = self.screen()?;
        let height = self.heights.lock().unwrap().get(&name).copied();
        let bar = &manifest.surfaces[&SurfaceName::Bar];
        Some((layout::place(name, manifest.surfaces.get(&name)?, bar, screen, height), scale))
    }

    /// Reserving the bar's strip can make Windows push our own bar out of it. Called twice a
    /// second to put it back, which is also slow enough not to fight anyone over the spot.
    fn hold_bar(&self) {
        let (Some(window), Some((r, scale))) = (self.window(SurfaceName::Bar), self.spot(SurfaceName::Bar))
        else {
            return;
        };
        let want = LogicalPosition::new(r.x, r.y).to_physical::<i32>(scale);
        match window.outer_position() {
            Ok(at) if at != want => {
                eprintln!("gesso: the bar was moved to {},{}, putting it back", at.x, at.y);
                let _ = window.set_position(want);
            }
            _ => {}
        }
    }

    /// Explorer restarted and forgot which strip of the screen is ours.
    #[cfg(windows)]
    pub fn explorer_restarted(&self) {
        self.on_main(|me| {
            if let Some(Ok(hwnd)) = me.window(SurfaceName::Bar).map(|w| w.hwnd()) {
                gesso_win::taskbar::release(hwnd.0 as isize);
            }
            me.place(SurfaceName::Bar);
        });
    }

    /// Put a surface where its manifest says, on the main screen.
    fn place(&self, name: SurfaceName) {
        let manifest = self.shell.manifest();
        let (Some(window), Some(surface)) = (self.window(name), manifest.surfaces.get(&name)) else { return };
        #[cfg_attr(not(windows), allow(unused_variables))]
        let Some((screen, scale)) = self.screen() else {
            return;
        };
        let bar = &manifest.surfaces[&SurfaceName::Bar];
        let height = self.heights.lock().unwrap().get(&name).copied();
        let r = layout::place(name, surface, bar, screen, height);
        let _ = window.set_size(LogicalSize::new(r.width, r.height));
        let _ = window.set_position(LogicalPosition::new(r.x, r.y));

        #[cfg(windows)]
        if name == SurfaceName::Bar {
            if let Ok(hwnd) = window.hwnd() {
                // Reserve the bar's normal height, not the height of an open menu.
                let strip = layout::place(name, surface, bar, screen, None);
                let px = |v: f64| (v * scale).round() as i32;
                let rect = (px(strip.x), px(strip.y), px(strip.x + strip.width), px(strip.y + strip.height));
                gesso_win::taskbar::reserve(hwnd.0 as isize, surface.anchor == Anchor::Top, rect);
            }
        }
    }

    fn is_open(&self, name: SurfaceName) -> bool {
        self.open.lock().unwrap().get(&name).copied().unwrap_or(false)
    }

    fn set_open(&self, name: SurfaceName, open: bool) {
        if self.open.lock().unwrap().insert(name, open).unwrap_or(false) == open {
            return;
        }
        self.on_main(move |me| {
            let Some(window) = me.window(name) else { return };
            if open {
                me.place(name);
                if name != SurfaceName::Bar || !me.fullscreen.load(Ordering::Relaxed) {
                    let _ = window.show();
                }
                if name == SurfaceName::Launcher {
                    // The window, then the page inside it, or typing goes nowhere.
                    let _ = window.set_focus();
                    let _ = AsRef::<tauri::Webview>::as_ref(&window).set_focus();
                }
            } else {
                let _ = window.hide();
            }
            // Not from the main thread: this waits for whatever event is being sent right now.
            let shell = me.shell.clone();
            std::thread::spawn(move || shell.surface_changed(name, open));
        });
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn toggle_launcher(&self) {
        if self.shell.manifest().surfaces.contains_key(&SurfaceName::Launcher) {
            self.set_open(SurfaceName::Launcher, !self.is_open(SurfaceName::Launcher));
        }
    }

    /// Step aside for games, videos and presentations.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn set_fullscreen(&self, on: bool) {
        self.fullscreen.store(on, Ordering::Relaxed);
        self.on_main(move |me| {
            if let Some(bar) = me.window(SurfaceName::Bar) {
                let _ = if on { bar.hide() } else { bar.show() };
            }
        });
    }

    pub fn show_manager(&self) {
        self.on_main(|me| {
            if let Some(window) = me.app.get_webview_window(MANAGER) {
                let _ = window.unminimize();
                let _ = window.set_focus();
                return;
            }
            let window = me.builder(MANAGER, "index.html", None, MANAGER).and_then(|b| {
                b.title("Gesso").inner_size(860.0, 620.0).min_inner_size(680.0, 460.0).center().build()
            });
            if let Err(e) = window {
                eprintln!("gesso: can't open the Gesso window: {e}");
            }
        });
    }

    /// Losing your taskbar to someone's bug is the worst thing a UI can do. If a bar shows no
    /// sign of life, go back to the default UI and say so.
    fn watch_for_broken_bar(&self) {
        if self.shell.is_default_ui() {
            return;
        }
        let (me, generation) = (self.me.clone(), self.generation.load(Ordering::SeqCst));
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(12));
            let Some(me) = me.upgrade() else { return };
            if me.generation.load(Ordering::SeqCst) == generation && !me.shell.bar_is_alive() {
                eprintln!("gesso: this UI's bar never started, going back to the default");
                me.shell.use_default();
                me.show_manager();
            }
        });
    }

    // ---- The Windows taskbar ----

    #[cfg(windows)]
    fn apply_taskbar(&self, config: &ShellConfig) {
        use gesso_win::taskbar;
        use std::os::windows::process::CommandExt;
        if !config.replace_taskbar {
            return taskbar::restore(&self.data);
        }
        // The guard comes first. Without something to bring the taskbar back, don't hide it.
        static GUARDED: AtomicBool = AtomicBool::new(false);
        if !GUARDED.load(Ordering::SeqCst) {
            let guard = std::env::current_exe().and_then(|exe| {
                std::process::Command::new(exe)
                    .args(["--guard", &std::process::id().to_string()])
                    .creation_flags(0x0800_0000) // no console window
                    .spawn()
            });
            if let Err(e) = guard {
                return eprintln!("gesso: keeping the Windows taskbar, the guard didn't start: {e}");
            }
            GUARDED.store(true, Ordering::SeqCst);
        }
        if let Err(e) = taskbar::hide(&self.data) {
            eprintln!("gesso: keeping the Windows taskbar: {e}");
        }
    }
    #[cfg(not(windows))]
    fn apply_taskbar(&self, _: &ShellConfig) {}

    pub fn put_taskbar_back(&self) {
        #[cfg(windows)]
        gesso_win::taskbar::restore(&self.data);
    }
}

impl Host for AppHost {
    fn surface(&self, name: SurfaceName, op: SurfaceOp) -> Result<(), ApiError> {
        let mut open = match op {
            SurfaceOp::Open => true,
            SurfaceOp::Close => false,
            SurfaceOp::Toggle => !self.is_open(name),
        };
        // Clicking the bar's launcher button takes focus from the launcher, which closes it,
        // just before the click arrives here and would open it again.
        if name == SurfaceName::Launcher && op == SurfaceOp::Toggle && open {
            let blurred = self.launcher_blurred.lock().unwrap().take();
            open = blurred.is_none_or(|at| at.elapsed() > Duration::from_millis(250));
        }
        self.set_open(name, open);
        Ok(())
    }

    fn resize(&self, name: SurfaceName, height: u32) -> Result<(), ApiError> {
        self.heights.lock().unwrap().insert(name, height);
        self.on_main(move |me| me.place(name));
        Ok(())
    }

    fn ui_changed(&self) {
        self.build();
    }

    fn config_changed(&self, config: &ShellConfig) {
        let config = config.clone();
        if self.shell.manifest().surfaces.contains_key(&SurfaceName::Widgets) {
            self.set_open(SurfaceName::Widgets, config.show_widgets);
        }
        self.on_main(move |me| {
            me.apply_taskbar(&config);
            me.place(SurfaceName::Bar);
        });
    }

    fn open_manager(&self) -> Result<(), ApiError> {
        self.show_manager();
        Ok(())
    }

    fn open_folder(&self, path: &Path) -> Result<(), ApiError> {
        let program = if cfg!(windows) { "explorer.exe" } else { "xdg-open" };
        std::process::Command::new(program).arg(path).spawn().map(drop).map_err(ApiError::failed)
    }

    fn download(&self, url: &str, max: u64) -> Result<Vec<u8>, ApiError> {
        let offline = |e| ApiError::failed(format!("Couldn't download: {e}"));
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .timeout_global(Some(Duration::from_secs(60)))
            .build()
            .into();
        let mut response = agent.get(url).call().map_err(offline)?;
        let mut bytes = Vec::new();
        response
            .body_mut()
            .as_reader()
            .take(max + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| ApiError::failed(format!("Couldn't download: {e}")))?;
        if bytes.len() as u64 > max {
            return Err(ApiError::failed("That download is too big"));
        }
        Ok(bytes)
    }

    fn quit(&self) {
        self.put_taskbar_back();
        self.app.exit(0);
    }
}
