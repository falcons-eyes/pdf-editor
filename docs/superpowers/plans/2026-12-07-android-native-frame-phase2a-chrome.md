# Android native frame, phase 2a (the chrome and the system bars) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In debug builds, the frame draws the page's bars natively (top bar, mode bar or rail, Library bar), owns
the system bars edge to edge, and tucks its bars away while reading down. The page keeps its sheet, menus and dialogs
for now.

**Architecture:** `FrameState` grows to the chrome part of the shared state snapshot. `Frame` gains the presses the
bars need, the insets it hands the page (`--native-top`, `--native-bottom`, `--native-bar`), and the scroll state.
`FrameScreen` draws a 56dp top bar floating over a WebView that runs to the top of the screen, and under it a 64dp
mode bar (a `NavigationRail` at 600dp and wider) or the 72dp Library bar, painted behind a transparent navigation bar.
`android-frame.js` hides the page's own bars only once native says it is drawing (`html.native-chrome`), and maps the
page's safe areas onto the native bars (`--sat: var(--native-top)`, `--sab: var(--native-bottom)`). That way the page's
sheet, menus and full-screen dialogs clear the native bars without changes to the page.

**Tech Stack:** Kotlin, Jetpack Compose with Material 3 (BOM `2026.03.00`, from phase 1), Capacitor 8.6.2, JUnit 4 with
`org.json`, Playwright (the contract test), `adb`/uiautomator/CDP (the emulator test and the phone check).

**Spec:** `docs/superpowers/specs/2026-12-07-android-native-frame-design.md` (Design 4–7 and the phase 2 row). Phase
2 is split into sub-plans:
- 2a, this plan: the chrome and the system bars.
- 2b: the sheet, the selection bar and the floating undo/redo, zoom and page number.
- 2c: menus, dialog sheets and snackbars (`overlays.js`).
- 2d: the signature pad and the page sorter.

## Global Constraints

- Branch `claude/android-native-frame-phase2a`, cut from `claude/android-native-frame-phase1` (PR #2). The PR
  stacks on PR #2.
- `BuildConfig.NATIVE_FRAME` stays as phase 1 set it: on in debug unless `-PsealworksFrame=false`, always off in
  release. With it off, the app is today's app: SystemBars keeps handling insets and the page keeps its own bars.
- `web/pdf-editor.html` and `web/native-frame/*.js` don't change. The frame reads the page through `core.js`'s
  `state` and `scroll` posts and acts by pressing the page's own controls.
- Labels come from the page (`t()` through the state snapshot); there are no native strings for page words
  (Design 7).
- Window sizes from Design 6, measured on the Flip4: top bar 56dp, mode bar 64dp, Library bar 72dp. Reading down
  tucks the top bar away. Under 360dp wide the Library bar's 서명·도장 button is icon-only. At 600dp and wider the
  modes are a `NavigationRail`.
- Design 5: the frame owns the system bars. Transparent navigation bar with no contrast scrim, the app's bars
  painting behind it. The page's own safe-area padding is driven by the frame under `html.native-shell`, and
  SystemBars stops handling insets, so they aren't added twice.
- Tests drive only `com.falconoon.sealworks.dev`. The phone check (`test/frame-insets.mjs`) never uninstalls or
  clears anything and restores every setting it changes. The emulator test may change its own AVD's density,
  night mode and rotation and restores them.
- Downloads: Gradle, AndroidX and Compose artifacts from Google Maven and Maven Central only (no new dependency is
  expected: the Material icons used are drawn as vector resources, as phase 1 did).
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **The keyboard over the page.** With SystemBars' listener gone and the window edge to edge, `adjustResize` no
   longer shrinks anything. A text field in the page (the Library search, a dialog's input) would sit under the
   keyboard. Expect the focused field to stay above the keyboard. (Task 3 test "the keyboard")
2. **Native not drawing.** If `core.js` never posts a state (a script fails to load), the page must not lose its own
   bars. Expect the web chrome hidden only under `html.native-chrome`, which native sets once it draws. (Task 2
   contract test, Task 1 unit test)
3. **Bars tucked away when something opens.** Reading down hides the top bar. Opening a mode's sheet, going to the
   Library or a new document must bring it back. Expect the top bar shown after any view change or when the page's
   sheet opens. (Task 1 unit test, Task 3 test "tuck away")
4. **The page's full-screen layers under the native top bar.** Web dialogs on a phone and the sign-here layout pad
   by `--sat`, now `--native-top`. Expect a web dialog's header below the native top bar, not under it. (Task 3 test
   "a web dialog clears the top bar")
5. **Frame off.** A `-PsealworksFrame=false` debug build and every release build must keep SystemBars' insets and the
   page's own bars. Expect the `--no-frame` emulator run to pass unchanged. (Task 3 Step 6)

---

### Task 1: The chrome's state and actions in `Frame`

**Files:**
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/FrameState.kt`
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/Frame.kt`
- Test: `mobile/android/app/src/test/java/com/falconoon/sealworks/frame/FrameTest.kt`

**Interfaces:**
- Consumes: phase 1's `Frame(run, log)`, `Frame.receive(name, value)`, `Frame.setMode(id)`, `FrameState.parse(json)`.
- Produces:
  - `FrameState` gains `title`, `subtitle`, `doneLabel`, `doneDisabled`, `doneHidden`, `openLabel`, `backLabel`,
    `moreLabel`, `libLabel`, `libOpen`, `verifyLabel`, `verifyShown`, `sideOpen` (all from `core.js`'s keys of the
    same names, defaults `""`/`false`). New getters: `chromeShown: Boolean` (view is `editor` or `home`) and
    `modeBarShown: Boolean`, which becomes `view == "editor" && modes.isNotEmpty()`. Bar or rail is decided by window
    width in Task 3, and the page's `compact` no longer matters.
  - `Frame.press(id: String): Boolean`: clicks the page element with that id, only for ids in
    `Frame.PRESSABLE = setOf("btn-done", "btn-more", "btn-open", "bb-lib", "bb-verify", "bb-open")`. It returns false
    and runs nothing otherwise.
  - `Frame.goHome(): Boolean`: runs `window.__pdfe?.showHome(); void 0`, only in the editor.
  - `Frame.setInsets(top: Int, bottom: Int, bar: Int)`: CSS px (= dp). Runs one script setting `--native-top`,
    `--native-bottom` and `--native-bar` on `document.documentElement.style`, only when a value changed since the
    last run.
  - `Frame.barsAway: Boolean` (read-only outside): true while reading down.
  - The class Frame toggles is now `native-chrome` (on while `state.chromeShown`), replacing phase 1's
    `native-modebar`. `frame: ready` forgets both the class and the insets last sent, so a fresh document gets them
    again with the next state.

- [ ] **Step 1: Write the failing tests** in `FrameTest.kt`. Keep phase 1's tests, rename `native-modebar` to
  `native-chrome` in their expected scripts, and add:
  - `parsesTheChromeKeys`: a state JSON with all 13 new keys parses to those values; a state without them keeps the
    defaults.
  - `chromeShowsInTheEditorAndTheLibrary`: `chromeShown` is true for `editor` and `home` and false for `loading`.
    `modeBarShown` is true in the editor with modes, even when `compact` is false.
  - `chromeClassFollowsTheView`: the first `home` state runs a script containing
    `classList.toggle("native-chrome", true)`. A second `home` state runs nothing more. A `loading` state runs the
    toggle with `false`. After `receive("frame", "ready")`, the next `home` state runs the toggle again.
  - `pressRunsOnlyKnownIds`: `press("btn-done")` returns true and runs exactly
    `document.getElementById("btn-done")?.click(); void 0`. `press("btn-done\"); alert(1); (\"")` and
    `press("bb-unknown")` return false and run nothing.
  - `goHomeOnlyFromTheEditor`: it runs `window.__pdfe?.showHome(); void 0` in the editor and returns false at home.
  - `insetsAreSentOnceAndAgainAfterReady`: `setInsets(80, 0, 80)` runs one script containing `--native-top`,
    `'80px'`, `--native-bottom`, `'0px'`, `--native-bar`. Repeating the call runs nothing. `setInsets(24, 0, 24)` runs
    again. After `receive("frame", "ready")`, `setInsets(24, 0, 24)` runs again.
  - `scrollTucksTheBarsAwayAndViewChangesBringThemBack`: from a `home` state,
    `receive("scroll", """{"y":400,"dy":30}""")` sets `barsAway`. `{"y":20,"dy":-30}` clears it. Away again, a
    state with `view` `editor` clears it. Away again, a state with `sideOpen` true clears it. Each change calls
    `onChange`. A malformed scroll value changes nothing.
- [ ] **Step 2: Run them and see them fail**
  Run: `cd mobile/android && ./gradlew testDebugUnitTest --no-watch-fs`
  Expected: compile errors for `press`, `goHome`, `setInsets`, `barsAway` and the new `FrameState` fields.
- [ ] **Step 3: Implement it** in `FrameState.kt` and `Frame.kt` as the Interfaces block says. Scroll: away when
  `y >= 48 && dy > 0`, back when `y < 48 || dy < 0`, otherwise unchanged (the spike's rule). Build the
  `press` script with `JSONObject.quote(id)` after the allowlist check. Set the insets script's values as integers
  followed by `px`.
- [ ] **Step 4: Run the tests and see them pass**
  Run: `cd mobile/android && ./gradlew testDebugUnitTest testReleaseUnitTest --no-watch-fs`
  Expected: every test passes in both variants.
- [ ] **Step 5: Commit**
  ```bash
  git add mobile/android/app/src/main/java/com/falconoon/sealworks/frame mobile/android/app/src/test
  git commit -m "feat(android): the frame's chrome state, presses, insets and scroll in Frame"
  ```

### Task 2: The page hides its bars only while native draws them

**Files:**
- Modify: `mobile/src/android-frame.js` (the `<style id="native-frame-android">` rules)
- Test: `desktop/test/workflows-native-frame.mjs` (`runAndroidAdapter`)

**Interfaces:**
- Consumes: the classes and properties Task 1 sets on `document.documentElement`: `native-chrome`,
  `--native-top`, `--native-bottom`, `--native-bar`.
- Produces the adapter's CSS, every rule under `html.native-shell.native-chrome`:
  - The page's titlebar, `#mode-bar`, `#bottombar` and `.status` are gone (`display: none`, and `#app`'s rows
    become `0 minmax(0, 1fr) 0`).
  - `--sat: var(--native-top, 0px)` and `--sab: var(--native-bottom, 0px)`.
  - `.pages` and `.home-main` get `padding-top: calc(12px + var(--native-top, 0px))` and
    `calc(16px + var(--native-top, 0px))`.
  - `.home-wrap { grid-template-columns: minmax(0, 1fr) }`: the spec's narrow-window page bug, kept as a workaround
    because the page doesn't change.
  - `.sample-bar { top: calc(8px + var(--native-bar, var(--native-top, 0px))) }`.
  - `.toasts` rests at `calc(16px + var(--native-bottom, 0px))` from the bottom.
  - Phase 1's `#mode-bar` / `native-modebar` rules go.

- [ ] **Step 1: Write the failing checks** in `runAndroidAdapter`, after the adapter has run:
  - `android adapter: without native-chrome the page keeps its bars`: with only `native-shell` set, `#mode-bar` in
    the compact editor and `#bottombar` at home have a computed `display` other than `none`.
  - `android adapter: under native-chrome the page's bars are gone`: after the test adds `native-chrome` and sets
    `--native-top: 80px; --native-bottom: 0px; --native-bar: 80px` on the root, the titlebar's height is 0, and
    `#mode-bar`, `#bottombar` and `.status` are `display: none`.
  - `android adapter: the safe areas are the native bars`: a probe `div` with `height: var(--sat)` measures 80, one
    with `var(--sab)` measures 0. The first page in `.pages` starts at or below 80 + 12 px from the top.
- [ ] **Step 2: Run them and see them fail**
  Run: `cd desktop && node test/workflows-native-frame.mjs`
  Expected: all three fail. Phase 1 hides `#mode-bar` under `native-shell` alone, so the first fails. The page's
  other bars are still there and `--sat` is the page's own, so the other two fail.
- [ ] **Step 3: Rewrite the adapter's CSS** as the Interfaces block lists.
- [ ] **Step 4: Run the contract test and the www check**
  Run: `cd desktop && node test/workflows-native-frame.mjs && cd ../mobile && npm run test:frame-www`
  Expected: all checks pass (75 + 3), and `frame-www` passes.
- [ ] **Step 5: Commit**
  ```bash
  git add mobile/src/android-frame.js desktop/test/workflows-native-frame.mjs
  git commit -m "feat(android): the page hides its bars only while the native frame draws them"
  ```

### Task 3: The native bars, edge to edge

**Files:**
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/FrameScreen.kt` (split out
  `frame/Bars.kt` for `TopBar`, `ModeBar`, `ModeRail` and `LibraryBar` if `FrameScreen.kt` passes about 250 lines)
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/MainActivity.kt` (`hostFrame`)
- Create: `mobile/android/app/src/main/res/drawable/ic_{back,open,more,verify,lib}.xml` (24dp vectors; the page's own
  glyphs where it has them, otherwise Material Symbols outlines)
- Modify: `mobile/test/android.mjs` (`checkFrame`), `mobile/test/frame-insets.mjs`, `mobile/README.md`

**Interfaces:**
- Consumes: Task 1's `FrameState`, `Frame.press`, `goHome`, `setMode`, `setInsets`, `barsAway`. Task 2's CSS.
- Produces:
  - `FrameScreen(state: FrameState, barsAway: Boolean, webView: WebView, frame: Frame)` is a `Box`:
    - The WebView fills the box under everything, from the top of the screen down to the bottom bar's top, or to
      the screen's bottom when no bottom bar shows.
    - Over it, the top bar: `TopAppBar`, `expandedHeight = 56.dp`, padded by the status bar. In the editor it has
      back (`backLabel` → `goHome`), the title and subtitle, 열기 (`openLabel` → `press("btn-open")`) and 완료
      (`doneLabel`, disabled by `doneDisabled`, hidden by `doneHidden` → `press("btn-done")`). 완료 is that one
      press and nothing more: the frame keeps no list of what 완료 offers (`doneItems` is gone from the shared
      mirror). The page opens what comes next itself, its save dialog with the save flow or its own menu before
      it, and phase 2c's overlays.js mirrors either one. At home it shows
      "Sealworks" and ⋮ (`moreLabel` → `press("btn-more")`). While `barsAway` it slides out, leaving a scrim the
      height of the status bar.
    - Under the WebView, the editor's mode bar (64dp, `NavigationBarItem`s, `testTag("frame-modebar")` kept) or, at
      600dp and wider, a `NavigationRail` (`testTag("frame-moderail")`) at the start. At home the Library bar
      (72dp, `testTag("frame-librarybar")`): 서명·도장 (`libLabel` → `press("bb-lib")`; icon-only under 360dp), 봉인
      확인 (`verifyLabel`, when `verifyShown`, not under 360dp → `press("bb-verify")`), and an extended FAB
      (`openLabel` → `press("bb-open")`).
    - The bottom bars pad themselves by the navigation bar and paint behind it. The content is padded by
      `WindowInsets.ime` so the keyboard pushes the page up.
  - Insets handed to the page, through `frame.setInsets(top, bottom, bar)` in dp from the measured layout: `top` is
    the top bar's full height (status bar + 56), `bar` is that while shown and the status bar's height while away,
    and `bottom` is 0 when a bottom bar shows, otherwise the navigation bar's height.
  - `hostFrame()` also:
    - makes the window edge to edge (`WindowCompat.setDecorFitsSystemWindows(window, false)`), with transparent
      status and navigation bars, `window.isNavigationBarContrastEnforced = false` on API 29+, and light/dark
      system-bar icons following the night mode;
    - removes SystemBars' listener with `ViewCompat.setOnApplyWindowInsetsListener(window.decorView, null)` (it was
      installed in `super.onCreate`) and clears the decor view's padding;
    - keeps `consumeWindowInsets = false`.

- [ ] **Step 1: Write the failing checks** in `checkFrame` (`test/android.mjs`). Replace phase 1's inset checks,
  keep the rest, and add:
  - `frame: the top bar shows the document's title and 완료; the page's titlebar is gone`: a uiautomator node with
    the page's `#doc-title` text and one with `doneLabel` exist, and the page's `.titlebar` has height 0.
  - `frame: the page runs edge to edge under the top bar and clears it`: the WebView's top is 0. The first
    `.page`'s top × dpr is at or below the top bar's bottom.
  - `frame: the native back goes to the Library; the Library bar shows its three buttons`: tap the node whose
    content-desc is `backLabel`, then wait for `S.view === "home"`. Nodes for `libLabel` and `openLabel` exist inside
    `frame-librarybar`, and that bar's bottom is the screen's bottom (it paints behind the navigation bar).
  - `frame: tuck away`: in the editor, scroll `.stage` down 600px in steps. The top bar's title node is gone, and
    `--native-bar` equals the status bar's height in CSS px. Tap the cover mode: the page's sheet opens and the
    title node is back.
  - `frame: a web dialog clears the top bar`: press `#bb-verify` at home. The open dialog's `.dlg-head` top × dpr is
    at or below the top bar's bottom. Close it with Back.
  - `frame: the keyboard`: tap the Library's search field and wait for the IME (`dumpsys window`'s `type=ime` source
    becomes visible). The field's bottom × dpr is at or above the IME's top. Close it with Back.
  - `frame: 600dp and wider → a rail`: `wm density 240` (1080px → 720dp). The editor shows `frame-moderail` and no
    `frame-modebar`. Tapping a rail item sets the mode. Then `wm density reset`, also in a `finally`.
  - `frame: under 360dp → the Library bar's 서명·도장 is an icon`: `wm density 520` (≈332dp). `frame-librarybar` has a
    node whose content-desc is `libLabel` and no node with that text. Then `wm density reset`.
  - `frame: dark mode follows the system`: `cmd uimode night yes`. The page's `matchMedia("(prefers-color-scheme:
    dark)")` matches, and a screenshot pixel in the top bar's middle has luminance below 0.3. Then
    `cmd uimode night no`, also in a `finally`.
- [ ] **Step 2: Build and run them, and see them fail**
  Run: `cd mobile/android && ./gradlew assembleDebug --no-watch-fs && cd .. && node test/android.mjs`
  Expected: the new frame checks fail (there is no native top bar or Library bar yet). Everything before
  `checkFrame` passes.
- [ ] **Step 3: Build the bars and the edge-to-edge host** as the Interfaces block says. Taken from the spike
  (`spikes/android-native-shell/.../ShellScreen.kt`): `TopBar`, `ModeBar`, `ModeRail`, `HomeBar` and the tuck-away
  `AnimatedVisibility`. Its `Shell` calls map to `Frame.press` / `goHome` / `setMode`. Leave out what later sub-plans
  bring: the sheet, the floating controls, toasts and menus.
- [ ] **Step 4: Run the emulator test and fix what the new layout broke**
  Run: `cd mobile/android && ./gradlew assembleDebug --no-watch-fs && cd .. && node test/android.mjs`
  Expected: every check passes. An existing check that taps a web control now hidden under `native-chrome` switches
  to the native control (uiautomator by label) or to a CDP `click()`, and each such switch gets a ledger ruling.
- [ ] **Step 5: Update the phone check and run it on the Flip4**
  In `test/frame-insets.mjs`, replace the `--sat` invariants with the frame's own:
  - The WebView's top is 0.
  - The first `.page`'s (editor) or `.home-main` first child's (Library) top × dpr is at or below the top bar's
    bottom.
  - The bottom bar's bottom is the screen's bottom.
  - The page clears the bottom bar: `--sab` × dpr plus the WebView's bottom is at or above the bar's top.
  Keep the landscape and back again step: after turning, the content still clears the top bar, whose height follows
  the new status bar.
  Run: `node test/frame-insets.mjs --serial <flip4> --install`
  Expected: all checks pass, and the phone's rotation settings read the same as before the run.
- [ ] **Step 6: Frame off**
  Run: `cd mobile/android && ./gradlew assembleDebug -PsealworksFrame=false --no-watch-fs && cd .. && node test/android.mjs --no-frame`
  Expected: every check passes as in phase 1 (47/47). Rebuild without the flag afterwards.
- [ ] **Step 7: README and commit**
  In `mobile/README.md`'s "Native frame" section, the file table gains the new files and the sentence about phase 1
  becomes "Phase 2a: the top bar, the mode bar or rail and the Library bar are native; the page keeps its sheet,
  menus and dialogs until 2b and 2c."
  ```bash
  git add mobile/android/app/src/main mobile/test/android.mjs mobile/test/frame-insets.mjs mobile/README.md
  git commit -m "feat(android): native top bar, mode bar or rail and Library bar, edge to edge (debug only)"
  ```
