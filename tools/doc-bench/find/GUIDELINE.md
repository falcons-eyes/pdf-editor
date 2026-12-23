# Labelling guideline: numbers to cover, places to sign, seals

The same text is used for the development and the held-out side. Held-out labels are finished before the app's output on
them is looked at. No example here comes from a real document. Labels stay in `~/datasets/docs-private/out/find/`.

## 1. Numbers

A candidate is any group of seven or more digits and mask signs, or anything around an `@` (`cands.py`). What can only be a
date, an amount, a time, a decimal or a row of small numbers is set aside (`triage.py`). The rest gets a kind and a cover.

| kind | what it is |
| --- | --- |
| rrn / frn | resident / foreigner registration number, 6-7 |
| passport, driver | passport number; driver's licence, 2-2-6-2 |
| card | payment card number |
| account | bank account number: a bank, "account", or the holder's name stands with it |
| mobile | 010, 011, 016–019, also written with +82 |
| phone | every other telephone or fax number, home or abroad: area codes, 070, 080, 050x, 15xx/16xx/18xx, a local number beside a word for telephone |
| email | an address with an @ |
| bizno | business registration number, 3-2-5 |
| corp | corporation registration number, 6-7, belonging to a company |
| none | everything else |

The words beside the number decide, not its shape. A 6-7 number beside "corporation number" is corp, not rrn. Application,
patent, issue, receipt, order, approval and document-check numbers, article ids, page ranges, years and code are none.

Cover: **yes** — a full number, whoever it belongs to, public numbers of an office too. **no** — already masked, so that it
cannot be read back. **any** — a placeholder (000-0000-0000), a made-up sample in a form's instructions, or a number cut
short: neither a miss nor a false find.

Found: at least 85 % of the number's width lies under the app's boxes. The kind is compared separately ("right kind").

## 2. Places to sign

A place is where a person or a party must sign or stamp, whether or not it is already done.

- Marked at the word that asks for it ("(seal)", "(signature)", "signature or seal", "By: ____"); at the seal or signature
  itself where that stands elsewhere; after the name where a party is named for signing and no word is printed.
- One name, one place. The same line in two languages is one place.
- A signature column of a table: one place for every row with a name.
- `signed` — a seal or signature is there. Otherwise empty.
- `maybe` — neither a miss nor false: rows without a name, internal approval boxes, unused sample-seal boxes.
- Not a place: the words in a sentence or an instruction; the issuer's own seal or signature on a certificate.

Found: an offered box touches the place enlarged by 12 pt left and right and 6 pt up and down; one box for one place.

## 3. Seals and signatures already on the page

- **seal** — a stamped or printed name seal, company seal or official seal, round or square, any colour, also half of one
  at the page's edge, also a printed sample.
- **signature** — handwriting that signs, drawn or scanned.
- **logo look-alike** — a mark, emblem or medal that could be taken for a seal.
- Everything else (red words, frames, photos, charts) is "other".

Labelled on cut-outs: loose reddish patches of the signing pages, and every signed place. A grey or black seal away from a
signed place is therefore not in the set.
