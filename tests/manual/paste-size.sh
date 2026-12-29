#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Pastes a picture into LibreOffice Writer and Impress, Chrome and Firefox and
# prints how large each one shows it. By hand, not part of the checks: it needs
# those programs and takes about a minute.
# Usage: tests/manual/paste-size.sh <sketch.png> [writer|impress|chrome|firefox ...]
# In a private headless GNOME session without network and with an empty home.
set -u
picture=$(realpath "${1:?which picture?}")
shift
cd "$(dirname "$0")/../.." || exit 1
[ $# -gt 0 ] || set -- writer impress chrome firefox
exec tests/manual/session.sh paste-size.py "$picture" "$@"
