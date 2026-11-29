# Native OCR for Find and Cover — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Find and cover (and the copy for one use) reads scanned pages with sw-ocr through native bridges in the Electron and Android apps, and finds the same number shapes there as on pages with a text layer.

**Architecture:** sw-ocr gets the bench's candidate finder and a splice step, so the reads it re-checks replace what the free read saw. A new crate `sw-ocr-bridge` turns a PNG into `{ text, boxes }` JSON through `Pipeline::run_photo`. Two thin cdylibs wrap it: napi-rs for Electron's main process and JNI for a new Capacitor plugin. Both reach the page as `desktop.ocrPage(png, words)`. The page renders pages without a text layer, sends them, and feeds the returned text to the unchanged `findInText`.

**Tech Stack:** Rust (sw-ocr, tract, Apple Vision, napi-rs, jni), Electron 45 + electron-builder, Capacitor/Kotlin, pdf.js 3.11, Playwright tests.

**Spec:** `docs/superpowers/specs/2026-11-30-native-ocr-find-design.md`

## Global Constraints

- Engines: Mac uses Apple Vision (sw-ocr feature `vision`). Windows and Android use PaddleOCR (feature `paddle`, models checked against `PINNED` in `sw-ocr/src/paddle/models.rs`). There are no models in the Mac bundle.
- Fully offline. No network call is added anywhere, and the page CSP is unchanged.
- Bridge errors have exactly three codes: `unavailable`, `models`, `failed`. All three show the page as unread ("읽지 못한 쪽"), never as clean.
- Render for OCR at scale `300/72` and shrink so the long side is ≤ 4096 px (`MAX_PHOTO_SIDE`). Send it as PNG.
- Cover-box padding for OCR matches is `max(2pt, 0.25 × height)`. Text-layer `textBoxes` stays unchanged.
- OCR text lives in memory for the session only. Nothing is written to disk.
- Who starts OCR: only the find dialog and the copy for one use (`ocr: "run"`). Pre-send, the draft-word pass and the after-save check (`findInBytes`) use cached results only.
- Copy fixed by the spec: `find.ocrRead` = "{list}쪽은 스캔이라 글자를 읽어서 찾았습니다. 잘못 읽었을 수 있으니 눈으로 한 번 확인하세요." Every new key goes into both the `pdf-editor.html` dictionary and `rust/crates/sw-i18n/strings/{ko,en}.toml`.
- Work on branch `ocr-find-native`, cut from `ocr-paper-roundtrip`. Commit per task. Never push. Never commit `.claude/launch.json`.
- Tests must use temporary homes (`PDFE_HOME_OVERRIDE`, `PDFE_DEV_HOME`). Never touch `~/Library/Application Support/PDF Editor` or `web/.devhome/`.
- Don't stop servers on ports 4321, 4343, 4386 or 4391. Keep `/Applications/Sealworks.app` as the default PDF app.
- On Android, use the debug `.dev` package only. Leave the Play Store app's data alone.
- Downloads need the user's yes before Task 4 starts: the rustup target `x86_64-apple-darwin` and the crates `napi`, `napi-derive`, `napi-build`, `jni`.
- Speed targets, render included: Flip4 ≤ 1.5 s per page, Mac ≤ 0.5 s.

## Review Focus

1. **A sideways scan** (photo turned 90°). `run_photo` turns it upright, and the boxes must come back on the number as it sits in the original image. Pinned by `sideways_number_boxes_land_on_the_drawn_number` (Task 2).
2. **A mixed document** (text pages and scanned pages). Only pages without a text layer go to OCR. Pinned by `only_pages_without_text_are_sent_to_ocr` (Task 6).
3. **A huge page** (a scan whose MediaBox is in pixels, e.g. 6000×8000 pt). The PNG's long side stays ≤ 4096. Pinned by `a_huge_scan_is_rendered_at_most_4096_px` (Task 6).
4. **The engine is missing or fails** (old macOS without Korean, bad models). Those pages are listed as unread, and the summary never says only "nothing found". Pinned by `an_unavailable_engine_lists_pages_as_unread` (Task 6).
5. **The dialog is closed, or another document opened, while reading.** Reading stops, and no result lands on the new document. Pinned by `closing_mid_read_drops_the_results` (Task 6).

---

### Task 1: Candidates and splicing in sw-ocr

**Files:**
- Create: `rust/crates/sw-ocr/src/numbers.rs`
- Modify: `rust/crates/sw-ocr/src/lib.rs` (add `pub mod numbers;`), `rust/bench/src/ocr/score.rs` (delete `loose_candidates`, call `sw_ocr::numbers::number_candidates`)
- Test: `rust/crates/sw-ocr/tests/numbers.rs`

**Interfaces:**
- Produces: `pub fn number_candidates(text: &sw_model::PageText) -> Vec<pipeline::Candidate>`, which moves the bench's `loose_candidates` with its regex, padding of 0.15 × height and digit-count table unchanged.
- Produces: `pub fn splice_fields(text: &PageText, fields: &[(pipeline::Candidate, FieldRead)]) -> PageText`.

- [ ] **Step 0: Branch.** `git switch -c ocr-find-native ocr-paper-roundtrip`
- [ ] **Step 1: Write the failing tests** in `tests/numbers.rs`. Build `PageText` by hand, one box per char, 10 px wide on one row.
  - `thirteen_digits_make_one_rrn_candidate`: the text "주민 900101-1234567" gives `number_candidates(..)` returning one candidate with `spec.name == "rrn"`.
  - `a_field_read_replaces_the_chars_inside_its_region`: the text "전화 010-1234-5b78" plus a phone candidate over the number and a `FieldRead { text: Some("010-1234-5678"), chars: 13 boxes, margin: 0.9, .. }` give `out.text == "전화 010-1234-5678"`. `out.boxes` for those 13 chars equal the read's quads.
  - `failed_or_empty_reads_leave_the_text_alone`: `failed: true` and `text: None` each return the input unchanged.
  - `of_two_reads_for_one_region_the_higher_margin_wins`: phone with margin 0.6 and account with margin 0.8, same region: the account text is spliced.
  - `a_card_read_without_its_check_is_not_spliced`: a card read with `checked: false` leaves the text alone.
- [ ] **Step 2: Run them.** `cd rust && cargo test -p sw-ocr --test numbers` must fail to compile because `numbers` does not exist yet.
- [ ] **Step 3: Implement** in `numbers.rs`. The splice rule:
  - Group candidates by identical region.
  - In each group, keep reads with `text.is_some() && !failed`, where the spec's check is `None`/`Digits` or `read.checked` is true.
  - Take the one with the highest `margin`.
  - The range is the first to the last char whose box centre lies inside the region's bounding box. Replace `text` and `boxes` over that range with the read's text and its chars as `CharQuad`s. If `read.chars.len()` ≠ the char count, slice the union quad evenly, with `estimated: true`.
  - Apply groups from the last to the first in text order. Skip a group whose range is empty.
- [ ] **Step 4: Run** `cargo test -p sw-ocr --test numbers` and expect PASS. Then run `cargo test -p sw-bench` and expect PASS (the bench now uses the moved function).
- [ ] **Step 5: Commit.** `git commit -m "sw-ocr: number candidates and splicing re-read fields into the page text"`

### Task 2: `sw-ocr-bridge` crate

**Files:**
- Create: `rust/crates/sw-ocr-bridge/Cargo.toml`, `rust/crates/sw-ocr-bridge/src/lib.rs`, `rust/crates/sw-ocr-bridge/tests/read.rs`
- Modify: `rust/Cargo.toml` (add the workspace member)

**Interfaces:**
- Consumes: Task 1's `number_candidates`, `splice_fields`; `Pipeline::new(engine, PipelineOptions { words, ..Default::default() }).run_photo(img, &|_, t| number_candidates(t))`.
- Produces:
  - `pub enum BridgeError { Unavailable(String), Models(String), Failed(String) }` with `pub fn code(&self) -> &'static str` and `Display` as `"<code>: <message>"`
  - `pub fn init(models_dir: Option<std::path::PathBuf>)`, which is a no-op on Apple
  - `pub fn read_image_with(engine: &dyn OcrEngine, img: &RgbaImage, words: &[String]) -> Result<PageText, BridgeError>`
  - `pub fn read_png(png: &[u8], words: &[String]) -> Result<String /* JSON */, BridgeError>`
- JSON: `{"engine":"vision|paddle","width":W,"height":H,"text":"...","boxes":[[x0,y0,x1,y1,x2,y2,x3,y3]|null, ...]}`. There is one box per Unicode scalar of `text`, in the PNG's pixels.

- [ ] **Step 1: Write the failing tests** in `tests/read.rs`. Reuse sw-ocr's drawing helpers with `#[path = "../../sw-ocr/tests/common/mod.rs"] mod common;`.
  - `reads_a_drawn_number_page`: draw "휴대폰 010-1234-5678" and "주민등록번호 900101-1234567" at 40 px on a white 1600×600 page and encode it as PNG. `read_png` must give JSON whose `text` contains both numbers, with `boxes.len() == text.chars().count()` and non-null boxes on every digit.
  - `sideways_number_boxes_land_on_the_drawn_number`: the same page turned 90° clockwise. The union of the boxes over "010-1234-5678" must have IoU ≥ 0.5 with the drawn number's turned quad.
  - `not_a_png_is_failed`: `read_png(b"nope", &[])` gives `Err` with `code() == "failed"`.
  - `#[cfg(not(target_vendor = "apple"))] empty_models_dir_is_models`: `init(Some(empty tempdir))`, then `read_png(valid)` gives `code() == "models"`.
- [ ] **Step 2: Run** `cargo test -p sw-ocr-bridge`. Expect a FAIL for the missing crate items.
- [ ] **Step 3: Implement.**
  - `Cargo.toml`: Apple targets use `sw-ocr = { path, default-features = false, features = ["vision"] }`; other targets use `features = ["paddle"]`. Add `serde`, `serde_json`, `image`.
  - The engine lives in `OnceLock<Result<Box<dyn OcrEngine>, BridgeError>>`, created on first read: `VisionEngine::new()` on Apple, else `PaddleEngine::load(&ModelFiles::in_dir(dir), Default::default())`. The dir comes from `init` or else `ModelFiles::default_dir()`.
  - Map errors: `EngineUnavailable` → `Unavailable`, `ModelMismatch` → `Models`, everything else and `PageResult::Failed` → `Failed`.
  - `read_image_with` returns the spliced `PageText` of `PageResult::Read`.
- [ ] **Step 4: Run** `cargo test -p sw-ocr-bridge` and expect PASS (the Mac runs Vision). Then run `cargo test -p sw-ocr-bridge --target aarch64-linux-android --no-run` and expect it to build (Paddle path), using the NDK env from `rust/bench/RESULTS.md`.
- [ ] **Step 5: Commit.** `git commit -m "sw-ocr-bridge: PNG in, page text with char boxes out"`

### Task 3: Bench row for the bridge path

**Files:**
- Modify: `rust/bench/Cargo.toml` (dep `sw-ocr-bridge`), `rust/bench/src/ocr/score.rs`, `rust/bench/src/ocr/mod.rs` (print the row), `rust/bench/RESULTS.md`

**Interfaces:** Consumes `sw_ocr_bridge::read_image_with`.

- [ ] **Step 1: Write a failing test.** In `score.rs` tests, add `bridge_row_meets_the_bar`. It runs `score_bridge(engine, &fixtures(seed 1))` with Paddle and asserts that every target is found and `covered_min >= 0.98`.
- [ ] **Step 2: Run** `cargo test -p sw-bench bridge_row` and expect a FAIL (`score_bridge` is missing).
- [ ] **Step 3: Implement** `pub fn score_bridge(engine: &dyn OcrEngine, set: &[Fixture]) -> Score`. Read each fixture with `read_image_with`. Find each target with the existing `patterns()`/`find`. Measure coverage with `cover_box_ocr` (the page's padding). Print the row as "bridge".
- [ ] **Step 4: Run** `cargo test -p sw-bench bridge_row` and expect PASS. Then run `cargo run --release -p sw-bench -- ocr` on the Mac and expect the "bridge" rows for paddle and vision to PASS. Record the Mac rows in `RESULTS.md`.
- [ ] **Step 5: Commit.** `git commit -m "bench: the bridge path (spliced text, page padding) holds the coverage bar"`

### Task 4: Electron bridge (napi-rs)

**Files:**
- Create: `rust/crates/sw-ocr-node/{Cargo.toml,build.rs,src/lib.rs}`, `desktop/scripts/build-ocr.mjs`, `desktop/test/ocr.mjs`
- Modify: `rust/Cargo.toml`, `desktop/src/main.js` (near the `handle(...)` calls), `desktop/src/preload.js` (the `desktop` object), `desktop/package.json` (scripts, `build.files`, `build.asarUnpack`, Windows `extraResources`), `desktop/test/smoke.mjs`, `desktop/.gitignore` (`native/`)

**Interfaces:**
- Consumes: Task 2's `init`, `read_png`, `BridgeError::code`.
- Produces:
  - The addon `desktop/native/sw_ocr.node` exports `init(modelsDir?: string): void` and `readPage(png: Buffer, words: string[]): Promise<string>`. `readPage` is a napi `AsyncTask` and rejects with `Error("<code>: <message>")`.
  - IPC `pdfe:ocr (png: Uint8Array, words: string[]) → PageJson object`, through the existing `handle()`.
  - Preload: `desktop.ocrPage(png: Uint8Array, words: string[]): Promise<PageJson>`.
  - Packaged models dir is `path.join(process.resourcesPath, "ocr-models")` on Windows. In dev, `init()` gets no argument.

- [ ] **Step 0: Ask the user** for the downloads listed in Global Constraints, then run `rustup target add x86_64-apple-darwin`.
- [ ] **Step 1: Write the failing test** `desktop/test/ocr.mjs` (plain node).
  - Draw "휴대폰 010-1234-5678" at 40 px on a 1200×200 canvas in Playwright Chromium, with IBM Plex Sans KR from `node_modules/@fontsource`, and export it as PNG.
  - `require("../native/sw_ocr.node").readPage(png, [])`, parse the result, and assert that `text` includes "010-1234-5678" and `boxes.length === [...text].length`.
  - `readPage(Buffer.from("nope"), [])` must reject with a message starting `"failed:"`.
- [ ] **Step 2: Run** `node test/ocr.mjs`. Expect a FAIL (no addon).
- [ ] **Step 3: Implement.**
  - The addon crate.
  - `build-ocr.mjs`: builds `cargo build --release -p sw-ocr-node` for the host. With `--universal` it builds both Mac archs and runs `lipo -create`. With `--target <triple>` it builds that one. The result is copied to `desktop/native/sw_ocr.node`.
  - The `build:ocr` script; `dist:*` and `pack` run it first (`dist:mac` and `dist:mas*` with `--universal`).
  - `asarUnpack: ["native/**"]`.
  - Windows `extraResources` copies `../rust/crates/sw-ocr/models` to `ocr-models`.
  - In main, load the addon on first `pdfe:ocr` call.
  - The preload method.
  - `smoke.mjs` gains a check that `typeof desktop.ocrPage === "function"` and that it reads a drawn PNG.
- [ ] **Step 4: Run** `npm run build:ocr && node test/ocr.mjs` and expect PASS. Then run `npm run pack && node test/smoke.mjs` and expect PASS.
- [ ] **Step 5: Commit.** `git commit -m "desktop: OCR through a napi addon (Vision on Mac, Paddle on Windows)"`

### Task 5: Android bridge (JNI + Capacitor)

**Files:**
- Create:
  - `rust/crates/sw-ocr-jni/{Cargo.toml,src/lib.rs}`
  - `mobile/scripts/build-ocr.sh`
  - `mobile/android/app/src/main/java/com/falconoon/sealworks/plugins/SealworksOcrPlugin.kt`
- Modify:
  - `rust/Cargo.toml`
  - `mobile/android/app/src/main/java/com/falconoon/sealworks/MainActivity.kt` (`registerPlugin`)
  - `mobile/src/android-desktop.js` (`ocrPage` on the desktop object)
  - `mobile/android/app/build.gradle` (`androidResources { noCompress += ["onnx", "yml"] }`)
  - `mobile/package.json` (`build:ocr`)
  - `mobile/android/.gitignore` (`app/src/main/jniLibs/`, `app/src/main/assets/ocr-models/`)
  - `mobile/test/android.mjs`

**Interfaces:**
- Consumes: Task 2's `init`, `read_png`.
- Produces:
  - JNI `Java_com_falconoon_sealworks_plugins_SealworksOcrPlugin_nativeInit(env, _cls, modelsDir: JString)`.
  - JNI `..._nativeReadPage(env, _cls, png: JByteArray, words: JObjectArray) -> jstring`. On error it throws `java.lang.RuntimeException("<code>: <message>")`.
  - Plugin `SealworksOcr.readPage({ png: base64, words: string[] }) → PageJson`, which rejects with `code` set to the bridge code.
  - Shim `desktop.ocrPage(png: Uint8Array, words)`, the same shape as the preload.

- [ ] **Step 1: Write the failing check** in `mobile/test/android.mjs`. Run the same drawn-PNG read as `desktop/test/ocr.mjs`, through `desktop.ocrPage` in the WebView. Assert that `text` includes "010-1234-5678".
- [ ] **Step 2: Run** `node test/android.mjs --build`. Expect a FAIL (`ocrPage` is missing).
- [ ] **Step 3: Implement.**
  - `build-ocr.sh` builds `aarch64-linux-android` only, with the NDK env from `rust/bench/RESULTS.md`. It copies `libsw_ocr_jni.so` to `jniLibs/arm64-v8a/` and the four model files to `assets/ocr-models/`.
  - On first use the plugin copies the assets to `context.noBackupFilesDir/ocr-models` when a file is missing or its size differs, then calls `nativeInit`. Reads run on one single-thread executor.
- [ ] **Step 4: Run** `node test/android.mjs --build` on the emulator and expect it all to PASS. Then run `node test/android.mjs --serial R3CT80TPMNV` on the Flip4 and expect PASS.
- [ ] **Step 5: Commit.** `git commit -m "android: OCR through a JNI library and the SealworksOcr plugin"`

### Task 6: The page — reading scanned pages, boxes, dialog, checks

**Files:**
- Modify: `web/pdf-editor.html` (find section ~10456–10950, kit `kitDress` ~11106, pre-send `preRaw` ~10856 and its items ~10916, after-save ~10826, dictionary ~2395–2560), `rust/crates/sw-i18n/strings/{ko,en}.toml`
- Create: `desktop/test/workflows-ocr.mjs` (desktop and android modes, the same harness as `workflows-before-send.mjs`)

**Interfaces:**
- Consumes: `desktop.ocrPage(png, words) → { engine, width, height, text, boxes }`, rejecting with `"<code>: …"` (Tasks 4–5).
- Produces:
  - `findInPages(pages, opts)` with new opts:
    - `ocr: "run" | "cached"` (default `"cached"`)
    - `onProgress(done, total)`
    - `signal` (AbortSignal)
  - New result fields:
    - `ocrRead: number[]`: read by OCR, now or cached
    - `ocrPending: number[]`: no text layer, the bridge is there, not read yet, cached mode
    - `noText`: no text layer and unreadable (no bridge, or a failed read)
  - Matches gain `ocr: true`.
  - `ocrPageText(p, signal) → F`, where `F = { text, ocr: { quads: (number[8] | null)[] } }`, one quad per UTF-16 unit, in page points.
  - `ocrBoxes(F, s, e, pw, ph) → [{ x, y, w, h }]`: per row, the union of the quads padded by `max(2, 0.25 × h)` and clamped to the page.
- New words (ko / en):
  - `find.reading`: "스캔한 쪽을 읽는 중 ({i}/{n})" / "Reading scanned pages ({i} of {n})"
  - `find.stop`: "그만 읽기" / "Stop reading"
  - `find.stopped`: "읽기를 멈췄습니다. 이미 읽은 쪽은 기억해 둡니다." / "Stopped. Pages already read are remembered."
  - `find.ocr`: "읽어서 찾음" / "Read from the scan"
  - `find.ocrRead`: the spec's copy / "Page {list} is a scan, so its text was read to find these. It may be misread: look it over once." (with `pl()` for pages)
  - `pre.pending.h`: "아직 읽지 않은 스캔 {n}쪽" / "{n} scanned page(s) not read yet"
  - `pre.pending.p`: "{list}쪽은 스캔이라 글자 층이 없습니다. 찾아서 가리기를 돌리면 글자를 읽어서 번호를 찾습니다." / "Page {list} is a scan with no text layer. Run Find and cover to read it and look for numbers."
  - `pre.ocr.h`: "글자를 읽어서 찾은 쪽 {n}쪽" / "{n} page(s) read from the scan"
  - `pre.ocr.p`: "{list}쪽은 스캔을 읽어서 찾았습니다. 잘못 읽었을 수 있으니 눈으로 확인하세요." / "Page {list} was read from the scan. It may be misread: check it yourself."

- [ ] **Step 1: Write the failing tests** in `workflows-ocr.mjs`.
  - Build the PDFs with pdf-lib: page 1 has text "이메일 a@b.co", and pages 2–3 are image-only (an embedded gray PNG, no text).
  - Stub `ocrPage` on the page's desktop object: `(await window.claude.use("desktop")).ocrPage = ...`. The stub records `(width, height)` of each PNG and returns, for any page, text "주민등록번호 900101-1234567\n휴대폰 010-1234-5678" with boxes at known pixels.
  - `only_pages_without_text_are_sent_to_ocr`: running find (with RRN and mobile checked) calls the stub twice. The matches include rrn and mobile on pages 2 and 3 with `ocr: true`, and an email match on page 1 without `ocr`.
  - `ocr_boxes_are_page_points_with_padding`: for a stub box with pixels (300, 100)–(700, 140) at scale 300/72, the match box is that box ÷ (300/72), padded by `max(2, 0.25 × height_pt)`.
  - `the_review_names_read_pages_and_marks_items`: `#find-body` contains the `find.ocrRead` text with "2, 3" (or the list form), and each OCR row shows the `find.ocr` badge.
  - `a_huge_scan_is_rendered_at_most_4096_px`: an image-only page of 6000×8000 pt gives a recorded PNG long side ≤ 4096.
  - `an_unavailable_engine_lists_pages_as_unread`: the stub rejects with `"unavailable: no Korean"`, and the pages appear in the `find.noText` note.
  - `closing_mid_read_drops_the_results`: the stub waits 500 ms. Close the dialog after the first call and open another document; `FIND.res` stays null and no proposed boxes appear.
  - `presend_uses_cache_only`: on a fresh document, the save dialog check lists `pre.pending.h` and never calls the stub. After find has run, it lists `pre.ocr.h` instead.
  - `kit_reads_photo_pages`: the copy for one use with a photo page calls the stub and proposes the RRN.
  - `no_bridge_keeps_todays_behavior`: with `ocrPage` deleted, find shows `find.noText` for pages 2–3 as before.
  - Desktop and android modes, in en and ko where the words are checked.
- [ ] **Step 2: Run** `cd desktop && node test/workflows-ocr.mjs`. Expect FAIL on the first assertion (`ocrPage` is never called).
- [ ] **Step 3: Implement.**
  - `ocrPageText`: render with `p.pg.render` at `min(300/72, 4096/max(p.w, p.h))` on a `canvasOf` canvas, `toBlob("image/png")`, and call `desktop.ocrPage`. Expand the boxes to UTF-16 units with `Array.from(text)` and convert pixels to points by dividing by the scale.
  - Cache per `pg` in a `WeakMap`. Remember `unavailable` for the session; don't cache `failed`.
  - `findInPages` branches on `F.ocr` (`ocrBoxes` vs `textBoxes`).
  - `runFind` passes `ocr: "run"`, an `AbortController` (aborted on dialog close or a document change), and `onProgress`. The busy view shows `find.reading` and a `#find-stop` button; stopping returns to setup with `find.stopped`.
  - `kitDress` passes `ocr: "run"` with progress in its toast.
  - `preRaw` and `afterSaveCheck` keep the cached default.
  - The pre-send items: `pre.notext` covers `noText` only, plus the new `pending` item (its fix opens find) and the new `ocr` item (its fix goes to the page).
  - The dictionary and the toml keys.
- [ ] **Step 4: Run** `node test/workflows-ocr.mjs` and expect PASS. Then run the existing suites with no regressions: `node test/unit.mjs`, `node test/workflows-before-send.mjs`, `node test/workflows-examples.mjs`, `node test/workflows-pages.mjs`, `node test/workflows-forms.mjs`, `node test/workflows-kiosk.mjs`, `node test/workflows-seal.mjs`, and `cd rust && cargo test -p sw-i18n`.
- [ ] **Step 5: Commit.** `git commit -m "find and cover: read scanned pages through desktop.ocrPage"`

### Task 7: CI and licenses

**Files:**
- Modify: `.github/workflows/build.yml`, `.github/workflows/release.yml`, `.github/workflows/msstore.yml`, `THIRD_PARTY_NOTICES.md`, `desktop/scripts/licenses.mjs` (the `COMMON` entries), `mobile/scripts/build-www.mjs` (Android entries)

**Interfaces:** none new.

- [ ] **Step 1: CI.** In every desktop job, before `npm run dist:*`:
  - Mac: `rustup target add x86_64-apple-darwin aarch64-apple-darwin`.
  - Windows: `bash rust/crates/sw-ocr/fetch-models.sh` (pinned hashes).
  - msstore: `rustup target add aarch64-pc-windows-msvc` and build both arches via `build-ocr.mjs --target`.

  The runners' preinstalled rustup is used, so no new third-party action is added. Validate with `python3 -c "import yaml,sys;[yaml.safe_load(open(f)) for f in sys.argv[1:]]" .github/workflows/*.yml`, which must exit 0.
- [ ] **Step 2: Licenses.** Add these to the notices and both in-app license lists:
  - PaddleOCR models (Apache-2.0, `rust/crates/sw-ocr/LICENSE-paddleocr.txt`)
  - tract (MIT OR Apache-2.0)
  - napi-rs (MIT; desktop)
  - jni (MIT OR Apache-2.0; Android)

  Run `cd desktop && npm run build:page` and check that `desktop/app/licenses/index.json` lists them.
- [ ] **Step 3: Commit.** `git commit -m "ci and licenses: OCR bridge builds and notices"`

  The CI runs are verified only after a push, which waits for the user.

### Task 8: End-to-end on real engines

**Files:**
- Modify: `rust/bench/RESULTS.md` (Flip4 bridge row, timings)

- [ ] **Step 1: Mac app with a real engine.**
  - Run `npm run pack` and launch with `node test/smoke.mjs`.
  - Then drive `workflows-ocr.mjs --real --app dist/mac-arm64/Sealworks.app`. The new `--real` flag skips the stub and uses a scanned page whose image holds a drawn RRN and phone number.
  - Expect both found, and each page read in ≤ 0.5 s (log `performance.now()` around `ocrPage`).
- [ ] **Step 2: Mac App Store sandbox.** `node scripts/sandbox-local.mjs` (the locally signed MAS build) must pass the smoke checks with `ocrPage` reading inside the sandbox.
- [ ] **Step 3: Flip4.**
  - Run `cd mobile && node test/android.mjs --serial R3CT80TPMNV`, and run `workflows-ocr`'s real scan through CDP on the device.
  - Expect the same matches and ≤ 1.5 s per page, render included.
  - Also push the release bench and run `sw-bench ocr` on the phone, as in RESULTS.md. Expect the bridge row to PASS, and record it.
- [ ] **Step 4: Full suites.** Run every desktop workflow suite, `npm test` (desktop), `mobile test:seal`, `cargo test -p sw-ocr -p sw-ocr-bridge -p sw-bench -p sw-match -p sw-index -p sw-i18n`, and `android.mjs` on the emulator. All must pass.
- [ ] **Step 5: Commit.** `git commit -m "bench: bridge row on the Flip4; OCR find timings"`
