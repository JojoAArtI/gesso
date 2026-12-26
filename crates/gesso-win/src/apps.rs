use crate::{failed, wide};
use gesso_api::{ApiError, AppId};
use gesso_core::backend::RawApp;
use windows::core::{w, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

unsafe fn take(text: PWSTR) -> String {
    let out = unsafe { text.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(text.0 as *const _)) };
    out
}

/// Everything in the Start menu, classic and Store apps alike.
pub fn list() -> windows::core::Result<Vec<RawApp>> {
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut out: Vec<RawApp> = Vec::new();
        loop {
            let mut next = [None];
            let mut got = 0;
            items.Next(&mut next, Some(&mut got))?;
            let Some(item) = next[0].take().filter(|_| got == 1) else { break };
            let Ok(id) = item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING) else { continue };
            let Ok(name) = item.GetDisplayName(SIGDN_NORMALDISPLAY) else { continue };
            let (id, name) = (take(id), take(name));
            // Web links that installers leave in the Start menu.
            if id.starts_with("http://") || id.starts_with("https://") {
                continue;
            }
            if !out.iter().any(|a| a.id == id) {
                out.push(RawApp { id, name, exe: text(&item, &PKEY_Link_TargetParsingPath) });
            }
        }
        Ok(out)
    }
}

fn text(item: &IShellItem, key: &PROPERTYKEY) -> Option<String> {
    let value = unsafe { take(item.cast::<IShellItem2>().ok()?.GetString(key).ok()?) };
    (!value.is_empty()).then_some(value)
}

pub fn open(target: &str) -> Result<(), ApiError> {
    let target = wide(target);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(target.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(failed)
}

/// What's pinned to the Windows taskbar now, matched by shortcut name. Windows doesn't expose
/// the order, so it comes out A to Z.
pub fn current_pins(apps: &[RawApp]) -> Vec<AppId> {
    let folder = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .map(|p| p.join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"));
    let shortcuts: Vec<String> = folder
        .and_then(|f| std::fs::read_dir(f).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some(e.path().file_stem()?.to_string_lossy().to_lowercase()))
        .collect();
    let mut pins: Vec<AppId> =
        apps.iter().filter(|a| shortcuts.contains(&a.name.to_lowercase())).map(|a| a.id.clone()).collect();
    // File Explorer's id is the same on every PC and in every language.
    let explorer = "Microsoft.Windows.Explorer";
    if !pins.iter().any(|p| p == explorer) && apps.iter().any(|a| a.id == explorer) {
        pins.insert(0, explorer.into());
    }
    pins.truncate(12);
    pins
}
