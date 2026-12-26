use gesso_api::*;

pub type Result<T> = std::result::Result<T, ApiError>;

/// A window as the operating system describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct RawWindow {
    pub id: WindowId,
    pub title: String,
    /// The app id the window claims, if any.
    pub app_id: Option<String>,
    /// Full path of the program that owns it.
    pub exe: Option<String>,
    pub active: bool,
    pub minimized: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RawApp {
    pub id: AppId,
    pub name: String,
    /// Full path of the program it starts, used to match windows to apps.
    pub exe: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IconSource {
    App(AppId),
    Exe(String),
    Tray(String),
}

#[derive(Debug, Clone)]
pub struct Icon {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAction {
    Focus,
    Minimize,
    Close,
}

/// "Something about this changed, go look."
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Signal {
    Windows,
    Apps,
    Tray,
    System,
    Info,
}

/// The operating system. `gesso-win` is the real one, [`crate::mock`] is the pretend one.
///
/// Calls can come from any thread, several at a time.
pub trait Backend: Send + Sync {
    /// Windows a person would expect on a taskbar, in any order.
    fn windows(&self) -> Result<Vec<RawWindow>>;
    fn window_action(&self, id: &str, action: WindowAction) -> Result<()>;
    fn apps(&self) -> Result<Vec<RawApp>>;
    /// Only called with ids that `apps` returned.
    fn launch(&self, id: &str) -> Result<()>;
    /// What to pin on first run.
    fn suggested_pins(&self, apps: &[RawApp]) -> Vec<AppId>;
    fn icon(&self, source: &IconSource) -> Result<Icon>;
    /// Icons here are ignored. The shell asks for them with [`Backend::icon`].
    fn tray(&self) -> Result<Vec<TrayIcon>>;
    fn tray_click(&self, id: &str, button: MouseButton) -> Result<()>;
    fn show_native_taskbar(&self) -> Result<()>;
    fn dark(&self) -> bool;
    fn features(&self) -> Features;
    fn status(&self) -> Result<SystemStatus>;
    fn metrics(&self) -> Result<Metrics>;
    fn set_volume(&self, percent: u8) -> Result<()>;
    fn set_muted(&self, muted: bool) -> Result<()>;
    fn open_settings(&self, page: &str) -> Result<()>;
    fn power(&self, action: PowerAction) -> Result<()>;
    fn set_autostart(&self, on: bool) -> Result<()>;
    /// Start reporting changes. Called once.
    fn watch(&self, notify: Box<dyn Fn(Signal) + Send + Sync>);
}
