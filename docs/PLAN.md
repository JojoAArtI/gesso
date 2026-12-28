# Gesso v1 plan

## The idea

One backend that knows Windows. Any number of UIs that don't have to. A clear API in between.

Tools for changing how Windows looks tend to come as one finished design with options, or as mods that patch Windows' own UI. Gesso is a base for *other people's* designs: if you can make a web page, or describe one to an AI, you can make a Windows shell and share it.

**v1 is done when** someone who isn't a developer can install Gesso, use it for a full day without wanting the old taskbar back, and switch to a UI a stranger made.

### In v1

- Taskbar: pinned and running apps, window switching, sound, network, battery, power, clock
- Launcher: search and open apps
- Widgets: clock, calendar, system load, a note
- Two bundled UIs: Chalk (the default) and Plain (the template)
- Gesso's own window: switch UIs, Community tab, options
- A per-user installer, on GitHub Releases

### Not in v1

| Left out | Why |
|---|---|
| Replacing `explorer.exe` | If it goes wrong you can't use your PC. Running on top gets nearly all of the look with a safe way back |
| Changing title bars and other apps | Needs code injected into every program, which breaks with Windows updates and upsets anti-cheat. Windhawk already does this well |
| Taking over the Windows key | Needs a hook on every keypress. Later, as an opt-in |
| Bars on every monitor | First thing after v1. Other monitors keep an auto-hiding Windows taskbar |
| File manager, notifications, lock screen | Each is its own project |

### Others nearby

Seelen UI is the closest: a full desktop environment, also built with Tauri. YASB and Zebar are configurable bars. Windhawk mods Windows itself. Gesso's bet is different: a small stable API, a permission list for every UI, and a template an AI can finish in one sitting. If that bet is wrong, contributing to one of those is the better use of everyone's time.

## How it fits together

```
  Chalk      Plain      yours           web pages, one webview each
     \         |         /
      window.gesso  (calls and events, JSON)
               |
  +------------+-------------+
  |  gesso-core: the shell   |          permissions, taskbar grouping, search,
  |                          |          saved state, installing UIs
  +---+------------------+---+
      | Backend          | Host
  gesso-win          apps/host          real Windows, real windows
  mock               gesso-cli play     pretend Windows, a browser tab
```

`gesso-core` never mentions Windows or Tauri. It talks to two traits: `Backend` (the operating system) and `Host` (whatever draws surfaces). Each has a real and a pretend version. That's why UIs can be previewed anywhere, and why nearly all the logic is tested without a Windows PC.

### Layout

| Path | What |
|---|---|
| `crates/gesso-api` | Every type, call, event and permission. The single source of truth |
| `crates/gesso-core` | The shell itself, plus the pretend Windows |
| `crates/gesso-win` | Win32 and WinRT. The only crate with `unsafe` |
| `crates/gesso-cli` | `gesso-ui`: preview, check and pack a UI |
| `apps/host` | The Tauri app and installer |
| `packages/sdk` | `client.js`, which becomes `window.gesso`, and generated types |
| `uis/chalk` | The default UI (Preact) |
| `uis/manager` | Gesso's own window |
| `templates/plain` | The template (plain HTML) |
| `community` | The list behind the Community tab |
| `schemas` | JSON schema for `gesso.json` |
| `tests/ui.mjs` | Browser tests of the bundled UIs |

### Decisions

**Tauri, not raw WebView2.** Both use WebView2, so pages behave the same. Tauri adds the installer, message passing and a Linux build for development. UIs never see it: they only get `window.gesso`, so it can be swapped out later.

**The API is generated from Rust.** One macro in `gesso-api` defines each call. Types and docs come out of it, and a test fails when they're stale. AI tools write good code when the types are right.

**Events carry the full state.** `taskbar.changed` sends the whole taskbar. A UI replaces what it had and can't drift out of sync. The data is a few kilobytes, so this costs nothing that matters.

**A UI has three surfaces: `bar`, `launcher`, `widgets`.** The host owns where they go, focus, and staying clear of other windows. Those are the hard parts of a shell and the same for everyone.

**The API has a version.** Within version 1 we only add. A UI states the version it was made for.

## Trusting strangers' UIs

A UI from the Community tab is code from someone you don't know, so it gets very little:

- Each UI lists its permissions, and people agree to the list before first use. If an update asks for more, they're asked again.
- Pages can't go online, except to addresses in the manifest, which are on that same list. A Content-Security-Policy enforces it.
- There is one way into the backend, `gesso_call`, and it works out who is calling from the window, not from anything the page says. No Tauri plugin commands are open to pages.
- Each UI has its own browser profile and settings.
- Downloads must match the SHA-256 in the reviewed community list. Unpacking rejects odd paths, links and oversized files.
- A UI can only launch apps that are in the Start menu, by id. It can't run commands or open files.
- No permission covers installing UIs or changing Gesso's options.

What this doesn't stop: a UI with `windows:read` *and* a network address can send your window titles there. That's why the two are shown side by side, and why reviewers should question the pair.

## Never lose the taskbar

This is the promise that matters most.

1. The user's own auto-hide setting is written to disk before anything is hidden.
2. A guard process starts first. If it can't, the Windows taskbar stays.
3. Quitting, crashing, being killed and uninstalling all restore it. So does `gesso --restore`.
4. If a UI's bar makes no calls within 12 seconds, Gesso returns to Chalk and says so.
5. Ctrl+Alt+Shift+G always opens Gesso's own window.

## Milestones

**M1, the base. Done.** API, core, pretend Windows, preview, Chalk, Plain, Gesso's window, Windows backend, installer, CI.

**M2, real PCs.** Work through the list below on Windows 10 and 11. Fix what breaks. First release.

**M3, tray icons.** v1 has a "Show Windows tray icons" button that brings the Windows taskbar up for 8 seconds. Real tray icons mean receiving the messages programs send to `Shell_TrayWnd`, which isn't documented (ManagedShell and RetroBar show that it works). The API for it, `tray.list` and `tray.click`, is already there, behind `features.trayIcons`.

**M4, community.** First outside UIs, screenshots in the Community tab, code signing, WinGet.

**After v1:** a bar per monitor, media controls, window previews, virtual desktops, the Windows key.

## Still to check on real Windows

`tests/windows.ps1` runs on every push, on GitHub's Windows Server 2025 machine: one 1024×768 screen at 100% scaling, no sound, battery or Wi-Fi. It installs Gesso, uses the bar and launcher, and checks that the Windows taskbar comes back after quitting, a force-quit, a pretend shutdown message and uninstalling. Screenshots are attached to each run.

Nobody has reported running it on an everyday Windows 10 or 11 PC yet. Still to check there:

- [ ] The Windows taskbar is normal after really restarting the PC with Gesso open
- [ ] Opening Start with the Windows key doesn't leave the Windows taskbar showing
- [ ] An auto-hide setting that was on before is still on afterwards
- [ ] Maximized windows stop at the bar at 125%, 150% and 200% scaling, and with two screens
- [ ] Clicking the bar doesn't take focus. Clicking the active app minimizes it
- [ ] App list, icons and window matching, for classic and Store apps
- [ ] The bar hides for full-screen games and videos, and comes back
- [ ] Widgets stay behind windows. Win+D hides them, which is a known limit
- [ ] Sound, network, battery, lock, sleep
- [ ] Memory: aim for under 250 MB with every surface open

`cargo run -p gesso-win --example inspect` prints what the backend sees and changes nothing. Attach its output to bug reports, but read it first: it includes window titles.
