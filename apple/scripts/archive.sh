#!/bin/bash
# Store builds of Sealworks 2.0: archive, sign for App Store Connect and export, ready for Transporter or
# `xcrun altool`/Xcode Organizer. Uploading stays a person's step: this script never uploads.
#
#   BUILD=<n> apple/scripts/archive.sh mac              build/export/mac/Sealworks.pkg
#   BUILD=<n> apple/scripts/archive.sh ios [--profile <App Store .mobileprovision>]
#                                          [--allow-provisioning-updates]
#                                                       build/export/ios/Sealworks.ipa
#   apple/scripts/archive.sh mac|ios --unsigned         a Release build for devices, unsigned (a compile check)
#
# BUILD is CFBundleVersion and must grow with every upload of the app record (the Electron MAS builds count
# too: see desktop/electron-builder.mas.cjs). VERSION=<x.y.z> sets CFBundleShortVersionString, as
# github-assets.sh does; without it the build keeps MARKETING_VERSION from project.yml. Options:
#   --no-gen         use the page in build/www and the project as they are (skip apple/scripts/gen.sh)
#   --profile <p>    the distribution profile to sign with. Mac default: the Electron store build's
#                    desktop/build/mas/embedded.provisionprofile ("Mac App Store Connect" type, same app id).
#                    It must be a manually managed one. iOS default (no --profile): Xcode's automatic signing
#                    with the profiles already on this Mac, such as the Xcode-managed "iOS Team Store
#                    Provisioning Profile: com.falconoon.sealworks" (manual signing refuses that one).
#   --allow-provisioning-updates
#                    iOS only: automatic signing that may also create or renew the App Store profile in the
#                    team's developer account. A change to the account: only when its owner says so.
# Signing uses the keychain's "Apple Distribution" identity (and, for the Mac .pkg, "3rd Party Mac Developer
# Installer"), with the team taken from that certificate (TEAM=<id> overrides).
set -euo pipefail
APPLE="$(cd "$(dirname "$0")/.." && pwd)"
REPO="$(cd "$APPLE/.." && pwd)"
cd "$APPLE"

platform="${1:-}"; shift || true
[ "$platform" = mac ] || [ "$platform" = ios ] || { echo "usage: BUILD=<n> $0 mac|ios [--profile <p>] [--allow-provisioning-updates] [--unsigned] [--no-gen]" >&2; exit 2; }
gen=1; unsigned=0; auto=0; profile=""
while [ $# -gt 0 ]; do
  case "$1" in
    --no-gen) gen=0 ;;
    --unsigned) unsigned=1 ;;
    --allow-provisioning-updates) auto=1 ;;
    --profile) profile="$2"; shift ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done

if [ "$platform" = mac ]; then scheme=SealworksMac; dest="generic/platform=macOS"; else scheme=Sealworks; dest="generic/platform=iOS"; fi
[ $gen = 1 ] && ./scripts/gen.sh

if [ $unsigned = 1 ]; then
  xcodebuild -project Sealworks.xcodeproj -scheme "$scheme" -configuration Release -destination "$dest" \
    -derivedDataPath "build/dd-release-$platform" CODE_SIGNING_ALLOWED=NO -quiet build
  echo "unsigned Release build: build/dd-release-$platform/Build/Products"
  exit 0
fi

[ -n "${BUILD:-}" ] || { echo "BUILD=<n> is required: CFBundleVersion, larger than every build already uploaded" >&2; exit 2; }
[[ "$BUILD" =~ ^[0-9]+(\.[0-9]+){0,2}$ ]] || { echo "BUILD must be numbers and dots: $BUILD" >&2; exit 2; }
[ -z "${VERSION:-}" ] || [[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "VERSION must be x.y.z: $VERSION" >&2; exit 2; }
TEAM="${TEAM:-$(security find-certificate -c "Apple Distribution" -p 2>/dev/null | openssl x509 -noout -subject 2>/dev/null | sed -nE 's/.*OU ?= ?([A-Z0-9]{10}).*/\1/p' | head -1)}"
[ -n "$TEAM" ] || { echo "no Apple Distribution identity in the keychain" >&2; exit 1; }
BUNDLE=com.falconoon.sealworks

# A profile is found by Xcode only in its own folder, under its UUID: copy it there (only that one file).
install_profile() {
  local file="$1" plist uuid dir
  [ -f "$file" ] || { echo "no such profile: $file" >&2; exit 1; }
  plist="$(mktemp)"; security cms -D -i "$file" > "$plist"
  uuid=$(/usr/libexec/PlistBuddy -c "Print :UUID" "$plist")
  local team; team=$(/usr/libexec/PlistBuddy -c "Print :TeamIdentifier:0" "$plist")
  local appid; appid=$(/usr/libexec/PlistBuddy -c "Print :Entitlements:com.apple.application-identifier" "$plist" 2>/dev/null || /usr/libexec/PlistBuddy -c "Print :Entitlements:application-identifier" "$plist")
  rm -f "$plist"
  [ "$team" = "$TEAM" ] || { echo "profile team $team is not the signing team $TEAM" >&2; exit 1; }
  [ "$appid" = "$TEAM.$BUNDLE" ] || { echo "profile is for $appid, not $TEAM.$BUNDLE" >&2; exit 1; }
  dir="$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"
  mkdir -p "$dir"
  [ -f "$dir/$uuid.provisionprofile" ] || cp "$file" "$dir/$uuid.provisionprofile"
  echo "$uuid"
}

archive="build/archive/Sealworks-$platform-$BUILD.xcarchive"
out="build/export/$platform"
rm -rf "$archive" "$out"
mkdir -p build/archive "$out"
opts="$(mktemp -t exportoptions).plist"
common=(-project Sealworks.xcodeproj -scheme "$scheme" -configuration Release -destination "$dest"
        -derivedDataPath "build/dd-release-$platform" -archivePath "$archive"
        DEVELOPMENT_TEAM="$TEAM" CURRENT_PROJECT_VERSION="$BUILD")
[ -n "${VERSION:-}" ] && common+=(MARKETING_VERSION="$VERSION")

if [ "$platform" = mac ]; then
  if [ -z "$profile" ]; then
    # not in git: in a worktree it is in the main checkout's desktop/build/mas
    main="$(cd "$(git rev-parse --git-common-dir)/.." && pwd)"
    for p in "$REPO/desktop/build/mas/embedded.provisionprofile" "$main/desktop/build/mas/embedded.provisionprofile"; do
      [ -f "$p" ] && { profile="$p"; break; }
    done
  fi
  uuid=$(install_profile "${profile:-$REPO/desktop/build/mas/embedded.provisionprofile}")
  xcodebuild archive "${common[@]}" CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY="Apple Distribution" \
    PROVISIONING_PROFILE_SPECIFIER="$uuid" -quiet
  cat > "$opts" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>method</key><string>app-store-connect</string>
  <key>destination</key><string>export</string>
  <key>teamID</key><string>$TEAM</string>
  <key>signingStyle</key><string>manual</string>
  <key>signingCertificate</key><string>Apple Distribution</string>
  <key>installerSigningCertificate</key><string>3rd Party Mac Developer Installer</string>
  <key>provisioningProfiles</key><dict><key>$BUNDLE</key><string>$uuid</string></dict>
  <key>manageAppVersionAndBuildNumber</key><false/>
  <key>uploadSymbols</key><true/>
</dict></plist>
EOF
  xcodebuild -exportArchive -archivePath "$archive" -exportPath "$out" -exportOptionsPlist "$opts" -quiet
  pkg="$out/Sealworks.pkg"
  echo "--- check"
  pkgutil --check-signature "$pkg" | sed -n '1,3p'
  app="$archive/Products/Applications/Sealworks.app"
else
  if [ $auto = 1 ]; then
    xcodebuild archive "${common[@]}" CODE_SIGN_STYLE=Automatic -allowProvisioningUpdates -quiet
    style=automatic; profiles=""
  elif [ -z "$profile" ]; then
    xcodebuild archive "${common[@]}" CODE_SIGN_STYLE=Automatic -quiet
    style=automatic; profiles=""
  else
    uuid=$(install_profile "$profile")
    xcodebuild archive "${common[@]}" CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY="Apple Distribution" \
      PROVISIONING_PROFILE_SPECIFIER="$uuid" -quiet
    style=manual; profiles="<key>provisioningProfiles</key><dict><key>$BUNDLE</key><string>$uuid</string></dict>"
  fi
  cat > "$opts" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>method</key><string>app-store-connect</string>
  <key>destination</key><string>export</string>
  <key>teamID</key><string>$TEAM</string>
  <key>signingStyle</key><string>$style</string>
  $profiles
  <key>manageAppVersionAndBuildNumber</key><false/>
  <key>uploadSymbols</key><true/>
</dict></plist>
EOF
  if [ $auto = 1 ]; then
    xcodebuild -exportArchive -archivePath "$archive" -exportPath "$out" -exportOptionsPlist "$opts" -allowProvisioningUpdates -quiet
  else
    xcodebuild -exportArchive -archivePath "$archive" -exportPath "$out" -exportOptionsPlist "$opts" -quiet
  fi
  app="$archive/Products/Applications/Sealworks.app"
fi
rm -f "$opts"

echo "--- $app"
/usr/libexec/PlistBuddy -c "Print :CFBundleIdentifier" -c "Print :CFBundleShortVersionString" -c "Print :CFBundleVersion" "$app/$([ "$platform" = mac ] && echo Contents/)Info.plist"
codesign -d --entitlements - --xml "$app" 2>/dev/null | plutil -p - 2>/dev/null || true
echo "exported: $APPLE/$out (upload it with Transporter or Xcode's Organizer)"
