#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Runs a check with limits of its own, so that a runaway test is stopped and not
# the desktop, and the person at this computer can go on working:
# scripts/limited.sh <command> [arguments]
# Only one can run at a time. Whatever it leaves behind is stopped and deleted,
# also after an interrupted run. Used by check.sh and the larger tests.
set -u
name=${INKDOCK_LIMITED_TEST:-inkdock-check}
max=8G
swap=1G
needed=10 # GB that must be available before starting
meminfo=/proc/meminfo
# Only tests/limited.test.sh changes these, and only together with the name.
if [ -n "${INKDOCK_LIMITED_TEST:-}" ]; then
  max=${INKDOCK_LIMITED_MAX:-$max}
  swap=0
  needed=${INKDOCK_LIMITED_NEEDED:-0}
  meminfo=${INKDOCK_LIMITED_MEMINFO:-$meminfo}
fi
unit=$name.scope
# Private desktops draw with the processor, see tests/desktop/sandbox.sh, and take
# all of it that they can get. A quarter is never theirs, and for the rest
# everything else comes first: the slice is "idle", below all others of the user.
quota=$(($(nproc --all) * 75))%
slice=inkdocktests.slice
# On the disk. /tmp is kept in memory.
cache=${XDG_CACHE_HOME:-$HOME/.cache}
files=$cache/$name

mkdir -p "$cache"
exec {lock}>"$cache/$name.lock"
flock --nonblock "$lock" || {
  echo "InkDock's checks are already running. Wait until they are done."
  exit 1
}

scope() { systemctl --user show "$unit" -p "$1" --value 2>/dev/null; }
# Nothing leaves the scope, so this finds every program of the run.
clean() {
  if [ "$(scope ActiveState)" = active ]; then
    systemctl --user kill --signal=KILL "$unit" 2>/dev/null
    for _ in $(seq 50); do
      [ "$(scope ActiveState)" = active ] || break
      sleep 0.1
    done
  fi
  systemctl --user reset-failed "$unit" 2>/dev/null
  rm -rf -- "${files:?}"
}
# What an earlier run left, if it was killed. No other run has the lock.
clean

available=$(awk '/^MemAvailable:/ { print int($2 * 1024 / 1e9) }' "$meminfo")
if [ "${available:-0}" -lt "$needed" ]; then
  echo "Not started: the checks need $needed GB of available memory, and only ${available:-0} GB is available."
  echo "Close some programs and try again."
  exit 1
fi

trap clean EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP
mkdir -m 700 "$files" || exit 1

export INKDOCK_LIMITED=1 TMPDIR=$files CARGO_BUILD_JOBS=4 RUST_TEST_THREADS=4
# In the background, so that a signal is handled at once.
systemctl --user set-property --runtime "$slice" CPUWeight=idle ||
  echo "note: the checks run with the usual priority"
systemd-run --user --scope --quiet --unit="$unit" --slice="$slice" \
  -p CPUQuota="$quota" \
  -p MemoryMax="$max" -p MemorySwapMax="$swap" -p OOMPolicy=kill \
  -p RuntimeMaxSec=15min -p TimeoutStopSec=5 \
  -- nice -n 19 ionice -c 3 "$@" {lock}>&- &
wait $!
status=$?
case $(scope Result) in
oom-kill)
  echo "Stopped: the checks used more than $max of memory. Nothing else was affected."
  status=1
  ;;
timeout)
  echo "Stopped: the checks took more than 15 minutes."
  status=1
  ;;
esac
exit "$status"
