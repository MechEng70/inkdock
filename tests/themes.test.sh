#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The themes of the toolbar and the number pad, as the stylesheet has them:
# every text and icon can be read in every state, and no size differs. What
# GNOME makes of it is tested in tests/toolbar.sh. Only reads.
set -u
cd "$(dirname "$0")/.." || exit 1
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
extension=extension/inkdock@inkdock.org
failures=0
check() { # check <what> <wanted> <got>
  if [ "$2" = "$3" ]; then
    echo "ok    $1"
  else
    echo "FAIL  $1: wanted $2, got $3"
    failures=1
  fi
}

scripts/stylesheet.py extension/themes.css "$tmp/stylesheet.css" "$tmp/rules.js"
for file in stylesheet.css rules.js; do
  check "$file is up to date (else run scripts/stylesheet.py)" same \
    "$(cmp -s "$tmp/$file" "$extension/$file" && echo same || echo different)"
done

refused() { # refused <what> <sed command> <part of the message>
  sed "$2" extension/themes.css >"$tmp/bad.css"
  local message
  if message=$(scripts/stylesheet.py "$tmp/bad.css" "$tmp/out.css" "$tmp/out.js" 2>&1); then
    message="no error"
  fi
  check "refuses $1" "$3" "$(grep -o "$3" <<<"$message" || echo "$message")"
}
refused "a theme without one of the names" '0,/^  --hover: .*/s///' "missing or not used: --hover"
refused "a name that nothing uses" '0,/^  --hover: .*/s//&\n  --other: #000000;/' "missing or not used: --other"
refused "a name that goes round in circles" 's/--button-text: var(--text)/--button-text: var(--button-text)/' "has no value"
refused "a color without a name" '0,/^  color: var(--text)/s//  color: #ffffff/' "needs a named color, not #ffffff"

cat >"$tmp/names.js" <<JS
import { CLEARS, LOOKS, THEMES } from "file://$PWD/$extension/themes.js";
print(LOOKS.join(" "));
print(THEMES.map((t) => t.id).join(" "));
print(CLEARS.map((c) => c.id).join(" "));
JS
themes=$(gjs -m "$tmp/names.js")
check "Settings can store every theme, and no other" "$(sed -n 2p <<<"$themes")" \
  "$(sed -n '/<key name="theme"/,/<\/key>/s/.*<choice value="\(.*\)"\/>/\1/p' $extension/schemas/*.xml | xargs)"
check "the first one is what everybody has who never chose" "$(sed -n 2p <<<"$themes" | cut -d' ' -f1)" \
  "$(sed -n '/<key name="theme"/,/<\/key>/s/.*<default>"\(.*\)"<.*/\1/p' $extension/schemas/*.xml)"

check "nor any other transparency, but for the old one" "$(sed -n 3p <<<"$themes") outline" \
  "$(sed -n '/<key name="custom-transparency"/,/<\/key>/s/.*<choice value="\(.*\)"\/>/\1/p' $extension/schemas/*.xml | xargs)"

python3 -I - "$extension/stylesheet.css" "$(head -1 <<<"$themes")" <<'PYTHON' || failures=1
import re
import sys
from functools import reduce

text = re.sub(r"/\*.*?\*/", "", open(sys.argv[1]).read(), flags=re.S)
looks = sys.argv[2].split()
assert len(looks) == 9, looks
rules = []
for selectors, body in re.findall(r"([^{}]+)\{([^{}]*)\}", text):
    lines = [[p.strip() for p in b.split(":", 1)] for b in body.split(";") if b.strip()]
    for selector in selectors.split(","):
        rules.append((selector.split(), lines))
failures = 0


def check(what, bad):
    global failures
    print(f"FAIL  {what}: {bad}" if bad else f"ok    {what}")
    failures += bool(bad)


SIDES = ("top", "right", "bottom", "left")


def names(part):
    return set(re.findall(r"[.:]?[\w-]+", part))


def style(*path):
    """What counts for the last of `path`, each one inside the one before."""
    path = [names(p) for p in path]
    found = []
    for i, (parts, lines) in enumerate(rules):
        rest = [names(p) for p in parts]
        if not rest[-1] <= path[-1]:
            continue
        at = 0
        for step in path[:-1]:
            if at < len(rest) - 1 and rest[at] <= step:
                at += 1
        if at == len(rest) - 1:
            found.append((sum(map(len, rest)), i, lines))
    found.sort(key=lambda f: f[:2])
    now = {}
    for p, v in (line for _, _, lines in found for line in lines):
        if p == "border":
            now |= {f"border-{side}-width": v.split()[0] for side in SIDES}
        now[p] = v
    return now


def color(value):
    if value == "transparent":
        return 0, 0, 0, 0
    if value.startswith("#"):
        return *(int(value[i : i + 2], 16) for i in (1, 3, 5)), 1
    return tuple(float(v) for v in re.findall(r"[\d.]+", value))


def over(top, below):
    a = top[3]
    return *(t * a + b * (1 - a) for t, b in zip(top[:3], below)), 1


def light(c):
    parts = [v / 255 for v in c[:3]]
    parts = [v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4 for v in parts]
    return 0.2126 * parts[0] + 0.7152 * parts[1] + 0.0722 * parts[2]


def contrast(a, b):
    a, b = sorted((light(a), light(b)))
    return (b + 0.05) / (a + 0.05)


assert round(contrast((255, 255, 255), (0, 0, 0)), 1) == 21
assert round(contrast(color("#777777"), color("#ffffff")), 2) == 4.48  # As published.

ACTIONS = ["", ":hover", ":focus", ":active", ":hover:active", ":focus:active"]
ACTIONS += [":insensitive"]
STATES = ["", ".is-on", ".is-off", ".is-warning", ".is-open"]


def number(value):
    return float(re.match(r"[\d.]+", value)[0])


def size(now):
    """What a button adds to the width of its text, and its height."""

    def all_of(*sides):
        lines = [f"{p}-{s}" for s in sides for p in ("padding", "border")]
        lines = [f"{p}-width" if p.startswith("border") else p for p in lines]
        return sum(number(now.get(p, "0")) for p in lines)

    tall = number(now.get("height") or now["min-height"])
    return all_of("left", "right"), tall + all_of("top", "bottom")


for look in looks:
    bar, pad = (f".{look}", ".inkdock-toolbar"), f".inkdock-pad.{look}"
    parts = {
        "bar": bar,
        "note": (*bar, ".inkdock-note"),
        "slider": (*bar, ".inkdock-brightness", ".slider"),
        "pad": (pad,),
        "handle": (pad, ".inkdock-pad-handle"),
    }
    for action in ACTIONS:
        for state in STATES:
            for busy in ("", ".is-busy"):
                part = f".inkdock-button{state}{busy}{action}"
                parts[part] = (*bar, part)
    for action in ("", ":hover", ":active", ":hover:active"):
        for key in (".inkdock-pad-small", ".inkdock-key"):
            parts[key + action] = (pad, key + action)
    low, sizes, edges = [], [], []
    for what, path in parts.items():
        now = style(*path)
        # Everything below the words, from the bottom up.
        layers = [style(*path[: i + 1]).get("background-color") for i in range(len(path))]
        layers = [color(v) for v in layers if v]
        # On a background that can be seen through stands nothing without a field.
        is_bare = what in ("bar", "pad") and layers[-1][3] < 1
        # The words of Outline have a soft edge for the wallpaper. How they look
        # there is measured in pictures, in tests/toolbar.sh.
        is_soft = look == "inkdock-look-outline" and layers[-1][3] < 1
        if not is_bare and not is_soft:
            got = min(
                contrast(color(now["color"]), reduce(lambda b, t: over(t, b), layers, behind))
                for behind in ((0, 0, 0), (255, 255, 255))
            )
            if got < 4.5:
                low.append(f"{what} {got:.2f}")
        if ":active" in what or ":focus" in what:
            rest = style(*path[:-1], re.sub(":(active|focus)", "", path[-1]))
            if size(now) != size(rest):
                sizes.append(f"{what} {size(now)} not {size(rest)}")
        if look.endswith("high-contrast"):
            edge = now.get("border-color")
            if edge and contrast(color(edge), color("#000000")) < 4.5:
                edges.append(what)
    # Part of the tab is what is behind it.
    tab = style(f".{look}", ".inkdock-tab")
    for behind in ((0, 0, 0), (255, 255, 255)):
        got = contrast(color(tab["color"]), over(color(tab["background-color"]), behind))
        if got < 4.5 and look != "inkdock-look-outline":
            low.append(f"tab {got:.2f}")
    check(f"{look}: everything can be read", low)
    check(f"{look}: a button is as large while it is down or has the focus", sizes)
    if look.endswith("high-contrast"):
        check("clear borders", edges)
sys.exit(bool(failures))
PYTHON
exit "$failures"
