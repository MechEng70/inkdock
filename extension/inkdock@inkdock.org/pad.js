// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Opens and closes the number pad, and knows where it belongs.

import GLib from "gi://GLib";
import * as Main from "resource:///org/gnome/shell/ui/main.js";
import { NumberPad, Typist } from "./numberpad.js";
import { LOWER, MAIN, find } from "./screens.js";
import { roomOn } from "./windows.js";

const NAMES = { lower: "Lower screen", main: "Main screen" };
const GAP = 12;

const lit = { lower: () => find(LOWER), main: () => find(MAIN) };

export class Pad {
  // `getTaken` gives what the pad must not cover, `getSide` the toolbar's side.
  // `onChange` runs when the pad opens or closes.
  constructor(settings, getTaken, getSide, onChange) {
    this._settings = settings;
    this._getTaken = getTaken;
    this._getSide = getSide;
    this._onChange = onChange;
    this._typist = new Typist();
    this._pad = null;
    settings.connectObject(
      "changed::pad-high-first",
      () => this._pad?.setOrder(settings.get_boolean("pad-high-first")),
      this,
    );
  }

  destroy() {
    this._settings.disconnectObject(this);
    this.close();
    this._typist.destroy();
  }

  get isOpen() {
    return this._pad !== null;
  }

  toggle() {
    if (this._pad) this.close();
    else this._open();
  }

  _open() {
    // Any screen will do if neither of the two is there.
    const last = this._settings.get_string("pad-screen");
    const other = last === "lower" ? "main" : "lower";
    this._kind = lit[last]() < 0 && lit[other]() >= 0 ? other : last;
    if (this._index() < 0) this._kind = "main";
    const pad = new NumberPad(
      {
        type: (key) => this._typist.type(key),
        close: () => this.close(),
        change: () => this._change(),
        moved: (x, y) => {
          this._settings.set_value(
            `pad-place-${this._kind}`,
            new GLib.Variant("(ii)", [x, y]),
          );
          this.sync();
        },
      },
      this._settings.get_boolean("pad-high-first"),
    );
    this._pad = pad;
    // At logout GNOME removes everything on the screen by itself.
    pad.actor.connect("destroy", () => {
      this._pad = null;
    });
    pad.show();
    this.sync();
    this._onChange();
  }

  close() {
    if (!this._pad) return;
    this._pad.destroy();
    this._onChange();
  }

  _change() {
    this._kind = this._kind === "lower" ? "main" : "lower";
    this._settings.set_string("pad-screen", this._kind);
    this.sync();
  }

  _index() {
    const index = lit[this._kind]();
    const isAny = this._kind === "main" && lit.lower() < 0;
    return index < 0 && isAny ? Main.layoutManager.primaryIndex : index;
  }

  // Safe to call often. Closes the pad if its screen has gone.
  sync() {
    if (!this._pad) return;
    const index = this._index();
    const screen = Main.layoutManager.monitors[index];
    if (!screen) {
      this.close();
      return;
    }
    const other = this._kind === "lower" ? "main" : "lower";
    this._pad.setOther(lit[other]() >= 0 ? NAMES[other] : null);
    const room = roomOn(index);
    this._pad.place(screen, room, this._getTaken(), (size) =>
      this._wanted(screen, room, size),
    );
  }

  // Where the user put it, or else out of the way: on the lower screen at the
  // edge without the toolbar, on the main screen near the bottom.
  _wanted(screen, room, { width, height }) {
    const [x, y] = this._settings
      .get_value(`pad-place-${this._kind}`)
      .deepUnpack();
    if (x >= 0 && y >= 0) return { x: screen.x + x, y: screen.y + y };
    const isLeft = this._kind === "lower" && this._getSide() === "right";
    return {
      x: isLeft ? room.x + GAP : room.x + room.width - width - GAP,
      y:
        this._kind === "lower"
          ? room.y + (room.height - height) / 2
          : room.y + room.height - height - GAP,
    };
  }
}
