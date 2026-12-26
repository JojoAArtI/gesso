//! A browser preview. The UI runs against the real shell code (permissions included) with a
//! pretend Windows underneath, and is served with the same security policy as the real app.

use crate::http::Request;
use gesso_api::*;
use gesso_core::package::{self, Source};
use gesso_core::{layout, mock::Mock, BuiltIn, Host, Shell, SurfaceOp};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

pub struct Options {
    port: u16,
    dark: bool,
}

pub fn options(args: &[&str]) -> Result<Options, String> {
    let mut o = Options { port: 4600, dark: false };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match *arg {
            "--dark" => o.dark = true,
            "--port" => o.port = args.next().and_then(|p| p.parse().ok()).ok_or("--port needs a number")?,
            other => return Err(format!("Unknown option {other}")),
        }
    }
    Ok(o)
}

/// Surfaces, as frames on the preview page. The page draws what this says.
struct Stage {
    shell: OnceLock<Arc<Shell>>,
    state: Mutex<BTreeMap<SurfaceName, (bool, Option<u32>)>>,
    pages: Mutex<Vec<Sender<String>>>,
}

impl Stage {
    fn push(&self) {
        let state = self.state.lock().unwrap();
        let list: Vec<_> = state
            .iter()
            .map(|(n, (open, height))| json!({ "name": n, "open": open, "height": height }))
            .collect();
        let message = json!(list).to_string();
        self.pages.lock().unwrap().retain(|p| p.send(message.clone()).is_ok());
    }
}

impl Host for Stage {
    fn surface(&self, name: SurfaceName, op: SurfaceOp) -> Result<(), ApiError> {
        let (changed, open) = {
            let mut state = self.state.lock().unwrap();
            let entry = state.entry(name).or_insert((false, None));
            let open = match op {
                SurfaceOp::Open => true,
                SurfaceOp::Close => false,
                SurfaceOp::Toggle => !entry.0,
            };
            (std::mem::replace(&mut entry.0, open) != open, open)
        };
        if changed {
            self.push();
            if let Some(shell) = self.shell.get() {
                shell.surface_changed(name, open);
            }
        }
        Ok(())
    }
    fn resize(&self, name: SurfaceName, height: u32) -> Result<(), ApiError> {
        if let Some(entry) = self.state.lock().unwrap().get_mut(&name) {
            entry.1 = Some(height);
        }
        self.push();
        Ok(())
    }
    fn ui_changed(&self) {}
    fn config_changed(&self, _: &ShellConfig) {}
    fn open_manager(&self) -> Result<(), ApiError> {
        println!("The Gesso window would open here");
        Ok(())
    }
    fn open_folder(&self, _: &Path) -> Result<(), ApiError> {
        Ok(())
    }
    fn download(&self, _: &str, _: u64) -> Result<Vec<u8>, ApiError> {
        Err(ApiError::unsupported("No downloads in the preview"))
    }
    fn quit(&self) {}
}

static FOLDER: OnceLock<PathBuf> = OnceLock::new();

fn folder_file(path: &str) -> Option<Cow<'static, [u8]>> {
    Source::Folder(FOLDER.get()?.clone()).read(path).map(Cow::Owned)
}

pub fn run(folder: &Path, options: Options) -> Result<(), String> {
    FOLDER.set(folder.canonicalize().map_err(|e| format!("{}: {e}", folder.display()))?).ok();
    let source = Source::Embedded(folder_file);
    let manifest = source.manifest()?;
    let mock = Arc::new(Mock::default());
    mock.set_dark(options.dark);
    // Settings reset on every run, so a preview always starts the same way.
    let data = std::env::temp_dir().join(format!("gesso-play-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let id: &'static str = manifest.id.clone().leak();
    let shell = Shell::new(mock.clone(), data, vec![BuiltIn { id, source }], None, b"[]")?;

    let stage = Arc::new(Stage {
        shell: OnceLock::new(),
        state: Mutex::new(
            manifest.surfaces.keys().map(|n| (*n, (*n != SurfaceName::Launcher, None))).collect(),
        ),
        pages: Mutex::default(),
    });
    stage.shell.set(shell.clone()).ok();
    shell.start(stage.clone());

    let server =
        TcpListener::bind(("127.0.0.1", options.port)).map_err(|e| format!("Port {}: {e}", options.port))?;
    println!("Previewing {} at http://127.0.0.1:{}/__gesso/play", manifest.name, options.port);
    println!("Edit the files and reload the page. Ctrl+C stops.");
    let origin = format!("127.0.0.1:{}", options.port);
    for stream in server.incoming().flatten() {
        let (shell, stage, mock, origin) = (shell.clone(), stage.clone(), mock.clone(), origin.clone());
        std::thread::spawn(move || {
            if let Some(request) = Request::read(stream) {
                answer(request, &shell, &stage, &mock, &origin);
            }
        });
    }
    Ok(())
}

fn reply(request: Request, status: &str, mime: &str, body: &[u8], csp: Option<String>) {
    let mut headers = vec![("Content-Type", mime)];
    if let Some(csp) = &csp {
        headers.push(("Content-Security-Policy", csp));
    }
    request.reply(status, &headers, body);
}

fn answer(request: Request, shell: &Arc<Shell>, stage: &Stage, mock: &Mock, origin: &str) {
    // Other websites open in the same browser mustn't be able to talk to this server.
    if request.host != origin {
        return reply(request, "403 Forbidden", "text/plain", b"Wrong host", None);
    }
    let (path, query) = (request.path.clone(), request.query.clone());
    let (path, query) = (path.as_str(), query.as_str());
    let surface = SurfaceName::ALL.into_iter().find(|n| query == format!("surface={}", n.as_str()));

    match (request.method.as_str(), path, surface) {
        ("GET", "/", _) => {
            request.reply("302 Found", &[("Location", "/__gesso/play")], b"");
        }
        ("GET", "/__gesso/play", _) => {
            reply(request, "200 OK", "text/html; charset=utf-8", include_bytes!("play.html"), None)
        }
        ("GET", "/__gesso/layout", _) => {
            let size = |key: &str| {
                query.split('&').find_map(|p| p.strip_prefix(key)?.strip_prefix('=')?.parse::<f64>().ok())
            };
            let screen = layout::Rect {
                x: 0.0,
                y: 0.0,
                width: size("w").unwrap_or(1440.0),
                height: size("h").unwrap_or(900.0),
            };
            let manifest = shell.manifest();
            let state = stage.state.lock().unwrap().clone();
            let list: Vec<Value> = manifest
                .surfaces
                .iter()
                .map(|(name, s)| {
                    let (open, height) = state[name];
                    let bar = &manifest.surfaces[&SurfaceName::Bar];
                    let r = layout::place(*name, s, bar, screen, height);
                    json!({ "name": name, "open": open, "src": format!("/{}", s.entry),
                        "x": r.x, "y": r.y, "width": r.width, "height": r.height })
                })
                .collect();
            reply(request, "200 OK", "application/json", json!(list).to_string().as_bytes(), None)
        }
        ("GET", "/__gesso/stage", _) => {
            let (tx, rx) = channel();
            stage.pages.lock().unwrap().push(tx);
            stream(request, rx);
        }
        ("POST", "/__gesso/dark", _) => {
            mock.set_dark(query == "on");
            reply(request, "204 No Content", "text/plain", b"", None)
        }
        // What Alt+Space does in the real thing.
        ("POST", "/__gesso/launcher", _) => {
            if shell.manifest().surfaces.contains_key(&SurfaceName::Launcher) {
                let _ = stage.surface(SurfaceName::Launcher, SurfaceOp::Toggle);
            }
            reply(request, "204 No Content", "text/plain", b"", None)
        }
        ("POST", "/__gesso/call", Some(surface)) => {
            let call: Value = serde_json::from_slice(&request.body).unwrap_or_default();
            let method = call["method"].as_str().unwrap_or("").to_string();
            let result = shell.handle(&shell.caller(surface), &method, call["params"].clone());
            let out = match result {
                Ok(v) => json!({ "result": v }),
                Err(e) => {
                    eprintln!("{} called {method}: {e}", surface.as_str());
                    json!({ "error": e })
                }
            };
            reply(request, "200 OK", "application/json", out.to_string().as_bytes(), None)
        }
        ("GET", "/__gesso/events", Some(surface)) => {
            let (tx, rx) = channel();
            shell.subscribe(shell.caller(surface), move |e| {
                tx.send(serde_json::to_string(e).unwrap_or_default()).is_ok()
            });
            stream(request, rx);
        }
        ("GET", _, _) if path.starts_with("/__gesso/icon/") => {
            match shell.icon(&path["/__gesso/icon/".len()..]) {
                Some(icon) => reply(request, "200 OK", icon.mime, &icon.bytes, None),
                None => reply(request, "404 Not Found", "text/plain", b"", None),
            }
        }
        ("GET", _, _) => match shell.file(&path[1..]) {
            None => {
                if path != "/favicon.ico" {
                    eprintln!("Not found: {path}");
                }
                reply(request, "404 Not Found", "text/plain", b"Not found", None)
            }
            Some(bytes) => {
                let csp = package::csp(&shell.manifest().access(), "");
                match surface {
                    Some(s) if path.ends_with(".html") => {
                        let page = String::from_utf8_lossy(&bytes);
                        let body = format!("<!doctype html><script>{}</script>{page}", client(s));
                        reply(request, "200 OK", package::mime(path), body.as_bytes(), Some(csp))
                    }
                    _ => reply(request, "200 OK", package::mime(path), &bytes, Some(csp)),
                }
            }
        },
        _ => reply(request, "405 Method Not Allowed", "text/plain", b"", None),
    }
}

/// The transport `client.js` expects, over HTTP.
fn client(surface: SurfaceName) -> String {
    let s = surface.as_str();
    format!(
        r#"window.__GESSO_TRANSPORT__ = {{
  surface: "{s}",
  call: (method, params) => fetch("/__gesso/call?surface={s}", {{ method: "POST", body: JSON.stringify({{ method, params }}) }}).then((r) => r.json()),
  subscribe: (cb) => {{ new EventSource("/__gesso/events?surface={s}").onmessage = (e) => cb(JSON.parse(e.data)); }},
}};
{}"#,
        gesso_core::CLIENT_JS
    )
}

/// Server-sent events.
fn stream(request: Request, messages: std::sync::mpsc::Receiver<String>) {
    let Ok(mut out) = request.into_events() else { return };
    loop {
        // The regular comment is how we notice that the page has gone.
        let text = match messages.recv_timeout(Duration::from_secs(10)) {
            Ok(m) => format!("data: {m}\n\n"),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => ":\n\n".into(),
            Err(_) => return,
        };
        if out.write_all(text.as_bytes()).is_err() {
            return;
        }
    }
}
