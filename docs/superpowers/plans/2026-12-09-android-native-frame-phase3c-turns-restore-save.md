# Android native frame, phase 3c (turning and folding, process death and restore, the hung save) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In debug builds, turning the phone or unfolding to a wider window keeps whatever is open. A second save panel
can no longer leave 완료 dimmed for good. After Android drops the app in the background (the activity alone, or the
whole process), the app comes back at the open document, with no file opened twice and no empty file left behind.

**Architecture:** Turning and unfolding are mostly checks: `configChanges` already keeps the activity, and the frame is
fixed only where the checks find a fault. The hung save and process death are mostly `SealworksFilesPlugin` (which
release builds share). The plugin answers a second panel request as cancelled. It handles an intent only once per
task, even after a recreate. It settles a panel result that comes back to a new process. Restore is frame-only:
`MainActivity` keeps the open document's id and mode in its saved state, and `Frame` asks the page to reopen it with a
new `__shellOpen` in `core.js`.

**Tech Stack:** Kotlin, Jetpack Compose with Material 3, Capacitor 8.6.2 (its saved plugin call and
`CALLBACK_ID_DANGLING`), JUnit 4, Playwright (the contract test), `adb`/uiautomator/CDP (the emulator and phone tests).

**Spec:** `docs/superpowers/specs/2026-12-07-android-native-frame-design.md` (the phase 3 row; Design 6 window sizes
and `configChanges`; Decision 4: phones in portrait and landscape, foldables open, not the cover screen). Phase 3
sub-plans:
- 3a (PR #6): change events and motion.
- 3b (PR #12): the keyboard, TalkBack, large fonts.
- 3c, this plan: rotation and folding on the Flip4, process death and restore, and the save that hung in the spike.

**The hung save.** Spike README item 12: once, on the first save, 완료 stayed dimmed and the next save never started. It
never happened again. The spike saved through a dev server that the app no longer has, but the symptom fits one
mechanism the app still has. `performSave` dims 완료 until `dialog.save` settles. Capacitor keeps one
`lastPluginCallId` per plugin, and `startActivityForResult` overwrites it. So a second panel launched before the first
returns leaves the first call unanswered forever (`Plugin.java`: `triggerActivityCallback`, `startActivityForResult`).
Task 2 tests that mechanism directly and repeats the save path for anything else.

## Global Constraints

- Branch `claude/android-native-frame-phase3c`, cut from `claude/android-native-frame-phase3b` (PR #12). The PR stacks
  on PR #12.
- `BuildConfig.NATIVE_FRAME` stays as phase 1 set it: on in debug unless `-PsealworksFrame=false`, always off in
  release.
- `SealworksFilesPlugin` and `MainActivity`'s intent handling ship in release too (Tasks 2 and 3). Their changes must
  keep the frame-off run green (48/48 or more), since that run is today's app. Restore (Task 4) only acts when
  `frame != null`.
- `web/pdf-editor.html`, `web/native-frame/overlays.js` and `web/native-frame/panel.js` don't change. `core.js` only
  gains the state field `doc` and the function `window.__shellOpen`. Every existing post keeps its name and shape, since
  the macOS frame reads them too. The contract test (`cd desktop && npm run test:native-frame`) stays green in all three
  layouts.
- 3a's motion rules and 3b's keyboard and TalkBack behavior still hold. The 3b checks stay green.
- No new dependencies.
- Tests drive only `com.falconoon.sealworks.dev`. `android.mjs` runs only on `emulator-5584`. Instrumentation, if a
  task needs it, runs through `adb -s emulator-5584 install` and `am instrument`, never `connectedAndroidTest`.
- Emulator settings a test changes go back as they were, in a `finally`: `accelerometer_rotation`, `user_rotation`,
  `always_finish_activities`, `font_scale`, `animator_duration_scale` (deleted when they were unset), and `wm size`
  (`wm size reset`).
- On the phone (Flip4, `R3CT80TPMNV`), only `node test/frame-insets.mjs --serial R3CT80TPMNV --install` runs. It
  restores `accelerometer_rotation=0` and `user_rotation=0`. Nothing on the phone uses `wm`, `settings put global`,
  `kill`, `am kill` or `force-stop` beyond what the script already does. Folding the phone is a manual check by the
  owner (Task 1).
- Builds use `JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home"` and `./gradlew --no-watch-fs`.
  After `npm run sync`, `git checkout -- android/capacitor.settings.gradle` (from `mobile/`).
- Not in 3c: the signature pad and page sorter (2d), 3a's and 3b's deferred minors, restoring scroll, zoom or the
  selection (only the document and its mode come back), and the cover screen.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. **The restored document is gone.** It was deleted, or the Library failed to load, after the process died. Expect the
   Library, with no error and no empty editor. (Task 4: `__shellOpen` with an unknown id, contract and unit.)
2. **A file is sent to the app after the process died with a document open.** Expect the sent file to open, not the old
   document. (Task 4: `restoreIsDroppedWhenTheEditorOpensFirst`.)
3. **A double press, then Back in the one panel that opened.** Expect both calls to settle and 완료 to be bright again.
   (Task 2: the panel check ends with Back as well as with Save.)
4. **Turning right as 저장 opens,** before its sheet has settled. Expect it to settle open, at a snap, with nothing
   reloaded. (Task 1: the 저장 turn check, run once with no wait.)
5. **The activity goes while a dialog is open.** Expect the document back without the dialog, and the frame without a
   leftover native sheet. (Task 4: the restore check kills with 저장 open.)

---

### Task 1: Turning and unfolding keep what is open

**Files:**
- Modify: `mobile/test/android.mjs` (`withSetting`, `turnTo`, `checkTurns`)
- Modify: `mobile/test/frame-insets.mjs` (two turn checks on the phone)
- Modify: `mobile/README.md` (the 3c checks; the owner's fold check on the Flip4)
- Modify: frame Kotlin under `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/`, only as the checks find

**Interfaces:**
- Consumes: 3b's `typeNative`, `frameControls()`, `tapWhere`, `withFontScale`.
- Produces, in `android.mjs`:
  - `withSetting(ns, key, value, fn)`: reads `settings get <ns> <key>`, puts `value`, runs `fn`, and in a `finally`
    puts the old value back (`settings delete` when it was `null`). `withFontScale` becomes a call to it.
  - `turnTo(rot)`: `user_rotation` to `rot` (0 or 1) under `accelerometer_rotation=0`. It waits until `dumpsys window`
    reports the new rotation and the frame's top bar node is back, up to 4s.

- [ ] **Step 1: Write the failing checks** in `checkTurns(c)`, run after `checkLargeFonts`, inside
  `withSetting("system", "accelerometer_rotation", "0", …)` and a restore of `user_rotation`. Each check sets
  `window.__keep = 1` first, turns to landscape and back, and also asserts `window.__keep === 1` after each turn (no
  reload). Keep the existing landscape checks as they are.
  - `frame: turning keeps an expanded sheet expanded`. Select an item and expand its sheet with the handle. After each
    turn, `#ed-side` is `.open` and the native sheet's height is at least its resting height for that window.
  - `frame: turning keeps 저장 open with what was typed`. Open 저장 and type `turn` into the name with `typeNative`.
    After each turn, the dialog is open, `#save-name` holds `turn`, and the native field shows `turn`. Run it a second
    time turning within 100ms of opening (Review Focus 4).
  - `frame: turning with the keyboard up keeps what was typed`. Type `7` into page jump (number keyboard, 3b). After
    the turn the page's field holds the typed value. The keyboard may stay or go.
  - `frame: turning with a page menu open leaves the frame and the page agreeing`. Open an item's menu
    (`__pdfe.openItemMenu`). After the turn, a native menu shows if and only if the page has a `.menu`.
  - `frame: a wider window (unfolded) brings the rail and keeps the document`. Run
    `wm size 1768x2208` (about 670dp wide on the Pixel 7, over the 600dp rail line), then `wm size reset` in a
    `finally`. Wide: the rail shows, the mode bar is gone, and `S.view === "editor"` with the same `S.rec`. Back to
    normal: the mode bar shows again.
- [ ] **Step 2: Run them.** Sync and build, then
  `cd mobile && node test/android.mjs --serial emulator-5584 > <scratchpad>/t1-red.log 2>&1`.
  Expected: every new check runs to a result. Any that fail are the work of Step 3. If all pass on the first run, ledger
  it: the checks are the deliverable, and `configChanges` already did the work.
- [ ] **Step 3: Fix what failed,** under superpowers:systematic-debugging, in the frame's Kotlin. The rule: state the
  frame holds itself (sheet snap, a typed value not yet sent, an open native menu) is kept or re-clamped to the new
  window. It is never reset to its default by a configuration change.
- [ ] **Step 4: The phone.** Add two checks to `frame-insets.mjs`, inside its existing rotation restore:
  - `phone: turning keeps an expanded sheet expanded`;
  - `phone: turning keeps 저장 open with what was typed`, typing with the script's own `input text`.

  Both use the same rules as Step 1, with `__keep`. Run
  `node test/frame-insets.mjs --serial R3CT80TPMNV --install`. Expected: all green, and the phone back to
  `accelerometer_rotation=0`, `user_rotation=0`.
- [ ] **Step 5: README.** Add the 3c checks to the frame paragraph's list. Add the owner's fold check on the Flip4:
  1. With a document open and its sheet up, close the phone.
  2. Open it again and unlock.
  3. Expect the same document, sheet and bars, with nothing reloaded.

  The PR body asks the owner to run it, since adb can't fold a phone and the lock screen needs the owner.
- [ ] **Step 6: Run everything.** That's unit, contract and `android.mjs` twice. Expected: all green, and the emulator's
  rotation settings and `wm size` back as they were.
- [ ] **Step 7: Commit** `test(android): turning and unfolding keep what is open in the frame (debug only)`. Use `fix`
  in place of `test` if Step 3 changed Kotlin.

### Task 2: A second save panel can't leave 완료 dimmed

**Files:**
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/plugins/SealworksFilesPlugin.kt` (`launch`, the
  three `@ActivityCallback`s, `handleOnResume`)
- Modify: `mobile/test/android.mjs` (the real-panel section; a save loop in `checkFrame`)

**Interfaces:**
- Consumes: nothing new.
- Produces: `SealworksFilesPlugin.panelOpen: Boolean` (private). It is set in `launch`, and cleared in `onPicked`,
  `onCreated`, `onAccess` and `handleOnResume`. A result is delivered before `onResume`, so clearing there can't drop
  one.

- [ ] **Step 1: Write the failing checks.**
  - `files: a second panel while one is open answers as cancelled`. Put it in the real-panel section, with the test
    hook off. Start two `d.dialog.save({ name })` calls in one turn. The second settles to `null` within 2s, while the
    first panel is still up. Tap Save in DocumentsUI: the first settles to the created path, and the app is in front,
    with no second panel. Run it again ending with Back in the panel: the first settles to `null` (Review Focus 3).
  - `frame: ten saves in a row, the first right after a cold start`. Use the test hook. Run `am force-stop` and start,
    open a document and place a signature. Then ten times: press the frame's 완료, then the native 저장, and wait. The
    dialog is closed, `#btn-done` is enabled, the native 완료 is enabled (`frameControls()`), and
    `S.rec.export.path` is set. Allow at most 10s each. The info lists the slow or stuck runs.
  - `frame: a double press of 저장 settles`. In the same loop's eleventh run, send two taps on the native 저장 in one
    shell command. Within 10s the dialog is closed, both 완료 buttons are enabled, and no error toast shows.
- [ ] **Step 2: Run them.** Expected: the panel check FAILS. The second call does not settle, and a second
  DocumentsUI panel opens. If the save loop or the double press fails too, keep that output for Step 3.
- [ ] **Step 3: Implement the guard.** When `panelOpen` is set, `launch` answers the new call as cancelled, in the shape
  its callback uses for a cancel:
  - `pick`: `{ docs: [] }`;
  - `create`: `{}`;
  - `access`: whatever `onAccess` resolves on `RESULT_CANCELED`.

  It does this without starting an activity. If the save loop or double press failed for a cause the guard doesn't
  cover, find it under superpowers:systematic-debugging and fix it in the plugin or the frame. Not in the page.
- [ ] **Step 4: Run everything.** That's unit, contract, `android.mjs` twice, and the frame-off run
  (`-PsealworksFrame=false`), since the plugin ships in release. Expected: all green. If nothing but the panel check
  ever failed, ledger it as a ruling: the guard closes the one mechanism found, and the spike's dev-server path no
  longer exists.
- [ ] **Step 5: Commit**
  `fix(android): a second file panel while one is open answers as cancelled, so a save can't hang`.

### Task 3: After a recreate, nothing opens twice and no empty file is left

**Files:**
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/MainActivity.kt` (mark the intent handled when
  `savedInstanceState != null`)
- Modify: `SealworksFilesPlugin.kt` (`HANDLED` becomes `internal const`; `onPicked` and `onCreated` for a dangling call)
- Modify: `mobile/test/android.mjs` (`killInBackground`, `relaunch`, three checks)

**Interfaces:**
- Consumes: Task 1's `withSetting`. A new process starts with Task 2's `panelOpen` cleared.
- Produces, in `android.mjs`:
  - `killInBackground()`: presses HOME and waits 1.5s, so `onSaveInstanceState` has run. Then it runs
    `run-as com.falconoon.sealworks.dev kill -9 <pid>` and waits until `pidof` is empty. This is the low-memory kill.
  - `relaunch()`: `am start -W -n <pkg>/com.falconoon.sealworks.MainActivity`, which brings the task back recreated,
    then re-attaches CDP with `attach()`. It returns the new client.

- [ ] **Step 1: Write the failing checks.**
  - `files: a sent PDF opens once, after the activity was dropped`. Send a PDF with the existing `VIEW` intent flow and
    count `S.docs`. Under `withSetting("global", "always_finish_activities", "1")`, press HOME and wait 1.5s, then
    `relaunch()`. `S.docs` has the same count. If a document is open, it is the same record: Task 4 brings it back, and
    before Task 4 the page is at the Library.
  - `files: a sent PDF opens once, after the process died`. Do the same with `killInBackground()` in place of the
    setting.
  - `files: a save panel answered after the process died leaves no empty file`. Use the test hook off. Start
    `d.dialog.save({ name: realName2 })`, then `killInBackground()` while DocumentsUI is up (the app is in the
    background), and tap Save. After the app comes back, `adb shell find /sdcard -name <realName2>` finds nothing.
  - `files: a PDF picked after the process died opens`. At the Library with the test hook off, press the frame's 열기.
    Run `killInBackground()`, then tap the file the real-panel section created. After the app comes back,
    `S.view === "editor"` and `S.rec.name` is that file's name.
- [ ] **Step 2: Run them.** Expected: FAIL. The sent PDF opens again (the in-process `HANDLED` extra doesn't reach the
  recreated activity's intent), an empty file is left, and the picked PDF doesn't open.
- [ ] **Step 3: Implement.**
  - `MainActivity.onCreate`: before `super.onCreate`, when `savedInstanceState != null`, call
    `intent.putExtra(SealworksFilesPlugin.HANDLED, true)`. A recreated activity already handled its intent, and a new
    one arrives through `onNewIntent`.
  - `onCreated` with `call.callbackId == PluginCall.CALLBACK_ID_DANGLING` and `RESULT_OK`: nobody will write to the new
    document, so delete it with `DocumentsContract.deleteDocument`, ignoring a failure, and resolve `{}`.
  - `onPicked` with a dangling call and `RESULT_OK`, for kind `pdf` only: adopt the documents, and for each one,
    `notifyListeners("openFile", docJson(e), true)`, as an incoming intent does. Other kinds (images, folders, `.p12`)
    belong to page state that is gone, so drop them.
- [ ] **Step 4: Run everything.** That's unit, contract, `android.mjs` twice, and the frame-off run. Expected: all
  green, and `always_finish_activities` back as it was.
- [ ] **Step 5: Commit**
  `fix(android): after a recreate a sent file opens once, and a panel answered late leaves no empty file`.

### Task 4: The open document comes back

**Files:**
- Modify: `web/native-frame/core.js` (the `doc` field; `window.__shellOpen`)
- Modify: `desktop/test/workflows-native-frame.mjs` (three contract checks)
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/frame/FrameState.kt` (parse `doc`), `Frame.kt`
  (`restoreOnHome`), `MainActivity.kt` (`onSaveInstanceState`, and passing the saved values to the frame)
- Test: `mobile/android/app/src/test/java/com/falconoon/sealworks/frame/FrameTest.kt`, `mobile/test/android.mjs`,
  `mobile/README.md`

**Interfaces:**
- Consumes: Task 3's `killInBackground()`, `relaunch()`; Task 1's `withSetting`.
- Produces:
  - `core.js` state field `doc: S.rec?.id || null`.
  - `window.__shellOpen(id, mode) -> Promise<boolean>`. It waits up to 5s for `S.docs` to hold `id`, then
    `await P.openRecord(rec)`. If `P.MODES.includes(mode)` it also calls `P.setMode(mode)`. It returns `true` once
    opened. With no such record it returns `false` and changes nothing.
  - `FrameState.doc: String?` (default `null`).
  - `Frame.restoreOnHome(doc: String, mode: String)`. It remembers one pending restore. On the next `state` it does one
    of two things:
    - `view == "home"`: it runs
      `window.__shellOpen && window.__shellOpen(<quoted doc>, <quoted mode>); void 0`, logs `restore <doc>`, and clears
      the pending restore.
    - `view == "editor"` (something else opened first): it just clears it.
  - `MainActivity` saved-state keys `sealworks.frame.doc` and `sealworks.frame.mode`. They are written only when
    `frame?.state?.view == "editor"` and `doc != null`.

- [ ] **Step 1: Write the failing tests.**
  - Contract (`workflows-native-frame.mjs`), in each layout:
    - `state.doc is the open record's id, and null in the Library`. Use a document kept in the Library: `openPdfBytes` on
      a fixture PDF, not the example, which isn't kept. If `openPdfBytes` keeps no record, use the page's own Library
      flow and ledger a ruling.
    - `__shellOpen opens a Library record in the given mode`. From the Library, `__shellOpen(id, "pages")` resolves to
      `true`, and the view is `editor`, the mode `pages`, and `S.rec.id` is `id`.
    - `__shellOpen with an unknown id leaves the Library as it is`. It resolves to `false`, and the view stays `home`
      (Review Focus 1).
  - Unit (`FrameTest.kt`):
    - `stateParsesDoc`: `"doc":"r1"` gives `"r1"`, and no `doc` gives `null`.
    - `restoreOpensTheDocumentOnTheFirstLibraryState`: after `restoreOnHome("r1", "pages")`, a home state makes `run`
      receive a script containing `__shellOpen("r1","pages")`.
    - `restoreRunsOnce`: a second home state runs nothing more.
    - `restoreIsDroppedWhenTheEditorOpensFirst`: an editor state first, then a home state, runs no `__shellOpen`
      (Review Focus 2).
  - Emulator (`android.mjs`):
    - `frame: after the process died, the open document comes back in its mode`. Open a kept document in `cover` (one sent with the `VIEW` intent
      flow, which the Library keeps; the example isn't kept) and place a signature. Open 저장, then `killInBackground()` and `relaunch()`. Within 8s, `S.view === "editor"`, the
      same `S.rec.id`, the mode is `cover`, `S.overlays` has the same count, and no dialog is open. The native mode bar
      shows `cover` selected and no native dialog sheet is up (Review Focus 5).
    - `frame: after the activity was dropped, the open document comes back`. Do the same under
      `always_finish_activities=1`, with no dialog open.
- [ ] **Step 2: Run them.** Expected: FAIL. `doc` and `__shellOpen` are missing, `restoreOnHome` doesn't exist, and on
  the emulator the app comes back at the Library.
- [ ] **Step 3: Implement** the interfaces above. `MainActivity.onCreate` reads the two keys from `savedInstanceState`
  after `hostFrame()` and calls `frame?.restoreOnHome(doc, mode)`. Quote with `JSONObject.quote`.
- [ ] **Step 4: Run everything.** That's unit, contract, `android.mjs` twice, the frame-off run, and
  `node test/frame-insets.mjs --serial R3CT80TPMNV --install` on the Flip4. Expected: all green, and every emulator
  and phone setting back as it was.
- [ ] **Step 5: README.** Add the restore and process-death checks, how they kill (`run-as … kill -9` on the emulator
  only), and that only the document and its mode come back.
- [ ] **Step 6: Commit**
  `feat(android): the open document comes back after Android drops the app (debug only)`.
