# Android native frame, phase 2c (menus, dialog sheets and snackbars) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In debug builds, the frame draws the page's menus as Material menus, its dialogs as modal bottom sheets
and its toasts as snackbars. The signature pad (`#dlg-draw`) and the page sorter (`#dlg-pages`) stay web dialogs
until 2d.

**Architecture:** The Android adapter (`android-frame.js`) now loads the shared `overlays.js` after `panel.js`, with
a mirror list of every dialog except `dlg-draw` and `dlg-pages`. `overlays.js` hides the page's menus, toasts and
mirrored dialogs (they keep working) and posts them as `menu`, `dialog` and `toast`. `Frame` keeps the latest of
each as `FrameOverlays` and turns native input into the page's own calls: `__shellMenu` for a menu pick or dismissal,
`__shellAct` for dialog controls and toast actions, a `cancel` event for dismissing a dialog, and `__shellToast` to
hold a toast's timer. `FrameScreen` draws a menu where the page put it (or under the native 완료/⋮ that opened it), a
dialog as a `ModalBottomSheet` whose body and foot are the panel nodes 2b already draws, and the toasts as snackbars
above whatever floats.

**Tech Stack:** Kotlin, Jetpack Compose with Material 3 (BOM `2026.03.00`), Capacitor 8.6.2, JUnit 4 with `org.json`,
Playwright (the contract test), `adb`/uiautomator/CDP (the emulator test and the phone check).

**Spec:** `docs/superpowers/specs/2026-12-07-android-native-frame-design.md` (Design 2, 3, 7, 8 and the phase 2 row).
Phase 2 sub-plans:
- 2a (PR #3): the chrome and the system bars.
- 2b (PR #4): the sheet, the selection bar and the floating undo/redo, zoom and page number.
- 2c, this plan: menus, dialog sheets and snackbars.
- 2d: the signature pad and the page sorter (`#dlg-draw`, `#dlg-pages`: `pad` and `pages` nodes, `__shellPad`,
  `__shellPageDrop`).

## Global Constraints

- Branch `claude/android-native-frame-phase2c`, cut from `claude/android-native-frame-phase2b` (PR #4). The PR stacks
  on PR #4.
- `BuildConfig.NATIVE_FRAME` stays as phase 1 set it: on in debug unless `-PsealworksFrame=false`, always off in
  release. With it off, the app is today's app.
- `web/pdf-editor.html` and the shared scripts (`web/native-frame/core.js`, `panel.js`, `overlays.js`) don't change.
  The adapter configures `overlays.js` through `window.__frameConfig` only. The contract test runs the shared scripts in
  all three layouts and must stay green.
- The Android mirror list, exactly: `dlg-save`, `dlg-move`, `dlg-text`, `dlg-form`, `dlg-many`, `dlg-verify`,
  `dlg-sealer`, `dlg-hidden`, `dlg-about`, `dlg-licenses`, `dlg-find`, `dlg-kit` (the shared default less `dlg-draw`
  and `dlg-pages`). `dlg-files` isn't mirrored and stays the page's own.
- The adapter defines no `window.__nativePick`: the page's pickers keep going through `SealworksFiles` via the shim.
  `fileinput` posts are ignored.
- Everything native does goes through the page: a menu pick is `__shellMenu`, a dialog button, field or toast action
  is `Frame.act`, dismissing a dialog fires the page's own `cancel` (so a dialog that refuses to close, like 여러 개
  while it runs, stays open). The page decides when a menu, dialog or toast goes; native follows its posts.
- Labels come from the page (Design 7): menu items, dialog titles and buttons, toast text and actions. No label-to-icon
  guessing (the spike's `menuIcon` and toast icons don't come over). The only new drawable is `ic_check` (a checked
  menu item), a hand-written 24dp stroke path `M20,6 L9,17 L4,12` (stroke 2, round caps and joins), the page's stroke
  style. No new dependency, no download.
- Accessibility (Design 8): a mirrored dialog is `inert` while the frame is on, as the hidden sheet is since 2b. The
  page's hidden menus and toasts are `visibility: hidden` (`overlays.js`), which keeps them out of the tree already.
- The native sheet and floating controls step aside while any page dialog is open (mirrored or not), as in 2b. A page
  menu no longer makes them step aside: the menu is native now, drawn above them.
- Tests drive only `com.falconoon.sealworks.dev`. The emulator test runs only with `--serial emulator-5584`. The phone
  check (`frame-insets.mjs`) never uninstalls or clears anything and restores every setting it changes.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **A dialog that refuses to close.** 여러 개 (`dlg-many`) cancels its own `cancel` while it runs. Expect a swipe, a
   scrim tap or Back on the native sheet to ask the page, and the sheet to stay up while the page keeps the dialog open.
   It must never leave an invisible modal dialog behind a closed sheet. (Task 1 unit test, Task 4 test "a dialog that
   refuses to close stays up")
2. **A toast while a dialog sheet is up.** The page moves its toast box into the top-most dialog, so a save error shows
   over 저장. The modal sheet is a window of its own, above the activity. Expect the snackbar inside the dialog sheet,
   where it can be seen and its action tapped. (Task 4 test "a toast over a dialog sheet")
3. **A menu the page closes itself.** The page can drop a menu without a pick: the view changes, or Escape. Expect the
   native menu to close with it, never to stay up with refs that no longer exist. (Task 1 unit test, Task 3 test "a
   menu the page closes, closes")
4. **Dialogs stacked.** 정보 opens 라이선스 over itself. Expect the sheet to show the top one, Back to close only that
   one, and the one under it to come back. (Task 4 test "stacked dialogs")
5. **Typing in a dialog.** 저장's name field checks the save target on every keystroke (`input` →
   `checkSaveTargetSoon`). Expect each
   keystroke to reach the page's field, the keyboard's done key to press the dialog's primary button, and the field to
   stay above the keyboard. (Task 4 test "a dialog field")

---

### Task 1: Menus, dialogs and toasts in `Frame`

**Files:**
- Create: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/FrameOverlays.kt`
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/Frame.kt`
- Test: `mobile/android/app/src/test/java/com/falconoon/sealworks/frame/FrameTest.kt`

**Interfaces:**
- Consumes: `PanelNode.list(JSONArray?)`, `JSONArray?.objs()` (FramePanel.kt); `Frame.press`, `Frame.act` (2a/2b).
- Produces (FrameOverlays.kt):
  - `data class FrameMenu(ref: String, label: String, items: List<PanelNode>, x: Double, y: Double, anchor: String? = null)`
    with `companion fun parse(json: String): FrameMenu?` (null for non-objects or a missing `ref`). `anchor` is
    `"btn-done"` or `"btn-more"` when that native button opened it, else null (draw at x, y).
  - `data class FrameDialog(id: String, title: String, body: List<PanelNode>, foot: List<PanelNode>)` with
    `companion fun parse(json: String): FrameDialog?` (null for `"null"`, non-objects or an empty `id`).
  - `data class FrameToast(id: String, text: String, err: Boolean, actions: List<Action>)`, `data class Action(ref: String, label: String)`,
    `companion fun list(json: String): List<FrameToast>` (empty for anything that isn't an array).
  - `data class FrameOverlays(menu: FrameMenu? = null, dialog: FrameDialog? = null, toasts: List<FrameToast> = emptyList())`.
- Produces (Frame.kt):
  - `var overlays: FrameOverlays` (private set), changed only by posts and `pickMenu`.
  - `fun pickMenu(itemRef: String?): Boolean`: runs `window.__shellMenu?.(menuRef, itemRef|null)` for the open menu,
    clears `overlays.menu`, calls `onChange`. False (nothing run) with no menu open or a ref that isn't digits.
  - `fun cancelDialog(id: String): Boolean`: for the open dialog's id only, runs
    `(d=>{if(!d?.open)return;const e=new Event("cancel",{cancelable:true});d.dispatchEvent(e);if(!e.defaultPrevented)d.close()})(document.getElementById(<id>)); void 0`.
    It does **not** clear `overlays.dialog`: the page's next `dialog` post does.
  - `fun holdToast(ref: String, hold: Boolean): Boolean`: `window.__shellToast?.(ref, hold)`; digits only.
  - `Frame.act` guard: a press waits for open dialogs unless its control is inside one. The `NO_DIALOG` prefix for
    every op but `commit` becomes
    `if(!document.querySelector("dialog[open]")||document.querySelector('[data-nref="<ref>"]')?.closest("dialog[open]"))`.
    `press` and `setMode` keep `NO_DIALOG`.
  - `const val MENU_FROM_MS = 1000L`: a `menu` post within this long of `press("btn-done")` or `press("btn-more")`
    gets that id as its `anchor`.

- [ ] **Step 1: Write the failing tests** in `FrameTest.kt` (the `run` recorder and `now` clock the 2a tests use):
  - `menuPostOpensAMenuAndPickRunsShellMenu`: receive `menu` `{"ref":"12","label":"완료","items":[{"t":"item","ref":"13","label":"저장"}],"x":10,"y":20}` →
    `overlays.menu!!.items[0].label == "저장"`, `anchor == null`; `pickMenu("13")` → true, last run contains
    `window.__shellMenu?.("12", "13")`, `overlays.menu == null`; `pickMenu(null)` now → false.
  - `aMenuRightAfterDoneHangsFromDone`: `press("btn-done")` at t=0, menu post at t=500 → `anchor == "btn-done"`; a
    second post at t=1600 after `press("btn-more")` at t=0 → `anchor == null`.
  - `dismissingAMenuRunsShellMenuWithNull`: after a menu post, `pickMenu(null)` → run contains `window.__shellMenu?.("12", null)`.
  - `thePageClosingItsMenuClosesTheNativeOne`: menu post, then `layer` `{"dialog":false,"menu":false}` →
    `overlays.menu == null` and `onChange` called; `layer` `{"dialog":false,"menu":true}` with no menu changes nothing.
  - `aMenuDoesNotMakeTheSheetStepAside`: `layer` `{"dialog":false,"menu":true}` → `webLayer == false`; `{"dialog":true,"menu":false}` → true.
  - `dialogPostsOpenAndCloseTheDialog`: receive `dialog` `{"id":"dlg-about","title":"정보","body":[{"t":"text","text":"v2"}],"foot":[{"t":"button","ref":"5","label":"닫기","primary":true}]}` →
    `overlays.dialog!!.foot[0].primary == true`; receive `dialog` `"null"` → `overlays.dialog == null`.
  - `cancellingADialogAsksThePageAndKeepsItUntilThePageCloses`: after the post above, `cancelDialog("dlg-about")` →
    true, the run contains `document.getElementById("dlg-about")` and `"cancel"`, and `overlays.dialog` is still set;
    `cancelDialog("dlg-save")` → false, nothing run.
  - `toastPostsListTheToasts`: receive `toast` `[{"id":"7","text":"저장했습니다","err":false,"actions":[{"ref":"8","label":"열기"}]}]` →
    one toast, `actions[0] == Action("8","열기")`; `toast` `"[]"` → empty; `toast` `"oops"` → unchanged.
  - `holdingAToastRunsShellToast`: `holdToast("7", true)` → run contains `window.__shellToast?.("7", true)`;
    `holdToast("x", true)` → false.
  - `aControlInsideAnOpenDialogIsPressed`: `act("5","click")` → the run starts with
    `if(!document.querySelector("dialog[open]")||document.querySelector('[data-nref="5"]')?.closest("dialog[open]"))`;
    `press("btn-done")` still starts with the plain `NO_DIALOG`.
  - `aFreshDocumentDropsTheOverlays`: with a menu, a dialog and a toast set, `frame` `"ready"` → `overlays == FrameOverlays()`.

- [ ] **Step 2: Run them to verify they fail**

Run: `cd mobile/android && JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home" ./gradlew testDebugUnitTest --no-watch-fs`
Expected: FAIL (compile errors: `overlays`, `pickMenu`, `cancelDialog`, `holdToast` don't exist).

- [ ] **Step 3: Implement** `FrameOverlays.kt` and the `Frame` changes above. `receive` handles `menu`, `dialog`,
  `toast` (each sets `overlays` and calls `onChange`), and `layer`'s `menu: false` clears an open menu. `webLayer` is
  `dialog` alone now. `press` records the time of a `btn-done`/`btn-more` press for `MENU_FROM_MS`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: the Step 2 command. Expected: BUILD SUCCESSFUL, every `FrameTest` test passes (the 2b ones included).

- [ ] **Step 5: Commit**

```bash
git add mobile/android/app/src/main/java/com/falconoon/sealworks/frame/FrameOverlays.kt mobile/android/app/src/main/java/com/falconoon/sealworks/frame/Frame.kt mobile/android/app/src/test/java/com/falconoon/sealworks/frame/FrameTest.kt
git commit -m "feat(android): menus, dialogs and toasts in Frame"
```

---

### Task 2: The adapter loads `overlays.js`

**Files:**
- Modify: `mobile/src/android-frame.js`
- Test: `desktop/test/workflows-native-frame.mjs` (the "android, the app's adapter" section)
- Test: `mobile/test/android.mjs` (the first frame check)

**Interfaces:**
- Consumes: `overlays.js`'s `window.__frameConfig.mirror`, its posts (`menu`, `dialog`, `toast`).
- Produces: `window.__frameConfig = { mirror: [the 12 ids in Global Constraints] }`, set before `overlays.js` loads;
  `overlays.js` loaded third (`core.js`, `panel.js`, `overlays.js`); an open mirrored dialog is `inert` while
  `html.native-shell` is set. The `layer` post is unchanged (`{dialog, menu}`, any open dialog, any page menu).

Between this task and Tasks 3 and 4, the page's menus, toasts and mirrored dialogs are hidden with nothing native
drawing them yet. That is expected on this branch (2b did the same between its Tasks 2 and 3).

- [ ] **Step 1: Write the failing contract checks** in the android adapter section:
  - `android adapter: overlays.js loads after panel.js; dlg-draw and dlg-pages stay the page's`:
    `window.__frameOverlays === true`, `__frameConfig.mirror` has exactly the 12 ids (sorted compare), no `dlg-draw`,
    no `dlg-pages`.
  - `android adapter: a mirrored dialog is inert and see-through; dlg-pages is the page's own`: `__pdfe.openAbout()`
    → `#dlg-about` open, `inert === true`, computed `opacity === "0"`; close it; `#dlg-pages.showModal()` → not inert,
    opacity `"1"`; close it.
  - `android adapter: menus, dialogs and toasts post through framePost`: clear `__fp`;
    `document.getElementById("btn-more").click()` (home) → a `menu` post whose items have labels; dismiss it
    (`__shellMenu(ref, null)`); `__pdfe.openAbout()` → a `dialog` post with `"id":"dlg-about"`; close it → `dialog`
    `"null"`; append a probe `.toast` (`<span>probe</span>`) to `#toasts` → a `toast` post with the text `probe`.
- Update `mobile/test/android.mjs`'s first check to
  `frame: html.native-shell and native-chrome, core.js, panel.js and overlays.js loaded` (expects `loaded.overlays`).

- [ ] **Step 2: Run them to verify they fail**

Run: `cd desktop && npm run test:native-frame -- --layout android`
Expected: the three new checks FAIL (`__frameOverlays` undefined, no posts), the rest pass.

- [ ] **Step 3: Implement** in `android-frame.js`: set `window.__frameConfig` (unless the page already has one) before
  the script loop, add `native-frame/overlays.js` to it, and extend `syncInert`: under `native-shell`, each mirrored
  dialog (by the configured ids) gets `inert = true`. The `.toasts` bottom rule stays: it places the page's toasts if
  `overlays.js` ever fails to load. Update the file's header comment (menus, dialogs and toasts are native from 2c).

- [ ] **Step 4: Run them to verify they pass**

Run: the Step 2 command, then `cd desktop && npm run test:native-frame` (all three layouts).
Expected: every check passes.

- [ ] **Step 5: Commit**

```bash
git add mobile/src/android-frame.js desktop/test/workflows-native-frame.mjs mobile/test/android.mjs
git commit -m "feat(android): the adapter loads overlays.js (dialogs but the pad and the page sorter mirrored)"
```

---

### Task 3: Native menus and snackbars

**Files:**
- Create: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/Overlays.kt`
- Create: `mobile/android/app/src/main/res/drawable/ic_check.xml`
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/FrameScreen.kt`
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/Bars.kt` (TopBar)
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/MainActivity.kt`
- Test: `mobile/test/android.mjs`

**Interfaces:**
- Consumes: Task 1's `FrameOverlays`, `Frame.pickMenu`, `Frame.act`, `Frame.holdToast`.
- Produces:
  - `@Composable internal fun FrameMenuPopup(menu: FrameMenu, frame: Frame, offset: DpOffset = DpOffset.Zero)`: a
    `DropdownMenu(expanded = true, onDismissRequest = { frame.pickMenu(null) })`, `testTag("frame-menu")`. Items:
    `sep` → `HorizontalDivider`; `head` → its title in `labelMedium`, `primary` colour; `item` → `DropdownMenuItem`
    (label, `enabled = disabled != true`, `error` colour when `danger`, `ic_check` trailing when `on`), picking runs
    `frame.pickMenu(ref)`.
  - `@Composable internal fun FrameToasts(toasts: List<FrameToast>, frame: Frame, modifier: Modifier = Modifier)`: a
    column (at most 560dp wide, 8dp apart, `testTag("frame-toasts")`) of `Snackbar`s in the page's order. Error
    toasts use `errorContainer`/`onErrorContainer`, the rest `inverseSurface`/`inverseOnSurface`. Each action is a
    `TextButton` → `frame.act(ref, "click")`. A finger down anywhere on a snackbar holds its timer: a
    `pointerInput` on `PointerEventPass.Initial` (it doesn't consume, so the action still gets its tap) calls
    `holdToast(id, true)` on down and `holdToast(id, false)` on up or cancel.
  - `FrameScreen(state, barsAway, panel, webLayer, overlays: FrameOverlays, webView, frame)`; MainActivity keeps
    `overlays` in a `mutableStateOf` copied in `onChange`.
  - `TopBar(state, frame, menu: FrameMenu?)`: 완료 and ⋮ each sit in a `Box`. When `menu?.anchor` is that button's id,
    `FrameMenuPopup(menu, frame)` drops from it (완료: `DpOffset(0.dp, 4.dp)`).
- Placement in `FrameScreen` (when no dialog is open; Task 4 handles the open dialog):
  - A menu with no anchor, or whose anchor button isn't showing: a 1dp `Box` at `offset(x.dp, y.dp)` in the box that
    holds the WebView (page CSS px = dp; the WebView's origin is that box's), with x clamped to
    `0..maxWidth`, y to `0..maxHeight`. `DropdownMenu` keeps itself on screen from there.
  - Snackbars at the bottom centre of the same box, 12dp from the sides, with bottom padding of the sheet's lift (as
    the floating controls compute it, clamped to 60%) + `floatDp` while the floating controls show + 8dp, or + 12dp
    when they don't. They show in every view (editor, Library, the page's wide layout), since `overlays.js` hides the
    page's toasts in all of them, and with the bars tucked away.

- [ ] **Step 1: Write the failing emulator checks** in `checkFrame` (`mobile/test/android.mjs`). Replace the two 2b
  toast checks ("a toast shows above the floating controls", "with the sheet resting, …") and their `toastClear`
  helper with a `nativeToast(text)` helper: it appends a probe `.toast` (`<span>text</span><button>Probe</button>`)
  to `#toasts`, waits for a `frame-toasts` node, and returns `{toast: [t, b], floatTop}`. Then:
  - `frame: a page toast is a native snackbar above the floating controls`: with the selection bar up: the snackbar
    has the probe's text, its bottom ≤ `frame-floating`'s top, and the page's `.toasts` is `visibility: hidden`.
  - `frame: with the sheet resting, the snackbar sits above the floating controls`: the same with the sign panel's
    sheet resting.
  - `frame: a snackbar's action runs the page's`: tap the probe's `Probe` button natively: the probe's button gets
    the click (a listener the probe sets records it).
  - `frame: 완료's menu drops from the native 완료`: tap native 완료: a `frame-menu` node whose top ≥ the 완료
    button's bottom − 4px, its items' texts equal the page's `.menu [role^=menuitem] span` texts in order; tap outside
    (`input tap` at the WebView's centre) → no `frame-menu`, and the page has no `.menu`.
  - `frame: a menu item runs the page's`: at home, native ⋮ → its menu; tap the item labelled
    `__pdfe.t("about.btn")` (the page's 정보 item in `moreItems()`) → `#dlg-about` opens; close it through CDP.
  - `frame: a menu the page closes, closes`: open 완료's menu natively, then in the page dispatch `keydown` Tab on
    `.menu` → no `frame-menu` within 1.5 s.
  - `frame: a menu doesn't move the sheet`: with the sign panel's sheet resting, open 완료's menu: `frame-sheet`
    is still on screen at the same top.

- [ ] **Step 2: Run them to verify they fail**

Run: `cd mobile/android && JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home" ./gradlew assembleDebug --no-watch-fs`
(the emulator test installs the APK it finds; `compileDebugKotlin` builds none), then
`cd mobile && npm run sync && git checkout -- android/capacitor.settings.gradle && node test/android.mjs --serial emulator-5584`
Expected: the seven new checks FAIL (nothing native draws menus or toasts yet), every other check passes.

- [ ] **Step 3: Implement** `Overlays.kt` (`FrameMenuPopup`, `FrameToasts`), `ic_check.xml`, the TopBar anchors, the
  `FrameScreen` placement above, and `MainActivity`'s `overlays` state.

- [ ] **Step 4: Run them to verify they pass**

Run: `assembleDebug`, then the Step 2 emulator run. Expected: every check passes.

- [ ] **Step 5: Commit**

```bash
git add mobile/android/app/src/main mobile/test/android.mjs
git commit -m "feat(android): the page's menus and toasts drawn natively (debug only)"
```

---

### Task 4: Dialog sheets

**Files:**
- Create: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/DialogSheet.kt`
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/Panel.kt` (CommitField in a dialog)
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/FrameScreen.kt`
- Modify: `mobile/README.md`
- Test: `mobile/test/android.mjs`

**Interfaces:**
- Consumes: Task 1's `FrameDialog`, `Frame.cancelDialog`, `Frame.act`; Task 3's `FrameMenuPopup`, `FrameToasts`;
  2b's `PanelNodes`, `NodeView`.
- Produces:
  - `@OptIn(ExperimentalMaterial3Api::class) @Composable internal fun DialogSheet(dialog: FrameDialog, overlays: FrameOverlays, frame: Frame)`:
    `ModalBottomSheet` (`skipPartiallyExpanded = true`, `surfaceContainerLow`), keyed by `dialog.id` so a stacked
    dialog opens as a new sheet. Content (`testTag("frame-dialog")`): the title (`titleLarge`), the body as
    `PanelNodes(frame, body, title)` scrolling, a divider, then the foot in a `FlowRow` ending at the right, clear of
    the navigation bar and the keyboard (`imePadding`). Foot buttons: `primary` → `Button`, `danger` → error
    `TextButton`, else `TextButton`, each `frame.act(ref, "click")`; a `spacer` takes the free width; other nodes go
    through `NodeView`.
  - Every way to dismiss the sheet asks the page: `rememberModalBottomSheetState(confirmValueChange = { v -> if (v == Hidden) { frame.cancelDialog(id); false } else true })`
    and `onDismissRequest = { frame.cancelDialog(id) }`. The sheet leaves when the page's `dialog` post does.
  - While the sheet is up, `overlays.toasts` render inside it (`FrameToasts` above the foot) and a page menu renders
    inside it (`FrameMenuPopup` from a 1dp box at the top of the body): the sheet is a window above the activity,
    which hides what the activity draws.
  - `val LocalDialogSubmit = compositionLocalOf<(() -> Unit)?> { null }` in Panel.kt. `DialogSheet` provides
    `{ primary?.let { frame.act(it.ref, "click") } }`, with `primary` the foot's first `primary` button. Inside a dialog,
    `CommitField` sends `act(ref, "input", text)` on every change (the page checks as you type), and the done key
    calls the submit instead of committing. Outside a dialog it is unchanged from 2b.
  - `FrameScreen` draws `DialogSheet` whenever `overlays.dialog != null`, in every view.

- [ ] **Step 1: Write the failing emulator checks.** First move the 2a/2b checks that need a *web* dialog
  (`dlg-verify` in "a web dialog is modal for the native bars" and "a web dialog clears the top bar") to `dlg-pages`,
  which stays the page's own until 2d. They must still pass. Then add:
  - `frame: a page dialog is a native sheet`: `__pdfe.openAbout()`: a `frame-dialog` node whose text includes the
    page's `#dlg-about .dlg-head h2` text, and every foot button label of `#dlg-about .dlg-foot button` is a native
    node in it. In the a11y tree that title text appears once (the page's dialog is inert).
  - `frame: Back closes the dialog sheet, not the document`: Back → `#dlg-about` not open, no `frame-dialog`, the
    view is still the editor.
  - `frame: a dialog field`: `__pdfe.openSaveDialog()` (cancel it at the end, nothing is saved): tap the native
    field showing `#save-name`'s value, clear it, `input text ab`: `#save-name` reads `ab` before done (each keystroke
    reached it), the field's bottom ≤ the keyboard's top; Back twice (keyboard, then the sheet) → `#dlg-save` closed.
  - `frame: a toast over a dialog sheet`: with 정보's sheet up, append a probe `.toast` to `#toasts` (now inside the
    dialog): a `frame-toasts` node inside `frame-dialog`'s bounds.
  - `frame: stacked dialogs`: 정보, then in the page `#dlg-licenses.showModal()`: the sheet's title is the licenses
    title; Back → the about title again, `#dlg-about` still open; Back → none open.
  - `frame: a dialog that refuses to close stays up`: 정보 with a page `cancel` listener that calls
    `preventDefault()` once: Back → `#dlg-about` still open and `frame-dialog` still on screen after 1.5 s; Back → closed.
  - `frame: the sheet steps aside under a dialog sheet`: with the sign panel's sheet resting, 정보: no
    `frame-floating`, no `frame-sheet` on screen; close it → both back.

- [ ] **Step 2: Run them to verify they fail**

Run: `assembleDebug`, sync, then `node test/android.mjs --serial emulator-5584` (as in Task 3).
Expected: the new checks FAIL (no native dialog), the two moved checks pass.

- [ ] **Step 3: Implement** `DialogSheet.kt`, `LocalDialogSubmit` and the dialog branch of `CommitField`, and the
  `FrameScreen` wiring. In `mobile/README.md`, extend the phase sentence (2c: menus, dialog sheets and snackbars;
  2d: the pad and the page sorter), add `FrameOverlays.kt`, `Overlays.kt` and `DialogSheet.kt` to the file table, and
  describe the new checks in the test paragraph.

- [ ] **Step 4: Run them to verify they pass**

Run: the Step 2 commands, then `cd desktop && npm run test:native-frame`, then the unit tests (Task 1 Step 2), then a
frame-off build for regression: `./gradlew assembleDebug -PsealworksFrame=false` and
`node test/android.mjs --serial emulator-5584 --no-frame` (the frame checks don't run). Rebuild the frame-on APK after.
On the Galaxy Z Flip4 only: `node test/frame-insets.mjs` (install -r, never `android.mjs`).
Expected: every run passes; frame-insets restores rotation (`accelerometer_rotation` 0, `user_rotation` 0).

- [ ] **Step 5: Commit**

```bash
git add mobile/android/app/src/main mobile/test/android.mjs mobile/README.md
git commit -m "feat(android): the page's dialogs drawn as native sheets (debug only)"
```
