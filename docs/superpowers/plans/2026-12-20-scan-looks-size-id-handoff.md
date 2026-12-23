# Handoff: scan looks, save size and ID-shaped scans

Work moved from the MacBook Pro to falconstudio on 2026-12-23. Branch `claude/scan-looks-size-id` (from main
`0a2086e`). Plan: `2026-12-20-scan-looks-size-id.md`. Spec: `../specs/2026-12-20-scan-looks-size-id-design.md`.
Execution was subagent-driven (one implementer and one reviewer per task).

## Where it stands

| Task | State | Commits |
|---|---|---|
| 1. Looks in sw-ocr | done, review clean | `47e217d` |
| 2. Node and JNI bridges | done, review clean | `66b3374` |
| 3. Electron straighten sheet | done, review clean after one fix round | `c67037c`, `bcaf6aa` |
| 4. Android camera screen | done, review clean; **Flip4 check not done** | `65c1c0a` |
| 5. File size when saving | done, review approved | `1eef837` (see below) |
| 6. ID-shaped scan offers 신분증 사본 | **not started** | |
| Whole-branch review | **not started** | |

Task 5's changes were committed by the "falconstudio 이전" WIP commit `1eef837` rather than a commit of its own. The
intended message was "feat(save): a file size choice that recompresses JPEG pictures before sealing". The branch is
pushed, so the commit was not rewritten.

## First things on falconstudio

1. `1eef837` also tracks `rust/crates/sw-ocr/models`, a symlink to the old Mac's absolute path. Untrack it in a new
   commit: `git rm --cached rust/crates/sw-ocr/models` (keep the real models directory where it is ignored).
2. Run Task 6 from the plan.
3. Run the whole-branch review. Re-grade these deferred Task 5 findings there; the first two are likely worth fixing:
   - `shrinkPdfImages` keeps an old `/DecodeParms` (e.g. `<< /ColorTransform 0 >>` from Adobe or scanner JPEGs) after
     re-encoding, so viewers can show wrong colors. Delete it when keeping the new bytes.
   - An error from `doc.save()` inside `shrinkPdfImages` fails the whole save. Fall back to the unshrunk bytes and
     the `save.shrunk.none` toast.
   - No guard for EXIF orientation on old WebViews (compare the bitmap size with `/Width` and `/Height`).
   - The toast's "after" size is measured before sealing; two toasts stack; "File size Small" reads better as
     "File size: Small".
   - No fixtures for a DeviceGray JPEG, an SMask image or an ICCBased JPEG.
4. Flip4 check for Task 4: build the JNI library first (`cd mobile && sh scripts/build-ocr.sh`; the `.so` isn't
   tracked and the old one lacks `nativeFlattenLook`), install the dev build (`com.falconoon.sealworks.dev` only), and
   scan one page with each look on the main and cover screens. Four segments must fit on the cover screen.

## Rulings made

- Task 3: the sliders are a `.row` with `.lbl`, a range input and `.val`, not the plan's `.opt-row`. `panel.js` turns a
  `.row` holding a range into a native slider and drops ranges under `.opt-row`.
- Task 4: the Flip4 check was left to the controller, after the task review.

## Other deferred minor findings

- Task 1: no tests of the user stage under Color/Gray, of the ±50 clamp, or of gray's G/B weights; Bw builds an unused
  table.
- Task 2: node `flattenLook` takes i32, so finite JS values past int32 wrap instead of clamping; no Color bridge test.
- Task 3: an older addon overwrites a saved color/gray `scanLook` with orig; main.js quietly returns orig for
  color/gray without `flattenLook` (the page prevents this); the Electron gray check is skipped if the fixture is
  missing; `scanAddon()` is called twice in `info`.
- Task 4: stale "원본 / 문서" comments in `ScanScreen.kt` (~122, ~254) and `SealworksScanPlugin.kt:26`; the Bundle
  null-mapping in `ScanActivity.kt` (~340) has no unit test.

## Setting up a worktree

- `desktop/node_modules` and `mobile/node_modules`: symlink or install; `mobile/android/local.properties` with the SDK
  path; `mobile/android/capacitor-cordova-android-plugins` (gitignored) copied from a checkout that has it.
- Gradle needs `JAVA_HOME` set to Android Studio's bundled JBR (plain JDK 17 fails with "invalid source release: 21").
- The desktop addon: `cd desktop && node scripts/build-ocr.mjs`. The Electron test parts need `npm run build:page`.
- `npm test` in desktop also runs `test/smoke.mjs`, which needs an unpacked build in `desktop/dist`.

## Resuming with subagent-driven-development

The ledger lives in a gitignored folder and didn't travel. Recreate
`.superpowers/sdd/2026-12-20-scan-looks-size-id/progress.md` with its first line naming the plan path, then one line
per finished task (`Task N: complete (commits …, review clean)` for Tasks 1–5), so the next run starts at Task 6.
