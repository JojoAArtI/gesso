//! What a page can reach: its files, its icons, and the API. Nothing else.

use crate::HOST;
use gesso_api::{ApiError, Event};
use gesso_core::package;
use serde_json::{json, Value};
use std::borrow::Cow;
use tauri::http::{header, Response, StatusCode};
use tauri::ipc::Channel;

type Files = fn(&str) -> Option<Cow<'static, [u8]>>;

/// Where each platform's webview puts Tauri's message channel.
const IPC: &str = if cfg!(windows) { "http://ipc.localhost" } else { "ipc:" };

/// Pages on `gesso://localhost/`. What a path means depends on which window asks.
pub fn serve(label: &str, path: &str, manager: Files) -> Response<Vec<u8>> {
    let missing = || Response::builder().status(StatusCode::NOT_FOUND).body(vec![]).unwrap();
    let Some(host) = HOST.get() else { return missing() };
    let Some(caller) = host.caller(label) else { return missing() };

    if let Some(key) = path.strip_prefix("/__gesso/icon/") {
        return match host.shell.icon(key) {
            Some(icon) => Response::builder()
                .header(header::CONTENT_TYPE, icon.mime)
                .header(header::CACHE_CONTROL, "max-age=3600")
                .body(icon.bytes.clone())
                .unwrap(),
            None => missing(),
        };
    }

    let path = decode(path.trim_start_matches('/'));
    let bytes = match caller.ui {
        None => manager(&path).map(Cow::into_owned),
        Some(_) => host.shell.file(&path),
    };
    match bytes {
        Some(bytes) => Response::builder()
            .header(header::CONTENT_TYPE, package::mime(&path))
            .header(header::CONTENT_SECURITY_POLICY, package::csp(&caller.access, IPC))
            .header(header::CACHE_CONTROL, "no-store")
            .body(bytes)
            .unwrap(),
        None => missing(),
    }
}

/// Undo %20 and friends.
fn decode(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%')
            .then(|| path.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()))
            .flatten();
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Runs before any of the page's own scripts.
pub fn client(surface: Option<&str>) -> String {
    format!(
        r#"(() => {{
  if (window !== window.top) return;
  const {{ invoke, transformCallback }} = window.__TAURI_INTERNALS__;
  window.__GESSO_TRANSPORT__ = {{
    surface: {},
    call: (method, params) => invoke("gesso_call", {{ method, params }}),
    subscribe: (cb) => {{
      // Tauri numbers channel messages because they can arrive out of order.
      let next = 0;
      const waiting = new Map();
      const id = transformCallback((m) => {{
        if ("end" in m) return;
        waiting.set(m.index, m.message);
        while (waiting.has(next)) {{
          const message = waiting.get(next);
          waiting.delete(next++);
          cb(message);
        }}
      }});
      invoke("gesso_subscribe", {{ channel: `__CHANNEL__:${{id}}` }});
    }},
  }};
}})();
{}"#,
        json!(surface),
        gesso_core::CLIENT_JS
    )
}

/// The one door into the backend. Who is calling comes from the window, not the message.
#[tauri::command]
pub async fn gesso_call(webview: tauri::Webview, method: String, params: Value) -> Value {
    let label = webview.label().to_string();
    let answer = tauri::async_runtime::spawn_blocking(move || {
        let host = HOST.get().ok_or_else(|| ApiError::failed("Gesso is still starting"))?;
        let caller = host.caller(&label).ok_or_else(|| ApiError::failed("This UI isn't active any more"))?;
        host.shell.handle(&caller, &method, params).inspect_err(|e| eprintln!("{label} called {method}: {e}"))
    })
    .await
    .unwrap_or_else(|e| Err(ApiError::failed(e)));
    match answer {
        Ok(result) => json!({ "result": result }),
        Err(error) => json!({ "error": error }),
    }
}

#[tauri::command]
pub fn gesso_subscribe(webview: tauri::Webview, channel: Channel<Event>) {
    let label = webview.label().to_string();
    if let Some((host, caller)) = HOST.get().and_then(|h| Some((h, h.caller(&label)?))) {
        host.shell.subscribe(caller, move |event| {
            HOST.get().is_some_and(|h| h.caller(&label).is_some()) && channel.send(event.clone()).is_ok()
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn decodes_paths() {
        assert_eq!(super::decode("a%20b/%C3%BC.css"), "a b/ü.css");
        assert_eq!(super::decode("100%"), "100%");
        assert_eq!(super::decode("%zz%"), "%zz%");
        assert!(!gesso_core::package::is_safe_path(&super::decode("%2e%2e/x")));
    }
}
