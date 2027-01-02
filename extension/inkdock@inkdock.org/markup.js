// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Markup: writing with the pen over everything on the main screen, or on another
// one with a live copy of it on the main screen. GNOME draws it, so every mistake
// in here matters: whatever goes wrong, Markup ends and takes everything of its
// own with it.
//
// The parts: sheet.js shows the ink on one screen, penlayer.js takes the pen on
// the main one, scale.js is between them, copy.js is the live copy of another
// screen, markuppanel.js has the buttons.

import Clutter from "gi://Clutter";
import Gio from "gi://Gio";
import GLib from "gi://GLib";
import Shell from "gi://Shell";
import St from "gi://St";
import System from "system";
import * as Main from "resource:///org/gnome/shell/ui/main.js";
import { PACKAGE_VERSION } from "resource:///org/gnome/shell/misc/config.js";
import { matching } from "./arrange.js";
import { Copy } from "./copy.js";
import { CustomColors } from "./customcolors.js";
import { Drawing } from "./drawing.js";
import { EscapeKey } from "./escapekey.js";
import {
  COLORS,
  ERASER,
  HIGHLIGHTER,
  PLACES,
  WIDTHS,
  colorOf,
  parse,
  withChanged,
  withColor,
  withoutColor,
} from "./inks.js";
import { isKnown } from "./computer.js";
import { MarkupPanel } from "./markuppanel.js";
import { isPen } from "./autohide.js";
import { PenWatch } from "./pen.js";
import { PenLayer } from "./penlayer.js";
import { openPressure } from "./pressure.js";
import { Scale } from "./scale.js";
import { LOWER, allScreens, density, find, mainIndex } from "./screens.js";
import { Sheet } from "./sheet.js";
import { whyNot } from "./tested.js";
import { watchRoom } from "./windows.js";

const SCREEN = 310; // Millimetres, the width of the main screen of the UX8402VV.
const WARNING = "dialog-warning-symbolic";
const ALL_USED = "All 8 places are used. Hold a color to change or delete it.";
const THERE = "You have that color already. It is chosen now.";
const KINDS = ["pen", "highlighter"];

const isQuick = (color) => COLORS.some((c) => c.color === color);

export class Markup {
  // `settings` are those of InkDock and `folder` where it is installed.
  // `getTaken` gives what the panel must not cover, `getSide` the toolbar's side.
  // `getOurs` gives what else of InkDock can be on the screen and must not be in a
  // saved picture.
  // `notice` shows an icon and a text. `onChange` runs when Markup starts or
  // ends. `dress` gives an actor the chosen theme.
  constructor({
    settings,
    folder,
    getTaken,
    getSide,
    getOurs,
    notice,
    onChange,
    dress,
  }) {
    this._settings = settings;
    this._folder = folder;
    this._getTaken = getTaken;
    this._getSide = getSide;
    this._getOurs = getOurs;
    this._notice = notice;
    this._onChange = onChange;
    this._dress = dress;
    this.offerFor = 5; // Seconds to bring the ink back.
    this._kept = null;
    this._custom = new CustomColors((...lists) => this._showCustom(...lists));
    this._pen = new PenWatch(() => GLib.get_monotonic_time() / 1000);
    this._target = null; // The screen that shows the ink, see screens.js.
    // By the name of the screen: { drawing, size }, with the pixels it is for.
    this._drawings = new Map();
    this._screens = []; // Those at the start.
    this._isAside = false; // The copy, while GNOME shows something of its own.
    // The numbers of those that came under the copy. Not the windows themselves:
    // GNOME makes a new object for one that nobody held, so a WeakSet forgets it.
    this._newWindows = new Set();
    this._idle = 0;
    this._view = null; // What the copy shows, also while it is away.
    this._isAsking = false; // For the screen, before the start.
    this._offerTimer = 0;
    this._offerFilter = 0;
    this._gcTimer = 0;
    this._pressure = null;
    this._escape = new EscapeKey(() => this.end("Escape"));
    // Why it can't be used, or empty.
    this.problem = whyNot(PACKAGE_VERSION);
    if (!this.problem)
      openPressure(folder.get_path()).then((read) => {
        this._pressure = read;
      });
  }

  destroy() {
    this._isGone = true;
    this._stopAsking();
    this._remove();
    this._forget();
    this._escape.destroy();
    if (this._gcTimer) GLib.source_remove(this._gcTimer);
    this._gcTimer = 0;
  }

  get isOn() {
    return Boolean(this._isOn);
  }

  // Whether the main screen is covered by a copy.
  get isCopying() {
    return Boolean(this._copy);
  }

  // Shows a message in the panel.
  say(text) {
    this._panel?.say(text);
  }

  // Where the panel is, or null.
  get box() {
    return this._panel?.box ?? null;
  }

  toggle() {
    if (this._isOn) this.end("the button");
    else if (this._isAsking) this._stopAsking();
    else this.start();
  }

  start() {
    if (this._isOn || this._isGone) return;
    if (this.problem) {
      this._notice(WARNING, this.problem);
      return;
    }
    if (Main.sessionMode.isLocked) return;
    this._stopAsking();
    const screens = allScreens();
    const last = matching(this._settings.get_string("markup-screen"), screens);
    const hasOthers = screens.some((s) => s.kind === "other");
    if (!hasOthers) this._startOn(screens.find((s) => s.kind === "main"));
    else if (last && !this._settings.get_boolean("markup-ask"))
      this._startOn(last);
    else this._ask(screens, last);
  }

  // Nothing is taken meanwhile, there is only the panel.
  _ask(screens, last) {
    this._forget();
    try {
      this._isAsking = true;
      this._endWithScreens(() => this._stopAsking());
      this._addPanel();
      this._panel.showScreens(screens, last?.id, false);
    } catch (e) {
      console.error(`InkDock: Markup can't ask: ${e}\n${e.stack}`);
      this._stopAsking();
      this._notice(WARNING, "Markup could not start");
    }
  }

  _stopAsking(keepsPanel = false) {
    if (!this._isAsking) return;
    this._isAsking = false;
    Main.layoutManager.disconnectObject(this);
    Main.sessionMode.disconnectObject(this);
    if (!keepsPanel) this._dropPanel();
  }

  // With other screens, or with the lock screen.
  _endWithScreens(end) {
    Main.layoutManager.connectObject(
      "monitors-changed",
      () => end("the screens changed"),
      this,
    );
    Main.sessionMode.connectObject(
      "updated",
      () => {
        if (Main.sessionMode.isLocked) end("the screen was locked");
      },
      this,
    );
  }

  // `kept` is what Bring back has.
  _startOn(target, kept = null) {
    if (!target) return;
    try {
      // Without a way out it does not start, and the offer stays.
      this._escape.take();
    } catch (e) {
      console.warn(`InkDock: Markup did not start: ${e.message}`);
      this._stopAsking();
      this._notice(WARNING, "Markup could not start");
      return;
    }
    this._stopAsking(true);
    this._forget();
    try {
      this._isOn = true;
      this._begin(target, kept);
    } catch (e) {
      console.error(`InkDock: Markup did not start: ${e}\n${e.stack}`);
      this._remove();
      this._notice(WARNING, "Markup could not start");
    }
    this._onChange();
  }

  _begin(target, kept) {
    this._endWithScreens((reason) => this.end(reason));
    // Otherwise GNOME can show a fullscreen window without what is above it.
    global.compositor.disable_unredirect();
    this._isAlone = true;
    this._screens = allScreens();
    this._watchDesktop();
    this._drawings = kept?.drawings ?? new Map();
    this._view = kept?.view ?? null;
    this._tools = kept?.tools ?? {
      kind: "pen",
      pen: this._firstColor("pen"),
      width: this._settings.get_string("markup-width"),
      highlighter: this._firstColor("highlighter"),
      isErasing: false,
    };
    if (this._panel) this._panel.showButtons();
    else this._addPanel();
    this._panel.setChoice(allScreens().some((s) => s.kind === "other"));
    this._open(target);
    this._panel.setCustom(this._custom.colors);
    this._custom.watch();
    this._pen.changed(isPen(global.backend.get_last_input_device()));
    global.backend.connectObject(
      "last-device-changed",
      (_, device) => this._pen.changed(isPen(device)),
      this,
    );
  }

  // What GNOME shows of its own on the main screen would be under the copy, and
  // would still take the keyboard and the buttons: a question for a password, the
  // end of the session, the overview, a menu. So the copy goes meanwhile. A window
  // that comes there and takes the keyboard is a reason for a pause.
  _watchDesktop() {
    this._newWindows.clear();
    const look = () => {
      // Later, when GNOME has counted, and the window has its place.
      this._idle ||= GLib.idle_add(GLib.PRIORITY_DEFAULT, () => {
        this._idle = 0;
        this._safely(() => this._makeRoom());
        return GLib.SOURCE_REMOVE;
      });
    };
    global.stage.connectObject("notify::is-grabbed", look, this);
    global.display.connectObject(
      "window-created",
      (_, window) => this._newWindows.add(window.get_id()),
      "notify::focus-window",
      look,
      this,
    );
  }

  _makeRoom() {
    // Not `is_grabbed` of the stage: that is also true while a window is moved.
    const isAsking = Main.modalCount > 0;
    if (isAsking && this._copy) {
      this._pauseOrGoOn();
      this._isAside = true;
    } else if (!isAsking && this._isAside) this._pauseOrGoOn();
    const window = global.display.focus_window;
    if (!this._copy || window?.get_monitor() !== mainIndex()) return;
    if (this._newWindows.delete(window.get_id())) this._pauseOrGoOn();
  }

  // The ink and the pen for one screen.
  _open(target) {
    this._target = target;
    const size = pixelsOf(target);
    const old = this._drawings.get(target.id);
    const drawing =
      old && isSameSize(old.size, size) ? old.drawing : new Drawing();
    this._drawings.set(target.id, { drawing, size });
    this._sheet = new Sheet(target.index, drawing);
    this._watch("_sheet");
    this._home.add_child(this._sheet.actor);
    if (target.kind === "other") this._giveKeyboard(target.index);
    this._takePen();
    this._refresh();
  }

  _close() {
    this._dropPen();
    this._dropCopy();
    const sheet = this._sheet;
    this._sheet = null;
    sheet?.actor.destroy();
  }

  // Another screen. What was written on the first one is there again when one
  // comes back to it.
  _goTo(target) {
    if (target.id !== this._target.id) {
      this._close();
      this._view = null;
      this._open(target);
    }
    this._panel.showButtons();
  }

  // Beside everything that the copy shows, or else it would show itself.
  get _home() {
    return this._target.kind === "other" ? global.stage : Main.uiGroup;
  }

  // The slides are on the other screen, and what is on this one can't be seen. So
  // the next key is for the slides. Nothing is raised or moved.
  _giveKeyboard(index) {
    if (global.display.focus_window?.get_monitor() === index) return;
    const windows = global.workspace_manager
      .get_active_workspace()
      .list_windows()
      .filter(
        (w) =>
          w.get_monitor() === index &&
          !w.minimized &&
          !w.is_skip_taskbar() &&
          w.showing_on_its_workspace(),
      );
    global.display
      .sort_windows_by_stacking(windows)
      .at(-1)
      ?.focus(global.get_current_time());
  }

  // If GNOME takes away a part of it, the rest goes too.
  _watch(name) {
    const part = this[name];
    part.actor.connect("destroy", () => {
      // A pause takes the pen layer away on purpose.
      if (this._isOn && this[name] === part)
        this.end("GNOME removed a part of it");
    });
  }

  _addPanel() {
    this._panel = new MarkupPanel(this._folder.get_child("icons"), {
      color: (color) => this._choose(color),
      adding: () => this._add(),
      pick: (color, old) => this._pick(color, old),
      delete: (color) => this._delete(color),
      isPenNear: () =>
        (this._layer?.isPenNear ?? false) || this._pen.isAtWork(),
      width: (id) => this._set({ kind: "pen", width: id, isErasing: false }),
      highlighter: () =>
        this._set({
          kind:
            this._tools.kind === "highlighter" && !this._tools.isErasing
              ? "pen"
              : "highlighter",
          isErasing: false,
        }),
      eraser: () => this._set({ isErasing: !this._tools.isErasing }),
      undo: () => this._change((sheet) => sheet.undo()),
      redo: () => this._change((sheet) => sheet.redo()),
      clear: () => this._change((sheet) => sheet.clear()),
      pause: () => this._safely(() => this._pauseOrGoOn()),
      save: () => {
        this._save().catch((e) => console.error(`InkDock: ${e}\n${e.stack}`));
      },
      end: () => this.end("the panel"),
      screens: () => this._safely(() => this._showScreens()),
      screen: (id) => this._pickScreen(id),
      cancel: () => {
        if (this._isAsking) this._stopAsking();
        else this._panel.showButtons();
      },
      zoom: (isLarger) => this._look((view) => view.step(isLarger)),
      whole: () => this._look((view) => view.whole()),
      all: () => this._look((view) => view.toggleAll()),
      bringBack: () => this._bringBack(),
      moved: (x, y) => {
        this._at = { x, y };
        this.sync();
      },
      resized: () => this.sync(),
    });
    this._watchPanel();
    this._dress(this._panel.actor);
    // On the screen with the copy it has to be above that.
    const lower = find(LOWER);
    if (lower >= 0 && lower !== mainIndex())
      Main.layoutManager.addChrome(this._panel.actor);
    else global.stage.add_child(this._panel.actor);
    this.sync();
  }

  _showScreens() {
    this._panel.showScreens(allScreens(), this._target.id, true);
  }

  _pickScreen(id) {
    const target = allScreens().find((s) => s.id === id);
    if (!target) return;
    this._settings.set_string("markup-screen", id);
    if (this._isAsking) this._startOn(target);
    else this._safely(() => this._goTo(target));
  }

  // Changes what the copy shows. A line ends there, or it would jump.
  _look(change) {
    this._safely(() => {
      if (!this._copy) return;
      this._sheet.finish();
      change(this._view);
      this._viewChanged();
    });
  }

  _viewChanged() {
    this._copy.show();
    this._scale = this._copy.scale(this._sheet.size);
    this._refresh();
  }

  _watchPanel() {
    const panel = this._panel;
    const stop = watchRoom(() => this.sync());
    panel.actor.connect("destroy", () => {
      stop();
      if (this._panel !== panel) return;
      this._panel = null;
      if (this._isOn) this.end("the panel has gone");
      this._stopAsking();
      this._forget();
    });
  }

  // Puts the panel in its place. Safe to call often.
  sync() {
    if (!this._panel) return;
    const lower = find(LOWER);
    const index = lower >= 0 ? lower : mainIndex();
    if (!Main.layoutManager.monitors[index]) return;
    if (this._panelScreen !== index) this._at = null;
    this._panelScreen = index;
    this._panel.place(
      index,
      this._getTaken(),
      this._at,
      lower >= 0 ? this._getSide() : "bottom",
    );
  }

  _takePen() {
    const { x, y, width, height } =
      Main.layoutManager.monitors[mainIndex()] ?? this._sheet.place;
    const here = { x, y, width, height };
    const { scale_factor: unit } = St.ThemeContext.get_for_stage(global.stage);
    const perMm = isKnown()
      ? here.width / SCREEN
      : density(mainIndex(), unit) * unit;
    if (this._target.kind === "other") {
      this._copy = new Copy({
        here,
        there: this._sheet.place,
        name: this._target.name,
        view: this._view,
        perMm,
        actions: {
          moved: () => this._viewChanged(),
          isPenNear: () => this._layer?.isPenNear ?? false,
          safely: (work, otherwise) => this._safely(work, otherwise),
        },
      });
      this._view = this._copy.view;
      this._watch("_copy");
      this._copy.add(this._sheet.mirror());
      global.stage.add_child(this._copy.actor);
      this._scale = this._copy.scale(this._sheet.size);
    } else this._scale = new Scale(here, this._sheet.size);
    // A millimetre is one of the main screen while all is shown, so that writing
    // feels the same on every screen.
    const { zoom } = this._view ?? { zoom: 1 };
    this._mm = (this._sheet.size.width / this._scale.area.width) * zoom * perMm;
    this._layer = new PenLayer(here, this._pressure ?? (() => 0.4), {
      isHere: (x, y) => this._scale.isIn(x, y),
      isOnButtons: (x, y) => this._panel?.has(x, y) ?? false,
      down: (pen) => this._down(pen),
      move: (pen) => this._move(pen),
      up: () => this._up(),
      near: () => this._copy?.penCame(),
      raise: () => this._raise(),
      safely: (work, otherwise) => this._safely(work, otherwise),
    });
    this._watch("_layer");
    this._home.add_child(this._layer.actor);
    this._raise();
    this._layer.wait();
  }

  // Above the programs and the parts of GNOME Shell, the buttons at the top.
  _raise() {
    const stack = [this._sheet, this._copy, this._layer, this._panel]
      .map((part) => part?.actor)
      .filter(Boolean);
    for (const home of [Main.uiGroup, global.stage]) {
      const own = stack.filter((actor) => actor.get_parent() === home);
      if (own.length === 0 || home.get_last_child() === own.at(-1)) continue;
      for (const actor of own) home.set_child_above_sibling(actor, null);
    }
  }

  _down(pen) {
    this._isSweeping = pen.isEraser || this._tools.isErasing;
    // The line keeps them, whatever is chosen before it ends.
    this._lineTools = this._tools;
    if (!this._isSweeping) {
      const { kind } = this._tools;
      this._sheet.start(parse(this._tools[kind]), kind === "highlighter");
    }
    this._move(pen);
  }

  _move({ x, y, pressure }) {
    const at = this._scale.toInk(x, y);
    if (this._isSweeping) this._sheet.erase(at, ERASER * this._mm);
    // Undo or Clear can end a line while the pen is still down.
    else if (this._sheet.drawing.live)
      this._sheet.add({
        ...at,
        radius: this._radius(pressure, this._lineTools),
      });
  }

  _up() {
    this._isSweeping = false;
    this._sheet.finish();
    this._refresh();
  }

  // In real pixels of the screen with the ink.
  _radius(pressure, { kind, width }) {
    if (kind === "highlighter") return (HIGHLIGHTER.width * this._mm) / 2;
    const { least, most } = widthOf(width);
    // At least two pixels wide, or a projector would show hardly anything.
    return Math.max(((least + (most - least) * pressure) * this._mm) / 2, 1);
  }

  // A color belongs to the pen or to the highlighter, whichever is in use.
  _choose(color) {
    this._set({ [this._tools.kind]: color, isErasing: false });
  }

  _set(tools) {
    this._safely(() => {
      this._tools = { ...this._tools, ...tools };
      this._refresh();
    });
  }

  _change(work) {
    this._safely(() => {
      work(this._sheet);
      this._refresh();
    });
  }

  _refresh() {
    const { kind, isErasing } = this._tools;
    if (kind === "highlighter") this._sheet.prepareHighlighter();
    const { drawing } = this._sheet;
    this._panel?.show({
      ...this._tools,
      color: this._tools[kind],
      isPaused: !this._layer,
      canUndo: drawing.canUndo,
      canRedo: drawing.canRedo,
      hasInk: !drawing.isEmpty,
    });
    this._panel?.setView(this._copy ? this._view : null);
    const size =
      2 * (isErasing ? ERASER * this._mm : this._radius(0.4, this._tools));
    this._layer?.setMark(
      this._scale.toPen(size),
      isErasing ? "rgba(128, 128, 128, 0.3)" : this._tools[kind],
    );
  }

  // The ink stays, and the pen works as usual. A copy goes meanwhile: the pen is
  // for the programs of this screen, and they are under it.
  _pauseOrGoOn() {
    this._isAside = false;
    if (this._layer) {
      this._dropPen();
      this._dropCopy();
    } else this._takePen();
    this._refresh();
  }

  _dropCopy() {
    const copy = this._copy;
    this._copy = null;
    copy?.actor.destroy();
  }

  _dropPen() {
    const layer = this._layer;
    this._layer = null;
    this._isSweeping = false;
    // First, because the drawing itself can be what is broken.
    layer?.destroy();
    this._sheet?.finish();
  }

  // What a tool starts with. The highlighter has none in Settings.
  _firstColor(kind) {
    return kind === "pen"
      ? colorOf(this._settings.get_string("markup-color"))
      : HIGHLIGHTER.color;
  }

  // The custom colors are others than `before`. If a tool has one that is no
  // longer there, it goes back to its first color, also if the sketch pad has
  // deleted it, or gets the one that was put `instead`. Ink that is drawn keeps its
  // color.
  _showCustom(colors, before, instead) {
    if (!this._isOn) return;
    this._safely(() => {
      const isGone = (c) =>
        before.includes(c) && !colors.includes(c) && !isQuick(c);
      const tools = { ...this._tools };
      for (const kind of KINDS)
        if (isGone(tools[kind]))
          tools[kind] = instead ?? this._firstColor(kind);
      this._tools = tools;
      this._panel.setCustom(colors);
      this._refresh();
      this.sync();
    });
  }

  // Changes the custom colors, and goes on with what became of it.
  async _editCustom(work, then) {
    const outcome = await this._custom.edit(work);
    if (this._isOn) this._safely(() => then(outcome));
  }

  _add() {
    this._editCustom(null, () => {
      if (this._custom.colors.length < PLACES) this._panel.showPalette();
      else this._panel.say(ALL_USED);
    });
  }

  // One of the many, as a new custom color or in the place of `old`.
  _pick(color, old = null) {
    const work = isQuick(color)
      ? () => ({ outcome: "there" })
      : (colors) =>
          old ? withChanged(colors, old, color) : withColor(colors, color);
    this._editCustom(work, (outcome) => {
      if (outcome === "full") return this._panel.say(ALL_USED);
      if (outcome === "there" && color !== old) this._panel.say(THERE);
      this._choose(color);
    });
  }

  _delete(color) {
    const having = KINDS.filter((kind) => this._tools[kind] === color);
    let at = 0;
    this._custom.edit((colors) => {
      at = colors.indexOf(color);
      const result = withoutColor(colors, color);
      // Before the buttons are made anew, so that there are as many as before.
      if (result.outcome === "done" && this._isOn)
        this._panel.offerUndo(() => this._putBack(color, at, having));
      return result;
    });
  }

  // `having` are the tools that had it. They get it again, if they have got no
  // other one since.
  _putBack(color, at, having) {
    const work = (colors) => withColor(colors, color, at);
    this._editCustom(work, (outcome) => {
      this._panel.dropUndo();
      if (outcome === "full") return this._panel.say(ALL_USED);
      this._panel.showHint();
      for (const kind of having)
        if (this._tools[kind] === this._firstColor(kind))
          this._tools = { ...this._tools, [kind]: color };
      this._refresh();
    });
  }

  // A picture of the screen with the ink, without our buttons and messages.
  async _save() {
    if (!this._isOn) return;
    const { x, y, width, height } = this._sheet.place;
    this._layer?.hideMark();
    const folder = Gio.File.new_for_path(
      GLib.get_user_special_dir(GLib.UserDirectory.DIRECTORY_PICTURES) ??
        GLib.get_home_dir(),
    );
    const notice = this._notice;
    let file = null;
    try {
      const made = newFile(folder);
      ({ file } = made);
      const camera = new Shell.Screenshot();
      const isTaken = new Promise((resolve, reject) => {
        // The picture itself is taken before this returns. Only writing it to
        // the disk goes on.
        // Of GNOME's messages only what is in them: they fade by themselves, and
        // one that is disturbed in that never goes away.
        const hidden = [
          this._panel?.actor,
          ...this._getOurs(),
          ...Main.osdWindowManager._osdWindows.map((w) => w.get_first_child()),
        ]
          .filter(Boolean)
          .map((actor) => [actor, actor.opacity]);
        for (const [actor] of hidden) actor.opacity = 0;
        try {
          camera.screenshot_area(
            x,
            y,
            width,
            height,
            made.stream,
            (_, result) => {
              try {
                camera.screenshot_area_finish(result);
                made.stream.close(null);
                resolve();
              } catch (e) {
                reject(e);
              }
            },
          );
        } finally {
          for (const [actor, opacity] of hidden) actor.opacity = opacity;
        }
      });
      await isTaken;
    } catch (e) {
      console.error(`InkDock: the picture was not saved: ${e.message}`);
      try {
        file?.delete(null);
      } catch {
        // It is not there.
      }
      if (!this._isGone) notice(WARNING, "The picture could not be saved");
      return;
    }
    if (!this._isGone)
      notice(
        "camera-photo-symbolic",
        `Saved in ${folder.get_basename()}: ${file.get_basename()}`,
      );
  }

  // `reason` is only for the log and the tests.
  end(reason) {
    if (!this._isOn) return;
    this.reason = reason;
    let kept = null;
    const drawings = [...this._drawings.values()];
    if (WANTED.includes(reason) && drawings.some((d) => !d.drawing.isEmpty)) {
      // A line that is not finished yet counts too.
      this._sheet?.drawing.finish();
      kept = {
        target: this._target,
        screens: this._screens,
        drawings: this._drawings,
        view: this._view,
        tools: this._tools,
      };
      if (!whereNow(kept)) kept = null;
    }
    this._remove(kept !== null);
    if (kept) this._offer(kept);
    else this._tidyUp();
    this._onChange();
  }

  // Escape is also what ends a slide show, so the ink can come back for a while,
  // until something else is touched.
  _offer(kept) {
    try {
      this._kept = kept;
      this._panel.offer(this.offerFor);
      this.sync();
      this._watchTouches();
      this._offerTimer = GLib.timeout_add_seconds(
        GLib.PRIORITY_DEFAULT,
        this.offerFor,
        () => {
          this._offerTimer = 0;
          this._forget();
          return GLib.SOURCE_REMOVE;
        },
      );
      Main.sessionMode.connectObject(
        "updated",
        () => {
          if (Main.sessionMode.isLocked) this._forget();
        },
        this,
      );
      Main.layoutManager.connectObject(
        "monitors-changed",
        () => {
          if (whereNow(kept)) this.sync();
          else this._forget();
        },
        this,
      );
    } catch (e) {
      console.error(`InkDock: the ink can't be offered: ${e}`);
      this._forget();
    }
  }

  // Ends the offer with the first tap, click or stroke beside the button. It only
  // looks: the program below gets all of it.
  _watchTouches() {
    const pen = new PenWatch(() => GLib.get_monotonic_time() / 1000);
    const { BUTTON_PRESS, TOUCH_BEGIN } = Clutter.EventType;
    const look = (event) => {
      if (!this._offerFilter || !this._kept || !event) return;
      if (isPen(event.get_source_device())) pen.wrote();
      const type = event.type();
      if (type !== BUTTON_PRESS && type !== TOUCH_BEGIN) return;
      // A palm, while the pen is on its way to the button.
      if (type === TOUCH_BEGIN && pen.isAtWork()) return;
      if (this._panel?.has(...event.get_coords())) return;
      // Not before GNOME has given the touch to what is below it.
      if (this._offerTimer) GLib.source_remove(this._offerTimer);
      this._offerTimer = GLib.idle_add(GLib.PRIORITY_HIGH, () => {
        this._offerTimer = 0;
        this._forget();
        return GLib.SOURCE_REMOVE;
      });
    };
    this._offerFilter = Clutter.Event.add_filter(null, (event) => {
      look(event);
      return Clutter.EVENT_PROPAGATE;
    });
    // GNOME gives the mouse and the pen to a window without showing it to anybody
    // else. But it says that the window was pressed, each time. It says the same
    // without an event when a window comes or goes, and that is no touch.
    global.display.connectObject(
      "focus-window",
      () => look(Clutter.get_current_event()),
      this,
    );
  }

  _stopWatchingTouches() {
    const filter = this._offerFilter;
    this._offerFilter = 0;
    // Not from inside the filter itself.
    if (filter)
      GLib.idle_add(GLib.PRIORITY_HIGH, () => {
        Clutter.Event.remove_filter(filter);
        return GLib.SOURCE_REMOVE;
      });
  }

  _bringBack() {
    const kept = this._kept;
    const target = kept && whereNow(kept);
    if (!target) return;
    // A screen can have another plug by now.
    const screens = allScreens();
    kept.drawings = new Map(
      [...kept.drawings].map(([id, ink]) => [
        matching(id, screens, kept.screens)?.id ?? id,
        ink,
      ]),
    );
    this._startOn(target, kept);
  }

  // The offer is over.
  _forget() {
    if (!this._kept) return;
    this._kept = null;
    if (this._offerTimer) GLib.source_remove(this._offerTimer);
    this._offerTimer = 0;
    this._stopWatchingTouches();
    global.display.disconnectObject(this);
    Main.sessionMode.disconnectObject(this);
    Main.layoutManager.disconnectObject(this);
    this._dropPanel();
    this._tidyUp();
  }

  _dropPanel() {
    const panel = this._panel;
    this._panel = null;
    panel?.destroy();
  }

  // Each step by itself, so that a problem with one does not keep the others.
  _remove(keepsPanel = false) {
    this._isOn = false;
    const steps = [
      () => this._dropPen(),
      () => this._dropCopy(),
      () => this._sheet?.actor.destroy(),
      () => keepsPanel || this._dropPanel(),
      () => this._isAlone && global.compositor.enable_unredirect(),
      () => Main.layoutManager.disconnectObject(this),
      () => Main.sessionMode.disconnectObject(this),
      () => global.stage.disconnectObject(this),
      () => global.display.disconnectObject(this),
      () => global.backend.disconnectObject(this),
      () => this._custom.unwatch(),
      () => this._idle && GLib.source_remove(this._idle),
      () => this._escape.giveBack(),
    ];
    for (const step of steps) {
      try {
        step();
      } catch (e) {
        console.error(`InkDock: while ending Markup: ${e}`);
      }
    }
    this._layer = null;
    this._copy = null;
    this._sheet = null;
    this._target = null;
    this._view = null;
    this._drawings = new Map();
    this._screens = [];
    this._idle = 0;
    this._isAside = false;
    this._isAlone = false;
  }

  _safely(work, otherwise) {
    if (!this._isOn) return otherwise;
    try {
      return work();
    } catch (e) {
      console.error(`InkDock: Markup stopped: ${e}\n${e.stack}`);
      this.end("a mistake in the program");
      return otherwise;
    }
  }

  // The pictures take up to 40 MB, and JavaScript would keep them until it next
  // looks for what is not needed any more.
  _tidyUp() {
    if (this._gcTimer || this._isGone) return;
    this._gcTimer = GLib.timeout_add(GLib.PRIORITY_LOW, 1000, () => {
      this._gcTimer = 0;
      if (!this._isOn) System.gc();
      return GLib.SOURCE_REMOVE;
    });
  }
}

const WANTED = ["Escape", "the button", "the panel", "the screens changed"];

const widthOf = (id) => WIDTHS.find((w) => w.id === id) ?? WIDTHS[0];

// The screen that the kept ink belongs to, as it is now. Null if it has gone or
// has another size.
function whereNow({ target, screens, drawings }) {
  const screen = matching(target.id, allScreens(), screens);
  if (!screen) return null;
  // On a computer without the laptop's own screen, "main" can be another now.
  if (screen.kind === "main" && screen.plug !== target.plug) return null;
  const { size } = drawings.get(target.id);
  return isSameSize(size, pixelsOf(screen)) ? screen : null;
}

function pixelsOf({ index, place }) {
  const scale = global.display.get_monitor_scale(index);
  return {
    width: Math.round(place.width * scale),
    height: Math.round(place.height * scale),
  };
}

const isSameSize = (a, b) => a.width === b.width && a.height === b.height;

// Never writes over another file.
function newFile(folder) {
  if (!folder.query_exists(null)) folder.make_directory_with_parents(null);
  const name = `Markup ${GLib.DateTime.new_now_local().format("%Y-%m-%d %H-%M-%S")}`;
  for (let i = 1; ; i++) {
    const file = folder.get_child(`${name}${i > 1 ? ` (${i})` : ""}.png`);
    try {
      return { file, stream: file.create(Gio.FileCreateFlags.NONE, null) };
    } catch (e) {
      if (!e.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.EXISTS) || i > 99)
        throw e;
    }
  }
}
