// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Shows the ink of Markup over everything on one screen, and a second time in a
// copy of that screen if there is one. Lets everything through: taking the pen is
// the work of penlayer.js.

import Clutter from "gi://Clutter";
import Mtk from "gi://Mtk";
import * as Main from "resource:///org/gnome/shell/ui/main.js";
import { HIGHLIGHTER } from "./inks.js";
import { Paper } from "./paper.js";

export class Sheet {
  // `index` is the screen that shows the ink, `drawing` what is on it.
  constructor(index, drawing) {
    const { x, y, width, height } = Main.layoutManager.monitors[index];
    this.place = { x, y, width, height };
    this._scale = global.display.get_monitor_scale(index);
    this.size = {
      width: Math.round(width * this._scale),
      height: Math.round(height * this._scale),
    };
    this.drawing = drawing;
    this._paper = new Paper(this.size.width, this.size.height);
    this._hasWet = false;
    this._faces = [];
    this.actor = this._makeFace("inkdock-markup-ink");
    this.actor.set_position(x, y);
    if (!drawing.isEmpty) this._redraw({ x: 0, y: 0, ...this.size });
  }

  // The highlighter needs a second picture. Early, so that the first line does
  // not have to wait for it.
  prepareHighlighter() {
    if (this._hasWet) return;
    this._hasWet = true;
    for (const face of this._faces) this._addWet(face);
  }

  // The same ink once more, for the copy. Both are pictures of one memory, so it
  // is drawn once. As large as on its screen: the copy makes it smaller.
  mirror() {
    return this._makeFace("inkdock-markup-copy-ink");
  }

  _makeFace(name) {
    const face = this._show(this._paper.texture);
    face.name = name;
    this._faces.push(face);
    face.connect("destroy", () => {
      this._faces = this._faces.filter((f) => f !== face);
    });
    if (this._hasWet) this._addWet(face);
    return face;
  }

  _addWet(face) {
    const wet = this._show(this._paper.wetTexture);
    wet.opacity = Math.round(HIGHLIGHTER.opacity * 255);
    face.add_child(wet);
  }

  _show(texture) {
    const { width, height } = this.place;
    const content = Clutter.TextureContent.new_from_texture(texture, null);
    return new Clutter.Actor({ width, height, content });
  }

  start(color, isSeeThrough) {
    this.finish();
    if (isSeeThrough) this.prepareHighlighter();
    this.drawing.start(color, isSeeThrough);
  }

  // `point` is { x, y, radius } in real pixels of this screen.
  add(point) {
    const piece = this.drawing.add(point);
    this._paper.add(this.drawing.live, piece);
    this._refresh(piece.box);
  }

  finish() {
    const line = this.drawing.finish();
    if (!line) return;
    this._paper.finish(line);
    if (line.isSeeThrough) this._refresh(line.box);
  }

  erase(at, radius) {
    this._redraw(this.drawing.erase(at, radius));
  }

  clear() {
    this.finish();
    this._redraw(this.drawing.clear());
  }

  undo() {
    this.finish();
    this._redraw(this.drawing.undo());
  }

  redo() {
    this.finish();
    this._redraw(this.drawing.redo());
  }

  _redraw(box) {
    if (!box) return;
    this._paper.redraw(box, this.drawing.lines);
    this._refresh(box);
  }

  // GNOME draws again only what has changed.
  _refresh(box) {
    const left = Math.floor(box.x / this._scale) - 1;
    const top = Math.floor(box.y / this._scale) - 1;
    const right = Math.ceil((box.x + box.width) / this._scale) + 1;
    const bottom = Math.ceil((box.y + box.height) / this._scale) + 1;
    const part = new Mtk.Rectangle({
      x: left,
      y: top,
      width: right - left,
      height: bottom - top,
    });
    for (const face of this._faces) face.queue_redraw_with_clip(part);
  }
}
