// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Gives the toolbar and the number pad the chosen theme, both at once. The themes
// are in the stylesheet. Custom and a larger number pad get their style part by
// part, so the rest of the desktop is not touched.

import GLib from "gi://GLib";
import St from "gi://St";
import { paint } from "./paint.js";
import { NAMES } from "./rules.js";
import { asText, styleOf } from "./style.js";
import { CUSTOM_KEYS, LOOKS, inSheet, lookOf, repaired } from "./themes.js";

// Milliseconds. Settings can send many changes, so a new look comes no more often
// than this.
const PAUSE = 60;

const kinds = [
  [St.Icon, "StIcon"],
  [St.Label, "StLabel"],
];

// What is inside an icon or a label belongs to GNOME, which replaces it at any
// time. Holding on to that from here has crashed the whole shell.
const isWhole = (actor) => kinds.some(([kind]) => actor instanceof kind);
const partsOf = (actor) => (isWhole(actor) ? [] : actor.get_children());

function namesOf(actor) {
  const split = (text, sign) =>
    (text ?? "")
      .split(" ")
      .filter((n) => n)
      .map((n) => sign + n);
  return new Set([
    ...split(actor.style_class, "."),
    ...split(actor.pseudo_class, ":"),
    ...kinds.filter(([kind]) => actor instanceof kind).map(([, name]) => name),
  ]);
}

export class Wardrobe {
  constructor(settings) {
    this._settings = settings;
    // By what is dressed: what it needs to know, and its names while its style
    // is not from the stylesheet.
    this._dressed = new Map();
    this._timer = 0;
    settings.connectObject(
      ...["theme", ...CUSTOM_KEYS].flatMap((key) => [
        `changed::${key}`,
        () => this._change(),
      ]),
      this,
    );
    St.Settings.get().connectObject(
      "notify::high-contrast",
      () => this._change(),
      this,
    );
  }

  destroy() {
    if (this._timer) GLib.source_remove(this._timer);
    this._timer = 0;
    this._settings.disconnectObject(this);
    St.Settings.get().disconnectObject(this);
    this._dressed.clear();
  }

  // From now on until it is destroyed. `isOver` if it can lie over windows.
  dress(actor, isOver) {
    this._dressed.set(actor, { isOver, scale: 1, names: null });
    actor.connect("destroy", () => this._dressed.delete(actor));
    this._watch(actor, actor);
    this._put(actor);
  }

  // Everything in `actor` this much larger.
  resize(actor, scale) {
    const about = this._dressed.get(actor);
    if (about.scale === scale) return;
    about.scale = scale;
    this._put(actor);
  }

  // All changes of a moment together.
  _change() {
    this._timer ||= GLib.timeout_add(GLib.PRIORITY_DEFAULT, PAUSE, () => {
      this._timer = 0;
      for (const actor of this._dressed.keys()) this._put(actor);
      return GLib.SOURCE_REMOVE;
    });
  }

  _put(root) {
    const about = this._dressed.get(root);
    const theme = this._settings.get_string("theme");
    const sheet = inSheet(theme, St.Settings.get().high_contrast, about.isOver);
    for (const name of LOOKS)
      if (!sheet || name !== lookOf(sheet)) root.remove_style_class_name(name);
    if (sheet) root.add_style_class_name(lookOf(sheet));
    const hadNames = about.names !== null;
    if (!sheet) about.names = paint(this._values(), about.isOver);
    else about.names = about.scale === 1 ? null : NAMES[sheet];
    if (about.names || hadNames) this._style(root, root);
  }

  _values() {
    return repaired(CUSTOM_KEYS.map((key) => this._settings.get_string(key)));
  }

  // Parts can come and go, and change their classes at any time.
  _watch(root, actor) {
    if (actor instanceof St.Widget && !actor._isInWardrobe) {
      actor._isInWardrobe = true;
      const change = () => {
        if (this._dressed.get(root)?.names) this._style(root, actor);
      };
      actor.connect("notify::style-class", change);
      actor.connect("notify::pseudo-class", change);
      if (!isWhole(actor))
        actor.connect("child-added", (_, child) => {
          if (!this._dressed.has(root)) return;
          this._watch(root, child);
          // Also without names: it may still have the look it had when it left.
          this._style(root, child);
        });
    }
    for (const child of partsOf(actor)) this._watch(root, child);
  }

  // The style of `actor` and of everything in it.
  _style(root, actor) {
    const { names, scale } = this._dressed.get(root);
    const path = [];
    for (let a = actor.get_parent(); a && actor !== root; a = a.get_parent()) {
      path.unshift(namesOf(a));
      if (a === root) break;
    }
    const go = (part, above) => {
      const here = [...above, namesOf(part)];
      if (part instanceof St.Widget) {
        let style = names ? asText(styleOf(here, names, scale)) : "";
        // For the words that have no size of their own.
        if (part === root && scale !== 1) style += ` font-size: ${scale}em;`;
        if (style || part._isStyled) part.set_style(style || null);
        part._isStyled = style !== "";
      }
      for (const child of partsOf(part)) go(child, here);
    };
    go(actor, path);
  }
}
