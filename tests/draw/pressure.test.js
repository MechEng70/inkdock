// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Without the description of GNOME's function, every line has one width. Run by
// tests/draw.sh with gjs.

import System from "system";
import { openPressure } from "../../extension/inkdock@inkdock.org/pressure.js";

const pressure = await openPressure("/nowhere");
const isEven = pressure(null) === 0.4;
console.log(`${isEven ? "ok   " : "FAIL "} without it, lines have one width`);
if (!isEven) System.exit(1);
