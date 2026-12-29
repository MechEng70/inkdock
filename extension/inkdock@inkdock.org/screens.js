// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Finds screens by vendor and product, never by connector.

import GLib from "gi://GLib";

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

// The number GNOME uses for the screen now, or -1 if it is not connected.
export function find({ vendor, product, test }) {
  const manager = global.backend.get_monitor_manager();
  const connector = GLib.getenv(test);
  const monitor = manager
    .get_monitors()
    .find((m) =>
      connector
        ? m.get_connector() === connector
        : m.get_vendor() === vendor &&
          m.get_product()?.toLowerCase() === product,
    );
  return monitor
    ? manager.get_monitor_for_connector(monitor.get_connector())
    : -1;
}
