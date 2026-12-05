# Split-number find Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Find a number that a narrow table cell wrapped onto two lines, on scanned and text-layer pages.

**Architecture:** A pass in `web/pdf-editor.html` after the usual `findInText` on a page: heads (a digit run cut
short by a separator) meet tails (a segment starting with a digit on the next row, starting no further right than
the head), joined by position and checked by `findInText` itself. Matches keep a box per piece.

**Tech Stack:** the page's JS; the test in `desktop/test/workflows-before-send.mjs` (Playwright, pdf-lib).

**Spec:** `docs/superpowers/specs/2026-12-05-split-number-find-design.md`

## Global Constraints

- A join is kept only when `findInText` finds a number spanning the join; a tail joins one head.
- Works for OCR pages (`F.ocr.quads`) and text-layer pages (`F.map`, `F.runs`), any page rotation.
- Matches found the usual way are unchanged, except numeric ones inside a joined number's pieces.

## Review Focus

- A date or amount ending in "." above an unrelated number: no join.
- A head whose cell neighbour to the right starts with a digit: that neighbour is not its tail.
- A page turned 90°: the same joins as upright.
- The back-half option on a split registration number covers only the tail.
- A text-layer page whose two pieces follow each other in the text: one match, two boxes.

---

### Task 1: Join split numbers by position

**Files:**
- Modify: `web/pdf-editor.html` (`findInPages`'s `take`; new `findSplit`, `charQuad`; export `findSplit` on `window.__pdfeSend`)
- Test: `desktop/test/workflows-before-send.mjs` (new section `splitNumbers`)

**Interfaces:**
- Produces: `findSplit(F, ocr, opts) -> [{ kind, text, part, pieces: [[a, b], ...] }]`, indices into `F.text`.

- [x] **Step 1: Write the failing tests** — `splitNumbers(page)`:
  - text layer (pdf-lib, `findInBytes`): "Resident no. 900101-" over "1234567" and "Phone 02-" over "123-4567" in a
    second cell: an rrn and a phone, two boxes each; "Mobile 010-" with "1234-5678" far to the right of it: no
    mobile; "Total 2026." over "1234567": nothing more.
  - OCR (`findSplit` on a laid-out `F`): the lease row ("주민등록번호 600507- 전화 010-" over "2849266" and
    "4923-6993") gives rrn 600507-2849266 and mobile 010-4923-6993, two pieces each; the same turned 90°;
    `back: true` gives the rrn's tail only.
- [x] **Step 2: Run** `node test/workflows-before-send.mjs --mode desktop` in `desktop/`. Expected: the new checks FAIL.
- [x] **Step 3: Implement** `charQuad(F, i, ocr)`, `findSplit(F, ocr, opts)`, and the merge in `take`.
- [x] **Step 4: Run** `node test/workflows-before-send.mjs` (both modes). Expected: all checks pass.
- [x] **Step 5: Commit**, then re-run the use-case corpus on the Mac and the Flip4.
