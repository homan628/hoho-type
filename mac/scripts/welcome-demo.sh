#!/bin/bash
# Render the actual welcome and settings views using only in-memory profiles.
set -euo pipefail

mac="$(cd "$(dirname "$0")/.." && pwd)"
output="$(dirname "$mac")/docs/images"
scratch="$(mktemp -d "${TMPDIR:-/tmp}/hoho-welcome.XXXXXX")"
trap 'rm -rf "$scratch"' EXIT
export HOHO_ENGINE=stub

swift build --package-path "$mac" --scratch-path "$scratch/build" --product hoho-tool
bin="$(swift build --package-path "$mac" --scratch-path "$scratch/build" --show-bin-path)"
"$bin/hoho-tool" guide "$scratch/previews" > /dev/null
mkdir -p "$output"
cp "$scratch/previews/welcome-zh-Hant-1.png" "$output/welcome.png"
cp "$scratch/previews/welcome-zh-Hant-2.png" "$output/welcome-style.png"
for name in settings typing dictionary snippets appearance; do
    cp "$scratch/previews/$name.png" "$output/$name.png"
done
