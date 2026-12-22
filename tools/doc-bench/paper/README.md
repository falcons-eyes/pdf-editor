# doc-bench: paper finding

`python -I tools/doc-bench/paper/run.py --side dev|held|real [--quick] [--label NAME]` (the venv with opencv, numpy, onnxruntime, pillow;
Rust for `examples/paper_render.rs` and `paper_bench.rs`). Sums go to `../results/paper-<label>.json`; pictures and rows stay private.

- `scenes.py`, `look.py`: the synthetic photos. Not the generator that trained the network: that one pastes flat pictures at 256 x 256
  and has no screens or windows. `dev` and `held` share the camera and the compositor, not the surfaces, screens or shadows.
- `diagnose.py`: why it errs, development photos only.
- `compare.py OLD NEW [--write NAME]`: paired differences between two labels, with intervals. `*`: the interval leaves out 0.
- `--part plain`: a white sheet and nothing else (smooth desk, far away, filling the frame, turned by 45 degrees), and smooth desks without
  one. Scored apart: the first retrained weights (`rooms`) passed every other set and failed on such desks.
- `held2`: held-out pages in new scenes (`--seed 20261223`), for the second retrained weights (`mix`). Both held-out sets have now
  informed a decision: take a new seed for the next candidate.
- `real`: `unseen_*` were never trained on nor used to choose weights; `seen_smartdoc05` was looked at between two training runs;
  `val_*` chose the weights; `extra_*` are scenes outside training with documents that training saw on other desks.
- A page curled up in the middle is judged by its four corners, though its outline bulges past them.
