// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The brightness of the main screen. This is GNOME's own setting, the same as in
// its quick settings, for computers without a lower screen.

import * as Main from "resource:///org/gnome/shell/ui/main.js";
import { MAIN, find } from "./screens.js";

export class MainLight {
  // `onChange` runs when the brightness changes, with true if there may be another
  // one or none now.
  constructor(onChange) {
    this._onChange = onChange;
    this._manager = Main.brightnessManager;
    this._manager?.connectObject(
      "changed",
      () => {
        this._follow();
        this._onChange(true);
      },
      this,
    );
    this._follow();
  }

  destroy() {
    this._manager?.disconnectObject(this);
    this._scale?.disconnectObject(this);
    this._scale = null;
  }

  // GNOME makes new ones when the screens change. The one for all screens is for
  // a computer whose main screen is not built in.
  _follow() {
    this._scale?.disconnectObject(this);
    const index = find(MAIN);
    this._scale =
      this._manager?.scales.find((s) => s.monitor.get_number() === index) ??
      this._manager?.globalScale ??
      null;
    this._scale?.connectObject(
      "notify::value",
      () => this._onChange(false),
      this,
    );
  }

  // 0 to 100, or null if GNOME can't change it.
  get percent() {
    return this._scale ? this._scale.value * 100 : null;
  }

  set(percent) {
    if (this._scale) this._scale.value = percent / 100;
  }
}
