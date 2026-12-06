#!/bin/zsh
# Build the spike and run it as a small .app (so it gets a Dock icon and a bundle identity).
# The bundle declares no document types: it never becomes a PDF handler. On exit it is unregistered from
# LaunchServices again, so it leaves no trace in "Open With".
set -euo pipefail
cd "${0:A:h}"
swift build -c release
BIN="$(swift build -c release --show-bin-path)/SealworksShell"
APP="$PWD/build/SealworksShellSpike.app"
rm -rf "$APP"; mkdir -p "$APP/Contents/MacOS"
cp "$BIN" "$APP/Contents/MacOS/SealworksShell"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>dev.spike.sealworks-shell</string>
  <key>CFBundleName</key><string>Sealworks Shell Spike</string>
  <key>CFBundleExecutable</key><string>SealworksShell</string>
  <key>CFBundleDevelopmentRegion</key><string>ko</string>
  <key>CFBundleLocalizations</key><array><string>ko</string><string>en</string></array>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.0.1</string>
  <key>LSMinimumSystemVersion</key><string>26.0</string>
  <key>NSPrincipalClass</key><string>NSApplication</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSAppTransportSecurity</key><dict><key>NSAllowsLocalNetworking</key><true/></dict>
</dict></plist>
PLIST
codesign --force --sign - "$APP" >/dev/null
LSREG=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
trap '"$LSREG" -u "$APP" 2>/dev/null || true' EXIT
SEALWORKS_REPO="${SEALWORKS_REPO:-${PWD:h:h}}" "$APP/Contents/MacOS/SealworksShell" "$@"
