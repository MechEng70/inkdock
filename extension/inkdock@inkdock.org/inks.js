// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The colors and widths of Markup and what each program starts with. Used by
// the panel and by the settings window, so this file must not import anything
// from GNOME.

export const COLORS = [
  { id: "red", title: "Red", color: "#e01b24" },
  { id: "blue", title: "Blue", color: "#1c5fd6" },
  { id: "green", title: "Green", color: "#1f8f3f" },
  { id: "black", title: "Black", color: "#14141c" },
  { id: "white", title: "White", color: "#ffffff" },
  { id: "yellow", title: "Yellow", color: "#ffd400" },
];

// What "Add color" offers, a line for each row.
export const MORE = [
  [
    { title: "Orange", color: "#ff7800" },
    { title: "Pink", color: "#e83e8c" },
    { title: "Purple", color: "#8a3ffc" },
    { title: "Teal", color: "#009d9a" },
    { title: "Light blue", color: "#33b1ff" },
    { title: "Light green", color: "#8ac926" },
  ],
  [
    { title: "Pale orange", color: "#ffbe8f" },
    { title: "Pale pink", color: "#ffb3d1" },
    { title: "Pale purple", color: "#d4bbff" },
    { title: "Pale teal", color: "#9ef0f0" },
    { title: "Pale blue", color: "#bae0ff" },
    { title: "Pale green", color: "#d5f0a0" },
  ],
  [
    { title: "Dark orange", color: "#8f4300" },
    { title: "Dark pink", color: "#8c1c50" },
    { title: "Dark purple", color: "#4b1d99" },
    { title: "Dark teal", color: "#005d5d" },
    { title: "Dark blue", color: "#0b3d78" },
    { title: "Dark green", color: "#3f6212" },
  ],
  [
    { title: "Pale gray", color: "#d0d0d8" },
    { title: "Light gray", color: "#a0a0a8" },
    { title: "Gray", color: "#707078" },
    { title: "Dark gray", color: "#484850" },
    { title: "Brown", color: "#7a4a21" },
  ],
];

// In millimetres at no and at full pressure, as in the sketch pad.
export const WIDTHS = [
  { id: "thin", title: "Thin", least: 0.2, most: 0.8 },
  { id: "medium", title: "Medium", least: 0.4, most: 1.6 },
  { id: "thick", title: "Thick", least: 1.0, most: 4.0 },
];

// What can be chosen in Settings to start with. The names are those of the
// settings before "-color" and "-width". To add a program: a line here, and its two
// settings in the schema. The sketch pad has its own colors, in sketch_pad.rs.
export const PROGRAMS = [
  { id: "markup", title: "Markup", colors: COLORS },
  {
    id: "sketch",
    title: "Sketch",
    colors: ["black", "blue", "red", "green"].map((id) =>
      COLORS.find((c) => c.id === id),
    ),
  },
  // The pen of the PDF window. The names are in pdf_tools.rs too.
  { id: "pdf", title: "PDF", colors: COLORS },
];

export const HIGHLIGHTER = { width: 5, opacity: 0.4, color: "#ffd400" };
export const ERASER = 1.5; // Millimetres from its middle to its edge.

// What to call a color, for screen readers.
export const nameOf = (color) =>
  [...COLORS, ...MORE.flat()].find((c) => c.color === color)?.title ?? color;

// The color itself, from its name in the settings.
export const colorOf = (id) =>
  (COLORS.find((c) => c.id === id) ?? COLORS[0]).color;

// "#rrggbb" as three numbers from 0 to 1, or null.
export function parse(text) {
  const found = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(text);
  return found ? found.slice(1).map((n) => parseInt(n, 16) / 255) : null;
}

// How many colors of one's own there can be. The sketch pad has the same number,
// in colors.rs.
export const PLACES = 8;

// The custom colors in the file `text`, each once, or null if it has no list. An
// empty list is one: the last color was deleted.
export function customColors(text) {
  const line = /^recent=(.*)$/m.exec(text)?.[1];
  if (line === undefined) return null;
  const found = line
    .split(";")
    .map((c) => c.trim().toLowerCase())
    .filter((c) => parse(c));
  return [...new Set(found)].slice(0, PLACES);
}

// Each of these gives a new list and what became of it: "done", "there" if the
// color has a place already, "full" if no place is free, or "gone" if it is no
// longer there. `instead` is what a tool with the changed color gets. A color keeps its place otherwise. Colors are named by themselves
// and not by their place, because the sketch pad can change the list too.

export function withColor(colors, color, at = colors.length) {
  if (colors.includes(color)) return { colors, outcome: "there" };
  if (colors.length >= PLACES) return { colors, outcome: "full" };
  return { colors: colors.toSpliced(at, 0, color), outcome: "done" };
}

export function withChanged(colors, old, color) {
  if (colors.includes(color)) return { colors, outcome: "there" };
  const at = colors.indexOf(old);
  // The sketch pad has deleted it meanwhile.
  if (at < 0) return withColor(colors, color);
  return { colors: colors.with(at, color), outcome: "done", instead: color };
}

export function withoutColor(colors, color) {
  if (!colors.includes(color)) return { colors, outcome: "gone" };
  return { colors: colors.filter((c) => c !== color), outcome: "done" };
}
