// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Puts InkDock's own windows where the app asks, because Wayland apps cannot
// do this themselves, and keeps them clear of the toolbar.

import Gio from "gi://Gio";
import GLib from "gi://GLib";
import * as Main from "resource:///org/gnome/shell/ui/main.js";
import { leftOver, overlap } from "./geometry.js";

const NAME = "org.inkdock.Windows";
const PATH = "/org/inkdock/Windows";
// Positions count from the top left corner of the screen with that connector.
// Both answer with the place they chose, which is never under the toolbar or a
// dock. Place also keeps the window on top. Room is the part of a screen without
// the top bar and a dock.
const INTERFACE = `
<node>
  <interface name="${NAME}">
    <method name="Place">
      <arg type="s" direction="in" name="title"/>
      <arg type="s" direction="in" name="connector"/>
      <arg type="(iiii)" direction="in" name="rect"/>
      <arg type="b" direction="out" name="done"/>
      <arg type="(iiii)" direction="out" name="chosen"/>
    </method>
    <method name="PlaceNormal">
      <arg type="s" direction="in" name="title"/>
      <arg type="s" direction="in" name="connector"/>
      <arg type="(iiii)" direction="in" name="rect"/>
      <arg type="b" direction="out" name="done"/>
      <arg type="(iiii)" direction="out" name="chosen"/>
    </method>
    <method name="Room">
      <arg type="s" direction="in" name="connector"/>
      <arg type="(iiii)" direction="out" name="rect"/>
    </method>
    <method name="Writing"/>
    <method name="Where">
      <arg type="s" direction="in" name="title"/>
      <arg type="s" direction="out" name="connector"/>
      <arg type="(iiii)" direction="out" name="rect"/>
    </method>
  </interface>
</node>`;

const monitors = () => global.backend.get_monitor_manager();

// Dash to Dock and its copies cover windows without reserving space.
const DOCKS = ["dashtodockContainer"];
const SETTLED = 100; // Milliseconds. A dock slides in many small steps.

export const dockActors = () =>
  Main.uiGroup.get_children().filter((actor) => DOCKS.includes(actor.name));

const docks = () =>
  dockActors()
    .map((actor) => {
      const [x, y] = actor.get_transformed_position();
      const [width, height] = actor.get_transformed_size();
      return { x, y, width, height };
    })
    .filter((d) => d.width > 0 && d.height > 0);

// Runs `sync` when a dock or a panel has appeared, gone or changed its size. If it
// gives false it is run again a moment later. Gives back what stops that.
export function watchRoom(sync) {
  const owner = {};
  let timer = 0;
  const later = () => {
    if (timer) GLib.source_remove(timer);
    timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, SETTLED, () => {
      if (sync() === false) return GLib.SOURCE_CONTINUE;
      timer = 0;
      return GLib.SOURCE_REMOVE;
    });
  };
  const follow = () => {
    for (const dock of dockActors()) {
      dock.disconnectObject(owner);
      dock.connectObject("notify::allocation", later, owner);
    }
    later();
  };
  Main.uiGroup.connectObject(
    "child-added",
    follow,
    "child-removed",
    later,
    owner,
  );
  global.display.connectObject("workareas-changed", later, owner);
  follow();
  return () => {
    for (const dock of dockActors()) dock.disconnectObject(owner);
    Main.uiGroup.disconnectObject(owner);
    global.display.disconnectObject(owner);
    if (timer) GLib.source_remove(timer);
    timer = 0;
  };
}

// What everybody but `own` leaves free. GNOME only says it for all together.
function freeWithout(own, screen) {
  const parts = Main.layoutManager._trackedActors
    .filter(({ actor, affectsStruts }) => affectsStruts && actor !== own)
    .map(({ actor }) => {
      const [x, y] = actor.get_transformed_position();
      const [width, height] = actor.get_transformed_size();
      return { x, y, width, height };
    });
  return leftOver(screen, parts);
}

// How far docks reach into a screen from each edge.
function underDocks(screen) {
  const at = { left: 0, top: 0, right: 0, bottom: 0 };
  const [endX, endY] = [screen.x + screen.width, screen.y + screen.height];
  for (const dock of docks().filter((d) => overlap(d, screen))) {
    if (dock.width >= dock.height) {
      if (dock.y > screen.y + screen.height / 2)
        at.bottom = Math.max(at.bottom, endY - Math.floor(dock.y));
      else
        at.top = Math.max(at.top, Math.ceil(dock.y + dock.height) - screen.y);
    } else if (dock.x > screen.x + screen.width / 2)
      at.right = Math.max(at.right, endX - Math.floor(dock.x));
    else at.left = Math.max(at.left, Math.ceil(dock.x + dock.width) - screen.x);
  }
  return at;
}

function without(free, screen, docked) {
  const left = Math.max(free.x, screen.x + docked.left);
  const top = Math.max(free.y, screen.y + docked.top);
  const right = Math.min(
    free.x + free.width,
    screen.x + screen.width - docked.right,
  );
  const bottom = Math.min(
    free.y + free.height,
    screen.y + screen.height - docked.bottom,
  );
  return { x: left, y: top, width: right - left, height: bottom - top };
}

// The part of a screen without the top bar and docks.
export function roomOn(index) {
  const screen = global.display.get_monitor_geometry(index);
  // Named one by one: GNOME's rectangles can't be copied with three dots.
  const { x, width } = screen;
  const { y, height } = Main.layoutManager.getWorkAreaForMonitor(index);
  return without({ x, y, width, height }, screen, underDocks(screen));
}

// The same for the toolbar. Its own space, that of `own`, does not count, or it
// would push itself away. `most` is an object that remembers the largest docks, for
// a toolbar that is always there: it must not move, and windows with it, each time
// a dock hides or comes back.
export function roomFor(own, index, most = {}) {
  const screen = global.display.get_monitor_geometry(index);
  const now = underDocks(screen);
  const isAnyThere = dockActors().length > 0;
  for (const edge of Object.keys(now))
    most[edge] = Math.max(now[edge], isAnyThere ? (most[edge] ?? 0) : 0);
  return without(freeWithout(own, screen), screen, most);
}

// Moved up or down until it is clear of a dock, and smaller only if it has to be.
function aboveDock(rect, index) {
  if (!docks().some((d) => overlap(rect, d))) return rect;
  const room = roomOn(index);
  const width = Math.min(rect.width, room.width);
  const height = Math.min(rect.height, room.height);
  return {
    x: Math.min(Math.max(rect.x, room.x), room.x + room.width - width),
    y: Math.min(Math.max(rect.y, room.y), room.y + room.height - height),
    width,
    height,
  };
}

// Without the parts under the toolbar or a dock. The rest stays where it is.
function cut(rect, place, index) {
  let [left, right] = [rect.x, rect.x + rect.width];
  let [top, bottom] = [rect.y, rect.y + rect.height];
  if (docks().some((d) => overlap(rect, d))) {
    const room = roomOn(index);
    left = Math.max(left, room.x);
    right = Math.min(right, room.x + room.width);
    top = Math.max(top, room.y);
    bottom = Math.min(bottom, room.y + room.height);
  }
  if (place && overlap(rect, place.bar)) {
    const { bar, isRight } = place;
    if (isRight) right = Math.min(right, bar.x);
    else left = Math.max(left, bar.x + bar.width);
  }
  return { x: left, y: top, width: right - left, height: bottom - top };
}

// The nearest place beside the bar, on the bar's own screen.
function beside(rect, { bar, screen, isRight }) {
  if (!overlap(rect, bar)) return rect;
  const left = isRight ? screen.x : bar.x + bar.width;
  const right = isRight ? bar.x : screen.x + screen.width;
  const width = Math.min(rect.width, right - left);
  const x = Math.min(Math.max(rect.x, left), right - width);
  return { x, y: rect.y, width, height: rect.height };
}

export class Windows {
  // `getBar(isOpening)` gives the toolbar's place and its screen, or null. While
  // it hides by itself it is on top of the windows, so there is none, and only a
  // window that opens keeps clear of its tab.
  // `onCovered` is told whether one of our windows is over the toolbar.
  constructor(getBar, onCovered, onMoved, onWriting) {
    this._onWriting = onWriting;
    this._getBar = getBar;
    this._onCovered = onCovered;
    this._onMoved = onMoved;
    this._boxes = new Set();
    this._ours = new Set();
    this._object = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
    this._object.export(Gio.DBus.session, PATH);
    this._name = Gio.bus_own_name_on_connection(
      Gio.DBus.session,
      NAME,
      Gio.BusNameOwnerFlags.NONE,
      null,
      null,
    );
    global.display.connectObject(
      "grab-op-begin",
      (_, window) => {
        this._held = window;
        this._grabbed = window;
        this._before = window?.get_frame_rect();
      },
      "grab-op-end",
      () => {
        this._held = null;
        this._letGo = GLib.get_monotonic_time();
        this.check();
      },
      this,
    );
  }

  destroy() {
    global.display.disconnectObject(this);
    for (const window of this._ours) window.disconnectObject(this);
    this._ours.clear();
    this._boxes.clear();
    if (this._idle) GLib.source_remove(this._idle);
    this._idle = 0;
    Gio.bus_unown_name(this._name);
    this._object.unexport();
  }

  // Where the signing boxes are.
  boxes() {
    return [...this._boxes].map((w) => w.get_frame_rect());
  }

  // Looks whether the toolbar is in the way. A window that the user holds is
  // left alone until it is let go; the toolbar steps aside meanwhile.
  check() {
    const isOver = (place) => (w) =>
      place !== null && overlap(w.get_frame_rect(), place.bar);
    this._onCovered([...this._ours].some(isOver(this._getBar(true))));
    const covering = [...this._ours].filter(isOver(this._getBar()));
    if (!this._held) this._onMoved();
    const under = docks();
    const wrong = [...this._ours].some(
      (w) =>
        w !== this._held &&
        (covering.includes(w) ||
          under.some((d) => overlap(w.get_frame_rect(), d))),
    );
    if (wrong && !this._idle) {
      this._idle = GLib.idle_add(GLib.PRIORITY_DEFAULT, () => {
        this._idle = 0;
        this._moveAway();
        return GLib.SOURCE_REMOVE;
      });
    }
  }

  _moveAway() {
    for (const window of this._ours) {
      if (window === this._held) continue;
      const now = window.get_frame_rect();
      const free =
        this._cutResized(window, now) ?? this._free(now, window.get_monitor());
      if (["x", "y", "width", "height"].some((k) => free[k] !== now[k]))
        this._move(window, free);
    }
  }

  // Just resized under the toolbar or a dock: only that part goes, so that the
  // drawing in it stays where it is. The program needs a moment for its last
  // size, so this looks after the drag and not only at its end.
  _cutResized(window, now) {
    const isRecent =
      window === this._grabbed &&
      GLib.get_monotonic_time() - this._letGo < 1000000;
    if (!isRecent) return null;
    const { width, height } = this._before;
    if (now.width === width && now.height === height) return null;
    const rest = cut(now, this._getBar(), window.get_monitor());
    return rest.width > 0 && rest.height > 0 ? rest : null;
  }

  // Clear of the toolbar and docks.
  _free(rect, index, isOpening = false) {
    const place = this._getBar(isOpening);
    const above = aboveDock(rect, index);
    return place ? beside(above, place) : above;
  }

  _move(window, { x, y, width, height }) {
    window.move_resize_frame(false, x, y, width, height);
  }

  _follow(window) {
    if (this._ours.has(window)) return;
    this._ours.add(window);
    window.connectObject(
      "position-changed",
      () => this.check(),
      "size-changed",
      () => this.check(),
      "unmanaging",
      () => {
        window.disconnectObject(this);
        this._ours.delete(window);
        this._boxes.delete(window);
        if (this._held === window) this._held = null;
        if (this._grabbed === window) this._grabbed = null;
        this.check();
      },
      this,
    );
  }

  PlaceAsync(where, invocation) {
    return this._place(where, invocation, true);
  }

  PlaceNormalAsync(where, invocation) {
    return this._place(where, invocation, false);
  }

  async _place([title, connector, [x, y, width, height]], invocation, onTop) {
    const window = await this._find(title, invocation);
    const index = monitors().get_monitor_for_connector(connector);
    const ok = window !== undefined && index >= 0 && width > 0 && height > 0;
    let chosen = [0, 0, 0, 0];
    if (ok) {
      const screen = global.display.get_monitor_geometry(index);
      const wanted = { x: screen.x + x, y: screen.y + y, width, height };
      const rect = this._free(wanted, index, true);
      this._grabbed = null;
      window.move_to_monitor(index);
      this._move(window, rect);
      if (onTop) {
        window.make_above();
        this._boxes.add(window);
      } else this._boxes.delete(window);
      this._follow(window);
      this.check();
      chosen = [rect.x - screen.x, rect.y - screen.y, rect.width, rect.height];
    }
    invocation.return_value(new GLib.Variant("(b(iiii))", [ok, chosen]));
  }

  // Something is being drawn in one of our windows.
  Writing() {
    this._onWriting();
  }

  Room(connector) {
    const index = monitors().get_monitor_for_connector(connector);
    if (index < 0) return [0, 0, 0, 0];
    const screen = global.display.get_monitor_geometry(index);
    const room = roomOn(index);
    return [room.x - screen.x, room.y - screen.y, room.width, room.height];
  }

  async WhereAsync([title], invocation) {
    const window = await this._find(title, invocation);
    let connector = "";
    let rect = [0, 0, 0, 0];
    if (window) {
      const index = window.get_monitor();
      const screen = global.display.get_monitor_geometry(index);
      const frame = window.get_frame_rect();
      connector =
        monitors()
          .get_monitors()
          .map((m) => m.get_connector())
          .find((c) => monitors().get_monitor_for_connector(c) === index) ?? "";
      rect = [
        frame.x - screen.x,
        frame.y - screen.y,
        frame.width,
        frame.height,
      ];
    }
    invocation.return_value(new GLib.Variant("(s(iiii))", [connector, rect]));
  }

  // Only finds windows of the program that is asking, so no program can use
  // this to move the windows of another.
  async _find(title, invocation) {
    let pid;
    try {
      const reply = await Gio.DBus.session.call(
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "GetConnectionUnixProcessID",
        new GLib.Variant("(s)", [invocation.get_sender()]),
        null,
        Gio.DBusCallFlags.NONE,
        1000,
        null,
      );
      [pid] = reply.deepUnpack();
    } catch {
      return undefined; // The program has already gone.
    }
    return global
      .get_window_actors()
      .map((actor) => actor.meta_window)
      .find((w) => w.get_pid() === pid && w.get_title() === title);
  }
}
