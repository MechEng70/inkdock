#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# How every private desktop of the tests is started. To be read with `source`.
#
# None of them may use the real graphics chip: on 2026-12-30 and 2026-12-31 it
# hung three times during these tests, and the real desktop froze with it. So the
# sandbox has a /dev of its own without any graphics device, and GNOME has to draw
# with the processor. It has no way to the real session or the system bus either,
# which could hand out such a device.
#
# Use:
#   "${SANDBOX[@]}" <more for bwrap> env -i "${SOFTWARE[@]}" <variables> \
#     bash tests/desktop/watch.sh <report> <command>
#   check_chip <report> || failed=1

# shellcheck disable=SC2034 # The scripts that read this file use both.
SANDBOX=(bwrap --dev-bind / / --dev /dev --proc /proc
  --tmpfs /run/user --tmpfs /run/dbus --unshare-pid --die-with-parent)
# The sandbox alone keeps the chip away. These only spare GNOME the search.
# LP_NUM_THREADS=0: no threads of its own for llvmpipe. With them, GNOME Shell 51.2
# with Mesa 26.3.3 crashed in 4 of 10 runs of a test that draws many shadows, most
# likely because parts of a picture were written over other memory. Without them in
# none of 10.
# shellcheck disable=SC2034
SOFTWARE=(LP_NUM_THREADS=0 LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe
  GDK_DISABLE=vulkan __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json)

# Runs a script of tests in several turns, because all of it together could reach
# the 15 minutes that limited.sh allows for one. Each turn is one word list.
take_turns() { # take_turns <script> <parts of a turn> ...
  local script=$1 busy="^InkDock's checks are already running" turn status log failed=0 is_first=yes
  shift
  log=$(mktemp)
  for turn in "$@"; do
    while
      # shellcheck disable=SC2086 # One word for each part.
      "$script" $turn >"$log" 2>&1
      status=$?
      [ "$is_first" = no ] && grep -q "$busy" "$log"
    do
      sleep "${INKDOCK_TURN_WAIT:-5}" # Another check got in between.
    done
    cat "$log"
    [ "$status" = 0 ] || failed=1
    # Refused at once if another check runs, as always.
    grep -q "$busy" "$log" && break
    is_first=no
  done
  rm -f "$log"
  return "$failed"
}

# What watch.sh has seen. Without a report the test does not count either.
check_chip() { # check_chip <report>
  local seen
  seen=$(grep -v '^looked ' "$1" 2>/dev/null)
  if [ -n "$seen" ]; then
    echo "FAIL  a graphics device was in reach of a test: $(head -3 <<<"$seen" | paste -sd ';')"
  elif ! grep -q '^looked [1-9][0-9]* times, llvmpipe$' "$1" 2>/dev/null; then
    echo "FAIL  it is not certain that this desktop drew with the processor: $(cat "$1" 2>/dev/null || echo "no report")"
  else
    return 0
  fi
  return 1
}
