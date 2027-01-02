// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The small picture of the toolbar in the settings window. A button is dragged
// to another place with a finger, the pen or the mouse, or moved with arrows.

import Adw from "gi://Adw";
import GLib from "gi://GLib";
import GObject from "gi://GObject";
import Gdk from "gi://Gdk";
import Gtk from "gi://Gtk";
import { BUTTONS } from "./buttons.js";
import {
  COLUMNS,
  ROWS,
  isWide,
  next,
  remember,
  rowOf,
  swap,
} from "./layout.js";

const PLACES = "button-places";
const [WIDTH, HEIGHT, GAP, EDGE] = [132, 46, 6, 8];
// A finger that only taps moves a little too.
const SLIP = 8;
const ARROWS = [
  { way: "up", title: "Up", column: 1, row: 0, key: Gdk.KEY_Up },
  { way: "left", title: "Left", column: 0, row: 1, key: Gdk.KEY_Left },
  { way: "right", title: "Right", column: 2, row: 1, key: Gdk.KEY_Right },
  { way: "down", title: "Down", column: 1, row: 2, key: Gdk.KEY_Down },
];
const LOOK = `
.inkdock-picture { background: alpha(currentColor, 0.08); border-radius: 12px; }
.inkdock-place { border: 1px dashed alpha(currentColor, 0.35); border-radius: 8px; }
.inkdock-place.is-target { border: 2px solid @accent_color; }
.inkdock-tile { background: @popover_bg_color; color: @popover_fg_color;
  border: 1px solid alpha(currentColor, 0.25); border-radius: 8px; }
.inkdock-tile.is-chosen { outline: 3px solid @accent_color; outline-offset: -3px; }
`;

const size = (count, one) => 2 * EDGE + count * one + (count - 1) * GAP;
const spot = (place) => [
  EDGE + (place % COLUMNS) * (WIDTH + GAP),
  EDGE + rowOf(place) * (HEIGHT + GAP),
];
const between = (value, least, most) => Math.min(Math.max(value, least), most);

function placeAt(x, y) {
  const column = Math.floor((x - EDGE + GAP / 2) / (WIDTH + GAP));
  const row = Math.floor((y - EDGE + GAP / 2) / (HEIGHT + GAP));
  return between(row, 0, ROWS - 1) * COLUMNS + between(column, 0, COLUMNS - 1);
}

export const readPlaces = (settings) => settings.get_value(PLACES).deepUnpack();

export const storePlaces = (settings, cells) =>
  settings.set_value(
    PLACES,
    new GLib.Variant("a{si}", remember(readPlaces(settings), cells)),
  );

let look = null;
function addLook() {
  if (look) return;
  look = new Gtk.CssProvider();
  look.load_from_string(LOOK);
  Gtk.StyleContext.add_provider_for_display(
    Gdk.Display.get_default(),
    look,
    Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION,
  );
}

// `getCells` gives the places as they are now, see layout.js.
export function makePlaces(settings, getCells) {
  addLook();

  const picture = new Gtk.Fixed({
    css_classes: ["inkdock-picture"],
    hexpand: false, // The words in it ask for more.
    width_request: size(COLUMNS, WIDTH),
    height_request: size(ROWS, HEIGHT),
    valign: Gtk.Align.CENTER,
  });
  const places = Array.from({ length: ROWS * COLUMNS }, (_, i) => {
    const frame = new Gtk.Box({
      css_classes: ["inkdock-place"],
      width_request: WIDTH,
      height_request: HEIGHT,
    });
    picture.put(frame, ...spot(i));
    return frame;
  });

  let chosen = null;
  let drag = null;
  const name = new Gtk.Label({ css_classes: ["heading"] });
  const arrows = new Gtk.Grid({
    row_spacing: 6,
    column_spacing: 6,
    halign: Gtk.Align.CENTER,
  });
  const change = (from, to) => {
    const cells = getCells();
    const changed = swap(cells, from, to);
    if (changed.some((id, i) => id !== cells[i]))
      storePlaces(settings, changed);
  };
  const move = (way) => {
    const cells = getCells();
    if (!cells.includes(chosen)) return;
    const to = next(cells, chosen, way);
    if (to !== null) change(cells.indexOf(chosen), to);
  };
  const buttons = ARROWS.map(({ way, title, column, row }) => {
    const button = new Gtk.Button({
      icon_name: `pan-${{ left: "start", right: "end" }[way] ?? way}-symbolic`,
      tooltip_text: title,
      width_request: 48,
      height_request: 48,
    });
    button.connect("clicked", () => move(way));
    arrows.attach(button, column, row, 1, 1);
    return [way, button];
  });

  const tiles = new Map(
    BUTTONS.map(({ id, title }) => {
      const tile = new Gtk.Box({
        css_classes: ["inkdock-tile"],
        width_request: isWide(id) ? 2 * WIDTH + GAP : WIDTH,
        height_request: HEIGHT,
        focusable: true,
        accessible_role: Gtk.AccessibleRole.BUTTON,
      });
      tile.append(new Gtk.Label({ label: title, hexpand: true }));
      const focus = new Gtk.EventControllerFocus();
      focus.connect("enter", () => choose(id));
      tile.add_controller(focus);
      picture.put(tile, 0, 0);
      return [id, tile];
    }),
  );
  const titleOf = (id) => BUTTONS.find((b) => b.id === id).title;

  const show = () => {
    const cells = getCells();
    if (!cells.includes(chosen)) chosen = null;
    for (const [id, tile] of tiles) {
      const place = cells.indexOf(id);
      tile.visible = place >= 0;
      if (place < 0) continue;
      picture.move(tile, ...spot(place));
      const column = place % COLUMNS ? "right" : "left";
      const where = [
        `row ${rowOf(place) + 1}`,
        ...(isWide(id) ? [] : [column]),
      ];
      const label = new GObject.Value();
      label.init(GObject.TYPE_STRING);
      label.set_string([titleOf(id), ...where].join(", "));
      tile.update_property([Gtk.AccessibleProperty.LABEL], [label]);
      if (id === chosen) tile.add_css_class("is-chosen");
      else tile.remove_css_class("is-chosen");
    }
    for (const frame of places) frame.remove_css_class("is-target");
    name.label = chosen ? titleOf(chosen) : "Choose a button";
    for (const [way, button] of buttons) {
      const isOn = chosen !== null && next(cells, chosen, way) !== null;
      // The keyboard goes on with the button that was moved.
      if (!isOn && button.has_focus) tiles.get(chosen)?.grab_focus();
      button.sensitive = isOn;
    }
  };
  const choose = (id) => {
    if (chosen === id) return;
    chosen = id;
    if (!drag) show();
  };

  // Not the desktop's own drag and drop, which a finger does not always start.
  const gesture = new Gtk.GestureDrag();
  gesture.connect("drag-begin", (_, x, y) => {
    const from = placeAt(x, y);
    const id = getCells()[from];
    if (!id) {
      gesture.set_state(Gtk.EventSequenceState.DENIED);
      return;
    }
    // From here on the page does not scroll with it.
    gesture.set_state(Gtk.EventSequenceState.CLAIMED);
    const tile = tiles.get(id);
    chosen = id;
    show();
    tile.grab_focus();
    tile.insert_before(picture, null); // Above the others.
    const start = spot(getCells().indexOf(id));
    drag = { id, tile, from, to: from, at: [x, y], start };
  });
  gesture.connect("drag-update", (_, dx, dy) => {
    if (!drag) return;
    const { tile, from, at, start } = drag;
    const isMoved = drag.isMoved || Math.hypot(dx, dy) > SLIP;
    if (!isMoved) return;
    const to = placeAt(at[0] + dx, at[1] + dy);
    Object.assign(drag, { isMoved, to });
    picture.move(
      tile,
      between(start[0] + dx, 0, size(COLUMNS, WIDTH) - tile.width_request),
      between(start[1] + dy, 0, size(ROWS, HEIGHT) - HEIGHT),
    );
    const changed = swap(getCells(), from, to);
    places.forEach((frame, i) => {
      if (changed[i] === drag.id) frame.add_css_class("is-target");
      else frame.remove_css_class("is-target");
    });
  });
  const finish = (isDone) => {
    if (!drag) return;
    const { from, to, isMoved } = drag;
    drag = null;
    if (isDone && isMoved) change(from, to);
    show();
  };
  gesture.connect("drag-end", () => finish(true));
  gesture.connect("cancel", () => finish(false));
  picture.add_controller(gesture);

  const keys = new Gtk.EventControllerKey();
  keys.connect("key-pressed", (_, key) => {
    const arrow = ARROWS.find((a) => a.key === key);
    if (!arrow || drag) return Gdk.EVENT_PROPAGATE;
    move(arrow.way);
    return Gdk.EVENT_STOP;
  });
  picture.add_controller(keys);

  const side = new Gtk.Box({
    orientation: Gtk.Orientation.VERTICAL,
    spacing: 12,
    hexpand: true,
    valign: Gtk.Align.CENTER,
  });
  side.append(name);
  side.append(arrows);
  const both = new Gtk.Box({ spacing: 18 });
  both.append(picture);
  both.append(side);
  const group = new Adw.PreferencesGroup({
    title: "Places on the toolbar",
    description:
      "Drag a button to another place. Or tap it, then use the arrows",
  });
  group.add(both);
  return {
    group,
    // Something changed elsewhere. What is under a finger is let go.
    show: () => {
      drag = null;
      show();
    },
  };
}
