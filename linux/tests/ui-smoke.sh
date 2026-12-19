#!/usr/bin/env bash
# Run after installing the addon. Send keys only inside a private X server.
set -euo pipefail
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
case "${1:-gtk}" in
    gtk)
        cc -std=c11 -Wall -Wextra -Werror "$(dirname "$0")/gtk-entry.c" -o "$temp/entry" \
            $(pkg-config --cflags --libs gtk+-3.0)
        export GTK_IM_MODULE=fcitx GDK_BACKEND=x11 NO_AT_BRIDGE=1
        ;;
    qt)
        c++ -std=c++17 -fPIC -Wall -Wextra -Werror "$(dirname "$0")/qt-entry.cpp" -o "$temp/entry" \
            $(pkg-config --cflags --libs Qt5Widgets)
        export QT_IM_MODULE=fcitx QT_QPA_PLATFORM=xcb
        ;;
    *) echo "Usage: $0 [gtk|qt]" >&2; exit 2 ;;
esac
cd "$temp"
export HOME="$temp" XDG_CONFIG_HOME="$temp/config" XDG_DATA_HOME="$temp/data"
export XDG_CACHE_HOME="$temp/cache" XDG_RUNTIME_DIR="$temp/runtime"
export LC_ALL=C.UTF-8
unset WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS SESSION_MANAGER
mkdir -p "$XDG_CONFIG_HOME/fcitx5" "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
cat >"$XDG_CONFIG_HOME/fcitx5/profile" <<'PROFILE'
[Groups/0]
Name=Default
Default Layout=us
DefaultIM=hohotype

[Groups/0/Items/0]
Name=keyboard-us

[Groups/0/Items/1]
Name=hohotype

[GroupOrder]
0=Default
PROFILE

# Fcitx's default AltTriggerKeys consumes left Shift before the addon.
# Clear it only in this isolated profile to test HoHo Type's own toggles.
printf '[Hotkey/AltTriggerKeys]\n' >"$XDG_CONFIG_HOME/fcitx5/config"

dbus-run-session -- xvfb-run -a bash -eu <<'SESSION'
fcitx5 -D >fcitx.log 2>&1 &
daemon=$!
cleanup() {
    if [[ $? != 0 ]]; then tail -40 fcitx.log >&2; fi
    if [[ -n "$entry" ]]; then kill "$entry" 2>/dev/null || true; fi
    kill "$daemon" 2>/dev/null || true
    wait || true
}
entry=
trap cleanup EXIT
gdbus wait --session --timeout 10 org.fcitx.Fcitx5
./entry &
entry=$!
window=$(timeout 5 xdotool search --sync --onlyvisible --name '^HoHo (GTK|Qt) smoke$')
timeout 5 xdotool windowfocus --sync "$window"
for i in {1..100}; do
    fcitx5-remote -s hohotype
    if [[ $(fcitx5-remote -n) = hohotype ]]; then break; fi
    sleep 0.05
done
[[ $(fcitx5-remote -n) = hohotype ]] || { echo 'Could not activate hohotype' >&2; exit 1; }

check() {
    expected=$1
    shift
    xdotool key --delay 60 "$@"
    for i in {1..100}; do
        if [[ -f state && $(<state) = "$expected" ]]; then
            echo "PASS $* -> $expected"
            return
        fi
        sleep 0.03
    done
    echo "FAIL $* expected '$expected', got '$(cat state)'." >&2
    exit 1
}

# Activation count | committed text | preedit
check '0||我' h i
check '0|我|' space
check '0|我meeting.|' m e e t i n g period
check '1|我meeting.|' Return
check '1||' ctrl+a BackSpace
check '1|我。|' h i space period
check '2|我。|' Return
check '2||' ctrl+a BackSpace
check '2|我google.|com' h i space g o o g l e period c o m
check '2|我google.com|' Return
check '3|我google.com|' Return
check '3||' ctrl+a BackSpace
check '3||陳' n w
check '3||塵' Shift_L+space
check '3|塵|' 1
check '3||' ctrl+a BackSpace

# A Shift chord must not toggle English, but a tap on either side should.
check '3||我' h i
check '3||' Escape
xdotool key Shift_L
sleep 0.4
[[ $(fcitx5-remote -n) = hohotype ]]
check '3|hi|' h i
check '3||' ctrl+a BackSpace
# Use the Xvfb US keycode. xdotool's Shift_R keysym also sends Shift_L.
xdotool key 62
sleep 0.4
[[ $(fcitx5-remote -n) = hohotype ]]
check '3|我|' h i space

# The second tap may press Shift before the first tap's timer expires.
# The first switch commits the letters. The second restores mixed typing.
check '3||' ctrl+a BackSpace
check '3||我' h i
xdotool key --delay 40 Shift_L Shift_L
sleep 0.4
[[ $(fcitx5-remote -n) = hohotype ]]
check '3|hi|我' h i
check '3|hi我|' space

check '3||' ctrl+a BackSpace
check '3|神奈川県川崎市中原区丸子通|' semicolon 2 1 1 0 0 0 6 space
check '3||' ctrl+a BackSpace
check '3|神奈川県川崎市中原区丸子通|' 2 1 1 0 0 0 6 space

# An email may only replace its own automatic first choice.
check '3||' ctrl+a BackSpace
check '3|hi.ok@example.com|' h i period o k Shift_L+2 e x a m p l e period c o m
check '3||' ctrl+a BackSpace
check '3|我。ok@example.com|' h i space period o k Shift_L+2 e x a m p l e period c o m

# The same keys must pass through literally in a password field.
check 'password 3|hi |' Tab h i space
SESSION
