#!/bin/bash
# Makes the installer for others: mac/build/release/hoho-type.pkg, signed,
# notarized and stapled, with its SHA-256 next to it.
#
#   mac/scripts/release.sh
#
# Needs, in the keychain: a "Developer ID Application" and a "Developer ID
# Installer" identity, and notarytool credentials saved as the profile
# hoho-notary (xcrun notarytool store-credentials hoho-notary --team-id ...).
# Without the installer identity or the profile it stops before that step
# and says what is missing. Publishing the file is a separate, manual step.
set -euo pipefail
export PATH="$HOME/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin:$PATH"

MAC="$(cd "$(dirname "$0")/.." && pwd)"
ROOT="$(dirname "$MAC")"
OUT="$MAC/build/release"
PROFILE="${HOHO_NOTARY_PROFILE:-hoho-notary}"
identity() {
  security find-identity -v "$@" | sed -n "s/.*\"\\($KIND: [^\"]*\\)\".*/\\1/p" | head -1
}
KIND="Developer ID Application"; APP_ID="$(identity -p codesigning)"
KIND="Developer ID Installer"; PKG_ID="$(identity)"
[ -n "$APP_ID" ] || { echo "no Developer ID Application identity in the keychain" >&2; exit 1; }

VERSION="$(plutil -extract CFBundleShortVersionString raw "$MAC/Resources/Info.plist")"
BUILD_NUMBER="$(plutil -extract CFBundleVersion raw "$MAC/Resources/Info.plist")"

cargo build --release -p hoho-ffi --manifest-path "$ROOT/Cargo.toml"
"$MAC/scripts/test.sh"
"$MAC/scripts/build.sh" --no-source-root

rm -rf "$OUT"
mkdir -p "$OUT/root/Library/Input Methods"
cp -R "$MAC/build/HohoType.app" "$OUT/root/Library/Input Methods/HohoType.app"
HOHO_SIGN_IDENTITY="$APP_ID" "$MAC/scripts/sign.sh" "$OUT/root/Library/Input Methods/HohoType.app"
"$OUT/root/Library/Input Methods/HohoType.app/Contents/MacOS/HohoType" --selftest >/dev/null

# Never relocated: the installer must not "update" another copy with the same
# bundle identifier somewhere else on the disk (such as mac/build).
pkgbuild --analyze --root "$OUT/root" "$OUT/components.plist" >/dev/null
plutil -replace 0.BundleIsRelocatable -bool false "$OUT/components.plist"
pkgbuild --root "$OUT/root" --install-location / --component-plist "$OUT/components.plist" \
  --scripts "$MAC/installer/scripts" --identifier org.hohotype.inputmethod.HohoType.pkg \
  --version "$VERSION.$BUILD_NUMBER" "$OUT/app.pkg"

PKG="$OUT/hoho-type.pkg"
if [ -z "$PKG_ID" ]; then
  productbuild --distribution "$MAC/installer/distribution.xml" --package-path "$OUT" "$OUT/hoho-type-unsigned.pkg"
  echo "built $OUT/hoho-type-unsigned.pkg (not for others)" >&2
  echo "missing: a Developer ID Installer identity (Xcode > Settings > Accounts > Manage Certificates)" >&2
  exit 1
fi
productbuild --distribution "$MAC/installer/distribution.xml" --package-path "$OUT" \
  --sign "$PKG_ID" --timestamp "$PKG"
pkgutil --check-signature "$PKG" >/dev/null

if ! xcrun notarytool history --keychain-profile "$PROFILE" >/dev/null 2>&1; then
  echo "built and signed $PKG, not notarized" >&2
  echo "missing: notarytool credentials saved as the profile $PROFILE" >&2
  exit 1
fi
xcrun notarytool submit "$PKG" --keychain-profile "$PROFILE" --wait
xcrun stapler staple "$PKG"
spctl --assess --type install --verbose=2 "$PKG"

(cd "$OUT" && shasum -a 256 hoho-type.pkg > hoho-type.pkg.sha256)
rm -rf "$OUT/root" "$OUT/app.pkg" "$OUT/components.plist"
echo "ready: $PKG (version $VERSION, build $BUILD_NUMBER)"
cat "$OUT/hoho-type.pkg.sha256"
