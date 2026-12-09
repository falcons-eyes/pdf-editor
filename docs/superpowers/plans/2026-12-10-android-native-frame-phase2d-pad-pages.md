# Android native frame, phase 2d (the signature pad and the page sorter) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In debug builds, the frame draws the page's last two web dialogs natively: drawing a signature (`#dlg-draw`)
and 쪽 정리 (`#dlg-pages`). After 2d every page dialog but the file browser (`dlg-files`) is a native sheet.

**Architecture:** The shared scripts already post both: `panel.js` turns the pad into a `pad` node (its picture, size,
hint, ink and width) and the page list into a `pages` node (one `page` per card: thumbnail, number, a dot for pages
with items, aspect ratio, and its move, rotate and delete buttons), and `overlays.js` defines `__shellPad(ref, phase,
x, y)` and `__shellPageDrop(fromRef, toRef, before)`. 2d adds the two ids to the Android adapter's mirror list and
draws the two nodes in Compose, porting the spike's `PadAndPages.kt`: the finger's points go to the page's canvas as
pointer events (the page smooths, keeps and saves the strokes), the stroke being drawn is painted natively until the
page's picture arrives, and a long press then drag on a page card becomes the page's own drag and drop.

**Tech Stack:** Kotlin, Jetpack Compose with Material 3 (BOM `2026.03.00`), Capacitor 8.6.2, JUnit 4 with `org.json`,
Playwright (the contract test), `adb`/uiautomator/CDP (the emulator test).

**Spec:** `docs/superpowers/specs/2026-12-07-android-native-frame-design.md` (Design 2, 7, 8 and the phase 2 row: "signature
pad, page sorter").

Phase 2 sub-plans: 2a (PR #3) the chrome; 2b (PR #4) the sheet and floating controls; 2c (PR #5) menus, dialog sheets,
snackbars; 2d, this plan. Phase 3 (3a, 3b, 3c) went first; 2d stacks on 3c.

## Global Constraints

- Branch `claude/android-native-frame-phase2d`, cut from `claude/android-native-frame-phase3c`. The PR stacks on 3c's.
- `BuildConfig.NATIVE_FRAME` stays as it is: on in debug unless `-PsealworksFrame=false`, always off in release.
- `web/pdf-editor.html` and the shared scripts (`web/native-frame/*.js`) don't change. The adapter's mirror list is
  the only web change: it becomes the shared default, the 14 ids (`dlg-save`, `dlg-move`, `dlg-text`, `dlg-form`,
  `dlg-many`, `dlg-verify`, `dlg-sealer`, `dlg-hidden`, `dlg-about`, `dlg-licenses`, `dlg-draw`, `dlg-pages`,
  `dlg-find`, `dlg-kit`). `dlg-files` stays the page's own.
- Everything native does goes through the page: a pad point is `__shellPad`, a card button is `Frame.act(ref,
  "click")`, a drop is `__shellPageDrop`. The page's picture (`src`) replaces the native stroke when it arrives.
- Labels and the ink come from the page (Design 7): the hint, the card buttons' labels (as content descriptions), the
  page number, the pad's ink colour and width. Four new drawables for the card buttons, hand-written 24dp stroke paths
  in the page's stroke style (stroke 2, round caps and joins): `ic_pg_up` `M12,19 V5 M6,11 L12,5 L18,11`,
  `ic_pg_down` `M12,5 V19 M6,13 L12,19 L18,13`, `ic_pg_rot` `M20,12 A8,8 0 1,1 17.7,6.3 M20,4 V9 H15`,
  `ic_pg_del` `M5,7 H19 M10,7 V5 H14 V7 M7,7 L8,20 H16 L17,7`. No new dependency (no icons-extended), no download.
- The pad is white with the page's ink in light and dark, as the page's canvas is (the saved signature is ink on
  white).
- Accessibility (Design 8): `panel.js` posts no label for the pad, so the pad's content description is the dialog's
  title (`FrameDialog.title`, the page's `draw.title`) and its test tag `frame-pad`; a page card's thumbnail carries the
  card's `alt` (the page's own aria-label), every card button its `label`.
- The pad draws the page's dashed baseline (`#c9cfdb`, 56 CSS px above the bottom, 24 px in from each side) so a
  signature sits where it does on the web pad.
- Tests drive only `com.falconoon.sealworks.dev`; the emulator test runs only with `--serial emulator-5584`.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **A vertical stroke on the pad.** The dialog is a bottom sheet that follows a downward drag. Expect the stroke drawn
   and the sheet to stay where it is. (Task 1: "a stroke on the native pad is the page's", which draws downward.)
2. **Two moves in a row.** The page redraws its cards after every move, with new refs. Expect a second drag right after
   the first to move the page it shows, not a stale one. (Task 2: "a long press and drag moves a page", twice.)
3. **Undo and Clear in the pad's foot.** Expect the native pad to show the page's picture after each (one stroke fewer,
   then blank). (Task 1: the pad check presses both.)
4. **Dark mode.** Expect the pad white with dark ink, not a dark pad the ink disappears into. (Task 1 unit:
   `padInkFollowsThePage`; Task 1 emulator check runs once with the night mode on.)
5. **A button the page disables.** The first page's "move up" and the last page's "move down" are disabled. Expect
   them disabled natively too. (Task 2: "the page sorter's cards".)

---

### Task 1: The signature pad

**Files:**
- Modify: `mobile/src/android-frame.js` (the mirror list), `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/Frame.kt`
  (`pad`), `Panel.kt` (route `pad`), `DialogSheet.kt` (no sheet drag over the pad)
- Create: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/PadAndPages.kt` (`SignaturePad`)
- Test: `FrameTest.kt`, `desktop/test/workflows-native-frame.mjs`, `mobile/test/android.mjs`

**Interfaces:**
- Produces: `Frame.pad(ref: String, phase: String, x: Float, y: Float)` runs
  `window.__shellPad && window.__shellPad(<quoted ref>,"<phase>",<x>,<y>); void 0` (phase `down`, `move` or `up`; x and
  y in the canvas's CSS pixels, two decimals). `@Composable SignaturePad(frame: Frame, node: PanelNode)`.

- [ ] **Step 1: Write the failing tests.**
  - Unit: `padSendsPointsToThePage` (`pad("r7","move",10.5f,20f)` runs a script containing `__shellPad("r7","move",10.5,20.0)`
    or `…,10.5,20)`; assert on `"r7","move",10.5`), `padInkFollowsThePage` (`cssColor("rgb(20, 40, 160)")` is
    `Color(20,40,160)`; a null colour falls back to near-black `0xFF1A1A1A`, never the theme's `onSurface`).
  - Contract, android adapter: `the adapter mirrors the signature pad and the page sorter` (its `__frameConfig.mirror`
    holds `dlg-draw` and `dlg-pages`), and `the pad is a node in the mirrored dialog` (open `#dlg-draw`; the `dialog`
    post's body holds a `pad` node with `ref`, `num` > 0 and `max` > 0).
  - Emulator: replace "frame: a web dialog from the sheet" (it opened `#dlg-draw` as the web dialog it was) with the
    same flow against `dlg-files`, the one dialog still the page's. Add
    `frame: the signature pad is a native sheet, and a stroke on it is the page's`: from the sheet's 직접 서명, the
    native sheet titled `draw.title` is up and `#dlg-draw` is `inert`; a downward `input swipe` across the native pad
    (uiautomator: resource-id `frame-pad`) leaves ink in the page's canvas (some pixel not white,
    read with `getImageData`) and the dialog sheet's top where it was (±8px); native 실행 취소 (`draw.undo`) leaves the
    canvas blank again; a second stroke, then the native foot's primary button places a signature (`S.overlays` + 1) and
    the sheet goes. Run it once more with `cmd uimode night yes` (put back with `cmd uimode night no` in a finally): the pad's centre pixel in a
    screenshot is white.
- [ ] **Step 2: Run them.** Expected: FAIL (no `pad`, the mirror list lacks both ids, `#dlg-draw` is a web dialog).
- [ ] **Step 3: Implement.** The adapter's list becomes the shared default (or the `__frameConfig` line goes, leaving
  the default: decide by which keeps `dlg-files` out, and ledger it). `SignaturePad` ports the spike's, with
  `frame.pad` for `shell.run`, `Thumb` (made `internal`) and `cssColor` from `Panel.kt`, the hint over a blank pad, and the content description
  from the node's label. `DialogSheet` turns `sheetGesturesEnabled` off while its body holds a `pad` node (if the BOM's Material 3 lacks that
  parameter, the pad consumes its pointer events before the sheet's nested scroll sees them: ledger which).
- [ ] **Step 4: Run everything.** Unit, contract, `android.mjs` twice, and the frame-off run. Expected: all green.
- [ ] **Step 5: Commit** `feat(android): the signature pad is native (debug only)`.

### Task 2: The page sorter

**Files:**
- Modify: `Frame.kt` (`pageDrop`), `Panel.kt` (route `pages`), `DialogSheet.kt` (no sheet drag while a card is lifted),
  `PadAndPages.kt` (`PageGrid`)
- Create: `mobile/android/app/src/main/res/drawable/ic_pg_up.xml`, `ic_pg_down.xml`, `ic_pg_rot.xml`, `ic_pg_del.xml`
- Test: `FrameTest.kt`, `mobile/test/android.mjs`, `mobile/README.md`

**Interfaces:**
- Consumes: Task 1's mirror list.
- Produces: `Frame.pageDrop(from: String, to: String, before: Boolean)` runs
  `window.__shellPageDrop && window.__shellPageDrop(<from>,<to>,<before>); void 0`.
  `@Composable PageGrid(frame: Frame, items: List<PanelNode>)`.

- [ ] **Step 1: Write the failing tests.**
  - Unit: `pageDropRunsThePageDrop` (`pageDrop("a","b",true)` runs a script containing `__shellPageDrop("a","b",true)`).
  - Emulator, on the example document (two pages) after adding one (the sorter's own add-PDF is a file panel, so add
    with `__pdfe` the way the 쪽 checks already do, or open a three-page fixture through the `VIEW` flow):
    - `frame: the page sorter's cards`: from 쪽's 쪽 정리, a native sheet with one card per page, each with the page's
      number and four buttons named by the page; the first card's move-up and the last card's move-down are disabled.
    - `frame: a card's buttons act on the page`: the second card's rotate turns that page (its rotation in `S.pages`
      changes by 90); delete on the last card removes a page (`S.pages.length` − 1, then undo through the page).
    - `frame: a long press and drag moves a page`: `input draganddrop` (duration 1500ms) from the first card to the
      right half of the last moves page 1 to the end (the page's page order); done twice in a row (Review Focus 2).
  - Update the two `dlg-pages` checks that held it open as a web dialog (mode held, then closed): they now find the
    native sheet.
- [ ] **Step 2: Run them.** Expected: FAIL.
- [ ] **Step 3: Implement.** `PageGrid` ports the spike's, with the four drawables for its icon buttons, `frame.act`
  for a tap on a thumbnail or a button, `frame.pageDrop` for a drop, and a state the dialog sheet reads to turn its drag
  off while a card is lifted.
- [ ] **Step 4: README.** 2d: both dialogs native, how the pad hands points to the page, the drag.
- [ ] **Step 5: Run everything.** Unit, contract, `android.mjs` twice, the frame-off run. Expected: all green.
- [ ] **Step 6: Commit** `feat(android): the page sorter is native (debug only)`.
