# Sealworks 2.0 for macOS, iPhone and iPad: native apps for the App Store (design, 2026-12-08)

Status: started on the owner's request of 2026-12-08 ("macos, ios, ipados에서 native로 앱스토어에 올릴 수 있는 수준까지").
Android is worked on separately. This design follows the decisions already taken for Android
(`2026-12-07-android-native-frame-design.md`): the native frame is not a new app but Sealworks 2.0, a major
update of the same app, and the three frames share one mirror script (`web/native-frame/`).

Evidence: the two throwaway spikes, `spikes/mac-native-shell` (branch `spike/mac-native-shell`) and
`spikes/ios-native-shell` (branch `spike/ios-native-shell`). Both draw the frame in SwiftUI with Liquid Glass
around the unchanged page, but both get their files, Library and seal from `web/dev_server.py`'s fake
`desktop` shim. The work here is mostly the part the spikes skipped: a real `desktop` for Apple platforms.

## The product

| | |
| --- | --- |
| App Store record | the existing one, app 6839072222, bundle id `com.falconoon.sealworks` |
| macOS | the native app replaces the Electron Mac App Store build as version 2.0.0. Same bundle id, so the same sandbox container: a Library made by the Electron store build is where the native app looks for it |
| iPhone, iPad | added to the same record as an iOS platform (universal purchase): one purchase, one name, one set of reviews |
| GitHub release | the Electron DMGs (macOS 13+) and Windows installers as before, plus the native apps built by the release workflow (`apple/scripts/github-assets.sh`): `Sealworks-<v>-macOS-native.dmg` (universal, ad-hoc signed, `Sealworks Native.app` with `com.falconoon.sealworks.native`, macOS 26+; not the Electron DMG's `Sealworks.app` and `.direct`, which it would otherwise overwrite) and `Sealworks-<v>-iOS-unsigned.ipa` (iPhone and iPad, for sideloading tools; most people use the App Store). The native DMG's Library is its sandbox container, not the Electron app's `~/Library/Application Support/PDF Editor`. The owner decided (2026-12-09) that the two DMGs sit side by side: the native one doesn't replace the Electron one, and nothing moves the Electron Library |
| Minimum OS | macOS 26, iOS/iPadOS 26 (Liquid Glass). The Electron store build ran on macOS 13+. People on older macOS keep the last version that runs there (the App Store offers it). The owner confirmed 26 as the minimum (2026-12-09) |
| Version | `MARKETING_VERSION` 2.0.0, `CURRENT_PROJECT_VERSION` above the highest build uploaded for the record |
| Debug builds | bundle id `com.falconoon.sealworks.dev`, no PDF document types: a debug build can never become a PDF handler on the developer's Mac, and its sandbox container is its own |

## Layout

```
apple/
  project.yml              XcodeGen: SealworksMac (macOS) and Sealworks (iOS, iPhone + iPad); .xcodeproj is generated
  Signing.xcconfig.example DEVELOPMENT_TEAM etc.; the real Signing.xcconfig is not in git (like the MAS build's env)
  Shared/                  Swift used by both apps
    WebHost.swift          WKWebView configuration, the app:// scheme handler, the bridge's JS ⇄ Swift wiring
    Bridge.swift           one WKScriptMessageHandlerWithReply: {plugin, method, args} -> reply; events to the page
    Files*.swift           fs, pickers, documents handed to the app, security-scoped bookmarks
    SealStore.swift        the seal's key folder, encrypted with a key held in the Keychain
    Ocr.swift              ocrPage with the Vision framework
    System.swift           info, language, links, confirm, open external, default PDF app (macOS)
  Mac/                     the macOS frame (from the mac spike) and the app's entry
  iOS/                     the iPhone/iPad frame (from the iOS spike) and the app's entry
  web/apple-desktop.js     window.claude.use("desktop") for the page: a port of mobile/src/android-desktop.js
  scripts/build-www.mjs    builds apple/build/www: the page, the shim, the seal worker, web/native-frame
  scripts/archive.sh       xcodebuild archive + export for App Store Connect (mac | ios)
  Resources/               icons, PrivacyInfo.xcprivacy, entitlements, Info.plist pieces
```

## The page and its origin

- The page is the same build as everywhere else (`desktop/scripts/build-page.mjs`), assembled into
  `apple/build/www` with the same CSP `<meta>` as Android, the shim injected before the page script, and the
  native-frame scripts next to it. No page fork.
- It is served from inside the app by a `WKURLSchemeHandler` for `app://sealworks/`, the same idea as the
  desktop app's `app://` protocol: one stable origin, so localStorage and IndexedDB persist, workers (pdf.js, the
  seal) load from the app, nothing is fetched from the network.
- Web Inspector (`isInspectable`) only in debug builds.

## The bridge

- Page → native: `webkit.messageHandlers.sw.postMessage({ plugin, method, args })`, answered through
  `WKScriptMessageHandlerWithReply` (a promise in the page). Native → page: `window.__swEvent(name, data)`.
- The plugin and method names are Android's (`Files`, `Seal`, `System`, `Ocr`), so `apple-desktop.js` stays a
  close port of `android-desktop.js` and the two shims can be compared line by line.
- Errors cross as `"CODE: message"` with the same codes as desktop (`ENOENT`, `EPERM`, `EINVAL`, `ECANCELED`, OCR's
  `unavailable | models | failed`).
- The frame's own messages (`state`, `panel`, `menu`, `dialog`, `toast`, `scroll`, `pick`, ...) stay separate
  handlers, as in the spikes and on Android.

## Files

**iPhone and iPad** follow Android's model, because iOS has the same rule: documents come through the system's
picker or "Open in", never by path.

- `platform: "ios"`, `mobile: true`, `sandboxed: true`. The page treats it like Android (touch layout, the Files
  app's words, no window chrome), with an `is-ios` class and iOS words where they differ.
- The store `~/Library/Application Support/PDF Editor/…` is the app's Application Support folder.
- A picked, created or shared document is `/ios/<id>/<name>` (a folder: `/ios/<id>`). A small table keeps the id,
  the display name and a security-scoped bookmark, so access survives a relaunch.
- Pickers: `UIDocumentPickerViewController` (open, folder, export for save). "Open in" and the share sheet arrive as
  `onOpenURL`, with `LSSupportsOpeningDocumentsInPlace` so the file is edited where it is.

**Mac** follows the Electron store build, because the page's Mac words and flows assume real paths ("Finder의
원본", saving next to the original, a folder for "여러 개 만들기").

- `platform: "darwin"`, `sandboxed: true`. `~` is the real home, `~/Library/Application Support` is the container,
  exactly as `desktop/src/paths.js` maps it with `mapAppSupport`.
- Access outside the container comes from `NSOpenPanel` / `NSSavePanel` / `access.request` and is kept as
  app-scoped security-scoped bookmarks; files opened from Finder or dropped work for the launch. Anything else is
  `EPERM`, which the page already shows as "needs permission".
- `shell.openPath`, `showItemInFolder`, `trashItem` through `NSWorkspace`.

## Seal, OCR, default app

- **Seal**: the seal runs in the page's worker, as on Android: `desktop/src/{seal,pdfsig,pki,der,pdfobj}.js`
  bundled by esbuild with `mobile/src/seal/*` standing in for Node. The key folder is stored by Swift, encrypted
  with AES-GCM under a key kept in the Keychain (`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`). The key only
  leaves for a `.p12` backup the user is saving right now, as Android's `SealKeys` does. No trusted time (`canTimestamp`)
  in the first release, like Android.
- **Seal keys from the Electron store build**: Electron keeps them encrypted with its Keychain-backed safeStorage.
  Reading them is possible (the scheme is public) but is a separate step; until then, a person moving from the
  Electron store build restores the key from a `.p12` backup.
- **OCR**: `ocrPage(png, words)` with Vision's `VNRecognizeTextRequest` (Korean and English, accurate), mapped to
  the desktop's `{ engine, width, height, text, boxes }` with a box per character.
- **Default PDF app (Mac)**: `desktop.defaultApp` with `NSWorkspace.setDefaultApplication(at:toOpen:)`; iOS has no
  such setting and the page already offers nothing there.

## App Store requirements

- Mac: App Sandbox with `files.user-selected.read-write`, `files.bookmarks.app-scope` and `network.client`.
  The last one is WebKit's, not the app's: a sandboxed WKWebView's web content process dies at launch without it,
  even for a page served by the app's own scheme handler. The page still fetches nothing (its CSP allows only
  `app:`), so nothing leaves the device. Hardened runtime on.
- `PrivacyInfo.xcprivacy` for both apps (no tracking, no collected data; the required-reason APIs the code uses).
- `ITSAppUsesNonExemptEncryption = NO`: the seal's cryptography is signing and verification (authentication), as
  in the Electron store build.
- PDF document types (Release only): Mac `Editor`, rank `Alternate`, like the Electron app; iOS `Editor` with
  in-place opening.
- Icons from `docs/brand/sealworks-icon.svg` (the iOS spike already renders the asset catalog).
- iPad: all orientations, multitasking and resizable windows; iPhone: portrait and landscape.
- Signing: the team is the keychain's Apple Distribution certificate's (its OU), written to the untracked
  `apple/Signing.xcconfig` by `scripts/gen.sh`. `BUILD=<n> scripts/archive.sh mac|ios` archives and exports with
  manual signing: Apple Distribution, plus the installer identity for the Mac `.pkg`. The Mac uses the Electron
  store build's "Mac App Store Connect" profile (same app id); iOS needs an App Store profile for the same id,
  either downloaded (`--profile`) or made by Xcode (`--allow-provisioning-updates`, a change to the team's account,
  so only on the owner's word). `BUILD` (CFBundleVersion) must grow past every build uploaded to the record,
  the Electron ones included. Uploading (Transporter or Xcode's Organizer) and "Submit for Review" stay the owner's.

## Phases

| Phase | What |
| --- | --- |
| 1. Skeleton | `apple/` project, bundled page over `app://`, the bridge, the shim with files and the store, both frames ported from the spikes onto the real shim. The Library, open and save work on Mac and in the simulator. |
| 2. Everything the page asks of `desktop` | Seal, OCR, documents from Finder / Files / share sheet, the default PDF app on the Mac, language, links. |
| 3. Store packaging | Icons, privacy manifest, entitlements, document types, export compliance, archives that pass `xcodebuild -exportArchive` validation. |
| 4. Tests and hardening | Swift tests for path mapping and the bridge; a contract test for `apple-desktop.js`; the frame's checks on the simulator; VoiceOver, Dynamic Type, keyboard on iPad. |

## Risks

- The mirror reads the page's DOM, as on Android; the shared contract test (`npm run test:native-frame`) covers
  all three frames.
- `web/native-frame/` is on the Android branches (PRs #1–#5), not on main yet. This branch is based on main and
  carries `web/native-frame/` as on `claude/android-native-frame-phase3a` (2bdd623, PR #6); whichever lands
  second takes the other's version of those three files.
- macOS 26 and iOS/iPadOS 26 as the minimum (see the table), confirmed by the owner.
