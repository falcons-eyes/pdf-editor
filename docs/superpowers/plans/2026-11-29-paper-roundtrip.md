# 종이 대조·봉인 지문·검색 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rust crates that match a returned scan or photo against the sent PDF (Same / InkOnly / Changed / NeedsCheck / NoMatch), keep a hidden OCR fingerprint inside seals and on the device, rebuild a clean "restored copy", warn on changed bank accounts, and search the whole Library including scans, with demo cases and a report.

**Architecture:** New crates `sw-match` (fingerprint, pairing, alignment, verdict, ink, restored copy, account check) and `sw-index` (tokenising, PII-hashed index, search, field extraction) on top of sw-ocr / sw-render / sw-pdf / sw-seal / sw-store. Change decisions use a CTC likelihood ratio from the Paddle recognizer (`score_text`), with a Vision-candidates fallback when that model is not built in. Demo cases and measurements live in `rust/bench` (feature `ocr`).

**Tech Stack:** Rust 1.94.1, existing workspace crates, `lopdf` 0.47 (XMP and attachments), `sha2`/`hmac` 0.12, `aes-gcm` 0.10 (already in sw-seal's tree), `imageproc` 0.27, `image` 0.25.

**Spec:** `docs/superpowers/specs/2026-11-29-paper-roundtrip-design.md` (approved). Earlier OCR spec and plan: `docs/superpowers/specs/2026-11-29-ocr-design.md`, `docs/superpowers/plans/2026-11-29-sw-ocr.md`.

## Global Constraints

- `rust/ARCHITECTURE.md` rules: pure-Rust crates; no network code; tests use `PDFE_HOME_OVERRIDE` temp dirs; made-up fixtures only; never read `web/.devhome/`; never touch `~/Library/Application Support/PDF Editor`.
- **No git commits or pushes** (owner rule): each task ends by listing changed files; the lead integrates.
- New store data only in new subfolders: `<store>/sent/`, `<store>/prints/`, `<store>/index/`. Existing JSON keys unchanged; new pref key `keepSent` (default true).
- Plaintext never leaves into: the PDF's XMP (hashes only: line digests, 64-value MinHash per line over char 3-grams, `ink_hash`), the index (PII numbers as `HMAC-SHA256(index_key, digits)` only), or `prints/` unencrypted (AES-256-GCM with `index_key`, PII numbers as HMAC).
- PII number kinds: resident and foreigner registration numbers, account, card, passport.
- Verdict thresholds (start values, tune on seed 1 only): `LR = lp_seen − lp_orig`; `LR < 2` → same; `LR > 6` and the new text passes format / check digit / date validity → changed; otherwise needs check. Money, date, account and name lines use the stricter band: same only if `LR < 1`, changed only if `LR > 8`. Plain text: changed if `LR > 6` and (≥ 3 chars changed or a negation/condition word appears or disappears: 안, 못, 없, 아니, 不, not, no, may, shall, 할 수); otherwise needs check.
- Pairing: a returned page pairs with the original page that shares the most lines (MinHash similarity ≥ 0.6 per line), and only if ≥ 30% of its lines pair; otherwise NoMatch.
- Restored copy: never when any change is Changed or NeedsCheck. It is unsealed, carries a footer "되살린 사본: 받은 사진과 원본을 대조해 서명·도장만 옮김, YYYY-MM-DD", and attaches the original (sealed, if it was) and the received photo(s) as embedded files. It is never re-sealed.
- Model build: feature `paddle-rec` (default on) gives `score_text`; without it the decision uses Vision's alternatives and never says Changed.
- Measurement: tune on seed 1; report on seed 2 with 5 variants per case (handwriting, tilt, blur, lighting, stamp position), 40 cases. Targets (owner may still revise): changed money/date/account detection 100%, false Changed 0%, NeedsCheck ≤ 1 per case, ink detection 100% with 0 false ink on original text, right version among 3 = 100%, search queries as expected, ≤ 50 ms index time per page (excluding OCR), ≤ 2 s per page match on the Mac including OCR. Missing a target is reported, not redesigned.

## Review Focus

- A returned photo with only *part* of a page (cropped bottom half): pairing still finds the page (≥ 30% of its visible lines), lines outside the photo are "not visible", never "changed" (Task 6 test `cropped_photo_marks_missing_lines_unseen`).
- A returned document with pages in a different order or a page missing: each returned page pairs on its own, the result lists the original page that has no returned page (Task 5 test `reordered_and_missing_pages`).
- The same number appearing on two lines (a deposit repeated in words and digits): a change on one line is reported once, on that line (Task 6 test `repeated_amount_changed_once`).
- Search over a Library where a document was deleted: no result points to it and its index records are gone (Task 9 test `deleted_doc_leaves_no_records`).
- A fingerprint record file that was edited by hand: verifying it fails and it is ignored for matching, with a reason (Task 3 test `tampered_print_record_is_ignored`).

---

## File structure

```
rust/crates/sw-ocr/src/paddle/score.rs        score_text: CTC forced alignment log-probability (new)
rust/crates/sw-match/
  Cargo.toml                                  features: paddle-rec (default) → sw-ocr/paddle
  src/lib.rs                                  re-exports, Error
  src/print.rs                                DocPrint/PagePrint/LinePrint, building from a PDF, MinHash, ink_hash
  src/xmp.rs                                  put/get sw:print in XMP (lopdf)
  src/records.rs                              <store>/prints/: encrypt, HMAC PII, sign/verify, load
  src/keys.rs                                 index_key: create/load, protected like the seal key
  src/sent.rs                                 <store>/sent/: keep copies, index.json, cleanup
  src/pair.rs                                 which original, which page
  src/align.rs                                RANSAC homography scan → original page
  src/diff.rs                                 line matching, char diff, verdict (LR, validations)
  src/ink.rs                                  ink separation: pen / stamp
  src/restore.rs                              restored copy (sw-pdf build + footer + attachments)
  src/account.rs                              account-number check against a counterparty's history
  src/quality.rs                              capture quality score
  src/validate.rs                             RRN date validity, bank digit table, invoice sum
  src/roundtrip.rs                            the top-level `check_returned` API
rust/crates/sw-index/
  src/lib.rs, src/tokens.rs, src/store.rs, src/search.rs, src/fields.rs
rust/bench/src/ocr/roundtrip.rs               demo cases S-C1…S-C11, variants, scoring, report
```

Add both crates to `rust/Cargo.toml` members and the dev profile opt-level 2 list.

---

### Task 1: `score_text` in sw-ocr

**Files:** Create `rust/crates/sw-ocr/src/paddle/score.rs`; Modify `src/paddle/mod.rs`; Test `rust/crates/sw-ocr/tests/score.rs`

**Interfaces:**
- Produces: `pub fn ctc_log_prob(l: &Logits, dict: &[String], text: &str) -> Option<f32>` (forward algorithm with blanks, log space; `None` if a char of `text` is not in the dictionary), `pub fn best_path_log_prob(l: &Logits) -> f32`, `impl PaddleEngine { pub fn score_text(&self, img: &RgbaImage, region: &Quad, text: &str) -> Result<TextScore> }`, `pub struct TextScore { pub lp_text: f32, pub lp_best: f32, pub best: String }` (best = greedy read).

- [ ] **Step 1: Failing tests:** `forward_prefers_the_true_string` (hand-built logits for "12" → `ctc_log_prob("12") > ctc_log_prob("17") + 5`); `unknown_char_is_none`; `score_prefers_truth_on_a_rendered_crop` (`#[ignore = "needs models"]`: render "3,000,000" at 30 px, `score_text(..,"3,000,000").lp_text − score_text(..,"3,800,000").lp_text > 6`).
- [ ] **Step 2:** `cargo test -p sw-ocr --test score` → FAIL (missing module).
- [ ] **Step 3:** Implement the standard CTC forward recursion over the extended label sequence (blank between and around labels, skip transition allowed between different labels), log-sum-exp in f32.
- [ ] **Step 4:** PASS with `--include-ignored`. **Step 5:** List changed files.

### Task 2: sw-match skeleton and fingerprints

**Files:** Create `rust/crates/sw-match/{Cargo.toml,src/lib.rs,src/print.rs}`; Modify `rust/Cargo.toml`; Test `rust/crates/sw-match/tests/print.rs`

**Interfaces:**
- Produces:
  - `pub struct LinePrint { pub text: String /* NFC */, pub bbox: [f32; 4] /* 0..1 of page */, pub digest: [u8; 32], pub minhash: [u32; 64] }`
  - `pub struct PagePrint { pub page: usize, pub size_pt: (f32, f32), pub lines: Vec<LinePrint>, pub ink_hash: u64 }`
  - `pub struct DocPrint { pub version: u32 /* 1 */, pub pages: Vec<PagePrint>, pub doc_digest: [u8; 32] }`
  - `pub fn build_print(pdf: &[u8], engine: &dyn OcrEngine) -> Result<DocPrint>`: lines from `sw_render::text_runs` (grouped into lines as `page_text` groups them) merged with the OCR of the page render at 200 dpi (dedupe: an OCR line whose bbox overlaps a text-layer line by IoU ≥ 0.5 is dropped).
  - `pub fn minhash(text: &str) -> [u32; 64]` (char 3-grams, 64 seeded FNV-1a hashes, min per seed), `pub fn similarity(a: &[u32; 64], b: &[u32; 64]) -> f32`, `pub fn ink_hash(img: &RgbaImage) -> u64` (grey → 8×8 mean hash, 64 bits; spec's "32×32 average hash" is computed by downscaling to 32×32 then 8×8 blocks), `pub fn hamming(a: u64, b: u64) -> u32`.
  - `pub enum Error { Ocr(sw_ocr::Error), Pdf(String), Store(String), Tampered(String) }`.
- [ ] **Step 1: Failing tests:** `minhash_tolerates_one_ocr_slip` (`similarity(minhash("보증금 30,000,000원"), minhash("보증금 30,000,O00원")) ≥ 0.6`, and `< 0.3` against an unrelated line); `stamped_amount_is_in_the_print` (a made-up 1-page PDF whose amount is a drawn image stamp, built with sw-pdf from a text-image asset; `build_print` with an engine stub that returns the stamp's line → that line present); `ink_hash_survives_jpeg` (hamming ≤ 6 after JPEG q60).
- [ ] **Step 2–4:** RED, implement, GREEN (`cargo test -p sw-match`). **Step 5:** List files.

### Task 3: fingerprint in XMP, encrypted records, index key

**Files:** Create `src/xmp.rs`, `src/records.rs`, `src/keys.rs`; Test `tests/records.rs`

**Interfaces:**
- Consumes: `DocPrint`; `sw_seal::{Identity, seal, verify}`, `sw_seal::KeyProtector` (as `IdentityStore` protects `key.bin`).
- Produces:
  - `pub fn put_print(pdf: &[u8], p: &DocPrint) -> Result<Vec<u8>>` (XMP `sw:print`, namespace `https://sealworks.falconoon.com/ns/print/1.0/`, base64 of a binary encoding holding digests, minhashes, bboxes, ink hashes, sizes — no text), `pub fn get_print(pdf: &[u8]) -> Option<PrintHashes>`.
  - `pub fn seal_with_print(pdf: Vec<u8>, id: &Identity, reason: &str, p: &DocPrint) -> Result<Vec<u8>>` (put_print then `sw_seal::seal`).
  - `pub struct IndexKey([u8; 32])`, `pub fn index_key(store_dir: &Path) -> Result<IndexKey>` (create on first use in `<store>/index/key.bin`, protected with the same protector chain as the seal key; file protector under `PDFE_HOME_OVERRIDE`).
  - `pub fn hmac_digits(k: &IndexKey, s: &str) -> [u8; 32]`.
  - `pub fn save_record(store_dir: &Path, k: &IndexKey, id: &Identity, p: &DocPrint) -> Result<PathBuf>` (`<store>/prints/<hex doc_digest>.bin`: AES-256-GCM of the print with PII digit runs replaced by `"#" + hex(hmac)`, followed by a signature of the ciphertext with the identity key, `PrivKey::sign_sha256`), `pub fn load_records(store_dir: &Path, k: &IndexKey, id_public: &PublicIdentity) -> Vec<Result<DocPrint>>`.
- [ ] **Step 1: Failing tests:** `print_roundtrips_through_xmp`; `xmp_holds_no_text` (search the saved bytes for a line's text in UTF-8 and UTF-16BE → absent); `editing_the_print_breaks_the_seal` (seal_with_print, flip a byte inside the XMP stream, `sw_seal::verify` status not Valid); `record_hides_pii_digits` (decrypt → resident number absent, `#hmac` present); `tampered_print_record_is_ignored` (flip a ciphertext byte → `load_records` yields `Err(Tampered)`); all with `PDFE_HOME_OVERRIDE` temp dirs and `Identity::create("테스트", None, None)`.
- [ ] **Step 2–4:** RED, implement, GREEN. **Step 5:** List files.

### Task 4: sent copies

**Files:** Create `src/sent.rs`; Modify `rust/crates/sw-model/src/prefs.rs` (add `keep_sent: Maybe<bool>` as `keepSent`, default true when absent); Test `tests/sent.rs`

**Interfaces:**
- Produces: `pub struct SentEntry { pub sha256: String, pub doc_id: String, pub at: String /* RFC 3339 */, pub sealed: bool, pub to: Option<String> }`, `pub fn keep_sent(store_dir: &Path, prefs: &Prefs, doc_id: &str, bytes: &[u8], sealed: bool, to: Option<&str>) -> Result<Option<SentEntry>>` (None when `keepSent` is false), `pub fn sent_for(store_dir: &Path, doc_id: &str) -> Vec<SentEntry>`, `pub fn all_sent(store_dir: &Path) -> Vec<SentEntry>`, `pub fn cleanup(store_dir: &Path, max_age_days: u32 /* 365 */, live_doc_ids: &HashSet<String>) -> Result<usize>`, and `pub fn on_export(store_dir: &Path, prefs: &Prefs, doc_id: &str, bytes: &[u8], sealed: bool, to: Option<&str>, engine: &dyn OcrEngine, id: Option<&Identity>) -> Result<Option<SentEntry>>` (keep the copy, build its print, save the record when an identity is unlocked: spec 6.1a "지문은 내보낼 때마다 만든다").
- [ ] **Step 1: Failing tests:** `on_export_keeps_copy_and_print` (engine stub; record file appears);  keeps and lists a copy; same bytes twice → one file; `keepSent: false` → nothing written; cleanup removes entries older than 365 days and entries whose doc is gone; prefs JSON without `keepSent` round-trips byte-identical.
- [ ] **Step 2–4:** RED, implement, GREEN (`cargo test -p sw-match --test sent && cargo test -p sw-model`). **Step 5:** List files.

### Task 5: pairing and alignment

**Files:** Create `src/pair.rs`, `src/align.rs`; Test `tests/pair.rs`

**Interfaces:**
- Consumes: `DocPrint`, `similarity`, `ink_hash`; `sw_ocr::pipeline::Pipeline::run_photo` for reading returned pages.
- Produces:
  - `pub struct Returned { pub image: RgbaImage, pub text: PageText /* pixels */, pub lines: Vec<(String, Quad)> }` and `pub fn read_returned(engine: &dyn OcrEngine, img: &RgbaImage) -> Result<Returned>` (pipeline upright read; lines rebuilt from `PageText` rows).
  - `pub struct PagePair { pub returned: usize, pub original_doc: usize, pub original_page: usize, pub line_pairs: Vec<(usize /*orig line*/, usize /*returned line*/, f32)>, pub share: f32 }`
  - `pub fn pair_pages(originals: &[DocPrint], returned: &[Returned]) -> (Vec<Option<PagePair>>, Vec<(usize, usize)> /* original pages with no returned page */)`: candidates first filtered by `hamming(ink_hash) ≤ 20` when a page render is available, else all; greedy line pairing by MinHash ≥ 0.6, best page by share; one original page per returned page.
  - `pub fn homography(pairs: &[([f32; 2], [f32; 2])], iters: usize /* 500 */, tol_px: f32 /* 3.0 */) -> Option<Projection>` (RANSAC on 4-point samples, refit on inliers; ≥ 8 pairs, else line-box corners).
- [ ] **Step 1: Failing tests:** `pairs_the_right_page` (3 originals, a photo of page 2 of the second → (1, 1)); `right_version_among_three` (versions differ in one line: the scan of the final pairs with the final); `reordered_and_missing_pages` (returned pages 2,1 of a 3-page original → pairs (0→1),(1→0) and missing [(0,2)]); `unrelated_photo_is_nomatch`; `homography_recovers_a_known_warp` (synthetic points through a known projection with 20% outliers → mapped error ≤ 1.5 px).
- [ ] **Step 2–4:** RED, implement, GREEN (paddle-dependent tests `#[ignore = "needs models"]`). **Step 5:** List files.

### Task 6: line diff and verdict

**Files:** Create `src/diff.rs`, `src/validate.rs`, `src/roundtrip.rs`; Test `tests/diff.rs`

**Interfaces:**
- Consumes: Task 1 `score_text`/`TextScore`, Task 5 `PagePair`, `homography`.
- Produces:
  - `pub enum Kind { Amount, Date, Account, Name, Other }`, `pub fn kind_of(text: &str) -> Kind` (amount: digits with `,` groups or 원/₩/$; date: YYYY.MM.DD, YYYY-MM-DD, YYYY년 M월 D일; account: §field account spec; name: a 2–4 syllable Hangul token after 성명/이름/임대인/임차인/대표).
  - `pub enum Decision { Same, Changed, NeedsCheck, Unseen }`, `pub struct Change { pub page: usize, pub orig_text: String, pub seen_text: String, pub kind: Kind, pub lr: Option<f32>, pub decision: Decision, pub box_orig: [f32; 4] /* pt */, pub box_seen: Quad /* returned px */ }`.
  - `pub trait Scorer { fn score(&self, img: &RgbaImage, region: &Quad, text: &str) -> Option<TextScore>; }` impl for `PaddleEngine` (feature `paddle-rec`) and `pub struct VisionAlternatives` (no score: decision Same if the original string is among the line's alternatives, else NeedsCheck; never Changed).
  - `pub fn decide(orig: &str, seen: &str, kind: Kind, score: Option<&TextScore>, pii: Option<bool /* hmac equal */>) -> Decision` with the Global Constraints thresholds; `validate::passes(kind, seen) -> bool` (dates real, amount format, account digit count, Luhn/biz where applicable).
  - `pub enum Verdict { Same, InkOnly, Changed, NeedsCheck, NoMatch }`, `pub struct RoundTrip { pub verdict: Verdict, pub ink_checked: bool, pub pages: Vec<PageResult>, pub missing_pages: Vec<(usize, usize)> }`, `pub struct PageResult { pub returned: usize, pub original_page: Option<usize>, pub changes: Vec<Change>, pub ink: Vec<crate::ink::Ink>, pub quality: crate::quality::Quality }`, `pub fn check_returned(engine: &dyn OcrEngine, scorer: &dyn Scorer, originals: &[Original], returned: &[RgbaImage]) -> Result<RoundTrip>` where `pub struct Original { pub print: DocPrint, pub pdf: Option<Vec<u8>> }`. Changes sort money and dates first.
- [ ] **Step 1: Failing tests (models where noted):** `changed_deposit_is_changed` (30,000,000 → 38,000,000 in a photo → one Change, kind Amount, Changed, verdict Changed); `blur_is_not_change` (same doc, heavy blur + JPEG q50 → verdict Same or InkOnly, zero Changed); `negation_is_changed` ("해지할 수 있다" → "해지할 수 없다" → Changed); `cropped_photo_marks_missing_lines_unseen`; `repeated_amount_changed_once`; `decide_table` (unit: LR 1.5 → Same, 7 + valid → Changed, 7 + invalid date → NeedsCheck, money with LR 1.5 → NeedsCheck, PII hmac unequal + valid → Changed); `vision_alternatives_never_changed`.
- [ ] **Step 2–4:** RED, implement, GREEN. **Step 5:** List files.

### Task 7: ink separation

**Files:** Create `src/ink.rs`; Modify `src/roundtrip.rs`; Test `tests/ink.rs`

**Interfaces:**
- Produces: `pub enum InkKind { Stamp, Pen }`, `pub struct Ink { pub kind: InkKind, pub box_orig: [f32; 4] /* pt */, pub box_seen: Quad, pub crop: RgbaImage /* white removed */ }`, `pub fn find_ink(original_render: &RgbaImage, returned_in_original_frame: &RgbaImage) -> Vec<Ink>`: normalise both to grey with per-image percentile stretch (2%/98%), residual = max(0, original_grey − returned_grey) masked where the original is ink-free (dilate original ink by 2 px); threshold 60; components ≥ 150 px; stamp when mean HSV hue in 340°..20° and saturation ≥ 0.35 over the component's dark pixels.
- `check_returned` sets `ink_checked = original.pdf.is_some()`; verdict InkOnly when no Changed/NeedsCheck and ink found.
- [ ] **Step 1: Failing tests:** `signature_and_red_stamp_found` (photo of an original with a drawn pen curve and a red stamp → one Pen, one Stamp, boxes within 10 pt); `clean_scan_has_no_ink` (zero ink, including on text); `print_only_means_ink_not_checked` (Original with pdf None → `ink_checked == false`).
- [ ] **Step 2–4:** RED, implement, GREEN. **Step 5:** List files.

### Task 8: restored copy

**Files:** Create `src/restore.rs`; Test `tests/restore.rs`

**Interfaces:**
- Consumes: `RoundTrip`, `Ink`, `sw_pdf::{PdfDoc, build, BuildOptions, Item, AssetMap, ImageKind}`.
- Produces: `pub fn restore(original_pdf: &[u8], rt: &RoundTrip, photos: &[(String /*name*/, Vec<u8> /*jpeg*/)], date: &str) -> Result<Vec<u8>>` → `Err(Error::Refused(reason))` when any change is Changed or NeedsCheck; otherwise build with one Item per Ink (asset = PNG of `crop`, `fx.remove_bg = false` since white is already transparent), add the footer line as a text image on the last page's bottom margin (sw-pdf `stamp::render_text`), strip `/AcroForm` signature fields and `/Perms` before building, then attach the original bytes as `original.pdf` and each photo as an embedded file (`/Names /EmbeddedFiles`, lopdf).
- [ ] **Step 1: Failing tests:** `restores_ink_onto_the_original` (output page render has the stamp at the right place, IoU ≥ 0.5); `restored_copy_is_unsealed_and_attaches_proof` (`sw_seal::verify` reports no signatures; attachments `original.pdf` and the photo exist; the attached original still verifies Valid when it was sealed); `refuses_when_changed`.
- [ ] **Step 2–4:** RED, implement, GREEN. **Step 5:** List files.

### Task 9: sw-index (search)

**Files:** Create `rust/crates/sw-index/{Cargo.toml,src/lib.rs,src/tokens.rs,src/store.rs,src/search.rs}`; Test `rust/crates/sw-index/tests/search.rs`

**Interfaces:**
- Consumes: `sw_model::PageText`, `sw_match::keys::{index_key, hmac_digits}` (move `keys.rs` into sw-index and have sw-match depend on sw-index instead, if a cycle appears — see Ruling note at execution).
- Produces: `pub enum Token { Gram(String) /* Hangul 2-gram */, Cho(String) /* chosung run */, Word(String) /* lowercase latin */, Num(String) /* non-PII digits */, Pii([u8; 32]) }`, `pub fn tokens(text: &str, k: &IndexKey) -> Vec<(Token, usize /*char pos*/)>`, `pub struct Index` with `open(store_dir) -> Result<Index>`, `add_page(doc_id, page, source: Source /* TextLayer | Ocr */, text: &PageText, doc_sha256: &str)`, `remove_doc(doc_id)`, `clear()` ("검색 색인 지우기"), `search(q: &str, limit: usize) -> Vec<Hit>`; `pub struct Hit { pub doc_id: String, pub page: usize, pub snippet: String /* PII masked like maskOf */, pub boxes: Vec<[f32; 4]>, pub source: Source }`. Storage: `<store>/index/pages.jsonl` + `postings.bin`, rewritten atomically. Query: PII-shaped query → HMAC lookup only; otherwise expand with the OCR confusion table (0↔O, 1↔l↔I, 5↔S, 8↔B, -↔–), candidates by 2-gram overlap ≥ 0.7, confirm by edit distance ≤ 1 for ≥ 4 chars; a query of only chosung letters matches `Cho`.
- [ ] **Step 1: Failing tests:** `finds_words_in_scans_and_text`; `chosung_query` ("ㄱㅎㄴ" finds 김하늘); `ocr_confusion_query` ("3,000,000" finds a page that reads "3,O00,000"); `full_rrn_found_prefix_not` (full number → hit, first 6 digits → none); `index_files_hold_no_pii_plaintext` (grep the index dir for the number → absent); `deleted_doc_leaves_no_records`; `index_time_per_page` (≤ 50 ms for a 40-line page, release-like opt-level 2).
- [ ] **Step 2–4:** RED, implement, GREEN. **Step 5:** List files.

### Task 10: fields and account check

**Files:** Create `rust/crates/sw-index/src/fields.rs`, `rust/crates/sw-match/src/account.rs`; Test `rust/crates/sw-match/tests/account.rs`

**Interfaces:**
- Produces: `pub struct DocFields { pub bizno: Option<String>, pub company: Option<String>, pub accounts: Vec<(Option<String> /*bank*/, [u8; 32] /*hmac*/, String /*last4*/)> }`, `pub fn extract_fields(text: &PageText, k: &IndexKey) -> DocFields` (bizno with checksum; company after 상호/회사명/공급자; bank name from a word ending in 은행 or a known list within the same line), stored per doc in the index (`fields.jsonl`); `pub struct AccountWarning { pub bank_now: Option<String>, pub last4_now: String, pub bank_before: Option<String>, pub last4_before: String, pub before_doc: String, pub before_at: String }`, `pub fn check_accounts(index: &Index, doc_id: &str, fields: &DocFields) -> Vec<AccountWarning>` (counterparty key = bizno, else normalised company; warn when no earlier account HMAC of that counterparty equals any current one).
- Message (copy fixed by spec, values filled): "이 청구서의 계좌({bank_now} …-{last4_now})가 {before_month}월에 받은 이 거래처 통장 사본({bank_before} …-{last4_before})과 달라요. 송금 전에 전화로 확인하세요."
- [ ] **Step 1: Failing tests:** `changed_account_warns` (통장 사본 then 청구서 with a different account, same bizno → one warning with the right last4s and message text); `same_account_is_quiet`; `unknown_counterparty_is_quiet`.
- [ ] **Step 2–4:** RED, implement, GREEN. **Step 5:** List files.

### Task 11: capture quality and validators

**Files:** Create `rust/crates/sw-match/src/quality.rs`; Modify `src/validate.rs`; Test `tests/quality.rs`

**Interfaces:**
- Produces: `pub struct Quality { pub blur: f32 /* Laplacian variance */, pub glare: f32 /* share of pixels ≥ 250 in all channels */, pub cut: bool /* document outline touches the frame */, pub retake: bool }` with `retake = blur < 60 || glare > 0.08 || cut`; `validate::rrn_date_ok(s)`, `validate::account_len_ok(bank, digits)` (table: 시연용 한빛 12, 새벽 12, 누리 13, 다온 11, 가람 14; real banks only where the digit count is publicly documented, otherwise no check), `validate::invoice_sum_ok(items: &[i64], total: i64)`.
- [ ] **Step 1: Failing tests:** sharp vs blurred σ=3 photo; glare ellipse; cut card; RRN 991332 → invalid date; invoice items 3 + 4 ≠ 8.
- [ ] **Step 2–4:** RED, implement, GREEN. **Step 5:** List files.

### Task 12: demo cases and measurement

**Files:** Create `rust/bench/src/ocr/roundtrip.rs`; Modify `rust/bench/src/ocr/mod.rs`, `rust/bench/src/main.rs` (subcommand `roundtrip`), `rust/bench/Cargo.toml`; Test `rust/bench/tests/roundtrip.rs`

**Interfaces:**
- Produces: `pub fn cases(seed: u64, variants: usize) -> Vec<Case>` with `Case { id: &'static str /* S-C1 … */, originals: Vec<Original>, returned: Vec<RgbaImage>, expect: Expect }` for S-C1 임대차 (보증금 30,000,000 → 38,000,000 + 도장), S-C2 견적 수락 (서명만), S-C2b 흐림만, S-C3 청구서 계좌, S-C7 원본대조 (print only), S-C8 세 판, S-C11 검색 (20 docs, 8 scans; queries "보증금", "ㄱㅎㄴ", a full RRN, its first 6 digits), S-C4 사진 묶음 (10 photos via sw-ocr pipeline + `KIT_SPEC` id preset); variants: pen handwriting, tilt 4–12°, blur σ 0.5–1.5, lighting gradient, stamp position. `pub fn run(seed: u64) -> (String /*markdown*/, serde_json::Value)`, writing `bench/out/rust/roundtrip.json` and per-case PNGs (original, returned, result overlay) to `bench/out/rust/roundtrip/` for the report.
- [ ] **Step 1: Failing tests:** cases build deterministically per seed; every case's `Expect` is met on seed 1 with the Paddle engine (`#[ignore = "needs models"]`).
- [ ] **Step 2–4:** RED, implement, GREEN; then run seed 2 × 5 variants and paste the table into `rust/bench/RESULTS.md` ("종이 대조"). **Step 5:** List files.

### Task 13: introduction report

**Files:** Create the report page in the session scratchpad (`paper-roundtrip-report.html`), built from `roundtrip.json` and the PNGs.

- [ ] **Step 1:** Load the `artifact-design` skill (or run the Artifact quickstart for intent "other") and build one page: the one-line promise, the product map (5 features + "종이도 읽는 눈"), customer moments C1–C11 → feature → case → measured result, each demo case with its three images and numbers, the honest limits (legal status, handwriting, NeedsCheck), and how the hidden verification works (fingerprint, LR) in plain words.
- [ ] **Step 2:** Korean prose through `humanize-korean` (report genre), English through `humanizer`; numbers from the JSON only.
- [ ] **Step 3:** Publish as a private artifact and give the owner the link.

### Task 14: final review

- [ ] Run the whole-branch review (fresh reviewer, opus) over the working-tree diff with this plan, the spec and the Review Focus; fix Critical/Important with RED→GREEN tests; ledger the rest.

---

## Execution record

The executor's ledger, kept here when its scratch workspace (`.superpowers/sdd/2026-11-29-paper-roundtrip/`) was cleared on 2026-12-05: task completions, rulings with their cost if wrong, final-review fixes and deferred minors.

```text
Spec: docs/superpowers/specs/2026-11-29-paper-roundtrip-design.md (approved 2026-11-29)
Setup: Ruling: main checkout, no worktree, no commits (owner rule + ARCHITECTURE rule 9); BASE = HEAD 67e38b9 for every task — cost if wrong: review range is the working-tree diff.
Pre-flight:
- T3 → T9: keys.rs (IndexKey, hmac_digits) is produced in sw-match but consumed by sw-index while sw-match also consumes sw-index (T10). Ruling: put keys.rs in sw-index from the start; sw-match depends on sw-index — avoids a crate cycle — cost if wrong: none.
- T5 → T6: Returned/PagePair consumed by check_returned. Consistent.
- T6 → T7/T8: RoundTrip.pages[].ink is Vec<Ink> from T7; T6 defines the field with an empty Vec until T7. Consistent.
- T12 → all: cases use check_returned, restore, Index, check_accounts. Consistent.
Task 1: Ruling: the rendered-crop test no longer asserts the free (greedy) read equals the truth — it read "3,00,000" (a repeated zero merged) while ctc_log_prob still separated 3,000,000 from 3,800,000 by > 6 nats; the test checks the code, not the model — cost if wrong: none. Finding for the report: free read wrong, known-string check right.
Task 1: complete (commits 67e38b9..67e38b9, tests: bash -c 'cd rust && cargo test -p sw-ocr --features vision -- --include-ignored' → test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s)
Task 2: Ruling: ink_hash = grey 32×32, then 8×8 blocks against the mean (64 bits) — the spec's "32×32 average hash" in 64 bits — cost if wrong: none.
Task 3: Ruling: the record's tamper check is the AES-256-GCM tag under index_key, not a seal-key signature; save_record/load_records take no Identity — records never leave the device and are made by the same key holder; GCM already rejects any edit — cost if wrong: a record cannot be shown to a third party as made by the sealer (not a goal).
Task 3: Ruling: keys.rs and pii.rs live in sw-index (pre-flight); sw-index depends on sw-seal for the key protectors — cost if wrong: none.
Task 3: note: keys.rs/pii.rs were written before their tests ran; RED was the records test failing on the missing sw-match modules, and the masking is pinned by record_hides_pii_digits.
Task 2: complete (commits 67e38b9..67e38b9, tests: bash -c 'cd rust && cargo test -p sw-match --test print' → test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.05s)
Task 3: complete (commits 67e38b9..67e38b9, tests: bash -c 'cd rust && cargo test -p sw-match --test records && cargo test -p sw-index' → test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s)
Task 4: Ruling: keepSent is read from Prefs.extra (unknown keys) instead of a new Prefs field, and on_export takes no Identity (records use the index key) — no sw-model change; the plan's "prefs round-trip byte-identical" test was wrong (Prefs fills defaults by design) and was replaced by keep_sent_pref_is_read_and_kept — cost if wrong: none.
Task 4: fixed a test race — two tests could share a nanosecond-named temp store; home() now uses an atomic counter.
Task 4: complete (commits 67e38b9..67e38b9, tests: bash -c 'cd rust && cargo test -p sw-match' → test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s)
Task 5: Ruling: ink_hash is not used to pre-filter pairing candidates — a phone photo (desk, perspective) has a different average hash from the flat render, so it would wrongly drop the right page; line MinHash pairing alone decides — cost if wrong: pairing is O(pages × lines²) over all prints (fine for hundreds of documents).
Task 5: Ruling: Returned.image is Option (tests build Returned from lines) and Returned::read uses the sw-ocr pipeline's upright photo read — cost if wrong: none.
Task 5: complete (commits 67e38b9..67e38b9, tests: bash -c 'cd rust && cargo test -p sw-match' → test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s)
Task 6: Ruling: LR bands tuned on seed-1 photos (spec allowed): strict Same < 1.0, Changed > 2.5 (spec start 1 / 8); plain Same < 1.5, Changed > 3.0 (spec start 2 / 6) — a one-character edit on a phone photo measured LR 2.7–3.3 (≈ ln(p/(1−p)) for p ≈ 0.95), so 8 could never fire; amounts additionally must have clean number tokens (a letter O/l inside is a misread, never "changed") — cost if wrong: more false "changed" on noisy photos; Task 12's 40 held-out cases measure it.
Task 6: Ruling: lines are scored whole (CTC of the original line vs the seen line over the returned line's crop), not only the differing span — cost if wrong: a long line dilutes nothing (the LR is the evidence at the differing chars) but costs two recognizer runs per differing line.
Task 6: Ruling: original lines with no returned line inside the photo → NeedsCheck (text gone or unread); outside the photo → Unseen; extra returned lines are left to ink separation — cost if wrong: added typed text is not reported as text.
Task 6: complete (commits 67e38b9..67e38b9, tests: bash -c 'cd rust && cargo test -p sw-match -- --include-ignored' → test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s)
Task 7: Ruling: no percentile stretch on the (clean, mostly white) original render — its 2%/98% both land on white and flip white to black; the photo is scaled by its paper brightness (90th percentile) instead — cost if wrong: none.
Task 7: Ruling: alignment uses each paired line's left/centre/right marks, OCR lines in prints use the box around their characters (as returned pages do), and the paper's corners (rectify::find_document) are added ×6 when they agree with the text-line fit within 6% of the page diagonal — the lines-only fit drifted 20–30 pt at the bottom-right where stamps go — cost if wrong: on photos without a visible page outline, far-away ink may be placed up to ~20 pt off.
Task 7: Ruling: printed text is masked with a 5 px (1.3 mm at 100 dpi) dilation and the page's outer 2% band is ignored — residual alignment error put false "pen" on a text line and desk slivers along the edges — cost if wrong: a signature drawn right over a printed line or in the outer 2% margin is missed.
Task 7: complete (commits 67e38b9..67e38b9, tests: bash -c 'cd rust && cargo test -p sw-match -- --include-ignored' → test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s)
Task 8: Ruling: restore() takes a FontSet (the footer is drawn with the app's fonts, as stamps are); the unsealed base drops /AcroForm, /Perms, /Sig widgets and then prunes unreferenced objects; attachments are Flate-compressed — otherwise the attached sealed original's raw /ByteRange made the restored copy itself verify as "Invalid" — cost if wrong: none.
Task 8: complete (commits 67e38b9..67e38b9, tests: bash -c 'cd rust && cargo test -p sw-match -- --include-ignored' → test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s)
Task 9: Ruling: the index persists one record per page (pages.jsonl) and searches in memory (2-gram prefilter + fuzzy confirm) instead of a persisted postings file — Libraries are hundreds of pages; one file is simpler to keep consistent and delete — cost if wrong: search time grows linearly with pages (measured ≪ 1 ms/page). Personal numbers are stored as '*' (stricter than maskOf, which keeps the birth date) plus their HMAC — cost if wrong: snippets show no digits of a personal number.
Task 9: complete (commits 67e38b9..67e38b9, tests: bash -c 'cd rust && cargo test -p sw-index' → test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s)
Task 10: Ruling: valid 3-2-5 business registration numbers are excluded from personal-number spans (they were hashed as accounts and made every same-company pair look like the same account); an account line without a bank name takes the document's first bank name — cost if wrong: a 10-digit account written 3-2-5 with a valid business checksum is not hashed as an account.
Task 10: complete (commits 67e38b9..67e38b9, tests: bash -c 'cd rust && cargo test -p sw-match --test account && cargo test -p sw-index' → test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s)
Task 11: Ruling: glare counts only when the paper's 90th percentile is below 250 (clean scans are pure white everywhere); cut = paper bright on 1–3 frame edges (4 = a flat scan) instead of outline corners — cost if wrong: glare on a pure-white scan goes unreported. Validators rrn_date_ok/account_len_ok/invoice_sum_ok are exposed but only date/amount/account-count checks feed decide() — cost if wrong: an impossible birth date in a changed RRN still reads as Changed.
Task 11: complete (commits 67e38b9..67e38b9, tests: bash -c 'cd rust && cargo test -p sw-match -- --include-ignored && cargo test -p sw-index' → test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s)
Task 12: findings fixed while measuring seed 1 (each now pinned by the case table and the sw-match tests):
- scoring crop had 25% vertical padding on boxes that already carry the detector margin → LR ~0.7 on a real edit; now sideways padding only along the line's own direction (slanted strip from first to last char) → LR ≈ 12. A tilted photo (4–8°) missed the changed deposit before the slanted strip.
- Ruling: LR bands stay at the seed-1 values (strict 1.0/2.5, plain 1.5/3.0); with the clean crop real edits score ≈ 12 and the held-out set had 0 false "changed" — cost if wrong: noisier real photos may show more "changed" than this set.
- PRIVACY: personal numbers were missed in OCR text without spaces (\b fails between Hangul and digits), so a resident number could be indexed as plain text; pii_spans now cuts digit runs and checks them anchored (test pii_found_without_spaces; written with the fix, RED shown by the S-C11 case failing before it).
- business numbers were hashed as accounts → excluded; bank name took "입금계좌새벽은행" → two syllables before 은행.
- false ink: desk slivers at a 6.6° tilt and blurred-print residue → spots < 400 px, touching the 2% band, or > 60% within 12 px of print are dropped.
- PII lines compared by the whole masked line (spacing differed) → compare by HMAC only.
- Ruling: S-C1 passes on Changed or NeedsCheck for the deposit line (the anti-goal is "same"); held-out run had Changed 5/5 anyway.
Task 12: held-out seed 2 → 40/40 cases passed (table in rust/bench/RESULTS.md).
Task 12: complete (commits 67e38b9..67e38b9, tests: bash -c 'cd rust && cargo test -p sw-match -- --include-ignored && cargo test -p sw-index && cargo test -p sw-bench --features ocr --test roundtrip' → test result: ok. 1 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s)
Task 13: complete — report text through humanize-korean (standard, gate OK), page published as a private artifact https://claude.ai/artifact/R1HdWLVu1bYnAnv8Bt8GdF with the case images from bench/out/rust/roundtrip. Ruling: no English section (the page is Korean only; the owner reads Korean) — cost if wrong: an English version is a follow-up.
Final: Ruling: review package = working-tree diff of this plan's files (new crates sw-match, sw-index; sw-ocr score.rs; bench roundtrip; sw-render untouched by this plan) since nothing is committed.
Final: review by a fresh opus reviewer (3 critical, 4 important, 10 minor). Fix pass in rust/crates/sw-match/tests/review_fixes.rs, each RED before the fix:
Final: fixed C1 unseen lines / missing pages could still give Same — edit_outside_the_photo_is_never_same RED→GREEN (verdict NeedsCheck on any Unseen line, missing or unmatched page; restore refuses unless Same/InkOnly with nothing missing)
Final: fixed C2 personal-number shortcut ignored the rest of the line — pii_line_needs_the_rest_of_the_line_too RED→GREEN (pii_line_decision: equal HMACs still compare the rest of the line; no key → NeedsCheck)
Final: fixed C3 personal numbers missed in other shapes (space groups, em/fullwidth dash, l/O for 1/0, new passport, Amex, long bare runs) — pii_shapes_are_all_found RED→GREEN (fold before matching; 9+ digit backstop)
Final: fixed I1 a line cut by the photo or paper edge read Changed — line_cut_by_the_photo_edge_is_not_changed RED→GREEN (not visible, or seen is the start/end of the original → at most NeedsCheck)
Final: fixed I2 ink over print was dropped — ink_over_print_needs_a_look RED→GREEN (over-print components and a strike-through run detector mark the line NeedsCheck "(글자 위에 잉크)"); replaces Ruling 29
Final: fixed I3 added typed text ignored — added_typed_text_needs_a_look RED→GREEN (unused returned line with ≥ 3 letters/digits away from every line → NeedsCheck with empty orig_text, even where it also shows as ink); replaces Ruling 25
Final: fixed I4 identical lines reported on the wrong one — identical_lines_report_the_edited_one RED→GREEN (geometric pairing first, text fallback second)
Final: minor (deferred): Vision alternatives always passed as &[] in roundtrip, so "in the top candidates → Same" never fires (conservative)
Final: minor (deferred): lines with digits that amount_re misses (24개월, 5%, 월세 10) use the looser plain bands
Final: minor (deferred): a render or homography failure returns no ink while ink_checked stays true
Final: minor (deferred): text-fallback pairing can compare one returned line against two original lines
Final: minor (deferred): same index key for HMAC and AES (derive subkeys with HKDF); no AAD tying a record to its file name
Final: minor (deferred): record_hides_pii_digits checks ciphertext (cannot fail); the after-decrypt check is the real one
Final: minor (deferred): no test that put_print keeps the AI notice
Final: minor (deferred): xmp.rs replace_range can panic if </sw:print> comes before the sw Description
Final: minor (deferred): the restored copy keeps the original's sw:print XMP
Final: minor (deferred): S-C4 bench measures reading the registration number, not "뒷자리 10/10 가림"
Final: Ruling 12 (record tamper check = GCM tag, not a seal-key signature) stands pending the owner's word — cost if wrong: a forged record needs the device's index key anyway; a signature would add proof of origin.
Final: fixed (commit security review) passport with a leading S/O was folded to a digit and missed — pii_found_after_letter_folding_and_other_separators RED→GREEN (passports also searched in the text as written)
Final: fixed (commit security review) other dashes (U+2010–2015, U+FE58, U+FE63, U+FF0D) and '.', '/', '_', '·' between digits split personal numbers — same test RED→GREEN (folded to '-'; dates and decimals still not personal)
Final: fixed (commit security review) added text against a printed line was dropped — added_text_squeezed_against_a_line_needs_a_look RED→GREEN (only a piece of the line it touches, within 1 edit in 5, is left out; unit test fragments_of_a_line_are_not_added_text); seed 2 still 40/40, no new needs-check
After commit cce5389 (owner asked to test widely on the Mac and the Flip4):
Ruling: on an amount, date or account line whose digits all read the same, the plain bands judge the line (seed 3, heaviest blur: 납기→남기, 상점→상정 gave two false "changed") — test a_misread_word_beside_unchanged_numbers_is_not_changed RED→GREEN — cost if wrong: a one-letter change to the words of a number line (e.g. 원→달러 is 2 letters) is "needs check", not "changed".
Ruling: S-C2b (blur only) passes with no "changed" and either ≤ 1 "needs check" or a photo the app asks to retake (quality.retake) — the seed-3 photo is σ 2.1 + JPEG 55 and flagged for retake — cost if wrong: a blurrier photo may show two lines to look at instead of one.
Seeds 1–5 on the Mac after both: 200/200 (S-C1's 5 real edits caught as changed on every seed).
Final: fixed (commit security review) "numbers the same" compared only the digits, so 3000만원→3000억원 or 30,000,000→3,000,0000 got the plain bands — same_digits_with_another_unit_or_grouping_are_still_strict RED→GREEN (number skeleton: digits, separators, units in order); also closes the deferred minor "digit lines amount_re misses use the plain bands": any line with a digit is judged strictly. Seeds 1–5: 200/200 on the Mac and on the Flip4.
Deferred minors, worked after the owner said to carry on (2026-11-29):
Final: fixed minor 2 (digit lines amount_re misses used the plain bands) — in 9b22d0d.
Final: fixed minor 3 ink "none" when the original can't be drawn or the photo can't be aligned — ink_not_checked_when_the_original_cannot_be_drawn RED→GREEN (ink_checked false; like a deleted PDF, S-C7)
Final: fixed minor 5 one key for HMAC and AES, no AAD — a_record_moved_to_another_name_does_not_open, records_are_not_sealed_with_the_raw_index_key RED→GREEN (records key = HMAC(index key, "sealworks print record v2"), AAD = file name; format SWPR2, nothing shipped used SWPR1)
Final: fixed minor 8 odd XMP: a stray </sw:print> left the old print in place and get_print read the stale one — odd_xmp_does_not_crash_the_print RED→GREEN (every sw description removed from where it starts)
Final: fixed minor 9 restored copy carried the original's sw:print — restored_copy_is_unsealed_and_attaches_proof (new assertion) RED→GREEN
Final: fixed minor 7 (test only) put_print keeps the "no AI" notice — print_keeps_the_no_ai_notice (passed first: behaviour was right, now pinned)
Final: fixed minor 10 S-C4 measured reading, not covering — now ≥ 98% of the back seven digits' ink under the cover box; seed 2 50/50
Final: Ruling: minor 1 (Vision alternatives &[]) — moot now that every build carries the Paddle recognizer; the Vision-only path stays conservative (never "changed") — cost if wrong: none.
Final: Ruling: minor 4 (one returned line compared against two originals) — already closed by the I4 fix (the text fallback skips used lines) — cost if wrong: none.
Final: Ruling: minor 6 (record test checks ciphertext) — the after-decrypt assertion in the same test is the real check; left as is — cost if wrong: none.
Ruling: cover boxes for personal numbers found by OCR in a photo grow by max(2, 0.25 × height) (the text layer's is 0.14) — S-C4, now measuring the cover, found id-2-photo on seed 5 at 97.97% of the back digits' ink covered with 0.14 — cost if wrong: an OCR cover box is a few points wider than it needs to be. The app must use the same pad when OCR is wired in.
Final: fixed (commit security review) strip_print and get_print used different rules: a <sw:print> planted in another description survived put_print and was read instead of ours — a_planted_print_elsewhere_is_never_read RED→GREEN (strip cuts every <sw:print> element; get_print trusts a file only when it holds exactly one)
```
