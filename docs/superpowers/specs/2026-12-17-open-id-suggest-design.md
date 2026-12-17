# S5: 열 때 식별번호 가리기 제안 (short design)

Approved 2026-12-17. Row S5 of `docs/strategy/ocr-scan-concept.md` (B안: 찍고 → 가리고 → 도장 → 봉인).

## Why

The first users (a tax office, D1) get clients' photos and scans full of personal numbers. Find and cover (찾아서
가리기) already finds them, but only when the person thinks to open it. S5 says so when the file opens.

## What

- After a PDF opens in the editor, the app looks for four kinds in the pages' text: resident and foreigner registration
  numbers (rrn, frn), card numbers (card, Luhn) and passport numbers (passport, next to 여권/passport). Same matcher as
  find and cover (`findInPages`), so both always agree.
- Numbers already under a cover box, and numbers kept on purpose in find and cover, don't count.
- If any are left, a toast: "주민등록번호 2곳, 카드번호 1곳을 찾았어요. 가릴까요?" / "Found Resident registration
  number: 2 and Card number: 1. Cover them?" with one button, 가리기 / Cover. It opens find and cover's review in 가리기
  mode with every found number checked; the person confirms there. "Back half only" follows their last choice.
- Asked once per document per session, whether or not they press the button.
- A page edit while the toast is up takes it down and says it again from the new pages (the old matches carry old page
  numbers). Once the toast has gone, a page edit doesn't read the document again. (Builder's call, from the review.)
- A checkbox in find and cover's dialog turns it off ("파일을 열 때 알려 주기"), on at first. Kept in prefs
  (`findOnOpen`). The app has no settings page; each feature's settings live in its own dialog.

## Not

- No toast on examples (samples).
- No OCR at open: pages without a text layer aren't read (about 1 s a page on a phone). Scans made in the app already
  carry their text layer (S1), so they are found.
- Phones, emails, accounts and business numbers aren't announced at open: they're in most contracts. They stay in the
  check before sending.
- Pages added later (a scan into an open document) aren't announced.

## Approaches

1. **Reuse find and cover's matcher and review, announce with a toast like the hidden-text check (chosen).** One
   matcher, one review screen, the native frame already mirrors toasts.
2. A separate lightweight detector with its own banner: two judgments that can disagree, a second review UI.
3. Open the find dialog straight away: a modal on every open is too loud.

## Left to the builder

The delay after opening (the hidden-text check waits 900 ms), how the run is cancelled when another document opens,
test layout.
