//! Hiding the Windows taskbar, and above all bringing it back.
//!
//! Hiding means turning on auto-hide, which frees its screen space, and then hiding the window.
//! The user's own auto-hide choice is written to a file first. Four things restore it:
//! a normal exit, Windows shutting down, the guard process if Gesso dies, and `gesso --restore` by hand.

use crate::windows_list::{class_of, find, pid_of};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE,
};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Where the note is, once we've hidden the taskbar.
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
static HIDING: AtomicBool = AtomicBool::new(false);
/// Milliseconds on our own clock. Zero means not peeking.
static PEEK_UNTIL: AtomicU64 = AtomicU64::new(0);
const PEEK_MS: u64 = 8_000;

fn now() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

fn note(data_dir: &Path) -> PathBuf {
    data_dir.join("taskbar-was")
}

fn auto_hide() -> bool {
    let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data) as u32 & ABS_AUTOHIDE != 0 }
}

fn set_auto_hide(on: bool) {
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: find("Shell_TrayWnd").unwrap_or_default(),
        lParam: LPARAM(if on { ABS_AUTOHIDE } else { ABS_ALWAYSONTOP } as isize),
        ..Default::default()
    };
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut data) };
}

fn show(on: bool) {
    if let Some(bar) = find("Shell_TrayWnd") {
        unsafe {
            let _ = ShowWindowAsync(bar, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
}

pub fn hide(data_dir: &Path) -> std::io::Result<()> {
    // If the note is already there we died last time. It holds the user's real choice, and
    // what Windows says now is our own doing.
    if !note(data_dir).exists() {
        std::fs::create_dir_all(data_dir)?;
        std::fs::write(note(data_dir), if auto_hide() { "autohide" } else { "shown" })?;
    }
    let _ = DATA_DIR.set(data_dir.to_path_buf());
    HIDING.store(true, Ordering::Relaxed);
    set_auto_hide(true);
    show(false);
    Ok(())
}

/// Safe to call at any time, any number of times, from any process.
pub fn restore(data_dir: &Path) {
    HIDING.store(false, Ordering::Relaxed);
    if let Ok(was) = std::fs::read_to_string(note(data_dir)) {
        set_auto_hide(was == "autohide");
        show(true);
        let _ = std::fs::remove_file(note(data_dir));
    }
}

/// [`restore`], for places that don't know the data folder. Does nothing if we never hid it.
pub(crate) fn restore_now() {
    if let Some(data_dir) = DATA_DIR.get() {
        restore(data_dir);
    }
}

/// Show it for a few seconds.
pub fn peek() {
    if HIDING.load(Ordering::Relaxed) {
        PEEK_UNTIL.store(now() + PEEK_MS, Ordering::Relaxed);
        set_auto_hide(false);
        show(true);
        if let Some(bar) = find("Shell_TrayWnd") {
            unsafe {
                let _ = SetWindowPos(
                    bar,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                );
            }
        }
    }
}

/// Called twice a second: ends a peek, and hides the taskbar again when Explorer brings it back,
/// which it does after restarting and sometimes when Start opens.
pub(crate) fn tick() {
    if !HIDING.load(Ordering::Relaxed) {
        return;
    }
    let until = PEEK_UNTIL.load(Ordering::Relaxed);
    if until != 0 {
        if now() < until {
            return;
        }
        PEEK_UNTIL.store(0, Ordering::Relaxed);
        set_auto_hide(true);
    }
    if find("Shell_TrayWnd").is_some_and(|b| unsafe { IsWindowVisible(b) }.as_bool()) {
        if !auto_hide() {
            set_auto_hide(true);
        }
        show(false);
    }
}

/// The body of `gesso --guard <pid>`: wait for Gesso to end, however it ends, then restore.
pub fn guard(pid: u32, data_dir: &Path) {
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(process, INFINITE);
            let _ = CloseHandle(process);
        }
    }
    restore(data_dir);
}

/// Reserve the strip our bar covers, so maximized windows stop above it. Physical pixels.
/// Call again to move it.
pub fn reserve(hwnd: isize, top: bool, rect: (i32, i32, i32, i32)) {
    let mut data = appbar(hwnd);
    data.uEdge = if top { ABE_TOP } else { ABE_BOTTOM };
    data.rc = RECT { left: rect.0, top: rect.1, right: rect.2, bottom: rect.3 };
    unsafe {
        // Does nothing if this window is registered already.
        SHAppBarMessage(ABM_NEW, &mut data);
        SHAppBarMessage(ABM_SETPOS, &mut data);
    }
}

pub fn release(hwnd: isize) {
    unsafe { SHAppBarMessage(ABM_REMOVE, &mut appbar(hwnd)) };
}

fn appbar(hwnd: isize) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: HWND(hwnd as *mut _),
        uCallbackMessage: WM_APP + 77,
        ..Default::default()
    }
}

/// Is a game, video or presentation covering the main screen?
pub(crate) fn fullscreen_app() -> bool {
    unsafe {
        let front = GetForegroundWindow();
        if front.is_invalid()
            || pid_of(front) == GetCurrentProcessId()
            || matches!(class_of(front).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
            || !IsWindowVisible(front).as_bool()
        {
            return false;
        }
        let monitor = MonitorFromWindow(front, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut r = RECT::default();
        const PRIMARY: u32 = 1;
        if !GetMonitorInfoW(monitor, &mut info).as_bool()
            || info.dwFlags & PRIMARY == 0
            || GetWindowRect(front, &mut r).is_err()
        {
            return false;
        }
        let m = info.rcMonitor;
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
            // A normal maximized window can cover the screen when nothing reserves space.
            && WINDOW_STYLE(GetWindowLongPtrW(front, GWL_STYLE) as u32) & WS_CAPTION != WS_CAPTION
    }
}
