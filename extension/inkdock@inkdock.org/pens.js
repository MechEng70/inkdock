// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The Pens group in Settings. It only runs the inkdock command, which knows about
// pens and also works while InkDock is turned off. Imports nothing from GNOME's
// own settings window, so tests can show it alone.

import Adw from "gi://Adw";
import Gio from "gi://Gio";
import GLib from "gi://GLib";
import Gtk from "gi://Gtk";

const PROGRAM = GLib.build_filenamev([
  GLib.get_home_dir(),
  ".local/bin/inkdock",
]);
const USUAL = "Set each pen to its own screen";
const DONE = "Each pen is set to its own screen";

// Calls `done` with nothing, or with a text for the user if it did not work.
function run(words, done) {
  try {
    const program = Gio.Subprocess.new(
      [PROGRAM, ...words],
      Gio.SubprocessFlags.STDOUT_SILENCE | Gio.SubprocessFlags.STDERR_PIPE,
    );
    program.communicate_utf8_async(null, null, (_, result) => {
      let problem = "That did not work";
      try {
        const [, , errors] = program.communicate_utf8_finish(result);
        problem = program.get_successful() ? null : errors.trim() || problem;
      } catch (e) {
        console.error(`InkDock: ${e.message}`);
      }
      done(problem);
    });
  } catch (e) {
    console.error(`InkDock: ${e.message}`);
    done("InkDock's program could not be started. Run install.sh");
  }
}

export function makePens() {
  const button = new Gtk.Button({
    label: "Reset pen settings",
    valign: Gtk.Align.CENTER,
    sensitive: false,
  });
  const row = new Adw.ActionRow({
    title: "Pens",
    subtitle: USUAL,
    use_markup: false,
  });
  row.add_suffix(button);
  const group = new Adw.PreferencesGroup({ title: "Pens" });
  group.add(row);
  // Grey, with the reason, on a computer whose pens or screens are not known.
  run(["pens"], (problem) => {
    button.sensitive = problem === null;
    row.subtitle = problem ?? USUAL;
  });
  button.connect("clicked", () => {
    const question = new Adw.AlertDialog({
      heading: "Reset pen settings?",
      body: "Each pen will work on its own built-in screen. Your present settings are saved first.",
      default_response: "cancel",
      close_response: "cancel",
    });
    question.add_response("cancel", "Cancel");
    question.add_response("reset", "Reset");
    question.connect("response", (_, answer) => {
      if (answer !== "reset") return;
      button.sensitive = false;
      run(["pens", "reset", "--yes"], (problem) => {
        button.sensitive = true;
        row.subtitle = problem ?? DONE;
      });
    });
    question.present(button);
  });
  return group;
}
