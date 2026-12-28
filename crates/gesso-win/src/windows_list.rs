use crate::{from_wide, wide};
use gesso_api::ApiError;
use gesso_core::backend::{RawWindow, WindowAction};
use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;
use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

/// The last focused window that isn't ours. Clicking the bar must not make the app you were
/// using look inactive, or clicking its button would never minimize it.
static LAST_ACTIVE: AtomicIsize = AtomicIsize::new(0);

#[derive(Default)]
pub struct Lister {
    /// Program path per window, keyed with the process id because Windows reuses handles.
    paths: Mutex<HashMap<(isize, u32), Option<String>>>,
}

pub fn pid_of(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

pub fn class_of(hwnd: HWND) -> String {
    let mut buffer = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, &mut buffer) };
    from_wide(&buffer[..n.max(0) as usize])
}

pub fn find(class: &str) -> Option<HWND> {
    let class = wide(class);
    unsafe { FindWindowW(PCWSTR(class.as_ptr()), None) }.ok().filter(|h| !h.is_invalid())
}

impl Lister {
    pub fn list(&self) -> Vec<RawWindow> {
        let mut handles: Vec<HWND> = Vec::new();
        unsafe extern "system" fn each(hwnd: HWND, out: LPARAM) -> BOOL {
            let out = unsafe { &mut *(out.0 as *mut Vec<HWND>) };
            out.push(hwnd);
            true.into()
        }
        unsafe {
            let _ = EnumWindows(Some(each), LPARAM(&mut handles as *mut _ as isize));
        }
        // Of our own windows only the one with a title bar counts, not the surfaces and helpers.
        let me = unsafe { GetCurrentProcessId() };
        handles.retain(|h| belongs_on_taskbar(*h) && (pid_of(*h) != me || title(*h) == "Gesso"));

        let front = unsafe { GetForegroundWindow() };
        if !front.is_invalid() && pid_of(front) != unsafe { GetCurrentProcessId() } {
            LAST_ACTIVE.store(front.0 as isize, Ordering::Relaxed);
        }
        let active = LAST_ACTIVE.load(Ordering::Relaxed);

        let mut paths = self.paths.lock().unwrap_or_else(|e| e.into_inner());
        paths.retain(|(h, _), _| handles.iter().any(|x| x.0 as isize == *h));
        handles
            .into_iter()
            .map(|h| {
                let key = (h.0 as isize, pid_of(h));
                let minimized = unsafe { IsIconic(h) }.as_bool();
                RawWindow {
                    id: format!("{:x}", key.0),
                    title: title(h),
                    app_id: app_id(h),
                    exe: paths.entry(key).or_insert_with(|| program(key.1)).clone(),
                    active: key.0 == active && !minimized,
                    minimized,
                }
            })
            .collect()
    }
}

/// Is this the window being used right now?
pub fn in_front(hwnd: isize) -> bool {
    unsafe { GetAncestor(GetForegroundWindow(), GA_ROOT) }.0 as isize == hwnd
}

/// The rules Windows itself uses to decide what gets a taskbar button.
fn belongs_on_taskbar(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || GetWindowTextLengthW(hwnd) == 0 {
            return false;
        }
        let style = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        if !style.contains(WS_EX_APPWINDOW) {
            let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
            if owned || style.contains(WS_EX_TOOLWINDOW) || style.contains(WS_EX_NOACTIVATE) {
                return false;
            }
        }
        // Cloaked: on another virtual desktop, or a suspended Store app.
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        cloaked == 0 && !matches!(class_of(hwnd).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
    }
}

fn title(hwnd: HWND) -> String {
    let mut buffer = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    from_wide(&buffer[..n.max(0) as usize])
}

fn app_id(hwnd: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let id = store.GetValue(&PKEY_AppUserModel_ID).ok()?.to_string();
        (!id.is_empty()).then_some(id)
    }
}

fn program(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut len = buffer.len() as u32;
        let ok =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        ok.ok()?;
        Some(from_wide(&buffer[..len as usize]))
    }
}

pub fn act(id: &str, action: WindowAction) -> Result<(), ApiError> {
    let gone = || ApiError::not_found("That window is closed");
    let hwnd = HWND(isize::from_str_radix(id, 16).map_err(|_| gone())? as *mut _);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return Err(gone());
        }
        match action {
            WindowAction::Focus => {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindowAsync(hwnd, SW_RESTORE);
                }
                // Focus the open dialog, if the window has one.
                let popup = GetLastActivePopup(hwnd);
                let target = if IsWindowVisible(popup).as_bool() { popup } else { hwnd };
                if !SetForegroundWindow(target).as_bool() {
                    let _ = BringWindowToTop(target);
                }
            }
            WindowAction::Minimize => {
                // Posted, so the app minimizes itself and a hung app can't hang us.
                let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0));
            }
            WindowAction::Close => {
                let _ = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0));
            }
        }
    }
    Ok(())
}
