# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later

"""A window with two text fields. Writes "first|second" to a file on every change,
and a line to a second file for every Enter.

Usage: fields.py <4 for Wayland, 3 for X11> <file>
"""

import sys

import gi

version, file = sys.argv[1:]
gi.require_version("Gtk", f"{version}.0")
from gi.repository import GLib, Gtk  # noqa: E402

fields = [Gtk.Entry(), Gtk.Entry()]


def write(*_):
    with open(file, "w") as f:
        f.write("|".join(e.get_text() for e in fields))


def entered(*_):
    with open(f"{file}.entered", "a") as f:
        f.write("enter\n")


box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
for e in fields:
    e.connect("changed", write)
    e.connect("activate", entered)
    box.append(e) if version == "4" else box.add(e)
title = f"fields {version}"
if version == "4":
    window = Gtk.Window(title=title, child=box, default_width=400)
    window.present()
else:
    Gtk.init([])
    window = Gtk.Window(title=title, default_width=400)
    window.add(box)
    window.show_all()
write()
GLib.MainLoop().run()
