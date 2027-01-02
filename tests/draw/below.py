# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later

"""A program under the drawing, like a slide show. It writes down what reaches
it: below.py <file> <title> [full]. With `glass` it is see-through, for the
comparison with a window that lies on top. With `film` it changes all the time,
and with `flip` it is another color after each click. With `slide` it shows a
made-up slide, for the pictures."""

import sys

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
import cairo  # noqa: E402
from gi.repository import Gdk, Gtk  # noqa: E402

path, title, *how = sys.argv[1:]
log = open(path, "a", buffering=1, encoding="utf-8")


def note(text):
    print(text, file=log)


def kind(gesture):
    event = gesture.get_current_event()
    if event.get_device_tool():
        return "pen"
    touch = Gdk.InputSource.TOUCHSCREEN
    return "finger" if event.get_device().get_source() == touch else "mouse"


def slide(_area, cr, width, height):
    # Made for a width of 1920, and as large on every other screen.
    cr.scale(width / 1920, width / 1920)
    width, height = 1920, height * 1920 / width
    def text(x, y, size, words, color=(0.13, 0.15, 0.2), bold=False):
        cr.set_source_rgb(*color)
        cr.select_font_face("Cantarell", 0, 1 if bold else 0)
        cr.set_font_size(size)
        cr.move_to(x, y)
        cr.show_text(words)

    cr.set_source_rgb(0.16, 0.42, 0.33)
    cr.rectangle(0, 0, width, 26)
    cr.fill()
    text(200, 330, 76, "Garden club: spring plan", bold=True)
    for y, words in ((560, "New soil for the raised beds"), (680, "Seeds in the greenhouse by March"), (800, "Open day in May")):
        cr.set_source_rgb(0.16, 0.42, 0.33)
        cr.new_path()
        cr.arc(220, y - 14, 8, 0, 7)
        cr.fill()
        text(260, y, 42, words)
    for i, (high, name) in enumerate(((150, "2023"), (210, "2024"), (190, "2025"), (290, "2026"))):
        x = 1220 + 130 * i
        cr.set_source_rgb(0.55, 0.75, 0.66)
        cr.rectangle(x, 860 - high, 90, high)
        cr.fill()
        text(x + 12, 900, 28, name)
    text(1220, 480, 34, "Members", bold=True)


def activate(app):
    window = Gtk.ApplicationWindow(application=app, title=title)
    window.set_default_size(900, 600)
    style = Gtk.CssProvider()
    style.load_from_string(
        "window { background: rgba(0, 120, 0, 0.2); }"
        if "glass" in how
        else "window { background: #000000; }"
        if "black" in how
        else "window { background: #ffffff; }"
    )
    Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), style, 800)
    if "glass" in how:
        window.set_decorated(False)
    click = Gtk.GestureClick(button=0)
    click.connect("pressed", lambda g, *_: note(f"press {kind(g)}"))
    click.connect("released", lambda g, *_: note(f"release {kind(g)}"))
    window.add_controller(click)
    motion = Gtk.EventControllerMotion()
    motion.connect(
        "motion",
        lambda c, *_: note("move pen" if c.get_current_event().get_device_tool() else "move mouse"),
    )
    window.add_controller(motion)
    keys = Gtk.EventControllerKey()
    keys.connect("key-pressed", lambda _c, value, *_: note(f"key {Gdk.keyval_name(value)}"))
    window.add_controller(keys)
    if "through" in how:
        window.connect(
            "map",
            lambda w: w.get_surface().set_input_region(cairo.Region()),
        )
    if "film" in how or "flip" in how:
        area, state = Gtk.DrawingArea(), {"n": 0}

        def paint(_area, cr, width, height):
            n = state["n"]
            if "flip" in how:
                cr.set_source_rgb(*((1, 0, 0) if n % 2 else (0, 0, 1)))
                cr.paint()
                return
            for i in range(24):
                cr.set_source_rgb((i * 7 + n) % 60 / 60, i / 24, 0.5)
                cr.rectangle(width * i / 24, 0, width / 24 + 1, height)
                cr.fill()

        def step(*_):
            state["n"] += 1
            area.queue_draw()
            return True

        area.set_draw_func(paint)
        window.set_child(area)
        if "film" in how:
            area.add_tick_callback(step)
        else:
            click.connect("pressed", step)
    if "slide" in how:
        area = Gtk.DrawingArea()
        area.set_draw_func(slide)
        window.set_child(area)
    if "full" in how:
        window.fullscreen()
    window.present()
    note("ready")


app = Gtk.Application(flags=1 << 5)
app.connect("activate", activate)
app.run([])
