# On-device OCR for Sealworks (Rust): design

Status: approved by the owner, 2026-11-29. Not committed.

## Why

Sealworks finds and covers personal data (resident and foreigner registration numbers, phone numbers, account
numbers next to a bank's name, card numbers, passport and business registration numbers, words the user types) by
reading a page's text layer. Scanned pages and phone photos of ID cards, driver's licenses, bank books and payslips
have no text layer, so today the app only lists them ("check these yourself") and, in "copy for one use", drops a
box at a fixed fraction of the photo (`KIT_SPEC` in `web/pdf-editor.html`), assuming the photo is the card and
nothing else. The owner wants the Rust app to read all the text on those pages itself, in Korean and English, on
the phone as well as the desktop.

## Goals

- Read Korean and English text with positions from a page image, fully offline, on macOS, Windows and Android.
  iOS and iPadOS must be able to reuse the Apple engine later without changes to its code.
- Give per-character boxes good enough to cover part of a word (the back seven digits of a registration number).
- Use what the app already knows (document kind, expected formats, user's words, repeated page layouts) to crop
  regions and constrain reads, so a small model stays fast and reliable.
- Produce output in the same shape as a PDF text layer, so the find logic runs on OCR text and real text alike.

## Non-goals

- An iOS or iPadOS app target. The Rust app targets macOS, Windows and Android; only the engine code is shared.
- Layout parsing (tables, reading order beyond lines, Markdown).
- Making scanned PDFs searchable or adding an invisible text layer on save (possible later from the same output).
- Wiring OCR into the Slint UI. This work ends at a library, a command-line example and benchmarks.
- Porting the find logic (`findInText`) to Rust. That is separate work; this design fixes the shape it consumes.

## Anti-goals (failure even if it "works")

- Any network access, including a model download on first use or telemetry from a vendor SDK.
- A missing language pack or failed model load that silently reads as "nothing to cover". Failure must be shown.
- Claiming a page is clean. OCR proposes boxes; the user still checks, as today.
- An installer that grows by more than about 25 MB.

## Constraints

- `rust/ARCHITECTURE.md` rules: pure-Rust crates, OS services through Rust bindings, no C/C++ libraries we compile
  ourselves, offline, `PDFE_HOME_OVERRIDE` in tests, made-up fixtures only, no commits by builders.
- Minimum macOS 13 (Vision reads Korean from macOS 13 / iOS 16, accurate mode only).
- Toolchain is Rust 1.94.1, which rules out crates that need 1.95 (`oar-ocr` 0.11).
- About 22 GB of free disk. Share `rust/target`, no release builds unless timing.

## Approaches considered

1. **Apple Vision on Apple platforms, PaddleOCR on Windows and Android.** No model in the Mac app and the best
   quality there; results differ a little between platforms and there are two engines to test. **Chosen by the
   owner.**
2. Paddle everywhere, Vision as a second pass on Apple. Same results everywhere and the fewest misses on Apple,
   but the Mac app grows by 18 MB and Apple reads take twice as long.
3. Paddle only. Simplest; leaves Apple's strong built-in OCR unused.

Rejected outright: Unlimited-OCR and other document VLMs (3B parameters, about 2.4 GB even at 4 bits, 18 to 31 s
per page on a phone CPU), Android ML Kit (sends usage metrics to Google; its terms forbid extracting the model),
Windows.Media.Ocr (the Korean OCR capability is absent on most non-Korean installs and an app cannot add it
offline), ONNX Runtime through `ort` (links a prebuilt C++ library).

## Design

### Crate and engines

A new crate `rust/crates/sw-ocr`, next to `sw-render`. It depends on `sw-model`, `sw-render` and `image`;
`sw-render` does not depend on it. (Our call, not the owner's: the crate holds both the engines and the page
pipeline in a `pipeline` module, so the priors that need rendering live in one place.) The pipeline does not
decide what counts as personal data: candidates for re-reads come in from the caller as regions with a
`FieldSpec` (allowed characters, pattern, optional check), so the later find port drives it. For the bench, a
small harness builds candidates with a few regexes. The `KIT_SPEC` fractions and formats become default
`FieldSpec` presets in `sw-ocr::presets`, which a caller may override. Extracting embedded photos (original bytes
and their placement on the page) needs a small new `sw-render` API (`page_images`); the builder adds it in phase
3. One trait, two implementations:

```rust
pub trait OcrEngine: Send + Sync {
    fn read(&self, req: &OcrRequest) -> Result<OcrPage>;          // free read of an image or a region
    fn read_field(&self, req: &FieldRequest) -> Result<FieldRead>; // constrained read of one crop
    fn name(&self) -> &'static str;
}
```

- `VisionEngine` (`cfg(target_vendor = "apple")`): `VNRecognizeTextRequest` through `objc2-vision`, accurate
  level, languages `["ko-KR", "en-US"]`, `regionOfInterest` for regions, `customWords` for the user's words,
  language correction off for field reads, `topCandidates(3)` per line.
- `PaddleEngine` (cargo feature `paddle`, on by default for Windows and Android, off for Apple release builds, on
  for Mac development and benchmarks): PP-OCRv5 mobile detector plus `korean_PP-OCRv5_mobile_rec`, run with
  `tract`. Its dictionary holds 11,945 entries: all 11,172 Hangul syllables, A-Z, a-z, 0-9 and punctuation, so
  one recognizer reads mixed Korean and English lines. Start from `pure-onnx-ocr` (Apache-2.0) for detector
  post-processing and CTC decoding, vendored into our crate rather than depended on.
- `rten` stays the fallback runtime if `tract` misses an operator or is too slow; keep the runtime behind a small
  internal interface so swapping does not touch the pipeline.

On a Mac with the `paddle` feature, both engines can run on the same input, so the Mac shows what Windows and
Android users will get.

### Output shape

```rust
pub struct OcrPage { pub width: u32, pub height: u32, pub lines: Vec<OcrLine>, pub engine: &'static str }
pub struct OcrLine {
    pub text: String,
    pub quad: [[f32; 2]; 4],     // pixels, clockwise from top-left
    pub conf: f32,               // 0..1, engine's own scale; compare within one engine only
    pub chars: Vec<CharBox>,     // one per char of `text`
    pub alternatives: Vec<(String, f32)>, // Vision's other candidates; Paddle: empty in v1
}
pub struct CharBox { pub quad: [[f32; 2]; 4], pub estimated: bool }
```

Paddle gives character positions from the CTC frames. Vision gives word boxes; `sw-ocr` splits a word box into
characters by advance width (digits as equal widths, Hangul as one em, Latin by a fixed width table) and marks them
`estimated`. A cover box built from estimated characters gets extra padding (the builder picks how much from the
fixtures).

`OcrPage::to_page_text(scale)` returns a `PageText`, a new type in `sw-model` that the later find port also
builds from `TextRun`s, so both sources feed one matcher. It mirrors the web app's `pageText()` (`text` plus a
per-character map, with `\n` between lines and `\t` between columns, separators mapping to nothing):

```rust
pub struct PageText { pub text: String, pub boxes: Vec<Option<CharQuad>> } // boxes[i] = i-th char of `text`
pub struct CharQuad { pub quad: [[f32; 2]; 4], pub estimated: bool }       // view space, points, y down
```

Our calls, not the owner's: indices count Rust `char`s, not bytes or UTF-16 units (a helper maps regex byte offsets
to char indices); OCR text is NFC-normalised so Hangul arrives as composed syllables (the web find code does not
normalise, and PDF text is passed through as is); lines are sorted top to bottom, then left to right, and a gap
wider than about two character heights inside a line becomes `\t`. Pixels convert to points with the render scale,
the same space as `TextRun::view_bbox`. OCR text is then matched by the same patterns, context words
(`FIND_CTX`) and check digits as real text.

### Priors: how the app narrows the work

1. **Skip what has text.** Pages whose text layer already covers the page (from `sw-render::text_runs`) are not
   read. Only image-only pages, and image regions on mixed pages, go to OCR.
2. **Straighten cards first.** For "copy for one use" kinds `id`, `license`, `bank`, `biz`, find the document's
   outline with classical image processing (`imageproc`: edges, contours, polygon fit), keep the quadrilateral
   that best fits the expected aspect ratio (85.6 x 54 mm for cards), and warp it flat. The fixed fractions in
   `KIT_SPEC` then apply to the flattened card instead of the raw photo. If no outline is found, fall back to
   today's behaviour (fractions of the whole photo) and say the box is rough.
3. **Read fields with the expected format.** A field read gets a region, an allowed character set and a pattern,
   for example digits and `-` with `######-#######` for a registration number. Paddle masks the recognizer's
   outputs to the allowed characters and decodes the best string that matches the pattern (regex automaton over
   the CTC output). It also scores how much better that string is than an unconstrained read. Vision reads the
   region with language correction off and picks the first of its candidates that matches. Either way, check
   digits (Luhn for cards, the business number checksum) confirm the read where they apply. The registration
   number check digit is not used, since numbers issued from October 2020 do not follow it.
4. **Re-read at higher resolution.** After the free read, a candidate that is close but not confirmed (a 13-digit
   run with one unsure character, a bank word with no number found next to it) is cropped from the source at a
   higher resolution and read again as a field. For a PDF page, re-render only that region at a larger scale; for
   an embedded photo, crop from the original image rather than the rendered page. Optionally vote over 3 to 5
   slightly shifted crops.
5. **Reuse layouts across pages.** Every page still gets a full read (owner's decision, 2026-11-29). Pages with
   the same layout (the existing `PageFingerprint` in `sw-render`, or the same detected line layout) also get
   field re-reads at the positions found on the first page, so a number that the free read missed or misread on
   page 7 is still caught.
6. **The user's words.** Typed words go to Vision as `customWords`; for Paddle they are checked against each
   line's text after reading, with a small edit-distance tolerance the builder sets from the fixtures.
   *Set from the fixtures, 2026-12-05: no tolerance.* Measured on 3,925 word occurrences from real Korean and
   English documents (an MCST press release, the MOEL standard employment contract, an IRS W-9, scanned letters),
   exact matching with spaces optional (what the page's find already does) found 96.8% with Paddle and 92.8% with
   Vision, with 16 and 57 false hits. One edit allowed from 5 characters found 98.0% and 95.4%, but with 340 and 380
   false hits; from 4 characters, about 1,200 each. Look-alike digits only (O/0, l/1) added almost nothing. Word
   search stays exact. The page also sends no words to the engine yet (`readScan` passes `[]`), so Vision's
   `customWords` path is unused; whether it lifts Vision's recall is still to be measured.

### Running it

- Reads run off the UI thread, one page at a time, with progress per page and cancellation between pages.
- Render image pages for the free read so the longest side is about 1,600 px (builder tunes); the detector
  resizes internally.
- Model files ship inside the app (offline). Source: Paddle's own ONNX exports on Hugging Face,
  `PaddlePaddle/PP-OCRv5_mobile_det_onnx` (4,826,518 bytes) and `PaddlePaddle/korean_PP-OCRv5_mobile_rec_onnx`
  (13,418,787 bytes), both Apache-2.0, so no Python conversion is needed. A script in `sw-ocr` fetches them at
  development time into a gitignored `models/` folder and checks pinned SHA-256s; they are not committed.
  Downloading them is a development step the owner approves once. The app refuses to run on a hash mismatch.
  Paddle's Apache-2.0 notice joins the app's licences list. On Android, store them uncompressed in the APK assets.
  Apple release builds ship no model.
- Errors are explicit: `EngineUnavailable`, `ModelMismatch`, `Cancelled`, `Image(...)`. The UI later maps
  `EngineUnavailable` to "these pages could not be read; check them yourself".

### Testing and measurement

- Fixtures (made up, rule 8): rendered ID card, driver's license, bank book, business registration, payslip, and a
  mixed Korean and English letter, each with known text and boxes because we generate them. Photo-like versions
  through perspective, blur, glare, JPEG and rotation. Generated at run time by `bench`, not checked in if large.
- Measures: for each kind of personal data, the share found and the share of each target's area inside a cover
  box; character error rate on full text; time per page. Report Vision and Paddle side by side on the Mac.
- Targets (owner's decision, 2026-11-29), per engine:
  - clean fixtures: at least 99% of registration, card, account and phone numbers found;
  - photo-like fixtures (tilt, blur, glare): at least 95% found;
  - at least 98% of each found target's area inside its cover box;
  - time per page: 1 s or less on a Mac or PC, 3 s or less on the reference phone.
- Reference phone: the owner's Galaxy Z Flip4. Time it there before choosing between `tract` and `rten`. It has a
  2022 flagship chip, so a slower phone may miss the 3 s target; note that in the report rather than tune for
  the Flip4 alone.

### Phases

1. `sw-ocr` with `PaddleEngine` free reads on the Mac, the output shape, `to_page_text`, fixtures and the bench.
2. `VisionEngine` and the side-by-side report.
3. Card straightening, field reads with patterns, re-reads, layout reuse.
4. Android build and phone timing; int8 models if accuracy holds.

## Left to the builder

Crate versions, the exact `imageproc` functions, the automaton implementation, thresholds and paddings (set from
the fixtures), the character width table for estimated boxes, whether the v6 tiny detector replaces the v5 mobile
detector, and the line sorting rules for multi-column pages.

## Risks

- No measured phone speed yet. The only `tract` Android figure found (about 0.9 s per photo on a Galaxy S25) is
  from an unchecked pull request; a low-end phone may need tiling and a progress bar.
- Small digits on ID card photos with holograms and glare. Published Korean accuracy for the recognizer is the
  vendor's 88% line accuracy; our fixtures decide.
- Vision and Paddle disagree on the same document, so boxes differ between Mac and Windows. Acceptable as long as
  each finds the targets; the side-by-side report watches it.
- `tract` operator gaps; pin the exported model files.
