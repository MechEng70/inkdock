#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Taps InkDock's number pad to type into LibreOffice Calc through XWayland,
# browser forms and a terminal, with Num Lock off and on. By hand, not part of
# the checks: it needs those programs and takes about a minute.
# Usage: tests/manual/type-numbers.sh [calc|chrome|chrome-x11|firefox|terminal ...]
set -u
cd "$(dirname "$0")/../.." || exit 1
[ $# -gt 0 ] || set -- calc chrome chrome-x11 firefox terminal
exec tests/manual/session.sh type-numbers.py - "$@"
