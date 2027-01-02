// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The person's own colors, in the file that the sketch pad has too. Both read it
// before they change it, so that neither undoes what the other did.

import Gio from "gi://Gio";
import GLib from "gi://GLib";
import { customColors } from "./inks.js";

const colorFile = () =>
  Gio.File.new_for_path(
    GLib.build_filenamev([
      GLib.get_user_config_dir(),
      "inkdock/sketch-colors.ini",
    ]),
  );

const readColors = (file) =>
  new Promise((done, fail) => {
    file.load_contents_async(null, (_, result) => {
      try {
        const [, bytes] = file.load_contents_finish(result);
        done(customColors(new TextDecoder().decode(bytes)));
      } catch (e) {
        if (e.matches?.(Gio.IOErrorEnum, Gio.IOErrorEnum.NOT_FOUND)) done(null);
        else fail(e);
      }
    });
  });

// As the sketch pad writes it.
const keepColors = (file, colors) =>
  new Promise((done, fail) => {
    const folder = file.get_parent();
    if (!folder.query_exists(null)) folder.make_directory_with_parents(null);
    file.replace_contents_bytes_async(
      new TextEncoder().encode(`[colors]\nrecent=${colors.join(";")}\n`),
      null,
      false,
      Gio.FileCreateFlags.NONE,
      null,
      (_, result) => {
        try {
          file.replace_contents_finish(result);
          done();
        } catch (e) {
          fail(e);
        }
      },
    );
  });

const warn = (e) => console.warn(`InkDock: custom colors: ${e.message}`);

export class CustomColors {
  // `onChange` gets the colors, those before, and what a tool gets for one that
  // was changed here.
  constructor(onChange) {
    this._onChange = onChange;
    this.colors = [];
    this._inFile = null; // What was in the file last time, if it had a list.
    this._last = Promise.resolve();
    this._monitor = null;
  }

  // Looks again when the sketch pad writes the file, until unwatch().
  watch() {
    this.unwatch();
    try {
      this._monitor = colorFile().monitor_file(
        Gio.FileMonitorFlags.WATCH_MOVES,
        null,
      );
      this._monitor.connect("changed", () => this.edit());
    } catch (e) {
      warn(e);
    }
    this.edit();
  }

  unwatch() {
    this._monitor?.cancel();
    this._monitor = null;
  }

  // Reads the file, and then lets `work` change the colors, as the functions in
  // inks.js do. Answers with their outcome, before that is written. One after the
  // other, so that none is lost.
  edit(work = null) {
    const answer = this._last.then(() => this._edit(work));
    this._last = answer.then(({ written }) => written).catch(warn);
    return answer.then(
      ({ outcome }) => outcome,
      () => undefined,
    );
  }

  async _edit(work) {
    const file = colorFile();
    // Not being able to read or write is no reason to disturb.
    const kept = await readColors(file).catch((e) => {
      warn(e);
      return null;
    });
    const before = this.colors;
    // If the file is as before, what is here counts: it can differ, if it could
    // not be written.
    if (kept && `${kept}` !== `${this._inFile}`) this.colors = kept;
    if (kept) this._inFile = kept;
    const { outcome, colors, instead } = work?.(this.colors) ?? {};
    if (outcome === "done") this.colors = colors;
    if (`${before}` !== `${this.colors}`)
      this._onChange(this.colors, before, instead);
    if (outcome !== "done") return { outcome };
    const now = this.colors;
    // In an object, or the answer would wait for it.
    const written = keepColors(file, now).then(() => {
      this._inFile = now;
    }, warn);
    return { outcome, written };
  }
}
