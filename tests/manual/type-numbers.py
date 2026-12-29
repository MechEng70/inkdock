# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later

"""Taps the number pad and looks what arrives in real programs, for tests/manual/type-numbers.sh."""

import json
import os
import subprocess
import sys
import time

from gi.repository import GLib

# Python runs without its usual folders, so programs cannot plant modules.
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from real_apps import Office, browser_command, click, open_page, probe, titles, until  # noqa: E402

FORM = """<!doctype html><title>waiting</title><form style="font-size:40px">
<input id=a autofocus><input id=b><button>OK</button></form><script>
document.forms[0].onsubmit = (e) => { e.preventDefault();
  document.title = "typed " + a.value + "|" + b.value + " end";
  a.value = b.value = ""; a.focus(); };
onclick = () => a.focus();
a.focus();
</script>"""
# 3.149, one back, Tab, -5, Enter.
KEYS = ["3", "period", "1", "4", "9", "BackSpace", "Tab", "minus", "5", "Return"]


NAMES = {"period": "decimal-point", "Return": "enter"}


def touch(rect):
    x, y, w, h = rect
    probe("Touch", GLib.Variant("(sdd)", ("down", x + w / 2, y + h / 2)))
    time.sleep(0.03)
    probe("Touch", GLib.Variant("(sdd)", ("up", 0, 0)))
    time.sleep(0.03)


def parts():
    return json.loads(probe("Toolbar")[0])["parts"]


def open_pad():
    """From the menu, like a user."""
    def icon():
        return json.loads(probe("Icon")[0])

    until("the icon", lambda: icon()["rect"], 10)
    touch(icon()["rect"])
    until("the menu", lambda: icon()["isSettled"], 5)
    touch(icon()["items"]["Number pad"]["rect"])
    until("the number pad", lambda: parts().get("pad", {}).get("shown"), 5)


def type_all(keys):
    """By finger on the number pad."""
    places = parts()
    for key in keys:
        touch(places[f"key-{NAMES.get(key, key).lower()}"]["rect"])


def num_lock(is_on):
    if probe("NumLock")[0] != is_on:
        probe("Key", GLib.Variant("(s)", ("Num_Lock",)))
    until("Num Lock", lambda: probe("NumLock")[0] == is_on, 3)


def shot(name):
    probe("Screenshot", GLib.Variant("(s)", (f"{os.environ['TMPDIR']}/{name}.png",)))
    time.sleep(1)


def browser(name):
    program = open_page(name, FORM, browser_command(name))
    try:
        time.sleep(1)
        probe("Focus")
        found = []
        for is_on in (False, True):
            num_lock(is_on)
            # Typed again if the browser was not ready for the first keys.
            def typed():
                probe("Focus")
                click()
                time.sleep(0.2)
                type_all(KEYS)
                time.sleep(0.4)
                return next((t.split("typed ")[1].split(" end")[0] for t in titles() if "typed " in t), None)

            found.append(until(f"{name} types", typed, 10))
            shot(name)
        return found == ["3.14|-5"] * 2, found
    except RuntimeError:
        shot(name)
        raise
    finally:
        program.terminate()
        program.wait()


def calc(name):
    app = Office(name, "scalc")
    sheet = app.document.Sheets.getByIndex(0)
    probe("Focus")
    time.sleep(0.5)
    for is_on in (False, True):
        num_lock(is_on)
        type_all(KEYS)
        time.sleep(0.5)
    found = [[sheet.getCellByPosition(x, y).Value for x in (0, 1)] for y in (0, 1)]
    shot(name)
    app.close()
    return found == [[3.14, -5.0]] * 2, found


def terminal(name):
    file = f"{os.environ['TMPDIR']}/typed"
    program = subprocess.Popen(["gnome-terminal", "--wait", "--", "sh", "-c", f"head -n 2 >{file}.part; mv {file}.part {file}"])
    until("terminal opens", titles)
    time.sleep(1.5)
    probe("Focus")
    for is_on in (False, True):
        num_lock(is_on)
        type_all(KEYS)
    until("terminal is done", lambda: os.path.exists(file), 5)
    program.wait(10)
    with open(file) as f:
        found = f.read()
    return found == "3.14\t-5\n" * 2, found


until("GNOME", lambda: [titles()], 20)  # No windows is an answer too.
open_pad()
failed = 0
for name in sys.argv[1:]:
    try:
        is_right, found = {"calc": calc, "terminal": terminal}.get(name, browser)(name)
        print(f"{'ok   ' if is_right else 'FAIL '} {name}: {found!r}", flush=True)
        failed |= not is_right
    except Exception as e:
        print(f"FAIL  {name}: {e}, windows: {titles()}", flush=True)
        failed = 1
sys.exit(failed)
