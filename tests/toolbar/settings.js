// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The real Settings window of the installed extension, in a program of its own.
// Run by test.py. For each line it is sent, it answers with one line of JSON:
// all the rows that can be seen, and the settings that the window has written.
// Nobody touches it, so it has no reason to write any.

import Adw from "gi://Adw?version=1";
import Gio from "gi://Gio";
import GLib from "gi://GLib";
import GioUnix from "gi://GioUnix";
import Gtk from "gi://Gtk?version=4.0";
import System from "system";

const [folder] = System.programArgs;
Gio.Resource.load(
  "/usr/share/gnome-shell/org.gnome.Shell.Extensions.src.gresource",
)._register();
const { default: Preferences } = await import(`file://${folder}/prefs.js`);

const written = [];
for (const name of ["set_string", "set_strv", "set_boolean", "set_value"]) {
  const real = Gio.Settings.prototype[name];
  Gio.Settings.prototype[name] = function (key, value) {
    written.push(key);
    return real.call(this, key, value);
  };
}

function valueOf(row) {
  if (row instanceof Adw.SwitchRow) return row.active;
  if (row instanceof Adw.ComboRow) return row.selected_item?.string ?? null;
  const find = (widget) => {
    if (widget instanceof Gtk.ColorDialogButton) return widget.rgba.to_string();
    for (let c = widget.get_first_child(); c; c = c.get_next_sibling()) {
      const found = find(c);
      if (found) return found;
    }
    return null;
  };
  return find(row);
}

function rowsIn(widget, group = "") {
  const title =
    widget instanceof Adw.PreferencesGroup ? (widget.title ?? "") : group;
  if (!widget.visible) return [];
  if (widget instanceof Adw.ActionRow)
    return [
      {
        group: title,
        title: widget.title,
        subtitle: widget.subtitle ?? "",
        enabled: widget.sensitive,
        value: valueOf(widget),
      },
    ];
  const rows = [];
  for (let c = widget.get_first_child(); c; c = c.get_next_sibling())
    rows.push(...rowsIn(c, title));
  return rows;
}

Adw.init();
const dir = Gio.File.new_for_path(folder);
const [, bytes] = dir.get_child("metadata.json").load_contents(null);
const metadata = {
  ...JSON.parse(new TextDecoder().decode(bytes)),
  dir,
  path: folder,
};
const window = new Adw.PreferencesWindow();
await new Preferences(metadata).fillPreferencesWindow(window);
window.present();

const loop = new GLib.MainLoop(null, false);
const input = new Gio.DataInputStream({
  base_stream: GioUnix.InputStream.new(0, false),
});
function next() {
  input.read_line_async(GLib.PRIORITY_DEFAULT, null, (_, result) => {
    const [line] = input.read_line_finish_utf8(result);
    if (line === null) {
      loop.quit();
      return;
    }
    globalThis.print(JSON.stringify({ rows: rowsIn(window), written }));
    next();
  });
}
next();
loop.run();
