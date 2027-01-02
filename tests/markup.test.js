// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

import System from "system";
import {
  matching,
  named,
  pictured,
} from "../extension/inkdock@inkdock.org/arrange.js";
import { Drawing } from "../extension/inkdock@inkdock.org/drawing.js";
import {
  customColors,
  parse,
  withChanged,
  withColor,
  withoutColor,
} from "../extension/inkdock@inkdock.org/inks.js";
import { Scale } from "../extension/inkdock@inkdock.org/scale.js";
import { whyNot } from "../extension/inkdock@inkdock.org/tested.js";
import { Touches } from "../extension/inkdock@inkdock.org/touches.js";
import { MOST, View } from "../extension/inkdock@inkdock.org/view.js";

let failures = 0;
function check(what, wanted, got) {
  const [w, g] = [JSON.stringify(wanted), JSON.stringify(got)];
  if (w === g) return console.log(`ok    ${what}`);
  console.log(`FAIL  ${what}: wanted ${w}, got ${g}`);
  failures += 1;
  return undefined;
}

const RED = [1, 0, 0];
const at = (x, y, radius = 2) => ({ x, y, radius });
function draw(drawing, ...points) {
  drawing.start(RED, false);
  for (const point of points) drawing.add(point);
  return drawing.finish();
}

const drawing = new Drawing();
check(
  "empty",
  [true, false, false],
  [drawing.isEmpty, drawing.canUndo, drawing.canRedo],
);
check("nothing to undo", null, drawing.undo());
const across = draw(drawing, at(100, 100), at(500, 100));
const down = draw(drawing, at(300, 300), at(300, 400));
check(
  "the box is around the line and its edge",
  { x: 97, y: 97, width: 406, height: 6 },
  across.box,
);
check("undo gives what to draw again", down.box, drawing.undo());
check("one line is left", 1, drawing.lines.length);
check("redo", [down.box, 2], [drawing.redo(), drawing.lines.length]);
check("nothing more to redo", null, drawing.redo());

// From one place to the next in a single step, so neither end touches.
check("the eraser beside a line", null, drawing.erase(at(200, 90), 5));
check(
  "a fast one jumps over no line",
  across.box,
  drawing.erase(at(200, 200), 5),
);
drawing.erase(at(250, 350), 5);
check("the second one too", down.box, drawing.erase(at(350, 350), 5));
drawing.finish();
check("all gone", true, drawing.isEmpty);
drawing.undo();
check("one sweep is one step", 2, drawing.lines.length);
drawing.erase(at(0, 0), 5);
drawing.finish();
drawing.erase(at(600, 200), 5);
drawing.finish();
check("two sweeps are not joined", 2, drawing.lines.length);

check("clear", { x: 97, y: 97, width: 406, height: 306 }, drawing.clear());
check("clear once more changes nothing", null, drawing.clear());
drawing.undo();
check("a wrong tap on Clear costs nothing", 2, drawing.lines.length);
draw(drawing, at(1, 1));
check("a dot is a line", 3, drawing.lines.length);
check("a new line ends Redo", false, drawing.canRedo);

drawing.start(RED, false);
drawing.add(at(5, 5));
drawing.clear();
drawing.undo();
check(
  "Clear in the middle of a line keeps it for Undo",
  4,
  drawing.lines.length,
);
drawing.start(RED, false);
check("a line without a point is none", null, drawing.finish());
for (let i = 0; i < 300; i++) draw(drawing, at(i, i));
let steps = 0;
while (drawing.canUndo) {
  drawing.undo();
  steps += 1;
}
check("200 steps back", 200, steps);

const same = new Scale(
  { x: 0, y: 0, width: 1920, height: 1200 },
  { width: 2880, height: 1800 },
);
check("points to pixels", { x: 1440, y: 900 }, same.toInk(960, 600));
check("and back", 2, same.toPen(3));
// Writing on a copy of a projector, somewhere on the main screen.
const copy = new Scale(
  { x: 480, y: 100, width: 960, height: 540 },
  { width: 3840, height: 2160 },
);
check(
  "the corners of a copy",
  [
    { x: 0, y: 0 },
    { x: 3840, y: 2160 },
  ],
  [copy.toInk(480, 100), copy.toInk(1440, 640)],
);
check(
  "beside the copy",
  [true, false, false],
  [copy.isIn(480, 100), copy.isIn(479, 300), copy.isIn(1440, 300)],
);

const zoomed = new Scale(
  { x: -960, y: -540, width: 3840, height: 2160 },
  { width: 1920, height: 1080 },
  { x: 3, y: 30, width: 1914, height: 1167 },
);
check(
  "a copy that is zoomed in: only where it can be seen",
  [true, false, false],
  [zoomed.isIn(960, 540), zoomed.isIn(1, 540), zoomed.isIn(960, 20)],
);
check(
  "and the ink is where the pen is",
  { x: 960, y: 540 },
  zoomed.toInk(960, 540),
);

// The part of the other screen that is in view, in whole points of it.
const seen = (view) => {
  const { width, height } = view.area;
  const [a, b] = [
    view.toSheet({ x: 0, y: 0 }),
    view.toSheet({ x: width, y: height }),
  ];
  return [a.x, a.y, b.x, b.y].map((n) => Math.round(n) || 0);
};
const ROOM = { width: 1000, height: 800 };
const WIDE = { width: 2000, height: 1000 };
for (const [name, sheet, wanted] of [
  ["wide", WIDE, { x: 0, y: 150, width: 1000, height: 500 }],
  [
    "upright",
    { width: 1000, height: 1600 },
    { x: 250, y: 0, width: 500, height: 800 },
  ],
  [
    "small",
    { width: 500, height: 400 },
    { x: 0, y: 0, width: 1000, height: 800 },
  ],
])
  check(
    `a ${name} screen fits, in its true shape and in the middle`,
    wanted,
    new View(ROOM, sheet).place,
  );

{
  const view = new View(ROOM, WIDE);
  const at = { x: 400, y: 380 };
  const there = view.toSheet(at);
  const good = [1.7, 2.6, 4, 2].every((zoom) => {
    view.zoomAt(at, zoom);
    const now = view.toSheet(at);
    return (
      view.zoom === zoom && Math.hypot(now.x - there.x, now.y - there.y) < 1e-6
    );
  });
  check("zooming keeps the place under the fingers", true, good);
  view.zoomAt(at, 0.2);
  const least = view.zoom;
  view.zoomAt(at, 90);
  const most = view.zoom;
  view.zoomAt(at, NaN);
  check("zoom has limits", [1, MOST, MOST], [least, most, view.zoom]);
  const steps = [];
  while (view.canShrink) {
    view.step(false);
    steps.push(view.zoom);
  }
  while (view.canGrow) {
    view.step(true);
    steps.push(view.zoom);
  }
  check("steps both ways", [3, 2, 1.5, 1, 1.5, 2, 3, 4], steps);
}
{
  const view = new View(ROOM, WIDE);
  view.zoomAt({ x: 500, y: 400 }, 2);
  view.pan(1e6, 1e6);
  check("slides up to the edge", [0, 0, 1000, 800], seen(view));
  view.pan(-1e6, -1e6);
  check("and to the other one", [1000, 200, 2000, 1000], seen(view));
  view.zoomAt({ x: 1000, y: 800 }, 1);
  check(
    "zoomed out there is nothing beside it",
    [0, 150],
    [view.place.x, view.place.y],
  );
  view.pan(100, 100);
  check("and it does not slide", [0, 150], [view.place.x, view.place.y]);
}
{
  const view = new View(ROOM, WIDE);
  view.toggleAll();
  check(
    "Show all with all in view does nothing",
    [1, false],
    [view.zoom, view.canToggle],
  );
  view.zoomAt({ x: 100, y: 200 }, 3);
  const before = seen(view);
  view.toggleAll();
  check("Show all", [1, true], [view.zoom, view.canToggle]);
  view.toggleAll();
  check("and back", before, seen(view));
  view.toggleAll();
  view.step(true);
  view.toggleAll();
  check("after looking around it shows all again", 1, view.zoom);
}

// Two fingers, 100 points apart, six points for a millimetre.
const [A, B] = [
  [100, 0],
  [200, 0],
];
const point = ([x, y]) => ({ x, y });
const two = (later = 0, isPenNear = false) => {
  const touches = new Touches(6);
  touches.begin(1, point(A), 0, isPenNear);
  touches.begin(2, point(B), later, false);
  return touches;
};
// Moves them there in small steps. Gives the whole way and the whole zoom.
function go(touches, a, b, from = [A, B]) {
  let [x, y, zoom] = [0, 0, 1];
  for (let i = 1; i <= 50; i++)
    for (const [id, start, to] of [
      [1, from[0], a],
      [2, from[1], b],
    ]) {
      const [px, py] = [0, 1].map(
        (k) => start[k] + ((to[k] - start[k]) * i) / 50,
      );
      const step = touches.moved(id, { x: px, y: py });
      if (!step) continue;
      [x, y, zoom] = [x + step.dx, y + step.dy, zoom * step.grown];
    }
  return { x, y, zoom };
}
const NOTHING = { x: 0, y: 0, zoom: 1 };
{
  const { x, zoom } = go(two(100), [220, 0], [320, 0]);
  check(
    "two fingers slide after a few millimetres",
    [true, 1],
    [Math.abs(x - 100) < 5, zoom],
  );
}
for (const [name, a, b, least, most] of [
  ["apart", [0, 0], [300, 0], 1.9, 2.4],
  ["together", [130, 0], [170, 0], 0.5, 0.75],
  ["apart and turning a little", [20, 40], [280, -40], 1.7, 2.2],
]) {
  const { x, y, zoom } = go(two(), a, b);
  check(
    `two fingers zoom ${name}`,
    [true, true],
    [zoom > least && zoom < most, Math.hypot(x, y) < 3],
  );
}
{
  const touches = two();
  const first = go(touches, [200, 0], [320, 0]);
  const then = go(
    touches,
    [250, 0],
    [570, 0],
    [
      [200, 0],
      [320, 0],
    ],
  );
  check(
    "a slide can turn into a zoom",
    [1, true],
    [first.zoom, then.zoom > 1.8 && then.x > 140],
  );
}
const APART = [
  [0, 0],
  [300, 0],
];
check("a palm: the pen is near", NOTHING, go(two(0, true), ...APART));
check("a palm: one after the other", NOTHING, go(two(900), ...APART));
check("a palm that rests, and one finger", NOTHING, go(two(100), A, [400, 30]));
{
  const touches = two();
  touches.begin(3, { x: 50, y: 50 }, 0, false);
  check("a palm: three places", NOTHING, go(touches, ...APART));
}
{
  const touches = new Touches(6);
  touches.begin(1, point(A), 0, false);
  check("one finger alone does nothing", NOTHING, go(touches, [300, 0], B));
}
{
  const touches = two();
  const early = touches.penCame();
  touches.end(1);
  touches.end(2);
  touches.begin(1, point(A), 1000, false);
  touches.begin(2, point(B), 1000, false);
  const { zoom } = go(touches, ...APART);
  touches.end(1);
  check(
    "the pen comes: what a palm did is taken back, once",
    [false, true, true, false],
    [early, zoom > 1.9, touches.penCame(), touches.penCame()],
  );
  touches.end(2);
  touches.begin(1, point(A), 2000, false);
  touches.begin(2, point(B), 2000, false);
  check(
    "and the next fingers count again",
    true,
    go(touches, ...APART).zoom > 1.9,
  );
  touches.end(1);
  touches.end(2);
  check(
    "lifted before the pen came, they were fingers",
    false,
    touches.penCame(),
  );
}

// The screens: a laptop with two of the same kind above it, and one of another.
{
  const place = (x, y, width = 1920, height = 1080) => ({
    ...{ x, y, width, height },
  });
  const [a, b] = [
    { id: "DP-1|ACME|Wide|1", name: "ACME", place: place(1920, 0) },
    { id: "DP-2|ACME|Wide|2", name: "ACME", place: place(0, 0) },
  ];
  const own = { id: "main", name: "Main screen", place: place(0, 1080) };
  const names = (...screens) => named(screens).map((s) => s.name);
  check(
    "two of a kind get their side",
    ["Main screen", "ACME (right)", "ACME (left)"],
    names(own, a, b),
  );
  check(
    "above each other",
    ["ACME (bottom)", "ACME (top)"],
    names({ ...a, place: place(0, 1080) }, b),
  );
  check(
    "three get a number, from the left",
    ["ACME (2)", "ACME (1)", "ACME (3)"],
    names(a, b, { ...a, id: "3", place: place(3840, 0) }),
  );

  const room = { width: 400, height: 200 };
  const flat = pictured([place(-1920, -1080), place(0, -1080)], room, 4);
  check(
    "side by side, in the middle, with a gap",
    [
      { x: 2, y: 46, width: 196, height: 109 },
      { x: 202, y: 46, width: 196, height: 109 },
    ],
    flat,
  );
  const high = pictured([place(0, 0, 1080, 1920)], room, 4)[0];
  check(
    "an upright one keeps its shape and fits",
    [true, true],
    [
      Math.abs((high.width + 4) / (high.height + 4) - 9 / 16) < 0.01,
      high.y >= 0 && high.y + high.height <= 200,
    ],
  );

  const id = (wanted, ...screens) => matching(wanted, screens)?.id ?? null;
  check("the last one again", a.id, id(a.id, own, a, b));
  check("behind another plug", a.id, id("HDMI-1|ACME|Wide|1", own, a, b));
  check(
    "not if two have the same name and number",
    null,
    id(
      "DP-3|ACME|Wide|0",
      { ...a, id: "DP-1|ACME|Wide|0" },
      { ...b, id: "DP-2|ACME|Wide|0" },
    ),
  );
  check(
    "not if there were two of its kind before",
    null,
    matching(
      "DP-1|ACME|Wide|0",
      [own, { ...b, id: "DP-2|ACME|Wide|0" }],
      [
        { ...a, id: "DP-1|ACME|Wide|0" },
        { ...b, id: "DP-2|ACME|Wide|0" },
      ],
    ),
  );
  check("the main one", "main", id("main", own, a));
  check("one that is not there", null, id(b.id, own, a));
  check("never chosen", null, id("", own, a));
}

{
  const [room, sheet] = [
    { width: 1912, height: 1168 },
    { width: 1920, height: 1080 },
  ];
  const view = new View(room, sheet);
  check("a view for the same screens", true, view.fits(room, sheet));
  check(
    "not for another size",
    [false, false],
    [
      view.fits(room, { width: 960, height: 540 }),
      view.fits({ width: 1272, height: 768 }, sheet),
    ],
  );
}

check("a color", [1, 0, 0.2], parse("#ff0033"));
check("no color", [null, null], [parse("red"), parse("#ff00330")]);
const EIGHT = [1, 2, 3, 4, 5, 6, 7, 8].map((n) => `#00000${n}`);
check(
  "custom colors, each once, at most eight",
  ["#8000ff", "#00c0c0", ...EIGHT.slice(0, 6)],
  customColors(
    `[colors]\nrecent=#8000FF;#00c0c0;nonsense;#8000ff;${EIGHT.join(";")};\n`,
  ),
);
check(
  "no list is something else than an empty one",
  [null, []],
  [customColors(""), customColors("[colors]\nrecent=\n")],
);
{
  let colors = [];
  for (const color of EIGHT.slice(0, 5))
    ({ colors } = withColor(colors, color));
  const again = withColor(colors, EIGHT[1]);
  check(
    "five colors, and the second again: all five in their places",
    [EIGHT.slice(0, 5), "there"],
    [again.colors, again.outcome],
  );
  check(
    "a ninth replaces none",
    { colors: EIGHT, outcome: "full" },
    withColor(EIGHT, "#ffffff"),
  );
  check(
    "a changed one keeps the place, also if all are used",
    {
      colors: ["#ffffff", ...EIGHT.slice(1)],
      outcome: "done",
      instead: "#ffffff",
    },
    withChanged(EIGHT, EIGHT[0], "#ffffff"),
  );
  check(
    "not to one that is there",
    { colors: EIGHT, outcome: "there" },
    withChanged(EIGHT, EIGHT[0], EIGHT[4]),
  );
  check(
    "one that is gone meanwhile: the new one is added",
    ["#000001", "#ffffff"],
    withChanged(["#000001"], "#000002", "#ffffff").colors,
  );
  const less = withoutColor(EIGHT, EIGHT[2]);
  check(
    "the later ones move up",
    [...EIGHT.slice(0, 2), ...EIGHT.slice(3)],
    less.colors,
  );
  check("and back", EIGHT, withColor(less.colors, EIGHT[2], 2).colors);
  check("gone already", "gone", withoutColor(less.colors, EIGHT[2]).outcome);
}

check("GNOME 51", ["", ""], [whyNot("51.2"), whyNot("51.beta")]);
check(
  "another GNOME",
  "Markup is off. It was not tested with GNOME 52 yet.",
  whyNot("52.0"),
);

System.exit(failures ? 1 : 0);
