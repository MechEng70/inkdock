# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later

"""Writes with an imitated pen in the private session made by tests/draw.sh."""

import glob
import json
import math
import os
import subprocess
import sys
import time

import gi

gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf, Gio, GLib  # noqa: E402

BUS = Gio.bus_get_sync(Gio.BusType.SESSION)
HERE = os.path.dirname(os.path.abspath(__file__))
TMP = os.environ["TMPDIR"]
DISPLAY = "org.gnome.Mutter.DisplayConfig"
MAIN, LOWER = "Meta-0", "Meta-1"
HAS_LOWER = sys.argv[1] != "bare"
failures = 0


def check(what, wanted, got):
    global failures
    if wanted == got:
        print(f"ok    {what}", flush=True)
    else:
        print(f"FAIL  {what}: wanted {wanted}, got {got}", flush=True)
        failures += 1


def until(condition, seconds=5):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if condition():
            return True
        time.sleep(0.02)
    return False


def call(name, path, interface, method, signature=None, *values):
    arguments = GLib.Variant(signature, values) if signature else None
    return BUS.call_sync(name, path, interface, method, arguments, None, 0, 20000, None).unpack()


def js(code):
    """Runs `code` in GNOME Shell and gives back what it answers."""
    good, text = call("org.gnome.Shell", "/org/gnome/Shell", "org.gnome.Shell", "Eval", "(s)", code)
    if not good:
        raise RuntimeError(f"{code}: {text}")
    return json.loads(text) if text else None


def desk():
    return js("t.desk()")


def arrange():
    """The main screen as on the real laptop, the lower one below it. Others are
    on the right, one after the other."""
    path = "/org/gnome/Mutter/DisplayConfig"
    serial, monitors, _, _ = call(DISPLAY, path, DISPLAY, "GetCurrentState")
    modes = {m[0][0]: m[1][0][0] for m in monitors}
    areas = [
        (0, y, 1.5, 0, c == MAIN, [(c, modes[c], {})]) for c, y in ((MAIN, 0), (LOWER, 1200)) if c != LOWER or HAS_LOWER
    ]
    x = 1920
    for c, m in modes.items():
        if c != MAIN and (c != LOWER or not HAS_LOWER):
            areas.append((x, 0, 1.0, 0, False, [(c, m, {})]))
            x += int(m.split("x")[0])
    signature = "(uua(iiduba(ssa{sv}))a{sv})"
    call(DISPLAY, path, DISPLAY, "ApplyMonitorsConfig", signature, serial, 1, areas, {})
    wanted = [[0, 0, 1920, 1200, 1.5], [0, 1200, 1920, 576, 1.5]][: 1 + HAS_LOWER]
    until(lambda: desk()["screens"][: len(wanted)] == wanted)


def load():
    folder = f"{os.environ['XDG_DATA_HOME']}/gnome-shell/extensions/inkdock@inkdock.org"
    js(f"t.load({json.dumps(folder)}); 0")
    until(lambda: js("Boolean(globalThis.markup?._pressure)"))


def start():
    js("markup.start(); 0")


def end():
    js("markup.end('the button'); 0")


def has_ended(reason):
    return until(lambda: not is_on()) and js("markup.reason") == reason


def box(name):
    return js(f"t.box({json.dumps(name)})")


def is_drawn(place):
    return place is not None and None not in place.values()


def press(what, how="tap"):
    """A button of the panel, with a finger, the mouse or the pen of its screen."""
    # A new one has no size before GNOME has drawn it.
    place = until(lambda: is_drawn(box(f"inkdock-markup-{what}"))) and box(f"inkdock-markup-{what}")
    x, y = place["x"] + place["width"] / 2, place["y"] + place["height"] / 2
    if how in ("pen", "pen2"):
        stroke([(x, y), (x + 1, y)], how)
    else:
        js(f"t.{how}({x}, {y}); 0")
    settle()


def drop():
    """Ends it, and does not wait until the ink can't come back any more."""
    end()
    js("markup._forget(); 0")


def settle():
    """Until GNOME has handled what came before."""
    # The mouse, fingers and keys come from another thread of GNOME.
    time.sleep(0.03)
    js("t.settle(); 0")
    until(lambda: js("t.isQuiet"))


def stroke(points, pen="pen", pressure=0.5):
    """A line, with the pen coming near before and going away after it."""
    x, y = points[0]
    js(f"t.{pen}.near(true); t.{pen}.move({x}, {y}, 0); t.{pen}.tip(true); 0")
    for x, y in points[1:]:
        js(f"t.{pen}.move({x}, {y}, {pressure}); 0")
    js(f"t.{pen}.tip(false); t.{pen}.near(false); 0")
    settle()


def look(name="now", all_screens=False):
    """A picture of the main screen, or of all."""
    settle()
    path = f"{TMP}/{name}.png"
    folder = os.environ.get("INKDOCK_UI_SHOTS")
    is_all = json.dumps(bool(all_screens or folder))
    js(f"t.picture({json.dumps(path)}, {is_all})")
    until(lambda: js("t.isSaved"), 10)
    picture = GdkPixbuf.Pixbuf.new_from_file(path)
    if folder:
        picture.savev(f"{folder}/{name}.png", "png", [], [])
    return picture


def reds(x, y):
    """How many pixels are red in a column of 20 points around a place."""
    settle()
    path = f"{TMP}/column.png"
    js(f"t.picture({json.dumps(path)}, false, [{round(x) - 2}, {round(y) - 10}, 5, 20])")
    until(lambda: js("t.isSaved"), 10)
    picture = GdkPixbuf.Pixbuf.new_from_file(path)
    data, step, n = picture.get_pixels(), picture.get_rowstride(), picture.get_n_channels()
    at = [y * step + picture.get_width() // 2 * n for y in range(picture.get_height())]
    return sum(data[i] > data[i + 1] + 60 and data[i] > data[i + 2] + 60 for i in at)


def color_at(picture, x, y):
    """Red, green and blue at a place in GNOME's points."""
    at = int(y * 1.5) * picture.get_rowstride() + int(x * 1.5) * picture.get_n_channels()
    return tuple(picture.get_pixels()[at : at + 3])


def red(picture, x, y, around=0):
    """Whether there is red ink at a place, in GNOME's points."""
    data, step, n = picture.get_pixels(), picture.get_rowstride(), picture.get_n_channels()
    for py in range(int(y * 1.5) - around, int(y * 1.5) + around + 1):
        for px in range(int(x * 1.5) - around, int(x * 1.5) + around + 1):
            r, g, b = data[py * step + px * n : py * step + px * n + 3]
            if r > 180 and g < 90 and b < 90:
                return True
    return False


class Program:
    """A program under the drawing."""

    def __init__(self, title, *how):
        self.path = f"{TMP}/{title}.log"
        self.process = subprocess.Popen(
            [sys.executable, "-I", f"{HERE}/below.py", self.path, title, *how]
        )
        until(lambda: js(f"Boolean(t.window({json.dumps(title)}))"), 15)
        until(lambda: desk()["focus"] == title)
        time.sleep(0.3)

    def heard(self):
        """What reached it since the last time, without repeats."""
        settle()
        time.sleep(0.15)
        with open(self.path, "r+", encoding="utf-8") as f:
            lines = f.read().split("\n")
            f.truncate(0)
        return sorted({line for line in lines if line})


def is_on():
    return js("markup.isOn")


def draws():
    """Writing with the pen."""
    load()
    before = desk()
    check("loading it shows nothing", (False, False, False), (before["ink"], before["pen"], before["buttons"]))
    start()
    check("it starts", True, is_on())
    stroke([(300 + 20 * i, 300 + 10 * i) for i in range(30)])
    stroke([(300, 700), (900, 700)], pressure=0.05)
    stroke([(300, 800), (900, 800)], pressure=1)
    stroke([(1200, 700)])
    picture = look("drawn")
    check("a line is drawn", True, red(picture, 500, 400))
    # A little to one side of the middle, all along: no notch where pieces meet.
    edge = [red(picture, 330 + i / 4 + side, 315 + i / 8 - 2 * side) for i in range(1900) for side in (-1, 1)]
    check("without a gap", 0, edge.count(False))
    check("beside it there is none", False, red(picture, 500, 440, 3))
    check("a dot is drawn", True, red(picture, 1200, 700))
    check("pressure makes it wider", True, 2 <= thickness(picture, 700) <= 6 and 12 <= thickness(picture, 800) <= 18)
    stroke([(400, 8), (800, 8)])
    check("also over the top bar", True, red(look(), 600, 8))
    press("clear")
    check("Clear removes the ink", False, red(look(), 500, 400, 3))
    press("thin")
    stroke([(300, 700), (900, 700)], pressure=0.05)
    stroke([(300, 800), (900, 800)], pressure=1)
    picture = look("thin")
    thin = thickness(picture, 700), thickness(picture, 800)
    check(f"the thinnest is thinner: {thin}", True, 1 <= thin[0] <= 3 and 6 <= thin[1] <= 9)
    stroke([(300, 1300), (900, 1300)], pen="pen2")
    check("the pen of the lower screen does not draw", False, red(look(all_screens=True), 600, 1300, 3))
    press("clear")
    js(f"t.measure({json.dumps(short_lines(6))}, {PACE}); 0")
    until(lambda: js("t.run.isDone"), 20)
    check("every point is seen without another movement", 0, js("t.run.lost"))
    press("clear")
    drop()
    check("it ends", True, not is_on())
    check("the ink is gone", False, red(look(), 450, 300, 3))
    check("nothing is left behind", before, desk())


def thickness(picture, y):
    return sum(red(picture, 800, y + d / 1.5) for d in range(-15, 16))


def tools():
    """The buttons."""
    config = os.environ["XDG_CONFIG_HOME"]
    os.makedirs(f"{config}/inkdock", exist_ok=True)
    with open(f"{config}/inkdock/sketch-colors.ini", "w", encoding="utf-8") as f:
        f.write("[colors]\nrecent=#8000ff;#00c0c0\n")
    load()
    # White, so that colors are what they are.
    program = Program("Slides", "full")
    start()
    until(lambda: box("inkdock-markup-custom-8000ff"))
    panel = box("inkdock-markup-panel")
    check("the panel is on the lower screen, beside the toolbar", True, panel["x"] >= 208 and 1200 <= panel["y"] and panel["y"] + panel["height"] <= 1776)
    look("panel")

    stroke([(300, 200), (900, 200)])
    for how, color, wanted in (
        ("tap", "color-1c5fd6", (28, 95, 214)),
        ("click", "color-14141c", (20, 20, 28)),
        ("pen2", "custom-8000ff", (128, 0, 255)),
    ):
        press(color, how)
        stroke([(300, 260), (900, 260)], pressure=1)
        check(f"a color with {how}", wanted, color_at(look(), 600, 260))
    check("the keyboard stays with the slides", "Slides", desk()["focus"])
    program.heard()
    js("t.key('Right'); 0")
    check("and works there", ["key Right"], program.heard())

    # Colors of one's own.
    file = f"{config}/inkdock/sketch-colors.ini"

    def kept():
        with open(file, encoding="utf-8") as f:
            return next((line.removeprefix("recent=") for line in f.read().split("\n") if line.startswith("recent=")), None)

    size = box("inkdock-markup-panel")
    press("colors")
    look("colors")
    check("Add color: other colors instead of the buttons", (True, None), (box("inkdock-markup-pick-ff7800") is not None, box("inkdock-markup-undo")))
    check("in the same place", size, box("inkdock-markup-panel"))
    press("colors-back")
    check("Back changes nothing", ("#8000ff;#00c0c0", True), (kept(), box("inkdock-markup-undo") is not None))
    press("colors")
    press("fold")
    press("fold")
    check("folded and unfolded, the colors are still there", True, box("inkdock-markup-pick-ff7800") is not None)
    press("pick-ff7800")
    check("a tap adds one, and the buttons are back", (True, True), (until(lambda: js("markup._tools.pen") == "#ff7800"), box("inkdock-markup-undo") is not None))
    stroke([(300, 320), (900, 320)], pressure=1)
    check("and the pen writes with it", (255, 120, 0), color_at(look(), 600, 320))
    check("the sketch pad knows it too, at the end", True, until(lambda: kept() == "#8000ff;#00c0c0;#ff7800"))
    check("and the panel shows it as the last", True, box("inkdock-markup-custom-ff7800")["x"] > box("inkdock-markup-custom-00c0c0")["x"])
    press("custom-00c0c0")
    check("using one moves none", ("#8000ff;#00c0c0;#ff7800", "#00c0c0"), (kept(), js("markup._tools.pen")))
    check("a color has a name for screen readers", ["Orange", "Custom color Orange. Hold a color to change it"], js("['pick-ff7800', 'custom-ff7800'].map((n) => t.find(`inkdock-markup-${n}`).accessible_name)"))
    js("globalThis.same = t.find('inkdock-markup-custom-ff7800'); markup._custom.edit(); 0")
    time.sleep(0.3)
    check("reading the same colors again leaves the buttons alone", True, js("same === t.find('inkdock-markup-custom-ff7800')"))
    js("markup._pick('#e83e8c'); markup._pick('#009d9a'); 0")
    check("two at once are both kept", True, until(lambda: kept() == "#8000ff;#00c0c0;#ff7800;#e83e8c;#009d9a"))
    press("undo")
    check("without that line", (255, 255, 255), color_at(look(), 600, 320))
    press("color-14141c")

    black = (20, 20, 28)
    press("undo")
    check("Undo takes the last line", black, undone_to(260, 2))
    press("undo")
    check("and the one before", (28, 95, 214), undone_to(260, 1))
    check("but not more", True, red(look(), 600, 200))
    press("redo")
    check("Redo brings it back", black, color_at(look(), 600, 260))
    press("clear")
    check("Clear", (255, 255, 255), color_at(look(), 600, 260))
    press("undo")
    picture = look("after-undo")
    check("Undo also works for Clear", (True, black), (red(picture, 600, 200), color_at(picture, 600, 260)))

    # A line in the shape of a cross.
    press("highlighter")
    stroke([(300, 500), (900, 500), (900, 600), (600, 600), (600, 400)])
    picture = look("highlighter")
    once, twice = color_at(picture, 450, 500), color_at(picture, 600, 500)
    check("the highlighter is see-through", (255, 238, 153), once)
    check("and no darker where it crosses itself", once, twice)
    check("it is wide", (255, 238, 153), color_at(picture, 450, 512))
    js("t.pen.near(true); t.pen.move(300, 700, 0); t.pen.tip(true); t.pen.move(900, 700, 0.5); t.pen.move(900, 800, 0.5); t.pen.move(700, 800, 0.5); t.pen.move(700, 650, 0.5); 0")
    settle()
    picture = look("highlighter-live")
    check("also while it is drawn", (once, once), (color_at(picture, 450, 700), color_at(picture, 700, 700)))
    js("t.pen.tip(false); t.pen.near(false); 0")
    check("and after it", once, color_at(look(), 700, 700))
    press("undo")
    press("undo")
    check("Undo takes it away again", (255, 255, 255), color_at(look(), 600, 500))
    press("redo")
    check("Redo draws it the same", (once, once), tuple(color_at(look(), x, 500) for x in (450, 600)))

    press("eraser")
    stroke([(600, 100), (600, 230)])
    picture = look("erased")
    check("the eraser takes the whole line it touches", (False, False), (red(picture, 310, 200, 3), red(picture, 890, 200, 3)))
    check("and no other", (black, once), (color_at(picture, 600, 260), color_at(picture, 450, 500)))
    press("undo")
    check("Undo brings it back", True, red(look(), 600, 200))
    press("eraser")
    js("t.pen.eraser(true); 0")
    stroke([(600, 100), (600, 300)])
    js("t.pen.eraser(false); 0")
    picture = look()
    check("so does the eraser end of the pen, two at once", [(255, 255, 255)] * 2, [color_at(picture, 600, y) for y in (200, 260)])
    press("undo")
    check("which is one step for Undo", (True, black), (red(look(), 600, 200), color_at(look(), 600, 260)))

    program.heard()
    press("pause")
    stroke([(1100, 300), (1200, 300)])
    check("Pause: the pen reaches the slides", True, "press pen" in program.heard())
    check("and the ink stays", (True, (255, 255, 255)), (red(look("paused"), 600, 200), color_at(look(), 1150, 300)))
    press("pause")
    press("thick")
    press("color-e01b24")
    stroke([(1100, 300), (1200, 300)])
    check("a second tap goes on", True, red(look(), 1150, 300))
    check("and the slides hear nothing", False, "press pen" in program.heard())

    js("t.pen.near(true); t.pen.move(1400, 800, 0); 0")
    settle()
    check("a mark shows where the pen is", True, red(look("mark"), 1400, 800))
    js("t.pen.move(1500, 800, 0); 0")
    settle()
    picture = look()
    check("and goes with it", (False, True), (red(picture, 1400, 800, 6), red(picture, 1500, 800)))
    js("t.pen.near(false); 0")
    settle()
    check("without the pen there is none", False, red(look(), 1500, 800, 6))

    home = os.environ["HOME"]
    os.makedirs(f"{home}/Pictures", exist_ok=True)
    js("t.pen.near(true); t.pen.move(1500, 800, 0); 0")
    press("save")
    press("save")
    js("t.pen.near(false); 0")
    until(lambda: len(js("t.notices")) == 2)
    files = sorted(f for f in os.listdir(f"{home}/Pictures") if f.startswith("Markup "))
    check("two pictures, none over the other", 2, len(files))
    check("the message says where", sorted(f"Saved in Pictures: {f}" for f in files), sorted(js("t.notices")))
    picture = GdkPixbuf.Pixbuf.new_from_file(f"{home}/Pictures/{files[0]}")
    check("the whole screen in all its pixels", (2880, 1800), (picture.get_width(), picture.get_height()))
    check("with the ink, and without the mark", (True, False), (red(picture, 600, 200), red(picture, 1500, 800, 6)))
    for f in files:
        os.remove(f"{home}/Pictures/{f}")
    os.rmdir(f"{home}/Pictures")
    with open(f"{home}/Pictures", "w", encoding="utf-8") as f:
        f.write("not a folder")
    press("save")
    until(lambda: len(js("t.notices")) == 3)
    check("no place for it: it says so", "The picture could not be saved", js("t.notices")[-1])
    check("and Markup goes on", True, is_on())

    place = box("inkdock-markup-move")
    x, y = place["x"] + 20, place["y"] + 10
    js(f"t.drag({x}, {y}, {x + 300}, {y}); 0")
    until(lambda: box("inkdock-markup-panel")["x"] != panel["x"])
    time.sleep(0.2)
    check("the panel can be moved", True, box("inkdock-markup-panel")["x"] > panel["x"] + 200)
    press("fold")
    check("and folded up", True, box("inkdock-markup-panel")["height"] < 120 and box("inkdock-markup-undo") is None)
    press("fold")
    check("and unfolded", True, box("inkdock-markup-undo") is not None)
    press("end")
    check("End ends it", True, has_ended("the panel"))


def undone_to(y, step):
    return color_at(look(f"undone-{step}"), 600, y)


def alone():
    """Without the lower screen."""
    program = Program("Slides", "full")
    load()
    only_main()
    until(lambda: len(desk()["screens"]) == 1)
    time.sleep(0.5)
    js("t.taken = []; 0")
    before = desk()
    start()
    panel = box("inkdock-markup-panel")
    check("the panel is on the main screen", True, panel["y"] + panel["height"] <= 1200)
    look("alone")
    stroke([(300, 300), (900, 300)])
    check("one can write", True, red(look(), 600, 300))
    program.heard()
    press("thin", "pen")
    check("the pen works on the buttons", "thin", js("markup._tools.width"))
    check("and does not draw there", 1, js("markup._sheet.drawing.lines.length"))
    check("nor reach the slides", False, "press pen" in program.heard())
    stroke([(300, 400), (900, 400)])
    check("and writes again after it", 2, js("markup._sheet.drawing.lines.length"))
    stroke([(300, 500), (panel["x"] + 30, panel["y"] + 30)])
    check("a line may end over the panel", 3, js("markup._sheet.drawing.lines.length"))
    # Without going away in between, as when Markup is started with the pen.
    place = box("inkdock-markup-pause")
    x, y = place["x"] + 30, place["y"] + 30
    js(f"t.pen.near(true); t.pen.move({x}, {y}, 0); 0")
    for _ in range(2):
        settle()
        js("t.pen.tip(true); 0")
        time.sleep(0.05)
        js("t.pen.tip(false); 0")
    settle()
    check("the pen has paused it and gone on", True, js("Boolean(markup._layer)"))
    for x in (600, 610, 620):
        js(f"t.pen.move({x}, 600, 0); 0")
    js("t.pen.tip(true); t.pen.move(800, 600, 0.5); t.pen.tip(false); 0")
    settle()
    check("from the buttons straight to the slide", 4, js("markup._sheet.drawing.lines.length"))
    js("t.pen.near(false); 0")
    press("undo")
    os.makedirs(f"{os.environ['HOME']}/Pictures", exist_ok=True)
    press("save")
    until(lambda: js("t.notices").__len__() == 1)
    name = js("t.notices")[0].removeprefix("Saved in Pictures: ")
    picture = GdkPixbuf.Pixbuf.new_from_file(f"{os.environ['HOME']}/Pictures/{name}")
    at = (panel["x"] + panel["width"] / 2, panel["y"] + 4)
    check("the panel is not in the picture", (255, 255, 255), color_at(picture, *at))
    check("but still on the screen", False, color_at(look(), *at) == (255, 255, 255))
    press("fold", "pen")
    look("alone-folded")
    check("folded up it is small", True, box("inkdock-markup-panel")["height"] < 120)
    js("t.key('Escape'); 0")
    check("Escape ends it", True, has_ended("Escape"))
    look("alone-offer")
    press("bring-back", "pen")
    check("and the pen brings the ink back", (True, 3), (is_on(), js("markup._sheet.drawing.lines.length")))
    drop()
    check("nothing is left behind", before, desk())


def below():
    """What a program under the drawing gets."""
    load()
    slides = Program("Slides", "full")
    check("the slides are fullscreen", False, desk()["panel"] and not desk()["windows"][0][5])
    js("t.click(500, 500); t.tap(600, 600); t.key('Right'); 0")
    check("without the drawing", ["finger", "key", "mouse"], sorted({"finger" if "finger" in w else "key" if "key" in w else "mouse" for w in slides.heard() if "ready" not in w}))
    stroke([(300, 300), (400, 300)])
    check("and the pen", True, "press pen" in slides.heard())
    start()
    time.sleep(0.8)
    js("t.click(500, 500); 0")
    check("just after the start the mouse works", True, "press mouse" in slides.heard())
    stroke([(300, 300), (400, 300), (500, 300)])
    check("while drawing, no press of the pen reaches the slides", False, "press pen" in slides.heard())
    check("the ink is over the fullscreen slides", True, red(look("over-slides"), 400, 300))
    # Down in the same moment as it comes near, and at another place.
    js("t.pen.near(true); t.pen.tip(true); 0")
    js("t.pen.move(900, 500, 0.5); t.pen.move(950, 500, 0.5); t.pen.tip(false); t.pen.near(false); 0")
    check("nor does a quick tap", False, "press pen" in slides.heard())
    js("t.click(700, 700); 0")
    check("the mouse does", True, "press mouse" in slides.heard())
    js("t.tap(700, 750); 0")
    check("a finger does", True, "press finger" in slides.heard())
    js("t.key('Right'); 0")
    check("the keyboard does", ["key Right"], slides.heard())
    check("the ink stays meanwhile", True, red(look(), 400, 300))
    js("t.pen.near(true); t.pen.move(300, 500, 0); 0")
    settle()
    slides.heard()
    js("t.tap(700, 750); t.click(710, 760); 0")
    heard = slides.heard()
    check("a palm while the pen is near does not", False, "press finger" in heard)
    check("nor does the mouse, meanwhile", False, "press mouse" in heard)
    check("the pen is silent for a while: all works again", True, until(lambda: not desk()["isReactive"], 4))
    js("t.tap(700, 750); 0")
    check("then a finger is heard", True, "press finger" in slides.heard())
    # It presses without moving, and is silent again.
    js("t.pen.tip(true); 0")
    check("a pen that only presses is heard", True, until(lambda: desk()["isReactive"], 1))
    check("and when it is silent again, all works again", True, until(lambda: not desk()["isReactive"], 4))
    slides.heard()
    js("t.click(720, 760); 0")
    check("then the mouse is heard", True, "press mouse" in slides.heard())
    js("t.pen.tip(false); 0")
    until(lambda: not desk()["isReactive"], 4)
    # It comes near again without having gone. Any mistake is in GNOME's log.
    js("t.pen.near(true); 0")
    time.sleep(0.4)
    check("near again without a movement: Markup is still on", True, is_on())
    js("t.pen.near(false); 0")
    # Held down for a while, as one does without thinking.
    for seconds in (0.7, 1.2):
        start()
        slides.heard()
        js("t.hold('Escape', true); 0")
        check("Escape ends Markup", True, until(lambda: not is_on()))
        time.sleep(seconds)
        js("t.hold('Escape', false); 0")
        check(f"held for {seconds} s, it does not reach the slides", [], [k for k in slides.heard() if "key" in k])
    js("t.key('Escape'); 0")
    check("the next one does", ["key Escape"], slides.heard())
    stroke([(300, 300), (400, 300)])
    check("the pen reaches the slides again", True, "press pen" in slides.heard())


def ends():
    """Every way it can go wrong ends with a desktop that works."""
    load()
    program = Program("Slides", "full")
    # GNOME keeps some of its own parts once they were used.
    for name in ("overview.show", "overview.hide", "openRunDialog"):
        js(f"Main.{name}(); 0")
        time.sleep(0.4)
    js("t.key('Escape'); 0")
    time.sleep(0.4)
    clean = desk()

    def is_clean(what):
        until(lambda: not is_on())
        check(f"{what}: nothing is left behind", clean, desk())
        program.heard()
        stroke([(300, 300), (400, 300)])
        js("t.click(500, 500); t.key('a'); 0")
        heard = program.heard()
        works = [w in heard for w in ("press pen", "press mouse", "key a")]
        check(f"{what}: the desktop works", [True] * 3, works)

    def lines():
        return js("markup._sheet.drawing.lines.length")

    start()
    js("t.pen.near(true); t.pen.move(300, 300, 0); t.pen.tip(true); t.pen.move(400, 300, 0.5); 0")
    until(lambda: js("Boolean(markup._sheet.drawing.live)"), 1)
    js("t.key('Escape'); 0")
    check("Escape in the middle of a line ends it", True, has_ended("Escape"))
    js("t.pen.tip(false); t.pen.near(false); 0")
    check("the ink is gone", False, red(look("bring-back"), 350, 300, 3))
    check("it can be brought back", True, box("inkdock-markup-bring-back") is not None)
    program.heard()
    js("t.key('Escape'); 0")
    check("the next Escape reaches the slides", ["key Escape"], program.heard())
    press("bring-back")
    check("Bring back", (True, 1, True), (is_on(), lines(), red(look(), 350, 300)))
    press("undo")
    check("with Undo", 0, lines())
    drop()
    is_clean("Escape")

    start()
    js("t.key('Escape'); 0")
    check("without ink there is nothing to bring back", True, has_ended("Escape") and not desk()["buttons"])
    is_clean("Escape without ink")

    js("markup.offerFor = 1; 0")
    start()
    stroke([(300, 300), (400, 300)])
    end()
    check("the button offers it too", True, desk()["buttons"])
    check("for a while", True, until(lambda: not desk()["buttons"], 3))
    check("and then it is forgotten", None, js("markup._kept"))
    is_clean("the offer is over")
    js("markup.offerFor = 5; 0")

    start()
    stroke([(300, 300), (400, 300)])
    end()
    js("Main.sessionMode.pushMode('unlock-dialog'); 0")
    check("the lock screen forgets it", True, until(lambda: js("markup._kept") is None))
    js("Main.sessionMode.popMode('unlock-dialog'); 0")
    until(lambda: js("Boolean(globalThis.t)"))
    is_clean("locked during the offer")

    start()
    js("markup._sheet._paper.add = () => { throw new Error('a mistake made by the test'); }; 0")
    stroke([(300, 300), (400, 300)])
    check("a mistake while drawing ends it", True, has_ended("a mistake in the program"))
    is_clean("a mistake")

    start()
    js("markup._sheet.undo = () => { throw new Error('a mistake made by the test'); }; 0")
    press("undo")
    check("a mistake of a button ends it", True, has_ended("a mistake in the program"))
    is_clean("a mistake of a button")

    for part in ("ink", "pen"):
        start()
        stroke([(300, 300), (400, 300)])
        js(f"t.find('inkdock-markup-{part}').destroy(); 0")
        check(f"GNOME removes the {part}", True, has_ended("GNOME removed a part of it"))
        is_clean(f"without the {part}")

    start()
    js("t.find('inkdock-markup-panel').destroy(); 0")
    check("without the panel it ends", True, has_ended("the panel has gone"))
    is_clean("without the panel")

    start()
    js("Main.overview.show(); 0")
    until(lambda: desk()["overview"])
    js("t.key('Escape'); 0")
    check("Escape ends it in the overview too", True, has_ended("Escape"))
    js("Main.overview.hide(); 0")
    until(lambda: not desk()["overview"])
    is_clean("the overview")

    start()
    js("Main.openRunDialog(); 0")
    time.sleep(0.3)
    js("t.key('Escape'); 0")
    check("and with a question of GNOME open", True, has_ended("Escape"))
    js("t.key('Escape'); 0")
    is_clean("a question")

    start()
    press("pause")
    js("t.key('Escape'); 0")
    check("and during a pause", True, has_ended("Escape"))
    is_clean("a pause")

    start()
    stroke([(300, 300), (400, 300)])
    js("Main.sessionMode.pushMode('unlock-dialog'); 0")
    check("the lock screen ends it", True, until(lambda: not is_on()) and not desk_locked())
    js("markup.start(); 0")
    check("and it does not start there", False, is_on())
    js("Main.sessionMode.popMode('unlock-dialog'); 0")
    # GNOME turns extensions off meanwhile, also the helper of this test.
    until(lambda: js("Boolean(globalThis.t)"))
    is_clean("the lock screen")

    js("globalThis.held = global.display.grab_accelerator('Escape', 0); 0")
    start()
    check("without Escape it does not start", False, is_on())
    check("and says so", "Markup could not start", js("t.notices.at(-1)"))
    js("global.display.ungrab_accelerator(held); 0")
    is_clean("no Escape")

    js("markup.problem = 'Not tested'; markup.start(); markup.problem = ''; 0")
    check("nor with a GNOME it was not tested with", (False, "Not tested"), (is_on(), js("t.notices.at(-1)")))
    is_clean("another GNOME")

    js("for (let i = 0; i < 20; i++) { markup.start(); markup.end('the button'); } 0")
    is_clean("20 times")

    start()
    stroke([(300, 300), (400, 300)])
    only_main()
    check("other screens end it", True, has_ended("the screens changed"))
    until(lambda: len(desk()["screens"]) == 1)
    time.sleep(0.5)
    press("bring-back")
    check("the ink can come back if the main screen is the same", (True, 1), (is_on(), lines()))
    drop()

    start()
    stroke([(300, 300), (400, 300)])
    js("markup.destroy(); 0")
    now = desk()
    check("turned off: nothing is left behind", (False, False, False), (now["ink"], now["pen"], now["buttons"]))


def offer():
    """After the end: one small button for five seconds, and nothing in the way."""
    load()
    program = Program("Slides", "full")
    clean = desk()

    def offered():
        """Markup ended with ink on it. Returns when."""
        start()
        until(is_on)
        stroke([(300, 300), (400, 300)])
        end()
        at = time.monotonic()
        until(lambda: is_drawn(box("inkdock-markup-bring-back")))
        settle()
        program.heard()
        return at

    def is_gone(seconds=0.6):
        return until(lambda: not desk()["buttons"], seconds)

    def names():
        return js("(() => { const o = []; const f = (a) => { if (!a.visible) return; if (a.name) o.push(a.name); a.get_children().forEach(f); }; f(t.find('inkdock-markup-panel')); return o; })()")

    check("it is for five seconds", 5, js("markup.offerFor"))
    offered()
    button = box("inkdock-markup-bring-back")
    check("nothing but the button", ["inkdock-markup-panel", "inkdock-markup-bring-back"], names())
    check("and nothing around it", button, box("inkdock-markup-panel"))
    check("small, and large enough for a finger", (True, True), (button["width"] <= 130 and button["height"] <= 90, button["width"] >= 76 and button["height"] >= 76))
    check("without animations the line does not move, so it is not there", None, box("inkdock-markup-left"))
    look("offer", all_screens=True)
    drop()

    at = offered()
    time.sleep(max(at + 3.5 - time.monotonic(), 0))
    check("still there after some seconds", True, desk()["buttons"])
    gone = is_gone(4)
    check("gone after five, without animations too", (True, True), (gone, 4 < time.monotonic() - at < 6.5))
    check("and the ink with it", None, js("markup._kept"))

    js("t.animate(true); 0")
    check("animations are on", True, until(lambda: js("t.hasAnimations()")))
    offered()
    wide = js("t.find('inkdock-markup-left').scale_x")
    time.sleep(1.5)
    less = js("t.find('inkdock-markup-left').scale_x")
    check("the line gets shorter", (True, True), (0.5 < wide <= 1, 0.15 < wide - less < 0.6))
    look("offer-line", all_screens=True)
    press("bring-back")
    check("Bring back while it does", (True, 1), (is_on(), js("markup._sheet.drawing.lines.length")))
    drop()
    js("t.animate(false); 0")

    for what, work, heard in (
        ("a tap", "t.tap(700, 600)", "press finger"),
        ("a click", "t.click(700, 600)", "press mouse"),
        ("a right click", "t.point(700, 600); t.button(3, true); t.button(3, false)", "press mouse"),
        ("a tap beside the button", f"t.tap({button['x'] + button['width'] + 40}, {button['y'] + 5})", None),
    ):
        offered()
        js(f"{work}; 0")
        check(f"{what}: it is gone at once", True, is_gone())
        check(f"{what}: and the ink with it", None, js("markup._kept"))
        if heard:
            check(f"{what}: the program has got it", True, heard in program.heard())
    offered()
    stroke([(700, 600), (800, 600)])
    check("a stroke of the pen: it is gone at once", True, is_gone())
    now = program.heard()
    check("and the program has got all of it", (True, True), ("press pen" in now, "release pen" in now))

    # Only the mouse or a key moving is no tap. Nor is a palm beside the pen.
    offered()
    js("t.point(600, 600); t.key('Right'); 0")
    settle()
    js("t.window('Slides').activate(global.get_current_time()); 0")
    settle()
    check("the mouse, a key and another window in front leave it there", (True, True), (desk()["buttons"], "key Right" in program.heard()))
    js("t.pen2.near(true); t.pen2.move(900, 1500, 0); 0")
    js("t.tap(1200, 1600); 0")
    check("a palm beside the pen too", False, is_gone(0.5))
    js("t.pen2.near(false); 0")
    press("bring-back", "pen2")
    check("so that the pen can tap it", True, until(is_on))
    drop()
    check("nothing is left behind", {**clean, "focus": None}, {**desk(), "focus": None})


def offer_looks():
    """"Bring back" in every theme, over white and over black, on both screens."""
    until(lambda: js("Main.extensionManager.lookup('inkdock@inkdock.org')?.state") == 1)
    js("t.adopt(); t.animate(true); 0")
    Program("White")
    settle()
    Program("Black", "black")
    settle()
    looks = {name: {"theme": name} for name in ("glass-dark", "dark", "light", "raised-dark", "raised-light", "outline")}
    looks |= {
        f"custom-{clear}-{height}": {"theme": "custom", "custom-transparency": clear, "custom-height": height}
        for clear, height in (("solid", "high"), ("very", "flat"), ("complete", "flat"), ("complete", "high"))
    }

    def light(pixel):
        r, g, b = (v / 255 / 12.92 if v <= 10 else ((v / 255 + 0.055) / 1.055) ** 2.4 for v in pixel)
        return 0.2126 * r + 0.7152 * g + 0.0722 * b

    def contrast(one, other):
        dark, bright = sorted((light(one), light(other)))
        return (bright + 0.05) / (dark + 0.05)

    def shot(name, x, y, width, height):
        settle()
        path = f"{TMP}/offer.png"
        js(f"t.picture({json.dumps(path)}, false, {json.dumps([round(v) for v in (x, y, width, height)])}); 0")
        until(lambda: js("t.isSaved"), 10)
        picture = GdkPixbuf.Pixbuf.new_from_file(path)
        if folder := os.environ.get("INKDOCK_UI_SHOTS"):
            picture.savev(f"{folder}/offer-{name}.png", "png", [], [])
        scale = picture.get_width() / round(width)
        data, step, n = picture.get_pixels(), picture.get_rowstride(), picture.get_n_channels()
        return lambda px, py: tuple(data[int(py * scale) * step + int(px * scale) * n :][:3])

    def each(where):
        js("markup._settings.set_boolean('markup-ask', false); markup.offerFor = 60; 0")
        start()
        until(is_on)
        stroke([(300, 300), (400, 300)])
        end()
        until(lambda: is_drawn(box("inkdock-markup-bring-back")))
        bad = {}
        for name, values in looks.items():
            for key, value in values.items():
                js(f"t.settings.set_string('{key}', '{value}'); 0")
            time.sleep(0.15)
            for title, below in (("White", 255), ("Black", 0)):
                js(f"t.window('{title}').activate(global.get_current_time()); 0")
                settle()
                b = box("inkdock-markup-bring-back")
                at = shot(f"{where}-{name}-{title}", b["x"] - 12, b["y"] - 12, b["width"] + 24, b["height"] + 24)
                back = at(12 + 7, 12 + b["height"] / 2)
                inside = [at(12 + 8 + x / 2, 12 + y / 2) for x in range(int(2 * b["width"]) - 32) for y in range(90, int(2 * b["height"]) - 24)]
                words = max(contrast(back, p) for p in inside)
                # The line is as clear as the words.
                wrong = [
                    f"words {words:.1f}" if words < 4.5 else "",
                    "something beside the button" if at(4, 12 + b["height"] / 2) != (below,) * 3 else "",
                    "no line" if not is_drawn(box("inkdock-markup-left")) else "",
                    "not as large as its background" if box("inkdock-markup-panel") != b else "",
                ]
                if any(wrong):
                    bad[f"{name} over {title}"] = [w for w in wrong if w]
        check(f"{where}: clear in every theme, and nothing else there", {}, bad)
        js("t.settings.reset('theme'); markup._forget(); 0")

    def move(index):
        for title in ("White", "Black"):
            for step in (f"move_to_monitor({index})", "make_fullscreen()"):
                js(f"t.window('{title}').{step}; 0")
                time.sleep(0.3)
                settle()

    move(1)
    each("lower screen")
    move(0)
    only_main()
    until(lambda: len(desk()["screens"]) == 1)
    time.sleep(0.5)
    each("main screen")


def joints():
    """The pieces of a line must not show. The same line in one piece and in many
    has to be the same picture, or there are dots where the pieces meet."""
    load()
    Program("Slides", "full")
    on_screen("Other", 2)

    def draw(points, wide, is_wet, finishes):
        """Places and half the widths in pixels of the screen with the ink."""
        js(f"""(() => {{
          const sheet = markup._sheet;
          sheet.start([0.88, 0.11, 0.14], {json.dumps(is_wet)});
          for (const [x, y, radius] of {json.dumps([[*p, wide] if len(p) == 2 else p for p in points])})
            sheet.add({{ x, y, radius }});
          if ({json.dumps(finishes)}) sheet.finish();
        }})(); 0""")

    def taken():
        settle()
        path = f"{TMP}/joints.png"
        x, y, scale = js("[markup._sheet.place.x, markup._sheet.place.y, markup._sheet._scale]")
        js(f"t.picture({json.dumps(path)}, false, {json.dumps([x + 96, y + 96, 480, 240])}); 0")
        until(lambda: js("t.isSaved"), 10)
        picture = GdkPixbuf.Pixbuf.new_from_file(path)
        data, step, n = picture.get_pixels(), picture.get_rowstride(), picture.get_n_channels()
        # Green alone: white paper has all of it, the ink nearly none.
        return [data[y * step + 1 : y * step + picture.get_width() * n : n] for y in range(picture.get_height())]

    def apart_by(one, other):
        return max(abs(a - b) for rows in zip(one, other) for a, b in zip(*rows))

    def between(start, end, count):
        return [[a + (b - a) * i / count for a, b in zip(start, end)] for i in range(count + 1)]

    def ring(count):
        turns = [2 * math.pi * 0.9 * i / count for i in range(count + 1)]
        return [[330.3 + 110 * math.cos(a), 290.6 + 110 * math.sin(a)] for a in turns]

    def wipe():
        js("markup._sheet.clear(); 0")

    def compare(what, *lines):
        # Each number is the largest difference of a pixel, of 255.
        found, line = {}, ([200.3, 210.7], [640.9, 330.2])
        shapes = {
            "straight": lambda _: (between(*line, 1), between(*line, 90)),
            "close": lambda _: (between(*line, 1), between(*line, 700)),
            "round": lambda _: (ring(900), ring(110)),
            "wider": lambda w: [between([*line[0], w], [*line[1], w * 3], n) for n in (1, 90)],
        }
        for kind, wide, name in lines:
            whole, parts = shapes[name](wide)
            is_wet = kind == "highlighter"
            draw(whole, wide, is_wet, True)
            good = taken()
            wipe()
            draw(parts, wide, is_wet, False)
            live = taken()
            js("markup._sheet.finish(); 0")
            done = taken()
            js("markup._sheet.undo(); markup._sheet.redo(); 0")
            again = taken()
            wipe()
            found[f"{kind} {wide} {name}"] = [apart_by(good, now) for now in (live, done, again)]
        note(f"{what}, differences while it is drawn, after it, and after Undo and Redo: {found}")
        check(f"{what}: no dots where the pieces meet", {}, {k: v for k, v in found.items() if max(v) > 16})
        # A highlighter over itself, and a pen that goes back on its own line.
        draw([[200, 200], [500, 200], [500, 300], [350, 300], [350, 150]], 8, True, True)
        now = taken()
        scale = js("markup._sheet._scale")
        clear, crossed = (now[round(200 - 96 * scale)][round(x - 96 * scale)] for x in (250, 350))
        check(f"{what}: the highlighter is no darker where it crosses itself", clear, crossed)
        wipe()

    js("markup._settings.set_string('markup-screen', t.screens()[0].id); t.starts['markup-ask'] = false; 0")
    start()
    until(is_on)
    pens = [("pen", wide, name) for wide, name in ((0.8, "straight"), (1.5, "close"), (1.5, "round"), (3, "wider"), (8, "straight"))]
    compare("main screen", *pens, ("highlighter", 8, "straight"), ("highlighter", 8, "close"))
    drop()
    js("markup._settings.set_string('markup-screen', t.screens()[2].id); 0")
    start()
    until(lambda: is_on() and desk()["copy"])
    compare("other screen", ("pen", 1.5, "straight"), ("highlighter", 8, "round"))
    # And in a picture that is saved.
    os.makedirs(f"{os.environ['HOME']}/Pictures", exist_ok=True)
    for parts in (1, 90):
        draw(between([200.3, 210.7], [640.9, 330.2], parts), 1.5, False, True)
        picture = save_picture()
        if parts == 1:
            good = picture
        wipe()
    data, other = good.get_pixels(), picture.get_pixels()
    worst = max(abs(a - b) for a, b in zip(data, other))
    note(f"saved picture, difference: {worst}")
    check("none in a saved picture", True, worst <= 16)
    drop()


def odd():
    """Moments that a review of the code found."""
    load()
    program = Program("Slides", "full")
    clean = desk()

    def lines():
        return js("markup._sheet.drawing.lines.length")

    def broken(what, act):
        """The drawing itself fails, so its last steps fail too."""
        start()
        js("markup._sheet._paper._shape = () => { throw new Error('a mistake made by the test'); }; 0")
        js("globalThis.oldLayer = markup._layer; 0")
        act()
        check(f"{what} ends it", True, has_ended("a mistake in the program"))
        check(f"{what}: the pen layer has gone", (clean, None), (desk(), js("oldLayer.actor?.name ?? null")))
        start()
        stroke([(300, 300), (400, 300)])
        check(f"{what}: the next time works", 1, lines())
        drop()

    down = "t.pen.near(true); t.pen.move(300, 300, 0); t.pen.tip(true); "
    broken("a drawing that fails", lambda: stroke([(300, 300), (400, 300)]))
    broken("the same with Pause", lambda: (js("markup._sheet.drawing.start([1, 0, 0], false); markup._sheet.drawing.add({ x: 5, y: 5, radius: 2 }); 0"), press("pause")))

    # Held still for longer than a pen that has gone would be waited for.
    start()
    js(f"{down} t.pen.move(400, 300, 0.5); 0")
    time.sleep(2.2)
    js("t.tap(700, 900); 0")
    check("meanwhile a finger works", True, "press finger" in program.heard())
    for x in range(410, 800, 10):
        js(f"t.pen.move({x}, 300, 0.5); 0")
        time.sleep(0.01)
    js("t.pen.tip(false); t.pen.near(false); 0")
    settle()
    check("a pen that rested in a line writes on", True, red(look("rested"), 700, 300))

    press("clear")
    press("thin")
    js(f"{down} t.pen.move(400, 300, 0.1); 0")
    press("highlighter")
    js("t.pen.move(1000, 300, 0.1); t.pen.tip(false); t.pen.near(false); 0")
    check("another tool during a line does not change the line", True, 1 <= thickness(look("tool-in-line"), 300) <= 3)
    drop()

    # GNOME's own message, which is just going away.
    start()
    js("Main.osdWindowManager.showOne(0, t.icon(), 'Volume', null, null); 0")
    settle()
    js("t.fade(); 0")
    press("save")
    check("Save leaves GNOME's messages alone", False, js("t.wasCut"))
    until(lambda: js("t.notices.length") > 0)
    js("Main.osdWindowManager.hideAll(); 0")

    files = f"{os.environ['HOME']}/Pictures"
    count = len(os.listdir(files))
    js("globalThis.sayIt = markup._notice; markup._notice = () => { markup._notice = sayIt; throw new Error('a mistake made by the test'); }; markup._save(); 0")
    # Two pictures in the same second have different names.
    time.sleep(1.5)
    check("a message that fails does not cost the picture", count + 1, len(os.listdir(files)))
    js("markup._notice = sayIt; 0")
    drop()

    # Shift comes down while Escape is held, so GNOME never says that it is up.
    start()
    js("t.hold('Escape', true); 0")
    until(lambda: not is_on())
    js("t.hold('Shift_L', true); t.hold('Escape', false); t.hold('Shift_L', false); 0")
    time.sleep(1.5)
    program.heard()
    js("t.key('Escape'); 0")
    check("Shift during Escape: the next Escape reaches the slides", ["key Escape"], program.heard())

    start()
    stroke([(300, 300), (400, 300)])
    end()
    time.sleep(0.2)
    js("globalThis.held = global.display.grab_accelerator('Escape', 0); 0")
    press("bring-back")
    check("Bring back without Escape says so", (False, "Markup could not start"), (is_on(), js("t.notices.at(-1)")))
    js("global.display.ungrab_accelerator(held); 0")
    check("and still has the ink", True, box("inkdock-markup-bring-back") is not None)
    if box("inkdock-markup-bring-back"):
        press("bring-back")
        check("for the next try", 1, lines())
    drop()

    # Before GNOME has drawn "Bring back". Its log must stay empty.
    for _ in range(10):
        start()
        stroke([(300, 300), (400, 300)])
        js("markup.end('the button'); markup._forget(); 0")
    settle()

    # A finger holds the panel while the lower screen goes away.
    start()
    stroke([(300, 300), (400, 300)])
    place = box("inkdock-markup-move")
    x, y = place["x"] + 20, place["y"] + 10
    js(f"t.finger.notify_touch_down(t.now(), 0, {x}, {y}); 0")
    for i in range(1, 6):
        js(f"t.finger.notify_touch_motion(t.now(), 0, {x + 20 * i}, {y}); 0")
    settle()
    only_main()
    until(lambda: len(desk()["screens"]) == 1)
    time.sleep(0.5)
    js("t.finger.notify_touch_up(t.now(), 0); 0")
    settle()
    place = box("inkdock-markup-bring-back")
    check("held while its screen goes: Bring back is on a screen", True, place is not None and place["y"] + place["height"] <= 1200)
    js("markup._forget(); t.taken = []; 0")

    # With one screen the pen can move the panel, also when it is faster.
    start()
    first = box("inkdock-markup-panel")
    place = box("inkdock-markup-move")
    x, y = place["x"] + 20, place["y"] + 10
    js(f"t.pen.near(true); t.pen.move({x}, {y}, 0); 0")
    settle()
    js("t.pen.tip(true); 0")
    settle()
    for i in range(1, 8):
        js(f"t.pen.move({x}, {y - 100 * i}, 0.5); 0")
    settle()
    js("t.pen.tip(false); t.pen.near(false); 0")
    settle()
    check("the pen can move the panel fast", True, box("inkdock-markup-panel")["y"] < first["y"] - 500)
    check("and draws nothing with it", 0, lines())
    drop()


def only_main():
    """Takes the other screens away."""
    path = "/org/gnome/Mutter/DisplayConfig"
    serial, monitors, _, _ = call(DISPLAY, path, DISPLAY, "GetCurrentState")
    mode = next(m[1][0][0] for m in monitors if m[0][0] == MAIN)
    area = [(0, 0, 1.5, 0, True, [(MAIN, mode, {})])]
    call(DISPLAY, path, DISPLAY, "ApplyMonitorsConfig", "(uua(iiduba(ssa{sv}))a{sv})", serial, 1, area, {})


def real():
    """InkDock as it is installed, with its own settings and toolbar."""
    until(lambda: js("Main.extensionManager.lookup('inkdock@inkdock.org')?.state") == 1)
    js("t.adopt(); 0")
    # The description of the pressure must not change events for all of GNOME.
    js("globalThis.kinds = []; globalThis.seeing = global.stage.connect('captured-event', (_, e) => { kinds.push(typeof e.type); return false; }); t.click(700, 500); 0")
    settle()
    check("events are what they were for the rest of GNOME", ["function"], js("[...new Set(kinds)]"))
    js("global.stage.disconnect(seeing); 0")
    program = Program("Slides", "full")
    check("after the login Markup is off", False, is_on())
    js("t.settings.set_strv('chosen-buttons', ['markup']); 0")
    until(lambda: box("inkdock-markup"))
    settle()

    def button(pen="pen2"):
        place = box("inkdock-markup")
        x, y = place["x"] + place["width"] / 2, place["y"] + place["height"] / 2
        stroke([(x, y), (x + 1, y)], pen)

    button()
    check("the pen of the lower screen starts it on the toolbar", True, until(is_on))
    until(lambda: js("Boolean(markup._pressure)"))
    stroke([(300, 300), (900, 300)], pressure=0.05)
    picture = look("real")
    check("a thin red line", (True, True), (red(picture, 800, 300, 1), 1 <= thickness(picture, 300) <= 3))
    check("the slides keep the keyboard", "Slides", desk()["focus"])
    press("highlighter")
    for theme in ("light", "outline", "custom", "glass-dark"):
        js(f"t.settings.set_string('theme', '{theme}'); 0")
        time.sleep(0.3)
        check(f"{theme}: the ink stays, and the tool", (True, True, "highlighter"), (is_on(), red(look(), 800, 300, 1), js("markup._tools.kind")))
    press("highlighter")
    press("undo")
    check("then Undo still works", False, red(look(), 800, 300, 1))
    press("redo")
    stroke([(300, 400), (900, 400)], pressure=0.05)
    check("and the pen", (True, True), tuple(red(look(), 800, y, 1) for y in (300, 400)))
    js("t.settings.reset('theme'); 0")
    program.heard()
    js("t.key('Right'); 0")
    check("and hear the next key", ["key Right"], program.heard())
    button()
    check("one more tap ends it", True, until(lambda: not is_on()))
    check("and the ink is gone", False, red(look(), 600, 300, 3))
    js("markup._forget(); t.settings.set_string('markup-color', 'blue'); t.settings.set_string('markup-width', 'thick'); 0")
    button()
    until(is_on)
    stroke([(300, 300), (900, 300)], pressure=1)
    check("the color and width from Settings", (28, 95, 214), color_at(look(), 600, 303))

    js("t.pen.near(true); t.pen.move(300, 500, 0); t.pen.tip(true); t.pen.move(400, 500, 0.5); 0")
    subprocess.run(["gnome-extensions", "disable", "inkdock@inkdock.org"], check=True)
    until(lambda: not desk()["ink"])
    js("t.pen.tip(false); t.pen.near(false); 0")
    now = desk()
    check("the emergency command in the middle of a line: all is gone", (False,) * 3, (now["ink"], now["pen"], now["buttons"]))
    program.heard()
    stroke([(300, 300), (400, 300)])
    js("t.click(500, 500); t.key('Escape'); 0")
    heard = program.heard()
    check("and the desktop works", [True] * 3, [w in heard for w in ("press pen", "press mouse", "key Escape")])
    js("t.settings = null; 0")
    subprocess.run(["gnome-extensions", "enable", "inkdock@inkdock.org"], check=True)
    # The slides still fill the main screen, which must not hide the lower one's.
    check("on again, the toolbar is back beside full-screen slides", True, bool(until(lambda: box("inkdock-markup"))))
    js("t.adopt(); 0")
    check("and Markup is off", False, is_on())
    js("t.settings.set_string('toolbar-screen', 'main'); 0")
    check("a toolbar on the main screen stays off the slides", True, until(lambda: not box("inkdock-markup")))
    time.sleep(0.5)
    check("and does not come later", None, box("inkdock-markup"))
    js("t.settings.reset('toolbar-screen'); 0")
    check("back on the lower screen it is there", True, bool(until(lambda: box("inkdock-markup"))))


def upper(what):
    """Taps a button of the toolbar with a finger."""
    # After a start Markup waits a moment for a pen that may be near.
    until(lambda: not desk()["isReactive"])
    place = until(lambda: is_drawn(box(f"inkdock-{what}"))) and box(f"inkdock-{what}")
    js(f"t.tap({place['x'] + place['width'] / 2}, {place['y'] + place['height'] / 2}); 0")
    settle()


def apart(one, other):
    return (
        one["x"] + one["width"] <= other["x"]
        or other["x"] + other["width"] <= one["x"]
        or one["y"] + one["height"] <= other["y"]
        or other["y"] + other["height"] <= one["y"]
    )


def own_on_main(**values):
    """InkDock as it is installed, with its toolbar on the main screen."""
    until(lambda: js("Main.extensionManager.lookup('inkdock@inkdock.org')?.state") == 1)
    js("t.adopt(); t.settings.set_strv('chosen-buttons', ['markup']); t.settings.set_string('toolbar-screen', 'main'); 0")
    js("t.settings.set_boolean('auto-hide-main', false); 0")
    until(lambda: js("Boolean(markup._pressure)"))
    os.makedirs(f"{os.environ['HOME']}/Pictures", exist_ok=True)
    until(lambda: is_drawn(box("inkdock-toolbar")) and box("inkdock-toolbar")["y"] < 1000)


def save_picture():
    folder = f"{os.environ['HOME']}/Pictures"
    old = set(os.listdir(folder))
    js("Main.osdWindowManager.hideAll(); 0")
    press("save")
    until(lambda: set(os.listdir(folder)) - old and js("Main.osdWindowManager._osdWindows.some((w) => w.visible)"))
    time.sleep(0.3)
    return GdkPixbuf.Pixbuf.new_from_file(f"{folder}/{(set(os.listdir(folder)) - old).pop()}")


def told():
    """The message that can be seen in the panel, wherever it is there."""
    found = js("['hint', 'news'].map((n) => t.find(`inkdock-markup-${n}`)).filter((a) => a?.is_mapped() && !a.text.startsWith('Hold')).map((a) => a.text)")
    return found[0] if found else ""


def on_main_screen():
    """What is the same with and without a lower screen: Markup and the toolbar
    are on one screen."""
    toolbar, panel = box("inkdock-toolbar"), box("inkdock-markup-panel")
    check("the toolbar does not cover the panel", True, apart(toolbar, panel))
    stroke([(100, 700), (900, 700)], pressure=1)
    picture = look()
    check("the pen writes over the toolbar too", (True, True), (red(picture, 150, 700, 2), red(picture, 600, 700, 2)))
    bare = color_at(picture, 20, 1000)
    saved = save_picture()
    check("Save picture has the ink", True, red(saved, 600, 700, 2))
    at = box("inkdock-sign")
    spot = (at["x"] + 8, at["y"] + at["height"] / 2)
    check("but not the toolbar", False, color_at(saved, *spot) == color_at(picture, *spot))
    check("which is still on the screen", bare, color_at(look(), 20, 1000))
    js("Main.osdWindowManager.hideAll(); 0")
    press("pause")
    upper("number-pad")
    check("in a pause the toolbar works", True, until(lambda: box("inkdock-pad") is not None))
    upper("number-pad")
    press("pause")
    upper("number-pad")
    check("and with a finger while Markup is on", True, until(lambda: box("inkdock-pad") is not None))
    pad = box("inkdock-pad")
    check("the number pad does not cover the panel", True, apart(pad, box("inkdock-markup-panel")))
    if pad["y"] < 1200:
        now = save_picture()
        spots = [(pad["x"] + pad["width"] * i / 20, pad["y"] + pad["height"] / 2) for i in range(1, 20)]
        check("nor is the number pad in a saved picture", [color_at(saved, *spot) for spot in spots], [color_at(now, *spot) for spot in spots])
    upper("number-pad")
    js("t.key('Escape'); 0")
    check("Escape ends it", True, has_ended("Escape"))
    check("the toolbar does not cover Bring back", True, apart(box("inkdock-toolbar"), box("inkdock-markup-panel")))
    press("bring-back")
    check("Bring back", (True, 1), (is_on(), js("markup._sheet.drawing.lines.length")))


def hidden_under(edge):
    """The toolbar hides by itself, and the copy covers the screen. `edge` is its
    x, and the way in."""
    js("t.settings.set_boolean('auto-hide-main', true); 0")
    until(lambda: box("inkdock-tab") is not None, 8)
    is_away = "t.find('inkdock-tab').visible && !t.find('inkdock-sign')?.is_mapped()"
    check("the toolbar is away", True, until(lambda: js(is_away), 8))
    x, inward = edge
    js(f"t.drag({x}, 700, {x + inward * 300}, 705); 0")
    settle()
    time.sleep(0.4)
    check("a swipe on the copy does not bring it unseen", True, js(is_away))
    js(f"t.point(960, 700); t.point({x}, 700); 0")
    time.sleep(0.6)
    check("nor does the mouse", True, js(is_away))
    js("t.point(960, 700); 0")
    press("pause")
    js(f"t.drag({x}, 700, {x + inward * 300}, 705); 0")
    settle()
    check("in a pause a swipe brings it", True, until(lambda: box("inkdock-sign") is not None))
    press("pause")
    js("t.settings.set_boolean('auto-hide-main', false); 0")
    until(lambda: box("inkdock-sign") is not None)


def is_on_one_screen():
    """Whether Markup's panel is wholly on the screen that it begins on."""
    at = box("inkdock-markup-panel")
    for x, y, w, h, _ in desk()["screens"]:
        if x <= at["x"] < x + w and y <= at["y"] < y + h:
            return at["x"] + at["width"] <= x + w and at["y"] + at["height"] <= y + h
    return False


def on_copy_of(index):
    """Another screen while the toolbar is on the one with the copy."""
    before = look(all_screens=True)
    upper("markup")
    press(f"screen-{index}")
    until(lambda: desk()["copy"])
    toolbar = box("inkdock-toolbar")
    picture = look(all_screens=True)
    at = box("inkdock-sign")
    spot = (at["x"] + 8, at["y"] + at["height"] / 2)
    check("the toolbar is under the copy", False, color_at(picture, *spot) == color_at(before, *spot))
    there = js("markup._sheet.place")
    places = [(there["x"] + x, y) for x in (1, 20, 60, 100, 150) for y in (200, 500, 900)]
    same = [color_at(picture, *p) == color_at(before, *p) for p in places]
    check("and nothing of it is on the other screen", [True] * len(places), same)
    # The column for the zoom comes with the copy and makes the panel wider.
    check("the panel does not reach into another screen", True, is_on_one_screen())
    write((300, 420), (900, 420))
    picture = look(all_screens=True)
    check("the ink is on the other screen and in the copy", (True, True), (red(picture, there["x"] + 600, 420), red(picture, *on_copy(600, 420))))
    tools = box("inkdock-markup-panel")
    top = "(() => { let a = global.stage.get_actor_at_pos(t.Clutter.PickMode.REACTIVE, %s, %s); while (a && a.name !== 'inkdock-markup-panel') a = a.get_parent(); return Boolean(a); })()"
    check("the panel is on top", True, js(top % (tools["x"] + 30, tools["y"] + tools["height"] - 30)))
    check("away from the toolbar", True, apart(toolbar, tools))
    press("pause")
    check("Pause shows the toolbar again", True, color_at(look(all_screens=True), *spot) == color_at(before, *spot))
    press("pause")
    check("and Go on the copy", True, desk()["copy"])


def main_toolbar():
    """The laptop with a lower screen, but with the toolbar on the main one."""
    own_on_main()
    Program("Below")
    on_screen("Slides", 2, "slide")
    before = desk()
    upper("markup")
    press("screen-0")
    until(is_on)
    check("the panel is on the lower screen", True, box("inkdock-markup-panel")["y"] >= 1200)
    on_main_screen()
    upper("markup")
    check("its button on the toolbar ends it", True, until(lambda: not is_on()))
    js("markup._forget(); 0")
    on_copy_of(2)
    hidden_under((0, 1))
    js("t.key('Escape'); 0")
    check("Escape ends it", True, has_ended("Escape"))
    press("bring-back")
    check("Bring back, with the copy", (True, True), (is_on(), desk()["copy"]))
    press("screen")
    press("screen-0")
    check("back to the main screen", (True, False), (is_on(), desk()["copy"]))
    drop()
    js("t.settings.set_string('side', 'right'); 0")
    until(lambda: box("inkdock-sign")["x"] > 1600)
    on_copy_of(2)
    drop()
    js("t.settings.set_string('side', 'left'); 0")
    until(lambda: box("inkdock-sign")["x"] < 200)
    check("nothing is left behind", {**before, "focus": 0, "windows": 0}, {**desk(), "focus": 0, "windows": 0})


def lower_main():
    """The laptop's own upper screen is off, so the copy is on the lower one, with
    the toolbar. Then: what is said when the lower screen goes off."""
    own_on_main()
    js("t.settings.reset('toolbar-screen'); t.settings.set_boolean('auto-hide', true); 0")
    Program("Below")
    rest = (THIRD, 1920, 0, 1, 0)
    screens((LOWER, 0, 0, 1.5, 0), rest)
    until(lambda: len(desk()["screens"]) == 2)
    until(lambda: box("inkdock-tab") is not None, 8)
    time.sleep(0.5)
    js("markup.toggle(); 0")
    press("screen-1")
    until(lambda: desk()["copy"])
    is_away = "t.find('inkdock-tab').visible && !t.find('inkdock-sign')?.is_mapped()"
    until(lambda: js(is_away), 8)
    js("t.point(960, 300); t.point(0, 300); 0")
    time.sleep(0.6)
    check("on the lower screen too, the mouse does not bring the toolbar unseen", True, js(is_away))
    js("t.point(960, 300); inkdock._notice('dialog-warning-symbolic', 'A message'); 0")
    settle()
    check("and a message is in the panel", "A message", told())
    js("Main.osdWindowManager.hideAll(); 0")
    drop()

    screens(*OURS, rest)
    until(lambda: len(desk()["screens"]) == 3)
    time.sleep(0.5)
    js("markup.toggle(); 0")
    press("screen-2")
    until(lambda: desk()["copy"])
    # GNOME notices it seconds later. Until then nobody can see a message.
    js("const now = { camera: 'on', cameraProblems: [], microphone: 'on', brightness: 60, reason: '' }; inkdock._announce({ ...now, power: 'on' }, { ...now, power: 'off' }); 0")
    time.sleep(1)
    screens((MAIN, 0, 0, 1.5, 0), rest)
    check("the lower screen goes off: Markup ends", True, has_ended("the screens changed"))
    seen = "Main.osdWindowManager._osdWindows.filter((w) => w.visible).map((w) => [w._monitorIndex, w._label.text])"
    check("then the main screen says how to get it back", True, until(lambda: any(i == 0 and "Super+F8" in text for i, text in js(seen))))
    time.sleep(2)
    check("and still does after two seconds", True, any(i == 0 and "Super+F8" in text for i, text in js(seen)))


def bare():
    """A laptop without a lower screen, first with an external one."""
    own_on_main()
    js("t.settings.reset('toolbar-screen'); 0")
    Program("Below")
    on_screen("Slides", 1, "slide")
    before = desk()
    upper("markup")
    names = js("[0, 1, 2].map((i) => t.find(`inkdock-markup-screen-${i}`)?.accessible_name ?? null)")
    check("it asks for the screen", ("Main screen", True, None), (names[0], bool(names[1]), names[2]))
    check("beside the toolbar", True, apart(box("inkdock-toolbar"), box("inkdock-markup-panel")))
    look("bare-choice")
    press("screen-0")
    until(is_on)
    # tests/draw.sh says that this screen is 400 millimetres wide.
    check("a millimetre is one of this screen", 400, round(js("markup._sheet.size.width / markup._mm")))
    on_main_screen()
    drop()
    on_copy_of(1)
    look("bare-copy")
    js("Main.osdWindowManager.hideAll(); 0")
    press("save")
    check("a message is in the panel, not under the copy", True, until(lambda: told().startswith("Saved in Pictures")))
    look("bare-message")
    long = "Can't turn off: a camera with quite a long name, another camera with a name"
    for where, there, back in (("folded up", "fold", "fold"), ("while it asks for the screen", "screen", "screens-back")):
        js("markup._panel.showHint(); 0")
        press(there)
        was = box("inkdock-markup-panel")
        js(f"inkdock._notice('dialog-warning-symbolic', {json.dumps(long)}); 0")
        settle()
        after = box("inkdock-markup-panel")
        check(f"{where}: a message can be seen", long, told())
        check(f"{where}: on the screen, and the panel is not wider", (was["width"], True), (after["width"], after["y"] + after["height"] <= 1200))
        look(f"bare-message-{there}")
        js("markup._panel.showHint(); 0")
        settle()
        check(f"{where}: and is gone afterwards", ("", was["height"]), (told(), box("inkdock-markup-panel")["height"]))
        press(back)
    hidden_under((0, 1))
    js("t.key('Escape'); 0")
    check("Escape ends it", True, has_ended("Escape"))
    press("bring-back")
    check("Bring back, with the copy", (True, True), (is_on(), desk()["copy"]))
    press("end")
    check("End ends it", True, has_ended("the panel"))
    js("markup._forget(); 0")
    check("nothing is left behind", {**before, "focus": 0, "windows": 0}, {**desk(), "focus": 0, "windows": 0})

    only_main()
    until(lambda: len(desk()["screens"]) == 1)
    until(lambda: is_drawn(box("inkdock-markup")))
    time.sleep(0.5)
    upper("markup")
    check("without another screen it starts at once", True, until(is_on))
    check("and offers no other", None, box("inkdock-markup-screen"))
    on_main_screen()
    upper("markup")
    check("its button on the toolbar ends it", True, until(lambda: not is_on()))


def stand_in():
    """The service, for the pictures: everything is on."""
    now = {
        "Camera": ("s", "on"), "CameraProblems": ("as", []), "Microphone": ("s", "on"), "ScreenBrightness": ("u", 70),
        "ScreenPower": ("s", "on"), "ScreenReason": ("s", ""), "TurnedOff": ("as", []),
    }
    lines = "".join(f'<property name="{n}" type="{t}" access="read"/>' for n, (t, _) in now.items())
    about = Gio.DBusNodeInfo.new_for_xml(f'<node><interface name="org.inkdock.Service">{lines}</interface></node>')
    BUS.register_object("/org/inkdock/Service", about.interfaces[0], None, lambda *a: GLib.Variant(*now[a[4]]), None)
    Gio.bus_own_name_on_connection(BUS, "org.inkdock.Service", 0, None, None)
    context, end = GLib.MainContext.default(), time.monotonic() + 3
    while time.monotonic() < end:
        context.iteration(False)
        time.sleep(0.005)


def own_look():
    """InkDock as it is installed, on a plain desktop, with made-up things."""
    until(lambda: js("Main.extensionManager.lookup('inkdock@inkdock.org')?.state") == 1)
    js("t.adopt(); t.settings.set_strv('chosen-buttons', ['markup']); 0")
    own = f"{os.environ['XDG_CONFIG_HOME']}/inkdock"
    os.makedirs(own, exist_ok=True)
    with open(f"{own}/sketch-colors.ini", "w", encoding="utf-8") as f:
        f.write("[colors]\nrecent=#e07a1f;#7a3fb0;#0f8f8f;#d6336c\n")
    for key, value in (("picture-options", "none"), ("primary-color", "#44546a")):  # The wallpaper is not ours.
        subprocess.run(["gsettings", "set", "org.gnome.desktop.background", key, value], check=True)
    # GNOME says that this test desktop is open to tests. That is not for a picture.
    subprocess.run(["gsettings", "set", "org.gnome.desktop.notifications", "show-banners", "false"], check=True)
    js("Main.messageTray.getSources().forEach((s) => s.destroy()); 0")
    if not until(lambda: js("!Main.messageTray._notification")):
        sys.exit("a message is still on the screen")
    stand_in()
    until(lambda: box("inkdock-markup"))
    return os.environ["INKDOCK_UI_SHOTS"]


def slide_notes(place):
    """Notes on the slide of below.py. `place` gives where the pen has to be for a
    place on a slide that is 1920 wide."""

    def curve(x, y, length, high=5, turns=2.0):
        return [(x + length * i / 60, y + high * math.sin(turns * 2 * math.pi * i / 60) + i / 20) for i in range(61)]

    def line(points):
        x, y = place(*points[0])
        js(f"t.pen.near(true); t.pen.move({x}, {y}, 0); t.pen.tip(true); 0")
        for i, at in enumerate(points[1:]):
            x, y = place(*at)
            js(f"t.pen.move({x}, {y}, {0.35 + 0.2 * math.sin(i / 9)}); 0")
        js("t.pen.tip(false); t.pen.near(false); 0")

    press("highlighter")
    line([(372 + 8 * i, 546) for i in range(52)])
    press("color-e01b24")
    press("thin")
    line(curve(212, 356, 790, 3))
    ring = [i / 40 * 2 * math.pi for i in range(43)]
    line([(1655 + 100 * math.cos(t - 2) + i / 3, 620 + 75 * math.sin(t - 2)) for i, t in enumerate(ring)])
    line([(790 - 3 * i, 730 + 60 * math.sin(i / 38)) for i in range(60)])
    line([(613 + 26 - i, 787 - 13 + i * 0.5) for i in range(27)])
    line([(613 + i, 788 + i * 0.6) for i in range(26)])


def far_pictures():
    """The same with another screen: the picture for the README, and for a review."""
    folder = own_look()
    js("global.backend.get_monitor_manager().get_monitors()[0].constructor.prototype.get_display_name = () => 'External screen'; 0")
    lower = ("Lower screen", 0, 1200, 1920, 576)
    main = ("Main screen", 0, 0, 1920, 1200)
    above = ("External screen", 1920, 0, 2560, 1440)

    def shown(name, *areas):
        # Without the mouse and the pen's last place, and with the top bar as it is.
        time.sleep(0.4)
        look(f"all-{name}", all_screens=True)
        join(f"{folder}/all-{name}.png", f"{folder}/{name}.png", areas)
        os.remove(f"{folder}/all-{name}.png")

    # Once before, so that one is marked.
    js("markup.start(); 0")
    press("screen-3")
    until(is_on)
    drop()
    js("markup.start(); 0")
    settle()
    shown("screen-choice-two", lower)
    js("markup._stopAsking(); 0")
    screens(*OURS, (THIRD, 1920, 0, 1, 0))
    until(lambda: len(desk()["screens"]) == 3)
    time.sleep(0.5)
    slides = on_screen("Slides", 2, "slide")
    js("markup.start(); 0")
    settle()
    shown("screen-choice-one", lower)
    press("screen-2")
    until(is_on)
    settle()
    size = js("markup._sheet.place.width") / 1920
    slide_notes(lambda x, y: on_copy(x * size, y * size))
    shown("screen-copy", above, main, lower)
    press("zoom-in")
    press("zoom-in")
    press("zoom-in")
    js("markup._view.pan(700, 100); markup._viewChanged(); 0")
    shown("screen-zoomed", above, main, lower)
    drop()
    slides.process.kill()
    until(lambda: not js("Boolean(t.window('Slides'))"))
    screens(*OURS, (THIRD, 1920, 0, 1, 1))
    until(lambda: js("Main.layoutManager.monitors[2].width") == 1440)
    time.sleep(0.5)
    slides = on_screen("Slides", 2, "slide")
    js("markup.start(); 0")
    press("screen-2")
    until(is_on)
    settle()
    size = js("markup._sheet.place.width") / 1920
    slide_notes(lambda x, y: on_copy(x * size, y * size))
    shown("screen-upright", ("External screen", 1920, 0, 1440, 2560), main, lower)
    drop()
    slides.process.kill()


def pictures():
    """The picture for the README, and those for a review. Not a test.
    Everything in them is made up."""
    folder = own_look()
    Program("Slides", "full", "slide")

    def lower(name):
        picture = look("all", all_screens=True)
        w, h = picture.get_width(), picture.get_height()
        top = h * 1200 // 1776
        picture.new_subpixbuf(0, top, w, h - top).savev(f"{folder}/{name}.png", "png", [], [])

    js("markup.start(); 0")
    settle()
    slide_notes(lambda x, y: (x, y))
    press("undo")
    press("redo")
    look("markup-both", all_screens=True)
    join(f"{folder}/markup-both.png", f"{folder}/markup.png")
    for theme in ("dark", "light", "raised-light"):
        js(f"t.settings.set_string('theme', '{theme}'); 0")
        time.sleep(0.4)
        lower(f"panel-{theme}")
    js("t.settings.reset('theme'); t.key('Escape'); 0")
    until(lambda: not is_on())
    time.sleep(0.5)
    lower("bring-back")


def join(source, target, areas=(("Main screen", 0, 0, 1920, 1200), ("Lower screen", 0, 1200, 1920, 576))):
    """Screens apart, each with its name above it. An area is a name and a place on
    the desktop."""
    import cairo

    gi.require_version("Gdk", "4.0")
    gi.require_version("Pango", "1.0")
    gi.require_version("PangoCairo", "1.0")
    from gi.repository import Pango, PangoCairo

    shot = GdkPixbuf.Pixbuf.new_from_file(source)
    factor = shot.get_width() / js("global.stage.width")
    wide, high, edge, side = 1600, 1200, 4, 40
    parts = []
    for n, (name, *place) in enumerate(areas):
        x, y, w, h = (round(v * factor) for v in place)
        scale = min(wide / w, high / h)
        file = f"{TMP}/part-{n}.png"
        part = shot.new_subpixbuf(x, y, w, h).scale_simple(round(w * scale), round(h * scale), GdkPixbuf.InterpType.HYPER)
        part.savev(file, "png", [], [])
        parts.append((name, cairo.ImageSurface.create_from_png(file)))
    height = sum(part.get_height() + 2 * edge + 160 for _, part in parts) - 10
    out = cairo.ImageSurface(cairo.FORMAT_RGB24, wide + 2 * (side + edge), height)
    cr = cairo.Context(out)
    cr.set_source_rgb(246 / 255, 248 / 255, 250 / 255)
    cr.paint()
    y = 110
    for name, part in parts:
        w, h = part.get_width(), part.get_height()
        cr.set_source_rgb(31 / 255, 35 / 255, 40 / 255)
        cr.rectangle(side, y, w + 2 * edge, h + 2 * edge)
        cr.fill()
        layout = PangoCairo.create_layout(cr)
        layout.set_font_description(Pango.FontDescription("Noto Sans Bold 48"))
        layout.set_text(name, -1)
        cr.move_to(side, y - 96)
        PangoCairo.show_layout(cr, layout)
        cr.set_source_surface(part, side + edge, y + edge)
        cr.paint()
        y += h + 2 * edge + 160
    out.write_to_png(target)


def desk_locked():
    """Whether anything of Markup is there. The helper is away meanwhile."""
    return js("Main.uiGroup.get_children().some((a) => a.name?.startsWith('inkdock-markup'))")


def note(text):
    print(f"note  {text}", flush=True)


def on_screen(title, index, *how):
    """A program on another screen, as large as that."""
    program = Program(title, *how)
    js(f"t.window('{title}').move_to_monitor({index}); 0")
    time.sleep(0.3)
    js(f"t.window('{title}').make_fullscreen(); 0")
    until(lambda: js(f"t.window('{title}').get_monitor()") == index and js(f"t.window('{title}').is_fullscreen()"))
    time.sleep(0.4)
    return program


def on_copy(x, y):
    """Where a place on the other screen is in the copy of it."""
    area, size, there = js("[markup._scale.area, markup._scale.size, markup._sheet.place]")
    return area["x"] + x * area["width"] / there["width"], area["y"] + y * area["height"] / there["height"]


def write(*points, pressure=0.5):
    """A line on the copy, by places of the other screen."""
    stroke([on_copy(*p) for p in points], pressure=pressure)


def pinch(start, end, steps=12):
    """Two fingers, each from a place to another."""
    for slot, (x, y) in enumerate(start):
        js(f"t.touch('down', {slot}, {x}, {y}); 0")
    for i in range(1, steps + 1):
        for slot in (0, 1):
            x, y = (a + (b - a) * i / steps for a, b in zip(start[slot], end[slot]))
            js(f"t.touch('move', {slot}, {x}, {y}); 0")
    settle()


def lift():
    js("t.touch('up', 0); t.touch('up', 1); 0")
    settle()


def zoom():
    return round(js("markup._view.zoom"), 3)


def choose(index=2):
    """Starts Markup on another screen, as a person does."""
    start()
    press(f"screen-{index}")
    until(is_on)


def far():
    """Writing on a copy of another screen."""
    load()
    other = Program("Other", "full")
    slides = on_screen("Slides", 2, "slide")
    js("t.window('Other').activate(global.get_current_time()); 0")
    # GNOME raises it a moment after the keyboard has come.
    until(lambda: desk()["focus"] == "Other" and desk()["windows"][-1][0] == "Other")
    clean = desk()

    start()
    look("screen-choice", all_screens=True)
    check("with another screen it asks", (False, True), (is_on(), box("inkdock-markup-screen-2") is not None))
    check("the lower screen can't be chosen", False, js("t.find('inkdock-markup-screen-1').reactive"))
    names = js("[0, 1, 2].map((i) => t.find(`inkdock-markup-screen-${i}`).accessible_name)")
    check("the screens have names", ["Main screen", "Lower screen"], names[:2])
    check("and are large enough for a finger", True, all(box(f"inkdock-markup-screen-{i}")["height"] >= 60 for i in (0, 2)))
    other.heard()
    stroke([(300, 300), (400, 300)])
    js("t.click(500, 500); t.key('a'); 0")
    heard = other.heard()
    check("meanwhile nothing is taken", [True] * 3, [w in heard for w in ("press pen", "press mouse", "key a")])
    rects = [box(f"inkdock-markup-screen-{i}") for i in range(3)]
    apart = [a["x"] + a["width"] <= b["x"] or a["y"] + a["height"] <= b["y"] for a, b in ((rects[0], rects[1]), (rects[0], rects[2]))]
    check("beside each other, as they are arranged", [True] * 2, apart)
    press("screens-back")
    check("Cancel", clean, desk())
    start()
    js("markup.toggle(); 0")
    check("the button cancels too", clean, desk())
    start()
    press("screen-0")
    check("the main screen is as always", (True, False), (is_on(), desk()["copy"]))
    drop()

    choose()
    now = desk()
    check("one tap on the picture starts it there", (True, True, True), (is_on(), now["copy"], now["ink"]))
    check("the keyboard is for the slides", "Slides", now["focus"])
    area = js("markup._scale.area")
    picture = look("screen-copy", all_screens=True)
    check("the copy has the shape of the screen", True, abs(area["width"] / area["height"] - 16 / 9) < 1e-6)
    check("it is as wide as the main screen, but for the frame", (4.0, 1912.0), (area["x"], area["width"]))
    # The slide: its green bar, a chart, and the white around them.
    for x, y in ((900, 10), (1250, 830), (1380, 830), (60, 500), (1900, 1070)):
        check(f"the copy shows what is at {x}, {y}", color_at(picture, 1920 + x, y), color_at(picture, *on_copy(x, y)))
    bars = [color_at(picture, x, y) for x, y in ((960, 40), (960, 1180), (1, 600), (960, 2))]
    check("black above and below, and a blue frame", [(0, 0, 0)] * 2 + [(28, 95, 214)] * 2, bars)

    slides.heard()
    other.heard()
    write((300, 420), (900, 420))
    picture = look("screen-ink", all_screens=True)
    check("the ink is on the other screen", (True, False), (red(picture, 1920 + 600, 420), red(picture, 1920 + 600, 440, 3)))
    check("and in the copy", (True, False), (red(picture, *on_copy(600, 420)), red(picture, 600, 420, 0) and abs(on_copy(600, 420)[1] - 420) > 9))
    thick = [sum(red(picture, x, y + d / 1.5) for d in range(-15, 16)) for x, y in ((1920 + 600, 420), on_copy(600, 420))]
    check(f"about as wide in both: {thick}", True, abs(thick[0] - thick[1]) <= 2 and thick[0] >= 3)
    check("no program hears the pen", ([], []), (slides.heard(), other.heard()))
    js("t.key('Right'); 0")
    check("the slides hear the keyboard", ["key Right"], slides.heard())
    js("t.click(1920 + 500, 500); 0")
    check("and the mouse", True, "press mouse" in slides.heard())
    js("t.click(500, 500); t.tap(500, 600); 0")
    check("what is under the copy hears nothing", [], other.heard())
    check("and is still where it was", clean["windows"], [w for w in sorted(desk()["windows"], key=lambda w: [c[0] for c in clean["windows"]].index(w[0]))])
    js("t.mouse.notify_absolute_motion(t.now(), 1920 + 1000, 1000); 0")
    settle()
    at = box("inkdock-markup-copy-mouse")
    x, y = on_copy(1000, 1000)
    check("the copy shows the mouse", True, at is not None and abs(at["x"] - x) < 30 and abs(at["y"] - y) < 30)
    js("t.mouse.notify_absolute_motion(t.now(), 500, 500); 0")
    settle()
    check("only when it is there", None, box("inkdock-markup-copy-mouse"))

    # Zoom.
    before = look(all_screens=True)
    pinch([(860, 600), (1060, 600)], [(560, 600), (1360, 600)])
    lift()
    check("two fingers zoom", True, 2 < zoom() < 4)
    volume = js(
        "(() => { const v = markup._copy._everything.get_transformed_paint_volume(global.stage);"
        " return [v.get_width(), v.get_height(), markup._copy._room.width, markup._copy._room.height]; })()"
    )
    check(f"GNOME draws only what can be seen of it again: {[round(v) for v in volume]}", True, volume[0] <= volume[2] + 4 and volume[1] <= volume[3] + 4)
    picture = look("screen-zoomed", all_screens=True)
    check("the other screen stays as it is", True, color_at(picture, 1920 + 1250, 830) == color_at(before, 1920 + 1250, 830) and red(picture, 1920 + 600, 420))
    area = js("markup._scale.area")
    pinch([(860, 600), (1060, 600)], [(700, 500), (900, 500)])
    lift()
    moved = js("markup._scale.area")
    check("two fingers slide", True, abs(moved["x"] - area["x"] + 145) < 20 and moved["width"] == area["width"])
    press("clear")
    press("undo")
    write((900, 500), (1000, 560))
    picture = look(all_screens=True)
    check("zoomed in, the ink is where the pen is", (True, True), (red(picture, 1920 + 950, 530), red(picture, *on_copy(950, 530))))
    wide = js("markup._sheet.drawing.lines.map((l) => l.points.at(-1).radius)")
    check("and as wide as without zoom", True, len(set(wide)) == 1)
    look_all = [zoom()]
    for button in ("zoom-all", "zoom-all", "zoom-whole", "zoom-in", "zoom-in", "zoom-out"):
        press(button)
        look_all.append(zoom())
    check("the buttons for zoom", [1, look_all[0], 1, 1.5, 2, 1.5], look_all[1:])
    check("the percent say so", "150%", js("markup._panel._buttons['zoom-whole'].label.text"))
    # Beside the part that can be seen the pen writes nothing.
    count = js("markup._sheet.drawing.lines.length")
    stroke([(960, 10), (1000, 10)])
    check("the frame is not paper", count, js("markup._sheet.drawing.lines.length"))
    check("and no program hears that", [], other.heard())

    # Palms.
    press("zoom-whole")
    js("t.pen.near(true); t.pen.move(300, 900, 0); 0")
    settle()
    pinch([(860, 600), (1060, 600)], [(560, 600), (1360, 600)])
    check("a palm while the pen is near does nothing", 1, zoom())
    lift()
    js("t.pen.near(false); 0")
    settle()
    pinch([(860, 600), (1060, 600)], [(560, 600), (1360, 600)])
    was = zoom()
    js("t.pen.near(true); t.pen.move(300, 900, 0); 0")
    settle()
    check("the pen comes: a palm's zoom is taken back", (True, 1), (was > 1, zoom()))
    lift()
    js("t.pen.near(false); 0")
    settle()

    # Pause.
    press("zoom-in")
    other.heard()
    press("pause")
    check("Pause: the copy has gone", (True, False, True), (is_on(), desk()["copy"], desk()["ink"]))
    stroke([(300, 300), (400, 300)])
    check("the pen works on this screen", True, "press pen" in other.heard())
    check("the ink stays there", True, red(look(all_screens=True), 1920 + 950, 530))
    press("pause")
    check("Go on: it is back, with the same zoom", (True, 1.5), (desk()["copy"], zoom()))
    press("zoom-whole")

    # Another screen and back.
    count = js("markup._sheet.drawing.lines.length")
    press("screen")
    check("the screen in use is marked", True, js("t.find('inkdock-markup-screen-2').has_style_class_name('is-open')"))
    press("screens-back")
    check("Back goes on", (True, True), (is_on(), box("inkdock-markup-undo") is not None))
    press("screen")
    press("screen-0")
    check("to the main screen", (True, False, 0), (is_on(), desk()["copy"], js("markup._sheet.drawing.lines.length")))
    stroke([(300, 300), (400, 300)])
    check("one can write there", True, red(look(), 350, 300))
    press("screen")
    press("screen-2")
    check("and back: the ink is there again", (True, count), (desk()["copy"], js("markup._sheet.drawing.lines.length")))
    check("and to be seen", True, red(look(all_screens=True), 1920 + 950, 530))

    home = os.environ["HOME"]
    os.makedirs(f"{home}/Pictures", exist_ok=True)
    press("save")
    until(lambda: js("t.notices.length") > 0)
    name = js("t.notices.at(-1)").removeprefix("Saved in Pictures: ")
    picture = GdkPixbuf.Pixbuf.new_from_file(f"{home}/Pictures/{name}")
    check("Save picture: the other screen in all its pixels", (1920, 1080), (picture.get_width(), picture.get_height()))
    check("with the ink", True, red(picture, 950 / 1.5, 530 / 1.5))
    js("Main.osdWindowManager.hideAll(); 0")

    js("t.key('Escape'); 0")
    check("Escape ends it", True, has_ended("Escape"))
    now = desk()
    check("the copy, the ink and the pen layer are gone", (False,) * 3, (now["copy"], now["ink"], now["pen"]))
    check("the slides keep the keyboard", "Slides", now["focus"])
    press("bring-back")
    check("Bring back", (True, True, count), (is_on(), desk()["copy"], js("markup._sheet.drawing.lines.length")))
    press("screen")
    press("screen-0")
    check("with the ink of the other one too", 1, js("markup._sheet.drawing.lines.length"))
    press("end")
    check("End ends it", True, has_ended("the panel"))
    js("markup._forget(); 0")
    js("t.starts['markup-ask'] = false; 0")
    start()
    check("without asking it starts where it was last", (True, False), (is_on(), desk()["copy"]))
    drop()
    js("t.starts['markup-screen'] = markup.constructor && 'Other|plug|a|b'; 0")
    start()
    check("unless that screen is not there", (False, True), (is_on(), desk()["buttons"]))
    press("screen-2")
    drop()
    start()
    check("one tap from now on", (True, True), (is_on(), desk()["copy"]))
    drop()
    left = desk()
    left["focus"] = clean["focus"]
    check("nothing is left behind", {**clean, "windows": None}, {**left, "windows": None})
    slides.process.kill()


def screens(*wanted):
    """Arranges the screens anew: name, x, y, scale and rotation of each."""
    path = "/org/gnome/Mutter/DisplayConfig"
    serial, monitors, _, _ = call(DISPLAY, path, DISPLAY, "GetCurrentState")
    modes = {m[0][0]: m[1][0][0] for m in monitors}
    # The first one gets the top bar.
    areas = [(x, y, float(scale), turn, n == 0, [(c, modes[c], {})]) for n, (c, x, y, scale, turn) in enumerate(wanted)]
    call(DISPLAY, path, DISPLAY, "ApplyMonitorsConfig", "(uua(iiduba(ssa{sv}))a{sv})", serial, 1, areas, {})


OURS = ((MAIN, 0, 0, 1.5, 0), (LOWER, 0, 1200, 1.5, 0))
THIRD = "Meta-2"


def far_ends():
    """Nothing of the copy stays behind, however it ends."""
    load()
    program = Program("Other", "full")
    js("Main.openRunDialog(); 0")
    time.sleep(0.3)
    js("t.key('Escape'); 0")
    settle()
    clean = desk()

    def is_clean(what):
        until(lambda: not is_on())
        now = desk()
        # With fewer screens GNOME has fewer actors of its own.
        apart = {"screens": None} if now["screens"] == clean["screens"] else {"screens": None, "actors": None}
        check(f"{what}: nothing is left behind", {**clean, **apart}, {**now, **apart})
        program.heard()
        stroke([(300, 300), (400, 300)])
        js("t.click(500, 500); t.tap(600, 600); t.key('a'); 0")
        heard = program.heard()
        works = [w in heard for w in ("press pen", "press mouse", "press finger", "key a")]
        check(f"{what}: the main screen works", [True] * 4, works)

    def go():
        choose()
        write((300, 300), (600, 300))

    def ended(what, reason, offers=False):
        check(f"{what} ends it", True, has_ended(reason))
        check(f"{what}: the copy has gone", (False,) * 3, (desk()["copy"], desk()["ink"], desk()["pen"]))
        check(f"{what}: Bring back {'is there' if offers else 'is not there'}", offers, box("inkdock-markup-bring-back") is not None)
        js("markup._forget(); 0")
        is_clean(what)

    go()
    js("t.key('Escape'); 0")
    ended("Escape", "Escape", True)
    go()
    press("end")
    ended("End", "the panel", True)
    go()
    js("markup.toggle(); 0")
    ended("the button", "the button", True)
    go()
    x, y = on_copy(300, 500)
    js(f"t.pen.near(true); t.pen.move({x}, {y}, 0); t.pen.tip(true); t.pen.move({x + 90}, {y}, 0.5); 0")
    settle()
    js("t.key('Escape'); 0")
    check("Escape in the middle of a line", True, has_ended("Escape"))
    js("t.pen.tip(false); t.pen.near(false); markup._forget(); 0")
    is_clean("a line")

    mistake = "() => { throw new Error('a mistake made by the test'); }"
    go()
    js(f"markup._sheet._paper.add = {mistake}; 0")
    write((300, 400), (600, 400))
    ended("a mistake while drawing", "a mistake in the program")
    go()
    js(f"markup._copy._touches.begin = {mistake}; 0")
    js("t.tap(900, 600); 0")
    settle()
    ended("a mistake with a finger", "a mistake in the program")
    go()
    js(f"markup._view.step = {mistake}; 0")
    press("zoom-in")
    ended("a mistake of a button", "a mistake in the program")
    start()
    js(f"globalThis.old = markup._takePen; markup._takePen = {mistake}; 0")
    press("screen-2")
    js("delete markup._takePen; 0")
    check("a mistake at the start: it is off, and says so", (False, "Markup could not start"), (is_on(), js("t.notices.at(-1)")))
    is_clean("a mistake at the start")

    for part in ("ink", "pen", "copy", "copy-ink"):
        go()
        js(f"t.find('inkdock-markup-{part}').destroy(); 0")
        settle()
        if part == "copy-ink":
            check("without the ink in the copy it goes on", True, is_on())
            write((300, 400), (600, 400))
            drop()
            is_clean("without the ink in the copy")
            continue
        ended(f"GNOME removes the {part}", "GNOME removed a part of it")
    go()
    js("t.find('inkdock-markup-panel').destroy(); 0")
    ended("GNOME removes the panel", "the panel has gone")

    for what in ("while it is on", "while it asks"):
        if what == "while it is on":
            go()
        else:
            start()
        js("Main.sessionMode.pushMode('unlock-dialog'); 0")
        check(f"locked {what}: it ends", True, until(lambda: not is_on()) and not desk_locked())
        js("Main.sessionMode.popMode('unlock-dialog'); 0")
        until(lambda: js("Boolean(globalThis.t)"))
        is_clean(f"locked {what}")

    go()
    press("zoom-in")
    # Those that GNOME makes once and then only shows again, and others.
    for what, show, hide in (
        ("a dialog that was there before", "Main.openRunDialog()", "Main.runDialog.close()"),
        ("the overview", "Main.overview.show()", "Main.overview.hide()"),
        ("a menu of the top bar", "Main.panel.statusArea.dateMenu.menu.open()", "Main.panel.statusArea.dateMenu.menu.close()"),
    ):
        js(f"{show}; 0")
        check(f"{what}: the copy makes room", True, until(lambda: is_on() and not desk()["copy"]))
        check(f"{what}: the ink stays there", True, desk()["ink"])
        js(f"{hide}; 0")
        check(f"{what}: then the copy is there again", True, until(lambda: desk()["copy"]))
        check(f"{what}: with the same zoom", 1.5, zoom())
    press("pause")
    js("Main.overview.show(); 0")
    settle()
    js("Main.overview.hide(); 0")
    time.sleep(0.5)
    check("a pause stays a pause", False, desk()["copy"])
    press("pause")
    js("t.click(500, 500); 0")
    # A program can need a second from its window to the first picture in it.
    # JavaScript tidies up its memory in between, and must not forget the window.
    js("t.tidyFor('window-created'); 0")
    new = Program("New")
    check("a new window on the main screen: a pause, so that one can see it", (True, True), (until(lambda: not desk()["copy"]), is_on()))
    press("pause")
    check("Go on: the copy is there, and stays", True, desk()["copy"])
    new.process.kill()
    until(lambda: not js("Boolean(t.window('New'))"))
    drop()
    is_clean("a question")

    js("for (let i = 0; i < 20; i++) { markup.start(); markup._pickScreen(markup._panel && t.lastScreen()); markup.end('the button'); } 0")
    is_clean("20 times")

    # The other screen itself.
    rest = (THIRD, 1920, 0, 1, 0)
    # The ink has a place for each pixel, so it is still right with another scale.
    for what, wanted, offers in (
        ("another scale", (THIRD, 1920, 0, 2, 0), True),
        ("turned", (THIRD, 1920, 0, 1, 1), False),
        ("unplugged", None, False),
    ):
        go()
        screens(*OURS, *((wanted,) if wanted else ()))
        ended(what, "the screens changed", offers)
        until(lambda: len(desk()["screens"]) == (3 if wanted else 2))
        if offers:
            go()
            screens(*OURS, rest)
            check(f"{what}: it ends", True, has_ended("the screens changed"))
            until(lambda: desk()["screens"] == clean["screens"])
            time.sleep(0.4)
            press("bring-back")
            until(is_on)
            settle()
            seen, meant = box("inkdock-markup-copy-screen"), js("markup._scale.area")
            check(f"{what}: brought back, the ink is under the pen", (round(meant["width"]), round(meant["height"])), (round(seen["width"]), round(seen["height"])))
            check(f"{what}: with the ink", 1, js("markup._sheet.drawing.lines.length"))
            drop()
        start()
        check(f"{what}: the next start", bool(wanted), box("inkdock-markup-screen-2") is not None)
        js("markup._stopAsking(); 0")
        drop()
        screens(*OURS, rest)
        until(lambda: desk()["screens"] == clean["screens"])
        is_clean(f"{what}, and back")
    go()
    screens((MAIN, 0, 1080, 1.5, 0), (LOWER, 0, 2280, 1.5, 0), (THIRD, 0, 0, 1, 0))
    check("arranged anew: it ends", True, has_ended("the screens changed"))
    until(lambda: js("Main.layoutManager.primaryMonitor.y") == 1080)
    time.sleep(0.4)
    press("bring-back")
    check("Bring back finds the screen at its new place", (True, 1), (is_on(), js("markup._sheet.drawing.lines.length")))
    there = js("markup._sheet.place")
    check("above the main one", True, there["y"] < js("Main.layoutManager.primaryMonitor.y"))
    screens(*OURS, rest)
    until(lambda: not is_on())
    until(lambda: desk()["screens"] == clean["screens"])
    js("markup._forget(); 0")
    go()
    end()
    screens(*OURS)
    check("unplugged during the offer: there is none any more", True, until(lambda: not desk()["buttons"]))
    start()
    check("with one screen it does not ask", (True, False), (is_on(), desk()["copy"]))
    drop()
    screens(*OURS, rest)
    until(lambda: desk()["screens"] == clean["screens"])
    start()
    screens(*OURS)
    check("unplugged while it asks", True, until(lambda: not desk()["buttons"]))
    screens(*OURS, rest)
    until(lambda: desk()["screens"] == clean["screens"])

    # Ink of a screen that is not in use, and has other pixels now.
    go()
    press("screen")
    press("screen-0")
    stroke([(300, 300), (600, 300)])
    press("screen")
    press("screen-2")
    screens((MAIN, 0, 0, 1.5, 1), (LOWER, 0, 1920, 1.5, 0), (THIRD, 1200, 0, 1, 0))
    check("the main screen is turned: it ends", True, has_ended("the screens changed"))
    until(lambda: js("Main.layoutManager.primaryMonitor.height") == 1920)
    time.sleep(0.4)
    press("bring-back")
    check("the ink of the other screen", 1, js("markup._sheet.drawing.lines.length"))
    press("screen")
    press("screen-0")
    check("but not that of the main one, which would be in the wrong place", 0, js("markup._sheet.drawing.lines.length"))
    drop()

    # As on a computer without the laptop's own screen: the lower one is the main one.
    screens((LOWER, 0, 0, 1.5, 0), (THIRD, 1920, 0, 1, 0))
    until(lambda: len(desk()["screens"]) == 2)
    time.sleep(0.4)
    start()
    press("screen-1")
    until(is_on)
    settle()
    check("the buttons are above the copy, also there", True, js("t.find('inkdock-markup-panel').get_parent() === global.stage"))
    press("end")
    check("and work", False, is_on())
    js("markup._forget(); 0")
    screens(*OURS, rest)
    until(lambda: desk()["screens"] == clean["screens"])

    # The lower screen, where the buttons are.
    go()
    screens(OURS[0], rest)
    check("the lower screen is turned off: it ends", True, has_ended("the screens changed"))
    until(lambda: len(desk()["screens"]) == 2)
    time.sleep(0.4)
    press("bring-back")
    now = desk()
    check("Bring back without it", (True, True), (is_on(), now["copy"]))
    js("t.taken = []; markup.sync(); 0")
    panel = box("inkdock-markup-panel")
    picture = look("screen-alone", all_screens=True)
    check("the buttons are above the copy", True, panel["y"] + panel["height"] <= 1200 and js("global.stage.get_last_child().name") == "inkdock-markup-panel")
    press("thick", "pen")
    check("and the pen works on them", "thick", js("markup._tools.width"))
    press("pause", "pen")
    press("pause", "pen")
    check("also for Pause and back", True, desk()["copy"])
    drop()
    screens(*OURS, rest)
    until(lambda: desk()["screens"] == clean["screens"])
    is_clean("the lower screen")

    go()
    js("markup.destroy(); 0")
    now = desk()
    check("InkDock is turned off: nothing is left behind", clean, now)


def far_sizes(
    wanted=(("Meta-2", 1, 0), ("Meta-3", 1, 0), ("Meta-3", 1.25, 0))
):
    """Screens of other sizes, with several at once."""
    load()
    program = Program("Other", "full")
    big = {"Meta-2": (1920, 1080), "Meta-3": (2560, 1440), "Meta-4": (3840, 2160)}
    for name, scale, turn in wanted:
        wide, high = big[name][::-1] if turn else big[name]
        what = f"{wide} x {high} at {int(scale * 100)} percent"
        # Above the main screen, with the others to the right of that.
        above = [(name, 0, 0, scale, turn)]
        x, top = 1920, round(high / scale)
        for other, (w, _) in big.items():
            if other != name:
                above.append((other, x, top, 1, 0))
                x += w
        screens((MAIN, 0, top, 1.5, 0), (LOWER, 0, top + 1200, 1.5, 0), *above)
        until(lambda: desk()["screens"][0][1] == top)
        time.sleep(0.3)
        start()
        pick = next(i for i in range(8) if js(f"t.find('inkdock-markup-screen-{i}') !== null") and js(f"t.screenAt({i})") == [0, 0])
        press(f"screen-{pick}")
        until(is_on)
        there = js("markup._sheet.place")
        size = js("markup._sheet.size")
        check(f"{what}: all its pixels", (wide, high), (size["width"], size["height"]))
        area = js("markup._scale.area")
        check(f"{what}: true shape, inside the main screen", True, abs(area["width"] / area["height"] - wide / high) < 0.01 and area["x"] >= 3.9 and area["y"] >= top + 27.9 and area["x"] + area["width"] <= 1916.1 and area["y"] + area["height"] <= top + 1196.1)
        middle = there["width"] / 2, there["height"] / 2
        press("thin")
        for pressure in (0.05, 0.4):
            press("clear")
            write((middle[0] - 200, middle[1]), (middle[0] + 200, middle[1]), pressure=pressure)
            counts = [reds(there["x"] + middle[0], there["y"] + middle[1]), reds(*on_copy(*middle))]
            check(f"{what}: thin is seen in both, pressure {pressure}: {counts} pixels of the picture", True, all(1 <= c <= 12 for c in counts))
        if turn or scale == 1 and name == "Meta-4":
            look("screen-upright" if turn else "screen-4k", all_screens=True)
        os.makedirs(f"{os.environ['HOME']}/Pictures", exist_ok=True)
        js("t.notices.length = 0; 0")
        press("save")
        until(lambda: js("t.notices.length") > 0, 15)
        file = f"{os.environ['HOME']}/Pictures/{js('t.notices[0]').removeprefix('Saved in Pictures: ')}"
        saved = GdkPixbuf.Pixbuf.new_from_file(file)
        check(f"{what}: Save picture", (wide, high), (saved.get_width(), saved.get_height()))
        os.remove(file)
        drop()
    names = js("(() => { markup.start(); return [...Array(5).keys()].map((i) => t.find(`inkdock-markup-screen-${i}`).accessible_name); })()")
    look("screen-choice-many", all_screens=True)
    check("each screen has a name of its own", 5, len(set(names)))
    js("markup._stopAsking(); 0")
    program.process.kill()


def far_upright():
    """The same with one that is upright, and one with very many pixels."""
    far_sizes((("Meta-3", 1, 1), ("Meta-4", 1, 0), ("Meta-4", 2, 0)))


def window():
    """The other way, for comparison: a see-through window of a program on top.
    Only says what happens."""
    slides = Program("Slides", "full")

    def color():
        picture = look("window")
        data, at = picture.get_pixels(), 750 * picture.get_rowstride() + 750 * picture.get_n_channels()
        return tuple(data[at : at + 3])

    def who(what, glass):
        time.sleep(0.2)
        names = [n for n, p in (("glass", glass), ("slides", slides)) if any(what in h for h in p.heard())]
        return " and ".join(names) or "nobody"

    def tries(glass):
        glass.heard()
        slides.heard()
        js("t.click(500, 500); 0")
        mouse = who("press mouse", glass)
        js("t.tap(500, 500); 0")
        finger = who("press finger", glass)
        stroke([(300, 300), (400, 300)])
        pen = who("press pen", glass)
        js("t.key('Right'); 0")
        key = who("key Right", glass)
        note(f"   mouse: {mouse}; finger: {finger}; pen: {pen}; key after that: {key}; focus: {desk()['focus']}")

    note(f"slides alone: color {color()}")
    glass = Program("Glass", "glass", "full")
    note(f"see-through and fullscreen: color {color()}, the slides are white")
    tries(glass)
    glass.process.kill()
    until(lambda: desk()["focus"] == "Slides")
    glass = Program("Glass", "glass")
    note(f"see-through, not fullscreen: top bar shown over the slides: {desk()['panel']}")
    js("t.place('Glass', 0, 0, 1920, 1200, true); 0")
    time.sleep(0.5)
    now = desk()
    note(f"   made as large as the screen and kept on top: color {color()}, windows {now['windows']}, top bar shown: {now['panel']}")
    tries(glass)
    glass.process.kill()
    until(lambda: desk()["focus"] == "Slides")
    glass = Program("Glass", "glass", "through")
    js("t.place('Glass', 0, 0, 1920, 1200, true); 0")
    time.sleep(0.5)
    note("the same, and it lets everything through:")
    tries(glass)


def stir(i):
    """Something new on the main screen."""
    stroke([(1500 + i, 1000), (1510 + i, 1000)])
    js(f"t.window('Slides').move_frame(true, 200, {200 + i % 2}); 0")


def viewed(node, name, stir=stir):
    """A picture from a shared screen or window, as others get it."""
    file = f"{TMP}/{name}.png"
    parts = f"pipewiresrc path={node} num-buffers=3 ! videoconvert ! pngenc snapshot=false ! multifilesink location={file}"
    viewer = subprocess.Popen(["gst-launch-1.0", "-q", *parts.split()])
    # GNOME only sends a picture when something changes.
    for i in range(60):
        if viewer.poll() is not None:
            break
        stir(i)
        settle()
    viewer.kill()
    picture = GdkPixbuf.Pixbuf.new_from_file(file)
    if folder := os.environ.get("INKDOCK_UI_SHOTS"):
        picture.savev(f"{folder}/{name}.png", "png", [], [])
    return picture


def ask_portal(tile=(330, 244), turn=1):
    """Asks for a screen like a browser does, and answers GNOME's question.
    `tile` is where the screen is in its window. Gives the number of the picture
    stream and the size of the screen."""
    env = {**os.environ, "XDG_CURRENT_DESKTOP": "GNOME", "XDG_SESSION_TYPE": "wayland"}
    del env["GDK_DEBUG"]
    for name in ("xdg-desktop-portal-gnome", "xdg-desktop-portal") if turn == 1 else ():
        # In place of the one that came before there was a screen.
        subprocess.Popen([f"/usr/libexec/{name}", "-r"], env=env)
        time.sleep(3)
    base, path = "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop"
    context, answers = GLib.MainContext.default(), []
    BUS.signal_subscribe(
        base, "org.freedesktop.portal.Request", "Response", None, None, 0, lambda *a: answers.append(a[5].unpack())
    )

    def ask(method, signature, *arguments, act=None):
        call(base, path, "org.freedesktop.portal.ScreenCast", method, signature, *arguments)
        if act:
            act()
        until(lambda: context.iteration(False) or answers, 10)
        return answers.pop()[1]

    def agree():
        until(lambda: js("Boolean(t.window('Share Screen'))"), 8)
        time.sleep(1)
        x, y = js("(() => { const r = t.window('Share Screen').get_frame_rect(); return [r.x, r.y]; })()")
        js(f"t.click({x + tile[0]}, {y + tile[1]}); 0")
        time.sleep(0.3)
        look(f"portal-question-{turn}", all_screens=True)
        js(f"t.click({x + 615}, {y + 23}); 0")

    text = {n: GLib.Variant("s", f"{n}{turn}") for n in ("one", "two", "three", "session")}
    session = ask("CreateSession", "(a{sv})", {"handle_token": text["one"], "session_handle_token": text["session"]})["session_handle"]
    ask("SelectSources", "(oa{sv})", session, {"handle_token": text["two"], "types": GLib.Variant("u", 1)})
    node, about = ask("Start", "(osa{sv})", session, "", {"handle_token": text["three"]}, act=agree)["streams"][0]
    return node, about["size"]


def ink(picture):
    """How much of it is red, in a part of its pixels."""
    data, step, n = picture.get_pixels(), picture.get_rowstride(), picture.get_n_channels()
    return sum(
        data[y * step + x * n] > 180 and data[y * step + x * n + 1] < 90 and data[y * step + x * n + 2] < 90
        for y in range(0, picture.get_height(), 2)
        for x in range(0, picture.get_width(), 7)
    )


def share():
    """What others see when the screen or one window is shared."""
    load()
    program = Program("Slides")
    js("t.place('Slides', 200, 200, 900, 600, false); 0")
    start()
    stroke([(100, 400), (1000, 400)])

    node, size = ask_portal()
    check("the main screen is shared through the portal", (1920, 1200), size)
    check("sharing the screen shows the ink", True, ink(viewed(node, "shared-screen")) > 100)

    one = viewed(window_node(), "shared-window")
    check("sharing one window does not", 0, ink(one))
    check("but the window", True, one.get_width() > 800)
    program.process.kill()


def window_node():
    """Shares the window of the slides, with what the portal calls for that."""
    base = "org.gnome.Mutter.ScreenCast"
    session = call(base, "/org/gnome/Mutter/ScreenCast", base, "CreateSession", "(a{sv})", {})[0]
    window_id = GLib.Variant("t", js("t.window('Slides').get_id()"))
    stream = call(base, session, f"{base}.Session", "RecordWindow", "(a{sv})", {"window-id": window_id})[0]
    nodes, context = [], GLib.MainContext.default()
    BUS.signal_subscribe(
        base, f"{base}.Stream", "PipeWireStreamAdded", stream, None, 0, lambda *a: nodes.append(a[5].unpack()[0])
    )
    call(base, session, f"{base}.Session", "Start")
    until(lambda: context.iteration(False) or nodes)
    return nodes[0]


def far_share():
    """What others see while one writes on a copy of another screen."""
    load()
    slides = on_screen("Slides", 2, "slide")
    # As in a lesson: sharing begins first.
    there, size = ask_portal((470, 243), 1)
    here, main_size = ask_portal((190, 254), 2)
    check("the other screen is shared through the portal", (1920, 1080), size)
    check("and the main one", (1920, 1200), main_size)
    choose()
    write((200, 420), (1000, 420))

    def more(i):
        write((1300 + i, 200), (1310 + i, 200))

    one = viewed(window_node(), "shared-far-window", more)
    check("sharing one window shows no ink", 0, ink(one))
    other = viewed(there, "shared-far", more)
    check("sharing the other screen shows the ink", True, ink(other) > 100)
    check("at its own size", (1920, 1080), (other.get_width(), other.get_height()))

    def color(picture, x, y):
        at = y * picture.get_rowstride() + x * picture.get_n_channels()
        return tuple(picture.get_pixels()[at : at + 3])

    # The slide has its own bar at the top and paper at every other edge.
    edges = [color(other, 960, 10), color(other, 2, 540), color(other, 1917, 540), color(other, 960, 1077)]
    check("the program is there, and no frame, label or panel", [(255, 255, 255)] * 3, edges[1:])
    check("the bar of the slide", True, edges[0][1] > edges[0][0] and edges[0][1] > edges[0][2])
    main = viewed(here, "shared-far-main", more)
    blue = color(main, 2, main.get_height() // 2)
    check("sharing the main screen shows the copy", True, blue[2] > 180 and blue[0] < 60)
    check("with the ink", True, ink(main) > 100)
    drop()
    slides.process.kill()


def far_speed():
    """Writing on a copy: how long it takes, and what it costs."""
    load()
    pid = int(os.environ["INKDOCK_SHELL"])
    shell = {"GNOME Shell": pid}
    wait = 4

    def write_all(what):
        for is_far, where in ((False, "in the copy"), (True, "on the other screen")):
            timed(f"{what}, {where}", short_lines(30, top=300), is_far)
            js("markup._sheet.clear(); 0")

    slides = on_screen("Slides", 2, "slide")
    effort("Markup off, a still slide", shell, lambda: time.sleep(wait))
    memory("Markup off", pid)
    choose()
    settle()
    memory("with the copy", pid)
    effort("the copy of a still slide, nothing moves", shell, lambda: time.sleep(wait))
    write_all("100 percent")
    effort("writing, a still slide", shell, lambda: play(long_line(), PACE))
    js("markup._sheet.clear(); 0")
    for _ in range(3):
        press("zoom-in")
    write_all(f"{round(100 * zoom())} percent")
    drop()
    slides.process.kill()
    until(lambda: not js("Boolean(t.window('Slides'))"))
    film = on_screen("Film", 2, "film")
    js("t.films = 0; t.window('Film').get_compositor_private().connect('damaged', () => { t.films += 1; }); 0")
    effort("Markup off, a film", shell, lambda: time.sleep(wait))
    note(f"the film has about {js('t.films') / wait:.0f} pictures a second")
    choose()
    effort("the copy of a film", shell, lambda: time.sleep(wait))
    # The test finds the ink by a change of color, so not over the film itself.
    effort("writing, a film", shell, lambda: play(long_line(), PACE))
    drop()
    time.sleep(1)
    memory("after the end", pid)
    film.process.kill()


def far_speed_4k():
    """The same with 3840 x 2160."""
    far_speed()


def copy():
    """An experiment for later: a live copy of another screen on the main one."""
    shell = {"GNOME Shell": int(os.environ["INKDOCK_SHELL"])}
    load()
    x, y = js("(() => { const m = Main.layoutManager.monitors.at(-1); return [m.x, m.y]; })()")

    def on_last(title, *how):
        program = Program(title, *how)
        js(f"t.window('{title}').move_to_monitor(2); t.window('{title}').make_fullscreen(); 0")
        time.sleep(1)
        return program

    program = on_last("Flip", "flip")
    for is_all, name in ((False, "the windows"), (True, "everything")):
        js(f"t.copy({json.dumps(is_all)}); t.race(); 0")
        for _ in range(40):
            js(f"t.click({x + 700}, {y + 700}); 0")
            time.sleep(0.06)
        time.sleep(0.3)
        look(f"copy-{'all' if is_all else 'windows'}", all_screens=True)
        run = js("t.run")
        js("t.endRace(); 0")
        late = [min((h - there for h in run["here"] if h > there - 9000), key=abs, default=None) for there in run["there"]]
        late = sorted(v / 1000 for v in late if v is not None)
        note(f"copy of {name}: {len(run['there'])} changes there, {len(run['here'])} in the copy; later by {sum(late) / max(len(late), 1):.1f} ms on average, {late[-1] if late else 0:.1f} at most, {late[0] if late else 0:.1f} at least")
        js("t.copy(); 0")
    program.process.kill()
    until(lambda: not js("Boolean(t.window('Flip'))"))
    effort("nothing", shell, lambda: time.sleep(4))
    js("t.copy(false); 0")
    effort("a copy, nothing moves", shell, lambda: time.sleep(4))
    js("t.copy(); 0")
    on_last("Film", "film")
    effort("a film there, no copy", shell, lambda: time.sleep(4))
    for is_all, name in ((False, "the windows"), (True, "everything")):
        js(f"t.copy({json.dumps(is_all)}); 0")
        effort(f"a film there, copy of {name}", shell, lambda: time.sleep(4))
    js("t.copy(false); 0")
    start()
    timed("writing in Markup beside a copy of a film", short_lines(24, top=900))
    drop()
    js("t.copy(); 0")


PACE = 5000  # Microseconds between two reports of the pen.
STEP = 12


def lane(y, count, x=150, back=False):
    points = [(x + STEP * i, y) for i in range(count)]
    return points[::-1] if back else points


def numbers(points, pressure=0.1):
    return [round(v, 2) for x, y in points for v in (x, y, pressure)]


def short_lines(count, top=206, apart=24):
    """Lines of 14 steps, six beside each other."""
    return [numbers(lane(top + apart * (n // 6), 15, 150 + 180 * (n % 6))) for n in range(count)]


def long_line(top=230):
    points = []
    for n in range(12):
        points += lane(top + 28 * n, 90, back=n % 2 == 1)
    return [numbers(points)]


def play(lines, pace):
    for points in lines:
        js(f"t.pen.near(true); t.pen.move({points[0]}, {points[1]}, 0); t.pen.tip(true); 0")
        time.sleep(0.02)
        js(f"t.pen.play({points}, {pace}); 0")
        until(lambda: not js("t.pen.is_playing()"), 30)
        js("t.pen.tip(false); t.pen.near(false); 0")
    time.sleep(0.3)


def timed(what, lines, is_far=False):
    js(f"t.measure({json.dumps(lines)}, {PACE}, {json.dumps(is_far)}); 0")
    until(lambda: js("t.run.isDone"), 60)
    run = js("t.run")
    if "problem" in run:
        raise RuntimeError(run["problem"])
    parts = []
    for name, column in (("painted", 0), ("shown", 1)):
        ms = sorted(r[column] / 1000 for r in run["results"])
        parts.append(
            f"{name}: average {sum(ms) / len(ms):.1f}, half under {ms[len(ms) // 2]:.1f}, "
            f"95 of 100 under {ms[int(len(ms) * 0.95)]:.1f}, worst {ms[-1]:.1f}"
        )
    look_ms = run["looks"] / max(run["frames"], 1) / 1000
    note(f"{what}: {len(run['results'])} points, {run.get('lost', 0)} never seen; {'; '.join(parts)} ms; the test's own looking took {look_ms:.2f} ms a picture")


def used(pid):
    """Seconds of processor time so far."""
    with open(f"/proc/{pid}/stat", encoding="utf-8") as f:
        fields = f.read().rpartition(")")[2].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def effort(what, pids, work):
    before, start = {n: used(p) for n, p in pids.items()}, time.monotonic()
    work()
    took = time.monotonic() - start
    spent = ", ".join(f"{n} {100 * (used(p) - before[n]) / took:.1f} %" for n, p in pids.items())
    note(f"{what}: {spent} of one processor core")


def fill(rows):
    """A lot of ink. The measured lines are in the middle between two of these."""
    return [numbers(lane(200 + 12 * n, 90)) for n in range(rows)]


def rounds(name, pids, wipe, rows=66):
    effort(f"{name}, idle", pids, lambda: time.sleep(5))
    timed(f"{name}, short lines", short_lines(78))
    wipe()
    timed(f"{name}, one long line", long_line())
    wipe()
    effort(f"{name}, drawing", pids, lambda: play(long_line(), PACE))
    wipe()
    play(fill(rows), 1000)
    timed(f"{name}, short lines on a full screen", short_lines(78))
    look(f"full-{name.replace(' ', '-')}")
    effort(f"{name}, idle with a full screen", pids, lambda: time.sleep(5))
    effort(f"{name}, drawing on a full screen", pids, lambda: play(long_line(236), PACE))


def speed():
    """How long a point takes to be seen, in the drawing over the screen."""
    load()
    Program("Slides", "full")
    shell = {"GNOME Shell": int(os.environ["INKDOCK_SHELL"])}
    effort("nothing at all", shell, lambda: time.sleep(5))
    start()
    rounds("layer", shell, lambda: js("markup._sheet.clear(); 0"))


def memory(what, pid):
    """What GNOME Shell holds, in its own memory and in that of the graphics card."""
    with open(f"/proc/{pid}/status", encoding="utf-8") as f:
        own = next(int(line.split()[1]) for line in f if line.startswith("RssAnon"))
    clients = {}
    for name in os.listdir(f"/proc/{pid}/fdinfo"):
        try:
            with open(f"/proc/{pid}/fdinfo/{name}", encoding="utf-8") as f:
                about = dict(line.strip().split(":", 1) for line in f if ":" in line)
        except OSError:
            continue
        if "drm-client-id" in about:
            # The same one can be open more than once.
            clients[about["drm-client-id"]] = sum(
                int(v.split()[0]) * (1024 if "MiB" in v else 1) for k, v in about.items() if k.startswith("drm-resident-")
            )
    note(f"memory, {what}: {own // 1024} MB of its own, {sum(clients.values()) // 1024} MB for graphics")


def heavy():
    """The highlighter, a drawing with 500 lines, and the memory."""
    load()
    Program("Slides", "full")
    shell = int(os.environ["INKDOCK_SHELL"])
    memory("before", shell)
    start()
    settle()
    memory("Markup on", shell)
    press("highlighter")
    timed("highlighter, short lines", short_lines(48))
    js("markup._sheet.clear(); 0")
    timed("highlighter, one long line", long_line())
    js("markup._sheet.clear(); t.scribble(500); 0")
    settle()
    look("500-lines")
    memory("500 lines", shell)
    timed("highlighter over 500 lines", short_lines(24, top=900))
    press("color-e01b24")
    press("thin")
    timed("pen over 500 lines", short_lines(24, top=1000))
    for name in ("undo", "redo", "clear", "undo"):
        times = []
        for _ in range(1 if name == "clear" else 20):
            js(f"t.clock(() => markup._change((s) => s.{name}())); 0")
            until(lambda: js("t.time"))
            times.append(js("t.time"))
        work, shown = (sorted(t[i] for t in times) for i in (0, 1))
        note(f"{name}, {len(times)} times with 500 lines: work {sum(work) / len(work):.1f} ms, at most {work[-1]:.1f}; on the screen after {sum(shown) / len(shown):.1f} ms, at most {shown[-1]:.1f}")
    drop()
    time.sleep(1.8)
    memory("after the end", shell)
    for _ in range(10):
        start()
        js("t.scribble(50); 0")
        settle()
        drop()
    # The graphics driver keeps what was given back for some seconds.
    for wait in (1.8, 5, 10):
        time.sleep(wait)
        settle()
        memory(f"after ten more times, {wait} s later", shell)


MESSAGE = "All 8 places are used. Hold a color to change or delete it."


def hold(what, how, seconds=0.9, away=0):
    """A button of the panel that is held. `away` is how far it is left meanwhile."""
    until(lambda: is_drawn(box(f"inkdock-markup-{what}")))
    place = box(f"inkdock-markup-{what}")
    hold_at(place["x"] + place["width"] / 2, place["y"] + place["height"] / 2, how, seconds, away)


def hold_at(x, y, how, seconds=0.9, away=0):
    down, move, up = {
        "finger": (f"t.touch('down', 0, {x}, {y})", f"t.touch('move', 0, {x + away}, {y})", "t.touch('up', 0)"),
        "pen2": (f"t.pen2.near(true); t.pen2.move({x}, {y}, 0); t.pen2.tip(true)", f"t.pen2.move({x + away}, {y}, 0.5)", "t.pen2.tip(false); t.pen2.near(false)"),
        "mouse": (f"t.point({x}, {y}); t.button(1, true)", f"t.point({x + away}, {y})", "t.button(1, false)"),
        "right": (f"t.point({x}, {y}); t.button(3, true)", "0", "t.button(3, false)"),
    }[how]
    js(f"{down}; 0")
    settle()
    if away:
        js(f"{move}; 0")
    time.sleep(seconds)
    js(f"{up}; 0")
    settle()


def places_of(picture, color, xs, ys):
    """Where a color is, at some places of a picture, in GNOME's points."""
    wanted = bytes.fromhex(color[1:])
    # Only once: it copies the whole picture.
    data, step, n = picture.get_pixels(), picture.get_rowstride(), picture.get_n_channels()
    at = {(x, y): int(y * 1.5) * step + int(x * 1.5) * n for y in ys for x in xs}
    return [place for place, i in at.items() if data[i : i + 3] == wanted]


ORANGE, PINK, TEAL, PURPLE = "#ff7800", "#e83e8c", "#009d9a", "#8a3ffc"


def color_file():
    folder = f"{os.environ['XDG_CONFIG_HOME']}/inkdock"
    os.makedirs(folder, exist_ok=True)
    return f"{folder}/sketch-colors.ini"


def keep(colors):
    """As the sketch pad does it."""
    file = color_file()
    with open(f"{file}.test", "w", encoding="utf-8") as f:
        f.write(f"[colors]\nrecent={';'.join(colors)}\n")
    os.rename(f"{file}.test", file)


def kept():
    try:
        with open(color_file(), encoding="utf-8") as f:
            lines = f.read().split("\n")
    except FileNotFoundError:
        return None
    return next((line.removeprefix("recent=").strip(";") for line in lines if line.startswith("recent=")), None)


def custom():
    return js("markup._panel._customColors")


def tool(kind="pen"):
    return js(f"markup._tools.{kind}")


def colors():
    """Custom colors: always in their places, and what holding one opens."""

    def is_menu():
        return box("inkdock-markup-color-change") is not None

    def said():
        return js("t.find('inkdock-markup-hint').visible ? t.find('inkdock-markup-hint').text : ''")

    load()
    Program("Slides", "full")
    start()
    until(lambda: is_drawn(box("inkdock-markup-colors")))
    look("colors-markup-none", all_screens=True)
    check("no colors, so nothing about holding them", "", said())

    # What was reported: five colors, and one is used again.
    five = [ORANGE, PINK, TEAL, PURPLE, "#33b1ff"]
    for color in five:
        press("colors")
        press(f"pick-{color[1:]}")
        until(lambda: tool() == color)
    until(lambda: kept() == ";".join(five))
    press(f"custom-{PINK[1:]}")
    check("five colors, the second used again: all five in the same order", (five, ";".join(five), PINK), (custom(), kept(), tool()))
    check("the line below them", "Hold a color to change it", said())
    press("colors")
    press(f"pick-{TEAL[1:]}")
    check("one that is there is chosen, not added again", (True, five), (until(lambda: tool() == TEAL), custom()))
    check("and that is said", "You have that color already. It is chosen now.", said())

    # The hold.
    panel = box("inkdock-markup-panel")
    for how in ("finger", "pen2", "mouse", "right"):
        hold(f"custom-{PINK[1:]}", how, 0.1 if how == "right" else 0.9)
        check(f"held with {how}: it can be changed, and that was no tap", (True, TEAL), (is_menu(), tool()))
        check(f"{how}: the panel stays where it is", panel, box("inkdock-markup-panel"))
        if how == "finger":
            look("colors-markup-held", all_screens=True)
        press("color-cancel")
        check(f"{how}: Cancel changes nothing", (False, five), (is_menu(), custom()))
    for how in ("finger", "pen2", "mouse"):
        hold(f"custom-{PINK[1:]}", how, 0.9, away=-60)
        check(f"moved away with {how}: nothing", False, is_menu())
    press("thin")
    for how in ("finger", "pen2", "mouse"):
        press(f"custom-{TEAL[1:]}")
        hold(f"custom-{PINK[1:]}", how, 0.3)
        check(f"a short one with {how} is a tap", (False, PINK), (is_menu(), tool()))
    hold("color-1c5fd6", "finger")
    check("a quick color cannot be changed", (False, "#1c5fd6"), (is_menu(), tool()))
    js("t.find('inkdock-markup-custom-e83e8c').emit('popup-menu'); 0")
    check("the menu key opens it as well", True, is_menu())
    press("color-cancel")
    # A palm, while either pen is near.
    for pen, x, y in (("pen", 600, 500), ("pen2", 1500, 1300)):
        js(f"t.{pen}.near(true); t.{pen}.move({x}, {y}, 0); 0")
        place = box(f"inkdock-markup-custom-{PINK[1:]}")
        x1, y1 = place["x"] + place["width"] / 2, place["y"] + place["height"] / 2
        js(f"t.touch('down', 0, {x1}, {y1}); 0")
        for i in range(12):
            js(f"t.{pen}.move({x + i}, {y}, 0); 0")
            time.sleep(0.08)
        check(f"a palm holds nothing while {pen} is near", False, is_menu())
        js(f"t.touch('up', 0); t.{pen}.near(false); 0")
        settle()
    time.sleep(1)

    # Change.
    press(f"custom-{PINK[1:]}")
    stroke([(300, 300), (900, 300)], pressure=1)
    hold(f"custom-{PINK[1:]}", "finger")
    js("globalThis.pens = []; globalThis.show = markup._panel.show; markup._panel.show = function (s) { pens.push(s.pen); show.call(this, s); }; 0")
    press("color-change")
    press("pick-8f4300")
    changed = [ORANGE, "#8f4300", TEAL, PURPLE, "#33b1ff"]
    check("changed in the same place, and the pen has it", (True, changed), (until(lambda: tool() == "#8f4300"), custom()))
    check("and no other one on the way", False, "#e01b24" in js("delete markup._panel.show; pens"))
    check("the ink keeps its color", (232, 62, 140), color_at(look(), 600, 300))
    hold("custom-8f4300", "finger")
    press("color-change")
    press(f"pick-{PURPLE[1:]}")
    check("changed to one that is there: that is chosen", (True, changed), (until(lambda: tool() == PURPLE), custom()))
    check("and said", "You have that color already. It is chosen now.", said())

    # Delete and Undo.
    press("highlighter")
    press(f"custom-{PURPLE[1:]}")
    hold(f"custom-{PURPLE[1:]}", "finger")
    press("color-delete")
    less = [c for c in changed if c != PURPLE]
    check("deleted at once, the later one moved up", (True, less), (until(lambda: kept() == ";".join(less)), custom()))
    check("both tools have their first color again", ("#e01b24", "#ffd400"), (tool(), tool("highlighter")))
    look("colors-markup-deleted", all_screens=True)
    press("undelete")
    check("Undo brings it back to its place", True, until(lambda: kept() == ";".join(changed)))
    check("and to the tools", True, until(lambda: (tool(), tool("highlighter")) == (PURPLE, PURPLE)))
    check("and the button is gone", True, until(lambda: box("inkdock-markup-undelete") is None))
    press("highlighter")
    press("color-e01b24")
    more = [*changed, "#010203"]
    keep(more)
    until(lambda: custom() == more)
    places = box("inkdock-markup-panel"), box("inkdock-markup-undo")
    hold(f"custom-{PURPLE[1:]}", "finger")
    press("color-delete")
    less.append("#010203")
    check("one that is not in use", (True, "#e01b24"), (until(lambda: custom() == less), tool()))
    js("globalThis.same = t.find('inkdock-markup-custom-009d9a'); 0")
    check("Undo goes by itself", True, until(lambda: js("!t.find('inkdock-markup-undelete')?.reactive"), 9))
    check("and nothing moves under the finger", (*places, True), (box("inkdock-markup-panel"), box("inkdock-markup-undo"), js("same === t.find('inkdock-markup-custom-009d9a')")))

    # Eight.
    eight = less + ["#ffffff", "#ffbe8f", "#d4bbff"]
    keep(eight)
    check("those of the sketch pad come by themselves", True, until(lambda: custom() == eight))
    press("colors")
    check("a ninth: a message instead of the colors", (True, None), (until(lambda: said() == MESSAGE), box("inkdock-markup-pick-ff7800")))
    panel = box("inkdock-markup-panel")
    check("all fits on the lower screen", True, panel["y"] >= 1200 and panel["y"] + panel["height"] <= 1776)
    look("colors-markup-full", all_screens=True)
    check("none is lost", ";".join(eight), kept())
    check("a white one can be held too, although white is a quick color", True, hold("custom-ffffff", "finger") or is_menu())
    press("color-cancel")
    press("color-ffffff")
    keep([c for c in eight if c != "#ffffff"])
    until(lambda: len(custom()) == 7)
    check("a quick color in use stays in use", "#ffffff", tool())

    drop()


def colors_both():
    """The sketch pad and Markup, both open: neither undoes what the other did."""
    three = [ORANGE, "#123456", TEAL]
    keep(three)
    load()
    start()
    until(lambda: custom() == three)
    pad = subprocess.Popen([f"{os.environ['INKDOCK_PROGRAMS']}/inkdock-sign", "--gapplication-service"])
    time.sleep(1)
    subprocess.run(["gapplication", "action", "org.inkdock.Sign", "sketch"], check=True)
    until(lambda: js("Boolean(t.window('Sketch pad'))"), 10)
    time.sleep(1)
    # On the main screen, where Markup does not take the pen of the lower one.
    js("t.place('Sketch pad', 100, 120, 1500, 560, false); 0")
    time.sleep(1)

    def spots(color):
        """Where a color is in the window of the sketch pad, right of the paper."""
        return places_of(look("both"), color, range(1100, 1600, 6), range(130, 680, 6))

    def in_pad(color):
        found = spots(color)
        return found[len(found) // 2] if found else None

    check("the sketch pad shows all three", True, all(in_pad(c) for c in three))
    press("custom-123456")
    x, y = in_pad("#123456")
    hold_at(x, y, "mouse")
    held = spots("#123456")
    check("held in the sketch pad, the color is shown large", True, len(held) > 100)
    x0, x1, y1 = held[0][0], held[-1][0], held[-1][1]
    button = 9 * 1920 / 310 + 4
    js(f"t.click({(x0 + x1) / 2}, {y1 + 4 + button * 1.5}); 0")
    left = [ORANGE, TEAL]
    check("deleted there, it is gone here", True, until(lambda: custom() == left))
    check("and the pen of Markup has its first color", "#e01b24", tool())
    hold(f"custom-{ORANGE[1:]}", "finger")
    press("color-delete")
    until(lambda: kept() == TEAL)
    check("deleted here, it is gone there", (True, True), (until(lambda: in_pad(ORANGE) is None, 5), in_pad(TEAL) is not None))
    hold(f"custom-{TEAL[1:]}", "finger")
    press("color-delete")
    check("the last one deleted here is gone there", (True, True), (until(lambda: kept() == ""), until(lambda: in_pad(TEAL) is None, 5)))
    keep([PURPLE])
    until(lambda: in_pad(PURPLE))
    x, y = in_pad(PURPLE)
    hold_at(x, y, "mouse")
    held = spots(PURPLE)
    x0, x1, y1 = held[0][0], held[-1][0], held[-1][1]
    js(f"t.click({(x0 + x1) / 2}, {y1 + 4 + button * 1.5}); 0")
    check("the last one deleted there is gone here", (True, True), (until(lambda: kept() == ""), until(lambda: custom() == [])))
    press("colors")
    press(f"pick-{PINK[1:]}")
    check("and a new one is alone", True, until(lambda: kept() == PINK))
    pad.kill()
    pad.wait()
    drop()


def colors_palm():
    """The sketch pad alone, on the lower screen, with the pen of that screen."""
    keep([ORANGE, TEAL])
    load()
    pad = subprocess.Popen([f"{os.environ['INKDOCK_PROGRAMS']}/inkdock-sign", "--gapplication-service"])
    time.sleep(1)
    subprocess.run(["gapplication", "action", "org.inkdock.Sign", "sketch"], check=True)
    until(lambda: js("Boolean(t.window('Sketch pad'))"), 10)
    time.sleep(1)

    def picture(name="pad"):
        shot = look(name, all_screens=True)
        return shot.new_subpixbuf(0, 1800, 2880, 864)

    def spots(color, name="pad"):
        return [(x, y + 1200) for x, y in places_of(picture(name), color, range(1200, 1920, 6), range(0, 576, 6))]

    def middle(color):
        found = spots(color)
        return found[len(found) // 2]

    def is_held(color):
        return len(spots(color)) > 60

    def write(y, seconds=1.0):
        """A slow line on the paper."""
        for i in range(int(seconds / 0.04)):
            js(f"t.pen2.move({500 + 8 * i}, {y}, 0.6); 0")
            time.sleep(0.03)

    x, y = middle(ORANGE)
    check("nothing is held yet", False, is_held(ORANGE))
    # The palm comes first, the pen before the palm has held long enough.
    js(f"t.touch('down', 0, {x}, {y}); 0")
    time.sleep(0.15)
    js("t.pen2.near(true); t.pen2.move(500, 1500, 0); t.pen2.tip(true); 0")
    write(1500)
    check("a palm holds nothing while the pen writes", False, is_held(ORANGE))
    js("t.pen2.tip(false); t.pen2.near(false); t.touch('up', 0); 0")
    time.sleep(0.8)
    # The pen holds a color, and the palm comes to rest on the paper.
    x, y = middle(TEAL)
    js(f"t.pen2.near(true); t.pen2.move({x}, {y}, 0); t.pen2.tip(true); 0")
    time.sleep(0.15)
    js("t.touch('down', 0, 700, 1600); 0")
    time.sleep(0.9)
    check("the pen holds a color, also with the palm on the paper", True, is_held(TEAL))
    js("t.pen2.tip(false); t.pen2.near(false); t.touch('up', 0); t.key('Escape'); 0")
    time.sleep(0.8)
    check("closed", False, is_held(TEAL))

    # Settings are changed while the pad is open.
    js(f"t.tap({x}, {y}); 0")
    time.sleep(0.3)
    schemas = f"{os.environ['XDG_DATA_HOME']}/gnome-shell/extensions/inkdock@inkdock.org/schemas"
    subprocess.run(["gsettings", "--schemadir", schemas, "set", "org.gnome.shell.extensions.inkdock", "sketch-color", "red"], check=True)
    keep([ORANGE])
    time.sleep(1)
    js("t.pen2.near(true); t.pen2.move(500, 1650, 0); t.pen2.tip(true); 0")
    write(1650)
    js("t.pen2.tip(false); t.pen2.near(false); 0")
    time.sleep(0.3)
    line = [color_at(picture("red"), 600, 450 + d) for d in range(-4, 5)]
    check("without its color the pen has the one that is in Settings now", True, (200, 30, 30) in line)
    pad.kill()
    pad.wait()


def colors_pictures():
    """For a review: none, three and eight colors, what holding one opens, and the
    messages, in Markup and in the sketch pad."""
    folder = own_look()
    many = ["#e07a1f", "#7a3fb0", "#0f8f8f", "#d6336c", "#33b1ff", "#8ac926", "#7a4a21", "#ffffff"]

    def lower(name):
        time.sleep(0.4)
        look(f"all-{name}", all_screens=True)
        shot = GdkPixbuf.Pixbuf.new_from_file(f"{folder}/all-{name}.png")
        shot.new_subpixbuf(0, 1800, 2880, 864).savev(f"{folder}/{name}.png", "png", [], [])
        os.remove(f"{folder}/all-{name}.png")

    def each(name):
        for count, word in ((0, "none"), (3, "three"), (8, "eight")):
            keep(many[:count])
            time.sleep(0.6)
            lower(f"colors-{name}-{word}")

    js("markup.start(); 0")
    until(is_on)
    each("markup")
    press("colors")
    until(lambda: js("t.find('inkdock-markup-hint').text") == MESSAGE)
    lower("colors-markup-full")
    hold("custom-0f8f8f", "finger")
    lower("colors-markup-held")
    press("color-delete")
    until(lambda: box("inkdock-markup-undelete"))
    lower("colors-markup-deleted")
    drop()
    pad = subprocess.Popen([f"{os.environ['INKDOCK_PROGRAMS']}/inkdock-sign", "--gapplication-service"])
    time.sleep(1)
    subprocess.run(["gapplication", "action", "org.inkdock.Sign", "sketch"], check=True)
    until(lambda: js("Boolean(t.window('Sketch pad'))"), 10)
    time.sleep(1)
    each("pad")
    shot = GdkPixbuf.Pixbuf.new_from_file(f"{folder}/colors-pad-eight.png")

    def dot(color):
        found = places_of(shot, color, range(1200, 1920, 5), range(0, 576, 5))
        x, y = found[len(found) // 2]
        return x, y + 1200

    # "Add color" is below the last two.
    x, y = dot("#7a4a21")
    js(f"t.tap({x + 30}, {y + 60}); 0")
    lower("colors-pad-full")
    x, y = dot("#0f8f8f")
    hold_at(x, y, "finger")
    lower("colors-pad-held")
    pad.kill()
    pad.wait()


class Pad:
    """The sketch pad, in the middle of the main screen."""

    def __init__(self, height):
        self.height = height
        self.process = None
        self.start()

    def start(self):
        program = f"{os.environ['INKDOCK_PROGRAMS']}/inkdock-sign"
        self.process = subprocess.Popen([program, "--gapplication-service"])
        time.sleep(1)
        subprocess.run(["gapplication", "action", "org.inkdock.Sign", "sketch"], check=True)
        until(lambda: js("Boolean(t.window('Sketch pad'))"), 10)
        time.sleep(1)
        js(f"t.place('Sketch pad', 100, 120, 1720, {self.height}, false); 0")
        time.sleep(1)

    def again(self):
        """An empty one."""
        self.process.kill()
        self.process.wait()
        until(lambda: not js("Boolean(t.window('Sketch pad'))"))
        self.start()


def pad_speed(name, height, rows):
    pad = Pad(height)
    pids = {"GNOME Shell": int(os.environ["INKDOCK_SHELL"])}

    def again():
        pad.again()
        pids["sketch pad"] = pad.process.pid

    pids["sketch pad"] = pad.process.pid
    rounds(name, pids, again, rows)


def sketch():
    """The same for the sketch pad at its usual size, as a yardstick."""
    pad_speed("sketch pad", 540, 32)


def sketch_large():
    """And nearly as large as the screen, as a window over the slides would be."""
    pad_speed("large sketch pad", 1000, 66)


def a_page():
    """A file with one empty page."""
    path = f"{TMP}/taps.pdf"
    parts = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << >> >>",
    ]
    data, places = b"%PDF-1.7\n", []
    for i, part in enumerate(parts):
        places.append(len(data))
        data += b"%d 0 obj\n%s\nendobj\n" % (i + 1, part)
    table = b"".join(b"%010d 00000 n \n" % p for p in places)
    end = b"trailer << /Size 4 /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % len(data)
    with open(path, "wb") as f:
        f.write(data + b"xref\n0 4\n0000000000 65535 f \n" + table + end)
    return path


def slide(how, x, y, by):
    """A tap that moves `by` points to the right, as a quick one often does."""
    path = [x + by * (i / 6 - 0.5) for i in range(7)] if by else [x, x]
    first = path.pop(0)
    if how == "finger":
        js(f"t.touch('down', 0, {first}, {y}); 0")
    elif how == "mouse":
        js(f"t.point({first}, {y}); t.button(1, true); 0")
    else:
        js(f"t.{how}.near(true); t.{how}.move({first}, {y}, 0); t.{how}.tip(true); 0")
    for px in path:
        time.sleep(0.03)
        if how == "finger":
            js(f"t.touch('move', 0, {px}, {y}); 0")
        elif how == "mouse":
            js(f"t.point({px}, {y}); 0")
        else:
            js(f"t.{how}.move({px}, {y}, 0.4); 0")
    if how == "finger":
        js("t.touch('up', 0); 0")
    elif how == "mouse":
        js("t.button(1, false); 0")
    else:
        js(f"t.{how}.tip(false); t.{how}.near(false); 0")


def taps(whole_bar=None):
    """Buttons work at the first tap, also when the pen or the finger slides.

    With `whole_bar`, a screen, only those that `taps` leaves out.
    """
    title = "taps.pdf"
    program = f"{os.environ['INKDOCK_PROGRAMS']}/inkdock-sign"

    def frame(of):
        return js(f"(r => [r.x, r.y, r.width, r.height])(t.window('{of}').get_frame_rect())")

    def part(x, y, w, h):
        """A piece of the screen, as colors."""
        settle()
        path = f"{TMP}/part.png"
        js(f"t.picture({json.dumps(path)}, false, [{x}, {y}, {w}, {h}])")
        until(lambda: js("t.isSaved"), 10)
        picture = GdkPixbuf.Pixbuf.new_from_file(path)
        data, step, n = picture.get_pixels(), picture.get_rowstride(), picture.get_n_channels()
        scale = picture.get_width() / w
        at = lambda px, py: int(py * scale) * step + int(px * scale) * n
        return [[tuple(data[at(px, py) : at(px, py) + 3]) for px in range(w)] for py in range(h)]

    def count(rows, is_it):
        return sum(is_it(*c) for row in rows for c in row)

    colored = lambda r, g, b: max(r, g, b) - min(r, g, b) > 60
    blue = lambda r, g, b: b - r > 60 and b > 120
    red = lambda r, g, b: r - b > 100 and r - g > 100

    pdf = subprocess.Popen([program, a_page()])
    check("the PDF window opens", True, until(lambda: js(f"Boolean(t.window('{title}'))"), 15))
    time.sleep(1.2)
    # Where the buttons are, from the left and the right edge of the window.
    # `redline_narrow` in tests/ui.sh prints them.
    pen_at, arrow_at, fit_at, smaller_at = 84, 127, 260, 313
    for screen, pen, place in (("main", "pen", [300, 100, 1100, 800]), ("lower", "pen2", [300, 1230, 1100, 500])):
        if whole_bar not in (None, screen):
            continue
        js(f"t.place('{title}', {', '.join(map(str, place))}, false); 0")
        until(lambda: frame(title) == place)
        time.sleep(0.4)
        left, top, width, height = place
        y = top + height - 33
        header = top + 33

        def is_on():
            """A tool that is on has a blue frame."""
            return count(part(left + pen_at - 22, y - 22, 44, 44), blue) > 60

        def is_open():
            """The page is white, so the only colors on it are in the drop-down."""
            return count(part(left + 20, y - 340, 420, 300), colored) > 400

        def page_width():
            """The page is white and what is beside it is gray."""
            return sum(min(c) == 255 for c in part(left, top + 200, width, 1)[0])

        on_page = lambda: count(part(left + 500, top + 150, 300, 120), red)
        if whole_bar:
            # The rest of the bar, each button with pen and finger. `did` waits for
            # the change, and a little longer, so that a second one is seen too.
            def did(state, wanted):
                until(lambda: state() == wanted, 3)
                time.sleep(0.2)
                return state() == wanted

            # Signature asks where it goes, in place of the buttons.
            asks = lambda: count(part(left + 183 - 22, y - 22, 44, 44), colored) < 20
            copies = lambda: len(glob.glob(f"{TMP}/taps-redline*.pdf"))
            erase_on = lambda: count(part(left + 282 - 22, y - 22, 44, 44), blue) > 60
            for how in (pen, "finger"):
                tap = lambda at: slide(how, left + at, y, by)
                worked = {n: [] for n in ("Signature", "Erase", "Clear page", "Undo", "Redo", "Save a copy")}
                for i, by in enumerate((0, 12, 20)):
                    if not is_on():
                        slide("mouse", left + pen_at, y, 0)
                        check(f"{screen}, {how}: the pen is on", True, until(is_on))
                    before = on_page()
                    # A place of its own for each line.
                    slide(pen, left + 650, top + 160 + 15 * i + 45 * (how == "finger"), 200)
                    until(lambda: on_page() > before)
                    ink = on_page()
                    is_new = ink > before
                    tap(394)
                    worked["Undo"].append(is_new and did(on_page, before))
                    tap(450)
                    worked["Redo"].append(is_new and did(on_page, ink))
                    tap(338)
                    worked["Clear page"].append(did(on_page, 0))
                    slide("mouse", left + 394, y, 0)
                    did(on_page, ink)
                    saved = copies()
                    tap(width - 28)
                    worked["Save a copy"].append(did(copies, saved + 1))
                    tap(282)
                    on = did(erase_on, True)
                    tap(282)
                    worked["Erase"].append(on and did(erase_on, False))
                    tap(28)
                    worked["Signature"].append(did(asks, True))
                    slide("mouse", left + width - 40, y, 0)
                    did(asks, False)
                for what, good in worked.items():
                    check(f"{screen}, {how}: {what} works at each tap, calm or not", [True] * 3, good)
            continue

        buttons = [("Pen", left + pen_at, y, is_on), ("the arrow", left + arrow_at, y, is_open)]
        if screen == "main":
            buttons.append(("Zoom out", left + width - smaller_at, header, page_width))
        for what, x, at, state in buttons:
            for how in (pen, "finger", "mouse"):
                worked = []
                for by in (0, 12, 20, 0):
                    before = state()
                    slide(how, x, at, by)
                    time.sleep(0.2)
                    worked.append(state() != before)
                check(f"{screen}, {how}: {what} works at each tap, calm or not", [True] * 4, worked)
                if what == "Zoom out":
                    slide("mouse", left + width - fit_at, header, 0)
            check(f"{screen}: and the window stays where it is", place, frame(title))

        # Beside an open drop-down the pen closes it and leaves no mark.
        # The same page on both screens, so not the same place.
        line_at = 200 if screen == "main" else 255
        write = lambda: slide(pen, left + 650, top + line_at, 120)
        if not is_on():
            slide(pen, left + pen_at, y, 0)
        slide(pen, left + arrow_at, y, 0)
        time.sleep(0.25)
        look(f"taps-open-{screen}")
        check(f"{screen}: the drop-down is open", True, is_open())
        ink = on_page()
        write()
        check(f"{screen}: a line beside it closes it", False, is_open())
        check(f"{screen}: and is not drawn", ink, on_page())
        write()
        check(f"{screen}: the next one is drawn", True, on_page() > ink + 50)
        js(f"t.{pen}.near(true); t.{pen}.move({left + 400}, {top + 200}, 0); 0")
        before = is_on()
        slide("finger", left + pen_at, y, 12)
        time.sleep(0.25)
        check(f"{screen}: a finger works while the pen is near", True, is_on() != before)
        js(f"t.{pen}.near(false); 0")

        # A palm that rests on a button, comes before the pen and goes after it.
        before, ink = is_on(), on_page()
        if not before:
            slide(pen, left + pen_at, y, 0)
            time.sleep(0.25)
            before = is_on()
        js(f"t.touch('down', 0, {left + pen_at}, {y}); 0")
        time.sleep(0.1)
        slide(pen, left + 650, top + 230, 120)
        js("t.touch('up', 0); 0")
        time.sleep(0.25)
        check(f"{screen}: a palm on a button presses nothing while the pen writes", (True, True), (is_on() == before, on_page() > ink))
    pdf.kill()
    pdf.wait()
    if whole_bar:
        return

    keep([ORANGE, TEAL])
    pad = subprocess.Popen([program, "--gapplication-service"])
    time.sleep(1)
    subprocess.run(["gapplication", "action", "org.inkdock.Sign", "sketch"], check=True)
    until(lambda: js("Boolean(t.window('Sketch pad'))"), 10)
    time.sleep(1)
    js("t.place('Sketch pad', 100, 120, 1500, 560, false); 0")
    time.sleep(1)
    shot = look("taps-pad")
    spots = []
    for color in (ORANGE, TEAL):
        found = places_of(shot, color, range(1100, 1600, 6), range(130, 680, 6))
        spots.append(found[len(found) // 2])
    place = frame("Sketch pad")
    for how in ("pen", "finger", "mouse"):
        # Fingers count as a palm for a moment after the pen.
        time.sleep(0.8)
        worked = []
        for i, by in enumerate((0, 12, 0, 20, 20, 0)):
            x, y = (int(v) for v in spots[i % 2])
            before = part(x - 24, y - 24, 48, 48)
            slide(how, x, y, by)
            js("t.point(600, 900); 0")
            time.sleep(0.4)
            worked.append(part(x - 24, y - 24, 48, 48) != before)
        check(f"sketch pad, {how}: a color works at each tap, calm or not", [True] * 6, worked)
        check(f"sketch pad, {how}: and the window stays where it is", place, frame("Sketch pad"))
    pad.kill()
    pad.wait()


def taps_bar():
    """The other buttons of the PDF window: each does its work at the first tap."""
    taps("main")


def taps_bar_lower():
    """And on the lower screen."""
    taps("lower")


def is_ready():
    try:
        return js("Boolean(globalThis.t && Main.layoutManager.primaryMonitor)")
    except (GLib.Error, RuntimeError):
        return False


def main():
    parts = {f.__name__: f for f in (draws, tools, colors, colors_both, colors_palm, colors_pictures, below, ends, offer, offer_looks, joints, odd, alone, real, far, far_ends, far_sizes, far_upright, main_toolbar, lower_main, bare, far_pictures, pictures, copy, window, share, far_share, speed, far_speed, far_speed_4k, heavy, sketch, sketch_large, taps, taps_bar, taps_bar_lower)}
    if not until(is_ready, 20):
        sys.exit("GNOME Shell did not start")
    time.sleep(1)
    arrange()
    parts[sys.argv[1]]()
    sys.exit(1 if failures else 0)


main()
