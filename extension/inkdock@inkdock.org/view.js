// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// What part of another screen its copy shows, and how large. The same rules as
// in crates/ink-core/src/view.rs for the sketch pad, with two differences. 100
// percent is the whole screen, so nothing is smaller than that. And there is
// nothing beside a screen, so its edge never comes into the middle of the copy.
// No GNOME here, so it can be tested alone.

export const LEAST = 1;
export const MOST = 4;
// Where the buttons for smaller and larger stop.
const STEPS = [1, 1.5, 2, 3, 4];
// Closer than this is the same zoom.
const SAME = 0.001;

const clamp = (value, least, most) => Math.min(Math.max(value, least), most);

export class View {
  // `area` is the room for the copy and `sheet` the other screen, each with a
  // width and a height in GNOME's points.
  constructor(area, sheet) {
    this.area = area;
    this.sheet = sheet;
    this.zoom = 1;
    // Where the corner of the other screen is, from the corner of the room.
    this.shift = { x: 0, y: 0 };
    // While all is shown because that was asked for: what was in view before.
    this._before = null;
    this._hold();
  }

  // Whether it was made for these sizes. With others the ink would be drawn
  // beside the pen.
  fits(area, sheet) {
    return [
      [this.area, area],
      [this.sheet, sheet],
    ].every(([a, b]) => a.width === b.width && a.height === b.height);
  }

  // Points of this screen for one point of the other one.
  get scale() {
    const { area, sheet } = this;
    const fits = Math.min(area.width / sheet.width, area.height / sheet.height);
    return fits * this.zoom;
  }

  get canShrink() {
    return this.zoom > LEAST + SAME;
  }

  get canGrow() {
    return this.zoom < MOST - SAME;
  }

  // Whether Show all has something to do: there or back.
  get canToggle() {
    return this.canShrink || this._before !== null;
  }

  // Where the other screen is in the room, also what is outside of it.
  get place() {
    const { scale, sheet, shift } = this;
    return {
      ...shift,
      width: sheet.width * scale,
      height: sheet.height * scale,
    };
  }

  toSheet({ x, y }) {
    const { scale, shift } = this;
    return { x: (x - shift.x) / scale, y: (y - shift.y) / scale };
  }

  // Zooms, and keeps what is at this place there.
  zoomAt(at, zoom) {
    if (!Number.isFinite(zoom)) return;
    const there = this.toSheet(at);
    this._before = null;
    this.zoom = clamp(zoom, LEAST, MOST);
    const { scale } = this;
    this.shift = { x: at.x - there.x * scale, y: at.y - there.y * scale };
    this._hold();
  }

  // The next step smaller or larger, around the middle.
  step(isLarger) {
    const next = isLarger
      ? STEPS.find((s) => s > this.zoom + SAME)
      : STEPS.findLast((s) => s < this.zoom - SAME);
    if (next) this.zoomAt(this._middle, next);
  }

  // Zooms to 100 percent.
  whole() {
    this.zoomAt(this._middle, 1);
  }

  // Up to the edge of the other screen.
  pan(dx, dy) {
    this._before = null;
    this.shift = { x: this.shift.x + dx, y: this.shift.y + dy };
    this._hold();
  }

  // Shows all, or goes back to what was in view before that.
  toggleAll() {
    const { zoom, shift, _before: before } = this;
    if (before) {
      this.zoom = before.zoom;
      this.shift = before.shift;
      this._before = null;
    } else if (this.canShrink) {
      this.zoomAt(this._middle, 1);
      this._before = { zoom, shift };
    }
  }

  // To take back what a palm has done.
  save() {
    return { zoom: this.zoom, shift: this.shift, _before: this._before };
  }

  restore(saved) {
    Object.assign(this, saved);
  }

  get _middle() {
    return { x: this.area.width / 2, y: this.area.height / 2 };
  }

  // Where there is less than room for it, it is in the middle.
  _hold() {
    const { area, place } = this;
    const one = (shift, size, room) =>
      size <= room ? (room - size) / 2 : clamp(shift, room - size, 0);
    this.shift = {
      x: one(place.x, place.width, area.width),
      y: one(place.y, place.height, area.height),
    };
  }
}
