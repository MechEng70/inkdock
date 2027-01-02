// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The pressure of the pen. GNOME 51 has it, but describes it wrongly to
// extensions, see extension/InkDockPen-1.gir. The file with the same name here is
// made from that. Without it every line has one width.

import Clutter from "gi://Clutter";
import GIRepository from "gi://GIRepository?version=3.0";

const EVEN = 0.4;

// Gives a function that reads the pressure of an event, from 0 to 1. `folder`
// has the compiled description.
export async function openPressure(folder) {
  try {
    GIRepository.Repository.dup_default().prepend_search_path(folder);
    const { default: Pen } = await import("gi://InkDockPen?version=1");
    // Fails here, and not later, if this GNOME does not have the function.
    const read = Pen.get_axes;
    return (event) => {
      const value = read(event)?.[Clutter.InputAxis.PRESSURE] ?? EVEN;
      return Math.min(Math.max(value, 0), 1);
    };
  } catch (e) {
    console.warn(`InkDock: no pen pressure: ${e.message}`);
    return () => EVEN;
  }
}
