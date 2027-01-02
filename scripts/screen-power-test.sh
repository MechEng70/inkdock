#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Turns the lower screen off once, to learn how its power switch behaves.
# Run with sudo. A separate system timer turns the screen back on after
# 10 seconds, even if this script is killed. Nothing is changed for good.
# Only for the ASUS UX8402VV. No option goes around that, because on another
# laptop nobody knows if the screen would come back.
set -u
PATH=/usr/sbin:/usr/bin
screen=/sys/class/backlight/asus_screenpad
debug=/sys/kernel/debug/asus-nb-wmi
work=/run/inkdock-screen-test
unit=inkdock-screen-restore

die() {
  echo "Stopped, nothing was changed: $1" >&2
  exit 1
}
# First of all, and the same check as in crates/helper/src/facts.rs.
board=
{ read -r board </sys/class/dmi/id/board_name; } 2>/dev/null
[ "$board" = UX8402VV ] ||
  die "this test is only for the ASUS UX8402VV"
[ "$(id -u)" = 0 ] || die "run it with sudo"
[ -w "$screen/bl_power" ] || die "the lower screen's power switch was not found"
[ -r "$debug/dsts" ] || die "the real panel state cannot be read"

rm -rf -- /run/inkdock-screen-test
mkdir -m 755 "$work" || die "cannot make $work"

# Prints the real state from the firmware. bl_power only shows what was asked.
cat >"$work/state" <<'S'
#!/bin/bash
debug=/sys/kernel/debug/asus-nb-wmi
echo 0x50031 >"$debug/dev_id" || exit 1
raw=$(cat "$debug/dsts")
result=$?
# The helper does the same: nobody finds the panel still chosen here.
echo 0 >"$debug/dev_id"
[ "$result" = 0 ] || exit 1
value=${raw##*= }
[[ $value =~ ^0x[0-9a-f]+$ ]] || exit 1
if (((value & 0xff) != 0)); then echo on; else echo off; fi
S

# Tries each way to turn the screen on until the firmware says it is on.
cat >"$work/restore" <<'S'
#!/bin/bash
screen=/sys/class/backlight/asus_screenpad
work=/run/inkdock-screen-test
level=$(cat "$work/brightness")
attempt() { # attempt <bl_power value>
  echo "$1" >"$screen/bl_power"
  # Writing the brightness makes the driver apply the power value again.
  echo "$level" >"$screen/brightness"
  sleep 0.5
  now=$(bash "$work/state")
  echo "restore: wrote $1, panel is ${now:-unknown}" >>"$work/log"
  [ "$now" = on ]
}
for value in 0 4 1 0; do
  attempt "$value" && exit 0
done
exit 1
S

report() {
  local line
  line="$1: panel $(bash "$work/state"), bl_power $(cat "$screen/bl_power"), brightness $(cat "$screen/brightness"), actual $(cat "$screen/actual_brightness")"
  for f in /sys/class/drm/card*-DP-1/status; do
    [ -r "$f" ] && line+=", DP-1 $(cat "$f")"
  done
  echo "$line" | tee -a "$work/log"
}

level=$(cat "$screen/brightness")
[ "$level" -gt 0 ] 2>/dev/null || level=128
echo "$level" >"$work/brightness"
[ "$(bash "$work/state")" = on ] || die "the firmware does not say the screen is on"

cat <<T
WARNING: the lower screen will go dark for about 10 seconds.
The main screen is not touched. Windows on the lower screen may move.
If it stays dark, run this in a terminal on the main screen:

  sudo bash $work/restore

T
read -r -p "Type yes to start: " answer
[ "$answer" = yes ] || die "not started"

report "before"
systemctl stop "$unit.timer" "$unit.service" 2>/dev/null
systemd-run --quiet --collect --unit="$unit" --on-active=10s \
  --timer-property=AccuracySec=100ms /bin/bash "$work/restore" ||
  die "the restore timer could not be set"
systemctl --quiet is-active "$unit.timer" || die "the restore timer is not running"

echo "Restore timer is set. Turning the screen off."
echo 4 >"$screen/bl_power"
sleep 2
report "2 seconds after off"
# Does changing the brightness wake it? The slider needs to know.
echo "$level" >"$screen/brightness"
sleep 2
report "after a brightness write while off"
echo "Waiting for the timer..."
sleep 9
report "after the timer"
if [ "$(bash "$work/state")" != on ]; then
  echo "The timer did not bring it back. Trying again now."
  bash "$work/restore"
  report "after a second try"
fi
read -r -p "Did the screen really go dark? (y/n) " dark
read -r -p "Is it lit again now? (y/n) " lit
echo "user: dark=$dark lit=$lit" >>"$work/log"
echo "Done. Results are in $work/log"
