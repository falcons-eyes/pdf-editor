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
5. `make_synth.py <cache>` draws desks and pages. Then `make_rooms.py <cache>` draws places without a sheet (monitors, laptops, tablets,
   windows, framed pictures, clutter; a page on a screen is not paper) and pages that are not white. The shipped
   network never saw these and takes nearly every screen and window for a sheet.
6. `train.py <cache> <run> --preview` draws a batch with its labels: look at it before you train. Without `--preview`
   it trains. `best.pt` is the best on val and on drawn scenes from other seeds (sheets found, screens not taken for one). The state is
   saved every 500 steps: the same command goes on after a break. `--init <weights>` starts from trained weights.
7. `export.py <run>/best.pt ../../rust/crates/sw-ocr/assets/paper.onnx`
8. `cargo run --release -p sw-ocr --example paper_eval -- <cache>/test-*.csv` scores the finder as the apps run it.

Choose weights and settings on val, and use test only to report. SmartDoc background 05 (a white desk, cables and pens
across the sheet) was looked at after the first model missed all of it, so it is no longer an unseen scene.

`tools/doc-bench/paper` measures the finder on scenes from another generator. Nothing drawn there, and no private page, goes into training.

The shipped weights come from before `make_rooms.py`: photos and `make_synth.py` only, no `--init`. Two later trainings with the rooms were
measured on held-out scenes and dropped:

1. `--init` from the shipped ones, `--lr 1e-3 --steps 9000 --seed 5`, before `--plain` and `--slides` existed. Screens and windows taken
   for paper fell from 74 % to 24 %, but a white sheet on a smooth one-colour desk was mostly missed (45 of 320 drawn scenes found, 320
   before). A likely cause: large screens could fill the frame without their rim, which looks just like that. `make_rooms.py` now keeps
   the rim in view.
2. `--init` from the shipped ones, `--lr 1e-3 --steps 14000 --seed 7 --none .18 --rooms .6 --slides .1 --plain .3 --photos .55 --smart .35`,
   then 30 % shipped and 70 % `last.pt`, limit .6. False finds fell from 75 % to 54 % and the real photos held, but sheets found fell
   from 95.9 % to 93.2 %, and from 96.2 % to 94.0 % on the plain scenes, far-away sheets most. The development scenes had not shown it.
