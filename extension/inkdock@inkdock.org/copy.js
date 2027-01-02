// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// A live copy of another screen, as large as the laptop's main screen. The pen
// writes on it, and two fingers zoom and slide it. It takes nothing away from the
// programs below, it only lies over them.
//
// It shows all of GNOME Shell there, so also the top bar, a dock and messages,
// and not only the windows. That can't end in a copy of the copy, because it lies
// beside `Main.uiGroup` and not in it. The same is true for the ink, so the pen
// does not make GNOME draw the whole copy again, only the place where it writes.

import Clutter from "gi://Clutter";
import Cogl from "gi://Cogl";
import GObject from "gi://GObject";
import Graphene from "gi://Graphene";
import St from "gi://St";
import * as Main from "resource:///org/gnome/shell/ui/main.js";
import { Pointer } from "./pointer.js";
import { Scale } from "./scale.js";
import { Touches } from "./touches.js";
import { View } from "./view.js";

const FRAME = 4;
const STRIP = 28; // The name above the copy.
const BLUE = new Cogl.Color({ red: 28, green: 95, blue: 214, alpha: 255 });
const BLACK = new Cogl.Color({ alpha: 255 });

// Everything GNOME draws. Says that it draws only the part that can be seen.
// Otherwise GNOME would draw all screens again for every change on one of them.
const Everything = GObject.registerClass(
  class InkDockEverything extends Clutter.Clone {
    // `part` is { x, y, width, height } on the whole desktop.
    show_part(part) {
      this._part = part;
      // This also makes GNOME ask for it again.
      this.set_clip(part.x, part.y, part.width, part.height);
    }

    vfunc_get_paint_volume(volume) {
      if (!this._part) return false;
      const { x, y, width, height } = this._part;
      volume.set_origin(new Graphene.Point3D({ x, y, z: 0 }));
      volume.set_width(width);
      volume.set_height(height);
      return true;
    }
  },
);

export class Copy {
  // `here` is the place of the main screen and `there` that of the other one.
  // `view` is a View or null for a new one. `perMm` is how many points of the
  // main screen a millimetre has. `actions`: moved() when fingers have changed
  // the view, isPenNear(), and safely(work, otherwise) runs all work here.
  constructor({ here, there, name, view, perMm, actions }) {
    this._there = there;
    this._actions = actions;
    this._room = {
      x: here.x + FRAME,
      y: here.y + STRIP,
      width: here.width - 2 * FRAME,
      height: here.height - STRIP - FRAME,
    };
    this.view = view?.fits(this._room, there)
      ? view
      : new View(this._room, there);
    this._touches = new Touches(perMm);
    // Nobody should press what cannot be seen, so it takes the mouse and fingers.
    this.actor = new Clutter.Actor({
      ...{ x: here.x, y: here.y, width: here.width, height: here.height },
      name: "inkdock-markup-copy",
      background_color: BLUE,
      clip_to_allocation: true,
      reactive: true,
    });
    this.actor.add_child(
      new St.Label({
        name: "inkdock-markup-copy-name",
        text: `Copy of ${name}`,
        style: "color: #ffffff; font-size: 11pt; font-weight: bold;",
        x: 2 * FRAME,
        y: 3,
      }),
    );
    const room = new Clutter.Actor({
      x: FRAME,
      y: STRIP,
      width: this._room.width,
      height: this._room.height,
      background_color: BLACK,
      clip_to_allocation: true,
    });
    this.actor.add_child(room);
    this._screen = new Clutter.Actor({
      name: "inkdock-markup-copy-screen",
      width: there.width,
      height: there.height,
      clip_to_allocation: true,
    });
    room.add_child(this._screen);
    this._everything = new Everything({
      source: Main.uiGroup,
      x: -there.x,
      y: -there.y,
    });
    this._everything.show_part(there);
    this._screen.add_child(this._everything);
    this._pointer = new Pointer(there);
    this._screen.add_child(this._pointer.actor);
    this.actor.connect("touch-event", (_, event) =>
      actions.safely(() => this._touch(event), Clutter.EVENT_STOP),
    );
    this.show();
  }

  // The ink, below the mouse.
  add(ink) {
    this._screen.insert_child_above(ink, this._everything);
  }

  // Between the pen on the copy and the ink on the other screen.
  scale(size) {
    const { x, y, width, height } = this.view.place;
    const area = { x: this._room.x + x, y: this._room.y + y, width, height };
    return new Scale(area, size, this._room);
  }

  // After the view has changed.
  show() {
    const { x, y, width, height } = this.view.place;
    const { scale } = this.view;
    this._screen.set_position(x, y);
    this._screen.set_scale(scale, scale);
    const [left, top] = [Math.max(-x, 0), Math.max(-y, 0)];
    const there = this._there;
    this._everything.show_part({
      x: there.x + left / scale,
      y: there.y + top / scale,
      width: (Math.min(x + width, this._room.width) - Math.max(x, 0)) / scale,
      height:
        (Math.min(y + height, this._room.height) - Math.max(y, 0)) / scale,
    });
  }

  // A pen is near, so what touches the screen is a palm.
  penCame() {
    if (!this._touches.penCame() || !this._saved) return;
    this.view.restore(this._saved);
    this._actions.moved();
  }

  _touch(event) {
    const id = event.get_event_sequence().get_slot();
    const [x, y] = event.get_coords();
    const at = { x: x - this._room.x, y: y - this._room.y };
    const { TOUCH_BEGIN, TOUCH_UPDATE } = Clutter.EventType;
    switch (event.type()) {
      case TOUCH_BEGIN:
        this._touches.begin(
          id,
          at,
          event.get_time(),
          this._actions.isPenNear(),
        );
        break;
      case TOUCH_UPDATE: {
        const step = this._touches.moved(id, at);
        if (step) this._move(step);
        break;
      }
      default: // Up, or GNOME needs it for something of its own.
        this._touches.end(id);
    }
    return Clutter.EVENT_STOP;
  }

  _move({ dx, dy, grown, around, isFirst }) {
    if (isFirst) this._saved = this.view.save();
    this.view.pan(dx, dy);
    if (grown !== 1) this.view.zoomAt(around, this.view.zoom * grown);
    this._actions.moved();
  }
}
