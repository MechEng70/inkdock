// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The column of buttons. Shows what it is told and reports what is pressed.

import Clutter from "gi://Clutter";
import Gio from "gi://Gio";
import St from "gi://St";
import { Slider } from "resource:///org/gnome/shell/ui/slider.js";
import { AutoHide } from "./autohide.js";
import { isWide, place, rowOf } from "./layout.js";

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

// In GNOME's points. More space at the edge of the screen, where the frame of the
// panel can cover a little.
const SIDE = 8;
const EDGE = 16;
const BETWEEN = 8;
// The width of a toolbar whose columns are so wide.
export const widthOf = (column) => EDGE + 2 * column + BETWEEN + SIDE;
// A row that is lower than the first one has smaller words and signs. The last
// one is only for a lower screen with larger scaling.
const SHORT = [
  [95, ""],
  [76, "is-short"],
  [0, "is-low"],
];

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
  mark(isOpen, word = "Open") {
    if (isOpen) this.actor.add_style_class_name("is-open");
    else this.actor.remove_style_class_name("is-open");
    this.actor.accessible_name = isOpen ? `${this._name}, ${word}` : this._name;
  }

  setPicture(file) {
    this._icon.gicon = new Gio.FileIcon({ file });
  }

  enable(enabled) {
    this.actor.reactive = enabled;
    this.actor.can_focus = enabled;
  }
}

export class Toolbar {
  // `actions`: sign, sketch, numberPad, markup, camera, microphone,
  // brightness(percent) and power.
  // `isOnMain` is for the main screen. There Screen can also turn the lower one
  // on again. `isCovered` as for auto-hide.
  constructor(actions, { isRight, isAutoHide, isOnMain, isCovered, icons }) {
    this._isOnMain = isOnMain;
    this._sign = new Button(
      "sign",
      "PDF",
      UNKNOWN[0],
      () => actions.sign(),
      "PDF, sign it or write on it",
    );
    this._sign.setPicture(icons.get_child("inkdock-pdf-symbolic.svg"));
    this._sketch = new Button("sketch", "Sketch", "input-tablet-symbolic", () =>
      actions.sketch(),
    );
    this._numberPad = new Button(
      "number-pad",
      "Number pad",
      "input-dialpad-symbolic",
      () => actions.numberPad(),
    );
    this._markup = new Button("markup", "Markup", UNKNOWN[0], () =>
      actions.markup(),
    );
    this._markup.setPicture(icons.get_child("inkdock-markup-symbolic.svg"));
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
      markup: this._markup.actor,
      camera: this._camera.actor,
      mic: this._microphone.actor,
      brightness: this._makeBrightness(actions),
      screen: this._power.actor,
    };
    this._note = new St.Label({
      style_class: "inkdock-note",
      text: "Service not running",
    });
    this._isRight = isRight;
    this._cells = [];

    // Everything in it has a fixed place, see _place().
    this._content = new St.Widget({
      style_class: "inkdock-toolbar",
      reactive: true,
      track_hover: true,
      x_expand: true,
      y_expand: true,
    });
    this._content.connect("captured-event", (_, event) => {
      const T = Clutter.EventType;
      const type = event.type();
      if (type === T.TOUCH_BEGIN) this._isTouched = true;
      if (type === T.TOUCH_END || type === T.TOUCH_CANCEL)
        this._isTouched = false;
      return Clutter.EVENT_PROPAGATE;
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
          isCovered,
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
    this._slider = new Slider(0);
    // All of the height is for the finger.
    this._slider.x_expand = true;
    this._slider.y_expand = true;
    this._slider.name = "inkdock-brightness";
    this._slider.accessible_name = "Brightness";
    this._slider.connect("drag-begin", () => {
      this._isDragging = true;
    });
    this._slider.connect("drag-end", () => {
      this._isDragging = false;
      this._isTouched = false; // The slider keeps the end of it for itself.
      this._placeNote();
      this._autoHide?.letGo();
    });
    this._slider.connect("notify::value", () => {
      if (!this._isUpdating)
        actions.brightness(Math.round(this._slider.value * 100));
    });
    const brightness = new St.BoxLayout({
      style_class: "inkdock-brightness",
    });
    this._sun = new St.Icon({
      icon_name: "display-brightness-symbolic",
      y_align: Clutter.ActorAlign.CENTER,
    });
    brightness.add_child(this._sun);
    brightness.add_child(this._slider);
    // How weak it looks without a use is up to the theme. A stylesheet has no
    // opacity of its own.
    brightness.connect("style-changed", () => {
      const [isWeaker, opacity] = brightness
        .get_theme_node()
        .lookup_double("-idle-opacity", false);
      for (const actor of [this._sun, this._slider])
        actor.opacity = isWeaker ? opacity : 255;
    });
    return brightness;
  }

  // Shows the buttons at these places, see layout.js. The places of what is
  // `missing` stay empty, and no other button moves there: a finger that wants
  // Screen must not turn off the camera.
  arrange(cells, missing) {
    this._cells = cells;
    for (const [id, actor] of Object.entries(this._actors))
      if (id !== "brightness") actor.visible = !missing.includes(id);
    for (const [id, actor] of Object.entries(this._actors))
      if (!cells.includes(id) && actor.get_parent())
        this._content.remove_child(actor);
    // In the order of the places, which is also that of the keyboard focus.
    for (const id of new Set(cells)) {
      const actor = this._actors[id];
      if (!actor) continue;
      if (actor.get_parent())
        this._content.set_child_above_sibling(actor, null);
      else this._content.add_child(actor);
    }
    this._place();
  }

  // While it is, no button may move away from below a finger.
  get isInUse() {
    return this._isDragging || this._content.hover || this._isTouched;
  }

  // The size of the toolbar in the pixels of the stage. A point of a stylesheet
  // has `unit` of them, and `scale` real pixels of the screen. `sizes` as in
  // layout.js. `inset` is the part at the edge of the screen that a dock covers.
  // It belongs to the toolbar only because GNOME reserves space from the edge.
  resize(width, height, unit, scale, { sizes, inset = 0, tab = 0 } = {}) {
    this.actor.set_size(width + inset, height);
    this._content.margin_left = this._isRight ? 0 : inset;
    this._content.margin_right = this._isRight ? inset : 0;
    if (tab) this._autoHide?.setTab(tab);
    this._size = { width, height, unit, scale, sizes };
    this._place();
  }

  _place() {
    if (!this._size) return;
    const { width, height, unit, scale, sizes } = this._size;
    const { button, rows, free } = place(
      this._cells,
      height / unit,
      scale,
      sizes,
    );
    const left = this._isRight ? SIDE : EDGE;
    const inside = width / unit - SIDE - EDGE;
    const column = (inside - BETWEEN) / 2;
    const put = (actor, x, y, w, h) => {
      actor.set_position(x * unit, y * unit);
      actor.set_size(w * unit, h * unit);
    };
    const name = SHORT.find(([least]) => button >= least)[1];
    for (const [, other] of SHORT)
      if (other && other !== name) this._content.remove_style_class_name(other);
    if (name) this._content.add_style_class_name(name);
    for (const id of new Set(this._cells)) {
      const actor = this._actors[id];
      if (!actor) continue;
      const at = this._cells.indexOf(id);
      const row = rows[rowOf(at)];
      if (isWide(id)) put(actor, left, row.y, inside, row.height);
      else
        put(
          actor,
          left + (at % 2) * (column + BETWEEN),
          row.y,
          column,
          row.height,
        );
    }
    this._spots = { left, inside, free, rows };
    this._placeNote();
  }

  // In the largest gap. Without one, it takes the place of the brightness, which
  // can't be used then either. A toolbar without both has no room for it: the
  // menu says the same.
  _placeNote() {
    // Without a stage it has no font yet. update() comes when it has one.
    if (!this._spots || !this._note.get_stage()) return;
    // Nothing is taken away from under a finger.
    if (this._isDragging) return;
    const { left, inside, free, rows } = this._spots;
    const { unit } = this._size;
    const { brightness } = this._actors;
    this._note.visible = !this._hasState;
    const [, width] = this._note.get_preferred_width(-1);
    const [, height] = this._note.get_preferred_height(-1);
    const slider = rows[rowOf(this._cells.indexOf("brightness"))];
    const hasGap = free.height * unit >= height;
    const isInstead =
      !this._hasState && !this._canDim && !hasGap && Boolean(slider);
    brightness.visible = !isInstead;
    const spot = hasGap ? free : isInstead && slider;
    if (!spot) this._note.hide();
    if (!spot || this._hasState) return;
    this._note.set_position(
      Math.round((left + inside / 2) * unit - width / 2),
      Math.round((spot.y + spot.height / 2) * unit - height / 2),
    );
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
  // `markup` says whether it is on, and why it can't be used, if so. `light` has
  // the brightness in percent, and whether it can be changed.
  update(state, busy, isPadOpen, markup, light) {
    this._isBusy = busy.size > 0;
    this._numberPad.mark(isPadOpen);
    this._markup.mark(markup.isOn, "On");
    if (markup.problem) this._markup.show(UNKNOWN, false);
    this._sign.wait(busy.has("sign"));
    this._sketch.wait(busy.has("sketch"));
    this._camera.wait(busy.has("camera"));
    this._microphone.wait(busy.has("microphone"));
    this._power.wait(busy.has("power"));
    const camera = CAMERA[state?.camera] ?? UNKNOWN;
    this._camera.show(camera, camera[2] !== "");
    const microphone = MICROPHONE[state?.microphone] ?? UNKNOWN;
    this._microphone.show(microphone, microphone[2] !== "");
    const power = state?.power;
    this._power.show(
      POWER[power] ?? UNKNOWN,
      power === "on" || (this._isOnMain && power === "off"),
    );
    this._slider.reactive = light.canDim;
    const { brightness } = this._actors;
    if (light.canDim) brightness.remove_style_class_name("is-idle");
    else brightness.add_style_class_name("is-idle");
    const isNews =
      this._hasState !== Boolean(state) || this._canDim !== light.canDim;
    this._hasState = Boolean(state);
    this._canDim = light.canDim;
    if (isNews) this._placeNote();
    // The finger wins while it is on the slider.
    if (
      light.percent !== null &&
      !this._isDragging &&
      !busy.has("brightness")
    ) {
      this._isUpdating = true;
      this._slider.value = light.percent / 100;
      this._isUpdating = false;
    }
  }
}
