// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Shows the Pens group of Settings and uses it like a person. Run by test.py,
// with a stand-in for the inkdock command. Argument: what to do.

import Adw from "gi://Adw?version=1";
import GLib from "gi://GLib";
import Gtk from "gi://Gtk?version=4.0";
import System from "system";
import { makePens } from "../../extension/inkdock@inkdock.org/pens.js";

const [what] = System.programArgs;
const DONE = "Each pen is set to its own screen";
const UNKNOWN =
  "InkDock does not recognize the pens or screens of this computer.";
let failures = 0;

function check(name, wanted, got) {
  if (wanted !== got) failures += 1;
  console.log(
    wanted === got
      ? `ok    ${name}`
      : `FAIL  ${name}: wanted ${wanted}, got ${got}`,
  );
}

function find(widget, type) {
  if (widget instanceof type) return widget;
  for (let c = widget.get_first_child(); c; c = c.get_next_sibling()) {
    const found = find(c, type);
    if (found) return found;
  }
  return null;
}

const wait = (ms) =>
  new Promise((resolve) => {
    GLib.timeout_add(GLib.PRIORITY_DEFAULT, ms, () => {
      resolve();
      return GLib.SOURCE_REMOVE;
    });
  });

async function until(condition) {
  for (let i = 0; i < 100 && !condition(); i += 1) await wait(30);
}

async function use(window, group) {
  const button = find(group, Gtk.Button);
  const row = find(group, Adw.ActionRow);
  check("grey until the pens are known", false, button.sensitive);
  if (what === "unknown") {
    await until(() => row.subtitle === UNKNOWN);
    check("says why it is grey", UNKNOWN, row.subtitle);
    check("and stays grey", false, button.sensitive);
    return;
  }
  await until(() => button.sensitive);
  check("can be used", true, button.sensitive);
  check("the button", "Reset pen settings", button.label);
  check("the row", "Set each pen to its own screen", row.subtitle);
  if (what === "known") return;
  button.emit("clicked");
  await until(() => window.visible_dialog);
  const question = window.visible_dialog;
  check("asks first", "Reset pen settings?", question?.heading);
  check("Enter means no", "cancel", question.default_response);
  question.emit("response", what);
  question.force_close();
  await wait(300);
  await until(() => what === "cancel" || row.subtitle === DONE);
  check(
    "the row afterwards",
    what === "reset" ? DONE : "Set each pen to its own screen",
    row.subtitle,
  );
}

Adw.init();
const window = new Adw.Window({ default_width: 600, default_height: 300 });
const page = new Adw.PreferencesPage();
const group = makePens();
page.add(group);
window.content = page;
window.present();
const loop = new GLib.MainLoop(null, false);
use(window, group)
  .catch((e) => check(`no error: ${e}`, true, false))
  .finally(() => loop.quit());
loop.run();
System.exit(failures ? 1 : 0);
