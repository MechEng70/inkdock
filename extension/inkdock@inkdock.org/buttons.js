// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Everything the toolbar can show, in order. To add a button: a line here, and
// its actor in toolbar.js under the same id. Settings lists it by itself.
//
// Buttons of a group share rows of two. A group of its own keeps Screen away
// from the others. Used by the toolbar and by the settings window, so this file
// must not import anything from GNOME.

export const BUTTONS = [
  { id: "sign", title: "Sign", group: "tools" },
  { id: "sketch", title: "Sketch", group: "tools" },
  { id: "number-pad", title: "Number pad", group: "tools" },
  { id: "camera", title: "Camera", group: "devices" },
  { id: "mic", title: "Mic", group: "devices" },
  { id: "brightness", title: "Brightness", group: "brightness" },
  { id: "screen", title: "Screen", group: "bottom" },
];

export const IDS = BUTTONS.map((b) => b.id);

// The rows of the toolbar without the hidden buttons, from the top. The names
// in `hidden` that do not exist (yet) do no harm.
export function rows(hidden) {
  const found = [];
  for (const group of new Set(BUTTONS.map((b) => b.group))) {
    const ids = BUTTONS.filter(
      (b) => b.group === group && !hidden.includes(b.id),
    ).map((b) => b.id);
    for (let i = 0; i < ids.length; i += 2)
      found.push({ group, ids: ids.slice(i, i + 2) });
  }
  return found;
}
