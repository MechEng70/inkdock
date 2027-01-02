// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The buttons of Markup. A part of the shell and not a window, so using them
// never takes the keyboard away from the slides. Shows what it is told and
// reports what is pressed.

import Atk from "gi://Atk";
import Clutter from "gi://Clutter";
import Gio from "gi://Gio";
import GLib from "gi://GLib";
import Pango from "gi://Pango";
import St from "gi://St";
import * as Main from "resource:///org/gnome/shell/ui/main.js";
import { pictured } from "./arrange.js";
import { inside, nearestFree } from "./geometry.js";
import { COLORS, MORE, WIDTHS, nameOf } from "./inks.js";
import { roomOn } from "./windows.js";

const GAP = 12;
const BAR = 40; // How wide a width is shown.
const ICON = 28; // As in extension/themes.css.

// Room for the picture of the screens, as large as three rows of buttons.
const PICTURE = { width: 534, height: 252 };

const IN_ROW = 6; // Buttons beside each other.
const HOLD = 700; // Milliseconds until a color that is held can be changed.
const STAY = 6000; // Milliseconds for a message, and for Undo.
const HINT = "Hold a color to change it";
const TIP = "Hold it, or use the right mouse button, to change or delete it";

const makeRow = () => new St.BoxLayout({ style_class: "inkdock-markup-row" });
const makePage = () =>
  new St.BoxLayout({
    style_class: "inkdock-markup-body",
    orientation: Clutter.Orientation.VERTICAL,
  });

// A round piece of the color itself. With a light and a dark ring, one of them is
// seen on a button of any color.
const makeDot = (color, size = 22) =>
  new St.Widget({
    style: `background-color: ${color}; width: ${size}px; height: ${size}px;
      border: 2px solid #ffffff; border-radius: ${size / 2 + 2}px;
      box-shadow: 0 0 0 2px #14141c; margin: 1px 0 5px;`,
    x_align: Clutter.ActorAlign.CENTER,
  });

export class MarkupPanel {
  // `icons` is the folder with InkDock's own. `actions`: color(color),
  // pick(color, old) for one of the many, new or in the place of `old`, adding
  // before that, delete(color), isPenNear() to tell a palm, width(id),
  // highlighter, eraser, undo, redo, clear, pause, save, end, bringBack,
  // moved(x, y) and resized. For another screen: screens before one is chosen,
  // screen(id), cancel, zoom(isLarger), whole and all.
  constructor(icons, actions) {
    this._icons = icons;
    this._actions = actions;
    this._isFolded = false;
    this._page = "buttons"; // Or "colors", "color" or "screens".
    this._buttons = {};
    this._colors = [];
    this._custom = [];
    this._old = null; // The color that is changed.
    this._timers = { say: 0, undo: 0 };
    this.actor = new St.BoxLayout({
      name: "inkdock-markup-panel",
      style_class: "inkdock-pad inkdock-markup",
      orientation: Clutter.Orientation.VERTICAL,
      reactive: true,
    });
    this.actor.add_child(this._makeTop());
    // For a message while the place of the hint can't be seen.
    this._news = new St.Label({
      name: "inkdock-markup-news",
      style_class: "inkdock-markup-news",
      visible: false,
    });
    this._news.clutter_text.set({
      line_wrap: true,
      line_wrap_mode: Pango.WrapMode.WORD_CHAR,
      ellipsize: Pango.EllipsizeMode.NONE,
    });
    this.actor.add_child(this._news);
    this._body = makeRow();
    this.actor.add_child(this._body);
    this._rows = makePage();
    this._body.add_child(this._rows);
    const colors = makeRow();
    this._rows.add_child(colors);
    for (const { title, color } of COLORS)
      colors.add_child(this._colorButton(title, color));
    this._customRows = makePage();
    this._rows.add_child(this._customRows);
    this._hint = new St.Label({
      name: "inkdock-markup-hint",
      style_class: "inkdock-markup-hint",
      text: HINT,
      visible: false,
    });
    this._rows.add_child(this._hint);
    this.setCustom([]);
    this._rows.add_child(this._makeTools());
    this._rows.add_child(this._makeActions());
    this._palette = this._makePalette();
    this._body.add_child(this._palette);
    this._menu = this._makeMenu();
    this._body.add_child(this._menu);
    this._view = this._makeView();
    this._body.add_child(this._view);
    this.actor.connect("destroy", () => {
      this.actor = null;
      this._stop("say");
      this._stop("undo");
    });
  }

  destroy() {
    // GNOME would still give a place to one that goes before it has got its own.
    if (this.actor?.is_mapped()) this.actor.get_allocation_box();
    this.actor?.destroy();
  }

  _button(id, title, picture, run, name = title) {
    const label = new St.Label({
      text: title,
      style_class: "inkdock-title",
      x_align: Clutter.ActorAlign.CENTER,
    });
    const box = new St.BoxLayout({
      orientation: Clutter.Orientation.VERTICAL,
      y_align: Clutter.ActorAlign.CENTER,
      x_align: Clutter.ActorAlign.CENTER,
    });
    picture.x_align = Clutter.ActorAlign.CENTER;
    box.add_child(picture);
    if (title) box.add_child(label);
    const actor = new St.Button({
      name: `inkdock-markup-${id}`,
      style_class: "inkdock-pad-small inkdock-markup-button",
      child: box,
      x_expand: true,
      accessible_name: name,
    });
    actor.connect("clicked", run);
    this._buttons[id] = { actor, label, picture };
    return actor;
  }

  _icon(name) {
    const isOurs = name.startsWith("inkdock-");
    return new St.Icon(
      isOurs
        ? {
            gicon: new Gio.FileIcon({
              file: this._icons.get_child(`${name}.svg`),
            }),
          }
        : { icon_name: name },
    );
  }

  _makeTop() {
    const top = new St.BoxLayout({ style_class: "inkdock-pad-top" });
    const handle = new St.Label({
      name: "inkdock-markup-move",
      style_class: "inkdock-pad-handle inkdock-markup-handle",
      text: "Markup: move",
      reactive: true,
      x_expand: true,
    });
    const pan = new Clutter.PanGesture({ max_n_points: 1 });
    pan.set_begin_threshold(0);
    pan.connect("recognize", () => {
      this._start = [this.actor.x, this.actor.y];
    });
    pan.connect("pan-update", () => {
      if (!this._start) return;
      const delta = pan.get_accumulated_delta_abs();
      const { width, height } = this.actor;
      const at = inside(
        {
          x: this._start[0] + delta.get_x(),
          y: this._start[1] + delta.get_y(),
          width,
          height,
        },
        this._room,
      );
      this.actor.set_position(Math.round(at.x), Math.round(at.y));
    });
    for (const how of ["end", "cancel"])
      pan.connect(how, () => {
        if (!this._start || !this.actor) return;
        this._start = null;
        const { x, y } = this.actor;
        this._actions.moved(x - this._monitor.x, y - this._monitor.y);
      });
    handle.add_action(pan);
    this._handle = handle;
    top.add_child(handle);
    this._screen = new St.Button({
      name: "inkdock-markup-screen",
      style_class: "inkdock-pad-small inkdock-markup-button",
      label: "Screen",
      accessible_name: "Another screen",
      visible: false,
    });
    this._screen.connect("clicked", () => this._actions.screens());
    top.add_child(this._screen);
    this._fold = new St.Button({
      name: "inkdock-markup-fold",
      style_class: "inkdock-pad-small inkdock-markup-button",
      child: new St.Icon({ icon_name: "pan-up-symbolic" }),
      accessible_name: "Fold up",
    });
    this._fold.connect("clicked", () => this._setFolded(!this._isFolded));
    top.add_child(this._fold);
    this._top = top;
    return top;
  }

  _setFolded(isFolded) {
    this._isFolded = isFolded;
    this._showPage();
    this._fold.child.icon_name = isFolded
      ? "pan-down-symbolic"
      : "pan-up-symbolic";
    this._fold.accessible_name = isFolded ? "Unfold" : "Fold up";
    this._actions.resized();
  }

  _showPage() {
    if (!this._palette) return; // Only "Bring back" is left.
    const isScreens = this._page === "screens";
    this._body.visible = !this._isFolded && !isScreens;
    this._rows.visible = this._page === "buttons";
    this._palette.visible = this._page === "colors";
    this._menu.visible = this._page === "color";
    if (this._screens) this._screens.visible = !this._isFolded && isScreens;
    this._handle.text = isScreens ? "Markup: choose a screen" : "Markup: move";
  }

  _turnTo(page) {
    if (!this._undo) this.dropUndo();
    // As large as the buttons, so that nothing moves. Never only a least size: if
    // that is more than an actor wants, GNOME ends itself.
    if (this._page === "buttons" && this._rows.height > 0)
      for (const other of [this._palette, this._menu])
        other.set_size(this._rows.width, this._rows.height);
    this._page = page;
    this._showPage();
    this._actions.resized();
  }

  // The many colors, to add one or to change `old`.
  showPalette(old = null) {
    this._old = old;
    this._turnTo("colors");
  }

  // What can be done with a custom color that was held.
  _showMenu(color) {
    this._old = color;
    this._menu.dot?.destroy();
    this._menu.dot = makeDot(color, 72);
    this._menu.dot.name = "inkdock-markup-held";
    this._menu.dot.accessible_name = nameOf(color);
    this._menu.insert_child_at_index(this._menu.dot, 0);
    this._turnTo("color");
  }

  _makeMenu() {
    const page = makePage();
    page.visible = false;
    const row = makeRow();
    for (const [id, title, icon, run] of [
      [
        "color-change",
        "Change",
        "document-edit-symbolic",
        () => this.showPalette(this._old),
      ],
      [
        "color-delete",
        "Delete",
        "user-trash-symbolic",
        () => {
          this._turnTo("buttons");
          this._actions.delete(this._old);
        },
      ],
      [
        "color-cancel",
        "Cancel",
        "window-close-symbolic",
        () => this._turnTo("buttons"),
      ],
    ])
      row.add_child(this._button(id, title, this._icon(icon), run));
    page.add_child(row);
    return page;
  }

  _stop(timer) {
    if (this._timers[timer]) GLib.source_remove(this._timers[timer]);
    this._timers[timer] = 0;
  }

  _later(timer, run) {
    this._stop(timer);
    this._timers[timer] = GLib.timeout_add(GLib.PRIORITY_DEFAULT, STAY, () => {
      this._timers[timer] = 0;
      run();
      return GLib.SOURCE_REMOVE;
    });
  }

  // A message for a while, in the place of the hint, so that nothing moves. If
  // that can't be seen now, it is below the top line.
  say(text) {
    if (!this._palette) return;
    const isSeen = this._page === "buttons" && !this._isFolded;
    this._hint.text = isSeen ? text : HINT;
    this._hint.visible = isSeen || this._custom.length > 0;
    this._news.visible = false;
    if (!isSeen) {
      // As wide as the panel is, or a long text would make it wider.
      this._news.width = this._top.width;
      this._news.text = text;
      this._news.visible = true;
    }
    this._actions.resized();
    this._later("say", () => this.showHint());
  }

  showHint() {
    this._stop("say");
    this._news.visible = false;
    this._hint.text = HINT;
    this._hint.visible = this._custom.length > 0;
    this._actions.resized();
  }

  // Just before a color goes. The button takes the place that becomes free. After
  // a while it only disappears: the rows are made anew the next time something else
  // shows, because a finger can be on a button now.
  offerUndo(run) {
    if (!this._palette) return;
    this._undo = run;
    this.say("Color deleted");
    this._later("undo", () => {
      this._undo = null;
      this._buttons.undelete?.actor.set({ opacity: 0, reactive: false });
    });
  }

  dropUndo() {
    this._stop("undo");
    this._undo = null;
    if (!this._buttons.undelete) return;
    this._fillCustom();
    this._actions.resized();
  }

  showButtons() {
    this._screens?.destroy();
    this._screens = null;
    this._turnTo("buttons");
  }

  // A picture of `screens`, as allScreens() gives them. One tap chooses. `marked`
  // is the one to point out: that in use, or that of the last time.
  showScreens(screens, marked, isOn) {
    this._screens?.destroy();
    this._screens = makePage();
    const picture = new St.Widget({ ...PICTURE });
    this._screens.add_child(picture);
    const places = pictured(
      screens.map((s) => s.place),
      PICTURE,
      6,
    );
    for (const [i, { id, kind, name }] of screens.entries()) {
      const { x, y, width, height } = places[i];
      const label = new St.Label({
        text: name,
        style_class: "inkdock-title",
        x_align: Clutter.ActorAlign.CENTER,
        y_align: Clutter.ActorAlign.CENTER,
      });
      label.clutter_text.set({
        line_wrap: true,
        line_alignment: Pango.Alignment.CENTER,
      });
      const button = new St.Button({
        name: `inkdock-markup-screen-${i}`,
        style_class: "inkdock-pad-small inkdock-markup-button",
        child: label,
        accessible_name: name,
        ...{ x, y, width, height },
      });
      // The one with these buttons can't show ink.
      if (kind === "lower") {
        button.reactive = false;
        button.add_style_class_name("is-idle");
      } else button.connect("clicked", () => this._actions.screen(id));
      if (id === marked) {
        button.add_style_class_name("is-open");
        button.add_accessible_state(Atk.StateType.CHECKED);
      }
      picture.add_child(button);
    }
    const row = makeRow();
    row.add_child(
      this._button(
        "screens-back",
        isOn ? "Back" : "Cancel",
        this._icon(isOn ? "go-previous-symbolic" : "window-close-symbolic"),
        () => this._actions.cancel(),
      ),
    );
    this._screens.add_child(row);
    this.actor.add_child(this._screens);
    this._page = "screens";
    this._setFolded(false);
  }

  // Whether there is another screen to choose.
  setChoice(hasOthers) {
    this._screen.visible = hasOthers;
  }

  // The zoom of the copy, or null without one.
  setView(view) {
    const isNew = view !== null && !this._view.visible;
    this._view.visible = view !== null;
    if (!view) return;
    this._buttons["zoom-whole"].label.text = `${Math.round(view.zoom * 100)}%`;
    for (const [id, isUseful] of [
      ["zoom-in", view.canGrow],
      ["zoom-out", view.canShrink],
      ["zoom-whole", view.canShrink],
      ["zoom-all", view.canToggle],
    ])
      this._setUseful(id, isUseful);
    // Wider now, and it must not reach into another screen. When the column goes
    // nothing moves, because a finger can be on Pause.
    if (isNew) this._actions.resized();
  }

  _makeView() {
    const column = makePage();
    column.visible = false;
    for (const [id, title, icon, run, name] of [
      [
        "zoom-in",
        "Larger",
        "zoom-in-symbolic",
        () => this._actions.zoom(true),
        "Zoom in",
      ],
      [
        "zoom-whole",
        "100%",
        "zoom-original-symbolic",
        () => this._actions.whole(),
        "Zoom 100%",
      ],
      [
        "zoom-out",
        "Smaller",
        "zoom-out-symbolic",
        () => this._actions.zoom(false),
        "Zoom out",
      ],
      [
        "zoom-all",
        "Show all",
        "zoom-fit-best-symbolic",
        () => this._actions.all(),
      ],
    ])
      column.add_child(this._button(id, title, this._icon(icon), run, name));
    return column;
  }

  _colorButton(title, color, name = title) {
    const id = `color-${color.slice(1)}`;
    this._colors.push([id, color]);
    return this._button(
      id,
      title,
      makeDot(color),
      () => this._actions.color(color),
      name,
    );
  }

  // Those of one's own, each in its place.
  setCustom(colors) {
    // A button that a finger is on must not be made anew without need.
    if (!this._palette && this._customColors) return;
    if (this._customColors && `${colors}` === `${this._customColors}`) return;
    this._customColors = colors;
    this._fillCustom();
    if (!this._timers.say) this._hint.visible = colors.length > 0;
    // What was held may be gone, or have another place.
    if (this._page === "color" && !colors.includes(this._old))
      this._turnTo("buttons");
  }

  // The colors, "Add color", and for a while "Undo delete", in rows.
  _fillCustom() {
    for (const id of [...this._custom, "undelete"]) delete this._buttons[id];
    this._colors = this._colors.filter(([id]) => !this._custom.includes(id));
    this._customRows.destroy_all_children();
    const buttons = this._customColors.map((color) =>
      this._customButton(color),
    );
    this._custom = this._customColors.map(
      (color) => `custom-${color.slice(1)}`,
    );
    buttons.push(
      this._button("colors", "Add color", this._icon("list-add-symbolic"), () =>
        this._actions.adding(),
      ),
    );
    if (this._undo)
      buttons.push(
        this._button(
          "undelete",
          "Undo delete",
          this._icon("edit-undo-symbolic"),
          () => {
            // The button goes when the color is back, not in its own click.
            this._stop("undo");
            this._undo?.();
            this._undo = null;
          },
          "Bring the color back",
        ),
      );
    for (let i = 0; i < buttons.length; i += IN_ROW) {
      const row = makeRow();
      for (const button of buttons.slice(i, i + IN_ROW)) row.add_child(button);
      this._customRows.add_child(row);
    }
    if (this._state) this.show(this._state);
  }

  _customButton(color) {
    const id = `custom-${color.slice(1)}`;
    this._colors.push([id, color]);
    const actor = this._button(
      id,
      "Custom",
      makeDot(color),
      () => this._actions.color(color),
      `Custom color ${nameOf(color)}. ${HINT}`,
    );
    this._onHold(actor, () => this._showMenu(color));
    // GNOME has no tooltips of its own. The line below the colors is one.
    actor.track_hover = true;
    actor.connect("notify::hover", () => {
      if (!this._timers.say) this._hint.text = actor.hover ? TIP : HINT;
    });
    return actor;
  }

  // With a finger, the pen or the mouse. The right button and the menu key do the
  // same. GNOME ends the click of the button when a hold is recognized.
  _onHold(actor, run) {
    const hold = new Clutter.LongPressGesture({
      long_press_duration_ms: HOLD,
      required_button: Clutter.BUTTON_PRIMARY,
    });
    hold.connect("may-recognize", () => {
      const [point] = hold.get_points();
      const type = hold.get_point_event(point)?.type();
      const { TOUCH_BEGIN, TOUCH_UPDATE } = Clutter.EventType;
      // A resting palm holds nothing.
      return (
        ![TOUCH_BEGIN, TOUCH_UPDATE].includes(type) ||
        !this._actions.isPenNear()
      );
    });
    hold.connect("recognize", run);
    actor.add_action(hold);
    const right = new Clutter.ClickGesture({
      required_button: Clutter.BUTTON_SECONDARY,
      recognize_on_press: true,
    });
    right.connect("recognize", run);
    actor.add_action(right);
    actor.connect("popup-menu", run);
  }

  // As large as the buttons, and in their place.
  _makePalette() {
    const page = makePage();
    page.visible = false;
    const rows = MORE.map((colors) => {
      const row = makeRow();
      for (const { title, color } of colors)
        row.add_child(
          this._button(
            `pick-${color.slice(1)}`,
            "",
            makeDot(color, 40),
            () => {
              this._turnTo("buttons");
              this._actions.pick(color, this._old);
            },
            title,
          ),
        );
      page.add_child(row);
      return row;
    });
    rows
      .at(-1)
      .add_child(
        this._button(
          "colors-back",
          "Back",
          this._icon("go-previous-symbolic"),
          () => this._turnTo("buttons"),
        ),
      );
    return page;
  }

  _makeTools() {
    const row = makeRow();
    for (const { id, title, most } of WIDTHS) {
      const height = Math.max(Math.round(most * 3), 2);
      // The size is not in a style: a theme can replace that. The place around it
      // is as high as an icon, so that all words are on one line.
      const bar = new St.Bin({
        width: BAR,
        height: ICON,
        child: new St.Widget({
          style_class: "inkdock-markup-bar",
          width: BAR,
          height,
          x_align: Clutter.ActorAlign.CENTER,
          y_align: Clutter.ActorAlign.CENTER,
        }),
      });
      row.add_child(
        this._button(id, title, bar, () => this._actions.width(id)),
      );
    }
    for (const [id, title, icon] of [
      ["highlighter", "Highlight", "inkdock-highlighter-symbolic"],
      ["eraser", "Eraser", "inkdock-eraser-symbolic"],
      ["pause", "Pause", "media-playback-pause-symbolic"],
    ])
      row.add_child(
        this._button(id, title, this._icon(icon), () => this._actions[id]()),
      );
    return row;
  }

  _makeActions() {
    const row = makeRow();
    for (const [id, title, icon, name] of [
      ["undo", "Undo", "edit-undo-symbolic"],
      ["redo", "Redo", "edit-redo-symbolic"],
      ["clear", "Clear", "edit-clear-all-symbolic"],
      ["save", "Save", "camera-photo-symbolic", "Save picture"],
      ["end", "End", "window-close-symbolic", "End Markup"],
    ])
      row.add_child(
        this._button(
          id,
          title,
          this._icon(icon),
          () => this._actions[id](),
          name,
        ),
      );
    return row;
  }

  show(state) {
    this._state = state;
    const { color, kind, width, isErasing, isPaused } = state;
    const { canUndo, canRedo, hasInk } = state;
    const isPen = kind === "pen" && !isErasing;
    const inUse = {
      ...Object.fromEntries(
        this._colors.map(([id, c]) => [id, !isErasing && c === color]),
      ),
      ...Object.fromEntries(
        WIDTHS.map(({ id }) => [id, isPen && id === width]),
      ),
      highlighter: kind === "highlighter" && !isErasing,
      eraser: isErasing,
      pause: isPaused,
    };
    for (const [id, isInUse] of Object.entries(inUse)) {
      const { actor } = this._buttons[id];
      if (isInUse) {
        actor.add_style_class_name("is-open");
        actor.add_accessible_state(Atk.StateType.CHECKED);
      } else {
        actor.remove_style_class_name("is-open");
        actor.remove_accessible_state(Atk.StateType.CHECKED);
      }
    }
    const { label, picture } = this._buttons.pause;
    label.text = isPaused ? "Go on" : "Pause";
    picture.icon_name = isPaused
      ? "media-playback-start-symbolic"
      : "media-playback-pause-symbolic";
    // Only look different. A button that is disabled in its own click would miss
    // the next one.
    for (const [id, isUseful] of [
      ["undo", canUndo],
      ["redo", canRedo],
      ["clear", hasInk],
    ]) {
      this._setUseful(id, isUseful);
    }
  }

  _setUseful(id, isUseful) {
    const { actor } = this._buttons[id];
    if (isUseful) actor.remove_style_class_name("is-idle");
    else actor.add_style_class_name("is-idle");
  }

  // After the end: only one small button, for so many seconds.
  offer(seconds) {
    this._screens?.destroy();
    this._screens = null;
    this._page = "buttons";
    this._showPage();
    this._stop("say");
    this._stop("undo");
    this._undo = null;
    this._state = null;
    this._palette = null;
    this._body.destroy_all_children();
    this._top.hide();
    this._news.hide();
    this._buttons = {};
    this._colors = [];
    this._custom = [];
    this._isFolded = false;
    this._body.show();
    // The background is only behind the button, for the looks with clear buttons.
    this.actor.add_style_class_name("is-offer");
    const button = this._button(
      "bring-back",
      "Bring back",
      this._icon("edit-undo-symbolic"),
      () => this._actions.bringBack(),
      "Bring back the ink",
    );
    this._body.add_child(button);
    this._showTime(button.child, seconds);
  }

  // A line that gets shorter until the time is over. If GNOME is set to less
  // animation, there is none.
  _showTime(box, seconds) {
    if (!St.Settings.get().enable_animations) return;
    const line = new St.Widget({
      name: "inkdock-markup-left",
      style_class: "inkdock-markup-bar inkdock-markup-left",
    });
    box.add_child(line);
    // Only drawn smaller, so nothing is laid out again.
    line.ease({
      scale_x: 0,
      duration: seconds * 1000,
      mode: Clutter.AnimationMode.LINEAR,
    });
  }

  // `at` is where the user put it, counted from the corner of the screen, or
  // null. `side` is where the toolbar is, or "bottom" without one.
  place(index, taken, at, side) {
    const screen = Main.layoutManager.monitors[index];
    // In the user's hand, as long as there is still the same screen.
    if (this._start && this._monitor === screen) return;
    this._start = null;
    const room = roomOn(index);
    this._monitor = screen;
    this._room = room;
    const [, w] = this.actor.get_preferred_width(-1);
    const [, h] = this.actor.get_preferred_height(w);
    const [width, height] = [Math.ceil(w), Math.ceil(h)];
    const usual = {
      left: { x: room.x + GAP, y: room.y + (room.height - height) / 2 },
      right: {
        x: room.x + room.width - width - GAP,
        y: room.y + (room.height - height) / 2,
      },
      bottom: {
        x: room.x + room.width - width - GAP,
        y: room.y + room.height - height - GAP,
      },
    }[side];
    const wanted = {
      ...(at ? { x: screen.x + at.x, y: screen.y + at.y } : usual),
      width,
      height,
    };
    // Not touching anything, if there is room for that.
    const apart = taken.map((box) => ({
      x: box.x - GAP,
      y: box.y - GAP,
      width: box.width + 2 * GAP,
      height: box.height + 2 * GAP,
    }));
    const { x, y } =
      nearestFree(wanted, room, apart) ??
      nearestFree(wanted, room, taken) ??
      inside(wanted, room);
    this.actor.set_position(Math.round(x), Math.round(y));
  }

  get box() {
    if (!this.actor) return null;
    const { x, y } = this.actor;
    const [, width] = this.actor.get_preferred_width(-1);
    const [, height] = this.actor.get_preferred_height(width);
    return { x, y, width, height };
  }

  has(x, y) {
    const box = this.box;
    return (
      box !== null &&
      x >= box.x &&
      y >= box.y &&
      x < box.x + box.width &&
      y < box.y + box.height
    );
  }
}
