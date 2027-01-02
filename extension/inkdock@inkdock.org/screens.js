// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Finds screens by vendor and product, never by connector. On a laptop that
// InkDock does not know, the main screen is the one that is built in.

import GLib from "gi://GLib";
import * as Main from "resource:///org/gnome/shell/ui/main.js";
import { named } from "./arrange.js";
import { hasScreenPad, isKnown, sizeOf } from "./computer.js";
import { pointsPerMm } from "./measure.js";

// Virtual screens in a test session all have the same IDs, so tests name a
// connector instead.
export const LOWER = {
  vendor: "BOE",
  product: "0x0a8d",
  test: "INKDOCK_TEST_LOWER_SCREEN",
};
export const MAIN = {
  vendor: "SDC",
  product: "0x4190",
  test: "INKDOCK_TEST_MAIN_SCREEN",
};

const manager = () => global.backend.get_monitor_manager();
const indexOf = (monitor) =>
  manager().get_monitor_for_connector(monitor.get_connector());

function isIt(monitor, { vendor, product, test }) {
  const connector = GLib.getenv(test);
  if (connector) return monitor.get_connector() === connector;
  return (
    monitor.get_vendor() === vendor &&
    monitor.get_product()?.toLowerCase() === product
  );
}

// The number GNOME uses for the screen now, or -1 if it is not connected.
export function find(which) {
  const all = manager().get_monitors();
  let monitor = all.find((m) => isIt(m, which));
  if (!monitor && which === MAIN && !GLib.getenv(MAIN.test)) {
    const own = all.filter(
      (m) => m.is_builtin() && !isIt(m, LOWER) && indexOf(m) >= 0,
    );
    const { primaryIndex } = Main.layoutManager;
    monitor = own.find((m) => indexOf(m) === primaryIndex) ?? own[0];
  }
  return monitor ? indexOf(monitor) : -1;
}

// The main screen, or the one that GNOME calls so if none is built in, or the lid
// is closed.
export function mainIndex() {
  const index = find(MAIN);
  return index >= 0 ? index : Main.layoutManager.primaryIndex;
}

// Whether there is a lower screen for the toolbar, also while that is off. An
// ASUS laptop that InkDock does not know can have one that it must not switch.
// There, as on all other laptops, only the main screen counts.
export const hasLower = () => find(LOWER) >= 0 || isKnown();

// Whether InkDock may change a brightness here. Not next to a lower screen that it
// does not know, also not that of the main screen: where a built-in screen has no
// light of its own, GNOME takes the first one it finds, which can be the lower one.
export const mayDim = () => isKnown() || !(hasLower() || hasScreenPad());

// How many of GNOME's points are in a millimetre of a screen. `unit` is the
// number of pixels of the stage in a point.
export function density(index, unit) {
  const { width, height } = Main.layoutManager.monitors[index];
  const monitor = manager()
    .get_monitors()
    .find((m) => indexOf(m) === index);
  return pointsPerMm(
    { width: width / unit, height: height / unit },
    monitor ? sizeOf(monitor.get_connector()) : null,
  );
}

// Every screen as { index, id, plug, kind, name, place }. `kind` is "main", "lower" or
// "other". Two that show the same count as one.
export function allScreens() {
  const [main, lower] = [mainIndex(), find(LOWER)];
  const found = new Map();
  for (const m of manager().get_monitors()) {
    const index = indexOf(m);
    const screen = Main.layoutManager.monitors[index];
    if (!screen || found.has(index)) continue;
    const kind = index === main ? "main" : index === lower ? "lower" : "other";
    const { x, y, width, height } = screen;
    found.set(index, {
      index,
      id:
        kind === "other"
          ? [
              m.get_connector(),
              m.get_vendor(),
              m.get_product(),
              m.get_serial(),
            ].join("|")
          : kind,
      plug: m.get_connector(),
      kind,
      name:
        { main: "Main screen", lower: "Lower screen" }[kind] ??
        (m.get_display_name() || m.get_connector()),
      place: { x, y, width, height },
    });
  }
  return named([...found.values()]);
}
