// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

import Adw from "gi://Adw";
import Gdk from "gi://Gdk";
import Gio from "gi://Gio";
import GLib from "gi://GLib";
import Gtk from "gi://Gtk";
import { ExtensionPreferences } from "resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js";
import { PACKAGE_VERSION } from "resource:///org/gnome/Shell/Extensions/js/misc/config.js";
import { BUTTONS, chosenIds } from "./buttons.js";
import { PROGRAMS, WIDTHS } from "./inks.js";
import { hasScreenPad, isKnown } from "./computer.js";
import { fits, layout } from "./layout.js";
import { makePens } from "./pens.js";
import { makePlaces, readPlaces, storePlaces } from "./places.js";
import { read, versionInfo } from "./report.js";
import {
  CLEARS,
  CUSTOM_KEYS,
  HEIGHTS,
  NUMBER_SIZES,
  PAD_SIZES,
  ROUNDS,
  STARTS,
  START_CHOICES,
  THEMES,
  repaired,
} from "./themes.js";
import { UPDATED, isWaiting, shown } from "./version.js";

const SIDES = [
  { id: "left", title: "Left" },
  { id: "right", title: "Right" },
];
const SCREENS = [
  { id: "lower", title: "Lower screen" },
  { id: "main", title: "Main screen" },
];
const HIDDEN = "hidden-buttons";
const CHOSEN = "chosen-buttons"; // Those that are off at first.
const PLACES = "button-places";
const HIDDEN_WORK = "Hidden buttons still work from the menu and the keyboard";
const FULL = "The toolbar is full. Turn another button off first";

export default class InkDockPreferences extends ExtensionPreferences {
  fillPreferencesWindow(window) {
    const settings = this.getSettings();
    const hasLower = isKnown() || isLowerConnected();
    // Without a lower screen there is nothing to switch, and the brightness is
    // the one of GNOME, if it has one. As `mayDim` in screens.js, there is none
    // next to a lower screen that InkDock does not know.
    const canDim = isKnown() || (!hasLower && !hasScreenPad() && canDimMain());
    const none = [
      ...(hasLower ? [] : ["screen"]),
      ...(canDim ? [] : ["brightness"]),
    ];
    const page = new Adw.PreferencesPage({
      title: "Settings",
      icon_name: "preferences-system-symbolic",
    });
    for (const group of [
      makeToolbar(settings, hasLower),
      makeCustom(settings),
      ...makeButtons(settings, none),
      makeOther(settings),
      makeKeys(settings),
      addStarts(makePens(), settings),
    ])
      page.add(group);
    window.add(page);
    const about = makeAbout(this.metadata, this.dir);
    window.add(about);
    // Chosen in the menu, also while this window is open.
    const showAbout = () => {
      if (!settings.get_boolean("open-about")) return;
      settings.reset("open-about");
      window.visible_page = about;
    };
    settings.connect("changed::open-about", showAbout);
    showAbout();
    window._settings = settings; // Kept for as long as the window is open.
    return Promise.resolve();
  }
}

// Asks GNOME, or gives null.
function ask(name, path, type, method, value = null) {
  try {
    const { NONE } = Gio.DBusCallFlags;
    const bus = Gio.DBus.session;
    return bus
      .call_sync(name, path, type, method, value, null, NONE, 2000, null)
      .recursiveUnpack();
  } catch {
    return null;
  }
}

// The same screen as in screens.js, which only GNOME Shell can use.
function isLowerConnected() {
  const name = "org.gnome.Mutter.DisplayConfig";
  const path = "/org/gnome/Mutter/DisplayConfig";
  // Only those that show something. A screen can be connected and off.
  const [, , shown = []] = ask(name, path, name, "GetCurrentState") ?? [];
  const test = GLib.getenv("INKDOCK_TEST_LOWER_SCREEN");
  return shown
    .flatMap(([, , , , , monitors]) => monitors)
    .some(([connector, vendor, product]) =>
      test
        ? connector === test
        : vendor === "BOE" && product.toLowerCase() === "0x0a8d",
    );
}

function canDimMain() {
  const name = "org.gnome.Shell.Brightness";
  const [can] =
    ask(
      name,
      "/org/gnome/Shell/Brightness",
      "org.freedesktop.DBus.Properties",
      "Get",
      new GLib.Variant("(ss)", [name, "HasBrightnessControl"]),
    ) ?? [];
  return can === true;
}

function makeSwitch(settings, key, title, subtitle = "") {
  const row = new Adw.SwitchRow({ title, subtitle });
  settings.bind(key, row, "active", Gio.SettingsBindFlags.DEFAULT);
  return row;
}

// A list of `choices`, each with the value of the setting as its id.
function makeChoice(settings, key, title, choices, subtitle = "") {
  const now = () => choices.findIndex((c) => c.id === settings.get_string(key));
  const row = new Adw.ComboRow({
    title,
    subtitle,
    model: Gtk.StringList.new(choices.map((c) => c.title)),
    selected: now(),
  });
  // Only what was chosen here. To write back what was changed elsewhere could
  // bring back the old value of the next setting.
  row.connect("notify::selected", () => {
    if (row.selected !== now())
      settings.set_string(key, choices[row.selected].id);
  });
  settings.connect(`changed::${key}`, () => {
    row.selected = now();
  });
  return row;
}

function makeToolbar(settings, hasLower) {
  const group = new Adw.PreferencesGroup({ title: "Toolbar" });
  group.add(makeSwitch(settings, "show-toolbar", "Show the toolbar"));
  if (hasLower)
    group.add(makeChoice(settings, "toolbar-screen", "Toolbar on", SCREENS));
  group.add(makeChoice(settings, "side", "Toolbar side", SIDES));
  group.add(
    makeChoice(
      settings,
      "theme",
      "Theme",
      THEMES,
      "Also for the number pad and Markup",
    ),
  );
  // The first time, Custom looks like the theme that was in use.
  let last = settings.get_string("theme");
  settings.connect("changed::theme", () => {
    const now = settings.get_string("theme");
    if (now === "custom" && settings.get_user_value("custom-start") === null)
      startFrom(settings, last);
    last = now;
  });
  // Each screen has its own choice. Only the one in use is shown.
  const hides = ["auto-hide", "auto-hide-main"].map((key) =>
    makeSwitch(
      settings,
      key,
      "Auto-hide toolbar",
      "Tap the tab, swipe from the edge, or stop the mouse there to bring it back",
    ),
  );
  hides.forEach((row) => group.add(row));
  const show = () => {
    const isOnMain =
      !hasLower || settings.get_string("toolbar-screen") === "main";
    hides.forEach((row, i) => {
      row.visible = isOnMain === (i === 1);
    });
  };
  settings.connect("changed::toolbar-screen", show);
  show();
  return group;
}

// Custom gets the values of another theme. Outline is not among them, because in
// Custom the buttons are solid. Glass dark is the nearest.
function startFrom(settings, from) {
  const theme = from in STARTS ? from : "glass-dark";
  settings.set_string("custom-start", theme);
  CUSTOM_KEYS.forEach((key, i) => settings.set_string(key, STARTS[theme][i]));
}

function makeColor(settings, key, title) {
  const place = CUSTOM_KEYS.indexOf(key);
  const button = new Gtk.ColorDialogButton({
    dialog: new Gtk.ColorDialog({ title, with_alpha: false }),
    valign: Gtk.Align.CENTER,
  });
  const now = () =>
    repaired(CUSTOM_KEYS.map((k) => settings.get_string(k)))[place];
  const show = () => {
    const color = new Gdk.RGBA();
    color.parse(now());
    if (!color.equal(button.rgba)) button.rgba = color;
  };
  button.connect("notify::rgba", () => {
    const { red, green, blue } = button.rgba;
    const hex = [red, green, blue]
      .map((v) =>
        Math.round(v * 255)
          .toString(16)
          .padStart(2, "0"),
      )
      .join("");
    if (`#${hex}` !== now()) settings.set_string(key, `#${hex}`);
  });
  settings.connect(`changed::${key}`, show);
  show();
  const row = new Adw.ActionRow({ title, activatable_widget: button });
  row.add_suffix(button);
  return row;
}

// Only there while the theme is Custom.
function makeCustom(settings) {
  const reset = new Gtk.Button({
    label: "Reset",
    tooltip_text: "Back to the theme it started from",
    valign: Gtk.Align.CENTER,
    css_classes: ["flat"],
  });
  const group = new Adw.PreferencesGroup({
    title: "Custom theme",
    header_suffix: reset,
  });
  // This was once a third kind. The list does not have it.
  if (settings.get_string("custom-transparency") === "outline")
    settings.set_string("custom-transparency", "very");
  // Nor does "Start from" have Outline any more. Glass dark is the nearest.
  if (settings.get_string("custom-start") === "outline")
    settings.set_string("custom-start", "glass-dark");
  const [background, button, height, roundness, transparency] = CUSTOM_KEYS;
  const backgroundRow = makeColor(settings, background, "Background color");
  const start = () => settings.get_string("custom-start");
  reset.connect("clicked", () => startFrom(settings, start()));
  const choice = new Adw.ComboRow({
    title: "Start from",
    model: Gtk.StringList.new(START_CHOICES.map((c) => c.title)),
  });
  const show = () => {
    choice.selected = START_CHOICES.findIndex((c) => c.id === start());
    const now = CUSTOM_KEYS.map((key) => settings.get_string(key));
    reset.sensitive = now.join() !== STARTS[start()].join();
    group.visible = settings.get_string("theme") === "custom";
    // The color is kept, for the other three choices.
    const isUsed = settings.get_string(transparency) !== "complete";
    backgroundRow.sensitive = isUsed;
    backgroundRow.subtitle = isUsed
      ? ""
      : "Not used, because there is no background";
  };
  choice.connect("notify::selected", () => {
    const { id } = START_CHOICES[choice.selected];
    if (id !== start()) startFrom(settings, id);
  });
  group.add(choice);
  group.add(backgroundRow);
  group.add(makeColor(settings, button, "Button color"));
  group.add(makeChoice(settings, height, "Height", HEIGHTS));
  group.add(makeChoice(settings, roundness, "Roundness", ROUNDS));
  group.add(
    makeChoice(settings, transparency, "Background transparency", CLEARS),
  );
  for (const key of ["theme", "custom-start", ...CUSTOM_KEYS])
    settings.connect(`changed::${key}`, show);
  show();
  return group;
}

// One switch for each entry of buttons.js, and where the buttons are.
// `none` are the names of buttons that this computer has no use for.
function makeButtons(settings, none) {
  const reset = new Gtk.Button({
    label: "Reset to default",
    valign: Gtk.Align.CENTER,
    css_classes: ["flat"],
  });
  reset.connect("clicked", () => {
    for (const key of [HIDDEN, CHOSEN, PLACES]) settings.reset(key);
  });
  const group = new Adw.PreferencesGroup({
    title: "Toolbar buttons",
    description: HIDDEN_WORK,
    header_suffix: reset,
  });
  const added = (list, id) => [...list.filter((i) => i !== id), id];
  const removed = (list, id) => list.filter((i) => i !== id);
  const now = () =>
    chosenIds(settings.get_strv(HIDDEN), settings.get_strv(CHOSEN)).filter(
      (id) => !none.includes(id),
    );
  const cells = () => layout(now(), readPlaces(settings));
  const places = makePlaces(settings, cells);
  const buttons = BUTTONS.filter(({ id }) => !none.includes(id));
  const rows = buttons.map(({ id, title, isNew }) => {
    const row = new Adw.SwitchRow({ title });
    row.connect("notify::active", () => {
      const isOn = row.active;
      if (isOn === now().includes(id)) return;
      // Only one setting, because each change shows all rows anew.
      // Damaged settings can have it there too.
      const hidden = settings.get_strv(HIDDEN);
      if (isNew && isOn && hidden.includes(id))
        settings.set_strv(HIDDEN, removed(hidden, id));
      const [key, isIn] = isNew ? [CHOSEN, isOn] : [HIDDEN, !isOn];
      const list = settings.get_strv(key);
      settings.set_strv(key, isIn ? added(list, id) : removed(list, id));
      // From now on it has this place, whatever else comes and goes.
      if (Object.keys(readPlaces(settings)).length > 0)
        storePlaces(settings, cells());
    });
    group.add(row);
    return [id, row];
  });
  const show = () => {
    const shown = now();
    let isFull = false;
    for (const [id, row] of rows) {
      const isOn = shown.includes(id);
      const hasRoom = isOn || fits([...shown, id]);
      row.active = isOn;
      row.sensitive = hasRoom;
      row.subtitle = hasRoom ? "" : FULL;
      isFull ||= !hasRoom;
    }
    // Here too, because the words of a row that can't be used are pale.
    group.description = isFull ? FULL : HIDDEN_WORK;
    reset.sensitive = [HIDDEN, CHOSEN, PLACES].some(
      (key) => settings.get_value(key).n_children() > 0,
    );
    places.show();
  };
  for (const key of [HIDDEN, CHOSEN, PLACES])
    settings.connect(`changed::${key}`, show);
  show();
  return [places.group, group];
}

// What each program that writes starts with.
function addStarts(group, settings) {
  for (const { id, title, colors } of PROGRAMS) {
    group.add(
      makeChoice(settings, `${id}-color`, `${title}: starting color`, colors),
    );
    group.add(
      makeChoice(settings, `${id}-width`, `${title}: starting width`, WIDTHS),
    );
  }
  group.add(
    makeSwitch(
      settings,
      "markup-ask",
      "Markup: always ask for the screen",
      "With another screen connected. If off, it starts on the last one",
    ),
  );
  return group;
}

function makeOther(settings) {
  const group = new Adw.PreferencesGroup({ title: "Number pad and icon" });
  group.add(
    makeSwitch(
      settings,
      "pad-high-first",
      "7 8 9 on top",
      "Order of the keys on the number pad",
    ),
  );
  group.add(makeChoice(settings, "number-size", "Number size", NUMBER_SIZES));
  group.add(
    makeChoice(
      settings,
      "pad-size",
      "Number pad size",
      PAD_SIZES,
      "Large is 20 percent larger, if there is room",
    ),
  );
  group.add(
    makeSwitch(
      settings,
      "show-icon",
      "Show the icon in the top bar",
      "To get it back, right-click InkDock in the app grid and choose InkDock Settings",
    ),
  );
  return group;
}

function makeKeys(settings) {
  const group = new Adw.PreferencesGroup({ title: "Keys" });
  group.add(
    makeSwitch(
      settings,
      "microphone-key",
      "Microphone key mutes all microphones",
      "For the key with the crossed-out microphone, often Fn+F9",
    ),
  );
  return group;
}

// `metadata` is what GNOME has loaded, `dir` has what is installed.
function makeAbout(metadata, dir) {
  const version = metadata["version-name"];
  const commit = metadata.commit ?? "unknown";
  const page = new Adw.PreferencesPage({
    title: "About",
    icon_name: "help-about-symbolic",
  });

  const group = new Adw.PreferencesGroup({ title: "InkDock" });
  if (isWaiting(read(dir.get_child("metadata.json")), metadata))
    group.add(new Adw.ActionRow({ title: UPDATED, css_classes: ["accent"] }));
  const row = new Adw.ActionRow({
    title: "Version",
    subtitle: shown(metadata),
  });
  if (version.includes("beta"))
    row.add_suffix(
      new Gtk.Label({ label: "Beta", css_classes: ["accent", "heading"] }),
    );
  group.add(row);
  const copy = new Gtk.Button({
    label: "Copy version info",
    valign: Gtk.Align.CENTER,
  });
  copy.connect("clicked", () => {
    copy.get_clipboard().set(versionInfo(version, commit, PACKAGE_VERSION));
    copy.label = "Copied";
  });
  const report = new Adw.ActionRow({
    title: "For a bug report",
    subtitle:
      "InkDock, GNOME, Fedora and kernel versions, and the laptop model",
  });
  report.add_suffix(copy);
  group.add(report);
  page.add(group);

  const license = new Adw.PreferencesGroup({ title: "License" });
  license.add(
    new Adw.ActionRow({
      title: "Copyright (C) 2026 MechEng70",
      subtitle:
        "GNU General Public License, version 3 or later. You may use, share and change InkDock. It comes with no warranty.",
    }),
  );
  license.add(
    new Adw.ActionRow({ title: "InkDock is not made or supported by ASUS" }),
  );
  page.add(license);
  return page;
}
