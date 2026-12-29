# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later

"""Stands in for Mutter's display service. Like the real one it keeps a layout
for each exact set of connectors and lines monitors up in a row otherwise."""

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

XML = """<node><interface name="org.gnome.Mutter.DisplayConfig">
<method name="GetCurrentState"><arg type="u" direction="out"/>
<arg type="a((ssss)a(siiddada{sv})a{sv})" direction="out"/>
<arg type="a(iiduba(ssss)a{sv})" direction="out"/><arg type="a{sv}" direction="out"/></method>
<method name="ApplyMonitorsConfig"><arg type="u" direction="in"/><arg type="u" direction="in"/>
<arg type="a(iiduba(ssa{sv}))" direction="in"/><arg type="a{sv}" direction="in"/></method>
<signal name="MonitorsChanged"/></interface>
<interface name="org.inkdock.Desk"><method name="Dock"><arg type="s" direction="in"/></method>
<method name="Show"><arg type="s" direction="out"/></method>
<method name="Drag"><arg type="s" direction="in"/><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
<method name="Wake"/></interface></node>"""

MODES = {
    "SDC": ("0x4190", "2880x1800@120.001", 1920, 1.5),
    "BOE": ("0x0a8d", "2880x864@120.016", 1920, 1.5),
    "SAM": ("Odyssey", "2560x1440@164.835", 2560, 1.0),
    "HPN": ("Z27n", "2560x1440@59.951", 2560, 1.0),
}
DOCKS = {
    "desk": [("DP-5", "SAM"), ("DP-7", "HPN")],
    "desk2": [("DP-6", "SAM"), ("DP-9", "HPN")],
    "none": [],
}
# Connector: x, y, transform, primary
FOUR = {"DP-5": (2560, 0, 0, 0), "eDP-1": (1562, 1440, 0, 1), "DP-7": (0, 0, 1, 0), "DP-1": (1562, 2640, 0, 0)}
MOVED = {"DP-5": (2560, 0, 0, 0), "eDP-1": (1842, 1440, 0, 1), "DP-7": (0, 0, 0, 0)}


class Desk:
    dock = "desk"
    serial = 1
    applied = 0
    persistent = 0

    def __init__(self, bus):
        self.bus = bus
        self.saved = {frozenset(FOUR): FOUR, frozenset(MOVED): MOVED}
        self.monitors = {}
        self.follow()
        GLib.timeout_add(30, self.follow)

    def follow(self):
        lit = open("/sys/class/drm/card1-DP-1/edid", "rb").read(12)[8:10] == b"\x09\xe5"
        now = dict([("eDP-1", "SDC")] + DOCKS[self.dock] + ([("DP-1", "BOE")] if lit else []))
        if now != self.monitors:
            self.monitors = now
            self.choose()
        return True

    def choose(self):
        row, x = {}, 0
        for c, v in self.monitors.items():
            row[c] = (x, 0, 0, int(c == "eDP-1"))
            x += MODES[v][2]
        self.layout = dict(self.saved.get(frozenset(self.monitors), row))
        self.changed()

    def changed(self):
        self.serial += 1
        self.bus.emit_signal(None, "/org/gnome/Mutter/DisplayConfig", "org.gnome.Mutter.DisplayConfig", "MonitorsChanged", None)

    def name(self, connector):
        vendor = self.monitors[connector]
        return (connector, vendor, MODES[vendor][0], "0x0")

    def state(self):
        yes = GLib.Variant("b", True)
        monitors = []
        for c, v in self.monitors.items():
            mode = (MODES[v][1], 100, 100, 60.0, 1.0, [1.0, 1.5], {"is-current": yes})
            about = {"color-mode": GLib.Variant("u", 0), "rgb-range": GLib.Variant("u", 1)}
            monitors.append((self.name(c), [mode], about))
        logical = [
            (x, y, MODES[self.monitors[c]][3], t, bool(p), [self.name(c)], {})
            for c, (x, y, t, p) in self.layout.items()
        ]
        about = {"layout-mode": GLib.Variant("u", 1), "supports-changing-layout-mode": yes}
        return GLib.Variant(
            "(ua((ssss)a(siiddada{sv})a{sv})a(iiduba(ssss)a{sv})a{sv})",
            (self.serial, monitors, logical, about),
        )

    def call(self, _bus, _who, _path, _interface, method, args, answer):
        args = args.unpack()
        if method == "GetCurrentState":
            return answer.return_value(self.state())
        if method == "Show":
            places = " ".join(f"{self.monitors[c]}={x},{y},{t},{p}" for c, (x, y, t, p) in sorted(self.layout.items(), key=lambda i: self.monitors[i[0]]))
            return answer.return_value(GLib.Variant("(s)", (f"{places} persistent={self.persistent}",)))
        if method == "ApplyMonitorsConfig":
            serial, how, areas, _ = args
            wrong = None
            if serial != self.serial:
                wrong = "org.freedesktop.DBus.Error.AccessDenied"
            elif min(a[0] for a in areas) or min(a[1] for a in areas) or sum(a[4] for a in areas) != 1:
                wrong = "org.freedesktop.DBus.Error.InvalidArgs"
            if wrong:
                return answer.return_dbus_error(wrong, "refused")
            self.persistent += how == 2
            self.layout = {m[0]: (a[0], a[1], a[3], int(a[4])) for a in areas for m in a[5]}
            answer.return_value(None)
            return self.changed()
        if method == "Dock":
            self.dock = args[0]
        elif method == "Drag":
            connector = next(c for c, v in self.monitors.items() if v == args[0])
            self.layout[connector] = (args[1], args[2], *self.layout[connector][2:])
            self.saved[frozenset(self.monitors)] = dict(self.layout)
            self.changed()
        elif method == "Wake":
            self.choose()
        answer.return_value(None)


bus = Gio.bus_get_sync(Gio.BusType.SESSION)
desk = Desk(bus)
for interface in Gio.DBusNodeInfo.new_for_xml(XML).interfaces:
    bus.register_object("/org/gnome/Mutter/DisplayConfig", interface, desk.call, None, None)
Gio.bus_own_name_on_connection(bus, "org.gnome.Mutter.DisplayConfig", 0, None, None)
GLib.MainLoop().run()
