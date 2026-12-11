# Android native frame, phase 4: tests and the screenshot set — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The device tests read the native frame where it replaced the page's controls, the emulator suite stops leaving
files behind, and a fresh screenshot set of the native frame replaces the spike's.

**Architecture:** Tests keep CDP for the document (what is on which page) and read the frame through `uiautomator`
(the frame's test tags and the names TalkBack reads), as `android.mjs` already does since 2a. A new script takes the
screenshot set from a cleared app state on the emulator.

**Tech Stack:** Node test scripts over adb and CDP, `uiautomator dump`, `screencap`, macOS `sips` for crop and resize.

**Spec:** `docs/superpowers/specs/2026-12-07-android-native-frame-design.md` (the phase 4 row: "keep CDP for document
checks and add a native layer … Update `device-touch.mjs`; re-take the screenshot set (the spike's clean-state
script)").

## Global Constraints

- Tests drive only `com.falconoon.sealworks.dev`. `android.mjs` and the screenshot script run on the emulator only
  (`--serial emulator-5584`); `device-touch.mjs` may run on a phone, so it changes nothing outside the debug app.
- Settings a script changes (`cmd uimode night`, `wm size`, rotation) are restored in a `finally`.
- No new dependencies. Images are cropped and resized with `sips` (macOS), as the spike's were.
- The screenshots show only the app's own example documents: no personal information, no status bar.
- The shared scripts (`web/native-frame/*.js`) and `web/pdf-editor.html` don't change.

## Review Focus

1. **`device-touch.mjs` on a build without the frame.** Expect every check it had before to run as before.
2. **A label in either language.** `device-touch.mjs` sets Korean; the page may still answer in English for a moment.
   Expect the checks to find the item's actions by the page's own word (`t("insp.move")`), not a fixed string.
3. **A run that fails half way.** Expect the night mode and the window size back as they were, and the files the run
   saved gone from Download.
4. **Dark screenshots.** Expect the page and the frame both dark (the page follows the system), not a dark frame
   around a light page.
5. **The cover size.** Expect the frame's narrow layout at 260×512dp (the Flip4 cover screen), not a clipped wide one.

---

### Task 1: `device-touch.mjs` reads the frame

**Files:**
- Modify: `mobile/test/device-touch.mjs`
- Modify: `mobile/README.md` (the device-touch paragraph)

**Interfaces:**
- Produces: `uiNodes()` and `frameOn` in `device-touch.mjs` (a copy of `android.mjs`'s `uiNodes`, not an import: the
  scripts stay standalone).

- [ ] **Step 1: Write the failing checks.** With the frame on (`documentElement.classList.contains("native-shell")`):
  - `touch and hold opens the item's actions, with Move to page`: the native menu (`frame-menu`) lists `t("insp.move")`.
  - `menu rows are at least 44 CSS px tall`: the native menu's rows, in px / dpr.
  - `mode bar, undo/redo and 완료 buttons are at least 44 CSS px tall`: the native mode bar's tabs, the floating
    undo and redo and the top bar's 완료, by their names, in px / dpr.
  - `while dragging: quick actions step aside, the page number shows`: no `frame-selbar` in the dump while a finger
    holds the item; the page number as before.
  - `Move to page dialog open`: tapping the native menu row opens `frame-dialog` with `#dlg-move` open in the page.
  Without the frame each check reads the page as before, with `t("insp.move")` instead of the Korean string.
- [ ] **Step 2: Run on the emulator with the frame on.** `node test/device-touch.mjs --serial emulator-5584`.
  Expected: FAIL on the menu checks (as now, 16/18).
- [ ] **Step 3: Implement** the frame branch of each check.
- [ ] **Step 4: Run with the frame on and with a frame-off build** (`-PsealworksFrame=false`, `--install`).
  Expected: all pass both ways.
- [ ] **Step 5: README, commit** `test(android): device-touch reads the native frame`.

### Task 2: the emulator suite cleans up after itself

**Files:**
- Modify: `mobile/test/android.mjs`

- [ ] **Step 1: Write the failing check** `files: the run leaves nothing in Download`, at the end of the run: the names
  the run saved (`real_saf_*`, `keep_*`) are gone from `/sdcard/Download`.
- [ ] **Step 2: Run.** Expected: FAIL (twenty `real_saf_*.pdf` from earlier runs are there now).
- [ ] **Step 3: Implement.** Record every file the run saves through a real panel and delete those names (and earlier
  runs' `real_saf_*` and `keep_*`) at the end, in `main`'s `finally`, so a failed run cleans up too.
- [ ] **Step 4: Run the whole suite.** Expected: all pass, Download holds none of the run's names.
- [ ] **Step 5: Commit** `test(android): the emulator run leaves no saved files behind`.

### Task 3: the native frame's screenshot set

**Files:**
- Create: `mobile/test/frame-shots.mjs`
- Create: `mobile/screenshots/frame/*.png` (36 images), `mobile/screenshots/frame/README.md`
- Modify: `mobile/README.md` (a line on the set)

**Interfaces:**
- Consumes: the frame's test tags (`frame-*`) and the page's `__pdfe` (`loadSample`, `openPagesDlg`, `openSheet`).

- [ ] **Step 1: The script.** `node test/frame-shots.mjs --serial emulator-5584 [--out dir]`: clears the debug app
  (`pm clear com.falconoon.sealworks.dev`), then for each of light and dark (`cmd uimode night`) and each of the
  phone size and the cover size (`wm size` 683x1344 at the emulator's 420dpi is 260×512dp) takes the spike's nine
  scenes: `home`, `editor-sign`, `done-menu`, `save-sheet`, `saved-snackbar`, `inspector`, `signature-pad` (one wave
  drawn with `input swipe`), `page-sorter`, `cover-mode`. Each is `screencap`, the status bar cropped off, halved with
  `sips`; names as the spike's (`<scene>-<light|dark>.png`, `cover-screen-<scene>-…`). Night mode and window size are
  restored in a `finally`. Each scene waits for its frame tag before the capture and fails the run if it never shows.
- [ ] **Step 2: Run it.** Expected: 36 images; the script prints each scene and exits 0.
- [ ] **Step 3: Look at every image.** Dark scenes dark throughout; cover scenes in the narrow layout; no personal
  information; nothing half-animated.
- [ ] **Step 4: README** for the set (what each scene shows, how it was taken), and a line in `mobile/README.md`.
- [ ] **Step 5: Commit** `docs(android): the native frame's screenshot set`.
