#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Every source file says whose it is and under which license. Only reads.
set -u
cd "$(dirname "$0")/.." || exit 1
holder='Copyright \(C\) 2026 MechEng70$'
license='SPDX-License-Identifier: GPL-3\.0-or-later$'

# All code. Settings and data files have no header.
sources() {
  git ls-files -co --exclude-standard | while IFS= read -r f; do
    [ -f "$f" ] || continue
    case $f in
    *.rs | *.js | *.py | *.sh | *.css) echo "$f" ;;
    *) if [ "$(head -c 2 "$f" | tr -d '\0')" = '#!' ]; then echo "$f"; fi ;;
    esac
  done
}
bare=$(sources | while IFS= read -r f; do
  top=$(head -n 4 "$f")
  grep -qE "$holder" <<<"$top" && grep -qE "$license" <<<"$top" || echo "$f"
done)
count=$(sources | wc -l)
if [ "$count" -lt 100 ]; then
  echo "FAIL  only $count source files found"
  exit 1
fi
if [ -n "$bare" ]; then
  echo "FAIL  no copyright and license line at the top of:"
  printf '%s\n' "$bare"
  exit 1
fi
echo "ok    all $count source files have both lines"
