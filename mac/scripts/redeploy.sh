#!/bin/bash
# Brings this Mac's hoho type up to origin/main: fast-forwards the main
# checkout, builds and installs. The input menu's "redeploy" line runs it in
# Terminal; it can also be run by hand.
#
#   mac/scripts/redeploy.sh
set -euo pipefail
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin:$PATH"

MAC="$(cd "$(dirname "$0")/.." && pwd)"
ROOT="$(dirname "$MAC")"
cd "$ROOT"

echo "HoHo Type 重新部署：$ROOT"
if [ -n "$(git status --porcelain)" ]; then
  echo "主 checkout 有未 commit 的改動，先處理它們再試：" >&2
  git status --short >&2
  exit 1
fi
if [ "$(git branch --show-current)" != "main" ]; then
  echo "主 checkout 不在 main（在 $(git branch --show-current)），不替你切換；切回 main 再試" >&2
  exit 1
fi
git fetch origin
git merge -q --ff-only origin/main
echo "main 在 $(git log -1 --format='%h %s')"
"$MAC/scripts/build.sh"
"$MAC/scripts/install.sh"
echo
echo "完成：$(git log -1 --format='%h %ad' --date=format:'%Y-%m-%d %H:%M')。輸入法選單的「版本」一行會顯示這個 commit。"
