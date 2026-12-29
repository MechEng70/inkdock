#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The version is in Cargo.toml and nowhere else. This writes it to the one place
# cargo does not reach, the extension. GNOME allows no hyphen there, so
# 0.2.0-beta.1 becomes "0.2.0 beta 1". Run by build.sh.
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
shown=${version/-beta./ beta }
if [[ ! $shown =~ ^[0-9]+\.[0-9]+\.[0-9]+(\ beta\ [0-9]+)?$ ]]; then
  echo "Not a version this project uses: $version"
  exit 1
fi
file=extension/inkdock@inkdock.org/metadata.json
grep -qxF "  \"version-name\": \"$shown\"," "$file" ||
  sed -i "s/^  \"version-name\": .*/  \"version-name\": \"$shown\",/" "$file"
echo "$version"
