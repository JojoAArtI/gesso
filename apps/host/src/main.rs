//! The Gesso app: real windows, showing whichever UI is active.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod host;
mod page;

use gesso_core::package::Source;
use gesso_core::{Backend, BuiltIn, Shell};
use host::AppHost;
use rust_embed::RustEmbed;
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

#[derive(RustEmbed)]
#[folder = "../../uis/chalk/dist"]
struct Chalk;

#[derive(RustEmbed)]
#[folder = "../../templates/plain"]
#[include = "*.html"]
#[include = "*.css"]
#[include = "gesso.json"]
struct Plain;

#[derive(RustEmbed)]
#[folder = "../../uis/manager/dist"]
struct ManagerUi;

fn file<T: RustEmbed>(path: &str) -> Option<Cow<'static, [u8]>> {
    T::get(path).map(|f| f.data)
}

/// Where the community list lives. Follows `repository` in Cargo.toml, so a fork gets its own.
fn registry_url() -> Option<String> {
    let repo = env!("CARGO_PKG_REPOSITORY").strip_prefix("https://github.com/")?;
    (!repo.starts_with("OWNER/"))
        .then(|| format!("https://raw.githubusercontent.com/{repo}/main/community/registry.json"))
}

/// Set once the app exists. Shortcuts and signals can arrive before that and are dropped.
static HOST: OnceLock<Arc<AppHost>> = OnceLock::new();

#[cfg(windows)]
fn backend() -> Arc<dyn Backend> {
    use gesso_win::HostEvent;
    gesso_win::WinBackend::new(|event| {
        let Some(host) = HOST.get() else { return };
        match event {
            HostEvent::ToggleLauncher => host.toggle_launcher(),
            HostEvent::OpenManager => host.show_manager(),
            HostEvent::Fullscreen(on) => host.set_fullscreen(on),
            HostEvent::ExplorerRestarted => host.explorer_restarted(),
        }
    })
}

/// Lets people work on the app itself without a Windows PC.
#[cfg(not(windows))]
fn backend() -> Arc<dyn Backend> {
    Arc::new(gesso_core::mock::Mock::default())
}

/// Same folder Tauri would pick, but available before Tauri starts.
fn data_dir() -> PathBuf {
    let base = if cfg!(windows) { std::env::var_os("APPDATA") } else { std::env::var_os("XDG_DATA_HOME") };
    base.map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir)
        .join("Gesso")
}

/// Jobs that have no window: putting the taskbar back, and waiting to do so.
#[cfg(windows)]
fn side_job(data: &std::path::Path) -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--restore"] => gesso_win::taskbar::restore(data),
        ["--guard", pid] => {
            if let Ok(pid) = pid.parse() {
                gesso_win::taskbar::guard(pid, data);
            }
        }
        _ => return false,
    }
    true
}
#[cfg(not(windows))]
fn side_job(_: &std::path::Path) -> bool {
    false
}

fn main() {
    let data = data_dir();
    if side_job(&data) {
        return;
    }
    tauri::Builder::default()
        // Starting Gesso again opens its window.
        .plugin(tauri_plugin_single_instance::init(|_, _, _| {
            if let Some(host) = HOST.get() {
                host.show_manager();
            }
        }))
        .register_asynchronous_uri_scheme_protocol("gesso", |ctx, request, responder| {
            let label = ctx.webview_label().to_string();
            let path = request.uri().path().to_string();
            // Icons can take a while the first time. Don't hold up the window.
            std::thread::spawn(move || responder.respond(page::serve(&label, &path, file::<ManagerUi>)));
        })
        .invoke_handler(tauri::generate_handler![page::gesso_call, page::gesso_subscribe])
        .setup(move |app| {
            let built_in = vec![
                BuiltIn { id: "chalk", source: Source::Embedded(file::<Chalk>) },
                BuiltIn { id: "plain", source: Source::Embedded(file::<Plain>) },
            ];
            let bundled = include_bytes!("../../../community/registry.json");
            let shell = Shell::new(backend(), data.clone(), built_in, registry_url(), bundled)?;
            let host = AppHost::new(app.handle().clone(), shell.clone(), data);
            HOST.set(host.clone()).ok();
            shell.start(host.clone());
            host.start();
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Gesso couldn't start")
        .run(|_, event| match event {
            // Rebuilding a UI closes every window for a moment. That isn't the end.
            tauri::RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            tauri::RunEvent::Exit => {
                if let Some(host) = HOST.get() {
                    host.put_taskbar_back();
                }
            }
            _ => {}
        });
}
