#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Tests the service, the command line tool and the root helper together.
# Runs in a sandbox with a fake /sys, a fake logind, a private D-Bus and a
# private PipeWire. The real screen, microphones and settings are not visible.
# shellcheck disable=SC2329 # until_ok and the end of this file run functions by their name.
set -u
if [ "${INKDOCK_SANDBOX:-}" != 1 ]; then
  for tool in bwrap udevadm dbus-run-session pipewire pipewire-pulse pactl pw-metadata; do
    command -v "$tool" >/dev/null || {
      echo "FAIL  $tool is missing"
      exit 1
    }
  done
  cd "$(dirname "$0")/.." || exit 1
  [ "${INKDOCK_LIMITED:-}" = 1 ] || exec scripts/limited.sh "$PWD/tests/service.sh" "$@"
  # check.sh has built them already.
  programs=${INKDOCK_PROGRAMS:-target/debug}
  [ -n "${INKDOCK_PROGRAMS:-}" ] ||
    cargo build --quiet --locked -p service -p helper || exit 1
  # Each part has a sandbox of its own, so they can run side by side.
  part() {
    # As after install.sh alone, without the commands that need root.
    local helper=(--ro-bind "$programs/inkdock-helper" /usr/local/libexec/inkdock/helper)
    [ "$1" != without_root ] || helper=()
    echo 7.3.11-300.fc45.x86_64 >"$logs/linux/$1"
    timeout --kill-after=5 60 bwrap --ro-bind / / --dev /dev --proc /proc \
      --bind "$logs/linux/$1" /proc/sys/kernel/osrelease \
      --tmpfs /sys --tmpfs /run --tmpfs /tmp --tmpfs /home --tmpfs /usr/local \
      --dir /tmp/home --perms 0700 --dir /tmp/run \
      --ro-bind "$programs/inkdock" /usr/local/bin/inkdock \
      "${helper[@]}" \
      --ro-bind tests/service/pkexec /usr/bin/pkexec \
      --ro-bind tests/service/systemctl /usr/bin/systemctl \
      --ro-bind /usr/bin/udevadm /usr/local/bin/real-udevadm \
      --ro-bind tests/service/udevadm /usr/bin/udevadm \
      --tmpfs /usr/lib/udev/rules.d --tmpfs /etc/udev/rules.d \
      --ro-bind data/60-inkdock-camera.rules /tmp/60-inkdock-camera.rules \
      --ro-bind uninstall.sh /tmp/uninstall.sh \
      --ro-bind tests/service /tmp/service --ro-bind tests/service.sh /tmp/test.sh \
      --tmpfs /usr/share/polkit-1/actions \
      --ro-bind data/org.inkdock.policy /tmp/org.inkdock.policy \
      --unshare-all --uid 0 --gid 0 --cap-add CAP_NET_ADMIN --die-with-parent --clearenv --chdir /tmp \
      --setenv PATH /usr/local/bin:/usr/bin --setenv HOME /tmp/home \
      --setenv XDG_RUNTIME_DIR /tmp/run --setenv GSETTINGS_BACKEND keyfile \
      --setenv GIO_USE_VFS local --setenv LANG C.UTF-8 --setenv INKDOCK_SANDBOX 1 \
      dbus-run-session -- bash /tmp/test.sh "$1"
  }
  logs=$(mktemp -d)
  mkdir "$logs/linux"
  trap 'rm -rf "$logs"' EXIT
  parts=(basics cameras layout without_service left_alone without_root)
  failed=0
  for p in "${parts[@]}"; do
    (part "$p" >"$logs/$p" 2>&1 || echo "FAIL  part $p" >>"$logs/$p") &
  done
  wait
  for p in "${parts[@]}"; do
    cat "$logs/$p"
    grep -q '^FAIL' "$logs/$p" && failed=1
  done
  exit "$failed"
fi

# The rule looks for the marker in /run/user/<id>.
mkdir -p /run/user /tmp/run/inkdock
ln -s /tmp/run /run/user/1000
marker=/tmp/run/inkdock/camera-off
has_marker() { [ -e "$marker" ] && echo yes || echo no; }
use_rule() { cp /tmp/60-inkdock-camera.rules /etc/udev/rules.d/; }

export DBUS_SYSTEM_BUS_ADDRESS=$DBUS_SESSION_BUS_ADDRESS
light=/sys/class/backlight/asus_screenpad
failures=0
check() { # check <what> <wanted> <got>
  if [ "$2" = "$3" ]; then
    echo "ok    $1"
  else
    echo "FAIL  $1: wanted $2, got $3"
    failures=1
  fi
}
until_ok() { # until_ok <command...>: waits up to 5 seconds
  for _ in $(seq 100); do
    "$@" >/dev/null 2>&1 && return 0
    sleep 0.05
  done
  return 1
}
value() { inkdock status | sed -n "s/^$1: //p"; }
# Only what the running service says.
is() { inkdock status >/dev/null 2>&1 && [ "$(value "$1")" = "$2" ]; }
muted() { pactl get-source-mute "$1" | sed 's/Mute: //'; }
is_muted() { [ "$(muted "$1")" = "$2" ]; }
source_on() {
  pactl load-module module-null-sink media.class=Audio/Source/Virtual \
    sink_name="$1" >/dev/null
}

policy=/usr/share/polkit-1/actions/org.inkdock.policy
cp /tmp/org.inkdock.policy "$policy"

# The tested laptop. /tmp/service/pkexec plays its firmware.
firmware=/sys/kernel/debug/asus-nb-wmi
mkdir -p /sys/class/dmi/id "$firmware"
echo UX8402VV >/sys/class/dmi/id/board_name
echo 0x00000000 | tee "$firmware/dev_id" "$firmware/dsts" >/dev/null

# A computer whose panel was left dark, with wrong pen settings.
mkdir -p "$light" /sys/class/drm/card1-DP-1 /sys/class/drm/card1-eDP-1
head -c 128 /dev/zero >/tmp/edid
cp /tmp/edid /tmp/edid-main
printf '\x09\xe5\x8d\x0a' | dd of=/tmp/edid bs=1 seek=8 conv=notrunc status=none
printf '\x4c\x83\x90\x41' | dd of=/tmp/edid-main bs=1 seek=8 conv=notrunc status=none
cp /tmp/edid-main /sys/class/drm/card1-eDP-1/edid
cp /tmp/edid-main /tmp/edid-unknown
printf '\x10\xac\x01\x02' | dd of=/tmp/edid-unknown bs=1 seek=8 conv=notrunc status=none
: >/sys/class/drm/card1-DP-1/edid
echo 4 >"$light/bl_power"
echo 203 | tee "$light/brightness" >"$light/actual_brightness"
echo 255 >"$light/max_brightness"
pen=org.gnome.desktop.peripherals.tablet:/org/gnome/desktop/peripherals/tablets/04f3:2f2a/
pen2=org.gnome.desktop.peripherals.tablet:/org/gnome/desktop/peripherals/tablets/04f3:2f29/
gsettings set "$pen" output "['BOE', '0x0a8d']" # Damaged: GNOME needs three parts.
for id in 4:2f29 6:2f2a; do
  mkdir -p "/sys/class/input/event${id%:*}/device/id"
  echo 04f3 >"/sys/class/input/event${id%:*}/device/id/vendor"
  echo "${id#*:}" >"/sys/class/input/event${id%:*}/device/id/product"
done

# The store where the sound server keeps which input is in use. On a real computer
# the session manager makes it.
mkdir -p /tmp/home/.config/pipewire/pipewire.conf.d
echo 'context.objects = [ { factory = metadata args = { metadata.name = default } } ]' \
  >/tmp/home/.config/pipewire/pipewire.conf.d/default.conf
use_mic() {
  pw-metadata 0 default.audio.source "{\"name\":\"$1\"}" Spa:String:JSON >/dev/null
  until_ok uses "$1"
}
uses() { [ "$(pactl get-default-source)" = "$1" ]; }

echo 1 >/tmp/login
python3 -I /tmp/service/logind.py &
pipewire >/tmp/pipewire.log 2>&1 &
until_ok test -S /tmp/run/pipewire-0
# Otherwise pactl may make this folder first, and the sound server gives up.
mkdir -m 700 /tmp/run/pulse
pipewire-pulse >/tmp/pulse.log 2>&1 &
until_ok pactl info || echo "FAIL  the private sound server did not start"

basics() {
  inkdock status >/dev/null 2>/tmp/err
  check "says when the service is not running" "InkDock's service is not running" "$(cat /tmp/err)"

  inkdock service >/tmp/service.log 2>&1 &
  service=$!
  until_ok is ScreenPower on
  check "login turns a dark screen on" on "$(value ScreenPower)"
  until_ok test -s /tmp/run/inkdock-login-done
  check "login repairs the pen" "['BOE', '0x0a8d', '0x00000000', 'DP-1']" "$(gsettings get "$pen" output)"
  check "the old pen setting is saved" 1 "$(grep -c '"BOE", "0x0a8d"\]' /tmp/home/.local/state/inkdock/pens-backup.txt)"
  inkdock service 2>/tmp/err
  check "a second service refuses to start" "The service is already running" "$(cat /tmp/err)"
  check "no camera" absent "$(value Camera)"
  check "says so" "No camera was found" "$(inkdock camera off 2>&1)"
  gdbus monitor --session --dest org.inkdock.Service >>/tmp/signals 2>&1 &

  # Brightness.
  inkdock brightness 40
  check "brightness is set" 40 "$(value ScreenBrightness)"
  inkdock brightness up
  check "brightness goes up" 50 "$(value ScreenBrightness)"
  inkdock brightness 0
  check "the darkest setting is not black" 13 "$(cat "$light/brightness")"
  inkdock brightness 101 2>/dev/null
  check "a silly number is refused" 0 "$(value ScreenBrightness)"
  inkdock brightness 80

  # Screen power.
  : >/tmp/signals
  inkdock screen toggle
  check "toggle turns the screen off" off "$(value ScreenPower)"
  # GNOME needs 3 to 4 seconds to notice a dark panel. Here it never does.
  until_ok grep -q "'ScreenPower': <'off'>" /tmp/signals
  check "which the toolbar and menu hear at once" 1 "$(grep -c "'ScreenPower': <'off'>" /tmp/signals)"
  inkdock brightness 30 2>/tmp/err
  check "no brightness while off" "The lower screen is off" "$(cat /tmp/err)"
  kill "$service"
  wait "$service" 2>/dev/null
  inkdock screen toggle
  check "toggle turns it on without the service" 0 "$(cat "$light/bl_power")"
  echo 4 >"$light/bl_power" # Off again, by someone else.
  inkdock screen toggle
  check "toggle finds out by itself that it is off" 0 "$(cat "$light/bl_power")"
  touch /tmp/deny
  inkdock screen off 2>/tmp/err
  check "a refusal is reported" "Not allowed. This works only at this computer" "$(cat /tmp/err)"
  check "and the screen stays on" 0 "$(cat "$light/bl_power")"
  rm /tmp/deny
  check "only fixed requests reach the helper" "/usr/local/libexec/inkdock/helper screen-check /usr/local/libexec/inkdock/helper screen-off /usr/local/libexec/inkdock/helper screen-on" "$(sort -u /tmp/pkexec.log | xargs)"

  # Microphones.
  inkdock screen off
  inkdock service >>/tmp/service.log 2>&1 &
  service=$!
  until_ok is Microphone absent
  until_ok is ScreenPower off
  check "a restart does not touch the screen" off "$(value ScreenPower)"
  check "no microphone" absent "$(value Microphone)"
  source_on one
  source_on two
  pactl set-source-mute two 1
  pactl load-module module-null-sink sink_name=speaker >/dev/null
  until_ok is Microphone on
  check "one live input means on" on "$(value Microphone)"
  gdbus monitor --session --dest org.inkdock.Service >/tmp/changes 2>&1 &
  monitor=$!
  until_ok grep -q 'is owned by' /tmp/changes
  inkdock mic off
  until_ok grep -q PropertiesChanged /tmp/changes
  kill "$monitor"
  check "tells the toolbar in the standard form" 1 \
    "$(grep -c "PropertiesChanged ('org.inkdock.Service', {.*'Microphone': <'off'>.*}, @as \[\])" /tmp/changes)"
  check "every input is muted" "yes yes" "$(muted one) $(muted two)"
  check "shown as off" off "$(value Microphone)"
  check "the speaker monitor is not an input" no "$(muted speaker.monitor)"
  source_on three
  until_ok is_muted three yes
  check "a new input is muted while off" yes "$(muted three)"
  until_ok is Microphone off

  kill "$service"
  wait "$service" 2>/dev/null
  inkdock service >>/tmp/service.log 2>&1 &
  until_ok is Microphone off
  inkdock mic on
  check "on brings back only its own" "no yes no" "$(muted one) $(muted two) $(muted three)"
  pactl set-source-mute one 1
  pactl set-source-mute three 1
  until_ok is Microphone off
  check "muting elsewhere shows as off" off "$(value Microphone)"
  inkdock mic toggle
  check "toggle gives a live input" on "$(value Microphone)"
  inkdock mic off
  pactl set-source-mute one 0
  until_ok is Microphone on
  check "unmuting elsewhere shows as on" on "$(value Microphone)"
  check "changes are announced" yes "$(grep -q "PropertiesChanged.*Microphone.*off" /tmp/signals && echo yes)"

  # As GNOME's own key does it: only the one in use, and another one is live.
  in_use() { # in_use <the one in use> <mute one> <mute two> <mute three>
    inkdock mic on
    use_mic "$1" || echo "the sound server did not take $1"
    pactl set-source-mute one "$2"
    pactl set-source-mute two "$3"
    pactl set-source-mute three "$4"
    sleep 0.5
    inkdock mic off
    inkdock mic on
    echo "$(muted one) $(muted two) $(muted three)"
  }
  check "on brings back the one in use, and no other that was muted" "no no yes" "$(in_use one 1 0 1)"
  check "also after another one is in use" "yes no no" "$(in_use two 1 1 0)"
  check "the one in use was live" "no yes yes" "$(in_use one 0 1 1)"
  inkdock mic off
  use_mic three
  sleep 0.5
  inkdock mic on
  check "another one came into use while off" no "$(muted three)"
}

# Cameras. The same parts as on the real computer.
cameras() { bash /tmp/service/cameras "$@"; }
allowed() { cat "/sys/bus/usb/devices/$1/authorized"; }
video() { for p in /sys/bus/usb/devices/{3-8:1.[0-3],3-2.3.4:1.[0-2]}; do echo "$(<"$p/authorized")"; done | xargs; }
sound() { echo "$(allowed 3-2.3.4:1.3) $(allowed 3-2.3.4:1.4)"; }
mkdir -p /sys/bus/usb/devices
: >/sys/bus/usb/drivers_probe

cameras_part() {
  inkdock service >/tmp/service.log 2>&1 &
  until_ok is Camera absent
  gdbus monitor --session --dest org.inkdock.Service >>/tmp/signals 2>&1 &
  cameras plug 3-8
  until_ok is Camera on
  check "a camera is noticed" on "$(value Camera)"
  cameras plug 3-2.3.4
  inkdock camera off
  check "camera off" off "$(value Camera)"
  check "covers colour, infrared and the webcam" "0 0 0 0 0 0 0" "$(video)"
  check "the webcam's microphone stays connected" "1 1" "$(sound)"
  check "no picture device is left" 0 "$(find /sys/class/video4linux -mindepth 1 -maxdepth 1 | wc -l)"
  inkdock camera on
  check "camera on" "on 1 1 1 1 1 1 1" "$(value Camera) $(video)"

  inkdock camera toggle
  cameras unplug 3-2.3.4
  touch /tmp/slow
  : >/tmp/signals # What is announced from here on.
  cameras plug 3-2.3.4
  until_ok grep -q "'Camera': <'off'>" /tmp/signals
  check "not shown as off until that is certain" "switching off" \
    "$(grep -o "'Camera': <'[a-z]*'" /tmp/signals | cut -d"'" -f4 | xargs)"
  check "a camera plugged in while off is turned off" "off 0 0 0 0 0 0 0" "$(value Camera) $(video)"
  check "but not its microphone" "1 1" "$(sound)"

  # The same with the udev rule.
  use_rule
  cameras unplug 3-2.3.4
  : >/tmp/signals
  : >/tmp/udev-writes
  cameras plug 3-2.3.4
  check "the rule switches off all its video parts" \
    "3-2.3.4:1.0 authorized=0 3-2.3.4:1.1 authorized=0 3-2.3.4:1.2 authorized=0" "$(xargs </tmp/udev-writes)"
  sleep 1.5 # Longer than a new camera may go unmentioned.
  check "with the rule nothing else than off is announced" "" \
    "$(grep -o "'Camera': <'[a-z]*'" /tmp/signals | grep -v off)"
  check "off, and the microphone works" "off 0 0 0 0 0 0 0 1 1" "$(value Camera) $(video) $(sound)"
  rm /tmp/slow

  # On: first the marker goes, then udev finishes, then the cameras come.
  : >/tmp/marker.log
  touch /tmp/late-rule
  inkdock camera on
  check "the marker goes before the cameras come" "settle none camera-on none" "$(xargs </tmp/marker.log)"
  check "a camera caught at that moment is not left blocked" "on 1 1 1 1 1 1 1" "$(value Camera) $(video)"
  cameras unplug 3-2.3.4
  cameras plug 3-2.3.4
  check "a camera plugged in while on works" "on 1 1 1 1 1 1 1" "$(value Camera) $(video)"
  : >/tmp/marker.log
  inkdock camera off
  check "the marker is there before the cameras go" "camera-off marker" "$(head -1 /tmp/marker.log)"

  # Any program of the user can take the marker away or make one.
  rm "$marker"
  cameras unplug 3-2.3.4
  cameras plug 3-2.3.4
  until_ok is Camera off
  check "without the marker it is still turned off afterwards" "off 0 0 0 0 0 0 0" "$(value Camera) $(video)"
  inkdock camera on
  touch "$marker"
  cameras unplug 3-2.3.4
  cameras plug 3-2.3.4
  check "a foreign marker blocks only the new camera" "on 1 1 1 1 0 0 0 1 1" "$(value Camera) $(video) $(sound)"
  inkdock camera on
  check "and camera on repairs that" "on 1 1 1 1 1 1 1 no" "$(value Camera) $(video) $(has_marker)"
  inkdock camera off

  cameras virtual
  until_ok is Camera blocked
  check "a camera that cannot be switched is named" "blocked CameraProblems: Virtual camera" \
    "$(value Camera) $(inkdock status | grep Problems)"
  cameras no-virtual
  until_ok is Camera off
  check "off again without it" off "$(value Camera)"
  inkdock camera on
  touch /tmp/stuck
  inkdock camera off 2>/tmp/err
  check "never off when switching does not work" "blocked Can't turn off: Built-in camera, Test Webcam" \
    "$(value Camera) $(cat /tmp/err)"
  rm /tmp/stuck
  inkdock camera on
  touch /tmp/deny
  inkdock camera off 2>/tmp/err
  check "a refused camera is not off" "blocked Not allowed. This works only at this computer" \
    "$(value Camera) $(cat /tmp/err)"
  rm /tmp/deny
  inkdock camera off
  check "works again when allowed" off "$(value Camera)"
  pkill -f "inkdock service"
  sleep 0.2
  rm "$marker"
  cameras plug 3-8 # As after a reboot, all cameras are back.
  inkdock service >>/tmp/service.log 2>&1 &
  until_ok is Camera off
  check "off is remembered after a restart" "off 0 0 0 0 0 0 0 yes" "$(value Camera) $(video) $(has_marker)"

  # The camera switch was removed while the cameras were off. A marker would
  # then block new cameras, and nobody could bring them back.
  local missing="InkDock's camera switch is not installed"
  local wish=/tmp/home/.local/state/inkdock/camera.ini
  rm "$policy"
  pkill -f "inkdock service"
  sleep 0.2
  rm "$marker"
  inkdock service >>/tmp/service.log 2>&1 &
  until_ok is Camera unavailable
  sleep 0.3
  check "no marker without the camera switch" no "$(has_marker)"
  # Installed again while the service runs. The next camera brings it back.
  cp /tmp/org.inkdock.policy "$policy"
  cameras unplug 3-8
  cameras plug 3-8
  until_ok is Camera off
  check "the marker comes with the camera switch" "off yes" "$(value Camera) $(has_marker)"
  rm "$policy"
  touch "$marker"
  check "camera on says what is missing" "$missing" "$(inkdock camera on 2>&1)"
  check "but clears the wish and the marker first" "off=false no" "$(grep off= "$wish") $(has_marker)"
  check "off does not make one" "$missing off=false no" "$(inkdock camera off 2>&1) $(grep off= "$wish") $(has_marker)"
  # Only some cameras came back. That is not a success.
  cp /tmp/org.inkdock.policy "$policy"
  touch /tmp/partial
  check "a camera that stays off is mentioned" "1 Not every camera could be turned on" "$(
    problem=$(inkdock camera on 2>&1)
    echo "$? $problem"
  )"
  rm /tmp/partial "$policy"
  sed -i s/false/true/ "$wish"
  pkill -f "inkdock service"
  sleep 0.2
  touch "$marker"
  check "the same without the service" "$missing off=false no" "$(inkdock camera on 2>&1) $(grep off= "$wish") $(has_marker)"
  cp /tmp/org.inkdock.policy "$policy"
  inkdock service >>/tmp/service.log 2>&1 &
  until_ok inkdock status
  inkdock camera on
  check "all is well with the switch back" "on 1 1 1 1 1 1 1" "$(value Camera) $(video)"
}

# Monitor layout. Places are x, y, rotation, primary.
desk() { gdbus call --session --dest org.gnome.Mutter.DisplayConfig \
  --object-path /org/gnome/Mutter/DisplayConfig --method "org.inkdock.Desk.$1" "${@:2}"; }
# The layout once it has stopped changing.
places() {
  sleep 0.6
  desk Show | sed "s/^('//;s/',)$//"
}
others="HPN=0,0,1,0 SAM=2560,0,0,0 SDC=1562,1440,0,1 persistent=0"
all="BOE=1562,2640,0,0 $others"
lit_desk() {
  cp /tmp/edid /sys/class/drm/card1-DP-1/edid
  echo 0 >"$light/bl_power"
  python3 -I /tmp/service/mutter.py 2>/tmp/mutter.log &
  until_ok desk Show
}
layout_part() {
  lit_desk
  inkdock service >>/tmp/service.log 2>&1 &
  until_ok is ScreenPower on
  sleep 2.5 # Long enough to be remembered.
  check "starts with the user's layout" "$all" "$(places)"
  # Every change makes all monitors flicker.
  corrections() { grep -c "monitor layout kept" /tmp/service.log; }
  inkdock screen off
  check "off leaves the others where they were" "$others" "$(places)"
  check "with one change of the layout" 1 "$(corrections)"
  inkdock screen on
  check "on restores the full layout" "$all" "$(places)"
  check "with none, as GNOME knows this one" 1 "$(corrections)"
  inkdock screen off
  desk Wake >/dev/null
  check "waking up keeps it" "$others" "$(places)"
  desk Dock none >/dev/null
  check "the laptop alone" "SDC=0,0,0,1 persistent=0" "$(places)"
  inkdock screen on
  check "the lower screen is below the laptop's" "BOE=0,1200,0,0 SDC=0,0,0,1 persistent=0" "$(places)"
  inkdock screen off
  desk Dock desk2 >/dev/null
  check "docked on other connectors while off" "$others" "$(places)"
  inkdock screen on
  check "and on again" "$all" "$(places)"

  # A new login with a dark screen. GNOME starts with its own idea.
  inkdock screen off
  sleep 2.5
  pkill -f "inkdock service"
  desk Dock desk >/dev/null
  desk Wake >/dev/null
  # The marker of the last login is still there, as after a quick logout.
  echo 2 >/tmp/login
  inkdock service >>/tmp/service.log 2>&1 &
  until_ok is ScreenPower on
  check "a new login restores the full layout" "$all" "$(places)"

  desk Drag SDC 1000 1440 >/dev/null
  desk Drag BOE 1000 2640 >/dev/null
  check "the user's own change is kept" "BOE=1000,2640,0,0 HPN=0,0,1,0 SAM=2560,0,0,0 SDC=1000,1440,0,1 persistent=0" "$(places)"
  inkdock screen off
  check "also when turning off" "HPN=0,0,1,0 SAM=2560,0,0,0 SDC=1000,1440,0,1 persistent=0" "$(places)"
  check "quick changes are not mistaken for a fight" 0 "$(grep -c 'giving up' /tmp/service.log)"

  # Something that always moves the monitors back must not cause an endless loop.
  inkdock screen on
  places >/dev/null
  desk Drag SDC 1300 1440 >/dev/null
  sleep 0.5
  inkdock screen off
  for _ in $(seq 12); do
    desk Wake >/dev/null
    sleep 0.1
  done
  check "gives up when something else insists" yes "$(grep -q 'giving up' /tmp/service.log && echo yes)"
}

# Turned off, or crashed. The stand-in for systemd starts and stops the service.
without_service() {
  local link=$HOME/.config/systemd/user/graphical-session.target.wants/inkdock.service
  off_list() { inkdock status 2>/dev/null | grep TurnedOff; }
  replug() {
    cameras unplug 3-2.3.4
    cameras plug 3-2.3.4
  }
  use_rule
  rmdir /tmp/run/inkdock # Here the stand-in for systemd makes it.
  touch /tmp/run-service
  lit_desk
  source_on one
  cameras plug 3-8
  cameras plug 3-2.3.4
  check "turning on says nothing" "" "$(inkdock on 2>&1)"
  until_ok is Microphone on
  sleep 2.5 # Long enough for the layout to be remembered.
  check "ready to turn off" "$all" "$(places)"
  check "on also after a restart" yes "$([ -L "$link" ] && echo yes)"
  inkdock camera off
  inkdock mic off
  check "knows what it turned off" "TurnedOff: camera, microphone" "$(off_list)"

  inkdock screen off
  inkdock off
  check "turning off lights the screen first" 0 "$(cat "$light/bl_power")"
  check "with the full layout" "$all" "$(places)"
  check "stops the service" no "$(running)"
  check "stays off after a restart" no "$([ -L "$link" ] && echo yes || echo no)"
  check "leaves the camera and microphone alone" "TurnedOff: camera, microphone" "$(off_list)"
  inkdock screen toggle
  check "Super+F8 works while off" 4 "$(cat "$light/bl_power")"
  check "and keeps the other monitors in place" "$others" "$(places)"
  inkdock screen toggle
  check "and back" "0 $all" "$(cat "$light/bl_power") $(places)"
  replug
  check "a camera plugged in after turning off works" "0 0 0 0 1 1 1 no" "$(video) $(has_marker)"
  check "off needs the service" "InkDock's service is not running" "$(inkdock mic off 2>&1)"
  inkdock camera on
  check "camera on works while off" "1 1 1 1 1 1 1" "$(video)"
  inkdock mic on
  check "microphone on works while off" no "$(muted one)"
  check "nothing is off any more" "TurnedOff: " "$(off_list)"
  source_on two
  use_mic one
  pactl set-source-mute one 1
  inkdock mic on
  check "also the one in use, if GNOME muted it" "no no" "$(muted one) $(muted two)"

  touch /tmp/deny
  echo 4 >"$light/bl_power"
  : >/sys/class/drm/card1-DP-1/edid
  inkdock on
  inkdock off 2>/tmp/err
  check "stays on if the screen cannot be lit" "yes Not allowed. This works only at this computer" \
    "$(running) $(cat /tmp/err)"
  rm /tmp/deny
  inkdock screen on
  check "on again and nothing was forgotten" "on on" "$(value Camera) $(value Microphone)"

  inkdock camera off
  check "the rule is ready again" yes "$(has_marker)"
  pkill -9 -f "inkdock service"
  rm -r /tmp/run/inkdock # What systemd does then. Checked once with the real one.
  replug
  check "a camera plugged in after a crash works" "0 0 0 0 1 1 1" "$(video)"
  inkdock camera on
  check "camera on works after a crash" "1 1 1 1 1 1 1" "$(video)"
  inkdock screen off
  inkdock screen on
  check "the screen works after a crash" "$all" "$(places)"
  inkdock restart
  check "restart brings it back" "yes on" "$(running) $(value ScreenPower)"
  # Another switch is just running. A held key does nothing, a command waits.
  flock /tmp/run/inkdock-screen.lock sleep 0.7 &
  sleep 0.1
  inkdock screen toggle
  check "a held key does nothing" 0 "$(cat "$light/bl_power")"
  inkdock screen off
  check "a command waits for its turn" 4 "$(cat "$light/bl_power")"
  inkdock screen on
  local crossed="['SDC', '0x4190', '0x00000000', 'eDP-1']"
  gsettings set "$pen" output "$crossed"
  gsettings set "$pen" mapping relative
  inkdock restart
  check "a crossed pen is only reported" \
    "The pen for the lower screen is assigned to the main screen $crossed" \
    "$(inkdock pens | head -1) $(gsettings get "$pen" output)"
  check "a reset needs a yes" "Add --yes to reset the pen settings without a question 'relative'" \
    "$(inkdock pens reset 2>&1 </dev/null) $(gsettings get "$pen" mapping)"
  check "a reset" "Each pen is set to its own screen" "$(inkdock pens reset --yes)"
  check "sets screen and mapping" "['BOE', '0x0a8d', '0x00000000', 'DP-1'] 'absolute'" \
    "$(gsettings get "$pen" output) $(gsettings get "$pen" mapping)"
  mv /sys/class/input /sys/class/other
  check "not with unknown pens" "InkDock does not recognize the pens or screens of this computer." "$(inkdock pens reset --yes 2>&1)"
  mv /sys/class/other /sys/class/input
  touch /tmp/broken-systemctl
  check "a real failure is reported once" "Failed to connect to the user manager
InkDock could not be restarted" "$(inkdock restart 2>&1)"
  rm /tmp/broken-systemctl

  # Uninstalling from the worst state: all off, and InkDock too.
  install -D /usr/local/bin/inkdock "$HOME/.local/bin/inkdock"
  "$HOME/.local/bin/inkdock" shortcuts add
  inkdock camera off
  inkdock off
  inkdock screen off
  check "all off before uninstalling" "no 4 0 0 0 0 0 0 0" "$(running) $(cat "$light/bl_power") $(video)"
  uninstall >/tmp/out 2>&1
  check "pens that were reset stay" "['BOE', '0x0a8d', '0x00000000', 'DP-1'] ['SDC', '0x4190', '0x00000000', 'eDP-1']" \
    "$(gsettings get "$pen" output) $(gsettings get "$pen2" output)"
  check "uninstall turns the cameras and screen on" "0 1 1 1 1 1 1 1" "$(cat "$light/bl_power") $(video)"
  cameras unplug 3-8
  cameras plug 3-8
  replug
  check "cameras plugged in after uninstalling work, even with the rule left" "1 1 1 1 1 1 1" "$(video)"
  check "with the full layout" "$all" "$(places)"
  check "and has no trouble" "" "$(grep -iE 'could not|error|if a camera' /tmp/out)"
}

# Whenever InkDock can't be sure what the power switch does, it leaves it alone.
# Everything else must go on working.
left_alone() {
  mkdir -p "$HOME/.local/bin"
  cp /usr/local/bin/inkdock "$HOME/.local/bin/"
  touch /tmp/run-service /tmp/firmware
  rmdir /tmp/run/inkdock
  source_on one
  cameras plug 3-8
  local model="only on the ASUS UX8402VV" linux="Update to 7.3.4 or newer" doubt="can't tell how this computer"
  local refused="usually because Secure Boot is on" old="Run the two commands from install.sh again"
  # what, reason, bl_power, connected, firmware, whether brightness works
  leaves "lit, an older kernel that says 1" "$linux" 1 yes 0x10001 no
  leaves "dark, an older kernel that says 0" "$linux" 0 no 0x10000 no
  leaves "dark, an older kernel" "$linux" 4 no 0x10000 no
  leaves "lit, but the firmware says dark" "$doubt" 0 yes 0x10000 yes
  leaves "dark, but the firmware says lit" "$doubt" 4 no 0x10001 no
  leaves "lit, a strange value" "$doubt" 1 yes 0x10001 no
  leaves "lit, the firmware talks nonsense" "$doubt" 0 yes what yes
  leaves "lit, the firmware refuses" "$refused" 0 yes refuses yes
  leaves "dark, the firmware refuses" "$refused" 4 no refuses no
  leaves "lit, another laptop" "$model" 0 yes 0x10001 no
  leaves "dark, another laptop" "$model" 4 no 0x10000 no
  leaves "lit, an older helper" "$old" 0 yes 0x10001 yes

  # Another panel in a laptop like this one, with the same main board.
  gsettings set "$pen" output "['BOE', '0x0a8d']"
  leaves "lit, an unknown panel" "$doubt" 0 no 0x10001 no
  check "an unknown panel leaves the pens alone" "['BOE', '0x0a8d']" "$(gsettings get "$pen" output)"
  # A dark panel can't say what it is. Off lights it, and must not stop there.
  setup "dark, an unknown panel" 4 no 0x10000
  mv /tmp/firmware /tmp/firmware-away
  cp /tmp/edid /tmp/edid-known
  cp /tmp/edid-unknown /tmp/edid
  inkdock on
  inkdock off >/tmp/out 2>&1
  check "an unknown panel that was dark: turns off" "0 no 0" "$? $(running) $(cat "$light/bl_power")"
  mv /tmp/firmware-away /tmp/firmware
  mv /tmp/edid-known /tmp/edid

  # Uninstalling must not switch it either.
  setup "dark, the firmware refuses" 4 no refuses
  rm -f /tmp/home/.local/state/inkdock/pens.ini /tmp/run/inkdock-login-done
  gsettings reset "$pen2" output
  inkdock on
  until_ok test -s /tmp/run/inkdock-login-done
  check "login sets a pen that was not set" "['SDC', '0x4190', '0x00000000', 'eDP-1']" "$(gsettings get "$pen2" output)"
  : >/tmp/pkexec.log
  uninstall >/tmp/out 2>&1
  check "uninstalling leaves it alone too" "4 0" "$(cat "$light/bl_power") $(grep -cE 'screen-(on|off)' /tmp/pkexec.log)"
  check "and the pen is as it was" "['', '', '']" "$(gsettings get "$pen2" output)"
  check "and finishes" 1 "$(grep -c 'InkDock is removed' /tmp/out)"
}
# What the README says about leaving out the root commands.
without_root() {
  local reason="InkDock's screen helper is not installed"
  mkdir -p "$HOME/.local/bin"
  cp /usr/local/bin/inkdock "$HOME/.local/bin/"
  touch /tmp/run-service /tmp/firmware
  rmdir /tmp/run/inkdock
  source_on one
  cameras plug 3-8
  setup "lit" 0 yes 0x10001
  rm "$policy"
  inkdock on
  until_ok test -s /tmp/run/inkdock-login-done
  check "the helper is not there" no "$([ -e /usr/local/libexec/inkdock/helper ] && echo yes || echo no)"
  # Exactly this lets the slider on the toolbar move, see _light in extension.js.
  check "the lower screen counts as on" on "$(value ScreenPower)"
  inkdock brightness 40
  check "its brightness can be changed" "0 110" "$? $(cat "$light/brightness")"
  gdbus call --session --dest org.inkdock.Service --object-path /org/inkdock/Service \
    --method org.inkdock.Service.SetBrightness 80 >/dev/null 2>&1
  check "with the slider too" "0 207" "$? $(cat "$light/brightness")"
  inkdock brightness up
  check "and with the keys" 90 "$(value ScreenBrightness)"
  check "the service says why it can't be switched" 1 "$(value ScreenReason | grep -c "$reason")"
  check "so does the command" "1 1" "$(inkdock screen off >/tmp/out 2>&1; echo "$? $(grep -c "$reason" /tmp/out)")"
  check "and it stays on" 0 "$(cat "$light/bl_power")"
  check "the camera can't be switched" "1 InkDock's camera switch is not installed" "$(out=$(inkdock camera off 2>&1); echo "$? $out")"
  check "the button says so" unavailable "$(value Camera)"
  check "and it stays on" 1 "$(allowed 3-8:1.0)"
  inkdock mic off
  check "the microphone can" off "$(value Microphone)"
  check "no password is asked for" no "$([ -s /tmp/pkexec.log ] && echo yes || echo no)"
}
setup() { # setup <what> <bl_power> <connected> <firmware>
  local release=7.3.11 board=UX8402VV
  [[ $1 = *"older kernel"* ]] && release=7.3.3
  [[ $1 = *"another laptop"* ]] && board=UX582ZW
  echo "$release" >/proc/sys/kernel/osrelease
  echo "$board" >/sys/class/dmi/id/board_name
  cp /tmp/org.inkdock.policy "$policy"
  # As installed by an InkDock that knew no check.
  [[ $1 = *"older helper"* ]] && sed -i '/id="org.inkdock.screen-check"/,/<\/action>/d' "$policy"
  echo "$2" >"$light/bl_power"
  if [ "$3" = yes ]; then cp /tmp/edid /sys/class/drm/card1-DP-1/edid; else : >/sys/class/drm/card1-DP-1/edid; fi
  [[ $1 = "lit, an unknown panel" ]] && cp /tmp/edid-unknown /sys/class/drm/card1-DP-1/edid
  rm -rf "$firmware/dev_id"
  if [ "$4" = refuses ]; then mkdir "$firmware/dev_id"; else echo 0 >"$firmware/dev_id"; fi
  echo "DSTS(0x50031) = $4" >"$firmware/dsts"
}
leaves() { # leaves <what> <reason> <bl_power> <connected> <firmware> <brightness works>
  local what=$1 reason=$2 said
  setup "$1" "$3" "$4" "$5"
  : >/tmp/pkexec.log
  rm -f /tmp/run/inkdock-login-done /tmp/notice /tmp/lights
  echo 203 | tee "$light/brightness" >"$light/actual_brightness"
  inkdock on
  until_ok test -s /tmp/run/inkdock-login-done
  check "$what: says why" 1 "$(value ScreenReason | grep -c "$reason")"
  said=$(inkdock screen toggle 2>&1; inkdock screen on 2>&1; inkdock screen off 2>&1)
  # One of the two commands has nothing to do if it is certain how the screen is.
  local wanted=3
  [[ $what != *"older kernel"* && "$3 $4" =~ ^(0 yes|4 no)$ ]] && wanted=2
  check "$what: every command says why" "$wanted" "$(grep -c "$reason" <<<"$said")"
  check "$what: Super+F8 shows it" 1 "$(grep -c "$reason" /tmp/notice)"
  inkdock brightness 40 2>/dev/null
  check "$what: brightness" "$6" "$([ "$(cat "$light/brightness")" = 110 ] && echo yes || echo no)"
  [[ $what != *"another laptop"* ]] || never_dims "$what" "$reason"
  inkdock camera off
  inkdock mic off
  check "$what: camera and microphone off" "off off" "$(value Camera) $(value Microphone)"
  inkdock camera on
  inkdock mic on
  check "$what: and on" "on on" "$(value Camera) $(value Microphone)"
  inkdock off >/tmp/out 2>&1
  check "$what: turns off" "0 no" "$? $(running)"
  if [ "$4" = no ] && [[ $what != *"another laptop"* ]]; then
    check "$what: with the way back" 1 "$(grep -c 'Restart the computer' /tmp/out)"
  fi
  check "$what: nothing was switched" "$3 0" "$(cat "$light/bl_power") $(grep -cE 'screen-(on|off)' /tmp/pkexec.log)"
  if [[ $what = *"another laptop"* || $what = *"older"* || $what = *"unknown panel"* ]]; then
    check "$what: the helper was not even asked" 0 "$(grep -c screen /tmp/pkexec.log)"
  fi
}
# On another laptop nothing writes the lower screen's brightness: not the keys,
# the slider, the start at login or a restart. Reading it still works.
never_dims() { # never_dims <what> <reason>
  local said
  : >/tmp/notice
  rm -f /tmp/run/inkdock-told
  said=$(for _ in 1 2 3; do inkdock brightness up; inkdock brightness down; done 2>&1)
  check "$1: the brightness commands say why" 6 "$(grep -c "$2" <<<"$said")"
  check "$1: the keys show it, once while held down" 1 "$(grep -c "$2" /tmp/notice)"
  said=$(gdbus call --session --dest org.inkdock.Service --object-path /org/inkdock/Service \
    --method org.inkdock.Service.SetBrightness 40 2>&1)
  check "$1: the slider is refused with the reason" 1 "$(grep -c "$2" <<<"$said")"
  inkdock off >/dev/null 2>&1
  inkdock on
  until_ok is Camera on
  check "$1: no brightness was ever asked for" "203 0" "$(cat "$light/brightness") $(cat /tmp/lights 2>/dev/null | wc -l)"
  check "$1: it can still be read" 79 "$(value ScreenBrightness)"
}
# As a user, because the sandbox runs as root and the script refuses that.
uninstall() {
  mkdir -p /tmp/bin
  printf '#!/bin/bash\n[ "$*" = -u ] && echo 1000\n' >/tmp/bin/id
  chmod +x /tmp/bin/id
  PATH=/tmp/bin:$PATH bash /tmp/uninstall.sh
}
running() { pgrep -f "inkdock service" >/dev/null && echo yes || echo no; }

case $1 in
cameras) cameras_part ;;
layout) layout_part ;;
*) "$1" ;;
esac

if [ "$failures" = 1 ]; then
  cat /tmp/mutter.log /tmp/service.log /tmp/pulse.log | tail -30
fi
exit "$failures"
