// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The lines of Markup, with undo and an eraser. They are in memory only. No
// GNOME here, so it can be tested alone.
//
// Places are real pixels of the screen that shows the ink, whichever screen the
// pen is on.

import { overlap } from "./geometry.js";

const MAX_HISTORY = 200; // Steps back, as in the sketch pad.

const union = (a, b) => {
  if (!a || !b) return a ?? b;
  const x = Math.min(a.x, b.x);
  const y = Math.min(a.y, b.y);
  return {
    x,
    y,
    width: Math.max(a.x + a.width, b.x + b.width) - x,
    height: Math.max(a.y + a.height, b.y + b.height) - y,
  };
};

// The whole pixels around a piece from one point to the next, with its soft edge.
export function around(from, to) {
  const reach = Math.max(from.radius, to.radius) + 1;
  const x = Math.floor(Math.min(from.x, to.x) - reach);
  const y = Math.floor(Math.min(from.y, to.y) - reach);
  return {
    x,
    y,
    width: Math.ceil(Math.max(from.x, to.x) + reach) - x,
    height: Math.ceil(Math.max(from.y, to.y) + reach) - y,
  };
}

// How far apart two pieces are at the nearest point.
function gap(a, b, c, d) {
  const cross = (o, p, q) =>
    (p.x - o.x) * (q.y - o.y) - (p.y - o.y) * (q.x - o.x);
  const isCrossing =
    cross(a, b, c) * cross(a, b, d) < 0 && cross(c, d, a) * cross(c, d, b) < 0;
  if (isCrossing) return 0;
  const toPiece = (p, from, to) => {
    const [dx, dy] = [to.x - from.x, to.y - from.y];
    const length = dx * dx + dy * dy;
    const part = length
      ? ((p.x - from.x) * dx + (p.y - from.y) * dy) / length
      : 0;
    const t = Math.min(Math.max(part, 0), 1);
    return Math.hypot(p.x - from.x - t * dx, p.y - from.y - t * dy);
  };
  return Math.min(
    toPiece(a, c, d),
    toPiece(b, c, d),
    toPiece(c, a, b),
    toPiece(d, a, b),
  );
}

// `color` is red, green and blue from 0 to 1. A see-through line is one of the
// highlighter. `points` are { x, y, radius }.
class Line {
  constructor(color, isSeeThrough) {
    this.color = color;
    this.isSeeThrough = isSeeThrough;
    this.points = [];
    this.box = null;
  }

  // Returns the piece that is new, with the point before it. That is the same one
  // after the first point, which was drawn alone.
  add(point) {
    const from = this.points.at(-1) ?? point;
    const before = this.points.at(-2) ?? this.points.at(-1) ?? null;
    this.points.push(point);
    const box = around(from, point);
    this.box = union(this.box, box);
    return { before, from, to: point, box };
  }

  // Whether an eraser that goes from one place to the next touches it.
  isHit(from, to, radius) {
    const sweep = around({ ...from, radius }, { ...to, radius });
    if (!overlap(sweep, this.box)) return false;
    return this.points.some((point, i) => {
      const before = this.points[Math.max(i - 1, 0)];
      const reach = radius + Math.max(before.radius, point.radius);
      return gap(from, to, before, point) <= reach;
    });
  }
}

export class Drawing {
  constructor() {
    this.lines = [];
    this.live = null;
    this._past = [];
    this._future = [];
    this._sweep = null;
  }

  get isEmpty() {
    return this.lines.length === 0 && !this.live;
  }

  get canUndo() {
    return this._past.length > 0 || this.live !== null;
  }

  get canRedo() {
    return this._future.length > 0;
  }

  // The pen comes down.
  start(color, isSeeThrough) {
    this.finish();
    this.live = new Line(color, isSeeThrough);
  }

  add(point) {
    return this.live.add(point);
  }

  // The pen goes up. Returns the finished line, or null.
  finish() {
    const line = this.live;
    this.live = null;
    this._sweep = null;
    if (!line?.box) return null;
    this._change([...this.lines, line]);
    return line;
  }

  // Takes away whole lines. From coming down to going up is one step for Undo.
  // Returns what has to be drawn again, or null.
  erase(at, radius) {
    const { from, hasChanged } = this._sweep ?? { from: at, hasChanged: false };
    const hit = this.lines.filter((line) => line.isHit(from, at, radius));
    this._sweep = { from: at, hasChanged: hasChanged || hit.length > 0 };
    if (hit.length === 0) return null;
    const rest = this.lines.filter((line) => !hit.includes(line));
    if (hasChanged) this.lines = rest;
    else this._change(rest);
    return hit.reduce((box, line) => union(box, line.box), null);
  }

  // These three also return what has to be drawn again, or null.
  clear() {
    this.finish();
    if (this.lines.length === 0) return null;
    const before = this.lines;
    this._change([]);
    return this._difference(before);
  }

  undo() {
    this.finish();
    return this._go(this._past, this._future);
  }

  redo() {
    this.finish();
    return this._go(this._future, this._past);
  }

  _change(lines) {
    this._past.push(this.lines);
    if (this._past.length > MAX_HISTORY) this._past.shift();
    this._future = [];
    this.lines = lines;
  }

  _go(from, to) {
    if (from.length === 0) return null;
    const before = this.lines;
    to.push(before);
    this.lines = from.pop();
    return this._difference(before);
  }

  _difference(before) {
    const [old, now] = [new Set(before), new Set(this.lines)];
    return [...before, ...this.lines]
      .filter((line) => !old.has(line) || !now.has(line))
      .reduce((box, line) => union(box, line.box), null);
  }
}
