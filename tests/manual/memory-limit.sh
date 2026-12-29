#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Proves that scripts/limited.sh stops a program that uses too much memory: a
# small python3 is stopped at 64 MB. Linux reports it as a real out-of-memory
# event, also on the desktop. So this is not part of the checks. Run it only
# after a change to scripts/limited.sh, and tell the user before you do.
set -u
cd "$(dirname "$0")/../.." || exit 1
if [ "${1:-}" != --the-user-knows ]; then
  echo "This causes a real out-of-memory message on the desktop."
  echo "Tell the user first, then run: $0 --the-user-knows"
  exit 2
fi
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
out=$(INKDOCK_LIMITED_TEST=inkdock-check-test-$$ INKDOCK_LIMITED_MAX=64M XDG_CACHE_HOME=$dir \
  scripts/limited.sh python3 -I -c 'x = b"x" * (300 << 20); print("survived")')
got="$? $out"
wanted="1 Stopped: the checks used more than 64M of memory. Nothing else was affected."
if [ "$got" = "$wanted" ]; then
  echo "ok    a runaway is stopped"
else
  echo "FAIL  a runaway is stopped: wanted $wanted, got $got"
  exit 1
fi
