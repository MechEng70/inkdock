// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The text of the button "Copy version info" in Settings, for bug reports.
// Nothing else goes in here: no names, no paths, no serial numbers.

import Gio from "gi://Gio";
import GLib from "gi://GLib";

export function read(file) {
  try {
    return new TextDecoder().decode(file.load_contents(null)[1]).trim();
  } catch {
    return "";
  }
}

export function versionInfo(version, commit, gnome) {
  const line = (path) => read(Gio.File.new_for_path(path)) || "unknown";
  return [
    `InkDock ${version} (${commit})`,
    `GNOME ${gnome}`,
    `Fedora ${GLib.get_os_info("VERSION_ID")}`,
    `Kernel ${line("/proc/sys/kernel/osrelease")}`,
    `Laptop ${line("/sys/class/dmi/id/product_name")}`,
  ].join("\n");
}
