# Make Sealworks the default PDF app: a guided flow

**Why.** Most people who install Sealworks don't know where their computer or phone decides which app opens a
PDF. Today the app only registers itself under "Open with" on every platform and never says more, so a PDF
someone double-clicks still opens in their old viewer. The owner wants the app to walk them through it, one
step at a time, on each platform (2026-12-06).

**Goal.** After someone has finished a first piece of work, offer once to make Sealworks open their PDFs, and
when they accept, take them to the exact switch on their platform with the steps spelled out. The same guide
stays reachable from the app's settings.

**Non-goals.**
- iOS: there's no iOS app.
- Other file types.
- Making the installers take the default by themselves. `desktop/build/installer.nsh` deliberately avoids this,
  and that stays.
- Pictures of the system's own screens in this version. The steps are text that uses the system's own labels.

**Anti-goals.**
- Changing the default without a tap from the person.
- Asking again and again. The card appears on its own at most twice per install.
- A test run, or a dev build, that changes the default PDF app on the owner's Mac or Flip4.
- Store rejection over defaults (Mac App Store, Microsoft Store, Play).

## Approaches

**A. Ask after the first 완료, keep a settings entry (chosen by the owner, 2026-12-06).** The card follows a
saved 완료, when the person has just seen what the app does. Someone who only reads PDFs and never saves won't
see the card. They still have the settings entry.

**B. Ask on the home screen at first launch.** Reaches everyone. But it asks before the person knows the app,
which is when "no" comes easiest, and on the Mac App Store it reads as a nag.

**C. Settings and Help only.** Never in the way, but the people this is for won't find it.

## Design

### When the card appears

- **On a successful save from 완료** (`performSave` finished: a file was written, not cancelled). The card
  appears after the save's own toast and the after-save check, never on top of them.
- **Only if the app can be made the default here** (see the platform list) **and is not already it.**
  - If the check answers "unknown" (the platform couldn't tell), the card appears.
- **At most twice per install:**
  - on the first such save;
  - if the person chose 나중에 ("Later"), once more on the fifth successful save after that.
  - 다시 묻지 않기 ("Don't ask again") ends it.

  The state lives with the app's preferences.
- **Never in the browser build**, or anywhere without the desktop bridge.

Card copy: "다음부터 PDF를 열면 Sealworks로 바로 열리게 할까요?" with 나중에 · 다시 묻지 않기 · 알려주세요 →
(English: "Open PDFs in Sealworks from now on?" Later · Don't ask again · Show me how →).

### The guide

It's one dialog. Step by step, it shows:
- what to do, numbered;
- the system's labels in bold;
- one button where the app can take the person there itself.

When the app regains focus (desktop) or resumes (Android), it checks again. Once Sealworks is the default, the
dialog says so ("이제 PDF가 Sealworks로 열립니다 ✓", "PDFs now open in Sealworks ✓") and closes on the next
tap.

**macOS (DMG and Mac App Store; macOS 13 and later).** "This app" means this running bundle, by path, not by
bundle id: dev builds share the DMG's id. The card, the entry and `set()` exist only for a packaged app running
from `/Applications` or `~/Applications`, not translocated and not from a mounted disk image. Anywhere else,
`check()` answers "unknown" and nothing is offered. So a dev build can never point PDFs at itself.
1. A button: "Sealworks를 기본 PDF 앱으로" ("Make Sealworks the default PDF app"). It calls
   `NSWorkspace setDefaultApplicationAtURL:toOpenContentType:` with the app's own bundle URL and `UTTypePDF`.
   If macOS asks for confirmation, that dialog is the system's.
2. If the call fails, or the check afterwards still says "not default", the dialog shows the Finder steps:
   1. pick any PDF;
   2. 정보 가져오기 (⌘I);
   3. 다음으로 열기: Sealworks;
   4. 모두 변경….

The check is `NSWorkspace URLForApplicationToOpenContentType:` (UTTypePDF), compared by path with the running
bundle.

**Windows, installer build.**
1. The installer also registers Sealworks as an app with capabilities:
   - `Software\Sealworks\Capabilities` with `.pdf → PDFEditor.pdf` under FileAssociations;
   - an entry under `Software\RegisteredApplications`.

   Without these, Sealworks doesn't appear in Settings' Default apps list. It still doesn't take the default.
   The installer offers "just me" and "all users" (`perMachine: false`, `oneClick: false`), and `installer.nsh`
   writes through `SHCTX`. So these go to HKCU or HKLM to match the install, and the uninstaller removes them
   from the same hive.
2. A button: "설정 열기" ("Open Settings"). It opens `ms-settings:defaultapps?registeredAppUser=Sealworks`
   for a "just me" install, or `registeredAppMachine=Sealworks` for "all users". Where the link isn't
   understood, it opens `ms-settings:defaultapps`.
3. The steps:
   - Windows 11: 기본값 설정 ("Set default") at the top, or **.pdf** → Sealworks.
   - Windows 10: search for ".pdf" under 파일 형식별 기본 앱 선택 ("Choose default apps by file type").

The check reads `HKCU\…\Explorer\FileExts\.pdf\UserChoice` ProgId and compares it with `PDFEditor.pdf`.

**Windows, Microsoft Store build.** The same guide. The package already declares the association. The check
compares the UserChoice ProgId with the package's own ProgId. **Portable build:** it registers nothing, so the
card never appears.

**Android.**

The check resolves `ACTION_VIEW` on a `content://` PDF with `MATCH_DEFAULT_ONLY`. The answer is one of:
- **this app:** already the default;
- **the system's chooser:** no default is set;
- **another package:** that app is the default.

The manifest's `<queries>` already covers this.

1. If another app is the default: a button opens that app's info page (`ACTION_APPLICATION_DETAILS_SETTINGS`)
   with the steps 기본으로 열기 / 기본값으로 설정 → 기본값 지우기 ("Open by default / Set as default → Clear
   defaults"). The app's name comes from PackageManager.
2. Then: "샘플 PDF로 지금 해보기" ("Try it now with a sample PDF"). The page writes its generated sample
   (`makeSamplePdf`) into `files/store/` under a reserved name, and the app opens it with `ACTION_VIEW` and no
   package set, through its own FileProvider (which already serves `store/`). With no default, Android shows
   its chooser, and the steps say to pick Sealworks and then 항상 ("Always"). When that reserved file comes
   back to Sealworks, the open path recognises it. It doesn't add it to the library or replace what's in the
   editor. The guide shows "이제 PDF가 Sealworks로 열립니다 ✓", and the file is deleted.

### Where it lives afterwards

The guide is a menu entry, "PDF 기본 앱으로 설정…" ("Make default PDF app…"), in the same place as language
and about:
- the phone's home ⋮ (`moreItems`);
- the desktop page menu next to 언어 ("Language").

When UX phase 5 gives home a settings button, it moves there with them (UX overhaul spec §1, §9). The entry
shows "✓ 기본 앱" ("✓ Default app") when the check says so, and is hidden where the card never appears
(browser, portable).

### Native pieces

- **macOS and Windows:** the check, the set (macOS only), and opening the settings link sit behind one bridge
  call family: `desktop.defaultApp.check() → "yes" | "no" | "unknown"`, `.set()` and `.openSettings()`, served
  by `desktop/src/main.js`.
  - macOS needs a native call. It goes in the existing napi addon (`rust/crates/sw-ocr-node`, `objc2` is already
    in the tree) as its own module. That way the DMG and MAS still build, sign and notarize one native file.
  - Windows needs only `reg query` and `shell.openExternal`.
- **Android:** the same three calls on `SealworksSystemPlugin`, wired in `mobile/src/android-desktop.js`.

### Testing without touching the owner's devices

- The page tests stub `desktop.defaultApp` and cover:
  - when the card appears and when it doesn't (first save, cancelled save, already default, unknown, 나중에
    then the fifth save, 다시 묻지 않기, browser);
  - the guide's steps per platform;
  - the re-check.
- On the owner's Mac, only `check()` runs for real. `/Applications/Sealworks.app` stays the default. A real
  `set()` is tried on another macOS user or a VM, or by the owner.
- On the Flip4, the dev build runs `check()` and opens the chooser. The test never taps 항상, so the phone's
  default PDF app doesn't change.

## Left to the builder

- How the "fifth save" count and the 나중에 state are stored.
- The dialog's layout within the app's existing dialog style.
- The exact Windows 11 wording per build.
- Whether `registeredAppUser` needs the Store package's name.
- The Rust module's name.
- Test fixtures.

**Calls made for the owner, open to change:**
- the card appears when the check says "unknown";
- at most two automatic appearances, the second on the fifth save;
- text steps without pictures;
- the desktop entry next to 언어;
- the macOS call in the existing addon;
- the Android "try it with the sample" step, whose sample never lands in the library;
- macOS compares by path, and offers nothing outside `/Applications` or `~/Applications`;
- Windows handles both "just me" and "all users" installs.
