#!/bin/bash
# Builds mac/build/HohoType.app.
#
#   mac/scripts/build.sh                 with the real engine, target/release/libhoho.a
#                                        (built first with cargo when it is there)
#   mac/scripts/build.sh --engine stub   with the stand-in (mac/Sources/HohoStub)
#
# Environment: HOHO_ENGINE=real|stub does the same as --engine;
# HOHO_ENGINE_LIB is another path for the real library;
# HOHO_SIGN_IDENTITY is the signing identity (default "-", ad hoc).
set -euo pipefail
# Resolve Python before system tools take precedence on PATH.
PYTHON3="$(command -v python3 || true)"
if [ -z "$PYTHON3" ] || ! "$PYTHON3" -I -c 'import tomllib' 2>/dev/null; then
  echo "Python 3.11 or newer is required on PATH for dictionary notices." >&2
  exit 1
fi
export PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH"

MAC="$(cd "$(dirname "$0")/.." && pwd)"
ROOT="$(dirname "$MAC")"
BUILD="$MAC/build"
APP="$BUILD/HohoType.app"

ENGINE="${HOHO_ENGINE:-real}"
SOURCE_ROOT=1
while [ $# -gt 0 ]; do
  case "$1" in
    --engine) ENGINE="${2:-}"; shift 2 ;;
    --engine=*) ENGINE="${1#--engine=}"; shift ;;
    --no-source-root) SOURCE_ROOT=0; shift ;;
    *) echo "usage: build.sh [--engine real|stub] [--no-source-root]" >&2; exit 2 ;;
  esac
done

# Keep machine-specific paths out of release diagnostics and DWARF.
swift_options=(-c release)
if [ "$SOURCE_ROOT" = 0 ]; then
  swift_options+=(-Xswiftc -file-prefix-map -Xswiftc "$ROOT=/hoho-type"
                 -debug-info-format none
                 -Xcc "-ffile-prefix-map=$ROOT=/hoho-type")
  if [ -z "${CARGO_ENCODED_RUSTFLAGS:-}" ] && [ -z "${RUSTFLAGS:-}" ]; then
    export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/build"$'\x1f'"--remap-path-prefix=$ROOT=/hoho-type"
  fi
fi

case "$ENGINE" in
  stub) ;;
  real)
    if [ -z "${HOHO_ENGINE_LIB:-}" ]; then
      # Brought up to date first, so the app never links an engine older than the code.
      CARGO="$(PATH="$HOME/.cargo/bin:$PATH" command -v cargo || true)"
      if [ -n "$CARGO" ]; then
        "$CARGO" build --release -p hoho-ffi --manifest-path "$ROOT/Cargo.toml"
      fi
    fi
    HOHO_ENGINE_LIB="${HOHO_ENGINE_LIB:-$ROOT/target/release/libhoho.a}"
    if [ ! -f "$HOHO_ENGINE_LIB" ]; then
      echo "the real engine is not built: $HOHO_ENGINE_LIB is missing" >&2
      echo "build it with:" >&2
      echo "  cargo build --release -p hoho-ffi --manifest-path \"$ROOT/Cargo.toml\"" >&2
      echo "or build with the stand-in: mac/scripts/build.sh --engine stub" >&2
      exit 1
    fi
    export HOHO_ENGINE_LIB
    ;;
  *) echo "unknown engine '$ENGINE' (real or stub)" >&2; exit 2 ;;
esac
export HOHO_ENGINE="$ENGINE"

# Each engine has its own build folder, so switching never mixes objects.
SCRATCH="$BUILD/spm-$ENGINE"
BIN="$(swift build --package-path "$MAC" --scratch-path "$SCRATCH" -c release --show-bin-path)"
# SwiftPM cannot see changes to the Rust archive passed through -Xlinker.
# Relink the cached executable when only the engine has changed.
if [ "$ENGINE" = real ] && [ "$HOHO_ENGINE_LIB" -nt "$BIN/HohoType" ]; then
  rm -f "$BIN/HohoType"
fi
swift build --package-path "$MAC" --scratch-path "$SCRATCH" "${swift_options[@]}"

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$MAC/Resources/Info.plist" "$APP/Contents/Info.plist"
# The build's time and commit, shown in the input menu; and the main checkout
# of the source, for the menu's "redeploy" line (a worktree names the checkout
# it belongs to). Releases leave the source out: --no-source-root.
BUILD_TIME="$(date '+%Y-%m-%d %H:%M')"
COMMIT="$(git -C "$ROOT" rev-parse --short HEAD 2>/dev/null || echo unknown)"
if [ -n "$(git -C "$ROOT" status --porcelain 2>/dev/null)" ]; then COMMIT="$COMMIT+"; fi
plutil -insert HohoBuildTime -string "$BUILD_TIME" "$APP/Contents/Info.plist"
plutil -insert HohoBuildCommit -string "$COMMIT" "$APP/Contents/Info.plist"
if [ "$SOURCE_ROOT" = 1 ]; then
  COMMON="$(git -C "$ROOT" rev-parse --path-format=absolute --git-common-dir 2>/dev/null || true)"
  MAIN_ROOT="${COMMON:+$(dirname "$COMMON")}"
  plutil -insert HohoSourceRoot -string "${MAIN_ROOT:-$ROOT}" "$APP/Contents/Info.plist"
fi
cp "$BIN/HohoType" "$APP/Contents/MacOS/HohoType"
if [ "$SOURCE_ROOT" = 0 ]; then
  strip -S "$APP/Contents/MacOS/HohoType"
fi
cp -R "$MAC/Resources/"*.lproj "$APP/Contents/Resources/"
# Barlow for the candidate window and the settings window (SIL OFL 1.1, the
# licence goes with the fonts). The shell falls back to system fonts without them.
mkdir -p "$APP/Contents/Resources/Fonts"
cp "$MAC/Resources/Fonts/"*.ttf "$MAC/Resources/Fonts/Barlow-OFL.txt" "$APP/Contents/Resources/Fonts/"
cp "$BIN/hoho-tool" "$BUILD/hoho-tool"
"$BUILD/hoho-tool" icons "$APP/Contents/Resources" >/dev/null

# Only ship the shared dictionary inventory. Development builds may use
# a subset, but a release must never silently drop a language.
mkdir -p "$APP/Contents/Resources/dict"
while IFS= read -r name; do
  case "$name" in
    */*|.*|"") echo "invalid dictionary name" >&2; exit 1 ;;
  esac
  file="$ROOT/data/dict/$name"
  if [ -f "$file" ] && [ -s "$file" ] && [ ! -L "$file" ]; then
    cp -c "$file" "$APP/Contents/Resources/dict/$name"
  elif [ "$ENGINE" = real ] && [ "$SOURCE_ROOT" = 0 ]; then
    echo "missing or invalid dictionary: $name" >&2
    exit 1
  fi
done < "$ROOT/data/dictionary-files.txt"
DICT_COUNT="$(find "$APP/Contents/Resources/dict" -type f | wc -l | tr -d ' ')"
if [ "$ENGINE" = real ] && [ "$DICT_COUNT" = 0 ]; then
  echo "warning: data/dict has no dictionaries; the engine will not open" >&2
fi

# The data sources, libraries and fonts with their licences, for the About page.
PATH="$HOME/.cargo/bin:$PATH" "$PYTHON3" -I "$MAC/scripts/notices.py" "$BUILD/notices.json" >/dev/null
cp "$BUILD/notices.json" "$APP/Contents/Resources/notices.json"

plutil -lint "$APP/Contents/Info.plist" >/dev/null
codesign --force --sign "${HOHO_SIGN_IDENTITY:--}" --timestamp=none "$APP"

echo "built $APP"
echo "engine: $ENGINE   dictionary files: $DICT_COUNT"
