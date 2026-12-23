# Three ideas from the Scan Reference prototype (short design)

Drafted 2026-12-20, not yet approved. The source is the Scan Reference prototype (ChatGPT 6.3 Astra,
`~/scanner-pro-reference`, a Scanner Pro-style web app) and the comparison with Sealworks 2.1's scan flow. This stays
inside option C of `docs/strategy/ocr-scan-concept.md`: scanning is how paper gets in, and these three changes make
that way in better without turning the app into a scanner. There is no live camera screen and no library search.

## Why

- **Page looks.** People choose between two looks today, 원본 and 문서 (black and white). A colored form, a stamp in
  red ink or a photo ID turns into hard black and white, or stays a grey photo of a desk. Scanner Pro and the
  prototype offer color document and grayscale looks, with brightness and contrast.
- **File size.** Government and bank upload forms cap files (often 5–10 MB). A few phone scans at 2400 px pass that
  cap, and the person has no way to shrink the file in the app.
- **ID-shaped pages.** An ID card scan is the most common thing the first users (a tax office, D1) receive. The app
  already has 제출용 사본 만들기 with an 신분증 kind, but a person who scans an ID has to know to go there.

## What

### A. Four page looks, plus brightness and contrast

- The straighten sheet (Electron, `#dlg-flat`) offers 원본, 컬러 문서, 회색조 and 흑백. 흑백 is today's 문서
  (`clean_scan`) under a clearer name.
- 원본, 컬러 문서 and 회색조 get two sliders, 밝기 and 대비 (−50 to +50, step 5, starting at 0). 흑백 has no
  sliders: the cleaner sets its own threshold.
- One look covers every photo in the sheet, as it does now. The look is remembered (`prefs.scanLook`). The sliders go
  back to 0 each time the sheet opens. Old prefs carry over: `scanClean: true` becomes 흑백.
- Android's own camera screen (`ScanScreen.kt`) gets the same four looks, without sliders. It has no room for them on
  a Flip's cover screen, and the presets cover most pages.
- **One definition of each look.** Each look is a chain of CSS filter functions. Rust applies the same functions with
  the Filter Effects formulas:

  | look | chain |
  |---|---|
  | 원본 `orig` | `brightness(b) contrast(c)` |
  | 컬러 문서 `color` | `brightness(1.08) contrast(1.35) saturate(1.15) brightness(b) contrast(c)` |
  | 회색조 `gray` | `grayscale(1) brightness(1.05) contrast(1.2) brightness(b) contrast(c)` |
  | 흑백 `bw` | `clean_scan`, then `clear_edges(0.06)` (as today) |

  b = 1 + bright/100 and c = 1 + contrast/100. The sheet's preview sets the chain as the photo's CSS `filter`, and the
  page that comes out passes through Rust's copy of it, so the preview and the page agree.

### B. File size when saving

- The save sheet's 더 보기 gets 파일 크기 with three choices: 원래대로, 보통 and 작게. It starts on 원래대로 and
  remembers the last choice (`prefs.saveSize`). Copies for one use save through the same sheet, so they get it too.
- 보통 caps each JPEG picture's long side at 1600 px, quality 0.8. 작게 caps it at 1000 px, quality 0.65. Only JPEG
  pictures (`/DCTDecode`, RGB or gray, 8 bits, no mask or decode array) are re-encoded. Anything else is left as it
  is. A picture that would come out larger stays as it was.
- Shrinking runs on the finished PDF, before sealing, so the seal covers the bytes that are written.
- After saving, a toast gives the change: "파일을 8.4MB에서 2.1MB로 줄였어요." If nothing could be shrunk: "줄일 사진이
  없어 원래 크기로 저장했어요."

### C. An ID-shaped scan offers 신분증 사본 만들기

- When scans become a document of their own (a new scan, or scans that couldn't go into the open document) and every
  page's photo is ID-card shaped, the toast that says so gets a button: 신분증 사본 만들기. It opens 제출용 사본
  만들기 at "who receives it", with the 신분증 kind chosen and the open document as the source.
- ID-card shaped means long side over short side between 1.50 and 1.68. An ID-1 card (85.60 × 53.98 mm) is 1.586,
  a Korean business card (90 × 50) is 1.8 and A4 is 1.414.
- S5's "주민등록번호 …을 찾았어요" toast stays quiet for that document. The kit looks for the registration number
  itself, and two toasts in a row would be noise.

## Not

- No live camera screen, edge outline or auto-capture (the prototype's core). That stays on hold until the option-B
  checks are done.
- No library-wide search, no JPG export, no per-page looks.
- No sliders on Android's camera screen. Android and iOS's own cameras are unchanged apart from A's four looks on
  Android. iOS keeps VisionKit's own filters.
- File size isn't offered in 명단으로 여러 장 or sign here mode, and pictures that aren't JPEG (PNG, Flate) aren't
  re-encoded.
- No network, no ML Kit and no new permissions.

## Approaches

1. **Looks in Rust (sw-ocr), shared by Electron and Android; size and ID offer in the page (chosen).** One pixel
   implementation for both platforms that flatten. Android's preview already calls `nativeFlatten` on a small copy,
   so it shows the real result. Size and the ID offer need nothing native.
2. Looks in JavaScript on a canvas after flattening. That's less to change, but Android's camera screen is Kotlin and
   would need a second copy of the math that can drift from the first.
3. Size at scan time (a smaller `maxSide`). That only helps new scans, not a received PDF or a copy for one use, and
   the person decides about size when sending, not when scanning.

## Left to the builder

The Rust module layout inside sw-ocr, the slider styling, the toast's wording for sizes under 1 MB, and the test
fixtures' exact pixels.
