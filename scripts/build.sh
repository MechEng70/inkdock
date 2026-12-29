#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Builds the programs that install.sh installs. The compiler writes the path of
# every source file into them, and that has the name of whoever builds them in
# it, so the home folder is left out.
set -eu
cd "$(dirname "$0")/.."
scripts/version.sh >/dev/null
# Shown in About and by `inkdock --version`. A plus means: with later changes.
if INKDOCK_COMMIT=$(git rev-parse --short HEAD 2>/dev/null); then
  git diff --quiet HEAD || INKDOCK_COMMIT+=+
  export INKDOCK_COMMIT
fi
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME/="
exec cargo build --release --locked
