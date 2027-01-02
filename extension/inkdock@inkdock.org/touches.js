// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Tells two fingers that move the view from a resting palm. The same rules and
// numbers as in crates/sign-app/src/touches.rs for the sketch pad: a pen near the
// screen means that whatever else touches it is a palm. If the pen turns up while
// fingers move the view, that was a palm too, and all of it is taken back. No
// GNOME here, so it can be tested alone.

// How far fingers must go before they do anything, in millimetres.
const START = 3;
// Fingers that slide side by side never keep exactly the same distance. Only more
// than this zooms, in millimetres.
const LOOSE = 6;
// Two fingers come down together, in milliseconds.
const TOGETHER = 400;

const gap = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);

export class Touches {
  // `perMm` is how many points a millimetre of the touched screen has.
  constructor(perMm) {
    this._perMm = perMm;
    this._fingers = [];
    this._doing = null; // "sliding" or "pinching", once it is clear.
    this._first = 0; // How far apart they were when that began.
    this._hasMoved = false;
    this._isSpoiled = false; // Nothing counts until every finger is up.
  }

  begin(id, at, now, isPenNear) {
    const [first] = this._fingers;
    const isLate = first !== undefined && now - first.began > TOGETHER;
    if (isPenNear || isLate || this._fingers.length === 2)
      this._isSpoiled = true;
    this._fingers.push({ id, at, start: at, began: now });
    // Both have to show what they do.
    this._doing = null;
    for (const finger of this._fingers) finger.start = finger.at;
  }

  // Gives what to do, or null: how far to slide, how much larger everything gets
  // around the middle of the fingers, and whether it is the first since they came
  // down.
  moved(id, at) {
    const finger = this._fingers.find((f) => f.id === id);
    if (!finger) return null;
    const before = this._spread();
    finger.at = at;
    if (this._isSpoiled || this._fingers.length !== 2) return null;
    const { middle, apart } = this._spread();
    if (!this._doing) {
      // From here, so that it does not start with a jump.
      this._doing = this._start(apart);
      this._first = apart;
      return null;
    }
    const zooms = this._doing === "pinching" && before.apart > 0 && apart > 0;
    if (Math.abs(apart - this._first) > LOOSE * this._perMm)
      this._doing = "pinching";
    const isFirst = !this._hasMoved;
    this._hasMoved = true;
    return {
      dx: middle.x - before.middle.x,
      dy: middle.y - before.middle.y,
      grown: zooms ? apart / before.apart : 1,
      around: middle,
      isFirst,
    };
  }

  end(id) {
    this._fingers = this._fingers.filter((f) => f.id !== id);
    this._doing = null;
    this._isSpoiled = this._fingers.length > 0;
    // While one of them is still there, it can turn out to be a palm.
    this._hasMoved &&= this._isSpoiled;
  }

  // A pen is there, so this was a palm. Returns true if it has moved the view,
  // which is to be taken back.
  penCame() {
    const { _hasMoved: hasMoved } = this;
    this._isSpoiled = this._fingers.length > 0;
    this._doing = null;
    this._hasMoved = false;
    return hasMoved;
  }

  _spread() {
    const [a, b = a] = this._fingers.map((f) => f.at);
    return {
      middle: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 },
      apart: gap(a, b),
    };
  }

  // Both fingers have gone far enough, and in about the same direction or about
  // the opposite one.
  _start(apart) {
    const far = START * this._perMm;
    const [a, b] = this._fingers.map(({ at, start }) => ({
      x: at.x - start.x,
      y: at.y - start.y,
      far: gap(at, start),
    }));
    if (a.far < far || b.far < far) return null;
    // 1 is the same direction, -1 the opposite one.
    const alike = (a.x * b.x + a.y * b.y) / (a.far * b.far);
    if (alike > 0.7) return "sliding";
    const first = gap(this._fingers[0].start, this._fingers[1].start);
    return alike < -0.5 && Math.abs(apart - first) >= far ? "pinching" : null;
  }
}
