use crate::backend::*;
use crate::package::{self, Source};
use crate::search;
use crate::state::Store;
use gesso_api::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Who is calling. The host works this out from the window, never from what the page says.
#[derive(Debug, Clone)]
pub struct Caller {
    /// None for Gesso's own window.
    pub ui: Option<String>,
    pub surface: Option<SurfaceName>,
    pub access: Access,
}

impl Caller {
    pub fn manager() -> Self {
        Self { ui: None, surface: None, access: Access::default() }
    }

    pub fn may(&self, need: Need) -> bool {
        match need {
            Need::Nothing => true,
            Need::Permission(p) => self.ui.is_none() || self.access.permissions.contains(&p),
            Need::Manage => self.ui.is_none(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceOp {
    Open,
    Close,
    Toggle,
}

/// Whatever puts surfaces on a screen: the real app, or the preview server.
pub trait Host: Send + Sync {
    fn surface(&self, name: SurfaceName, op: SurfaceOp) -> Result<()>;
    fn resize(&self, name: SurfaceName, height: u32) -> Result<()>;
    /// The active UI is a different one now. Rebuild every surface.
    fn ui_changed(&self);
    fn config_changed(&self, config: &ShellConfig);
    fn open_manager(&self) -> Result<()>;
    fn open_folder(&self, path: &std::path::Path) -> Result<()>;
    /// HTTPS GET, giving up past `max` bytes.
    fn download(&self, url: &str, max: u64) -> Result<Vec<u8>>;
    fn quit(&self);
}

/// A UI that ships with Gesso.
#[derive(Clone)]
pub struct BuiltIn {
    pub id: &'static str,
    pub source: Source,
}

struct Active {
    manifest: Manifest,
    source: Source,
}

type Sink = Box<dyn Fn(&Event) -> bool + Send>;

struct Subscriber {
    caller: Caller,
    sink: Sink,
}

/// Last events sent, so nothing goes out when nothing changed.
#[derive(Default)]
struct Outbox {
    subscribers: Vec<Subscriber>,
    last: HashMap<&'static str, Event>,
}

pub struct Shell {
    backend: Arc<dyn Backend>,
    host: Mutex<Option<Arc<dyn Host>>>,
    uis_dir: PathBuf,
    built_in: Vec<BuiltIn>,
    registry_url: Option<String>,
    bundled_registry: &'static [u8],
    store: Mutex<Store>,
    active: Mutex<Arc<Active>>,
    apps: Mutex<Option<Arc<Vec<RawApp>>>>,
    /// Windows in the order they were first seen, so taskbar buttons don't jump around.
    order: Mutex<Vec<WindowId>>,
    /// Only icons we handed out can be fetched. A UI can't name a file of its choosing.
    icon_keys: Mutex<HashMap<String, IconSource>>,
    icon_cache: Mutex<HashMap<String, Arc<Icon>>>,
    outbox: Mutex<Outbox>,
    bar_alive: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shell {
    /// `built_in[0]` is the default UI. It must be valid: it's what everything falls back to.
    pub fn new(
        backend: Arc<dyn Backend>,
        data_dir: PathBuf,
        built_in: Vec<BuiltIn>,
        registry_url: Option<String>,
        bundled_registry: &'static [u8],
    ) -> std::result::Result<Arc<Self>, String> {
        let store = Store::open(&data_dir.join("state.json"));
        let default = built_in.first().ok_or("No built-in UI")?;
        let fallback = Active { manifest: default.source.manifest()?, source: default.source.clone() };
        let shell = Self {
            backend,
            host: Mutex::new(None),
            uis_dir: data_dir.join("uis"),
            built_in,
            registry_url,
            bundled_registry,
            store: Mutex::new(store),
            active: Mutex::new(Arc::new(fallback)),
            apps: Mutex::new(None),
            order: Mutex::default(),
            icon_keys: Mutex::default(),
            icon_cache: Mutex::default(),
            outbox: Mutex::default(),
            bar_alive: AtomicBool::new(false),
        };
        let wanted = lock(&shell.store).state.active_ui.clone();
        if let Some(id) = wanted {
            match shell.load(&id) {
                Ok(active) => *lock(&shell.active) = Arc::new(active),
                Err(e) => eprintln!("gesso: can't use {id}, using the default. {e}"),
            }
        }
        Ok(Arc::new(shell))
    }

    /// Connect the host and start watching the system.
    pub fn start(self: &Arc<Self>, host: Arc<dyn Host>) {
        *lock(&self.host) = Some(host);
        let shell = Arc::downgrade(self);
        self.backend.watch(Box::new(move |signal| {
            if let Some(shell) = shell.upgrade() {
                shell.on_signal(signal);
            }
        }));
    }

    fn host(&self) -> Result<Arc<dyn Host>> {
        lock(&self.host).clone().ok_or_else(|| ApiError::failed("Gesso is still starting"))
    }

    // ---- The active UI ----

    pub fn manifest(&self) -> Manifest {
        lock(&self.active).manifest.clone()
    }

    pub fn config(&self) -> ShellConfig {
        lock(&self.store).state.config.clone()
    }

    pub fn is_default_ui(&self) -> bool {
        lock(&self.active).manifest.id == self.built_in[0].id
    }

    /// The identity to give a surface of the active UI.
    pub fn caller(&self, surface: SurfaceName) -> Caller {
        let active = lock(&self.active);
        Caller {
            ui: Some(active.manifest.id.clone()),
            surface: Some(surface),
            access: active.manifest.access(),
        }
    }

    /// A file of the active UI.
    pub fn file(&self, path: &str) -> Option<Vec<u8>> {
        let active = lock(&self.active).clone();
        active.source.read(path)
    }

    /// True once the active UI's bar has made a call. A bar that never does is broken.
    pub fn bar_is_alive(&self) -> bool {
        self.bar_alive.load(Ordering::Relaxed)
    }

    /// Go back to the default UI, whatever state the current one is in.
    pub fn use_default(&self) {
        let default = &self.built_in[0];
        if let Ok(manifest) = default.source.manifest() {
            let _ = lock(&self.store).update(|s| s.active_ui = None);
            self.switch(Active { manifest, source: default.source.clone() });
        }
    }

    fn switch(&self, active: Active) {
        *lock(&self.active) = Arc::new(active);
        self.bar_alive.store(false, Ordering::Relaxed);
        lock(&self.outbox).subscribers.retain(|s| s.caller.ui.is_none());
        if let Ok(host) = self.host() {
            host.ui_changed();
        }
    }

    fn source(&self, id: &str) -> Option<Source> {
        if let Some(b) = self.built_in.iter().find(|b| b.id == id) {
            return Some(b.source.clone());
        }
        let folder = self.uis_dir.join(id);
        (package::is_valid_id(id) && folder.is_dir()).then_some(Source::Folder(folder))
    }

    fn load(&self, id: &str) -> Result<Active> {
        let source = self.source(id).ok_or_else(|| ApiError::not_found(format!("{id} isn't on this PC")))?;
        let manifest = source.manifest().map_err(ApiError::failed)?;
        if manifest.id != id {
            return Err(ApiError::failed(format!("The folder is {id} but gesso.json says {}", manifest.id)));
        }
        if !self.is_accepted(&manifest) {
            return Err(ApiError::new(
                ErrorCode::NeedsConsent,
                format!("{} asks for permissions you haven't accepted", manifest.name),
            ));
        }
        Ok(Active { manifest, source })
    }

    fn is_accepted(&self, manifest: &Manifest) -> bool {
        self.built_in.iter().any(|b| b.id == manifest.id)
            || lock(&self.store)
                .state
                .accepted
                .get(&manifest.id)
                .cloned()
                .unwrap_or_default()
                .covers(&manifest.access())
    }

    fn installed(&self, manifest: Manifest) -> InstalledUi {
        InstalledUi {
            active: lock(&self.active).manifest.id == manifest.id,
            built_in: self.built_in.iter().any(|b| b.id == manifest.id),
            accepted: self.is_accepted(&manifest),
            manifest,
        }
    }

    fn uis(&self) -> Vec<InstalledUi> {
        let mut out: Vec<_> = self.built_in.iter().filter_map(|b| b.source.manifest().ok()).collect();
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&self.uis_dir).into_iter().flatten().flatten() {
            let id = entry.file_name().to_string_lossy().into_owned();
            if !package::is_valid_id(&id) || self.built_in.iter().any(|b| b.id == id) {
                continue;
            }
            match Source::Folder(entry.path()).manifest() {
                Ok(m) if m.id == id => found.push(m),
                Ok(m) => eprintln!("gesso: skipping {id}, its gesso.json says {}", m.id),
                Err(e) => eprintln!("gesso: skipping {id}. {e}"),
            }
        }
        found.sort_by_key(|m: &Manifest| m.name.to_lowercase());
        out.extend(found);
        out.into_iter().map(|m| self.installed(m)).collect()
    }

    fn registry(&self) -> Result<Vec<RegistryEntry>> {
        let bytes = match &self.registry_url {
            Some(url) => self.host()?.download(url, 4 * 1024 * 1024)?,
            None => self.bundled_registry.to_vec(),
        };
        package::parse_registry(&bytes, false).map_err(ApiError::failed)
    }

    fn install(&self, id: &str) -> Result<InstalledUi> {
        if self.built_in.iter().any(|b| b.id == id) {
            return Err(ApiError::bad(format!("{id} comes with Gesso")));
        }
        let entry = self
            .registry()?
            .into_iter()
            .find(|e| e.id == id)
            .ok_or_else(|| ApiError::not_found(format!("{id} isn't in the community list")))?;
        let bytes = self.host()?.download(&entry.download, package::MAX_BYTES)?;
        if package::sha256(&bytes) != entry.sha256 {
            return Err(ApiError::failed(
                "The download doesn't match the community list, so it wasn't installed",
            ));
        }
        let manifest = package::install(&bytes, id, &self.uis_dir).map_err(ApiError::failed)?;
        Ok(self.installed(manifest))
    }

    // ---- Apps and windows ----

    fn apps(&self) -> Result<Arc<Vec<RawApp>>> {
        if let Some(apps) = lock(&self.apps).clone() {
            return Ok(apps);
        }
        let mut apps = self.backend.apps()?;
        apps.sort_by_cached_key(|a| a.name.to_lowercase());
        let apps = Arc::new(apps);
        *lock(&self.apps) = Some(apps.clone());
        Ok(apps)
    }

    /// For the taskbar, which must keep working when the app list doesn't.
    fn apps_or_none(&self) -> Arc<Vec<RawApp>> {
        self.apps().unwrap_or_else(|e| {
            eprintln!("gesso: can't list apps: {e}");
            Arc::default()
        })
    }

    fn known_app(&self, id: &str) -> Result<RawApp> {
        self.apps()?
            .iter()
            .find(|a| a.id == id)
            .cloned()
            .ok_or_else(|| ApiError::not_found("That app isn't installed"))
    }

    fn pins(&self) -> Result<Vec<AppId>> {
        if let Some(pins) = lock(&self.store).state.pins.clone() {
            return Ok(pins);
        }
        let pins = self.backend.suggested_pins(&self.apps()?);
        lock(&self.store).update(|s| s.pins = Some(pins.clone()))?;
        Ok(pins)
    }

    fn icon_url(&self, source: IconSource) -> Option<String> {
        let key = package::sha256(format!("{source:?}").as_bytes())[..20].to_string();
        let url = format!("/__gesso/icon/{key}");
        lock(&self.icon_keys).insert(key, source);
        Some(url)
    }

    /// The picture behind an icon URL's last part.
    pub fn icon(&self, key: &str) -> Option<Arc<Icon>> {
        if let Some(icon) = lock(&self.icon_cache).get(key) {
            return Some(icon.clone());
        }
        let source = lock(&self.icon_keys).get(key).cloned()?;
        let icon = Arc::new(self.backend.icon(&source).ok()?);
        lock(&self.icon_cache).insert(key.into(), icon.clone());
        Some(icon)
    }

    fn app_info(&self, app: &RawApp, pins: &[AppId]) -> AppInfo {
        AppInfo {
            id: app.id.clone(),
            name: app.name.clone(),
            icon: self.icon_url(IconSource::App(app.id.clone())),
            pinned: pins.contains(&app.id),
        }
    }

    fn windows(&self) -> Result<Vec<WindowInfo>> {
        let mut raw = self.backend.windows()?;
        {
            let mut order = lock(&self.order);
            order.retain(|id| raw.iter().any(|w| w.id == *id));
            for w in &raw {
                if !order.contains(&w.id) {
                    order.push(w.id.clone());
                }
            }
            raw.sort_by_key(|w| order.iter().position(|id| *id == w.id));
        }
        let apps = self.apps_or_none();
        Ok(raw.into_iter().map(|w| self.window_info(w, &apps)).collect())
    }

    fn window_info(&self, w: RawWindow, apps: &[RawApp]) -> WindowInfo {
        let same = |a: &Option<String>, b: &str| a.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(b));
        // The id a window claims beats its program: one program can host many apps.
        let app = apps.iter().find(|a| same(&w.app_id, &a.id)).or_else(|| {
            let exe = w.exe.as_deref()?;
            apps.iter().find(|a| same(&a.exe, exe))
        });
        let (app_id, app_name, icon) = match (app, &w.exe) {
            (Some(a), _) => (a.id.clone(), a.name.clone(), self.icon_url(IconSource::App(a.id.clone()))),
            (None, Some(exe)) => {
                let file = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
                let name = file.strip_suffix(".exe").unwrap_or(file);
                (
                    format!("exe:{}", exe.to_lowercase()),
                    name.into(),
                    self.icon_url(IconSource::Exe(exe.clone())),
                )
            }
            (None, None) => (format!("window:{}", w.id), w.title.clone(), None),
        };
        WindowInfo {
            id: w.id,
            title: w.title,
            app_id,
            app_name,
            icon,
            active: w.active,
            minimized: w.minimized,
        }
    }

    fn taskbar(&self, windows: Vec<WindowInfo>) -> Result<Vec<TaskbarItem>> {
        let apps = self.apps_or_none();
        let mut items: Vec<TaskbarItem> = Vec::new();
        for id in self.pins().unwrap_or_default() {
            // A pin whose app was uninstalled stays saved but isn't shown.
            if let Some(app) = apps.iter().find(|a| a.id == id) {
                items.push(TaskbarItem {
                    app_id: id,
                    name: app.name.clone(),
                    icon: self.icon_url(IconSource::App(app.id.clone())),
                    pinned: true,
                    can_pin: true,
                    active: false,
                    windows: vec![],
                });
            }
        }
        for w in windows {
            let i = items.iter().position(|i| i.app_id == w.app_id).unwrap_or_else(|| {
                items.push(TaskbarItem {
                    app_id: w.app_id.clone(),
                    name: w.app_name.clone(),
                    icon: w.icon.clone(),
                    pinned: false,
                    can_pin: apps.iter().any(|a| a.id == w.app_id),
                    active: false,
                    windows: vec![],
                });
                items.len() - 1
            });
            items[i].active |= w.active;
            items[i].windows.push(w);
        }
        Ok(items)
    }

    fn search(&self, query: &str, limit: u32) -> Result<Vec<AppInfo>> {
        let (apps, pins) = (self.apps()?, self.pins()?);
        let launches = lock(&self.store).state.launches.clone();
        let mut hits: Vec<_> = apps
            .iter()
            .filter_map(|a| {
                // Habit can lift a match, but not past a clearly better kind of match.
                let habit = launches.get(&a.id).copied().unwrap_or(0).min(30) * 5;
                Some((search::score(query, &a.name)? + habit, a))
            })
            .collect();
        hits.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        Ok(hits.into_iter().take(limit.min(200) as usize).map(|(_, a)| self.app_info(a, &pins)).collect())
    }

    fn tray(&self) -> Result<Vec<TrayIcon>> {
        let mut icons = self.backend.tray()?;
        for icon in &mut icons {
            icon.icon = self.icon_url(IconSource::Tray(icon.id.clone()));
        }
        Ok(icons)
    }

    fn info(&self) -> SystemInfo {
        SystemInfo {
            api_version: API_VERSION,
            version: env!("CARGO_PKG_VERSION").into(),
            dark: self.backend.dark(),
            features: self.backend.features(),
        }
    }

    fn set_pins(&self, change: impl FnOnce(&mut Vec<AppId>) -> Result<()>) -> Result<()> {
        let mut pins = self.pins()?;
        change(&mut pins)?;
        lock(&self.store).update(|s| s.pins = Some(pins))?;
        self.on_signal(Signal::Windows);
        Ok(())
    }

    // ---- Events ----

    /// Send events to `sink` until it returns false. Only events `caller` may see.
    pub fn subscribe(&self, caller: Caller, sink: impl Fn(&Event) -> bool + Send + 'static) {
        lock(&self.outbox).subscribers.push(Subscriber { caller, sink: Box::new(sink) });
    }

    fn on_signal(&self, signal: Signal) {
        if signal == Signal::Apps {
            *lock(&self.apps) = None;
            lock(&self.icon_cache).clear();
        }
        // Held from looking to sending, so an older snapshot can't arrive after a newer one.
        let mut outbox = lock(&self.outbox);
        let events: Result<Vec<_>> = (|| {
            Ok(match signal {
                Signal::Windows | Signal::Apps => {
                    let windows = self.windows()?;
                    let taskbar = self.taskbar(windows.clone())?;
                    vec![
                        ("windows", Event::WindowsChanged(windows)),
                        ("taskbar", Event::TaskbarChanged(taskbar)),
                    ]
                }
                Signal::Tray => vec![("tray", Event::TrayChanged(self.tray()?))],
                Signal::System => vec![("system", Event::SystemChanged(self.backend.status()?))],
                Signal::Info => vec![("info", Event::InfoChanged(self.info()))],
            })
        })();
        match events {
            Err(e) => eprintln!("gesso: {signal:?} update failed: {e}"),
            Ok(events) => {
                for (key, event) in events {
                    if outbox.last.get(key) != Some(&event) {
                        outbox.send(&event);
                        outbox.last.insert(key, event);
                    }
                }
            }
        }
    }

    /// The host calls this after a surface opens or closes.
    pub fn surface_changed(&self, surface: SurfaceName, visible: bool) {
        lock(&self.outbox).send(&Event::SurfaceChanged(SurfaceState { surface, visible }));
    }

    // ---- Calls ----

    /// Answer a call from the wire.
    pub fn handle(
        &self,
        caller: &Caller,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value> {
        let call = Call::parse(method, params)?;
        if !caller.may(call.need()) {
            let why = match call.need() {
                Need::Permission(p) => {
                    format!("{method} needs the {:?} permission in gesso.json", p.as_str())
                }
                _ => format!("{method} is only for Gesso's own window"),
            };
            return Err(ApiError::new(ErrorCode::PermissionDenied, why));
        }
        if caller.surface == Some(SurfaceName::Bar) {
            self.bar_alive.store(true, Ordering::Relaxed);
        }
        self.dispatch(caller, call)
    }

    fn dispatch(&self, caller: &Caller, call: Call) -> Result<serde_json::Value> {
        fn json(value: impl serde::Serialize) -> Result<serde_json::Value> {
            serde_json::to_value(value).map_err(ApiError::failed)
        }
        let ui = || caller.ui.as_deref().ok_or_else(|| ApiError::bad("Gesso's own window has no settings"));
        let act = |id: &str, action| {
            if !self.backend.windows()?.iter().any(|w| w.id == id) {
                return Err(ApiError::not_found("That window is closed"));
            }
            self.backend.window_action(id, action)
        };
        match call {
            Call::WindowsList {} => return json(self.windows()?),
            Call::WindowsFocus { id } => act(&id, WindowAction::Focus)?,
            Call::WindowsMinimize { id } => act(&id, WindowAction::Minimize)?,
            Call::WindowsClose { id } => act(&id, WindowAction::Close)?,
            Call::WindowsToggle { id } => {
                let active = self.backend.windows()?.iter().any(|w| w.id == id && w.active);
                act(&id, if active { WindowAction::Minimize } else { WindowAction::Focus })?
            }

            Call::AppsList {} => {
                let pins = self.pins()?;
                return json(self.apps()?.iter().map(|a| self.app_info(a, &pins)).collect::<Vec<_>>());
            }
            Call::AppsSearch { query, limit } => return json(self.search(&query, limit)?),
            Call::AppsLaunch { id } => {
                self.backend.launch(&self.known_app(&id)?.id)?;
                lock(&self.store).update(|s| {
                    let count = s.launches.entry(id).or_default();
                    *count = count.saturating_add(1);
                })?;
            }

            Call::TaskbarItems {} => return json(self.taskbar(self.windows()?)?),
            Call::TaskbarPin { id } => {
                self.known_app(&id)?;
                self.set_pins(|pins| {
                    if !pins.contains(&id) {
                        pins.push(id);
                    }
                    Ok(())
                })?
            }
            Call::TaskbarUnpin { id } => self.set_pins(|pins| {
                pins.retain(|p| *p != id);
                Ok(())
            })?,
            Call::TaskbarReorder { ids } => {
                let apps = self.apps()?;
                self.set_pins(|pins| {
                    // Pins of missing apps are invisible to the UI, so keep them at the end.
                    let (shown, hidden): (Vec<_>, Vec<_>) =
                        pins.drain(..).partition(|p| apps.iter().any(|a| a.id == *p));
                    let sorted = |v: &[AppId]| {
                        let mut v = v.to_vec();
                        v.sort();
                        v
                    };
                    if sorted(&ids) != sorted(&shown) {
                        return Err(ApiError::bad("ids must be exactly the pinned apps"));
                    }
                    pins.extend(ids.into_iter().chain(hidden));
                    Ok(())
                })?
            }

            Call::TrayList {} => return json(self.tray()?),
            Call::TrayClick { id, button } => self.backend.tray_click(&id, button)?,
            Call::TrayShowNative {} => self.backend.show_native_taskbar()?,

            Call::SystemInfo {} => return json(self.info()),
            Call::SystemStatus {} => return json(self.backend.status()?),
            Call::SystemMetrics {} => return json(self.backend.metrics()?),
            Call::SystemSetVolume { percent } => {
                self.backend.set_volume(percent.min(100))?;
                self.on_signal(Signal::System);
            }
            Call::SystemSetMuted { muted } => {
                self.backend.set_muted(muted)?;
                self.on_signal(Signal::System);
            }
            Call::SystemOpenSettings { page } => {
                if page.len() > 60 || !page.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                    return Err(ApiError::bad("page must be a plain ms-settings name"));
                }
                self.backend.open_settings(&page)?
            }
            Call::SystemPower { action } => self.backend.power(action)?,

            Call::SettingsAll {} => {
                return json(lock(&self.store).state.settings.get(ui()?).cloned().unwrap_or_default())
            }
            Call::SettingsSet { key, value } => {
                let ui = ui()?;
                let mut outbox = lock(&self.outbox);
                let settings = {
                    let mut store = lock(&self.store);
                    store.set_setting(ui, key, value)?;
                    store.state.settings[ui].clone()
                };
                outbox.send(&Event::SettingsChanged(settings));
            }

            Call::SurfaceOpen { name } => self.surface_op(caller, name, SurfaceOp::Open)?,
            Call::SurfaceClose { name } => self.surface_op(caller, name, SurfaceOp::Close)?,
            Call::SurfaceToggle { name } => self.surface_op(caller, name, SurfaceOp::Toggle)?,
            Call::SurfaceResize { height } => {
                let name = caller.surface.ok_or_else(|| ApiError::bad("Not a surface"))?;
                let min = lock(&self.active).manifest.surfaces.get(&name).map_or(50, |s| {
                    if name == SurfaceName::Bar {
                        s.height
                    } else {
                        50
                    }
                });
                self.host()?.resize(name, height.clamp(min, 4000))?
            }
            Call::ShellManage {} => self.host()?.open_manager()?,

            Call::ManageUis {} => return json(self.uis()),
            Call::ManageActivate { id, accept } => {
                let manifest = self
                    .source(&id)
                    .ok_or_else(|| ApiError::not_found(format!("{id} isn't on this PC")))?
                    .manifest()
                    .map_err(ApiError::failed)?;
                if let Some(accept) = accept.filter(|a| a.covers(&manifest.access())) {
                    lock(&self.store).update(|s| {
                        s.accepted.insert(id.clone(), accept);
                    })?;
                }
                let active = self.load(&id)?;
                lock(&self.store).update(|s| s.active_ui = Some(id))?;
                self.switch(active);
            }
            Call::ManageRegistry {} => return json(self.registry()?),
            Call::ManageInstall { id } => {
                let was_active = lock(&self.active).manifest.id == id;
                let ui = self.install(&id)?;
                if was_active {
                    // An update. If it wants more than was accepted, fall back until it's accepted.
                    match self.load(&id) {
                        Ok(active) => self.switch(active),
                        Err(_) => self.use_default(),
                    }
                }
                return json(self.installed(ui.manifest));
            }
            Call::ManageRemove { id } => {
                if self.built_in.iter().any(|b| b.id == id) {
                    return Err(ApiError::bad("This one comes with Gesso"));
                }
                if !package::is_valid_id(&id) || !self.uis_dir.join(&id).is_dir() {
                    return Err(ApiError::not_found(format!("{id} isn't on this PC")));
                }
                if lock(&self.active).manifest.id == id {
                    self.use_default();
                }
                std::fs::remove_dir_all(self.uis_dir.join(&id)).map_err(ApiError::failed)?;
                lock(&self.store).update(|s| {
                    s.settings.remove(&id);
                    s.accepted.remove(&id);
                })?;
            }
            Call::ManageConfig {} => return json(self.config()),
            Call::ManageSetConfig { config } => {
                if config.start_with_windows != self.config().start_with_windows {
                    self.backend.set_autostart(config.start_with_windows)?;
                }
                lock(&self.store).update(|s| s.config = config.clone())?;
                self.host()?.config_changed(&config);
            }
            Call::ManageOpenFolder {} => {
                std::fs::create_dir_all(&self.uis_dir).map_err(ApiError::failed)?;
                self.host()?.open_folder(&self.uis_dir)?
            }
            Call::ManageQuit {} => self.host()?.quit(),
        }
        Ok(serde_json::Value::Null)
    }

    fn surface_op(&self, caller: &Caller, name: SurfaceName, op: SurfaceOp) -> Result<()> {
        if caller.ui.is_none() {
            return Err(ApiError::bad("Gesso's own window has no surfaces"));
        }
        if name == SurfaceName::Bar && op != SurfaceOp::Open {
            return Err(ApiError::bad("The bar can't be closed"));
        }
        if !lock(&self.active).manifest.surfaces.contains_key(&name) {
            return Err(ApiError::not_found(format!("This UI has no {}", name.as_str())));
        }
        self.host()?.surface(name, op)
    }
}

impl Outbox {
    fn send(&mut self, event: &Event) {
        self.subscribers.retain(|s| !s.caller.may(event.need()) || (s.sink)(event));
    }
}
