# Scan with the camera (S2–S4) — design, 2026-12-16

Builds on S1 (`2026-12-15-ocr-search-design.md`, branch `claude/ocr-search`): a photo page carries its OCR text as an
invisible layer and the find bar searches it. S2–S4 add the way paper gets in: take a photo, fix the four corners,
flatten it, and the page goes through the S1 path (`readPhotos` → `addPicturePage`, one photo per A4 page).

Owner's request (2026-12-15/16): "카메라로 촬영하여 문서를 pdf로 바꿔주기도 하고 그걸 서명과 봉인씰 그리고 글자를 인식하여
문서 세부 키워드 검색도 될 수 있게". Positioning stays option C (docs/strategy/ocr-scan-concept.md): scanning is a way in,
not a new product.

## Decisions

- No ML Kit, no CameraX, no new permission. Android uses the system camera (`ACTION_IMAGE_CAPTURE` with an output
  URI from our FileProvider, cache dir only). The app must not declare `android.permission.CAMERA` (declaring it
  would make the intent need it). Nothing leaves the device; no network.
- Corner finding and flattening are Rust (sw-ocr), shared by Android (JNI), desktop (napi) and anything later.
- Android's scan flow is native (Jetpack Compose, the native frame's look), not a web dialog: camera → corners →
  colour/document toggle → next page or done. iPhone/iPad use VisionKit's document camera (its own corner UI). Mac
  uses Continuity Camera ("Import from iPhone or iPad → Scan Documents"). Desktop (Electron) gets a web corner sheet
  for photos picked from disk (S4).
- Every platform hands the web the same thing: flattened JPEGs. The web turns them into pages with S1's OCR layer.
- Hidden in sign-here (kiosk) mode. A scanned page counts as a photo page for the hidden-text check (one photo, whole
  page), so its OCR layer stays allowed.

## Interfaces (all agents code against these exactly)

### Rust — `rust/crates/sw-ocr/src/rectify.rs`
- `pub fn find_paper(img: &RgbaImage) -> Option<Quad>` — the largest convex four-cornered outline covering ≥ 20 % of
  the photo, any aspect ratio, corners clockwise from top-left, source pixels. Existing `find_document(img, aspect)`
  stays as it is for ID cards.
- `pub fn flatten(img: &RgbaImage, q: &Quad, max_side: u32) -> RgbaImage` — the quad warped flat. Output aspect comes
  from the quad itself (mean of opposite side lengths; good enough for phone photos), long side ≤ `max_side`.
- Document look: existing `pipeline::clean_scan`.

### Rust — `sw-ocr-bridge`
- `pub fn find_paper_bytes(img: &[u8]) -> Result<String, BridgeError>` → JSON `{"width":W,"height":H,"quad":[[x,y]×4]|null}`.
- `pub fn flatten_bytes(img: &[u8], quad: &[f32; 8], clean: bool, max_side: u32) -> Result<Vec<u8>, BridgeError>` → JPEG (q 90).
- Input is JPEG or PNG. **EXIF orientation is applied first**; width/height/quad are in the upright image.
- Corner order is the page's: corner 0 of the list becomes the flattened page's top-left, then clockwise. A list that
  starts from another corner of the paper turns the page (Android's turn button relies on this). Counter-clockwise
  corners are put clockwise keeping corner 0, so the page is never mirrored.
- Memory: at most 50 MP, and refused from the header when the decoded pixels would pass 256 MB (a 16-bit PNG that
  size). The photo is never turned or copied whole: corners are mapped onto the stored pixels, and finding works on
  an 800 px copy made before turning.

### JNI — `libsw_ocr_jni.so`, Kotlin `object com.falconoon.sealworks.scan.ScanNative`
- `@JvmStatic external fun nativeFindPaper(img: ByteArray): String`
- `@JvmStatic external fun nativeFlatten(img: ByteArray, quad: FloatArray, clean: Boolean, maxSide: Int): ByteArray`
- Errors: `RuntimeException` whose message starts with `"failed: "`, or the Java exception a JNI call left pending
  (an `OutOfMemoryError` making the result) as it is: nothing is thrown over it.

### napi — `sw_ocr.node`
- `findPaper(img: Buffer): Promise<string>` (same JSON), `flatten(img: Buffer, quad: number[], clean: boolean, maxSide: number): Promise<Buffer>`.

### Web bridge (`window.desktop`)
- `desktop.scanPages(): Promise<Array<{ jpeg: string /* base64 */, w: number, h: number }>>` — the platform's own scan
  flow (Android Compose, iOS VisionKit, Mac Continuity Camera). `[]` when the user cancels. Present only where it works.
- `desktop.scanFind(bytes: Uint8Array): Promise<{ width, height, quad: number[][] | null }>` and
  `desktop.scanFlatten(bytes: Uint8Array, quad: number[][], opts: { clean: boolean, maxSide: number }): Promise<Uint8Array>`
  — Electron (S4), for the web corner sheet.
- Web: `scanToPages(list, { newDoc })` — list of `{ bytes: Uint8Array JPEG, w, h }` → OCR (`readPhotos`) → one page each
  (`per = 1`), appended to the open document, or a new document when none is open / `newDoc`.
- Test hooks: `window.__pdfeScan` exposes enough to drive the web side without a camera.

`maxSide` is 2400 everywhere (as `pictureOf`).
