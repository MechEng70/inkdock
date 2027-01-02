// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Takes the pen on one part of a screen, and nothing else: never the keyboard,
// and the mouse and fingers only while the pen is near. It does not know what is
// drawn, only where the pen is.

import Clutter from "gi://Clutter";
import GLib from "gi://GLib";
import St from "gi://St";

// A pen that is near reports all the time. If it is silent for so long, it was
// taken away without a word.
const SILENCE = 1500;
// At the start nobody knows whether the pen is near already. If it is, it says
// so within this time.
const FIRST = 400;
// How often to look whether a pen that was silent moves again.
const LOOK = 100;

const { PROXIMITY_IN, PROXIMITY_OUT, MOTION, BUTTON_PRESS, BUTTON_RELEASE } =
  Clutter.EventType;

export class PenLayer {
  // `actions`:
  //   isHere(x, y)   whether the pen is where it writes
  //   isOnButtons(x, y)   whether it is over buttons that lie there
  //   down(pen), move(pen), up()   `pen` has x, y, pressure and isEraser
  //   near()         a pen has come, so what else touches the screen is a palm
  //   raise()        puts this layer above the programs
  //   safely(work, otherwise)   runs all work here, and ends all on a mistake
  constructor({ x, y, width, height }, pressure, actions) {
    this._pressure = pressure;
    this._actions = actions;
    this._isDown = false;
    this._isResting = false; // Down, but silent for too long.
    this._isPressing = false; // Down on the buttons.
    this._sprite = null; // GNOME's record of where the pen is.
    this._timer = 0; // Runs while the pen is near, until it is silent.
    this._lookTimer = 0; // Runs after that, until it moves.
    this.actor = new Clutter.Actor({
      name: "inkdock-markup-pen",
      x,
      y,
      width,
      height,
    });
    this.actor.set_cursor_type(Clutter.CursorType.NONE);
    // Shows where the pen is before it touches. It is only moved, never laid out
    // again, and is not there while the pen writes, so it costs the ink nothing.
    this._mark = new St.Widget({ opacity: 0 });
    this.actor.add_child(this._mark);
    this._filter = Clutter.Event.add_filter(null, (event, below) =>
      actions.safely(() => this._look(event, below), Clutter.EVENT_PROPAGATE),
    );
  }

  destroy() {
    const filter = this._filter;
    this._filter = 0;
    // Not from inside the filter itself.
    if (filter)
      GLib.idle_add(GLib.PRIORITY_HIGH, () => {
        Clutter.Event.remove_filter(filter);
        return GLib.SOURCE_REMOVE;
      });
    this._stopTimers();
    this._isDown = false;
    this._sprite = null;
    this.actor?.destroy();
    this.actor = null;
  }

  // Until it has gone, or was silent for a while.
  get isPenNear() {
    return this.actor?.reactive ?? false;
  }

  // `size` in points of the screen, `color` as for a stylesheet.
  setMark(size, color) {
    this._half = Math.max(size, 5) / 2 + 2;
    const side = Math.round(2 * this._half);
    this._mark.set_size(side, side);
    this._mark.style = `
      background-color: ${color};
      border: 1px solid white;
      border-radius: ${Math.ceil(this._half)}px;
      box-shadow: 0 0 1px 1px rgba(0, 0, 0, 0.6);`;
  }

  hideMark() {
    this._mark.opacity = 0;
  }

  // Every event before anything else in GNOME Shell has it. A program below has
  // got it already, unless the layer is what is under the pen.
  _look(event, below) {
    if (!this._filter) return Clutter.EVENT_PROPAGATE;
    const device = event.get_source_device();
    const isPen =
      device?.get_capabilities() & Clutter.InputCapabilities.TABLET_TOOL;
    if (!isPen) return Clutter.EVENT_PROPAGATE;
    const type = event.type();
    if (type === PROXIMITY_OUT) {
      this._release();
      this._forgetPen();
      return Clutter.EVENT_PROPAGATE;
    }
    if (type === PROXIMITY_IN) {
      // The place is not known yet. The first movement tells.
      this._forgetPen();
      this._take(below);
      return Clutter.EVENT_PROPAGATE;
    }
    const [x, y] = event.get_coords();
    if (!this._isDown && !this._actions.isHere(x, y)) {
      // The pen of another screen.
      this._release();
      return Clutter.EVENT_PROPAGATE;
    }
    this._sprite = global.stage.context
      .get_backend()
      .get_sprite(global.stage, event);
    if (
      this._isPressing ||
      (!this._isDown && !this._isResting && this._actions.isOnButtons(x, y))
    ) {
      // They lie above the layer. It stays, for when the pen leaves them. What
      // was pressed there keeps the pen until it goes up, to be moved with it.
      if (type === BUTTON_PRESS) this._isPressing = true;
      if (type === BUTTON_RELEASE) this._isPressing = false;
      this._take(below, true);
      this.hideMark();
      return Clutter.EVENT_PROPAGATE;
    }
    if (![MOTION, BUTTON_PRESS, BUTTON_RELEASE].includes(type))
      return Clutter.EVENT_PROPAGATE;
    this._take(below);
    this._report(type, event, x, y);
    return Clutter.EVENT_STOP;
  }

  _report(type, event, x, y) {
    if (type !== MOTION && event.get_button() !== 1) return;
    if (type === BUTTON_RELEASE) {
      if (this._isDown) this._actions.up();
      this._isDown = false;
      this._isResting = false;
      return;
    }
    if (type === MOTION && !this._isDown && !this._isResting) {
      this._mark.set_translation(
        x - this.actor.x - this._half,
        y - this.actor.y - this._half,
        0,
      );
      this._mark.opacity = 255;
      return;
    }
    const isEraser =
      event.get_device_tool()?.get_tool_type() ===
      Clutter.InputDeviceToolType.ERASER;
    const pen = { x, y, pressure: this._pressure(event), isEraser };
    if (type === MOTION && this._isDown) {
      this._actions.move(pen);
      return;
    }
    // Also after a rest: the pen was still there, and goes on with a new line.
    this._isDown = true;
    this._isResting = false;
    this.hideMark();
    this._actions.down(pen);
  }

  // After the layer is on the screen. A pen that is near already does not come
  // near again, and the program below would keep it.
  wait() {
    // GNOME looks for what is under the pen only among what has its place.
    this.actor.get_allocation_box();
    this._take(this.actor);
    this._heard -= (SILENCE - FIRST) * 1000;
  }

  // Puts the layer between the pen and the programs.
  _take(below, isOnButtons = false) {
    this._heard = GLib.get_monotonic_time();
    this._stopLooking();
    this._timer ||= GLib.timeout_add(GLib.PRIORITY_DEFAULT, 250, () => {
      const silence = (GLib.get_monotonic_time() - this._heard) / 1000;
      if (silence < SILENCE) return GLib.SOURCE_CONTINUE;
      this._timer = 0;
      this._release();
      this._watchPen();
      return GLib.SOURCE_REMOVE;
    });
    if (!this.actor.reactive) this._actions.near();
    this.actor.reactive = true;
    if (below === this.actor || isOnButtons) return;
    this._actions.raise();
    this._lookAgain(below);
  }

  // The pen was silent, so the mouse and fingers work again. If it only rested,
  // GNOME would now give it to the program below without asking us.
  _watchPen() {
    if (!this._sprite) return;
    const { x, y } = this._sprite.get_coords();
    this._stopLooking();
    this._lookTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, LOOK, () => {
      const now = this._sprite.get_coords();
      if (now.x === x && now.y === y) return GLib.SOURCE_CONTINUE;
      this._lookTimer = 0;
      const { REACTIVE } = Clutter.PickMode;
      this._take(global.stage.get_actor_at_pos(REACTIVE, now.x, now.y));
      return GLib.SOURCE_REMOVE;
    });
  }

  _stopLooking() {
    if (this._lookTimer) GLib.source_remove(this._lookTimer);
    this._lookTimer = 0;
  }

  _stopTimers() {
    this._stopLooking();
    if (this._timer) GLib.source_remove(this._timer);
    this._timer = 0;
  }

  // It went away or came anew.
  _forgetPen() {
    this._stopLooking();
    this._isResting = false;
    this._isPressing = false;
    this._sprite = null;
  }

  // The pen has gone, or is on another screen.
  _release() {
    this._stopTimers();
    if (this._isDown) {
      this._isDown = false;
      this._isResting = true;
      this._actions.safely(() => this._actions.up());
    }
    if (!this.actor) return;
    this.hideMark();
    this.actor.reactive = false;
  }

  // GNOME remembers what is under the pen, and would only look again with the
  // next picture. A quick tap would be over by then.
  _lookAgain(below) {
    if (!below?.reactive || below.contains(this.actor)) return;
    below.reactive = false;
    below.reactive = true;
  }
}
