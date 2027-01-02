#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Tests the rules of the extension that need no GNOME.
cd "$(dirname "$0")/.." || exit 1
failed=0
gjs -m tests/extension-units.test.js || failed=1

# Which computer it is, from a fake /sys and without the variables that other
# tests use. known <board name> <folder in /sys, or nothing> <wanted>
known() {
  local got
  # shellcheck disable=SC2016 # The inner bash expands these.
  got=$(bwrap --ro-bind / / --dev /dev --proc /proc --tmpfs /sys --tmpfs /tmp \
    --unshare-all --die-with-parent --clearenv --setenv PATH /usr/bin \
    --setenv HOME /tmp --setenv GIO_USE_VFS local \
    bash -c 'mkdir -p /sys/class/dmi/id /sys/class/backlight/intel_backlight
      [ "$1" = none ] || echo "$1" >/sys/class/dmi/id/board_name
      [ -z "$2" ] || mkdir -p "/sys/class/$2"
      cat >/tmp/ask.js <<J
import { hasScreenPad, isKnown } from "file://$3/extension/inkdock@inkdock.org/computer.js";
print(isKnown(), hasScreenPad());
J
      gjs -m /tmp/ask.js' _ "$1" "$2" "$PWD" 2>&1)
  if [ "$got" = "$3" ]; then
    echo "ok    board $1, ${2:-no lower screen}: $3"
  else
    echo "FAIL  board $1, ${2:-no lower screen}: wanted $3, got $got"
    failed=1
  fi
}
known UX8402VV backlight/asus_screenpad "true true"
known UX582ZW backlight/asus_screenpad "false true"
known UX8402VVA backlight/asus_screenpad "false true"
known none backlight/asus_screenpad "false true"
known UX582ZW backlight/other_screenpad2 "false true"
known UX582ZW leds/asus::screenpad "false true"
known 20XW "" "false false"
known 20XW leds/input3::capslock "false false"
exit "$failed"
