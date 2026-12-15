#!/bin/bash
# Runs the shell's tests (always against the stand-in engine) and redraws the
# previews of the candidate window, the badge and the settings window in
# mac/build/preview/ (see README).
set -euo pipefail
export PATH="/usr/bin:/bin:/usr/sbin:/sbin:$PATH"

MAC="$(cd "$(dirname "$0")/.." && pwd)"
SCRATCH="$MAC/build/spm-stub"
export HOHO_ENGINE=stub

swift test --package-path "$MAC" --scratch-path "$SCRATCH" "$@"

swift build --package-path "$MAC" --scratch-path "$SCRATCH" --product hoho-tool
BIN="$(swift build --package-path "$MAC" --scratch-path "$SCRATCH" --show-bin-path)"
"$BIN/hoho-tool" preview "$MAC/build/preview"
