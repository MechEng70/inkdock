#!/usr/bin/python3 -I
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
"""Writes the extension's stylesheet.css and rules.js from extension/themes.css.

GNOME Shell has no var() in its stylesheets. So what is the same in all themes
is written once, and only what a theme can change once for each theme. rules.js
has the same rules with their names, for looks that are not in the stylesheet.

Usage: scripts/stylesheet.py [<from> <stylesheet> <rules>]
"""

import json
import pathlib
import re
import sys

HERE = pathlib.Path(__file__).resolve().parent.parent / "extension"
LOOK = ".inkdock-look-"
SHARED = ".inkdock-look"
# The number pad has its theme on itself, everything else on what it is in.
ROOT = ".inkdock-pad"
NAME = re.compile(r"var\((--[a-z-]+)\)")
COLOR = re.compile(r"#[0-9a-fA-F]{3,8}\b|\brgba?\(|\btransparent\b")
HEAD = """/* Copyright (C) 2026 MechEng70
 * SPDX-License-Identifier: GPL-3.0-or-later
 */

/* Written by scripts/stylesheet.py from extension/themes.css. Do not change it
 * here. */
"""


RULES_HEAD = """// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Written by scripts/stylesheet.py from extension/themes.css. Do not change it
// here.

"""


def read(text):
    """The themes as {theme: {name: value}}, and the rules as a list of
    (selectors, [(property, value)])."""
    themes, rules, shared = {}, [], {}
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    for selectors, body in re.findall(r"([^{}]+)\{([^{}]*)\}", text):
        selectors = [" ".join(s.split()) for s in selectors.split(",")]
        lines = [line.split(":", 1) for line in body.split(";") if line.strip()]
        lines = [(p.strip(), " ".join(v.split())) for p, v in lines]
        if selectors[0] == SHARED:
            shared = dict(lines)
        elif selectors[0].startswith(LOOK):
            for look in selectors:
                themes.setdefault(look.removeprefix(LOOK), {}).update(lines)
        else:
            rules.append((selectors, lines))
    themes = {t: {**shared, **names} for t, names in themes.items()}
    check(themes, rules)
    # One name can have the value of another.
    for names in themes.values():
        while any(NAME.search(v) for v in names.values()):
            for name, value in names.items():
                names[name] = NAME.sub(lambda m: names[m[1]], value)
    return themes, rules


def check(themes, rules):
    used = {n for _, lines in rules for _, v in lines for n in NAME.findall(v)}
    if not themes:
        sys.exit("No themes found")
    for theme, names in themes.items():
        if wrong := used ^ set(names):
            sys.exit(f"{theme}: missing or not used: {', '.join(sorted(wrong))}")
        for name in names:
            seen = []
            while m := NAME.search(names[name]):
                if m[1] not in names or name in seen:
                    sys.exit(f"{theme}: {name} has no value")
                seen.append(name)
                name = m[1]
    for selectors, lines in rules:
        for name, value in lines:
            if COLOR.search(value):
                sys.exit(f"{selectors[0]}: {name} needs a named color, not {value}")


def within(theme, selector):
    look = LOOK + theme
    is_root = re.match(re.escape(ROOT) + r"(\.|$)", selector)
    return selector + look if is_root else f"{look} {selector}"


def write(themes, rules):
    out = [HEAD]
    # A rule for one theme counts more than one for all, whatever their order. So
    # a property is always in the one or always in the other.
    themed = {p for _, lines in rules for p, v in lines if NAME.search(v)}

    def rule(selectors, lines):
        if lines:
            body = "".join(f"  {p}: {v};\n" for p, v in lines)
            out.append(",\n".join(selectors) + " {\n" + body + "}\n")

    for selectors, lines in rules:
        rule(selectors, [(p, v) for p, v in lines if p not in themed])
    for theme, names in themes.items():
        for selectors, lines in rules:
            rule(
                [within(theme, s) for s in selectors],
                [
                    (p, NAME.sub(lambda m: names[m[1]], v))
                    for p, v in lines
                    if p in themed
                ],
            )
    return "\n".join(out)


def write_rules(themes, rules):
    lines = "".join(f"  {json.dumps(rule)},\n" for rule in rules)
    names = "".join(f"  {json.dumps(t)}: {json.dumps(n)},\n" for t, n in themes.items())
    return (
        f"{RULES_HEAD}// prettier-ignore\nexport const RULES = [\n{lines}];\n\n"
        f"// prettier-ignore\nexport const NAMES = {{\n{names}}};\n"
    )


def main():
    home = HERE / "inkdock@inkdock.org"
    files = HERE / "themes.css", home / "stylesheet.css", home / "rules.js"
    if len(sys.argv) == 4:
        files = map(pathlib.Path, sys.argv[1:])
    source, sheet, rules = files
    parts = read(source.read_text())
    sheet.write_text(write(*parts))
    rules.write_text(write_rules(*parts))


if __name__ == "__main__":
    main()
