# Numbers split across lines in a table cell: find them by position

**Why.** In a form whose cells are narrow, a number wraps inside its cell: "600507-" on one line, "2849266" under
it. OCR reads a page row by row, so other cells' text lands between the two halves and find misses the number.
On the use-case scan corpus (2026-12-05) this was 7 numbers in every scan condition, on Vision and Paddle alike.

**Goal.** Find and cover such a number, as one match with a box on each line, on scanned and text-layer pages.
**Non-goals.** Reading order of the page text, table detection, numbers split without a separator.
**Anti-goal.** A joined number that the page doesn't hold: a false join is worse than a miss.

**Approaches.** (1) Join by position in find (chosen by the owner, 2026-12-05): affects only number finding and
works for both page kinds. (2) Read tables cell by cell in the OCR bridge: changes every scan's text order and
does nothing for text-layer pages.

**Design.** In `findInPages`, after the usual find on a page:
- A *head* is a run of digits ending a segment (a segment ends at `\n` or `\t`) with a separator (`-`, `–`, `.`,
  a space) or a `)` after its last digit: "600507-", "010-", "053-769-", "(618)".
- A *tail* is a segment on the next row that starts with a digit and starts, along the text's direction, between
  the head's segment start and the head's end (padded by a glyph height). Directions come from the chars' own
  quads, so sideways pages work.
- For each head, its tails nearest first: the head's line up to the head, then the tail segment, with the line
  above for context, go through `findInText`. The first match that spans the join is kept. A tail joins one head.
- The match maps back char by char to the page text; its boxes are the boxes of each piece. A numeric match
  inside the head or the tail alone gives way to it.

**Left to the builder.** Padding values, the helper's name, test fixtures.
