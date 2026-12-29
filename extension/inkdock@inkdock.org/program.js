// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Runs the inkdock command, which works without the service, and knows whether
// InkDock is turned on. That is systemd's own setting, so there is only one.

import Gio from "gi://Gio";
import GLib from "gi://GLib";

const PROGRAM = GLib.build_filenamev([
  GLib.get_home_dir(),
  ".local/bin/inkdock",
]);
// What systemd starts at login.
const LINK = GLib.build_filenamev([
  GLib.get_user_config_dir(),
  "systemd/user/graphical-session.target.wants/inkdock.service",
]);

export class Program {
  // `onChange` runs when InkDock is turned on or off, here or in a terminal.
  constructor(onChange) {
    this._cancel = new Gio.Cancellable();
    this._monitor = Gio.File.new_for_path(LINK).monitor_file(
      Gio.FileMonitorFlags.NONE,
      null,
    );
    this._monitor.connectObject("changed", onChange, this);
  }

  destroy() {
    this._cancel.cancel();
    this._monitor.disconnectObject(this);
    this._monitor.cancel();
  }

  isTurnedOff() {
    return !GLib.file_test(LINK, GLib.FileTest.IS_SYMLINK);
  }

  // Resolves to nothing, or to a text for the user if it did not work.
  async run(...words) {
    const { isDone, errors } = await this._start(words);
    if (isDone || this._cancel.is_cancelled()) return null;
    return errors || "That did not work";
  }

  // What is off now, asked without the service. Null if it is not known.
  async status() {
    const { output } = await this._start(["status"]);
    const found = new Map(
      output.split("\n").map((line) => {
        const [name, ...rest] = line.split(": ");
        return [name, rest.join(": ")];
      }),
    );
    if (!found.has("TurnedOff")) return null;
    return {
      camera: found.get("Camera"),
      microphone: found.get("Microphone"),
      power: found.get("ScreenPower"),
      reason: found.get("ScreenReason") ?? "",
      turnedOff: found.get("TurnedOff").split(", ").filter(Boolean),
    };
  }

  _start(words) {
    return new Promise((resolve) => {
      const failed = (e) => {
        if (!e.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.CANCELLED))
          console.error(`InkDock: ${e.message}`);
        resolve({
          isDone: false,
          output: "",
          errors: "InkDock's program could not be started. Run install.sh",
        });
      };
      try {
        const program = Gio.Subprocess.new(
          [PROGRAM, ...words],
          Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_PIPE,
        );
        program.communicate_utf8_async(null, this._cancel, (_, result) => {
          try {
            const [, output, errors] = program.communicate_utf8_finish(result);
            resolve({
              isDone: program.get_successful(),
              output,
              errors: errors.trim(),
            });
          } catch (e) {
            failed(e);
          }
        });
      } catch (e) {
        failed(e);
      }
    });
  }
}
