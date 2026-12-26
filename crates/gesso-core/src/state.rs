//! What Gesso remembers between runs, in one JSON file.

use gesso_api::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MAX_SETTINGS_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    pub active_ui: Option<String>,
    /// None until first run has picked some.
    pub pins: Option<Vec<AppId>>,
    pub launches: BTreeMap<AppId, u32>,
    pub config: ShellConfig,
    /// What the user accepted, per UI.
    pub accepted: BTreeMap<String, Access>,
    pub settings: BTreeMap<String, Settings>,
}

pub struct Store {
    path: PathBuf,
    pub state: State,
}

impl Store {
    /// An unreadable file is moved aside, not overwritten: a shell that won't start is worse
    /// than a shell that forgot its pins.
    pub fn open(path: &Path) -> Self {
        let state = match std::fs::read(path) {
            Err(_) => State::default(),
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                eprintln!("gesso: {} is damaged ({e}), starting fresh", path.display());
                let _ = std::fs::rename(path, path.with_extension("damaged.json"));
                State::default()
            }),
        };
        Self { path: path.into(), state }
    }

    /// Change the state and save it. If saving fails the change is undone.
    pub fn update(&mut self, change: impl FnOnce(&mut State)) -> Result<(), ApiError> {
        let before = self.state.clone();
        change(&mut self.state);
        self.save().map_err(|e| {
            self.state = before;
            ApiError::failed(format!("Couldn't save: {e}"))
        })
    }

    fn save(&self) -> std::io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&self.state)?)?;
        std::fs::rename(&tmp, &self.path)
    }

    pub fn set_setting(&mut self, ui: &str, key: String, value: Json) -> Result<(), ApiError> {
        let mut settings = self.state.settings.get(ui).cloned().unwrap_or_default();
        if value.0.is_null() {
            settings.remove(&key);
        } else {
            settings.insert(key, value);
        }
        if serde_json::to_vec(&settings).map_or(true, |v| v.len() > MAX_SETTINGS_BYTES) {
            return Err(ApiError::bad("A UI can save at most 256 KB of settings"));
        }
        self.update(|s| {
            s.settings.insert(ui.into(), settings);
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_restart_and_damage() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deep/state.json");
        let mut store = Store::open(&path);
        store.update(|s| s.pins = Some(vec!["a".into()])).unwrap();
        assert_eq!(Store::open(&path).state.pins, Some(vec!["a".to_string()]));

        std::fs::write(&path, "{ nope").unwrap();
        assert_eq!(Store::open(&path).state.pins, None);
        assert!(path.with_extension("damaged.json").exists());
    }

    #[test]
    fn settings_have_a_limit() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::open(&dir.path().join("s.json"));
        let big = Json("x".repeat(MAX_SETTINGS_BYTES).into());
        assert!(store.set_setting("ui", "k".into(), big).is_err());
        store.set_setting("ui", "k".into(), Json(1.into())).unwrap();
        store.set_setting("ui", "k".into(), Json(serde_json::Value::Null)).unwrap();
        assert!(store.state.settings["ui"].is_empty());
    }
}
