#!/usr/bin/env bash
# Throwaway spike runner: web/dev_server.py on the Mac (fresh temp home) → adb reverse → build, install and start the
# spike app (dev.spike.sealworks.androidshell) on the connected phone. Never touches the real Sealworks app.
#   spikes/android-native-shell/run.sh            build, install, start (dev server in the foreground; Ctrl-C stops it)
#   SERIAL=R3CT80TPMNV spikes/android-native-shell/run.sh
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
PORT="${SPIKE_PORT:-4563}"
case "$PORT" in 4321|4343|4386|4391|4561) echo "port $PORT belongs to another session" >&2; exit 1;; esac
ADB=(adb); [ -n "${SERIAL:-}" ] && ADB=(adb -s "$SERIAL")

HOME_DIR="$(mktemp -d -t sealworks-android-spike)"
mkdir -p "$HOME_DIR/Documents" "$HOME_DIR/Downloads" "$HOME_DIR/Desktop"
cleanup() { [ -n "${SERVER:-}" ] && kill "$SERVER" 2>/dev/null || true; "${ADB[@]}" reverse --remove "tcp:$PORT" 2>/dev/null || true; rm -rf "$HOME_DIR"; }
trap cleanup EXIT

if lsof -nP -iTCP:"$PORT" -sTCP:LISTEN >/dev/null 2>&1; then echo "port $PORT is busy" >&2; exit 1; fi
PDFE_DEV_HOME="$HOME_DIR" python3 "$ROOT/web/dev_server.py" "$PORT" >"$HOME_DIR/dev_server.log" 2>&1 &
SERVER=$!
for _ in $(seq 50); do curl -fs "http://localhost:$PORT/" >/dev/null && break; sleep 0.2; done
echo "dev server: http://localhost:$PORT (home $HOME_DIR, log $HOME_DIR/dev_server.log)"

"${ADB[@]}" reverse "tcp:$PORT" "tcp:$PORT"
(cd "$HERE" && ./gradlew -q installDebug)
"${ADB[@]}" shell am start -n dev.spike.sealworks.androidshell/.MainActivity >/dev/null
echo "running; Ctrl-C stops the dev server"
wait "$SERVER"
