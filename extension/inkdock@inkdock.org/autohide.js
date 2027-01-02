// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Lets the toolbar slide away while it is not used, and brings it back: with the
// tab, a swipe from the edge of the screen, or the mouse at that edge.
// It lies on top of the windows, so they never move.

import Clutter from "gi://Clutter";
import GLib from "gi://GLib";
import Shell from "gi://Shell";
import St from "gi://St";
import * as Main from "resource:///org/gnome/shell/ui/main.js";
import { PenWatch, isTap } from "./pen.js";

const STAY = 4000; // Milliseconds without use.
const SLIDE = 200;
// The mouse has to stop at the edge, not only pass it to the next monitor.
const DWELL = 250;
const EDGE = 20; // Pixels, as GNOME's own swipes.
const SWIPE = 40;
// GNOME's swipes with three fingers look at every touch, and end all others
// when it has moved 16 pixels.
const CLAIM = 10;

export const isPen = (device) => {
  const { TABLET_DEVICE, PEN_DEVICE, ERASER_DEVICE } = Clutter.InputDeviceType;
  return [TABLET_DEVICE, PEN_DEVICE, ERASER_DEVICE].includes(
    device?.get_device_type(),
  );
};
const isMouse = (device) => {
  const { POINTER_DEVICE, TOUCHPAD_DEVICE } = Clutter.InputDeviceType;
  return [POINTER_DEVICE, TOUCHPAD_DEVICE].includes(device?.get_device_type());
};

const milliseconds = () => GLib.get_monotonic_time() / 1000;

export class AutoHide {
  // `outer` holds `content`, the toolbar itself. `isUsed` says whether it is in
  // use apart from being touched, for example because a request is not finished.
  // `isCovered` says whether something lies over it, so that nobody would see it
  // come.
  constructor(outer, content, isRight, isUsed, isCovered) {
    this._content = content;
    this._isRight = isRight;
    this._isUsed = isUsed;
    this._isCovered = isCovered;
    this._outer = outer;
    this._timer = 0;
    this._dwell = 0;
    this._isShown = true;
    this._pen = new PenWatch(milliseconds);
    this._pen.changed(isPen(global.backend.get_last_input_device()));
    global.backend.connectObject(
      "last-device-changed",
      (_, device) => this._pen.changed(isPen(device)),
      this,
    );
    outer.clip_to_allocation = true;
    this._makeTab();
    this._makeSwipe();
    content.connectObject(
      "captured-event",
      (_, event) => {
        this._note(event);
        return Clutter.EVENT_PROPAGATE;
      },
      "notify::hover",
      () => this.wait(),
      this,
    );
    this.wait();
  }

  destroy() {
    global.backend.disconnectObject(this);
    global.stage.remove_action(this._swipe);
    this._watchMouse(false);
    this._stop("_timer");
    this._stop("_dwell");
  }

  _stop(timer) {
    if (this[timer]) GLib.source_remove(this[timer]);
    this[timer] = 0;
  }

  _note(event) {
    const T = Clutter.EventType;
    const type = event.type();
    if (type === T.TOUCH_BEGIN || type === T.BUTTON_PRESS) this._isHeld = true;
    if ([T.TOUCH_END, T.TOUCH_CANCEL, T.BUTTON_RELEASE].includes(type))
      this._isHeld = false;
    this.wait();
  }

  // The slider takes its events for itself.
  letGo() {
    this._isHeld = false;
    this.wait();
  }

  wrote() {
    this._pen.wrote();
  }

  // Counts from now again.
  wait() {
    if (!this._isShown) return;
    this._stop("_timer");
    this._timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, STAY, () => {
      const focus = global.stage.key_focus;
      const isInUse =
        this._isHeld ||
        this._content.hover ||
        this._isUsed() ||
        (focus && this._content.contains(focus));
      if (isInUse) return GLib.SOURCE_CONTINUE;
      this._timer = 0;
      this._slide(false);
      return GLib.SOURCE_REMOVE;
    });
  }

  show() {
    if (this._isShown) return;
    this._slide(true);
    this.wait();
  }

  _slide(isShown) {
    this._isShown = isShown;
    this._isHeld = false;
    const content = this._content;
    const away = (this._isRight ? 1 : -1) * this._outer.width;
    content.remove_all_transitions();
    if (isShown) {
      content.translation_x = away;
      content.show();
    }
    this._sync();
    this._watchMouse(!isShown);
    content.ease({
      translation_x: isShown ? 0 : away,
      duration: SLIDE,
      mode: Clutter.AnimationMode.EASE_OUT_QUAD,
      onComplete: () => {
        if (!isShown) content.hide();
      },
    });
  }

  // Large enough for a finger, whatever the screen.
  setTab(size) {
    this._tab.set_size(size, size);
  }

  // One of our windows is over the tab, and it may have its buttons there.
  stepAside(isAside) {
    this._isAside = isAside;
    this._sync();
  }

  _sync() {
    this._tab.visible = !this._isShown && !this._isAside;
  }

  _makeTab() {
    this._tab = new St.Bin({
      name: "inkdock-tab",
      style_class: `inkdock-tab ${this._isRight ? "at-right" : "at-left"}`,
      reactive: true,
      visible: false,
      x_expand: true,
      y_expand: true,
      x_align: this._isRight
        ? Clutter.ActorAlign.END
        : Clutter.ActorAlign.START,
      y_align: Clutter.ActorAlign.CENTER,
      accessible_name: "Show the toolbar",
      child: new St.Icon({
        icon_name: this._isRight ? "pan-start-symbolic" : "pan-end-symbolic",
      }),
    });
    const touch = new Clutter.PanGesture({ max_n_points: 1 });
    touch.set_begin_threshold(0);
    let began = 0;
    let withPen = false;
    let far = 0;
    touch.connect("recognize", () => {
      began = milliseconds();
      far = 0;
      const [point] = touch.get_points();
      withPen = isPen(touch.get_point_event(point)?.get_source_device());
    });
    touch.connect("pan-update", () => {
      const delta = touch.get_accumulated_delta_abs();
      far = Math.max(far, Math.hypot(delta.get_x(), delta.get_y()));
    });
    touch.connect("end", () => {
      const tap = { isPen: withPen, ms: milliseconds() - began, moved: far };
      const delta = touch.get_accumulated_delta_abs();
      const across = delta.get_x() * (this._isRight ? -1 : 1);
      const isSwipe =
        !withPen &&
        across > SWIPE &&
        across > Math.abs(delta.get_y()) &&
        !this._pen.isAtWork();
      if (isSwipe || isTap(tap, this._pen.isAtWork())) this.show();
    });
    this._tab.add_action(touch);
    this._outer.add_child(this._tab);
    this._onHover(this._tab);
  }

  // Looks where the mouse is instead of waiting for it with a strip along the
  // edge: a finger that starts on such a strip and leaves it loses its swipe.
  _watchMouse(isOn) {
    const tracker = global.backend.get_cursor_tracker();
    if (isOn === Boolean(this._isWatching)) return;
    this._isWatching = isOn;
    if (!isOn) {
      tracker.disconnectObject(this);
      return;
    }
    tracker.connectObject(
      "position-invalidated",
      () => {
        const [atX, atY] = global.get_pointer();
        const { x, y, width, height } = this._outer;
        const inside = this._isRight ? x + width - 1 - atX : atX - x;
        const isAtEdge =
          inside >= 0 && inside < 2 && atY >= y && atY < y + height;
        if (isAtEdge === this._isMouseAtEdge) return;
        this._isMouseAtEdge = isAtEdge;
        if (isAtEdge) this._dwellThenShow();
        else this._stop("_dwell");
      },
      this,
    );
  }

  _dwellThenShow() {
    this._stop("_dwell");
    this._dwell = GLib.timeout_add(GLib.PRIORITY_DEFAULT, DWELL, () => {
      this._dwell = 0;
      if (this._outer.mapped && !this._isCovered() && !this._pen.isAtWork())
        this.show();
      return GLib.SOURCE_REMOVE;
    });
  }

  _onHover(actor) {
    actor.connect("enter-event", (_, event) => {
      if (isMouse(event.get_source_device())) this._dwellThenShow();
      return Clutter.EVENT_PROPAGATE;
    });
    actor.connect("leave-event", () => {
      this._stop("_dwell");
      return Clutter.EVENT_PROPAGATE;
    });
  }

  // Works over windows too. Only a finger that comes down at our edge is looked
  // at, so all others go to the windows as before. GNOME's EdgeDragGesture does
  // not fit: it gives up after 200 ms, too soon for a calm swipe.
  _makeSwipe() {
    this._swipe = new Clutter.PanGesture({ max_n_points: 1 });
    let from = null;
    this._swipe.connect("should-handle-sequence", (_, event) => {
      if (event.type() !== Clutter.EventType.TOUCH_BEGIN) return false;
      if (this._isShown || !this._outer.mapped || this._isCovered())
        return false;
      if (Main.actionMode !== Shell.ActionMode.NORMAL) return false;
      if (this._pen.isAtWork()) return false;
      from = event.get_coords();
      const [atX, atY] = from;
      const { x, y, width, height } = this._outer;
      const inside = this._isRight ? x + width - atX : atX - x;
      if (inside < 0 || inside > EDGE || atY < y || atY > y + height)
        return false;
      // On the outermost pixel, where most fingers from outside the screen
      // begin, GNOME 51 ends the gesture at the first movement. Claimed at once
      // it works. So a tap on that one pixel does not reach a window.
      this._swipe.set_begin_threshold(inside <= 1 ? 0 : CLAIM);
      return true;
    });
    const look = () => {
      const at = this._swipe.get_centroid_abs();
      const across = (at.x - from[0]) * (this._isRight ? -1 : 1);
      const isSwipe = across > SWIPE && across > Math.abs(at.y - from[1]);
      if (isSwipe && !this._pen.isAtWork()) this.show();
    };
    this._swipe.connect("recognize", look);
    this._swipe.connect("pan-update", look);
    global.stage.add_action(this._swipe);
  }
}
