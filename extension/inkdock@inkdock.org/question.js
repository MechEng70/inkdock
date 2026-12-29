// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Asked before InkDock is turned off while the camera or microphone is off.

import Clutter from "gi://Clutter";
import * as Main from "resource:///org/gnome/shell/ui/main.js";
import * as Dialog from "resource:///org/gnome/shell/ui/dialog.js";
import * as ModalDialog from "resource:///org/gnome/shell/ui/modalDialog.js";

const TITLES = {
  camera: "The camera is off",
  microphone: "The microphone is off",
  both: "The camera and microphone are off",
};
const EFFECTS = {
  camera:
    "Left off, the camera comes back when you restart the computer. A camera you plug in later will work.",
  microphone:
    "Left off, the microphone stays muted until you turn it on in the sound settings.",
};

export class Question {
  constructor() {
    this._dialog = new ModalDialog.ModalDialog();
  }

  // Resolves to "leave", "on" or null for cancel. `off` names what is off.
  ask(off) {
    return new Promise((resolve) => {
      const answer = (value) => () => {
        resolve(value);
        this.close();
      };
      this._dialog.contentLayout.add_child(
        new Dialog.MessageDialogContent({
          title: TITLES[off.length > 1 ? "both" : off[0]],
          description: off.map((what) => EFFECTS[what]).join("\n\n"),
        }),
      );
      this._dialog.setButtons([
        { label: "Cancel", action: answer(null), key: Clutter.KEY_Escape },
        { label: "Leave off", action: answer("leave"), default: true },
        { label: "Turn on", action: answer("on") },
      ]);
      // Closed in any other way, for example by the lock screen.
      this._dialog.connect("destroy", () => {
        this._dialog = null;
        resolve(null);
      });
      if (!this._dialog.open()) {
        this._dialog.destroy();
        return;
      }
      // GNOME picks the screen with the mouse, but a finger on the icon does not
      // move the mouse. The icon is on the main screen.
      this._dialog._monitorConstraint.index = Main.layoutManager.primaryIndex;
    });
  }

  close() {
    this._dialog?.close();
  }
}
