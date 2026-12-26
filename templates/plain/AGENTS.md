# This is a Gesso UI

Gesso replaces the look of the Windows desktop with web pages. This folder is one such look. The person you're helping wants to change how their taskbar, launcher and widgets look and behave.

## Files

- `gesso.json`: name, surfaces, permissions. Start by giving it a new `id`, `name` and `author`.
- `bar.html`, `launcher.html`, `widgets.html`: one page per surface
- `style.css`: shared
- `API.md`: every call, event and permission. **Read it before writing code, and don't guess at calls.**
- `gesso.d.ts`: exact types

There is no build step, and none is needed.

## Rules

1. The global `gesso` is already on every page. Don't import or define it.
2. Get the state once, then listen: `gesso.on("taskbar.changed", draw); draw(await gesso.taskbar.items())`. Events carry the full state, so redraw from it and never merge.
3. Window titles and app names come from other programs. Use `textContent`, never `innerHTML`.
4. `icon` is a ready image URL or null.
5. A call that needs a permission missing from `gesso.json` throws `permission_denied`. Add only the ones you use. People see the list.
6. Nothing loads from the internet unless its origin is in `network`. No CDNs or web fonts by link: put files in this folder.
7. The bar can't get keyboard focus. For menus in the bar, call `gesso.surface.resize({ height })`, and shrink it back afterwards.
8. Pages are transparent. Backgrounds and rounded corners go on an element inside `<body>`.
9. The launcher's page stays loaded while hidden. Reset it when `surface.changed` reports it visible.
10. Support light and dark, using `gesso.system.info()` and `info.changed`.
11. This runs all day. No endless animations. Poll `system.metrics` every 2 seconds at most.
12. The bar must make at least one `gesso` call soon after loading, or Gesso treats the UI as broken.

## See it

```sh
gesso-ui play .     # preview in a browser, on a pretend Windows
gesso-ui check .    # check gesso.json
```

`gesso-ui` comes with Gesso's releases. In the Gesso repo, use `cargo run -p gesso-cli -- play templates/plain`. The preview is at `http://127.0.0.1:4600/__gesso/play`, with each surface in an iframe named after it. Take a screenshot and look at it before you say you're done, in light and dark.
