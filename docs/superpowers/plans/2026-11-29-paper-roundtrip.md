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
