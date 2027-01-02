# Native frame scripts

The native frames (the macOS and Android spikes now, the Android app from phase 1, iOS later) draw the page's chrome
with native controls. These three scripts are how they read the page and act on it. The page itself doesn't change:
the scripts read its DOM and press its own hidden controls. Design: `docs/superpowers/specs/2026-12-07-android-native-frame-design.md`.

## Load order

1. **The frame's adapter**, written by each frame:
   - `window.__nativePost(name, value)` (required): page → native. `value` is a string or an object; the adapter
     picks the wire format.
   - `window.__nativePick(options, open)` (optional): the page's file and folder pickers (`desktop.dialog.open`).
     `options` carries the page's own word for the panel's button as `ok`, and `open` is the page's original
     `dialog.open`. It answers what `dialog.open` answers. Without it, the pickers stay the page's own.
   - `window.__frameConfig = { mirror: [...] }` (optional): the dialog ids drawn natively. Defaults to the 14 in
     `overlays.js`.
   - `window.__frameConfig.work = true` (optional): the frame draws `work` nodes, the progress of work under way
     (`text`, `hint`, `src` the page being read, `num` 0 to 1). Without it they come as `text` nodes.
   - `window.__frameConfig.toggleAct = true` (optional): the frame draws a `toggle` with a button of its own (`alt`,
     `altLabel`): find and cover's review rows. Without it the button comes as a node after the toggle.
2. `core.js`: page state, scrolling, page errors.
3. `panel.js`: the open side panel / bottom sheet.
4. `overlays.js`: menus, dialogs, toasts, the signature pad, the page sorter's drop, the pickers.

Each file runs once per document; a second injection returns at once. They can be injected at document start or end.

## Page → native

| Post | Value |
|---|---|
| `state` | JSON of the snapshot in `core.js`: title, modes, 완료, undo/redo, zoom, the phone layout's sheet (`compact`, `sideOpen`, `sideTitle`), the selection bar and the Library bar as buttons (`selBar`, `bottom`: `{id, ref, key, label, disabled, danger, on}`), the status line, sign here mode (`kiosk`), a dialog of the page's own being open (`modal`), `dark`. It carries every key any frame reads; the contract test lists them and reads the macOS `PageState` from its source |
| `scroll` | `{y, dy}` from `.stage` / `.home-main` |
| `log` | page errors and rejections |
| `panel` | `{side, open, mode, title, nodes}`. `mode` is the sheet's own mode (`lib` = resting), not the editor mode. An `asset` node's `alt` is its remove button, labelled `altLabel` (the page's own word) |
| `menu` | `{ref, label, items, x, y}` when the page opens a menu |
| `dialog` | `{id, title, body, foot}` for the top mirrored dialog, or `"null"` |
| `toast` | `[{id, text, err, progress, actions: [{ref, label}]}]`. `progress` (0 to 1) only on a toast for work under way |
| `fileinput` | the `accept` of a file input about to open |

## Native → page

`__shellAct(ref, op, value)` (op: click, begin, input, commit, check, open), `__shellMenu(menuRef, itemRef | null)`,
`__shellToast(ref, hold)`, `__shellPad(ref, phase, x, y, kind, pts)`, `__shellPageDrop(fromRef, toRef, before)`, and
`__shellKit` (the node reader, for a frame's own mirrors). Refs are `data-nref` values the scripts put on the page's
elements. `__shellPad`'s `kind` (`touch`, `pen`) and `pts` (`[[x, y, ms], …]` in place of x and y, with phase `down`,
`move` or `up`) are optional; phase `drop` takes back the stroke under way (a palm).

A frame may define `window.__nativeSnap()`: the page calls it as a dragged item lines up with a guide (haptics). Menu
items can run the page's commands by name with `__pdfe.runCommand(name)`, under the page's own guards.

## What stays with each frame

The bridge itself, the CSS that hides the web chrome of the layout it hosts, and `--native-top` / `--native-bar` /
`--native-bottom`.

## Changing the page

The scripts depend on the page's markup for sheets, menus, dialogs and toasts. Before changing any of those, run
the contract test, which checks the scripts in the desktop, compact and Android layouts:

```bash
cd desktop && npm run test:native-frame
```
