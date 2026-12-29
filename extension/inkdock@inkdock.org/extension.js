// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Shows the toolbar while the lower screen is connected, and the icon in the
// top bar. Connects both to the service and the inkdock command.

import Gio from "gi://Gio";
import GLib from "gi://GLib";
import St from "gi://St";
import * as Main from "resource:///org/gnome/shell/ui/main.js";
import { Extension } from "resource:///org/gnome/shell/extensions/extension.js";
import { health } from "./health.js";
import { Indicator } from "./indicator.js";
import { Pad } from "./pad.js";
import { Program } from "./program.js";
import { Question } from "./question.js";
import { LOWER, MAIN, find } from "./screens.js";
import { Service } from "./service.js";
import { Toolbar } from "./toolbar.js";
import { isWaiting } from "./version.js";
import { Windows } from "./windows.js";

const WIDTH = 208;
const TAB = 56; // As in stylesheet.css.
// The service may take this long to start, or to come back by itself.
const PATIENCE = 6;
// GNOME hides a notice after 1.5 seconds. A long one is shown this many more
// times, a second apart.
const LONGER = 3;
// Turning a camera on takes up to 2 seconds, the lower screen less.
const LIMIT = 10;
const NAMES = {
  camera: "Camera",
  microphone: "Microphone",
  power: "Lower screen",
};
const SCREEN_OFF = "Screen off. Press Super+F8 to turn it back on.";
// Browsers can miss a camera that was off when the call page was opened.
const CAMERA_ON = "Camera on. If your call app doesn't see it, reload the app.";

export default class InkDockExtension extends Extension {
  enable() {
    this._busy = new Map();
    this._limits = new Set();
    this._last = null;
    this._camera = null;
    this._wanted = null;
    this._sent = null;
    this._aside = null;
    this._isMissing = false;
    this._reason = "";
    this._settings = this.getSettings();
    this._settings.connectObject(
      "changed::side",
      () => this._sync(),
      "changed::show-toolbar",
      () => this._sync(),
      "changed::auto-hide",
      () => {
        this._removeToolbar();
        this._sync();
      },
      "changed::hidden-buttons",
      () => this._arrange(),
      "changed::show-icon",
      () => this._syncIcon(),
      this,
    );
    this._windows = new Windows(
      (isOpening) => this._barInTheWay(isOpening),
      (covered) => this._toolbar?.stepAside(covered),
      () => this._pad?.sync(),
      () => this._toolbar?.wrote(),
    );
    this._pad = new Pad(
      this._settings,
      () => [
        ...(this._place ? [this._place.bar] : []),
        ...this._windows.boxes(),
      ],
      () => this._settings.get_string("side"),
      () => this._update(),
    );
    this._service = new Service(() => this._changed());
    this._program = new Program(() => {
      this._wait();
      this._sync();
    });
    Main.layoutManager.connectObject(
      "monitors-changed",
      () => {
        this._look();
        this._sync();
      },
      this,
    );
    this._syncIcon();
    this._wait();
    this._sync();
  }

  disable() {
    Main.layoutManager.disconnectObject(this);
    this._settings.disconnectObject(this);
    this._stopWaiting();
    for (const timer of this._limits) GLib.source_remove(timer);
    this._limits.clear();
    this._dropNotice();
    this._question?.close();
    this._pad.destroy();
    this._removeToolbar();
    this._indicator?.destroy();
    this._windows.destroy();
    this._service.destroy();
    this._program.destroy();
    this._question = null;
    this._program = null;
    this._aside = null;
    this._settings = null;
    this._windows = null;
    this._pad = null;
    this._service = null;
    this._last = null;
    this._busy = null;
  }

  // Makes the toolbar fit the screens as they are now. Safe to call often:
  // plugging in one monitor can change the screens several times.
  _sync() {
    const screen = Main.layoutManager.monitors[find(LOWER)];
    const isWanted =
      this._settings.get_boolean("show-toolbar") &&
      !this._program.isTurnedOff();
    if (!screen || !isWanted) {
      this._removeToolbar();
      this._windows.check();
      this._update();
      return;
    }
    const { scale_factor: scale } = St.ThemeContext.get_for_stage(global.stage);
    const width = WIDTH * scale;
    const isRight = this._settings.get_string("side") === "right";
    const bar = {
      x: isRight ? screen.x + screen.width - width : screen.x,
      y: screen.y,
      width,
      height: screen.height,
    };
    const isAutoHide = this._settings.get_boolean("auto-hide");
    // On the other side it is a new one.
    if (this._place && this._place.isRight !== isRight) this._removeToolbar();
    const isNew = !this._toolbar;
    if (isNew) {
      const actions = {
        sign: () => this._do("sign", () => this._service.addSignature()),
        sketch: () => this._do("sketch", () => this._service.sketch()),
        numberPad: () => this._pad.toggle(),
        // Whatever is not on gets turned on, like the inkdock command.
        camera: () => this._switch("camera", this._last?.camera !== "on"),
        microphone: () =>
          this._switch("microphone", this._last?.microphone !== "on"),
        power: () => this._switch("power", false),
        brightness: (percent) => this._setBrightness(percent),
      };
      this._toolbar = new Toolbar(actions, { isRight, isAutoHide });
      this._arrange();
    }
    this._place = { bar, screen, isRight, isAutoHide };
    const { actor } = this._toolbar;
    if (isNew) {
      // At logout GNOME removes everything on the screen by itself.
      actor.connect("destroy", () => {
        this._toolbar = null;
        this._place = null;
      });
    }
    actor.set_position(bar.x, bar.y);
    actor.set_size(bar.width, bar.height);
    if (isNew) {
      Main.layoutManager.addChrome(actor, {
        // On top of the windows while it hides by itself, so they never move.
        affectsStruts: !isAutoHide,
        trackFullscreen: true,
      });
    }
    this._windows.check();
    this._update();
  }

  _arrange() {
    const hidden = this._settings.get_strv("hidden-buttons");
    // As if the user had hidden it. The menu says why.
    if (this._reason) hidden.push("screen");
    this._toolbar?.arrange(hidden);
  }

  _barInTheWay(isOpening) {
    if (!this._place?.isAutoHide) return this._place;
    if (!isOpening) return null;
    const { bar, screen, isRight } = this._place;
    const width = TAB * (bar.width / WIDTH);
    const x = isRight ? bar.x + bar.width - width : bar.x;
    return { bar: { ...bar, x, width }, screen };
  }

  // For the toolbar and the menu alike. `on` is what is wanted.
  _switch(name, on) {
    const ask = {
      camera: () => this._service.setCamera(on),
      microphone: () => this._service.setMicrophone(on),
      // The command also works if the service does not.
      power: () =>
        this._last
          ? this._service.setPower(on)
          : this._program.run("screen", on ? "on" : "off"),
    }[name];
    const tooLate = `${NAMES[name]} did not turn ${on ? "on" : "off"} in time`;
    this._do(
      name,
      async () => {
        const problem = await this._inTime(ask(), tooLate);
        if (problem) this._service?.refresh();
        await this._look();
        return problem;
      },
      on,
    );
  }

  // The answer of `work`, or `tooLate` if there is none in time.
  _inTime(work, tooLate) {
    const limits = this._limits;
    return new Promise((resolve) => {
      const timer = GLib.timeout_add_seconds(
        GLib.PRIORITY_DEFAULT,
        LIMIT,
        () => {
          limits.delete(timer);
          resolve(tooLate);
          return GLib.SOURCE_REMOVE;
        },
      );
      limits.add(timer);
      work.then((problem) => {
        if (limits.delete(timer)) GLib.source_remove(timer);
        resolve(problem);
      });
    });
  }

  // Nothing stays behind: the reserved space goes with it.
  _removeToolbar() {
    this._toolbar?.destroy();
  }

  _syncIcon() {
    const isWanted = this._settings.get_boolean("show-icon");
    if (!isWanted) {
      this._indicator?.destroy();
    } else if (!this._indicator) {
      this._indicator = new Indicator(
        this.dir.get_child("icons"),
        this.metadata["version-name"],
        {
          opened: () => {
            this._service.refresh();
            this._look();
            this._lookForUpdate();
          },
          sign: () => this._do("sign", () => this._service.addSignature()),
          sketch: () => this._do("sketch", () => this._service.sketch()),
          numberPad: () => this._pad.toggle(),
          toolbar: () =>
            this._settings.set_boolean(
              "show-toolbar",
              !this._settings.get_boolean("show-toolbar"),
            ),
          camera: (on) => this._switch("camera", on),
          microphone: (on) => this._switch("microphone", on),
          power: (on) => this._switch("power", on),
          brightness: (percent) => this._setBrightness(percent),
          restart: () => this._restart(),
          onOff: () => this._turnOnOrOff(),
          settings: () => this.openPreferences(),
          about: () => {
            this._settings.set_boolean("open-about", true);
            this.openPreferences();
          },
        },
      );
      // At logout GNOME removes it by itself.
      this._indicator.button.connect("destroy", () => {
        this._indicator = null;
      });
      Main.panel.addToStatusArea(this.uuid, this._indicator.button);
      this._update();
    }
  }

  _update() {
    // While nobody knows, for example during a restart, nothing moves.
    const { reason } = this._last ?? this._aside ?? { reason: this._reason };
    if (reason !== this._reason) {
      this._reason = reason;
      this._arrange();
    }
    this._toolbar?.update(this._last, this._busy, this._pad?.isOpen ?? false);
    const isTurnedOff = this._program.isTurnedOff();
    this._indicator?.update(
      health({
        isTurnedOff,
        isMissing: this._isMissing,
        state: this._last,
        aside: this._aside,
      }),
      {
        isTurnedOff,
        hasToolbar: this._settings.get_boolean("show-toolbar"),
        // Not whether GNOME has the monitor: it notices 3 to 4 seconds late.
        power:
          (this._last ?? this._aside)?.power ??
          (find(LOWER) >= 0 ? "on" : "off"),
        reason: this._reason,
        // A dark one that InkDock can light is only away for now.
        isScreenMissing: find(LOWER) < 0 && this._reason !== "",
        state: this._last,
        hasPad: this._pad?.isOpen ?? false,
        isUpdated: this._isUpdated ?? false,
        busy: this._busy,
      },
    );
  }

  // Without the service, the command can still say what is off.
  async _look() {
    if (this._last || !this._program) return;
    const found = await this._program.status();
    if (!this._program || this._last) return;
    this._aside = found;
    this._update();
  }

  // The files may be newer than what GNOME has loaded.
  _lookForUpdate() {
    const file = this.dir.get_child("metadata.json");
    file.load_contents_async(null, (_, result) => {
      if (!this._settings) return;
      try {
        const [, bytes] = file.load_contents_finish(result);
        const text = new TextDecoder().decode(bytes);
        this._isUpdated = isWaiting(text, this.metadata["version-name"]);
      } catch {
        // Being replaced or removed right now.
        this._isUpdated = false;
      }
      this._update();
    });
  }

  // Gives the service time to start before its absence is called a problem.
  _wait() {
    this._stopWaiting();
    if (this._last) return;
    this._look();
    this._timer = GLib.timeout_add_seconds(
      GLib.PRIORITY_DEFAULT,
      PATIENCE,
      () => {
        this._timer = 0;
        this._isMissing = true;
        this._update();
        return GLib.SOURCE_REMOVE;
      },
    );
  }

  _stopWaiting() {
    if (this._timer) GLib.source_remove(this._timer);
    this._timer = 0;
    this._isMissing = false;
  }

  _restart() {
    this._do("inkdock", async () => {
      const problem = await this._program.run("restart");
      if (!this._program || problem) return problem;
      this._removeToolbar();
      this._sync();
      this._notice("view-refresh-symbolic", "InkDock restarted");
      return null;
    });
  }

  _turnOnOrOff() {
    this._do("inkdock", () =>
      this._program.isTurnedOff() ? this._program.run("on") : this._turnOff(),
    );
  }

  async _turnOff() {
    const state = this._last ?? (await this._program.status());
    if (!this._program) return null;
    const off = ["camera", "microphone"].filter((w) => state?.[w] === "off");
    if (off.length > 0) {
      this._question = new Question();
      const answer = await this._question.ask(off);
      this._question = null;
      if (!answer || !this._program) return null;
      const words = { camera: "camera", microphone: "mic" };
      for (const what of answer === "on" ? off : []) {
        const problem = await this._program.run(words[what], "on");
        if (problem || !this._program) return problem;
      }
    }
    return this._program.run("off");
  }

  _changed() {
    const before = this._last;
    const now = this._service.state();
    this._last = now;
    if (now) {
      this._aside = null;
      this._stopWaiting();
    } else if (before) {
      this._wait();
    }
    this._update();
    if (before && now) this._announce(before, now);
    else if (now) this._announceCamera(now);
    else this._camera = null;
  }

  // Whoever made the change: a button, a key or another program.
  _announce(before, now) {
    this._announceCamera(now);
    if (now.microphone !== before.microphone) {
      if (now.microphone === "on")
        this._notice("microphone-sensitivity-high-symbolic", "Microphone on");
      else if (now.microphone === "off")
        this._notice("microphone-disabled-symbolic", "Microphone off");
    }
    if (now.power !== before.power) {
      if (now.power === "on")
        this._notice("video-display-symbolic", "Screen on");
      else if (now.power === "off") {
        // The key can't bring it back if InkDock may not switch it.
        const text = now.reason ? "Screen off" : SCREEN_OFF;
        this._notice("video-display-symbolic", text);
        this._keepNotice("video-display-symbolic", text);
      }
    }
    // The slider shows its own changes.
    const isOurs =
      this._busy.has("brightness") || now.brightness === this._sent;
    if (now.brightness !== before.brightness) {
      if (!isOurs)
        this._notice(
          "display-brightness-symbolic",
          "Lower screen",
          now.brightness / 100,
        );
      this._sent = null;
    }
  }

  // Only states that last. A camera plugged in while off is off again a moment
  // later, which is no news.
  _announceCamera({ camera, cameraProblems }) {
    const texts = {
      on: ["camera-video-symbolic", CAMERA_ON],
      off: ["camera-disabled-symbolic", "Camera off"],
      blocked: [
        "dialog-warning-symbolic",
        `Can't turn off: ${cameraProblems.join(", ")}`,
      ],
    };
    const text = texts[camera];
    if (!text) return;
    const isNews = this._camera && this._camera !== text[1];
    this._camera = text[1];
    if (!isNews) return;
    this._notice(...text);
    if (camera === "on") this._keepNotice(...text);
  }

  _notice(icon, text, level) {
    this._dropNotice();
    this._show(icon, text, level);
  }

  // Stops as soon as something else is shown, for example the volume.
  _keepNotice(icon, text) {
    let left = LONGER;
    // Not timeout_add_seconds, which may be late by most of a second.
    this._notices = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1000, () => {
      const isOurs = Main.osdWindowManager._osdWindows.some(
        (w) => w.visible && w._label.text === text,
      );
      if (isOurs) this._show(icon, text);
      left -= 1;
      if (isOurs && left > 0) return GLib.SOURCE_CONTINUE;
      this._notices = 0;
      return GLib.SOURCE_REMOVE;
    });
  }

  _dropNotice() {
    if (this._notices) GLib.source_remove(this._notices);
    this._notices = 0;
  }

  _show(icon, text, level) {
    const main = find(MAIN);
    const index = main >= 0 ? main : Main.layoutManager.primaryIndex;
    if (index < 0 || index >= Main.layoutManager.monitors.length) return;
    Main.osdWindowManager.showOne(index, Gio.ThemedIcon.new(icon), text, level);
  }

  // One request at a time for each name. `wanted` is true or false for what is
  // turned on or off.
  async _do(name, request, wanted = null) {
    if (this._busy.has(name)) return;
    const busy = this._busy;
    busy.set(name, wanted);
    this._update();
    const problem = await request();
    busy.delete(name);
    // Turned off, or off and on again, in the meantime.
    if (this._busy !== busy) return;
    if (problem) this._notice("dialog-warning-symbolic", problem);
    this._update();
  }

  // A moving finger gives many values. Only the newest one is sent next.
  _setBrightness(percent) {
    this._wanted = percent;
    this._do("brightness", async () => {
      let problem = null;
      while (this._wanted !== null && this._service && !problem) {
        const next = this._wanted;
        this._wanted = null;
        this._sent = next;
        problem = await this._service.setBrightness(next);
      }
      this._wanted = null;
      return problem;
    });
  }
}
