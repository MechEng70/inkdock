// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Asks GNOME to warn before logging out while there is something to lose.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::{gio, glib, prelude::*};

const NAME: &str = "org.gnome.SessionManager";
const PATH: &str = "/org/gnome/SessionManager";
const LOGOUT: u32 = 1;

/// GNOME drops the request by itself when the program ends.
#[derive(Default)]
pub struct Logout {
    wanted: Cell<bool>,
    is_busy: Cell<bool>,
    cookie: RefCell<Option<u32>>,
}

impl Logout {
    /// Holds logging out back, or lets it go again. `reason` is shown by GNOME.
    pub fn hold(self: &Rc<Self>, on: bool, reason: &'static str) {
        self.wanted.set(on);
        // One request at a time, so that a late answer cannot be lost.
        if self.is_busy.replace(true) {
            return;
        }
        let this = self.clone();
        glib::spawn_future_local(async move {
            while this.wanted.get() != this.cookie.borrow().is_some() {
                let old = this.cookie.take();
                let is_done = if let Some(cookie) = old {
                    call("Uninhibit", &(cookie,).to_variant()).await.is_some()
                } else {
                    let ask = (crate::APP_ID, 0_u32, reason, LOGOUT).to_variant();
                    let answer = call("Inhibit", &ask).await;
                    let cookie = answer.and_then(|a| a.child_value(0).get());
                    this.cookie.replace(cookie);
                    cookie.is_some()
                };
                // Without GNOME's session manager there is nobody to ask.
                if !is_done {
                    break;
                }
            }
            this.is_busy.set(false);
        });
    }
}

async fn call(method: &str, arguments: &glib::Variant) -> Option<glib::Variant> {
    let bus = gio::bus_get_future(gio::BusType::Session).await.ok()?;
    bus.call_future(
        Some(NAME),
        PATH,
        NAME,
        method,
        Some(arguments),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        2000,
    )
    .await
    .ok()
}
