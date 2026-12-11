# Native Frame Phase 0 (Shared Mirror Script) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The macOS and Android spikes run the same three mirror scripts from `web/native-frame/`, and a Playwright contract test checks those scripts against the page in the desktop, compact (iOS-style) and Android layouts.

**Architecture:** The mirror scripts (state snapshot, side panel, menus/dialogs/toasts) become plain files in `web/native-frame/`. Each frame first defines a small adapter (`__nativePost`, optionally `__nativePick` and `__frameConfig`), then loads `core.js`, `panel.js` and `overlays.js` in that order. The CSS that hides each layout's web chrome stays with each frame. The Android spike's copies are the starting point because they are the superset; the macOS spike moves to their message shapes.

**Tech Stack:** Plain browser JavaScript (no build step), Playwright + `web/dev_server.py` for the test (the `desktop/test/workflows-*.mjs` harness), Swift/WKWebView (macOS spike), Kotlin/WebView + Gradle (Android spike).

**Spec:** `docs/superpowers/specs/2026-12-07-android-native-frame-design.md` (Design 3 "Scripts", Phases row 0, Risks "The mirror reads the page's DOM", Decisions 2 and 3).

## Global Constraints

- Don't modify `web/pdf-editor.html` or anything under `mobile/`. Phase 0 only adds `web/native-frame/` and changes the two spikes and `desktop/test/` + `desktop/package.json`.
- `web/native-frame/` is not shipped by anything yet: `desktop/scripts/build-page.mjs` builds from `web/pdf-editor.html` only, and `mobile/scripts/build-www.mjs` is untouched until phase 1.
- Never use or stop servers on ports 4321, 4343, 4386, 4391 or 4561. The contract test defaults to port **4527**. The macOS spike defaults to 4561, so always launch it with `SPIKE_PORT=4565`.
- Every run of `web/dev_server.py` gets `PDFE_DEV_HOME` set to a fresh temp folder; never `~/Library/Application Support/PDF Editor` or `web/.devhome/`.
- Android: the spike keeps `applicationId dev.spike.sealworks.androidshell` and debug signing. Never touch the real Sealworks app on the phone, its default-app settings, or the Play upload key. Restore any phone setting you change.
- Don't commit `.claude/launch.json`, and don't commit screenshots that show notifications, names or account info.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- The iOS spike lives on another branch (`claude/ios-native-shell-14e6f8`) and is not changed here; pointing it at `web/native-frame/` is a later, separate change.
- CI runs `npm test` only and none of the `workflows-*` suites; the contract test joins those as a named script, run by hand before page changes. Putting the workflows suites in CI is its own decision.

## Review Focus

1. **The macOS frame silently freezes.** `PageState` is decoded with `try?` and synthesized `Codable`, so one missing key drops every state update. `core.js` must emit every key Mac's `PageState` declares. Test in Task 1 (`state carries every key both frames read`).
2. **Scripts injected twice into one document** (Android re-evaluates on `onPageFinished`; a reload of the frame code during development does the same). Observers must not double. Test in Task 1 (`second injection adds no duplicate posts`).
3. **A frame without a picker** (`__nativePick` undefined) must leave the page's own `desktop.dialog.open` untouched. Test in Task 1 (`dialog.open untouched without __nativePick`).
4. **Language switch.** Native labels come from the page, so `setLang` must reach the next state post. Test in Task 1 (`labels follow setLang`).
5. **Injected before the page has finished starting** (a frame that injects at document start). `core.js` and `panel.js` must wait for `__pdfe` and the side panels instead of failing. Test in Task 1 (`works when injected at document start`).

---

### Task 1: Shared scripts in `web/native-frame/` and the contract test

**Files:**
- Create: `web/native-frame/core.js`, `web/native-frame/panel.js`, `web/native-frame/overlays.js`, `web/native-frame/README.md`
- Create: `desktop/test/workflows-native-frame.mjs`
- Modify: `desktop/package.json` (scripts: add `"test:native-frame": "node test/workflows-native-frame.mjs"`)
- Source to start from: `spikes/android-native-shell/app/src/main/assets/{shell.js,panel.js,overlays.js}` (Android, the superset), `spikes/mac-native-shell/Sources/SealworksShell/Shell.swift:8-36,139-178` (Mac `PageState` and snapshot)

**Interfaces:**
- Consumes (the adapter a frame defines before loading the three files):
  - `window.__nativePost(name: string, value: string | object): void`: required. The adapter chooses the wire format.
  - `window.__nativePick(opts: object, orig: (opts) => Promise<any>): Promise<any>`: optional. When it is defined, `overlays.js` replaces `desktop.dialog.open` with `(o) => __nativePick(JSON.parse(JSON.stringify(o || {})), orig)`.
  - `window.__frameConfig = { mirror?: string[] }`: optional. It lists the dialog ids drawn natively. The default is the 14 ids now in the Android `overlays.js:3`.
- Produces:
  - Posts: `state` (JSON string of the snapshot), `scroll` (`{y, dy}`), `log` (string), `panel` (JSON `{side, open, mode, title, nodes}`), `menu` (JSON `{ref, label, items, x, y}`), `dialog` (JSON `{id, title, body, foot}` or `"null"`), `toast` (JSON array `[{id, text, err, actions:[{ref,label}]}]`), `fileinput` (accept string).
  - Page functions: `__shellAct(ref, op, value)`, `__shellMenu(menuRef, itemRef | null)`, `__shellToast(ref, hold)`, `__shellPad(ref, phase, x, y)`, `__shellPageDrop(fromRef, toRef, before)`, `__shellKit {R, T, vis, btn, walk}`; all keep the Android spike's behaviour.
  - Guards: `window.__frameCore`, `window.__framePanel` and `window.__frameOverlays` are set on first run; a second run of a file returns at once.

- [ ] **Step 1: Write the failing contract test `desktop/test/workflows-native-frame.mjs`**

Copy the harness from `desktop/test/workflows-modes.mjs:1-79` (`check`, `makeHome` with `six.pdf`, `startServer`, `LOCAL` CDN routing, `chromiumPath`). Change the default port to `4527` and the temp prefix to `sealworks-frame-`. Three layouts, each with its own context:

| Layout | Context | URL query |
|---|---|---|
| `desktop` | 1440×900 | `desktop=1&standalone=1` |
| `compact` | 390×844, isMobile, hasTouch | `desktop=1&standalone=1&mobile=1` |
| `android` | 412×880, isMobile, hasTouch | `desktop=1&standalone=1&sandboxed=1&os=android&mobile=1` |

Inject with a recording adapter. After `__pdfe.S.fs && S.samples.length` and `setLang("en")`, run `window.__posts = []; window.__nativePost = (n, v) => __posts.push([n, typeof v === "string" ? v : JSON.stringify(v)]);`, then evaluate the three files in order (read with `fs.readFileSync(path.join(ROOT, "web/native-frame", f), "utf8")`). The helper `last(name)` waits up to 2 s for a post named `name` that is newer than a marker, and returns it parsed. `lastRaw(name)` returns the newest such post as the raw string. `refs(nodes)` collects every `ref` from the nodes and, recursively, their `items`. The page-side expressions in the checks below run inside `page.evaluate`.

Checks per layout (prefix each name with the layout):

```js
const STATE_KEYS = ["view","title","subtitle","mode","modes","doneLabel","doneDisabled","doneItems","openLabel","homeLabel",
  "undoLabel","redoLabel","canUndo","canRedo","zoom","stPage","stItems","stInstall","langs","langLabel","aboutLabel",
  "privateLabel","privateTip", // macOS PageState (Shell.swift:8-36)
  "doneHidden","backLabel","moreLabel","zoomIn","zoomOut","pill","selBar","libLabel","libOpen","verifyLabel","verifyShown","dark"]; // Android Model.kt
check("state carries every key both frames read", STATE_KEYS.every((k) => k in st), STATE_KEYS.filter((k) => !(k in st)));
check("home state", st.view === "home" && JSON.stringify(st.modes.map((m) => m.id)) === '["sign","cover","pages","check"]');
// open six.pdf: __shimDialogNext = ["~/Documents/six.pdf"], click whichever of #bb-open / #btn-open is visible
check("editor state", st2.view === "editor" && /six/.test(st2.title + st2.subtitle));
// press [data-mode-btn=cover] in the visible bar (#mode-bar or #mode-switch); in compact/android, if __pdfe.SHEET.side is
// still null, call __pdfe.openSheet()
check("panel follows the mode", p.side === "ed-side" && p.mode === "cover" && p.nodes.length > 0);
check("panel open flag", p.open === (layout !== "desktop"));
check("every panel ref is a live element", refs(p.nodes).every((r) => document.querySelector(`[data-nref="${r}"]`)));
// document.getElementById("btn-done").click()
check("완료 menu mirrored", m.items.some((i) => i.label === t("export.btn")) && m.items.every((i) => i.t !== "item" || i.ref));
// __shellMenu(m.ref, null) → no .menu left in the DOM within 1 s
check("menu closes through __shellMenu", !document.querySelector(".menu"));
// __pdfe.openAbout()
check("mirrored dialog", d.id === "dlg-about" && d.title && Array.isArray(d.body));
// document.getElementById("dlg-about").close()
check("dialog closes", lastRaw("dialog") === "null");
// toast("frame contract")   (the page's global)
check("toast mirrored", ts.some((x) => x.text === "frame contract"));
// __pdfe.setLang("ko")
check("labels follow setLang", st3.modes[0].label === t("mode.sign") && st3.modes[0].label !== st.modes[0].label);
// a second evaluate of the three files, then toast("twice")
check("second injection adds no duplicate posts", posts named "toast" containing "twice" === 1);
check("dialog.open untouched without __nativePick", desktop.dialog.open === originalCapturedBeforeInjection);
check("no page errors", errors.length === 0, errors);
```

Do one more run in the `desktop` layout only, with the adapter and the three files added through `ctx.addInitScript` (document start) instead of evaluate: `check("works when injected at document start", stateArrived && panelArrived)`.

Print `N passed, M failed`, then exit 1 on any failure. Kill the server and remove the temp home in `finally`.

- [ ] **Step 2: Run it to make sure it fails**

Run: `cd desktop && node test/workflows-native-frame.mjs`
Expected: it fails with `ENOENT` on `web/native-frame/core.js`.

- [ ] **Step 3: Create `web/native-frame/core.js`**

Start from the Android `shell.js:54-99` (the `T` helper, the snapshot, `setInterval(snap, 120)`, the scroll reporter, the `error`/`unhandledrejection` → `log` posts). Changes:
- Guard: `if (window.__frameCore) return; window.__frameCore = true;`.
- The snapshot carries all of `STATE_KEYS`. Add Mac's four keys with Mac's expressions from `Shell.swift:150-170`: `doneItems` (export.btn / form.saveAs disabled when `!(S.overlays||[]).length` / form.many), `stInstall`, `langLabel`, `privateTip`.
- No bridge, staging, CSS or `native-shell` class here; those stay in the adapters.

- [ ] **Step 4: Create `web/native-frame/panel.js`**

Copy the Android `panel.js` unchanged except for:
- the header comment (shared source; it reads `SHEET.side` or falls back to `#ed-side`);
- the `__framePanel` guard.

- [ ] **Step 5: Create `web/native-frame/overlays.js`**

Copy the Android `overlays.js`, with these changes:
- Add the `__frameOverlays` guard.
- `MIRROR = new Set(window.__frameConfig?.mirror || [the 14 ids])`.
- Inject one `<style id="native-frame-overlays">` built from that list: Mac's `overlayCSS` rules (`Overlays.swift:41-46`) for `.menu`, `.menu-veil`, `.toasts`, and the mirrored dialogs and their `::backdrop`, all under `html.native-shell`. Remove the same rules from the Android `shell.js` CSS in Task 3.
- `dialog.open` is wrapped only when `typeof window.__nativePick === "function"`, as given in Interfaces. The Android staging code (`overlays.js:103-108`) moves into the Android adapter's `__nativePick` (Task 3).
- The `__shimLog` hook (`overlays.js:47-49`) moves to the adapters, because it is dev-shim logging.

- [ ] **Step 6: Write `web/native-frame/README.md`**

About 30 lines covering:
- the load order (adapter → `core.js` → `panel.js` → `overlays.js`);
- the adapter contract and the post/function lists from Interfaces;
- what stays per frame: the bridge, the chrome-hiding CSS, `--native-top`/`--native-bar`;
- the rule that every page change to sheets, menus, dialogs or toasts runs `npm run test:native-frame`.

- [ ] **Step 7: Run the test until it passes**

Run: `cd desktop && npm run test:native-frame`
Expected: every check reads `ok` in all three layouts, plus the document-start run, and the summary shows `0 failed`.

- [ ] **Step 8: Commit**

```bash
git add web/native-frame desktop/test/workflows-native-frame.mjs desktop/package.json
git commit -m "feat(native-frame): shared mirror scripts and their contract test"
```

### Task 2: macOS spike loads the shared scripts

**Files:**
- Modify: `spikes/mac-native-shell/Sources/SealworksShell/Shell.swift` (`injectedScript()` 139-178, user scripts and handlers 243-257, Coordinator switch 286-298)
- Modify: `spikes/mac-native-shell/Sources/SealworksShell/Panel.swift` (delete `panelScript` 23-193; `receivePanel` 200-203)
- Modify: `spikes/mac-native-shell/Sources/SealworksShell/Overlays.swift` (delete `overlayCSS` 41-47 and `overlayScript` 49-157; keep `mirroredDialogs`)
- Modify: `spikes/mac-native-shell/README.md` (the scripts now come from `web/native-frame/`)

**Interfaces:**
- Consumes: Task 1's files, read at launch from `server.repoRoot.appendingPathComponent("web/native-frame/<name>")`, and its post names and shapes.
- Produces: `struct PanelMessage: Codable { var side: String; var open: Bool; var mode: String; var title: String; var nodes: [PanelNode] }`.

- [ ] **Step 1: Replace the page-side scripts with an adapter plus the three files**

`injectedScript()` keeps only:
- the chrome CSS (`Shell.css`);
- the `native-shell` class;
- `--native-top`;
- the adapter:

```js
window.__nativePost = (n, v) => window.webkit.messageHandlers[n]?.postMessage(typeof v === "string" ? v : JSON.stringify(v));
window.__nativePick = async (x) => (await window.webkit.messageHandlers.pick.postMessage(x)) ?? null;
window.__frameConfig = { mirror: [/* Overlays.mirroredDialogs */] };
// + the __shimLog → log hook moved from the old overlayScript
```

The user scripts become, in order and at `.atDocumentEnd`:
1. the `navigator.language` override (unchanged);
2. `injectedScript()`;
3. `core.js`, `panel.js` and `overlays.js`, read with `String(contentsOf:)`.

A file that can't be read shows `shell.error` with its path, as `boot()` does for the server.

Message handlers: rename `shell` to `state` and add `scroll`. In the Coordinator, add `case "scroll": break`. `state` keeps falling through to `shell.receive(json)`.

- [ ] **Step 2: Decode the panel's new shape**

`receivePanel` decodes `PanelMessage` and sets `panel = msg.nodes`.

- [ ] **Step 3: Build**

Run: `cd spikes/mac-native-shell && swift build`
Expected: `Build complete!` with no new warnings in the touched files.

- [ ] **Step 4: Check it in the running spike**

Run: `cd spikes/mac-native-shell && SPIKE_PORT=4565 ./run.sh`, then follow the README.

Expected, by eye, all matching the spike before this change:
- the toolbar title and modes update as a document opens;
- the inspector shows the 서명·도장 and 가리기 panels;
- 완료 opens the native menu;
- 정보 opens the native about sheet;
- a toast appears as a native banner;
- 열기 inside 쪽 → PDF에서 쪽 추가 opens the system panel.

Quit the app afterwards and make sure nothing is left on port 4565.

- [ ] **Step 5: Commit**

```bash
git add spikes/mac-native-shell
git commit -m "spike(mac-native-shell): load the shared mirror scripts from web/native-frame"
```

### Task 3: Android spike loads the shared scripts

**Files:**
- Modify: `spikes/android-native-shell/app/build.gradle` (add `sourceSets { main { assets.srcDirs += ["../../../web/native-frame"] } }` inside `android {}`)
- Delete: `spikes/android-native-shell/app/src/main/assets/panel.js`, `spikes/android-native-shell/app/src/main/assets/overlays.js`
- Modify: `spikes/android-native-shell/app/src/main/assets/shell.js` (becomes the Android adapter plus chrome CSS)
- Modify: `spikes/android-native-shell/app/src/main/java/dev/spike/sealworks/androidshell/Shell.kt:62` (script list)
- Modify: `spikes/android-native-shell/README.md` (where the scripts live now)

**Interfaces:**
- Consumes: Task 1's files as APK assets `core.js`, `panel.js`, `overlays.js`.
- Produces: no new Kotlin types. The post names and shapes are already the ones `Shell.kt` handles.

- [ ] **Step 1: Cut `shell.js` down to the adapter**

Keep:
- the bridge (`__nativePost`, `__nativeAsk`, `__nativeResolve`);
- `__nativeStage`;
- the injected chrome CSS, minus the rules now in `overlays.js`;
- the `native-shell` class and `--native-*` setup;
- the `__shimLog` → `log` hook.

Add `window.__nativePick = async (x, orig) => { … }`, carrying the old `overlays.js:103-108` logic unchanged: ask native, stage the files, set `__shimDialogNext`, call `orig(x)`.

Remove the snapshot, scroll and error code, which now live in `core.js`.

- [ ] **Step 2: Load the four files**

In `Shell.kt:62`, change the list to `listOf("shell.js", "core.js", "panel.js", "overlays.js")`.

- [ ] **Step 3: Build and check the packaged assets**

Run: `cd spikes/android-native-shell && ./gradlew :app:assembleDebug && unzip -l app/build/outputs/apk/debug/app-debug.apk | grep -E "assets/(shell|core|panel|overlays)\.js"`
Expected: `BUILD SUCCESSFUL`, and four lines, one for each file.

- [ ] **Step 4: Check it on the phone, if the Flip4 is connected**

Install with `adb install -r` (the spike's own applicationId only). Run the clean-state screenshot run from the spike README (port 4563, temp `PDFE_DEV_HOME`) into a scratch folder, not `screenshots/`. Compare with the committed set by eye: home, sign sheet, 완료 menu, save sheet, snackbar, signature pad, page sorter.

Restore every phone setting the run changed. If the phone isn't connected, say so in the task report; the contract test covers the scripts either way.

- [ ] **Step 5: Commit**

```bash
git add spikes/android-native-shell
git commit -m "spike(android-native-shell): load the shared mirror scripts from web/native-frame"
```
