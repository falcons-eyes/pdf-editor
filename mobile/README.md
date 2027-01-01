# Sealworks for Android

Capacitor 8 shell (Android only) for `web/pdf-editor.html`, the same offline page the desktop app ships.
Package `com.falconoon.sealworks`, version 2.1.1 (versionCode 8), minSdk 26, target/compile SDK 36.
Design contract: `docs/design/android.md` (plus `seal-and-language.md`, `appstore-build.md`).

```sh
cd mobile
npm ci
npm run sync          # build www/ and copy it into android/ (npx cap sync android)
npm run apk           # sync + ./gradlew assembleDebug  -> android/app/build/outputs/apk/debug/app-debug.apk
npm run aab           # sync + ./gradlew bundleRelease  -> android/app/build/outputs/bundle/release/app-release.aab
npm run test:seal     # seal bundle in plain Node (no device)
npm run test:android  # emulator test (boots the Pixel_7 AVD headless, see below)
npm run icons         # re-render launcher/splash icons from docs/brand/*.svg
```

Gradle needs **JDK 21** (Capacitor 8 compiles for Java 21). Android Studio's bundled JBR works:
`export JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home"`. Android SDK path is in
`android/local.properties` (`sdk.dir=…`, not committed). Open `android/` in Android Studio to run on a device.

## Layout

| path | what |
| --- | --- |
| `scripts/build-www.mjs` | builds `www/` (gitignored): runs desktop's `scripts/build-page.mjs` from a patched copy in `.build/` (three lines swapped: output → `www/`, packages from `mobile/node_modules`; it fails if those lines change), injects a CSP `<meta>` and `android-desktop.js` before the page script, bundles the seal |
| `src/android-desktop.js` | the `desktop` shim: `window.claude.use("desktop")` (bundled with `@capacitor/core`) |
| `src/seal/` | the seal for the WebView: `entry.js` (bundle entry, native key store glue), `node-crypto.js` (node:crypto adapter), `node-fs.cjs`, `node-path.cjs`, `node-util.cjs`, `globals.js` (Buffer, process), `seal-worker.js` |
| `android/app/src/main/java/com/falconoon/sealworks/` | `MainActivity.kt` (plugins, splash, WebView hardening, key-store interceptor), `plugins/SealworksFilesPlugin.kt`, `DocTable.kt`, `SealworksSealPlugin.kt`, `SealKeys.kt`, `SealworksSystemPlugin.kt` |
| `android/app/src/main/res/xml/` | `file_paths.xml` (FileProvider: the store only; debug adds `test-docs/`), `data_extraction_rules.xml`, `backup_rules.xml` |
| `scripts/make-icons.mjs`, `store/play-icon-512.png` | icons (headless Chromium via playwright-core) and the 512 px Play listing icon |
| `test/seal.mjs`, `test/android.mjs` | tests; screenshots and pulled PDFs go to `test/out/` (gitignored) |
| `test/frame-shots.mjs`, `screenshots/frame/` | the native frame's screenshot set and the script that takes it |

No third-party Capacitor plugins: three small Kotlin plugins do files, keys and system bits. JS
dependencies bundled into the app: `@capacitor/core` (MIT), and for the seal `node-forge` (already the
desktop's), `pdf-lib`, `@signpdf/*` (MIT), `@noble/hashes`, `@noble/curves` (MIT, audited, maintained),
`buffer`, `path-browserify` (MIT).

## The `desktop` object on Android

Everything in `docs/design/android.md`, with these values and additions:

| member | Android |
| --- | --- |
| `standalone`, `platform`, `mobile`, `sandboxed`, `version` | `true`, `"android"`, `true`, `true`, `"2.0.0"` |
| `links` | privacy `https://sealworks.falconoon.com/privacy/`, support `…/support/`, repo GitHub |
| `fs.*` | store paths and document paths only (below); everything else rejects `EPERM`, `exists()` → `false`; `<store>/seal/…` → `EPERM`. Bytes cross the bridge as base64 in 3 MB chunks; a write reaches its target only when complete |
| `dialog.open({kind})` | `ACTION_OPEN_DOCUMENT` (`pdf`, `image` = `image/*`, `cert` = PKCS#12 types), `kind: "folder"` = `ACTION_OPEN_DOCUMENT_TREE`; read+write persistable permission taken when the provider allows; `start` (a `/android/…` path) becomes `EXTRA_INITIAL_URI` |
| `dialog.save({name, start})` | `ACTION_CREATE_DOCUMENT`, `application/pdf`, `.pdf` added → page path or `null` |
| `access.request(path, {kind})` | the open panel at that document (or folder); picking the same file returns the same page path |
| `onOpenFile(cb)` | `ACTION_VIEW` / `ACTION_SEND` / `ACTION_SEND_MULTIPLE` of `application/pdf` (`content://`), at cold start and while running; queued until a callback registers |
| `shell.openPath(p)` | `ACTION_VIEW` chooser ("Open with" / "다른 앱으로 열기"); store files go out through the FileProvider, read-only, per request |
| **`shareFile(p, { name }?)`** | **addition.** The share sheet: `ACTION_SEND` of `application/pdf`, read-only grant, this app left out. A store file goes through the FileProvider under `name` (a library copy is stored under an id); a document keeps its provider's name. `ENOENT` gone, `EPERM` not a PDF or access lost, `ENOAPP` no app takes PDFs. iOS has no such member: there `shell.showItemInFolder(p)` is the share sheet, and the page's `sharePath` uses whichever is there |
| `shell.showItemInFolder` / `trashItem` | resolves (no-op) / `EPERM` |
| `openExternal(url)` | https only (`EINVAL` otherwise), in the browser |
| `setLanguage(lang)` | saved (SharedPreferences), used for native strings and seal errors; first run follows the system (ko* → ko) |
| `window.*`, `Menu.*`, `app.dock.*` | no-ops; `pathForFile()` → `null` |
| **`onBack(cb)`** | **addition.** `cb()` runs on the system back button/gesture; return (or resolve) `true` when the page used it (closed a sheet/dialog, left the editor). Newest callback first; returns an unsubscribe function. If no callback returns `true`, the app goes to the background (Android's own behaviour at the root). While *no* callback is registered, the shim's fallback closes the top open `<dialog>`, then leaves the editor (`__pdfe.showHome()`), then backgrounds |
| `defaultApp` | `kind: "android"`. `check()` resolves `ACTION_VIEW` on a `content://` PDF with `MATCH_DEFAULT_ONLY`: this app → `{state:"yes"}`, the system's chooser → `{state:"no"}`, another app → `{state:"no", other:{pkg, name}}` (name from PackageManager), a failure → `"unknown"`. `openSettings(pkg)` → that app's info page (`ACTION_APPLICATION_DETAILS_SETTINGS`). `trySample(storePath)` → `ACTION_VIEW` on a PDF directly in the store through the FileProvider, no package, no `createChooser` (so the system offers 한 번만 / 항상). `onProof(cb)`: the reserved `<store>/_default-app-check.pdf` coming back with `ACTION_VIEW` isn't adopted (no library entry, the editor's document stays); `cb()` runs instead, also at cold start. Every activity resume reaches a visible page as a window `focus` event (the chooser is translucent: without it the page would never hear that it came back) |
| `seal.*` | same API and results as desktop (desktop/src/seal.js itself, bundled); confirmations are native dialogs (`ECANCELED` when declined); `exportIdentity` writes the `.p12` through the save panel; `identity().protected` is `"os"` |

Errors reject with `"CODE: message"` and `.code` (`ENOENT`, `EPERM`, `EEXIST`, `EISDIR`, `ENOTDIR`, `EINVAL`, `EIO`).

### How paths map

| page path | Android |
| --- | --- |
| `~/Library/Application Support/PDF Editor/…` | `filesDir/store/…` (app-private; the page's prefs, library, document copies, thumbnails) |
| `/android/<id>/<display name>` | a document the user picked, created or sent; `<id>` → `{ uri, name, tree, persisted }` in `noBackupFilesDir/documents.json` |
| `/android/<id>` | that document's virtual folder (`dirname()`; listing shows the one file; writing another name there is `EPERM`, so "save next to the original" falls back to `dialog.save`), or a picked folder (tree): its files are `/android/<id>/<name>`, writing a new name creates it |

The same URI always gets the same id (re-picking a file keeps its page path). `stat` returns the
provider's size and `lastModified`. A provider that says the document is gone → `ENOENT`; lost access
(no persistable grant, e.g. a file shared for one session, or after restore on another device) →
`EPERM`. Some providers revoke the grant when a file is deleted, so a deleted file can also read `EPERM`.

## The seal on Android

`desktop/src/{seal,pdfsig,pki,der,pdfobj}.js` are bundled **unchanged** with esbuild (nothing copied):
`node:crypto` → `src/seal/node-crypto.js` (sync SHA-1/2/3 and MD5 from @noble/hashes; RSA PKCS#1 v1.5/PSS
and DSA with BigInt; ECDSA P-256/384/521, secp256k1 and Ed25519 from @noble/curves; RSA key generation
with WebCrypto; AES-GCM with node-forge), `Buffer` → `buffer`, `fs` → a mount over the seal files. It
runs in a dedicated Worker (`www/seal/`), so sealing doesn't block the page. Results are the desktop's:
`test/seal.mjs` checks the same fixtures and statuses and cross-verifies with desktop's Node code.

**Key storage.** The private key never sits in the page, and at rest only in the Keystore-encrypted file:

- `noBackupFilesDir/seal/key.bin` = `PDFEK1O\n` `SWKS2\n` | public key | IV | AES-256-GCM(PKCS#8), encrypted
  with a non-exportable AES key in the **Android Keystore** (alias `sealworks.seal.kek.v1`), written by
  `SealKeys.kt`. `identity.json`, `cert.pem`, `chain.pem` sit next to it (same layout as desktop).
- Signing happens in Kotlin (`SHA256withRSA` / `SHA256withECDSA` over the CMS signed attributes). The worker
  reaches `SealKeys` with synchronous `GET https://localhost/_sealworks/{store,sign,export}` requests,
  answered in `MainActivity`'s `shouldInterceptRequest` (in-process, no network). desktop's seal code signs
  synchronously, which is why it isn't a Capacitor call. `seal.js` sees a *handle* key (public key +
  native reference) from its `safeStorage.decryptString`, so its code is unchanged.
- `sign` accepts only CMS signed attributes (a DER SET with messageDigest); `export` hands out the PKCS#8
  once, within 2 minutes after the user picked where a `.p12` goes in the save panel. So a compromised page
  can at most seal PDFs (as on desktop), not take the key.
- Plaintext key material exists only inside the seal worker while creating, importing or exporting an
  identity (JS strings can't be wiped; the Kotlin side zeroes its buffers).
- Lost Keystore key (reset, restore to another device): `sign` → `EIO` "the sealer key can't be unlocked";
  import the `.p12` backup. Move an identity between devices with the `.p12` backup.

## Backup (`android:allowBackup="true"`)

- Google cloud backup (Android 12+ `data_extraction_rules.xml`, 8–11 `backup_rules.xml`): only the
  language setting. Not the store (signature images, records, document copies), not `no_backup/`.
- Device-to-device transfer: the store moves (the library comes along; documents then need re-granting).
  Never `no_backup/` (seal key, document table) — it is excluded by the system and explicitly.

## Permissions and offline

The merged manifest has **no** `INTERNET` (removed with `tools:node="remove"`, which also keeps a future
plugin from adding it) and one dangerous permission, `CAMERA`, for the live scan (`scan/ScanCamera.kt`): asked
for as the scan opens, never required (`uses-feature … required="false"`), and nothing seen leaves the device; without
it, pictures come through the system's photo picker. SAF needs none. The only other entry is androidx's
signature-level `DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION`. Capacitor serves the page from the APK through
`shouldInterceptRequest` on `https://localhost`, which needs no network permission (verified in the
emulator, including the CDP test in debug builds, which uses a local abstract socket). CSP (same as the
desktop `app://` policy): `default-src 'self'`, `connect-src 'self' data: blob:`, `object-src`/`frame-src 'none'` …;
the test checks a remote `fetch` is blocked and every request stays on `https://localhost`. WebView file
and content URL access are off; geolocation off; remote debugging only in debug builds.

## Tests

`npm run test:seal` — 75 checks: the crypto adapter against Node (hashes, RSA/PSS/ECDSA/Ed25519/DSA, AES-GCM,
key generation), certificate, sign → verify → tamper statuses, both `desktop/test/fixtures`, identical
verify results to desktop's Node implementation, seal on one side / verify on the other, `.p12` both ways,
openssl interop, and the identity store with a simulated `SealKeys` (same requests and file layout).

`npm run test:android` (or `node test/android.mjs [--build] [--keep-emulator] [--serial <adb serial>]`):
boots `Pixel_7` headless (`-read-only`, port 5584), reinstalls the debug APK, attaches over CDP
(`adb forward tcp:9333 localabstract:webview_devtools_remote_<pid>`) and checks boot, CSP/offline, fs and
path rules, example document, placing a signature, save (EPERM → save panel), seal + verify intact on the
device and with desktop's Node verifier, tamper, language, `.p12` backup/import, the key-store guards,
the page's own "Seal and save" + "Verify seal", back button, VIEW/SEND intents (running and cold start,
through the app's own FileProvider `content://` URIs), restart persistence, open-with, and finally the
real DocumentsUI save and open panels (tapped through uiautomator). Stops the emulator at the end.

The debug build is `com.falconoon.sealworks.dev` ("Sealworks Dev"), so it installs beside a store copy on a
real phone and never touches its data. With `--serial` on a real phone the test leaves the phone's animation
settings alone; the real save-panel step leaves one small `real_saf_*.pdf` in the folder DocumentsUI picks
(usually Download), which is safe to delete.

`node test/device-touch.mjs --serial <adb serial> [--install]` drives a real phone with its own touch input
(`adb shell input motionevent`): place a stamp, tap to select, drag it into the next page (it lands under the
finger) and, held at the screen's bottom edge, to a far page (the view scrolls; one undo step), touch and hold
for the item's actions, "Move to page…", and the sizes a finger has to hit (handles, bottom bar, menu rows).
With the native frame it reads the frame's own controls from a `uiautomator` dump: the mode bar,
undo/redo and 완료 by the names TalkBack reads, the item's actions as a native menu, "Move to page…" as a native
sheet, and the quick actions stepping aside as the state the page posts to the frame. The document itself is
still read over CDP. Screenshots go to `test/out/device/` (on a foldable, of the main display).

`node test/frame-shots.mjs --serial emulator-<port>` takes the native frame's screenshot set, checked in at
`screenshots/frame/` (36 pictures: nine scenes, light and dark, at the phone's size and the cover screen's; see its
README). It clears the debug app's data, so it runs on an emulator only.

Debug-only test hook (like `PDFE_TEST_NO_DIALOGS` on desktop): `window.__sealworksTest.Files.testHook({ enable, pick? })`
— while on, save/open/access panels answer themselves with files in `filesDir/test-docs/` (served by the
FileProvider, read and written through the ContentResolver), open-with records the URI, confirmations
pass. `testHook` rejects in release builds, and `__sealworksTest` exists only in debug builds.

## Native frame

The page's chrome drawn natively with Jetpack Compose and Material 3, built in phases
(`docs/superpowers/specs/2026-12-07-android-native-frame-design.md`; it ships as Sealworks 2.0, the same app).
`BuildConfig.NATIVE_FRAME` is on in every build, debug and release, unless Gradle gets `-PsealworksFrame=false`,
which builds the 1.x app (the page draws its own chrome). The switch stays for one release, so 2.0 can go back to
the 1.x chrome with a rebuild if the frame misbehaves on a phone; drop it in the release after.
`FrameTest.frameIsOnInEveryBuildUnlessSwitchedOff` checks both build types against the switch.

APK size with Compose (BOM `2026.03.00`: `material3`, `ui`, `foundation`, `activity-compose`), measured on the
unsigned `assembleRelease` without the OCR models, before R8 was on:

| | bytes |
|---|---|
| before Compose | 13,057,842 |
| with Compose | 19,103,712 (+6,045,870, +46%) |

R8 is on since the release after 2.1.0 (see "R8" under the release steps).

Phase 2a makes the top bar, the mode bar or rail, and the Library bar native. Phase 2b: the sheet, the selection bar
and the floating undo/redo, zoom and page number are native too, and the page's sheet stays laid out off screen so the
mirror can read it. Phase 2c: the page's menus are Material menus, its dialogs bottom sheets and its toasts snackbars,
all acting on the page's own; the sealer stays the page's own until the mirror can tell a password field from a text
field. In the page's wide layout (880px and wider, which has its own toolbar and side panels) native draws no bars yet,
and the page's own bars clear the system bars the frame reports.

Phase 2d: the signature pad (직접 서명) and the page sorter (쪽 정리) are native sheets too. The pad hands each point of a
stroke to the page's canvas as a pointer event (`__shellPad`), so the page smooths, keeps and saves the strokes as it
always has; the stroke being drawn is painted natively until the page's picture comes back, so the line doesn't wait
for the round trip. The pad is white with the page's ink in light and dark, and the sheet doesn't follow a stroke's
drag. In 쪽 정리 each card has the page's thumbnail and its move, rotate and delete buttons, named by the page; a long
press then drag moves a page, and the drop is the page's own drag and drop (`__shellPageDrop`, through `movePageTo`).

Phase 3a: the frame learns of the page's changes as they happen (`core.js` reads the state on a DOM change, a resize or
a colour scheme change, at most once per 32ms, with a read once a second as the fallback) instead of every 120ms, and
its parts move with Material 3's standard springs. A mode's panel slides the way of the mode bar, the selection's
rises over it and sinks back, and any other panel change fades through. The mode bar and the Library bar fade through
each other, the floating controls slide and fade, a snackbar slides in and fades out in place, the zoom and the page number roll the way they change,
and a dialog sheet shrinks under a back swipe and springs back if the swipe is cancelled. The bottom bar's size never
animates, because each size change of it resizes the page. With "Remove animations" on, everything lands at once.

Phase 3b: the keyboard, TalkBack and large text. While the keyboard is up, the bottom bar and the floating controls
step aside, and a field asks for the keyboard its page field wants (`inputmode` or the input's type, so 쪽 이동's page
number gets a number pad). The sheet's handle names what a tap does and offers expand, collapse and dismiss to
TalkBack. Dimmed undo and redo read as disabled, titles are headings, a dialog sheet announces its title, a toggle
or radio row is one control, and a password field shows dots and is kept from the keyboard's suggestions. A font size change no longer recreates the activity (`fontScale` in `configChanges`), so
the open document stays open and the WebView's text zoom follows the new size. The mode bar and the Library bar grow
with the text, and the top bar drops the subtitle from 130%.

With the frame on, `MainActivity` moves Capacitor's WebView into a `ComposeView` and makes the window edge to edge.
The system bars are transparent and Capacitor's SystemBars no longer pads the window. The WebView runs from the top
of the screen under a 56dp top bar, which slides away while you read down. Below the page sits the editor's 64dp mode
bar (a `NavigationRail` at the side in windows 600dp and wider) or the Library's 72dp bar, painted behind the
navigation bar.

The shared mirror scripts (`web/native-frame/core.js`, `panel.js`, `overlays.js`) report the page's state through the
`SealworksFrame` plugin, and the bars press the page's own buttons. The frame tells the page what its bars cover
(`--native-top`, `--native-bottom`, `--native-bar`) and the adapter maps the page's safe areas onto those values, so
the page's sheet, menus and full-screen dialogs clear the native bars.

Where things live (paths from `mobile/`; Kotlin under `android/app/src/main/java/com/falconoon/sealworks/`):

| | |
|---|---|
| `…/frame/Frame.kt` | the page's posts in; presses of the page's buttons, the `native-chrome` class and the insets out; the bars tucked away while reading down |
| `…/frame/FrameState.kt` | the state the bars draw from, parsed from the mirror's `state` post |
| `…/frame/FrameScreen.kt` | the Compose screen: the WebView edge to edge, the top bar over it, a bottom bar or a rail, the keyboard |
| `…/frame/Bars.kt` | the top bar, the mode bar, the mode rail and the Library bar |
| `…/frame/FramePanel.kt` | the page's open sheet, parsed from the mirror's `panel` post |
| `…/frame/Sheet.kt` | the native sheet: its handle, title row and close, the panel scrolling under it |
| `…/frame/Panel.kt` | the panel's nodes as Material controls, each acting on the page's own (`Frame.act`) |
| `…/frame/Floating.kt` | the selection bar and the floating undo/redo, zoom and page number |
| `…/frame/FrameOverlays.kt` | the page's open menu, top-most dialog and toasts, parsed from the mirror's `menu`, `dialog` and `toast` posts |
| `…/frame/Overlays.kt` | a page menu as a Material menu, the page's toasts as snackbars |
| `…/frame/DialogSheet.kt` | a page dialog as a modal bottom sheet: title, body, footer buttons; every way out asks the page to cancel; it follows a back swipe |
| `…/frame/FrameMotion.kt` | the springs, and which way a thing moves: a panel (`panelMotion`), a number (`countDirection`), a leaving snackbar (`mergeLeaving`), a back swipe (`predictiveBackScale`) |
| `…/MainActivity.kt` (`hostFrame`) | the WebView into Compose, edge to edge, SystemBars' insets handling off |
| `android/app/src/main/res/drawable/ic_*.xml` | the frame's icons, the page's own glyphs |
| `…/plugins/SealworksFramePlugin.kt` | page → native (`window.__nativePost`), registered only with the frame on |
| `src/android-frame.js` | the page side: starts the mirror only when the shim reports `nativeFrame`; under `html.native-chrome` hides the page's bars and maps its safe areas onto the native ones |

The frame's TalkBack semantics have Compose UI tests (`FrameA11yTest`). Run them on the emulator only, since
`connectedAndroidTest` would use every attached device:

```sh
cd android && ./gradlew :app:assembleDebug :app:assembleDebugAndroidTest
adb -s emulator-5584 install -r -t app/build/outputs/apk/debug/app-debug.apk
adb -s emulator-5584 install -r -t app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk
adb -s emulator-5584 shell am instrument -w -e class com.falconoon.sealworks.frame.FrameA11yTest com.falconoon.sealworks.dev.test/androidx.test.runner.AndroidJUnitRunner
```

To build and test without the frame:

```sh
cd android && ./gradlew assembleDebug -PsealworksFrame=false
cd .. && node test/android.mjs --no-frame
```

`node test/android.mjs` alone expects the frame on and runs the frame's checks: the top bar's title and 완료, the page
running edge to edge under it, the mode labels and a tap changing the mode, reading down tucking the top bar away,
the native sheet (resting on the mode bar, a choice and a field acting on the page, closing from either side, a web
dialog opened from it, two-up rows under 360dp, the Library's sheet), the selection bar and the floating controls
(acting on the page, above the sheet, icons under 360dp, gone over a web dialog), the rail at 600dp, the language switch, the native back and the Library bar, a
web dialog clearing the top bar, the page's menus (완료's from the native 완료, an item running the page's, a menu the
page closes), its toasts as snackbars above the floating controls, its dialogs as sheets (Back, a field typing into the
page's, a toast over one, one over another, one that refuses to close), the keyboard, the icon-only Library button under 360dp, dark mode and Back. Some
of these change the AVD's density and night mode; the test resets both afterwards. The motion checks (3a): four fast
mode taps settle on the last mode's panel, a panel lands at once with `animator_duration_scale` 0 (put back as it
was), a snackbar leaves with the page's toast, the floating controls come back after a web dialog, a bar swap resizes
the page at most twice and keeps the mode bar on the screen's bottom (animations slowed 20 times, put back), and a dialog sheet shrinks under a back swipe, stays open when the swipe is cancelled and runs
the page's Back when it finishes. The 3b checks: the three typing scenarios five times over, the bars and floating controls stepping
aside for the keyboard (the page resizing at most twice each way), Back with the keyboard up sending what was typed, a number keyboard for a number field, every native
control having a name (swept in eight places), dimmed undo or redo saying so, the handle opening a panel and bringing
it back, and at 200% text (`font_scale`, put back as it was) the document staying open, the page's text following,
the bars holding their labels in en and ko, the page clearing the top bar and 저장's buttons within reach.
The 3c checks turn the emulator to landscape and back (`accelerometer_rotation` and `user_rotation`, put back as they
were) with an expanded sheet, 저장 with a name typed (and once turned right as it opens), the keyboard up in 쪽 이동's
field, and an item's menu open: nothing is reloaded, the sheet comes back expanded, what was typed is kept, and the
frame and the page agree on the menu. A wider window (`wm size 1768x2208`, reset after) stands in for a foldable
opened: the rail shows and the document stays.

They also let Android drop the app in the background and bring it back through Recents, as a person does. Two ways:
the process is killed once the activity has saved its state (`run-as … kill -9`, the low-memory kill; emulator only),
and Developer options' "Don't keep activities" is turned on through the Settings screen (the shell's
`always_finish_activities` setting isn't read after boot). The switch is turned off again, but Developer options stay
on: turning them off also turns off USB debugging, and adb loses the emulator. The test AVD runs `-read-only`, so a
restart drops it. Checked: with the frame, a PDF sent to the app doesn't open a second time (without it, as in release
builds, the sent PDF comes back in the editor: handling the intent again is how today's app gets it back, unless a
file panel was up when Android dropped the app, whose answer wins); a save panel
answered after the process died leaves no empty file, and leaves alone an existing file the user picked and confirmed
"Overwrite …?" for; a PDF picked then still opens; the open document comes back in its mode with its items (with 저장
open when the process died: the document comes back without the dialog); and a PDF sent to the app after the process
died opens without the old document being brought back over it. Only the document and its mode come back, not the
scroll position, the zoom or an open dialog.

The emulator can't check the insets the way phones get them. A phone with WebView 140 or later also passes the
window insets to the page itself; the test AVD's WebView is older. After changing the frame, how the activity hosts
the WebView, or anything about insets, also run the phone check on a phone with an up-to-date WebView, awake and
unlocked:

```sh
node test/frame-insets.mjs --serial <serial> --install
```

It installs the debug APK over the phone's `.dev` app with `adb install -r` (the app keeps its data; nothing is
uninstalled) and opens the example document. In the Library and the editor it checks that the WebView runs from the
screen's top, the content starts below the top bar (status bar + 56dp) and the bottom bar reaches the screen's
bottom. It then turns the screen to landscape and back, checks that the top bar follows the status bar and the
content still clears it, and restores the phone's rotation settings. From 3c it also turns with an expanded sheet and
with 저장 open and a name typed, and checks that both come back as they were with nothing reloaded.

Folding can't be driven over adb, and a folded phone locks. On the Galaxy Z Flip4, check it by hand after changing the
frame or the activity:

1. With a document open and its sheet up, close the phone.
2. Open it again and unlock.
3. Expect the same document, sheet and bars, with nothing reloaded.

## Release (AAB for Google Play)

1. Create the upload key once and keep it out of the repo (`*.jks`/`*.keystore` are gitignored):
   ```sh
   keytool -genkeypair -v -keystore ~/keys/sealworks-upload.jks -alias upload \
     -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=Falcon Eyes Inc., O=Falcon Eyes Inc., C=KR"
   ```
2. Give Gradle the values as Gradle properties (`~/.gradle/gradle.properties`) or environment variables:
   `SEALWORKS_UPLOAD_STORE_FILE=/Users/…/keys/sealworks-upload.jks`, `SEALWORKS_UPLOAD_STORE_PASSWORD=…`,
   `SEALWORKS_UPLOAD_KEY_ALIAS=upload`, `SEALWORKS_UPLOAD_KEY_PASSWORD=…` (defaults to the store password).
   On macOS the password can stay out of files: store it once with
   `security add-generic-password -a upload -s sealworks-upload-key -w` (it prompts), and set only
   `SEALWORKS_UPLOAD_STORE_FILE`; Gradle reads the password from the login Keychain.
3. `npm run aab` → `android/app/build/outputs/bundle/release/app-release.aab` (signed with the upload key;
   without `SEALWORKS_UPLOAD_STORE_FILE` Gradle warns and the bundle is unsigned). Check with
   `jarsigner -verify -certs app-release.aab`.
4. Play Console: enrol in Play App Signing (Google holds the app signing key), upload the AAB.
   Language splits are off (`bundle.language.enableSplit false`): the app switches ko/en itself.
5. For every upload, raise `versionCode` in `android/app/build.gradle` (and `versionName` with the app version).

### R8

Release builds run R8 (`minifyEnabled`, `shrinkResources`, `proguard-android-optimize.txt`); debug builds don't. From
2027-02-15 Google Play wants at least 25 % each of shrinking, optimization and obfuscation from apps with more than 10 MB
of DEX ([requirement](https://support.google.com/googleplay/android-developer/answer/18852573)). Measured on 2.1.0's code:

| | before | with R8 |
|---|---|---|
| DEX | 23.9 MB | 3.2 MB |
| signed APK (all ABIs, with the OCR models) | 61.0 MB | 53.8 MB |
| cold start on a Galaxy Z Flip4 (median of 7) | 721 ms | 623 ms |

About 94 % of the code is shrunk, optimized and obfuscated
(`BUNDLE-METADATA/com.android.tools/r8.json` in the AAB).

- Capacitor's plugins and their `@PluginMethod`s are kept by `@capacitor/android`'s own rules, native methods by the
  default rules. Anything new that is found by name at run time needs a rule in `android/app/proguard-rules.pro`.
- The AAB carries `mapping.txt`, so Play Console shows readable crash reports. It is also in
  `app/build/outputs/mapping/release/`, overwritten by every build.
- The "error occurred when parsing kotlin metadata" warnings come from Kotlin being newer than AGP's R8. They matter only to
  Kotlin reflection, which the app doesn't use.
- Test a release build on a phone before an upload: a debug build can't show a missing keep rule.

## Icons and splash

`npm run icons` renders from the brand masters in `docs/brand/` (see its README): legacy
`ic_launcher`/`ic_launcher_round` (48 dp, all densities), adaptive icon = gradient background drawable
(the tile's colours) + foreground (the page and wax seal without the tile, inside the 66 dp safe zone)
+ `ic_launcher_monochrome` (the one-colour mark, for themed icons),
`ic_splash` for the SplashScreen API (`windowSplashScreenAnimatedIcon` on the icon blue; kept until the page
has loaded, at most 3 s), and `store/play-icon-512.png`.
