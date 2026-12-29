// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Asks the InkDock extension to place a window. Everything here may fail,
//! because the app must also work without the extension.

use gtk::{gio, glib, prelude::*};

use crate::box_place::Pixels;

const NAME: &str = "org.inkdock.Windows";
const PATH: &str = "/org/inkdock/Windows";
/// Long enough for a busy shell, short enough not to feel stuck.
const TIMEOUT_MS: i32 = 300;

type Place = (i32, i32, i32, i32);

fn session() -> Option<gio::DBusConnection> {
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()
}

/// True if the extension is running.
pub fn is_available() -> bool {
    session()
        .and_then(|bus| {
            bus.call_sync(
                Some("org.freedesktop.DBus"),
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "NameHasOwner",
                Some(&(NAME,).to_variant()),
                None,
                gio::DBusCallFlags::NONE,
                TIMEOUT_MS,
                gio::Cancellable::NONE,
            )
            .ok()
        })
        .and_then(|reply| reply.child_value(0).get())
        .unwrap_or(false)
}

/// Moves and resizes one of our windows, and keeps it on top if asked to. Gives
/// the place that was chosen, which is never under the toolbar.
pub async fn place(title: &str, connector: &str, p: Pixels, on_top: bool) -> Option<Pixels> {
    if !on_top && let Some(done) = ask_place("PlaceNormal", title, connector, p).await {
        return Some(done);
    }
    // The extension from before the sketch pad only knows windows on top.
    ask_place("Place", title, connector, p).await
}

async fn ask_place(method: &str, title: &str, connector: &str, p: Pixels) -> Option<Pixels> {
    let bus = session()?;
    let rect: Place = (p.x, p.y, p.width, p.height);
    bus.call_future(
        Some(NAME),
        PATH,
        NAME,
        method,
        Some(&(title, connector, rect).to_variant()),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        TIMEOUT_MS,
    )
    .await
    .ok()
    .and_then(|reply| chosen(&reply, p))
}

/// The extension from before the toolbar only says whether it worked.
fn chosen(reply: &glib::Variant, asked: Pixels) -> Option<Pixels> {
    if let Some((is_done, (x, y, width, height))) = reply.get::<(bool, Place)>() {
        return is_done.then_some(Pixels {
            x,
            y,
            width,
            height,
        });
    }
    let (is_done,) = reply.get::<(bool,)>()?;
    is_done.then_some(asked)
}

/// Tells the toolbar that something is being drawn, so that a palm does not
/// bring it. Not more often than it needs, and nobody waits for an answer.
pub fn writing() {
    thread_local!(static LAST: std::cell::Cell<i64> = const { std::cell::Cell::new(i64::MIN) });
    const PAUSE: i64 = 200_000;
    let now = glib::monotonic_time();
    if now.saturating_sub(LAST.get()) < PAUSE {
        return;
    }
    LAST.set(now);
    if let Some(bus) = session() {
        bus.call(
            Some(NAME),
            PATH,
            NAME,
            "Writing",
            None,
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
            // The extension may not be there.
            |_| {},
        );
    }
}

/// The part of a screen without the top bar and a dock. The extension from
/// before this does not know.
pub fn room(connector: &str) -> Option<Pixels> {
    let reply = session()?
        .call_sync(
            Some(NAME),
            PATH,
            NAME,
            "Room",
            Some(&(connector,).to_variant()),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
        )
        .ok()?;
    let ((x, y, width, height),): (Place,) = glib::Variant::get(&reply)?;
    (width > 0 && height > 0).then_some(Pixels {
        x,
        y,
        width,
        height,
    })
}

/// The screen and place of one of our windows.
pub fn where_is(title: &str) -> Option<(String, Pixels)> {
    let reply = session()?
        .call_sync(
            Some(NAME),
            PATH,
            NAME,
            "Where",
            Some(&(title,).to_variant()),
            None,
            gio::DBusCallFlags::NO_AUTO_START,
            TIMEOUT_MS,
            gio::Cancellable::NONE,
        )
        .ok()?;
    let (connector, (x, y, width, height)): (String, Place) = glib::Variant::get(&reply)?;
    (!connector.is_empty() && width > 0 && height > 0).then_some((
        connector,
        Pixels {
            x,
            y,
            width,
            height,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_place_the_extension_chose() {
        let asked = Pixels {
            x: 0,
            y: 5,
            width: 900,
            height: 300,
        };
        let moved = Pixels { x: 208, ..asked };
        let new = (true, (208, 5, 900, 300)).to_variant();
        assert_eq!(chosen(&new, asked), Some(moved));
        assert_eq!(chosen(&(true,).to_variant(), asked), Some(asked));
        assert_eq!(chosen(&(false,).to_variant(), asked), None);
        assert_eq!(chosen(&(false, (0, 0, 0, 0)).to_variant(), asked), None);
    }
}
