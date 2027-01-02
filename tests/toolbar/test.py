# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later

"""Drives the toolbar in the private session made by tests/toolbar.sh."""

import json
import math
import os
import re
import subprocess
import sys
import time

import cairo
import gi

gi.require_version("GdkPixbuf", "2.0")
gi.require_version("Gtk", "4.0")
from gi.repository import GdkPixbuf, Gio, GLib, Gtk  # noqa: E402

BUS = Gio.bus_get_sync(Gio.BusType.SESSION)
DISPLAY = "org.gnome.Mutter.DisplayConfig"
WINDOWS = "org.inkdock.Windows"
SERVICE = "org.inkdock.Service"
MAIN, LOWER, OTHER = "Meta-0", "Meta-1", "Meta-2"
WIDTH = 208
failures = 0


def check(what, wanted, got):
    global failures
    if wanted == got:
        print(f"ok    {what}", flush=True)
    else:
        print(f"FAIL  {what}: wanted {wanted}, got {got}", flush=True)
        failures += 1


def pump(seconds=0.0):
    end = time.monotonic() + seconds
    context = GLib.MainContext.default()
    while True:
        while context.iteration(False):
            pass
        if time.monotonic() >= end:
            return
        time.sleep(0.005)


def until(condition, seconds=5):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        pump(0.02)
        if condition():
            return True
    return False


def call(name, path, interface, method, signature=None, *values):
    """Keeps this program's own service answering while it waits."""
    answer = []
    arguments = GLib.Variant(signature, values) if signature else None

    def done(bus, result):
        try:
            answer.append(bus.call_finish(result).unpack())
        except GLib.Error as e:
            answer.append(e)

    BUS.call(name, path, interface, method, arguments, None, 0, 5000, None, done)
    while not answer:
        pump(0.002)
    if isinstance(answer[0], GLib.Error):
        raise answer[0]
    return answer[0]


def probe(method, signature=None, *values):
    """GNOME restarts later extensions when one is switched off, so this helper
    can be away for a moment. If GNOME crashed it stays away, and that fails."""
    name = "org.inkdock.Probe"
    for _ in range(20):
        try:
            return call(name, "/probe", name, method, signature, *values)
        except GLib.Error as e:
            if "ServiceUnknown" not in e.message and "UnknownMethod" not in e.message:
                raise
            pump(0.1)
    raise RuntimeError("GNOME Shell or the test helper is gone")


def bar():
    return json.loads(probe("Toolbar")[0])


def desk():
    return json.loads(probe("Desk")[0])


def part(name):
    return bar()["parts"].get(name, {})


def tap(name):
    x, y, w, h = part(name)["rect"]
    touch(x + w / 2, y + h / 2)


def touch(x, y, to=None):
    probe("Touch", "(sdd)", "down", x, y)
    pump(0.06)
    if to:
        for i in range(1, 11):
            probe(
                "Touch", "(sdd)", "move", x + (to[0] - x) * i / 10, y + (to[1] - y) * i / 10
            )
            pump(0.01)
    probe("Touch", "(sdd)", "up", 0, 0)
    pump(0.06)


def picture(name):
    folder = os.environ.get("INKDOCK_UI_SHOTS")
    if folder:
        pump(0.2)
        probe("Screenshot", "(s)", f"{folder}/{name}.png")


def area_picture(name, x, y, w, h):
    folder = os.environ.get("INKDOCK_UI_SHOTS")
    if folder:
        pump(0.2)
        file = f"{folder}/{name}.png"
        probe("Area", "(s(iiii))", file, (x, y, w, h))
        # GNOME writes the time into it, and this writes only the picture.
        cairo.ImageSurface.create_from_png(file).write_to_png(file)


def lower_picture(name):
    area_picture(name, *desk()["areas"][LOWER]["screen"])


def near_icon(name, height=440):
    """A picture of the top right corner of the main screen."""
    folder = os.environ.get("INKDOCK_UI_SHOTS")
    if folder:
        pump(0.2)
        x, y, w, _ = desk()["areas"][MAIN]["screen"]
        probe("Area", "(s(iiii))", f"{folder}/{name}.png", (x + w - 420, y, 420, height))


def arrange(places):
    """Connects exactly these screens: {connector: (x, y, scale)}."""
    serial, monitors, _, _ = call(DISPLAY, "/org/gnome/Mutter/DisplayConfig", DISPLAY, "GetCurrentState")
    modes = {m[0][0]: m[1][0][0] for m in monitors}
    areas = [(x, y, s, 0, c == MAIN, [(c, modes[c], {})]) for c, (x, y, s) in places.items()]
    call(
        DISPLAY,
        "/org/gnome/Mutter/DisplayConfig",
        DISPLAY,
        "ApplyMonitorsConfig",
        "(uua(iiduba(ssa{sv}))a{sv})",
        serial,
        1,
        areas,
        {},
    )
    pump(0.1)


# The usual desk, and what GNOME may make of it for a moment.
DESK = {OTHER: (0, 0, 1.0), MAIN: (300, 1440, 1.5), LOWER: (300, 2240, 1.5)}
MOVED = {MAIN: (0, 0, 1.5), OTHER: (1280, 0, 1.0), LOWER: (3840, 0, 1.5)}
ALONE = {MAIN: (0, 0, 1.5), LOWER: (0, 800, 1.5)}


def without_lower(places):
    return {c: p for c, p in places.items() if c != LOWER}


class FakeService:
    """The same interface as the real service. Remembers what it was asked."""

    XML = f"""<node><interface name="{SERVICE}">
      <method name="SetCamera"><arg type="b" direction="in"/></method>
      <method name="SetMicrophone"><arg type="b" direction="in"/></method>
      <method name="SetBrightness"><arg type="u" direction="in"/></method>
      <method name="SetScreenPower"><arg type="b" direction="in"/></method>
      <property name="Camera" type="s" access="read"/>
      <property name="CameraProblems" type="as" access="read"/>
      <property name="Microphone" type="s" access="read"/>
      <property name="ScreenBrightness" type="u" access="read"/>
      <property name="ScreenPower" type="s" access="read"/>
      <property name="ScreenReason" type="s" access="read"/>
      <property name="TurnedOff" type="as" access="read"/>
    </interface></node>"""

    def __init__(self):
        self.asked = []
        self.answer = None
        self.is_slow = False
        self.waiting = []
        self.now = {
            "Camera": GLib.Variant("s", "unavailable"),
            "CameraProblems": GLib.Variant("as", []),
            "Microphone": GLib.Variant("s", "on"),
            "ScreenBrightness": GLib.Variant("u", 40),
            "ScreenPower": GLib.Variant("s", "on"),
            "ScreenReason": GLib.Variant("s", ""),
            "TurnedOff": GLib.Variant("as", []),
        }
        interface = Gio.DBusNodeInfo.new_for_xml(self.XML).interfaces[0]
        BUS.register_object(
            "/org/inkdock/Service", interface, self.method, lambda *a: self.now[a[4]], None
        )

    def start(self):
        call("org.freedesktop.DBus", "/", "org.freedesktop.DBus", "RequestName", "(su)", SERVICE, 4)

    def stop(self):
        call("org.freedesktop.DBus", "/", "org.freedesktop.DBus", "ReleaseName", "(s)", SERVICE)

    def set(self, name, signature, value):
        value = GLib.Variant(signature, value)
        self.now[name] = value
        BUS.emit_signal(
            None,
            "/org/inkdock/Service",
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            GLib.Variant("(sa{sv}as)", (SERVICE, {name: value}, [])),
        )

    def method(self, _bus, _sender, _path, _interface, name, arguments, invocation):
        value = arguments.unpack()[0]
        self.asked.append((name, value))
        if self.is_slow:
            self.waiting.append((name, value, invocation))
        else:
            self.finish(name, value, invocation)

    def catch_up(self):
        """Does what it was asked while it was slow."""
        self.is_slow = False
        while self.waiting:
            self.finish(*self.waiting.pop(0))

    def finish(self, name, value, invocation):
        if self.answer:
            invocation.return_dbus_error("org.inkdock.Error.Failed", self.answer)
            return
        if name == "SetCamera":
            self.set("Camera", "s", "switching")
            self.set("Camera", "s", "on" if value else "off")
        elif name == "SetMicrophone":
            self.set("Microphone", "s", "on" if value else "off")
        elif name == "SetBrightness":
            self.set("ScreenBrightness", "u", value)
        else:
            self.set("ScreenPower", "s", "on" if value else "off")
        invocation.return_value(None)


def is_in_place(side="left"):
    """The toolbar fills its edge, and only that edge is reserved."""
    now = desk()["areas"]
    x, y, w, h = now[LOWER]["screen"]
    left = side == "left"
    toolbar = bar()
    wanted = [x if left else x + w - WIDTH, y, WIDTH, h]
    free = [x + WIDTH if left else x, y, w - WIDTH, h]
    others = all(
        a["free"][0] == a["screen"][0] and a["free"][2] == a["screen"][2]
        for c, a in now.items()
        if c != LOWER
    )
    return (
        toolbar["count"] == 1
        and toolbar["shown"]
        and toolbar["parts"]["toolbar"]["rect"] == wanted
        and now[LOWER]["free"] == free
        and others
    )


def is_gone():
    """No toolbar, and no screen has space reserved at its sides."""
    areas = desk()["areas"]
    return bar()["count"] == 0 and all(
        a["free"][0] == a["screen"][0] and a["free"][2] == a["screen"][2] for a in areas.values()
    )


def buttons(service):
    names = ["sign", "sketch", "number-pad", "camera", "mic", "brightness", "screen"]
    check("without the service the buttons are grey", False, any(part(n)["enabled"] for n in names[3:]))
    check("the others work without the service", True, all(part(n)["enabled"] for n in names[:3]))
    check("the full name for a screen reader", "PDF, sign it or write on it", part("sign")["text"])
    picture("toolbar-no-service")
    service.start()
    check("the buttons wake up with the service", True, until(lambda: part("mic")["enabled"]))
    check("camera is unavailable, not off", ("Camera, Not available", False), (part("camera")["text"], part("camera")["enabled"]))
    check("microphone shows its state", "Mic, On", part("mic")["text"])
    check("slider shows the brightness", 0.4, round(part("brightness")["value"], 2))
    x, y, w, h = part("toolbar")["rect"]
    inside = [part(n)["rect"] for n in names]
    check("everything fits", True, all(a >= x and b >= y and a + c <= x + w and b + d <= y + h for a, b, c, d in inside))
    check("nothing overlaps", True, all(a[1] + a[3] <= b[1] or a[1] == b[1] for a, b in zip(inside, inside[1:])))
    check("large enough for a finger", True, all(r[3] >= 48 and r[2] >= 84 for r in inside))
    sizes = {tuple(part(n)["rect"][2:]) for n in names if n != "brightness"}
    check("one size", 1, len(sizes))
    left = [n for n in names if part(n)["rect"][0] == part("sign")["rect"][0]]
    check("in the left column", ["sign", "number-pad", "camera", "screen"], left)
    check("only the brightness spans both", True, part("brightness")["rect"][2] > w / 2)
    check("9 mm of the slider are for the finger", True, part("brightness")["rect"][3] * 1.5 >= 83.6)
    check("no word beside it", [], [w["text"] for w in words() if "rightness" in w["text"] or "%" in w["text"]])
    check("but a name for a screen reader", "Brightness", part("brightness")["text"])
    check("Screen is on", "Screen, On", part("screen")["text"])
    check("Screen is apart from the others", True, part("screen")["rect"][1] - inside[-2][1] - inside[-2][3] > 30)
    picture("toolbar")

    camera(service)
    service.asked.clear()
    tap("mic")
    check("a tap mutes", [("SetMicrophone", False)], service.asked)
    check("and shows it", True, until(lambda: part("mic")["text"] == "Mic, Off"))
    check("with a notice on the main screen", True, until(lambda: "Microphone off" in desk()["notice"]))
    picture("toolbar-muted")
    service.set("Microphone", "s", "on")
    check("follows changes made elsewhere", True, until(lambda: part("mic")["text"] == "Mic, On"))
    service.answer = "Not every microphone could be turned off"
    tap("mic")
    seen = []
    until(lambda: seen.append(desk()["notice"]) or service.answer in seen[-1], 2)
    check("the second tap arrives too", 2, len(service.asked))
    check("a failure is told", service.answer, seen[-1].strip("|"))
    check("and never shown as off", "Mic, On", part("mic")["text"])
    service.answer = None
    service.set("Microphone", "s", "something new")
    check("an unknown state is not off", True, until(lambda: part("mic")["text"] == "Mic, Not available"))
    service.set("Microphone", "s", "on")

    service.asked.clear()
    x, y, w, h = part("brightness")["rect"]
    touch(x + w * 0.4, y + h / 2, (x + w * 0.9, y + h / 2))
    check("the slider sets the brightness", True, until(lambda: service.asked and service.asked[-1][1] > 80))
    check("the last value stays", True, until(lambda: round(part("brightness")["value"] * 100) == service.asked[-1][1]))
    service.set("ScreenBrightness", "u", 25)
    check("the slider follows the keys", True, until(lambda: round(part("brightness")["value"], 2) == 0.25))
    service.stop()
    check("grey again when the service stops", True, until(lambda: not part("mic")["enabled"]))
    service.start()
    until(lambda: part("mic")["enabled"])


THEMES = ["dark", "light", "raised-dark", "raised-light"]
STATES = ["sign", "sketch", "number-pad", "camera", "mic", "screen"]


def contrast(a, b):
    def light(text):
        parts = [int(text[i : i + 2], 16) / 255 for i in (1, 3, 5)]
        parts = [v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in parts]
        return 0.2126 * parts[0] + 0.7152 * parts[1] + 0.0722 * parts[2]

    a, b = sorted((light(a), light(b)))
    return (b + 0.05) / (a + 0.05)


def themes(service):
    """Every theme at once on both, readable, and nothing in another place."""
    settings = inkdock_settings()
    a11y = Gio.Settings.new("org.gnome.desktop.a11y.interface")
    service.set("Camera", "s", "on")
    service.set("Microphone", "s", "off")
    until(lambda: part("mic")["text"] == "Mic, Off")
    tap("number-pad")
    until(lambda: part("pad").get("shown"))
    probe("Mouse", "(sdd)", "move", 5, 5)

    def parts():
        return {n: p for n, p in bar()["parts"].items() if p["shown"] and "back" in p}

    def places():
        # With high contrast GNOME puts an icon of its own beside ours.
        return {n: p["rect"] for n, p in parts().items() if n != "icon"}

    def choose_theme(name):
        settings.set_string("theme", name)
        Gio.Settings.sync()
        pump(0.3)

    def unreadable():
        now = parts()
        names = [n for n in now if n in STATES or n.startswith(("key-", "pad-"))]
        assert len(names) == 6 + 15 + 3, names
        return [n for n in names if contrast(now[n]["color"], now[n]["back"]) < 4.5]

    def press_and_look(name, picture_name):
        x, y, w, h = part(name)["rect"]
        before = part(name)
        probe("Touch", "(sdd)", "down", x + w / 2, y + h / 2)
        pump(0.15)
        down = part(name)
        lower_picture(picture_name)
        # Let go beside it, so that nothing is started.
        probe("Touch", "(sdd)", "move", x + w / 2, y - 200)
        probe("Touch", "(sdd)", "up", 0, 0)
        pump(0.15)
        return before, down

    # Nobody chose a theme here.
    check("the usual theme is Glass dark", ("glass-dark", "#38383dff", False), (settings.get_string("theme"), part("sign")["back"], part("pad")["back"].endswith("ff")))
    usual = places()
    # As before there were themes.
    check("the usual size", (96, 80), (usual["sign"][3], usual["key-1"][3]))
    backs = set()
    for name in THEMES:
        choose_theme(name)
        now = parts()
        check(f"{name}: everything is where it was", usual, places())
        check(f"{name}: everything can be read", [], unreadable())
        check(f"{name}: the words stay", ("Camera, On", "Mic, Off"), (now["camera"]["text"], now["mic"]["text"]))
        check(f"{name}: on and off differ", True, now["camera"]["back"] != now["mic"]["back"])
        check(f"{name}: the number pad matches", now["sign"]["back"], now["key-1"]["back"])
        backs.add((now["sign"]["back"], now["pad"]["back"]))
        is_raised = name.startswith("raised")
        for n in ("sign", "mic", "key-1", "key-enter", "pad-close"):
            check(f"{name}: {n} is {'raised' if is_raised else 'flat'}", (is_raised, is_raised), (now[n]["isRaised"], now[n]["hasShadow"]))
        lower_picture(f"theme-{name}")
        for n in ("sign", "key-1") if is_raised else ():
            before, down = press_and_look(n, f"theme-{name}-{n}-down")
            check(f"{name}: {n} goes down", (False, True), (down["hasShadow"], down["edge"] != before["edge"]))
            check(f"{name}: and stays as large", before["rect"], down["rect"])
    check("four themes", 4, len(backs))
    a11y.set_boolean("high-contrast", True)
    Gio.Settings.sync()
    plain = set()
    for name in ["glass-dark"] + THEMES:
        choose_theme(name)
        now = parts()
        plain.add(tuple(sorted((n, p["back"], p["edge"]) for n, p in now.items())))
        check(f"high contrast over {name}: readable", [], unreadable())
    check("high contrast has one look", 1, len(plain))
    check("with clear borders", [], [n for n in STATES + ["key-1", "pad-close"] if contrast(now[n]["edge"], "#000000") < 4.5])
    check("and nothing moved", usual, places())
    lower_picture("theme-high-contrast")
    a11y.set_boolean("high-contrast", False)
    Gio.Settings.sync()
    pump(0.3)
    light = parts()["sign"]["back"]
    check("the chosen theme is back", True, parts()["sign"]["hasShadow"])
    # Built again from nothing, it still has its theme.
    settings.set_string("side", "right")
    Gio.Settings.sync()
    until(lambda: is_in_place("right"))
    tap("pad-close")
    tap("number-pad")
    until(lambda: part("pad").get("shown"))
    pump(0.2)
    check("a new toolbar and number pad too", (light, light), (parts()["sign"]["back"], parts()["key-1"]["back"]))
    settings.set_boolean("auto-hide", True)
    Gio.Settings.sync()
    check("the tab as well", True, until(lambda: part("tab").get("shown"), 8) and contrast(part("tab")["color"], part("tab")["back"]) >= 4.5)
    lower_picture("theme-tab")
    for key in ("theme", "side", "auto-hide"):
        settings.reset(key)
    # From when Custom could be clear all over, with a color of one's own.
    old = {"custom-start": "outline", "custom-transparency": "outline", "custom-button": "#112233"}
    for key, value in old.items():
        settings.set_string(key, value)
    Gio.Settings.sync()
    choose("Settings")
    until(lambda: "InkDock" in desk()["focus"], 10)
    pump(1)
    now = tuple(settings.get_string(key) for key in old)
    check("Settings turns the old Outline of Custom into what there is now", ("glass-dark", "very", "#112233"), now)
    # GNOME opens it in the middle of the first screen, 640 wide.
    probe("Move", "(sii)", desk()["focus"], 960, 432)
    pump(0.3)
    area_picture("theme-settings", 940, 412, 680, 616)
    # The fourth row, and the fourth theme in its list.
    touch(1300, 733)
    pump(0.5)
    area_picture("theme-settings-list", 940, 412, 680, 616)
    for key in ("Down", "Down", "Down", "Return"):
        probe("Key", "(s)", key)
        pump(0.2)
    check("a theme chosen in Settings shows at once", ("raised-dark", True), (settings.get_string("theme"), until(lambda: parts()["sign"]["hasShadow"], 2)))


def choose_values(settings, **values):
    """Sets several settings at once, and waits until they show."""
    for name, value in values.items():
        settings.set_string(name.replace("_", "-"), value)
    Gio.Settings.sync()
    pump(0.25)


def custom_values(settings, background, button, height="flat", roundness="round", transparency="solid"):
    choose_values(
        settings,
        theme="custom",
        custom_background=background,
        custom_button=button,
        custom_height=height,
        custom_roundness=roundness,
        custom_transparency=transparency,
    )


def open_pad():
    probe("Strict")
    tap("number-pad")
    until(lambda: part("pad").get("shown"))
    probe("Mouse", "(sdd)", "move", 5, 5)
    pump(0.2)


def rects():
    return {n: p["rect"] for n, p in bar()["parts"].items() if p["shown"] and n != "icon"}


def moved(usual):
    """What is not where it was."""
    now = rects()
    return {n: (usual.get(n), now.get(n)) for n in usual.keys() | now.keys() if usual.get(n) != now.get(n)}


def words():
    return json.loads(probe("Words")[0])


def seen_wrong():
    """Words that are cut off or go on in a second line, or leave their button."""
    parts = bar()["parts"]
    wrong = []
    for w in words():
        x, y, wide, high = w["rect"]
        a, b, c, d = parts[w["owner"]]["rect"]
        is_in = a <= x + 0.6 and b <= y + 0.6 and x + wide <= a + c + 0.6 and y + high <= b + d + 0.6
        # The words of the slider are above it.
        is_ok = w["owner"] in ("brightness", "toolbar") or is_in
        if w["isCut"] or not is_ok or (w["lines"] > 1 and w["owner"].startswith(("key", "pad"))):
            wrong.append((w["owner"], w["text"]))
    return wrong


def held(name):
    """A part while a finger is on it, which does nothing."""
    x, y, w, h = part(name)["rect"]
    probe("Touch", "(sdd)", "down", x + w / 2, y + h / 2)
    pump(0.15)
    now = part(name)
    probe("Touch", "(sdd)", "move", x + w / 2, y - 200)
    probe("Touch", "(sdd)", "up", 0, 0)
    pump(0.1)
    return now


STARTS = [
    ("dark", "#1c1c1f", "#38383d", "flat"),
    ("light", "#f2f2f5", "#d8d8df", "flat"),
    ("raised-dark", "#232327", "#414147", "low"),
    ("raised-light", "#e2e2e7", "#f3f3f6", "low"),
    ("glass-dark", "#1c1c1f", "#38383d", "flat", "round", "slight"),
]


def custom(service):
    """The theme Custom on the real toolbar, its limits, and its settings."""
    settings = inkdock_settings()
    a11y = Gio.Settings.new("org.gnome.desktop.a11y.interface")
    service.set("Camera", "s", "on")
    service.set("Microphone", "s", "off")
    open_pad()
    usual = rects()
    custom_values(settings, "#4a1f5c", "#f2b84b", "low")
    now = bar()["parts"]
    check("the chosen colors on both", ["#4a1f5cff", "#f2b84bff"] * 2, [now["pad"]["back"], now["key-1"]["back"], now["pad"]["back"], now["sign"]["back"]])
    check("black words on a bright button", "#000000ff", now["sign"]["color"])
    check("on and off as always", ("#1f6b3aff", "#a32020ff", "Camera, On", "Mic, Off"), (now["camera"]["back"], now["mic"]["back"], now["camera"]["text"], now["mic"]["text"]))
    # The same values look like the theme they come from.
    for theme, *values in STARTS:
        choose_values(settings, theme=theme)
        wanted = {n: (p["back"], p["isRaised"], p["hasShadow"]) for n, p in bar()["parts"].items() if n in ("sign", "mic", "pad", "key-1", "pad-close")}
        custom_values(settings, *values)
        check(f"like {theme}, if it started from that", wanted, {n: (p["back"], p["isRaised"], p["hasShadow"]) for n, p in bar()["parts"].items() if n in wanted})
    for height in ("flat", "low", "medium", "high"):
        for roundness in ("square", "very"):
            custom_values(settings, "#e2e2e7", "#f3f3f6", height, roundness)
            check(f"{height}, {roundness}: same places and nothing cut", ({}, []), (moved(usual), seen_wrong()))
    for name in ("sign", "camera", "key-5", "pad-close"):
        before = part(name)
        down = held(name)
        check(f"{name}: goes down, and stays as large", (before["rect"], False, True), (down["rect"], down["hasShadow"], down["back"] != before["back"]))
    # A button that is away while the theme changes.
    custom_values(settings, "#4a1f5c", "#f2b84b", "low")
    settings.set_strv("hidden-buttons", ["sign"])
    choose_values(settings, theme="dark")
    settings.reset("hidden-buttons")
    Gio.Settings.sync()
    until(lambda: part("sign")["shown"])
    pump(0.2)
    now = bar()["parts"]
    check("a button that was hidden comes back in the new theme", (now["sketch"]["back"], now["sketch"]["color"]), (now["sign"]["back"], now["sign"]["color"]))
    custom_values(settings, "#707070", "#707070")
    now = bar()["parts"]
    check("the same color twice: a border", (True, True), tuple(contrast(now[n]["edge"], now[n]["back"]) > 1.8 for n in ("sign", "key-1")))
    lower_picture("custom-bad-choice")
    # Whatever is written there.
    custom_values(settings, "#e2e2e7; width: 900px", "url(file:///x)", "high")
    now = bar()["parts"]
    check("damaged colors are the usual ones", ("#1c1c1fff", "#38383dff"), (now["pad"]["back"], now["sign"]["back"]))
    check("and nothing else got in", ({}, True), (moved(usual), now["sign"]["hasShadow"]))
    # Many changes, as from a hand that drags.
    custom_values(settings, "#000000", "#202020")
    probe("CountStyles")
    start = time.monotonic()
    for i in range(200):
        settings.set_string("custom-button", f"#{i:02x}40{255 - i:02x}")
        Gio.Settings.sync()
        pump(0.003)
    took = time.monotonic() - start
    pump(0.3)
    count = probe("CountStyles")[0]
    check(f"200 changes in {took:.1f} s are few new styles, {count}", True, 1 <= count <= took / 0.06 + 2)
    check("and the last one counts", "#c74038ff", part("sign")["back"])
    a11y.set_boolean("high-contrast", True)
    Gio.Settings.sync()
    pump(0.25)
    now = bar()["parts"]
    check("high contrast comes first", ("#000000ff", "#ffffffff", False), (now["sign"]["back"], now["sign"]["edge"], now["sign"]["hasShadow"]))
    a11y.set_boolean("high-contrast", False)
    Gio.Settings.sync()
    settings.set_string("theme", "outline")
    Gio.Settings.sync()
    pump(0.25)
    check("Outline too: same places", ({}, []), (moved(usual), seen_wrong()))
    buttons_of = []
    for theme in ("dark", "glass-dark"):
        choose_values(settings, theme=theme)
        buttons_of.append({n: (p["color"], p["back"]) for n, p in bar()["parts"].items() if "color" in p and n not in ("pad", "toolbar", "toolbar-look")})
        check(f"{theme}: same places", ({}, []), (moved(usual), seen_wrong()))
    check("Glass dark has the buttons of Dark", buttons_of[0], buttons_of[1])
    check("only its background is see-through", False, part("pad")["back"].endswith("ff"))
    lower_picture("theme-glass-dark")
    # What was once the third kind of transparency.
    custom_values(settings, "#1c1c1f", "#38383d", transparency="very")
    very = bar()["parts"]
    choose_values(settings, custom_transparency="outline")
    check("the old Outline only is Very see-through", very, bar()["parts"])
    check("with solid buttons", ("#38383dff", "#1f6b3aff", "#a32020ff"), tuple(very[n]["back"] for n in ("sign", "camera", "mic")))
    settings.reset("theme")
    Gio.Settings.sync()
    pump(0.25)
    check("and back to Glass dark", ("#38383dff", False, {}), (part("sign")["back"], part("pad")["back"].endswith("ff"), moved(usual)))
    custom_settings(settings)


def fields(service):
    """What stands among the buttons has their color, whatever the background is."""
    settings = inkdock_settings()
    service.set("Camera", "s", "on")
    service.set("ScreenBrightness", "u", 60)
    stay_on_main()
    settings.set_strv("chosen-buttons", ["markup"])
    Gio.Settings.sync()
    until(lambda: part("markup").get("shown"))
    tap("markup")
    until(panel)
    open_pad()
    wallpaper("half")
    usual = rects()
    x, y, _, h = desk()["areas"][LOWER]["screen"]
    names = {"#000000": "black", "#ffffff": "white", "#777777": "middle"}

    def of_fields():
        now = bar()
        return {n: (p["back"], p["color"]) for n, p in {**now["fields"], **{n: now["parts"][n] for n in ("pad-move", "markup-move")}}.items()}

    for kind, button in (("dark", "#38383d"), ("light", "#f3f3f6"), ("middle", "#777777")):
        for clear in ("solid", "very"):
            for background, name in names.items():
                custom_values(settings, background, button, "low", "round", clear)
                what = f"{kind} buttons on {name}, {clear}"
                sign = part("sign")
                check(what, {n: (sign["back"], sign["color"]) for n in ("brightness", "pad-move", "markup-move")}, of_fields())
                field = bar()["fields"]["brightness"]
                check(f"{what}: the same edge and height", [sign[k] for k in ("edge", "isRaised", "hasShadow")], [field[k] for k in ("edge", "isRaised", "hasShadow")])
                check(f"{what}: nothing moved", {}, moved(usual))
                if clear == "solid" and kind != "middle" and name != "middle":
                    area_picture(f"clear-brightness-{kind}-buttons-on-{name}", x, y, 560, h)
    # Not to be used, like a button that can't be.
    custom_values(settings, "#ffffff", "#38383d", "low")
    service.set("ScreenPower", "s", "off")
    until(lambda: not part("brightness")["enabled"])
    pump(0.2)
    field = bar()["fields"]["brightness"]
    check("without a use it is flat", (False, True), (field["hasShadow"], field["back"] != part("sign")["back"]))
    area_picture("clear-brightness-no-use", x, y, 560, h)
    for theme in ("glass-dark", "raised-light", "outline"):
        choose_values(settings, theme=theme)
        area_picture(f"ready-no-use-{theme}", x, y, 560, h)


def all_open(service):
    """The toolbar, the number pad and the panel of Markup with colors of one's own."""
    settings = inkdock_settings()
    service.set("Camera", "s", "on")
    service.set("ScreenBrightness", "u", 60)
    stay_on_main()
    folder = f"{os.environ['XDG_CONFIG_HOME']}/inkdock"
    os.makedirs(folder, exist_ok=True)
    with open(f"{folder}/sketch-colors.ini", "w", encoding="utf-8") as f:
        f.write("[colors]\nrecent=#8a3ffc;#0f8f8f;#e07a1f\n")
    settings.set_strv("chosen-buttons", ["markup"])
    Gio.Settings.sync()
    until(lambda: part("markup").get("shown"))
    tap("markup")
    until(lambda: "hint" in panel())
    open_pad()
    return settings


def between(now):
    """Places inside the toolbar, the number pad and the panel where nothing is."""
    parts = {n: p["rect"] for n, p in (*now["parts"].items(), *now["fields"].items()) if p.get("shown", True)}
    holders = [parts[n] for n in ("toolbar", "pad", "markup-panel")]
    things = [r for n, r in parts.items() if n not in ("toolbar", "pad", "markup-panel", "icon")]
    spots = []
    for x, y, w, h in holders:
        for a in range(x + 1, x + w - 1, 3):
            for b in range(y + 1, y + h - 1, 3):
                if not any(c - 3 <= a <= c + e + 2 and d - 3 <= b <= d + f + 2 for c, d, e, f in things):
                    spots.append((a, b))
    return spots


def complete(service):
    """Custom without any background: only the buttons float."""
    settings = inkdock_settings()
    a11y = Gio.Settings.new("org.gnome.desktop.a11y.interface")
    wallpaper("busy")
    settings.set_boolean("show-toolbar", False)
    Gio.Settings.sync()
    until(lambda: not bar()["shown"])
    pump(0.3)
    bare = Shot("bare")
    settings.set_boolean("show-toolbar", True)
    Gio.Settings.sync()
    until(is_in_place)
    all_open(service)
    usual = rects()

    def pixel(shot, x, y):
        at = int((y - shot.area[1]) * shot.scale) * shot.row + int((x - shot.area[0]) * shot.scale) * shot.step
        return shot.data[at : at + 3]

    def changed():
        spots = between(bar())
        shot = Shot()
        assert len(spots) > 1500, len(spots)
        return sum(max(abs(a - b) for a, b in zip(pixel(bare, *s), pixel(shot, *s))) > 3 for s in spots)

    custom_values(settings, "#1c1c1f", "#38383d", transparency="very")
    check("the test sees a background that is there", True, changed() > 1000)
    for background, button in (("#1c1c1f", "#38383d"), ("#ffffff", "#f3f3f6"), ("#c9b8dc", "#8ab4f0")):
        custom_values(settings, background, button, transparency="complete")
        what = f"{button} without a background"
        check(f"{what}: no tint, frame or line is left", 0, changed())
        check(f"{what}: nothing moved", {}, moved(usual))
        now = bar()
        sign = now["parts"]["sign"]
        wanted = (f"{button}ff", sign["color"])
        solid = {**now["fields"], **{n: now["parts"][n] for n in ("pad-move", "markup-move", "markup-hint")}}
        check(f"{what}: every field is solid", {n: wanted for n in solid}, {n: (p["back"], p["color"]) for n, p in solid.items()})
        custom_values(settings, background, button, "medium", transparency="complete")
        parts = bar()["parts"]
        check(f"{what}: the shadow is that of the buttons only", (True, True, False, False), tuple(parts[n]["hasShadow"] for n in ("sign", "key-1", "pad", "markup-panel")))
    check("words are inside their buttons", [], seen_wrong())

    # The frame of the keyboard, on a wallpaper of any color.
    custom_values(settings, "#1c1c1f", "#38383d", transparency="complete")
    probe("FocusOn", "(s)", "sketch")
    for kind in ("bright", "dark", "busy"):
        wallpaper(kind)
        shot = Shot(f"clear-focus-on-{kind}")
        x, y, w, h = part("sketch")["rect"]
        inner, outer = ({pixel(shot, x + w / 2 + i, y + line).hex() for i in range(-20, 20)} for line in (1, -1))
        check(f"on {kind}: each frame of the focus has one color", (1, 1), (len(inner), len(outer)))
        check(f"on {kind}: one is light, one is dark", True, contrast(f"#{inner.pop()}", f"#{outer.pop()}") >= 7)
    probe("FocusOn", "(s)", "")

    a11y.set_boolean("high-contrast", True)
    Gio.Settings.sync()
    pump(0.3)
    now = bar()["parts"]
    check("high contrast comes first", ["#000000ff"] * 3, [now[n]["back"] for n in ("pad", "markup-panel", "sign")])
    a11y.set_boolean("high-contrast", False)
    Gio.Settings.sync()
    pump(0.3)
    service.stop()
    until(lambda: "note" in bar()["fields"])
    pump(0.3)
    note = bar()["fields"]["note"]
    check("Service not running has a field", ("#38383dff", "#ffffffff"), (note["back"], note["color"]))
    x, y, _, h = desk()["areas"][LOWER]["screen"]
    area_picture("clear-not-running", x, y, 560, h)


def under_all(connector=LOWER):
    """A window that fills the lower or another screen and counts its clicks."""
    clicks = []
    view = Gtk.TextView(editable=False)
    view.get_buffer().set_text("Every line of this page is made up. 0123456789 Words behind the keys. " * 400)
    view.set_wrap_mode(Gtk.WrapMode.WORD)
    window = Gtk.Window(title="under", child=Gtk.ScrolledWindow(child=view), default_width=900, default_height=400)
    click = Gtk.GestureClick(propagation_phase=Gtk.PropagationPhase.CAPTURE)
    click.connect("pressed", lambda _, n, x, y: clicks.append((round(x), round(y))))
    window.add_controller(click)
    window.present()
    until(lambda: "under" in probe("Stack")[0])
    # Not through InkDock: the tab steps aside for windows of its own.
    probe("Fill", "(ss)", "under", connector)
    pump(0.8)
    return window, clicks


def complete_over(service):
    """The same over windows: taps between the buttons do not reach them."""
    settings = all_open(service)
    custom_values(settings, "#ffffff", "#38383d", transparency="complete")
    start_hiding(settings, "left")
    until(is_away)
    window, clicks = under_all()
    x, y, w, h = desk()["areas"][LOWER]["screen"]
    check("the tab is there", True, until(lambda: part("tab").get("shown")))
    tab = part("tab")
    check("the tab is solid", ("#38383dff", "#ffffffff"), (tab["back"], tab["color"]))
    area_picture("clear-tab-over-page", x, y, 560, h)
    a, b, c, d = panel()["panel"]["rect"]
    e = part("pad")["rect"][0]
    touch((a + c + e) / 2, y + h / 2)
    check("a tap beside them reaches the window", 1, until(lambda: clicks) and len(clicks))
    clicks.clear()

    def gap(one, other):
        """Between two that are beside each other."""
        (a, b, c, d), (e, _, _, _) = part(one)["rect"], part(other)["rect"]
        assert 3 <= e - a - c <= 12, (one, other, e - a - c)
        return (a + c + e) / 2, b + d / 2

    keys = [gap("key-1", "key-2"), gap("key-5", "key-6"), gap("pad-move", "pad-change")]
    for spot in (*keys, gap("markup-thin", "markup-medium"), gap("markup-undo", "markup-redo")):
        touch(*spot)
    x0, y0, w0, h0 = part("pad")["rect"]
    touch(x0 + 4, y0 + h0 / 2)
    pump(0.3)
    check("one between the keys or at the rim does not", [], clicks)
    tap("tab")
    check("the toolbar comes", True, is_slid_in("left"))
    touch(*gap("sign", "sketch"))
    low = part("brightness")["rect"]
    touch(low[0] + low[2] / 2, low[1] + low[3] + 30)
    pump(0.3)
    check("nor one between the buttons of the toolbar", [], clicks)
    check("which stays", True, bar()["shown"])
    window.destroy()


def complete_pictures(service):
    """Pictures for a review. Not a test."""
    settings = all_open(service)
    looks = {"dark": ("#1c1c1f", "#38383d"), "light": ("#f2f2f5", "#f3f3f6")}
    for kind, name in (("bright", "light-wallpaper"), ("dark", "dark-wallpaper"), ("page", "page")):
        if kind == "page":
            start_hiding(settings, "left")
            until(is_away)
            under_all()
        else:
            wallpaper(kind)
        for look, colors in looks.items():
            custom_values(settings, *colors, "low", "round", "complete")
            if kind == "page":
                tap("tab")
                is_slid_in("left")
                pump(0.3)
            lower_picture(f"clear-{look}-buttons-on-{name}")
            if kind == "page":
                until(lambda: not bar()["shown"], 8)


def custom_settings(settings):
    """The controls in Settings."""
    for key in settings.props.settings_schema.list_keys():
        if key.startswith("custom-"):
            settings.reset(key)
    settings.set_string("theme", "raised-light")
    Gio.Settings.sync()
    choose("Settings")
    until(lambda: "InkDock" in desk()["focus"], 10)
    pump(1)
    probe("Move", "(sii)", desk()["focus"], 960, 300)
    pump(0.3)
    x, y, w, h = 940, 280, 680, 640
    # The list of the fourth row, and its last entry.
    touch(1300, 601)
    pump(0.5)
    for key in ("End", "Return"):
        probe("Key", "(s)", key)
        pump(0.2)
    check("Custom is the last theme", True, until(lambda: settings.get_string("theme") == "custom"))
    now = [settings.get_string(f"custom-{k}") for k in ("start", "background", "button", "height", "roundness", "transparency")]
    check("and starts from the theme that was in use", ["raised-light", "#e2e2e7", "#f3f3f6", "low", "round", "solid"], now)
    pump(1.5)
    area_picture("custom-settings", x, y, w, h)
    probe("Mouse", "(sdd)", "move", 1280, 700)
    probe("Scroll", "(d)", 6.0)
    pump(0.6)
    area_picture("custom-settings-2", x, y, w, h)


WALLPAPERS = ("bright", "dark", "busy", "half")
# What the desktop has if nobody chose a wallpaper: for its bright and dark style.
USUAL_WALLPAPERS = {"usual-bright": "picture-uri", "usual-dark": "picture-uri-dark"}


def wallpaper(kind):
    """Made up here, and as large as the lower screen. Or a usual one."""
    if kind in USUAL_WALLPAPERS:
        background = Gio.Settings.new("org.gnome.desktop.background")
        uri = background.get_default_value(USUAL_WALLPAPERS[kind]).get_string()
        file = Gio.File.new_for_uri(uri).get_path()
        print(f"{kind}: {file}")
        check(f"there is a {kind} wallpaper", True, os.path.exists(file))
        background.reset("picture-options")
        for key in ("picture-uri", "picture-uri-dark"):
            background.set_string(key, uri)
        Gio.Settings.sync()
        # These are large.
        pump(3)
        return
    file = f"{os.environ['TMPDIR']}/{kind}.png"
    if not os.path.exists(file):
        w, h = 1920, 576
        surface = cairo.ImageSurface(cairo.FORMAT_RGB24, w, h)
        page = cairo.Context(surface)
        page.set_source_rgb(*{"bright": (0.98, 0.98, 0.95), "dark": (0.03, 0.04, 0.07), "busy": (1, 1, 1), "half": (1, 1, 1)}[kind])
        page.paint()
        if kind == "half":
            # The border goes through words and buttons, and up and down as well.
            page.set_source_rgb(0, 0, 0)
            for x, y, a, b in ((72, 0, 70, h), (212, 0, 1500, h / 2), (1600, 288, 60, h)):
                page.rectangle(x, y, a, b)
            page.fill()
        if kind == "busy":
            for i in range(9000):
                part_of = [((i * k) % 997) / 997 for k in (353, 571, 769, 211, 433)]
                page.set_source_rgb(*(round(p) if i % 3 else p for p in part_of[:3]))
                page.rectangle(part_of[3] * w, part_of[4] * h, 4 + i % 13, 4 + i % 7)
                page.fill()
        surface.write_to_png(file)
    background = Gio.Settings.new("org.gnome.desktop.background")
    background.set_string("picture-options", "stretched")
    for key in ("picture-uri", "picture-uri-dark"):
        background.set_string(key, f"file://{file}")
    Gio.Settings.sync()
    pump(0.7)


class Shot:
    """The lower screen as it is now."""

    def __init__(self, name="shot"):
        self.area = desk()["areas"][LOWER]["screen"]
        folder = os.environ.get("INKDOCK_UI_SHOTS")
        file = f"{folder if folder and name != 'shot' else os.environ['TMPDIR']}/{name}.png"
        probe("Area", "(s(iiii))", file, self.area)
        pixels = GdkPixbuf.Pixbuf.new_from_file(file)
        self.width, self.height = pixels.get_width(), pixels.get_height()
        self.data, self.step, self.row = pixels.get_pixels(), pixels.get_n_channels(), pixels.get_rowstride()
        self.scale = self.width / self.area[2]

    def box(self, rect):
        x, y, w, h = rect
        s = self.scale
        left, top = int((x - self.area[0]) * s), int((y - self.area[1]) * s)
        return range(max(top, 0), min(top + int(h * s), self.height)), range(max(left, 0), min(left + int(w * s), self.width))

    def light(self, x, y):
        at = y * self.row + x * self.step
        r, g, b = (LIGHT[v] for v in self.data[at : at + 3])
        return 0.2126 * r + 0.7152 * g + 0.0722 * b


LIGHT = [v / 255 / 12.92 if v / 255 <= 0.04045 else ((v / 255 + 0.055) / 1.055) ** 2.4 for v in range(256)]


def outlines(shot, all_words):
    """For each word or sign, its own pixels and those just around it. `shot` has
    white words on black, in the same places."""
    found = []
    for w in all_words:
        rows, columns = shot.box(w["rect"])
        # The button of the open number pad is the other way round.
        is_open = w["owner"] == "number-pad"
        light = {(x, y): 1 - shot.light(x, y) if is_open else shot.light(x, y) for y in rows for x in columns}
        inside = {p for p, v in light.items() if v > 0.8}
        # Behind some there is green or red, which is not much lighter.
        ink = {p for p, v in light.items() if v > (0.2 if w["owner"] in STATES else 0.02)}
        near = {(x + dx, y + dy) for x, y in inside for dx in range(-3, 4) for dy in range(-3, 4) if dx * dx + dy * dy <= 10}
        around = {(x, y) for x, y in near - ink if 0 <= x < shot.width and 0 <= y < shot.height}
        assert len(inside) > 5 and len(around) > 20, w
        found.append((w["owner"], w["text"], inside, around))
    return found


def stands_out(shot, outline):
    """The contrast to the average around it, and to the worst tenth."""
    _, _, inside, around = outline
    letters = sorted(shot.light(*p) for p in inside)[len(inside) // 2]
    ratios = sorted((max(letters, v) + 0.05) / (min(letters, v) + 0.05) for v in (shot.light(*p) for p in around))
    return sum(ratios) / len(ratios), ratios[len(ratios) // 10]


def page_of_text():
    """A window full of words below the number pad, as wide as the screen."""
    view = Gtk.TextView(monospace=False)
    view.get_buffer().set_text("Every line of this page is made up. 0123456789 Words behind the keys. " * 400)
    view.set_wrap_mode(Gtk.WrapMode.WORD)
    # Without the scrolled one the window would be as high as all of the text.
    window = Gtk.Window(title="page", child=Gtk.ScrolledWindow(child=view), default_width=1500, default_height=500)
    window.present()
    until(lambda: "page" in probe("Stack")[0])
    call(WINDOWS, "/org/inkdock/Windows", WINDOWS, "PlaceNormal", "(ss(iiii))", "page", LOWER, (150, 0, 1770, 576))
    sx, sy, _, _ = desk()["areas"][LOWER]["screen"]

    def places():
        return *call(WINDOWS, "/org/inkdock/Windows", WINDOWS, "Where", "(s)", "page"), part("pad")["rect"]

    def is_below():
        screen, (x, y, w, h), (a, b, c, d) = places()
        return screen == LOWER and x <= a - sx and y <= b - sy and x + w >= a - sx + c and y + h >= b - sy + d

    # The new size comes from the window itself, and that can take a moment.
    check(f"the page is below the whole number pad, {places()}", True, until(is_below))
    pump(0.5)
    return window


def has_edge(shot, rect):
    """Whether a button differs all around from what is beside it: by its border
    or by what is inside that."""
    x, y, w, h = rect
    s = shot.scale
    spots = []
    for i in range(20, 81, 4):
        a, b = x + w * i / 100, y + h * i / 100
        spots += [((a, y), (0, 1)), ((a, y + h), (0, -1)), ((x, b), (1, 0)), ((x + w, b), (-1, 0))]
    seen = 0
    for (a, b), (dx, dy) in spots:
        lights = [shot.light(int((a - shot.area[0] + dx * d) * s), int((b - shot.area[1] + dy * d) * s)) + 0.05 for d in (-2, 1, 4)]
        beside, border, fill = lights
        seen += max(max(v, beside) / min(v, beside) for v in (border, fill)) >= 1.2
    return seen >= 0.9 * len(spots)


COLORS = {
    "dark": ("#1c1c1f", "#38383d"),
    "light": ("#f2f2f5", "#d8d8df"),
    "lilac": ("#c9b8dc", "#8ab4f0"),
    "blue": ("#12344d", "#f4a259"),
    "usual": ("#1c1c1f", "#38383d"),
}


def see_through(service, base):
    """Words, signs and buttons on wallpapers of every kind, in several colors."""
    settings = inkdock_settings()
    service.set("Camera", "s", "on")
    service.set("Microphone", "s", "off")
    open_pad()
    custom_values(settings, "#000000", "#000000")
    # All white on black, so that every pixel of a word is known.
    found = outlines(Shot(), words())
    colors = COLORS[base]
    looks = {"slight": "Slightly", "very": "Very", "complete": "Completely"}
    if base == "dark":
        looks |= {"glass-dark": "Glass dark", "outline": "Outline"}
    if base == "usual":
        looks = {"glass-dark": "Glass dark"}
    window = None
    for kind in USUAL_WALLPAPERS if base == "usual" else (*WALLPAPERS, "page"):
        if kind == "page":
            window = page_of_text()
        else:
            wallpaper(kind)
        for look, name in looks.items():
            if look in ("glass-dark", "outline"):
                choose_values(settings, theme=look)
            else:
                custom_values(settings, *colors, "flat" if base == "dark" else "low", "round", look)
            shot = Shot(f"solid-{base}-{look}-on-{kind}")
            hidden = [n for n, r in rects().items() if (n in STATES or n.startswith(("key", "pad-"))) and (kind != "page" or n not in STATES) and not has_edge(shot, r)]
            check(f"{name}, {base}, on {kind}: every button can be seen", [], hidden)
            seen = {o[:2]: stands_out(shot, o) for o in found if kind != "page" or o[0].startswith(("key", "pad"))}
            # A sign has no words. As usual it needs less than they do.
            for what, group, least in (("words", True, 4.5), ("signs", False, 3)):
                part_of = {k: v for k, v in seen.items() if bool(k[1]) == group}
                numbers = f"{min(a for a, _ in part_of.values()):.1f} on average and {min(b for _, b in part_of.values()):.1f} at worst"
                check(f"{name}, {base}, on {kind}: {what} stand out, {numbers}", [], [k for k, (a, b) in part_of.items() if a < least or b < least * 0.66])
    if not window:
        return
    window.destroy()
    choose_values(settings, theme="outline", custom_height="high")
    parts = bar()["parts"]
    check("no shadow and no raised edge", (False, False), (parts["sign"]["hasShadow"], parts["sign"]["isRaised"]))
    before, down = part("key-5"), held("key-5")
    check("a pressed key is filled", (True, True), (before["back"].endswith("00"), down["back"].endswith("ff") and contrast(down["color"], down["back"]) >= 4.5))
    # The only words that would stand on the background itself.
    tap("pad-close")
    wallpaper("busy")
    custom_values(settings, *colors, "flat", "round", "very")
    service.stop()
    check("Service not running shows", True, until(lambda: any(w["text"] == "Service not running" for w in words())))
    pump(0.3)
    x, y, _, h = desk()["areas"][LOWER]["screen"]
    area_picture(f"solid-{base}-very-note", x, y, 560, h)


def states(service):
    """What is open, on or off, on buttons of any color."""
    settings = inkdock_settings()
    service.set("Camera", "s", "on")
    service.set("Microphone", "s", "off")
    until(lambda: part("mic")["text"] == "Mic, Off")
    wallpaper("half")
    x, y, _, h = desk()["areas"][LOWER]["screen"]
    colors = {"blue": "#1a4fa3", "green": "#1f6b3a", "red": "#a32020", "white": "#ffffff", "black": "#000000", "light-blue": "#8ab4f0"}
    for name, button in colors.items():
        for clear in ("solid", "very"):
            custom_values(settings, "#c9b8dc" if name == "light-blue" else "#808088", button, "low", "round", clear)
            what = f"{name}, {clear}"
            closed = bar()["parts"]
            area_picture(f"state-{name}-{clear}-closed", x, y, 560, h)
            down = held("sketch")
            tap("number-pad")
            until(lambda: "pad" in bar()["parts"])
            pump(0.2)
            now = bar()["parts"]
            area_picture(f"state-{name}-{clear}-open", x, y, 560, h)
            back, usual = now["number-pad"]["back"], now["sketch"]["back"]
            check(f"{what}: open is another brightness", True, contrast(back, usual) >= 3)
            check(f"{what}: only then", (usual, usual), (closed["number-pad"]["back"], now["sign"]["back"]))
            open_down = held("number-pad")
            differs = [contrast(a, b) >= 1.3 for a in (down["back"], open_down["back"]) for b in (back, usual)]
            check(f"{what}: pressed is something else", [True] * 4, differs)
            check(f"{what}: on and off", True, all(now[n]["back"] != usual or now[n]["edge"] != now["sketch"]["edge"] for n in ("camera", "mic")))
            tap("number-pad")
            until(lambda: "pad" not in bar()["parts"])
    settings.set_string("theme", "dark")
    Gio.Settings.sync()
    pump(0.3)
    tap("number-pad")
    check("the usual themes keep their blue", True, until(lambda: part("number-pad")["back"] == "#1a4fa3ff"))


def numbers():
    """The size of the text on the keys, which never changes a key."""
    settings = inkdock_settings()
    open_pad()
    usual = rects()

    def sizes():
        return {w["text"] or w["owner"]: w["icon"] or w["font"] for w in words() if w["owner"].startswith("key")}

    seen = {}
    looks = [(t, "round") for t in ("dark", "raised-light", "outline")] + [("custom", "very"), ("custom", "square")]
    settings.set_string("custom-height", "high")
    for size in ("normal", "large", "very-large"):
        choose_values(settings, number_size=size)
        for theme, roundness in looks:
            choose_values(settings, theme=theme, custom_roundness=roundness)
            seen.setdefault(size, sizes())
            what = f"{size}, {theme} {roundness}"
            check(f"{what}: same keys, nothing cut, same text", ({}, [], seen[size]), (moved(usual), seen_wrong(), sizes()))
            if theme == "custom":
                downs = {n: held(n)["rect"] for n in ("key-8", "key-enter", "key-backspace")}
                check(f"{what}: as large while it is down", {n: usual[n] for n in downs}, downs)
            if roundness == "round" and theme != "dark":
                area_picture(f"custom-numbers-{size}-{theme}", *pad_and_more())
    a, b, c = (seen[s] for s in ("normal", "large", "very-large"))
    print({k: (a[k], b[k], c[k]) for k in a})
    check("digits, point and minus grow twice", [], [k for k in "0123456789.-" if not a[k] * 1.3 < b[k] < c[k] / 1.3])
    check("the words and backspace grow a little", [], [k for k in ("Tab", "Enter", "key-backspace") if not a[k] < b[k] <= c[k]])
    settings.set_boolean("pad-high-first", True)
    Gio.Settings.sync()
    pump(0.3)
    check("the other order has the same sizes", (c, []), (sizes(), seen_wrong()))
    choose_values(settings, number_size="normal")
    check("and back", a, sizes())
    settings.set_string("number-size", "very-large")
    tap("pad-close")
    open_pad()
    check("also after opening it again", c, sizes())
    interface = Gio.Settings.new("org.gnome.desktop.interface")
    interface.set_double("text-scaling-factor", 1.25)
    Gio.Settings.sync()
    pump(0.5)
    check("with larger text in all of GNOME: same keys, nothing cut", (usual["key-1"][2:], []), (rects()["key-1"][2:], [w for w in seen_wrong() if w[0].startswith("key")]))
    interface.reset("text-scaling-factor")


def pad_and_more():
    x, y, w, h = part("pad")["rect"]
    return x - 16, y - 16, w + 32, h + 32


def pad_size():
    """The number pad 20 percent larger, or as much as there is room for."""
    settings = inkdock_settings()
    x, y, w, h = desk()["areas"][LOWER]["screen"]

    def is_free(dock):
        a, b, c, d = part("pad")["rect"]
        return x + WIDTH <= a and y <= b and a + c <= x + w and b + d <= y + h - dock

    def times():
        now = rects()
        return {n: tuple(round(now[n][i] / usual[n][i], 2) for i in (2, 3)) for n in now if n == "pad" or n.startswith(("key", "pad"))}

    def wrong_size():
        return {n: t for n, t in times().items() if not all(1.17 <= v <= 1.23 for v in t)}

    def large(size="large"):
        choose_values(settings, pad_size=size)

    # As on the laptop: 760 of its pixels are free above the dock.
    probe("Dock", "(i)", 69)
    open_pad()
    usual = rects()
    fonts = {w["text"]: w["font"] for w in words()}
    area_picture("custom-pad-normal", x + w - 700, y, 700, h)
    for order in (False, True):
        settings.set_boolean("pad-high-first", order)
        for theme in THEMES + ["glass-dark", "outline", "custom"]:
            settings.set_string("theme", theme)
            for size in ("normal", "very-large"):
                choose_values(settings, pad_size="large", number_size=size)
                # Seen between two pictures, some keys can have the new size and others not yet.
                until(lambda: not wrong_size())
                off = wrong_size()
                if off or not is_free(69) or seen_wrong():
                    check(f"{theme}, {size}, {order}: 20 percent larger, free, nothing cut", ({}, True, []), (off, is_free(69), seen_wrong()))
        check("20 percent larger in every theme", (True, (1.2, 1.2)), (is_free(69), times()["pad"]))
    choose_values(settings, theme="dark", number_size="normal")
    settings.reset("pad-high-first")
    Gio.Settings.sync()
    pump(0.2)
    area_picture("custom-pad-large", x + w - 700, y, 700, h)
    check("and the text", [], [t["text"] for t in words() if t["owner"].startswith(("key", "pad")) and t["text"] and not 1.17 < t["font"] / fonts[t["text"]] < 1.23])
    check("a key that is down is as large", part("key-5")["rect"], held("key-5")["rect"])
    colors = [(n, p["color"], p["back"]) for n, p in bar()["parts"].items() if n.startswith(("key", "pad"))]
    large("normal")
    check("Normal is as it was", {}, moved(usual))
    check("with the same colors", colors, [(n, p["color"], p["back"]) for n, p in bar()["parts"].items() if n.startswith(("key", "pad"))])

    # In the bottom right corner it can only grow to the left and up.
    a, b, c, d = part("pad-move")["rect"]
    touch(a + c / 2, b + d / 2, (a - 300, b + 60))
    pump(0.2)
    put = part("pad")["rect"]
    large()
    now = part("pad")["rect"]
    check("stays at the left edge where it was", put[0], now[0])
    check("and goes up only as far as it must", y + h - 69, now[1] + now[3])
    tap("pad-close")
    open_pad()
    check("the same place after opening it again", now, part("pad")["rect"])
    large("normal")
    check("and the old place when it is small again", put, part("pad")["rect"])
    large()
    for dock in (90, 110, 69):
        # While it is open.
        probe("Dock", "(i)", dock)
        pump(0.4)
        grown = times()["pad"][1]
        room = h - dock
        check(f"above a dock of {dock}: as large as fits, {grown}", (True, True), (is_free(dock), 1 <= grown and (grown > 1.19 or part("pad")["rect"][3] > room - 14)))
    check("and as before after that", now, part("pad")["rect"])
    # The numbers must not depend on how many sizes were tried.
    choose_values(settings, number_size="very-large")
    for dock in range(84, 114, 4):
        probe("Dock", "(i)", dock)
        pump(0.35)
        grown = times()["key-5"][1]
        sizes = {w["font"] / grown for w in words() if w["text"].isdigit()}
        check(f"above a dock of {dock}: numbers as large as they can be", (True, True), (min(sizes) > 54, is_free(dock)))
    a, b, c, d = part("key-backspace")["rect"]
    probe("Touch", "(sdd)", "down", a + c / 2, b + d / 2)
    pump(0.2)
    down = part("key-backspace")["back"]
    probe("Dock", "(i)", dock)
    pump(0.4)
    check("a held key stays down when something moves elsewhere", (down, True), (part("key-backspace")["back"], down != part("key-5")["back"]))
    probe("Touch", "(sdd)", "move", a + c / 2, b - 200)
    probe("Touch", "(sdd)", "up", 0, 0)
    probe("Dock", "(i)", 69)
    choose_values(settings, number_size="normal")
    tap("pad-change")
    pump(0.2)
    main = desk()["areas"][MAIN]["screen"]
    r = part("pad")["rect"]
    check("large on the main screen, above the dock", (True, True), (1.19 < times()["pad"][0] < 1.21, main[1] <= r[1] and r[1] + r[3] <= main[1] + main[3] - 69))
    tap("pad-change")
    probe("Enable", "(b)", False)
    pump(0.3)
    probe("Enable", "(b)", True)
    until(is_in_place)
    open_pad()
    check("remembered after a restart", now, part("pad")["rect"])


def looks(service):
    """Pictures of what Custom can do. Not a test, but nothing may be cut off."""
    settings = inkdock_settings()
    service.set("Camera", "s", "on")
    service.set("Microphone", "s", "off")
    open_pad()
    wallpaper("dark")
    dark, bright = ("#26262b", "#4a4a52"), ("#dcdce2", "#f3f3f6")
    for name, colors in (("dark", dark), ("light", bright)):
        for height in ("flat", "low", "medium", "high"):
            custom_values(settings, *colors, height)
            lower_picture(f"custom-height-{height}-{name}")
    for roundness in ("square", "slight", "round", "very"):
        custom_values(settings, *dark, "medium", roundness)
        lower_picture(f"custom-roundness-{roundness}")
    custom_values(settings, "#12344d", "#f4a259", "medium", "very")
    lower_picture("custom-colorful-1")
    custom_values(settings, "#efe3f7", "#7a3e9d", "high", "slight")
    lower_picture("custom-colorful-2")
    x, y, w, h = part("sign")["rect"]
    probe("Touch", "(sdd)", "down", x + w / 2, y + h / 2)
    pump(0.2)
    lower_picture("custom-pressed-high")
    probe("Touch", "(sdd)", "move", x + w / 2, y - 200)
    probe("Touch", "(sdd)", "up", 0, 0)
    for kind in ("bright", "dark", "busy"):
        wallpaper(kind)
        custom_values(settings, "#1c1c1f", "#38383d")
        lower_picture(f"custom-solid-dark-on-{kind}")
    wallpaper("dark")
    settings.set_string("theme", "outline")
    Gio.Settings.sync()
    pump(0.3)
    x, y, w, h = part("key-5")["rect"]
    probe("Touch", "(sdd)", "down", x + w / 2, y + h / 2)
    pump(0.2)
    lower_picture("custom-pressed-outline")
    probe("Touch", "(sdd)", "move", x + w / 2, y - 200)
    probe("Touch", "(sdd)", "up", 0, 0)
    check("nothing is cut off", [], seen_wrong())


def camera(service):
    def shows(text):
        return until(lambda: part("camera")["text"] == f"Camera, {text}")

    service.set("Camera", "s", "on")
    check("camera shows on", True, shows("On") and part("camera")["enabled"])
    service.asked.clear()
    tap("camera")
    check("a tap turns the cameras off", [("SetCamera", False)], service.asked)
    check("and shows it", True, shows("Off"))
    check("camera notice", True, until(lambda: "Camera off" in desk()["notice"]))
    picture("camera-off")
    tap("camera")
    check("the next tap turns them on", ("SetCamera", True), service.asked[-1])
    check("and shows that", True, shows("On"))
    advice = "Camera on. If your call app doesn't see it, reload the app."
    check("with advice for call apps", True, until(lambda: advice in desk()["notice"]))
    picture("camera-on")
    pump(2.5)
    check("long enough to read", True, advice in desk()["notice"])
    service.set("Microphone", "s", "off")
    check("another notice takes over", True, until(lambda: "Microphone off" in desk()["notice"]))
    pump(1.2)
    check("and is not pushed aside", False, advice in desk()["notice"])
    service.set("Microphone", "s", "on")
    service.set("CameraProblems", "as", ["Virtual camera"])
    service.set("Camera", "s", "blocked")
    check("a camera that stays on is never off", True, shows("Can't turn off"))
    check("and is named", True, until(lambda: "Can't turn off: Virtual camera" in desk()["notice"]))
    picture("camera-blocked")
    tap("camera")
    check("from there a tap means on", ("SetCamera", True), service.asked[-1])
    for state, text in [("failed", "Not working"), ("absent", "Not found"), ("switching", "Wait"), ("other", "Not available")]:
        service.set("Camera", "s", state)
        check(f"camera {state}", True, shows(text))
    service.set("Camera", "s", "on")
    shows("On")


def screens(service):
    tap("screen")
    check("Screen asks the service", ("SetScreenPower", False), service.asked[-1])
    check("and says how to get it back", True, until(lambda: "Screen off. Press Super+F8 to turn it back on." in desk()["notice"]))
    arrange(without_lower(DESK))
    check("gone when the screen goes off", True, until(is_gone))
    service.set("ScreenPower", "s", "on")
    arrange(DESK)
    check("back at the same edge and size", True, until(is_in_place))
    check("with the right state", ("Mic, On", True), (part("mic")["text"], part("screen")["enabled"]))

    good = True
    before = desk()
    for i in range(10):
        # GNOME's own idea comes first, then the service corrects it.
        arrange(without_lower(MOVED))
        arrange(without_lower(DESK))
        good = good and until(is_gone, 2)
        arrange(MOVED if i % 2 else DESK)
        arrange(DESK)
        good = good and until(is_in_place, 2)
    check("the same after 10 times off and on", True, good)
    after = desk()
    check("nothing left behind", (before["actors"], before["tracked"]), (after["actors"], after["tracked"]))

    arrange(ALONE)
    check("a monitor is unplugged", True, until(is_in_place))
    arrange(without_lower(ALONE))
    check("off with the laptop alone", True, until(is_gone))
    arrange(without_lower(DESK))
    check("a monitor is plugged in while off", True, until(is_gone))
    arrange(DESK)
    check("on again with the monitor", True, until(is_in_place))


def inkdock_settings():
    base = Gio.SettingsSchemaSource.new_from_directory(
        f"{os.environ['XDG_DATA_HOME']}/gnome-shell/extensions/inkdock@inkdock.org/schemas",
        Gio.SettingsSchemaSource.get_default(),
        True,
    )
    return Gio.Settings.new_full(base.lookup("org.gnome.shell.extensions.inkdock", False), None, None)


def margins():
    """Space left and right of the buttons. Nothing is cut off."""
    x, _, w, _ = part("toolbar")["rect"]
    shown = [p["rect"] for n, p in bar()["parts"].items() if n not in ("toolbar", "icon") and p["shown"]]
    return min(r[0] for r in shown) - x, x + w - max(r[0] + r[2] for r in shown)


def side():
    check("more space at the left edge of the screen", (16, 8), margins())
    settings = inkdock_settings()
    settings.set_string("side", "right")
    Gio.Settings.sync()
    check("moves to the right", True, until(lambda: is_in_place("right")))
    check("more space at the right edge of the screen", True, until(lambda: margins() == (8, 16)))
    arrange(without_lower(DESK))
    until(is_gone)
    arrange(DESK)
    check("returns to the right", True, until(lambda: is_in_place("right")))
    return settings


def signing_box(settings):
    """A window of this program plays the signing box."""
    window = Gtk.Window(title="box", default_width=700, default_height=300)
    window.present()
    until(lambda: "box" in probe("Stack")[0])

    def place(x, y, w=700, h=300):
        return call(WINDOWS, "/org/inkdock/Windows", WINDOWS, "Place", "(ss(iiii))", "box", LOWER, (x, y, w, h))

    def where():
        return call(WINDOWS, "/org/inkdock/Windows", WINDOWS, "Where", "(s)", "box")

    def is_clear():
        screen, (x, _, w, _) = where()
        right = settings.get_string("side") == "right"
        free = x + w <= 1920 - WIDTH if right else x >= WIDTH
        return screen == LOWER and free and bar()["shown"]

    check("a box at the right edge is moved", (True, (1920 - WIDTH - 700, 50, 700, 300)), place(1400, 50))
    check("and is clear of the toolbar", True, until(is_clear))
    settings.set_string("side", "left")
    until(is_in_place)
    check("a box at the left edge is moved", (True, (WIDTH, 50, 700, 300)), place(0, 50))
    check("and is clear too", True, until(is_clear))
    settings.set_string("side", "right")
    until(lambda: is_in_place("right"))
    place(1000, 50)
    until(is_clear)
    settings.set_string("side", "left")
    place(300, 50)
    settings.set_string("side", "right")
    place(1920 - WIDTH - 700, 50)
    until(is_clear)
    settings.set_string("side", "left")
    until(is_in_place)
    place(WIDTH, 50)
    until(is_clear)
    x, y, _, _ = desk()["areas"][LOWER]["screen"]
    probe("Move", "(sii)", "box", x + 20, y + 80)
    check("a box moved over the toolbar goes back", True, until(lambda: is_clear() and where()[1][0] == WIDTH))
    check("a box as wide as the screen gets narrower", (True, (WIDTH, 0, 1920 - WIDTH, 300)), place(0, 0, 1920, 300))
    check("and is clear as well", True, until(is_clear))
    place(WIDTH, 50)
    until(is_clear)
    picture("toolbar-and-box")
    arrange(without_lower(DESK))
    until(is_gone)
    check("the box moves to another screen with the toolbar gone", True, until(lambda: where()[0] in (MAIN, OTHER)))
    arrange(DESK)
    check("the toolbar returns next to an open box", True, until(is_in_place))
    window.destroy()
    pump(0.2)


def sign_button():
    tap("sign")
    check("PDF starts the app", True, until(lambda: "InkDock Sign" in probe("Stack")[0], 10))
    check("its window gets the focus", True, until(lambda: desk()["focus"] != ""))
    picture("sign-button")


def sketch():
    """The real sketch pad, started by the button, pasted after it has gone."""

    def pad():
        return next((t for t in probe("Stack")[0] if t.startswith("Sketch pad")), None)

    def mouse(*points):
        probe("Mouse", "(sdd)", "move", *points[0])
        pump(0.05)
        probe("Mouse", "(sdd)", "down", 0, 0)
        for (x0, y0), (x1, y1) in zip(points, points[1:]):
            for i in range(1, 11):
                probe("Mouse", "(sdd)", "move", x0 + (x1 - x0) * i / 10, y0 + (y1 - y0) * i / 10)
                pump(0.01)
        probe("Mouse", "(sdd)", "up", 0, 0)
        pump(0.1)

    tap("sketch")
    check("Sketch opens the sketch pad", True, until(pad, 10))
    check("with the focus", True, until(lambda: desk()["focus"] == pad()))
    check("and no PDF window", False, "InkDock Sign" in probe("Stack")[0])
    pump(0.5)
    sx, sy, sw, sh = desk()["areas"][LOWER]["screen"]
    # Its place, found by dragging nothing: the usual size, beside the toolbar.
    x, y, w, h = sx + WIDTH, sy + (sh - 510) / 2, 1620, 510
    check("the toolbar stays", True, is_in_place())
    touch(x + 200, y + 200, (x + 600, y + 200))
    mouse((x + 200, y + 150), (x + 500, y + 300))
    picture("sketch-from-toolbar")
    touch(x + w - 42 - 114, y + h - 42 - 30)
    check("Copy with a finger", True, until(lambda: probe("Clipboard")[0] == ["image/png"]))
    before = bytes(probe("Clipboard")[1])
    check("a PNG", b"\x89PNG", before[:4])
    size = GdkPixbuf.PixbufLoader()
    size.write(before)
    size.close()
    # As many pixels as the screen has: 6 in a millimetre here.
    wide = size.get_pixbuf().get_width() / 6
    # 50 mm of ink. The finger would have made it 67 mm.
    check("only the mouse has drawn, not the finger", True, 55 < wide < 59)
    pump(0.3)
    picture("sketch-copied-by-finger")
    touch(x + w - 42 - 217, y + h - 42 - 30)
    check("closes without a question", True, until(lambda: pad() is None))
    subprocess.run(["pkill", "-x", "inkdock-sign"], check=False)
    check("the program has gone", True, until(lambda: subprocess.run(["pgrep", "-x", "inkdock-sign"], stdout=subprocess.DEVNULL).returncode == 1))
    pump(0.5)
    kept = probe("Clipboard")
    check("still there to paste", (["image/png"], True), (kept[0], bytes(kept[1]) == before))
    choose("Sketch")
    check("opens from the menu too", True, until(pad, 10))


with open("extension/inkdock@inkdock.org/metadata.json") as metadata:
    # With the commit that tests/toolbar.sh puts in.
    VERSION_LINE = f"InkDock {json.load(metadata)['version-name']} (1a2b3c4)"
KEYS = ["3", "decimal-point", "1", "4", "9", "backspace", "tab", "minus", "5"]


def overlaps(a, b):
    return a[0] < b[0] + b[2] and b[0] < a[0] + a[2] and a[1] < b[1] + b[3] and b[1] < a[1] + a[3]


def click(name):
    x, y, w, h = part(name)["rect"]
    probe("Mouse", "(sdd)", "move", x + w / 2, y + h / 2)
    pump(0.03)
    probe("Mouse", "(sdd)", "down", 0, 0)
    pump(0.03)
    probe("Mouse", "(sdd)", "up", 0, 0)
    pump(0.03)


def number_pad():
    """Types into real text fields and never takes the keyboard from them."""
    settings = inkdock_settings()
    home = HOME
    program = [sys.executable, "-I", "tests/toolbar/fields.py"]
    check("not open after login", {}, part("pad"))
    environment = {**os.environ, **{k: v for k, v in probe("Environment")[0].items() if v}}
    x11 = {k: v for k, v in environment.items() if k != "WAYLAND_DISPLAY"}
    programs = []

    def is_open():
        return part("pad").get("shown", False)

    def read(kind):
        try:
            with open(f"{home}/fields{kind}") as f:
                return f.read()
        except FileNotFoundError:
            return None

    for kind, env in (("4", environment), ("3", {**x11, "GDK_BACKEND": "x11"})):
        programs.append(subprocess.Popen([*program, kind, f"{home}/fields{kind}"], env=env))
        check(f"text fields {kind}", True, until(lambda: desk()["focus"] == f"fields {kind}", 10))
        if not is_open():
            choose(pad_line())
            check("opens from the menu", True, until(is_open))
            check("on the lower screen, away from the toolbar", True, inside_lower(part("pad")["rect"]))
            picture("number-pad")
        for lock, press in ((False, tap), (True, click)):
            if probe("NumLock")[0] != lock:
                probe("Key", "(s)", "Num_Lock")
            for key in KEYS:
                press(f"key-{key}")
            what = f"{'X11' if kind == '3' else 'Wayland'}, Num Lock {'on' if lock else 'off'}, by {'mouse' if lock else 'finger'}"
            check(what, True, until(lambda: read(kind) == "3.14|-5", 2))
            press("key-enter")
            check("Enter arrives", True, until(lambda: os.path.exists(f"{home}/fields{kind}.entered"), 2))
            check("the keyboard stays with the program", f"fields {kind}", desk()["focus"])
            for _ in range(2):
                press("key-backspace")
            press("key-tab")
            for _ in range(4):
                press("key-backspace")
            check("empty again", True, until(lambda: read(kind) == "|", 2))
            os.remove(f"{home}/fields{kind}.entered")
    held_backspace(settings, lambda: read("3"), is_open)
    for p in programs:
        p.terminate()


def inside_lower(rect):
    x, y, w, h = desk()["areas"][LOWER]["screen"]
    return x + WIDTH <= rect[0] and y <= rect[1] and rect[0] + rect[2] <= x + w and rect[1] + rect[3] <= y + h


def held_backspace(settings, read, is_open):
    """However it ends, nothing keeps deleting."""

    def fill():
        for _ in range(30):
            probe("Key", "(s)", "7")
        pump(0.2)
        return len(read())

    def hold():
        x, y, w, h = part("key-backspace")["rect"]
        at = (x + w / 2, y + h / 2)
        probe("Touch", "(sdd)", "down", *at)
        pump(0.75)
        return at

    def lasts(what, start):
        pump(0.15)
        before = read()
        pump(0.35)
        check(f"{what} stops it", (True, True), (read() == before, 2 < start - len(before) < 29))

    start = fill()
    hold()
    probe("Touch", "(sdd)", "up", 0, 0)
    lasts("letting go", start)
    start = fill()
    x, y = hold()
    probe("Touch", "(sdd)", "move", x, y - 200)
    lasts("leaving the key", start)
    probe("Touch", "(sdd)", "up", 0, 0)
    start = fill()
    hold()
    settings.set_boolean("pad-high-first", True)
    Gio.Settings.sync()
    lasts("another order of the keys", start)
    probe("Touch", "(sdd)", "up", 0, 0)
    pump(0.1)
    check("7 8 9 on top", True, part("key-7")["rect"][1] < part("key-1")["rect"][1])
    settings.reset("pad-high-first")
    Gio.Settings.sync()
    pump(0.2)
    check("1 2 3 on top", True, part("key-7")["rect"][1] > part("key-1")["rect"][1])
    start = fill()
    hold()
    arrange(without_lower(DESK))
    check("closed", True, until(lambda: not is_open()))
    lasts("closing", start)
    probe("Touch", "(sdd)", "up", 0, 0)


def places():
    settings = inkdock_settings()

    def is_open():
        return part("pad").get("shown", False)

    choose(pad_line())
    until(is_open)

    def rect():
        return part("pad")["rect"]

    def move(dx, dy):
        x, y, w, h = part("pad-move")["rect"]
        touch(x + w / 2, y + h / 2, (x + w / 2 + dx, y + h / 2 + dy))
        pump(0.1)

    first = rect()
    move(-400, 30)
    check("moves", (first[0] - 400, first[1] + 30), tuple(rect()[:2]))
    put = rect()
    choose(pad_line())
    choose(pad_line())
    check("opens where it was", put, rect())
    move(-3000, 0)
    x, y, w, h = desk()["areas"][LOWER]["screen"]
    check("not over the toolbar", x + WIDTH, rect()[0])
    settings.set_string("side", "right")
    Gio.Settings.sync()
    until(lambda: is_in_place("right"))
    move(3000, 0)
    check("nor at the right", x + w - WIDTH, rect()[0] + rect()[2])
    picture("number-pad-right")
    settings.reset("side")
    Gio.Settings.sync()
    until(is_in_place)
    # A signing box opens there: the pad goes aside, and comes back.
    put = rect()
    window = Gtk.Window(title="box", default_width=700, default_height=300)
    window.present()
    until(lambda: "box" in probe("Stack")[0])

    def place_box(*at):
        call(WINDOWS, "/org/inkdock/Windows", WINDOWS, "Place", "(ss(iiii))", "box", LOWER, at)

    def box_rect():
        bx, by, bw, bh = call(WINDOWS, "/org/inkdock/Windows", WINDOWS, "Where", "(s)", "box")[1]
        return x + bx, y + by, bw, bh

    place_box(put[0] - x, 100, 700, 300)
    check("clear of a signing box", True, until(lambda: is_open() and not overlaps(rect(), box_rect())))
    picture("number-pad-and-box")
    place_box(210, 0, 1700, 560)
    check("out of sight without room", True, until(lambda: not is_open()))
    window.destroy()
    check("back where it was", True, until(lambda: is_open() and rect() == put))
    tap("pad-change")
    main = desk()["areas"][MAIN]["screen"]
    r = rect()
    check("on the main screen, near the bottom", True, main[1] + main[3] - 40 < r[1] + r[3] <= main[1] + main[3] and r[0] >= main[0])
    picture("number-pad-on-main")
    tap("pad-close")
    check("X closes it", False, is_open())
    choose(pad_line())
    check("opens on the last screen", r, rect())
    tap("pad-change")
    check("and back", put, rect())
    for _ in range(3):
        arrange(without_lower(DESK))
        check("goes with the screen", True, until(lambda: not is_open()))
        choose(pad_line())
        check("on the main screen meanwhile", True, until(is_open) and rect()[1] < main[1] + main[3])
        choose(pad_line())
        arrange(DESK)
        until(is_in_place)
        choose(pad_line())
        check("back on the lower screen", put, rect())
    probe("Enable", "(b)", False)
    pump(0.3)
    probe("Enable", "(b)", True)
    until(is_in_place)
    check("closed after the lock screen", {}, part("pad"))


def buttons_shown(settings):
    """Buttons are hidden without gaps, and work from elsewhere."""

    def shown():
        parts = bar()["parts"]
        names = ("sign", "sketch", "number-pad", "camera", "mic", "brightness", "screen")
        return [n for n in names if parts.get(n, {}).get("shown")]

    def hide(*names):
        settings.set_strv("hidden-buttons", names)
        Gio.Settings.sync()
        pump(0.3)

    everything = shown()
    check("all are shown by default", 7, len(everything))
    place = part("mic")["rect"]
    hide("camera")
    size = part("sketch")["rect"][2:]
    column = part("sign")["rect"][0]

    def fits(names):
        """Nothing is stretched, and one that is alone is in the left column."""
        rects = {n: part(n)["rect"] for n in names if n != "brightness"}
        rows = {}
        for r in rects.values():
            rows.setdefault(r[1], []).append(r[0])
        return all(r[2:] == size for r in rects.values()) and all(min(xs) == column for xs in rows.values())

    check("one that is left alone moves to the left column", True, fits(shown()) and part("mic")["rect"][0] == column)
    picture("toolbar-no-camera")
    hide("sign", "sketch", "number-pad")
    check("no gap at the top", part("toolbar")["rect"][1] + 8, part("camera")["rect"][1])
    for i, name in enumerate(everything):
        hide(name)
        check(f"without {name}", [n for n in everything if n != name], shown())
        check("no button is stretched", True, fits(shown()))
    hide(*everything)
    check("without any", [], shown())
    choose(pad_line())
    check("the menu still opens the number pad", True, until(lambda: part("pad").get("shown")))
    choose(pad_line())
    settings.reset("hidden-buttons")
    Gio.Settings.sync()
    pad_in_menu()
    check("Reset to default", True, until(lambda: shown() == everything and part("mic")["rect"] == place))


def pad_in_menu():
    """The line for the number pad reads like the one for the toolbar."""

    def check_menu(what, wanted):
        menu(True)
        items = icon()["items"]
        lines = [t for t in items if "number pad" in t.lower()]
        check(what, [wanted], lines)
        check("all lines start at the same place", 1, len({round(i["left"]) for i in items.values()}))
        check("with no check mark", False, items[wanted]["isMarked"])
        names = list(items)
        check("next to the one for the toolbar", 1, names.index("Hide toolbar") - names.index(wanted))
        menu(False)

    until(lambda: part("number-pad").get("shown"))
    check_menu("closed", "Show number pad")
    tap("number-pad")
    until(lambda: part("pad").get("shown"))
    check_menu("opened with the toolbar", "Hide number pad")
    tap("number-pad")
    until(lambda: not part("pad").get("shown"))
    check_menu("closed with the toolbar", "Show number pad")
    choose("Show number pad")
    until(lambda: part("pad").get("shown"))
    check_menu("opened with the menu", "Hide number pad")
    menu(True)
    near_icon("menu-pad-open", 700)
    menu(False)
    tap("pad-close")
    until(lambda: not part("pad").get("shown"))
    check_menu("closed with its own button", "Show number pad")


def hidden_controls(service, settings):
    """With the buttons hidden, the menu switches the same things."""
    settings.set_strv("hidden-buttons", ["camera", "mic", "screen", "brightness"])
    Gio.Settings.sync()
    service.set("Camera", "s", "on")
    until(lambda: "Camera: On" in icon()["items"])
    service.asked.clear()
    choose("Camera: On")
    choose("Microphone: On")
    check("the menu switches both", [("SetCamera", False), ("SetMicrophone", False)], service.asked)
    service.set("TurnedOff", "as", ["camera", "microphone"])
    check("the top bar shows it", True, until(lambda: {"camera-disabled-symbolic", "microphone-disabled-symbolic"} <= set(icon()["icons"])))
    check("and the menu", True, {"Camera: Off", "Microphone: Off", "Lower screen: On"} <= set(icon()["items"]))
    settings.reset("hidden-buttons")
    Gio.Settings.sync()


# What each button of the toolbar is in the menu.
IN_MENU = {
    "sign": "PDF",
    "sketch": "Sketch",
    "number-pad": "Show number pad",
    "markup": "Start Markup",
    "camera": "Camera: On",
    "mic": "Microphone: On",
    "screen": "Lower screen: On",
}


def all_in_menu(service, settings):
    """Every button that there is, also when the toolbar has none."""
    with open("extension/inkdock@inkdock.org/buttons.js") as file:
        ids = re.findall(r'{ id: "([a-z-]+)"', file.read())
    check("the test knows every button", sorted([*IN_MENU, "brightness"]), sorted(ids))
    service.set("Camera", "s", "on")
    service.set("Microphone", "s", "on")
    settings.set_strv("hidden-buttons", ids)
    Gio.Settings.sync()
    until(lambda: not part("sign").get("shown"))
    menu(True)
    lines = icon()["items"]
    check("everything is in the menu while no button shows", [], [t for t in IN_MENU.values() if t not in lines])
    check("the brightness too", (True, True), tuple(part("menu-brightness").get(k) for k in ("shown", "enabled")))
    menu(False)
    settings.reset("hidden-buttons")
    Gio.Settings.sync()
    until(lambda: part("sign").get("shown"))


REAL = ["sign", "sketch", "number-pad", "markup", "camera", "mic", "screen"]
LATER = [f"later-{i}" for i in range(1, 6)]
# How many buttons, whether with the brightness, and the height of a button in
# real pixels.
# With 8 it is six rows already, because Screen has one of its own.
SIZES = {"8": (8, True, 138), "10": (10, True, 138), "12": (12, False, 130)}


def choose_buttons(settings, count, has_brightness=True):
    settings.set_strv("chosen-buttons", ["markup", *LATER[: count - len(REAL)]])
    settings.set_strv("hidden-buttons", [] if has_brightness else ["brightness"])
    Gio.Settings.sync()
    pump(0.3)


def shown_buttons():
    return {n: p["rect"] for n, p in bar()["parts"].items() if n in REAL + LATER + ["brightness"] and p["shown"]}


def is_tidy(rects):
    """All inside the toolbar, and none over another."""
    x, y, w, h = part("toolbar")["rect"]
    is_in = all(a >= x + 8 and b >= y + 6 and a + c <= x + w - 8 and b + d <= y + h - 5 for a, b, c, d in rects.values())
    names = list(rects)
    return is_in and not any(overlaps(rects[a], rects[b]) for i, a in enumerate(names) for b in names[i + 1 :])


def toolbar_picture(name):
    x, y, _, h = desk()["areas"][LOWER]["screen"]
    area_picture(name, x, y, 420, h)


def set_places(settings, places):
    settings.set_value("button-places", GLib.Variant("a{si}", places))
    Gio.Settings.sync()
    pump(0.3)


def layout(service):
    """More buttons than there are today, and where they are."""
    settings = inkdock_settings()
    service.set("Camera", "s", "on")
    service.set("Microphone", "s", "off")
    until(lambda: part("mic")["text"] == "Mic, Off")
    check("a button that is new is off", ([], False), ([n for n in LATER if part(n).get("shown")], part("markup").get("shown", False)))
    settings.set_strv("chosen-buttons", ["markup"])
    Gio.Settings.sync()
    pump(0.3)
    check("7 buttons are as high as before", {144}, {round(r[3] * 1.5) for n, r in shown_buttons().items() if n != "brightness"})
    toolbar_picture("layout-now")
    for name, (count, has_brightness, height) in SIZES.items():
        choose_buttons(settings, count, has_brightness)
        rects = shown_buttons()
        check(f"{name} buttons: all there and tidy", (count + has_brightness, True), (len(rects), is_tidy(rects)))
        sizes = {tuple(r[2:]) for n, r in rects.items() if n != "brightness"}
        if name != "8":
            row, place = rects["screen"][1], rects["screen"][:2]
            check(f"{name} buttons: Camera and Mic side by side", rects["camera"][1], rects["mic"][1])
            check(f"{name} buttons: beside Screen is Clear, which has no state", ["later-3"], [n for n, r in rects.items() if r[1] == row and list(r[:2]) != list(place)])
        check(f"{name} buttons: one size, {height} pixels", [], [s for s in sizes if abs(s[1] * 1.5 - height) > 1.5])
        check(f"{name} buttons: nothing cut off", [], seen_wrong())
        tap("number-pad")
        check(f"{name} buttons: they work", True, until(lambda: part("pad").get("shown")))
        tap("number-pad")
        until(lambda: not part("pad").get("shown"))
        # The longest texts.
        service.stop()
        until(lambda: part("mic")["text"] == "Mic, Not available")
        pump(0.2)
        check(f"{name} buttons: nor with Not available", [], seen_wrong())
        parts = bar()["parts"]
        ends = [(w["owner"], w["rect"], parts[w["owner"]]["rect"]) for w in words() if "available" in w["text"]]
        check(f"{name} buttons: with room below it", (3, []), (len(ends), [n for n, a, b in ends if a[1] + a[3] > b[1] + b[3] - 4]))
        says = [w["rect"] for w in words() if w["text"] == "Service not running"]
        rects = shown_buttons()
        check(f"{name} buttons: the reason where there is room", (0 if name == "12" else 1, True), (len(says), not any(overlaps(s, r) for s in says for n, r in rects.items())))
        toolbar_picture(f"layout-{name}-not-available")
        service.start()
        until(lambda: part("mic")["text"] == "Mic, Off")
    settings.set_strv("hidden-buttons", ["sign"])
    settings.set_strv("chosen-buttons", ["not-there", "markup"])
    Gio.Settings.sync()
    pump(0.3)
    check("names of another version do no harm", 7, len(shown_buttons()))

    # The places.
    settings.reset("hidden-buttons")
    set_places(settings, {"sign": 5, "mic": 0, "sketch": 1, "number-pad": 2, "markup": 3, "brightness": 6, "screen": 10})
    now = shown_buttons()
    check("Mic is at the top left, PDF where Mic was", True, now["mic"][:2] == [now["number-pad"][0], now["sketch"][1]] and now["sign"][0] == now["sketch"][0])
    check("Camera has the first free place", (now["number-pad"][0], now["sign"][1]), tuple(now["camera"][:2]))
    set_places(settings, {"brightness": 0, "camera": 3, "mic": 2, "sign": 4, "sketch": 6, "number-pad": 7, "markup": 5, "screen": 11})
    now = shown_buttons()
    x, y, w, h = part("toolbar")["rect"]
    check("the brightness is the first row", True, all(now["brightness"][1] < r[1] for n, r in now.items() if n != "brightness"))
    check("Screen is at the bottom right", True, now["screen"][0] == now["camera"][0] and now["screen"][1] + now["screen"][3] == y + h - 8)
    toolbar_picture("layout-moved")
    before = shown_buttons()
    settings.set_strv("hidden-buttons", ["sign"])
    Gio.Settings.sync()
    pump(0.3)
    check("hiding one moves no other", {n: r for n, r in before.items() if n != "sign"}, shown_buttons())
    service.set("ScreenReason", "s", "made up")
    until(lambda: not part("screen").get("shown"))
    check("nor does Screen, if it can't be switched", {n: r for n, r in before.items() if n not in ("sign", "screen")}, shown_buttons())
    service.set("ScreenReason", "s", "")
    until(lambda: part("screen").get("shown"))

    # With an empty row above, so that others could take its place.
    settings.reset("hidden-buttons")
    set_places(settings, {"sign": 0, "sketch": 1, "number-pad": 2, "markup": 3, "brightness": 4, "camera": 8, "mic": 9, "screen": 10})
    before = shown_buttons()
    service.set("ScreenReason", "s", "made up")
    until(lambda: not part("screen").get("shown"))
    pump(0.2)
    check("no other button moves to where Screen was", {n: r for n, r in before.items() if n != "screen"}, shown_buttons())
    service.set("ScreenReason", "s", "")
    until(lambda: part("screen").get("shown"))

    # All rows are used, so the reason needs the place of the brightness.
    set_places(settings, {"sign": 0, "markup": 1, "sketch": 2, "number-pad": 4, "brightness": 6, "camera": 8, "mic": 10, "screen": 11})
    says = lambda: "Service not running" in [w["text"] for w in words()]
    x, y, w, h = part("brightness")["rect"]
    probe("Touch", "(sdd)", "down", x + w * 0.4, y + h / 2)
    probe("Touch", "(sdd)", "move", x + w * 0.6, y + h / 2)
    pump(0.2)
    service.stop()
    until(lambda: part("mic")["text"] == "Mic, Not available")
    pump(0.2)
    check("the slider stays while a finger is on it", (True, False), (part("brightness")["shown"], says()))
    probe("Touch", "(sdd)", "up", 0, 0)
    check("after that the reason is there", True, until(says))
    check("in its place", False, part("brightness")["shown"])
    service.start()
    until(lambda: part("mic")["text"] == "Mic, Off")
    check("and the slider comes back", True, until(lambda: part("brightness")["shown"] and not says()))
    service.asked.clear()
    touch(x + w * 0.4, y + h / 2, (x + w * 0.9, y + h / 2))
    check("and works", True, until(lambda: service.asked and service.asked[-1][0] == "SetBrightness" and service.asked[-1][1] > 80))

    # At another scale the points are larger, so there are fewer of them.
    for key in ("hidden-buttons", "button-places"):
        settings.reset(key)
    arrange({**DESK, LOWER: (300, 2240, 2.0)})
    until(lambda: part("toolbar").get("rect", [0] * 4)[3] == 432)
    for name, (count, has_brightness, _) in SIZES.items():
        choose_buttons(settings, count, has_brightness)
        rects = shown_buttons()
        check(f"{name} buttons at 200 percent", (count + has_brightness, True, []), (len(rects), is_tidy(rects), seen_wrong()))
        lowest = min(r[3] for n, r in rects.items() if n != "brightness")
        check(f"{name} buttons at 200 percent: not below 130 pixels, {lowest * 2}", True, lowest * 2 >= 130)
        toolbar_picture(f"layout-{name}-scale-200")


def layout_looks(service):
    """Many buttons on both sides, with auto-hide, and in every look."""
    settings = inkdock_settings()
    service.set("Camera", "s", "on")
    service.set("Microphone", "s", "off")
    looks = [(t, "flat", "round") for t in ["glass-dark"] + THEMES + ["outline"]]
    looks += [("custom", h, r) for h in ("flat", "low", "medium", "high") for r in ("square", "slight", "round", "very")]
    for side, hides in (("left", False), ("right", False), ("right", True)):
        settings.set_string("side", side)
        settings.set_boolean("auto-hide", hides)
        Gio.Settings.sync()
        until(lambda: is_slid_in(side))
        for name, (count, has_brightness, _) in SIZES.items():
            choose_buttons(settings, count, has_brightness)
            if hides and not bar()["shown"]:
                tap("tab")
                is_slid_in(side)
            usual = shown_buttons()
            check(f"{side}, hides {hides}, {name} buttons: tidy", (count + has_brightness, True, []), (len(usual), is_tidy(usual), seen_wrong()))
            if hides:
                continue
            bad = []
            for theme, height, roundness in looks if side == "left" else looks[:6]:
                choose_values(settings, theme=theme, custom_height=height, custom_roundness=roundness)
                if side == "left" and theme in ("dark", "raised-light"):
                    toolbar_picture(f"layout-{name}-{theme}")
                if shown_buttons() != usual or seen_wrong():
                    bad.append((theme, height, roundness, seen_wrong()))
                if height == "high" or theme.startswith("raised"):
                    if held("sketch")["rect"] != usual["sketch"]:
                        bad.append((theme, height, roundness, "pressed"))
            check(f"{side}, {name} buttons: the same places in every look, nothing cut off", [], bad)
            settings.reset("theme")
        if hides:
            check("it still goes away", True, is_away())


def layout_settings():
    """The small picture of the toolbar in Settings: by finger, by mouse, with the
    arrows on the screen and with those of the keyboard."""
    settings = inkdock_settings()
    choose_buttons(settings, 7)
    choose("Settings")
    until(lambda: "InkDock" in desk()["focus"], 10)
    pump(1)
    probe("Move", "(sii)", desk()["focus"], 960, 432)
    pump(0.3)
    area_picture("layout-settings-top", 940, 412, 680, 616)
    probe("Mouse", "(sdd)", "move", 1280, 700)
    probe("Scroll", "(d)", 5)
    # Up by the row "Toolbar on", so that all below it is at the places used here.
    probe("Move", "(sii)", desk()["focus"], 960, 377)
    pump(0.6)

    def spot(place):
        return 1075 + place % 2 * 138, 540 + place // 2 * 52

    arrows = {"up": (1432, 632), "left": (1378, 685), "right": (1486, 685), "down": (1432, 740)}

    def stored():
        Gio.Settings.sync()
        return settings.get_value("button-places").unpack()

    def is_at(**wanted):
        """In the setting, and on the toolbar too: the same column and order."""
        wanted = {n.replace("_", "-"): place for n, place in wanted.items()}
        if not until(lambda: wanted.items() <= stored().items(), 2):
            return stored()
        pump(0.2)
        rects = shown_buttons()
        left = min(r[0] for r in rects.values())
        places = stored()
        for a, place in wanted.items():
            if a != "brightness" and (rects[a][0] - left > 50) != bool(place % 2):
                return a, rects[a]
            for b in rects:
                if places[a] // 2 < places[b] // 2 and rects[a][1] >= rects[b][1]:
                    return a, b
        return True

    check("nothing is stored before somebody moves something", {}, stored())
    area_picture("layout-settings", 940, 412, 680, 616)
    x, y = spot(6)
    touch(x, y, (x + 100, y))
    pump(0.3)
    check("nor by a drag that ends in the same row", {}, stored())
    touch(*spot(0), spot(5))
    check("by finger: PDF and Mic change places", True, is_at(sign=5, mic=0, sketch=1, camera=4))
    touch(*spot(5), spot(9))
    check("onto an empty place", True, is_at(sign=9, mic=0, screen=10))
    touch(*spot(6), spot(1))
    check("the brightness and the first row change places", True, is_at(brightness=0, mic=6, sketch=7, sign=9))
    area_picture("layout-settings-moved", 940, 412, 680, 616)
    before = stored()
    touch(*spot(8), spot(9))
    touch(*spot(2))
    pump(0.3)
    check("an empty place and a tap move nothing", before, stored())
    x, y = spot(2)
    to = spot(11)
    for what, *at in (("move", x, y), ("down", 0, 0), ("move", x + 20, y + 20), ("move", *to), ("up", 0, 0)):
        probe("Mouse", "(sdd)", what, *at)
        pump(0.1)
    check("with the mouse", True, is_at(number_pad=11, brightness=0, screen=10))

    touch(*spot(10))
    pump(0.3)
    area_picture("layout-settings-chosen", 940, 412, 680, 616)
    touch(*arrows["up"])
    check("arrow up", True, is_at(screen=8, number_pad=11))
    touch(*arrows["right"])
    check("arrow right", True, is_at(screen=9, sign=8))
    touch(*arrows["right"])
    pump(0.3)
    check("no further than the edge", 9, stored()["screen"])
    touch(*arrows["down"])
    check("arrow down", True, is_at(screen=11, number_pad=9))
    touch(*arrows["left"])
    check("arrow left", True, is_at(screen=10))
    touch(*spot(0))
    pump(0.3)
    for key, row in (("Down", 2), ("Down", 4), ("Up", 2)):
        probe("Key", "(s)", key)
        check(f"key {key}: the brightness", True, is_at(brightness=row))
    touch(*spot(10))
    pump(0.2)
    probe("Key", "(s)", "Right")
    check("key Right", True, is_at(screen=11))
    probe("Key", "(s)", "Left")
    check("key Left", True, is_at(screen=10))

    # A hidden one comes back to its place.
    places = stored()
    settings.set_strv("hidden-buttons", ["camera"])
    Gio.Settings.sync()
    until(lambda: "camera" not in shown_buttons())
    touch(*spot(10))
    touch(*arrows["right"])
    is_at(screen=11)
    settings.reset("hidden-buttons")
    Gio.Settings.sync()
    until(lambda: "camera" in shown_buttons())
    check("a hidden button keeps its place", places["camera"], stored().get("camera"))

    settings.set_strv("hidden-buttons", ["sketch"])
    Gio.Settings.sync()
    pump(0.3)
    touch(1486, 877)
    check("Reset to default: the places and the choice", True, until(lambda: stored() == {} and settings.get_strv("hidden-buttons") == [] == settings.get_strv("chosen-buttons"), 2))

    # Everything taken: 12 buttons. The brightness is the one without room.
    choose_buttons(settings, 12, False)
    pump(0.3)
    check("12 buttons are shown", 12, len(shown_buttons()))
    area_picture("layout-settings-full", 940, 412, 680, 616)
    probe("Mouse", "(sdd)", "move", 1280, 700)
    probe("Scroll", "(d)", 10)
    pump(0.6)
    area_picture("layout-settings-full-list", 940, 412, 680, 616)
    touch(1520, 879)
    pump(0.3)
    check("the last one can't be switched on", ["brightness"], settings.get_strv("hidden-buttons"))


def is_slid_in(side, seconds=3):
    """All of the toolbar is at its edge."""
    x, y, w, h = desk()["areas"][LOWER]["screen"]
    left = x if side == "left" else x + w - WIDTH

    def there():
        r = part("sign").get("rect")
        return bar()["shown"] and r and left <= r[0] and r[0] + r[2] <= left + WIDTH

    return until(there, seconds)


def is_away(seconds=6):
    return until(lambda: not bar()["shown"], seconds)


def stays_away(seconds=0.5):
    return not until(lambda: bar()["shown"], seconds)


def start_hiding(settings, side):
    """Gives the screen, the pixels at its edge, and the way in."""
    is_right = side == "right"
    settings.set_string("side", side)
    settings.set_boolean("auto-hide", True)
    Gio.Settings.sync()
    pump(0.3)
    x, y, w, h = area = desk()["areas"][LOWER]["screen"]
    edge = x + w - 1 if is_right else x
    return area, edge, -1 if is_right else 1


def auto_hide(settings, side):
    is_right = side == "right"
    (x, y, w, h), edge, inward = start_hiding(settings, side)
    check(f"{side}: windows get the whole screen", [x, y, w, h], desk()["areas"][LOWER]["free"])
    window = Gtk.Window(title="wide", default_width=900, default_height=400)
    window.present()
    until(lambda: "wide" in probe("Stack")[0])

    def where():
        return call(WINDOWS, "/org/inkdock/Windows", WINDOWS, "Where", "(s)", "wide")

    call(WINDOWS, "/org/inkdock/Windows", WINDOWS, "PlaceNormal", "(ss(iiii))", "wide", LOWER, (0, 0, w, 500))
    pump(0.4)
    at = where()
    check("one that opens keeps clear of the tab", (w - 56, 0 if is_right else 56), (at[1][2], at[1][0]))
    check("slides away", True, is_away())
    tab = part("tab")
    check("the tab is at the edge", (True, edge + (1 if is_right else 0)), (tab["shown"], tab["rect"][0] + (tab["rect"][2] if is_right else 0)))
    check("and fits a finger", True, min(tab["rect"][2:]) >= 56)
    picture(f"toolbar-away-{side}")
    tap("tab")
    check("a tap brings it", True, is_slid_in(side))
    picture(f"toolbar-shown-{side}")

    # In use for longer than it would stay.
    bx, by, bw, bh = part("brightness")["rect"]
    probe("Touch", "(sdd)", "down", bx + bw / 2, by + bh / 2)
    for i in range(24):
        probe("Touch", "(sdd)", "move", bx + bw / 2 + i % 5, by + bh / 2)
        pump(0.2)
    check("stays while the slider is used", True, bar()["shown"])
    probe("Touch", "(sdd)", "up", 0, 0)
    check("then goes", True, is_away())

    middle = y + h * 0.8
    for start, to in ((edge, middle), (edge + inward * 8, middle), (edge + inward * 5, tab["rect"][1] + 20)):
        touch(start, to, (start + inward * 200, to))
        check(f"a swipe from {abs(start - edge)} pixels beside the edge brings it", True, is_slid_in(side))
        is_away()
    touch(edge, middle, (edge + inward * 60, middle - 200))
    check("one along the edge does not", True, stays_away())
    touch(edge, middle, (edge + inward * 200, middle))
    is_slid_in(side)
    probe("Touch", "(sdd)", "down", part("toolbar")["rect"][0] + 100, y + h * 0.68)
    pump(4.6)
    check("stays while it is touched", True, bar()["shown"])
    probe("Touch", "(sdd)", "up", 0, 0)
    is_away()

    # The usual case: a window all the way to the edge.
    probe("Move", "(sii)", "wide", x + w - 900 if is_right else x, y)
    pump(0.3)
    at = where()
    touch(edge + inward * 3, middle, (edge + inward * 200, middle))
    check("a swipe over a window brings it", True, is_slid_in(side))
    is_away()
    check("no window has moved", at, where())
    window.destroy()


def auto_hide_guard(settings, side):
    """What must not bring it, and the mouse and the screen."""
    (x, y, w, h), edge, inward = start_hiding(settings, side)
    middle = y + h * 0.8
    is_away()
    tab = part("tab")

    # A palm: resting on the tab, sliding over it, and any touch while drawing.
    tx, ty, tw, th = tab["rect"]
    spot = (tx + tw / 2, ty + th / 2)
    probe("Touch", "(sdd)", "down", *spot)
    pump(0.9)
    probe("Touch", "(sdd)", "up", 0, 0)
    check("a resting palm does not", True, stays_away())
    touch(*spot, (spot[0] + 5, spot[1] + 45))
    check("nor a sliding one", True, stays_away())
    for what, act in (("tap", lambda: tap("tab")), ("swipe", lambda: touch(edge, middle, (edge + inward * 200, middle)))):
        call(WINDOWS, "/org/inkdock/Windows", WINDOWS, "Writing")
        act()
        check(f"nor a {what} while drawing", True, stays_away())
    probe("Mouse", "(sdd)", "move", x + w / 2, middle)
    pump(0.7)
    probe("Mouse", "(sdd)", "move", edge, middle)
    check("the mouse at the edge brings it", True, is_slid_in(side))
    pump(4.6)
    check("and it stays under the mouse", True, bar()["shown"])
    probe("Mouse", "(sdd)", "move", x + w / 2, middle)
    check("then goes", True, is_away())

    arrange(without_lower(DESK))
    until(is_gone)
    arrange(DESK)
    check("back with the screen", True, is_slid_in(side))
    check("and away again", True, is_away())
    settings.set_boolean("auto-hide", False)
    Gio.Settings.sync()
    check("always there without it", True, until(lambda: is_in_place(side)))


def logout(service):
    """Any message about a missing object in the log fails the test."""
    probe("Destroy")
    service.set("Microphone", "s", "off")
    service.stop()
    pump(0.3)
    check("a toolbar that GNOME removed is let go", True, is_gone())


def restart():
    def enable(on):
        probe("Enable", "(b)", on)
        return until(lambda: desk()["active"] == on)

    # The command from the README for a text console.
    subprocess.run(["gnome-extensions", "disable", "inkdock@inkdock.org"], check=True)
    check("the emergency command removes all", True, until(is_gone))
    before = desk()
    for _ in range(20):
        enable(True)
        enable(False)
    after = desk()
    check("20 times on and off leaves nothing", (before["actors"], before["tracked"]), (after["actors"], after["tracked"]))
    enable(True)
    check("and it still works", True, until(lambda: is_in_place() and part("mic")["enabled"]))


HOME = os.environ["HOME"]


def icon():
    return json.loads(probe("Icon")[0])


def asked():
    """What the inkdock command was asked since the last time."""
    file = f"{HOME}/asked"
    if not os.path.exists(file):
        return []
    with open(file) as f:
        lines = f.read().split("\n")[:-1]
    if lines:
        os.remove(file)
    return lines


def write(name, text):
    with open(f"{HOME}/{name}", "w") as f:
        f.write(text)


def press(rect):
    x, y, w, h = rect
    touch(x + w / 2, y + h / 2)


def choose(item):
    """Opens the menu with a finger and taps one item."""
    if not icon()["isOpen"]:
        press(icon()["rect"])
    if not until(lambda: icon()["isSettled"]):
        check("the menu opens", True, False)
    chosen = icon()["items"][item]
    press(chosen["rect"])
    if "isOn" in chosen:  # Leaves the menu open, to show the result.
        pump(0.1)
        press(icon()["rect"])
    until(lambda: not icon()["isOpen"])


MENU = {"Camera": "SetCamera", "Microphone": "SetMicrophone", "Lower screen": "SetScreenPower"}


def line(name):
    """One of the switches in the menu: what it says, and where it is."""
    items = icon()["items"].items()
    text, about = next((t, a) for t, a in items if t.startswith(f"{name}: "))
    return {"says": text.removeprefix(f"{name}: "), **about}


def menu(is_wanted):
    if icon()["isOpen"] != is_wanted:
        press(icon()["rect"])
    done = until(lambda: icon()["isSettled"] if is_wanted else not icon()["isOpen"])
    pump(0.1)
    return done


def mouse_click(rect, slip=0, pause=0.03):
    """`slip` is how far the hand moves the mouse during the click."""
    x, y, w, h = rect
    x, y = x + w / 2, y + h / 2
    for what, at in (("move", x), ("down", 0), ("move", x + slip), ("up", 0)):
        probe("Mouse", "(sdd)", what, at, y)
        pump(pause)


def is_line(name, says, is_on):
    return until(lambda: (line(name)["says"], line(name)["isOn"]) == (says, is_on), 2)


def menu_switches(service):
    """One click in the menu does one thing, wherever on the line it lands."""
    # The very first click after login, on the round part of the switch.
    menu(True)
    service.asked.clear()
    mouse_click(line("Microphone")["knob"])
    check("the first click after login", True, is_line("Microphone", "Off", False))
    check("is sent once, as a definite off", [("SetMicrophone", False)], service.asked)
    menu(False)
    service.set("Microphone", "s", "on")
    service.set("Camera", "s", "on")

    ways = {
        "mouse on the text": lambda n: mouse_click(line(n)["rect"]),
        "mouse on the switch": lambda n: mouse_click(line(n)["knob"]),
        "unsteady mouse on the switch": lambda n: mouse_click(line(n)["knob"], 3),
        "finger on the switch": lambda n: press(line(n)["knob"]),
    }
    for name, method in MENU.items():
        for way, click_on in ways.items():
            service.asked.clear()
            seen = []
            for _ in range(2):
                menu(True)
                click_on(name)
                pump(0.1)
                menu(False)
                menu(True)
                seen.append((line(name)["says"], line(name)["isOn"]))
                pump(0.35)
            check(f"{name}, {way}: one click, one request", [(method, False), (method, True)], service.asked)
            check("and right when opened again", [("Off", False), ("On", True)], seen)
            if service.now["ScreenPower"].unpack() != "on":
                service.set("ScreenPower", "s", "on")
            menu(False)

    menu(True)
    service.asked.clear()
    for _ in range(2):
        mouse_click(line("Microphone")["rect"], pause=0.01)
    pump(0.3)
    check("a double click counts once", [("SetMicrophone", False)], service.asked)
    check("and stays off", True, is_line("Microphone", "Off", False))
    pump(0.4)
    menu(False)
    service.set("Microphone", "s", "on")


def menu_waits(service):
    """Slow, failed and missing answers, and changes made elsewhere."""
    service.set("Camera", "s", "on")
    buttons = {"Camera": "camera", "Microphone": "mic", "Lower screen": "screen"}
    for name, method in MENU.items():
        service.asked.clear()
        service.is_slow = True
        menu(True)
        mouse_click(line(name)["rect"])
        check(f"{name}: says what it is doing", True, is_line(name, "Turning off...", True))
        if name == "Camera":
            near_icon("menu-turning-off")
        for _ in range(3):
            pump(0.45)
            mouse_click(line(name)["rect"])
        check("and ignores more clicks", [(method, False)], service.asked)
        service.catch_up()
        check("then it is off", True, is_line(name, "Off", False))
        check("the toolbar agrees", True, part(buttons[name])["text"].endswith(", Off"))
        service.is_slow = True
        pump(0.45)
        mouse_click(line(name)["rect"])
        check("on again too", True, is_line(name, "Turning on...", False))
        service.catch_up()
        check("then it is on", True, is_line(name, "On", True))
        check("with one request for each click", [(method, False), (method, True)], service.asked)
        menu(False)

        service.answer = f"{name} is stuck"
        menu(True)
        pump(0.4)
        mouse_click(line(name)["rect"])
        check("a failure is told", True, until(lambda: f"{name} is stuck" in desk()["notice"]))
        check("and it is still on", True, is_line(name, "On", True))
        service.answer = None
        menu(False)

    # Never answered.
    service.is_slow = True
    menu(True)
    pump(0.4)
    mouse_click(line("Microphone")["rect"])
    text = "Microphone did not turn off in time"
    check("too slow is told", True, until(lambda: text in desk()["notice"], 14))
    check("and the real state is shown", True, is_line("Microphone", "On", True))
    service.catch_up()
    check("it can still happen later", True, is_line("Microphone", "Off", False))
    menu(False)

    # Begun on the toolbar, seen in the open menu.
    service.asked.clear()
    service.is_slow = True
    tap("mic")
    menu(True)
    check("a change from the toolbar shows in the menu", True, is_line("Microphone", "Turning on...", False))
    service.catch_up()
    check("and its end, while the menu is open", True, is_line("Microphone", "On", True))
    for name, prop in (("Camera", "Camera"), ("Microphone", "Microphone"), ("Lower screen", "ScreenPower")):
        service.set(prop, "s", "off")
        check(f"{name} changed by a key", True, is_line(name, "Off", False))
        service.set(prop, "s", "on")
        is_line(name, "On", True)
    menu(False)
    service.now["Microphone"] = GLib.Variant("s", "off")
    menu(True)
    check("opening asks for the real state", True, is_line("Microphone", "Off", False))
    check("for the toolbar as well", "Mic, Off", part("mic")["text"])
    menu(False)


def pad_line():
    return "Hide number pad" if part("pad").get("shown") else "Show number pad"


def shows(name, *words):
    """The icon, and words from the line on top of its menu."""

    def is_so():
        now = icon()
        return now["icons"][0] == f"{name}.svg" and all(w in now["name"] for w in words)

    return until(is_so, 9)


def colours_match():
    """The icon is drawn in the colour of the top bar's text."""
    pump(0.3)
    file = f"{os.environ['TMPDIR']}/icon.png"
    now = icon()
    x, y, w, h = map(round, now["rects"][0])
    probe("Area", "(s(iiii))", file, (x, y, w, h))
    wanted = [int(now["colour"][i : i + 2], 16) for i in (1, 3, 5)]
    pixels = GdkPixbuf.Pixbuf.new_from_file(file)
    w, h = pixels.get_width(), pixels.get_height()
    data, step, row = pixels.get_pixels(), pixels.get_n_channels(), pixels.get_rowstride()
    return any(
        all(abs(data[j * row + i * step + c] - wanted[c]) < 12 for c in range(3))
        for j in range(h)
        for i in range(w)
    )


def about():
    """The version in the menu, About, and an update that waits for a login."""
    settings = inkdock_settings()
    choose(VERSION_LINE)
    check("the version opens Settings", True, until(lambda: "InkDock" in desk()["focus"], 10))
    check("at About, once", True, until(lambda: not settings.get_boolean("open-about")))
    pump(1)
    picture("about")
    file = f"{os.environ['XDG_DATA_HOME']}/gnome-shell/extensions/inkdock@inkdock.org/metadata.json"
    with open(file) as f:
        text = f.read()
    waiting = "Update installed. Log out and back in to finish."

    def menu():
        press(icon()["rect"])
        until(lambda: icon()["isSettled"])
        pump(0.3)
        items = icon()["items"]
        press(icon()["rect"])
        until(lambda: not icon()["isOpen"])
        return items

    check("no update waits", False, waiting in menu())
    with open(file, "w") as f:
        f.write(text.replace(json.loads(text)["version-name"], "9.0.0"))
    items = menu()
    check("a newer one on the disk is told", True, waiting in items)
    check("next to the version in use", True, VERSION_LINE in items)
    with open(file, "w") as f:
        f.write(text)
    check("and no longer after that", False, waiting in menu())
    with open(file, "w") as f:
        f.write(text.replace("1a2b3c4", "5d6e7f8"))
    items = menu()
    check("the same version from another commit is told too", (True, True), (waiting in items, VERSION_LINE in items))
    with open(file, "w") as f:
        f.write(text)


def top_icon(service):
    items = [
        "InkDock is running",
        "PDF",
        "Sketch",
        "Start Markup",
        "Show number pad",
        "Hide toolbar",
        "Camera: On",
        "Microphone: On",
        "Lower screen: On",
        "Restart InkDock",
        "Turn InkDock off",
        "Settings",
        VERSION_LINE,
    ]
    service.set("Camera", "s", "on")
    check("the icon says it is running", True, shows("inkdock-symbolic", "InkDock is running"))
    check("nothing beside it", 1, len(icon()["icons"]))
    press(icon()["rect"])
    check("a tap opens the menu", True, until(lambda: icon()["isOpen"]))
    check("with everything in it", items, list(icon()["items"]))
    near_icon("icon-menu")
    press(icon()["rect"])
    until(lambda: not icon()["isOpen"])

    interface = Gio.Settings.new("org.gnome.desktop.interface")
    for scheme in ("prefer-light", "prefer-dark"):
        interface.set_string("color-scheme", scheme)
        Gio.Settings.sync()
        check(f"follows the theme, {scheme}", True, until(colours_match, 3))
        near_icon(f"icon-{scheme}")

    service.set("Camera", "s", "off")
    service.set("Microphone", "s", "off")
    pump(0.2)
    check("off by someone else is not shown as ours", 1, len(icon()["icons"]))
    service.set("TurnedOff", "as", ["camera", "microphone"])
    both = ["inkdock-symbolic.svg", "camera-disabled-symbolic", "microphone-disabled-symbolic"]
    check("camera and microphone icons beside it", True, until(lambda: icon()["icons"] == both))
    check("and in words", True, shows("inkdock-symbolic", "Camera off", "Microphone off"))
    near_icon("icon-camera-mic-off")
    service.set("TurnedOff", "as", [])
    service.set("Microphone", "s", "on")
    service.set("CameraProblems", "as", ["Virtual camera"])
    service.set("Camera", "s", "blocked")
    check("a problem has its reason", True, shows("inkdock-problem-symbolic", "Can't turn off: Virtual camera"))
    service.set("Camera", "s", "unavailable")
    check("a missing switch too", True, shows("inkdock-problem-symbolic", "not installed", "install.sh"))
    service.set("Camera", "s", "on")
    check("all well again", True, shows("inkdock-symbolic", "InkDock is running"))

    choose("Hide toolbar")
    check("hides the toolbar", True, until(is_gone))
    choose("Show toolbar")
    check("shows it again", True, until(is_in_place))
    service.asked.clear()
    choose("Lower screen: On")
    check("lower screen off", True, until(lambda: service.asked == [("SetScreenPower", False)]))
    check("in the menu before GNOME notices", True, "Lower screen: Off" in icon()["items"])
    arrange(without_lower(DESK))
    choose("Lower screen: Off")
    check("lower screen on", True, until(lambda: service.asked[1:] == [("SetScreenPower", True)]))
    arrange(DESK)
    until(is_in_place)

    # A crash. The stand-in service just goes away.
    write("status", "Camera: off\nMicrophone: on\nTurnedOff: camera\n")
    service.stop()
    check("not a problem at once", True, shows("inkdock-symbolic", "InkDock is starting"))
    check("a crash is a problem", True, shows("inkdock-problem-symbolic", "has stopped", "Restart InkDock"))
    check("still shows the camera is off", "camera-disabled-symbolic", icon()["icons"][-1])
    press(icon()["rect"])
    until(lambda: icon()["isOpen"])
    near_icon("icon-problem")
    write("status", "Camera: off\nMicrophone: on\nScreenPower: off\nTurnedOff: camera\n")
    choose("Lower screen: On")
    check("the screen still works from the menu", True, until(lambda: asked() == ["screen off"]))
    check("which shows what the command says", True, until(lambda: "Lower screen: Off" in icon()["items"]))
    write("fail", "InkDock could not be restarted")
    choose("Restart InkDock")
    check("a failed restart is told", True, until(lambda: "could not be restarted" in desk()["notice"]))
    os.remove(f"{HOME}/fail")
    asked()
    choose("Restart InkDock")
    check("restarts the service", True, until(lambda: asked() == ["restart"]))
    service.start()
    check("and all is well", True, shows("inkdock-symbolic", "InkDock is running"))
    check("with the toolbar built again", True, until(lambda: is_in_place() and part("mic")["enabled"]))

    choose("Settings")
    check("Settings opens", True, until(lambda: "InkDock" in probe("Stack")[0], 10))
    pump(0.5)
    picture("settings")
    settings = inkdock_settings()
    settings.set_boolean("show-icon", False)
    Gio.Settings.sync()
    check("the icon can be hidden", True, until(lambda: not icon()["isThere"]))
    check("without the toolbar going", True, is_in_place())
    settings.set_boolean("show-icon", True)
    Gio.Settings.sync()
    check("and comes back", True, until(lambda: icon()["isThere"]) and shows("inkdock-symbolic", "running"))


def turn_off(service):
    def answer(button):
        check("asks first", True, until(lambda: icon()["question"] is not None))
        press(icon()["question"]["buttons"][button])
        until(lambda: icon()["question"] is None)

    service.set("Camera", "s", "on")
    choose("Turn InkDock off")
    check("nothing to ask", True, until(lambda: asked() == ["off"]))
    check("the toolbar goes, the icon stays", True, until(is_gone) and shows("inkdock-off-symbolic", "turned off"))
    write("status", "Camera: on\nMicrophone: on\nTurnedOff: \n")
    service.stop()
    pump(0.3)
    items = icon()["items"]
    works = [i for i in items if items[i]["enabled"]]
    check(
        "what works while off",
        ["PDF", "Sketch", "Start Markup", "Show number pad", "Lower screen: On", "Turn InkDock on", "Settings", VERSION_LINE],
        [i for i in works if "turned off" not in i],
    )
    near_icon("icon-off")
    arrange(without_lower(DESK))
    arrange(DESK)
    pump(0.3)
    check("no toolbar when the screen returns", True, is_gone())
    choose("Turn InkDock on")
    check("turns on", True, until(lambda: asked() == ["on"]))
    service.start()
    check("everything is back", True, until(is_in_place) and shows("inkdock-symbolic", "is running"))

    service.set("Camera", "s", "off")
    service.set("Microphone", "s", "off")
    service.set("TurnedOff", "as", ["camera", "microphone"])
    choose("Turn InkDock off")
    until(lambda: icon()["question"] is not None)
    pump(0.3)
    x, y, w, h = map(int, desk()["areas"][MAIN]["screen"])
    if os.environ.get("INKDOCK_UI_SHOTS"):
        probe("Area", "(s(iiii))", f"{os.environ['INKDOCK_UI_SHOTS']}/icon-question.png", (x, y, w, h))
    x, y, w, h = icon()["question"]["buttons"]["Leave off"]
    sx, sy, sw, sh = desk()["areas"][MAIN]["screen"]
    check("on the screen with the icon", True, sx <= x and x + w <= sx + sw and sy <= y and y + h <= sy + sh)
    check("names both", True, "The camera and microphone are off" in icon()["question"]["texts"])
    answer("Cancel")
    pump(0.3)
    check("cancel changes nothing", ([], True), (asked(), is_in_place()))
    write("fail", "The camera could not be turned on")
    choose("Turn InkDock off")
    answer("Turn on")
    check("a failure stops it", True, until(lambda: "could not be turned on" in desk()["notice"]) and is_in_place())
    os.remove(f"{HOME}/fail")
    asked()
    choose("Turn InkDock off")
    answer("Turn on")
    check("turns both on, then InkDock off", True, until(lambda: os.path.islink(LINK) is False))
    check("in that order", ["camera on", "mic on", "off"], asked())
    subprocess.run([f"{HOME}/.local/bin/inkdock", "on"], check=True)
    check("follows a change in a terminal", True, until(is_in_place))
    asked()
    write("status", "Camera: off\nMicrophone: off\nTurnedOff: camera, microphone\n")
    choose("Turn InkDock off")
    answer("Leave off")
    check("leaves them off", True, until(lambda: asked() == ["off"]))
    service.stop()
    check("and says so", True, shows("inkdock-off-symbolic", "Camera still off", "Microphone still off"))
    probe("Enable", "(b)", False)
    until(lambda: not icon()["isThere"])
    probe("Enable", "(b)", True)
    check("still off after a new login", True, shows("inkdock-off-symbolic", "turned off") and is_gone())


# The longest one, and one that is not about this computer.
REASONS = [
    "InkDock can't check the state of the lower screen, usually because Secure Boot is on. It leaves the screen alone. Everything else still works.",
    "The lower screen can't be switched with this Linux version. Update to 7.3.4 or newer.",
]
OTHER_MODEL = "InkDock switches the lower screen and changes its brightness only on the ASUS UX8402VV. For the main screen, use the brightness in GNOME's own menu. Everything else can still be used."


def no_switch(service):
    """The lower screen can't be switched. That is no problem, and all else works."""
    settings = inkdock_settings()
    service.set("Camera", "s", "on")
    others = ["sign", "sketch", "number-pad", "camera", "mic", "brightness"]

    def places():
        return [part(n)["rect"] for n in others]

    def has_screen():
        return part("screen").get("shown", False)

    def lines():
        return [i for i in icon()["items"] if "ower screen" in i]

    usual = places()
    for reason in REASONS:
        service.set("ScreenReason", "s", reason)
        check("no Screen button", True, until(lambda: not has_screen()))
        check("the others stay where they are", usual, places())
        check("the toolbar gives no reason", False, any(reason in (p.get("text") or "") for p in bar()["parts"].values()))
        check("the icon is the usual one", True, shows("inkdock-symbolic", "InkDock is running"))
        menu(True)
        check("the menu has the reason in place of the switch", [reason], lines())
        x, y, w, h = icon()["items"][reason]["rect"]
        check("all of it, in several lines", True, h > 45 and w < 700)
        near_icon("menu-no-switch", 640)
        service.asked.clear()
        mouse_click((x, y, w, h))
        pump(0.1)
        check("a click on it does nothing", [], service.asked)
        menu(False)
        picture("toolbar-no-switch")

    # Where the button was.
    service.asked.clear()
    x, y, w, h = part("toolbar")["rect"]
    touch(x + w / 4, y + h - 50)
    check("nothing is left in its place", [], service.asked)
    for name, request in (("mic", "SetMicrophone"), ("camera", "SetCamera")):
        service.asked.clear()
        tap(name)
        check(f"{name} still works", True, until(lambda: service.asked == [(request, False)]))
    service.asked.clear()
    x, y, w, h = part("brightness")["rect"]
    touch(x + w * 0.4, y + h / 2, (x + w * 0.9, y + h / 2))
    check("so does the slider", True, until(lambda: service.asked and service.asked[-1][1] > 80))
    # As the service says it without the root commands of install.sh, see
    # without_root in tests/service.sh.
    service.set("ScreenReason", "s", "InkDock's screen helper is not installed. Run install.sh")
    pump(0.3)
    service.asked.clear()
    touch(x + w * 0.9, y + h / 2, (x + w * 0.4, y + h / 2))
    check("also without the helper", True, until(lambda: service.asked and service.asked[-1][0] == "SetBrightness" and service.asked[-1][1] < 80) and not has_screen())
    tap("number-pad")
    check("and the number pad", True, until(lambda: part("pad").get("shown", False)))
    tap("number-pad")

    settings.set_string("side", "right")
    Gio.Settings.sync()
    check("the same on the right", True, until(lambda: is_in_place("right")) and not has_screen())
    settings.set_strv("hidden-buttons", ["sign"])
    Gio.Settings.sync()
    pump(0.3)
    check("and when other buttons are hidden", (False, False), (has_screen(), part("sign").get("shown", False)))

    # Without the service the last answer still counts.
    write("status", f"Camera: on\nMicrophone: on\nScreenPower: on\nScreenReason: {REASONS[0]}\nTurnedOff: \n")
    service.stop()
    until(lambda: not part("mic")["enabled"])
    pump(0.3)
    check("no button while the service is away", False, has_screen())
    menu(True)
    check("the command gives the reason", [REASONS[0]], lines())
    menu(False)
    service.start()

    # The user's own choice stays when the reason has gone.
    service.set("ScreenReason", "s", "")
    check("the button is back without a reason", True, until(has_screen))
    settings.set_strv("hidden-buttons", ["screen"])
    Gio.Settings.sync()
    check("unless the user hides it", True, until(lambda: not has_screen()))
    menu(True)
    check("the switch is back in the menu", ["Lower screen: On"], lines())
    menu(False)

    # Another laptop: no known lower screen, so there is no toolbar.
    service.set("ScreenReason", "s", REASONS[0])
    service.set("ScreenPower", "s", "unknown")
    arrange(without_lower(DESK))
    until(is_gone)
    menu(True)
    missing = "There is no toolbar, because InkDock does not find the lower screen. In Settings you can put it on the main screen."
    check("the menu says why there is no toolbar", (True, []), (missing in icon()["items"], [i for i in icon()["items"] if i.endswith("e toolbar")]))
    check("the rest is there", True, all(i in icon()["items"] for i in ("PDF", "Sketch", "Show number pad", "Camera: Off", "Microphone: Off")))
    check("and the icon is the usual one", True, shows("inkdock-symbolic", "InkDock is running"))
    menu(False)
    choose("Show number pad")
    x, y, w, h = desk()["areas"][MAIN]["screen"]
    check("the number pad opens on the main screen", True, until(lambda: part("pad").get("shown", False)) and x <= part("pad")["rect"][0] < x + w and y <= part("pad")["rect"][1] < y + h)
    choose("Hide number pad")
    arrange(DESK)
    until(is_in_place)
    service.set("ScreenPower", "s", "on")
    pump(0.2)

    # A screen that goes dark by itself can't come back with a key.
    service.set("ScreenReason", "s", REASONS[0])
    service.set("ScreenPower", "s", "off")
    check("no wrong promise about Super+F8", True, until(lambda: "Screen off" in desk()["notice"]) and "Super+F8" not in desk()["notice"])


def pens():
    """The Pens group of the Settings window, in a window of its own."""
    asked()

    def group(name):
        log = open(f"{HOME}/pens.log", "w+")
        return subprocess.Popen(["gjs", "-m", "tests/toolbar/pens.js", name], stdout=log, stderr=log), log

    def lines(run):
        code = run[0].wait(15)
        run[1].seek(0)
        return code, run[1].read()

    for name, fail, wanted in (
        ("known", None, ["pens"]),
        ("cancel", None, ["pens"]),
        ("reset", None, ["pens", "pens reset --yes"]),
        ("unknown", "InkDock does not recognize the pens or screens of this computer.", ["pens"]),
    ):
        if fail:
            write("fail", fail)
        code, said = lines(group(name))
        print(said)
        check(f"Settings, pens, {name}", True, code == 0 and "FAIL" not in said and "ok" in said)
        check("runs only this", wanted, asked())
    os.remove(f"{HOME}/fail")


class SettingsWindow:
    """The real Settings window, in a program of its own."""

    def __init__(self):
        folder = f"{os.environ['XDG_DATA_HOME']}/gnome-shell/extensions/inkdock@inkdock.org"
        self.log = open(f"{HOME}/settings.log", "w+")
        self.run = subprocess.Popen(["gjs", "-m", "tests/toolbar/settings.js", folder], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.log, text=True, env={**os.environ, "GI_TYPELIB_PATH": "/usr/lib64/gnome-shell/girepository-1.0", "LD_LIBRARY_PATH": "/usr/lib64/gnome-shell"})

    def rows(self):
        """All rows that can be seen, by title."""
        self.run.stdin.write("rows\n")
        self.run.stdin.flush()
        line = self.run.stdout.readline()
        if not line:
            self.log.seek(0)
            raise RuntimeError(self.log.read())
        now = json.loads(line)
        self.written = now["written"]
        return {row["title"]: row for row in now["rows"]}

    def close(self):
        """Gives what it complained about."""
        self.run.stdin.close()
        self.run.wait(10)
        self.log.seek(0)
        return [line for line in self.log.read().split("\n") if "CRITICAL" in line or "Error" in line]


def stored_settings(settings):
    """Everything that was ever chosen, and nothing of what is only the default."""
    Gio.Settings.sync()
    keys = settings.props.settings_schema.list_keys()
    return {k: v.print_(False) for k in sorted(keys) if (v := settings.get_user_value(k)) is not None}


def update(service):
    """The first start after an update from 1763172, and Settings with all rows."""
    settings = inkdock_settings()
    lines = open("tests/toolbar/settings-1763172.ini", encoding="utf-8").read().split("\n")[1:-1]
    saved = {k: GLib.Variant.parse(None, v, None, None).print_(False) for k, v in (line.split("=", 1) for line in lines)}
    colors = f"{os.environ['XDG_CONFIG_HOME']}/inkdock/sketch-colors.ini"
    own = open(colors, encoding="utf-8").read()
    check("all that was saved is there", saved, stored_settings(settings))

    until(lambda: part("markup").get("shown"))
    now = bar()["parts"]
    order = sorted((n for n in ("markup", "sign", "sketch", "number-pad", "camera", "mic", "screen")), key=lambda n: (now[n]["rect"][1], now[n]["rect"][0]))
    check("the buttons are where they were", ["markup", "sign", "sketch", "number-pad", "camera", "mic", "screen"], order)
    check("the button color", "#8ab4f0", now["sign"]["back"][:7])
    check("the background is completely see-through", "00", now["toolbar-look"]["back"][7:9])
    check("the toolbar is still on the lower screen", True, is_in_place())
    tap("markup")
    until(lambda: "custom-d6336c" in panel())
    now = panel()
    check("Markup starts at once, with the color and width that were chosen", (True, True), (now["color-1c5fd6"]["back"] != now["color-e01b24"]["back"], now["thick"]["back"] != now["thin"]["back"]))
    check("the eight colors", ["8a3ffc", "0f8f8f", "e07a1f", "d6336c", "0b3d78", "ffffff", "bae0ff", "7a4a21"], [n[7:] for n in now if n.startswith("custom-")])
    tap("markup-end")
    until(lambda: not panel())

    window = SettingsWindow()
    rows = window.rows()
    wanted = {
        "Show the toolbar": True,
        "Toolbar on": "Lower screen",
        "Toolbar side": "Left",
        "Theme": "Custom",
        "Auto-hide toolbar": False,
        "Start from": "Light",
        "Background color": "rgb(32,80,129)",
        "Button color": "rgb(138,180,240)",
        "Height": "Low",
        "Roundness": "Very round",
        "Background transparency": "Completely see-through",
        **{name: True for name in ("PDF", "Sketch", "Number pad", "Markup", "Camera", "Mic", "Brightness", "Screen")},
        "7 8 9 on top": True,
        "Number size": "Large",
        "Number pad size": "Large",
        "Show the icon in the top bar": True,
        "Sketch: starting color": "Green",
        "Sketch: starting width": "Thin",
        "Markup: starting color": "Blue",
        "Markup: starting width": "Thick",
        "Markup: always ask for the screen": False,
        "PDF: starting color": "Red",
        "PDF: starting width": "Thin",
    }
    check("Settings has every row, each with its value", wanted, {t: rows.get(t, {}).get("value") for t in wanted})
    check("to look at Settings changes nothing", saved, stored_settings(settings))

    # Many at once and from elsewhere, as "Reset" or a second window does it. An
    # open window that writes back what it shows would bring back old ones.
    first = dict(
        theme="raised-light", side="right", toolbar_screen="main", custom_start="dark", custom_background="#102030", custom_button="#ffffff", custom_height="high",
        custom_roundness="square", custom_transparency="very", markup_color="green", markup_width="medium", sketch_color="red", sketch_width="medium", pdf_color="yellow", pdf_width="thick",
        number_size="very-large", pad_size="normal",
    )
    second = dict(
        theme="custom", side="left", toolbar_screen="lower", custom_start="raised-dark", custom_background="#405060", custom_button="#000000", custom_height="medium",
        custom_roundness="slight", custom_transparency="slight", markup_color="red", markup_width="thin", sketch_color="blue", sketch_width="thick", pdf_color="black", pdf_width="medium",
        number_size="normal", pad_size="large",
    )
    switches = ("auto-hide", "auto-hide-main", "markup-ask", "pad-high-first", "show-icon")
    for turn, values in enumerate((first, second, first, second)):
        for key, value in values.items():
            settings.set_string(key.replace("_", "-"), value)
        for key in switches:
            settings.set_boolean(key, turn % 2 == 0)
        settings.set_strv("hidden-buttons", ["mic"] if turn % 2 else ["sign"])
        after = stored_settings(settings)
        rows = window.rows()
        pump(0.6)
        window.rows()
        pump(0.2)
        check(f"an open window writes no old value back, {turn + 1}", after, stored_settings(settings))
        # Saved as "sign", from before the button was called PDF.
        check(f"the button that is hidden, {turn + 1}", (bool(turn % 2), not turn % 2), (window.rows()["PDF"]["value"], window.rows()["Mic"]["value"]))
        check("and on the toolbar", True, until(lambda: bool(part("sign").get("shown")) == bool(turn % 2), 2))
    rows = window.rows()
    check("and shows the new ones", ("Lower screen", "Red", "Thin", "Slightly see-through", False), tuple(rows[t]["value"] for t in ("Toolbar on", "Markup: starting color", "Markup: starting width", "Background transparency", "Mic")))
    for key in settings.props.settings_schema.list_keys():
        settings.reset(key)
    pump(0.6)
    window.rows()
    pump(0.2)
    check("back to the defaults nothing is written either", {}, stored_settings(settings))
    check("the window itself has written nothing", [], window.written)
    check("Settings has nothing to complain about", [], window.close())
    check("the eight colors are still in their file", own, open(colors, encoding="utf-8").read())


def update_beta1(service):
    """The first start after an update from the public beta 1, with what somebody chose there."""
    settings = inkdock_settings()
    lines = open("tests/toolbar/settings-beta1.ini", encoding="utf-8").read().split("\n")[1:-1]
    saved = {k: GLib.Variant.parse(None, v, None, None).print_(False) for k, v in (line.split("=", 1) for line in lines)}
    check("all that was saved is there", saved, stored_settings(settings))
    window = SettingsWindow()
    rows = window.rows()
    wanted = {
        "Toolbar on": "Lower screen",
        "Toolbar side": "Right",
        "Auto-hide toolbar": True,
        "7 8 9 on top": True,
        # New ones, each as it is for everybody at first.
        "Theme": "Glass dark",
        "Number size": "Normal",
        "Number pad size": "Normal",
        "Microphone key mutes all microphones": False,
        "PDF": True,
        "Markup": False,
        "Mic": False,
    }
    check("Settings has the old choices, and the new rows at their defaults", wanted, {t: rows.get(t, {}).get("value") for t in wanted})
    check("Settings has nothing to complain about", [], window.close())
    settings.set_boolean("auto-hide", False)
    check("the toolbar is at the right edge of the lower screen", True, until(lambda: is_in_place("right")))
    now = bar()["parts"]
    shown = [n for n in ("sign", "sketch", "number-pad", "markup", "camera", "mic", "screen") if now.get(n, {}).get("shown")]
    check("no new button came, and the hidden one stays hidden", ["sign", "sketch", "number-pad", "camera", "screen"], shown)
    tap("number-pad")
    until(lambda: part("pad").get("shown"))
    x, y = desk()["areas"][LOWER]["screen"][:2]
    check("the number pad is where it was", [x + 700, y + 100], [round(v) for v in part("pad")["rect"][:2]])
    settings.set_boolean("auto-hide", True)
    check("nothing else was written", saved, stored_settings(settings))


def unused_color(service):
    """Without a background its color has no effect, so Settings grays it out."""
    settings = inkdock_settings()
    # Custom was chosen before, or it would start anew from the theme in use.
    choose_values(settings, custom_start="light")
    custom_values(settings, "#205081", "#8ab4f0", transparency="complete")
    saved = stored_settings(settings)
    window = SettingsWindow()

    def row(title="Background color"):
        found = window.rows().get(title)
        return found and (found["enabled"], found["subtitle"], found["value"])

    color, button = "rgb(32,80,129)", "rgb(138,180,240)"
    why = "Not used, because there is no background"
    pump(0.5)
    check("completely see-through: gray, with the reason, and the color is still there", (False, why, color), row())
    check("the button color is not", (True, "", button), row("Button color"))
    check("nor the choice itself", (True, "", "Completely see-through"), row("Background transparency"))
    picture("settings-unused-color")
    for value in ("solid", "slight", "very"):
        choose_values(settings, custom_transparency=value)
        pump(0.2)
        check(f"{value}: it can be chosen, and is the one from before", (True, "", color), row())
        choose_values(settings, custom_transparency="complete")
        pump(0.2)
        check(f"and gray again after {value}", (False, why, color), row())
    choose_values(settings, theme="light")
    pump(0.2)
    check("a ready-made theme has no such row", None, row())
    choose_values(settings, theme="custom")
    pump(0.2)
    check("Custom has it as before", (False, why, color), row())
    check("nothing else was stored", saved, stored_settings(settings))
    check("the window itself has written nothing", [], window.written)
    check("and has nothing to complain about", [], window.close())


def panel():
    """The buttons of Markup that can be seen, by their names."""
    return {n.removeprefix("markup-"): p for n, p in bar()["parts"].items() if n.startswith("markup-") and p["shown"] and "back" in p}


def stay_on_main():
    """These sessions have another screen, so Markup would ask."""
    settings = inkdock_settings()
    settings.set_boolean("markup-ask", False)
    settings.set_string("markup-screen", "main")
    Gio.Settings.sync()


def markup(service):
    """Markup from the toolbar, the menu and Settings. What the pen does is in
    tests/draw.sh."""
    settings = inkdock_settings()
    usual = ("sign", "sketch", "number-pad", "camera", "mic", "brightness", "screen")
    rects = {n: part(n)["rect"] for n in usual}

    def put(key, value):
        settings.set_value(key, value if isinstance(value, GLib.Variant) else GLib.Variant("s", value))
        Gio.Settings.sync()
        pump(0.3)

    def is_on():
        return part("markup").get("text") == "Markup, On"

    def says():
        menu(True)
        found = [t for t in icon()["items"] if "Markup" in t]
        menu(False)
        return found

    stay_on_main()
    check("the button is off until it is chosen", False, part("markup").get("shown", False))
    check("the menu has it all the same", ["Start Markup"], says())
    put("chosen-buttons", GLib.Variant("as", ["markup"]))
    check("chosen in Settings", (True, "Markup"), (part("markup")["shown"], part("markup")["text"]))
    check("the first three stay where they were", [rects[n] for n in usual[:3]], [part(n)["rect"] for n in usual[:3]])
    x, y, w, h = part("toolbar")["rect"]
    last = part("screen")["rect"]
    check("everything still fits", True, last[1] + last[3] <= y + h)
    picture("markup-off")
    probe("Dock", "(i)", 1)
    pump(0.3)
    before = desk()
    tap("markup")
    check("one tap starts it, and the button shows it", True, until(is_on))
    at = panel()["panel"]["rect"]
    check("the panel is on the lower screen", True, inside_lower(at))
    check("beside the toolbar", False, overlaps(at, part("toolbar")["rect"]))
    check("without touching it", True, at[0] >= WIDTH + 12 + desk()["areas"][LOWER]["screen"][0])
    sizes = {n: p["rect"][2:] for n, p in panel().items() if n not in ("panel", "move", "hint")}
    print("note  buttons of the panel:", sizes)
    probe("Dock", "(i)", 110)
    check("above a high dock it is not cut", True, until(lambda: sum(panel()["panel"]["rect"][1::2]) <= sum(desk()["areas"][LOWER]["screen"][1::2]) - 110) and inside_lower(panel()["panel"]["rect"]))
    probe("Dock", "(i)", 1)
    until(lambda: panel()["panel"]["rect"] == at)
    check("the menu ends it", ["End Markup"], says())
    back = {n: p["back"] for n, p in panel().items() if "back" in p}
    check("it starts with thin and red", (True, True), tuple(back[n] != back["thick"] for n in ("thin", "color-e01b24")))
    check("and nothing else", 1, len({back[n] for n in back if n.startswith("color-") and n != "color-e01b24"} | {back["medium"]}))
    picture("markup-on")
    lower_picture("markup-panel")
    tap("number-pad")
    until(lambda: part("pad").get("shown"))
    pump(0.3)
    key = part("key-5")["rect"][2:]
    check(f"every button of the panel is at least as large as a key, {key}", {}, {n: s for n, s in sizes.items() if s[0] < key[0] or s[1] < key[1]})
    check("the number pad and the panel are beside each other", False, overlaps(part("pad")["rect"], panel()["panel"]["rect"]))
    lower_picture("markup-and-number-pad")
    tap("pad-close")
    x, y, w, h = desk()["areas"][LOWER]["screen"]
    at = panel()["panel"]["rect"]
    dock = y + h - at[1] - at[3] + 20
    probe("Dock", "(i)", dock)
    check("a dock that appears is not covered", True, until(lambda: sum(panel()["panel"]["rect"][1::2]) <= y + h - dock))
    probe("Dock", "(i)", 1)
    check("and when it goes the panel is where it was", True, until(lambda: panel()["panel"]["rect"] == at))
    for name in THEMES:
        put("theme", name)
        now = panel()
        words = [n for n in now if n not in ("panel", "move", "hint")]
        check(f"{name}: the panel can be read", [], [n for n in words if contrast(now[n]["color"], now[n]["back"]) < 4.5])
        check(f"{name}: what is in use looks different", True, now["thin"]["back"] != now["thick"]["back"] or now["thin"]["edge"] != now["thick"]["edge"])
        check(f"{name}: it matches the toolbar", part("sign")["back"], now["thick"]["back"])
        lower_picture(f"markup-{name}")
    put("theme", "outline")
    lower_picture("markup-outline")
    settings.reset("theme")
    Gio.Settings.sync()
    pump(0.3)
    tap("markup")
    check("one more tap ends it", True, until(lambda: part("markup")["text"] == "Markup"))
    check("and nothing is left behind", (before["actors"], before["tracked"], {}), (desk()["actors"], desk()["tracked"], panel()))

    def notice_place():
        """The number of the screen with the message about the microphone."""
        service.set("Microphone", "s", "on")
        until(lambda: part("mic")["text"] == "Mic, On")
        until(lambda: "Microphone" not in desk()["notice"], 8)
        service.set("Microphone", "s", "off")
        until(lambda: "Microphone off" in desk()["notice"])
        return next((i for i, text in enumerate(desk()["notice"].split("|")) if "Microphone off" in text), None)

    usual_place = notice_place()
    put("markup-ask", GLib.Variant("b", True))
    tap("markup")
    until(lambda: "screen-2" in panel())
    tap("markup-screen-2")
    until(is_on)
    over = notice_place()
    check(f"a message is not hidden under the copy: {usual_place}, {over}", True, None not in (over, usual_place) and over != usual_place)
    tap("markup")
    until(lambda: not panel())
    stay_on_main()

    put("markup-color", "blue")
    put("markup-width", "thick")
    choose("Start Markup")
    until(is_on)
    now = panel()
    check("the color and width from Settings", (True, True), (now["color-1c5fd6"]["back"] != now["color-e01b24"]["back"], now["thick"]["back"] != now["thin"]["back"]))
    service.stop()
    until(lambda: not part("mic")["enabled"])
    check("without the service it goes on", True, is_on())
    tap("markup-end")
    check("and its own button ends it", True, until(lambda: not is_on()))
    choose("Start Markup")
    check("without the service it starts", True, until(is_on))
    put("show-toolbar", GLib.Variant("b", False))
    until(is_gone)
    check("without the toolbar it goes on", True, "end" in panel())
    # Just after the start, the pen could be near, so a finger waits.
    pump(0.7)
    choose("End Markup")
    check("and the menu ends it", True, until(lambda: not panel()))
    put("show-toolbar", GLib.Variant("b", True))
    until(is_in_place)

    # Another screen is connected, so it asks.
    put("markup-ask", GLib.Variant("b", True))
    tap("markup")
    check("with another screen it asks first", (True, False), (until(lambda: "screen-2" in panel()), is_on()))
    check("the names of the screens", "Main screen", part("markup-screen-0")["text"])
    lower_picture("markup-screens")
    tap("markup")
    check("the button ends the asking", True, until(lambda: not panel()))
    check("nothing is left behind, asked", (before["actors"], before["tracked"]), (desk()["actors"], desk()["tracked"]))
    tap("markup")
    until(lambda: "screen-2" in panel())
    tap("markup-screen-2")
    check("two taps in all, and it is on", True, until(is_on))
    check("Settings has the screen", True, settings.get_string("markup-screen").startswith(OTHER))
    check("the buttons for the copy", True, {"zoom-in", "zoom-out", "zoom-whole", "zoom-all"} <= set(panel()))
    tap("markup")
    check("the button ends it there, too", True, until(lambda: not is_on()))
    put("markup-ask", GLib.Variant("b", False))
    tap("markup")
    check("without asking it is one tap", True, until(is_on) and "zoom-in" in panel())
    tap("markup")
    until(lambda: not panel())
    check("nothing is left behind, on another screen", (before["actors"], before["tracked"]), (desk()["actors"], desk()["tracked"]))
    stay_on_main()

    choose("Start Markup")
    until(is_on)
    arrange(without_lower(DESK))
    check("without the lower screen it ends", True, until(lambda: not panel()))
    arrange(DESK)
    until(is_in_place)
    check("and does not come back by itself", False, is_on())

    choose("Start Markup")
    until(is_on)
    probe("Enable", "(b)", False)
    until(lambda: not desk()["active"])
    check("InkDock is turned off meanwhile: all is gone", (0, {}), (bar()["count"], panel()))
    probe("Enable", "(b)", True)
    until(is_in_place)
    pump(0.3)
    check("turned on again, Markup is off", False, is_on())
    choose("Start Markup")
    until(is_on)
    subprocess.run(["gnome-extensions", "disable", "inkdock@inkdock.org"], check=True)
    check("the emergency command ends it", True, until(is_gone) and not panel())

    subprocess.run(["gnome-extensions", "enable", "inkdock@inkdock.org"], check=True)
    until(is_in_place)
    settings_window()
    settings.reset("chosen-buttons")


def together(service):
    """Markup beside everything else, in every theme, on buttons of any color."""
    settings = inkdock_settings()
    service.set("Camera", "s", "on")
    stay_on_main()
    settings.set_strv("chosen-buttons", ["markup"])
    Gio.Settings.sync()
    until(lambda: part("markup").get("shown"))
    folder = f"{os.environ['XDG_CONFIG_HOME']}/inkdock"
    os.makedirs(folder, exist_ok=True)
    with open(f"{folder}/sketch-colors.ini", "w", encoding="utf-8") as f:
        f.write("[colors]\nrecent=#8a3ffc;#0f8f8f;#e07a1f;#d6336c;#0b3d78;#ffffff;#bae0ff;#7a4a21\n")
    wallpaper("half")
    tap("markup")
    until(lambda: "custom-d6336c" in panel())
    tap("number-pad")
    until(lambda: part("pad").get("shown"))
    pump(0.3)
    check("beside the number pad, with eight colors of one's own", (False, True), (overlaps(part("pad")["rect"], panel()["panel"]["rect"]), inside_lower(panel()["panel"]["rect"])))

    def alpha(color):
        return int(color[7:9] or "ff", 16)

    place = panel()["panel"]["rect"]

    def look_at(what, is_glass=False):
        now = panel()
        key = part("key-5")["rect"][2:]
        check(f"{what}: as large as the keys", [], [n for n, p in now.items() if n not in ("panel", "move", "hint") and (p["rect"][2] < key[0] or p["rect"][3] < key[1])])
        check(f"{what}: the panel is where it was", place, now["panel"]["rect"])
        buttons = {n: p for n, p in now.items() if n not in ("panel", "move", "hint")}
        chosen, usual = buttons["thin"], buttons["thick"]
        check(f"{what}: the words can be read", [], [n for n, p in buttons.items() if n not in ("undo", "redo", "clear") and contrast(p["color"], p["back"]) < 4.5])
        check(f"{what}: like the toolbar", (part("sign")["back"], part("markup")["back"]), (usual["back"], chosen["back"]))
        check(f"{what}: all that is chosen looks the same", chosen["back"], buttons["color-e01b24"]["back"])
        check(f"{what}: and nothing else does", [], [n for n, p in buttons.items() if n not in ("thin", "color-e01b24") and p["back"] == chosen["back"]])
        if is_glass:
            check(f"{what}: solid buttons, see-through background", ([], True), ([n for n, p in buttons.items() if alpha(p["back"]) < 255], alpha(now["panel"]["back"]) < 255))
        return contrast(chosen["back"], usual["back"])

    for theme in THEMES + ["glass-dark", "outline"]:
        choose_values(settings, theme=theme)
        look_at(theme, theme == "glass-dark")
        lower_picture(f"all-{theme}")
    colors = {"blue": "#1a4fa3", "green": "#1f6b3a", "red": "#a32020", "white": "#ffffff", "black": "#000000", "light-blue": "#8ab4f0"}
    for name, button in colors.items():
        for clear in ("solid", "slight", "very"):
            custom_values(settings, "#c9b8dc" if name == "light-blue" else "#808088", button, "low", "round", clear)
            differs = look_at(f"{name}, {clear}", clear != "solid")
            check(f"{name}, {clear}: chosen is another brightness", True, differs >= 3)
            lower_picture(f"all-{name}-{clear}")
    tap("pad-close")
    choose_values(settings, theme="glass-dark")
    # With eight there would only be a message.
    with open(f"{folder}/sketch-colors.ini", "w", encoding="utf-8") as f:
        f.write("[colors]\nrecent=#8a3ffc;#0f8f8f;#e07a1f\n")
    until(lambda: "custom-d6336c" not in panel())
    pump(0.3)
    tap("markup-colors")
    pump(0.2)
    lower_picture("all-more-colors")
    tap("markup-colors-back")

    def sketch_pad():
        return next((t for t in probe("Stack")[0] if t.startswith("Sketch pad")), None)

    tap("sketch")
    check("the sketch pad opens beside Markup", True, until(sketch_pad, 10))
    pump(0.7)
    lower_picture("all-with-sketch-pad")
    at = panel()["panel"]["rect"]
    check("the panel is on the lower screen, not over the toolbar", (True, False), (inside_lower(at), overlaps(at, part("toolbar")["rect"])))
    before = panel()["thick"]["back"]
    tap("markup-thick")
    check("its buttons work above the sketch pad", True, until(lambda: panel()["thick"]["back"] != before))
    tap("markup-fold")
    check("folded it leaves room for the sketch pad", True, until(lambda: panel()["panel"]["rect"][3] < 110))
    tap("markup")
    check("Markup ends, the sketch pad stays", (True, True), (until(lambda: part("markup")["text"] == "Markup"), sketch_pad() is not None))
    settings.reset("theme")


def settings_window():
    choose("Settings")
    until(lambda: "InkDock" in desk()["focus"], 10)
    pump(1)
    probe("Move", "(sii)", desk()["focus"], 960, 432)
    pump(0.3)
    settings = inkdock_settings()
    for key in ("hidden-buttons", "chosen-buttons", "markup-color", "markup-width", "markup-ask", "markup-screen"):
        settings.reset(key)
    check("Markup starts with red and thin", ("red", "thin"), (settings.get_string("markup-color"), settings.get_string("markup-width")))
    Gio.Settings.sync()
    pump(1)
    kept = [settings.get_user_value(key) for key in ("markup-color", "markup-width")]
    check("the open window only shows a change, and writes nothing back", [None, None], kept)
    check("Markup asks for the screen", True, settings.get_boolean("markup-ask"))
    for i in range(4):
        if i == 1:
            # Up by the row "Toolbar on", so that the switch is where it is tapped.
            probe("Move", "(sii)", desk()["focus"], 960, 377)
            pump(0.3)
            for wanted in (["markup"], []):
                touch(1490, 906)
                pump(0.5)
                check(f"one tap on the switch of Markup: {wanted}", (wanted, []), tuple(settings.get_strv(k) for k in ("chosen-buttons", "hidden-buttons")))
        area_picture(f"markup-settings-{i}", 940, 412, 680, 616)
        probe("Mouse", "(sdd)", "move", 1280, 700)
        probe("Scroll", "(d)", 8)
        pump(0.4)


def untested():
    """A GNOME that Markup was not tested with. tests/toolbar.sh makes it so."""
    settings = inkdock_settings()
    settings.set_strv("chosen-buttons", ["markup"])
    Gio.Settings.sync()
    until(lambda: part("markup").get("shown"))
    check("the button can't be used", ("Markup, Not available", False), (part("markup")["text"], part("markup")["enabled"]))
    menu(True)
    lines = [t for t in icon()["items"] if "Markup" in t]
    menu(False)
    check("the menu says why", ["Markup is off. It was not tested with GNOME 51 yet."], lines)
    check("everything else works", True, part("mic")["enabled"] and part("sign")["enabled"])
    tap("number-pad")
    check("the number pad too", True, until(lambda: part("pad").get("shown")))


LINK = f"{HOME}/config/systemd/user/graphical-session.target.wants/inkdock.service"


def plain_desktop():
    for schema, key, value in [
        ("background", "picture-options", "none"),  # The wallpaper is not ours.
        ("background", "primary-color", "#44546a"),
        ("notifications", "show-banners", "false"),
    ]:
        subprocess.run(["gsettings", "set", f"org.gnome.desktop.{schema}", key, value], check=True)


def pictures(service):
    """The pictures for the README. Not a test. Everything in them is made up:
    INKDOCK_UI_SHOTS=$PWD/docs/images tests/toolbar.sh pictures"""
    folder = os.environ["INKDOCK_UI_SHOTS"]
    plain_desktop()
    # As large as the two screens of the laptop.
    arrange({MAIN: (0, 0, 1.0), LOWER: (0, 1200, 1.5)})
    until(lambda: OTHER not in desk()["areas"] and is_in_place())
    service.set("Camera", "s", "on")
    service.set("ScreenBrightness", "u", 70)
    stay_on_main()
    inkdock_settings().set_strv("chosen-buttons", ["markup"])
    Gio.Settings.sync()
    until(lambda: part("markup").get("shown"))

    def save(name, x, y, w, h, to=folder):
        pump(1)
        file = f"{to}/{name}.png"
        probe("Area", "(s(iiii))", file, (int(x), int(y), int(w), int(h)))
        # Written again, because GNOME puts the time and more into the file.
        shot = GdkPixbuf.Pixbuf.new_from_file(file)
        if shot.get_width() > 1600:
            height = round(shot.get_height() * 1600 / shot.get_width())
            shot = shot.scale_simple(1600, height, GdkPixbuf.InterpType.HYPER)
        shot.savev(file, "png", [], [])
        return file

    def save_both(name):
        """Both screens, one above the other. Without a gap and their names they
        would look like one tall screen."""
        own = os.environ["TMPDIR"]
        shots = []
        for title, screen in (("Main screen", MAIN), ("Lower screen", LOWER)):
            file = save(screen, *desk()["areas"][screen]["screen"], to=own)
            shots.append((title, cairo.ImageSurface.create_from_png(file)))
        around, frame, above, gap = 40, 4, 70, 90
        wide = shots[0][1].get_width() + 2 * (around + frame)
        high = 2 * around + gap + sum(above + 2 * frame + s.get_height() for _, s in shots)
        whole = cairo.ImageSurface(cairo.FORMAT_RGB24, wide, high)
        page = cairo.Context(whole)
        page.set_source_rgb(0.965, 0.973, 0.98)
        page.paint()
        page.select_font_face("sans-serif", cairo.FONT_SLANT_NORMAL, cairo.FONT_WEIGHT_BOLD)
        page.set_font_size(64)
        y = around
        for title, shot in shots:
            w, h = shot.get_width(), shot.get_height()
            page.set_source_rgb(0.12, 0.14, 0.16)
            page.move_to(around, y + above - 25)
            page.show_text(title)
            page.rectangle(around, y + above, w + 2 * frame, h + 2 * frame)
            page.fill()
            page.set_source_surface(shot, around + frame, y + above + frame)
            page.paint()
            y += above + 2 * frame + h + gap
        whole.write_to_png(f"{folder}/{name}.png")

    def mouse(points):
        probe("Mouse", "(sdd)", "move", *points[0])
        pump(0.05)
        probe("Mouse", "(sdd)", "down", 0, 0)
        for point in points[1:]:
            probe("Mouse", "(sdd)", "move", *point)
            pump(0.012)
        probe("Mouse", "(sdd)", "up", 0, 0)
        pump(0.15)

    def line(*corners):
        """Straight lines, in small steps like a hand's."""
        points = [corners[0]]
        for (x0, y0), (x1, y1) in zip(corners, corners[1:]):
            points += [(x0 + (x1 - x0) * i / 12, y0 + (y1 - y0) * i / 12) for i in range(1, 13)]
        mouse(points)

    x0, y0, w0, h0 = desk()["areas"][LOWER]["screen"]

    # Signing: the page on the main screen, the box on the lower one.
    file = f"{HOME}/sample.pdf"
    page = cairo.Context(cairo.PDFSurface(file, 595, 842))
    for y, size, text in [
        (90, 22, "Garden club: tool loan"),
        (130, 12, "Tool: wheelbarrow, green"),
        (150, 12, "From Saturday to Sunday"),
        (190, 12, "I bring it back clean and dry."),
        (290, 10, "Signature"),
    ]:
        page.move_to(70, y)
        page.set_font_size(size)
        page.show_text(text)
    page.set_line_width(0.7)
    page.move_to(70, 275)
    page.line_to(300, 275)
    page.stroke()
    page.get_target().finish()
    with open(f"{os.environ['XDG_DATA_HOME']}/dbus-1/services/org.inkdock.Sign.service") as f:
        program = next(t for t in f.read().split() if t.startswith("Exec=")).removeprefix("Exec=")
    app = subprocess.Popen([program, file])
    until(lambda: "sample.pdf" in desk()["focus"], 10)
    # The buttons of its bar, see `redline_narrow` in tests/ui.sh.
    wx, wy, ww, wh = probe("Frame", "(s)", "sample.pdf")[0]
    scale = (ww - 24) / 595
    button = lambda at: mouse([(wx + at, wy + wh - 33)] * 2)
    on_page = lambda x, y: (wx + 12 + x * scale, wy + 78 + y * scale)
    button(183)
    mouse([on_page(68, 126), on_page(210, 126)])
    button(84)
    mouse([on_page(70 + 2 * i, 157 + 1.5 * math.sin(i / 3)) for i in range(70)])
    button(28)
    pump(1)
    mouse([(700, 600), (700, 600)])
    pump(1)
    loops = [i / 60 for i in range(361)]
    mouse(
        [
            (620 + 95 * t + 45 * math.sin(6 * t), y0 + 275 - 60 * math.cos(6 * t) * (1 - t / 8))
            for t in loops
        ]
    )
    save_both("signing")
    app.kill()
    until(lambda: "sample.pdf" not in str(probe("Stack")[0]))

    # The sketch pad, with a house. Two of one's own colors are used.
    own = f"{os.environ['XDG_CONFIG_HOME']}/inkdock"
    os.makedirs(own, exist_ok=True)
    with open(f"{own}/sketch-colors.ini", "w") as f:
        f.write("[colors]\nrecent=#e07a1f;#7a3fb0;#0f8f8f;#d6336c\n")
    tap("sketch")
    until(lambda: desk()["focus"].startswith("Sketch pad"), 10)
    pump(1)
    shot = GdkPixbuf.Pixbuf.new_from_file(save("find", x0, y0, w0, h0, to=os.environ["TMPDIR"]))

    def own_color(color):
        """Draws with it from now on. It is found by its dot."""
        wanted = bytes.fromhex(color)
        data, step, n = shot.get_pixels(), shot.get_rowstride(), shot.get_n_channels()
        found = [(x, y) for y in range(0, shot.get_height(), 4) for x in range(1000, 1600, 4) if data[y * step + x * n : y * step + x * n + 3] == wanted]
        x, y = found[len(found) // 2]
        spot = (x0 + x * w0 / 1600, y0 + y * w0 / 1600)
        mouse([spot, spot])
        pump(0.5)

    x, y = x0 + 500, y0 + 460
    line((x, y), (x, y - 160), (x + 220, y - 160), (x + 220, y), (x, y))
    line((x + 85, y), (x + 85, y - 90), (x + 135, y - 90), (x + 135, y))
    line((x - 150, y + 1), (x + 520, y + 1))
    line((x + 400, y), (x + 400, y - 110))
    own_color("e07a1f")
    line((x - 30, y - 150), (x + 110, y - 270), (x + 250, y - 150))
    own_color("0f8f8f")
    round_ = [i / 6 for i in range(39)]
    mouse([(x + 400 + 60 * math.cos(t), y - 165 + 60 * math.sin(t)) for t in round_])
    save("sketch-pad", x0, y0, w0, h0)
    subprocess.run(["pkill", "-x", "inkdock-sign"], check=False)
    until(lambda: not any(t.startswith("Sketch pad") for t in probe("Stack")[0]))

    tap("number-pad")
    until(lambda: part("pad").get("shown", False))
    save("number-pad", x0, y0, w0, h0)
    tap("number-pad")

    menu(True)
    save_both("toolbar-and-menu")
    menu(False)

    choose("Settings")
    until(lambda: "InkDock" in desk()["focus"], 10)
    pump(1)
    probe("Move", "(sii)", desk()["focus"], 640, 120)
    # Higher, and down to where both the screen and all of the small toolbar are
    # in view.
    x, y, w, h = probe("Frame", "(s)", desk()["focus"])[0]
    for what, down in (("move", 0), ("down", 0), ("move", 60), ("move", 170), ("up", 0)):
        probe("Mouse", "(sdd)", what, x + w / 2, y + h + 2 + down)
        pump(0.2)
    probe("Mouse", "(sdd)", "move", 960, 400)
    probe("Scroll", "(d)", 1)
    pump(0.8)
    save("settings", 600, 80, 720, 826)


def main_now(side="left"):
    """The toolbar on the main screen: its rectangle, the screen, and what is free."""
    area = desk()["areas"][MAIN]
    return part("toolbar").get("rect"), area["screen"], area["free"]


BAR = 208


def is_on_main(side="left", dock=0, top=True, is_reserved=False, width=BAR):
    """It is there once, on the main screen, between the top bar, the docks and the edges."""
    toolbar = bar()
    if toolbar["count"] != 1 or not toolbar["shown"]:
        return False
    rect, (x, y, w, h), free = main_now()
    # The actor of one that is always there also has the part under a dock.
    at = x + dock if side == "left" else x + w - dock - width
    if is_reserved:
        at, width = (x, width + dock) if side == "left" else (at, width + dock)
    above = free[1] - y
    return (above > 0) == top and rect == [at, y + above, width, h - above]


def main_settings(**values):
    settings = inkdock_settings()
    for key, value in values.items():
        settings.set_value(key.replace("_", "-"), GLib.Variant("b" if isinstance(value, bool) else "s", value))
    Gio.Settings.sync()
    pump(0.3)
    return settings


def second_row(x, y, is_open=False):
    """Chooses the second entry in the list of the second row of Settings."""
    if not is_open:
        choose("Settings")
        until(lambda: "InkDock" in desk()["focus"], 10)
        pump(1)
    probe("Move", "(sii)", desk()["focus"], x, y)
    pump(0.3)
    touch(x + 340, y + 191)
    pump(0.5)
    for key in ("Down", "Return"):
        probe("Key", "(s)", key)
        pump(0.3)


def changed_screen(settings):
    """What somebody chose, or None."""
    value = settings.get_string("toolbar-screen")
    return value if value != "lower" else None


def main_choice(service):
    """The laptop with the lower screen: usually there, but it can be on the main one."""
    check("usually on the lower screen", True, until(is_in_place))
    before = desk()["areas"]
    second_row(960, 432)
    check("chosen in Settings", ("main", True), (inkdock_settings().get_string("toolbar-screen"), until(is_on_main)))
    now = desk()["areas"]
    check("it reserves nothing there", before[MAIN]["free"], now[MAIN]["free"])
    check("and nothing below", now[LOWER]["screen"], now[LOWER]["free"])
    check("hides by itself", True, is_away())
    tap("tab")
    check("comes back", True, until(is_on_main))
    main_picture("main-choice")
    check("Screen is there", ("Screen, On", True), (part("screen")["text"], part("screen")["enabled"]))
    service.asked.clear()
    tap("screen")
    check("and turns the lower screen off", True, until(lambda: ("SetScreenPower", False) in service.asked))
    arrange(without_lower(DESK))
    until(lambda: LOWER not in desk()["areas"])
    check("the toolbar stays without that screen", True, until(lambda: bar()["count"] == 1 and part("toolbar")["rect"][0] == desk()["areas"][MAIN]["screen"][0]))
    until(lambda: part("tab").get("shown"), 8)
    tap("tab")
    until(lambda: bar()["shown"])
    check("Screen can light it again", True, until(lambda: part("screen")["enabled"]))
    check("the brightness of a dark one can't change", False, part("brightness")["enabled"])
    service.asked.clear()
    tap("screen")
    check("with one tap", True, until(lambda: service.asked == [("SetScreenPower", True)]))
    # Back to the lower screen, while that is not there.
    main_settings(toolbar_screen="lower")
    check("a lower screen that is away has no toolbar", True, until(is_gone))
    arrange(DESK)
    check("and it comes with the screen", True, until(is_in_place))
    main_settings(toolbar_screen="main", auto_hide_main=False, side="right")
    check("always there, at the right", True, until(lambda: is_on_main("right")))
    x, y, w, h = desk()["areas"][MAIN]["screen"]
    check("windows keep clear of it", [x, w - BAR], desk()["areas"][MAIN]["free"][::2])
    main_settings(toolbar_screen="lower")
    check("each screen has its own choice to hide", True, until(lambda: is_in_place("right")))
    check("and the main screen is free again", w, desk()["areas"][MAIN]["free"][2])
    # GNOME writes errors if it ends while "Screen on" still shows.
    check("no message is left", True, until(lambda: not desk()["notice"].strip("|")))


def main_alone(service):
    """A laptop without a lower screen."""
    service.set("ScreenPower", "s", "unknown")
    service.set("ScreenReason", "s", "The lower screen was not found")
    service.set("Camera", "s", "on")
    pump(0.3)
    if not bar()["shown"]:
        tap("tab")
    check("on the main screen by itself", True, until(is_on_main))
    parts = bar()["parts"]
    check("without Screen", False, parts.get("screen", {}).get("shown", False))
    check("without a brightness that GNOME has not", False, parts.get("brightness", {}).get("shown", False))
    menu(True)
    items = icon()["items"]
    check("the menu has nothing about a lower screen", [], [i for i in items if "ower screen" in i])
    check("and hides the brightness", False, part("menu-brightness").get("shown", False))
    check("but the toolbar", True, any(i.endswith("e toolbar") for i in items))
    menu(False)
    probe("Light", "(d)", 0.5)
    tap_tab()
    check("GNOME's brightness is on the slider", (True, 0.5), (until(lambda: part("brightness").get("shown", False)), round(part("brightness")["value"], 2)))
    service.asked.clear()
    x, y, w, h = part("brightness")["rect"]
    touch(x + w * 0.4, y + h / 2, (x + w * 0.9, y + h / 2))
    check("and the slider sets it", True, until(lambda: probe("Light", "(d)", -1.0)[0] > 0.8))
    check("not that of a lower screen", [], service.asked)
    probe("Light", "(d)", 0.25)
    check("the slider follows GNOME", True, until(lambda: round(part("brightness")["value"], 2) == 0.25))
    main_picture("main-alone")
    menu(True)
    check("it is in the menu too", (True, 0.25), (part("menu-brightness")["shown"], round(part("menu-brightness")["value"], 2)))
    menu(False)
    service.stop()
    check("it works without the service", True, until(lambda: not part("mic")["enabled"]) and part("brightness")["enabled"])
    service.start()
    until(lambda: part("mic")["enabled"])
    tap_tab()
    for name, request in (("camera", "SetCamera"), ("mic", "SetMicrophone")):
        service.asked.clear()
        tap(name)
        check(f"{name} works", True, until(lambda: service.asked == [(request, False)]))
    # A choice made for another computer does not take it away.
    main_settings(toolbar_screen="lower")
    check("stays on the main screen", 1, bar()["count"])
    choose("Settings")
    until(lambda: "InkDock" in desk()["focus"], 10)
    pump(0.7)
    main_picture("main-settings")
    # The side is the second row here, because there is no screen to choose.
    second_row(320, 100, is_open=True)
    now = inkdock_settings()
    check("Settings has no choice of the screen", ("right", None), (now.get_string("side"), changed_screen(now)))


def main_looks(service):
    """Every theme on the main screen over a window: the tab, the brightness and
    "Service not running" can be read, and in Custom have the color of the buttons."""
    probe("Light", "(d)", 0.5)
    settings = main_settings(auto_hide_main=False)
    until(lambda: part("brightness").get("shown", False))
    probe("Strict")
    window, _ = under_all(MAIN)
    ready = ("glass-dark", "dark", "light", "raised-dark", "raised-light", "outline")
    # Its fields are clear, and its words have an edge of their own. The parts
    # "see-through" measure that.
    clear = ("outline",)
    custom = {f"custom {b} on {a}": (a, b) for a, b in (("#ffffff", "#38383d"), ("#1c1c1f", "#f3f3f6"), ("#1c1c1f", "#8ab4f0"))}

    def worst(style):
        """The contrast of the words to their field, over black and over white."""
        back, color = style["back"], style["color"]
        alpha = int(back[7:9], 16) / 255

        def over(below):
            return "#" + "".join(f"{round(int(back[i : i + 2], 16) * alpha + below * (1 - alpha)):02x}" for i in (1, 3, 5))

        return min(contrast(color[:7], over(below)) for below in (0, 255))

    def each(work):
        for theme in ready:
            choose_values(settings, theme=theme)
            work(theme, None)
        for name, (background, button) in custom.items():
            custom_values(settings, background, button, "low", "round", "complete")
            work(name, button)

    def in_use(name, button):
        field, sign = bar()["fields"]["brightness"], part("sign")
        check(f"{name}: the brightness can be read", True, name in clear or worst(field) >= 4.5)
        if button:
            check(f"{name}: it has the color of the buttons", (f"{button}ff", sign["color"]), (field["back"], field["color"]))
        main_picture(f"looks-{name.replace(' ', '-').replace('#', '')}")

    def alone(name, button):
        until(lambda: "note" in bar()["fields"])
        field = bar()["fields"]["note"]
        # In some themes it stands on the background of the toolbar.
        style = field if int(field["back"][7:9], 16) else {**part("toolbar-look"), "color": field["color"]}
        check(f"{name}: Service not running can be read", True, name in clear or worst(style) >= 4.5)
        if button:
            check(f"{name}: it has the color of the buttons", f"{button}ff", field["back"])

    def hidden(name, button):
        until(lambda: part("tab").get("shown"))
        tab = part("tab")
        check(f"{name}: the tab can be read", True, worst(tab) >= 4.5)
        if button:
            check(f"{name}: it has the color of the buttons", f"{button}ff", tab["back"])
        x, y, w, h = tab["rect"]
        area_picture(f"looks-tab-{name.replace(' ', '-').replace('#', '')}", x, y - 60, w + 120, h + 120)

    each(in_use)
    service.stop()
    until(lambda: not part("mic")["enabled"])
    each(alone)
    service.start()
    until(lambda: part("mic")["enabled"])
    main_settings(auto_hide_main=True)
    check("it hides", True, is_away(8))
    each(hidden)
    window.destroy()


def tap_tab():
    if not bar()["shown"]:
        tap("tab")
        until(lambda: bar()["shown"])
        pump(0.3)


def main_unknown(service):
    """An ASUS laptop with a lower screen that InkDock must not switch or dim."""
    service.set("ScreenPower", "s", "unknown")
    service.set("ScreenReason", "s", OTHER_MODEL)
    # GNOME may take the lower screen's light for that of the main screen there.
    probe("Light", "(d)", 0.5)
    pump(0.3)
    tap_tab()
    check("on the main screen by itself", True, until(is_on_main))
    check("without Screen", False, part("screen").get("shown", False))
    cannot_dim(service)
    check("GNOME's brightness is as it was", 0.5, probe("Light", "(d)", -1.0)[0])


def cannot_dim(service):
    service.asked.clear()
    check("without Brightness", False, part("brightness").get("shown", False))
    menu(True)
    check("the menu says why", [OTHER_MODEL], [i for i in icon()["items"] if "ower screen" in i])
    check("and has no brightness either", False, part("menu-brightness").get("shown", False))
    menu(False)
    check("nothing was asked for", [], [a for a in service.asked if a[0] == "SetBrightness"])


def main_panel(service):
    """Another ASUS with the same lower panel, connected and lit."""
    service.set("ScreenPower", "s", "on")
    service.set("ScreenReason", "s", OTHER_MODEL)
    check("the toolbar is on the lower screen", True, until(is_in_place))
    pump(0.3)
    check("without Screen", False, part("screen").get("shown", False))
    check("the camera is there", True, part("camera")["shown"])
    cannot_dim(service)


def main_edge(side):
    """Swipes, the mouse, a fullscreen window and other screens."""
    main_settings(side=side)
    is_right = side == "right"
    check(f"{side}: away", True, is_away())
    x, y, w, h = desk()["areas"][MAIN]["screen"]
    edge, inward = (x + w - 1, -1) if is_right else (x, 1)
    middle = y + h * 0.8
    tab = part("tab")
    check(f"{side}: the tab is at the edge", edge + (1 if is_right else 0), tab["rect"][0] + (tab["rect"][2] if is_right else 0))
    touch(edge + inward * 5, middle, (edge + inward * 200, middle))
    check(f"{side}: a swipe brings it", True, until(lambda: is_on_main(side)))
    is_away()
    probe("Mouse", "(sdd)", "move", x + w / 2, middle)
    pump(0.4)
    probe("Mouse", "(sdd)", "move", edge, middle)
    check(f"{side}: the mouse at the edge too", True, until(lambda: is_on_main(side)))
    probe("Mouse", "(sdd)", "move", x + w / 2, middle)
    is_away()

    film = Gtk.Window(title="film", decorated=False)
    film.present()
    until(lambda: "film" in probe("Stack")[0])
    x0, y0, _, _ = desk()["areas"][MAIN]["free"]
    probe("Move", "(sii)", "film", x0 + 300, y0 + 100)
    pump(0.2)
    film.fullscreen()
    check(f"{side}: a fullscreen window has no tab", True, until(lambda: not part("tab").get("shown")))
    touch(edge + inward * 5, middle, (edge + inward * 200, middle))
    probe("Mouse", "(sdd)", "move", edge, middle)
    pump(0.8)
    check(f"{side}: and nothing brings the toolbar over it", False, bar()["shown"])
    probe("Mouse", "(sdd)", "move", x + w / 2, middle)
    film.destroy()
    check(f"{side}: the tab is back after it", True, until(lambda: part("tab").get("shown")))
    # Another one is the primary screen, and then this one has no top bar.
    arrange(ALONE_OTHER)
    pump(0.5)
    x, y, w, h = desk()["areas"][MAIN]["screen"]
    tap_tab()
    check(f"{side}: on the screen of the laptop", True, until(lambda: is_on_main(side)))


# Another screen beside that of the laptop.
ALONE_OTHER = {OTHER: (0, 0, 1.0), MAIN: (2560, 0, 1.5)}


def main_docks(is_right):
    side = "right" if is_right else "left"
    main_settings(side=side)
    x, y, w, h = desk()["areas"][MAIN]["screen"]
    for is_reserved in (True, False):
        probe("SideDock", "(ibb)", 70, is_right, is_reserved)
        pump(0.6)
        what = f"{side}, dock that {'keeps its space' if is_reserved else 'lies over windows'}"
        tab_x, _, tab_w, _ = part("tab").get("rect", [0, 0, 0, 0])
        if part("tab").get("shown"):
            check(f"{what}: the tab is beside it", x + w - 70 if is_right else x + 70, tab_x + (tab_w if is_right else 0))
        tap_tab()
        check(f"{what}: so is the toolbar", True, until(lambda: is_on_main(side, 70)))
        main_picture(f"main-dock-{side}-{'reserved' if is_reserved else 'over'}")
        check(f"{what}: away again", True, is_away())
        inner = x + w - 71 if is_right else x + 70
        way = -1 if is_right else 1
        touch(inner + way * 5, y + h * 0.8, (inner + way * 200, y + h * 0.8))
        check(f"{what}: a swipe from beside it", True, until(lambda: is_on_main(side, 70)))
        main_settings(auto_hide_main=False)
        check(f"{what}: always there", True, until(lambda: is_on_main(side, 70, is_reserved=True)))
        free = desk()["areas"][MAIN]["free"]
        left = free[0] - x if not is_right else x + w - free[0] - free[2]
        check(f"{what}: windows keep clear of both", 70 + BAR, left)
        check(f"{what}: PDF is beside the dock", True, (part("sign")["rect"][0] >= x + 70) if not is_right else (part("screen" if part("screen").get("shown") else "sketch")["rect"][0] + 88 <= x + w - 70))
        main_settings(auto_hide_main=True)
        pump(0.4)
    # One that hides by itself comes and goes. Nothing moves below a finger.
    tap_tab()
    a, b, c, d = part("brightness" if part("brightness").get("shown") else "sketch")["rect"]
    before = part("toolbar")["rect"]
    probe("Touch", "(sdd)", "down", a + c / 2, b + d / 2)
    probe("SideDock", "(ibb)", 1, is_right, False)
    pump(0.7)
    check(f"{side}: stays where it is while it is touched", before, part("toolbar")["rect"])
    probe("Touch", "(sdd)", "move", a + c / 2, b - 300)
    probe("Touch", "(sdd)", "up", 0, 0)
    check(f"{side}: and moves after that", True, until(lambda: part("toolbar")["rect"] != before))
    probe("SideDock", "(ibb)", 70, is_right, False)
    main_settings(auto_hide_main=False)
    until(lambda: is_on_main(side, 70, is_reserved=True))
    free = desk()["areas"][MAIN]["free"]
    probe("SideDock", "(ibb)", 1, is_right, False)
    pump(0.6)
    check(f"{side}: one that is always there leaves the windows alone when a dock hides", free, desk()["areas"][MAIN]["free"])
    main_settings(auto_hide_main=True)
    probe("SideDock", "(ibb)", 0, False, False)
    pump(0.6)
    tap_tab()
    check(f"{side}: at the edge again without a dock", True, until(lambda: is_on_main(side)))


def main_bottom():
    """A dock at the bottom takes from its height."""
    probe("Dock", "(i)", 70)
    pump(0.6)
    tap_tab()
    x, y, w, h = desk()["areas"][MAIN]["screen"]
    a, b, c, d = part("toolbar")["rect"]
    check("ends above a dock at the bottom", y + h - 70, b + d)
    check("all buttons are inside", True, all(p["rect"][1] + p["rect"][3] <= b + d for n, p in bar()["parts"].items() if n in STATES and p["shown"]))


def main_apps():
    """Sketch, signing and the number pad, and the toolbar comes back after each."""
    x, y, w, h = desk()["areas"][MAIN]["screen"]

    def fits(rect):
        return x <= rect[0] and y <= rect[1] and rect[0] + rect[2] <= x + w and rect[1] + rect[3] <= y + h

    tap_tab()
    tap("number-pad")
    check("the number pad opens on the main screen", True, until(lambda: part("pad").get("shown", False)))
    pump(0.3)
    check("all of it", True, fits(part("pad")["rect"]))
    a, b, c, d = part("pad")["rect"]
    check("in a sensible size", True, c < w * 0.6 and d < h * 0.95)
    main_picture("main-pad")
    check("the toolbar hides beside it", True, is_away())
    tap_tab()
    check("and can be brought back", True, bar()["shown"])
    tap("number-pad")
    until(lambda: not part("pad").get("shown", False))

    def window(start):
        return next((t for t in probe("Stack")[0] if t.startswith(start)), None)

    tap("sketch")
    check("the sketch pad opens", True, until(lambda: window("Sketch pad"), 10))
    pump(0.7)
    main_picture("main-sketch")
    rect = probe("Frame", "(s)", window("Sketch pad"))[0]
    check("on the main screen", True, fits(rect))
    check("in a sensible size", True, w * 0.4 < rect[2] and h * 0.3 < rect[3])
    edge = x + 5
    is_away()
    touch(edge, y + h - 12, (edge + 200, y + h - 12))
    check("a swipe brings the toolbar over it", True, until(lambda: bar()["shown"]))
    probe("Key", "(s)", "Escape")
    check("the sketch pad closes", True, until(lambda: window("Sketch pad") is None))
    is_away()
    check("the tab is back", True, until(lambda: part("tab").get("shown")))
    tap_tab()
    tap("sign")
    check("signing opens", True, until(lambda: window("InkDock Sign"), 10))
    pump(0.7)
    main_picture("main-sign")
    check("on the main screen", True, fits(probe("Frame", "(s)", window("InkDock Sign"))[0]))


def main_fine():
    """A screen with very small points: everything grows until a finger can hit it."""
    x, y, w, h = desk()["areas"][MAIN]["screen"]
    probe("Light", "(d)", 0.5)
    pump(0.3)
    finger = 9 * math.hypot(w, h) / math.hypot(160, 100)
    tap_tab()
    main_picture("main-fine")
    sizes = {n: part(n)["rect"][2:] for n in ("sign", "sketch", "number-pad", "camera", "mic", "brightness")}
    check("9 mm for a finger", {}, {n: s for n, s in sizes.items() if min(s) < finger - 1})
    is_away()
    check("and for the tab", True, min(part("tab")["rect"][2:]) >= finger - 1)


def main_pictures(service, size):
    """A usual laptop with a dock: everything a finger needs, and pictures.
    main-1080-100-open.png is main-screen.png in the README."""
    plain_desktop()
    service.set("Camera", "s", "on")
    probe("Light", "(d)", 0.6)
    probe("Dock", "(i)", 64)
    pump(0.6)
    x, y, w, h = desk()["areas"][MAIN]["screen"]
    is_away()
    probe("Mouse", "(sdd)", "move", x + w / 2, y + h / 2)
    main_picture(f"main-{size}-tab")
    finger = 9 * math.hypot(w, h) / (math.hypot(309, 174) if size == "1080-100" else math.hypot(302, 189))
    check("the tab is large enough for a finger", True, min(part("tab")["rect"][2:]) >= finger)
    tap_tab()
    main_picture(f"main-{size}-open")
    names = ["sign", "sketch", "number-pad", "camera", "mic", "brightness"]
    rects = [part(n)["rect"] for n in names]
    check("so is every button", True, all(min(r[2:]) >= finger for r in rects))
    check("all of them fit", True, all(r[1] + r[3] <= y + h - 64 for r in rects))
    check("nothing is cut", [], seen_wrong())


class KeyProgram:
    """In place of GNOME's program for the media keys: takes them in the same way
    and counts what it hears."""

    SHELL = ("org.gnome.Shell", "/org/gnome/Shell", "org.gnome.Shell")
    NAMES = ["XF86AudioMicMute", "XF86AudioRaiseVolume", "XF86AudioMute"]

    def __init__(self):
        call("org.freedesktop.DBus", "/", "org.freedesktop.DBus", "RequestName", "(su)", "org.gnome.SettingsDaemon.MediaKeys", 4)
        self.heard = []
        BUS.signal_subscribe(None, self.SHELL[2], "AcceleratorActivated", self.SHELL[1], None, 0, self.hear)
        # In every mode, and without the repeats of a held key.
        keys = [(name, 0xFFFFFFFF, 1 << 4) for name in self.NAMES]
        numbers = call(*self.SHELL, "GrabAccelerators", "(a(suu))", keys)[0]
        self.numbers = dict(zip(numbers, ["mic", "up", "mute"]))

    def hear(self, _bus, _sender, _path, _interface, _name, arguments):
        self.heard.append(self.numbers.get(arguments.unpack()[0], "unknown"))


MIC, F20, UP, MUTE = 248, 190, 115, 113  # The numbers of the keys in Linux.


def mic_key(service):
    """The key with the crossed-out microphone."""
    gnome = KeyProgram()
    settings = inkdock_settings()
    mic = next(n for n, name in gnome.numbers.items() if name == "mic")
    check("the number of the key leads to GNOME's action", (True, mic), (mic > 0, probe("ActionOf", "(u)", MIC)[0]))

    def press(*keys):
        """What GNOME heard and what InkDock was asked after these presses."""
        gnome.heard.clear()
        service.asked.clear()
        for key in keys:
            probe("KeyNumber", "(u)", key)
            pump(0.4)
        return list(gnome.heard), list(service.asked)

    check("the key reaches GNOME", (["mic"], []), press(MIC))
    check("F20 is the same key", (["mic"], []), press(F20))
    check("nobody stands in front of GNOME's function", "GNOME", probe("KeyFunction")[0])

    window = SettingsWindow()
    row = window.rows().get("Microphone key mutes all microphones", {})
    check("the switch in Settings is off at first", ("Keys", False), (row.get("group"), row.get("value")))
    check("it says which key", "For the key with the crossed-out microphone, often Fn+F9", row.get("subtitle"))
    check("Settings wrote nothing", ([], []), (window.written, window.close()))

    def others():
        """All settings that are not InkDock's own, as GNOME has stored them."""
        Gio.Settings.sync()
        pump(0.3)
        stored = open(f"{HOME}/config/glib-2.0/settings/keyfile", encoding="utf-8").read()
        # This test turns the extension off and on by itself.
        stored = re.sub(r"(enabled|disabled)-extensions=.*\n?", "", stored)
        return [s.strip() for s in stored.split("\n[") if "extensions/inkdock" not in s.split("]")[0]]

    def switch(is_on):
        settings.set_boolean("microphone-key", is_on)
        Gio.Settings.sync()
        pump(0.3)

    def mic(text):
        return until(lambda: part("mic")["text"] == text)

    before = others()
    off, on = ("SetMicrophone", False), ("SetMicrophone", True)
    usual = (["mic"], [])
    switch(True)
    check("on: InkDock turns all of them off", ([], [off]), press(MIC))
    check("the button shows it", True, mic("Mic, Off"))
    check("with the usual notice", True, "Microphone off" in desk()["notice"])
    check("and on again with the same key", ([], [on]), press(MIC))
    check("the button too", True, mic("Mic, On"))
    check("F20 does the same", ([], [off, on]), press(F20, F20))
    check("the volume stays GNOME's", (["up", "mute"], []), press(UP, MUTE))

    service.set("Microphone", "s", "absent")
    mic("Mic, Not available")
    check("no microphone: GNOME's", usual, press(MIC))
    service.set("Microphone", "s", "on")
    service.stop()
    until(lambda: not part("mic")["enabled"])
    check("no service: GNOME's", usual, press(MIC))
    service.start()
    until(lambda: part("mic")["enabled"])
    check("the service is back: InkDock's", ([], [off]), press(MIC))
    check("and on", ([], [on]), press(MIC))
    mic("Mic, On")

    service.is_slow = True
    check("a second press right after the first is ignored", ([], [off]), press(MIC, MIC))
    pump(2.5)
    check("no answer: the next are GNOME's", (["mic", "mic"], []), press(MIC, MIC))
    told = "Microphone did not turn off in time"
    check("the notice says so", True, until(lambda: told in desk()["notice"], 12))
    check("still GNOME's after that", usual, press(MIC))
    service.catch_up()
    mic("Mic, Off")
    check("it has answered: InkDock's", ([], [on]), press(MIC))
    mic("Mic, On")
    service.is_slow = True
    press(MIC)
    service.stop()
    # What the bus says when a program ends without an answer.
    service.waiting.pop()[2].return_dbus_error("org.freedesktop.DBus.Error.NoReply", "it ended")
    service.is_slow = False
    until(lambda: not part("mic")["enabled"])
    service.start()
    until(lambda: part("mic")["enabled"])
    check("it was started anew: InkDock's", ([], [off]), press(MIC))
    press(MIC)
    mic("Mic, On")

    probe("Plant", "(s)", "step fails")
    check("a mistake in InkDock's step: GNOME's", usual, press(MIC))
    check("and the volume", (["up"], []), press(UP))
    probe("Plant", "(s)", "step works")
    check("InkDock's again", ([], [off, on]), press(MIC, MIC))
    probe("Plant", "(s)", "request fails")
    check("a mistake in the request: this press is lost", ([], []), press(MIC))
    check("with a notice", True, "InkDock made a mistake. Try again" in desk()["notice"])
    probe("Plant", "(s)", "request works")
    check("the next one works", ([], [off]), press(MIC))
    press(MIC)
    mic("Mic, On")

    check("InkDock stands in front", "InkDock", probe("KeyFunction")[0])
    probe("Enable", "(b)", False)
    pump(0.5)
    check("the extension is off, as on the lock screen", "GNOME", probe("KeyFunction")[0])
    check("GNOME's", usual, press(MIC))
    probe("Enable", "(b)", True)
    until(lambda: part("mic").get("enabled"))
    check("on again: InkDock's", ([], [off, on]), press(MIC, MIC))

    probe("Plant", "(s)", "other comes")
    check("another extension in front of ours", ([], [off, on]), press(MIC, MIC))
    switch(False)
    check("it stays when the switch is off", "other", probe("KeyFunction")[0])
    check("and the key is GNOME's", usual, press(MIC))
    switch(True)
    check("on again", ([], [off, on]), press(MIC, MIC))
    switch(False)
    check("the other one is still there", ("other", usual), (probe("KeyFunction")[0], press(MIC)))
    probe("Plant", "(s)", "other leaves")

    for _ in range(20):
        switch(True)
        switch(False)
    check("20 times on and off: GNOME's own function", "GNOME", probe("KeyFunction")[0])
    check("and it hears each press once", usual, press(MIC))

    probe("Plant", "(s)", "renamed")
    switch(True)
    check("another GNOME: a notice", True, "This GNOME version keeps the microphone key" in desk()["notice"])
    probe("Plant", "(s)", "named")
    check("and the key is GNOME's", usual, press(MIC))
    switch(False)
    settings.reset("microphone-key")
    check("no setting of GNOME has changed", before, others())


def main_parts(name, service):
    if name == "main-choice":
        arrange(DESK)
        main_choice(service)
        return
    if name == "main-panel":
        arrange(DESK)
        main_panel(service)
        return
    alone = {MAIN: (0, 0, {"main-small": 1.0, "main-fine": 1.0, "main-large": 2.0}.get(name, 1.5))}
    arrange(alone)
    check("the toolbar is there", True, until(lambda: bar()["count"] == 1))
    pump(0.5)
    if name == "main-alone":
        main_alone(service)
    elif name == "main-unknown":
        main_unknown(service)
    elif name == "main-looks":
        main_looks(service)
    elif name == "main-edge":
        main_edge("left")
        arrange(alone)
        pump(0.5)
        main_edge("right")
    elif name == "main-docks":
        main_docks(False)
        main_docks(True)
        main_bottom()
    elif name == "main-apps":
        main_apps()
    elif name == "main-fine":
        main_fine()
    else:
        main_pictures(service, "1080-100" if name == "main-small" else "1800-200")


def main_picture(name):
    area_picture(name, *desk()["areas"][MAIN]["screen"])


def main(part_name):
    service = FakeService()
    if part_name.startswith("main-"):
        service.start()
        main_parts(part_name, service)
        return
    arrange(DESK)
    if part_name == "update-beta1":
        service.start()
        update_beta1(service)
        return
    check("the toolbar is there", True, until(is_in_place))
    if part_name == "buttons":
        buttons(service)
        return
    service.start()
    until(lambda: part("mic")["enabled"])
    if part_name == "screens":
        screens(service)
        side()
    elif part_name == "icon":
        top_icon(service)
    elif part_name == "themes":
        themes(service)
    elif part_name == "custom":
        custom(service)
    elif part_name == "states":
        states(service)
    elif part_name == "unused-color":
        unused_color(service)
    elif part_name == "complete":
        complete(service)
    elif part_name == "complete-over":
        complete_over(service)
    elif part_name == "complete-pictures":
        complete_pictures(service)
    elif part_name == "fields":
        fields(service)
    elif part_name == "together":
        together(service)
    elif part_name.startswith("see-through-"):
        see_through(service, part_name[12:])
    elif part_name == "layout":
        layout(service)
    elif part_name == "layout-looks":
        layout_looks(service)
    elif part_name == "layout-settings":
        layout_settings()
    elif part_name == "looks":
        looks(service)
    elif part_name == "numbers":
        numbers()
    elif part_name == "pad-size":
        pad_size()
    elif part_name == "menu":
        menu_switches(service)
    elif part_name == "menu-waits":
        menu_waits(service)
    elif part_name == "mic-key":
        mic_key(service)
    elif part_name == "no-switch":
        no_switch(service)
    elif part_name == "markup":
        markup(service)
    elif part_name == "markup-untested":
        untested()
    elif part_name == "pens":
        pens()
    elif part_name == "update":
        update(service)
    elif part_name == "off":
        turn_off(service)
    elif part_name == "sketch":
        sketch()
    elif part_name == "shown":
        buttons_shown(inkdock_settings())
        hidden_controls(service, inkdock_settings())
        all_in_menu(service, inkdock_settings())
    elif part_name.startswith("hide-"):
        auto_hide(inkdock_settings(), part_name[5:])
    elif part_name.startswith("palm-"):
        auto_hide_guard(inkdock_settings(), part_name[5:])
    elif part_name == "about":
        about()
    elif part_name == "pictures":
        pictures(service)
    elif part_name == "pad":
        number_pad()
    elif part_name == "pad-places":
        places()
    elif part_name == "box":
        signing_box(side())
    else:
        sign_button()
        restart()
        logout(service)


main(sys.argv[1])
sys.exit(1 if failures else 0)
