#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Every part must have the same version, and no part the name of whoever builds
# it. The author is shown as MechEng70.
cd "$(dirname "$0")/.." || exit 1
programs=${INKDOCK_PROGRAMS:-target/debug}
failures=0
check() { # check <what> <wanted> <got>
  if [ "$2" = "$3" ]; then
    echo "ok    $1"
  else
    echo "FAIL  $1: wanted $2, got $3"
    failures=1
  fi
}
before=$(md5sum extension/inkdock@inkdock.org/metadata.json)
copy=$(mktemp -d)
trap 'rm -rf "$copy"' EXIT
mkdir -p "$copy/scripts" "$copy/extension/inkdock@inkdock.org"
cp Cargo.toml "$copy/"
cp scripts/version.sh "$copy/scripts/"
cp extension/inkdock@inkdock.org/metadata.json "$copy/extension/inkdock@inkdock.org/"
version=$("$copy/scripts/version.sh")
check "the extension has the version of Cargo.toml (else run scripts/version.sh)" \
  "$(md5sum <"$copy/extension/inkdock@inkdock.org/metadata.json")" \
  "$(md5sum <extension/inkdock@inkdock.org/metadata.json)"
check "nothing was changed here" "$before" "$(md5sum extension/inkdock@inkdock.org/metadata.json)"
check "GNOME accepts the version name" 1 \
  "$(grep -cE '"version-name": "[a-zA-Z0-9 .]{1,16}"' extension/inkdock@inkdock.org/metadata.json)"
check "every crate has it: service, helper, signing app" "$version" \
  "$(cargo metadata --no-deps --offline --format-version 1 |
    python3 -I -c 'import json, sys; print(*{p["version"] for p in json.load(sys.stdin)["packages"]})')"
for p in inkdock inkdock-sign; do
  check "$p --version" "$p $version" "$("$programs/$p" --version | sed 's/ (.*//')"
done
check "the changelog starts with it" "$version" "$(sed -n 's/^## \([^ ]*\).*/\1/p' CHANGELOG.md | head -1)"

check "the author's name in About and README" 2 \
  "$(cat extension/inkdock@inkdock.org/prefs.js README.md | grep -v '^//' | grep -c 'Copyright (C) 2026 MechEng70')"
last=$(git config user.name | awk '{ print $NF }')
# The public name may be everywhere.
[ "$last" != MechEng70 ] || last=
for name in "$last" "$HOME/"; do
  [ "${#name}" -gt 3 ] || continue
  check "no name of the person who builds it" "" "$(git grep -ilF -e "$name")"
done
exit "$failures"
