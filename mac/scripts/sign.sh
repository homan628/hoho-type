#!/bin/bash
# Signs a built HohoType.app for use outside this build folder: with the
# Developer ID, the hardened runtime and App Sandbox without network
# (mac/Resources/HohoType.entitlements), and with the plist that moves the
# data of the unsandboxed versions into the container on the first start.
#
#   mac/scripts/sign.sh PATH/HohoType.app
#
# HOHO_SIGN_IDENTITY picks the identity; by default the Developer ID
# Application identity in the keychain. Fails when there is none: a
# sandboxed copy must never be signed ad hoc (macOS ties the container to
# the first signature that opens it).
set -euo pipefail
export PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH"

MAC="$(cd "$(dirname "$0")/.." && pwd)"
APP="${1:?usage: sign.sh PATH/HohoType.app}"

IDENTITY="${HOHO_SIGN_IDENTITY:-$(security find-identity -v -p codesigning \
  | sed -n 's/.*"\(Developer ID Application: [^"]*\)".*/\1/p' | head -1)}"
if [ -z "$IDENTITY" ] || [ "$IDENTITY" = "-" ]; then
  echo "no Developer ID Application identity in the keychain" >&2
  exit 1
fi

# The standalone distribution has never had a pre-sandbox profile.
# Importing that folder would move the development version's data.
if [ "$(plutil -extract CFBundleIdentifier raw -o - "$APP/Contents/Info.plist")" != "org.hohotype.inputmethod.HohoType" ]; then
  cp "$MAC/Resources/container-migration.plist" "$APP/Contents/Resources/container-migration.plist"
fi
codesign --force --options runtime --timestamp \
  --entitlements "$MAC/Resources/HohoType.entitlements" \
  --sign "$IDENTITY" "$APP"
codesign --verify --strict "$APP"
echo "signed $APP with $IDENTITY"
