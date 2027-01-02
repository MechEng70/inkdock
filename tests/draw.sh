#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Tests writing over the screen in a private headless GNOME Shell with an
# imitated pen. Nothing appears in your session.
# Usage: tests/draw.sh [part ...]    parts: see the bottom of draw/test.py
# INKDOCK_UI_SHOTS=<folder> also saves pictures there.
#        tests/draw.sh --real-chip <part ...>    only for the parts that measure
# All others draw with the processor, see desktop/sandbox.sh. The measurements say
# nothing then, so they are never part of the full check.
set -u
cd "$(dirname "$0")/.." || exit 1
measuring=" speed far_speed far_speed_4k heavy copy sketch sketch_large "
real=no
[ "${1:-}" != --real-chip ] || real=yes
for p in "${@:$([ "$real" = yes ] && echo 2 || echo 1)}"; do
  is_measuring=no
  [[ $measuring != *" $p "* ]] || is_measuring=yes
  [ "$is_measuring" = "$real" ] && continue
  if [ "$real" = yes ]; then
    echo "FAIL  $p does not measure, so it needs no --real-chip"
  else
    echo "FAIL  $p measures how fast the graphics chip is. That can freeze this desktop: tests/draw.sh --real-chip $p"
  fi
  exit 1
done
if [ "$real" = yes ]; then
  [ $# -gt 1 ] || {
    echo "FAIL  say which part: tests/draw.sh --real-chip <$(xargs <<<"$measuring" | tr ' ' '|')>"
    exit 1
  }
  if [ "${INKDOCK_LIMITED:-}" != 1 ]; then
    echo "WARNING: this draws on the real graphics chip. It has hung three times in tests"
    echo "like this one, and the whole desktop froze with it. Save your work and end every"
    echo "recording and call first. Starting in 20 seconds, Ctrl+C stops it."
    sleep 20
  fi
fi
. tests/desktop/sandbox.sh
turns=(
  "draws tools colors colors_both colors_palm below ends offer offer_looks joints odd"
  "alone real far far_ends far_sizes far_upright main_toolbar lower_main bare"
  "taps taps_bar taps_bar_lower"
)
if [ $# = 0 ]; then
  take_turns "$PWD/tests/draw.sh" "${turns[@]}"
  exit
fi
[ "${INKDOCK_LIMITED:-}" = 1 ] || exec scripts/limited.sh "$PWD/tests/draw.sh" "$@"
[ "$real" = no ] || shift
for tool in bwrap gnome-shell glib-compile-schemas dbus-run-session gcc g-ir-scanner g-ir-compiler; do
  command -v "$tool" >/dev/null || {
    echo "FAIL  $tool is missing"
    exit 1
  }
done
programs=${INKDOCK_PROGRAMS:-$PWD/target/debug}

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
tests/draw/build-pen.sh "$tmp/pen" || {
  echo "FAIL  the imitated pen does not build"
  exit 1
}
mutter=/usr/lib64/mutter-51
failed=0
pen=InkDockPen-1
g-ir-compiler --includedir=extension/describe "extension/$pen.gir" -o "$tmp/$pen.typelib"
if cmp -s "$tmp/$pen.typelib" "extension/inkdock@inkdock.org/$pen.typelib"; then
  echo "ok    the description of the pressure is made from its source"
else
  echo "FAIL  make it again: g-ir-compiler --includedir=extension/describe extension/$pen.gir -o extension/inkdock@inkdock.org/$pen.typelib"
  failed=1
fi
GI_TYPELIB_PATH=$mutter LD_LIBRARY_PATH=$mutter gjs -m tests/draw/pressure.test.js 2>&1 |
  grep -oE '(ok|FAIL)  .*' || failed=1
cat >"$tmp/inner.sh" <<'INNER'
export DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS
if [ "$2" = share ] || [ "$2" = far_share ]; then
  pipewire >"$1/pipewire.log" 2>&1 &
  wireplumber >"$1/wireplumber.log" 2>&1 &
fi
third= lower="--virtual-monitor 2880x864@120"
[ "$2" != bare ] || lower=
case $2 in
  copy | joints | far | far_ends | far_share | far_speed | main_toolbar | lower_main | bare) third="--virtual-monitor 1920x1080@60" ;;
  far_pictures) third="--virtual-monitor 2560x1440@60 --virtual-monitor 2560x1440@60" ;;
  far_speed_4k) third="--virtual-monitor 3840x2160@60" ;;
  far_sizes | far_upright) third="--virtual-monitor 1920x1080@60 --virtual-monitor 2560x1440@60 --virtual-monitor 3840x2160@60" ;;
esac
# The main screen is like the real one: 2880 x 1800 at 120 pictures a second.
# shellcheck disable=SC2086 # An empty $lower or $third must not become an empty argument.
gnome-shell --headless --wayland --no-x11 --wayland-display=inkdock-test \
  --virtual-monitor 2880x1800@120 $lower $third \
  >"$1/shell.log" 2>&1 &
export WAYLAND_DISPLAY=inkdock-test INKDOCK_SHELL=$!
python3 -I tests/draw/test.py "$2"
echo $? >"$1/status"
kill "$INKDOCK_SHELL"
INNER

session() {
  local dir=$tmp/$1
  local share=$dir/home/data
  local chip=() software=("${SOFTWARE[@]}") watch=(bash "$PWD/tests/desktop/watch.sh" "$dir/chip")
  [ "$real" = no ] || chip=(--dev-bind /dev/dri /dev/dri) software=() watch=()
  local computer=UX8402VV lower=Meta-1 size=312x195
  [ "$1" != bare ] || computer=plain lower=none size=400x250
  mkdir -p "$share/gnome-shell/extensions" "$dir/home/config/glib-2.0/settings" "$dir/tmp"
  mkdir -m 700 "$dir/run"
  cp -r tests/draw/helper@inkdock.test extension/inkdock@inkdock.org \
    "$share/gnome-shell/extensions/"
  mkdir "$share/gnome-shell/extensions/inkdock@inkdock.org/icons"
  cp data/icons/*-symbolic.svg "$share/gnome-shell/extensions/inkdock@inkdock.org/icons/"
  echo "XDG_PICTURES_DIR=\"\$HOME/Pictures\"" >"$dir/home/config/user-dirs.dirs"
  glib-compile-schemas --strict \
    "$share/gnome-shell/extensions/inkdock@inkdock.org/schemas" || return
  local extensions="'helper@inkdock.test'"
  # These use InkDock as it is installed, with a stand-in for its command. The
  # others only load Markup.
  case $1 in
    real | offer_looks | main_toolbar | lower_main | bare | pictures | far_pictures | colors_pictures)
      extensions+=", 'inkdock@inkdock.org'"
      mkdir -p "$dir/home/.local/bin"
      cp tests/toolbar/inkdock "$dir/home/.local/bin/"
      HOME=$dir/home tests/toolbar/inkdock on
      ;;
  esac
  cat >"$dir/home/config/glib-2.0/settings/keyfile" <<KEYS
[org/gnome/shell]
enabled-extensions=[$extensions]
welcome-dialog-last-shown-version='99'
[org/gnome/desktop/interface]
enable-hot-corners=false
enable-animations=false
[org/gnome/mutter]
experimental-features=['scale-monitor-framebuffer']
KEYS
  timeout --kill-after=5 "${INKDOCK_DRAW_LIMIT:-150}" "${SANDBOX[@]}" "${chip[@]}" \
    --unshare-net env -i "${software[@]}" \
    PATH="$PATH" LANG=C.UTF-8 HOME="$dir/home" TMPDIR="$dir/tmp" \
    XDG_RUNTIME_DIR="$dir/run" XDG_CONFIG_HOME="$dir/home/config" \
    XDG_DATA_HOME="$share" XDG_CACHE_HOME="$dir/home/cache" \
    GSETTINGS_BACKEND=keyfile GIO_USE_VFS=local GTK_A11Y=none \
    GDK_BACKEND=wayland GDK_DEBUG=no-portals ADW_DISABLE_PORTAL=1 \
    GI_TYPELIB_PATH="$tmp/pen" INKDOCK_PROGRAMS="$programs" \
    INKDOCK_TEST_MAIN_SCREEN=Meta-0 INKDOCK_TEST_COMPUTER="$computer" INKDOCK_TEST_LOWER_SCREEN="$lower" \
    INKDOCK_TEST_MAIN_SIZE="$size" \
    ${INKDOCK_UI_SHOTS:+INKDOCK_UI_SHOTS="$INKDOCK_UI_SHOTS"} \
    "${watch[@]}" \
    dbus-run-session -- bash "$tmp/inner.sh" "$dir" "$1" >"$dir/log" 2>&1
}

for p in "$@"; do
  session "$p"
  grep -E '^(ok|FAIL|note) ' "$tmp/$p/log"
  [ "$real" = yes ] || check_chip "$tmp/$p/chip" || failed=1
  grep -E '^FAIL ' "$tmp/$p/log" | sed "s/^FAIL  /&$p: /" >>"$tmp/failed"
  status=$(cat "$tmp/$p/status" 2>/dev/null || echo "did not finish")
  errors=$(grep -E 'JS ERROR|InkDock:|CRITICAL|ERROR|already disposed' "$tmp/$p/shell.log" |
    grep -vE 'a mistake made by the test|Escape is taken by something else|the picture was not saved|proxy for user')
  # GNOME says so itself, also without InkDock, when a screen with a fullscreen
  # window goes away.
  [ "$p" != bare ] ||
    errors=$(grep -vE 'libmutter-CRITICAL .*(meta_workspace_get_work_area_for_monitor|meta_monitor_manager_get_logical_monitor_from_number): assertion' <<<"$errors")
  [ -z "${INKDOCK_DRAW_LOGS:-}" ] || cp "$tmp/$p/shell.log" "$INKDOCK_DRAW_LOGS/$p.log"
  [ -z "${INKDOCK_DRAW_LOGS:-}" ] || cp "$tmp/$p/log" "$INKDOCK_DRAW_LOGS/$p.test.log"
  if [ "$status" != 0 ] || [ -n "$errors" ]; then
    echo "FAIL  $p: status $status"
    echo "$errors" | head -40
    grep -vE '^(ok|note)|dbus-daemon|libva|^$' "$tmp/$p/log" | tail -20
    failed=1
  fi
done
# Once more at the end, because the full check shows only the last lines.
cat "$tmp/failed"
exit "$failed"
