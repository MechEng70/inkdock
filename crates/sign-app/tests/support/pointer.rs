// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! A real mouse for the private test session, driven through its compositor.

use gtk::{gio, glib, prelude::*};

const BUS: &str = "org.gnome.Mutter.RemoteDesktop";
const LEFT_BUTTON: i32 = 272;
const RIGHT_BUTTON: i32 = 273;

pub struct Pointer {
    session: gio::DBusProxy,
    at: std::cell::Cell<(f64, f64)>,
}

fn proxy(path: &str, interface: &str) -> gio::DBusProxy {
    gio::DBusProxy::for_bus_sync(
        gio::BusType::Session,
        gio::DBusProxyFlags::NONE,
        None,
        BUS,
        path,
        interface,
        gio::Cancellable::NONE,
    )
    .unwrap()
}

impl Pointer {
    pub fn new() -> Self {
        let service = proxy("/org/gnome/Mutter/RemoteDesktop", BUS);
        let reply = call(&service, "CreateSession", None);
        let path: glib::variant::ObjectPath = reply.child_value(0).get().unwrap();
        let session = proxy(path.as_str(), "org.gnome.Mutter.RemoteDesktop.Session");
        call(&session, "Start", None);
        let pointer = Self {
            session,
            at: std::cell::Cell::new((0.0, 0.0)),
        };
        // Into the top left corner, which makes the position known.
        pointer.by(-9000.0, -9000.0);
        super::settle();
        pointer
    }

    pub fn by(&self, dx: f64, dy: f64) {
        call(
            &self.session,
            "NotifyPointerMotionRelative",
            Some(&(dx, dy).to_variant()),
        );
    }

    /// Goes to a spot on the desktop. The lower screen is wider than the upper
    /// one, so the crossing is made where both exist.
    pub fn go(&self, x: f64, y: f64) {
        let (_, y0) = self.at.get();
        if (y0 < super::signing::LOWER_TOP) == (y < super::signing::LOWER_TOP) {
            self.line(x, y);
        } else {
            let crossing = 600.0;
            self.line(crossing, y0);
            self.line(crossing, y);
            self.line(x, y);
        }
    }

    fn line(&self, x: f64, y: f64) {
        let (x0, y0) = self.at.replace((x, y));
        let steps = ((x - x0).hypot(y - y0) / 25.0).ceil().max(1.0);
        for _ in 0..steps as u32 {
            self.by((x - x0) / steps, (y - y0) / steps);
            super::pump();
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
    }

    pub fn button(&self, down: bool) {
        self.press(LEFT_BUTTON, down);
    }

    fn press(&self, button: i32, down: bool) {
        call(
            &self.session,
            "NotifyPointerButton",
            Some(&(button, down).to_variant()),
        );
        super::settle();
    }

    pub fn right_click(&self, x: f64, y: f64) {
        self.go(x, y);
        self.press(RIGHT_BUTTON, true);
        self.press(RIGHT_BUTTON, false);
    }

    pub fn click(&self, x: f64, y: f64) {
        self.go(x, y);
        self.button(true);
        self.button(false);
    }

    pub fn drag(&self, points: &[(f64, f64)]) {
        self.go(points[0].0, points[0].1);
        self.button(true);
        for p in &points[1..] {
            self.go(p.0, p.1);
        }
        self.button(false);
    }
}

fn call(proxy: &gio::DBusProxy, method: &str, args: Option<&glib::Variant>) -> glib::Variant {
    proxy
        .call_sync(
            method,
            args,
            gio::DBusCallFlags::NONE,
            5000,
            gio::Cancellable::NONE,
        )
        .unwrap()
}
