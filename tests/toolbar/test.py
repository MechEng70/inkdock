# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later

"""Drives the toolbar in the private session made by tests/toolbar.sh."""

import json
import math
import os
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
    check("the full name for a screen reader", "Add Visual Signature", part("sign")["text"])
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
    check("only the brightness spans both", True, part("brightness")["rect"][2] > 2 * w / 3)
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
    check("Add Visual Signature starts the app", True, until(lambda: "InkDock Sign" in probe("Stack")[0], 10))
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
    check("Send with a finger", True, until(lambda: probe("Clipboard")[0] == ["image/png"]))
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
    picture("sketch-sent-by-finger")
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
    VERSION_LINE = f"InkDock {json.load(metadata)['version-name']}"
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


def top_icon(service):
    items = [
        "InkDock is running",
        "Add Visual Signature",
        "Sketch",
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
        ["Add Visual Signature", "Sketch", "Show number pad", "Lower screen: On", "Turn InkDock on", "Settings", VERSION_LINE],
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
    missing = "There is no toolbar, because InkDock does not find the lower screen."
    check("the menu says why there is no toolbar", (True, []), (missing in icon()["items"], [i for i in icon()["items"] if i.endswith("e toolbar")]))
    check("the rest is there", True, all(i in icon()["items"] for i in ("Add Visual Signature", "Sketch", "Show number pad", "Camera: Off", "Microphone: Off")))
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


LINK = f"{HOME}/config/systemd/user/graphical-session.target.wants/inkdock.service"


def pictures(service):
    """The pictures for the README. Not a test. Everything in them is made up:
    INKDOCK_UI_SHOTS=$PWD/docs/images tests/toolbar.sh pictures"""
    folder = os.environ["INKDOCK_UI_SHOTS"]
    for schema, key, value in [
        ("background", "picture-options", "none"),  # The wallpaper is not ours.
        ("background", "primary-color", "#44546a"),
        ("notifications", "show-banners", "false"),
    ]:
        subprocess.run(["gsettings", "set", f"org.gnome.desktop.{schema}", key, value], check=True)
    # As large as the two screens of the laptop.
    arrange({MAIN: (0, 0, 1.0), LOWER: (0, 1200, 1.5)})
    until(lambda: OTHER not in desk()["areas"] and is_in_place())
    service.set("Camera", "s", "on")
    service.set("ScreenBrightness", "u", 70)

    def save(name, x, y, w, h):
        pump(1)
        file = f"{folder}/{name}.png"
        probe("Area", "(s(iiii))", file, (int(x), int(y), int(w), int(h)))
        # Written again, because GNOME puts the time and more into the file.
        shot = GdkPixbuf.Pixbuf.new_from_file(file)
        if shot.get_width() > 1600:
            height = round(shot.get_height() * 1600 / shot.get_width())
            shot = shot.scale_simple(1600, height, GdkPixbuf.InterpType.HYPER)
        shot.savev(file, "png", [], [])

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

    _, _, wide, high = desk()["areas"][MAIN]["screen"]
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
    tap("sign")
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
    save("signing", 0, 0, w0, high + h0)
    app.kill()
    until(lambda: "sample.pdf" not in str(probe("Stack")[0]))

    # The sketch pad, with a house.
    tap("sketch")
    until(lambda: desk()["focus"].startswith("Sketch pad"), 10)
    pump(1)
    x, y = x0 + 500, y0 + 460
    line((x, y), (x, y - 160), (x + 220, y - 160), (x + 220, y), (x, y))
    line((x - 30, y - 150), (x + 110, y - 270), (x + 250, y - 150))
    line((x + 85, y), (x + 85, y - 90), (x + 135, y - 90), (x + 135, y))
    line((x - 150, y + 1), (x + 520, y + 1))
    line((x + 400, y), (x + 400, y - 110))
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
    save("toolbar-and-menu", 0, 0, w0, high + h0)
    menu(False)

    choose("Settings")
    until(lambda: "InkDock" in desk()["focus"], 10)
    pump(1)
    probe("Move", "(sii)", desk()["focus"], 640, 120)
    save("settings", 600, 80, 720, 656)


def main(part_name):
    service = FakeService()
    arrange(DESK)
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
    elif part_name == "menu":
        menu_switches(service)
    elif part_name == "menu-waits":
        menu_waits(service)
    elif part_name == "no-switch":
        no_switch(service)
    elif part_name == "pens":
        pens()
    elif part_name == "off":
        turn_off(service)
    elif part_name == "sketch":
        sketch()
    elif part_name == "shown":
        buttons_shown(inkdock_settings())
        hidden_controls(service, inkdock_settings())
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
