// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The key with the crossed-out microphone. GNOME keeps it: GNOME Shell tells
// GNOME's program for such keys about each press. Here InkDock only stands in
// front of that and may answer a press itself. No setting is changed, so there is
// nothing to put back, also after a crash.

import * as Main from "resource:///org/gnome/shell/ui/main.js";

const NAME = "_emitAcceleratorActivated"; // In GNOME's shellDBus.js.
// KEY_MICMUTE in Linux, and 8 more as everywhere in GNOME.
const MIC_MUTE = 248 + 8;

export class MicKey {
  // `take` answers a press, or gives false. Then it is GNOME's.
  constructor(take) {
    this._take = take;
  }

  // False if this GNOME does it in another way.
  start() {
    if (this._ours) return true;
    const service = Main.shellDBusService;
    const before = service?.[NAME];
    if (typeof before !== "function") return false;
    this._isInherited = !Object.hasOwn(service, NAME);
    this._before = before;
    let isOn = true;
    this._end = () => {
      isOn = false;
    };
    this._ours = (...press) => {
      if (isOn && this._takes(press[0])) return;
      before.apply(service, press);
    };
    service[NAME] = this._ours;
    return true;
  }

  // If another extension stands in front of ours, ours has to stay, and only
  // passes everything on.
  stop() {
    if (!this._ours) return;
    this._end();
    const service = Main.shellDBusService;
    if (service[NAME] === this._ours) {
      if (this._isInherited) delete service[NAME];
      else service[NAME] = this._before;
    }
    this._ours = null;
  }

  _takes(action) {
    try {
      const key = global.display.get_keybinding_action(MIC_MUTE, 0);
      return action === key && this._take();
    } catch (e) {
      console.error(`InkDock: ${e.message}`);
      return false;
    }
  }
}
