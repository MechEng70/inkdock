#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# scripts/build.sh with little memory and with enough. Nothing is built: a
# stand-in for cargo only says how it was started.
set -u
cd "$(dirname "$0")/.." || exit 1
d=$(mktemp -d)
trap 'rm -rf "$d"' EXIT
# shellcheck disable=SC2016 # For the stand-in.
printf '#!/bin/bash\necho "${CARGO_BUILD_JOBS:-all} $*"\n' >"$d/cargo"
printf '#!/bin/bash\ncat "%s/cores"\n' "$d" >"$d/nproc"
chmod +x "$d/cargo" "$d/nproc"
failed=0
check() { # check <what> <wanted> <cores> <GB that are available> [<jobs that are set>]
  local got
  echo "$3" >"$d/cores"
  echo "MemAvailable: $(($4 * 1000000)) kB" >"$d/meminfo"
  got=$(env -u CARGO_BUILD_JOBS ${5:+CARGO_BUILD_JOBS=$5} INKDOCK_MEMINFO="$d/meminfo" PATH="$d:$PATH" scripts/build.sh)
  if [ "$got" = "$2 build --release --locked" ]; then
    echo "ok    $1"
  else
    echo "FAIL  $1: wanted $2, got $got"
    failed=1
  fi
}
check "with enough memory, as many jobs as cargo likes" all 20 16
check "with little memory, 4" 4 20 5
check "no more than there are cores" all 2 5
check "a number that is set stays" 9 20 5 9
exit "$failed"
