# Android Native Frame, Phase 1: Skeleton Behind the Switch — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In `.dev` debug builds of the real Android app, Jetpack Compose hosts the page's WebView and draws one native bar, the editor's mode bar, from the shared mirror scripts. Release builds stay today's app.

**Architecture:** `MainActivity` stays a Capacitor `BridgeActivity`. When `BuildConfig.NATIVE_FRAME` is on, it moves `bridge.webView` into a `ComposeView` and registers a fifth plugin, `SealworksFramePlugin`, which carries `__nativePost` messages to a plain-Kotlin `Frame`. `build-www.mjs` ships `web/native-frame/core.js` and `panel.js` with a small adapter, `android-frame.js`. The adapter starts the mirror only when the shim reports `desktop.nativeFrame`. Phase 1 replaces only `#mode-bar`. The title bar, sheet, selection bar, menus, dialogs, toasts and Library bar stay web until phase 2, so the debug app is fully usable at every commit.

**Tech Stack:** Kotlin 2.3.21, AGP 8.13.0, Compose BOM 2026.03.00 + Material 3, Capacitor 8.6.2, esbuild (existing), Playwright (desktop contract test), the Pixel_7 emulator test over CDP + uiautomator.

**Spec:** `docs/superpowers/specs/2026-12-07-android-native-frame-design.md` (phase 1 row, Design 1–5, 7, Risks). Phase 0 plan: `docs/superpowers/plans/2026-12-07-native-frame-phase0-shared-mirror.md`. Spike to port from: `spikes/android-native-shell/` (`ShellScreen.kt` `ModeBar`, `MainActivity.kt` theme).

**Start from:** a branch that has phase 0 (`web/native-frame/`): `main` once falcons-eyes/pdf-editor#1 is merged, else `claude/android-native-shell-95b9df`.

## Global Constraints

- applicationId stays `com.falconoon.sealworks`; debug builds keep `applicationIdSuffix ".dev"`. Sealworks 2.0 is the same app (spec, "Same app, major update").
- The frame is on only in debug builds: `NATIVE_FRAME` is `false` in release whatever is passed. In debug it is on unless Gradle gets `-PsealworksFrame=false`.
- Keep `BridgeActivity`. Plugins, splash, intents and the `SealKeys` interceptor don't move (Design 1).
- Wrap the WebView in a `MATCH_PARENT` `FrameLayout` inside the `ComposeView` (Design 1: a wrap-content WebView gives `100vh = 0`). Create the `ComposeView` with the activity, not the application (Design 1: dark mode).
- Native labels come from the page's `t()` through the state snapshot. Native code holds no Korean or English strings for the bar (Design 7).
- The CSP and the page (`web/pdf-editor.html`) don't change. The scripts are same-origin files in `www/` (Design 3).
- `web/native-frame/*.js` don't change in this phase. If one needs to, run `cd desktop && npm run test:native-frame` first (its README).
- Dependencies come only from Google Maven and Maven Central. No Gradle plugin portal (the spike's rule, `spikes/android-native-shell/build.gradle`).
- Tests drive only `com.falconoon.sealworks.dev`. Never install over, clear or uninstall `com.falconoon.sealworks`. Don't change a phone's default apps, and put back any setting you change.
- No signing keys in the repo. Release builds use the existing `SEALWORKS_UPLOAD_*` secrets. Phase 1 never builds a signed release.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **Insets after re-hosting.** `ComposeView` consumes window insets by default, so the WebView may stop getting them. The page's `--sat` then becomes 0 and the title bar slides under the status bar. Expect `--sat` to equal the status bar's height. (Task 3 test 5)
2. **A failing plugin call that loops.** If `framePost` rejects, `core.js`'s `unhandledrejection` handler posts a `log`, which rejects again, and so on. Expect a bounded number of calls and no page errors. (Task 2 test)
3. **The sheet under the native bar.** With `#mode-bar` hidden, the page's `syncSheetBottom` rests the sheet at the WebView's bottom. With `--sab` left at the nav-bar inset, the sheet or the page could leave a gap or sit under the native bar. Expect the sheet's bottom at the WebView's bottom and `--sab` 0 while the native bar shows. (Task 3 tests 4–5)
4. **A page reload while the bar shows.** After a renderer restart the page loses `native-modebar`, while `Frame` still thinks it set it. Expect the class to come back with the first state after `frame: ready`. (Task 1 test)
5. **The release build.** Expect the frame off and no Compose UI on screen, with the page's own mode bar as today. (Task 1 `testReleaseUnitTest`, Task 3's `-PsealworksFrame=false` run of the emulator test)

---

### Task 1: Compose in the build, the switch, and the frame's Kotlin model

**Files:**
- Modify: `mobile/android/build.gradle` (classpath `org.jetbrains.kotlin:compose-compiler-gradle-plugin:2.3.21`)
- Modify: `mobile/android/variables.gradle` (`androidxComposeBomVersion = '2026.03.00'`)
- Modify: `mobile/android/app/build.gradle`
  - apply `org.jetbrains.kotlin.plugin.compose` and set `buildFeatures { compose true }`
  - `buildConfigField "boolean", "NATIVE_FRAME", …` in `debug` (from `sealworksFrame`, default true) and `release` (`false`)
  - dependencies: Compose BOM, `material3`, `ui`, `foundation`, `androidx.activity:activity-compose:$androidxActivityVersion`
  - `testImplementation 'org.json:json:20250517'`
- Modify: `mobile/scripts/build-www.mjs` `addAndroidLicenses` (add `["compose", "androidxComposeBomVersion"]` to the androidx list)
- Create: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/FrameState.kt`
- Create: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/Frame.kt`
- Create: `mobile/android/app/src/main/java/com/falconoon/sealworks/plugins/SealworksFramePlugin.kt`
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/plugins/SealworksSystemPlugin.kt` (`info` adds `nativeFrame: (activity as? MainActivity)?.frame != null`: true only once Task 3 hosts the frame, so no commit hides the web mode bar without a native one)
- Modify: `mobile/README.md` (APK size before and after Compose)
- Test: `mobile/android/app/src/test/java/com/falconoon/sealworks/frame/FrameTest.kt`

**Interfaces:**
- Produces:
  - `data class FrameState(val view: String = "loading", val mode: String = "sign", val modes: List<Mode> = emptyList(), val modeLabel: String = "", val compact: Boolean = false)`, with `data class Mode(val id: String, val label: String)`, `val modeBarShown: Boolean` (`view == "editor" && compact && modes.isNotEmpty()`), and `companion fun parse(json: String): FrameState?`. `parse` returns null for malformed JSON or a non-object, and defaults any missing key.
  - `class Frame(private val run: (String) -> Unit, private val log: (String) -> Unit = { android.util.Log.i("SealworksFrame", it) })` with:
    - `var state: FrameState` (private set) and `var onChange: (() -> Unit)?`
    - `fun receive(name: String, value: String)`: `"state"` parses, keeps the old state when the parse is null, and calls `onChange`. `"frame"` with value `"ready"` forgets which bar class it last set. `"log"` goes to `log` (tests pass a lambda, since `android.util.Log` isn't available in JVM unit tests). Every other name is ignored.
    - `fun setMode(id: String): Boolean`
  - `@CapacitorPlugin(name = "SealworksFrame") class SealworksFramePlugin` with `@PluginMethod fun post(call)`. It takes `name` and `value` strings, rejects with `EINVAL` when `name` is missing, and hands the message to `(activity as? MainActivity)?.frame` on the UI thread. Task 3 adds `MainActivity.frame`. Until then, compile against `var frame: Frame? = null` added to `MainActivity` in this task.
  - `SealworksSystem.info()` result gains `nativeFrame: Boolean` (false until Task 3 sets `MainActivity.frame`).

- [ ] **Step 1: Measure the APK before Compose.** On the starting commit run `cd mobile && npm run sync && cd android && ./gradlew assembleRelease`. The build is unsigned and prints a warning. Note the byte size of `app/build/outputs/apk/release/app-release-unsigned.apk`.

- [ ] **Step 2: Write the failing tests** in `FrameTest.kt` (JUnit 4):

```kotlin
@Test fun parsesTheCoreSnapshot()      // {"view":"editor","mode":"cover","modes":[{"id":"sign","label":"서명"},…4],"modeLabel":"모드","compact":true,"extra":1}
                                       // → view "editor", mode "cover", 4 modes, modeLabel "모드", compact true, modeBarShown true
@Test fun defaultsMissingKeys()        // parse("{}") == FrameState()
@Test fun rejectsMalformed()           // parse("nope") == null; parse("[1]") == null
@Test fun keepsStateOnBadMessage()     // receive("state", good); receive("state", "{"); state stays the good one; onChange called once
@Test fun setModeClicksThePageButton() // after an editor state with the four modes: setMode("pages") == true and the last run() is exactly
                                       // document.querySelector("#mode-bar [data-mode-btn=\"pages\"]")?.click(); void 0
@Test fun setModeRefusesUnknownIds()   // setMode("x\"]); alert(1); //") == false, nothing run; setMode on view "home" == false
@Test fun togglesTheBarClassOnChange() // editor+compact state → run() gets document.documentElement.classList.toggle("native-modebar", true); void 0
                                       // the same state again → nothing; a home state → …toggle("native-modebar", false); void 0
@Test fun readyResetsTheBarClass()     // after the bar is on: receive("frame","ready"), then the same editor state again → toggle(…, true) runs again
```

  Add `@Test fun frameIsOffInRelease()`: `if (BuildConfig.BUILD_TYPE == "release") assertFalse(BuildConfig.NATIVE_FRAME)`.

- [ ] **Step 3: Run them to watch them fail.**
  Run: `cd mobile/android && ./gradlew testDebugUnitTest`
  Expected: compilation fails on `FrameState` and `Frame` (no such class).

- [ ] **Step 4: Add the Gradle changes, then implement `FrameState`, `Frame`, `SealworksFramePlugin` and the `info` field.**
  - `Frame` keeps a private `barOn: Boolean?` (null after `ready`). After each state change it runs the toggle only when `modeBarShown != barOn`.
  - `setMode` checks `state.view == "editor"` and that `id` is one of `state.modes`. It quotes the selector with `org.json.JSONObject.quote`.
  - `NATIVE_FRAME` for debug: `!(project.findProperty('sealworksFrame')?.toString() == 'false')`.

- [ ] **Step 5: Run the tests to see them pass.**
  Run: `cd mobile/android && ./gradlew testDebugUnitTest testReleaseUnitTest`
  Expected: `BUILD SUCCESSFUL` with 9 tests in each variant. In the release run, `frameIsOffInRelease` really checks something.

- [ ] **Step 6: Measure the APK after Compose.** Rebuild `assembleRelease` as in Step 1. In `mobile/README.md`, under a new heading "Native frame (debug builds)", record both sizes, the Compose BOM version, and that R8 is still off (spec: "APK size budget and R8? Measured in phase 1, decided then").

- [ ] **Step 7: Commit.**

```bash
git add mobile/android/build.gradle mobile/android/variables.gradle mobile/android/app/build.gradle mobile/scripts/build-www.mjs \
  mobile/android/app/src/main/java/com/falconoon/sealworks/frame mobile/android/app/src/main/java/com/falconoon/sealworks/plugins \
  mobile/android/app/src/main/java/com/falconoon/sealworks/MainActivity.kt mobile/android/app/src/test mobile/README.md
git commit -m "feat(android): Compose and the frame's model behind NATIVE_FRAME (debug only)"
```

### Task 2: The page side — the adapter and the bundled mirror

**Files:**
- Create: `mobile/src/android-frame.js` (plain script, copied as is, not bundled)
- Modify: `mobile/src/android-desktop.js`: `registerPlugin("SealworksFrame")`, and in `build()` add `nativeFrame: !!info.nativeFrame` and `framePost: info.nativeFrame ? (name, value) => Frame.post({ name, value }) : undefined`
- Modify: `mobile/scripts/build-www.mjs`:
  - copy `web/native-frame/core.js` and `panel.js` to `www/native-frame/`, and `src/android-frame.js` to `www/android-frame.js`
  - inject `<script src="android-frame.js"></script>` right after the shim's tag
  - add the three files to the "no remote resources" loop
- Modify: `desktop/test/workflows-native-frame.mjs` (new `runAndroidAdapter()`, android layout)
- Create: `mobile/test/frame-www.mjs`; Modify: `mobile/package.json` (`"test:frame-www": "node scripts/build-www.mjs && node test/frame-www.mjs"`)

**Interfaces:**
- Consumes: `desktop.nativeFrame`, `desktop.framePost(name, value): Promise` (this task's shim change, Task 1's plugin).
- Produces:
  - `window.__androidFrame(desktop): Promise<boolean>` resolves true when it started the frame. It starts at most once per document and returns false when `desktop?.nativeFrame` isn't set. The file ends with `window.claude?.use?.("desktop").then(window.__androidFrame)`.
  - On start, in this order:
    - set `window.__nativePost = (n, v) => desktop.framePost(n, typeof v === "string" ? v : JSON.stringify(v)).catch(() => {})`;
    - post `("frame", "ready")`;
    - append `<style id="native-frame-android">` with exactly:

```css
html.native-shell #mode-bar { display: none !important; }
html.native-shell.native-modebar { --sab: 0px !important; }
html.native-shell.native-modebar .toasts { bottom: calc(var(--status-h) + 16px) !important; }
```

    - add `native-shell` to `<html>`;
    - load `native-frame/core.js`, then `native-frame/panel.js`, each awaited through `onload`.
  - `overlays.js` is not loaded in phase 1, so menus, dialogs and toasts stay the page's own.

- [ ] **Step 1: Write the failing adapter test**, `runAndroidAdapter()` in `desktop/test/workflows-native-frame.mjs`.
  - Load the android layout.
  - Serve `**/native-frame/*.js` from `web/native-frame/` and `**/android-frame.js` from `mobile/src/` with `page.route`.
  - Add the adapter with `page.addScriptTag({ url: "/android-frame.js" })`.

```js
check(`${L}: off — the dev desktop has no nativeFrame`, (await page.evaluate(() => window.__androidFrame(window.__devDesktop))) === false
  && !(await page.evaluate(() => document.documentElement.classList.contains("native-shell") || !!window.__frameCore)));
// on: a fake desktop records posts
await page.evaluate(() => { window.__fp = []; window.__fake = { nativeFrame: true, framePost: (n, v) => (window.__fp.push([n, v]), Promise.resolve()) }; });
check(`${L}: on — starts once`, (await page.evaluate(() => window.__androidFrame(window.__fake))) === true
  && (await page.evaluate(() => window.__androidFrame(window.__fake))) === false);
check(`${L}: ready first, then a state with the four modes`, /* __fp[0] is ["frame","ready"]; a later "state" parses to modes.length === 4 */);
check(`${L}: core and panel loaded, overlays not`, /* __frameCore && __framePanel && !__frameOverlays */);
// after opening six.pdf in the editor:
check(`${L}: the web mode bar is hidden`, /* getComputedStyle(#mode-bar).display === "none" */);
check(`${L}: native-modebar zeroes --sab`, /* add the class; getComputedStyle(html).getPropertyValue("--sab").trim() === "0px" */);
```

  In a fresh page, a fake whose `framePost` always rejects:
  - `check(\`${L}: a rejecting bridge doesn't loop\`, …)`: fewer than 50 `framePost` calls in 1.5 s and no `pageerror`.
  - Record the call count in the detail.
  - `window.__devDesktop` is `await claude.use("desktop")`, taken in the test before the call.

- [ ] **Step 2: Run it to watch it fail.**
  Run: `cd desktop && npm run test:native-frame`
  Expected: the new android-adapter checks fail (`__androidFrame` is not a function), and the 67 existing checks still pass.

- [ ] **Step 3: Write `mobile/src/android-frame.js`** to the interface above.

- [ ] **Step 4: Run it to see it pass.**
  Run: `cd desktop && npm run test:native-frame`
  Expected: `0 failed`, with the android-adapter checks counted in the total.

- [ ] **Step 5: Write the failing build test** `mobile/test/frame-www.mjs`. It checks:
  - `www/index.html` has `android-desktop.js` before `android-frame.js`, and both before the first page `<script>`;
  - `www/native-frame/core.js` and `panel.js` are byte-equal to `web/native-frame/`;
  - `www/native-frame/overlays.js` does not exist;
  - `www/android-frame.js` is byte-equal to `mobile/src/android-frame.js`;
  - the CSP `<meta>` is unchanged (equals the exported `CSP`).

  Run `cd mobile && npm run test:frame-www`. Expected: FAIL on the missing `android-frame.js` tag.

- [ ] **Step 6: Change `build-www.mjs` and the shim, then run** `cd mobile && npm run test:frame-www`.
  Expected: all checks pass, and the build prints no remote-resource failure.

- [ ] **Step 7: Commit.**

```bash
git add mobile/src/android-frame.js mobile/src/android-desktop.js mobile/scripts/build-www.mjs mobile/test/frame-www.mjs mobile/package.json desktop/test/workflows-native-frame.mjs
git commit -m "feat(android): ship the shared mirror with an adapter that starts only when the frame is on"
```

### Task 3: Host the WebView in Compose and draw the native mode bar

**Files:**
- Create: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/FrameScreen.kt`
- Create: `mobile/android/app/src/main/res/drawable/ic_mode_sign.xml`, `ic_mode_cover.xml`, `ic_mode_pages.xml`, `ic_mode_check.xml` (vector drawables ported from the page's `#mode-bar` SVGs, `web/pdf-editor.html` line with `id="mode-bar"`: viewport 16×16, stroke 1.4, round caps and joins, `cover`'s inner rect filled)
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/MainActivity.kt`
- Modify: `mobile/test/android.mjs`
- Modify: `mobile/README.md` (the "Native frame" section: the switch, `-PsealworksFrame=false`, the file map)

**Interfaces:**
- Consumes: `Frame`, `FrameState`, `SealworksFramePlugin` (Task 1); the adapter and `native-modebar` (Task 2).
- Produces:
  - `@Composable fun FrameTheme(content: @Composable () -> Unit)`: dynamic colour on API 31+ (`dynamicLight/DarkColorScheme`), `lightColorScheme()` / `darkColorScheme()` below 31, dark from `isSystemInDarkTheme()`.
  - `@Composable fun FrameScreen(state: FrameState, webView: WebView, onMode: (String) -> Unit)`: a `Column` with the WebView (`AndroidView` of a `MATCH_PARENT` `FrameLayout` holding it, `Modifier.weight(1f)`) and, when `state.modeBarShown`, `ModeBar`.
  - `ModeBar`: a Material 3 `NavigationBar` with `navigationBarsPadding()`. It has one `NavigationBarItem` per `state.modes`, labelled from the page, `selected = state.mode == id`, and `R.drawable.ic_mode_<id>` icons. Port the layout from the spike's `ModeBar` (`spikes/android-native-shell/.../ShellScreen.kt`).
  - `MainActivity`:
    - `var frame: Frame? = null`
    - when `BuildConfig.NATIVE_FRAME`: `registerPlugin(SealworksFramePlugin::class.java)` before `super.onCreate`. After today's WebView setup, `hostFrame()`.
    - `hostFrame()` makes `Frame(run = { js -> webView.post { webView.evaluateJavascript(js, null) } })`. It keeps the UI state in a `mutableStateOf(FrameState())` that `frame.onChange` updates.
    - It removes the WebView from its Capacitor parent and calls `setContentView(ComposeView(this).apply { consumeWindowInsets = false; setContent { FrameTheme { FrameScreen(ui, webView) { frame.setMode(it) } } } })`.

- [ ] **Step 1: Write the failing emulator checks** in `mobile/test/android.mjs`.
  - After "example document loads", read `frameOn = document.documentElement.classList.contains("native-shell")`.
  - When `frameOn`, run a new `checkFrame(c)` and skip the old `#mode-bar` check (line with "editor: the mode bar replaces the ⋮ menu"). When it is off, the old check runs as today.
  - Find native nodes by text in `uiNodes()`, with labels read through CDP from `__pdfe.t("mode.*")`.

```text
1 frame: html.native-shell, core.js and panel.js loaded, overlays.js not
2 frame: the web mode bar is hidden; the native bar shows the page's four mode labels in order
3 frame: tapping the native cover label sets __pdfe.S.mode to "cover" and that item is selected="true"
4 frame: the sheet rests on the native bar (sheet bottom within 2 css px of innerHeight; WebView node bottom == bar node top)
5 frame: --sab is 0px over the native bar; --sat × devicePixelRatio is within 2 px of the status bar's height
6 frame: back in the Library the native bar is gone, the WebView reaches the screen bottom, --sab > 0 again
7 frame: __pdfe.setLang("en") relabels the native bar (restore the starting language after)
8 frame: the system back key from the editor goes to the Library (KEYCODE_BACK, S.view === "home")
9 frame: no console errors in the frame section
```

- [ ] **Step 2: Run it to watch it fail.**
  Run: `cd mobile && npm run apk && node test/android.mjs`
  Expected: check 1 fails (no `native-shell`: nothing hosts the frame yet). The rest of the existing suite passes.

- [ ] **Step 3: Add the four vector drawables, `FrameScreen.kt` and the `MainActivity` change.**

- [ ] **Step 4: Run it to see it pass.**
  Run: `cd mobile && npm run apk && node test/android.mjs`
  Expected: all nine frame checks and every existing check pass, and screenshots are written to `test/out/`.

- [ ] **Step 5: Run the old path.**
  Run: `cd mobile && npm run sync && (cd android && ./gradlew assembleDebug -PsealworksFrame=false) && node test/android.mjs`
  Expected: `frameOn` is false. The old mode-bar check runs and passes, and so does every other check (spec Risk: "both get tested until the switch is removed").

- [ ] **Step 6: Check on the Flip4** (optional, needs the phone): `node test/android.mjs --serial <flip4 serial>`. Expected: the same checks pass. Don't commit screenshots that show notifications or account info.

- [ ] **Step 7: Write the README section and commit.**

```bash
git add mobile/android/app/src/main mobile/test/android.mjs mobile/README.md
git commit -m "feat(android): host the page in Compose and draw the editor's mode bar natively (debug only)"
```
