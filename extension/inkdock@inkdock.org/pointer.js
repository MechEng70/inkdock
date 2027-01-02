// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// The mouse in the copy of another screen. GNOME draws the mouse apart from
// everything else, so a copy does not have it.

import Clutter from "gi://Clutter";

export class Pointer {
  // Shown only while the mouse is on this part of the desktop.
  constructor(place) {
    this._place = place;
    this._tracker = global.backend.get_cursor_tracker();
    this.actor = new Clutter.Actor({ name: "inkdock-markup-copy-mouse" });
    this._tracker.connectObject(
      "cursor-changed",
      () => this._dress(),
      "position-invalidated",
      () => this._move(),
      "visibility-changed",
      () => this._move(),
      this.actor,
    );
    this._dress();
  }

  _dress() {
    const picture = this._tracker.get_sprite();
    this._hasPicture = picture !== null;
    if (picture) {
      const scale = this._tracker.get_scale();
      const [x, y] = this._tracker.get_hot();
      this._hot = { x: x * scale, y: y * scale };
      this.actor.set_size(
        picture.get_width() * scale,
        picture.get_height() * scale,
      );
      this.actor.content = Clutter.TextureContent.new_from_texture(
        picture,
        null,
      );
    }
    this._move();
  }

  _move() {
    const [at] = this._tracker.get_pointer();
    const { x, y, width, height } = this._place;
    this.actor.visible =
      this._hasPicture &&
      this._tracker.get_pointer_visible() &&
      at.x >= x &&
      at.y >= y &&
      at.x < x + width &&
      at.y < y + height;
    if (this.actor.visible)
      this.actor.set_position(at.x - x - this._hot.x, at.y - y - this._hot.y);
  }
}
