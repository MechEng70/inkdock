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
  --virtual-monitor 1920x1200 --virtual-monitor 2880x864 \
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

# Each part has a desktop of its own, one after the other: together they need
# more memory than the computer can spare. session <part>
session() {
  local dir=$tmp/$1
  local share=$dir/home/data
  mkdir -p "$share/gnome-shell/extensions" "$share/dbus-1/services" \
    "$dir/home/config/glib-2.0/settings" "$dir/tmp" "$dir/home/.local/bin"
  mkdir -m 700 "$dir/run"
  cp -r extension/inkdock@inkdock.org tests/shell/probe@inkdock.test \
    "$share/gnome-shell/extensions/"
  mkdir "$share/gnome-shell/extensions/inkdock@inkdock.org/icons"
  cp data/icons/*-symbolic.svg "$share/gnome-shell/extensions/inkdock@inkdock.org/icons/"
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
  # With process numbers of its own, so nothing that GNOME starts outlives it.
  timeout --kill-after=5 55 bwrap --dev-bind / / --proc /proc \
    --unshare-pid --die-with-parent env -i \
    PATH="$PATH" LANG=C.UTF-8 HOME="$dir/home" TMPDIR="$dir/tmp" \
    XDG_RUNTIME_DIR="$dir/run" XDG_CONFIG_HOME="$dir/home/config" \
    XDG_DATA_HOME="$share" XDG_CACHE_HOME="$dir/home/cache" \
    GSETTINGS_BACKEND=keyfile GIO_USE_VFS=local GTK_A11Y=none \
    GDK_BACKEND=wayland GDK_DEBUG=no-portals ADW_DISABLE_PORTAL=1 \
    INKDOCK_TEST_LOWER_SCREEN=Meta-1 INKDOCK_TEST_MAIN_SCREEN=Meta-0 \
    ${INKDOCK_UI_SHOTS:+INKDOCK_UI_SHOTS="$INKDOCK_UI_SHOTS"} \
    dbus-run-session -- bash "$tmp/inner.sh" "$dir" "$1" >"$dir/log" 2>&1
}

parts=(buttons screens box app sketch pad pad-places shown hide-left
  hide-right palm-left palm-right icon menu menu-waits about off no-switch pens)
[ $# -gt 0 ] && parts=("$@")
for p in "${parts[@]}"; do
  session "$p"
done

failed=0
for p in "${parts[@]}"; do
  grep -E '^(ok|FAIL) ' "$tmp/$p/log"
  status=$(cat "$tmp/$p/status" 2>/dev/null || echo "did not finish")
  errors=$(grep -A8 -E 'JS ERROR|InkDock:|inkdock@inkdock.org|already disposed|does not match' "$tmp/$p/shell.log")
  if [ "$status" != 0 ] || [ -n "$errors" ]; then
    echo "FAIL  $p: status $status"
    echo "$errors"
    grep -vE '^ok|dbus-daemon|WARNING|Message|libva|^$' "$tmp/$p/log" | tail -20
    failed=1
  fi
done
exit "$failed"
