// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Finds the style of one part of the toolbar or the number pad in the rules of
// extension/themes.css, as GNOME does for a stylesheet. No GNOME here, so it can
// be tested alone.

import { larger, sizes } from "./paint.js";
import { RULES } from "./rules.js";

const PARTS = RULES.flatMap(([selectors, lines]) =>
  selectors.map((selector) => {
    const steps = selector.split(" ").map((s) => s.match(/[.:]?[\w-]+/g));
    const classes = steps.flat().filter((n) => /^[.:]/.test(n)).length;
    return { steps, lines, weight: classes * 100 + steps.flat().length };
  }),
).sort((a, b) => a.weight - b.weight);

const suits = (step, names) => step.every((n) => names.has(n));

function applies(steps, path) {
  if (!suits(steps.at(-1), path.at(-1))) return false;
  let at = 0;
  for (const names of path.slice(0, -1))
    if (at < steps.length - 1 && suits(steps[at], names)) at += 1;
  return at === steps.length - 1;
}

// Borders stay as they are, so that they stay thin and even.
function scaled(property, value, scale) {
  if (scale === 1 || /^border(-\w+)*-width$|^border$/.test(property))
    return value;
  const isInside = /^(min-)?(width|height)$/.test(property);
  return value
    .replace(/([\d.]+)px/g, (_, n) =>
      isInside ? `${larger(Number(n), scale)}px` : `${Math.round(n * scale)}px`,
    )
    .replace(/([\d.]+)pt/g, (_, n) => `${(n * scale).toFixed(2)}pt`);
}

// `path` has the names of the part, and before it of everything it is in. Names
// are ".class", ":state" and the kind. Gives { property: value }.
export function styleOf(path, names, scale = 1) {
  const fitted =
    scale === 1
      ? names
      : {
          ...names,
          ...sizes(
            scale,
            parseInt(names["--edge-side"]),
            parseInt(names["--sink"]),
          ),
        };
  const style = {};
  for (const { steps, lines } of PARTS) {
    if (!applies(steps, path)) continue;
    for (const [property, value] of lines) {
      const all = value.match(/var\((--[a-z-]+)\)/g) ?? [];
      const isSized = all.some((v) => /-(side|down|sink)\)|below/.test(v));
      const text = value.replace(/var\((--[a-z-]+)\)/g, (_, n) => fitted[n]);
      // Later ones count, also in their order: a border before its parts.
      delete style[property];
      style[property] = isSized ? text : scaled(property, text, scale);
    }
  }
  return style;
}

export const asText = (style) =>
  Object.entries(style)
    .map(([property, value]) => `${property}: ${value};`)
    .join(" ");
