# A native frame for the Android app (design, 2026-12-07)

Status: approved by the owner on 2026-12-07, with all six recommendations in the last section taken.
Release amended the same day: the frame ships as Sealworks 2.0, a major update of the same app (see
"Same app, major update").
Nothing here is built in `mobile/` yet; each phase gets its own implementation plan in
`docs/superpowers/plans/`, starting with phase 0.

Evidence: the throwaway spike in `spikes/android-native-shell/` (branch `claude/android-native-shell-95b9df`,
commits `14bcfc1`…`58538ca`, README and 36 screenshots there), tried on the Galaxy Z Flip4.

## Why

The Android app is the page in a Capacitor WebView, and everything you touch is web: the title bar, the
mode bar, the bottom sheet, menus, dialogs, toasts. The spike drew all of that in Jetpack Compose with
Material 3 over the same page, left the page's logic alone, and felt like an Android app: real menus, real
sheets that drag, snackbars, system dark mode, Material You colour, a rail in landscape. This design puts
that frame into the Play Store app without forking the page or the file handling.

## What the app is today

Read from `mobile/` at the spike's base:

- Capacitor 8.6.2, `MainActivity : BridgeActivity` (splash until the page loads, four plugins, WebView
  hardening, the `SealKeys` request interceptor). minSdk 26, compile/target 36, `versionCode 5` /
  `1.4.0`. Release is not minified (R8 off) because Capacitor finds plugin methods by reflection.
- `scripts/build-www.mjs` builds `www/` from the desktop page build, adds a strict CSP `<meta>`
  (`script-src 'self' 'unsafe-inline'`, `connect-src 'self' data: blob:`) and injects
  `android-desktop.js` (the `desktop` shim) before the page script.
- The shim reports `platform: "android"`, `mobile: true`, so the page sets `S.mobile`, adds
  `is-android`/`is-mobile` and runs its phone layout: `#mode-bar`, the `#ed-side` bottom sheet,
  `#sel-bar`, `#bottombar`. That is the same layout the spike mirrors.
- Native code is about 1,240 lines of Kotlin: `SealworksFilesPlugin` (646, SAF open/save, VIEW/SEND
  intents, the document table), `SealworksSealPlugin` + `SealKeys` (seal keys), `SealworksSystemPlugin`,
  `SealworksOcrPlugin`. No third-party Capacitor plugins.
- `SystemBars` plugin with `insetsHandling: "css"`: the page pads itself for the system bars.
- Tests: `test/android.mjs` (Pixel_7 emulator, CDP into the WebView, the `.dev` debug build) and
  `test/device-touch.mjs` (real phone, `input motionevent`). Both press the page's own controls.

## What carries over from the spike, and what doesn't

| Spike piece | In the app |
|---|---|
| Compose frame: `ShellScreen.kt`, `Panel.kt`, `Overlays.kt`, `PadAndPages.kt`, `Model.kt` | Moves over nearly as is (about 1,470 lines of Kotlin with `MainActivity.kt` and `Shell.kt`). |
| `panel.js`, `overlays.js` (read the open sheet, menus, dialogs, toasts; forward actions to hidden web controls) | Carries over. The macOS and iOS spikes ran their own copies of the same mirror, so it should live in one shared place (done in phase 0: `web/native-frame/`). |
| `shell.js`: state snapshot, scroll reporting, injected CSS that hides the web chrome | Carries over, minus the dev-server bits. |
| `addJavascriptInterface("SealworksShell")` | Replaced by a Capacitor plugin. Capacitor already limits plugin calls to the app's own origin. |
| Page served by `web/dev_server.py` over `adb reverse`, plaintext `localhost:4563` | Gone: the page is in the APK (`https://localhost`, as today). |
| Picked files served at `/__native/blob/<id>` and staged into the dev server's temp home | Gone: 열기 and the page's pickers already go through `SealworksFiles` via the shim. |
| Folder picker `AlertDialog` (three temp-home folders) | Gone: the shim's real SAF folder flow. |
| WebView debugging always on | Debug builds only, as `MainActivity` already does. |

## Same app, major update

Owner, 2026-12-07: iOS, macOS and Android all carry the Sealworks name, and the native frame is not a new app.
It ships as a major update of the existing one, Sealworks 2.0.

- Same Play listing and package: `com.falconoon.sealworks`, signed with the same upload key. No new
  applicationId, no second listing, no "new app" install for anyone.
- Users go from 1.x to 2.0 by the normal Play update. Their Library, settings and signatures stay where they
  are: the WebView's storage (same origin, `https://localhost`), the app's files and the seal keys in
  `SealKeys` belong to the package and move with it. Nothing gets migrated or reset.
- `versionName` 2.0.0, and `versionCode` above the highest code already on Play.
- The store listing keeps its name, Sealworks, and gets new screenshots for the frame.

## Design

1. **Host.** Keep `BridgeActivity`, so plugins, splash, intents and the `SealKeys` interceptor don't move.
   After `super.onCreate`, take `bridge.webView` out of Capacitor's layout and put it in a `ComposeView`
   (wrapped in a `MATCH_PARENT` `FrameLayout`: a wrap-content WebView lays the page out with `100vh = 0`,
   see the spike README). Create the frame with the activity, not the application, or the page ignores
   dark mode.
2. **Bridge.** A fifth plugin, `SealworksFramePlugin`. Page → native: `state`, `panel`, `menu`, `dialog`,
   `toast`, `scroll`, `pick` as plugin calls. Native → page: `evaluateJavascript` into the `__shell*`
   functions the scripts define (`__shellAct`, `__shellMenu`, `__shellToast`, `__shellPad`,
   `__shellPageDrop`), as the spike does.
3. **Scripts.** Move the mirror into one source shared by the three frames (proposal: `web/native-frame/`,
   one core plus a small `post()` adapter per platform). `build-www.mjs` bundles it into `www/` and
   injects it after `android-desktop.js`; it's a same-origin file, so the CSP needs no change.
4. **Switch.** The shim sets `desktop.nativeFrame = true`, and the frame script only hides the web
   chrome when that is set. With it off, the app is today's app. Keep a build flag for one release so a
   bad frame can be shipped dark.
5. **Insets.** The frame owns the system bars: transparent navigation bar with no contrast scrim, the
   app's bars painting behind it, `--native-top` / `--native-bar` / `--native-bottom` for the page. The
   page's own safe-area padding stays off under `html.native-shell`, and `SystemBars` stops handling
   insets, so they aren't added twice.
6. **Window sizes** (from the spike, measured on the Flip4): top bar 56dp, mode bar 64dp, Library bar
   72dp; reading down tucks the top bar and floating controls away; the sheet rests at 40% of the space
   (240–360dp), half on short windows; under 360dp wide, icon-only quick actions and two-up button rows;
   600dp and wider, a `NavigationRail`. `configChanges` keeps the WebView through rotation and folding.
7. **Strings.** Native labels come from the page (`t()` through the state snapshot), so there is one
   string table and ko/en switching keeps working.
8. **Accessibility.** The hidden web chrome must not reach TalkBack: the off-screen `#ed-side`, the
   transparent mirrored dialogs and the hidden bars get `inert` (or `aria-hidden`) while the frame is on.
   Native controls carry the page's labels as content descriptions.
9. **Motion** (owner, 2026-12-08: phase 3 adds motion). Native parts move the way Material 3 parts do, with one
   set of springs (Material 3's standard motion scheme) and nothing the page has to wait for:
   - A mode's panel slides sideways, in the direction of the mode bar (shared axis X). The selection's panel
     rises over a mode's panel and sinks back (shared axis Y). Any other panel change fades through.
   - The Library bar and the mode bar fade through each other; floating controls and snackbars slide and fade in
     and out; the zoom value and the page number roll in the direction they change.
   - A dialog sheet shrinks under a back swipe (predictive back) and springs back if the swipe is cancelled.
   - Nothing resizes the WebView frame by frame: a bar swap resizes the page at most twice, never once per
     animation frame (each resize re-lays out the page).
   - "Remove animations" in the system settings turns all of it off (Compose follows the system's animator
     duration scale).

## Phases

| Phase | What | Rough time |
|---|---|---|
| 0. Decisions, shared script | Settle the questions below. Move `panel.js` / `overlays.js` / the core of `shell.js` into the shared source and point the macOS spike at it, so the three frames read the page the same way. | 2–3 days |
| 1. Skeleton behind the switch | Compose and Material 3 in `mobile/android`, the WebView hosted in Compose, `SealworksFramePlugin`, the bundled script, the CSS that hides the web chrome. Debug (`.dev`) builds only. | 1 week |
| 2. The frame | Everything in the spike: top bar, mode bar and rail, sheet, dialog sheets, menus, snackbars, selection bar, undo/redo and zoom, signature pad, page sorter, Library bar, back button, dark mode, window sizes. Files through `SealworksFiles`: 열기, save, VIEW/SEND intents on a running app and a cold start. | 2–3 weeks |
| 3. Hardening | Keyboard and IME next to sheets (`adjustResize`), TalkBack, large fonts, rotation and folding on a real device, process death and restore, the one save that hung in the spike (never reproduced), replacing the 120ms state poll with change events. Motion (Design 9). Split as 3a (change events and motion), 3b (IME, TalkBack, large fonts), 3c (rotation and folding on the Flip4, process death and restore, the hung save). | 1–2 weeks |
| 4. Tests | `test/android.mjs` presses web controls that are now hidden: keep CDP for document checks and add a native layer (the spike's `uiautomator` label lookup) for the frame. Update `device-touch.mjs`; re-take the screenshot set (the spike's clean-state script). | 1 week, overlapping 2–3 |
| 5. Release | Raise the version to 2.0.0 and `versionCode` above Play's highest, internal testing track, then closed testing on the Flip4 and at least one non-Samsung phone, then a staged production rollout. Managed publishing is on, so going live stays the owner's press. New store screenshots. | 3–5 days |

That adds up to about 6–8 weeks, in line with the spike README's 1.5–2 months.

## Risks

- **The mirror reads the page's DOM.** A change to the page's sheet, menu or dialog markup can break
  the frame silently. Mitigation: a contract test that runs the mirror against the page in all three
  layouts on every page change; later, the page exposes its panels and menus as data (a `__pdfe.frame`
  API) and the scraping goes away.
- **APK size.** Compose adds several MB, more with R8 off. Measure it in phase 1; turning R8 on needs
  keep rules for the plugins' reflection and is a decision of its own.
- **Two ways to do one thing during the switch release.** With the frame able to go dark, the page's
  phone chrome has to keep working too, so both get tested until the switch is removed.
- **Capacitor upgrades.** Moving `bridge.webView` depends on `BridgeActivity`'s layout; pin it and
  check it on each upgrade.
- **The three frames drift.** If macOS and iOS go ahead too, the shared script needs one owner and one
  test.

## Decisions (owner, 2026-12-07)

1. **When, and on which release?** After the current store work settles, as its own release, not riding
   a fix release. First set as 1.5.0; changed the same day to 2.0.0, a major update of the same app (see
   "Same app, major update").
2. **Mirror first or page API first?** Mirror first (it works today in three frames), with the contract
   test; the page API is a later clean-up.
3. **Share the script with macOS and iOS now?** Yes, in phase 0. It costs a few days now and saves keeping
   three copies in step.
4. **First release scope?** Phones in portrait and landscape, foldables open. The cover screen stays out
   (the Flip4 doesn't run apps there), and tablets get the rail but no two-pane layout yet.
5. **APK size budget and R8?** Measured in phase 1, decided then.
6. **Keep the off switch for one release?** Yes.

## Not in this design

- Changing what the page does: PDF output, sealing, OCR, the Library and the write rules stay as they are.
- macOS and iOS frames beyond sharing the script.
- A page bug the spike found that any release can fix on its own: under about 295px wide the Library's
  one-column grid grows to its widest child's min-content and the page runs off the right edge
  (`.home-wrap` needs `grid-template-columns: minmax(0, 1fr)`). The spike works around it with injected
  CSS; the page itself should get the fix.
