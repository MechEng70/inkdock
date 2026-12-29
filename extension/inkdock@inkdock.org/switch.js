// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// A line in the menu that turns one thing on or off.

import Atk from "gi://Atk";
import Clutter from "gi://Clutter";
import GLib from "gi://GLib";
import GObject from "gi://GObject";
import St from "gi://St";
import * as PopupMenu from "resource:///org/gnome/shell/ui/popupMenu.js";

// The second click of a double click is not a wish to go back.
const DOUBLE_CLICK = 400 * 1000;

// GNOME's own line with a switch does not fit. The round part of its switch can
// be dragged, and takes the clicks that land on it: the switch then moves, but
// nobody is told to do anything. Here the switch is only a picture of how
// things are, and every click on the line counts the same.
export const SwitchLine = GObject.registerClass(
  class InkDockSwitchLine extends PopupMenu.PopupBaseMenuItem {
    // `ask` gets what is wanted: true for on, false for off.
    _init(name, ask) {
      super._init();
      this._name = name;
      this._ask = ask;
      this._asked = 0;
      this.label = new St.Label({
        y_expand: true,
        y_align: Clutter.ActorAlign.CENTER,
      });
      this.add_child(this.label);
      this.label_actor = this.label;
      this._switch = new PopupMenu.Switch(false);
      this._switch.reactive = false;
      this.add_child(
        new St.Bin({
          x_align: Clutter.ActorAlign.END,
          x_expand: true,
          child: this._switch,
        }),
      );
      this.accessible_role = Atk.Role.CHECK_MENU_ITEM;
    }

    // Without the usual signal the menu stays open, so the result can be seen.
    activate() {
      const now = GLib.get_monotonic_time();
      if (this._isBusy || now - this._asked < DOUBLE_CLICK) return;
      this._asked = now;
      this._ask(!this._switch.state);
    }

    // `wanted` is true or false while that is being done. The switch moves only
    // when it is.
    show(text, isOn, canSwitch, wanted) {
      this._isBusy = wanted !== undefined;
      const doing = wanted ? "Turning on..." : "Turning off...";
      this.label.text = `${this._name}: ${this._isBusy ? doing : text}`;
      this._switch.state = isOn;
      if (isOn) this.add_accessible_state(Atk.StateType.CHECKED);
      else this.remove_accessible_state(Atk.StateType.CHECKED);
      // Never switched off by its own click, see wait() in toolbar.js.
      if (!this._isBusy) this.setSensitive(canSwitch);
    }
  },
);
