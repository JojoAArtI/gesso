//! Prints what Gesso sees on this PC and changes nothing. Handy in bug reports:
//! `cargo run -p gesso-win --example inspect`

#[cfg(not(windows))]
fn main() {
    println!("This only does something on Windows.");
}

#[cfg(windows)]
fn main() {
    use gesso_core::backend::*;
    use std::time::Duration;

    let backend = gesso_win::WinBackend::new(|event| println!("event: {event:?}"));
    println!("dark: {}  features: {:?}", backend.dark(), backend.features());
    println!("status: {:?}", backend.status());
    let _ = backend.metrics();
    std::thread::sleep(Duration::from_millis(500));
    println!("metrics: {:?}", backend.metrics());

    match backend.apps() {
        Err(e) => println!("apps: failed, {e}"),
        Ok(apps) => {
            println!("apps: {}", apps.len());
            for app in apps.iter().take(8) {
                let icon = backend.icon(&IconSource::App(app.id.clone())).map(|i| i.bytes.len());
                println!("  {} | {} | {:?} | icon {icon:?}", app.name, app.id, app.exe);
            }
            println!("pins: {:?}", backend.suggested_pins(&apps));
        }
    }
    for w in backend.windows().unwrap() {
        println!("{w:?}");
        if let Some(exe) = w.exe {
            println!("  icon: {:?} bytes", backend.icon(&IconSource::Exe(exe)).map(|i| i.bytes.len()));
        }
    }
    println!("Watching for 5 seconds. Open or close something.");
    backend.watch(Box::new(|signal| println!("changed: {signal:?}")));
    std::thread::sleep(Duration::from_secs(5));
}
