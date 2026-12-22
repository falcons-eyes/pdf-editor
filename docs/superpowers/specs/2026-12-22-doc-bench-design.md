# Document benchmark: measure on real documents, then improve — design, 2026-12-22

Owner's request: he collected about 1,400 real PDFs. Measure how well Sealworks understands documents on the device,
improve what the numbers show is weak, and look into parsers that read a whole page at once.

## Privacy, before anything else
The documents stay on this Mac, outside the repo (`~/datasets/docs-private`, `DOC_BENCH_DATA` to change). The source
folder is only read. File names become `<folder number>-<hash>`. The browser the bench drives refuses every address but
its own local server. The repo gets code, aggregate counts and made-up fixtures; never names, text, pictures or ids of
documents. Scripts print aggregates; an individual page is opened only to explain an error.

## Shared base (`tools/doc-bench/`)
- `index.mjs`: each page's text layer as the app reads it (`pageText`), with run geometry, picture share, invisible text.
- `split.py`: development and held-out (about 40 % of document groups in each folder). Near-duplicates (same bytes, half
  their text in common, or the same name but for dates and numbers) stay on one side. The split never changes once made.
- `run`: one command, one area or all, `--side dev|held`. Each area writes private details to `$DATA/out/<area>/` and
  aggregates to `tools/doc-bench/results/`.
- **Held-out rule**: thresholds, rules and models are chosen on development only. Held-out is scored for the baseline and
  for a finished candidate; its errors are never opened to design a fix. How often it was scored is reported.
- Averages are over documents, not only pages, with bootstrap 95 % intervals by document group, so that one 300-page
  report does not decide a result.

## 1. OCR
Truth: born-digital text layers that pass a trust check (mapped characters, few private-use or replacement characters,
little invisible text, no large picture, the drawn page agrees with the layer). A sample of pages, a few per document.
Pages are drawn as the app draws them for reading (300 dpi, long side at most 4096), both engines. A second, synthetic
condition degrades them as a scanner or a phone would. Text is matched by position, then scored: CER, WER, share of
digits-only tokens read exactly, share of lines missed. Reading order is scored apart so it does not count as misreading.
Splits: folder, script, letter size, table or not. Real scans have no truth layer: only a small hand-checked sample.

## 2. Paper finding
Synthetic photos: real pages warped into scenes with known corners (light, shadow, clutter, monitors, similar desks,
no paper at all). Reported as synthetic. The real-photo sets keep their own held-out parts and must not get worse.
Score: found share, mean IoU, share at IoU 0.9 and 0.95, corner error over the page's diagonal, false finds without paper.

## 3. Signing places and seals
Truth: signing places marked by hand on pages chosen without the app's detector. Score: places found, false places.
Existing stamps: first find out whether a detector exists.

## 4. Sensitive numbers
Truth: every digit group that could be one is listed by a deliberately loose pass that shares no code with the app, then
judged by reading its context. Recall is the first number, false positives per page the second. Three inputs: text layer,
OCR of the same pages drawn as pictures, and made-up numbers written into real page layouts for kinds the documents
hardly contain.

## 5. Whole-page parsers
Research from primary sources, then measure those that can run here on the same pages, with the same scorer. Words need
positions: for covering a number and for the searchable layer a parser without them can only add to the present pipeline.

## Keeping a change
Kept only if held-out improves by more than its interval's noise, no other area's held-out gets worse, and size and time
stay acceptable on the Android phone. Everything tried and dropped is listed in the report.
