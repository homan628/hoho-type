#!/bin/bash
# Removes hoho type from this user's input methods. The user's folder
# (~/Library/Application Support/hoho type) is left as it is. Safe to run again.
set -euo pipefail
export PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH"

DEST="$HOME/Library/Input Methods/HohoType.app"

if [ -L "$DEST" ] || { [ -e "$DEST" ] && [ "$(plutil -extract CFBundleIdentifier raw -o - "$DEST/Contents/Info.plist" 2>/dev/null)" != "org.hohotype.inputmethod.HohoType" ]; }; then
  echo "Different input method at $DEST, refusing to remove it." >&2
  exit 1
fi

# Take the entries out of the input menu first; the system then switches to
# another input source by itself if hoho type was the one in use.
if [ -x "$DEST/Contents/MacOS/HohoType" ]; then
  "$DEST/Contents/MacOS/HohoType" --disable || true
fi

if [ -d "$DEST" ]; then
  pkill -u "$(/usr/bin/id -u)" -x HohoType 2>/dev/null || true
  rm -rf "$DEST"
  echo "removed $DEST"
else
  echo "not installed: $DEST"
fi
