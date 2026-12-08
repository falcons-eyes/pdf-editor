#!/bin/bash
# Debug builds: runs page JS (an async function body) in the running app and prints its "eval:" line.
#   apple/scripts/ev.sh mac <log> 'return document.title'
#   apple/scripts/ev.sh ios <log> 'return document.title'     (the "${SIM:-booted}" simulator)
set -euo pipefail
target="$1"; log="$2"; js="$3"; wait="${4:-2}"
id=com.falconoon.sealworks.dev
if [ "$target" = mac ]; then
  dir="$HOME/Library/Containers/$id/Data/tmp"
  mkdir -p "$dir"; printf '%s' "$js" > "$dir/eval.js"
  n=$(grep -ac '^eval' "$log" 2>/dev/null || true)
  notifyutil -p "$id.eval"
else
  dir="$(xcrun simctl get_app_container "${SIM:-booted}" "$id" data)/tmp"
  printf '%s' "$js" > "$dir/eval.js"
  n=$(grep -ac '^eval' "$log" 2>/dev/null || true)
  xcrun simctl spawn "${SIM:-booted}" notifyutil -p "$id.eval"
fi
for _ in $(seq 1 $((wait * 10))); do
  m=$(grep -ac '^eval' "$log" 2>/dev/null || true)
  [ "$m" -gt "$n" ] && break
  sleep 0.1
done
grep -a '^eval' "$log" | tail -1
