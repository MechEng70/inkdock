// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Only for the private test sessions made by tests/draw.sh. The tests call the
// functions of `globalThis.t` through GNOME Shell's own Eval.

import Clutter from "gi://Clutter";
import Fake from "gi://Fake";
import Gio from "gi://Gio";
import GLib from "gi://GLib";
import GObject from "gi://GObject";
import Shell from "gi://Shell";
import St from "gi://St";
import System from "system";
import * as Main from "resource:///org/gnome/shell/ui/main.js";
import { Extension } from "resource:///org/gnome/shell/extensions/extension.js";

const now = () => GLib.get_monotonic_time();

// Sees every picture of the main screen just before it is shown.
const Eye = GObject.registerClass(
  class Eye extends Clutter.Actor {
    vfunc_paint(context) {
      this.look?.(context.get_framebuffer());
    }
  },
);

class Tools {
  constructor() {
    this.Clutter = Clutter;
    this._seat = global.stage.context.get_backend().get_default_seat();
    const make = (type) => this._seat.create_virtual_device(type);
    const { POINTER_DEVICE, TOUCHSCREEN_DEVICE, KEYBOARD_DEVICE } =
      Clutter.InputDeviceType;
    this.mouse = make(POINTER_DEVICE);
    this.finger = make(TOUCHSCREEN_DEVICE);
    this.keyboard = make(KEYBOARD_DEVICE);
    this.pen = Fake.Pen.new(global.backend, this._seat, 0x2f29);
    this.pen.watch(global.stage);
    // The pen of the lower screen.
    this.pen2 = Fake.Pen.new(global.backend, this._seat, 0x2f2a);
  }

  key(name) {
    for (const state of [Clutter.KeyState.PRESSED, Clutter.KeyState.RELEASED])
      this.keyboard.notify_keyval(now(), Clutter[`KEY_${name}`], state);
  }

  hold(name, isDown) {
    const { PRESSED, RELEASED } = Clutter.KeyState;
    const state = isDown ? PRESSED : RELEASED;
    this.keyboard.notify_keyval(now(), Clutter[`KEY_${name}`], state);
  }

  drag(x, y, toX, toY) {
    this.finger.notify_touch_down(now(), 0, x, y);
    for (let i = 1; i <= 10; i++)
      this.finger.notify_touch_motion(
        now(),
        0,
        x + ((toX - x) * i) / 10,
        y + ((toY - y) * i) / 10,
      );
    this.finger.notify_touch_up(now(), 0);
  }

  click(x, y) {
    this.mouse.notify_absolute_motion(now(), x, y);
    for (const state of [
      Clutter.ButtonState.PRESSED,
      Clutter.ButtonState.RELEASED,
    ])
      this.mouse.notify_button(now(), Clutter.BUTTON_PRIMARY, state);
  }

  // One half of a click, with any button.
  button(number, isDown) {
    const { PRESSED, RELEASED } = Clutter.ButtonState;
    this.mouse.notify_button(now(), number, isDown ? PRESSED : RELEASED);
  }

  point(x, y) {
    this.mouse.notify_absolute_motion(now(), x, y);
  }

  tap(x, y) {
    this.finger.notify_touch_down(now(), 0, x, y);
    this.finger.notify_touch_up(now(), 0);
  }

  // Every part of the shell with this name.
  find(name, from = global.stage) {
    for (const child of from.get_children()) {
      const found = child.name === name ? child : this.find(name, child);
      if (found) return found;
    }
    return null;
  }

  // One of two fingers.
  touch(what, slot, x, y) {
    if (what === "down") this.finger.notify_touch_down(now(), slot, x, y);
    else if (what === "move")
      this.finger.notify_touch_motion(now(), slot, x, y);
    else this.finger.notify_touch_up(now(), slot);
  }

  // Where a screen is that Markup asks about, by its number there.
  screenAt(i) {
    const { place } = this.screens()[i];
    return [place.x, place.y];
  }

  lastScreen() {
    return this.screens().at(-1).id;
  }

  // Sets `isQuiet` when GNOME has handled everything so far and has drawn it.
  settle() {
    this.isQuiet = false;
    let left = 3;
    const id = global.stage.connect("after-update", () => {
      left -= 1;
      if (left > 0) {
        global.stage.queue_redraw();
        return;
      }
      global.stage.disconnect(id);
      this.isQuiet = true;
    });
    global.stage.queue_redraw();
  }

  box(name) {
    const actor = this.find(name);
    if (!actor?.is_mapped()) return null;
    const [x, y] = actor.get_transformed_position();
    const [width, height] = actor.get_transformed_size();
    return { x, y, width, height };
  }

  desk() {
    const pen = this.find("inkdock-markup-pen");
    return {
      screens: Main.layoutManager.monitors.map((m) => [
        m.x,
        m.y,
        m.width,
        m.height,
        global.display.get_monitor_scale(m.index),
      ]),
      focus: global.display.focus_window?.get_title() ?? "",
      windows: global.get_window_actors().map((a) => {
        const w = a.meta_window;
        const r = w.get_frame_rect();
        return [w.get_title(), r.x, r.y, r.width, r.height, w.is_fullscreen()];
      }),
      // Without the names of GNOME's own app bar, which it makes when it likes.
      actors: Main.uiGroup
        .get_children()
        .filter((a) => a.style_class !== "dash-label").length,
      ink: Boolean(this.find("inkdock-markup-ink")),
      pen: Boolean(pen),
      buttons: Boolean(this.find("inkdock-markup-panel")),
      copy: Boolean(this.find("inkdock-markup-copy")),
      stage: global.stage.get_n_children(),
      isReactive: pen?.reactive ?? false,
      overview: Main.overview.visible,
      panel: Main.panel.is_mapped(),
    };
  }

  // For a second after the next `signal`, JavaScript tidies up its memory again and
  // again, as it does by itself at any time.
  tidyFor(signal) {
    const id = global.display.connect(signal, () => {
      global.display.disconnect(id);
      let left = 50;
      GLib.timeout_add(GLib.PRIORITY_DEFAULT, 20, () => {
        System.gc();
        left -= 1;
        return left > 0 ? GLib.SOURCE_CONTINUE : GLib.SOURCE_REMOVE;
      });
    });
  }

  // The Markup of InkDock itself, which GNOME has started.
  adopt() {
    const { stateObj } = Main.extensionManager.lookup("inkdock@inkdock.org");
    globalThis.inkdock = stateObj;
    globalThis.markup = stateObj._markup;
    this.settings = stateObj._settings;
  }

  // Stands in for the rest of the extension.
  load(folder) {
    this.notices = [];
    this.starts = {
      "markup-color": "red",
      "markup-width": "medium",
      "markup-ask": true,
      "markup-screen": "",
    };
    this.taken = [{ x: 0, y: 1200, width: 208, height: 576 }];
    const dir = Gio.File.new_for_path(folder);
    St.ThemeContext.get_for_stage(global.stage)
      .get_theme()
      .load_stylesheet(dir.get_child("stylesheet.css"));
    import(dir.get_child("screens.js").get_uri())
      .then(({ allScreens }) => {
        this.screens = allScreens;
      })
      .catch((e) => console.error(`JS ERROR ${e}`));
    import(dir.get_child("markup.js").get_uri())
      .then(({ Markup }) => {
        globalThis.markup = new Markup({
          settings: {
            get_string: (name) => this.starts[name],
            get_boolean: (name) => this.starts[name],
            set_string: (name, value) => (this.starts[name] = value),
          },
          folder: dir,
          getTaken: () => this.taken,
          getSide: () => "left",
          getOurs: () => [],
          notice: (_, text) => this.notices.push(text),
          onChange: () => {},
          dress: (actor) => actor.add_style_class_name("inkdock-look-dark"),
        });
      })
      .catch((e) => console.error(`JS ERROR ${e}\n${e.stack}`));
  }

  now() {
    return now();
  }

  icon() {
    return new Gio.ThemedIcon({ name: "audio-volume-high-symbolic" });
  }

  // GNOME's setting for animations. It is off in these sessions, and GNOME also
  // leaves them out when it draws without a graphics chip, as here.
  animate(isOn) {
    const settings = St.Settings.get();
    if (isOn) settings.uninhibit_animations();
    else settings.inhibit_animations();
    new Gio.Settings({ schema_id: "org.gnome.desktop.interface" }).set_boolean(
      "enable-animations",
      isOn,
    );
  }

  hasAnimations() {
    return St.Settings.get().enable_animations;
  }

  // Makes GNOME's message on the main screen go away slowly, and notes whether
  // something cuts that short. Then GNOME would never clean up after it.
  fade() {
    this.wasCut = false;
    const actor = Main.osdWindowManager._osdWindows[0];
    // Animations are off in these sessions, so it is made by hand.
    const fade = new Clutter.PropertyTransition({
      property_name: "opacity",
      duration: 5000,
      interval: new Clutter.Interval({ value_type: GObject.TYPE_UINT }),
    });
    fade.set_to(0);
    actor.add_transition("opacity", fade);
    fade.connect("stopped", (_, isFinished) => (this.wasCut ||= !isFinished));
  }

  window(title) {
    return global
      .get_window_actors()
      .map((a) => a.meta_window)
      .find((w) => w.get_title()?.startsWith(title));
  }

  place(title, x, y, width, height, isAbove) {
    const w = this.window(title);
    w.move_resize_frame(true, x, y, width, height);
    if (isAbove) w.make_above();
  }

  // Of all screens, only of the main one, or of a part ([x, y, width, height]),
  // which takes less time.
  picture(path, isAll, part) {
    this.isSaved = false;
    const out = Gio.File.new_for_path(path).replace(null, false, 0, null);
    const { width, height } = Main.layoutManager.primaryMonitor;
    const all = global.stage;
    const camera = new Shell.Screenshot();
    camera.screenshot_area(
      ...(part ??
        (isAll ? [0, 0, all.width, all.height] : [0, 0, width, height])),
      out,
      (_, result) => {
        camera.screenshot_area_finish(result);
        out.close(null);
        this.isSaved = true;
      },
    );
  }

  // An experiment, not a part of Markup: a live, smaller copy of the last screen
  // on the main one. A copy of the windows alone cannot show itself. A copy of
  // everything can, unless it is beside uiGroup and not in it.
  copy(isAll) {
    this._copy?.destroy();
    this._copy = null;
    if (isAll === undefined) return;
    const from = Main.layoutManager.monitors.at(-1);
    const place = { x: 480, y: 120, width: 960, height: 540 };
    const scale = place.width / from.width;
    this._copy = new Clutter.Actor({ ...place, clip_to_allocation: true });
    this._copy.add_child(
      new Clutter.Clone({
        source: isAll ? Main.uiGroup : global.window_group,
        scale_x: scale,
        scale_y: scale,
        x: -from.x * scale,
        y: -from.y * scale,
      }),
    );
    (isAll ? global.stage : Main.uiGroup).add_child(this._copy);
  }

  // Lines all over the screen, made without the pen, which would take long.
  scribble(count) {
    const { _sheet: sheet } = globalThis.markup;
    const { width, height } = sheet.size;
    for (let n = 0; n < count; n++) {
      sheet.start([n / count, 0.2, 0.6], n % 10 === 9);
      for (let i = 0; i < 40; i++)
        sheet.add({
          x: ((n * 97) % (width - 600)) + 12 * i + 40,
          y: ((n * 61) % (height - 200)) + 40 * Math.sin(i / 5) + 80,
          radius: n % 10 === 9 ? 23 : 3 + (i % 4),
        });
      sheet.finish();
    }
  }

  // How long `work` takes, and until its picture is on the screen.
  clock(work) {
    this.time = null;
    const start = now();
    work();
    const done = now();
    const id = this.pen.connect("shown", (_, shown) => {
      if (shown < done) return;
      this.pen.disconnect(id);
      this.time = [(done - start) / 1000, (shown - start) / 1000];
    });
  }

  // When a change of the last screen is drawn there and in the copy.
  race() {
    const run = { there: [], here: [] };
    this.run = run;
    const monitors = Main.layoutManager.monitors;
    const eyes = [
      [monitors.at(-1), 300, 300, run.there],
      [monitors[0], (480 + 480) * 1.5, (120 + 270) * 1.5, run.here],
    ].map(([{ x, y, width, height }, px, py, seen]) => {
      const eye = new Eye({ x, y, width, height });
      let last = null;
      eye.look = (framebuffer) => {
        const [red] = Fake.Pen.look(framebuffer, px, py, 1, 1);
        if (last !== null && red !== last) seen.push(now());
        last = red;
      };
      global.stage.add_child(eye);
      return eye;
    });
    this.endRace = () => eyes.forEach((eye) => eye.destroy());
  }

  // Draws the points and notes for each one when a picture with it was painted
  // and when that picture was shown. `points` are x, y, pressure in one list,
  // with lifts between the lines. `isFar`: looks at the other screen and not at
  // the copy, where the pen is.
  measure(lines, interval, isFar) {
    const main = Main.layoutManager.primaryMonitor;
    const { _scale: far, _sheet: sheet } = globalThis.markup ?? {};
    const screen = isFar
      ? Main.layoutManager.monitors.find(
          (m) => m.x === sheet.place.x && m.y === sheet.place.y,
        )
      : main;
    const seenAt = (x, y) => {
      if (!isFar) return [(x - screen.x) * scale, (y - screen.y) * scale];
      const { area, size } = far;
      return [
        ((x - area.x) * size.width) / area.width,
        ((y - area.y) * size.height) / area.height,
      ];
    };
    const scale = global.display.get_monitor_scale(screen.index);
    const run = { results: [], isDone: false, frames: 0, looks: 0 };
    this.run = run;
    const eye = new Eye({
      x: screen.x,
      y: screen.y,
      width: screen.width,
      height: screen.height,
    });
    // Not in uiGroup, where it would make GNOME draw a copy of all again.
    global.stage.add_child(eye);
    let waiting = [];
    let painted = [];
    let line = null;
    const before = new Map();
    const pixel = (data, box, p) => {
      const at = 4 * ((p.py - box.y) * box.width + (p.px - box.x));
      return [data[at], data[at + 1], data[at + 2]];
    };
    const read = (framebuffer, points) => {
      const xs = points.map((p) => p.px);
      const ys = points.map((p) => p.py);
      const box = { x: Math.min(...xs), y: Math.min(...ys) };
      box.width = Math.max(...xs) - box.x + 1;
      box.height = Math.max(...ys) - box.y + 1;
      const data = Fake.Pen.look(
        framebuffer,
        box.x,
        box.y,
        box.width,
        box.height,
      );
      return points.map((p) => pixel(data, box, p));
    };
    eye.look = (framebuffer) => {
      const start = now();
      if (!line) return;
      run.frames += 1;
      if (!line.isPlaying) {
        // The clean picture, before the pen comes. The first point has its ink
        // from putting the pen down, so it does not count.
        read(framebuffer, line.points).forEach((c, i) => before.set(i, c));
        line.isSeen = true;
        return;
      }
      const times = this.pen.get_times();
      while (line.next < times.length && times[line.next] > 0) {
        waiting.push(line.next);
        line.next += 1;
      }
      if (waiting.length === 0) return;
      const colors = read(
        framebuffer,
        waiting.map((i) => line.points[i]),
      );
      waiting = waiting.filter((i, k) => {
        const old = before.get(i);
        const change = colors[k].reduce(
          (s, v, c) => s + Math.abs(v - old[c]),
          0,
        );
        if (change < 60) return true;
        painted.push({ sent: times[i], painted: start });
        return false;
      });
      run.looks += now() - start;
    };
    const signals = [
      this.pen.connect("shown", (_pen, shown, x, y) => {
        if (x !== screen.x || y !== screen.y) return;
        painted = painted.filter((p) => {
          if (shown < p.painted) return true;
          run.results.push([p.painted - p.sent, shown - p.sent]);
          return false;
        });
      }),
    ];
    const pause = (ms) =>
      new Promise((resolve) =>
        GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
          resolve();
          return GLib.SOURCE_REMOVE;
        }),
      );
    const all = async () => {
      this.pen.near(true);
      for (const [n, points] of lines.entries()) {
        this.pen.move(points[0], points[1], 0);
        await pause(60);
        // The layer has put itself on top. From below it one would see the
        // picture before.
        global.stage.set_child_above_sibling(eye, null);
        const list = [];
        for (let i = 0; i < points.length; i += 3) {
          const [px, py] = seenAt(points[i], points[i + 1]).map(Math.round);
          list.push({ px, py });
        }
        before.clear();
        waiting = [];
        line = { points: list, isPlaying: false, isSeen: false, next: 1 };
        eye.queue_redraw();
        while (!line.isSeen) await pause(5);
        this.pen.tip(true);
        // Not in step with the pictures.
        await pause(20 + ((n * 7) % 9));
        this.pen.play(points, interval);
        line.isPlaying = true;
        while (this.pen.is_playing()) await pause(10);
        for (let i = 0; i < 40 && (waiting.length || painted.length); i++)
          await pause(10);
        run.lost = (run.lost ?? 0) + waiting.length;
        this.pen.tip(false);
        line = null;
      }
      this.pen.near(false);
      signals.forEach((s) => this.pen.disconnect(s));
      eye.destroy();
      run.isDone = true;
    };
    all().catch((e) => {
      run.problem = `${e}\n${e.stack}`;
      run.isDone = true;
    });
  }
}

// Kept while the lock screen turns this off. GNOME would still know the pens.
let tools = null;

export default class Helper extends Extension {
  enable() {
    Main.sessionMode.hasOverview = false;
    global.context.unsafe_mode = true;
    tools ??= new Tools();
    globalThis.t = tools;
  }

  disable() {
    delete globalThis.t;
  }
}
