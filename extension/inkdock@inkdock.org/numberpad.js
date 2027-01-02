// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// A number pad that types into whichever program has the keyboard. It is a part
// of the shell and not a window, so using it never takes the keyboard away.
//
// Nothing that is typed is stored or logged here.

import Clutter from "gi://Clutter";
import Gio from "gi://Gio";
import GLib from "gi://GLib";
import Pango from "gi://Pango";
import St from "gi://St";
import * as Main from "resource:///org/gnome/shell/ui/main.js";
import { inside, nearestFree } from "./geometry.js";

const GAP = 6;
// The largest text in pixels for each number size, and how much larger the sign
// of backspace is. Normal has the size of the stylesheet.
const NUMBERS = {
  large: { text: 40, icon: 1.3 },
  "very-large": { text: 56, icon: 1.6 },
};
// What a key has for its text, also while it is down in the highest look and
// with very round corners.
const ROOM = { width: 74, height: 68 };
const ICON = 32;

// Enough for clearing a long line. Only matters if the end of a touch is lost.
const LONGEST_REPEAT = 15000;

// GNOME's own virtual keyboard, as its on-screen keyboard uses it. Made early,
// because programs miss the first key of a keyboard that has only just come.
export class Typist {
  constructor() {
    this._device = global.stage.context
      .get_backend()
      .get_default_seat()
      .create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
  }

  // Pressed and let go at once, so no key can ever stay down.
  type(key) {
    const now = GLib.get_monotonic_time();
    this._device.notify_keyval(now, key, Clutter.KeyState.PRESSED);
    this._device.notify_keyval(now, key, Clutter.KeyState.RELEASED);
  }

  destroy() {
    this._device = null;
  }
}

// The keys of the main keyboard. Num Lock does not change those.
const digit = (n) => ({ text: `${n}`, key: Clutter[`KEY_${n}`] });
const LOW_FIRST = [
  [1, 2, 3],
  [4, 5, 6],
  [7, 8, 9],
];
const LAST_ROW = [
  { text: ".", name: "Decimal point", key: Clutter.KEY_period },
  digit(0),
  {
    icon: "edit-clear-symbolic",
    name: "Backspace",
    key: Clutter.KEY_BackSpace,
    repeats: true,
  },
];
const SIDE = [
  { text: "-", name: "Minus", key: Clutter.KEY_minus },
  { text: "Tab", key: Clutter.KEY_Tab },
  { text: "Enter", key: Clutter.KEY_Return, rows: 2 },
];

export class NumberPad {
  // `actions`: type(key), close(), change() to the other screen, and moved(x, y)
  // after the user has moved it, counted from the corner of its screen.
  constructor(actions, isHighFirst) {
    this._actions = actions;
    this._keyboard = new Gio.Settings({
      schema_id: "org.gnome.desktop.peripherals.keyboard",
    });
    this._timer = 0;
    this.actor = new St.BoxLayout({
      name: "inkdock-pad",
      style_class: "inkdock-pad",
      orientation: Clutter.Orientation.VERTICAL,
      reactive: true,
    });
    this.actor.add_child(this._makeTop());
    this._keys = new St.Widget({ layout_manager: new Clutter.GridLayout() });
    this._setGaps(1);
    this.actor.add_child(this._keys);
    this.setOrder(isHighFirst);
    // However it goes away, nothing keeps repeating.
    this.actor.connect("notify::mapped", () => {
      if (!this.actor.mapped) this._stop();
    });
    this.actor.connect("destroy", () => {
      this._stop();
      this.actor = null;
    });
  }

  destroy() {
    this.actor?.destroy();
  }

  _setGaps(scale) {
    const grid = this._keys.layout_manager;
    grid.column_spacing = grid.row_spacing = Math.round(GAP * scale);
  }

  _makeTop() {
    const top = new St.BoxLayout({ style_class: "inkdock-pad-top" });
    const handle = new St.Label({
      name: "inkdock-pad-move",
      style_class: "inkdock-pad-handle",
      text: "Move",
      reactive: true,
      x_expand: true,
    });
    const pan = new Clutter.PanGesture({ max_n_points: 1 });
    pan.set_begin_threshold(0);
    pan.connect("recognize", () => {
      this._start = [this.actor.x, this.actor.y];
    });
    pan.connect("pan-update", () => {
      const delta = pan.get_accumulated_delta_abs();
      const at = inside(
        {
          x: this._start[0] + delta.get_x(),
          y: this._start[1] + delta.get_y(),
          width: this.actor.width,
          height: this.actor.height,
        },
        this._room,
      );
      this.actor.set_position(Math.round(at.x), Math.round(at.y));
    });
    for (const how of ["end", "cancel"])
      pan.connect(how, () => {
        if (!this._start || !this.actor) return;
        this._start = null;
        const { x, y } = this.actor;
        this._actions.moved(x - this._screen.x, y - this._screen.y);
      });
    handle.add_action(pan);
    top.add_child(handle);
    this._change = new St.Button({
      name: "inkdock-pad-change",
      style_class: "inkdock-pad-small",
    });
    this._change.connect("clicked", () => this._actions.change());
    top.add_child(this._change);
    const close = new St.Button({
      name: "inkdock-pad-close",
      style_class: "inkdock-pad-small",
      child: new St.Icon({ icon_name: "window-close-symbolic" }),
      accessible_name: "Close the number pad",
    });
    close.connect("clicked", () => this._actions.close());
    top.add_child(close);
    return top;
  }

  setOrder(isHighFirst) {
    this._stop();
    this._keys.destroy_all_children();
    const digits = isHighFirst ? LOW_FIRST.toReversed() : LOW_FIRST;
    const rows = [...digits.map((row) => row.map(digit)), LAST_ROW];
    const grid = this._keys.layout_manager;
    rows.forEach((row, y) =>
      row.forEach((key, x) => grid.attach(this._makeKey(key), x, y, 1, 1)),
    );
    let y = 0;
    for (const key of SIDE) {
      grid.attach(this._makeKey(key), 3, y, 1, key.rows ?? 1);
      y += key.rows ?? 1;
    }
  }

  _makeKey({ text, icon, name, key, repeats }) {
    const actor = new St.Bin({
      name: `inkdock-key-${(name ?? text).toLowerCase().replaceAll(" ", "-")}`,
      style_class: "inkdock-key",
      reactive: true,
      track_hover: true,
      x_expand: true,
      y_expand: true,
      accessible_name: name ?? text,
      child: icon ? new St.Icon({ icon_name: icon }) : new St.Label({ text }),
    });
    // With no threshold it starts as soon as the key is touched, and it says so
    // when the touch ends or is taken away.
    const touch = new Clutter.PanGesture({ max_n_points: 1 });
    touch.set_begin_threshold(0);
    const letGo = () => {
      actor.remove_style_pseudo_class("active");
      if (repeats) this._stop();
    };
    touch.connect("recognize", () => {
      actor.add_style_pseudo_class("active");
      this._actions.type(key);
      if (repeats) this._repeat(key);
    });
    touch.connect("pan-update", () => {
      const at = touch.get_centroid();
      const isOn =
        at.x >= 0 && at.y >= 0 && at.x <= actor.width && at.y <= actor.height;
      if (!isOn) letGo();
    });
    touch.connect("end", letGo);
    touch.connect("cancel", letGo);
    actor.add_action(touch);
    return actor;
  }

  // At the user's own delay and speed.
  _repeat(key) {
    this._stop();
    if (!this._keyboard.get_boolean("repeat")) return;
    const pause = Math.max(this._keyboard.get_uint("repeat-interval"), 10);
    const last = GLib.get_monotonic_time() + LONGEST_REPEAT * 1000;
    const wait = (ms, then) => {
      this._timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, then);
    };
    wait(this._keyboard.get_uint("delay"), () => {
      wait(pause, () => {
        if (GLib.get_monotonic_time() > last) {
          this._timer = 0;
          return GLib.SOURCE_REMOVE;
        }
        this._actions.type(key);
        return GLib.SOURCE_CONTINUE;
      });
      return GLib.SOURCE_REMOVE;
    });
  }

  _stop() {
    if (this._timer) GLib.source_remove(this._timer);
    this._timer = 0;
  }

  // `resize` makes everything but the text of the keys this much larger. Never
  // makes a key larger: a word that has no room stays smaller.
  fit(scale, numberSize, resize) {
    resize(scale);
    this._setGaps(scale);
    const wanted = NUMBERS[numberSize];
    // GNOME measures in pixels of the screen, and styles are in its own.
    const { scale_factor } = St.ThemeContext.get_for_stage(global.stage);
    for (const key of this._keys.get_children()) {
      const { child } = key;
      if (child instanceof St.Icon) {
        const size = ICON * scale * (wanted?.icon ?? 1);
        // At the usual size, from the stylesheet.
        child.icon_size = wanted ? Math.round(size) : -1;
        continue;
      }
      child.set_style(null);
      if (!wanted) continue;
      const usual =
        key.get_theme_node().get_font().get_size() / Pango.SCALE / scale_factor;
      const [, width] = child.get_preferred_width(-1);
      const [, height] = child.get_preferred_height(-1);
      const times = Math.min(
        (ROOM.width * scale * scale_factor) / width,
        (ROOM.height * scale * scale_factor) / height,
      );
      const most = wanted.text * scale;
      const size = Math.floor(Math.min(usual * times, most));
      if (size > usual) child.set_style(`font-size: ${size}px;`);
    }
  }

  // `other` names the screen its button goes to, or is null if there is none.
  setOther(other) {
    this._change.visible = other !== null;
    this._change.label = other ?? "";
  }

  get isHeld() {
    return Boolean(this._start);
  }

  // `wanted` is a function that gets the size and gives the wanted corner. With
  // no free place it is out of sight until there is one, but only at the last
  // size that is tried. Gives whether there is.
  place(screen, room, taken, wanted, isLast) {
    this._screen = screen;
    this._room = room;
    // GNOME works out sizes only for what is shown.
    this.actor.show();
    const [, width] = this.actor.get_preferred_width(-1);
    const [, height] = this.actor.get_preferred_height(width);
    const size = { width: Math.ceil(width), height: Math.ceil(height) };
    const at = nearestFree({ ...wanted(size), ...size }, room, taken);
    if (isLast) this.actor.visible = at !== null;
    if (at) this.actor.set_position(Math.round(at.x), Math.round(at.y));
    return at !== null;
  }

  show() {
    Main.layoutManager.addChrome(this.actor);
  }
}
