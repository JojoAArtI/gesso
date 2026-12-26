use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Opaque window id. Valid until the window closes.
pub type WindowId = String;
/// Opaque app id. Stable across restarts, so it is safe to store.
pub type AppId = String;

/// One open window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    pub id: WindowId,
    pub title: String,
    pub app_id: AppId,
    pub app_name: String,
    /// Image URL, ready for `<img src>`.
    pub icon: Option<String>,
    pub active: bool,
    pub minimized: bool,
}

/// One installed app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub id: AppId,
    pub name: String,
    /// Image URL, ready for `<img src>`.
    pub icon: Option<String>,
    pub pinned: bool,
}

/// One slot on the taskbar: a pinned app, a running app, or both.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaskbarItem {
    pub app_id: AppId,
    pub name: String,
    pub icon: Option<String>,
    pub pinned: bool,
    /// False for programs Windows has no app entry for. They can't be pinned or launched.
    pub can_pin: bool,
    /// True when one of `windows` has focus.
    pub active: bool,
    /// Open windows, oldest first. Empty when the app isn't running.
    pub windows: Vec<WindowInfo>,
}

/// One notification-area icon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TrayIcon {
    pub id: String,
    pub tooltip: String,
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum MouseButton {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Battery {
    /// 0 to 100.
    pub percent: u8,
    pub charging: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum NetworkKind {
    Offline,
    Wifi,
    Wired,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Network {
    pub kind: NetworkKind,
    /// Network name, when Windows tells us.
    pub name: Option<String>,
    /// Wi-Fi strength, 0 to 5.
    pub bars: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Volume {
    /// 0 to 100.
    pub percent: u8,
    pub muted: bool,
}

/// Battery, network and sound. A field is null when the PC doesn't have that thing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    pub battery: Option<Battery>,
    pub network: Option<Network>,
    pub volume: Option<Volume>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Metrics {
    /// Whole-PC CPU use since the last call, 0 to 100.
    pub cpu_percent: u8,
    pub memory_percent: u8,
    #[ts(type = "number")]
    pub memory_used_mb: u64,
    #[ts(type = "number")]
    pub memory_total_mb: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum PowerAction {
    Lock,
    Sleep,
    Restart,
    Shutdown,
}

/// What this machine's backend can do. Check before showing a control that needs it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Features {
    /// `tray.list` returns other programs' tray icons. When false, offer `tray.showNative`.
    pub tray_icons: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    pub api_version: u32,
    pub version: String,
    /// True when Windows is set to dark mode.
    pub dark: bool,
    pub features: Features,
}

/// The three places a UI can draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum SurfaceName {
    /// Always on screen, along the top or bottom edge. Other windows keep clear of it.
    Bar,
    /// Opens over everything on Alt+Space. Closes when it loses focus.
    Launcher,
    /// Sits on the desktop, behind every window.
    Widgets,
}

impl SurfaceName {
    pub const ALL: [Self; 3] = [Self::Bar, Self::Launcher, Self::Widgets];
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bar => "bar",
            Self::Launcher => "launcher",
            Self::Widgets => "widgets",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceState {
    pub surface: SurfaceName,
    pub visible: bool,
}

/// Why a call failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// No such method, or the parameters have the wrong shape.
    BadRequest,
    /// The UI's manifest doesn't ask for the permission this needs.
    PermissionDenied,
    /// The window, app or UI is gone.
    NotFound,
    /// This PC or this version of Gesso can't do it.
    Unsupported,
    /// The user hasn't accepted this UI's permissions yet.
    NeedsConsent,
    Failed,
}

/// What a rejected call throws.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: String,
}

impl ApiError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
    pub fn bad(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::BadRequest, message)
    }
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Unsupported, message)
    }
    pub fn failed(message: impl std::fmt::Display) -> Self {
        Self::new(ErrorCode::Failed, message.to_string())
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for ApiError {}

/// A UI on this PC, as the Gesso window shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InstalledUi {
    pub manifest: crate::Manifest,
    pub active: bool,
    /// Ships with Gesso, so it can't be removed.
    pub built_in: bool,
    /// The user has accepted everything the manifest asks for.
    pub accepted: bool,
}

/// One entry in `community/registry.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RegistryEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    /// Source code. Required, so people can read what they install.
    pub source: String,
    /// HTTPS link to the packed `.gesso.zip`.
    pub download: String,
    /// SHA-256 of that file, lowercase hex.
    pub sha256: String,
    pub screenshot: Option<String>,
}

/// Options for the shell itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct ShellConfig {
    /// Hide the Windows taskbar while Gesso runs.
    pub replace_taskbar: bool,
    pub show_widgets: bool,
    pub start_with_windows: bool,
}

impl Default for ShellConfig {
    fn default() -> Self {
        Self { replace_taskbar: true, show_widgets: true, start_with_windows: false }
    }
}
