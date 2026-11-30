#!/bin/sh
# Builds the OCR library (rust/crates/sw-ocr-jni) for arm64 Android and puts it and the PaddleOCR model files
# where Gradle packs them: app/src/main/jniLibs/arm64-v8a/libsw_ocr_jni.so and app/src/main/assets/ocr-models/.
# arm64 only: phones, and the emulator on an Apple-silicon Mac, are arm64.
#
#   sh scripts/build-ocr.sh          (npm run build:ocr; npm run apk and npm run aab run it first)
#
# Needs: rustup with the aarch64-linux-android target, the Android NDK (ANDROID_NDK_HOME, or the newest under
# ~/Library/Android/sdk/ndk), and the model files in rust/crates/sw-ocr/models (rust/crates/sw-ocr/fetch-models.sh).
set -eu
HERE=$(cd "$(dirname "$0")/.." && pwd)
RUST="$HERE/../rust"
APP="$HERE/android/app/src/main"
MODELS="$RUST/crates/sw-ocr/models"

NDK_ROOT=${ANDROID_NDK_HOME:-$(ls -d "$HOME"/Library/Android/sdk/ndk/* 2>/dev/null | sort -V | tail -1)}
[ -d "$NDK_ROOT" ] || { echo "no Android NDK (set ANDROID_NDK_HOME)" >&2; exit 1; }
BIN=$(ls -d "$NDK_ROOT"/toolchains/llvm/prebuilt/*/bin | head -1)
API=26
export CC_aarch64_linux_android="$BIN/aarch64-linux-android$API-clang"
export CXX_aarch64_linux_android="$BIN/aarch64-linux-android$API-clang++"
export AR_aarch64_linux_android="$BIN/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$BIN/aarch64-linux-android$API-clang"
# rustup's toolchain: the Android standard library comes with it
RUSTC=$(rustup which rustc --toolchain stable); export RUSTC
CARGO=$(rustup which cargo --toolchain stable)

(cd "$RUST" && "$CARGO" build --release -p sw-ocr-jni --target aarch64-linux-android)
mkdir -p "$APP/jniLibs/arm64-v8a" "$APP/assets/ocr-models"
cp "$RUST/target/aarch64-linux-android/release/libsw_ocr_jni.so" "$APP/jniLibs/arm64-v8a/"
for f in det.onnx det.yml rec.onnx rec.yml; do
  [ -f "$MODELS/$f" ] || { echo "missing $MODELS/$f (run rust/crates/sw-ocr/fetch-models.sh)" >&2; exit 1; }
  cp "$MODELS/$f" "$APP/assets/ocr-models/"
done
echo "jniLibs/arm64-v8a/libsw_ocr_jni.so ($(du -h "$APP/jniLibs/arm64-v8a/libsw_ocr_jni.so" | cut -f1)), assets/ocr-models (4 files)"
