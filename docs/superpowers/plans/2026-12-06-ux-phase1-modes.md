# UX overhaul phase 1 (the editor in four modes) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the editor's ⋮ menu, desktop tool strip and phone bottom bar with four modes (서명·도장 / 가리기 / 쪽 / 점검), one panel per mode, and one 완료 button, identical in name, order and icon on phone and desktop.

**Architecture:** All work is in the one page `web/pdf-editor.html`. A new `S.mode` drives a desktop segmented control (`#mode-switch`, in `#tb-editor`) and a phone bottom bar (`#mode-bar`), and an attribute `data-panel` on `#ed-side` shows that mode's section. On the desktop `#ed-side` is the right panel; on the phone it's the existing bottom sheet, which gains a peek height. Existing commands (`startCover`, `openFind`, `openKit`, `openPagesDlg`, `openSaveDialog`, `openFormDialog`, `openMany`, `placeSlot`, `openKiosk`, `openHiddenDialog`, `openVerify`) are called from their new homes unchanged.

**Tech Stack:** plain JS/CSS in one HTML page; Playwright workflow tests (`desktop/test/workflows-*.mjs`) driving `web/dev_server.py` in a desktop window (1440×900) and an Android-sized window (412×880, touch); the Flip4 device tests in `mobile/test/`.

**Spec:** `docs/superpowers/specs/2026-12-06-ux-overhaul-design.md` (approved 2026-12-06). This plan covers its phase 1 only; phases 2–6 get their own plans once this ships.

## Global Constraints

- One page, every platform: desktop (Electron) and Android (Capacitor) run `web/pdf-editor.html`; no new native code.
- Compact layout switch stays `@media (max-width: 879px), (pointer: coarse) and (max-height: 520px)` (`isCompact()`).
- Every new string is a `STR` entry `["한국어", "English"]`, used through `t()` / `data-i18n*`; no hard-coded text.
- Mode names, order and icons are identical on phone and desktop: 서명·도장 / 가리기 / 쪽 / 점검 ("Sign & stamp" / "Cover" / "Pages" / "Check").
- Seal-only entries (`.seal-only`, `S.seal`) stay hidden where `S.seal` is unset.
- Every current keyboard shortcut keeps working (⌘S save, ⌘Z/⇧⌘Z, zoom keys, ⌘O on home, ⌘\ rail, ⌥⌘\ side).
- No change to PDF output, sealing, OCR, find logic, Library storage or the write allowlist.
- On the Flip4 (R3CT80TPMNV) use only `com.falconoon.sealworks.dev`; never touch `/Applications/Sealworks.app`; never commit `.claude/launch.json`.
- A test changes only because a command moved; each commit message lists the selectors it re-pointed.

## Review Focus

1. **An example document (`S.doc.isSample`, no `S.rec`)**: switching mode must work and must not throw on persisting `S.rec.mode`. → Task 1 test "sample: mode switch without a record".
2. **The narrowest phone (360 px) in English**: four labels ("Sign & stamp" is longest) fit the mode bar without overflow or wrapping. → Task 1 test "mode bar fits at 360 px".
3. **A landscape phone** (`pointer: coarse and max-height: 520px`): the mode bar plus a peek sheet leaves at least 40% of the stage visible. → Task 2 test "landscape: stage keeps 40%".
4. **Leaving 가리기 while drawing** (mode switch, back to Library, opening a dialog): the cover-draw state and its cursor never stick. → Task 3 test "cover draw stops when leaving 가리기".
5. **A selected item while switching mode**: the selection and `#sel-bar` survive the switch on the phone, and the inspector stays at the top of the panel on the desktop. → Task 2 test "selection survives a mode switch".

---

## File map

- Modify `web/pdf-editor.html`
  - markup: `#tb-editor` (lines ~1171–1195: drop `.tb-pages` and `.tb-forms` groups, add `#mode-switch`, `#btn-done`), titlebar (`#btn-export` and editor `#btn-open`/`#btn-more` out of the editor), `#ed-side` (~1275: add `data-panel` and four `.mp` sections), after `#bottombar` (~1307: add `#mode-bar` and `#fab-undo` group).
  - CSS: compact block (~918–1160) for `#mode-bar`, `#fab-undo`, sheet peek; desktop panel rules for `[data-panel]`.
  - JS: new "modes" block next to the sheet code (~3663); `showEditor`/`showHome` (~3343–3360); `openSheet` (~3679) gains a peek height and mode title; `moreItems` (~3625) loses its editor branch; `startCover`/`stopCoverDraw` (~6434) follow the mode; `STR` gains the keys below; `window.__pdfe` (~11639) exposes `setMode`, `MODES`.
- Create `desktop/test/workflows-modes.mjs`: scaffold copied from `desktop/test/workflows-move.mjs` lines 1–80 (server, fixtures, `openPage`), port 4509, shots to `test/out/workflows-modes`.
- Modify tests that reach moved commands: `desktop/test/workflows-{pages,ocr,before-send,forms,kiosk,move}.mjs`, `mobile/test/android.mjs`, `mobile/test/device-touch.mjs`.

## New strings (`STR`)

| key | 한국어 | English |
|---|---|---|
| `mode.label` | 편집 모드 | Editing mode |
| `mode.sign` | 서명·도장 | Sign & stamp |
| `mode.cover` | 가리기 | Cover |
| `mode.pages` | 쪽 | Pages |
| `mode.check` | 점검 | Check |
| `mp.sign.h` | 무엇을 넣을까요? | What goes on the page? |
| `mp.fields.h` | 상대에게 받을 칸 | Fields for others |
| `mp.forms.h` | 저장한 서식 | Saved forms |
| `mp.cover.box` | 상자 놓기 | Place a box |
| `mp.cover.draw` | 쪽 위를 끌어서 가릴 곳을 그리세요. | Drag on the page to draw what to cover. |
| `mp.pages.open` | 쪽 정리… | Arrange pages… |
| `mp.verify` | 받은 PDF 봉인 확인… | Check a PDF's seal… |
| `done.btn` | 완료 | Done |
| `done.label` | 저장과 내보내기 | Save and export |

Existing keys reused for the other panel buttons: `find.menu`, `kit.menu`, `pre.menu`, `ks.add.sign`, `ks.add.check`, `ks.add.photo`, `ks.start`, `form.useOne`, `form.saveAs`, `form.many`, `export.btn`, the pages dialog's add-from-PDF / add-from-images labels (`#pg-add-pdf`, `#pg-add-img` text keys), and the hidden-text dialog title key.

---

### Task 1: Mode state, mode switch and mode bar

**Files:**
- Modify: `web/pdf-editor.html` (markup in `#tb-editor`, new `#mode-bar` after `#bottombar`, CSS, JS modes block, `showEditor`, `__pdfe`)
- Create: `desktop/test/workflows-modes.mjs`

**Interfaces:**
- Produces: `const MODES = ["sign", "cover", "pages", "check"]`; `S.mode` (one of `MODES`); `setMode(mode: string, { open = true } = {}): void`: sets `S.mode`, writes `S.rec.mode` and calls `persistDocs()` when `S.rec` exists, updates `aria-current="true"` on `[data-mode-btn=<mode>]` in both `#mode-switch` and `#mode-bar`, sets `#ed-side` `data-panel=<mode>`, and calls `onModeChange(prev, mode)` hooks (Task 3 registers one); `S.pendingMode` (set by a caller before opening a document; consumed once by `showEditor`).
- `showEditor()` picks `S.pendingMode ?? S.rec?.mode ?? "sign"`, clears `S.pendingMode`, then `setMode(m, { open: false })`.

- [ ] **Step 1: Write the failing tests** in `desktop/test/workflows-modes.mjs` (both modes, `run(mode, browser)` as in workflows-move):
  - `"mode switch: four modes in order"`: desktop: `#mode-switch [data-mode-btn]` data values equal `["sign","cover","pages","check"]`; android: same for `#mode-bar [data-mode-btn]`; the other one is not visible.
  - `"opens in 서명·도장"`: after opening `six.pdf`, `S.mode === "sign"` and `[data-mode-btn=sign]` has `aria-current="true"`.
  - `"mode is remembered per document"`: click `[data-mode-btn=cover]`, `showHome()`, reopen the record (`openRecord`), expect `S.mode === "cover"`; open a second PDF (`~/Documents/two.pdf`, added to `makeHome`), expect `"sign"`.
  - `"sample: mode switch without a record"`: `await loadExample("freelance")`, click `[data-mode-btn=pages]`, expect `S.mode === "pages"` and no page errors.
  - `"mode bar fits at 360 px"` (android only): `page.setViewportSize({ width: 360, height: 780 })`, English: every `#mode-bar [data-mode-btn]` has `scrollWidth <= clientWidth` and a single text line (`getClientRects().length` of its label ≤ 1), each button ≥ 48 px tall.
- [ ] **Step 2: Run** `cd desktop && node test/workflows-modes.mjs`: Expected: FAIL on "four modes in order" (no `#mode-switch`).
- [ ] **Step 3: Implement** markup (`<nav id="mode-switch" class="seg" data-i18n-label="mode.label">` with four `<button data-mode-btn="…" type="button">` icon + `data-i18n` label; `<nav id="mode-bar" class="mode-bar" data-i18n-label="mode.label">` with the same four), the icons from the mockup (pen stroke, cover bar, two pages, shield-check) drawn on the existing 16-unit grid, CSS (`#mode-bar` hidden unless compact and `[data-view=editor]`; in compact it takes grid-row 3 with safe-area padding, the active item gets `--accent-soft` pill and `--accent` text), the modes block, `showEditor` change, `__pdfe.setMode`/`__pdfe.MODES`, and the `STR` keys in the table above.
- [ ] **Step 4: Run** `node test/workflows-modes.mjs`: Expected: all Task 1 checks `ok` in desktop and android.
- [ ] **Step 5: Commit** `git add web/pdf-editor.html desktop/test/workflows-modes.mjs && git commit -m "editor: four modes with a switch on the desktop and a bar on the phone"`

### Task 2: One panel per mode (right panel / bottom sheet with a peek height)

**Files:**
- Modify: `web/pdf-editor.html` (`#ed-side` sections, CSS for `[data-panel]`, `openSheet`/`setSheetH`/`syncSheetTitle`, mode-bar click handler)
- Test: `desktop/test/workflows-modes.mjs`

**Interfaces:**
- Consumes: `setMode`, `S.mode` (Task 1).
- Produces: sections `#mp-sign` (wraps the existing `.sec-lib`, then `#mp-fields` with buttons `#mp-slot-sign`, `#mp-slot-check`, `#mp-slot-photo`, `#mp-kiosk`, then `#mp-forms` listing up to 6 saved forms as buttons calling `applyForm(f)`), `#mp-cover` (`#mp-cover-box`, `#mp-find`, `#mp-kit`, and `#mp-cover-hint` text), `#mp-pages` (`#mp-pages-add-pdf`, `#mp-pages-add-img`, `#mp-pages-open`), `#mp-check` (`#mp-presend`, `#mp-hidden`, `#mp-verify.seal-only`). `#inspector` stays first in `#ed-side` and shows whenever an item is selected (desktop) or when `data-mode="insp"` (phone, from `#sb-adjust`). `sheetPeek(side): number` = the sheet head plus the first row of the active section, at least 168 px.
- Phone behaviour: tapping a `#mode-bar` button calls `setMode(m)` then `openSheet("editor", "lib")` at `sheetPeek`; tapping the already-active button closes the sheet (`closeSheet()`); the sheet title (`#ed-sheet-title`) shows `t("mode." + S.mode)` unless `data-mode="insp"`. The grip cycles peek → half → full → peek.

- [ ] **Step 1: Write the failing tests:**
  - `"each mode shows its own panel"`: for each mode, after selecting it (desktop: click; android: tap, sheet opens), exactly one of `#mp-sign, #mp-cover, #mp-pages, #mp-check` is visible and it is `#mp-<mode-section>`.
  - `"every former ⋮ command has a home"`: for these ids, entering the named mode makes the id visible: sign → `#mp-slot-sign #mp-slot-check #mp-slot-photo #mp-kiosk`; cover → `#mp-cover-box #mp-find #mp-kit`; pages → `#mp-pages-add-pdf #mp-pages-add-img #mp-pages-open`; check → `#mp-presend #mp-hidden` (+ `#mp-verify` when `S.seal`).
  - `"panel buttons run the old commands"`: `#mp-find` opens the find dialog (`findDlg.open` via `__pdfeSend`), `#mp-pages-open` opens `#dlg-pages`, `#mp-presend` opens `#dlg-save` with the check section, `#mp-hidden` opens `#dlg-hidden`, `#mp-kit` opens the kit dialog; each closed with Escape before the next.
  - `"phone: tap the active mode closes the sheet"` (android): tap `[data-mode-btn=cover]`: `SHEET.side` is `#ed-side` and its height ≈ `sheetPeek` (±4 px); tap it again: `SHEET.side === null`.
  - `"selection survives a mode switch"`: place `S.samples[0]` with `placeAsset`, select it, switch to pages and back: `S.sel` unchanged; android: `#sel-bar` visible when the sheet is closed; desktop: `#inspector` visible and above the mode section (`compareDocumentPosition`).
  - `"landscape: stage keeps 40%"` (android, viewport 880×412): with the cover sheet at peek, visible stage height (stage rect minus sheet overlap) ≥ 0.4 × viewport height.
- [ ] **Step 2: Run** `node test/workflows-modes.mjs`: Expected: FAIL on "each mode shows its own panel".
- [ ] **Step 3: Implement** the four sections (labels from the `STR` table; buttons `.btn wide` with the existing icons `PICONS.find`, `PICONS.cover`, `KICONS.*`, `FICONS.*`, and the SVG now inside `#btn-pages`, moved with it), the `[data-panel]` CSS (`#ed-side:not([data-panel=sign]) #mp-sign { display:none }` and likewise), the saved-forms list rendered from `FORMS.list` after `loadForms()` whenever the sign panel shows, `sheetPeek` and the three-stop grip, and the mode-bar tap handler. `#mp-cover-hint` shows `t("mp.cover.draw")` only when not `isTouch()`.
- [ ] **Step 4: Run** `node test/workflows-modes.mjs`: Expected: all Task 1–2 checks `ok`.
- [ ] **Step 5: Commit** `git add web/pdf-editor.html desktop/test/workflows-modes.mjs && git commit -m "editor: one panel per mode, a peek-height sheet on the phone"`

### Task 3: 가리기 is a mode (drag to cover with a mouse, place a box by touch)

**Files:**
- Modify: `web/pdf-editor.html` (`startCover`, `stopCoverDraw`, the `#btn-cover` listener, an `onModeChange` hook, `showHome`)
- Test: `desktop/test/workflows-modes.mjs`

**Interfaces:**
- Consumes: `setMode`, the `onModeChange(prev, next)` hook list (Task 1), `#mp-cover-box` (Task 2).
- Produces: entering `cover` with a mouse (`!isTouch()`) sets `COVER.drawing = true` and `stage.classList` `cover-draw` without the long toast (the panel hint replaces it); leaving `cover`, `showHome()`, or any `dialog.showModal()` while drawing calls `stopCoverDraw()`. `#mp-cover-box` calls `placeCover()` on touch and toggles drawing on desktop. `#btn-cover` is removed; `startCover(e)` stays for `#mp-cover-box`.

- [ ] **Step 1: Write the failing tests:**
  - `"desktop: 가리기 draws by dragging"`: enter cover, drag from (page1.left+100, top+200) to (+300, +240): one new overlay with `cover` set and `w > 150`; switch to sign: `stage.classList.contains("cover-draw") === false`.
  - `"cover draw stops when leaving 가리기"`: desktop: enter cover; then (a) `showHome()`, (b) re-enter cover and open `#mp-pages-open`'s dialog after switching, (c) re-enter cover and click `[data-mode-btn=check]`; after each, `COVER.drawing === false` (expose `COVER` on `__pdfe`) and no `cover-draw` class.
  - `"phone: 상자 놓기 places a box in view"` (android): enter cover, tap `#mp-cover-box`: one cover overlay on `S.cur`, selected, sheet closed; a one-finger swipe on the page scrolls the stage (scrollTop changes) and adds no overlay.
- [ ] **Step 2: Run** `node test/workflows-modes.mjs`: Expected: FAIL on "desktop: 가리기 draws by dragging".
- [ ] **Step 3: Implement** the hook, the `showModal` guard (one wrapper used by the dialogs' open helpers, or a `toggle` listener on each `dialog` element), and the `#btn-cover` removal.
- [ ] **Step 4: Run** `node test/workflows-modes.mjs` and `node test/workflows-pages.mjs --mode desktop` (cover boxes section): Expected: all `ok` except checks that still click `#btn-cover` (re-pointed in Task 5).
- [ ] **Step 5: Commit** `git add web/pdf-editor.html desktop/test/workflows-modes.mjs && git commit -m "cover: being in 가리기 draws with a mouse; a finger places a box"`

### Task 4: 완료, and the editor sheds ⋮, the tool strip and the bottom bar

**Files:**
- Modify: `web/pdf-editor.html` (titlebar markup and CSS, `moreItems`, `showEditor`/`showHome`, `#fab-undo` group, `syncSelBar` offsets, keyboard ⌘S target)
- Test: `desktop/test/workflows-modes.mjs`

**Interfaces:**
- Consumes: modes and panels (Tasks 1–3).
- Produces: `#btn-done` (`.btn.primary`, text `t("done.btn")`, in the titlebar, shown only in the editor on both layouts) opening `openMenu(doneItems(), { anchor, label: t("done.label") })`; `doneItems()` = `[{ label: t("export.btn"), fn: () => openSaveDialog() }, { label: t("form.saveAs"), fn: openFormDialog, disabled: !S.overlays.length }, { label: t("form.many"), fn: () => openMany() }]`. ⌘S still calls `openSaveDialog()` directly. `#fab-undo` / `#fab-redo` (compact editor only, bottom-left above `#mode-bar`, hidden while both are disabled) call `undo()` / `redo()`. In the editor: `#btn-more`, `#btn-open`, `#btn-export`, `.tb-pages`, `.tb-forms` and `#bottombar` are not rendered (home keeps `#bottombar`, `#btn-open`, `#btn-more` until phase 5). `moreItems()` keeps only its home branch.

- [ ] **Step 1: Write the failing tests:**
  - `"완료 offers save, save as form, make many"`: click `#btn-done`: menuitems are exactly `[t("export.btn"), t("form.saveAs"), t("form.many")]`; the first opens `#dlg-save`.
  - `"⌘S still saves"` (desktop): `Meta+s` opens `#dlg-save`.
  - `"no ⋮ or tool strip in the editor"`: in the editor, none of `#btn-more, #btn-export, #btn-open, #btn-pages, #btn-find, #btn-forms, #bottombar` is visible; on home, `#btn-open` (desktop) / `#bb-open` (android) is.
  - `"phone: one bar of chrome"` (android): in the editor with nothing selected, the only visible fixed elements at the bottom are `#mode-bar`, the page pill and `#fab-undo` (after one placement); `#mode-bar` bottom equals viewport bottom minus safe area.
  - `"phone: undo floats above the mode bar"` (android): place an item: `#fab-undo` visible, its rect bottom < `#mode-bar` rect top; tap it: `S.overlays.length` back to 0.
- [ ] **Step 2: Run** `node test/workflows-modes.mjs`: Expected: FAIL on "완료 offers save…".
- [ ] **Step 3: Implement** `#btn-done`, `doneItems`, `#fab-undo` group, the editor visibility rules (`[data-view=editor]` hides the listed ids), the trimmed `moreItems`, and re-anchor `.sel-bar` and `.toasts` above `#mode-bar` (`--bb-h` becomes the mode bar's height).
- [ ] **Step 4: Run** `node test/workflows-modes.mjs`: Expected: every check `ok` in both modes.
- [ ] **Step 5: Commit** `git add web/pdf-editor.html desktop/test/workflows-modes.mjs && git commit -m "editor: one 완료 button; no ⋮, tool strip or bottom bar in the editor"`

### Task 5: Re-point the existing suites and run everything

**Files:**
- Modify: `desktop/test/workflows-{pages,ocr,before-send,forms,kiosk,move}.mjs`, `mobile/test/android.mjs`, `mobile/test/device-touch.mjs`

**Interfaces:**
- Consumes: the ids from Tasks 1–4.
- Produces: one helper per file, `async function inMode(page, mode)` (click `[data-mode-btn=<mode>]` in `#mode-switch` or `#mode-bar`, wait for `S.mode === mode`), replacing the old routes:

| old route | new route |
|---|---|
| `#btn-more` → menuitem `open.new` (editor) | `showHome()` then `#bb-open` / `#btn-open` |
| `#btn-more` / `#btn-pages` → pages | `inMode("pages")` → `#mp-pages-open` |
| `#btn-more` / `#btn-find` → find | `inMode("cover")` → `#mp-find` |
| `#btn-cover` | `inMode("cover")` (desktop drag) / `#mp-cover-box` (android) |
| `#btn-more` → `kit.menu` / `pre.menu` | `inMode("cover")` → `#mp-kit` / `inMode("check")` → `#mp-presend` |
| `#btn-more` / `#btn-forms` → `form.saveAs`, `form.many` | `#btn-done` → menuitem |
| `#btn-forms` → `ks.add.*`, `ks.start`, `form.useOne` | `inMode("sign")` → `#mp-slot-*`, `#mp-kiosk`, `#mp-forms` button |
| `#btn-more` → `form.list` (home) | unchanged (home ⋮ stays until phase 5) |
| `#btn-export, #bb-save` | `#btn-done` → menuitem `export.btn` |
| `#bb-undo` / `#bb-redo` | `#fab-undo` / `#fab-redo` (android), `#btn-undo` / `#btn-redo` (desktop) |

- [ ] **Step 1: Re-point** each file per the table (only the routes; assertions stay as they are).
- [ ] **Step 2: Run** in `desktop/`: `npm test`, then each `node test/workflows-<name>.mjs` (pages, ocr, before-send, forms, kiosk, move, examples, seal, modes). Expected: every check `ok`; the run's last line reports 0 FAIL for each file.
- [ ] **Step 3: Run on the Flip4** (`adb -s R3CT80TPMNV`, dev app `com.falconoon.sealworks.dev` only): `cd mobile && npm run test:android` and `node test/device-touch.mjs`. Expected: all checks `ok` (46+ in android.mjs), with the re-pointed `#btn-more` check now asserting the mode bar instead.
- [ ] **Step 4: Screenshots**: the modes suite saves `editor-<mode>-{desktop,android}.png` for each mode, and one 360×780 English shot, to `desktop/test/out/workflows-modes/`; look at each against the mockup rows 2–3 and fix clipping or overlap before committing.
- [ ] **Step 5: Commit** `git add desktop/test mobile/test && git commit -m "tests: reach moved commands through modes and 완료"` with the re-pointed selectors listed in the body.
