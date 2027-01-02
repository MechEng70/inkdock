// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The icon in the top bar and its menu. Shows what it is told and reports what
// is chosen.

import Gio from "gi://Gio";
import St from "gi://St";
import * as PanelMenu from "resource:///org/gnome/shell/ui/panelMenu.js";
import * as PopupMenu from "resource:///org/gnome/shell/ui/popupMenu.js";
import { Slider } from "resource:///org/gnome/shell/ui/slider.js";
import { SwitchLine } from "./switch.js";
import { CAMERA, MICROPHONE, POWER, UNKNOWN } from "./toolbar.js";
import { UPDATED } from "./version.js";

const NO_TOOLBAR =
  "There is no toolbar, because InkDock does not find the lower screen. In Settings you can put it on the main screen.";
const OFF_ICONS = {
  camera: "camera-disabled-symbolic",
  microphone: "microphone-disabled-symbolic",
};

// A line that only says something, as long as it needs to be.
function makeText(text = "") {
  const item = new PopupMenu.PopupMenuItem(text, {
    activate: false,
    hover: false,
    can_focus: false,
    style_class: "inkdock-status",
  });
  item.label.clutter_text.line_wrap = true;
  item.label.clutter_text.ellipsize = 0; // Pango.EllipsizeMode.NONE
  return item;
}

export class Indicator {
  // `actions`: opened, sign, sketch, numberPad, markup, toolbar, camera(on),
  // microphone(on), power(on), brightness(percent), restart, onOff, settings
  // and about.
  constructor(folder, version, actions) {
    this._folder = folder;
    this.button = new PanelMenu.Button(0, "InkDock");
    this.button.name = "inkdock-icon";
    this._icons = new St.BoxLayout({
      style_class: "panel-status-indicators-box",
    });
    this._icon = new St.Icon({ style_class: "system-status-icon" });
    this._icons.add_child(this._icon);
    this._offIcons = {};
    for (const [what, name] of Object.entries(OFF_ICONS)) {
      this._offIcons[what] = new St.Icon({
        style_class: "system-status-icon",
        icon_name: name,
        visible: false,
      });
      this._icons.add_child(this._offIcons[what]);
    }
    this.button.add_child(this._icons);

    const { menu } = this.button;
    menu.connect("open-state-changed", (_, isOpen) => {
      if (isOpen) actions.opened();
    });
    this._status = makeText();
    menu.addMenuItem(this._status);
    menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
    menu.addAction("PDF", actions.sign);
    menu.addAction("Sketch", actions.sketch);
    this._markup = menu.addAction("", actions.markup);
    this._noMarkup = makeText();
    menu.addMenuItem(this._noMarkup);
    this._pad = menu.addAction("", actions.numberPad);
    this._toolbar = menu.addAction("", actions.toolbar);
    this._noToolbar = makeText(NO_TOOLBAR);
    menu.addMenuItem(this._noToolbar);
    menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
    // The same things as on the toolbar, which may not show them.
    this._camera = new SwitchLine("Camera", actions.camera);
    this._microphone = new SwitchLine("Microphone", actions.microphone);
    this._power = new SwitchLine("Lower screen", actions.power);
    for (const line of [this._camera, this._microphone, this._power])
      menu.addMenuItem(line);
    // In place of the switch, where InkDock can't switch it.
    this._reason = makeText();
    menu.addMenuItem(this._reason);
    this._addBrightness(actions.brightness);
    menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
    this._restart = menu.addAction("Restart InkDock", actions.restart);
    this._onOff = menu.addAction("", actions.onOff);
    menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
    menu.addAction("Settings", actions.settings);
    menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
    this._updated = menu.addAction(UPDATED, actions.about);
    menu.addAction(`InkDock ${version}`, actions.about);
  }

  _addBrightness(run) {
    const item = new PopupMenu.PopupBaseMenuItem({ activate: false });
    item.add_child(
      new St.Icon({
        icon_name: "display-brightness-symbolic",
        style_class: "popup-menu-icon",
      }),
    );
    this._light = item;
    this._slider = new Slider(0);
    this._slider.name = "inkdock-menu-brightness";
    this._slider.connect("drag-begin", () => {
      this._isDragging = true;
    });
    this._slider.connect("drag-end", () => {
      this._isDragging = false;
    });
    this._slider.connect("notify::value", () => {
      if (!this._isUpdating) run(Math.round(this._slider.value * 100));
    });
    item.add_child(this._slider);
    this.button.menu.addMenuItem(item);
  }

  destroy() {
    this.button.destroy();
  }

  // `health` is what health.js made of it. `power` and `reason`, why it can't be
  // switched, are known without the service too. `isAlone` means that there is no
  // lower screen, so the brightness is that of the main one. `busy` and `light`
  // as for the toolbar.
  update(
    health,
    {
      isTurnedOff,
      hasToolbar,
      power,
      reason,
      isScreenMissing,
      isAlone,
      light,
      state,
      hasPad,
      markup,
      isUpdated,
      busy,
    },
  ) {
    this._updated.visible = isUpdated;
    if (this._shown !== health.icon) {
      this._shown = health.icon;
      const file = this._folder.get_child(`${health.icon}.svg`);
      this._icon.gicon = new Gio.FileIcon({ file });
    }
    for (const [what, icon] of Object.entries(this._offIcons))
      icon.visible = health.turnedOff.includes(what);
    this._status.label.text = health.text;
    this.button.accessible_name = `InkDock. ${health.text}`;
    this._pad.label.text = hasPad ? "Hide number pad" : "Show number pad";
    this._markup.label.text = markup.isOn ? "End Markup" : "Start Markup";
    this._markup.visible = !markup.problem;
    this._noMarkup.label.text = markup.problem;
    this._noMarkup.visible = Boolean(markup.problem);
    this._toolbar.label.text = hasToolbar ? "Hide toolbar" : "Show toolbar";
    this._toolbar.setSensitive(!isTurnedOff);
    this._toolbar.visible = !isScreenMissing;
    this._noToolbar.visible = isScreenMissing;
    // What it is, not what was chosen: that may not have worked.
    const show = (line, [, text, style], value, wanted) =>
      line.show(text, value === "on", style !== "", wanted);
    const { camera, microphone } = state ?? {};
    show(this._camera, CAMERA[camera] ?? UNKNOWN, camera, busy.get("camera"));
    show(
      this._microphone,
      MICROPHONE[microphone] ?? UNKNOWN,
      microphone,
      busy.get("microphone"),
    );
    // Unlike on the toolbar, off can be turned on again here.
    const [icon, text] = POWER[power] ?? UNKNOWN;
    const known = [icon, text, power in POWER ? "is-known" : ""];
    show(this._power, known, power, busy.get("power"));
    this._power.visible = !isAlone && reason === "";
    this._reason.visible = reason !== "";
    this._reason.label.text = reason;
    this._light.visible = light.isThere;
    this._slider.accessible_name = isAlone
      ? "Brightness"
      : "Lower screen brightness";
    this._slider.reactive = light.canDim;
    this._slider.opacity = light.canDim ? 255 : 100;
    if (
      light.percent !== null &&
      !this._isDragging &&
      !busy.has("brightness")
    ) {
      this._isUpdating = true;
      this._slider.value = light.percent / 100;
      this._isUpdating = false;
    }
    this._onOff.label.text = isTurnedOff
      ? "Turn InkDock on"
      : "Turn InkDock off";
    const isSwitching = busy.has("inkdock");
    this._onOff.setSensitive(!isSwitching);
    this._restart.setSensitive(!isTurnedOff && !isSwitching);
  }
}
