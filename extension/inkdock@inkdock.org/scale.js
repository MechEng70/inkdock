// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Between the place where the pen writes and the screen that shows the ink. No
// GNOME here, so it can be tested alone.
//
// Usually both are the same screen. For writing on a copy of another screen only
// `area` is another one: ink always belongs to the screen that shows it.

const isInside = (x, y, box) =>
  x >= box.x && y >= box.y && x < box.x + box.width && y < box.y + box.height;

export class Scale {
  // `area` is where all of that screen is for the pen, in GNOME's points. `size`
  // is that of the screen that shows the ink, in its real pixels. `room` is the
  // part of `area` that is in view, if a copy is zoomed in.
  constructor(area, size, room = area) {
    this.area = area;
    this.size = size;
    this.room = room;
  }

  // Whether the pen is where it can write.
  isIn(x, y) {
    return isInside(x, y, this.area) && isInside(x, y, this.room);
  }

  // The place of the ink for a place of the pen.
  toInk(x, y) {
    const { area, size } = this;
    return {
      x: ((x - area.x) * size.width) / area.width,
      y: ((y - area.y) * size.height) / area.height,
    };
  }

  // How many points of the pen's screen a length in ink pixels is.
  toPen(length) {
    return (length * this.area.width) / this.size.width;
  }
}
