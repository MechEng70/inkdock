// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The column of buttons. Shows what it is told and reports what is pressed.

import Clutter from "gi://Clutter";
import St from "gi://St";
import { Slider } from "resource:///org/gnome/shell/ui/slider.js";
import { AutoHide } from "./autohide.js";
import { rows } from "./buttons.js";

export const MICROPHONE = {
  on: ["microphone-sensitivity-high-symbolic", "On", "is-on"],
  off: ["microphone-disabled-symbolic", "Off", "is-off"],
  absent: ["microphone-disabled-symbolic", "Not found", ""],
};
// Only a camera that is known to be off is ever shown as off.
export const CAMERA = {
  on: ["camera-video-symbolic", "On", "is-on"],
  off: ["camera-disabled-symbolic", "Off", "is-off"],
  blocked: ["dialog-warning-symbolic", "Can't turn off", "is-warning"],
  failed: ["dialog-warning-symbolic", "Not working", "is-warning"],
  switching: ["camera-video-symbolic", "Wait", ""],
  absent: ["camera-disabled-symbolic", "Not found", ""],
};
export const POWER = {
  on: ["video-display-symbolic", "On", "is-on"],
  off: ["video-display-symbolic", "Off", ""],
};
export const UNKNOWN = ["dialog-warning-symbolic", "Not available", ""];

class Button {
  // `full` is what a screen reader says instead of the short name.
  constructor(id, name, icon, onClick, full = name) {
    this._icon = new St.Icon({ icon_name: icon });
    this._name = full;
    const title = new St.Label({ text: name, style_class: "inkdock-title" });
    title.clutter_text.line_wrap = true;
    this._state = new St.Label({ style_class: "inkdock-state" });
    this._state.clutter_text.line_wrap = true;
    this._state.hide();
    const box = new St.BoxLayout({
      orientation: Clutter.Orientation.VERTICAL,
      y_align: Clutter.ActorAlign.CENTER,
    });
    for (const child of [this._icon, title, this._state]) {
      child.x_align = Clutter.ActorAlign.CENTER;
      box.add_child(child);
    }
    this.actor = new St.Button({
      name: `inkdock-${id}`,
      style_class: "inkdock-button",
      child: box,
      can_focus: true,
      x_expand: true,
      accessible_name: full,
    });
    this.actor.connect("clicked", onClick);
  }

  // Icon, words and colour always change together.
  show([icon, text, style], enabled) {
    this._icon.icon_name = icon;
    this._state.text = text;
    this._state.show();
    for (const name of ["is-on", "is-off", "is-warning"]) {
      if (name === style) this.actor.add_style_class_name(name);
      else this.actor.remove_style_class_name(name);
    }
    this.actor.accessible_name = `${this._name}, ${text}`;
    this.enable(enabled);
  }

  // Only looks different. Disabling a button inside its own click would make it
  // miss the next one, so repeated clicks are ignored where they arrive.
  wait(isBusy) {
    if (isBusy) this.actor.add_style_class_name("is-busy");
    else this.actor.remove_style_class_name("is-busy");
  }

  // Its window or pad is open.
  mark(isOpen) {
    if (isOpen) this.actor.add_style_class_name("is-open");
    else this.actor.remove_style_class_name("is-open");
    this.actor.accessible_name = isOpen ? `${this._name}, Open` : this._name;
  }

  enable(enabled) {
    this.actor.reactive = enabled;
    this.actor.can_focus = enabled;
  }
}

export class Toolbar {
  // `actions`: sign, sketch, numberPad, camera, microphone,
  // brightness(percent) and power.
  constructor(actions, { isRight, isAutoHide }) {
    this._sign = new Button(
      "sign",
      "Sign",
      "document-edit-symbolic",
      () => actions.sign(),
      "Add Visual Signature",
    );
    this._sketch = new Button("sketch", "Sketch", "input-tablet-symbolic", () =>
      actions.sketch(),
    );
    this._numberPad = new Button(
      "number-pad",
      "Number pad",
      "input-dialpad-symbolic",
      () => actions.numberPad(),
    );
    this._camera = new Button("camera", "Camera", UNKNOWN[0], () =>
      actions.camera(),
    );
    this._microphone = new Button("mic", "Mic", UNKNOWN[0], () =>
      actions.microphone(),
    );
    this._power = new Button("screen", "Screen", UNKNOWN[0], () =>
      actions.power(),
    );
    this._actors = {
      sign: this._sign.actor,
      sketch: this._sketch.actor,
      "number-pad": this._numberPad.actor,
      camera: this._camera.actor,
      mic: this._microphone.actor,
      brightness: this._makeBrightness(actions),
      screen: this._power.actor,
    };
    this._note = new St.Label({
      style_class: "inkdock-note",
      text: "Service not running",
      x_align: Clutter.ActorAlign.CENTER,
      y_align: Clutter.ActorAlign.CENTER,
      y_expand: true,
    });
    this._rows = [];

    this._content = new St.BoxLayout({
      // More space at the edge of the screen, where the frame of the panel can
      // cover a little.
      style_class: `inkdock-toolbar ${isRight ? "at-right" : "at-left"}`,
      orientation: Clutter.Orientation.VERTICAL,
      reactive: true,
      track_hover: true,
      x_expand: true,
      y_expand: true,
    });
    this._content.add_child(this._note);
    // The outer part only holds the reserved space, so that stays the same
    // while the buttons are out of the way.
    this.actor = new St.Widget({
      name: "inkdock-toolbar",
      layout_manager: new Clutter.BinLayout(),
    });
    this.actor.add_child(this._content);
    this._autoHide = isAutoHide
      ? new AutoHide(
          this.actor,
          this._content,
          isRight,
          () => this._isDragging || this._isBusy,
        )
      : null;
    this.actor.connect("destroy", () => {
      this._autoHide?.destroy();
      // Hidden buttons have no parent that takes them along.
      for (const actor of Object.values(this._actors))
        if (!actor.get_parent()) actor.destroy();
    });
  }

  _makeBrightness(actions) {
    this._percent = new St.Label({ x_align: Clutter.ActorAlign.CENTER });
    this._slider = new Slider(0);
    this._slider.name = "inkdock-brightness";
    this._slider.accessible_name = "Brightness";
    this._slider.connect("drag-begin", () => {
      this._isDragging = true;
    });
    this._slider.connect("drag-end", () => {
      this._isDragging = false;
      this._autoHide?.letGo();
    });
    this._slider.connect("notify::value", () => {
      const percent = Math.round(this._slider.value * 100);
      this._percent.text = `Brightness ${percent}%`;
      if (!this._isUpdating) actions.brightness(percent);
    });
    const brightness = new St.BoxLayout({
      style_class: "inkdock-brightness",
      orientation: Clutter.Orientation.VERTICAL,
      x_expand: true,
    });
    brightness.add_child(this._percent);
    brightness.add_child(this._slider);
    return brightness;
  }

  // Shows all buttons but these, without empty rows. Buttons always have the
  // same size, so next to one that is alone the right column stays empty. Only
  // the brightness spans both columns. Screen stays at the bottom.
  arrange(hidden) {
    for (const row of this._rows) {
      row.remove_all_children();
      row.destroy();
    }
    this._rows = rows(hidden).map(({ group, ids }) => {
      const row = new St.BoxLayout({ style_class: "inkdock-row" });
      row.layout_manager.homogeneous = true;
      for (const id of ids) row.add_child(this._actors[id]);
      if (ids.length === 1 && group !== "brightness")
        row.add_child(new St.Widget({ x_expand: true }));
      if (group === "bottom") this._content.add_child(row);
      else this._content.insert_child_below(row, this._note);
      return row;
    });
  }

  destroy() {
    this.actor.destroy();
  }

  // Out of the way of the signing box.
  stepAside(aside) {
    if (this._autoHide) this._autoHide.stepAside(aside);
    else this._content.visible = !aside;
  }

  // Something is being drawn in one of our windows.
  wrote() {
    this._autoHide?.wrote();
  }

  // `state` is null while the service is not running. `busy` is a map with the
  // names of the actions that have not finished yet, and what is wanted.
  update(state, busy, isPadOpen) {
    this._isBusy = busy.size > 0;
    this._numberPad.mark(isPadOpen);
    this._sign.wait(busy.has("sign"));
    this._sketch.wait(busy.has("sketch"));
    this._camera.wait(busy.has("camera"));
    this._microphone.wait(busy.has("microphone"));
    this._power.wait(busy.has("power"));
    const camera = CAMERA[state?.camera] ?? UNKNOWN;
    this._camera.show(camera, camera[2] !== "");
    const microphone = MICROPHONE[state?.microphone] ?? UNKNOWN;
    this._microphone.show(microphone, microphone[2] !== "");
    const isOn = state?.power === "on";
    this._power.show(POWER[state?.power] ?? UNKNOWN, isOn);
    this._slider.reactive = isOn;
    this._slider.opacity = isOn ? 255 : 100;
    this._note.opacity = state ? 0 : 255;
    // The finger wins while it is on the slider.
    if (state && !this._isDragging && !busy.has("brightness")) {
      this._isUpdating = true;
      this._slider.value = state.brightness / 100;
      this._percent.text = `Brightness ${state.brightness}%`;
      this._isUpdating = false;
    } else if (!state) {
      this._percent.text = "Brightness";
    }
  }
}
