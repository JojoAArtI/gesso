use crate::SurfaceName;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use ts_rs::TS;

macro_rules! permissions {
    ($($(#[doc = $doc:literal])+ $variant:ident = $name:literal,)*) => {
        /// What a UI may do. Listed in `gesso.json` and shown to the user before first use.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
        pub enum Permission { $($(#[doc = $doc])+ #[serde(rename = $name)] $variant,)* }

        impl Permission {
            pub const ALL: &'static [Permission] = &[$(Self::$variant,)*];
            pub fn as_str(self) -> &'static str { match self { $(Self::$variant => $name,)* } }
            pub fn describe(self) -> &'static str {
                match self { $(Self::$variant => concat!($($doc),+).trim_ascii(),)* }
            }
        }
    };
}

permissions! {
    /// See your open windows and their titles
    WindowsRead = "windows:read",
    /// Focus, minimize and close windows
    WindowsControl = "windows:control",
    /// See your installed apps
    AppsRead = "apps:read",
    /// Open apps
    AppsLaunch = "apps:launch",
    /// Pin and unpin apps
    TaskbarPin = "taskbar:pin",
    /// See and click tray icons
    Tray = "tray",
    /// See battery, network name, volume and system load
    SystemRead = "system:read",
    /// Change volume and open Windows settings pages
    SystemControl = "system:control",
    /// Lock, sleep, restart and shut down
    SystemPower = "system:power",
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
pub enum Anchor {
    Top,
    Bottom,
    Left,
    Right,
    Center,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Where one surface goes and what it loads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Surface {
    /// HTML file, relative to `gesso.json`.
    pub entry: String,
    /// Logical pixels. The bar ignores this: it always spans the screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    pub height: u32,
    /// The bar must use `top` or `bottom`.
    pub anchor: Anchor,
    /// Gap to the anchored edges. The bar ignores this.
    #[serde(default)]
    pub margin: u32,
}

/// `gesso.json`, the file that makes a folder a Gesso UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    #[serde(rename = "$schema", default, skip_serializing)]
    #[ts(skip)]
    pub schema: Option<String>,
    /// Lowercase letters, digits and dashes. Must be unique in the registry.
    pub id: String,
    pub name: String,
    /// `major.minor.patch`
    pub version: String,
    /// The API version this UI was built for.
    pub api: u32,
    pub author: String,
    pub description: String,
    #[ts(type = "{ bar: Surface; launcher?: Surface; widgets?: Surface }")]
    pub surfaces: BTreeMap<SurfaceName, Surface>,
    #[serde(default)]
    pub permissions: BTreeSet<Permission>,
    /// HTTPS origins the UI may contact. Anything else is blocked.
    #[serde(default)]
    pub network: BTreeSet<String>,
}

/// The part of a manifest the user has to agree to.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Access {
    #[serde(default)]
    pub permissions: BTreeSet<Permission>,
    #[serde(default)]
    pub network: BTreeSet<String>,
}

impl Access {
    pub fn covers(&self, other: &Access) -> bool {
        other.permissions.is_subset(&self.permissions) && other.network.is_subset(&self.network)
    }
}

impl Manifest {
    pub fn access(&self) -> Access {
        Access { permissions: self.permissions.clone(), network: self.network.clone() }
    }
}
