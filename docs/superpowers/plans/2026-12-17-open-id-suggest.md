# S5 열 때 식별번호 가리기 제안 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** When a PDF opens, announce registration, card and passport numbers in its text and offer to cover them.

**Architecture:** A delayed, token-guarded run of `findInPages` (no OCR) after `openPdfBytes`, next to
`scheduleHiddenScan`; a toast whose button opens `openFindReview` with the result. One pref, one checkbox in the find
dialog.

**Tech Stack:** `web/pdf-editor.html` (single page), Playwright workflow test `desktop/test/workflows-before-send.mjs`.

**Spec:** `docs/superpowers/specs/2026-12-17-open-id-suggest-design.md`

## Global Constraints

- Kinds announced at open: exactly `["rrn", "frn", "card", "passport"]`.
- No network, no OCR at open, no new permissions.
- Korean and English strings for every new text (`I18N` entries `[ko, en]`).
- Matched text stays in memory only; nothing new is stored but the boolean pref `findOnOpen`.

## Review Focus

1. Another document opens before the delayed run ends: no toast for the old one, and its result never reaches the new
   one's review.
2. A document reopened from the Library with its cover boxes restored: covered numbers don't count; all covered → no toast.
3. The person leaves for the Library before pressing the button: the toast goes with the document (`doc: true`).
4. Find and cover's dialog choices (`FIND.kinds`) are not changed by the suggestion.
5. Android native frame: the toast is mirrored like any other (existing `workflows-native-frame.mjs` stays green).

---

### Task 1: The suggestion at open

**Files:**
- Modify: `web/pdf-editor.html` (I18N near `find.*`; `openPdfBytes` next to `scheduleHiddenScan(bytes, { sample })`;
  the find section after `openFindReview`; `renderFindSetup`; `window.__pdfeSend`)
- Test: `desktop/test/workflows-before-send.mjs` (new section `openSuggest`, fixture `suggest.pdf`)

**Interfaces:**
- Produces: `const OPEN_KINDS = ["rrn", "frn", "card", "passport"]`; `const SUGGEST = { token, asked: Set<docKey>, last }`;
  `scheduleIdSuggest({ sample })`; `openSuggestReview(res)`; exported on `__pdfeSend` as `SUGGEST`, `OPEN_KINDS`.
- I18N: `open.ids` `["{list}을 찾았어요. 가릴까요?", "Found {list}. Cover them?"]` (list from `kindCounts`),
  `open.ids.cover` `["가리기", "Cover"]`, `find.onOpen` / `find.onOpen.d`.

- [ ] **Step 1: Write the failing test** `openSuggest(page, mode, home)` in workflows-before-send.mjs, run before
  "find and cover". Fixture `~/Documents/suggest.pdf`: page 1 with `Resident registration no. 900101-1234567`,
  `Card 4111 1111 1111 1111`, `Passport no. M12345678`, `Mobile 010-1234-5678`; page 2 with `Registration no. 850505-2345678`.
  Checks:
  - opening it shows within 5 s one toast matching `/Resident registration number: 2.*Card number: 1.*Passport number: 1.*Cover them\?/` and no mention of Mobile
  - its button opens `#dlg-find` in review with `FIND.res.matches` kinds exactly {rrn×2, card, passport}, all selected, in 가리기 mode
  - `FIND.kinds` is unchanged by it
  - after applying (`#find-apply`), leaving and reopening the same file: no suggestion toast (all covered)
  - `plain.pdf`: no suggestion toast after 2.5 s
  - an example (`openExample`-style sample): no suggestion toast
  - the dialog's `#find-onopen` unchecked → `S.prefs.findOnOpen === false`; reopening `personal.pdf` shows no suggestion;
    checking it again restores the pref
  - opening `suggest.pdf` then at once `plain.pdf`: no suggestion toast for either after 2.5 s
- [ ] **Step 2: Run it, watch it fail** — `node test/workflows-before-send.mjs --mode desktop` → the openSuggest checks FAIL (no toast).
- [ ] **Step 3: Implement** in pdf-editor.html: I18N; `scheduleIdSuggest` (900 ms after open, token checked after the
  wait and after `findInPages`; skip on sample, pref off, docKey already asked, view not editor; `findForDoc()` then
  drop `isCoveredIn` and `keptOnPurpose` matches; toast with `doc: true`, `ms: 12000`); `openSuggestReview` (setMode
  cover if needed, `openFindReview(res, { kinds: OPEN_KINDS, back: !!S.prefs.findBack, words: [] })`); the checkbox in
  `renderFindSetup` writing `S.prefs.findOnOpen` and `persistPrefs()`.
- [ ] **Step 4: Run it, watch it pass** — same command, all checks ok; then `--mode android`.
- [ ] **Step 5: Commit** `feat(find): offer to cover registration, card and passport numbers when a file opens (S5)`.

### Task 2: Whole suites

- [ ] Run every workflow test and `npm test` in desktop; native frame test included. Fix what S5 broke (e.g. tests that
  count toasts after opening a PDF with numbers). Commit fixes with the reason.
