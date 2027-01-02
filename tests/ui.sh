#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Window tests in a private headless session: own D-Bus, own compositor, own
# home folder and settings in memory. Nothing appears in your session.
# Usage: tests/ui.sh [test ...]
# INKDOCK_UI_SHOTS=<folder> also saves pictures of the windows there.
set -u
cd "$(dirname "$0")/.." || exit 1
. tests/desktop/sandbox.sh
turns=(
  "viewing signing_flow box_sizes box_by_finger box_by_mouse
    box_without_extension box_screen_off box_without_lower_screen fields_flow
    redline_flow redline_foreign redline_narrow redline_unsaved sketch_flow sketch_view sketch_pan sketch_lost sketch_zoom
    sketch_zoom_keys"
  "sketch_pinch sketch_speed sketch_colors sketch_colors_from_before
    sketch_colors_held sketch_colors_changed sketch_colors_while_held
    sketch_beside_signing sketch_screen_off sketch_without_extension
    screens_sketch screens_zoom screens_lid screens_signing
    screens_without_extension"
)
if [ $# = 0 ]; then
  take_turns "$PWD/tests/ui.sh" "${turns[@]}"
  exit
fi
[ "${INKDOCK_LIMITED:-}" = 1 ] || exec scripts/limited.sh "$PWD/tests/ui.sh" "$@"

for tool in bwrap gnome-shell mutter dbus-run-session gdbus qpdf glib-compile-schemas; do
  command -v "$tool" >/dev/null || {
    echo "ui.sh: $tool is missing"
    exit 1
  }
done

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Built outside the private session, which has no access to cargo's home.
build=$(cargo test -p sign-app --test ui --locked --no-run 2>&1) || {
  echo "$build"
  exit 1
}
binary=$(sed -n 's/.*Executable tests\/ui\.rs (\(.*\))$/\1/p' <<<"$build")
[ -x "$binary" ] || {
  echo "ui.sh: test program not found"
  exit 1
}
binary=$(realpath "$binary")

# mutter's exit status does not carry the test's, so it is written to a file.
# The screens this is for run at 150 percent, so the virtual one does too.
cat >"$tmp/inner.sh" <<'INNER'
config() {
  local method=$1
  shift
  gdbus call --session --dest org.gnome.Mutter.DisplayConfig \
    --object-path /org/gnome/Mutter/DisplayConfig \
    --method "org.gnome.Mutter.DisplayConfig.$method" "$@"
}
# The compositor may still be starting.
for _ in $(seq 100); do
  state=$(config GetCurrentState 2>/dev/null) && break
  sleep 0.1
done
serial=$(sed -n 's/^(uint32 \([0-9]*\).*/\1/p' <<<"$state")
mode=$(grep -o "'1920x1200@[0-9.]*'" <<<"$state" | head -1)
low=$(grep -o "'2880x864@[0-9.]*'" <<<"$state" | head -1)
config ApplyMonitorsConfig "$serial" 1 \
  "[(0, 0, 1.5, 0, true, [('Meta-0', $mode, {})]), (0, 800, 1.5, 0, false, [('Meta-1', $low, {})])]" "{}"
"$1" --ignored --nocapture --exact "$3"
echo $? >"$2"
INNER

# The same, started next to a whole GNOME Shell with our extension.
cat >"$tmp/shell.sh" <<'SHELL'
# Keeps the test shell away from the real login manager and power service.
export DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS
gnome-shell --headless --wayland --no-x11 --wayland-display=inkdock-test \
  --virtual-monitor 1920x1200 --virtual-monitor 2880x864 &
export WAYLAND_DISPLAY=inkdock-test
for _ in $(seq 150); do
  gdbus call --session --dest org.inkdock.Probe --object-path /probe \
    --method org.inkdock.Probe.Stack >/dev/null 2>&1 && break
  sleep 0.1
done
bash "$@"
kill %1
SHELL

# Runs one test in its own private session: session <test> <shell|plain> <screen>
session() {
  local name=$1 kind=$2 lower=$3 dir=$tmp/$1
  mkdir -p "$dir"
  mkdir -m 700 "$dir/run" "$dir/home" "$dir/tmp"
  local command=(mutter --headless --wayland --no-x11
    --wayland-display=inkdock-test --virtual-monitor 1920x1200
    --virtual-monitor 2880x864 -- bash)
  if [ "$kind" = shell ]; then
    command=(bash "$tmp/shell.sh")
    mkdir -p "$dir/home/data/gnome-shell/extensions" "$dir/home/config/glib-2.0/settings"
    cp -r extension/inkdock@inkdock.org tests/shell/probe@inkdock.test \
      "$dir/home/data/gnome-shell/extensions/"
    # InkDock is installed and turned on, as on the real computer.
    mkdir -p "$dir/home/.local/bin"
    cp tests/toolbar/inkdock "$dir/home/.local/bin/"
    HOME=$dir/home tests/toolbar/inkdock on
    glib-compile-schemas --strict \
      "$dir/home/data/gnome-shell/extensions/inkdock@inkdock.org/schemas"
    cat >"$dir/home/config/glib-2.0/settings/keyfile" <<'KEYS'
[org/gnome/shell]
enabled-extensions=['probe@inkdock.test','inkdock@inkdock.org']
welcome-dialog-last-shown-version='99'
[org/gnome/desktop/interface]
enable-hot-corners=false
enable-animations=false
KEYS
  fi
  # The two screens have different pixels only where that is tested.
  local per_mm=6
  [[ $name == screens_* ]] && per_mm=5
  local backend=memory
  [ "$kind" = shell ] && backend=keyfile
  # With process numbers of its own, so nothing that GNOME starts outlives it.
  timeout --kill-after=5 110 "${SANDBOX[@]}" env -i "${SOFTWARE[@]}" \
    PATH="$PATH" LANG=C.UTF-8 \
    HOME="$dir/home" TMPDIR="$dir/tmp" XDG_RUNTIME_DIR="$dir/run" \
    XDG_CONFIG_HOME="$dir/home/config" XDG_DATA_HOME="$dir/home/data" \
    XDG_CACHE_HOME="$dir/home/cache" \
    GSETTINGS_BACKEND="$backend" GIO_USE_VFS=local GTK_A11Y=none \
    GDK_BACKEND=wayland GDK_DEBUG=no-portals ADW_DISABLE_PORTAL=1 \
    INKDOCK_TEST_COMPUTER=UX8402VV INKDOCK_TEST_LOWER_SCREEN="$lower" INKDOCK_TEST_MAIN_SCREEN=Meta-0 \
    INKDOCK_TEST_MAIN_PER_MM="$per_mm" INKDOCK_UI_TEST=1 \
    ${INKDOCK_UI_SHOTS:+INKDOCK_UI_SHOTS="$INKDOCK_UI_SHOTS"} \
    bash "$PWD/tests/desktop/watch.sh" "$dir/chip" \
    dbus-run-session -- "${command[@]}" \
    "$tmp/inner.sh" "$binary" "$dir/status" "$name" >"$dir/log" 2>&1
}

tests=("$@")
# One after the other, because each needs a lot of memory.
for t in "${tests[@]}"; do
  case $t in
    signing_flow | box_sizes | box_by_* | screens_sketch | screens_zoom | sketch_lost | sketch_zoom | sketch_zoom_keys | sketch_pinch | sketch_speed | screens_lid | screens_signing | sketch_flow | sketch_view | sketch_pan | sketch_colors | sketch_colors_from_before | sketch_colors_held | sketch_colors_changed | sketch_colors_while_held | sketch_beside_signing) session "$t" shell Meta-1 ;;
    box_screen_off | sketch_screen_off) session "$t" shell missing ;;
    box_without_lower_screen) session "$t" plain missing ;;
    *) session "$t" plain Meta-1 ;;
  esac
done

failed=0
for t in "${tests[@]}"; do
  check_chip "$tmp/$t/chip" || failed=1
  status=$(cat "$tmp/$t/status" 2>/dev/null || echo "none")
  if [ "$status" = 0 ] && grep -q '^test result: ok. 1 passed' "$tmp/$t/log"; then
    echo "ui.sh: $t passed"
    [ "$t" != redline_speed ] || grep "^SPEED" "$tmp/$t/log"
  else
    echo "ui.sh: $t failed ($status)"
    grep -vE 'dbus-daemon|WARNING|Message|libva|^$' "$tmp/$t/log" | tail -n "${INKDOCK_UI_LINES:-40}"
    failed=1
  fi
done
exit "$failed"
