// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Opens and closes the number pad, and knows where it belongs.

import GLib from "gi://GLib";
import St from "gi://St";
import * as Main from "resource:///org/gnome/shell/ui/main.js";
import { NumberPad, Typist } from "./numberpad.js";
import { LOWER, MAIN, find } from "./screens.js";
import { roomOn, watchRoom } from "./windows.js";

const NAMES = { lower: "Lower screen", main: "Main screen" };
const GAP = 12;
const LARGE = 120; // Percent of the usual size.
const STEP = 2;

const lit = { lower: () => find(LOWER), main: () => find(MAIN) };

export class Pad {
  // `getTaken` gives what the pad must not cover, `getSide` the toolbar's side.
  // `onChange` runs when the pad opens or closes. `wardrobe` has its theme.
  constructor(settings, getTaken, getSide, onChange, wardrobe) {
    this._settings = settings;
    this._getTaken = getTaken;
    this._getSide = getSide;
    this._onChange = onChange;
    this._wardrobe = wardrobe;
    this._typist = new Typist();
    this._pad = null;
    settings.connectObject(
      "changed::pad-high-first",
      () => {
        this._pad?.setOrder(settings.get_boolean("pad-high-first"));
        this._refit();
      },
      "changed::number-size",
      () => this._refit(),
      "changed::pad-size",
      () => this._refit(),
      this,
    );
  }

  destroy() {
    this._settings.disconnectObject(this);
    this.close();
    this._typist.destroy();
  }

  get actor() {
    return this._pad?.actor ?? null;
  }

  // Where it is, or null.
  get box() {
    const { actor } = this;
    if (!actor?.visible) return null;
    const { x, y, width, height } = actor;
    return { x, y, width, height };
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
      this._stopWatching();
    });
    this._wardrobe.dress(pad.actor, true);
    pad.show();
    // Another font or size of text for all of GNOME.
    St.ThemeContext.get_for_stage(global.stage).connectObject(
      "notify::font",
      () => this._refit(),
      pad.actor,
    );
    this._refit();
    // A dock or a panel can appear or change its size while the pad is open.
    this._stopWatching = watchRoom(() => this.sync());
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

  _refit() {
    this._fitted = null;
    this._found = null;
    this.sync();
  }

  // As large as it was asked for.
  _fit(scale) {
    const size = this._settings.get_string("number-size");
    const now = `${scale} ${size}`;
    if (this._fitted === now) return;
    this._fitted = now;
    this._pad.fit(scale, size, (s) =>
      this._wardrobe.resize(this._pad.actor, s),
    );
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
    if (this._pad.isHeld) return;
    const other = this._kind === "lower" ? "main" : "lower";
    this._pad.setOther(lit[other]() >= 0 ? NAMES[other] : null);
    const room = roomOn(index);
    const taken = this._getTaken();
    const isLarge = this._settings.get_string("pad-size") === "large";
    // As large as there is room for, and never smaller than usual. With the same
    // room it is not tried again, so a key that is held goes on.
    const sides = ({ x, y, width, height }) => [x, y, width, height];
    const now = [isLarge, ...[screen, room, ...taken].map(sides)].join();
    const known = this._found?.room === now ? this._found.percent : null;
    let percent = known ?? (isLarge ? LARGE : 100);
    for (; percent >= 100; percent -= STEP) {
      this._fit(percent / 100);
      const isThere = this._pad.place(
        screen,
        room,
        taken,
        (size) => this._wanted(screen, room, size),
        percent - STEP < 100,
      );
      if (isThere) break;
    }
    this._found = { room: now, percent: Math.max(percent, 100) };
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
