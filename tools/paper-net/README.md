# paper-net

Trains `rust/crates/sw-ocr/assets/paper.onnx`, the network that finds the sheet of paper in a photo
(`rust/crates/sw-ocr/src/paper.rs`). 256 × 256 RGB in; two 128 × 128 maps out: the sheet's area and its corners.
The datasets, both CC BY 4.0, stay outside the repository (credits: `assets/PAPER-NET.txt`).

Needs Python with torch, onnx, onnxruntime and opencv (5 or later), and ffmpeg.

1. `smartdoc_prep.py <videos> <ground truth> <datasets>/smartdoc15/test-frames` takes frames out of the SmartDoc videos.
2. `mendeley_manifest.py <photos> <datasets>/mendeley-corners/manifest.csv` lists the corner photos. Then
   `cargo run --release -p sw-ocr --example paper_label_fix -- manifest.csv manifest-fixed.csv` turns labels that were
   marked on the turned photo, and leaves out photos where it can't tell.
3. `prep.py <datasets> <cache>` splits the photos into train, val and test and makes them small.
4. `recover_test.py <datasets> <cache>` adds the test photos step 2 left out, with labels a person read. Step 2 keeps
   photos with clear edges, so without these the test is easier than real life.
5. `make_synth.py <cache>` draws desks and pages.
6. `train.py <cache> <run> --preview` draws a batch with its labels: look at it before you train. Without `--preview`
   it trains. `best.pt` is the best on val.
7. `export.py <run>/best.pt ../../rust/crates/sw-ocr/assets/paper.onnx`
8. `cargo run --release -p sw-ocr --example paper_eval -- <cache>/test-*.csv` scores the finder as the apps run it.

Choose weights and settings on val, and use test only to report. SmartDoc background 05 (a white desk, cables and pens
across the sheet) was looked at after the first model missed all of it, so it is no longer an unseen scene.
