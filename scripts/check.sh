#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Runs the whole quality gate with a memory limit, see limited.sh. Small checks
# run side by side, the private GNOME sessions one at a time. The tests of the
# toolbar, of the app's windows and of Markup come last and take turns of their
# own, because all of it does not fit into the time limited.sh allows for a run.
# Usage: scripts/check.sh            everything
#        scripts/check.sh --offline  skip the checks that need the network
set -u
cd "$(dirname "$0")/.." || exit 1

# What failed, wherever it is in a long log, and then the end of it.
show() {
  {
    grep -E 'FAIL|: (status|failed)|panicked' "$1" | head -20
    echo "..."
    tail -60 "$1"
  } | sed 's/^/      /'
}

if [ "${INKDOCK_LIMITED:-}" != 1 ]; then
  scripts/limited.sh "$PWD/scripts/check.sh" "$@" || {
    echo "Stopped here. The tests on private desktops did not run."
    exit 1
  }
  log=$(mktemp)
  trap 'rm -f "$log"' EXIT
  failed=0
  # Each of them builds its own.
  unset INKDOCK_PROGRAMS
  for t in toolbar.sh ui.sh draw.sh; do
    # Another check may have taken its turn in between.
    while
      "tests/$t" >"$log" 2>&1
      status=$?
      grep -q "^InkDock's checks are already running" "$log"
    do
      sleep 5
    done
    if [ "$status" = 0 ]; then
      echo "ok    $t"
    else
      echo "FAIL  $t"
      show "$log"
      failed=1
    fi
  done
  exit "$failed"
fi

offline=0
[ "${1:-}" = "--offline" ] && offline=1
logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT
names=()
# What the programs really hold: their own memory, shared memory and swap. The
# kernel's own peak also counts files it keeps in memory only while there is room.
group=/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)
watch_memory() {
  local most=0 now
  while sleep 0.5; do
    now=$(($(awk '$1 == "anon" || $1 == "shmem" { n += $2 } END { print n }' "$group/memory.stat") + $(<"$group/memory.swap.current")))
    [ "$now" -gt "$most" ] && most=$now && echo "$most" >"$logs/most"
  done
}
pids=()

start() {
  local name=$1
  shift
  "$@" >"$logs/$name" 2>&1 &
  names+=("$name")
  pids+=($!)
}

# Only reads the limits. That they really stop a runaway program is tested by
# hand with tests/manual/memory-limit.sh, because Linux reports that as a real
# out-of-memory event.
# shellcheck disable=SC2329 # start runs it by its name.
limits_are_set() {
  local wanted="8589934592 1073741824 1 4 4 $(($(nproc --all) * 75000))" got
  got="$(cat "$group"/memory.{max,swap.max,oom.group} | xargs) ${CARGO_BUILD_JOBS:-} ${RUST_TEST_THREADS:-} $(cut -d" " -f1 "$group/cpu.max")"
  [ "$got" = "$wanted" ] || {
    echo "memory, swap, kill together, build jobs, test threads, processor: wanted $wanted, got $got"
    return 1
  }
}

# shellcheck disable=SC2329 # start runs it by its name.
rust_checks() {
  cargo clippy --workspace --all-targets --locked -- -D warnings &&
    cargo test --workspace --locked --quiet
}

watch_memory &
watcher=$!
# cargo replaces its programs in target/ whenever it builds them for another
# purpose, so they can be missing for a moment. The script tests use copies.
export INKDOCK_PROGRAMS=$logs/programs
mkdir "$INKDOCK_PROGRAMS"
if ! cargo build --workspace --locked >"$logs/build" 2>&1 ||
  ! cp target/debug/{inkdock,inkdock-sign,inkdock-helper} "$INKDOCK_PROGRAMS/"; then
  cat "$logs/build"
  echo "FAIL  build"
  kill "$watcher"
  exit 1
fi
start limits limits_are_set
start prettier npx --no-install prettier --check .
start eslint npx --no-install eslint --max-warnings 0 --no-error-on-unmatched-pattern .
start fmt cargo fmt --all --check
start rust rust_checks
# A tool for finding mistakes in shell scripts. Not everybody has it.
if command -v shellcheck >/dev/null; then
  start shellcheck xargs -a <(git grep -lE '^#!/bin/bash$') shellcheck
fi
for t in tests/*.sh; do
  case $t in
  */toolbar.sh | */ui.sh | */draw.sh) ;; # Later, each in its own turn.
  *) start "$(basename "$t")" bash "$t" ;;
  esac
done
# The Snyk organization to use, if it is not your usual one.
snyk_org=()
[ -z "${INKDOCK_SNYK_ORG:-}" ] || snyk_org=(--org="$INKDOCK_SNYK_ORG")
if [ "$offline" = 0 ]; then
  start audit cargo audit --deny warnings
  start semgrep semgrep scan --error --quiet --metrics=off \
    --config p/rust --config p/javascript --config p/security-audit --config p/secrets \
    --exclude target --exclude node_modules --exclude .claude .
  start snyk-deps snyk test --all-projects --exclude=target --severity-threshold=high "${snyk_org[@]}"
  start snyk-code snyk code test --severity-threshold=high "${snyk_org[@]}"
fi


failed=0
for i in "${!pids[@]}"; do
  if wait "${pids[$i]}"; then
    echo "ok    ${names[$i]}"
  else
    echo "FAIL  ${names[$i]}"
    show "$logs/${names[$i]}"
    failed=1
  fi
done
command -v shellcheck >/dev/null || echo "note  shellcheck is not installed, so the scripts were not checked with it"
[ "$offline" = 1 ] && echo "note  audit, semgrep and snyk were skipped"
kill "$watcher"
awk -v held="$(cat "$logs/most")" -v all="$(<"$group/memory.peak")" 'BEGIN {
  printf "note  most memory held by programs: %.1f GB, with cached files: %.1f GB\n", held / 1e9, all / 1e9 }'
exit "$failed"
