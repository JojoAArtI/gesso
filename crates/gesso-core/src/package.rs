//! UI folders and `.gesso.zip` files: reading, checking, packing, unpacking.
//!
//! Everything in here treats its input as hostile. UIs come from strangers.

use gesso_api::*;
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

pub const MANIFEST: &str = "gesso.json";
const MAX_FILES: usize = 2_000;
pub const MAX_BYTES: u64 = 50 * 1024 * 1024;

/// Where a UI's files are.
#[derive(Clone)]
pub enum Source {
    Folder(PathBuf),
    /// Compiled into the program.
    Embedded(fn(&str) -> Option<Cow<'static, [u8]>>),
}

impl Source {
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        if !is_safe_path(path) {
            return None;
        }
        match self {
            Self::Embedded(get) => get(path).map(Cow::into_owned),
            Self::Folder(root) => {
                // Resolve links so a UI can't point one outside its own folder.
                let root = root.canonicalize().ok()?;
                let file = root.join(path).canonicalize().ok()?;
                (file.starts_with(&root) && file.is_file()).then(|| std::fs::read(file).ok())?
            }
        }
    }

    /// Read and check the manifest, and that every surface's page exists.
    pub fn manifest(&self) -> Result<Manifest, String> {
        let bytes = self.read(MANIFEST).ok_or("There is no gesso.json")?;
        let manifest = parse_manifest(&bytes)?;
        for (name, surface) in &manifest.surfaces {
            if self.read(&surface.entry).is_none() {
                return Err(format!("{}: {} doesn't exist", name.as_str(), surface.entry));
            }
        }
        Ok(manifest)
    }
}

/// A relative, forward-slash path that means the same thing on every system.
pub fn is_safe_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() < 240
        && path.split('/').all(|part| {
            let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
            let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                || (stem.len() == 4
                    && (stem.starts_with("COM") || stem.starts_with("LPT"))
                    && stem.ends_with(|c: char| c.is_ascii_digit()));
            !part.is_empty()
                && !part.starts_with('.')
                && !part.ends_with(['.', ' '])
                && !device
                && !part.contains(|c: char| c.is_control() || r#"\:*?"<>|"#.contains(c))
        })
}

pub fn is_valid_id(id: &str) -> bool {
    (2..=40).contains(&id.len())
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && !id.ends_with('-')
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub fn is_version(v: &str) -> bool {
    v.split('.').count() == 3 && v.split('.').all(|n| n.len() < 10 && n.parse::<u32>().is_ok())
}

/// `https://host` or `https://host:port`, nothing else. This text goes into a CSP header.
fn is_origin(origin: &str) -> bool {
    let Some(host) = origin.strip_prefix("https://") else { return false };
    let (name, port) = host.split_once(':').unwrap_or((host, "443"));
    port.parse::<u16>().is_ok()
        && name.contains('.')
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
}

pub fn parse_manifest(bytes: &[u8]) -> Result<Manifest, String> {
    let m: Manifest = serde_json::from_slice(bytes).map_err(|e| format!("gesso.json: {e}"))?;
    let check = |ok: bool, message: &str| if ok { Ok(()) } else { Err(format!("gesso.json: {message}")) };
    check(is_valid_id(&m.id), "id must be 2 to 40 lowercase letters, digits or dashes")?;
    check(is_version(&m.version), "version must look like 1.0.0")?;
    if m.api != API_VERSION {
        return Err(format!("This UI needs API version {}, this Gesso has {API_VERSION}", m.api));
    }
    for (field, text, max) in
        [("name", &m.name, 40), ("author", &m.author, 60), ("description", &m.description, 200)]
    {
        let ok = !text.trim().is_empty()
            && text.chars().count() <= max
            && !text.contains(|c: char| c.is_control());
        check(ok, &format!("{field} must be 1 to {max} characters on one line"))?;
    }
    let bar = m.surfaces.get(&SurfaceName::Bar).ok_or("gesso.json: surfaces.bar is required")?;
    check(matches!(bar.anchor, Anchor::Top | Anchor::Bottom), "the bar's anchor must be top or bottom")?;
    for (name, s) in &m.surfaces {
        let name = name.as_str();
        check(is_safe_path(&s.entry), &format!("{name}.entry isn't a plain relative path"))?;
        check(s.entry.ends_with(".html"), &format!("{name}.entry must be an .html file"))?;
        let heights = if name == "bar" { 24..=200 } else { 50..=4000 };
        check(heights.contains(&s.height), &format!("{name}.height must be {heights:?}"))?;
        check(s.width.is_none_or(|w| (50..=4000).contains(&w)), &format!("{name}.width must be 50..=4000"))?;
        check(s.margin <= 500, &format!("{name}.margin must be at most 500"))?;
    }
    check(m.network.len() <= 20, "at most 20 network origins")?;
    for origin in &m.network {
        check(is_origin(origin), &format!("network: {origin:?} must look like https://example.com"))?;
    }
    Ok(m)
}

/// The Content-Security-Policy for a UI's pages. `ipc` is how the page reaches Gesso.
pub fn csp(access: &Access, ipc: &str) -> String {
    let net = access.network.iter().map(String::as_str).collect::<Vec<_>>().join(" ");
    format!(
        "default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; \
         font-src 'self' data:; img-src 'self' data: blob: {net}; media-src 'self' data: blob: {net}; \
         connect-src 'self' {ipc} {net}; worker-src 'self' blob:; frame-src 'none'; object-src 'none'; \
         base-uri 'none'; form-action 'none'"
    )
}

pub fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

pub fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Check a UI folder and zip it, leaving out hidden files and docs. The same folder always gives the same bytes.
pub fn pack(folder: &Path) -> Result<(Manifest, Vec<u8>), String> {
    let manifest = Source::Folder(folder.into()).manifest()?;
    let mut files = Vec::new();
    collect(folder, "", &mut files)?;
    files.sort();
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for path in files {
        let bytes = std::fs::read(folder.join(&path)).map_err(|e| format!("{path}: {e}"))?;
        zip.start_file(&path, options).map_err(|e| e.to_string())?;
        zip.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    let bytes = zip.finish().map_err(|e| e.to_string())?.into_inner();
    // Prove that it installs.
    entries(&bytes)?;
    Ok((manifest, bytes))
}

fn collect(root: &Path, prefix: &str, out: &mut Vec<String>) -> Result<(), String> {
    let dir = std::fs::read_dir(root.join(prefix)).map_err(|e| e.to_string())?;
    for entry in dir {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.')
            || name == "node_modules"
            || [".gesso.zip", ".md", ".d.ts"].iter().any(|end| name.ends_with(end))
        {
            continue;
        }
        let path = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if kind.is_symlink() {
            return Err(format!("{path} is a link. Pack real files only"));
        } else if kind.is_dir() {
            collect(root, &path, out)?;
        } else if is_safe_path(&path) {
            out.push(path);
        } else {
            return Err(format!("{path}: rename this file, it won't work on Windows"));
        }
    }
    Ok(())
}

/// Every file in a package, with sizes checked while unzipping and not taken on trust.
fn entries(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Not a zip file: {e}"))?;
    if zip.len() > MAX_FILES {
        return Err(format!("More than {MAX_FILES} files"));
    }
    let (mut out, mut left) = (Vec::new(), MAX_BYTES);
    let mut seen = std::collections::HashSet::new();
    for i in 0..zip.len() {
        let file = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = file.name().to_string();
        if file.is_dir() {
            continue;
        }
        if !is_safe_path(&name) || !seen.insert(name.to_lowercase()) {
            return Err(format!("Unsafe file name in package: {name:?}"));
        }
        let mut data = Vec::new();
        file.take(left + 1).read_to_end(&mut data).map_err(|e| format!("{name}: {e}"))?;
        left = left.checked_sub(data.len() as u64).ok_or("Bigger than 50 MB unpacked")?;
        out.push((name, data));
    }
    Ok(out)
}

/// Unpack a package into `uis/<id>`, replacing any older copy. Nothing changes on failure.
pub fn install(bytes: &[u8], expect_id: &str, uis: &Path) -> Result<Manifest, String> {
    if !is_valid_id(expect_id) {
        return Err("Bad id".into());
    }
    let files = entries(bytes)?;
    let fresh = uis.join(format!(".new-{expect_id}"));
    let old = uis.join(format!(".old-{expect_id}"));
    let target = uis.join(expect_id);
    let io = |e: std::io::Error| format!("Couldn't write files: {e}");
    for dir in [&fresh, &old] {
        if dir.exists() {
            std::fs::remove_dir_all(dir).map_err(io)?;
        }
    }
    let result = (|| {
        for (name, data) in &files {
            let path = fresh.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).map_err(io)?;
            std::fs::write(path, data).map_err(io)?;
        }
        let manifest = Source::Folder(fresh.clone()).manifest()?;
        if manifest.id != expect_id {
            return Err(format!("Expected {expect_id}, but the package is {}", manifest.id));
        }
        if target.exists() {
            std::fs::rename(&target, &old).map_err(io)?;
        }
        if let Err(e) = std::fs::rename(&fresh, &target) {
            let _ = std::fs::rename(&old, &target);
            return Err(io(e));
        }
        Ok(manifest)
    })();
    let _ = std::fs::remove_dir_all(&fresh);
    if target.exists() {
        let _ = std::fs::remove_dir_all(&old);
    }
    result
}

pub fn check_entry(e: &RegistryEntry) -> Result<(), String> {
    let https =
        |u: &str| u.starts_with("https://") && !u.contains(|c: char| c.is_whitespace() || c.is_control());
    let check = |ok: bool, m: &str| if ok { Ok(()) } else { Err(format!("{}: {m}", e.id)) };
    check(is_valid_id(&e.id), "bad id")?;
    check(is_version(&e.version), "bad version")?;
    check(!e.name.trim().is_empty() && !e.author.trim().is_empty(), "name and author are required")?;
    check(https(&e.source) && https(&e.download), "source and download must be https links")?;
    check(e.screenshot.as_deref().is_none_or(https), "screenshot must be an https link")?;
    check(
        e.sha256.len() == 64 && e.sha256.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')),
        "sha256 must be 64 lowercase hex digits",
    )
}

/// Parse the community list. `strict` rejects the lot on one bad entry (for CI); otherwise
/// bad entries are dropped so one mistake can't empty everyone's Community tab.
pub fn parse_registry(bytes: &[u8], strict: bool) -> Result<Vec<RegistryEntry>, String> {
    let raw: Vec<serde_json::Value> =
        serde_json::from_slice(bytes).map_err(|e| format!("registry.json: {e}"))?;
    let mut out: Vec<RegistryEntry> = Vec::new();
    for value in raw {
        let entry = serde_json::from_value::<RegistryEntry>(value)
            .map_err(|e| format!("registry.json: {e}"))
            .and_then(|e| check_entry(&e).map(|()| e))
            .and_then(|e| {
                if out.iter().any(|o| o.id == e.id) {
                    Err(format!("{} is listed twice", e.id))
                } else {
                    Ok(e)
                }
            });
        match entry {
            Ok(e) => out.push(e),
            Err(e) if strict => return Err(e),
            Err(e) => eprintln!("gesso: skipping a community entry. {e}"),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{ "id": "my-ui", "name": "My UI", "version": "1.0.0", "api": 1,
        "author": "Me", "description": "Hi", "permissions": ["windows:read"],
        "network": ["https://api.example.com"],
        "surfaces": { "bar": { "entry": "bar.html", "height": 48, "anchor": "bottom" } } }"#;

    fn folder() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(MANIFEST), GOOD).unwrap();
        std::fs::write(dir.path().join("bar.html"), "<p>hi").unwrap();
        std::fs::create_dir(dir.path().join("img")).unwrap();
        std::fs::write(dir.path().join("img/a.svg"), "<svg/>").unwrap();
        dir
    }

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn manifest_rules() {
        assert!(parse_manifest(GOOD.as_bytes()).is_ok());
        for (from, to) in [
            ("my-ui", "../evil"),
            ("my-ui", "My UI"),
            ("1.0.0", "1.0"),
            ("\"api\": 1", "\"api\": 2"),
            ("windows:read", "manage"),
            ("https://api.example.com", "http://api.example.com"),
            ("https://api.example.com", "https://a.com; script-src *"),
            ("https://api.example.com", "https://*.com"),
            ("https://api.example.com", "https://a.com/path"),
            ("bar.html", "../bar.html"),
            ("\"bottom\"", "\"left\""),
            ("48", "4800"),
            ("\"bar\"", "\"launcher\""),
            ("\"author\"", "\"typo\""),
        ] {
            assert!(parse_manifest(GOOD.replace(from, to).as_bytes()).is_err(), "{from} -> {to}");
        }
    }

    #[test]
    fn paths() {
        for ok in ["a.html", "a/b/c-1.js", "über.css"] {
            assert!(is_safe_path(ok), "{ok}");
        }
        for bad in [
            "", "/a", "a//b", "../a", "a/../b", "./a", "a\\b", "C:/a", "a:b", "nul", "com1.txt", "a.", "a ",
            ".git/x", "a\0",
        ] {
            assert!(!is_safe_path(bad), "{bad:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn links_cannot_escape_the_folder() {
        let dir = folder();
        std::os::unix::fs::symlink("/etc/passwd", dir.path().join("x.txt")).unwrap();
        assert!(Source::Folder(dir.path().into()).read("x.txt").is_none());
        assert!(pack(dir.path()).is_err());
    }

    #[test]
    fn packs_the_same_way_twice_and_installs_over_itself() {
        let dir = folder();
        std::fs::write(dir.path().join(".secret"), "no").unwrap();
        let (_, bytes) = pack(dir.path()).unwrap();
        assert_eq!(bytes, pack(dir.path()).unwrap().1);

        let uis = tempfile::tempdir().unwrap();
        for _ in 0..2 {
            assert_eq!(install(&bytes, "my-ui", uis.path()).unwrap().id, "my-ui");
        }
        let names: Vec<_> = std::fs::read_dir(uis.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["my-ui"]);
        assert!(uis.path().join("my-ui/img/a.svg").exists());
        assert!(!uis.path().join("my-ui/.secret").exists());
    }

    #[test]
    fn bad_packages_leave_the_old_copy_alone() {
        let uis = tempfile::tempdir().unwrap();
        install(&pack(folder().path()).unwrap().1, "my-ui", uis.path()).unwrap();
        let good = GOOD.as_bytes();
        let bomb = vec![0u8; MAX_BYTES as usize + 1];
        for bad in [
            b"not a zip".to_vec(),
            zip_of(&[("bar.html", b"")]),
            zip_of(&[(MANIFEST, good)]),
            zip_of(&[(MANIFEST, good), ("bar.html", b""), ("../../evil.exe", b"")]),
            zip_of(&[(MANIFEST, good), ("bar.html", b""), ("BAR.html", b"")]),
            zip_of(&[(MANIFEST, good), ("bar.html", b""), ("big.bin", &bomb)]),
        ] {
            assert!(install(&bad, "my-ui", uis.path()).is_err());
            assert!(uis.path().join("my-ui/img/a.svg").exists());
        }
        let (_, renamed) = pack(folder().path()).unwrap();
        assert!(install(&renamed, "other", uis.path()).is_err());
    }

    #[test]
    fn registry_drops_bad_entries_unless_strict() {
        let good = serde_json::json!({ "id": "ok", "name": "Ok", "version": "1.0.0", "author": "a",
            "description": "d", "source": "https://x.com/s", "download": "https://x.com/d.zip",
            "sha256": "a".repeat(64) });
        let mut bad = good.clone();
        bad["download"] = "http://x.com/d.zip".into();
        bad["id"] = "bad".into();
        let list = serde_json::to_vec(&vec![good.clone(), bad, good]).unwrap();
        assert_eq!(parse_registry(&list, false).unwrap().len(), 1);
        assert!(parse_registry(&list, true).is_err());
    }
}
