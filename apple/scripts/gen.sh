#!/bin/bash
# Builds the page (build/www) and generates Sealworks.xcodeproj from project.yml.
#   apple/scripts/gen.sh            page + project
#   apple/scripts/gen.sh --project  project only (the page is already built)
set -euo pipefail
APPLE="$(cd "$(dirname "$0")/.." && pwd)"
cd "$APPLE"
if [ ! -f Signing.xcconfig ]; then
  # the team of the keychain's Apple Distribution (or Development) identity; nothing is written to git
  team=$(security find-identity -v -p codesigning 2>/dev/null | sed -nE 's/.*"Apple (Distribution|Development): .*\(([A-Z0-9]{10})\)".*/\2/p' | head -1)
  echo "DEVELOPMENT_TEAM = ${team}" > Signing.xcconfig
fi
[ "${1:-}" = "--project" ] || node scripts/build-www.mjs
xcodegen generate --spec project.yml --quiet
echo "project: $APPLE/Sealworks.xcodeproj"
