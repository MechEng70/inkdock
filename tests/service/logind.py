# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later

"""Stands in for systemd-logind in the sandbox: writes the fake brightness."""

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

XML = """<node><interface name="org.freedesktop.login1.Session">
<method name="SetBrightness"><arg type="s" direction="in"/>
<arg type="s" direction="in"/><arg type="u" direction="in"/></method>
</interface></node>"""


def call(_bus, _who, _path, _interface, _method, args, answer):
    kind, name, value = args.unpack()
    with open(f"/sys/class/{kind}/{name}/brightness", "w") as f:
        f.write(f"{value}\n")
    # Every request, also one that changes nothing.
    with open("/tmp/lights", "a") as f:
        f.write(f"{value}\n")
    answer.return_value(None)


USER = """<node><interface name="org.freedesktop.login1.User">
<property name="Display" type="(so)" access="read"/>
</interface></node>"""


def login(*_):
    """The number of the current login, which a test can change."""
    with open("/tmp/login") as f:
        return GLib.Variant("(so)", (f.read().strip(), "/"))


NOTICES = """<node><interface name="org.freedesktop.Notifications">
<method name="Notify"><arg type="s" direction="in"/><arg type="u" direction="in"/>
<arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="s" direction="in"/>
<arg type="as" direction="in"/><arg type="a{sv}" direction="in"/><arg type="i" direction="in"/>
<arg type="u" direction="out"/></method>
</interface></node>"""


def notify(_bus, _who, _path, _interface, _method, args, answer):
    with open("/tmp/notice", "a") as f:
        f.write(args.unpack()[4] + "\n")
    answer.return_value(GLib.Variant("(u)", (1,)))


bus = Gio.bus_get_sync(Gio.BusType.SESSION)
interface = Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0]
path = "/org/freedesktop/login1/session/auto"
bus.register_object(path, interface, call, None, None)
user = Gio.DBusNodeInfo.new_for_xml(USER).interfaces[0]
bus.register_object("/org/freedesktop/login1/user/self", user, None, login, None)
Gio.bus_own_name_on_connection(bus, "org.freedesktop.login1", 0, None, None)
notices = Gio.DBusNodeInfo.new_for_xml(NOTICES).interfaces[0]
bus.register_object("/org/freedesktop/Notifications", notices, notify, None, None)
Gio.bus_own_name_on_connection(bus, "org.freedesktop.Notifications", 0, None, None)
GLib.MainLoop().run()
