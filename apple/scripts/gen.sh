#!/bin/bash
# Builds the page (build/www) and generates Sealworks.xcodeproj from project.yml.
#   apple/scripts/gen.sh            page + project
#   apple/scripts/gen.sh --project  project only (the page is already built)
set -euo pipefail
APPLE="$(cd "$(dirname "$0")/.." && pwd)"
cd "$APPLE"
if [ ! -f Signing.xcconfig ]; then
  # the team (the certificate's OU) of the keychain's Apple Distribution identity; nothing is written to git.
  # Not the "(XXXXXXXXXX)" in an Apple Development identity's name: that is the person's id, not the team's.
  # none (a CI runner, the GitHub release's ad-hoc build) leaves the team empty instead of stopping the script
  team=$(security find-certificate -c "Apple Distribution" -p 2>/dev/null | openssl x509 -noout -subject 2>/dev/null | sed -nE 's/.*OU ?= ?([A-Z0-9]{10}).*/\1/p' | head -1 || true)
  echo "DEVELOPMENT_TEAM = ${team}" > Signing.xcconfig
fi
[ "${1:-}" = "--project" ] || node scripts/build-www.mjs
xcodegen generate --spec project.yml --quiet
echo "project: $APPLE/Sealworks.xcodeproj"
