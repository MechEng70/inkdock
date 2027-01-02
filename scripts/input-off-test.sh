#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Turns the laptop's own touchpad, or its own keyboard, off once for at most
# 10 seconds, to learn whether InkDock can offer a button for that.
#   scripts/input-off-test.sh look             only reads, without sudo
#   sudo scripts/input-off-test.sh touchpad    first
#   sudo scripts/input-off-test.sh keyboard    after that
# A system timer turns everything on again every 10 seconds, whether or not this
# script, the terminal or the desktop is still there. It has to have done that
# twice before anything goes off. Linux keeps this switch only in memory, so
# after a restart everything is on, and the timer is gone.
# Only for the ASUS UX8402VV. No option goes around that.
set -u
PATH=/usr/sbin:/usr/bin
umask 022
inputs=/sys/class/input
work=/run/inkdock-input-test
unit=inkdock-input-restore
rescue="sudo bash $work/restore"

die() {
  echo "Stopped, nothing was turned off: $1" >&2
  exit 1
}
usage() {
  echo "Usage: input-off-test.sh look | touchpad | keyboard" >&2
  exit 2
}
[ $# = 1 ] || usage
what=$1
case $what in look | touchpad | keyboard) ;; *) usage ;; esac

# First of all, and the same check as in screen-power-test.sh.
board=
{ read -r board </sys/class/dmi/id/board_name; } 2>/dev/null
[ "$board" = UX8402VV ] || die "this test is only for the ASUS UX8402VV"

# --- Which device is which. Only reading. ---

attr() { # attr <device> <file>
  local value=
  { read -r value <"$inputs/$1/$2"; } 2>/dev/null
  printf '%s' "$value"
}
# Whether a bit is set in one of the kernel's lists of abilities.
can() { # can <device> <list> <bit>
  local -a words
  read -r -a words <<<"$(attr "$1" "capabilities/$2")"
  local at=$((${#words[@]} - 1 - $3 / 64))
  [ "$at" -ge 0 ] && (((16#${words[at]} >> ($3 % 64)) & 1))
}
place() { readlink -f "$inputs/$1"; }

# The laptop's own devices are known by where they are wired, and everything
# else about them has to fit too. Neither place can hold anything external.
is_at_keyboard() { [[ $(place "$1") == /sys/devices/platform/i8042/* ]]; }
is_at_touchpad() { [[ $(place "$1") == */i2c-ASUE1212:* ]]; }
is_own_keyboard() {
  [[ $(place "$1") =~ ^/sys/devices/platform/i8042/serio0/input/input[0-9]+$ ]] &&
    [ "$(attr "$1" name)" = "AT Translated Set 2 keyboard" ] &&
    [ "$(attr "$1" phys)" = isa0060/serio0/input0 ] &&
    [ "$(attr "$1" id/bustype)" = 0011 ] &&
    [ "$(attr "$1" properties)" = 0 ] &&
    can "$1" key 30
}
# The touchpad shows itself as two devices, with a different ability each.
is_own_touchpad() { # is_own_touchpad <device> <Touchpad or Mouse>
  local is_there='^/sys/devices/pci[^/]+/[^/]+/i2c_designware\.[0-9]+/i2c-[0-9]+/i2c-ASUE1212:00/0018:04F3:3233\.[0-9A-F]+/input/input[0-9]+$'
  [[ $(place "$1") =~ $is_there ]] &&
    [ "$(attr "$1" name)" = "ASUE1212:00 04F3:3233 $2" ] &&
    [ "$(attr "$1" phys)" = i2c-ASUE1212:00 ] &&
    [ "$(attr "$1" id/bustype)" = 0018 ] &&
    [ "$(attr "$1" id/vendor)" = 04f3 ] &&
    [ "$(attr "$1" id/product)" = 3233 ] || return 1
  # 1 is a touchpad. A touch screen, a pen and the lower screen's own touchpad
  # have 2 or 5, because one points at what is below them.
  if [ "$2" = Touchpad ]; then
    [ "$(attr "$1" properties)" = 1 ] && can "$1" abs 0
  else
    [ "$(attr "$1" properties)" = 0 ] && can "$1" rel 0
  fi
}
is_external() {
  case $(attr "$1" id/bustype) in
  0003) [[ $(place "$1") =~ /usb[0-9]+/ ]] ;;
  0005) true ;;
  *) false ;;
  esac
}
is_mouse() { can "$1" rel 0 && can "$1" rel 1 && can "$1" key 272; }
is_keyboard() { can "$1" key 30 && can "$1" key 44 && can "$1" key 28 && can "$1" key 57; }

find_devices() {
  all=() own_keyboard=() own_touchpad=() mice=() keyboards=()
  local path d touchpads=0 pointers=0
  for path in "$inputs"/input*; do
    [ -e "$path" ] || continue
    d=${path##*/}
    all+=("$d")
    if is_own_keyboard "$d"; then
      own_keyboard+=("$d")
    elif is_own_touchpad "$d" Touchpad; then
      own_touchpad+=("$d")
      touchpads=$((touchpads + 1))
    elif is_own_touchpad "$d" Mouse; then
      own_touchpad+=("$d")
      pointers=$((pointers + 1))
    elif is_at_keyboard "$d" || is_at_touchpad "$d"; then
      problem="something unexpected is wired where the laptop's own devices are: $(attr "$d" name)"
      return 1
    elif is_external "$d"; then
      if is_mouse "$d"; then mice+=("$d"); fi
      if is_keyboard "$d"; then keyboards+=("$d"); fi
    fi
  done
  [ "${#own_keyboard[@]}" = 1 ] || {
    problem="expected one keyboard of the laptop's own, found ${#own_keyboard[@]}"
    return 1
  }
  [ "$touchpads $pointers" = "1 1" ] || {
    problem="expected the two parts of the laptop's own touchpad, found $touchpads and $pointers"
    return 1
  }
  for d in "${own_keyboard[@]}" "${own_touchpad[@]}"; do
    [ -e "$inputs/$d/inhibited" ] || {
      problem="Linux has no switch for $(attr "$d" name)"
      return 1
    }
  done
}

# To the terminal and to the file. The file never gets the name of an external
# device, because those can hold a person's name. No serial number is ever read.
result=/dev/null
say() {
  printf '%s\n' "$*" >>"$result"
  printf '%s\n' "$*" 2>/dev/null
}
state_of() {
  case $(attr "$1" inhibited) in 0) echo on ;; 1) echo OFF ;; *) echo unknown ;; esac
}
about_system() {
  say "Linux $(uname -r), $(systemctl --version 2>/dev/null | head -1)"
  say "SELinux: $(getenforce 2>/dev/null || echo unknown), lockdown: $(cat /sys/kernel/security/lockdown 2>/dev/null || echo unknown)"
}

if [ "$what" = look ]; then
  [ "$(id -u)" != 0 ] || die "this part only reads, run it without sudo"
  result=$HOME/inkdock-input-look.txt
  rm -f -- "$result"
  (set -C && : >"$result") 2>/dev/null || die "cannot write $result"
  say "InkDock input test, only looking. Nothing is changed."
  about_system
  is_sure=1
  find_devices || is_sure=0
  echo
  echo "All devices (only shown here, not in the file):"
  for d in "${all[@]}"; do
    kind="left alone"
    for own in "${own_keyboard[@]}"; do [ "$d" != "$own" ] || kind="THE LAPTOP'S OWN KEYBOARD"; done
    for own in "${own_touchpad[@]}"; do [ "$d" != "$own" ] || kind="THE LAPTOP'S OWN TOUCHPAD"; done
    ! is_external "$d" || kind="external, left alone"
    printf '  %-9s %-46s %s\n' "$d" "$(attr "$d" name)" "$kind"
  done
  echo
  [ "$is_sure" = 1 ] || {
    say "NOT SURE: $problem"
    say "The test will not turn anything off here."
    exit 1
  }
  say "The laptop's own keyboard: $(attr "${own_keyboard[0]}" name), now $(state_of "${own_keyboard[0]}")"
  say "  Why: it is wired to the laptop's keyboard controller (i8042, first port), and"
  say "  its name, connection and keys fit. USB and Bluetooth devices can't be there."
  for d in "${own_touchpad[@]}"; do
    say "The laptop's own touchpad: $(attr "$d" name), now $(state_of "$d")"
  done
  say "  Why: both are the chip ASUE1212 on the laptop's inner wiring (i2c), with the"
  say "  right maker and product number, and they are not a screen or a pen."
  say "External: ${#mice[@]} that can be a mouse, ${#keyboards[@]} that can be a keyboard."
  say "  A wireless receiver counts too, also if nothing is switched on. So the test"
  say "  asks you to use them before it turns anything off."
  say "Everything else is left alone, also both screens, the pens and the power button."
  echo
  echo "The same is in $result"
  exit 0
fi

# --- From here on with sudo. ---

[ "$(id -u)" = 0 ] || die "run it with sudo"
for tool in systemd-run systemctl flock timeout; do
  command -v "$tool" >/dev/null || die "$tool is missing"
done
find_devices || die "$problem"
if [ "$what" = touchpad ]; then
  own=("${own_touchpad[@]}")
else
  own=("${own_keyboard[@]}")
fi

[ -d "$work" ] || mkdir -m 755 "$work" || die "cannot make $work"
[ -O "$work" ] && [ ! -L "$work" ] || die "$work belongs to somebody else"
# Two at once could stop each other's timer.
exec {lock}>"$work/lock"
flock --nonblock "$lock" || die "this test is already running"

# Turns on everything that Linux knows, whatever its number is now. Each on its
# own, so that one that hangs does not hold back the others. For a device that
# is on already, this does nothing.
cat >"$work/restore.new" <<'S'
#!/bin/bash
work=/run/inkdock-input-test
rm -f "$work"/refused.*
for f in /sys/class/input/input*/inhibited; do
  # Also counts for one that is on already: this is how the rehearsal shows
  # that the way back is allowed to write.
  ({ echo 0 >"$f"; } 2>/dev/null || : >"$work/refused.$BASHPID") &
done
wait
still=
for f in /sys/class/input/input*/inhibited; do
  read -r now <"$f" 2>/dev/null
  [ "$now" = 0 ] || still+=" ${f%/inhibited}"
done
[ -z "$still" ] || echo "still off:$still"
[ -z "$still" ] && ! compgen -G "$work/refused.*" >/dev/null || exit 1
# Only a run that did all of it counts.
{ read -r runs <"$work/runs"; } 2>/dev/null
echo "$((${runs:-0} + 1))" >"$work/runs.new" && mv -f "$work/runs.new" "$work/runs"
S
mv -f "$work/restore.new" "$work/restore" || die "cannot write the way back"

is_on() {
  local d
  for d in "$@"; do [ "$(attr "$d" inhibited)" = 0 ] || return 1; done
}
runs() {
  local n=0
  { read -r n <"$work/runs"; } 2>/dev/null
  printf '%s' "${n:-0}"
}
stop_timer() {
  systemctl stop "$unit.timer" "$unit.service" 2>/dev/null
  systemctl reset-failed "$unit.timer" "$unit.service" 2>/dev/null
}
# However this script ends. The timer stays if anything is still off.
finish() {
  trap '' INT TERM HUP QUIT
  bash "$work/restore" {lock}>&-
  if is_on "${own_keyboard[@]}" "${own_touchpad[@]}"; then
    stop_timer
  else
    say "NOT EVERYTHING IS ON AGAIN. The timer goes on trying every 10 seconds."
    say "You can also run: $rescue"
    say "If nothing helps: restart. After a restart everything is on."
  fi
}
trap '' PIPE TSTP

# Whether one of these devices sends anything within that time. What it sends
# is only counted, never kept or shown.
heard() { # heard <seconds> <device>...
  local seconds=$1 marks d e n pids=() is_heard=1
  shift
  marks=$(mktemp -d "$work/heard.XXXXXX") || return 1
  for d in "$@"; do
    for e in "$inputs/$d"/event*; do
      [ -e "/dev/input/${e##*/}" ] || continue
      (
        n=$(timeout "$seconds" head -c 24 "/dev/input/${e##*/}" 2>/dev/null | wc -c)
        [ "$n" = 24 ] && : >"$marks/yes"
      ) {lock}>&- &
      pids+=($!)
    done
  done
  n=$((seconds * 10))
  while [ "$n" -gt 0 ] && [ ! -e "$marks/yes" ]; do
    sleep 0.1
    n=$((n - 1))
  done
  [ ! -e "$marks/yes" ] || is_heard=0
  [ "${#pids[@]}" = 0 ] || kill "${pids[@]}" 2>/dev/null
  wait "${pids[@]}" 2>/dev/null
  rm -rf -- "$marks"
  return "$is_heard"
}
ask() { # ask <question>
  # Forgets what was typed while waiting. A test has no terminal.
  if [ -t 0 ]; then while read -r -s -t 0.1 -n 1000 _; do :; done; fi
  answer=
  read -r -t 120 -p "$1 " answer
}

for d in "${all[@]}"; do
  [ "$(attr "$d" inhibited)" != 1 ] || die "something is off already. Turn it on first: $rescue"
done
if [ "$what" = keyboard ] && [ ! -e "$work/touchpad-passed" ]; then
  die "do the touchpad first, since the last restart: sudo bash $0 touchpad"
fi

result=$work/result-$what.txt
rm -f -- "$result"
say "InkDock input test: $what"
about_system

cat <<T

The laptop's own $what will not work for at most 10 seconds.
Save your work first. Leave the lid open, and don't lock the screen.
A system timer turns it on again, also if this window is closed.
If it does not come back:
  1. Wait 20 seconds. The timer tries again and again.
  2. Run this in another terminal: $rescue
  3. Restart from GNOME's menu, by mouse or on the touch screen, or hold the
     power button. After a restart everything is on.

T
ask "Type yes to start:"
[ "$answer" = yes ] || die "not started"

if [ "$what" = touchpad ]; then
  [ "${#mice[@]}" -gt 0 ] || die "no external mouse is plugged in"
  echo "Move the EXTERNAL mouse now, for some seconds."
  heard 20 "${mice[@]}" || die "no external mouse moved"
  say "External mouse: works."
else
  has_external=0
  if [ "${#keyboards[@]}" -gt 0 ]; then
    echo "Press Ctrl on the EXTERNAL keyboard now, some times."
    heard 20 "${keyboards[@]}" && has_external=1
  fi
  if [ "$has_external" = 1 ]; then
    say "External keyboard: works."
  else
    say "External keyboard: none answered."
    echo "You will have NO keyboard until the timer turns it on, at most 10 seconds."
    echo "You then have to wait. The touchpad, the mouse and touch go on working."
    echo "You can't type the command above then. If the keyboard is not back after"
    echo "30 seconds, restart from GNOME's menu, by touchpad or on the touch screen."
    ask "Type wait if that is fine:"
    [ "$answer" = wait ] || die "not started"
  fi
fi
if [ "$what" = touchpad ]; then
  try="Slide a finger on the laptop's TOUCHPAD"
else
  try="Press Ctrl on the LAPTOP'S keyboard"
fi
echo "$try now, for some seconds."
heard 20 "${own[@]}" || die "nothing came from the laptop's own $what, so the test would prove nothing"

# The timer has to do its work twice, with everything still on. The second time
# shows that it repeats, and that is what brings the device back.
stop_timer
rm -f -- "$work/runs"
systemd-run --quiet --unit="$unit" --on-active=10s --on-unit-inactive=10s \
  --timer-property=AccuracySec=100ms --property=StartLimitIntervalSec=0 \
  --property=RuntimeMaxSec=8s --property=TimeoutStopSec=1s \
  /bin/bash "$work/restore" {lock}>&- ||
  die "the timer could not be set"
trap finish EXIT
trap 'exit 130' INT
trap 'exit 143' TERM HUP QUIT
echo "The timer is set. Waiting until it has run twice, about 20 seconds."
for _ in $(seq 200); do
  [ "$(runs)" -lt 2 ] || break
  sleep 0.2
done
[ "$(runs)" -ge 2 ] || die "the timer did not do its work in the rehearsal"
systemctl --quiet is-active "$unit.timer" || die "the timer is not running"
say "Timer: runs, and did its work twice before anything went off."

# Looked up again, in case something was plugged in or out meanwhile.
before="${own[*]}"
find_devices || die "$problem"
if [ "$what" = touchpad ]; then now="${own_touchpad[*]}"; else now="${own_keyboard[*]}"; fi
[ "$before" = "$now" ] || die "the devices have changed meanwhile, start again"
[ "$what" != touchpad ] || [ "${#mice[@]}" -gt 0 ] || die "the external mouse is gone"

start=$SECONDS
first=$(runs)
for d in "${own[@]}"; do (echo 1 >"$inputs/$d/inhibited") 2>/dev/null; done
off=yes
for d in "${own[@]}"; do [ "$(attr "$d" inhibited)" = 1 ] || off=no; done
silent=unknown
if [ "$off" = yes ]; then
  echo
  echo "OFF NOW. $try, and go on until it says so."
  sleep 0.5
  if heard 5 "${own[@]}"; then silent=no; else silent=yes; fi
  # If the timer was faster, this says nothing.
  for d in "${own[@]}"; do [ "$(attr "$d" inhibited)" = 1 ] || silent=unknown; done
  echo "Stop now. Waiting for the timer."
fi
back=no
for _ in $(seq 75); do
  is_on "${own[@]}" && [ "$(runs)" -gt "$first" ] && back=yes && break
  sleep 0.2
done
lasted=$((SECONDS - start))
# Before any question: without a keyboard nobody could answer it.
[ "$back" = yes ] || bash "$work/restore" {lock}>&-
again=no
if [ "$back" = yes ]; then
  echo
  echo "ON AGAIN. $try now, for some seconds."
  heard 20 "${own[@]}" && again=yes
fi

answered() { case $answer in y | Y | yes) echo yes ;; n | N | no) echo NO ;; *) echo "no answer" ;; esac; }
stopped="not asked"
works="not asked"
if is_on "${own[@]}"; then
  ask "Did the $what really stop working for a moment? (y/n)"
  stopped=$(answered)
  ask "Does it work again now? (y/n)"
  works=$(answered)
fi

words() { case $1 in yes) echo "yes" ;; no) echo "NO" ;; *) echo "not known" ;; esac; }
say ""
say "RESULT for the laptop's own $what"
say "  Linux took the switch:                    $(words "$off")"
say "  Nothing came from it while it was off:    $(words "$silent")"
say "  The timer turned it on by itself:         $(words "$back") (after about $lasted seconds)"
say "  It works again, measured:                 $(words "$again")"
say "  You saw it stop: $stopped. You say it works again: $works."
passed=0
if [ "$off$silent$back$again" = yesyesyesyes ]; then
  passed=1
  say "PASSED. InkDock can turn it off and on this way."
else
  say "NOT PASSED. See the lines with NO or not known."
  [ "$again" = yes ] || say "If the $what does not work now: restart. After a restart everything is on."
fi
[ "$what$passed" != touchpad1 ] || : >"$work/touchpad-passed"
finish
trap - EXIT
echo
echo "The same is in $result (until the next restart)"
[ "$passed" = 1 ]
