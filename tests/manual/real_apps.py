# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later

"""What the tests with real programs share. See session.sh."""

import os
import subprocess
import time

from gi.repository import Gio, GLib

BUS = Gio.bus_get_sync(Gio.BusType.SESSION)
PROBE = "org.inkdock.Probe"


def call(name, path, interface, method, arguments=None):
    return BUS.call_sync(name, path, interface, method, arguments, None, 0, 10000, None).unpack()


def probe(method, arguments=None):
    return call(PROBE, "/probe", PROBE, method, arguments)


def until(what, condition, seconds=40):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        try:
            found = condition()
        except GLib.Error:
            found = None
        if found:
            return found
        time.sleep(0.2)
    raise RuntimeError(f"timed out: {what}")


def titles():
    return probe("Stack")[0]


def open_page(name, text, command):
    """Opens a page in a browser and waits until its title says so."""
    page = f"{os.environ['TMPDIR']}/{name}.html"
    with open(page, "w") as f:
        f.write(text)
    environment = x11_environment() if name.endswith("-x11") else None
    program = subprocess.Popen([*command, f"file://{page}"], env=environment, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    until(f"{name} opens", lambda: any("waiting" in t for t in titles()))
    return program


def click(x=1440, y=900):
    for step in (("move", x, y), ("down", 0, 0), ("up", 0, 0)):
        probe("Mouse", GLib.Variant("(sdd)", step))


def browser_command(name):
    profile = f"{os.environ['TMPDIR']}/{name}"
    if name.startswith("chrome"):
        kind = "x11" if name.endswith("-x11") else "wayland"
        return ["google-chrome", "--no-first-run", "--no-default-browser-check", f"--ozone-platform={kind}", "--password-store=basic", f"--user-data-dir={profile}"]
    os.mkdir(profile)
    return ["firefox", "--no-remote", "--profile", profile]


def x11_environment():
    environment = {**os.environ, **{k: v for k, v in probe("Environment")[0].items() if v}}
    environment.pop("WAYLAND_DISPLAY")
    environment.update(GDK_BACKEND="x11")
    return environment


class Office:
    """LibreOffice with one new document, through XWayland as on the real computer."""

    def __init__(self, name, kind):
        import uno

        self.program = subprocess.Popen(
            ["soffice", "--norestore", "--nologo", "--nofirststartwizard", f"--accept=pipe,name={name};urp;"],
            env={**x11_environment(), "SAL_USE_VCLPLUGIN": "gtk3"}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        )
        local = uno.getComponentContext()
        resolver = local.ServiceManager.createInstanceWithContext("com.sun.star.bridge.UnoUrlResolver", local)

        def connect():
            try:
                return resolver.resolve(f"uno:pipe,name={name};urp;StarOffice.ComponentContext")
            except Exception:  # Not there yet.
                return None

        self.context = until(f"{name} starts", connect, 60)
        self.desktop = self.make("com.sun.star.frame.Desktop")
        self.document = self.desktop.loadComponentFromURL(f"private:factory/{kind}", "_blank", 0, ())
        time.sleep(3)
        self.frame = self.document.CurrentController.Frame
        self.frame.ContainerWindow.setFocus()

    def make(self, what):
        return self.context.ServiceManager.createInstanceWithContext(what, self.context)

    def close(self):
        self.document.close(True)
        try:
            self.desktop.terminate()
        except Exception:  # It answers by going away.
            pass
        self.program.wait(20)
