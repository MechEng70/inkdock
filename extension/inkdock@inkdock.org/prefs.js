// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

import Adw from "gi://Adw";
import Gio from "gi://Gio";
import Gtk from "gi://Gtk";
import { ExtensionPreferences } from "resource:///org/gnome/Shell/Extensions/js/extensions/prefs.js";
import { PACKAGE_VERSION } from "resource:///org/gnome/Shell/Extensions/js/misc/config.js";
import { BUTTONS } from "./buttons.js";
import { makePens } from "./pens.js";
import { read, versionInfo } from "./report.js";
import { UPDATED, isWaiting } from "./version.js";

const SIDES = ["left", "right"];
const HIDDEN = "hidden-buttons";

export default class InkDockPreferences extends ExtensionPreferences {
  fillPreferencesWindow(window) {
    const settings = this.getSettings();
    const page = new Adw.PreferencesPage({
      title: "Settings",
      icon_name: "preferences-system-symbolic",
    });
    for (const group of [
      makeToolbar(settings),
      makeButtons(settings),
      makeOther(settings),
      makePens(),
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

function makeSwitch(settings, key, title, subtitle = "") {
  const row = new Adw.SwitchRow({ title, subtitle });
  settings.bind(key, row, "active", Gio.SettingsBindFlags.DEFAULT);
  return row;
}

function makeToolbar(settings) {
  const side = new Adw.ComboRow({
    title: "Toolbar side",
    model: Gtk.StringList.new(["Left", "Right"]),
    selected: SIDES.indexOf(settings.get_string("side")),
  });
  side.connect("notify::selected", () =>
    settings.set_string("side", SIDES[side.selected]),
  );
  settings.connect("changed::side", () => {
    side.selected = SIDES.indexOf(settings.get_string("side"));
  });
  const group = new Adw.PreferencesGroup({ title: "Toolbar" });
  group.add(makeSwitch(settings, "show-toolbar", "Show the toolbar"));
  group.add(side);
  group.add(
    makeSwitch(
      settings,
      "auto-hide",
      "Auto-hide toolbar",
      "Tap the tab, swipe from the edge, or stop the mouse there to bring it back",
    ),
  );
  return group;
}

// One switch for each entry of buttons.js.
function makeButtons(settings) {
  const reset = new Gtk.Button({
    label: "Reset to default",
    valign: Gtk.Align.CENTER,
    css_classes: ["flat"],
  });
  reset.connect("clicked", () => settings.reset(HIDDEN));
  const group = new Adw.PreferencesGroup({
    title: "Toolbar buttons",
    description: "Hidden buttons still work from the menu and the keyboard",
    header_suffix: reset,
  });
  const rows = BUTTONS.map(({ id, title }) => {
    const row = new Adw.SwitchRow({ title });
    row.connect("notify::active", () => {
      const hidden = settings.get_strv(HIDDEN);
      if (row.active !== hidden.includes(id)) return;
      settings.set_strv(
        HIDDEN,
        row.active ? hidden.filter((h) => h !== id) : [...hidden, id],
      );
    });
    group.add(row);
    return [id, row];
  });
  const show = () => {
    const hidden = settings.get_strv(HIDDEN);
    for (const [id, row] of rows) row.active = !hidden.includes(id);
    reset.sensitive = hidden.length > 0;
  };
  settings.connect(`changed::${HIDDEN}`, show);
  show();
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

// `metadata` is what GNOME has loaded, `dir` has what is installed.
function makeAbout(metadata, dir) {
  const version = metadata["version-name"];
  const commit = metadata.commit ?? "unknown";
  const page = new Adw.PreferencesPage({
    title: "About",
    icon_name: "help-about-symbolic",
  });

  const group = new Adw.PreferencesGroup({ title: "InkDock" });
  if (isWaiting(read(dir.get_child("metadata.json")), version))
    group.add(new Adw.ActionRow({ title: UPDATED, css_classes: ["accent"] }));
  const row = new Adw.ActionRow({ title: "Version", subtitle: version });
  if (version.includes("beta"))
    row.add_suffix(
      new Gtk.Label({ label: "Beta", css_classes: ["accent", "heading"] }),
    );
  group.add(row);
  group.add(new Adw.ActionRow({ title: "Build", subtitle: commit }));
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
