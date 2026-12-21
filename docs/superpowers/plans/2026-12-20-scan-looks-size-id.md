# Scan looks, save size and ID-shaped scans Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Four page looks with brightness and contrast when straightening, a file size choice when saving, and an
신분증 사본 offer after an ID-shaped scan.

**Architecture:** The looks are CSS filter chains. `sw-ocr` applies the same Filter Effects math, and both platforms
that flatten (Electron's node addon and Android's JNI) call it through `sw-ocr-bridge`. File size is a pass over the
finished PDF's JPEG pictures in the page (pdf-lib plus a canvas), run before sealing. The ID offer is a check of the
scanned photos' proportions in `scanToPages`.

**Tech Stack:** Rust (`image`, napi-rs, jni), Electron main/preload, `web/pdf-editor.html` (pdf-lib), Kotlin/Compose,
Playwright page tests (`desktop/test/*.mjs`), cargo tests, Gradle unit tests.

**Spec:** `docs/superpowers/specs/2026-12-20-scan-looks-size-id-design.md`

## Global Constraints

- Work on a branch (`claude/scan-looks-size-id`), never on main. Commit only what each task names. Never commit
  `.claude/launch.json`.
- No network, no ML Kit, no new permissions.
- Every new or changed key in the page's `STR` table goes into `rust/crates/sw-i18n/strings/ko.toml` and `en.toml`
  in the same task (`cargo test --manifest-path rust/Cargo.toml -p sw-i18n` enforces it).
- Korean UI copy uses 해요체 like the scan strings around it. Exact strings are in each task.
- Look codes everywhere: `orig` = 0, `color` = 1, `gray` = 2, `bw` = 3. Sliders are integers −50..=50, step 5.
- Device checks use only `com.falconoon.sealworks.dev`, never the store package. Don't run `mobile/test/android.mjs`
  on the phone.

## Review Focus

- Old prefs (`scanClean: true`, Android saved state `sealworks.scan.clean = true`) must open on 흑백. Tested in
  Tasks 3 and 4.
- An Electron build whose addon lacks `flattenLook` must not offer 컬러 문서 or 회색조, which would silently come out
  as 원본. Tested in Task 3.
- A JPEG that the browser can't decode (CMYK, broken) must be skipped, never fail the save. Tested in Task 5.
- 작게 must never make a picture larger, and a sealed save with 작게 must still verify. Tested in Task 5.
- An ID-shaped scan added into an open document must not offer the kit. Tested in Task 6.

---

### Task 1: The looks in sw-ocr

**Files:**
- Create: `rust/crates/sw-ocr/src/look.rs`
- Modify: `rust/crates/sw-ocr/src/lib.rs` (add `pub mod look;`)
- Test: `rust/crates/sw-ocr/tests/look.rs`

**Interfaces:**
- Produces: `pub enum Look { Orig, Color, Gray, Bw }` with `Look::from_code(u8) -> Option<Look>`, and
  `pub fn apply(img: &mut image::RgbImage, look: Look, bright: i8, contrast: i8)`. `apply` with `Look::Bw` does
  nothing: Bw goes through `pipeline::clean_scan` in the bridge.

- [ ] **Step 1: Write the failing tests**

```rust
use image::{Rgb, RgbImage};
use sw_ocr::look::{apply, Look};
fn one(px: [u8; 3], look: Look, b: i8, c: i8) -> [u8; 3] { let mut i = RgbImage::from_pixel(1, 1, Rgb(px)); apply(&mut i, look, b, c); i.get_pixel(0, 0).0 }
fn near(a: [u8; 3], e: [u8; 3]) { for k in 0..3 { assert!((a[k] as i16 - e[k] as i16).abs() <= 1, "{a:?} vs {e:?}"); } }

#[test] fn orig_at_zero_changes_nothing() { near(one([12, 130, 250], Look::Orig, 0, 0), [12, 130, 250]); }
#[test] fn brightness_multiplies() { near(one([100, 100, 100], Look::Orig, 50, 0), [150, 150, 150]); }
#[test] fn contrast_pivots_on_half() { near(one([64, 191, 128], Look::Orig, 0, 50), [32, 223, 128]); }
#[test] fn gray_uses_filter_effects_luminance() { near(one([255, 0, 0], Look::Gray, 0, 0), [43, 43, 43]); }
#[test] fn color_whitens_paper() { near(one([228, 226, 220], Look::Color, 0, 0), [255, 255, 255]); }
#[test] fn color_keeps_red_ink_red() { let p = one([180, 40, 40], Look::Color, 0, 0); assert!(p[0] > 200 && p[1] < 30 && p[2] < 30, "{p:?}"); }
#[test] fn bw_is_left_to_clean_scan() { near(one([12, 130, 250], Look::Bw, 30, 30), [12, 130, 250]); }
#[test] fn codes_round_trip() { assert_eq!(Look::from_code(1), Some(Look::Color)); assert_eq!(Look::from_code(4), None); }
```

The expected values come from the Filter Effects formulas, rounded. For example, `gray [255,0,0]` is 0.2126 after
grayscale, 0.2232 after brightness 1.05, and (0.2232 − 0.5)·1.2 + 0.5 = 0.1679 after contrast 1.2, so 43. Red ink
under Color comes out near [242, 7, 7]. Check each expected value by hand before Step 2. If one disagrees with the
formula, fix the test value, not the formula.

- [ ] **Step 2: Run them and watch them fail**

Run: `cargo test --manifest-path rust/Cargo.toml -p sw-ocr --test look`
Expected: FAIL to compile, "unresolved import `sw_ocr::look`".

- [ ] **Step 3: Implement `look.rs`**

Work per channel in f32 on 0..=1, clamping to 0..=1 after each function as the Filter Effects spec does. Use
`brightness(k)`: v·k; `contrast(k)`: (v − 0.5)·k + 0.5; `grayscale(1)` and `saturate(s)` with the spec's matrices
(luminance 0.2126, 0.7152, 0.0722). The chains are fixed by the spec:

```text
Orig : brightness(b) contrast(c)
Color: brightness(1.08) contrast(1.35) saturate(1.15) brightness(b) contrast(c)
Gray : grayscale(1) brightness(1.05) contrast(1.2) brightness(b) contrast(c)
b = 1 + bright/100, c = 1 + contrast/100; bright and contrast clamp to -50..=50
```

Build one 256-entry table per channel for the chains with no `saturate` or `grayscale` step (Orig, and the steps after
Gray's grayscale). Color's `saturate` mixes the channels, so do it per pixel.

- [ ] **Step 4: Run the tests and see them pass**

Run: `cargo test --manifest-path rust/Cargo.toml -p sw-ocr --test look`
Expected: 8 passed.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/sw-ocr/src/look.rs rust/crates/sw-ocr/src/lib.rs rust/crates/sw-ocr/tests/look.rs
git commit -m "feat(sw-ocr): page looks as Filter Effects chains (orig, color, gray)"
```

### Task 2: The bridges call the looks

**Files:**
- Modify: `rust/crates/sw-ocr-bridge/src/lib.rs:276-305` (`flatten_bytes`)
- Modify: `rust/crates/sw-ocr-node/src/lib.rs` (new export next to `flatten`)
- Modify: `rust/crates/sw-ocr-jni/src/lib.rs` (new export next to `nativeFlatten`)
- Modify: `mobile/android/app/src/main/java/com/falconoon/sealworks/scan/ScanNative.kt`
- Test: `rust/crates/sw-ocr-bridge/tests/scan.rs`

**Interfaces:**
- Consumes: `sw_ocr::look::{Look, apply}` (Task 1).
- Produces:
  - `pub fn flatten_look_bytes(img: &[u8], quad: &[f32; 8], look: Look, bright: i8, contrast: i8, max_side: u32) -> Result<Vec<u8>, BridgeError>`.
    `flatten_bytes(img, quad, clean, max_side)` stays and calls it with `if clean { Bw } else { Orig }, 0, 0`.
  - Node: `flattenLook(img: Buffer, quad: number[8], look: number, bright: number, contrast: number, maxSide: number): Promise<Buffer>`.
    It rejects a look code outside 0..=3 with "failed: look N is not 0 to 3" and clamps bright and contrast to −50..=50.
  - JNI/Kotlin: `@JvmStatic external fun nativeFlattenLook(img: ByteArray, quad: FloatArray, look: Int, bright: Int, contrast: Int, maxSide: Int): ByteArray`,
    with the same checks and the same panic guard as `nativeFlatten`.

- [ ] **Step 1: Write the failing tests** in `tests/scan.rs`, using its `paper_photo()`, `jpeg()` and `flat8()`:
  - `flatten_look_gray_comes_out_gray`: decode the output, and every pixel has |r − g| ≤ 2 and |g − b| ≤ 2.
  - `flatten_look_orig_equals_flatten_without_clean`: byte-for-byte equal to `flatten_bytes(.., false, ..)`.
  - `flatten_look_bw_equals_flatten_with_clean`: byte-for-byte equal to `flatten_bytes(.., true, ..)`.
  - `flatten_look_brighter_is_brighter`: the mean luma with `Orig, 40, 0` is above the mean with `Orig, 0, 0`.

- [ ] **Step 2: Run them and watch them fail**

Run: `cargo test --manifest-path rust/Cargo.toml -p sw-ocr-bridge --test scan`
Expected: FAIL to compile, "cannot find function `flatten_look_bytes`".

- [ ] **Step 3: Implement `flatten_look_bytes`, then the node and JNI exports**

Apply the look to the flattened RGB before the JPEG encode. Bw keeps today's `clean_scan` and `clear_edges(0.06)`
path. The node export follows `Flatten`'s `AsyncTask` shape. The JNI export copies `nativeFlatten`'s argument checks.
Its test in the JNI crate's own `#[cfg(test)]` block (where `nativeFlatten` is called at line ~175) calls it once with
look 2 and once with look 7 (an error string is thrown, no panic).

- [ ] **Step 4: Run the tests and see them pass**

Run: `cargo test --manifest-path rust/Cargo.toml -p sw-ocr-bridge --test scan && cargo test --manifest-path rust/Cargo.toml -p sw-ocr-jni`
Expected: all pass, with the 4 new ones in the first command.

- [ ] **Step 5: Commit**

```bash
git add rust/crates/sw-ocr-bridge rust/crates/sw-ocr-node rust/crates/sw-ocr-jni mobile/android/app/src/main/java/com/falconoon/sealworks/scan/ScanNative.kt
git commit -m "feat(scan): flatten with a look through the node addon and JNI"
```

### Task 3: The straighten sheet's four looks and sliders (Electron)

**Files:**
- Modify: `desktop/src/main.js:739-746` (`scanAddon`), `:780` (`info`), `:888-892` (`flatten` op)
- Modify: `desktop/src/preload.js:169-175`
- Modify: `web/pdf-editor.html`: `#flat-look` (line ~1560), CSS line ~291, `FLAT` (~7031), `openFlatten` (~7070),
  `flatSetClean` (~7217), `flatConfirm` (~7240, 7253), drawing at ~7165 and ~7206, `window.__pdfeScan.flat` (~7310),
  `STR` near `flat.look` (~2676)
- Modify: `rust/crates/sw-i18n/strings/ko.toml`, `en.toml`
- Test: `desktop/test/workflows-scan-camera.mjs` (corner sheet part)

**Interfaces:**
- Consumes: node `flattenLook` (Task 2).
- Produces:
  - `info.scanLooks: boolean` (true when the addon has `flattenLook`), and preload `desktop.scanLooks`.
  - `desktop.scanFlatten(bytes, quad, { look: "orig"|"color"|"gray"|"bw", bright: number, contrast: number, maxSide })`.
    `clean: true` is still accepted and means `look: "bw"`. Main calls `flattenLook` when the addon has it, otherwise
    `flatten(buf, q, look === "bw", maxSide)`.
  - Page: `FLAT.look`, `FLAT.bright`, `FLAT.contrast`; `lookFilter(look: string, bright: number, contrast: number): string`
    (the CSS chain from the spec; for `bw`, `"grayscale(1) contrast(1.9) brightness(1.08)"` as today);
    `__pdfeScan.flat.setLook(look, bright = 0, contrast = 0)`; `state()` adds `look`, `bright` and `contrast`, and keeps
    `clean` (= `look === "bw"`).
- Strings (ko / en):
  - `flat.doc`: changed to "흑백" / "B&W" (the key stays, its tip `flat.doc.tip` stays).
  - `flat.color`: "컬러 문서" / "Color document"
  - `flat.color.tip`: "종이는 하얗게, 색은 그대로 살려요" / "Whiter paper, colors kept"
  - `flat.gray`: "회색조" / "Grayscale"
  - `flat.gray.tip`: "색을 빼고 글자를 또렷하게 해요" / "No color, sharper text"
  - `flat.bright`: "밝기" / "Brightness"
  - `flat.contrast`: "대비" / "Contrast"

- [ ] **Step 1: Write the failing checks** in the corner-sheet part of `workflows-scan-camera.mjs`. The stub
  `scanFlatten` records its `opts`.
  - "corner sheet: four looks when the addon has them": with `S.desktop.scanLooks = true`, `#flat-look` has 4 buttons
    in the order orig, color, gray, bw.
  - "corner sheet: two looks with an older addon": without `scanLooks`, it has 2 buttons, orig and bw.
  - "corner sheet: the look and sliders reach the flattening": `setLook("gray", 20, -10)`, confirm, and the recorded
    opts are `{ look: "gray", bright: 20, contrast: -10 }`.
  - "corner sheet: the preview filter matches the look": `#flat-img` style `filter` equals
    `lookFilter("gray", 20, -10)`, and its text contains `grayscale(1)` and `brightness(1.2)`.
  - "corner sheet: no sliders for B&W": after `setLook("bw")`, both range inputs in `#flat-adjust` are hidden.
  - "corner sheet: sliders start at 0 each time": open, set bright 30, cancel, open again, and `state().bright === 0`.
  - "corner sheet: an old 문서 choice opens on B&W": with `S.prefs = { ...S.prefs, scanClean: true }` and no
    `scanLook`, opening gives `state().look === "bw"`. After confirming, `S.prefs.scanLook === "bw"`.
  - Electron part (real addon, `paper-photo.jpg`): `scanFlatten(jpg, quad, { look: "gray", maxSide: 2400 })` comes out
    gray (sample 100 pixels, |r − g| ≤ 2).

- [ ] **Step 2: Run them and watch them fail**

Run: `cd desktop && node test/workflows-scan-camera.mjs --mode desktop`
Expected: the new checks FAIL (2 look buttons, opts carry `clean`).

- [ ] **Step 3: Implement main, preload and the sheet**

`#flat-look` buttons carry `data-look`. Sliders go in a new `#flat-adjust` row under it, two
`<input type="range" min="-50" max="50" step="5">` labelled 밝기 and 대비, as `.opt-row` rows with a `.lbl` so the
native frame's slider mirror (`panel.js:107`) picks them up. Drop the `.doc` class toggles and set
`style.filter = lookFilter(...)` on `#flat-img` and the loupe. Prefs: read `scanLook`, falling back to
`scanClean === true ? "bw" : "orig"`. Write only `scanLook`. Strings and both toml files go in the same commit.

- [ ] **Step 4: Run everything that touches it**

Run: `cd desktop && node test/workflows-scan-camera.mjs && cd .. && cargo test --manifest-path rust/Cargo.toml -p sw-i18n`
Expected: all checks pass, sw-i18n passes.

- [ ] **Step 5: Commit**

```bash
git add desktop/src/main.js desktop/src/preload.js web/pdf-editor.html rust/crates/sw-i18n/strings desktop/test/workflows-scan-camera.mjs
git commit -m "feat(scan): four page looks with brightness and contrast in the straighten sheet"
```

### Task 4: Android's camera screen gets the four looks

**Files:**
- Create: `mobile/android/app/src/main/java/com/falconoon/sealworks/scan/ScanLook.kt`
- Modify: `ScanActivity.kt:53-54, 140, 268-279, 329, 340, 388`, `ScanScreen.kt:127, 263-275, 296-306` (and the
  low-window bar), `ScanStrings.kt:14-15`
- Test: `mobile/android/app/src/test/java/com/falconoon/sealworks/scan/ScanLogicTest.kt`

**Interfaces:**
- Consumes: `ScanNative.nativeFlattenLook` (Task 2).
- Produces: `enum class ScanLook(val code: Int) { ORIGINAL(0), COLOR(1), GRAY(2), BW(3) }` with
  `companion fun restore(look: Int?, oldClean: Boolean): ScanLook` (`look` wins when it is 0..3, else `oldClean` → BW,
  else ORIGINAL). `ScanActions.look(look: ScanLook)` replaces `look(clean: Boolean)`, and `ScanModel.look: ScanLook`
  replaces `clean`. The saved state key is `sealworks.scan.look` (Int). The old `sealworks.scan.clean` is read only
  for `restore`.
- Strings: `original` "원본"/"Original", `color` "컬러"/"Color", `gray` "회색조"/"Grayscale", `bw` "흑백"/"B&W".
  The low-window bar labels stay 1–3 Korean syllables so four fit on a Flip cover screen.

- [ ] **Step 1: Write the failing tests** in `ScanLogicTest.kt`:

```kotlin
@Test fun restoresTheNewLook() = assertEquals(ScanLook.GRAY, ScanLook.restore(2, oldClean = true))
@Test fun anOldDocumentChoiceBecomesBw() = assertEquals(ScanLook.BW, ScanLook.restore(null, oldClean = true))
@Test fun nothingSavedIsOriginal() = assertEquals(ScanLook.ORIGINAL, ScanLook.restore(null, oldClean = false))
@Test fun anUnknownCodeFallsBack() = assertEquals(ScanLook.ORIGINAL, ScanLook.restore(9, oldClean = false))
```

- [ ] **Step 2: Run them and watch them fail**

Run: `cd mobile/android && ./gradlew :app:testDebugUnitTest --tests '*ScanLogicTest*'`
Expected: FAIL to compile, "Unresolved reference: ScanLook".

- [ ] **Step 3: Implement**

`ScanLook.kt` first, then the model, the activity (preview and the page both call `nativeFlattenLook` with
`look.code, 0, 0`), `LookToggle` as a 4-segment row with test tags `scan-look-original`, `scan-look-color`,
`scan-look-gray` and `scan-look-document` (the last tag kept for BW, since existing UI tests use it). Update the
low-window bar to match.

- [ ] **Step 4: Run the unit tests, then check on the Flip4**

Run: `cd mobile/android && ./gradlew :app:testDebugUnitTest`
Expected: all pass.
Then install the dev build (`com.falconoon.sealworks.dev`) on the Flip4 and scan one page with each look, on the main
screen and on the cover screen. Expected: 4 segments fit on both, the preview changes with each look, and the page
added to the document matches the preview.

- [ ] **Step 5: Commit**

```bash
git add mobile/android/app/src/main/java/com/falconoon/sealworks/scan mobile/android/app/src/test/java/com/falconoon/sealworks/scan/ScanLogicTest.kt
git commit -m "feat(android-scan): four page looks on the camera screen"
```

### Task 5: File size when saving

**Files:**
- Modify: `web/pdf-editor.html`: save sheet's `.save-more-body` (line ~1511), `syncSaveExtras` and the
  `#save-more-on` summary, the submit handler (~5276), `performSave` (~5290), `STR`, `window.__pdfeSend` (~12865)
- Modify: `rust/crates/sw-i18n/strings/ko.toml`, `en.toml`
- Test: `desktop/test/workflows-before-send.mjs`, `desktop/test/workflows-seal.mjs`,
  `desktop/test/workflows-native-frame.mjs`

**Interfaces:**
- Produces:
  - `async function shrinkPdfImages(bytes: Uint8Array, level: "medium"|"small"): Promise<{ bytes: Uint8Array, before: number, after: number, n: number }>`,
    where `n` is the number of pictures replaced. It is exposed as `window.__pdfeSend.shrinkPdfImages`.
  - `SAVE_SIZES = { medium: { side: 1600, q: 0.8 }, small: { side: 1000, q: 0.65 } }`.
  - `performSave(fileName, dir, openAfter, { ..., size = "orig" })`. Order: `buildPdf`, then `shrinkPdfImages` when
    size isn't `orig`, then `sealBytes`, then write.
  - `S.prefs.saveSize`: `"orig" | "medium" | "small"`, default `"orig"`.
- Which pictures: an indirect `PDFRawStream` whose dict has `/Subtype /Image`, `/Filter /DCTDecode` (a name or a
  one-item array), `/BitsPerComponent 8`, `/ColorSpace /DeviceRGB` or `/DeviceGray`, and no `/SMask`, `/Mask`,
  `/Decode` or `/ImageMask`. Decode with `createImageBitmap(new Blob([contents], { type: "image/jpeg" }))` in a
  try/catch (on failure, skip it). Scale so the long side is at most `side` (never up), encode with
  `canvas.toBlob("image/jpeg", q)`, and keep the result only if it is smaller. When keeping it, set the contents,
  `/Width`, `/Height`, `/Length` and `/ColorSpace /DeviceRGB`. Save with `useObjectStreams: true`.
- Strings (ko / en):
  - `save.size`: "파일 크기" / "File size"
  - `save.size.orig`: "원래대로" / "As is"
  - `save.size.medium`: "보통" / "Medium"
  - `save.size.small`: "작게" / "Small"
  - `save.size.hint`: "사진이 든 쪽을 다시 압축해 파일을 줄여요. 올릴 수 있는 크기가 정해진 곳에 낼 때 쓰세요." /
    "Recompresses the photos on the pages so the file is smaller. Use it when the place you send to has a size limit."
  - `save.shrunk`: "파일을 {before}에서 {after}로 줄였어요." / "Made the file smaller: {before} → {after}."
  - `save.shrunk.none`: "줄일 사진이 없어 원래 크기로 저장했어요." / "Nothing to shrink, so it was saved as is."

- [ ] **Step 1: Write the failing checks.** Build fixtures in the test with pdf-lib. `big` is a one-page PDF with a
  3000 × 2000 JPEG at quality 0.95 (make it with a page canvas in Playwright). `png` is a one-page PDF with only a
  PNG picture. `tiny` has an 800 × 600 JPEG at quality 0.5.
  In `workflows-before-send.mjs`:
  - "size: medium caps the long side at 1600": `shrinkPdfImages(big, "medium")`, reload with pdf-lib, and the image
    has Width 1600 and Height 1067 (±1), `n === 1`, `after < before`.
  - "size: small caps it at 1000": the same with 1000 × 667.
  - "size: pictures that aren't JPEG are left alone": `png` → `n === 0` and `after <= before`.
  - "size: a picture never grows": `tiny` with "medium" → `n === 0` (or the image bytes are no longer than before).
  - "size: an undecodable JPEG is skipped": `big` with its image stream's first bytes changed to `FF D8 00 00` →
    resolves with `n === 0` and doesn't throw.
  - "size: the sheet remembers the choice and the summary says it": choose 작게 in `#save-size`, save, open the sheet
    again, and 작게 is pressed; `#save-more-on` contains "작게".
  - "size: saving small writes the smaller file and says so": open a document made from `big`, save with 작게, and
    `window.__pdfeLastExport.length` is below the unshrunk build's length. A toast matches `/줄였어요/`.
  In `workflows-seal.mjs`: "seal: saving with 작게 still verifies". Save sealed with 작게, run the same verify path
  that file's other checks use, and the result is intact.
  In `workflows-native-frame.mjs`: "native frame: the save sheet mirrors 파일 크기" as a `seg` with 3 items.

- [ ] **Step 2: Run them and watch them fail**

Run: `cd desktop && node test/workflows-before-send.mjs`
Expected: the new checks FAIL with "shrinkPdfImages is not a function".

- [ ] **Step 3: Implement** the function, the `#save-size` `.seg` in `.save-more-body` (after the page range, before
  the text-free toggle), its pref, the summary text, `performSave`'s `size`, and the toast through the page's existing
  byte formatter if there is one (otherwise MB with one decimal, KB under 1 MB). Strings and toml go in the same
  commit.

- [ ] **Step 4: Run everything that touches it**

Run: `cd desktop && node test/workflows-before-send.mjs && node test/workflows-seal.mjs && node test/workflows-native-frame.mjs && npm test && cd .. && cargo test --manifest-path rust/Cargo.toml -p sw-i18n`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add web/pdf-editor.html rust/crates/sw-i18n/strings desktop/test/workflows-before-send.mjs desktop/test/workflows-seal.mjs desktop/test/workflows-native-frame.mjs
git commit -m "feat(save): a file size choice that recompresses JPEG pictures before sealing"
```

### Task 6: An ID-shaped scan offers 신분증 사본 만들기

**Files:**
- Modify: `web/pdf-editor.html`: `scanToPages` (~6959-6985), `STR` near `scan.made`
- Modify: `rust/crates/sw-i18n/strings/ko.toml`, `en.toml`
- Test: `desktop/test/workflows-scan-camera.mjs` (camera part, both modes)

**Interfaces:**
- Consumes: `openKit({ kind: "id" })` (line ~12504), `SUGGEST.asked` and `docKey()` (S5).
- Produces: `idShaped(imgs: { w: number, h: number }[]): boolean`, true when the list isn't empty and every
  `max(w,h)/min(w,h)` is in [1.50, 1.68]. It is exposed as `window.__pdfeScan.idShaped`.
- Behavior: only on the path that makes a document of its own (`scan.made` or `scan.madeInstead`). When
  `idShaped(imgs)`, call `SUGGEST.asked.add(docKey())` right after `openPdfBytes` succeeds, and add
  `actions: [{ label: t("scan.idKit"), fn: () => openKit({ kind: "id" }) }]` to that toast.
- String: `scan.idKit`: "신분증 사본 만들기" / "Make an ID copy".

- [ ] **Step 1: Write the failing checks**
  - "id shape: the ratios": `idShaped([{w:856,h:540}])` is true, `[{w:540,h:856}]` true, `[{w:1240,h:1754}]` false
    (A4), `[{w:900,h:500}]` false (business card), `[{w:856,h:540},{w:1240,h:1754}]` false, `[]` false.
  - "id shape: a new ID-shaped scan offers the copy kit": `scanPages` stub returns one 856 × 540 JPEG from the Library
    home. The toast has a "신분증 사본 만들기" button. Pressing it opens `#dlg-kit` with `KIT.step === "to"` and
    `KIT.kind === "id"`.
  - "id shape: S5 stays quiet for it": the OCR stub's text for that page includes "900101-1234567". After 1.5 s there
    is no toast matching `/찾았어요/`.
  - "id shape: an A4 scan doesn't offer it": a 1240 × 1754 scan from home, and no such button.
  - "id shape: a scan added into an open document doesn't offer it": with a document open in the editor, an
    856 × 540 scan → the `scan.added` toast has no such button.

- [ ] **Step 2: Run them and watch them fail**

Run: `cd desktop && node test/workflows-scan-camera.mjs`
Expected: the new checks FAIL ("idShaped is not a function", no button).

- [ ] **Step 3: Implement** `idShaped` and the toast action in `scanToPages`, plus the string and toml.

- [ ] **Step 4: Run everything that touches it**

Run: `cd desktop && node test/workflows-scan-camera.mjs && node test/workflows-before-send.mjs && cd .. && cargo test --manifest-path rust/Cargo.toml -p sw-i18n`
Expected: all pass (`workflows-before-send.mjs` covers S5, which must still fire for ordinary documents).

- [ ] **Step 5: Commit**

```bash
git add web/pdf-editor.html rust/crates/sw-i18n/strings desktop/test/workflows-scan-camera.mjs
git commit -m "feat(scan): an ID-shaped scan offers to make an ID copy for one use"
```
