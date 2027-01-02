// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Tests the parts of the extension that need no GNOME. Run by
// tests/extension-units.test.sh.

import GLib from "gi://GLib";
import System from "system";
import {
  BUTTONS,
  chosenIds,
} from "../extension/inkdock@inkdock.org/buttons.js";
import {
  mainSizes,
  pointsPerMm,
  sizeFromEdid,
} from "../extension/inkdock@inkdock.org/measure.js";
import {
  fits,
  layout,
  next,
  place,
  remember,
  storedOf,
  swap,
} from "../extension/inkdock@inkdock.org/layout.js";
import {
  leftOver,
  nearestFree,
  overlap,
} from "../extension/inkdock@inkdock.org/geometry.js";
import {
  isNewer,
  isWaiting,
  shown as shownVersion,
} from "../extension/inkdock@inkdock.org/version.js";
import { versionInfo } from "../extension/inkdock@inkdock.org/report.js";
import {
  CLEARS,
  HEIGHTS,
  ROUNDS,
  STARTS,
  START_CHOICES,
  THEMES,
  inSheet,
  repaired,
} from "../extension/inkdock@inkdock.org/themes.js";
import {
  apart,
  FULL,
  contrast,
  mix,
  paint,
  parse,
  sizes,
  wordsOn,
} from "../extension/inkdock@inkdock.org/paint.js";
import { NAMES } from "../extension/inkdock@inkdock.org/rules.js";
import { styleOf } from "../extension/inkdock@inkdock.org/style.js";
import { PenWatch, isTap } from "../extension/inkdock@inkdock.org/pen.js";

let failures = 0;

function check(what, wanted, got) {
  const [a, b] = [wanted, got].map((v) => JSON.stringify(v));
  if (a !== b) failures += 1;
  console.log(
    a === b ? `ok    ${what}` : `FAIL  ${what}: wanted ${a}, got ${b}`,
  );
}

// The places of the toolbar, one text for each row.
const shown = (hidden, chosen) => chosenIds(hidden, chosen);
const text = (cells) =>
  Array.from({ length: 6 }, (_, i) =>
    cells
      .slice(2 * i, 2 * i + 2)
      .map((id) => id ?? "-")
      .join(" "),
  );
const usual = (ids) => text(layout(ids, {}));
const DEFAULT = [
  "sign sketch",
  "number-pad -",
  "camera mic",
  "brightness brightness",
  "- -",
  "screen -",
];
// A new version must not change what somebody has who never chose anything. A
// button that comes later has isNew, so this list never gets longer.
check("what everybody has from the start", DEFAULT, usual(shown([], [])));
check(
  "every later button is off at first",
  ["sign", "sketch", "number-pad", "camera", "mic", "brightness", "screen"],
  BUTTONS.filter((b) => !b.isNew).map((b) => b.id),
);
check(
  "Markup goes next to the number pad once it is chosen",
  DEFAULT.with(1, "number-pad markup"),
  usual(shown([], ["markup"])),
);
check(
  "hidden and chosen",
  ["sketch number-pad", "markup -", ...DEFAULT.slice(2)],
  usual(shown(["sign"], ["markup"])),
);
check(
  "no gaps, but Screen stays at the bottom",
  ["sketch number-pad", "mic -", "- -", "- -", "- -", "screen -"],
  usual(shown(["sign", "camera", "brightness"], [])),
);
check("none", Array(6).fill("- -"), usual([]));
check("an unknown name does no harm", DEFAULT, usual(shown(["windows"], [])));

const real = shown([], ["markup"]);
const many = Array.from({ length: 12 }, (_, i) => `b${i}`);
const isWhole = (cells, ids) =>
  ids.every((id) => {
    const at = cells.flatMap((c, i) => (c === id ? [i] : []));
    return id === "brightness"
      ? at.length === 2 && at[0] % 2 === 0 && at[1] === at[0] + 1
      : at.length === 1;
  });
check(
  "12 fit, or 10 and the brightness",
  [true, false, true, false],
  [
    many,
    [...many, "sign"],
    [...many.slice(2), "brightness"],
    [...many.slice(1), "brightness"],
  ].map(fits),
);
check(
  "and all of them get a place",
  [true, true],
  [many, [...many.slice(2), "brightness"]].map((ids) =>
    isWhole(layout(ids, {}), ids),
  ),
);
check(
  "too many: the rest is left out, nothing breaks",
  12,
  new Set(layout([...many, "sign", "sketch"], {})).size,
);

// The buttons as they are, with up to five made-up ones without a state.
const upTo = (count, hidden = []) =>
  real
    .toSpliced(4, 0, ...many.slice(0, count - real.length + 1))
    .filter((id) => !hidden.includes(id));
const beside = (cells, id) => cells[cells.indexOf(id) ^ 1];
const STATES = ["camera", "mic", "brightness"];
const packs = [8, 9, 10, 11, 12].flatMap((count) =>
  [
    [],
    ["brightness"],
    ["mic"],
    ["camera"],
    ["screen"],
    ["sign"],
    ["sign", "brightness"],
    ["sketch", "number-pad", "brightness"],
    ["camera", "mic"],
    ["mic", "brightness"],
    ["screen", "brightness"],
  ]
    .map((hidden) => upTo(count, hidden))
    .filter(fits),
);
check("enough of them to say something", true, packs.length > 45);
check(
  "Camera and Mic are side by side, whatever else shows",
  [],
  packs
    .filter((ids) => ids.includes("camera") && ids.includes("mic"))
    .map((ids) => layout(ids, {}))
    .filter((c) => c[c.indexOf("camera") + 1] !== "mic")
    .map(text),
);
check(
  "beside Screen is nothing, or a button without a state",
  [],
  packs
    .filter((ids) => ids.includes("screen"))
    .map((ids) => layout(ids, {}))
    .filter((c) => STATES.includes(beside(c, "screen")))
    .map(text),
);
check(
  "nothing is beside it while there is another place",
  [],
  packs
    .filter((ids) => ids.includes("screen") && ids.length < 9)
    .map((ids) => layout(ids, {}))
    .filter((c) => beside(c, "screen") !== null)
    .map(text),
);
check(
  "nor is a button lost, and Screen is in the last row",
  [],
  packs
    .filter((ids) => {
      const cells = layout(ids, {});
      const isLast = !ids.includes("screen") || cells.indexOf("screen") > 9;
      return !isWhole(cells, ids) || !isLast;
    })
    .map((ids) => ids.join(" ")),
);

const start = layout(real, {});
const swapped = swap(start, 0, 5);
check(
  "two buttons change places",
  ["mic sketch", "number-pad markup", "camera sign", ...DEFAULT.slice(3)],
  text(swapped),
);
check("the places stay", text(swapped), text(layout(real, storedOf(swapped))));
const moved = swap(start, 4, 9);
check(
  "a place may stay empty",
  ["- mic", "- camera"],
  [text(moved)[2], text(moved)[4]],
);
check(
  "the brightness changes places with a whole row",
  ["brightness brightness", "number-pad markup", "camera mic", "sign sketch"],
  text(swap(start, 7, 0)).slice(0, 4),
);
check(
  "also if a button is put on it",
  text(swap(start, 7, 0)),
  text(swap(start, 1, 6)),
);
check("nothing to move", text(start), text(swap(start, 9, 0)));

// By arrow, from every place in every direction.
check(
  "arrows stop at the edges",
  [null, 2, null, 1],
  ["up", "down", "left", "right"].map((way) => next(start, "sign", way)),
);
check(
  "the brightness only goes up and down",
  [4, 8, null, null],
  ["up", "down", "left", "right"].map((way) => next(start, "brightness", way)),
);

const some = real.filter((id) => id !== "sign");
const kept = storedOf(swapped);
check(
  "hiding one leaves its place empty, and moves nothing",
  text(swapped).with(2, "camera -"),
  text(layout(some, kept)),
);
check("it comes back there", text(swapped), text(layout(real, kept)));
const taken = remember(kept, swap(layout(some, kept), 0, 5));
check(
  "unless that is taken: then the first free place, and the others stay",
  ["sign sketch", "number-pad markup", "camera mic"],
  text(layout(real, taken)).slice(0, 3),
);
// A row for the brightness, though every row has something in it.
const full = Object.fromEntries(many.slice(2).map((id, i) => [id, i]));
full.b11 = 11;
const crowded = [...many.slice(2), "brightness"];
check(
  "room is made for the brightness if there are two free places",
  true,
  isWhole(layout(crowded, full), crowded),
);
for (const damage of [
  { sign: 99, sketch: -1, mic: 1.5, camera: "x", brightness: 3 },
  Object.fromEntries(real.map((id) => [id, 0])),
  { "not-there": 0, brightness: 11 },
])
  check(
    `damaged places: ${JSON.stringify(damage).slice(0, 30)}`,
    true,
    isWhole(layout(real, damage), real),
  );
check(
  "nothing useful stored: as if nobody had moved anything",
  [text(start), text(start)],
  [{ "not-there": 0 }, { sign: 99 }].map((s) => text(layout(real, s))),
);
check(
  "a new one keeps off the place of a hidden one while others are free",
  [null, 5],
  ((now) => [now[0], now.indexOf("markup")])(
    layout(
      real.filter((id) => id !== "sign"),
      { ...storedOf(start), markup: 99, mic: 3 },
    ),
  ),
);
check(
  "too many: a later button is left out before one of the first",
  [true, false],
  ((now) => [now.includes("screen"), now.includes("markup")])(
    layout([...many.slice(7), ...real.filter((id) => id !== "sign")], {}),
  ),
);
// Any order of moves keeps every button exactly once.
let cells = start;
let seed = 7;
const random = (n) => {
  seed = (seed * 1103515245 + 12345) % 2147483648;
  return Math.floor((seed / 2147483648) * n);
};
let isLost = false;
for (let i = 0; i < 3000; i++) {
  cells = swap(cells, random(12), random(12));
  isLost ||= !isWhole(cells, real);
  isLost ||= text(layout(real, storedOf(cells))).join() !== text(cells).join();
}
check("3000 moves lose nothing", false, isLost);

// The sizes, in the pixels of the lower screen: 2880 x 864, at 150 percent.
const pixels = (ids, stored = {}, height = 576, scale = 1.5) => {
  const found = place(layout(ids, stored), height, scale);
  return {
    ...found,
    button: Math.round(found.button * scale),
    gap: Math.round(found.gap * scale),
    rows: found.rows.map((r) => r && [r.y * scale, r.height * scale]),
  };
};
check("as high as before while there is room", 144, pixels(real).button);
check(
  "10 buttons and the brightness",
  [138, 90],
  (({ button, rows }) => [button, rows[5][1]])(
    pixels([...many.slice(2), "brightness"]),
  ),
);
check("12 without it", 130, pixels(many).button);
const spread = {
  sign: 0,
  sketch: 1,
  "number-pad": 2,
  brightness: 4,
  camera: 8,
};
check(
  "below the last button there is room too, if a row above is empty",
  true,
  (({ rows }) => rows[4][0] < 600)(pixels(Object.keys(spread), spread)),
);
const inside = [
  real,
  shown([], []),
  many,
  crowded,
  ["screen"],
  ["sign", "brightness"],
].flatMap((ids) =>
  [
    [576, 1.5],
    [432, 2],
    [864, 1],
    [691.2, 1.25],
  ].flatMap(([height, scale]) => {
    const { rows, button } = pixels(ids, {}, height, scale);
    const used = rows.filter((r) => r);
    const isIn = used.every(
      ([y, h], i) =>
        y >= 7.9 &&
        y + h <= 856.1 &&
        (!i || y >= used[i - 1][0] + used[i - 1][1]),
    );
    // At 100 percent the usual size is less than that.
    return isIn && button >= Math.min(130, 96 * scale)
      ? []
      : [[ids.length, scale, button, rows]];
  }),
);
check("whatever the scale of the screen: all inside, none too low", [], inside);
check(
  "Screen is at the bottom, with a gap above it",
  [708, true],
  (({ rows }) => [rows[5][0], rows[5][0] - rows[3][0] - rows[3][1] > 45])(
    pixels(real),
  ),
);

const room = { x: 0, y: 0, width: 1000, height: 500 };
const pad = { x: 400, y: 50, width: 300, height: 400 };
check("stays if it is free", pad, nearestFree(pad, room, []));
const box = { x: 500, y: 100, width: 300, height: 200 };
check(
  "goes to the nearest side",
  { ...pad, x: 200 },
  nearestFree(pad, room, [box]),
);
const bar = { x: 0, y: 0, width: 250, height: 500 };
const found = nearestFree(pad, room, [box, bar]);
check("not from one onto the other", null, found);
const small = { x: 500, y: 150, width: 100, height: 100 };
const free = nearestFree(small, room, [box, bar]);
check(
  "clear of both",
  [false, false],
  [box, bar].map((t) => overlap(free, t)),
);
check(
  "back into the room",
  { ...small, x: 900 },
  nearestFree({ ...small, x: 5000 }, room, []),
);

let now = 0;
const pen = new PenWatch(() => now);
check("no pen yet", false, pen.isAtWork());
pen.changed(true);
now = 60000;
check("near the screen for a minute", true, pen.isAtWork());
pen.changed(false);
check("put away long before the finger came", false, pen.isAtWork());
pen.changed(true);
pen.changed(false);
check("a palm while the pen writes", true, pen.isAtWork());
now += 600;
check("the pen has gone", false, pen.isAtWork());
pen.wrote();
check("a window says so", true, pen.isAtWork());

const tap = { isPen: false, ms: 120, moved: 3 };
check("a finger taps", true, isTap(tap, false));
check("a palm beside the pen", false, isTap(tap, true));
check("a palm rests", false, isTap({ ...tap, ms: 1500 }, false));
check("a palm slides", false, isTap({ ...tap, moved: 40 }, false));
check("the pen writes a dot", false, isTap({ ...tap, isPen: true }, true));
check(
  "the pen is held still",
  true,
  isTap({ ...tap, isPen: true, ms: 500 }, true),
);

const waiting = (v, loaded, commit, before) =>
  isWaiting(JSON.stringify({ "version-name": v, commit }), {
    "version-name": loaded,
    commit: before,
  });
const order = [
  "0.1.1",
  "0.2.0 beta 1",
  "0.2.0 beta 2 dev",
  "0.2.0 beta 2",
  "0.2.0 beta 10",
  "0.2.0",
  "0.2.1",
  "1.0.0",
];
check(
  "each version is newer than the one before",
  true,
  order.every(
    (v, i) =>
      i === 0 || (isNewer(v, order[i - 1]) && !isNewer(order[i - 1], v)),
  ),
);
check("the same is not newer", false, isNewer("0.2.0", "0.2.0"));
check("nor is nonsense", false, isNewer("new", "0.2.0"));
check("an update waits for a login", true, waiting("0.2.0", "0.2.0 beta 1"));
check("an older one does not", false, waiting("0.1.1", "0.2.0"));
const dev = "0.2.0 beta 2 dev";
check(
  "another commit of the same version waits too",
  true,
  waiting(dev, dev, "1a2b3c4", "5d6e7f8"),
);
check(
  "the same commit does not",
  false,
  waiting(dev, dev, "1a2b3c4", "1a2b3c4"),
);
check(
  "nor one that is not known",
  [false, false],
  [waiting(dev, dev, "1a2b3c4"), waiting(dev, dev, undefined, "1a2b3c4")],
);
check(
  "an older version with another commit does not",
  false,
  waiting("0.2.0 beta 1", dev, "1a2b3c4", "5d6e7f8"),
);
check(
  "a half-written file",
  false,
  isWaiting('{"vers', { "version-name": "0.2.0" }),
);
check(
  "with the commit",
  ["0.2.0 beta 2 dev (1a2b3c4)", "0.2.0 beta 2 dev"],
  [
    shownVersion({ "version-name": dev, commit: "1a2b3c4" }),
    shownVersion({ "version-name": dev }),
  ],
);

const info = versionInfo("0.2.0 beta 1", "1a2b3c4", "51.2");
check(
  "the version info has five lines",
  ["InkDock", "GNOME", "Fedora", "Kernel", "Laptop"],
  info.split("\n").map((l) => l.split(" ")[0]),
);
check(
  "and nothing about the person or their files",
  [],
  [GLib.get_user_name(), GLib.get_real_name(), GLib.get_home_dir(), "/"].filter(
    (s) => info.toLowerCase().includes(s.toLowerCase()),
  ),
);

// The themes.
check(
  "every theme but Custom is in the stylesheet",
  [
    "glass-dark",
    "dark",
    "light",
    "raised-dark",
    "raised-light",
    "outline",
    null,
  ],
  THEMES.map((t) => inSheet(t.id, false, false)),
);
check(
  "a see-through one is more solid over windows",
  ["dark", "glass-dark-over", "outline-over", null],
  ["dark", "glass-dark", "outline", "custom"].map((t) =>
    inSheet(t, false, true),
  ),
);
check(
  "an unknown theme is the usual one",
  "glass-dark",
  inSheet("neon", false, false),
);
check(
  "Glass dark is first, and Custom is last",
  ["glass-dark", "custom"],
  [THEMES[0].id, THEMES.at(-1).id],
);
// What only the background changes: itself, what stands on it, and the edges
// that show a button on anything.
const OF_BACKGROUND = /^--(bar|note-field|.*edge(-down)?)$/;
check(
  "Glass dark has the buttons of Dark",
  [],
  ["glass-dark", "glass-dark-over"].flatMap((look) =>
    Object.keys(NAMES.dark).filter(
      (n) => !OF_BACKGROUND.test(n) && NAMES[look][n] !== NAMES.dark[n],
    ),
  ),
);
check(
  "and starts Custom as Dark, slightly see-through",
  [...STARTS.dark.slice(0, 4), "slight"],
  STARTS["glass-dark"],
);
check(
  "Custom can start from every theme with solid buttons",
  THEMES.map((t) => t.id).filter((id) => !["outline", "custom"].includes(id)),
  START_CHOICES.map((t) => t.id),
);
check(
  "high contrast comes first",
  ["high-contrast"],
  [
    ...new Set(
      THEMES.flatMap((t) => [true, false].map((o) => inSheet(t.id, true, o))),
    ),
  ],
);

const good = ["#102030", "#a0b0c0", "high", "very", "slight"];
check("good values stay", good, repaired(good));
check(
  "the old Outline only is Very see-through now",
  good.with(4, "very"),
  repaired(good.with(4, "outline")),
);
const bad = [
  ["red", "#12345", "#1234567", "#GG0000", "#ABCDEF", "", "#102030; x: y"],
  ["#10203", "url(a)", "#102030\n", " #102030", "rgb(1, 2, 3)", null, "#"],
  ["higher", "", null],
  ["constructor", ""],
  ["none", "toString"],
];
check(
  "a damaged one is the usual one, and the others stay",
  [],
  bad.flatMap((values, i) =>
    values.filter((v) => {
      const got = repaired(good.with(i, v));
      const wanted = good.with(i, STARTS.dark[i]);
      return JSON.stringify(got) !== JSON.stringify(wanted);
    }),
  ),
);

const nameList = (names) => Object.keys(names).sort().join();
const all = (choices) => choices.map((c) => c.id);
const kinds = all(CLEARS).flatMap((clear) =>
  all(HEIGHTS).flatMap((height) =>
    [true, false].map((isOver) => ({ clear, height, isOver })),
  ),
);
check(
  "a painted look has every name of the stylesheet",
  [],
  kinds.filter(
    ({ clear, height, isOver }) =>
      nameList(
        paint(["#1c1c1f", "#38383d", height, "round", clear], isOver),
      ) !== nameList(NAMES.dark),
  ),
);

// Colors as #rrggbb or rgba(), over whatever is behind.
function put(text, behind) {
  if (text === "transparent") return behind;
  if (text.startsWith("#")) return mix(behind, parse(text), 1);
  const [r, g, b, a] = text.match(/[\d.]+/g).map(Number);
  return mix(behind, [r, g, b], a);
}
// Words, and what is below them, from the top down.
const PAIRS = [
  ["--panel-text", "--panel", "--bar"],
  ["--panel-text", "--handle", "--bar"],
  ["--tab-text", "--tab"],
  ["--note", "--note-field", "--bar"],
  ["--button-text", "--button", "--bar"],
  ["--button-text", "--hover", "--bar"],
  ["--busy-text", "--button", "--bar"],
  ["--busy-text", "--hover", "--bar"],
  ["--active-text", "--active", "--bar"],
  ["--key-active-text", "--key-active", "--bar"],
  ["--disabled-text", "--disabled", "--bar"],
  ["--open-text", "--open", "--bar"],
  ["--open-down-text", "--open-down", "--bar"],
  ...["on", "off", "warning"].flatMap((s) => [
    ["--state-text", `--${s}`, "--bar"],
    ["--state-busy-text", `--${s}`, "--bar"],
    ["--state-down-text", `--${s}-down`, "--bar"],
  ]),
];
// Where they have a color of their own.
const ICONS = ["on", "off", "open", "warning"].map((s) => [
  `--${s}-icon`,
  `--${s}`,
  "--bar",
]);
const unreadable = (names, behind) =>
  [...PAIRS, ...ICONS.filter(([i]) => names[i] !== "inherit")]
    .filter(([words, ...below]) => {
      const back = below.reduceRight((b, n) => put(names[n], b), behind);
      return contrast(parse(names[words]), back) < 4.5;
    })
    .map((pair) => pair.join(" "));
const hex = (color) =>
  `#${color.map((v) => v.toString(16).padStart(2, "0")).join("")}`;
const range = (steps) => {
  const values = steps.map((s) => Math.round(s * 255));
  return values.flatMap((r) =>
    values.flatMap((g) => values.map((b) => [r, g, b])),
  );
};
const fine = range([0, 0.12, 0.25, 0.37, 0.46, 0.5, 0.6, 0.75, 0.88, 1]);
const coarse = range([0, 0.46, 1]);
const BLACK = [0, 0, 0];
const WHITE = [255, 255, 255];

check(
  "black or white can be read on every color",
  true,
  fine.every((c) => contrast(wordsOn(c), c) >= 4.5),
);

const failing = {
  solid: [],
  over: [],
  clear: [],
  down: [],
  hidden: [],
  focus: [],
  open: [],
  pressed: [],
  smeared: [],
  state: [],
};
const note = (list, what) => list.length < 3 && list.push(what);
// Can the states be told apart, and not only by their hue?
function lookAtStates(names, behind, values) {
  const back = put(names["--bar"], behind);
  const on = (n) => put(names[n], back);
  const normal = on("--button");
  if (contrast(on("--open"), normal) < 3) note(failing.open, values);
  const pressed = [
    ["--active", "--button"],
    ["--active", "--open"],
    ["--open-down", "--button"],
    ["--open-down", "--open"],
  ];
  if (pressed.some(([a, b]) => contrast(on(a), on(b)) < 1.3))
    note(failing.pressed, values);
  // A soft edge like the words would only smear them.
  for (const [words, glow] of [
    ["--text", "--bar-glow"],
    ["--disabled-text", "--bar-glow"],
    ["--button-text", "--glow"],
    ["--state-text", "--state-glow"],
    ["--open-text", "--open-glow"],
  ]) {
    const color = names[glow]?.split(" ").at(-1);
    if (
      color !== "none" &&
      !(color && contrast(put(names[words], back), parse(color)) >= 3)
    )
      note(failing.smeared, [words, ...values]);
  }
  const usualEdge = put(names["--edge"], normal);
  for (const s of ["on", "off"]) {
    const edge = put(names[`--${s}-edge`], on(`--${s}`));
    const isSeen =
      apart(on(`--${s}`), normal) >= 0.12 ||
      (names["--edge-side"] === "2px" &&
        apart(edge, usualEdge) >= 0.12 &&
        contrast(edge, on(`--${s}`)) >= 3);
    if (!isSeen) note(failing.state, [s, ...values]);
  }
}
// The frame of the focus is drawn in place of the edge, around any of the fills.
const BESIDE_FOCUS = ["", "on", "off", "open", "warning"].flatMap((n) =>
  n ? [`--${n}`, `--${n}-edge`] : ["--button", "--edge"],
);
const likeFocus = (names) =>
  BESIDE_FOCUS.filter(
    (n) =>
      names[n].startsWith("#") &&
      apart(parse(names["--focus"]), parse(names[n])) < 0.12,
  );
for (const button of fine)
  for (const bar of coarse) {
    const values = [hex(bar), hex(button), "low", "round"];
    const names = paint([...values, "solid"], false);
    const bad = unreadable(names, BLACK);
    if (bad.length) note(failing.solid, [...bad, ...values]);
    const ring = parse(names["--focus"]);
    if ([button, bar].some((c) => contrast(ring, c) < 1.8))
      note(failing.focus, values);
    const alike = likeFocus(names);
    if (alike.length) note(failing.focus, [...alike, ...values]);
    if (contrast(parse(names["--active"]), button) < 1.3)
      note(failing.down, values);
    lookAtStates(names, BLACK, ["solid", ...values]);
    // With a shadow on a bright background less is enough.
    const least = contrast(bar, BLACK) > 9 ? 1.1 : 1.25;
    // Each one can be seen, by its color or by a border all around.
    for (const n of ["button", "on", "off", "open", "warning"]) {
      const edge = names[n === "button" ? "--edge" : `--${n}-edge`];
      const isSeen =
        contrast(parse(names[`--${n}`]), bar) >= least ||
        (names["--edge-side"] === "2px" &&
          contrast(put(edge, bar), bar) >= 1.8);
      if (!isSeen) note(failing.hidden, [n, ...values]);
    }
  }
// What lies on the background, and its border.
const FIELDS = [
  ["--button", "--edge"],
  ["--on", "--on-edge"],
  ["--off", "--off-edge"],
  ["--open", "--open-edge"],
  ["--warning", "--warning-edge"],
  ["--disabled", "--disabled-edge"],
  ["--panel", "--panel-edge"],
  ["--panel-idle", "--panel-idle-edge"],
  ["--tab", "--tab-edge"],
  ["--handle", "--panel-edge"],
  ["--active", "--edge-down"],
  ["--key-active", "--edge-down"],
  ["--on-down", "--edge-down"],
  ["--off-down", "--edge-down"],
  ["--open-down", "--edge-down"],
  ["--warning-down", "--edge-down"],
];
// Wallpapers and pages of every brightness, and a few colors.
const BEHIND = [
  ...Array.from({ length: 18 }, (_, i) => [i * 15, i * 15, i * 15]),
  ...range([0, 1]),
];
const lost = (names) =>
  FIELDS.filter(([fill, edge]) =>
    BEHIND.some((behind) => {
      const back = put(names["--bar"], behind);
      const pane = put(names[fill], back);
      const frame = put(names[edge], pane);
      const isAround =
        names["--edge-side"] === "2px" || /panel|disabled|tab/.test(edge);
      return (
        contrast(pane, back) < 1.24 &&
        !(isAround && contrast(frame, back) >= 1.24)
      );
    }),
  ).map(([fill]) => fill);
const middle = range([0, 0.3, 0.46, 0.7, 1]);
const isBackground = (n) =>
  OF_BACKGROUND.test(n) || ["--focus", "--note"].includes(n);
for (const button of middle)
  for (const bar of coarse)
    for (const height of ["flat", "high"]) {
      const values = [hex(bar), hex(button), height, "round"];
      const whole = paint([...values, "solid"], false);
      for (const clear of ["slight", "very", "complete"])
        for (const isOver of [true, false]) {
          const names = paint([...values, clear], isOver);
          const what = [clear, isOver, ...values];
          // Only the background is see-through.
          const other = Object.keys(names).filter(
            (n) =>
              names[n] !== whole[n] &&
              !isBackground(n) &&
              // Without a background these are for what is on a button.
              !(
                clear === "complete" &&
                /^--(text|line|hint-.*|.*shadow)$/.test(n)
              ) &&
              !/^--(.*below|.*-side)$/.test(n),
          );
          const thin = FIELDS.filter(([n]) => !/^#/.test(names[n]));
          if (other.length || thin.length)
            note(failing.clear, [...other, ...thin, ...what]);
          const hidden = lost(names);
          if (hidden.length) note(failing.hidden, [...hidden, ...what]);
          for (const behind of [BLACK, WHITE, [118, 118, 118]]) {
            const bad = unreadable(names, behind);
            if (bad.length) note(failing.over, [...bad, ...what]);
            lookAtStates(names, behind, what);
            const back = put(names["--bar"], behind);
            const ring = parse(names["--focus"]);
            if (Math.max(contrast(ring, back), contrast(ring, button)) < 1.8)
              note(failing.focus, what);
            const alike = likeFocus(names);
            if (alike.length) note(failing.focus, [...alike, ...what]);
          }
        }
    }
check("Custom can always be read", [], failing.solid);
check("a pressed button is another shade", [], failing.down);
check("open differs from the others in brightness", [], failing.open);
check("the soft edge of words is not like the words", [], failing.smeared);
check("pressed is not taken for open", [], failing.pressed);
check("on and off differ from the other buttons", [], failing.state);
check("every button can be seen on the background", [], failing.hidden);
check("the frame of the keyboard focus can be seen", [], failing.focus);
check("see-through on anything: can be read", [], failing.over);
check("and only the background is see-through", [], failing.clear);
check(
  "in Glass dark and Outline every button can be seen on anything",
  [],
  ["glass-dark", "glass-dark-over", "outline-over", "outline"].filter(
    // Outline has only a faint line around a button that is unavailable.
    (look) =>
      lost(NAMES[look]).some((n) => look !== "outline" || n !== "--disabled"),
  ),
);
check(
  "and be read, in Outline over windows",
  [],
  ["glass-dark", "glass-dark-over", "outline-over"].filter((look) =>
    [BLACK, WHITE].some((behind) => unreadable(NAMES[look], behind).length),
  ),
);

const none = (values) => paint([...values, "complete"], true);
check(
  "completely see-through: nothing of the background is left",
  [],
  middle.filter((button) => {
    const names = none(["#4a1f5c", hex(button), "low", "round"]);
    return ["--bar", "--line"].some((n) => names[n] !== "transparent");
  }),
);
check(
  "and its color changes nothing at all",
  [],
  middle.filter((button) => {
    const [a, b] = ["#000000", "#ffffff"].map((bar) =>
      JSON.stringify(none([bar, hex(button), "high", "round"])),
    );
    return a !== b;
  }),
);
check(
  "nor does it matter what the toolbar lies over",
  paint(["#123456", "#654321", "low", "round", "complete"], false),
  none(["#123456", "#654321", "low", "round"]),
);
check(
  "every word there has a field that can be read",
  [],
  fine
    .filter((button) => {
      const names = none(["#777777", hex(button), "low", "round"]);
      return [
        ["--hint-text", "--hint-field"],
        ["--note", "--note-field"],
        ["--panel-text", "--panel"],
        ["--tab-text", "--tab"],
      ].some(([w, b]) => contrast(parse(names[w]), parse(names[b])) < 4.5);
    })
    .map(hex),
);
check(
  "the frame of the focus has a second one, so one of them is seen on anything",
  [],
  fine
    .filter((button) => {
      const names = none(["#777777", hex(button), "low", "round"]);
      const outer = names["--focus-shadow"].match(/^0 0 0 2px (#\w{6})$/)?.[1];
      return !outer || contrast(parse(outer), parse(names["--focus"])) < 4.5;
    })
    .map(hex),
);

const rgba = /^(#[0-9a-f]{6}|rgba\(\d+, \d+, \d+, [\d.]+\)|transparent)$/;
const glassy = paint(["#102030", "#a0b0c0", "high", "very", "very"], false);
check(
  "very see-through has a height too",
  ["0 6px 0 #000000", "8px"],
  [glassy["--shadow"], glassy["--sink"]],
);
check(
  "the more see-through, the thinner, and more solid over windows",
  true,
  (() => {
    const alpha = (clear, isOver) =>
      Number(
        paint(["#102030", "#a0b0c0", "flat", "round", clear], isOver)[
          "--bar"
        ].match(/([\d.]+)\)$/)?.[1] ?? 1,
      );
    const of = (clear) => [alpha(clear, false), alpha(clear, true)];
    const [a, b] = of("very");
    const [c, d] = of("slight");
    return a < c && c < 1 && a <= b && c <= d && d < 1 && of("solid")[0] === 1;
  })(),
);
check(
  "colors are nothing but colors",
  [],
  Object.entries(glassy).filter(
    ([n, v]) =>
      !rgba.test(v) &&
      !/radius|side|down|sink|below|glow|shadow|opacity/.test(n) &&
      v !== "inherit",
  ),
);

check(
  "the slider can be read while it has no use",
  [],
  fine
    .filter((button) => {
      const names = paint(
        ["#ffffff", hex(button), "low", "round", "solid"],
        false,
      );
      const [words, back] = ["--panel-idle-text", "--panel-idle"].map((n) =>
        parse(names[n]),
      );
      return contrast(words, back) < 4.5;
    })
    .map(hex),
);
// The background color changes the background, and nothing that lies on it. Only
// edges, shadows and the frame of the focus depend on it, so that they are seen.
const ON_BAR =
  /^--(bar|text|note|line|hint-text)$|edge|shadow|focus|side|below/;
const backgrounds = ["#000000", "#ffffff", "#777777"];
const mixed = middle.flatMap((button) =>
  all(CLEARS).flatMap((clear) => {
    const [first, ...others] = backgrounds.map((bar) =>
      paint([bar, hex(button), "low", "round", clear], true),
    );
    return Object.keys(first)
      .filter((n) => !(n === "--note" && clear === "solid") && !ON_BAR.test(n))
      .filter((n) => others.some((o) => o[n] !== first[n]))
      .map((n) => `${n}, ${clear}`);
  }),
);
check("another background color changes nothing else", [], [...new Set(mixed)]);
const fieldsOf = (names, clear) => [
  names["--panel"],
  names["--handle"],
  names["--tab"],
  ...(clear === "complete" ? [names["--hint-field"]] : []),
  ...(clear === "solid" ? [] : [names["--note-field"]]),
];
check(
  "what stands among the buttons has their color",
  [],
  middle
    .flatMap((button) =>
      backgrounds.flatMap((bar) =>
        all(CLEARS).filter((clear) =>
          fieldsOf(
            paint([bar, hex(button), "low", "round", clear], false),
            clear,
          ).some((c) => c !== hex(button)),
        ),
      ),
    )
    .slice(0, 3),
);
check(
  "it can be seen how far the slider is",
  [],
  fine
    .filter((button) => {
      const names = paint(
        ["#000000", hex(button), "flat", "round", "solid"],
        false,
      );
      return [
        ["--track", "--panel", "--button-text"],
        ["--track-idle", "--panel-idle", "--panel-idle-text"],
      ].some((all) => {
        const [line, back, words] = all.map((n) => parse(names[n]));
        return contrast(line, words) < 1.7 || contrast(line, back) < 1.3;
      });
    })
    .slice(0, 3)
    .map(hex),
);

// The size of a part, from its style.
const number = (text) => parseFloat(text ?? "0");
function sizeOf(path, names, scale) {
  const style = styleOf(
    path.map((p) => new Set(p.split(" "))),
    names,
    scale,
  );
  const thick = number(style.border);
  const sum = (sides) =>
    sides.reduce(
      (s, side) =>
        s +
        number(style[`padding-${side}`]) +
        number(style[`border-${side}-width`] ?? `${thick}`),
      0,
    );
  return [
    number(style["min-width"]) + sum(["left", "right"]),
    number(style.height ?? style["min-height"]) + sum(["top", "bottom"]),
  ].join(" x ");
}
const LOOKS = [
  ...Object.values(NAMES),
  ...kinds.map(({ clear, height, isOver }) =>
    paint(["#000000", "#ffffff", height, "very", clear], isOver),
  ),
  paint(["#000000", "#000000", "high", "square", "solid"], true),
];
const sizesOf = (part, states, scale) => [
  ...new Set(
    LOOKS.flatMap((names) =>
      states.map((s) => sizeOf([".inkdock-pad", part + s], names, scale)),
    ),
  ),
];
const down = ["", " :active", " :hover :active"];
check(
  "a button has one size in every look, also while it is down",
  ["12 x 96"],
  sizesOf(".inkdock-button", [...down, " :focus", " .is-on :active"], 1),
);
check("a key as well", ["84 x 80"], sizesOf(".inkdock-key", down, 1));
check("and a small one", ["76 x 56"], sizesOf(".inkdock-pad-small", down, 1));
const scales = Array.from({ length: 11 }, (_, i) => 1 + i / 50);
check(
  "and at every size of the number pad",
  [],
  scales.filter(
    (s) =>
      sizesOf(".inkdock-key", down, s).length > 1 ||
      sizesOf(".inkdock-pad-small", down, s).length > 1,
  ),
);
check(
  "Large is 20 percent more",
  ["101 x 96"],
  sizesOf(".inkdock-key", down, 1.2),
);
check(
  "the stylesheet has the same sizes",
  [],
  Object.entries(NAMES).filter(([, names]) => {
    const wanted = sizes(
      1,
      number(names["--edge-side"]),
      number(names["--sink"]),
    );
    return Object.entries(wanted).some(
      ([n, v]) => number(names[n]) !== number(v),
    );
  }),
);
check(
  "a round corner is never more than half of a button",
  true,
  all(ROUNDS).every((round) => {
    const names = paint(["#000000", "#ffffff", "low", round, "solid"], true);
    return (
      number(names["--radius"]) <= FULL.button / 2 &&
      number(names["--key-radius"]) <= FULL.small / 2
    );
  }),
);

// The main screen. An EDID as this laptop has it, with only the bytes that count.
const edid = (exact, rough, clock = 1) => {
  const bytes = new Uint8Array(128);
  [bytes[21], bytes[22]] = rough;
  bytes[54] = clock;
  bytes[66] = exact[0] & 0xff;
  bytes[67] = exact[1] & 0xff;
  bytes[68] = ((exact[0] >> 8) << 4) | (exact[1] >> 8);
  return bytes;
};
check("the exact size", [312, 195], sizeFromEdid(edid([312, 195], [31, 20])));
check("a wide one", [1000, 290], sizeFromEdid(edid([1000, 290], [100, 29])));
check(
  "in centimetres without an exact one",
  [310, 200],
  sizeFromEdid(edid([312, 195], [31, 20], 0)),
);
check(
  "or if the exact one is nonsense",
  [310, 200],
  sizeFromEdid(edid([16, 9], [31, 20])),
);
check(
  "nothing for a projector, or for no EDID",
  [null, null, null],
  [edid([0, 0], [0, 0]), edid([16, 9], [16, 9], 0), new Uint8Array()].map(
    sizeFromEdid,
  ),
);
const near = (value) => Math.round(value * 10) / 10;
const point = (width, height, size) =>
  near(pointsPerMm({ width, height }, size));
check(
  "points in a millimetre",
  [6.2, 4.8, 4.8, 6, 2, 20],
  [
    point(1920, 1080, [309, 174]),
    point(1440, 900, [302, 189]),
    point(900, 1440, [302, 189]), // Turned.
    point(1920, 1080, null),
    point(1920, 1080, [3000, 2000]),
    point(3840, 2160, [60, 50]),
  ],
);
const DENSITIES = Array.from({ length: 181 }, (_, i) => 2 + i / 10);
check(
  "9 mm for a finger on every screen",
  [],
  DENSITIES.filter((d) => {
    const { column, button, slider, tab } = mainSizes(d);
    return Math.min(column, button, slider - 4, tab) < 9 * d;
  }),
);
check(
  "never smaller than on the lower screen",
  { column: 88, button: 96, slider: 60, gap: 8, tab: 56 },
  mainSizes(4),
);
// On real laptops all that can be chosen fits, still 9 mm high.
const most = [...many.slice(2), "brightness"];
const lowest = (width, height, size, scale) => {
  const perMm = pointsPerMm({ width, height }, size);
  const { gap, button: large, slider } = mainSizes(perMm);
  const { button, rows } = place(layout(most, {}), height, scale, {
    gap: Math.floor(gap * scale),
    slider: Math.ceil(slider * scale),
    full: Math.ceil(large * scale),
  });
  const last = rows.at(-1);
  const end = last.y + last.height;
  return end <= height + 0.01 ? Math.floor(button / perMm) : `ends at ${end}`;
};
check(
  "the most buttons on usual laptops, in millimetres",
  [],
  [
    // Points without the top bar and a dock at the bottom.
    [1920, 1080 - 96, [309, 174], 1],
    [1440, 900 - 96, [302, 189], 2],
    [1280, 800 - 96, [312, 195], 1.5],
    [1366, 768 - 96, [309, 174], 1],
    [1128, 752 - 96, [285, 190], 2],
  ]
    .map((s) => lowest(...s))
    .filter((mm) => !(mm >= 9)),
);
const screen = { x: 100, y: 50, width: 1000, height: 600 };
const panel = { x: 100, y: 50, width: 1000, height: 32 };
check("all of a screen", screen, leftOver(screen, []));
check(
  "below the top bar and beside a dock",
  { x: 170, y: 82, width: 930, height: 568 },
  leftOver(screen, [panel, { x: 100, y: 82, width: 70, height: 568 }]),
);
check(
  "a dock at the right and one at the bottom",
  { x: 100, y: 50, width: 940, height: 530 },
  leftOver(screen, [
    { x: 1040, y: 200, width: 60, height: 300 },
    { x: 300, y: 580, width: 600, height: 70 },
  ]),
);
check(
  "nothing for what is on another screen, or away from the edges",
  screen,
  leftOver(screen, [
    { x: 0, y: 50, width: 100, height: 600 },
    { x: 400, y: 200, width: 100, height: 100 },
  ]),
);

System.exit(failures ? 1 : 0);
