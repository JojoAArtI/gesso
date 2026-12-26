# Making a UI

A UI is a folder with a `gesso.json` and some web pages. Use any framework, or none.

## Start

```sh
cp -r templates/plain ../my-ui
cargo run -p gesso-cli -- play ../my-ui
```

Open the address it prints. You get your UI on a pretend desktop, with the same permissions and security rules as the real app. Edit, reload, repeat.

To try it on a real Windows PC, open Gesso's window, choose **Open UI folder**, and put your folder there. The folder's name must match the `id` in `gesso.json`.

## gesso.json

```json
{
  "id": "my-ui",
  "name": "My UI",
  "version": "1.0.0",
  "api": 1,
  "author": "You",
  "description": "One line about it.",
  "surfaces": {
    "bar": { "entry": "bar.html", "height": 48, "anchor": "bottom" },
    "launcher": { "entry": "launcher.html", "width": 600, "height": 440, "anchor": "center" },
    "widgets": { "entry": "widgets.html", "width": 300, "height": 500, "anchor": "top-right", "margin": 24 }
  },
  "permissions": ["windows:read", "windows:control"],
  "network": []
}
```

Only `bar` is required. Sizes are in CSS pixels. Your editor will help if you add the `$schema` line from the template.

## Surfaces

**bar** spans the top or bottom edge, and maximized windows stop at it. It never gets keyboard focus, so text boxes don't work there. For a menu, call `gesso.surface.resize({ height })`: the bar's window grows away from its edge, and nothing else moves. Shrink it when the menu closes.

**launcher** opens on Alt+Space or `gesso.surface.toggle({ name: "launcher" })`, and closes when it loses focus. The page stays loaded while closed, so reset it when `surface.changed` says it opened.

**widgets** sits on the desktop. It can take clicks and typing.

Pages are see-through. Put your background and rounded corners on an element inside `<body>`, not on `<body>` itself.

## Talking to Windows

There's a global `gesso`. Get the state, then listen for changes. Each event has the full new state.

```js
gesso.on("taskbar.changed", draw);
draw(await gesso.taskbar.items());
```

Everything is in [API.md](API.md). For TypeScript, copy [`gesso.d.ts`](../packages/sdk/gesso.d.ts) into your project.

## Good to know

- **Ask for little.** People see your permission list before they use your UI.
- **Online access** needs each address in `network`, such as `"https://api.open-meteo.com"`. Bundle fonts and scripts: CDNs are blocked.
- **Dark mode** is `(await gesso.system.info()).dark`, with `info.changed` when it changes.
- **Saving things:** use `gesso.settings.set({ key, value })`. All your surfaces share it, up to 256 KB.
- **A bar that makes no calls** within 12 seconds counts as broken, and Gesso goes back to its default UI.
- **Be light.** This runs all day. Prefer events to timers, and avoid animations that never stop.

## With a framework

Build to a folder with relative paths (`base: "./"` in Vite) and put `gesso.json` in it. `uis/chalk` is a working example with Preact and Vite.

## Share it

See [community/README.md](../community/README.md).
