# Android native frame, phase 3a (change events and motion) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In debug builds, the frame learns of the page's changes when they happen rather than every 120ms, and its
native parts move: panels slide and fade between modes, bars and floating controls and snackbars come and go, numbers
roll, and a dialog sheet follows a back swipe.

**Architecture:** `core.js` (shared) reads the page's state on a DOM change, a resize or a colour scheme change,
coalesced to one read per 32ms, with a 1s fallback read, instead of `setInterval(snap, 120)`. On the native side a new
`FrameMotion.kt` holds the springs and the pure functions that pick a motion (`panelMotion`, `countDirection`,
`mergeLeaving`, `predictiveBackScale`). The composables use them through Compose's own animation APIs
(`AnimatedContent`, `AnimatedVisibility`, `Animatable`, `PredictiveBackHandler`). Compose already follows the system's
animator duration scale, so "Remove animations" needs no code of ours.

**Tech Stack:** Kotlin, Jetpack Compose with Material 3 (BOM `2026.03.00`), `androidx.activity:activity-compose`
1.11.0 (`PredictiveBackHandler`), Capacitor 8.6.2, JUnit 4, Playwright (the contract test), `adb`/uiautomator/CDP
(the emulator test).

**Spec:** `docs/superpowers/specs/2026-12-07-android-native-frame-design.md` (Design 9 "Motion", the phase 3 row).
Phase 3 sub-plans:
- 3a, this plan: change events (the 120ms poll goes) and motion.
- 3b: the keyboard next to sheets, TalkBack (the drag handle's actions and dimmed undo/redo deferred from 2b), large
  fonts.
- 3c: rotation and folding on the Flip4, process death and restore, the save that hung in the spike.
- 2d (the signature pad and the page sorter) is still open and doesn't depend on 3a, nor 3a on it.

## Global Constraints

- Branch `claude/android-native-frame-phase3a`, cut from `claude/android-native-frame-phase2c` (PR #5). The PR stacks
  on PR #5.
- `BuildConfig.NATIVE_FRAME` stays as phase 1 set it: on in debug unless `-PsealworksFrame=false`, always off in
  release.
- `web/pdf-editor.html`, `web/native-frame/panel.js` and `overlays.js` don't change. `core.js` changes in Task 1 only,
  and its posts keep their names and shapes (the macOS frame reads them too). The contract test runs in all three
  layouts and must stay green.
- One set of springs, Material 3's standard motion scheme, in `FrameMotion`:
  `spatial = spring(dampingRatio = 0.9f, stiffness = 700f)`, `fastSpatial = spring(0.9f, 1400f)`,
  `effects = spring(1f, 1600f)`, `fastEffects = spring(1f, 3800f)`. Shared axis offsets are 30dp. No tween durations
  of our own, no `delay()` to stage a motion.
- Nothing resizes the WebView frame by frame. A size change of what sits beside the WebView (the bottom bar, the
  rail) is never animated (no `SizeTransform` on it, no animated width or height). What floats over the WebView (the
  top bar, the sheet, floating controls, snackbars, dialog sheets) may animate freely.
- Content that is leaving (a panel, a snackbar) takes no input and is cleared from semantics, so neither a tap nor
  TalkBack reaches what the page has already replaced.
- No new dependency, no download. Everything used is in the BOM or activity-compose 1.11.0.
- Tests drive only `com.falconoon.sealworks.dev`. The emulator test runs only with `--serial emulator-5584`. A setting
  a test changes on the emulator (`animator_duration_scale`) is put back as it was (deleted when it was unset), in a
  `finally`. Nothing in this plan runs on the phone except `frame-insets.mjs` in Task 4.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **A mutation storm.** Rendering pages while zooming or scrolling mutates the DOM many times a second. Expect state
   reads to stay at about 30 a second at most, and an idle page to read about once a second. (Task 1: two checks.)
2. **Switching modes faster than the motion.** Four mode presses inside 400ms. Expect the sheet to settle on the last
   mode's panel alone: one title, the last mode's, no half-faded panel left behind. (Task 2.)
3. **"Remove animations" on.** Expect every change to land at once, with nothing waiting on a motion that never runs.
   (Task 2: the panel check with `animator_duration_scale 0`.)
4. **A bar swap resizing the page per frame.** Library ↔ editor swaps the 72dp Library bar for the 64dp mode bar. Expect
   the page to see at most two resizes, not one per frame. (Task 3: a guard that must keep passing.)
5. **A cancelled back swipe.** A reader starts a back swipe on a dialog sheet and brings it back. Expect the dialog to
   stay open, the page's Back not to run, and the sheet to return to full size. (Task 4.)

---

### Task 1: State on change, not on a 120ms poll

**Files:**
- Modify: `web/native-frame/core.js` (the `setInterval(snap, 120)` line and what starts it)
- Test: `desktop/test/workflows-native-frame.mjs` (the recording `ADAPTER` and new checks in `run()`)

**Interfaces:**
- Consumes: nothing new.
- Produces: the same `state` posts, sooner. No new globals.

- [ ] **Step 1: Write the failing checks.** In `ADAPTER`, push `performance.now()` as each post's fourth field
  (`[name, value, seq, at]`). In `run()`, in the editor, after "panel follows the mode":
  - `state follows a mode press within 50ms`: ten presses alternating `[data-mode-btn=sign]` and `cover` on the
    visible bar, each from `page.evaluate` that notes `t0 = performance.now()` and calls `el.click()`. For each, the
    first `state` post after it whose `mode` is the pressed one; check the largest `at - t0` is under 50.
  - `an idle page reads its state at most once a second`: wrap `window.__pdfe.isCompact` (core.js calls it once per
    read) with a counter, wait 2.5s without input, check the count is at most 3.
  - `scrolling reads the state at most ~30 times a second` (guard, passes before the change): with the same counter,
    scroll `.stage` by 40px every 16ms for 2s; check the count is at most 70.
  - `a colour scheme change arrives without a DOM change` (guard): `page.emulateMedia({ colorScheme: "dark" })`, a
    `state` post with `dark: true` within 300ms; then back to `light`.

- [ ] **Step 2: Run them to verify they fail**

Run: `cd desktop && npm run test:native-frame -- --layout android`
Expected: "within 50ms" and "idle … once a second" FAIL (the poll gives up to 120ms and about 20 reads in 2.5s), the two
guards and every other check pass.

- [ ] **Step 3: Implement in `core.js`.** Drop `setInterval(snap, 120)`. Add `soon()`: one read per 32ms at most, the
  first of a burst at once (a `setTimeout` for what is left of the 32ms since the last read). Call it from:
  - a `MutationObserver` on `document.documentElement` (`subtree`, `childList`, `attributes`, `characterData`) that
    ignores records whose target is inside `.pages` or `#thumbs` and records for `data-nref` (panel.js) or `style` on
    `<html>` (the frame's `--native-*` variables);
  - `resize` on `window`, `change` on `matchMedia("(prefers-color-scheme: dark)")`;
  - start-up: retry every 50ms until `window.__pdfe?.S` and `window.__shellKit` exist, then read once.
  Keep `setInterval(snap, 1000)` as a fallback for page state that no DOM change shows. Update the file's head comment.

- [ ] **Step 4: Run them to verify they pass**

Run: `cd desktop && npm run test:native-frame` (all three layouts).
Expected: every check passes in every layout.

- [ ] **Step 5: Commit**

```bash
git add web/native-frame/core.js desktop/test/workflows-native-frame.mjs
git commit -m "feat(native-frame): the page's state on change, not every 120ms"
```

### Task 2: Motion springs, and panels that slide between modes

**Files:**
- Create: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/FrameMotion.kt`
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/Sheet.kt` (`FrameSheet`),
  `FrameScreen.kt` (pass the state's mode and mode order to `FrameSheet`)
- Test: `mobile/android/app/src/test/java/com/falconoon/sealworks/frame/FrameTest.kt`, `mobile/test/android.mjs`

**Interfaces:**
- Consumes: `FramePanel(side, open, mode, title, nodes)`, `FrameState.mode`, `FrameState.modes`.
- Produces (in `FrameMotion.kt`, used by Tasks 3 and 4):
  - `internal object FrameMotion` with `fun <T> spatial(): SpringSpec<T>`, `fastSpatial<T>()`, `effects<T>()`,
    `fastEffects<T>()` (the springs from Global Constraints) and `val axis: Dp = 30.dp`. Below, `fadeIn(effects)` is
    short for `fadeIn(FrameMotion.effects())`, and so on.
  - `internal data class PanelKey(val side: String, val mode: String, val title: String)` and
    `internal fun FramePanel.key(): PanelKey`.
  - `internal enum class PanelMotion { None, Forward, Backward, Up, Down, Fade }`.
  - `internal fun panelMotion(from: PanelKey?, to: PanelKey, fromMode: String?, toMode: String, order: List<String>): PanelMotion`.

- [ ] **Step 1: Write the failing tests.** `FrameTest`:
  - `aPanelThatStaysPutDoesNotMove`: `from == to` → `None`; `from == null` → `None` (the sheet itself rises).
  - `modePanelsSlideTheWayOfTheModeBar`: lib → lib, `sign` → `pages` in `["sign","cover","pages","check"]` →
    `Forward`; `check` → `cover` → `Backward`.
  - `theSelectionRisesAndSinks`: lib → insp → `Up`; insp → lib → `Down`.
  - `anythingElseFadesThrough`: insp → insp with another title → `Fade`; `ed-side` → `home-side` → `Fade`; lib → lib
    with a mode missing from the order → `Fade`.

  `android.mjs`, in the frame checks with the example document open and the sign panel resting:
  - `frame: fast mode switches settle on the last panel`: find the native mode bar's 가리기, 쪽, 확인 and 서명 in one
    dump, then tap them in that order in a single `adb shell` call (`input tap …; input tap …; …`, no waits), wait
    1.5s, dump: exactly one `frame-sheet` title text, and it is the sign mode's.
  - `frame: with animations removed a panel lands at once`: `settings put global animator_duration_scale 0`, tap 가리기,
    the first dump after the page reports `S.mode === "cover"` (CDP) shows one sheet title, the cover one. Put the
    setting back in a `finally` (delete it when it was `null`).

- [ ] **Step 2: Run them to verify they fail**

Run: `cd mobile/android && JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home" ./gradlew testDebugUnitTest --no-watch-fs`
Expected: FAIL to compile (`panelMotion`, `PanelKey`, `PanelMotion` don't exist). The two emulator checks are guards
for the change in Step 3 and pass before it; run them in Step 4.

- [ ] **Step 3: Implement** `FrameMotion.kt` as in Interfaces, then in `FrameSheet` put the title row and the scrolling
  nodes in `AnimatedContent(targetState = panel, contentKey = { it.key() })` (the drag handle stays outside). The
  content lambda's panel updates in place while the key holds (typing doesn't move anything). The transition comes
  from `panelMotion(previous key, new key, previous mode, state.mode, state.modes.map { it.id })`, remembered across
  changes: `Forward`/`Backward` slide in from ±`FrameMotion.axis` with `fadeIn(effects)` against slide out the other
  way with `fadeOut(fastEffects)`; `Up`/`Down` the same vertically; `Fade` is `fadeIn(effects) + scaleIn(0.92f)`
  against `fadeOut(fastEffects)`; `None` is `EnterTransition.None togetherWith ExitTransition.None`. The scroll state
  moves inside the content lambda (one per key). Leaving content (`transition.targetState != EnterExitState.Visible`)
  gets a `pointerInput` that consumes every event and `clearAndSetSemantics {}`.

- [ ] **Step 4: Run them to verify they pass**

Run: the Step 2 command; then `assembleDebug`,
`cd mobile && npm run sync && git checkout -- android/capacitor.settings.gradle && node test/android.mjs --serial emulator-5584`
Expected: every unit test passes; every emulator check passes, the two new ones included.

- [ ] **Step 5: Commit**

```bash
git add mobile/android/app/src mobile/test/android.mjs
git commit -m "feat(android): panels slide between modes, rise for the selection (debug only)"
```

### Task 3: Bars, floating controls, numbers and snackbars in motion

**Files:**
- Modify: `FrameMotion.kt` (two functions), `FrameScreen.kt` (the bottom bar, the floating controls),
  `Floating.kt` (zoom and page number), `Overlays.kt` (`FrameToasts`)
- Test: `FrameTest.kt`, `mobile/test/android.mjs`

**Interfaces:**
- Consumes: `FrameMotion` (Task 2), `FrameToast(id, text, err, actions)`.
- Produces:
  - `internal fun countDirection(old: String, new: String): Int`: the first whole number in each ("125%" → 125,
    "3 / 10" → 3); 1 when it went up, -1 down, 0 when equal or either has none.
  - `internal data class ShownToast(val toast: FrameToast, val leaving: Boolean)` and
    `internal fun mergeLeaving(shown: List<ShownToast>, now: List<FrameToast>): List<ShownToast>`: `now`'s toasts in its
    order (not leaving, with `now`'s values), each toast of `shown` missing from `now` kept at its old index as
    leaving; a leaving toast that comes back by id is not leaving.

- [ ] **Step 1: Write the failing tests.** `FrameTest`:
  - `numbersRollTheWayTheyChange`: `("100%","125%")` → 1, `("3 / 10","2 / 10")` → -1, `("100%","100%")` → 0,
    `("","5")` → 0, `("맞춤","100%")` → 0.
  - `aLeavingToastKeepsItsPlace`: shown `[a,b,c]`, now `[a,c]` → `[a, b leaving, c]`; then now `[a,c,d]` →
    `[a, b leaving, c, d]`; now `[a,b,c]` → none leaving; now `[]` → all leaving, same order.

  `android.mjs`:
  - `frame: a snackbar leaves when the page's toast does` (guard): add the 2c probe toast (`#t-probe` in `#toasts`),
    wait for its snackbar, then remove it (CDP: `document.getElementById("t-probe").remove()`); `frame-toasts` is gone
    within 1.5s.
  - `frame: a bar swap resizes the page at most twice` (guard, pins Global Constraints): on the Library, CDP adds a
    `resize` counter on `window`; open the example document; after 1.5s the counter is at least 1 and at most 2.
  - `frame: the floating controls come back after a web dialog` (guard): open the page sorter, which isn't mirrored
    (CDP: `document.getElementById("dlg-pages").showModal()`), wait until the floating controls are gone, `close()` it;
    within 1.5s the floating zoom control is on screen again.

- [ ] **Step 2: Run them to verify they fail**

Run: the Task 2 Step 2 unit command.
Expected: FAIL to compile (`countDirection`, `mergeLeaving`, `ShownToast` don't exist). The three emulator checks are
guards (they pass now, and must still pass once things move).

- [ ] **Step 3: Implement.**
  - Bottom bar: `AnimatedContent` keyed on which bar shows (`"mode"`, `"lib"`, none) with fade through
    (`fadeIn(effects)` against `fadeOut(fastEffects)`) and `using null` (no `SizeTransform`). The rail stays as it is.
  - Floating controls: `AnimatedVisibility(floating)` with `fadeIn(effects) + slideInVertically(spatial) { it / 3 }`
    against `fadeOut(fastEffects) + slideOutVertically(fastSpatial) { it / 3 }`; `floatDp` keeps its `onSizeChanged`.
  - Zoom value and page number: `AnimatedContent` on the text, slid vertically by `countDirection` (up when it grows),
    `using SizeTransform(clip = false)`; direction 0 crossfades.
  - Snackbars: `FrameToasts` keeps a `ShownToast` list in `remember`, updated by `mergeLeaving` on each new list. Each
    one sits in `AnimatedVisibility` with a `MutableTransitionState` (enters with `fadeIn(effects) +
    slideInVertically(spatial) { it / 2 }`, leaves with `fadeOut(fastEffects)`); a leaving one is dropped from the list
    once its transition is idle, takes no input and is cleared from semantics. The 2c hold-on-press stays on the ones
    that aren't leaving.

- [ ] **Step 4: Run them to verify they pass**

Run: the Task 2 Step 4 commands.
Expected: every unit test and every emulator check passes.

- [ ] **Step 5: Commit**

```bash
git add mobile/android/app/src mobile/test/android.mjs
git commit -m "feat(android): bars, floating controls, numbers and snackbars move (debug only)"
```

### Task 4: A dialog sheet follows a back swipe

**Files:**
- Modify: `FrameMotion.kt` (one function), `DialogSheet.kt` (`BackHandler` → `PredictiveBackHandler`),
  `mobile/README.md` (phase 3a in the frame paragraph, `FrameMotion.kt` in the file table, the new checks)
- Test: `FrameTest.kt`, `mobile/test/android.mjs`

**Interfaces:**
- Consumes: `FrameMotion` (Task 2), `Frame.backDialog(id)` (2c).
- Produces: `internal fun predictiveBackScale(progress: Float, widthPx: Float, heightPx: Float, maxXPx: Float, maxYPx: Float): Pair<Float, Float>`:
  `(1 - p * min(maxX, w) / w, 1 - p * min(maxY, h) / h)` with `p` clamped to 0..1; `1f` for a side that is 0 wide.
  The sheet uses `maxX = 48.dp`, `maxY = 24.dp` (Material 3's bottom sheet values) and scales about its bottom centre.

- [ ] **Step 1: Write the failing tests.** `FrameTest`:
  - `aBackSwipeShrinksTheSheet`: progress 0 → `(1f, 1f)`; progress 1, 960×1200, max 96×48 → `(0.9f, 0.96f)`;
    progress 0.5 → `(0.95f, 0.98f)`; progress 2 → as 1; width 0 → x is `1f`.

  `android.mjs`, with the save dialog's sheet up (`openSaveDialog({ check: true })`, as in 2c) and a `handleBack` spy:
  - `frame: a dialog sheet shrinks under a back swipe`: `input motionevent DOWN 5 <mid y>`, `MOVE 150 …`,
    `MOVE 300 …`, then dump: `frame-dialog`'s width is at least 10px less than at rest.
  - `frame: a cancelled back swipe leaves the dialog`: from there `MOVE 5 …`, `UP 5 …`; after 1s the dialog is open on
    the page, the spy saw no Back, and `frame-dialog`'s width is back to its rest width (±2px).
  - `frame: a finished back swipe is the page's Back`: `DOWN 5`, `MOVE 150`, `MOVE 400`, `UP 400`; the spy saw one
    Back and the dialog closed. Close the dialog through the page if a check left it open; remove the spy after.

- [ ] **Step 2: Run them to verify they fail**

Run: the Task 2 Step 2 unit command, then `assembleDebug` and the emulator run.
Expected: unit FAIL to compile (`predictiveBackScale` doesn't exist). On the emulator "shrinks under a back swipe"
FAILS (no scale); the cancelled and finished swipes pass (`BackHandler` already gets the commit and no cancel).

- [ ] **Step 3: Implement** in `DialogSheet`: replace `BackHandler { frame.backDialog(id) }` with
  `PredictiveBackHandler { events -> … }`: each event's `progress` goes to an `Animatable(0f)` (`snapTo`); when the flow
  completes, `frame.backDialog(id)` and then animate back to 0 with `FrameMotion.spatial` (the page may refuse, as
  여러 개 does while it runs, and the sheet must be whole again); on cancellation, animate back to 0 and rethrow. The
  `ModalBottomSheet`'s `modifier` gets `graphicsLayer { scaleX; scaleY; transformOrigin = TransformOrigin(0.5f, 1f) }`
  from `predictiveBackScale` and the sheet's measured size. Back as a key (no swipe) keeps working: the flow completes
  with no events. Then update `mobile/README.md`.

- [ ] **Step 4: Run them to verify they pass**

Run: the unit command; `assembleDebug` and the emulator run; `cd desktop && npm run test:native-frame`; a frame-off
build for regression: `./gradlew assembleDebug -PsealworksFrame=false` and
`node test/android.mjs --serial emulator-5584 --no-frame`, then rebuild the frame-on APK. On the Galaxy Z Flip4 only:
`node test/frame-insets.mjs` (install -r, never `android.mjs`).
Expected: every run passes; frame-insets restores rotation (`accelerometer_rotation` 0, `user_rotation` 0); the
emulator's `animator_duration_scale` is as it was before the run.

- [ ] **Step 5: Commit**

```bash
git add mobile/android/app/src mobile/test/android.mjs mobile/README.md
git commit -m "feat(android): a dialog sheet follows a back swipe (debug only)"
```
