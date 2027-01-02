#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Tests the toolbar in a private headless GNOME Shell with three virtual
# screens, a stand-in service and the real signing app. Nothing appears in your
# session. Usage: tests/toolbar.sh [part ...]
# INKDOCK_UI_SHOTS=<folder> also saves pictures there.
set -u
cd "$(dirname "$0")/.." || exit 1
. tests/desktop/sandbox.sh
turns=(
  "buttons screens box app sketch pad pad-places shown hide-left hide-right
    palm-left palm-right themes custom fields complete complete-over"
  "states see-through-usual see-through-dark see-through-light
    see-through-lilac see-through-blue numbers pad-size icon menu menu-waits
    about off no-switch mic-key"
  "pens update update-beta1 unused-color markup markup-untested together layout layout-looks
    layout-settings"
  "main-choice main-alone main-unknown main-panel main-looks main-edge
    main-docks main-apps main-fine main-small main-large"
)
if [ $# = 0 ]; then
  take_turns "$PWD/tests/toolbar.sh" "${turns[@]}"
  exit
fi
[ "${INKDOCK_LIMITED:-}" = 1 ] || exec scripts/limited.sh "$PWD/tests/toolbar.sh" "$@"
for tool in bwrap gnome-shell dbus-run-session glib-compile-schemas python3; do
  command -v "$tool" >/dev/null || {
    echo "FAIL  $tool is missing"
    exit 1
  }
done
# check.sh has built it already.
programs=${INKDOCK_PROGRAMS:-$PWD/target/debug}
[ -n "${INKDOCK_PROGRAMS:-}" ] || cargo build --quiet --locked -p sign-app || exit 1

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cat >"$tmp/inner.sh" <<'INNER'
# Keeps the test shell away from the real login manager and power service.
export DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS
# Only the number pad needs programs through XWayland.
x11=--no-x11
[ "$2" = pad ] && x11=
# shellcheck disable=SC2086 # An empty $x11 must not become an empty argument.
gnome-shell --headless --wayland $x11 --wayland-display=inkdock-test \
  --virtual-monitor "$3" --virtual-monitor 2880x864 \
  --virtual-monitor 2560x1440 >"$1/shell.log" 2>&1 &
export WAYLAND_DISPLAY=inkdock-test
for _ in $(seq 150); do
  gdbus call --session --dest org.inkdock.Probe --object-path /probe \
    --method org.inkdock.Probe.Desk >/dev/null 2>&1 && break
  sleep 0.1
done
python3 -I tests/toolbar/test.py "$2"
echo $? >"$1/status"
kill %1
INNER

# Which computer it is. The parts "main" are about the main screen, most of them
# on one without a lower screen. Sets the size of the main screen in pixels and in
# millimetres.
computer() {
  computer=UX8402VV main=1920x1200 size=312x195
  case $1 in
  main-small) computer=plain main=1920x1080 size=309x174 ;;
  main-large) computer=plain main=2880x1800 size=302x189 ;;
  main-fine) computer=plain size=160x100 ;;
  main-unknown | main-panel) computer=screenpad ;;
  main-choice) ;;
  main-*) computer=plain ;;
  esac
}

# Each part has a desktop of its own, one after the other: together they need
# more memory than the computer can spare. session <part>
session() {
  local dir=$tmp/$1
  local share=$dir/home/data
  local computer main size
  computer "$1"
  mkdir -p "$share/gnome-shell/extensions" "$share/dbus-1/services" \
    "$dir/home/config/glib-2.0/settings" "$dir/tmp" "$dir/home/.local/bin"
  mkdir -m 700 "$dir/run"
  cp -r extension/inkdock@inkdock.org tests/shell/probe@inkdock.test \
    "$share/gnome-shell/extensions/"
  mkdir "$share/gnome-shell/extensions/inkdock@inkdock.org/icons"
  cp data/icons/*-symbolic.svg "$share/gnome-shell/extensions/inkdock@inkdock.org/icons/"
  # As install.sh does it.
  sed -i 's/^  "version-name": .*/&\n  "commit": "1a2b3c4",/' \
    "$share/gnome-shell/extensions/inkdock@inkdock.org/metadata.json"
  # As if this GNOME were newer than those that Markup was tested with.
  [ "$1" != markup-untested ] ||
    sed -i 's/^const TESTED = .*/const TESTED = ["1"];/' \
      "$share/gnome-shell/extensions/inkdock@inkdock.org/tested.js"
  # Buttons as later versions may have them. Only here, nobody ever gets them.
  if [[ $1 = layout* ]]; then
    local own=$share/gnome-shell/extensions/inkdock@inkdock.org
    sed -i '/id: "markup", title/r tests/toolbar/later-buttons.txt' "$own/buttons.js"
    sed -i '/^    this._cells = \[\];/r tests/toolbar/later-actors.txt' "$own/toolbar.js"
    [ "$(grep -c later- "$own/buttons.js" "$own/toolbar.js" | cut -d: -f2 | xargs)" = "5 5" ] || return
  fi
  cp tests/toolbar/inkdock "$dir/home/.local/bin/"
  HOME=$dir/home tests/toolbar/inkdock on
  rm "$dir/home/asked"
  glib-compile-schemas --strict \
    "$share/gnome-shell/extensions/inkdock@inkdock.org/schemas" || return
  sed "s#@PROGRAM@#$programs/inkdock-sign#" data/org.inkdock.Sign.service \
    >"$share/dbus-1/services/org.inkdock.Sign.service"
  cat >"$dir/home/config/glib-2.0/settings/keyfile" <<'KEYS'
[org/gnome/shell]
enabled-extensions=['probe@inkdock.test','inkdock@inkdock.org']
welcome-dialog-last-shown-version='99'
[org/gnome/desktop/interface]
enable-hot-corners=false
enable-animations=false
KEYS
  # These are for pictures. GNOME would show one about the missing login manager.
  [[ $1 != main-@(small|large) ]] ||
    printf '[org/gnome/desktop/notifications]\nshow-banners=false\n' >>"$dir/home/config/glib-2.0/settings/keyfile"
  # As InkDock 1763172 stored it, before the toolbar could be on another screen.
  if [ "$1" = update ]; then
    cat tests/toolbar/settings-1763172.ini >>"$dir/home/config/glib-2.0/settings/keyfile"
    mkdir "$dir/home/config/inkdock"
    cp tests/toolbar/colors-1763172.ini "$dir/home/config/inkdock/sketch-colors.ini"
  fi
  # As somebody with the public beta 1 may have it.
  [ "$1" != update-beta1 ] ||
    cat tests/toolbar/settings-beta1.ini >>"$dir/home/config/glib-2.0/settings/keyfile"
  # With process numbers of its own, so nothing that GNOME starts outlives it.
  # And with its own /tmp: XWayland leaves a lock there when it is killed, and
  # after 50 of them GNOME no longer starts.
  timeout --kill-after=5 110 "${SANDBOX[@]}" --tmpfs /tmp \
    --bind "$PWD" "$PWD" --bind "$tmp" "$tmp" \
    ${INKDOCK_UI_SHOTS:+--bind "$INKDOCK_UI_SHOTS" "$INKDOCK_UI_SHOTS"} \
    env -i "${SOFTWARE[@]}" \
    PATH="$PATH" LANG=C.UTF-8 HOME="$dir/home" TMPDIR="$dir/tmp" \
    XDG_RUNTIME_DIR="$dir/run" XDG_CONFIG_HOME="$dir/home/config" \
    XDG_DATA_HOME="$share" XDG_CACHE_HOME="$dir/home/cache" \
    GSETTINGS_BACKEND=keyfile GIO_USE_VFS=local GTK_A11Y=none \
    GDK_BACKEND=wayland GDK_DEBUG=no-portals ADW_DISABLE_PORTAL=1 \
    INKDOCK_TEST_LOWER_SCREEN=Meta-1 INKDOCK_TEST_MAIN_SCREEN=Meta-0 \
    INKDOCK_TEST_COMPUTER="$computer" INKDOCK_TEST_MAIN_SIZE="$size" \
    ${INKDOCK_UI_SHOTS:+INKDOCK_UI_SHOTS="$INKDOCK_UI_SHOTS"} \
    bash "$PWD/tests/desktop/watch.sh" "$dir/chip" \
    dbus-run-session -- bash "$tmp/inner.sh" "$dir" "$1" "$main" >"$dir/log" 2>&1
}

parts=("$@")
for p in "${parts[@]}"; do
  session "$p"
done

failed=0
for p in "${parts[@]}"; do
  grep -E '^(ok|FAIL) ' "$tmp/$p/log"
  check_chip "$tmp/$p/chip" || failed=1
  status=$(cat "$tmp/$p/status" 2>/dev/null || echo "did not finish")
  # These are made on purpose, see mic_key in test.py.
  errors=$(grep -vE 'InkDock: (planted|.*NoReply: it ended)$' "$tmp/$p/shell.log" | grep -A8 -E 'JS ERROR|InkDock:|inkdock@inkdock.org|already disposed|does not match|not in the stage')
  if [ "$status" != 0 ] || [ -n "$errors" ]; then
    echo "FAIL  $p: status $status"
    echo "$errors"
    grep -vE '^ok|dbus-daemon|WARNING|Message|libva|^$' "$tmp/$p/log" | tail -20
    failed=1
  fi
done
exit "$failed"
