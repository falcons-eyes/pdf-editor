# Android native frame, phase 3b (the keyboard, TalkBack, large fonts) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In debug builds, typing in the frame's fields always reaches the page. The keyboard gets the room it needs
next to the sheet. TalkBack can drive the sheet and hears only what applies. Text at 200% fits in the frame and doesn't
reload the page.

**Architecture:** Most of the work is in the Compose frame (`mobile/android/.../frame/`). The shared scripts only gain
fields: `core.js` adds the page's labels for the sheet's handle, and `panel.js` adds a stable key and a keyboard kind to
field nodes. Small composables (`SheetHandle`, `HistoryButtons`, `PanelTitle`) carry the accessibility semantics, so a
Compose instrumentation test can check them on the emulator without a `Frame`. The emulator suite (`test/android.mjs`)
checks the rest through uiautomator, CDP and `dumpsys`.

**Tech Stack:** Kotlin, Jetpack Compose with Material 3 (BOM `2026.03.00`), Compose UI test (`ui-test-junit4`, new in
this plan, from the BOM), Capacitor 8.6.2, JUnit 4, Playwright (the contract test), `adb`/uiautomator/CDP (the emulator
test).

**Spec:** `docs/superpowers/specs/2026-12-07-android-native-frame-design.md` (the phase 3 row; Design 6 window sizes,
7 strings, 8 accessibility). Phase 3 sub-plans:
- 3a (PR #6): change events and motion.
- 3b, this plan: the keyboard next to sheets, TalkBack, large fonts, and the intermittent typing failures 3a left here
  (3a ledger: "a different subset per run", also in the phase 2c baseline).
- 3c: rotation and folding on the Flip4, process death and restore, the save that hung in the spike.

From earlier reviews, this plan takes the drag handle's accessibility actions and the dimmed undo/redo that read as
enabled (PR #4), and the page-number field that gets a text keyboard (PR #5). The other deferred minors stay deferred.

## Global Constraints

- Branch `claude/android-native-frame-phase3b`, cut from `claude/android-native-frame-phase3a` (PR #6). The PR stacks
  on PR #6.
- `BuildConfig.NATIVE_FRAME` stays as phase 1 set it: on in debug unless `-PsealworksFrame=false`, always off in
  release.
- `web/pdf-editor.html` and `web/native-frame/overlays.js` don't change. `core.js` and `panel.js` only gain fields:
  every existing post keeps its name and shape, since the macOS frame reads them too. The contract test
  (`cd desktop && npm run test:native-frame`) runs in all three layouts and stays green.
- Native labels come from the page (Design 7). The handle uses the page's own `sheet.expand`, `sheet.shrink` and
  `sheet.close` strings, not Material's.
- 3a's motion rules still hold: the one set of springs in `FrameMotion`, nothing that resizes the WebView frame by frame,
  and leaving content that takes no input and is cleared from semantics.
- One new dependency group, from Google Maven only: `androidTestImplementation 'androidx.compose.ui:ui-test-junit4'` and
  `debugImplementation 'androidx.compose.ui:ui-test-manifest'`, both versioned by the Compose BOM. Nothing else.
- Tests drive only `com.falconoon.sealworks.dev`. `android.mjs` and the instrumentation test run only on
  `emulator-5584`. The instrumentation test runs through `adb -s emulator-5584 install` and `am instrument`, never
  `connectedAndroidTest`, which would use every attached device (the Flip4 too) and uninstall the app afterwards.
- Emulator settings a test changes (`font_scale`, `animator_duration_scale`) are put back as they were, in a `finally`:
  deleted when they were unset. The phone only runs `node test/frame-insets.mjs --serial R3CT80TPMNV --install`, in
  Task 4.
- Builds use `JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home"` and `./gradlew --no-watch-fs`.
  Without `--no-watch-fs`, Gradle once missed an edit and built a stale APK.
- Not in 3b: rotation and folding, process death, the hung save (3c); the signature pad and page sorter (2d); 3a's
  deferred minors.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **The page replaces the field being typed in.** Another control in the sheet acts, and the page redraws the
   selection's sheet with new elements. Expect what was typed to stay in the field and reach the new element, once.
   (Task 1: the repeat check.)
2. **Back with the keyboard up.** Expect only the keyboard to go: the sheet or dialog stays open, and the bars and
   floating controls come back. (Task 2.)
3. **The font size changed in Settings while a document is open.** Expect the document to stay open with nothing
   reloaded. Today `configChanges` lacks `fontScale`, so the activity restarts. (Task 4.)
4. **A Korean label at 200%.** `서명·도장` in the mode bar, `열기` in the Library bar. Expect the bar to grow or the
   label to shorten with an ellipsis, never to clip. (Task 4 runs its bar check in ko and en.)
5. **TalkBack's close action on the sheet.** Expect it to close the page's sheet exactly as the close button does.
   (Task 3: the instrumentation test that the action calls `onClose`, and the wiring to `frame.closeSheet()`.)

---

### Task 1: What is typed reaches the page, every time

**Files:**
- Modify: `mobile/test/android.mjs` (a shared typing helper, the three typing scenarios as functions, a repeat check)
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/Panel.kt` (`CommitField` and the places that
  call it), only as Step 3 finds
- Modify: `web/native-frame/panel.js`, `FramePanel.kt` (parse `key`) and `desktop/test/workflows-native-frame.mjs`,
  only if Step 3 finds cause (a)

**Interfaces:**
- Consumes: nothing new.
- Produces:
  - `typeNative(node, want)` in `android.mjs`. It waits until the field's uiautomator node reports `focused="true"`
    (up to 6s) and selects all with `input keycombination 113 29` (CTRL_LEFT + A). Then it deletes with keyevent 67,
    types with `input text <want>`, and returns `true` when the node then shows `want`. Every typing check uses it in
    place of the `KEYCODE_MOVE_END` + 67 + 112 sequences.
  - If cause (a): field nodes from `panel.js` carry `key` (`el.id || el.name || null`), and `Panel.kt` wraps each
    `CommitField` in `key(node.key ?: "<panel title>#<index>")`.

- [ ] **Step 1: Write the failing check.** Factor the three existing scenarios in `checkFrame` into functions that
  return `{ ok, info }`:
  - `sheetFieldWithRedraw()`: type in `#f-w`, tap a swatch, then press done.
  - `sheetFieldUnderWebDialog()`: type in `#f-y`, then the page opens `#dlg-about`.
  - `dialogField()`: type `ab` in 저장's name.

  Keep the existing three checks as they are, each calling its function once. Add
  `frame: typing reaches the page, five times over`: each function five times, with the page's state put back between
  runs, as the existing undo lines do. It passes at 15/15, and its info lists the failed runs.
- [ ] **Step 2: Run it.** Sync and build first, then:
  `cd mobile && node test/android.mjs --serial emulator-5584 > <scratchpad>/t1-red.log 2>&1`.
  Expected: FAIL, under 15/15. In 3a about one run of three failed one scenario.
- [ ] **Step 3: Find the cause, under superpowers:systematic-debugging.** Add a temporary `Log.d("FieldProbe", …)` to
  `CommitField` (removed before the commit). It logs:
  - an instance id, `remember { Random.nextInt() }`;
  - each `onValueChange`;
  - each run of `LaunchedEffect(value)` and whether it replaced `text`;
  - each `frame.on` post;
  - each focus change.

  Run the repeat check with `adb -s emulator-5584 logcat -s FieldProbe`. Answer each question in the ledger with the
  log lines:
  - (a) Does the field's instance change while it has focus? A new instance starts from the page's old value. Two
    things point to it: `kept: false` after the swatch tap, and the dialog's name ending as `b` after typing `ab`.
    `PanelNodes` draws fields by position, with no key.
  - (b) Does a value from the page replace `text` while the field has focus?
  - (c) Do keys arrive before the field has focus? Two things point to it: the name ending as `abement_signed`, with
    the deletes lost, and 3a's finding that `KEYCODE_MOVE_END` is sometimes lost right after focus.
- [ ] **Step 4: Fix what Step 3 found.** The rules:
  - (c) is test-side: `typeNative` waits for focus. If `input keycombination` is missing on the emulator's API level,
    keep the `MOVE_END` + delete sequence, but send it only after the focus wait.
  - (a) gets the stable key above. It needs one more contract check:
    `the selection sheet's X/W/Y nodes keep their key across a redraw`. The `#f-w` node's `key` is `"f-w"` before and
    after a swatch press.
  - (b), and as a rule whatever was found: while a field has focus, nothing from the page replaces its text.
- [ ] **Step 5: Run everything.** Use `cd mobile && node test/android.mjs --serial emulator-5584`, and also
  `cd mobile/android && ./gradlew --no-watch-fs testDebugUnitTest`, plus the contract test if `panel.js` changed.
  Expected: the repeat check passes 15/15 and the whole emulator suite passes, with no failure excused as a flake.
  Run the suite twice; both runs must be green.
- [ ] **Step 6: Commit** `fix(android): what is typed in the frame reaches the page, every time`.

### Task 2: The keyboard next to the sheet

**Files:**
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/FrameScreen.kt` (the bottom bar and
  floating controls while the keyboard is up)
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/Panel.kt` (`keyboardFor`, `CommitField`'s
  `KeyboardOptions`), `FramePanel.kt` (parse `kb`)
- Modify: `web/native-frame/panel.js` (`kb` on `input` and `field` nodes)
- Test: `mobile/android/app/src/test/java/com/falconoon/sealworks/frame/FrameTest.kt`, `mobile/test/android.mjs`,
  `desktop/test/workflows-native-frame.mjs`

**Interfaces:**
- Consumes: Task 1's `typeNative`.
- Produces:
  - `kb` on field nodes: `el.getAttribute("inputmode") || (el.type && el.type !== "text" ? el.type : null)`.
  - `PanelNode.kb: String?`.
  - `internal fun keyboardFor(kb: String?, numeric: Boolean): KeyboardType` in `Panel.kt`.
  - `imeUp` in `FrameScreen`, from `WindowInsets.isImeVisible`.

- [ ] **Step 1: Write the failing unit test** `keyboardFor maps the page's inputmode and type`:
  - `"numeric"` and `"number"` → `KeyboardType.Number`
  - `"decimal"` → `Decimal`
  - `"email"` → `Email`
  - `"url"` → `Uri`
  - `"tel"` → `Phone`
  - `null` with `numeric = true` → `Decimal`
  - `null` or `"search"` with `numeric = false` → `Text`
- [ ] **Step 2: Write the failing contract check** `field nodes say which keyboard they want`. The selection's `#f-x`
  node has `kb: "decimal"`, and the page-number field in the dialog that `sb-move` (쪽 이동) opens has `kb` `"numeric"`
  or `"number"`, whichever its markup gives. Before you write the expectation, read the field in `web/pdf-editor.html`.
- [ ] **Step 3: Write the failing emulator checks** in `checkFrame`, after the typing checks:
  - `frame: the bars and floating controls step aside for the keyboard`. With the selection sheet open, tap the X field
    and wait for the IME. The dump then has no `frame-modebar` and no `frame-floating`. Press Back once. Within 2s
    the IME is gone, both are back, the page's sheet is still open (`#ed-side` has the class `open`), and the native sheet
    still shows.
  - `frame: the keyboard resizes the page at most twice`. Count `resize` events on the page's window from tapping the
    field until the IME settles. Count again from Back until it is gone. Each count is ≤ 2. Reuse the counter from 3a's
    bar-swap guard.
  - `frame: a number field gets a number keyboard`. Open `sb-move`'s dialog and tap its page-number field. In
    `dumpsys input_method`, the served EditorInfo's `inputType` has the number class (`inputType & 0xf == 2`). Close
    with Back twice.
- [ ] **Step 4: Run them.** Expected: the unit test fails because `keyboardFor` is not defined. The contract check
  fails because `kb` is missing. The emulator checks fail: the mode bar sits on top of the keyboard, and the page-number
  field gets a text keyboard.
- [ ] **Step 5: Implement.**
  - `panel.js` sends `kb`; `FramePanel` parses it.
  - `CommitField` takes `kb` and uses `keyboardFor(kb, numeric)`.
  - In `FrameScreen`, while `imeUp`, nothing floats (`floating` also requires `!imeUp`) and no bottom bar is drawn,
    with no transition, since the keyboard covers that spot anyway. The rail stays. When the keyboard goes, the bar
    comes back with no transition either. Each IME change may resize the WebView twice at most.
- [ ] **Step 6: Run** unit, contract and the emulator suite. Expected: all green, Task 1's repeat check included.
- [ ] **Step 7: Commit** `feat(android): the keyboard gets the room next to the sheet, and number fields get numbers
  (debug only)`.

### Task 3: TalkBack

**Files:**
- Modify: `web/native-frame/core.js` (`expandLabel: t("sheet.expand")`, `shrinkLabel: t("sheet.shrink")` in the state)
- Modify: `FrameState.kt` (parse both), `Sheet.kt` (`SheetHandle`, `PanelTitle`), `FrameScreen.kt` (wire the handle),
  `Floating.kt` (`HistoryButtons`), `DialogSheet.kt` (`PanelTitle`, `dialogPane`)
- Modify: `mobile/android/app/build.gradle` (the two test dependencies in Global Constraints)
- Create: `mobile/android/app/src/androidTest/java/com/falconoon/sealworks/frame/FrameA11yTest.kt`
- Test: `mobile/test/android.mjs`, `desktop/test/workflows-native-frame.mjs`

**Interfaces:**
- Consumes: nothing from Tasks 1–2.
- Produces:
  - `FrameState.expandLabel: String`, `FrameState.shrinkLabel: String`.
  - `internal fun SheetHandle(expanded: Boolean, canShrink: Boolean, expandLabel: String, shrinkLabel: String,
    closeLabel: String, onExpand: () -> Unit, onShrink: () -> Unit, onClose: () -> Unit, modifier: Modifier = Modifier)`.
    It draws `BottomSheetDefaults.DragHandle()` under `testTag("frame-sheet-handle")`, with
    `semantics(mergeDescendants = true)`:
    - `contentDescription`: `shrinkLabel` when `expanded && canShrink`, else `expandLabel`;
    - `onClick`: expand when not expanded, shrink when expanded and `canShrink`;
    - `expand(expandLabel)` when not expanded;
    - `collapse(shrinkLabel)` when expanded and `canShrink`;
    - `dismiss(closeLabel)` always.
  - In `FrameScreen`: `expanded = sheetState.currentValue == SheetValue.Expanded` and `canShrink = resting`. The
    callbacks are `scope.launch { sheetState.expand() }`, `scope.launch { sheetState.partialExpand() }` and
    `frame.closeSheet()`.
  - `internal fun HistoryButtons(canUndo: Boolean, canRedo: Boolean, undoLabel: String, redoLabel: String,
    onUndo: () -> Unit, onRedo: () -> Unit)`. The undo/redo FABs, dimmed as today. A false flag adds
    `semantics { disabled() }`, and a click then does nothing.
  - `internal fun PanelTitle(title: String, style: TextStyle, modifier: Modifier = Modifier)`: one line, with an
    ellipsis and `semantics { heading() }`. The sheet's title and the dialog sheet's title use it.
  - `internal fun Modifier.dialogPane(title: String): Modifier = semantics { paneTitle = title }`, on the dialog sheet's
    content column, so TalkBack announces the dialog when it opens.

- [ ] **Step 1: Add the test dependencies** and write the failing instrumentation tests in `FrameA11yTest`
  (`createComposeRule`; each test sets the composable alone with fixed labels `"펼치기"`, `"줄이기"`, `"닫기"`):
  - `handleAtRestOffersExpandAndClose`: `expanded = false`. The handle node has `SemanticsActions.Expand` labelled
    `"펼치기"` and `Dismiss` labelled `"닫기"`, and no `Collapse`. `performSemanticsAction(Expand)` calls `onExpand`
    once, and `Dismiss` calls `onClose` once.
  - `handleOpenOffersShrink`: `expanded = true, canShrink = true`. It has `Collapse` labelled `"줄이기"`, and running
    it calls `onShrink`. Its content description is `"줄이기"`.
  - `handleOpenWithoutRestHasNoShrink`: `expanded = true, canShrink = false`. It has no `Collapse` and has `Dismiss`.
  - `handleClickExpandsAtRest`: `performClick()` with `expanded = false` calls `onExpand`.
  - `dimmedRedoIsDisabled`: `canUndo = true, canRedo = false`. The redo node (`hasContentDescription(redoLabel)`)
    `assertIsNotEnabled()`, and clicking it never calls `onRedo`. Undo `assertIsEnabled()`.
  - `panelTitleIsHeading`: the node `isHeading()`.
  - `dialogPaneHasTitle`: a `Box(Modifier.dialogPane("저장"))` has `SemanticsProperties.PaneTitle == "저장"`.
- [ ] **Step 2: Run them on the emulator only:**
  - `cd mobile/android && ./gradlew --no-watch-fs assembleDebug assembleDebugAndroidTest`
  - `adb -s emulator-5584 install -r -t app/build/outputs/apk/debug/app-debug.apk`
  - `adb -s emulator-5584 install -r -t app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk`
  - `adb -s emulator-5584 shell am instrument -w -e class com.falconoon.sealworks.frame.FrameA11yTest
    com.falconoon.sealworks.dev.test/androidx.test.runner.AndroidJUnitRunner`

  Expected: compile errors at first (the composables don't exist). Use `adb -s emulator-5584 shell pm list
  instrumentation` for the exact runner name.
- [ ] **Step 3: Write the failing contract and emulator checks:**
  - Contract `the state carries the handle's labels`: in ko and en, `expandLabel` and `shrinkLabel` are non-empty and
    equal `t("sheet.expand")` and `t("sheet.shrink")`.
  - Emulator `frame: every native control has a name`. A new `frameControls()` helper reads the uiautomator dump's
    nesting, drops the WebView's subtree, and keeps the nodes that are clickable, checkable or `EditText`. Each one
    has non-empty `text` or `content-desc`. Run it in five places: the Library; the editor with each mode's panel at
    rest; the selection sheet; the 완료 menu; the 저장 dialog sheet.
  - Emulator `frame: dimmed undo or redo says so`. After one change, the redo node is `enabled="false"` and the undo
    node `enabled="true"`. Undo it afterwards.
  - Emulator `frame: the handle expands and shrinks the sheet`. With a mode's panel at rest, the handle node's
    content-desc is the page's `sheet.expand` text. Tapping it raises the top of `frame-sheet`, and its content-desc
    becomes `sheet.shrink`'s. Tapping again brings the sheet back to rest. The page's sheet stays open throughout.
- [ ] **Step 4: Run them.** Expected: FAIL. The handle has no name or actions, and the dimmed redo reads as enabled.
  The name sweep is a guard: it may already pass. If it fails, the failing nodes are part of this task.
- [ ] **Step 5: Implement** the composables and wiring above. `FrameSheet` gets the handle state and callbacks from
  `FrameScreen` and drops its bare `BottomSheetDefaults.DragHandle()`.
- [ ] **Step 6: Run** unit, contract, instrumentation and the emulator suite. Expected: all green.
- [ ] **Step 7: Commit** `feat(android): TalkBack can drive the sheet, and dimmed buttons say so (debug only)`.

### Task 4: Large fonts

**Files:**
- Modify: `mobile/android/app/src/main/AndroidManifest.xml` (`fontScale` in `configChanges`)
- Modify: `Bars.kt`. The mode bar and the Library bar use `heightIn(min = 64.dp / 72.dp)` in place of `height`. The
  top bar keeps 56dp, and drops its subtitle when `LocalDensity.current.fontScale >= 1.3f`.
- Modify: `mobile/README.md` (phase 3b in the frame paragraph, the instrumentation test command, the new checks)
- Test: `mobile/test/android.mjs`

**Interfaces:**
- Consumes: Task 3's `frameControls()`.
- Produces: `withFontScale(scale, fn)` in `android.mjs`. It reads `settings get system font_scale`, puts the scale, waits
  1.5s for the configuration change to land, runs `fn`, and in a `finally` puts the old
  value back (`settings delete system font_scale` when it was `null`).

- [ ] **Step 1: Write the failing emulator checks** in a new `checkLargeFonts()`, run after `checkFrame`:
  - `frame: a font size change keeps the open document`. Load the sample and set `window.__keep = 1` over CDP. Inside
    `withFontScale(2.0)`, wait 3s, reconnect CDP if the target changed, and check that `window.__keep === 1` and
    `__pdfe.S.view === "editor"`.
  - `frame: at 200% text the bars hold their labels`, in en and then ko (`__pdfe.setLang`). Every text node inside
    `frame-topbar`, `frame-modebar` and `frame-librarybar` lies within its bar's bounds and the screen's width. The mode
    bar's four labels are each non-empty. The Library bar shows `openLabel`, or its icon with `openLabel` as content-desc.
  - `frame: at 200% text the page still clears the top bar`. The first page's top in the WebView is at or below the
    top bar's bottom, as in the existing edge-to-edge check.
  - `frame: at 200% text a dialog's buttons can be reached`. Open 저장 (`openSaveDialog({ check: true })`). The
    primary button's node lies within the screen, after one swipe up inside the dialog sheet if needed. Close it with
    Back.
- [ ] **Step 2: Run them.** Expected: FAIL. The page reloads on the font change (`__keep` gone), and at least one bar
  label is clipped.
- [ ] **Step 3: Implement** the manifest, `Bars.kt` and README changes above. If the dialog check fails, keep the
  dialog's foot buttons outside its scrolling body, so they stay on screen.
- [ ] **Step 4: Run the whole set:**
  - unit;
  - contract;
  - instrumentation (Task 3's commands);
  - `node test/android.mjs --serial emulator-5584`, twice;
  - the frame-off run (`-PsealworksFrame=false`), 48/48 as in 3a;
  - `node test/frame-insets.mjs --serial R3CT80TPMNV --install` on the Flip4. Leave its rotation settings as they were
    (`accelerometer_rotation=0`, `user_rotation=0`).

  Expected: all green. Then `adb -s emulator-5584 shell settings get system font_scale` and `animator_duration_scale`
  are back as they were.
- [ ] **Step 5: Commit** `feat(android): text at 200% fits the frame and keeps the page (debug only)`.
