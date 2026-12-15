#!/bin/bash
# Capture the real Mac candidate view with a temporary, empty profile.
# Build the real Mac target first. No system input source is selected.
set -euo pipefail
mac="$(cd "$(dirname "$0")/.." && pwd)"
root="$(dirname "$mac")"
scratch="$mac/build/spm-real"
bin="$(swift build --package-path "$mac" --scratch-path "$scratch" -c release --show-bin-path)"
app="$mac/build/HohoType.app"
library="$root/target/release/libhoho.a"
test -d "$app/Contents/Resources/dict" && test -f "$library" || {
  echo "Build the dictionaries and run mac/scripts/build.sh first." >&2; exit 1
}
mkdir -p "$root/docs/images"
swiftc -swift-version 5 -target "$(uname -m)-apple-macosx13.0" \
  -I "$bin/Modules" -I "$bin/HohoObjCSupport.build" \
  -I "$mac/Sources/CHoho" -I "$mac/Sources/HohoObjCSupport/include" \
  "$mac/scripts/demo.swift" "$bin"/HohoTypeKit.build/*.swift.o \
  "$bin"/HohoObjCSupport.build/*.o "$library" -framework Carbon \
  -framework InputMethodKit -liconv -o "$mac/build/demo"
"$mac/build/demo" "$app/Contents/Resources" "$root/docs/images"
