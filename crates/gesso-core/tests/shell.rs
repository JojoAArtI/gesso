//! The whole shell, driven the way a UI drives it, on a pretend Windows.

use gesso_api::*;
use gesso_core::package::{self, Source};
use gesso_core::{mock::Mock, *};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::path::Path;
use std::sync::{Arc, Mutex};

fn manifest(id: &str, permissions: &[&str]) -> String {
    json!({ "id": id, "name": id, "version": "1.0.0", "api": 1, "author": "t", "description": "t",
        "permissions": permissions,
        "surfaces": {
            "bar": { "entry": "bar.html", "height": 40, "anchor": "bottom" },
            "launcher": { "entry": "bar.html", "height": 400, "anchor": "center" } } })
    .to_string()
}

fn default_ui(path: &str) -> Option<Cow<'static, [u8]>> {
    match path {
        "gesso.json" => Some(
            manifest(
                "plain",
                &["windows:read", "windows:control", "apps:read", "apps:launch", "taskbar:pin"],
            )
            .into_bytes()
            .into(),
        ),
        "bar.html" => Some(b"default".as_slice().into()),
        _ => None,
    }
}

#[derive(Default)]
struct TestHost {
    log: Mutex<Vec<String>>,
    download: Mutex<Vec<u8>>,
}

impl Host for TestHost {
    fn surface(&self, name: SurfaceName, op: SurfaceOp) -> Result<(), ApiError> {
        self.log.lock().unwrap().push(format!("{op:?} {}", name.as_str()));
        Ok(())
    }
    fn resize(&self, _: SurfaceName, height: u32) -> Result<(), ApiError> {
        self.log.lock().unwrap().push(format!("resize {height}"));
        Ok(())
    }
    fn ui_changed(&self) {
        self.log.lock().unwrap().push("ui_changed".into());
    }
    fn config_changed(&self, _: &ShellConfig) {}
    fn open_manager(&self) -> Result<(), ApiError> {
        Ok(())
    }
    fn open_folder(&self, _: &Path) -> Result<(), ApiError> {
        Ok(())
    }
    fn download(&self, _: &str, _: u64) -> Result<Vec<u8>, ApiError> {
        Ok(self.download.lock().unwrap().clone())
    }
    fn quit(&self) {}
}

struct Rig {
    shell: Arc<Shell>,
    mock: Arc<Mock>,
    host: Arc<TestHost>,
    dir: tempfile::TempDir,
}

fn rig_with(registry: Vec<u8>) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let (mock, host) = (Arc::new(Mock::default()), Arc::new(TestHost::default()));
    let shell = open(dir.path(), mock.clone(), registry);
    shell.start(host.clone());
    Rig { shell, mock, host, dir }
}
fn rig() -> Rig {
    rig_with(b"[]".to_vec())
}
fn open(dir: &Path, mock: Arc<Mock>, registry: Vec<u8>) -> Arc<Shell> {
    let built_in = vec![BuiltIn { id: "plain", source: Source::Embedded(default_ui) }];
    Shell::new(mock, dir.into(), built_in, None, registry.leak()).unwrap()
}

impl Rig {
    fn bar(&self, method: &str, params: Value) -> Result<Value, ApiError> {
        self.shell.handle(&self.shell.caller(SurfaceName::Bar), method, params)
    }
    fn manage(&self, method: &str, params: Value) -> Result<Value, ApiError> {
        self.shell.handle(&Caller::manager(), method, params)
    }
    fn add_ui(&self, id: &str, permissions: &[&str]) {
        let folder = self.dir.path().join("uis").join(id);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("gesso.json"), manifest(id, permissions)).unwrap();
        std::fs::write(folder.join("bar.html"), id).unwrap();
    }
    fn item(&self, app: &str) -> Option<Value> {
        let items = self.bar("taskbar.items", json!({})).unwrap();
        items.as_array().unwrap().iter().find(|i| i["appId"] == app).cloned()
    }
}

#[test]
fn taskbar_groups_windows_under_pins_and_keeps_order() {
    let r = rig();
    let ids = |v: Value| -> Vec<String> {
        v.as_array().unwrap().iter().map(|i| i["appId"].as_str().unwrap().into()).collect()
    };
    let before = ids(r.bar("taskbar.items", json!({})).unwrap());
    assert_eq!(before, ["files", "web-browser", "mail", "calendar", "music"]);
    assert_eq!(r.item("files").unwrap()["windows"].as_array().unwrap().len(), 2);

    let first = r.item("files").unwrap()["windows"][0]["id"].clone();
    r.bar("windows.focus", json!({ "id": first })).unwrap();
    assert_eq!(ids(r.bar("taskbar.items", json!({})).unwrap()), before);
    assert_eq!(r.item("files").unwrap()["active"], true);
    assert_eq!(r.item("web-browser").unwrap()["active"], false);
}

#[test]
fn toggle_minimizes_the_active_window_and_restores_it() {
    let r = rig();
    let w = r.item("web-browser").unwrap()["windows"][0]["id"].clone();
    r.bar("windows.toggle", json!({ "id": w })).unwrap();
    assert_eq!(r.item("web-browser").unwrap()["windows"][0]["minimized"], true);
    r.bar("windows.toggle", json!({ "id": w })).unwrap();
    assert_eq!(r.item("web-browser").unwrap()["active"], true);
    r.bar("windows.close", json!({ "id": w })).unwrap();
    assert_eq!(r.bar("windows.focus", json!({ "id": w })).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn programs_without_an_app_entry_still_show_but_cannot_be_pinned() {
    let r = rig();
    r.mock.open_window(None, Some(r"C:\Tools\Thing.exe"), "Thing");
    r.mock.open_window(None, Some(r"c:\apps\NOTES.exe"), "A note");
    let thing = r.item(r"exe:c:\tools\thing.exe").unwrap();
    assert_eq!((&thing["name"], &thing["canPin"]), (&json!("Thing"), &json!(false)));
    assert!(r.bar("taskbar.pin", json!({ "id": thing["appId"] })).is_err());
    assert!(r.bar("apps.launch", json!({ "id": thing["appId"] })).is_err());
    assert!(r.item("notes").is_some(), "matched by program path, ignoring case");
}

#[test]
fn pins_and_habits_survive_a_restart() {
    let r = rig();
    r.bar("taskbar.pin", json!({ "id": "notes" })).unwrap();
    r.bar("taskbar.unpin", json!({ "id": "mail" })).unwrap();
    let order = json!(["notes", "calendar", "files", "web-browser"]);
    r.bar("taskbar.reorder", json!({ "ids": order })).unwrap();
    assert!(r.bar("taskbar.reorder", json!({ "ids": ["notes"] })).is_err());
    for _ in 0..3 {
        r.bar("apps.launch", json!({ "id": "paint" })).unwrap();
    }

    let shell = open(r.dir.path(), Arc::new(Mock::default()), b"[]".to_vec());
    let bar = shell.caller(SurfaceName::Bar);
    let items = shell.handle(&bar, "taskbar.items", Value::Null).unwrap();
    assert_eq!((&items[0]["appId"], &items[1]["appId"]), (&json!("notes"), &json!("calendar")));
    let top = shell.handle(&bar, "apps.search", json!({ "query": "", "limit": 1 })).unwrap();
    assert_eq!(top[0]["id"], "paint");
}

#[test]
fn permissions_gate_calls_and_events() {
    let r = rig();
    r.add_ui("sneaky", &["system:read"]);
    let accept = json!({ "permissions": ["system:read"], "network": [] });
    r.manage("manage.activate", json!({ "id": "sneaky", "accept": accept })).unwrap();

    for (m, p) in [
        ("windows.list", json!({})),
        ("windows.close", json!({ "id": "1" })),
        ("apps.launch", json!({ "id": "notes" })),
        ("system.power", json!({ "action": "shutdown" })),
        ("manage.quit", json!({})),
        ("manage.activate", json!({ "id": "sneaky", "accept": null })),
    ] {
        assert_eq!(r.bar(m, p).unwrap_err().code, ErrorCode::PermissionDenied, "{m}");
    }
    assert!(r.bar("system.status", json!({})).is_ok());

    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    r.shell.subscribe(r.shell.caller(SurfaceName::Bar), move |e| {
        log.lock().unwrap().push(serde_json::to_value(e).unwrap()["type"].clone());
        true
    });
    r.mock.open_window(Some("notes"), None, "Secret diary");
    r.mock.set_dark(true);
    assert_eq!(*seen.lock().unwrap(), ["info.changed"]);
}

#[test]
fn a_ui_needs_consent_again_when_it_asks_for_more() {
    let r = rig();
    r.add_ui("grows", &["windows:read"]);
    let activate = |accept: Value| r.manage("manage.activate", json!({ "id": "grows", "accept": accept }));
    assert_eq!(activate(Value::Null).unwrap_err().code, ErrorCode::NeedsConsent);
    assert_eq!(activate(json!({})).unwrap_err().code, ErrorCode::NeedsConsent);
    activate(json!({ "permissions": ["windows:read"] })).unwrap();
    activate(Value::Null).unwrap();
    assert_eq!(r.shell.file("bar.html").unwrap(), b"grows");

    r.add_ui("grows", &["windows:read", "system:power"]);
    assert_eq!(activate(Value::Null).unwrap_err().code, ErrorCode::NeedsConsent);
    let restarted = open(r.dir.path(), Arc::new(Mock::default()), b"[]".to_vec());
    assert!(restarted.is_default_ui(), "a restart must not grant the new permission");
}

#[test]
fn settings_are_private_to_each_ui() {
    let r = rig();
    r.bar("settings.set", json!({ "key": "note", "value": { "a": 1 } })).unwrap();
    assert_eq!(r.bar("settings.all", json!({})).unwrap(), json!({ "note": { "a": 1 } }));
    r.add_ui("other", &[]);
    r.manage("manage.activate", json!({ "id": "other", "accept": {} })).unwrap();
    assert_eq!(r.bar("settings.all", json!({})).unwrap(), json!({}));
}

#[test]
fn installs_from_the_community_list_and_checks_the_hash() {
    let maker = rig();
    maker.add_ui("shared", &["windows:read"]);
    let (_, zip) = package::pack(&maker.dir.path().join("uis/shared")).unwrap();
    let registry = json!([{ "id": "shared", "name": "Shared", "version": "1.0.0", "author": "a",
        "description": "d", "source": "https://x.com/s", "download": "https://x.com/d.zip",
        "sha256": package::sha256(&zip) }]);
    let r = rig_with(serde_json::to_vec(&registry).unwrap());

    *r.host.download.lock().unwrap() = b"tampered".to_vec();
    assert!(r.manage("manage.install", json!({ "id": "shared" })).is_err());
    assert_eq!(r.manage("manage.uis", json!({})).unwrap().as_array().unwrap().len(), 1);

    *r.host.download.lock().unwrap() = zip;
    let ui = r.manage("manage.install", json!({ "id": "shared" })).unwrap();
    assert_eq!((&ui["accepted"], &ui["active"]), (&json!(false), &json!(false)));
    let accept = json!({ "permissions": ["windows:read"] });
    r.manage("manage.activate", json!({ "id": "shared", "accept": accept })).unwrap();

    r.manage("manage.remove", json!({ "id": "shared" })).unwrap();
    assert!(r.shell.is_default_ui());
    assert!(!r.dir.path().join("uis/shared").exists());
    for bad in ["plain", "../uis", "nope"] {
        assert!(r.manage("manage.remove", json!({ "id": bad })).is_err(), "{bad}");
    }
}

#[test]
fn icons_can_only_be_fetched_by_the_urls_we_gave_out() {
    let r = rig();
    let url = r.item("files").unwrap()["icon"].as_str().unwrap().to_string();
    let key = url.strip_prefix("/__gesso/icon/").unwrap();
    assert!(r.shell.icon(key).is_some());
    assert!(r.shell.icon(r"\\evil\share\x.exe").is_none());
    assert!(r.shell.icon("files").is_none());
}

#[test]
fn surfaces() {
    let r = rig();
    r.bar("surface.toggle", json!({ "name": "launcher" })).unwrap();
    r.bar("surface.resize", json!({ "height": 10 })).unwrap();
    r.bar("surface.resize", json!({ "height": 300 })).unwrap();
    assert_eq!(*r.host.log.lock().unwrap(), ["Toggle launcher", "resize 40", "resize 300"]);
    assert!(r.bar("surface.close", json!({ "name": "bar" })).is_err());
    assert_eq!(r.bar("surface.open", json!({ "name": "widgets" })).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn settings_pages_cannot_smuggle_a_command() {
    let r = rig();
    for bad in ["x y", "../x", "display?a=b", "calc.exe"] {
        assert!(r.manage("system.openSettings", json!({ "page": bad })).is_err(), "{bad}");
    }
    r.manage("system.openSettings", json!({ "page": "network-wifi" })).unwrap();
}

#[test]
fn the_taskbar_still_shows_windows_when_the_app_list_fails() {
    let r = rig();
    r.mock.open_window(None, Some(r"C:\Tools\Thing.exe"), "Thing");
    r.mock.break_apps();
    let items = r.bar("taskbar.items", json!({})).unwrap();
    assert!(items.as_array().unwrap().iter().any(|i| i["name"] == "Thing"));
    assert!(r.bar("apps.list", json!({})).is_err());
}
