// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Markup uses inner parts of GNOME Shell, and a mistake there can close the
// whole desktop. So it is only for versions it was tested with. No GNOME here,
// so it can be tested alone.

const TESTED = ["51"];

// Why Markup can't be used with this GNOME, or an empty text if it can.
export function whyNot(version) {
  const major = `${version}`.split(".")[0];
  return TESTED.includes(major)
    ? ""
    : `Markup is off. It was not tested with GNOME ${major} yet.`;
}
