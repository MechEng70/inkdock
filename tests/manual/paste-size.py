# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later

"""Pastes a picture into real programs, for tests/manual/paste-size.sh."""

import os
import sys
import time

import gi

gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf, GLib  # noqa: E402

# Python runs without its usual folders, so programs cannot plant modules.
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from real_apps import Office, browser_command, click, open_page, probe, titles, until  # noqa: E402

PAGE = """<!doctype html><title>waiting</title>
<body contenteditable style="margin:0;font-size:20px">mail<script>
document.body.focus();
for (const what of ["focus", "keydown", "paste"])
  addEventListener(what, (e) => { document.title = "waiting " + what + " "
    + (e.key ?? [...(e.clipboardData?.types ?? [])]); }, true);
new MutationObserver(() => { const i = document.querySelector("img");
  if (i) i.decode().then(() => { const r = i.getBoundingClientRect();
    document.title = "pasted " + r.width.toFixed(1) + " " + r.height.toFixed(1)
      + " " + devicePixelRatio + " end"; }); })
  .observe(document.body, {childList: true, subtree: true});
</script>"""


def browser(name):
    program = open_page(name, PAGE, browser_command(name))
    try:
        def pasted():
            # The first program of a session can lose the keyboard again.
            time.sleep(0.7)
            probe("Focus")
            time.sleep(0.3)
            click()
            time.sleep(0.2)
            probe("Paste")
            time.sleep(0.5)
            return next((t for t in titles() if "pasted" in t), None)

        title = until(f"{name} pastes", pasted, 10)
    except RuntimeError as e:
        probe("Screenshot", GLib.Variant("(s)", (f"{os.environ['TMPDIR']}/{name}.png",)))
        time.sleep(1)
        raise RuntimeError(f"{e}, windows: {titles()}") from None
    finally:
        program.terminate()
        program.wait()
    width, height, ratio = map(float, title.split("pasted ")[1].split(" end")[0].split())
    print(f"{name}: {width:.0f} x {height:.0f} CSS pixels, at {ratio:g} device pixels each", flush=True)


def office(name, kind):
    app = Office(name, kind)
    document = app.document
    app.make("com.sun.star.frame.DispatchHelper").executeDispatch(app.frame, ".uno:Paste", "", 0, ())

    def pasted():
        if kind == "swriter":
            shapes = document.GraphicObjects
            return shapes.getByIndex(0) if shapes.Count else None
        page = document.DrawPages.getByIndex(0)
        return next((s for s in (page.getByIndex(i) for i in range(page.Count)) if "GraphicObject" in s.ShapeType), None)

    size = until(f"{name} pastes", pasted, 15).Size
    print(f"{name}: {size.Width / 100:.1f} x {size.Height / 100:.1f} mm", flush=True)
    app.close()


programs = sys.argv[1:]
picture = f"{os.environ['TMPDIR']}/sketch.png"
until("GNOME", lambda: [titles()], 20)  # No windows is an answer too.
found = GdkPixbuf.Pixbuf.new_from_file(picture)
mm = [v * 25.4 / 300 for v in (found.get_width(), found.get_height())]
print(f"drawn: {mm[0]:.1f} x {mm[1]:.1f} mm, {found.get_width()} x {found.get_height()} pixels in the file", flush=True)
probe("Copy", GLib.Variant("(s)", (picture,)))
time.sleep(0.5)
print("clipboard:", probe("Clipboard")[0], flush=True)
failed = 0
for name in programs:
    try:
        if name in ("chrome", "firefox"):
            browser(name)
        else:
            office(name, {"writer": "swriter", "impress": "simpress"}[name])
    except Exception as e:
        print(f"{name}: did not work: {e}", flush=True)
        failed = 1
sys.exit(failed)
