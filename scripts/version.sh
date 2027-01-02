#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The version is in Cargo.toml and nowhere else. This writes it to the one place
# cargo does not reach, the extension. GNOME allows no hyphen there, so
# 0.2.0-beta.1 becomes "0.2.0 beta 1". Run by build.sh.
#
# What is built after beta 1 is 0.2.0-beta.1.dev. Cargo counts that as newer than
# beta 1 and older than beta 2, which it would not do with a "2" in it. People see
# where it is going: "0.2.0 beta 2 dev". With "test" it would be too long for GNOME.
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
if [[ ! $version =~ ^([0-9]+\.[0-9]+\.[0-9]+)(-beta\.([0-9]+)(\.dev)?)?$ ]]; then
  echo "Not a version this project uses: $version" >&2
  exit 1
fi
shown=${BASH_REMATCH[1]}
beta=${BASH_REMATCH[3]}
if [ -n "${BASH_REMATCH[4]}" ]; then
  shown+=" beta $((beta + 1)) dev"
elif [ -n "$beta" ]; then
  shown+=" beta $beta"
fi
file=extension/inkdock@inkdock.org/metadata.json
grep -qxF "  \"version-name\": \"$shown\"," "$file" ||
  sed -i "s/^  \"version-name\": .*/  \"version-name\": \"$shown\",/" "$file"
echo "$version"
