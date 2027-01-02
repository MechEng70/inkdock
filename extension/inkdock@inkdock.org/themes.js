// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The themes of the toolbar and the number pad, and what can be chosen for them.
// Used by the toolbar and by the settings window, so this file must not import
// anything from GNOME. All but Custom have their colors in extension/themes.css
// under the same names, Custom gets them from paint.js.

// The first is the usual one.
export const THEMES = [
  { id: "glass-dark", title: "Glass dark" },
  { id: "dark", title: "Dark" },
  { id: "light", title: "Light" },
  { id: "raised-dark", title: "Raised dark" },
  { id: "raised-light", title: "Raised light" },
  { id: "outline", title: "Outline" },
  { id: "custom", title: "Custom" },
];

export const HEIGHTS = [
  { id: "flat", title: "Flat" },
  { id: "low", title: "Low" },
  { id: "medium", title: "Medium" },
  { id: "high", title: "High" },
];

export const ROUNDS = [
  { id: "square", title: "Square" },
  { id: "slight", title: "Slightly rounded" },
  { id: "round", title: "Rounded" },
  { id: "very", title: "Very round" },
];

export const CLEARS = [
  { id: "solid", title: "Solid" },
  { id: "slight", title: "Slightly see-through" },
  { id: "very", title: "Very see-through" },
  // There is none.
  { id: "complete", title: "Completely see-through" },
];

export const NUMBER_SIZES = [
  { id: "normal", title: "Normal" },
  { id: "large", title: "Large" },
  { id: "very-large", title: "Very large" },
];

export const PAD_SIZES = [
  { id: "normal", title: "Normal" },
  { id: "large", title: "Large" },
];

// What Custom can start from, with the values it then has.
export const STARTS = {
  dark: ["#1c1c1f", "#38383d", "flat", "round", "solid"],
  light: ["#f2f2f5", "#d8d8df", "flat", "round", "solid"],
  "raised-dark": ["#232327", "#414147", "low", "round", "solid"],
  "raised-light": ["#e2e2e7", "#f3f3f6", "low", "round", "solid"],
  "glass-dark": ["#1c1c1f", "#38383d", "flat", "round", "slight"],
};
export const START_CHOICES = THEMES.filter((t) => t.id in STARTS);

// The settings of Custom, in the order of the values above.
export const CUSTOM_KEYS = [
  "custom-background",
  "custom-button",
  "custom-height",
  "custom-roundness",
  "custom-transparency",
];

// Nothing else ever gets from the settings into a style.
export const isColor = (text) => /^#[0-9a-f]{6}$/.test(text);

const known = (choices, id, usual) =>
  choices.some((c) => c.id === id) ? id : usual;

// Values that can be used, whatever is stored. Each one that is damaged is the
// one of Dark, the others stay.
export function repaired([bar, button, height, round, clear]) {
  const usual = STARTS.dark;
  return [
    isColor(bar) ? bar : usual[0],
    isColor(button) ? button : usual[1],
    known(HEIGHTS, height, usual[2]),
    known(ROUNDS, round, usual[3]),
    // Once there was a third kind, "outline".
    known(CLEARS, clear === "outline" ? "very" : clear, usual[4]),
  ];
}

export const HIGH_CONTRAST = "high-contrast";

const PREFIX = "inkdock-look-";
const IN_SHEET = THEMES.map((t) => t.id).filter((id) => id !== "custom");
// These can be seen through, and are more solid where they can lie over windows.
const OVER = "-over";
const CLEAR = ["glass-dark", "outline"];

export const LOOKS = [
  ...IN_SHEET,
  ...CLEAR.map((id) => id + OVER),
  HIGH_CONTRAST,
].map((id) => PREFIX + id);

// The look in the stylesheet, or null for Custom, which has none there. GNOME's
// high contrast setting comes first.
export function inSheet(theme, isHighContrast, isOver) {
  if (isHighContrast) return HIGH_CONTRAST;
  if (theme === "custom") return null;
  const id = IN_SHEET.includes(theme) ? theme : IN_SHEET[0];
  return isOver && CLEAR.includes(id) ? id + OVER : id;
}

export const lookOf = (id) => PREFIX + id;
