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
# With 4 jobs a clean build held 2.1 GB at most, and 2.8 GB with files that Linux
# keeps in memory. With more jobs it was not measured, so it stays at 4 if less
# than 10 GB is free.
free=$(awk '/^MemAvailable:/ { print int($2 * 1024 / 1e9) }' "${INKDOCK_MEMINFO:-/proc/meminfo}")
if [ -z "${CARGO_BUILD_JOBS:-}" ] && [ "${free:-0}" -lt 10 ] && [ "$(nproc)" -gt 4 ]; then
  export CARGO_BUILD_JOBS=4
fi
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME/="
exec cargo build --release --locked
