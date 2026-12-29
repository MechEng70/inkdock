// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Tests the parts of the extension that need no GNOME. Run by
// tests/extension-units.test.sh.

import GLib from "gi://GLib";
import System from "system";
import { BUTTONS, rows } from "../extension/inkdock@inkdock.org/buttons.js";
import {
  nearestFree,
  overlap,
} from "../extension/inkdock@inkdock.org/geometry.js";
import {
  isNewer,
  isWaiting,
} from "../extension/inkdock@inkdock.org/version.js";
import { versionInfo } from "../extension/inkdock@inkdock.org/report.js";
import { PenWatch, isTap } from "../extension/inkdock@inkdock.org/pen.js";

let failures = 0;

function check(what, wanted, got) {
  const [a, b] = [wanted, got].map((v) => JSON.stringify(v));
  if (a !== b) failures += 1;
  console.log(
    a === b ? `ok    ${what}` : `FAIL  ${what}: wanted ${a}, got ${b}`,
  );
}

const ids = (hidden) => rows(hidden).map((r) => r.ids.join(" "));
check(
  "all buttons",
  ["sign sketch", "number-pad", "camera mic", "brightness", "screen"],
  ids([]),
);
check(
  "no gaps",
  ["sketch number-pad", "mic", "screen"],
  ids(["sign", "camera", "brightness"]),
);
check("none", [], ids(BUTTONS.map((b) => b.id)));
check("an unknown name does no harm", ids([]), ids(["windows"]));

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

const waiting = (v, loaded) =>
  isWaiting(JSON.stringify({ "version-name": v }), loaded);
const order = [
  "0.1.1",
  "0.2.0 beta 1",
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
check("a half-written file", false, isWaiting('{"vers', "0.2.0"));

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

System.exit(failures ? 1 : 0);
