# Gesso

Gesso gives Windows a new face: a new taskbar, launcher and desktop widgets. Windows itself stays exactly as it is underneath.

The face is just web pages. Swap it for another one whenever you like, or make your own with HTML, by hand or with Claude or Codex.

![Chalk, the UI that comes with Gesso](docs/chalk.png)

(Gesso is the white primer that goes on a canvas so anyone can paint on it.)

> **Status: early.** The code is complete enough to try, but it hasn't been used on many real PCs yet. See [what still needs checking](docs/PLAN.md#still-to-check-on-real-windows).

## Install

Download the installer from **Releases** and run it. It needs Windows 10 or 11 and no admin rights.

It isn't code-signed yet, so Windows will warn you. Choose *More info*, then *Run anyway*, or build it yourself.

| Keys | |
|---|---|
| Alt+Space | Launcher |
| Ctrl+Alt+Shift+G | Gesso's own window, to switch UIs or quit. Works even when a UI is broken |

## Getting your taskbar back

Quit Gesso and the Windows taskbar returns. It also returns if Gesso crashes, because a small second process waits for that. If you're ever stuck, press Win+R and run:

```
"%LOCALAPPDATA%\Gesso\gesso.exe" --restore
```

Gesso doesn't patch Windows, inject into other programs or replace system files.

## Make a UI

Copy [`templates/plain`](templates/plain). It's three HTML files with nothing to build. Then:

```sh
cargo run -p gesso-cli -- play path/to/your-ui
```

That opens your UI in a browser on a pretend Windows desktop, so it works on a Mac or Linux PC too. The folder has an `AGENTS.md` that tells Claude Code or Codex everything they need, so "make this look like a 90s hi-fi" is a fine way to start.

- [Making a UI](docs/MAKING-A-UI.md)
- [The API](docs/API.md)
- [Sharing it on the Community tab](community/README.md)

## Build Gesso

You need Rust, Node 22 or newer and, on Windows, the Visual Studio C++ build tools.

```sh
npm install
npm run build                      # the bundled UIs
cargo run -p gesso                 # the app
npx tauri build                    # the installer, run in apps/host
```

On Mac or Linux the app runs with a pretend Windows behind it. [docs/PLAN.md](docs/PLAN.md) explains how the pieces fit.

MIT licensed. The bundled font, Instrument Sans, is under the SIL Open Font License.
