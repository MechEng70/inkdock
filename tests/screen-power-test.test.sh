#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Tests scripts/screen-power-test.sh against a fake /sys in a sandbox.
# The real /sys is not visible, so the real screen cannot change.
set -u
if [ "${INKDOCK_SANDBOX:-}" != 1 ]; then
  command -v bwrap >/dev/null || {
    echo "FAIL  bwrap is missing, refusing to run without a sandbox"
    exit 1
  }
  here=$(cd "$(dirname "$0")/.." && pwd)
  fakes=$(mktemp -d)
  trap 'rm -rf "$fakes"' EXIT
  cat >"$fakes/systemd-run" <<'X'
#!/bin/bash
[ -e /tmp/no-timer ] && exit 1
setsid bash -c 'sleep 10; bash /run/inkdock-screen-test/restore' >/dev/null 2>&1 &
X
  printf '#!/bin/bash\nexit 0\n' >"$fakes/systemctl"
  chmod +x "$fakes"/*
  run() {
    bwrap --ro-bind / / --dev /dev --proc /proc --tmpfs /sys --tmpfs /run \
      --tmpfs /tmp --tmpfs /home --uid 0 --gid 0 \
      --ro-bind "$fakes/systemd-run" /usr/bin/systemd-run \
      --ro-bind "$fakes/systemctl" /usr/bin/systemctl \
      --ro-bind "$here/scripts/screen-power-test.sh" /tmp/script.sh \
      --ro-bind "$here/tests/screen-power-test.test.sh" /tmp/test.sh \
      --unshare-all --die-with-parent --clearenv --setenv PATH /usr/bin \
      --setenv INKDOCK_SANDBOX 1 bash /tmp/test.sh "$1"
  }
  pids=()
  for c in normal reversed killed refused no-timer other-model longer-name shorter-name no-name empty-name; do
    run "$c" &
    pids+=($!)
  done
  failed=0
  for p in "${pids[@]}"; do wait "$p" || failed=1; done
  exit "$failed"
fi

case=$1
s=/sys/class/backlight/asus_screenpad
d=/sys/kernel/debug/asus-nb-wmi
mkdir -p "$s" "$d"
echo 203 | tee "$s/brightness" >"$s/actual_brightness"
echo 0 >"$s/bl_power"
echo 'DSTS(0x50031) = 0x10001' >"$d/dsts"
mkdir -p /sys/class/dmi/id
board=/sys/class/dmi/id/board_name
echo UX8402VV >"$board"
is_known=yes
case $case in
  other-model) echo UX582ZW >"$board" ;;
  longer-name) echo UX8402VVA >"$board" ;;
  shorter-name) echo UX8402V >"$board" ;;
  no-name) rm "$board" ;;
  empty-name) : >"$board" ;;
  *) false ;;
esac && is_known=no
if [ "$is_known" = no ]; then
  # Any write shows, also one that changes nothing.
  touch -d @1 "$s"/* "$d"/*
  before=$(stat -c '%n %Y %s' "$s"/* "$d"/*)
  # Whatever is given to it: there is no way around.
  for given in "" --force --untested-hardware UX8402VV; do
    printf 'yes\ny\ny\n' | INKDOCK_TEST_COMPUTER=UX8402VV TESTED_MODEL=UX8402VV \
      model=UX8402VV board=UX8402VV bash /tmp/script.sh $given >/tmp/out 2>&1
    result=$?
    if [ "$result" != 1 ] || ! grep -q '^Stopped, nothing was changed: .*UX8402VV' /tmp/out ||
      [ -e /run/inkdock-screen-test ] || [ "$before" != "$(stat -c '%n %Y %s' "$s"/* "$d"/*)" ]; then
      echo "FAIL  $case: did not stop first (given: ${given:-nothing}, result $result)"
      cat /tmp/out
      exit 1
    fi
  done
  echo "ok    $case: stops before any change"
  exit 0
fi
on_at=0
[ "$case" = reversed ] && on_at=4
[ "$case" = reversed ] && echo 4 >"$s/bl_power"
[ "$case" = no-timer ] && touch /tmp/no-timer
# A driver that turns the panel on only at one bl_power value.
(
  while sleep 0.05; do
    state=0x10000
    [ "$(cat "$s/bl_power")" = "$on_at" ] && state=0x10001
    echo "DSTS(0x50031) = $state" >/tmp/dsts && mv /tmp/dsts "$d/dsts"
    [ "$state" = 0x10000 ] && touch /tmp/was-dark
  done
) &
# The test script writes 4 for off. A reversed driver reads that as on, so
# there the panel must be made dark by hand before the restore runs.
[ "$case" = reversed ] && (sleep 7 && echo 0 >"$s/bl_power") &

word=yes
[ "$case" = refused ] && word=no
if [ "$case" = killed ]; then
  printf 'yes\ny\ny\n' | bash /tmp/script.sh >/tmp/out 2>&1 &
  pid=$!
  sleep 3
  pkill -KILL -f /tmp/script.sh
  wait "$pid" 2>/dev/null
  # The timer runs from when the script set it, which is later on a busy
  # computer. The checks below fail if it never restores.
  for _ in {1..80}; do
    grep -q '^restore: .* on$' /run/inkdock-screen-test/log 2>/dev/null && break
    sleep 0.25
  done
else
  printf '%s\ny\ny\n' "$word" | bash /tmp/script.sh >/tmp/out 2>&1
fi
sleep 0.3

fail() {
  echo "FAIL  $case: $1"
  cat /tmp/out /run/inkdock-screen-test/log 2>/dev/null
  exit 1
}
grep -q 0x10001 "$d/dsts" || fail "the screen is still dark"
case $case in
  refused | no-timer) [ ! -e /tmp/was-dark ] || fail "the screen was turned off" ;;
  *)
    [ -e /tmp/was-dark ] || fail "the screen never went off"
    grep -q '^restore: .* on$' /run/inkdock-screen-test/log || fail "the timer did not restore it"
    ;;
esac
# Nobody should find the panel still chosen in the firmware's debug files.
[ "$(cat "$d/dev_id")" = 0 ] || fail "the panel is still chosen in dev_id"
echo "ok    $case"
