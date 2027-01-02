#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# No test may use the real graphics chip, see tests/desktop/sandbox.sh. Starts the
# smallest private GNOME Shell there is, for a few seconds, without InkDock, and
# checks that a graphics device in reach of a test is found. The devices that are
# "found" here are /dev/null under another name.
# shellcheck disable=SC2016 # Much here is for the shell in the sandbox.
set -u
cd "$(dirname "$0")/.." || exit 1
[ "${INKDOCK_LIMITED:-}" = 1 ] || exec scripts/limited.sh "$PWD/tests/no-chip.test.sh" "$@"
. tests/desktop/sandbox.sh
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
failures=0
check() { # check <what> <wanted> <got>
  if [ "$2" = "$3" ]; then
    echo "ok    $1"
  else
    echo "FAIL  $1: wanted $2, got $3"
    failures=1
  fi
}
watch() { # watch <report> <more for bwrap, up to --> <command>
  local report=$dir/$1 more=()
  shift
  while [ "$1" != -- ]; do
    more+=("$1")
    shift
  done
  shift
  timeout --kill-after=5 30 "${SANDBOX[@]}" "${more[@]}" env -i "${SOFTWARE[@]}" \
    PATH="$PATH" LANG=C.UTF-8 HOME="$dir/home" XDG_RUNTIME_DIR="$dir/run" \
    GSETTINGS_BACKEND=memory GTK_A11Y=none \
    bash tests/desktop/watch.sh "$report" "$@" >"$report.log" 2>&1
}
is_good() { check_chip "$dir/$1" >/dev/null && echo yes || echo no; }

mkdir "$dir/home"
mkdir -m 700 "$dir/run"
watch devices -- bash -c 'cd /dev && echo * >"$HOME/devices"'
check "the sandbox has no graphics device" "core fd full null ptmx pts random shm stderr stdin stdout tty urandom zero" "$(cat "$dir/home/devices")"
watch sockets -- bash -c 'ls -A /run/user /run/dbus | xargs >"$HOME/sockets"'
check "and no way to the real session or the system bus" "/run/dbus: /run/user:" "$(cat "$dir/home/sockets")"

watch desktop -- dbus-run-session -- bash -c '
  export DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS
  timeout 4 gnome-shell --headless --wayland --no-x11 --wayland-display=small --virtual-monitor 640x480'
check "a private GNOME Shell starts there" 1 "$(grep -c 'Using Wayland display name' "$dir/desktop.log")"
check "draws with the processor" 1 "$(grep -c 'surfaceless renderer without GPU' "$dir/desktop.log")"
check "and opens no graphics device" yes "$(is_good desktop)"

watch present --dev-bind /dev/null /dev/dri/renderD128 -- touch "$dir/home/started"
check "with a device in reach nothing is started" "1 no no" "$? $(is_good present) $([ -e "$dir/home/started" ] && echo yes || echo no)"
# It appears while the test runs, which the sandbox does not allow. So under
# another name, and of a kind that no test needs.
watch opened --dev-bind /dev/fuse /dev/other -- bash -c 'sleep 0.5; exec 9</dev/other; sleep 10; touch "$HOME/late"'
check "a device that is open is found" no "$(is_good opened)"
check "and named" 1 "$(grep -c 'is a device of kind .*/dev/other, sleep\|is a device of kind .*/dev/other, bash' "$dir/opened" | sed 's/[1-9][0-9]*/1/')"
check "and the test is stopped at once" no "$([ -e "$dir/home/late" ] && echo yes || echo no)"
watch nothing -- sleep 0.6
check "a desktop that was not seen drawing does not count" no "$(is_good nothing)"
keep=("${SOFTWARE[@]}")
SOFTWARE=(LIBGL_ALWAYS_SOFTWARE=1)
watch untold -- dbus-run-session -- bash -c '
  export DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS
  timeout 2 gnome-shell --headless --wayland --no-x11 --wayland-display=small --virtual-monitor 640x480'
SOFTWARE=("${keep[@]}")
check "nor one that was not told how to draw" no "$(is_good untold)"
check "nor does a missing report" no "$(is_good none)"

# Whoever starts a compositor has to use both.
for file in $(git grep -lE '^[^#]*\b(gnome-shell|mutter)\b.* --headless|command=\(mutter --headless' -- tests scripts); do
  check "$file uses the sandbox and the watcher" "yes yes yes" "$(for word in 'SANDBOX\[@\]' 'desktop/watch.sh' 'check_chip'; do grep -q "$word" "$file" && echo yes || echo no; done | xargs)"
  check "$file has no other sandbox" 0 "$(grep -cE '^[^#]*bwrap .*--(dev-)?bind' "$file")"
done
for part in speed far_speed far_speed_4k heavy copy sketch sketch_large; do
  check "draw.sh does not measure $part by itself" "1 1" "$(out=$(bash tests/draw.sh $part 2>&1); echo "$? $(grep -c 'can freeze this desktop' <<<"$out")")"
done
check "nor use the chip for anything else" "1 1" "$(out=$(bash tests/draw.sh --real-chip real 2>&1); echo "$? $(grep -c 'needs no --real-chip' <<<"$out")")"
check "and the full check never does" 0 "$(grep -c 'real-chip' scripts/check.sh)"
check "and there are some" yes "$([ "$(git grep -lE 'virtual-monitor' -- 'tests/*.sh' | wc -l)" -ge 5 ] && echo yes || echo no)"
exit "$failures"
