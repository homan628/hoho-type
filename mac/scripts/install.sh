#!/bin/bash
# Installs mac/build/HohoType.app for this user and tells the system about it,
# so it can be added in System Settings > Keyboard > Input Sources.
# It does not select hoho type and touches no other input method.
# Safe to run again.
#
# With a Developer ID identity in the keychain the copy is signed like the
# release (mac/scripts/sign.sh: sandbox, no network). Its first start moves
# ~/Library/Application Support/hoho type into the sandbox's container, so
# from then on only copies signed that way see the learning and settings.
#
#   mac/scripts/install.sh            install and register
#   mac/scripts/install.sh --enable   also ask the system to add its entries to
#                                     the input menu; macOS 26 answers by opening
#                                     System Settings in front of you
set -euo pipefail
export PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH"

MAC="$(cd "$(dirname "$0")/.." && pwd)"
APP="$MAC/build/HohoType.app"
DEST="$HOME/Library/Input Methods/HohoType.app"

ENABLE=0
case "${1:-}" in
  "") ;;
  --enable) ENABLE=1 ;;
  *) echo "usage: install.sh [--enable]" >&2; exit 2 ;;
esac

if [ ! -d "$APP" ]; then
  echo "nothing to install: run mac/scripts/build.sh first" >&2
  exit 1
fi
# A build older than the code would install the old behaviour.
ROOT="$(dirname "$MAC")"
NEWER="$(find "$ROOT/crates" "$MAC/Sources" "$MAC/Resources" "$ROOT/data/dict" -type f \
  -newer "$APP/Contents/MacOS/HohoType" -print -quit 2>/dev/null)"
if [ -n "$NEWER" ]; then
  echo "mac/build/HohoType.app is older than ${NEWER#"$ROOT"/}: run mac/scripts/build.sh first" >&2
  exit 1
fi

# Do not stop or replace the running version until the new copy verifies.
"$MAC/installer/scripts/preinstall"
mkdir -p "$HOME/Library/Input Methods"
STAGE="$(mktemp -d "$HOME/Library/Input Methods/.hoho-install.XXXXXX")"
app="$STAGE/HohoType.app"
cp -cR "$APP" "$app"
if security find-identity -v -p codesigning | grep '"Developer ID Application: ' >/dev/null; then
  "$MAC/scripts/sign.sh" "$app"
else
  mkdir -p "$HOME/Library/Application Support/hoho type"
fi
codesign --verify --strict "$app"
"$app/Contents/MacOS/HohoType" --selftest >/dev/null
pkill -u "$(/usr/bin/id -u)" -x HohoType 2>/dev/null || true
if [ -d "$DEST" ]; then mv "$DEST" "$STAGE/previous"; fi
if ! mv "$app" "$DEST"; then
  if [ -d "$STAGE/previous" ]; then mv "$STAGE/previous" "$DEST"; open -g "$DEST"; fi
  exit 1
fi
"$DEST/Contents/MacOS/HohoType" --register
if [ "$ENABLE" = 1 ]; then
  "$DEST/Contents/MacOS/HohoType" --enable
fi
"$DEST/Contents/MacOS/HohoType" --status

# Start the new copy now instead of waiting for the system to do it. macOS
# stops starting an input method that died several times in a row, for every
# app that was open then, until that app is reopened; and stopping the old
# copy above leaves nothing running.
open -g "$DEST"
for _ in 1 2 3 4 5 6 7 8 9 10; do
  pgrep -u "$(/usr/bin/id -u)" -x HohoType >/dev/null && break
  sleep 0.5
done
if ! pgrep -u "$(/usr/bin/id -u)" -x HohoType >/dev/null; then
  echo "installed, but HoHo Type did not start: $DEST" >&2
  exit 1
fi
if [ -d "$STAGE/previous" ]; then mv "$STAGE/previous" "$HOME/.Trash/HohoType $(/bin/date +%Y%m%d-%H%M%S).app" || true; fi
rmdir "$STAGE" 2>/dev/null || true
echo "installed and running: $DEST"
