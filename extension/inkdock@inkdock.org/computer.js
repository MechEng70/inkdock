// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// What kind of computer this is, from the system's files. Decides what is shown,
// and whether GNOME's brightness is used, see `mayDim` in screens.js. The lower
// screen itself is guarded by the helper and the service, in crates. The settings
// window uses this too, so it must not import anything from GNOME Shell.

import Gio from "gi://Gio";
import GLib from "gi://GLib";
import { sizeFromEdid } from "./measure.js";

// The installer looks in the same places.
const LIGHTS = ["/sys/class/backlight", "/sys/class/leds"];
const BOARD = "/sys/class/dmi/id/board_name";
const TESTED = "UX8402VV";
const SCREENS = "/sys/class/drm";

// Tests run on any computer, so they say which one it is: UX8402VV, "screenpad"
// for another one with such a screen, or "plain" for one without.
const test = () => GLib.getenv("INKDOCK_TEST_COMPUTER");

function read(path) {
  try {
    const [, bytes] = Gio.File.new_for_path(path).load_contents(null);
    return bytes;
  } catch {
    return new Uint8Array();
  }
}

function list(folder) {
  const names = [];
  try {
    const dir = GLib.Dir.open(folder, 0);
    for (let name; (name = dir.read_name()) !== null;) names.push(name);
    dir.close();
  } catch {
    // Then there is nothing to find.
  }
  return names;
}

// Whether Linux knows a lower screen, also while it is off.
export const hasScreenPad = () =>
  test()
    ? test() !== "plain"
    : LIGHTS.flatMap(list).some((name) => name.includes("screenpad"));

// Whether this is the laptop whose lower screen InkDock knows.
let board = null;
export const isKnown = () => {
  board ??= test() ?? new TextDecoder().decode(read(BOARD)).trim();
  return board === TESTED;
};

// Width and height in millimetres of the screen on this connector, or null.
export function sizeOf(connector) {
  const given = GLib.getenv("INKDOCK_TEST_MAIN_SIZE");
  if (given) return given.split("x").map(Number);
  return (
    list(SCREENS)
      // card1-DP-1 is not card1-eDP-1.
      .filter((name) => name.replace(/^card\d+-/, "") === connector)
      .map((name) => sizeFromEdid(read(`${SCREENS}/${name}/edid`)))
      .find((size) => size) ?? null
  );
}
