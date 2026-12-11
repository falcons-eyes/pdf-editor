# Default PDF app guide Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** After a first saved 완료, offer once (at most twice) to make Sealworks the default PDF app, and guide the
person to the exact switch on macOS, Windows and Android; keep the guide in the menus afterwards.

**Architecture:** One bridge object, `desktop.defaultApp`, present only where the app can become the default.
The page (`web/pdf-editor.html`) owns the card, the counts, the guide dialog and the menu entries, and is
tested against the dev server's stand-in. Each platform serves the bridge: Electron main
(`desktop/src/defaultapp.js`, with a macOS call in the napi addon), the NSIS installer's registration, and the
Android plugins.

**Tech Stack:** page JS; Electron main (Node); Rust napi addon with objc2 (macOS); NSIS; Kotlin Capacitor
plugins; tests in Playwright (`desktop/test/*.mjs`), plain Node (`desktop/test/unit.mjs`), adb
(`mobile/test/android.mjs`).

**Spec:** `docs/superpowers/specs/2026-12-06-default-pdf-app-guide-design.md`

## Global Constraints

- The card appears only after a successful save from 완료; at most twice per install: the first save, and the
  fifth successful save after 나중에. 다시 묻지 않기 ends it. It appears when the check says "no" or "unknown".
- Never in the browser build, the Windows portable build, or a Mac app not running from `/Applications` or
  `~/Applications` (translocated or on a mounted disk image counts as not).
- macOS compares the default handler with the running bundle by path, never by bundle id.
- Nothing changes the default without the person's tap.
- Copy (ko / en), verbatim:
  - card: "다음부터 PDF를 열면 Sealworks로 바로 열리게 할까요?" / "Open PDFs in Sealworks from now on?"
  - card buttons: 나중에 · 다시 묻지 않기 · 알려주세요 → / Later · Don't ask again · Show me how →
  - done: "이제 PDF가 Sealworks로 열립니다 ✓" / "PDFs now open in Sealworks ✓"
  - macOS button: "Sealworks를 기본 PDF 앱으로" / "Make Sealworks the default PDF app"
  - Windows button: "설정 열기" / "Open Settings"
  - Android button: "샘플 PDF로 지금 해보기" / "Try it now with a sample PDF"
  - menu entry: "PDF 기본 앱으로 설정…" / "Make default PDF app…"; when default: "✓ 기본 앱" / "✓ Default app"
- Tests never change the default PDF app on the owner's Mac (`/Applications/Sealworks.app` stays it) or the
  Flip4 (never tap 항상). On the Flip4 use only `com.falconoon.sealworks.dev`.
- Don't touch `~/Library/Application Support/PDF Editor`; page tests use `PDFE_DEV_HOME` temp homes.
- Don't stop servers on ports 4321, 4343, 4386, 4391. The new page test uses port 4527.

## Review Focus

- A save that is cancelled or fails: no card, and no count moves.
- `check()` rejects or hangs: the save still finishes normally, and the result counts as "unknown".
- The card is due while a dialog is open (after-save check, pre-send, sealer): it waits until no dialog is open.
- Language switched while the guide is open: the guide's text follows.
- Android: the sample comes back while a document is open in the editor: the document stays, the library
  doesn't grow, and the sample file is deleted.

---

## The bridge (all tasks use this)

```
desktop.defaultApp  // absent where the feature doesn't exist
  .kind: "mac" | "win" | "win-store" | "android"
  .check(): Promise<{ state: "yes" | "no" | "unknown", other?: { pkg: string, name: string } }>  // other: Android only
  .set(): Promise<void>                // "mac" only
  .openSettings(pkg?: string): Promise<void>  // "win"/"win-store": Default apps; "android": pkg's app info page
  .trySample(pagePath: string): Promise<void> // "android" only: ACTION_VIEW on that store file, no package set
  .onProof(cb: () => void): void              // "android" only: cb runs when the sample comes back to Sealworks
```

Reserved sample path (page path): `${Store.DIR}/_default-app-check.pdf`.

---

### Task 1: The card after 완료 and its counts

**Files:**
- Modify: `web/pdf-editor.html` (I18N keys `dflt.*`; `DEFAULT_PREFS.defaultAppAsk`; `maybeOfferDefaultApp()`
  called from `performSave`'s success path)
- Modify: `web/dev_server.py` (stand-in `desktop.defaultApp`, set by `&defaultApp=yes|no|unknown|reject|hang|off`
  and `&dkind=mac|win|win-store|android`, default `kind` from `os`; calls logged as `defaultApp.<op>`;
  `window.__shimDefaultApp = "yes"|"no"|...` changes later answers)
- Create: `desktop/test/workflows-default-app.mjs` (harness as in `workflows-modes.mjs`, port 4527, modes
  desktop and android)

**Interfaces:**
- Produces: `S.prefs.defaultAppAsk = { shown: 0|1|2, savesSinceLater: number|null, never: boolean }`;
  `maybeOfferDefaultApp(): Promise<void>`; `openDefaultAppGuide(): void` (stub here that Task 2 fills; the card's
  알려주세요 calls it).

- [ ] **Step 1: Write the failing tests** in `workflows-default-app.mjs`, section `card`, each in a fresh home.
  Save means `window.__pdfe.performSave(name, "~/Documents", false)` after opening `two.pdf`.
  - `card: first save, check "no" → card with three buttons` (text = the card copy).
  - `card: check "yes" → no card`; `check "unknown" → card`; `check rejects → card, and the file is saved`; `check never answers (&defaultApp=hang) → card after the 3 s timeout, save unaffected`.
  - `card: save cancelled (__shimSaveNext = null) → no card, shown stays 0`.
  - `card: no defaultApp (defaultApp=off) → no card` (browser-like: also load without `desktop=1`).
  - `card: 나중에 → none on saves 2–5 after it, card on the 5th → after that, never again` (`shown === 2`).
  - `card: 다시 묻지 않기 → no card on 10 more saves`.
  - `card: due while a dialog is open → appears only after it closes`.
  - `card: counts survive a reload` (prefs.json in the temp home).
- [ ] **Step 2: Run** `node test/workflows-default-app.mjs` in `desktop/`. Expected: the new checks FAIL.
- [ ] **Step 3: Implement** the stand-in, the prefs, and `maybeOfferDefaultApp()`. It runs after
  `performSave`'s toast without blocking it. It waits for `afterSaveCheck`'s promise and for no open
  `<dialog>`, then calls `check()` with a 3 s timeout (timeout or rejection → "unknown"). It shows a toast with
  the three actions. A toast that times out counts as 나중에. 알려주세요 counts as 나중에 for the second ask,
  then opens the guide.
- [ ] **Step 4: Run** `node test/workflows-default-app.mjs`. Expected: all checks pass in both modes. Then
  `node test/workflows-before-send.mjs` and `node test/workflows-modes.mjs`: still all pass.
- [ ] **Step 5: Commit** `page: offer once, after 완료, to make Sealworks the default PDF app`.

### Task 2: The guide, the re-check, and the menu entries

**Files:**
- Modify: `web/pdf-editor.html` (`<dialog id="dlg-default-app">`; `openDefaultAppGuide()`; `moreItems()` entry
  after the language group; the desktop page menu entry after `menu.lang` in 보기; re-check on `focus` and
  `visibilitychange`; Android sample write and `onProof`)
- Modify: `web/dev_server.py` (stand-in `trySample` and `window.__shimDefaultAppProof()` that calls the
  `onProof` callback)
- Test: `desktop/test/workflows-default-app.mjs` (section `guide`)

**Interfaces:**
- Consumes: the bridge; `S.prefs.defaultAppAsk`.
- Produces: `openDefaultAppGuide(): void`.

- [ ] **Step 1: Write the failing tests**, section `guide`:
  - `guide mac: one button with the macOS copy → set() called → check "yes" → done line`.
  - `guide mac: set() rejects → Finder steps shown (정보 가져오기, 다음으로 열기, 모두 변경)`.
  - `guide win: 설정 열기 → openSettings() called; Windows 11 and 10 steps shown`. Also
    `win-store: the same guide`.
  - `guide android, other app default (other: {pkg:"com.x", name:"X Viewer"}) → button names X Viewer →
    openSettings("com.x")`, then the 샘플 step.
  - `guide android: 샘플 → trySample("<Store.DIR>/_default-app-check.pdf") and that file exists`.
  - `guide android: proof while a document is open → editor keeps it, library count unchanged, sample file
    deleted, check() called again`.
  - `guide: re-check on focus turns the dialog to the done line`.
  - `guide: switch to ko while open → Korean copy`.
  - `menu: home ⋮ (android) and the desktop menu (__shimMenu, 보기) have the entry; check "yes" → "✓ 기본 앱"
    label; defaultApp=off → no entry`.
- [ ] **Step 2: Run** `node test/workflows-default-app.mjs`. Expected: the `guide` and `menu` checks FAIL.
- [ ] **Step 3: Implement** the dialog in the app's dialog style (as `#dlg-about`): numbered steps, the
  system's labels in `<b>`, and one button per step where the bridge can act. On proof, the page deletes the
  sample and re-checks; it shows the done line only when the check says "yes". With "no", it says to choose
  항상 ("Always").
- [ ] **Step 4: Run** `node test/workflows-default-app.mjs`, then every `test/workflows-*.mjs`. Expected:
  all pass.
- [ ] **Step 5: Commit** `page: a step-by-step guide to the default PDF app, from the card and the menus`.

### Task 3: Desktop main: availability, check, Windows settings link

**Files:**
- Create: `desktop/src/defaultapp.js`
- Modify: `desktop/src/main.js` (sync `info.defaultApp` = kind or null; `handle("pdfe:default-app", op, arg)`
  for `check` / `set` / `openSettings`; refocus is the page's)
- Modify: `desktop/src/preload.js` (`desktop.defaultApp` only when `info.defaultApp`)
- Test: `desktop/test/unit.mjs` (section `defaultapp`)

**Interfaces:**
- Produces: `createDefaultApp({ platform, isPackaged, execPath, home, isStore, isPortable, native, regQuery,
  openUrl }) → { kind: string|null, check(): Promise<{state}>, set(): Promise<void>, openSettings():
  Promise<void> }`.
  - `native`: `{ pdfHandler(): string|null, setPdfHandler(appPath): Promise<void> }` (Task 4).
  - `regQuery(key, value) → Promise<string|null>`.
  - `openUrl(url)` is `shell.openExternal` without the https-only rule, used for these fixed `ms-settings:`
    links only.

- [ ] **Step 1: Write the failing tests** (`unit.mjs`, fakes only):
  - `mac: /Applications/Sealworks.app packaged → kind "mac"`; `~/Applications/... → "mac"`;
    `.../AppTranslocation/... → null`; `/Volumes/Sealworks/... → null`; `not packaged (desktop/dist) → null`.
  - `mac: pdfHandler "/Applications/Sealworks.app" → yes; another app → no; null or throws → unknown`.
  - `mac: a dev copy with the same bundle id at another path → kind null` (by path).
  - `mac: set() calls setPdfHandler with the bundle path, i.e. execPath without /Contents/MacOS/...`.
  - `win: portable → null; installed → "win"; store → "win-store"`.
  - `win: UserChoice ProgId "PDFEditor.pdf" → yes; "AcroExch.Document.DC" → no; reg fails → unknown`.
  - `win: openSettings uses registeredAppUser=Sealworks when HKCU\Software\RegisteredApplications has
    Sealworks, registeredAppMachine when only HKLM has it, plain ms-settings:defaultapps when neither`.
- [ ] **Step 2: Run** `node test/unit.mjs`. Expected: FAIL (module missing).
- [ ] **Step 3: Implement** `defaultapp.js` and wire `main.js`/`preload.js`.
  - Windows `regQuery` runs `reg query`.
  - `win-store` compares the ProgId's `Application\AppUserModelId` with the package's own AUMID.
  - `native` loads lazily from the OCR addon. A missing addon counts as "unknown".
- [ ] **Step 4: Run** `node test/unit.mjs` and `npm test`. Expected: all pass.
- [ ] **Step 5: Commit** `desktop: the default PDF app bridge (availability by location, check, settings link)`.

### Task 4: macOS native check and set

**Files:**
- Create: `rust/crates/sw-ocr-node/src/defaultapp.rs`
- Modify: `rust/crates/sw-ocr-node/src/lib.rs` (`mod defaultapp;`), `rust/crates/sw-ocr-node/Cargo.toml`
  (macOS-only deps: `objc2`, `objc2-foundation` NSURL/NSString, `objc2-app-kit` NSWorkspace,
  `objc2-uniform-type-identifiers` UTType, `block2`)
- Create: `desktop/test/defaultapp-mac.mjs`

**Interfaces:**
- Produces (napi, macOS; elsewhere `pdfHandler` returns null and `setPdfHandler` rejects "unsupported"):
  - `pdfHandler(): string | null`: path of `NSWorkspace URLForApplicationToOpenContentType: UTTypePDF`.
  - `setPdfHandler(appPath: string): Promise<void>`: `setDefaultApplicationAtURL:toOpenContentType:
    completionHandler:`. It rejects with the NSError's text.

- [ ] **Step 1: Write the failing test** `defaultapp-mac.mjs`:
  - `pdfHandler() on this Mac === "/Applications/Sealworks.app"` (read-only).
  - `setPdfHandler` runs only when `PDFE_TEST_SET_DEFAULT=1`: never on the owner's Mac. Use another macOS user
    or a VM, and restore the default afterwards.
- [ ] **Step 2: Run** `node test/defaultapp-mac.mjs`. Expected: FAIL (`pdfHandler` is not a function).
- [ ] **Step 3: Implement** both in `defaultapp.rs`. Run `npm run build:ocr` (and `--universal` for the DMG and
  MAS builds).
- [ ] **Step 4: Run** `node test/defaultapp-mac.mjs`, `npm run test:ocr`, `node test/unit.mjs`. Expected: all
  pass. Run `lsregister -u` on any dev build bundle you launched.
- [ ] **Step 5: Commit** `addon: macOS default PDF app check and set (NSWorkspace)`.

### Task 5: Windows installer registers Sealworks for Default apps

**Files:**
- Modify: `desktop/build/installer.nsh`
- Test: `desktop/test/unit.mjs` (section `installer`)

- [ ] **Step 1: Write the failing test** (text checks on `installer.nsh`):
  - `customInstall writes SHCTX Software\Sealworks\Capabilities (ApplicationName, ApplicationDescription),
    Capabilities\FileAssociations ".pdf" = "PDFEditor.pdf", and SHCTX Software\RegisteredApplications
    "Sealworks" = "Software\Sealworks\Capabilities"`.
  - `customUnInstall deletes both`.
  - `HKCU\Software\Classes\.pdf's default value is still never written`.
- [ ] **Step 2: Run** `node test/unit.mjs`. Expected: the `installer` checks FAIL.
- [ ] **Step 3: Implement** in `installer.nsh` (SHCTX follows "just me" / "all users").
- [ ] **Step 4: Run** `node test/unit.mjs`. Expected: pass. On a Windows machine (owner), install, then open
  Settings → Default apps: Sealworks is listed, `.pdf` is unchanged, and `openSettings()` lands on its page.
- [ ] **Step 5: Commit** `installer: register Sealworks for Windows' Default apps, without taking .pdf`.

### Task 6: Android: check, app info page, the sample through the chooser

**Files:**
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/plugins/SealworksSystemPlugin.kt`
  (`defaultPdfApp`, `openAppDetails`, `viewStoreFile`)
- Modify: `.../plugins/SealworksFilesPlugin.kt` (`handleIncoming`: a URI on this app's own
  `${packageName}.fileprovider` authority isn't adopted; it notifies `defaultAppProof`)
- Modify: `mobile/src/android-desktop.js` (`desktop.defaultApp`, kind "android")
- Test: `mobile/test/android.mjs` (new checks)

**Interfaces:**
- Produces (plugin):
  - `defaultPdfApp() → { state, pkg?, name? }`: resolveActivity on `ACTION_VIEW`, a `content://` PDF,
    `MATCH_DEFAULT_ONLY`.
    - this package → "yes";
    - `"android"` or a resolver activity → "no" with no `pkg`;
    - another package → "no" with `pkg` and its label.
  - `openAppDetails({ pkg })`.
  - `viewStoreFile({ store: "_default-app-check.pdf" })`: `ACTION_VIEW` with no package and no
    `createChooser`, so the system offers 항상.
- Bridge mapping in `android-desktop.js`: `check()` → `defaultPdfApp()` (`pkg`/`name` become
  `other: { pkg, name }`); `openSettings(pkg)` → `openAppDetails({ pkg })`; `trySample(pagePath)` →
  `viewStoreFile({ store })` (the page path mapped like the store's other files); `onProof(cb)` →
  `Files.addListener("defaultAppProof", cb)`.

- [ ] **Step 1: Write the failing checks** in `android.mjs`:
  - `defaultApp: kind android, check() answers yes|no|unknown`.
  - `defaultApp: the sample coming back (adb am start -a android.intent.action.VIEW -t application/pdf -d
    content://com.falconoon.sealworks.dev.fileprovider/store/_default-app-check.pdf -n <this activity>) →
    onProof fires, the library count doesn't change, the editor's document stays`.
  - `defaultApp: viewStoreFile opens a resolver or a viewer (dumpsys activity top), then back`. It never taps
    항상.
- [ ] **Step 2: Run** `node test/android.mjs --build` on the emulator. Expected: the new checks FAIL.
- [ ] **Step 3: Implement** the plugin methods, the proof branch, and the bridge.
- [ ] **Step 4: Run** on the emulator, then `node test/android.mjs --serial R3CT80TPMNV` and
  `node test/device-touch.mjs --serial R3CT80TPMNV` on the Flip4 (dev package only). Expected: all pass, and the
  Flip4's default PDF app is unchanged afterwards.
- [ ] **Step 5: Commit** `android: the default PDF app bridge (check, app info, sample through the chooser)`.
