//! Noticing changes. One thread listens to Windows, a second one does the slower work.

use crate::taskbar;
use gesso_core::backend::Signal;
use std::cell::RefCell;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Things the app around the shell needs to know.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostEvent {
    /// Alt+Space
    ToggleLauncher,
    /// Ctrl+Alt+Shift+G, the way out when a UI is broken.
    OpenManager,
    /// A full-screen app started or stopped covering the main screen.
    Fullscreen(bool),
    /// Explorer started again, with a new taskbar and no memory of ours.
    ExplorerRestarted,
}

const LAUNCHER: i32 = 1;
const MANAGER: i32 = 2;
const APPS_CHANGED: u32 = WM_APP + 1;
const WINDOWS_TIMER: usize = 1;
const APPS_TIMER: usize = 2;
const TICK_TIMER: usize = 3;

struct Context {
    window: HWND,
    signals: Sender<Signal>,
    on_event: Box<dyn Fn(HostEvent) + Send + Sync>,
    fullscreen: bool,
    /// The message Explorer sends every window when it starts.
    taskbar_created: u32,
}

thread_local!(static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) });

pub fn start(notify: Box<dyn Fn(Signal) + Send + Sync>, on_event: Box<dyn Fn(HostEvent) + Send + Sync>) {
    let (signals, inbox) = channel::<Signal>();
    let _ = signals.send(Signal::Windows);

    std::thread::Builder::new()
        .name("gesso-notify".into())
        .spawn(move || {
            const POLL: Duration = Duration::from_secs(2);
            let mut polled: Option<Instant> = None;
            loop {
                let mut todo = match inbox.recv_timeout(POLL) {
                    Ok(signal) => vec![signal],
                    Err(RecvTimeoutError::Timeout) => vec![],
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                // Take everything that piled up, once each.
                for signal in inbox.try_iter() {
                    if !todo.contains(&signal) {
                        todo.push(signal);
                    }
                }
                // Battery, network, volume and theme are cheap to ask and awkward to subscribe to.
                if polled.is_none_or(|p| p.elapsed() >= POLL) {
                    polled = Some(Instant::now());
                    todo.extend([Signal::System, Signal::Info]);
                    // Window events can get lost when the PC is very busy. This catches up.
                    if !todo.contains(&Signal::Windows) {
                        todo.push(Signal::Windows);
                    }
                }
                todo.into_iter().for_each(&notify);
            }
        })
        .expect("can't start a thread");

    std::thread::Builder::new()
        .name("gesso-watch".into())
        .spawn(move || unsafe { listen(signals, on_event) }.expect("can't watch windows"))
        .expect("can't start a thread");
}

unsafe fn listen(
    signals: Sender<Signal>,
    on_event: Box<dyn Fn(HostEvent) + Send + Sync>,
) -> windows::core::Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: instance,
            lpszClassName: w!("GessoWatch"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class.lpszClassName,
            w!(""),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            // Hidden, but a real window: message-only ones aren't told when Windows shuts down.
            None,
            None,
            Some(instance),
            None,
        )?;
        let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        CONTEXT.set(Some(Context { window, signals, on_event, fullscreen: false, taskbar_created }));

        for (id, keys, key, name) in [
            (LAUNCHER, MOD_ALT, VK_SPACE, "Alt+Space"),
            (MANAGER, MOD_CONTROL | MOD_ALT | MOD_SHIFT, VK_G, "Ctrl+Alt+Shift+G"),
        ] {
            if RegisterHotKey(Some(window), id, keys | MOD_NOREPEAT, key.0 as u32).is_err() {
                eprintln!("gesso: another program is already using {name}");
            }
        }

        for (from, to) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ] {
            SetWinEventHook(from, to, None, Some(on_window_event), 0, 0, WINEVENT_OUTOFCONTEXT);
        }

        // Tell us when apps are installed or removed.
        let mut folder = std::ptr::null_mut();
        if SHParseDisplayName(w!("shell:AppsFolder"), None, &mut folder, 0, None).is_ok() {
            let entry = SHChangeNotifyEntry { pidl: folder, fRecursive: false.into() };
            let kinds = (SHCNE_CREATE.0 | SHCNE_DELETE.0 | SHCNE_UPDATEDIR.0 | SHCNE_UPDATEITEM.0) as i32;
            SHChangeNotifyRegister(
                window,
                SHCNRF_ShellLevel | SHCNRF_NewDelivery,
                kinds,
                APPS_CHANGED,
                1,
                &entry,
            );
            CoTaskMemFree(Some(folder as *const _));
        }

        SetTimer(Some(window), TICK_TIMER, 500, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
        Ok(())
    }
}

unsafe extern "system" fn on_window_event(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    // Only whole top-level windows. Everything inside them reports too, constantly.
    if object != OBJID_WINDOW.0 || child != 0 || hwnd.is_invalid() {
        return;
    }
    if unsafe { GetAncestor(hwnd, GA_ROOT) } != hwnd && unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return;
    }
    CONTEXT.with_borrow(|c| {
        if let Some(c) = c {
            // Let a burst settle. The timer isn't pushed back, so a busy title can't starve it.
            unsafe { start_once(c.window, WINDOWS_TIMER, 40) };
        }
    });
}

thread_local!(static PENDING: RefCell<[bool; 4]> = const { RefCell::new([false; 4]) });

unsafe fn start_once(window: HWND, timer: usize, ms: u32) {
    PENDING.with_borrow_mut(|p| {
        if !std::mem::replace(&mut p[timer], true) {
            unsafe { SetTimer(Some(window), timer, ms, None) };
        }
    });
}

unsafe extern "system" fn on_message(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let tell = |event| {
        CONTEXT.with_borrow(|c| {
            if let Some(c) = c {
                (c.on_event)(event)
            }
        })
    };
    let signal = |signal| {
        CONTEXT.with_borrow(|c| {
            if let Some(c) = c {
                let _ = c.signals.send(signal);
            }
        })
    };
    match message {
        WM_HOTKEY if w.0 as i32 == LAUNCHER => tell(HostEvent::ToggleLauncher),
        WM_HOTKEY if w.0 as i32 == MANAGER => tell(HostEvent::OpenManager),
        // Windows is shutting down or signing out. The guard dies along with us, so do its job now,
        // or the taskbar would still be on auto-hide after a restart.
        WM_ENDSESSION if w.0 != 0 => taskbar::restore_now(),
        APPS_CHANGED => unsafe { start_once(hwnd, APPS_TIMER, 3_000) },
        WM_TIMER if w.0 == TICK_TIMER => {
            taskbar::tick();
            let now = taskbar::fullscreen_app();
            let changed = CONTEXT.with_borrow_mut(|c| {
                c.as_mut().is_some_and(|c| std::mem::replace(&mut c.fullscreen, now) != now)
            });
            if changed {
                tell(HostEvent::Fullscreen(now));
            }
        }
        WM_TIMER if w.0 == WINDOWS_TIMER || w.0 == APPS_TIMER => {
            unsafe {
                let _ = KillTimer(Some(hwnd), w.0);
            }
            PENDING.with_borrow_mut(|p| p[w.0] = false);
            signal(if w.0 == WINDOWS_TIMER { Signal::Windows } else { Signal::Apps });
        }
        _ => {
            // Messages also arrive while the window is being made, before there is a context.
            let explorer = CONTEXT.with_borrow(|c| c.as_ref().is_some_and(|c| c.taskbar_created == message));
            if !explorer {
                return unsafe { DefWindowProcW(hwnd, message, w, l) };
            }
            tell(HostEvent::ExplorerRestarted);
        }
    }
    LRESULT(0)
}
