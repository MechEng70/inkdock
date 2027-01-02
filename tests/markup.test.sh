#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Tests the rules of Markup that need no GNOME.
cd "$(dirname "$0")/.." || exit 1
exec gjs -m tests/markup.test.js
