//! Everything that touches Windows itself.
//!
//! Only documented Win32 and WinRT calls. Nothing is injected into other programs and no
//! system file is changed, so quitting Gesso puts everything back.
#![cfg(windows)]

mod apps;
mod icons;
mod sta;
mod system;
pub mod taskbar;
mod watch;
pub mod windows_list;

use gesso_api::*;
use gesso_core::backend::*;
use sta::Sta;
use std::sync::{Arc, Mutex};

pub use watch::HostEvent;

fn failed(e: windows::core::Error) -> ApiError {
    let (text, code) = (e.message(), e.code().0);
    ApiError::failed(if text.is_empty() { format!("Windows error {code:#x}") } else { text })
}

/// A null-terminated UTF-16 string.
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

type OnEvent = Box<dyn Fn(HostEvent) + Send + Sync>;

pub struct WinBackend {
    /// Shell and audio objects want one thread that sets up COM and stays put.
    sta: Sta,
    windows: windows_list::Lister,
    cpu: Mutex<system::CpuMeter>,
    on_host_event: Mutex<Option<OnEvent>>,
}

impl WinBackend {
    /// `on_event` hears about shortcuts and full-screen apps.
    pub fn new(on_event: impl Fn(HostEvent) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self {
            sta: Sta::start(),
            windows: Default::default(),
            cpu: Default::default(),
            on_host_event: Mutex::new(Some(Box::new(on_event))),
        })
    }
}

impl Backend for WinBackend {
    fn windows(&self) -> Result<Vec<RawWindow>> {
        Ok(self.windows.list())
    }
    fn window_action(&self, id: &str, action: WindowAction) -> Result<()> {
        windows_list::act(id, action)
    }
    fn apps(&self) -> Result<Vec<RawApp>> {
        self.sta.run(|| apps::list().map_err(failed))
    }
    fn launch(&self, id: &str) -> Result<()> {
        let target = format!(r"shell:AppsFolder\{id}");
        self.sta.run(move || apps::open(&target))
    }
    fn suggested_pins(&self, apps: &[RawApp]) -> Vec<AppId> {
        apps::current_pins(apps)
    }
    fn icon(&self, source: &IconSource) -> Result<Icon> {
        let path = match source {
            IconSource::App(id) => format!(r"shell:AppsFolder\{id}"),
            IconSource::Exe(path) => path.clone(),
            IconSource::Tray(_) => return Err(ApiError::unsupported("Tray icons aren't available yet")),
        };
        self.sta.run(move || icons::load(&path))
    }
    fn tray(&self) -> Result<Vec<TrayIcon>> {
        Ok(vec![])
    }
    fn tray_click(&self, _: &str, _: MouseButton) -> Result<()> {
        Err(ApiError::unsupported("Tray icons aren't available yet"))
    }
    fn show_native_taskbar(&self) -> Result<()> {
        taskbar::peek();
        Ok(())
    }
    fn dark(&self) -> bool {
        system::dark()
    }
    fn features(&self) -> Features {
        Features { tray_icons: false }
    }
    fn status(&self) -> Result<SystemStatus> {
        self.sta.run(|| Ok(system::status()))
    }
    fn metrics(&self) -> Result<Metrics> {
        self.cpu.lock().unwrap_or_else(|e| e.into_inner()).metrics().map_err(failed)
    }
    fn set_volume(&self, percent: u8) -> Result<()> {
        self.sta.run(move || system::set_volume(percent).map_err(failed))
    }
    fn set_muted(&self, muted: bool) -> Result<()> {
        self.sta.run(move || system::set_muted(muted).map_err(failed))
    }
    fn open_settings(&self, page: &str) -> Result<()> {
        let target = format!("ms-settings:{page}");
        self.sta.run(move || apps::open(&target))
    }
    fn power(&self, action: PowerAction) -> Result<()> {
        system::power(action)
    }
    fn set_autostart(&self, on: bool) -> Result<()> {
        system::set_autostart(on)
    }
    fn watch(&self, notify: Box<dyn Fn(Signal) + Send + Sync>) {
        if let Some(on_event) = self.on_host_event.lock().unwrap().take() {
            watch::start(notify, on_event);
        }
    }
}
