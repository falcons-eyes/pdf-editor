#!/bin/bash
# The native apps as GitHub release downloads (the release workflow runs this; it never publishes anything itself):
#
#   VERSION=<x.y.z> BUILD=<n> apple/scripts/github-assets.sh [--no-gen]
#     apple/build/github/Sealworks-<x.y.z>-macOS-native.dmg   Mac (Apple silicon and Intel), macOS 26 or later
#     apple/build/github/Sealworks-<x.y.z>-iOS-unsigned.ipa   iPhone and iPad, iOS/iPadOS 26 or later
#
# Like the Electron DMG, nothing here is signed with a paid certificate:
# - the Mac app is signed ad hoc, so the first launch needs "Open Anyway" in Privacy & Security, as the Electron
#   DMG does. Its sealer key is kept in the login keychain (no team, so no data-protection keychain).
# - the .ipa is unsigned: an iPhone or iPad only installs it through a sideloading tool that signs it with the
#   person's own Apple Account. Most people should use the App Store.
# APP_ID sets the bundle id (default com.falconoon.sealworks.native). Not the Electron DMG's .direct: the two Mac apps
# install side by side, so the native one is "Sealworks Native.app" with an id of its own. Build with
# APP_ID=com.falconoon.sealworks.dev on a Mac whose default PDF app is the GitHub Sealworks, so that this build can't
# take over that app's identity in LaunchServices; the script unregisters what it built either way.
set -euo pipefail
APPLE="$(cd "$(dirname "$0")/.." && pwd)"
cd "$APPLE"
[ -n "${VERSION:-}" ] && [ -n "${BUILD:-}" ] || { echo "usage: VERSION=<x.y.z> BUILD=<n> $0 [--no-gen]" >&2; exit 2; }
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "VERSION must be x.y.z: $VERSION" >&2; exit 2; }
[[ "$BUILD" =~ ^[0-9]+$ ]] || { echo "BUILD must be a number: $BUILD" >&2; exit 2; }
APP_ID="${APP_ID:-com.falconoon.sealworks.native}"
[ "${1:-}" = "--no-gen" ] || ./scripts/gen.sh

out="build/github"; dd="build/dd-github"
rm -rf "$out"; mkdir -p "$out"
LSREGISTER=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
common=(-project Sealworks.xcodeproj -configuration Release -derivedDataPath "$dd"
        MARKETING_VERSION="$VERSION" CURRENT_PROJECT_VERSION="$BUILD" PRODUCT_BUNDLE_IDENTIFIER="$APP_ID" -quiet)

# ---- Mac: universal, ad-hoc signed with the app's entitlements (sandbox included), in a DMG
xcodebuild build "${common[@]}" -scheme SealworksMac -destination "generic/platform=macOS" ARCHS="arm64 x86_64" \
  ONLY_ACTIVE_ARCH=NO CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- DEVELOPMENT_TEAM= CODE_SIGN_INJECT_BASE_ENTITLEMENTS=NO \
  SW_APP_NAME="Sealworks Native"
app="$dd/Build/Products/Release/Sealworks.app"
"$LSREGISTER" -u "$app" 2>/dev/null || true
codesign --verify --strict --verbose=1 "$app"
# signing ad hoc ("to run locally") would add get-task-allow, which lets other processes attach to the app: not in a download
if codesign -d --entitlements - "$app" 2>/dev/null | grep -q get-task-allow; then echo "get-task-allow in the release app" >&2; exit 1; fi
lipo -archs "$app/Contents/MacOS/Sealworks"
stage="$(mktemp -d)"
# its own name in Applications, next to the Electron DMG's Sealworks.app (the bundle's folder isn't signed)
ditto "$app" "$stage/Sealworks Native.app"
ln -s /Applications "$stage/Applications"
dmg="$out/Sealworks-$VERSION-macOS-native.dmg"
hdiutil create -quiet -volname "Sealworks Native $VERSION" -srcfolder "$stage" -fs HFS+ -format UDZO -ov "$dmg"
rm -rf "$stage"
"$LSREGISTER" -u "$app" 2>/dev/null || true

# ---- iPhone and iPad: one unsigned .ipa (Payload/Sealworks.app in a zip)
xcodebuild build "${common[@]}" -scheme Sealworks -destination "generic/platform=iOS" CODE_SIGNING_ALLOWED=NO
ios="$dd/Build/Products/Release-iphoneos/Sealworks.app"
stage="$(mktemp -d)"
mkdir "$stage/Payload"
ditto "$ios" "$stage/Payload/Sealworks.app"
ipa="$(pwd)/$out/Sealworks-$VERSION-iOS-unsigned.ipa"
(cd "$stage" && zip -qry "$ipa" Payload)
rm -rf "$stage"

# no quarantine or other extended attributes on what ships
xattr -cr "$out"
(cd "$out" && shasum -a 256 Sealworks-* > SHA256SUMS-apple.txt)
ls -la "$out"
cat "$out/SHA256SUMS-apple.txt"
