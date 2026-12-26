//! `gesso-ui`: the tool for people making UIs.

mod http;
mod play;

use gesso_core::package;
use std::path::Path;
use std::process::ExitCode;

const HELP: &str = "\
Make UIs for Gesso.

  gesso-ui play <folder> [--port 4600] [--dark]
      Preview a UI in your browser, on a pretend Windows desktop.
  gesso-ui check <folder>
      Check that gesso.json and the files it names are right.
  gesso-ui pack <folder>
      Make <id>-<version>.gesso.zip and print its community list entry.
  gesso-ui check-registry <registry.json>
      Check the community list.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args[..] {
        ["play", folder, ref rest @ ..] => play::options(rest).and_then(|o| play::run(Path::new(folder), o)),
        ["check", folder] => package::pack(Path::new(folder)).map(|(m, zip)| {
            println!("{} {} is fine ({} KB packed)", m.name, m.version, zip.len() / 1024 + 1);
            for p in &m.permissions {
                println!("  can: {}", p.describe());
            }
            for n in &m.network {
                println!("  can contact: {n}");
            }
        }),
        ["pack", folder] => pack(Path::new(folder)),
        ["check-registry", file] => std::fs::read(file)
            .map_err(|e| format!("{file}: {e}"))
            .and_then(|b| package::parse_registry(&b, true))
            .map(|list| println!("{} entries, all fine", list.len())),
        _ => {
            println!("{HELP}");
            return if args.is_empty() || args[0].contains("help") {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn pack(folder: &Path) -> Result<(), String> {
    let (m, zip) = package::pack(folder)?;
    let name = format!("{}-{}.gesso.zip", m.id, m.version);
    std::fs::write(&name, &zip).map_err(|e| format!("{name}: {e}"))?;
    let entry = serde_json::json!({
        "id": m.id, "name": m.name, "version": m.version, "author": m.author,
        "description": m.description,
        "source": "https://github.com/YOU/YOUR-UI",
        "download": format!("https://github.com/YOU/YOUR-UI/releases/download/v{}/{name}", m.version),
        "sha256": package::sha256(&zip),
    });
    println!("Wrote {name}. Upload it, fix the two links, and add this to community/registry.json:\n");
    println!("{}", serde_json::to_string_pretty(&entry).unwrap());
    Ok(())
}
