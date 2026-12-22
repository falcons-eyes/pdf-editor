# doc-bench: paper finding

`python -I tools/doc-bench/paper/run.py --side dev|held|real [--quick] [--label NAME]` (the venv with opencv, numpy, onnxruntime, pillow;
Rust for `examples/paper_render.rs` and `paper_bench.rs`). Sums go to `../results/paper-<label>.json`; pictures and rows stay private.

- `scenes.py`, `look.py`: the synthetic photos. Not the generator that trained the network: that one pastes flat pictures at 256 x 256
  and has no screens or windows. `dev` and `held` share the camera and the compositor, not the surfaces, screens or shadows.
- `diagnose.py`: why it errs, development photos only.
- `compare.py OLD NEW [--write NAME]`: paired differences between two labels, with intervals. `*`: the interval leaves out 0.
- Missing: a sheet on a smooth desk of one colour. The `rooms` weights pass every set here and still fail there; `tests/paper.rs` of
  sw-ocr caught it.
- `real`: `unseen_*` were never trained on nor used to choose weights; `seen_smartdoc05` was looked at between two training runs;
  `val_*` chose the weights; `extra_*` are scenes outside training with documents that training saw on other desks.
- A page curled up in the middle is judged by its four corners, though its outline bulges past them.
