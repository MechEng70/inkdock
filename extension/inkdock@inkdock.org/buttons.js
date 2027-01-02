// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Everything the toolbar can show, in order. To add a button: a line here, its
// actor in toolbar.js under the same id, and a line in the menu, indicator.js.
// Settings lists it by itself. A button that shows a state needs a title of one
// word, or the text gets too high. An id never changes, because the places and the
// hidden buttons are saved under it: "sign" is the one for PDFs.
//
// `isNew` ones came after the first version. They stay off until they are chosen
// in Settings, so that an update changes nobody's toolbar. Every later one has to
// be new.
//
// `hasState` ones turn something on or off. Those are never beside Screen by
// themselves, see layout.js.
//
// Until somebody moves a button, those of a group share rows of two, and the
// group "bottom" is at the bottom, away from the others. See layout.js. Used by
// the toolbar and by the settings window, so this file must not import anything
// from GNOME.

export const BUTTONS = [
  { id: "sign", title: "PDF", group: "tools" },
  { id: "sketch", title: "Sketch", group: "tools" },
  { id: "number-pad", title: "Number pad", group: "tools" },
  { id: "markup", title: "Markup", group: "tools", isNew: true },
  { id: "camera", title: "Camera", group: "devices", hasState: true },
  { id: "mic", title: "Mic", group: "devices", hasState: true },
  { id: "brightness", title: "Brightness", group: "brightness" },
  { id: "screen", title: "Screen", group: "bottom", hasState: true },
];

export const IDS = BUTTONS.map((b) => b.id);

// All that the toolbar leaves out: what is hidden, and what was not chosen yet.
const leftOut = (hidden, chosen) => [
  ...hidden,
  ...BUTTONS.filter((b) => b.isNew && !chosen.includes(b.id)).map((b) => b.id),
];

// What the toolbar shows, in the order above. The names in `hidden` that do not
// exist (yet) do no harm.
export const chosenIds = (hidden, chosen) =>
  IDS.filter((id) => !leftOut(hidden, chosen).includes(id));
