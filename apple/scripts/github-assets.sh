#!/bin/bash
# The native apps as GitHub release downloads (the release workflow runs this; it never publishes anything itself):
#
#   VERSION=<x.y.z> BUILD=<n> apple/scripts/github-assets.sh [--no-gen]
#     apple/build/github/Sealworks-<x.y.z>-macOS-native.dmg   Mac (Apple silicon and Intel), macOS 26 or later
#     apple/build/github/Sealworks-<x.y.z>-iOS-unsigned.ipa   iPhone and iPad, iOS/iPadOS 26 or later
#
# Like the Electron DMG, nothing here is signed with a paid certificate by default:
# - the Mac app is signed ad hoc, so the first launch needs "Open Anyway" in Privacy & Security, as the Electron
#   DMG does. Its sealer key is kept in the login keychain (no application identifier, so no data-protection keychain).
# - the .ipa is unsigned: an iPhone or iPad only installs it through a sideloading tool that signs it with the
#   person's own Apple Account. Most people should use the App Store.
# With DEVID_TEAM=<team ID> (the release workflow sets it once the Developer ID secrets are configured) the Mac app is
# signed with that team's "Developer ID Application" certificate from the keychain, hardened runtime and secure
# timestamp, and the DMG is signed, notarized and stapled, so it opens without "Open Anyway". Notarizing needs an App
# Store Connect API key: APPLE_API_KEY (path to the .p8), APPLE_API_KEY_ID, APPLE_API_ISSUER. Still no provisioning
# profile, so the sealer key stays in the login keychain. The .ipa stays unsigned either way.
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

# ---- Mac: universal, signed (ad hoc, or with the Developer ID) with the app's entitlements (sandbox included), in a DMG
devid=""
if [ -n "${DEVID_TEAM:-}" ]; then
  for v in APPLE_API_KEY APPLE_API_KEY_ID APPLE_API_ISSUER; do
    [ -n "${!v:-}" ] || { echo "DEVID_TEAM is set, so the DMG is notarized: $v is missing" >&2; exit 2; }
  done
  # the certificate's hash: one identity even when the keychain holds more than one Developer ID
  devid="$(security find-identity -v -p codesigning | grep "Developer ID Application: .*($DEVID_TEAM)" | head -1 | awk '{print $2}')"
  [ -n "$devid" ] || { echo "no \"Developer ID Application\" identity for team $DEVID_TEAM in the keychain" >&2; exit 2; }
  sign=(CODE_SIGN_IDENTITY="$devid" DEVELOPMENT_TEAM="$DEVID_TEAM" OTHER_CODE_SIGN_FLAGS=--timestamp)
else
  sign=(CODE_SIGN_IDENTITY=- DEVELOPMENT_TEAM=)
fi
xcodebuild build "${common[@]}" -scheme SealworksMac -destination "generic/platform=macOS" ARCHS="arm64 x86_64" \
  ONLY_ACTIVE_ARCH=NO CODE_SIGN_STYLE=Manual "${sign[@]}" CODE_SIGN_INJECT_BASE_ENTITLEMENTS=NO \
  SW_APP_NAME="Sealworks Native"
app="$dd/Build/Products/Release/Sealworks.app"
"$LSREGISTER" -u "$app" 2>/dev/null || true
codesign --verify --strict --verbose=1 "$app"
if [ -n "$devid" ]; then
  codesign -dv "$app" 2>&1 | grep -q "^TeamIdentifier=$DEVID_TEAM$" || { echo "the app is not signed by team $DEVID_TEAM" >&2; exit 1; }
  codesign -dv "$app" 2>&1 | grep -q "flags=.*runtime" || { echo "the app has no hardened runtime" >&2; exit 1; }
fi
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
if [ -n "$devid" ]; then
  # sign the DMG, have Apple notarize it (the app inside with it), staple the ticket so it opens offline too
  codesign --sign "$devid" --timestamp "$dmg"
  result="$(xcrun notarytool submit "$dmg" --key "$APPLE_API_KEY" --key-id "$APPLE_API_KEY_ID" --issuer "$APPLE_API_ISSUER" \
    --wait --timeout 45m --output-format json)"
  echo "$result"
  status="$(printf '%s' "$result" | plutil -extract status raw -o - - 2>/dev/null || true)"
  if [ "$status" != "Accepted" ]; then
    id="$(printf '%s' "$result" | plutil -extract id raw -o - - 2>/dev/null || true)"
    [ -z "$id" ] || xcrun notarytool log "$id" --key "$APPLE_API_KEY" --key-id "$APPLE_API_KEY_ID" --issuer "$APPLE_API_ISSUER" || true
    echo "notarization: ${status:-no answer}" >&2; exit 1
  fi
  xcrun stapler staple "$dmg"
  xcrun stapler validate "$dmg"
  spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
fi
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
