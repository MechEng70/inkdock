#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Runs a private desktop and looks twice a second whether any of its
# programs has a graphics device open. Only inside the sandbox of sandbox.sh.
# Usage: watch.sh <report> <command> [argument ...]
set -u
report=$1
shift
: >"$report"
# If one is here at all, nothing is started.
devices=$(compgen -G '/dev/dri*'; compgen -G '/dev/nvidia*'; compgen -G '/dev/kfd*')
if [ -n "$devices" ]; then
  echo "there is $(xargs <<<"$devices"), nothing was started" >>"$report"
  exit 1
fi

look() {
  local pid kind major name
  for pid in /proc/[0-9]*; do
    # A program that hides its files would hide a device too.
    if ! compgen -G "$pid/fd/*" >/dev/null; then
      sleep 0.05
      name=$(cat "$pid/comm" 2>/dev/null) || continue
      grep -q '^State:.*Z' "$pid/status" 2>/dev/null && continue
      compgen -G "$pid/fd/*" >/dev/null || echo "can't look into $name"
    fi
  done
  # Only what any program may have: null, zero, random and terminals.
  while IFS='|' read -r kind major name; do
    [ "$kind" = "character special file" ] || continue
    case $major in
      1 | 5 | 8[89a-f]) ;;
      *) echo "${name#/proc/} is a device of kind $major: $(readlink "$name"), $(cat "${name%/fd/*}/comm" 2>/dev/null)" ;;
    esac
  done < <(stat -L -c '%F|%t|%n' /proc/[0-9]*/fd/* 2>/dev/null)
  find /proc/[0-9]*/fd -maxdepth 1 \( -lname '/dev/dri/*' -o -lname '/dev/nvidia*' \) \
    -printf '%p is open: %l\n' 2>/dev/null
  # It can be in use without being open any more.
  grep -HoE '(/dev/dri|/dev/nvidia).*' /proc/[0-9]*/maps 2>/dev/null | sed 's/$/ is in use/'
}

# Whether GNOME Shell or Mutter has loaded Mesa's drivers, and was told to use
# llvmpipe. It has no threads of its own here, see sandbox.sh, so this is the sign.
draws() {
  local pid
  for pid in $(pgrep -x 'gnome-shell|mutter'); do
    grep -q '/libgallium' "/proc/$pid/maps" 2>/dev/null &&
      tr '\0' '\n' <"/proc/$pid/environ" 2>/dev/null | grep -qx 'GALLIUM_DRIVER=llvmpipe' && return
  done
  return 1
}

"$@" &
program=$!
times=0
drawn=
while kill -0 "$program" 2>/dev/null; do
  look | sort -u >>"$report"
  times=$((times + 1))
  [ -n "$drawn" ] || ! draws || drawn=llvmpipe
  # Already certain, and it could hang the real desktop.
  if [ -s "$report" ]; then
    kill -KILL "$program"
    break
  fi
  sleep 0.5
done
wait "$program"
status=$?
echo "looked $times times, ${drawn:-nothing seen that draws}" >>"$report"
exit "$status"
