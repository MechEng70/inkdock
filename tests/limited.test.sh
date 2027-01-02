#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Tests scripts/limited.sh with small limits and a scope of its own. Nothing here
# runs out of memory: that part is in tests/manual/memory-limit.sh.
set -u
cd "$(dirname "$0")/.." || exit 1
dir=$(mktemp -d)
export INKDOCK_LIMITED_TEST=inkdock-check-test-$$ XDG_CACHE_HOME=$dir
trap 'systemctl --user kill --signal=KILL "$INKDOCK_LIMITED_TEST.scope" 2>/dev/null; rm -rf "$dir"' EXIT
files=$dir/$INKDOCK_LIMITED_TEST

failures=0
check() { # check <what> <wanted> <got>
  if [ "$2" = "$3" ]; then
    echo "ok    $1"
  else
    echo "FAIL  $1: wanted $2, got $3"
    failures=1
  fi
}
run() { scripts/limited.sh "$@"; }
until_ok() {
  for _ in $(seq 100); do
    "$@" 2>/dev/null && return 0
    sleep 0.05
  done
  return 1
}
# shellcheck disable=SC2329 # until_ok runs it by its name.
is_gone() { ! kill -0 "$1" 2>/dev/null; }
left() { [ -e "$files" ] && echo files || echo nothing; }
# A run that leaves a program behind, away from its parent as ibus does.
cat >"$dir/leaves.sh" <<'L'
setsid sleep 300 &
echo $! >"$1"
touch "$TMPDIR/file"
[ "$2" = stay ] && sleep 300
exit 3
L

printf 'MemTotal: 32000000 kB\nMemAvailable: 9700000 kB\n' >"$dir/meminfo"
out=$(INKDOCK_LIMITED_NEEDED=10 INKDOCK_LIMITED_MEMINFO=$dir/meminfo run touch "$dir/ran")
check "refuses with little memory" "1 no" "$? $([ -e "$dir/ran" ] && echo yes || echo no)"
check "and says why" "Not started: the checks need 10 GB of available memory, and only 9 GB is available." "$(head -1 <<<"$out")"

check "the limits are set" "67108864 0 4 1" "$(INKDOCK_LIMITED_MAX=64M run bash -c '
  cd "/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)" &&
  echo "$(cat memory.max) $(cat memory.swap.max) $CARGO_BUILD_JOBS $(cat memory.oom.group)"')"

# Three quarters of all processors, whatever this computer has.
quota=$(($(nproc --all) * 75000))
# shellcheck disable=SC2016 # For the shell inside.
check "a quarter of the processor stays free" "$quota 100000" "$(run bash -c '
  cat "/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)/cpu.max"')"
# shellcheck disable=SC2016
check "everything else comes first, for the processor and the disk" "1 19 idle" "$(run bash -c '
  cd "/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)/.." &&
  echo "$(cat cpu.idle) $(nice) $(ionice | cut -d: -f1)"')"

run bash "$dir/leaves.sh" "$dir/pid" go
check "keeps the result" 3 $?
until_ok is_gone "$(cat "$dir/pid")"
check "stops what is left behind" "0 nothing" "$? $(left)"

rm "$dir/pid"
scripts/limited.sh bash "$dir/leaves.sh" "$dir/pid" stay &
first=$!
until_ok test -s "$dir/pid"
check "a second one is refused" "1 InkDock's checks are already running. Wait until they are done." "$(out=$(run true); echo "$? $out")"
kill -TERM "$first"
wait "$first"
check "can be interrupted" 143 $?
until_ok is_gone "$(cat "$dir/pid")"
check "and cleans up" "0 nothing" "$? $(left)"

rm "$dir/pid"
scripts/limited.sh bash "$dir/leaves.sh" "$dir/pid" stay &
first=$!
until_ok test -s "$dir/pid"
kill -KILL "$first"
wait "$first" 2>/dev/null
check "killed outright it cannot clean up" files "$(left)"
run true
check "the next one does" 0 $?
until_ok is_gone "$(cat "$dir/pid")"
check "completely" "0 nothing" "$? $(left)"

# The larger tests take several turns, each through limited.sh.
. tests/desktop/sandbox.sh
cat >"$dir/part.sh" <<'P'
#!/bin/bash
echo "$*" >>"$OUT"
[ "$(wc -l <"$OUT")" != "${BUSY:-0}" ] || { echo "InkDock's checks are already running. Wait until they are done."; exit 1; }
[ "$1" != bad ]
P
chmod +x "$dir/part.sh"
export OUT=$dir/turns INKDOCK_TURN_WAIT=0
turns() { # turns <the time that another check runs> <parts of a turn> ...
  rm -f "$OUT"
  BUSY=$1 take_turns "$dir/part.sh" "${@:2}" >/dev/null
  echo "$? $(paste -sd , "$OUT")"
}
check "every turn is taken, with its parts" "0 a b,c" "$(turns 0 "a b" c)"
check "one that failed is not forgotten" "1 a,bad,c" "$(turns 0 a bad c)"
check "a later one waits for another check" "0 a,b,b" "$(turns 2 a b)"
check "the first one is refused" "1 a" "$(turns 1 a b)"
exit "$failures"
