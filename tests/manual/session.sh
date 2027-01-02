#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# A private headless GNOME session without network and with an empty home, for
# the tests with real programs in this folder.
# Usage: tests/manual/session.sh <script.py> <picture or -> [argument ...]
set -u
script=$1 picture=$2
shift 2
cd "$(dirname "$0")/../.." || exit 1
[ "${INKDOCK_LIMITED:-}" = 1 ] || exec scripts/limited.sh "$PWD/tests/manual/session.sh" "$script" "$picture" "$@"
. tests/desktop/sandbox.sh
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
mkdir -p "$dir/home/data/gnome-shell/extensions" "$dir/home/config/glib-2.0/settings" "$dir/tmp"
mkdir -m 700 "$dir/run"
# The session has its own /tmp.
[ "$picture" = - ] || cp "$picture" "$dir/tmp/sketch.png"
cp -r tests/shell/probe@inkdock.test extension/inkdock@inkdock.org \
  "$dir/home/data/gnome-shell/extensions/"
ours=$dir/home/data/gnome-shell/extensions/inkdock@inkdock.org
mkdir "$ours/icons"
cp data/icons/*-symbolic.svg "$ours/icons/"
glib-compile-schemas --strict "$ours/schemas" || exit 1
cat >"$dir/home/config/glib-2.0/settings/keyfile" <<'K'
[org/gnome/shell]
enabled-extensions=['probe@inkdock.test','inkdock@inkdock.org']
welcome-dialog-last-shown-version='99'
[org/gnome/desktop/interface]
enable-animations=false
K
cat >"$dir/inner.sh" <<'I'
export DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS
gnome-shell --headless --wayland --wayland-display=inkdock-test \
  --virtual-monitor 2880x1800 >"$TMPDIR/shell.log" 2>&1 &
export WAYLAND_DISPLAY=inkdock-test
python3 -I "$@"
status=$?
kill %1
exit "$status"
I
timeout --kill-after=5 170 "${SANDBOX[@]}" --tmpfs /tmp \
  --unshare-net env -i "${SOFTWARE[@]}" \
  PATH="$PATH" LANG=en_US.UTF-8 HOME="$dir/home" TMPDIR="$dir/tmp" \
  XDG_RUNTIME_DIR="$dir/run" XDG_CONFIG_HOME="$dir/home/config" \
  XDG_DATA_HOME="$dir/home/data" XDG_CACHE_HOME="$dir/home/cache" \
  GSETTINGS_BACKEND=keyfile GIO_USE_VFS=local \
  bash "$PWD/tests/desktop/watch.sh" "$dir/chip" \
  dbus-run-session -- bash "$dir/inner.sh" "tests/manual/$script" "$@" 2>"$dir/errors"
status=$?
check_chip "$dir/chip" || status=1
[ -z "${INKDOCK_UI_SHOTS:-}" ] || cp "$dir"/tmp/*.png "$INKDOCK_UI_SHOTS/" 2>/dev/null
[ "$status" = 0 ] || tail -20 "$dir/errors"
exit "$status"
