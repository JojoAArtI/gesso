//! A pretend Windows, for previews, tests and working on Gesso from a Mac or Linux PC.

use crate::backend::*;
use gesso_api::*;
use std::sync::{Arc, Mutex};

/// name, tile colour, glyph (drawn in white on a 48x48 tile)
const APPS: &[(&str, &str, &str)] = &[
    ("Calculator", "#5B6470", r#"<path d="M15 18h18M15 30h18M24 13v10M20 34l8-8M20 26l8 8"/>"#),
    (
        "Calendar",
        "#C8452F",
        r#"<rect x="13" y="14" width="22" height="21" rx="3"/><path d="M13 21h22M19 11v5M29 11v5"/>"#,
    ),
    (
        "Camera",
        "#6A4FA3",
        r#"<rect x="11" y="16" width="26" height="19" rx="4"/><circle cx="24" cy="25.5" r="5"/>"#,
    ),
    ("Clock", "#33475B", r#"<circle cx="24" cy="24" r="12"/><path d="M24 17v7l5 3"/>"#),
    ("Code", "#1F6FB2", r#"<path d="M19 16l-8 8 8 8M29 16l8 8-8 8"/>"#),
    ("Files", "#C98A12", r#"<path d="M11 33V16h9l3 4h14v13z"/>"#),
    ("Mail", "#2A7F9E", r#"<rect x="11" y="15" width="26" height="18" rx="2"/><path d="M12 17l12 9 12-9"/>"#),
    (
        "Maps",
        "#3B8254",
        r#"<path d="M24 36s9-9 9-15a9 9 0 0 0-18 0c0 6 9 15 9 15z"/><circle cx="24" cy="21" r="3"/>"#,
    ),
    (
        "Music",
        "#B23A6B",
        r#"<circle cx="18" cy="32" r="4"/><circle cx="31" cy="29" r="4"/><path d="M22 32V15l13-3v17"/>"#,
    ),
    ("Notes", "#A3711B", r#"<path d="M15 12h13l6 6v18H15zM20 22h9M20 28h9"/>"#),
    (
        "Paint",
        "#D0602B",
        r#"<path d="M33 12L21 26M21 26c-4 0-6 3-6 6 0 2-1 3-3 4 6 1 12-1 12-6 0-2-1-4-3-4z"/>"#,
    ),
    (
        "Photos",
        "#4B7A2E",
        r#"<rect x="11" y="13" width="26" height="22" rx="3"/><path d="M12 31l8-8 6 6 4-4 6 6"/>"#,
    ),
    (
        "Settings",
        "#4A5560",
        r#"<circle cx="24" cy="24" r="5"/><path d="M24 11v5M24 32v5M11 24h5M32 24h5M15 15l3 3M30 30l3 3M33 15l-3 3M18 30l-3 3"/>"#,
    ),
    ("Terminal", "#22313A", r#"<path d="M13 16l8 8-8 8M24 33h11"/>"#),
    (
        "Web Browser",
        "#1C5FA8",
        r#"<circle cx="24" cy="24" r="12"/><path d="M12 24h24M24 12c5 5 5 19 0 24M24 12c-5 5-5 19 0 24"/>"#,
    ),
];

struct Desktop {
    windows: Vec<RawWindow>,
    next: u32,
    dark: bool,
    status: SystemStatus,
    tick: u32,
    apps_broken: bool,
}

impl Desktop {
    fn open(&mut self, app: &str, title: &str) {
        self.windows.iter_mut().for_each(|w| w.active = false);
        self.windows.push(RawWindow {
            id: self.next.to_string(),
            title: title.into(),
            app_id: Some(app.into()),
            exe: None,
            active: true,
            minimized: false,
        });
        self.next += 1;
    }
}

type Notify = Arc<Mutex<Option<Box<dyn Fn(Signal) + Send + Sync>>>>;

pub struct Mock {
    desktop: Mutex<Desktop>,
    notify: Notify,
}

impl Default for Mock {
    fn default() -> Self {
        let mut desktop = Desktop {
            windows: vec![],
            next: 1,
            dark: false,
            status: SystemStatus {
                battery: Some(Battery { percent: 82, charging: false }),
                network: Some(Network {
                    kind: NetworkKind::Wifi,
                    name: Some("Studio".into()),
                    bars: Some(4),
                }),
                volume: Some(Volume { percent: 40, muted: false }),
            },
            tick: 0,
            apps_broken: false,
        };
        desktop.open("files", "Holiday photos");
        desktop.open("files", "Downloads");
        desktop.open("music", "Side B");
        desktop.open("web-browser", "How to stretch a canvas");
        Self { desktop: Mutex::new(desktop), notify: Notify::default() }
    }
}

impl Mock {
    fn changed(&self, signal: Signal) {
        if let Some(notify) = &*self.notify.lock().unwrap() {
            notify(signal);
        }
    }
    fn edit<T>(&self, signal: Signal, f: impl FnOnce(&mut Desktop) -> T) -> T {
        let out = f(&mut self.desktop.lock().unwrap());
        self.changed(signal);
        out
    }
    pub fn set_dark(&self, dark: bool) {
        self.edit(Signal::Info, |d| d.dark = dark);
    }
    /// Pretend the app list stopped working.
    pub fn break_apps(&self) {
        self.edit(Signal::Apps, |d| d.apps_broken = true);
    }
    /// Pretend some program opened a window by itself.
    pub fn open_window(&self, app_id: Option<&str>, exe: Option<&str>, title: &str) {
        self.edit(Signal::Windows, |d| {
            d.open("", title);
            let w = d.windows.last_mut().unwrap();
            w.app_id = app_id.map(Into::into);
            w.exe = exe.map(Into::into);
        });
    }
}

fn id(name: &str) -> String {
    name.to_lowercase().replace(' ', "-")
}

impl Backend for Mock {
    fn windows(&self) -> Result<Vec<RawWindow>> {
        Ok(self.desktop.lock().unwrap().windows.clone())
    }
    fn window_action(&self, id: &str, action: WindowAction) -> Result<()> {
        self.edit(Signal::Windows, |d| match action {
            WindowAction::Focus => d.windows.iter_mut().for_each(|w| {
                w.active = w.id == id;
                w.minimized &= w.id != id;
            }),
            WindowAction::Minimize => d.windows.iter_mut().filter(|w| w.id == id).for_each(|w| {
                w.active = false;
                w.minimized = true;
            }),
            WindowAction::Close => d.windows.retain(|w| w.id != id),
        });
        Ok(())
    }
    fn apps(&self) -> Result<Vec<RawApp>> {
        if self.desktop.lock().unwrap().apps_broken {
            return Err(ApiError::failed("broken on purpose"));
        }
        Ok(APPS
            .iter()
            .map(|(name, ..)| RawApp {
                id: id(name),
                name: name.to_string(),
                exe: Some(format!(r"C:\Apps\{}.exe", id(name))),
            })
            .collect())
    }
    fn launch(&self, id: &str) -> Result<()> {
        let name = APPS.iter().map(|a| a.0).find(|n| self::id(n) == id).unwrap_or("Untitled");
        self.edit(Signal::Windows, |d| d.open(id, name));
        Ok(())
    }
    fn suggested_pins(&self, _: &[RawApp]) -> Vec<AppId> {
        ["files", "web-browser", "mail", "calendar"].map(String::from).into()
    }
    fn icon(&self, source: &IconSource) -> Result<Icon> {
        let wanted = match source {
            IconSource::App(id) => id.as_str(),
            _ => "",
        };
        let (color, glyph) = APPS
            .iter()
            .find(|a| id(a.0) == wanted)
            .map_or(("#5B6470", r#"<rect x="14" y="14" width="20" height="20" rx="3"/>"#), |a| (a.1, a.2));
        Ok(Icon {
            mime: "image/svg+xml",
            bytes: format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 48 48"><rect x="3" y="3" width="42" height="42" rx="10" fill="{color}"/><g fill="none" stroke="#fff" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round">{glyph}</g></svg>"##
            )
            .into_bytes(),
        })
    }
    fn tray(&self) -> Result<Vec<TrayIcon>> {
        Ok(vec![])
    }
    fn tray_click(&self, _: &str, _: MouseButton) -> Result<()> {
        Err(ApiError::not_found("That tray icon is gone"))
    }
    fn show_native_taskbar(&self) -> Result<()> {
        Ok(())
    }
    fn dark(&self) -> bool {
        self.desktop.lock().unwrap().dark
    }
    fn features(&self) -> Features {
        Features::default()
    }
    fn status(&self) -> Result<SystemStatus> {
        Ok(self.desktop.lock().unwrap().status.clone())
    }
    fn metrics(&self) -> Result<Metrics> {
        let mut d = self.desktop.lock().unwrap();
        d.tick += 1;
        let wave = (d.tick as f64 / 3.0).sin() * 12.0 + (d.tick as f64 / 1.3).sin() * 6.0;
        Ok(Metrics {
            cpu_percent: (28.0 + wave) as u8,
            memory_percent: 46,
            memory_used_mb: 7_536,
            memory_total_mb: 16_384,
        })
    }
    fn set_volume(&self, percent: u8) -> Result<()> {
        self.desktop.lock().unwrap().status.volume.as_mut().unwrap().percent = percent;
        Ok(())
    }
    fn set_muted(&self, muted: bool) -> Result<()> {
        self.desktop.lock().unwrap().status.volume.as_mut().unwrap().muted = muted;
        Ok(())
    }
    fn open_settings(&self, _: &str) -> Result<()> {
        self.launch("settings")
    }
    fn power(&self, action: PowerAction) -> Result<()> {
        eprintln!("mock: would {action:?}");
        Ok(())
    }
    fn set_autostart(&self, _: bool) -> Result<()> {
        Ok(())
    }
    fn watch(&self, notify: Box<dyn Fn(Signal) + Send + Sync>) {
        *self.notify.lock().unwrap() = Some(notify);
    }
}
