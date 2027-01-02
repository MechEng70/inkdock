#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The public documents: every link leads to a file and a heading that exist, also
# where a program or a script names a heading, the README stays short,
# nothing is left to decide, nothing points to a file that stays private, and no
# picture holds hidden text, such as the time it was made.
set -u
cd "$(dirname "$0")/.." || exit 1
private=$(sed -n "s/^left_out='\(.*\)'$/\1/p" scripts/publish-scan.sh)
[ -n "$private" ] || {
  echo "FAIL  the list of private files was not found in publish-scan.sh"
  exit 1
}
# shellcheck disable=SC2016 # This is Python, not shell.
git ls-files -co --exclude-standard | PRIVATE=$private python3 -Ic '
import os, re, sys

private = re.compile(os.environ["PRIVATE"])
names = ("tasks.md", "wbs.md", "status.md", "security-review.md", "CLAUDE.md", "remove-dev-tools", "beta-prep/")
# These two are the scan and its test. They name the private files on purpose.
scan = ("scripts/publish-scan.sh", "tests/publish-scan.test.sh", "tests/docs.test.sh")
files = [f for f in sys.stdin.read().split("\n") if f and os.path.isfile(f) and not private.search(f)]
bad = []


def headings(file):
    text = re.sub(r"(?ms)^```.*?^```", "", open(file).read())
    found = re.findall(r"(?m)^#+ (.*)$", text)
    return {re.sub(r"[^\w\- ]", "", h.lower()).replace(" ", "-") for h in found}


count = 0
for f in files:
    try:
        text = open(f).read()
    except UnicodeDecodeError:
        continue
    if f not in scan:
        bad += [f"{f}: names {n}, which stays private" for n in names if n in text]
        if "TO " + "DECIDE" in text:
            bad.append(f"{f}: something is left to decide")
    if not f.endswith(".md"):
        continue
    for link in re.findall(r"\]\(([^)\s]+)\)", text):
        if re.match(r"[a-z]+:", link):
            continue
        count += 1
        path, _, heading = link.partition("#")
        target = os.path.normpath(os.path.join(os.path.dirname(f), path)) if path else f
        if target not in files:
            bad.append(f"{f}: {link} leads nowhere")
        elif heading and heading not in headings(target):
            bad.append(f"{f}: {link} has no such heading")
# Where a script, a program or a form sends somebody to a heading.
named = 0
for f in files:
    if f in scan or not f.endswith((".sh", ".rs", ".js", ".yml")):
        continue
    text = open(f).read().replace("\\\"", "\"")
    for heading, page in re.findall(r"\"([^\"\n]+)\" in (the README|docs/[\w-]+\.md)", text):
        named += 1
        target = "README.md" if page == "the README" else page
        slug = re.sub(r"[^\w\- ]", "", heading.lower()).replace(" ", "-")
        if target not in files or slug not in headings(target):
            bad.append(f"{f}: {page} has no heading {heading}")
if named < 3:
    bad.append(f"only {named} named headings found")
length = open("README.md").read().count("\n")
if length > 125:
    bad.append(f"README.md has {length} lines, more than 125")
for f in files:
    if f.endswith(".png") and re.search(rb"tEXt|zTXt|iTXt|eXIf", open(f, "rb").read()):
        bad.append(f"{f}: a picture with hidden text")
if count < 10:
    bad.append(f"only {count} links found")
for line in bad:
    print("FAIL ", line)
if not bad:
    print(f"ok    {count} links, nothing private, nothing left to decide")
sys.exit(bool(bad))
'
