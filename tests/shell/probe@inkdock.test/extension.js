// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Only for the private test sessions made by tests/ui.sh and tests/toolbar.sh.

import Clutter from "gi://Clutter";
import Gio from "gi://Gio";
import GLib from "gi://GLib";
import Meta from "gi://Meta";
import Shell from "gi://Shell";
import St from "gi://St";
import * as Main from "resource:///org/gnome/shell/ui/main.js";
import { Extension } from "resource:///org/gnome/shell/extensions/extension.js";

const INTERFACE = `
<node>
  <interface name="org.inkdock.Probe">
    <method name="Fingers">
      <arg type="s" direction="in"/>
      <arg type="d" direction="in"/>
      <arg type="d" direction="in"/>
    </method>
    <method name="Touch">
      <arg type="s" direction="in"/>
      <arg type="d" direction="in"/>
      <arg type="d" direction="in"/>
    </method>
    <method name="Mouse">
      <arg type="s" direction="in"/>
      <arg type="d" direction="in"/>
      <arg type="d" direction="in"/>
    </method>
    <method name="Environment"><arg type="a{ss}" direction="out"/></method>
    <method name="Focus"/>
    <method name="Paste"/>
    <method name="Key"><arg type="s" direction="in"/></method>
    <method name="NumLock"><arg type="b" direction="out"/></method>
    <method name="Copy"><arg type="s" direction="in"/></method>
    <method name="Clipboard">
      <arg type="as" direction="out"/>
      <arg type="ay" direction="out"/>
    </method>
    <method name="Screenshot"><arg type="s" direction="in"/></method>
    <method name="Area">
      <arg type="s" direction="in"/>
      <arg type="(iiii)" direction="in"/>
    </method>
    <method name="Dock"><arg type="i" direction="in"/></method>
    <method name="Stack"><arg type="as" direction="out"/></method>
    <method name="Toolbar"><arg type="s" direction="out"/></method>
    <method name="Icon"><arg type="s" direction="out"/></method>
    <method name="Desk"><arg type="s" direction="out"/></method>
    <method name="Move">
      <arg type="s" direction="in"/>
      <arg type="i" direction="in"/>
      <arg type="i" direction="in"/>
    </method>
    <method name="Destroy"/>
    <method name="Enable"><arg type="b" direction="in"/></method>
  </interface>
</node>`;

export default class Probe extends Extension {
  enable() {
    Main.sessionMode.hasOverview = false;
    const seat = global.stage.context.get_backend().get_default_seat();
    this._finger = seat.create_virtual_device(
      Clutter.InputDeviceType.TOUCHSCREEN_DEVICE,
    );
    // Like a laptop. With only a touch screen GNOME acts as on a tablet, and
    // brings its on-screen keyboard.
    this._mouse = seat.create_virtual_device(
      Clutter.InputDeviceType.POINTER_DEVICE,
    );
    this._object = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
    this._object.export(Gio.DBus.session, "/probe");
    this._name = Gio.bus_own_name(
      Gio.BusType.SESSION,
      "org.inkdock.Probe",
      0,
      null,
      null,
      null,
    );
  }

  disable() {
    Gio.bus_unown_name(this._name);
    this._object.unexport();
    this._finger = null;
    this._mouse = null;
    this._keyboard = null;
  }

  Touch(what, x, y) {
    const now = GLib.get_monotonic_time();
    if (what === "down") this._finger.notify_touch_down(now, 0, x, y);
    else if (what === "move") this._finger.notify_touch_motion(now, 0, x, y);
    else this._finger.notify_touch_up(now, 0);
  }

  // Two fingers, one 90 pixels right of the other.
  Fingers(what, x, y) {
    const now = GLib.get_monotonic_time();
    for (const slot of [0, 1]) {
      const at = x + slot * 90;
      if (what === "down") this._finger.notify_touch_down(now, slot, at, y);
      else if (what === "move")
        this._finger.notify_touch_motion(now, slot, at, y);
      else this._finger.notify_touch_up(now, slot);
    }
  }

  Mouse(what, x, y) {
    const now = GLib.get_monotonic_time();
    if (what === "move") this._mouse.notify_absolute_motion(now, x, y);
    else
      this._mouse.notify_button(
        now,
        Clutter.BUTTON_PRIMARY,
        what === "down"
          ? Clutter.ButtonState.PRESSED
          : Clutter.ButtonState.RELEASED,
      );
  }

  // What a program needs to reach this session through XWayland.
  Environment() {
    return Object.fromEntries(
      ["DISPLAY", "XAUTHORITY"].map((n) => [n, GLib.getenv(n) ?? ""]),
    );
  }

  // Gives the topmost window the keyboard.
  Focus() {
    Main.overview.hide();
    global
      .get_window_actors()
      .at(-1)
      .meta_window.activate(global.get_current_time());
  }

  // Presses and lets go of a key, by its name.
  Key(name) {
    this._keyboard ??= global.stage.context
      .get_backend()
      .get_default_seat()
      .create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
    const { PRESSED, RELEASED } = Clutter.KeyState;
    for (const state of [PRESSED, RELEASED])
      this._keyboard.notify_keyval(
        GLib.get_monotonic_time(),
        Clutter[`KEY_${name}`],
        state,
      );
  }

  NumLock() {
    const seat = global.stage.context.get_backend().get_default_seat();
    return seat.get_keymap().get_num_lock_state();
  }

  // Presses Ctrl+V.
  Paste() {
    const { PRESSED, RELEASED } = Clutter.KeyState;
    for (const [key, state] of [
      [Clutter.KEY_Control_L, PRESSED],
      [Clutter.KEY_v, PRESSED],
      [Clutter.KEY_v, RELEASED],
      [Clutter.KEY_Control_L, RELEASED],
    ])
      this._keyboard.notify_keyval(GLib.get_monotonic_time(), key, state);
  }

  // Puts a PNG file on the clipboard, held by GNOME as after a program closed.
  Copy(file) {
    // Programs only listen to a keyboard that was there before the key.
    this._keyboard ??= global.stage.context
      .get_backend()
      .get_default_seat()
      .create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
    const [, bytes] = GLib.file_get_contents(file);
    global.display
      .get_selection()
      .set_owner(
        Meta.SelectionType.SELECTION_CLIPBOARD,
        Meta.SelectionSourceMemory.new("image/png", new GLib.Bytes(bytes)),
      );
  }

  // The formats on the clipboard, and the picture if there is one.
  ClipboardAsync(_, invocation) {
    const clipboard = St.Clipboard.get_default();
    const types = clipboard.get_mimetypes(St.ClipboardType.CLIPBOARD);
    clipboard.get_content(
      St.ClipboardType.CLIPBOARD,
      "image/png",
      (_clipboard, bytes) =>
        invocation.return_value(
          new GLib.Variant("(asay)", [types, bytes?.get_data() ?? []]),
        ),
    );
  }

  // Covers the bottom of every screen like Dash to Dock, without reserving space.
  Dock(height) {
    this._docks?.forEach((d) => d.destroy());
    this._docks = Main.layoutManager.monitors.map((m) => {
      const dock = new St.Widget({
        name: "dashtodockContainer",
        style: "background-color: rgba(0, 0, 0, 0.6);",
        reactive: true,
        x: m.x,
        y: m.y + m.height - height,
        width: m.width,
        height,
      });
      Main.layoutManager.addChrome(dock);
      return dock;
    });
  }

  // Window titles, lowest first.
  Stack() {
    return global.get_window_actors().map((a) => a.meta_window.get_title());
  }

  // Everything of the toolbar that a person could see, as JSON.
  Toolbar() {
    const parts = {};
    let count = 0;
    const look = (actor) => {
      if (actor.name === "inkdock-toolbar") count += 1;
      if (actor.name?.startsWith("inkdock-")) {
        const [x, y] = actor.get_transformed_position();
        const [width, height] = actor.get_transformed_size();
        parts[actor.name.slice(8)] = {
          rect: [x, y, width, height].map(Math.round),
          shown: actor.mapped,
          enabled: actor.reactive,
          text: actor.accessible_name,
          value: actor.value,
        };
      }
      actor.get_children().forEach(look);
    };
    look(Main.uiGroup);
    const content = Main.uiGroup
      .get_children()
      .find((a) => a.name === "inkdock-toolbar")
      ?.get_first_child();
    return JSON.stringify({ count, shown: content?.mapped ?? false, parts });
  }

  // The icon in the top bar, its menu, and the question of the menu.
  Icon() {
    const rect = (actor) => [
      ...actor.get_transformed_position(),
      ...actor.get_transformed_size(),
    ];
    const inside = (actor) => [
      actor,
      ...actor.get_children().flatMap((child) => inside(child)),
    ];
    const button = Main.panel.statusArea["inkdock@inkdock.org"];
    const icons = button ? inside(button).filter((a) => a.gicon) : [];
    const items = (button?.menu._getMenuItems() ?? []).filter((i) => i.visible);
    const dialog = Main.layoutManager.modalDialogGroup
      .get_children()
      .find((d) => d.state === 0);
    return JSON.stringify({
      isThere: Boolean(button),
      rect: button ? rect(button) : null,
      isOpen: button?.menu.isOpen ?? false,
      // Open, at full size, and with all lines as wide as the menu. Before
      // that, the places of the items are not where they will be.
      isSettled:
        (button?.menu.isOpen ?? false) &&
        items.every(
          (i) =>
            i.has_allocation() &&
            i.width === items[0].width &&
            Math.abs(rect(i)[2] - i.width) < 0.01,
        ),
      name: button?.accessible_name,
      icons: icons
        .filter((i) => i.visible)
        .map((i) => i.gicon.file?.get_basename() ?? i.icon_name),
      rects: icons.filter((i) => i.visible).map(rect),
      colour: icons[0]?.get_theme_node().get_foreground_color().to_string(),
      items: Object.fromEntries(
        items
          .filter((i) => i.label?.text)
          .map((i) => {
            const mark = inside(i).find(
              (a) => a.style_class === "popup-menu-ornament",
            );
            const about = {
              rect: rect(i),
              enabled: i.sensitive,
              left: rect(i.label)[0],
              isMarked: Boolean(mark?.visible && mark.icon_name),
            };
            // The round part of a switch, which GNOME lets one drag.
            const knob = inside(i).find((a) => a.style_class === "handle");
            if (knob) {
              about.knob = rect(knob);
              about.isOn = knob.get_parent().state;
            }
            return [i.label.text, about];
          }),
      ),
      question: dialog
        ? {
            texts: inside(dialog)
              .filter((a) => a.text && !(a.get_parent().label === a.text))
              .map((a) => a.text),
            buttons: Object.fromEntries(
              inside(dialog)
                .filter((a) => a.label)
                .map((a) => [a.label, rect(a)]),
            ),
          }
        : null,
    });
  }

  Desk() {
    const manager = global.backend.get_monitor_manager();
    const areas = {};
    for (const m of manager.get_monitors()) {
      const index = manager.get_monitor_for_connector(m.get_connector());
      if (index < 0) continue;
      const all = Main.layoutManager.monitors[index];
      const free = Main.layoutManager.getWorkAreaForMonitor(index);
      areas[m.get_connector()] = {
        screen: [all.x, all.y, all.width, all.height],
        free: [free.x, free.y, free.width, free.height],
      };
    }
    return JSON.stringify({
      areas,
      active: Main.extensionManager.lookup("inkdock@inkdock.org").state === 1,
      actors: Main.uiGroup.get_n_children(),
      tracked: Main.layoutManager._trackedActors.length,
      focus: global.display.focus_window?.get_title() ?? "",
      notice: Main.osdWindowManager._osdWindows
        .map((w) => (w.visible ? w._label.text : ""))
        .join("|"),
    });
  }

  Move(title, x, y) {
    const window = global
      .get_window_actors()
      .map((a) => a.meta_window)
      .find((w) => w.get_title() === title);
    window.move_frame(true, x, y);
  }

  // What GNOME does at logout, while the extension is still running.
  Destroy() {
    Main.uiGroup
      .get_children()
      .find((a) => a.name === "inkdock-toolbar")
      .destroy();
  }

  Enable(on) {
    if (on) Main.extensionManager.enableExtension("inkdock@inkdock.org");
    else Main.extensionManager.disableExtension("inkdock@inkdock.org");
  }

  AreaAsync([path, [x, y, width, height]], invocation) {
    const file = Gio.File.new_for_path(path);
    const out = file.replace(null, false, Gio.FileCreateFlags.NONE, null);
    const camera = new Shell.Screenshot();
    camera.screenshot_area(x, y, width, height, out, (_, result) => {
      camera.screenshot_area_finish(result);
      out.close(null);
      invocation.return_value(null);
    });
  }

  ScreenshotAsync([path], invocation) {
    const file = Gio.File.new_for_path(path);
    const out = file.replace(null, false, Gio.FileCreateFlags.NONE, null);
    const camera = new Shell.Screenshot();
    camera.screenshot(false, out, (_, result) => {
      camera.screenshot_finish(result);
      out.close(null);
      invocation.return_value(null);
    });
  }
}
