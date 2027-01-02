// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Works out every color and size of a look from the few values that a person
// can choose, so that whatever they are, the words can be read. The result has
// the names of extension/themes.css. No GNOME here, so it can be tested alone.

const BLACK = [0, 0, 0];
const WHITE = [255, 255, 255];
const READABLE = 4.5;

// Room for words and shadows, as in the stylesheet.
const BORDER = 2;
export const FULL = { button: 92, small: 52, key: 76 };
const SIDE = { button: 4, small: 8, key: 0 };

// The shadow is not longer than the gap to the next key, which is 6.
const HEIGHTS = {
  flat: { edge: 0, shadow: null, sink: 0 },
  low: { edge: 0.26, shadow: ["0 3px 2px", 0.6, 0.36], sink: 4 },
  medium: { edge: 0.45, shadow: ["0 4px 1px", 0.8, 0.46], sink: 6 },
  high: { edge: 0.68, shadow: ["0 6px 0", 1, 0.68], sink: 8 },
};
const ROUNDS = {
  square: [0, 0, 0],
  slight: [6, 5, 8],
  round: [12, 10, 14],
  very: [28, 24, 30],
};
// How solid a see-through background is over the wallpaper, and over windows. The
// number pad, and a toolbar that hides by itself, lie over windows. The buttons
// are always solid.
const CLEARS = { slight: [0.6, 0.8], very: [0.3, 0.6] };
// Without any background only the buttons are there.
const NONE = "complete";
const STATES = { on: "#1f6b3a", off: "#a32020", warning: "#8a5a00" };

export const parse = (text) =>
  [1, 3, 5].map((i) => parseInt(text.slice(i, i + 2), 16));

export const write = (color, alpha = 1) => {
  const parts = color.map((v) => Math.round(v));
  return alpha === 1
    ? `#${parts.map((v) => v.toString(16).padStart(2, "0")).join("")}`
    : `rgba(${parts.join(", ")}, ${Math.round(alpha * 1000) / 1000})`;
};

export const mix = (a, b, part) => a.map((v, i) => v + (b[i] - v) * part);

const linear = (color) =>
  color.map((v) =>
    v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4,
  );

function light(color) {
  const [r, g, b] = linear(color);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrast(a, b) {
  const [dark, bright] = [light(a), light(b)].sort((x, y) => x - y);
  return (bright + 0.05) / (dark + 0.05);
}

// How different two colors look, hue and brightness together: 0 is the same, and
// 1 is black and white. This is the distance in Oklab, a public formula.
export function apart(first, second) {
  const place = (color) => {
    const [r, g, b] = linear(color);
    const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    return [
      0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
      1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
      0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
    ];
  };
  const [a, b] = [place(first), place(second)];
  return Math.hypot(...a.map((v, i) => v - b[i]));
}

// Black or white. One of the two always has more than 4.5 to 1.
export const wordsOn = (color) =>
  contrast(WHITE, color) >= contrast(BLACK, color) ? WHITE : BLACK;

const away = (words) => (words === WHITE ? BLACK : WHITE);

// `color` changed until `isGood`, no more than needed.
function until(isGood, color, towards) {
  for (let part = 0; part < 1; part += 0.04) {
    const now = mix(color, towards, part);
    if (isGood(now.map(Math.round))) return now.map(Math.round);
  }
  return towards;
}

// Clearly another shade, on which the same words can still be read.
function shade(color, words, difference) {
  const isGood = (c) => contrast(c, color) >= difference;
  const nearer = until(isGood, color, words);
  return contrast(nearer, words) >= READABLE
    ? nearer
    : until(isGood, color, away(words));
}

// Weaker words that can still be read: the first of `parts` that is good.
function weaker(words, parts, ...backs) {
  const isGood = (c) => backs.every((b) => contrast(c, b) >= READABLE);
  const all = parts.map((p) => mix(words, backs[0], p).map(Math.round));
  return all.find(isGood) ?? words;
}

// Below this a button would not be seen. On a bright background the shadow of a
// raised one helps.
const TOO_CLOSE = 1.25;
const TOO_CLOSE_RAISED = 1.1;
// So different are a button and its edge that nothing is like both of them.
const RIM = 1.7;

// A border of its own for a button that would not be seen on the background.
const line = (bar) => mix(bar, wordsOn(bar), 0.55).map(Math.round);

// Another shade of its own color, for an edge that is seen on anything.
const rim = (c) => until((e) => contrast(e, c) >= RIM, c, wordsOn(c));

// The frame of the keyboard focus lies between the button and the background, so
// it needs to be seen on both.
const RINGS = ["#ffe14d", "#7a1fa2"].map(parse);
// A state that looks less different than this from the other buttons needs more
// than its color.
const TOO_ALIKE = 0.13;
const PLAIN = ["#000000", "#ffffff", "#767676"].map(parse);
// For when all of those would be like a button, or be lost beside it. Found by
// going through the whole range of colors.
const RARE = ["#0066cc", "#000033"].map(parse);
// The first that is clear enough on all of `colors`, or else the clearest.
function ringOn(rings, colors, enough = 3) {
  const seen = (ring) => Math.min(...colors.map((c) => contrast(ring, c)));
  const best = Math.max(...rings.map(seen));
  return rings.find((ring) => seen(ring) >= Math.min(enough, best));
}

// The frame of the focus: clear on `colors`, and another color than every button
// and every edge, because it takes the place of the edge.
function focusOn(names, bar, colors) {
  const beside = ["on", "off", "open", "warning"]
    .flatMap((name) => [names[`--${name}`], names[`--${name}-edge`]])
    .concat(names["--edge"])
    .filter((color) => color.startsWith("#"))
    .map(parse);
  const all = [wordsOn(bar), ...RINGS, ...PLAIN, ...RARE];
  const others = all.filter((ring) =>
    beside.every((color) => apart(ring, color) >= TOO_ALIKE),
  );
  return write(ringOn(others.length ? others : all, colors));
}

function solid(bar, button, height) {
  const barWords = wordsOn(bar);
  const words = wordsOn(button);
  const isRaised = height.shadow !== null;
  const isHelped = isRaised && light(bar) > 0.4;
  const nearest = isHelped ? TOO_CLOSE_RAISED : TOO_CLOSE;
  const isNear = (c) => contrast(c, bar) < nearest;
  const fills = Object.values(STATES).map(parse);
  // Open is the other way round than the rest: filled with the color of the words.
  // On buttons of any color that cannot be missed.
  const openDown = until((c) => contrast(c, words) >= 1.5, words, away(words));
  const isAlike = (c) => apart(c, button) < TOO_ALIKE;
  // Raised buttons have an edge only at the top, but these need it all around.
  const isFramed =
    !isRaised || [button, words, ...fills].some(isNear) || fills.some(isAlike);
  const edge = isRaised ? write(WHITE, height.edge) : "transparent";
  const edgeOf = (c) => (isNear(c) ? write(line(bar)) : edge);
  const down = shade(button, words, 1.35);
  const hover = shade(button, words, 1.1);
  // Away from the words, so it is flatter than a button on any background.
  const disabled = mix(button, away(words), 0.3).map(Math.round);
  const disabledText = weaker(
    wordsOn(disabled),
    [0.5, 0.4, 0.3, 0.2],
    disabled,
  );
  // Never only at the top.
  const disabledEdge =
    isFramed && isNear(disabled) ? write(line(bar)) : "transparent";
  const names = {
    "--bar": write(bar),
    "--text": write(barWords),
    "--note": write(barWords),
    "--note-field": "transparent",
    "--hint-field": "transparent",
    "--hint-text": write(barWords),
    "--line": write(mix(bar, barWords, 0.3)),
    // The fields among the buttons are like them, not like the background.
    "--tab": write(button),
    "--tab-text": write(words),
    "--tab-edge": write(rim(button)),
    "--panel": write(button),
    "--panel-text": write(words),
    "--panel-edge": edgeOf(button),
    "--panel-idle": write(disabled),
    "--panel-idle-text": write(disabledText),
    "--panel-idle-edge": disabledEdge,
    "--panel-idle-opacity": "255",
    "--track": write(mix(button, words, 0.35)),
    "--track-idle": write(mix(disabled, disabledText, 0.35)),
    "--handle": write(button),
    "--button": write(button),
    "--button-text": write(words),
    "--hover": write(hover),
    "--active": write(down),
    "--active-text": write(words),
    "--key-active": write(down),
    "--key-active-text": write(words),
    "--busy-text": write(weaker(words, [0.3, 0.2, 0.1], button, hover)),
    "--disabled": write(disabled),
    "--disabled-text": write(disabledText),
    "--disabled-edge": disabledEdge,
    "--state-text": "#ffffff",
    "--state-down-text": "#ffffff",
    "--state-busy-text": "#e6e6ea",
    "--state-glow": "none",
    "--open": write(words),
    "--open-text": write(button),
    "--open-edge": edgeOf(words),
    "--open-icon": "inherit",
    "--open-down": write(openDown),
    "--open-down-text": write(wordsOn(openDown)),
    "--open-glow": "none",
    "--edge": edgeOf(button),
    "--edge-down": isNear(button)
      ? write(line(bar))
      : isRaised
        ? write(BLACK, 0.4)
        : "transparent",
    "--glow": "none",
    "--bar-glow": "none",
    "--down-glow": "none",
    "--down-icon": "inherit",
  };
  for (const [name, fill] of Object.entries(STATES)) {
    names[`--${name}`] = fill;
    names[`--${name}-down`] = write(shade(parse(fill), WHITE, 1.35));
    names[`--${name}-edge`] = isAlike(parse(fill))
      ? "#ffffff"
      : edgeOf(parse(fill));
    names[`--${name}-icon`] = "inherit";
  }
  names["--focus"] = focusOn(names, bar, [button, bar]);
  return [names, isFramed ? BORDER : 0];
}

// The same look on a background that can be seen through. That can then look like
// any of the buttons, depending on what is behind it. So all that lies on it has
// an edge all around, another shade of its own color: one of the two always shows.
function clear(bar, button, height, kind, isOver) {
  const [names] = solid(bar, button, height);
  const states = ["on", "off", "open", "warning"];
  for (const name of [...states, "disabled"])
    // White, for a state that is too much like the other buttons, stays.
    if (names[`--${name}-edge`] !== "#ffffff")
      names[`--${name}-edge`] = write(rim(parse(names[`--${name}`])));
  names["--edge"] = names["--panel-edge"] = write(rim(button));
  names["--panel-idle-edge"] = names["--disabled-edge"];
  // One for whatever is pressed.
  const downs = ["--active", ...states.map((name) => `--${name}-down`)];
  names["--edge-down"] = write(
    ringOn(
      [rim(parse(names["--active"])), WHITE, BLACK, ...PLAIN],
      downs.map((name) => parse(names[name])),
      RIM,
    ),
  );
  if (kind === NONE) {
    names["--bar"] = names["--line"] = "transparent";
    names["--hint-field"] = write(button);
  } else {
    const [alone, overWindows] = CLEARS[kind];
    names["--bar"] = write(bar, isOver ? overWindows : alone);
  }
  names["--note-field"] = write(button);
  names["--note"] = write(wordsOn(button));
  names["--focus"] = focusOn(names, bar, [button]);
  return [names, BORDER];
}

// All names for these values, which must have been repaired. `isOver` if it can
// lie over windows.
export function paint([bar, button, height, round, transparency], isOver) {
  const rise = HEIGHTS[height];
  // The color of a background that is not there must not change anything.
  const back = parse(transparency === NONE ? button : bar);
  const [names, side] =
    transparency === "solid"
      ? solid(back, parse(button), rise)
      : clear(back, parse(button), rise, transparency, isOver);
  const [radius, keyRadius, padRadius] = ROUNDS[round];
  const [size, onDark, onBright] = rise.shadow ?? [];
  const strength = wordsOn(back) === WHITE ? onDark : onBright;
  const shadow = size ? `${size} ${write(BLACK, strength)}` : "none";
  return {
    ...names,
    "--shadow": shadow,
    "--panel-shadow": shadow,
    // On a background of any color one frame alone can be lost. The second one is
    // the opposite of it.
    "--focus-shadow":
      transparency === NONE
        ? `0 0 0 2px ${write(wordsOn(parse(names["--focus"])))}`
        : shadow,
    "--radius": `${radius}px`,
    "--key-radius": `${keyRadius}px`,
    "--pad-radius": `${padRadius}px`,
    "--edge-side": `${side}px`,
    "--panel-side": `${side}px`,
    "--panel-below": `${BORDER - side}px`,
    "--sink": `${rise.sink}px`,
    ...sizes(1, side, rise.sink),
  };
}

// The size inside the border, which is not scaled.
export const larger = (inside, scale) =>
  Math.round((inside + 2 * BORDER) * scale) - 2 * BORDER;

// The sizes that depend on each other, so that a button is as large in every
// look and while it is down, at any `scale` of the number pad.
export function sizes(scale, side, sink) {
  const rest = BORDER - side;
  const deep = Math.round(sink * scale);
  const names = { "--below": `${rest}px`, "--sink": `${deep}px` };
  for (const [name, full] of Object.entries(FULL)) {
    names[`--${name}-side`] = `${Math.round(SIDE[name] * scale) + rest}px`;
    names[`--${name}-down`] = `${larger(full, scale) - deep}px`;
  }
  return names;
}
