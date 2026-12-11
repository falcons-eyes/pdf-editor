# Android native frame, phase 2b (the sheet, the selection bar and the floating controls) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In debug builds, the frame draws the page's bottom sheet natively (the editor's mode panels and the Library's
서명·도장 sheet). It also draws the selected item's quick actions and the floating undo/redo, zoom and page number.
The page keeps its menus, dialogs and toasts until 2c.

**Architecture:** `panel.js` already posts the open sheet as nodes (`panel`), and `core.js` posts the undo/redo,
zoom, page number and selection bar in `state`. `Frame` keeps the latest panel and turns native input into
`__shellAct` calls on the page's hidden controls. `FrameScreen` puts the WebView in a `BottomSheetScaffold` whose sheet
follows the page's `SHEET.side`, with the floating controls lifted above the sheet. `android-frame.js` keeps the
page's own sheet laid out off screen (so `panel.js` can still read it and its controls still work), hides the page's
floating controls, and reports when a web dialog or menu is open. While one is, the native sheet and floating
controls step aside, because they are drawn over the WebView and would cover it.

**Tech Stack:** Kotlin, Jetpack Compose with Material 3 (BOM `2026.03.00`), Capacitor 8.6.2, JUnit 4 with `org.json`,
Playwright (the contract test), `adb`/uiautomator/CDP (the emulator test and the phone check).

**Spec:** `docs/superpowers/specs/2026-12-07-android-native-frame-design.md` (Design 2, 6, 7 and the phase 2 row). Phase 2
sub-plans:
- 2a (done, PR #3): the chrome and the system bars.
- 2b, this plan: the sheet, the selection bar and the floating undo/redo, zoom and page number.
- 2c: menus, dialog sheets and snackbars (`overlays.js`).
- 2d: the signature pad and the page sorter (both live in dialogs, `#dlg-draw` and `#dlg-pages`, so the sheet never
  holds a `pad` or `pages` node).

## Global Constraints

- Branch `claude/android-native-frame-phase2b`, cut from `claude/android-native-frame-phase2a` (PR #3). The PR stacks on
  PR #3.
- `BuildConfig.NATIVE_FRAME` stays as phase 1 set it: on in debug unless `-PsealworksFrame=false`, always off in
  release. With it off, the app is today's app.
- `web/pdf-editor.html` doesn't change. `web/native-frame/panel.js` changes by one additive key only (Task 2:
  `altLabel` on `asset` nodes); `core.js` and `overlays.js` don't change. The contract test runs the shared scripts in
  all three layouts and must stay green.
- Everything native presses goes to the page's own controls: `Frame.press` (allowlisted ids) or `Frame.act`
  (`__shellAct` with a `data-nref` ref). The page's logic, undo and validation still run.
- Labels come from the page (Design 7): the panel's nodes, the state's labels, `closeLabel` for the sheet's close
  button. The spike's hard-coded "닫기", "문서에 놓기" and "보관함에서 빼기" don't come over.
- Window sizes (Design 6): the sheet rests at 40% of the space above the bottom bar, between 240 and 360dp, and at
  half (at most 260dp) when that space is under 480dp tall. It opens up to 88% of the space. Under 360dp wide the
  selection bar is icon-only (40dp buttons) and the page number hides.
- Icons are vector drawables in `res/drawable` (the page's own glyph where it has one, else a Material Symbols
  outline), as 2a did. No `material-icons-extended`, no new dependency. Sheet buttons show their label only; the
  spike's label-to-icon guessing (`actionIcon`) doesn't come over.
- Tests drive only `com.falconoon.sealworks.dev`. The phone check never uninstalls or clears anything and restores
  every setting it changes. The emulator test may change its own AVD's density, night mode and rotation, and
  restores them.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **A web dialog opened from the native sheet.** 직접 서명 in the sign panel opens `#dlg-draw`, a web dialog inside the
   WebView, under the native sheet. Expect the native sheet and floating controls to step aside while it is open, and
   the page's sheet to still be open (and the native one back) after it closes. (Task 1 unit test, Task 3 test "a web
   dialog from the sheet")
2. **A web menu anchored in the hidden sheet.** The page places a menu next to its anchor, clamped to the window. An
   anchor in the off-screen sheet puts the menu at the window's edge, under the native sheet. Expect the native sheet
   to step aside while a page menu is open, so the menu can be seen and used. (Task 2 contract test "layer posts",
   Task 3 test)
3. **Typing into a sheet field.** A native field commits to the hidden web input. Expect the page's value to equal
   what was typed after the keyboard's done key, and the field to stay above the keyboard. (Task 3 test "a field in
   the sheet")
4. **The sheet and the page disagree.** The page can close its sheet itself (Back, a mode switch, going to the
   Library), and the user can drag the native one away. Expect `SHEET.side` and the native sheet to agree after each,
   with no loop where hiding one closes or reopens the other. (Task 3 tests "closing from either side")
5. **The page's content under the sheet.** The resting sheet covers the lower 40% of the page. Expect the document's
   last page to scroll fully above the sheet, and page toasts to show above it. (Task 2 contract test "pads by the
   native sheet")

---

### Task 1: The panel, the floating controls' state and the sheet's actions in `Frame`

**Files:**
- Create: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/FramePanel.kt`
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/FrameState.kt`
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/Frame.kt`
- Test: `mobile/android/app/src/test/java/com/falconoon/sealworks/frame/FrameTest.kt`

**Interfaces:**
- Consumes: 2a's `Frame(run, log, now)`, `receive`, `press`, `PRESSABLE`, `NO_DIALOG`, `barsAway`, `setInsets`, and the
  `frame: ready` replay.
- Produces:
  - `FrameState` gains `undoLabel`, `redoLabel`, `canUndo`, `canRedo`, `zoom`, `zoomIn`, `zoomOut`, `pill`,
    `sideTitle`, `closeLabel` (defaults `""`/`false`) and `selBar: List<FrameState.Button>`, with
    `data class Button(val id: String, val label: String, val disabled: Boolean, val danger: Boolean)`. Entries without
    an `id` are dropped.
  - `FramePanel.kt`: `data class PanelNode` and `data class FramePanel(side: String = "ed-side", open: Boolean = false,
    mode: String = "lib", title: String = "", nodes: List<PanelNode> = emptyList())` with
    `FramePanel.parse(json): FramePanel?`. `PanelNode` is the spike's `Model.kt` `PanelNode` plus `altLabel: String?`.
    Unknown keys are ignored and missing ones are null.
  - `Frame.panel: FramePanel` (read-only outside), set by `receive("panel", json)`. A panel that becomes open clears
    `barsAway`, the same way 2a's `sideOpen` does. This also brings the top bar back for the Library's sheet, which
    2a's `sideOpen` (read from `#ed-side`) missed.
  - `Frame.webLayer: Boolean` (read-only outside), set by `receive("layer", """{"dialog":b,"menu":b}""")` to
    `dialog || menu`. A malformed value changes nothing. Each change calls `onChange`.
  - `Frame.act(ref: String, op: String, value: Any? = null): Boolean` runs
    `$NO_DIALOG window.__shellAct?.(<ref>, <op>, <value>); void 0` only when `ref` matches `^[0-9]+$` and `op` is in
    `Frame.ACTS = setOf("click", "begin", "input", "commit", "check", "open")`. `value` is `null`, a `Boolean`, a
    `Number` or a `String` (quoted with `JSONObject.quote`). Anything else returns false and runs nothing.
  - `Frame.closeSheet(): Boolean` runs `window.__pdfe?.closeSheet(); void 0` while `panel.open`, else returns false.
  - `Frame.setSheetInset(dp: Int)` sets `--native-sheet` to `<dp>px` on the root style, once per change, and again
    after `frame: ready`.
  - `PRESSABLE` gains `btn-undo`, `btn-redo`, `btn-zoom-in`, `btn-zoom-out`, `btn-fit-w`, `sb-adjust`, `sb-dup`,
    `sb-move`, `sb-gan` and `sb-del`.

- [ ] **Step 1: Write the failing tests** in `FrameTest.kt`:
  - `parsesTheFloatingKeys`: a state with all eleven new keys parses to those values. `selBar` with two buttons and
    one entry without an `id` gives two `Button`s. A state without them keeps the defaults.
  - `parsesAPanel`: a panel JSON with `side` `home-side`, `open` true, `title`, and nodes `head`, `seg` (two `button`
    items) and `assets` (one `asset` with `alt` and `altLabel`) parses to those values, nested items included.
    `FramePanel.parse("[]")` and `parse("nope")` are null.
  - `anOpenPanelBringsTheBarsBack`: tuck the bars away with a scroll. A `panel` with `open` true clears `barsAway` and
    calls `onChange`. A `panel` with `open` false leaves a later tuck alone.
  - `webLayerFollowsTheLayerPost`: `{"dialog":true,"menu":false}` sets `webLayer`, `{"dialog":false,"menu":true}`
    keeps it, `{"dialog":false,"menu":false}` clears it, and `"x"` changes nothing. `onChange` is called on the two
    changes only.
  - `actRunsOnlyRefsAndKnownOps`: `act("12", "click")` returns true and runs a script ending in
    `window.__shellAct?.("12", "click", null); void 0`. `act("7", "commit", "a\"b")` quotes the value.
    `act("7", "check", true)` passes `true`. `act("1;alert(1)", "click")`, `act("7", "eval")` and
    `act("7", "input", listOf(1))` return false and run nothing.
  - `closeSheetOnlyWhileOpen`: false and nothing run with no panel open; after an open panel it runs
    `window.__pdfe?.closeSheet(); void 0`.
  - `sheetInsetIsSentOnceAndAgainAfterReady`: `setSheetInset(300)` runs one script containing `--native-sheet` and
    `'300px'`. Repeating it runs nothing. After `receive("frame", "ready")` the last value is sent again.
  - `pressAllowsTheFloatingControls`: every new `PRESSABLE` id runs its click. `press("sb-other")` returns false.
- [ ] **Step 2: Run them and see them fail**
  Run: `cd mobile/android && ./gradlew testDebugUnitTest --no-watch-fs`
  Expected: compile errors for `FramePanel`, `act`, `closeSheet`, `setSheetInset`, `webLayer`, `panel` and the new
  `FrameState` fields.
- [ ] **Step 3: Implement it** as the Interfaces block says. Port `PanelNode` and its JSON helpers from
  `spikes/android-native-shell/.../Model.kt` (not `MenuMirror`, `ToastMirror` or `DialogMirror`, which 2c brings).
- [ ] **Step 4: Run the tests and see them pass**
  Run: `cd mobile/android && ./gradlew testDebugUnitTest testReleaseUnitTest --no-watch-fs`
  Expected: every test passes in both variants (2a's 23 and the new ones).
- [ ] **Step 5: Commit**
  ```bash
  git add mobile/android/app/src/main/java/com/falconoon/sealworks/frame mobile/android/app/src/test
  git commit -m "feat(android): the panel, the floating controls' state and the sheet's actions in Frame"
  ```

### Task 2: The page's sheet and floating controls step aside under native-chrome

**Files:**
- Modify: `mobile/src/android-frame.js` (the CSS and a layer observer)
- Modify: `web/native-frame/panel.js` (`altLabel` on `asset` nodes), `web/native-frame/README.md` (the `panel` row)
- Test: `desktop/test/workflows-native-frame.mjs` (`runAndroidAdapter`, and the per-layout panel check)

**Interfaces:**
- Consumes: Task 1's `layer` post name and `--native-sheet`.
- Produces:
  - Adapter CSS, every rule under `html.native-shell.native-chrome`:
    - `.side, .side.open`: laid out off screen, still rendered and still clickable from script (the spike's rule:
      `left: -12000px; right: auto; width: min(100vw, 480px); transform: none; visibility: visible; transition: none;
      pointer-events: none`). `panel.js` reads visible nodes by their client rects, so `display: none` or
      `visibility: hidden` would empty the mirror.
    - `#sel-bar, #fab-hist, #page-pill`: `visibility: hidden; pointer-events: none`.
    - `.pages`: `padding-bottom: calc(96px + var(--native-sheet, 0px))`, room for the floating controls and the sheet.
    - `.toasts`: `bottom: calc(16px + max(var(--native-bottom, 0px), var(--native-sheet, 0px)))`, replacing 2a's rule.
  - The adapter posts `layer` as `{"dialog": boolean, "menu": boolean}` whenever either changes: `dialog` is
    `!!document.querySelector("dialog[open]")` and `menu` is `!!document.querySelector("body > .menu")`. It observes
    `document.body` (`childList`, plus `attributes` with `attributeFilter: ["open"]`, `subtree: true`) and posts the
    first value once at start.
  - `panel.js`: each `asset` node gains `altLabel`, the remove button's `title` (the page's `t("lib.remove")`), or null
    when the tile has no remove button (samples).

- [ ] **Step 1: Write the failing checks.** In `runAndroidAdapter`, with `native-chrome` added and the editor open on
  six.pdf:
  - `android adapter: under native-chrome the open sheet is off screen but still mirrored`: after
    `__pdfe.openSheet()`, `#ed-side`'s rect has `right <= 0`, and the latest `panel` post has `open` true and at least
    one node.
  - `android adapter: under native-chrome the page's floating controls are hidden`: `#sel-bar`, `#fab-hist` and
    `#page-pill` have computed `visibility` `hidden`.
  - `android adapter: pads by the native sheet`: with `--native-sheet: 300px` and `--native-bottom: 0px` set on the
    root, `.pages`' computed `padding-bottom` is `396px` and `.toasts`' `bottom` is `316px`.
  - `android adapter: layer posts`: the first `layer` post is `{dialog:false, menu:false}`. `#dlg-about.showModal()`
    posts `dialog: true`, and closing it posts `dialog: false`. `#btn-more.click()` at home posts `menu: true`, and
    Escape posts `menu: false`.
  - `android adapter: without native-chrome the sheet opens on screen`: with `native-chrome` removed, an open
    `#ed-side` has `left >= 0`.
  In the per-layout section, after the cover panel check: `asset nodes carry the remove button's label` opens the
  Library's sheet (`__pdfe.openSheet("home")` in the phone layouts; the desktop layout reads `#home-side` as it is).
  Every `asset` node in the latest `panel` post that isn't a sample has `altLabel` equal to `__pdfe.t("lib.remove")`.
- [ ] **Step 2: Run them and see them fail**
  Run: `cd desktop && node test/workflows-native-frame.mjs`
  Expected: the five adapter checks and the `altLabel` checks fail. Everything else passes (2a's 81).
- [ ] **Step 3: Write the CSS, the layer observer and `altLabel`** as the Interfaces block says. Add `altLabel` to the
  `panel` row of `web/native-frame/README.md`.
- [ ] **Step 4: Run the contract test and the www check**
  Run: `cd desktop && node test/workflows-native-frame.mjs && cd ../mobile && npm run sync && npm run test:frame-www`
  Expected: every check passes, and `frame-www` passes. Revert `mobile/android/capacitor.settings.gradle` after
  `npm run sync` and never commit it.
- [ ] **Step 5: Commit**
  ```bash
  git add mobile/src/android-frame.js web/native-frame/panel.js web/native-frame/README.md desktop/test/workflows-native-frame.mjs
  git commit -m "feat(android): the page's sheet and floating controls step aside while the native frame draws them"
  ```

### Task 3: The native sheet

**Files:**
- Create: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/Panel.kt` (`PanelNodes`, `NodeView`, the
  fields, sliders, toggles, swatches, asset tiles and thumbnails, ported from the spike's `Panel.kt`)
- Create: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/Sheet.kt` (`FrameSheet`: the title row and
  the scrolling nodes)
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/FrameScreen.kt`
- Create: `mobile/android/app/src/main/res/drawable/ic_{close,expand_more,expand_less,folder}.xml`
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/MainActivity.kt` (hand `Frame.panel` and
  `webLayer` to `FrameScreen`, as it hands `state` and `barsAway`)
- Modify: `mobile/test/android.mjs` (`checkFrame`)

**Interfaces:**
- Consumes: Task 1's `FramePanel`, `PanelNode`, `Frame.act`, `closeSheet`, `setSheetInset`, `webLayer`. Task 2's CSS
  and `altLabel`.
- Produces:
  - `FrameScreen(state, barsAway, panel: FramePanel, webLayer: Boolean, webView, frame)`. `MainActivity`'s
    `f.onChange` copies `f.panel` and `f.webLayer` into compose state next to `state` and `barsAway`. The box that
    held the WebView becomes a `BottomSheetScaffold` with the WebView, the top bar and (Task 4) the floating controls as its
    content. Its sheet is `FrameSheet` (`testTag("frame-sheet")`):
    - It follows the page. Hidden when `!panel.open`, `!state.chromeShown` or `webLayer`. Resting (partial expand)
      for the editor's mode panel (`side == "ed-side" && mode == "lib"`). Expanded for the inspector (`mode ==
      "insp"`) and the Library's sheet.
    - Dragging it to hidden calls `frame.closeSheet()`, but only for a drag. Hiding it because of the page or a web
      layer must not close the page's sheet. Track the cause with a flag set before a programmatic `hide()`.
    - Its peek height and maximum follow the Global Constraints. Content scrolls inside it.
    - Its title row shows `panel.title` (a first `head` node with the same title, compared without spaces, gives its
      `hint` to the title row and is not drawn again). The close button carries `state.closeLabel` and calls
      `frame.closeSheet()`.
  - `--native-sheet`: the visible sheet's height above the bottom bar in dp, 0 while hidden, through
    `frame.setSheetInset`.
  - `Panel.kt` draws every node type the spike's `NodeView` does except `pad`, `pages` and `keys`, which draw
    nothing. Each control acts through `frame.act(node.ref, …)` with the spike's op: `click` for buttons, links, radios
    and asset tiles; `check` for toggles; `input` while a slider drags and `commit` when it ends; `commit` from a text
    field on the IME action or on focus loss; `open` for a group. Differences from the spike:
    - `ActionButton` has no icon.
    - `AssetTile` has no dropdown. A tap on the tile acts on `ref`. A trailing icon button (the page's x glyph,
      `contentDescription = altLabel`) acts on `alt`. It shows only when `alt` and `altLabel` are both set.
    - Table row buttons are `TextButton`s with their own label.
    - As in the spike, a `buttons` node of two or three short labels (or `key == "inline"`) is one row, two to a row
      under 360dp wide (Design 6's two-up rows). Longer ones stack full width.

- [ ] **Step 1: Write the failing checks** in `checkFrame` (`test/android.mjs`). Replace 2a's "the sheet rests on the
  native bar" check with these:
  - `frame: the native sheet rests on the mode bar and the page's sheet is off screen`: tap the cover mode. A
    `frame-sheet` node shows a node whose text is the page's `#ed-sheet-title`. Its bottom is at the `frame-modebar`'s
    top (±2px). `#ed-side`'s rect has `right <= 0`, and `SHEET.side` is `#ed-side`.
  - `frame: a choice in the sheet reaches the page`: from `__shellKit.walk(document.querySelector("#ed-side
    .side-body"))`, take the first `seg` item that isn't `on`. Tap the uiautomator node with its label inside
    `frame-sheet`. Its web button's `aria-pressed` becomes `true`.
  - `frame: a field in the sheet`: walk the panels of the four modes and the Library's sheet for the first `input`
    node, with its mode or sheet open. Tap it natively, type `abc` with `input text`, and press the IME's done key
    (`input keyevent 66`). The web input's `value` ends in `abc`, and the native field's bottom is at or above the
    IME's top. Then press Back to close the keyboard and restore the field's old value through CDP
    (`__shellAct(ref, "commit", old)`).
  - `frame: closing from either side`: drag the native sheet down from its title row to the screen's bottom
    (`input swipe`). `SHEET.side` becomes null. Open it again with the cover mode, then run `__pdfe.closeSheet()` over
    CDP. No `frame-sheet` node remains, and after a second, `SHEET.side` is still null (nothing reopened it).
  - `frame: a web dialog from the sheet`: in the sign mode's sheet, tap the node labelled with the text of
    `#ed-side [data-add=draw]` (the page's 직접 서명, which opens `#dlg-draw`). `#dlg-draw` is open, no
    `frame-sheet` node shows, and `SHEET.side` is still set. Back closes the dialog, and `frame-sheet` shows again.
  - `frame: under 360dp → two-up button rows`: `wm density 520`, cover mode's sheet open. No row of `frame-sheet`
    holds more than two buttons side by side (uiautomator bounds sharing a top). Then `wm density reset`, also in a
    `finally`.
  - `frame: the Library's sheet`: at home, tap the Library bar's `libLabel`. `frame-sheet` shows the `#home-side`
    title, and the top bar's title node shows even after a tuck-away scroll was posted just before.
- [ ] **Step 2: Build and run them, and see them fail**
  Run: `cd mobile/android && ./gradlew assembleDebug --no-watch-fs && cd .. && node test/android.mjs --serial emulator-5584`
  (boot the AVD first, as 2a did:
  `emulator -avd Pixel_7 -no-window -no-audio -no-boot-anim -read-only -no-snapshot-save -port 5584`)
  Expected: the new checks fail (there is no native sheet), and everything before `checkFrame` passes.
- [ ] **Step 3: Build the sheet** as the Interfaces block says, porting `ShellScreen.kt`'s `BottomSheetScaffold` setup
  and `Panel.kt`. The spike's `Shell` calls map to `Frame.act` / `closeSheet`. Leave out the floating controls (Task
  4), menus, toasts and dialogs (2c), the pad and the page grid (2d).
- [ ] **Step 4: Run the emulator test and fix what the native sheet broke**
  Run: `cd mobile/android && ./gradlew assembleDebug --no-watch-fs && cd .. && node test/android.mjs --serial emulator-5584`
  Expected: every check passes. A check earlier in the file that taps a web control inside the sheet by coordinates
  switches to the native node (uiautomator by label) or to a CDP `click()`, and each switch gets a ledger ruling.
- [ ] **Step 5: Commit**
  ```bash
  git add mobile/android/app/src/main mobile/test/android.mjs
  git commit -m "feat(android): the page's bottom sheet drawn natively (debug only)"
  ```

### Task 4: The selection bar and the floating undo/redo, zoom and page number

**Files:**
- Create: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/Floating.kt` (`SelBar`, `FloatingControls`)
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/FrameScreen.kt`
- Create: `mobile/android/app/src/main/res/drawable/ic_{undo,redo,zoom_in,zoom_out,sb_adjust,sb_dup,sb_move,sb_gan,sb_del}.xml`
- Modify: `mobile/test/android.mjs` (`checkFrame`), `mobile/test/frame-insets.mjs`, `mobile/README.md`

**Interfaces:**
- Consumes: Task 1's `FrameState` floating keys, `selBar`, `PRESSABLE`, `webLayer`. Task 3's sheet offset.
- Produces, in the editor, over the WebView and above the sheet (lifted by the sheet's visible height, at most 60% of
  the area, plus 12dp), in a column centred at the bottom (`testTag("frame-floating")`):
  - `SelBar` (`testTag("frame-selbar")`) while `state.selBar` isn't empty: one button per entry, pressing `b.id`.
    Danger entries use the error colour. Under 360dp wide every entry is a 40dp icon button with `label` as its
    content description. With four or more entries, all but `sb-adjust` and `sb-gan` are icon-only. Otherwise each is
    an icon and its label.
  - The floating row, while the bars show (`!barsAway`) and more than 220dp of the area is left above the sheet:
    - Undo and redo `SmallFloatingActionButton`s at the start, while `canUndo || canRedo`. Each is dimmed and does
      nothing while its own flag is false, carries `undoLabel` / `redoLabel`, and presses `btn-undo` / `btn-redo`.
    - The page number in the centre, while `pill` isn't empty, the selection bar is empty and the window is 360dp or
      wider.
    - Zoom at the end: `zoomOut` (presses `btn-zoom-out`), the `zoom` text (presses `btn-fit-w`) and `zoomIn` (presses
      `btn-zoom-in`).
  - Nothing floats while `webLayer` is set.

- [ ] **Step 1: Write the failing checks** in `checkFrame`:
  - `frame: the page's floating controls are native`: with an item placed (`__pdfe.placeAsset` with the first saved
    asset, as the contract test does), the sheet closed and the editor scrolled to the top, `frame-selbar` holds one
    node per visible `#sel-bar .btn`, labelled the same in order. `frame-floating` holds nodes whose content-desc is
    `undoLabel`, `zoomIn` and `zoomOut`.
  - `frame: the selection bar acts on the page`: tapping the `sb-dup` entry's node raises
    `__pdfe.S.overlays.length` by one. Tapping `sb-del` lowers it again.
  - `frame: undo, redo and zoom`: tap undo, and `__pdfe.S.history.length` drops by one. Tap redo, and it is
    back. Tap zoom in, and `#zoom-val` changes. Tap the zoom text, and the page fits the width (`#zoom-val`
    equals what `#btn-fit-w.click()` gives over CDP).
  - `frame: the floating controls sit above the sheet`: open the cover mode's sheet. The undo button's bottom is at or
    above `frame-sheet`'s top.
  - `frame: under 360dp → the selection bar is icons`: `wm density 520`. `frame-selbar`'s nodes carry their labels as
    content-desc and no node shows a label as text. Then `wm density reset`, also in a `finally`.
  - `frame: nothing floats over a web dialog`: `#dlg-about.showModal()` over CDP. Neither `frame-floating` nor
    `frame-selbar` shows. Back closes the dialog.
- [ ] **Step 2: Build and run them, and see them fail**
  Run: `cd mobile/android && ./gradlew assembleDebug --no-watch-fs && cd .. && node test/android.mjs --serial emulator-5584`
  Expected: the new checks fail, and Task 3's pass.
- [ ] **Step 3: Build the floating controls** as the Interfaces block says, ported from `ShellScreen.kt`'s `SelBar`
  and its floating column. Icons map by id (`sb-*` to `ic_sb_*`).
- [ ] **Step 4: Run the emulator test**
  Run: `cd mobile/android && ./gradlew assembleDebug --no-watch-fs && cd .. && node test/android.mjs --serial emulator-5584`
  Expected: every check passes.
- [ ] **Step 5: The phone check on the Flip4**
  In `test/frame-insets.mjs`, add, in the editor and again after turning to landscape and back: with the cover mode's
  sheet open, `frame-sheet`'s bottom is at the mode bar's top (or the screen's bottom with the rail), and the undo
  button (when shown) sits at or above the sheet's top.
  Run: `node test/frame-insets.mjs --serial <flip4> --install`
  Expected: all checks pass, and the phone's rotation settings read the same as before the run.
- [ ] **Step 6: Frame off**
  Run: `cd mobile/android && ./gradlew assembleDebug -PsealworksFrame=false --no-watch-fs && cd .. && node test/android.mjs --no-frame --serial emulator-5584`
  Expected: every check passes as in 2a (48/48). Rebuild without the flag afterwards.
- [ ] **Step 7: README and commit**
  In `mobile/README.md`'s "Native frame" section, the file table gains `FramePanel.kt`, `Panel.kt`, `Sheet.kt` and
  `Floating.kt`. The phase sentence becomes "Phase 2b: the sheet, the selection bar and the floating undo/redo, zoom
  and page number are native too; menus, dialogs and toasts stay the page's own until 2c, and the page's sheet stays
  laid out off screen so the mirror can read it."
  ```bash
  git add mobile/android/app/src/main mobile/test/android.mjs mobile/test/frame-insets.mjs mobile/README.md
  git commit -m "feat(android): the selection bar and the floating undo/redo, zoom and page number drawn natively (debug only)"
  ```
