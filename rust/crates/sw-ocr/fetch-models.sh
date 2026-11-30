#!/bin/sh
# Fetch the PP-OCRv5 model files (Apache-2.0, PaddlePaddle) into ./models and check their pinned SHA-256s:
# for development, and for the Windows and Android builds, which bundle these files (CI runs it before
# npm run dist:win / dist:msstore). The app never downloads anything.
set -eu
cd "$(dirname "$0")"
mkdir -p models
get() { curl -fL --retry 2 -o "models/$2" "https://huggingface.co/PaddlePaddle/$1/resolve/main/$3"; }
get PP-OCRv5_mobile_det_onnx det.onnx inference.onnx
get PP-OCRv5_mobile_det_onnx det.yml inference.yml
get korean_PP-OCRv5_mobile_rec_onnx rec.onnx inference.onnx
get korean_PP-OCRv5_mobile_rec_onnx rec.yml inference.yml
cd models
# sha256sum where shasum is missing (Git Bash on the Windows runners)
if command -v shasum >/dev/null 2>&1; then sum() { shasum -a 256 -c; }; else sum() { sha256sum -c; }; fi
sum <<'SUMS'
a431985659dc921974177a95adcfbb90fd9e51989a5e04d70d0b75f597b6e61d  det.onnx
98069072e1b6b37d727fd9d9f11725faa46d6ea0de012f2ed26caea011c37699  det.yml
92f0b7785e64fc9090106a241cf4c1eb97472824558272751b88a2a4476d3a08  rec.onnx
f757fa1c40e99edcf27e9cce879b93eb2a51fa46f5ef39095689b8c37dd75998  rec.yml
SUMS
