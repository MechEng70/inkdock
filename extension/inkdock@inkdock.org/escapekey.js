// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Takes the Escape key while Markup is on, also from a slide show.
//
// Two things matter when it is given back. A key that is held down repeats, and
// the repeats must not end the slide show, so it waits until the key is up. And
// GNOME still uses its own record of the key after it has called us, so giving it
// back at that moment would make GNOME Shell use memory that is gone.

import Gio from "gi://Gio";
import GLib from "gi://GLib";
import Meta from "gi://Meta";
import Shell from "gi://Shell";
import * as Main from "resource:///org/gnome/shell/ui/main.js";

// GNOME does not say that the key is up if Shift came down meanwhile. Then the
// repeats tell: without one for this long after it should have come, it is up.
const LATE = 200; // Milliseconds.

export class EscapeKey {
  constructor(onPress) {
    this._onPress = onPress;
    this._key = 0;
    this._source = 0;
    this._isDown = false;
  }

  // Throws if something else has it.
  take() {
    this._stopWaiting();
    this._isWanted = true;
    if (this._key) return;
    // A program that has asked for all keys, like a virtual machine, still gets
    // it instead of us. GNOME has no way around that for an extension.
    this._key = global.display.grab_accelerator(
      "Escape",
      Meta.KeyBindingFlags.TRIGGER_RELEASE,
    );
    if (this._key === Meta.KeyBindingAction.NONE) {
      this._key = 0;
      this._isWanted = false;
      throw new Error("Escape is taken by something else");
    }
    Main.wm.allowKeybinding(
      Meta.external_binding_name_for_action(this._key),
      Shell.ActionMode.ALL,
    );
    global.display.connectObject(
      "accelerator-activated",
      (_, action) => {
        if (action !== this._key) return;
        this._isDown = true;
        if (this._isWanted) this._onPress();
        else this._waitForRepeat();
      },
      "accelerator-deactivated",
      (_, action) => {
        if (action !== this._key) return;
        this._isDown = false;
        if (!this._isWanted) this._giveBackSoon();
      },
      this,
    );
  }

  giveBack() {
    if (!this._key || !this._isWanted) return;
    this._isWanted = false;
    if (!this._isDown) {
      this._giveBackSoon();
      return;
    }
    this._waitForRepeat();
  }

  _waitForRepeat() {
    this._stopWaiting();
    const keyboard = new Gio.Settings({
      schema_id: "org.gnome.desktop.peripherals.keyboard",
    });
    this._source = GLib.timeout_add(
      GLib.PRIORITY_DEFAULT,
      keyboard.get_uint("delay") + LATE,
      () => {
        this._source = 0;
        this._giveBackNow();
        return GLib.SOURCE_REMOVE;
      },
    );
  }

  _giveBackSoon() {
    this._stopWaiting();
    this._source = GLib.idle_add(GLib.PRIORITY_HIGH, () => {
      this._source = 0;
      this._giveBackNow();
      return GLib.SOURCE_REMOVE;
    });
  }

  _giveBackNow() {
    if (!this._key) return;
    global.display.disconnectObject(this);
    const name = Meta.external_binding_name_for_action(this._key);
    global.display.ungrab_accelerator(this._key);
    Main.wm.allowKeybinding(name, Shell.ActionMode.NONE);
    this._key = 0;
    this._isDown = false;
  }

  _stopWaiting() {
    if (this._source) GLib.source_remove(this._source);
    this._source = 0;
  }

  // Never from inside onPress.
  destroy() {
    this._stopWaiting();
    this._isWanted = false;
    this._giveBackNow();
  }
}
