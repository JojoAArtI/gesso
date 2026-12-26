use crate::*;
use serde::{Deserialize, Serialize};
use ts_rs::{Config, TS};

/// Who may make a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// Any UI.
    Nothing,
    /// A UI whose manifest lists this permission.
    Permission(Permission),
    /// Only Gesso's own window. No manifest can ask for this.
    Manage,
}

pub struct MethodSpec {
    pub name: &'static str,
    pub doc: &'static str,
    pub need: Need,
    pub params: Vec<(&'static str, String)>,
    pub result: String,
}

macro_rules! api {
    ($(
        $(#[doc = $doc:literal])+
        $need:expr => $variant:ident = $name:literal ( $($p:ident : $pt:ty),* ) -> $ret:ty;
    )*) => {
        /// Every call a UI can make. On the wire: `{ "method": "...", "params": { ... } }`.
        #[derive(Debug, Clone, PartialEq, Deserialize)]
        #[serde(tag = "method", content = "params")]
        pub enum Call {
            $( $(#[doc = $doc])+ #[serde(rename = $name)] $variant { $($p: $pt),* }, )*
        }

        impl Call {
            pub fn need(&self) -> Need {
                use Need::*; use crate::Permission::*;
                #[allow(unused_variables)]
                match self { $(Self::$variant { .. } => $need,)* }
            }
        }

        pub fn methods(cfg: &Config) -> Vec<MethodSpec> {
            use Need::*; use crate::Permission::*;
            vec![$(MethodSpec {
                name: $name,
                doc: concat!($($doc),+).trim_ascii(),
                need: $need,
                params: vec![$((stringify!($p), <$pt as TS>::name(cfg))),*],
                result: <$ret as TS>::name(cfg),
            },)*]
        }
    };
}

api! {
    /// All open windows, oldest first.
    Permission(WindowsRead) => WindowsList = "windows.list"() -> Vec<WindowInfo>;
    /// Bring a window to the front, restoring it if it's minimized.
    Permission(WindowsControl) => WindowsFocus = "windows.focus"(id: WindowId) -> ();
    /// Minimize a window.
    Permission(WindowsControl) => WindowsMinimize = "windows.minimize"(id: WindowId) -> ();
    /// What clicking a taskbar button does: minimize the window if it has focus, otherwise focus it.
    Permission(WindowsControl) => WindowsToggle = "windows.toggle"(id: WindowId) -> ();
    /// Ask a window to close. The app may still show a save prompt.
    Permission(WindowsControl) => WindowsClose = "windows.close"(id: WindowId) -> ();
    /// Every installed app, A to Z.
    Permission(AppsRead) => AppsList = "apps.list"() -> Vec<AppInfo>;
    /// Best matches first. Apps you open often rank higher. An empty query returns the most used.
    Permission(AppsRead) => AppsSearch = "apps.search"(query: String, limit: u32) -> Vec<AppInfo>;
    /// Open an app, or a new window of it.
    Permission(AppsLaunch) => AppsLaunch = "apps.launch"(id: AppId) -> ();
    /// Pinned and running apps, in display order.
    Permission(WindowsRead) => TaskbarItems = "taskbar.items"() -> Vec<TaskbarItem>;
    /// Pin an app after the ones already pinned.
    Permission(TaskbarPin) => TaskbarPin = "taskbar.pin"(id: AppId) -> ();
    /// Unpin an app.
    Permission(TaskbarPin) => TaskbarUnpin = "taskbar.unpin"(id: AppId) -> ();
    /// Set the whole order of the pinned apps. Send exactly the ids that are pinned now.
    Permission(TaskbarPin) => TaskbarReorder = "taskbar.reorder"(ids: Vec<AppId>) -> ();
    /// Other programs' tray icons. Empty unless `features.trayIcons` is true.
    Permission(Tray) => TrayList = "tray.list"() -> Vec<TrayIcon>;
    /// Click a tray icon.
    Permission(Tray) => TrayClick = "tray.click"(id: String, button: MouseButton) -> ();
    /// Show the Windows taskbar for a few seconds, so its tray icons can be reached.
    Permission(Tray) => TrayShowNative = "tray.showNative"() -> ();
    /// Version, theme and supported features.
    Nothing => SystemInfo = "system.info"() -> SystemInfo;
    /// Battery, network and volume.
    Permission(SystemRead) => SystemStatus = "system.status"() -> SystemStatus;
    /// CPU and memory use. Poll it every second or slower.
    Permission(SystemRead) => SystemMetrics = "system.metrics"() -> Metrics;
    /// Set the volume, 0 to 100.
    Permission(SystemControl) => SystemSetVolume = "system.setVolume"(percent: u8) -> ();
    /// Mute or unmute.
    Permission(SystemControl) => SystemSetMuted = "system.setMuted"(muted: bool) -> ();
    /// Open a Windows settings page by its `ms-settings:` name, such as `network-wifi`. Empty opens the home page.
    Permission(SystemControl) => SystemOpenSettings = "system.openSettings"(page: String) -> ();
    /// Lock, sleep, restart or shut down.
    Permission(SystemPower) => SystemPower = "system.power"(action: PowerAction) -> ();
    /// Everything this UI has saved.
    Nothing => SettingsAll = "settings.all"() -> Settings;
    /// Save a value for this UI. Null removes it. Other UIs can't see it.
    Nothing => SettingsSet = "settings.set"(key: String, value: Json) -> ();
    /// Open one of this UI's surfaces.
    Nothing => SurfaceOpen = "surface.open"(name: SurfaceName) -> ();
    /// Close one of this UI's surfaces. The bar can't be closed.
    Nothing => SurfaceClose = "surface.close"(name: SurfaceName) -> ();
    /// Open a surface if it's closed, close it if it's open.
    Nothing => SurfaceToggle = "surface.toggle"(name: SurfaceName) -> ();
    /// Change the calling surface's height, for menus that grow out of the bar. The space kept clear for the bar doesn't change.
    Nothing => SurfaceResize = "surface.resize"(height: u32) -> ();
    /// Open the Gesso window, where people switch UIs.
    Nothing => ShellManage = "shell.manage"() -> ();
    /// UIs on this PC.
    Manage => ManageUis = "manage.uis"() -> Vec<InstalledUi>;
    /// Switch to a UI. `accept` is what the user agreed to, and must cover the manifest.
    Manage => ManageActivate = "manage.activate"(id: String, accept: Option<Access>) -> ();
    /// The community list.
    Manage => ManageRegistry = "manage.registry"() -> Vec<RegistryEntry>;
    /// Download a UI from the community list, check it and put it on this PC. Doesn't switch to it.
    Manage => ManageInstall = "manage.install"(id: String) -> InstalledUi;
    /// Delete a UI and its saved settings.
    Manage => ManageRemove = "manage.remove"(id: String) -> ();
    /// Shell options.
    Manage => ManageConfig = "manage.config"() -> ShellConfig;
    /// Change shell options.
    Manage => ManageSetConfig = "manage.setConfig"(config: ShellConfig) -> ();
    /// Open the folder UIs live in.
    Manage => ManageOpenFolder = "manage.openFolder"() -> ();
    /// Close Gesso and bring the Windows taskbar back.
    Manage => ManageQuit = "manage.quit"() -> ();
}

/// A UI's saved values.
pub type Settings = std::collections::BTreeMap<String, Json>;

/// Any JSON value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(type = "unknown")]
pub struct Json(pub serde_json::Value);

macro_rules! events {
    ($( $(#[doc = $doc:literal])+ $need:expr => $variant:ident = $name:literal ($t:ty); )*) => {
        /// Pushed to a UI when something changes. Each one carries the full new state, so a UI
        /// can replace what it has and never needs to merge.
        #[derive(Debug, Clone, PartialEq, Serialize)]
        #[serde(tag = "type", content = "data")]
        pub enum Event {
            $( $(#[doc = $doc])+ #[serde(rename = $name)] $variant($t), )*
        }

        impl Event {
            pub fn need(&self) -> Need {
                use Need::*; use crate::Permission::*;
                match self { $(Self::$variant(_) => $need,)* }
            }
        }

        pub fn events(cfg: &Config) -> Vec<EventSpec> {
            use Need::*; use crate::Permission::*;
            vec![$(EventSpec {
                name: $name,
                doc: concat!($($doc),+).trim_ascii(),
                need: $need,
                data: <$t as TS>::name(cfg),
            },)*]
        }
    };
}

pub struct EventSpec {
    pub name: &'static str,
    pub doc: &'static str,
    pub need: Need,
    pub data: String,
}

events! {
    /// A window opened, closed, got focus or changed its title.
    Permission(WindowsRead) => WindowsChanged = "windows.changed"(Vec<WindowInfo>);
    /// Anything about the taskbar's buttons changed.
    Permission(WindowsRead) => TaskbarChanged = "taskbar.changed"(Vec<TaskbarItem>);
    /// A tray icon came, went or changed.
    Permission(Tray) => TrayChanged = "tray.changed"(Vec<TrayIcon>);
    /// Battery, network or volume changed.
    Permission(SystemRead) => SystemChanged = "system.changed"(SystemStatus);
    /// Theme or features changed.
    Nothing => InfoChanged = "info.changed"(SystemInfo);
    /// This UI's saved values changed, from any of its surfaces.
    Nothing => SettingsChanged = "settings.changed"(Settings);
    /// A surface opened or closed.
    Nothing => SurfaceChanged = "surface.changed"(SurfaceState);
}

impl Call {
    /// Parse a call from the wire. Leaving `params` out is fine when there are none.
    pub fn parse(method: &str, params: serde_json::Value) -> Result<Self, ApiError> {
        let params = if params.is_null() { serde_json::json!({}) } else { params };
        serde_json::from_value(serde_json::json!({ "method": method, "params": params }))
            .map_err(|e| ApiError::bad(format!("{method}: {e}")))
    }
}
