#!/bin/bash
# Builds and runs the ScanTurns checks (main.swift next to this script) with swiftc: no Xcode project needed.
#   apple/tests/scan-turns/run.sh
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
APPLE="$(cd "$HERE/../.." && pwd)"
out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT
swiftc -swift-version 6 "$APPLE/Shared/Scan/ScanTurns.swift" "$HERE/main.swift" -o "$out/scan-turns"
"$out/scan-turns"
