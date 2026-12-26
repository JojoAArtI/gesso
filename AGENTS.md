# Working on Gesso

`docs/PLAN.md` explains the design. To make a UI rather than change Gesso itself, read `templates/plain/AGENTS.md` instead.

## Commands

```sh
cargo test                                        # API and core
cargo clippy --all-targets
npm run check && npm run build                    # the bundled UIs
cargo build -p gesso-cli && npm run test:ui       # browser tests, needs Playwright
cargo run -p gesso-api                            # after any API change
cargo clippy -p gesso-win --target x86_64-pc-windows-gnu    # check Windows code from Linux or Mac
```

`apps/host` isn't in the default build because it needs a system webview (`libwebkit2gtk-4.1-dev` on Linux). Build it with `-p gesso`, after `npm run build`.

## Rules

- `gesso-api` is the source of truth. Never edit `gesso.d.ts` or `API.md`. In API version 1, only add.
- Windows code goes in `gesso-win` and nowhere else. Logic goes in `gesso-core`, with a test.
- Every new call needs a permission, or a good reason for `Nothing`.
- Treat anything from a UI, a manifest or a package as hostile.
- Anything that hides or changes something in Windows must be undone on quit, crash and uninstall.
- Never call the shell or audio from an arbitrary thread. Use `Sta`.
- Say plainly what was and wasn't tested on real Windows.
