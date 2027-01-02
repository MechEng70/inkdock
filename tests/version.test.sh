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
shown=$(sed -n 's/^  "version-name": "\(.*\)",$/\1/p' extension/inkdock@inkdock.org/metadata.json)
names() { # names <version> prints what version.sh makes of it
  sed -i "s/^version = .*/version = \"$1\"/" "$copy/Cargo.toml"
  "$copy/scripts/version.sh" >/dev/null 2>&1 || { echo refused && return; }
  sed -n 's/^  "version-name": "\(.*\)",$/\1/p' "$copy/extension/inkdock@inkdock.org/metadata.json"
}
check "a beta" "0.2.0 beta 1" "$(names 0.2.0-beta.1)"
check "after it, on the way to the next" "0.2.0 beta 2 dev" "$(names 0.2.0-beta.1.dev)"
check "the finished version" "0.2.0" "$(names 0.2.0)"
check "one that cargo would count as newer than beta 2" refused "$(names 0.2.0-beta.2-dev)"
# Cargo's own order, with an empty crate. Nothing is built or fetched.
order() { # order <version> <than> says whether cargo takes it for at least <than>
  local dir=$copy/order
  mkdir -p "$dir/a/src" "$dir/b/src"
  touch "$dir/a/src/lib.rs" "$dir/b/src/lib.rs"
  printf '[package]\nname = "a"\nversion = "%s"\nedition = "2024"\n' "$1" >"$dir/a/Cargo.toml"
  printf '[package]\nname = "b"\nversion = "0.0.0"\nedition = "2024"\n[workspace]\n[dependencies]\na = { path = "../a", version = ">=%s" }\n' "$2" >"$dir/b/Cargo.toml"
  rm -f "$dir/b/Cargo.lock"
  if cargo metadata --offline --format-version 1 --manifest-path "$dir/b/Cargo.toml" >/dev/null 2>&1; then echo newer; else echo older; fi
}
check "for cargo, dev is newer than beta 1" newer "$(order 0.2.0-beta.1.dev 0.2.0-beta.1)"
check "and beta 1 is older than dev" older "$(order 0.2.0-beta.1 0.2.0-beta.1.dev)"
check "and beta 2 is newer than dev" newer "$(order 0.2.0-beta.2 0.2.0-beta.1.dev)"
check "and dev is older than beta 2" older "$(order 0.2.0-beta.1.dev 0.2.0-beta.2)"
check "every crate has it: service, helper, signing app" "$version" \
  "$(cargo metadata --no-deps --offline --format-version 1 |
    python3 -I -c 'import json, sys; print(*{p["version"] for p in json.load(sys.stdin)["packages"]})')"
for p in inkdock inkdock-sign; do
  check "$p --version, as in the menu" "$p $shown" "$("$programs/$p" --version | sed 's/ (.*//')"
  check "$p --version has the commit" 1 "$("$programs/$p" --version | grep -cE ' \([0-9a-f]{7,}\+?\)$| \(unknown\)$')"
done
# What is built between two betas is in the changelog under "Not released yet".
check "the newest version in the changelog" "${version%.dev}" "$(sed -n 's/^## \([0-9][^ ]*\).*/\1/p' CHANGELOG.md | head -1)"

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
