#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Tests the udev rule with udev's own rule engine, on fake devices in a sandbox.
set -u
if [ "${INKDOCK_SANDBOX:-}" != 1 ]; then
  cd "$(dirname "$0")/.." || exit 1
  for tool in bwrap udevadm; do
    command -v "$tool" >/dev/null || {
      echo "FAIL  $tool is missing"
      exit 1
    }
  done
  exec timeout --kill-after=5 50 bwrap --ro-bind / / --dev /dev --proc /proc \
    --tmpfs /sys --tmpfs /run --tmpfs /tmp --tmpfs /home \
    --tmpfs /usr/lib/udev/rules.d --tmpfs /etc/udev/rules.d \
    --ro-bind data/60-inkdock-camera.rules /etc/udev/rules.d/60-inkdock-camera.rules \
    --ro-bind tests/service/udev /tmp/udev --ro-bind tests/camera-rule.test.sh /tmp/test.sh \
    --unshare-all --die-with-parent --clearenv --setenv PATH /usr/bin \
    --setenv INKDOCK_SANDBOX 1 bash /tmp/test.sh
fi

failures=0
check() { # check <what> <wanted> <got>
  if [ "$2" = "$3" ]; then
    echo "ok    $1"
  else
    echo "FAIL  $1: wanted $2, got $3"
    failures=1
  fi
}
marker=/run/user/1000/inkdock/camera-off
usb=/sys/bus/usb/devices
mkdir -p "$usb" /run/user/1000 /run/user/1001
part() { # part <name> <class>
  local folder=/sys/devices/usb3/$1
  mkdir -p "$folder"
  ln -sfn /sys/bus/usb "$folder/subsystem"
  ln -sfn "$folder" "$usb/$1"
  printf 'DEVTYPE=usb_interface\n' >"$folder/uevent"
  echo "$2" >"$folder/bInterfaceClass"
  echo 1 >"$folder/authorized"
}
# A camera with a microphone, sound, keyboard, drive, network, hub and others.
others="01 02 03 07 08 09 0a 0b ff"
new() {
  part 3-2:1.0 0e
  part 3-2:1.1 0e
  for c in $others; do part "3-4:1.$((16#$c))" "$c"; done
}
plug() { # plug: everything is new. Prints what the rule wrote.
  new
  : >/tmp/udev-writes
  local name
  for name in "$usb"/*; do bash /tmp/udev "${name##*/}"; done
  xargs </tmp/udev-writes
}
cameras="3-2:1.0 authorized=0 3-2:1.1 authorized=0"

check "the rule has no mistakes" 0 "$(udevadm verify /etc/udev/rules.d/60-inkdock-camera.rules >/tmp/out 2>&1; echo $?)"
check "no marker: nothing is touched" "" "$(plug)"
check "the engine did look at the camera" yes "$(grep -q '3-2:1.0.*TEST.*FAIL' /tmp/udev.log && echo yes)"
mkdir "${marker%/*}"
check "the empty folder is not a marker" "" "$(plug)"
touch "$marker"
check "marker: only the camera's video parts go off" "$cameras" "$(plug)"
check "and nothing else is written" "0 0 1 1 1 1 1 1 1 1 1" \
  "$(cat "$usb"/3-2:1.*/authorized "$usb"/3-4:1.*/authorized | xargs)"

# Only a new device. Other messages about it change nothing.
new
: >/tmp/udev-writes
for action in change bind unbind remove move online offline; do
  SYSTEMD_DEVICE_VERIFY_SYSFS=0 udevadm test --action="$action" --verbose "$usb/3-2:1.0" 2>&1 |
    grep 'skipping writing' >>/tmp/udev-writes
done
check "only when plugged in" "" "$(cat /tmp/udev-writes)"

# Any program of the user can write the marker, so its content must not matter.
# shellcheck disable=SC2016 # It must stay as text.
echo 'ATTR{authorized}="1" $(touch /tmp/ran)' >"$marker"
check "what is in the marker does not matter" "$cameras" "$(plug)"
rm "$marker"
ln -s /nowhere "$marker"
check "a broken link is no marker" "" "$(plug)"
rm "$marker"
mkdir "$marker"
check "a folder counts as a marker, no more than that" "$cameras" "$(plug)"
check "nothing was run" no "$([ -e /tmp/ran ] && echo yes || echo no)"
rmdir "$marker" "${marker%/*}"
check "marker gone: cameras work again" "" "$(plug)"
check "the rule can only switch off" 1 "$(grep -c '="0"$' /etc/udev/rules.d/60-inkdock-camera.rules)"
check "one rule, and no program is started" "1 0" \
  "$(grep -vcE '^(#|$)' /etc/udev/rules.d/60-inkdock-camera.rules) $(grep -vE '^#' /etc/udev/rules.d/60-inkdock-camera.rules | grep -cE 'RUN|PROGRAM|IMPORT|SYMLINK|MODE|GROUP')"
[ "$failures" = 0 ] || tail -30 /tmp/udev.log
exit "$failures"
