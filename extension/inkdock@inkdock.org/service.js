// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

// Talks to the InkDock service and the signing app. No device logic here.

import Gio from "gi://Gio";
import GLib from "gi://GLib";

const SERVICE = "org.inkdock.Service";
const SERVICE_PATH = "/org/inkdock/Service";
const NO_LIMIT = GLib.MAXINT32;
const SIGN = "org.inkdock.Sign";
const SIGN_PATH = "/org/inkdock/Sign";

export class Service {
  // `onChange` runs after every change of state, also when the service starts
  // or stops.
  constructor(onChange) {
    this._cancel = new Gio.Cancellable();
    this._unanswered = []; // When each was asked.
    this._onChange = onChange;
    Gio.DBusProxy.new(
      Gio.DBus.session,
      Gio.DBusProxyFlags.DO_NOT_AUTO_START,
      null,
      SERVICE,
      SERVICE_PATH,
      SERVICE,
      this._cancel,
      (_, result) => {
        try {
          this._proxy = Gio.DBusProxy.new_finish(result);
        } catch (e) {
          if (!e.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.CANCELLED))
            console.error(`InkDock: ${e.message}`);
          return;
        }
        this._proxy.connectObject(
          "g-properties-changed",
          onChange,
          "notify::g-name-owner",
          onChange,
          this,
        );
        onChange();
      },
    );
  }

  destroy() {
    this._cancel.cancel();
    this._proxy?.disconnectObject(this);
    this._proxy = null;
  }

  // Null while the service is not running.
  state() {
    if (!this._proxy?.g_name_owner) return null;
    const read = (name) =>
      this._proxy.get_cached_property(name)?.deepUnpack() ?? null;
    const state = {
      camera: read("Camera"),
      cameraProblems: read("CameraProblems"),
      microphone: read("Microphone"),
      brightness: read("ScreenBrightness"),
      power: read("ScreenPower"),
      // Why the lower screen can't be switched, or empty if it can.
      reason: read("ScreenReason") ?? "",
      turnedOff: read("TurnedOff"),
    };
    return Object.values(state).includes(null) ? null : state;
  }

  // Asks for everything again, in case a change was missed.
  refresh() {
    const proxy = this._proxy;
    if (!proxy?.g_name_owner) return;
    Gio.DBus.session.call(
      SERVICE,
      SERVICE_PATH,
      "org.freedesktop.DBus.Properties",
      "GetAll",
      new GLib.Variant("(s)", [SERVICE]),
      new GLib.VariantType("(a{sv})"),
      Gio.DBusCallFlags.NO_AUTO_START,
      3000,
      this._cancel,
      (bus, result) => {
        try {
          const [all] = bus.call_finish(result).deepUnpack();
          for (const [name, value] of Object.entries(all))
            proxy.set_cached_property(name, value);
        } catch (e) {
          if (!e.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.CANCELLED))
            console.warn(`InkDock did not answer: ${e.message}`);
          return;
        }
        this._onChange();
      },
    );
  }

  setCamera(on) {
    return this._call("SetCamera", "(b)", on);
  }

  // Without a time limit, so that this ends only when the service has answered or
  // is gone. Until then the microphone key is GNOME's.
  async setMicrophone(on) {
    const since = GLib.get_monotonic_time();
    this._unanswered.push(since);
    try {
      return await this._call("SetMicrophone", "(b)", on, NO_LIMIT);
    } finally {
      this._unanswered.splice(this._unanswered.indexOf(since), 1);
    }
  }

  // How long the oldest request has been waiting, in microseconds. 0 if none is.
  microphoneWaits() {
    const [since] = this._unanswered;
    return since ? Math.max(GLib.get_monotonic_time() - since, 1) : 0;
  }

  setPower(on) {
    return this._call("SetScreenPower", "(b)", on);
  }

  setBrightness(percent) {
    return this._call("SetBrightness", "(u)", percent);
  }

  _call(method, type, value, limit = -1) {
    return call(
      [SERVICE, SERVICE_PATH, SERVICE, method],
      new GLib.Variant(type, [value]),
      Gio.DBusCallFlags.NO_AUTO_START,
      this._cancel,
      limit,
    );
  }

  addSignature() {
    return this._start("add-signature");
  }

  sketch() {
    return this._start("sketch");
  }

  // Starts the signing app if needed. The token lets its window take the focus.
  _start(action) {
    const context = global.create_app_launch_context(0, -1);
    const token = context.get_startup_notify_id(null, []) ?? "";
    const data = { "activation-token": new GLib.Variant("s", token) };
    return call(
      [SIGN, SIGN_PATH, "org.freedesktop.Application", "ActivateAction"],
      new GLib.Variant("(sava{sv})", [action, [], data]),
      Gio.DBusCallFlags.NONE,
      this._cancel,
    );
  }
}

// Resolves to nothing, or to a text for the user if it did not work.
function call([name, path, type, method], value, flags, cancel, limit = -1) {
  return new Promise((resolve) => {
    Gio.DBus.session.call(
      name,
      path,
      type,
      method,
      value,
      null,
      flags,
      limit,
      cancel,
      (bus, result) => {
        try {
          bus.call_finish(result);
          resolve(null);
        } catch (e) {
          resolve(problem(e, name));
        }
      },
    );
  });
}

function problem(error, name) {
  if (error.matches(Gio.IOErrorEnum, Gio.IOErrorEnum.CANCELLED)) return null;
  const remote = Gio.DBusError.get_remote_error(error);
  if (remote === "org.inkdock.Error.Failed") {
    Gio.DBusError.strip_remote_error(error);
    return error.message;
  }
  console.error(`InkDock: ${error.message}`);
  return name === SIGN
    ? "The signing app could not be started"
    : "InkDock's service did not answer";
}
