# doc-bench

How well Sealworks reads real documents, measured on this computer only.
Design and rules: `docs/superpowers/specs/2026-12-22-doc-bench-design.md`.

One command, everything, against the kept baseline (a table at the end; about half an hour a side on the Mac it was made on):

```
node tools/doc-bench/run.mjs --side dev          # while working; --fast for a sample, --area ocr,find,sign,paper for a part
node tools/doc-bench/run.mjs --side held         # a finished candidate only: read the totals, never the errors
```

A run writes to `$DOC_BENCH_DATA/out/run/`, not over `results/`. In `results/`, `ocr-paddle|vision-*`, `find-dev|held`,
`sign-dev|held` and `paper-baseline-*` are the baseline (app as of 38adb8e); `*-phase2-*`, `ocr-p3-*`, `paper-order-*`
are after the changes; `sign-ink-*` is the seal prototype and `seal-*` the app's seal finder; `ocr-find-*` is number finding with the changed reader.

- Private data: `$DOC_BENCH_DATA` (default `~/datasets/docs-private`): `files/<id>.pdf`, `manifest.json`, `index/`,
  `split.json`, `out/<area>/`. Nothing in it may be committed, uploaded or pasted anywhere, ids included.
- `node index.mjs`, then `python -I split.py`: the text layers and the development / held-out split.
- Area folders: `ocr/`, `paper/`, `find/`. Aggregates only go to `results/`.
