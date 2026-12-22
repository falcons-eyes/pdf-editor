# doc-bench

How well Sealworks reads real documents, measured on this computer only.
Design and rules: `docs/superpowers/specs/2026-12-22-doc-bench-design.md`.

- Private data: `$DOC_BENCH_DATA` (default `~/datasets/docs-private`): `files/<id>.pdf`, `manifest.json`, `index/`,
  `split.json`, `out/<area>/`. Nothing in it may be committed, uploaded or pasted anywhere, ids included.
- `node index.mjs`, then `python -I split.py`: the text layers and the development / held-out split.
- Area folders: `ocr/`, `paper/`, `find/`. Aggregates only go to `results/`.
