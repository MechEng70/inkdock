#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Tests scripts/input-off-test.sh with made-up devices in a sandbox. The real
# /sys and /dev/input are not visible there, so no real device can go off.
set -u
if [ "${INKDOCK_SANDBOX:-}" != 1 ]; then
  command -v bwrap >/dev/null || {
    echo "FAIL  bwrap is missing, refusing to run without a sandbox"
    exit 1
  }
  here=$(cd "$(dirname "$0")/.." && pwd)
  fakes=$(mktemp -d)
  trap 'rm -rf "$fakes"' EXIT
  # The timer: once after 10 seconds, then 10 seconds after each end.
  cat >"$fakes/systemd-run" <<'X'
#!/bin/bash
echo "$*" >/tmp/timer-options
case $(cat /tmp/case) in no-timer) exit 1 ;; esac
setsid bash -c 'while sleep 10; do
  [ "$(cat /tmp/case)" != never-runs ] || continue
  # One that dies after a good rehearsal.
  [ "$(cat /tmp/case)" != dies ] || [ "$(cat /run/inkdock-input-test/runs 2>/dev/null)" != 2 ] || exit
  bash /run/inkdock-input-test/restore >/dev/null 2>&1
done' >/dev/null 2>&1 &
echo $! >/tmp/timer
X
  cat >"$fakes/systemctl" <<'X'
#!/bin/bash
case $* in
*is-active*) [ "$(cat /tmp/case)" != not-active ] && kill -0 "$(cat /tmp/timer)" 2>/dev/null ;;
stop*) [ ! -e /tmp/timer ] || kill -- "-$(cat /tmp/timer)" 2>/dev/null; rm -f /tmp/timer ;;
esac
X
  chmod +x "$fakes"/*
  run() {
    local id=0
    case $1 in look* | no-sudo) id=1000 ;; esac
    bwrap --ro-bind / / --dev /dev --proc /proc --tmpfs /sys --tmpfs /run \
      --tmpfs /tmp --tmpfs /home --uid "$id" --gid "$id" \
      --ro-bind "$fakes/systemd-run" /usr/bin/systemd-run \
      --ro-bind "$fakes/systemctl" /usr/bin/systemctl \
      --ro-bind "$here/scripts/input-off-test.sh" /tmp/script.sh \
      --ro-bind "$here/tests/input-off-test.test.sh" /tmp/test.sh \
      --unshare-all --die-with-parent --clearenv --setenv PATH /usr/bin \
      --setenv HOME /tmp --setenv INKDOCK_SANDBOX 1 bash /tmp/test.sh "$1"
  }
  pids=()
  for c in look look-strange look-two look-screen look-serio1 look-other-place \
    other-model no-sudo touchpad keyboard keyboard-wait keyboard-no \
    keyboard-first no-mouse mouse-still own-silent refused no-timer not-active \
    never-runs cannot-write already-off changed killed closed late twice \
    not-silent stays-off dies dead-after; do
    run "$c" &
    pids+=($!)
  done
  failed=0
  for p in "${pids[@]}"; do wait "$p" || failed=1; done
  exit "$failed"
fi

case=$1
echo "$case" >/tmp/case
mkdir -p /sys/class/input /sys/class/dmi/id /sys/kernel/security /dev/input
echo UX8402VV >/sys/class/dmi/id/board_name
echo '[none] integrity confidentiality' >/sys/kernel/security/lockdown
keys='402000007 ff803078f800d001 feffffdfffcfffff fffffffffffffffe'

# device <number> <place> <bus> <vendor> <product> <name> <phys> <prop> <key> <rel> <abs>
device() {
  local d=/sys/devices/$2/input/input$1
  mkdir -p "$d/id" "$d/capabilities" "$d/event$1"
  echo "$3" >"$d/id/bustype"
  echo "$4" >"$d/id/vendor"
  echo "$5" >"$d/id/product"
  echo "$6" >"$d/name"
  echo "$7" >"$d/phys"
  echo "$8" >"$d/properties"
  echo "$9" >"$d/capabilities/key"
  echo "${10}" >"$d/capabilities/rel"
  echo "${11}" >"$d/capabilities/abs"
  echo SECRET-SERIAL >"$d/uniq"
  echo 0 >"$d/inhibited"
  ln -s "../../devices/$2/input/input$1" "/sys/class/input/input$1"
  mkfifo "/dev/input/event$1"
}
pci=pci0000:00/0000:00:15
pad=$pci.1/i2c_designware.1/i2c-1/i2c-ASUE1212:00/0018:04F3:3233.0001
usb=pci0000:00/0000:00:14.0/usb3/3-4/3-4:1.0/0003:32C2:0012.0004
device 1 platform/PNP0C0C:00 0019 0000 0001 "Power Button" PNP0C0C/button/input0 0 "8000 10000000000000 0" 0 0
device 3 platform/i8042/serio0 0011 0001 0001 "AT Translated Set 2 keyboard" isa0060/serio0/input0 0 "$keys" 0 0
device 6 $pci.0/i2c_designware.0/i2c-0/i2c-ELAN9008:00/0018:04F3:2F29.0002 0018 04f3 2f29 "ELAN9008:00 04F3:2F29" i2c-ELAN9008:00 2 "400 0 0 0 0 0" 0 3273800000000003
device 18 $pci.2/i2c_designware.2/i2c-2/i2c-ELAN9009:00/0018:04F3:2F2A.0003 0018 04f3 2f2a "ELAN9009:00 04F3:2F2A Stylus" i2c-ELAN9009:00 2 "c03 0 0 0 0 0" 0 1000d000003
device 21 $pci.2/i2c_designware.2/i2c-2/i2c-ELAN9009:00/0018:04F3:2F2A.0003 0018 04f3 2f2a "ELAN9009:00 04F3:2F2A Touchpad" i2c-ELAN9009:00 5 "e520 10000 0 0 0 0" 0 2e0800000000003
device 23 $pad 0018 04f3 3233 "ASUE1212:00 04F3:3233 Mouse" i2c-ASUE1212:00 0 "30000 0 0 0 0" 1943 0
device 24 $pad 0018 04f3 3233 "ASUE1212:00 04F3:3233 Touchpad" i2c-ASUE1212:00 1 "6420 30000 0 0 0 0" 0 2e0800000000003
# An external keyboard that calls itself what the laptop's own is called.
device 25 $usb 0003 32c2 0012 "AT Translated Set 2 keyboard" usb-0000:00:14.0-4/input0 0 "$keys" 0 0
[ "$case" = no-mouse ] ||
  device 27 $usb 0003 32c2 0012 "Mouse of Somebody" usb-0000:00:14.0-4/input1 0 "ff0000 0 0 0 0" 1943 0
device 53 virtual/input 0006 2333 6666 "virtual device" "" 0 "ffffffffff 0 0 0 $keys" 147 0

s=/sys/class/input
work=/run/inkdock-input-test
case $case in
look-strange) echo "Another keyboard" >$s/input3/name ;;
look-two) device 60 platform/i8042/serio0 0011 0001 0001 "AT Translated Set 2 keyboard" isa0060/serio0/input0 0 "$keys" 0 0 ;;
look-screen) echo 2 >$s/input24/properties ;;
look-serio1) device 60 platform/i8042/serio1 0011 0002 0001 "PS/2 Mouse" isa0060/serio1/input0 0 "70000 0 0 0 0" 3 0 ;;
look-other-place) rm $s/input3 ;;
other-model) echo UX482EG >/sys/class/dmi/id/board_name ;;
already-off) echo 1 >$s/input21/inhibited ;;
cannot-write) rm $s/input1/inhibited && mkdir $s/input1/inhibited ;;
esac

# Notes every device that is ever off.
(while sleep 0.05; do
  for f in "$s"/input*/inhibited; do
    read -r now <"$f" && [ "$now" = 1 ] && echo "${f%/inhibited}" >>/tmp/was-off
  done 2>/dev/null
done) &
# Hands that use all devices all the time. One that is off sends nothing. It
# opens and writes at once. If a hand opens the pipe and ends before it writes, which
# happened on a busy computer, the script stops listening to that device.
python3 -I - "$case" >/dev/null 2>&1 <<'X' &
import glob, os, re, sys, time

case = sys.argv[1]
still = {"mouse-still": [27], "own-silent": [23, 24], "keyboard-wait": [25], "keyboard-no": [25]}
devices = [int(re.sub(r"\D", "", f)) for f in glob.glob("/dev/input/event*")]
while True:
    time.sleep(0.1)
    for n in devices:
        if n in still.get(case, []):
            continue
        if case == "dead-after" and n in (23, 24) and os.path.exists("/tmp/was-off"):
            continue
        try:
            with open(f"/sys/class/input/input{n}/inhibited") as f:
                if f.read().strip() != "0" and case != "not-silent":
                    continue
            # Fails at once if nobody listens.
            pipe = os.open(f"/dev/input/event{n}", os.O_WRONLY | os.O_NONBLOCK)
        except OSError:
            continue
        try:
            os.write(pipe, bytes(24))
        except OSError:
            pass
        os.close(pipe)
X

part=touchpad
own='input23 input24'
words='yes\ny\ny\n'
case $case in
look*) part=look ;;
keyboard*)
  part=keyboard
  own=input3
  ;;
refused) words='no\n' ;;
esac
case $case in keyboard | keyboard-wait | keyboard-no)
  mkdir $work
  touch $work/touchpad-passed
  ;;
esac
[ "$case" != keyboard-wait ] || words='yes\nwait\ny\ny\n'
[ "$case" != keyboard-no ] || words='yes\nno\n'

start() { bash /tmp/script.sh "$part" >/tmp/out 2>&1; }
wait_for() { # wait_for <seconds> <command>
  local n=$(($1 * 10))
  shift
  while ! "$@"; do
    n=$((n - 1))
    [ "$n" -gt 0 ] || return 1
    sleep 0.1
  done
}
went_off() { [ -e /tmp/was-off ]; }
all_on() { [ "$(cat $s/input*/inhibited 2>/dev/null | sort -u)" = 0 ]; }
fail() {
  echo "FAIL  $case: $1"
  cat /tmp/out /tmp/was-off 2>/dev/null | sort | uniq -c | sort -rn | head -5
  cat /tmp/out
  exit 1
}

case $case in
killed | closed | late | twice)
  # shellcheck disable=SC2059 # The words hold line ends.
  { printf "$words"; sleep 60; } | start &
  wait_for 60 went_off || fail "it never went off"
  pid=$(pgrep -of 'bash /tmp/script.sh')
  case $case in
  closed) kill -HUP "$pid" ;;
  twice)
    bash /tmp/script.sh touchpad >/tmp/second 2>&1 </dev/null
    grep -q 'already running' /tmp/second || fail "a second one started"
    kill -KILL "$pid"
    ;;
  *) kill -KILL "$pid" ;;
  esac
  wait_for 12 all_on || fail "it did not come on again by itself"
  if [ "$case" = late ]; then
    # A script that was held up and writes "off" long after the timer's turn.
    sleep 1
    echo 1 >$s/input3/inhibited
    own+=' input3'
    wait_for 12 all_on || fail "the timer did not go on"
  fi
  status=1
  ;;
dies)
  # Nobody answers the questions, as without a keyboard.
  { printf 'yes\n'; sleep 60; } | start &
  wait_for 60 went_off || fail "it never went off"
  wait_for 22 all_on || fail "it waited for an answer while it was off"
  status=1
  ;;
changed)
  (
    wait_for 40 [ -e /tmp/timer ]
    mv $s/input24 $s/input70
  ) &
  # shellcheck disable=SC2059
  printf "$words" | start
  status=$?
  ;;
stays-off)
  # The way back does not get through until much later.
  (
    wait_for 60 went_off
    mv $work/restore /tmp/restore
    sleep 25
    mv /tmp/restore $work/restore
  ) &
  # shellcheck disable=SC2059
  { printf "$words"; sleep 60; } | start
  status=$?
  ;;
*)
  # shellcheck disable=SC2059
  printf "$words" | start
  status=$?
  ;;
esac
sleep 0.2

got=$(sort -u /tmp/was-off 2>/dev/null | sed 's|.*/||' | xargs)
[ "$case" = already-off ] || all_on || fail "something is still off"
says() { grep -q -- "$1" /tmp/out || fail "it does not say: $1"; }
case $case in
look)
  [ "$status" = 0 ] || fail "status $status"
  grep -c "OWN KEYBOARD" /tmp/out | grep -qx 1 || fail "not one keyboard"
  grep "OWN KEYBOARD" /tmp/out | grep -q ' input3 ' || fail "the wrong keyboard"
  [ "$(grep "OWN TOUCHPAD" /tmp/out | awk '{print $1}' | xargs)" = "input23 input24" ] || fail "the wrong touchpad"
  grep -q "Somebody" /tmp/inkdock-input-look.txt && fail "an external name is in the file"
  [ -z "$got" ] && [ ! -e $work ] || fail "it changed something"
  ;;
look-*)
  [ "$status" = 1 ] || fail "status $status"
  says "NOT SURE"
  ;;
other-model) says "only for the ASUS UX8402VV" ;;
no-sudo) says "run it with sudo" ;;
keyboard-first) says "do the touchpad first" ;;
no-mouse) says "no external mouse is plugged in" ;;
mouse-still) says "no external mouse moved" ;;
own-silent) says "nothing came from the laptop's own" ;;
refused | keyboard-no) says "not started" ;;
no-timer) says "the timer could not be set" ;;
not-active) says "the timer is not running" ;;
never-runs | cannot-write) says "the timer did not do its work" ;;
already-off) says "something is off already" ;;
changed) says "Stopped, nothing was turned off" ;;
touchpad | keyboard | keyboard-wait)
  [ "$status" = 0 ] || fail "status $status"
  says "^PASSED"
  [ -e $work/touchpad-passed ] || fail "the next step would not start"
  [ ! -e /tmp/timer ] || fail "the timer is still there"
  grep -q "^PASSED" $work/result-$part.txt || fail "the file is not complete"
  ;;
dead-after)
  says "^NOT PASSED"
  says "does not work now: restart"
  ;;
not-silent)
  says "^NOT PASSED"
  [ ! -e $work/touchpad-passed ] || fail "the next step would start"
  ;;
stays-off) [ ! -e /tmp/timer ] || says "The timer goes on" ;;
esac
case $case in
touchpad | keyboard | keyboard-wait | not-silent | killed | closed | late | twice | stays-off | dies | dead-after)
  [ "$got" = "$(tr ' ' '\n' <<<"$own" | sort -u | xargs)" ] || fail "off were: $got"
  grep -q -- "--on-active=10s --on-unit-inactive=10s" /tmp/timer-options || fail "the timer runs only once"
  ;;
already-off) ;;
*)
  [ -z "$got" ] || fail "something went off: $got"
  [ "$status" != 0 ] || [ "$case" = look ] || fail "status 0"
  ;;
esac
! grep -rq SECRET-SERIAL /tmp/out $work /tmp/inkdock-input-look.txt 2>/dev/null || fail "a serial number"
echo "ok    $case"
