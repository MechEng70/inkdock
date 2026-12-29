// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the command line tool does itself while the service is not running,
//! because it was turned off or has crashed.

use std::{
    cell::Cell,
    fs::File,
    rc::Rc,
    time::{Duration, Instant},
};

use futures_util::StreamExt;
use gio::prelude::*;

use crate::{
    audio::{Audio, Snapshot},
    bus,
    camera::{self, Finder},
    displays::{self, Displays},
    mic::{Microphone, State},
    screen::{self, Lit, Sys, wait_for},
    store,
};

type Answer = Result<(), String>;

/// How long the monitors must stay the same to be settled.
const QUIET: Duration = Duration::from_millis(700);

async fn is_running(bus: &gio::DBusConnection, name: &str) -> bool {
    let answer = bus.call_future(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&(name,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        3000,
    );
    answer
        .await
        .is_ok_and(|a| a.child_value(0).get() == Some(true))
}

#[must_use]
pub fn is_service_running() -> bool {
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .is_ok_and(|bus| glib::MainContext::default().block_on(is_running(&bus, bus::NAME)))
}

/// Waits until no other command switches the screen. Not forever, because a
/// stopped one would then also stop `uninstall.sh`.
#[must_use]
pub fn wait_for_turn(lock: &File, limit: Duration) -> bool {
    let start = Instant::now();
    loop {
        if lock.try_lock().is_ok() {
            return true;
        }
        if start.elapsed() >= limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Follows the monitors while the screen is switched.
struct Monitors {
    /// Only while the service is not there to correct them.
    keeper: Option<Rc<Displays>>,
    changed: Rc<Cell<Option<Instant>>>,
    _subscription: gio::SignalSubscription,
}

impl Monitors {
    /// `None` outside a GNOME session.
    async fn follow() -> Option<Self> {
        let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
        if !is_running(&bus, displays::NAME).await {
            return None;
        }
        let keeper = (!is_running(&bus, bus::NAME).await)
            .then(|| Displays::new(&bus, store::folder().join("monitor-layouts.txt")));
        let changed = Rc::new(Cell::new(None));
        let subscription = bus.subscribe_to_signal(
            Some(displays::NAME),
            Some(displays::NAME),
            Some("MonitorsChanged"),
            Some(displays::PATH),
            None,
            gio::DBusSignalFlags::NONE,
            {
                let (keeper, changed) = (keeper.clone(), changed.clone());
                move |_| {
                    changed.set(Some(Instant::now()));
                    if let Some(keeper) = &keeper {
                        keeper.check();
                    }
                }
            },
        );
        if let Some(keeper) = &keeper {
            // The layout as it is, before anything changes.
            keeper.check();
            wait_for(3000, || !keeper.is_busy()).await;
        }
        Some(Self {
            keeper,
            changed,
            _subscription: subscription,
        })
    }

    async fn settle(&self) {
        if wait_for(3000, || self.changed.get().is_some()).await {
            let is_quiet = || self.changed.get().is_none_or(|at| at.elapsed() >= QUIET);
            let is_busy = || self.keeper.as_ref().is_some_and(|k| k.is_busy());
            wait_for(6000, || is_quiet() && !is_busy()).await;
        }
    }
}

/// Goes straight to the helper. The service corrects the monitor layout. If it
/// is not running, that happens here. `settle` waits for the layout either way.
pub async fn switch_screen(sys: &Sys, on: bool, settle: bool) -> Answer {
    if sys.lit() == if on { Lit::On } else { Lit::Off } {
        return Ok(());
    }
    let monitors = Monitors::follow().await;
    screen::check_and_set_power(sys, on).await?;
    if let Some(monitors) = monitors.filter(|m| settle || m.keeper.is_some()) {
        monitors.settle().await;
    }
    Ok(())
}

pub async fn camera_on() -> Answer {
    let finder = Finder::default();
    // Both also if nothing can be switched, so that no camera stays blocked.
    camera::block_new(false);
    camera::save_want_off(&store::folder().join("camera.ini"), false).map_err(|e| e.to_string())?;
    camera::check(&finder)?;
    camera::turn_on(&finder).await
}

/// The microphones as they are now, with what InkDock remembers about them.
async fn microphone() -> Option<(
    Microphone,
    Audio,
    impl futures_util::Stream<Item = Snapshot> + Unpin,
)> {
    let (audio, mut snapshots) = Audio::start().ok()?;
    let first = glib::future_with_timeout(Duration::from_secs(3), snapshots.next());
    let inputs = first.await.ok()???;
    let mut microphone = Microphone::load(&store::folder().join("microphone.ini"));
    // Reading only, so what it would mute is not applied.
    let _ = microphone.update(inputs);
    Some((microphone, audio, snapshots))
}

pub async fn microphone_on() -> Answer {
    let (mut microphone, audio, mut snapshots) = microphone()
        .await
        .ok_or("The sound server did not answer")?;
    if microphone.state() == State::Absent {
        return Err("No microphone was found".into());
    }
    audio.apply(microphone.set(true));
    microphone
        .save(&store::folder().join("microphone.ini"))
        .map_err(|e| e.to_string())?;
    let is_on = async {
        while microphone.state() != State::On {
            match snapshots.next().await {
                Some(Some(inputs)) => drop(microphone.update(inputs)),
                _ => return false,
            }
        }
        true
    };
    match glib::future_with_timeout(Duration::from_secs(2), Box::pin(is_on)).await {
        Ok(true) => Ok(()),
        _ => Err("The microphone could not be turned on".into()),
    }
}

/// The same as the service's properties.
pub async fn properties() -> bus::Properties {
    let want_off = camera::load_want_off(&store::folder().join("camera.ini"));
    let microphone = microphone().await.map(|(m, ..)| m).unwrap_or_default();
    let cameras = Finder::default().look();
    let sys = Sys::default();
    let reason = screen::why_not(&sys).await;
    bus::properties(&sys, reason, &cameras, want_off, false, &microphone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_another_switch_but_not_forever() {
        let folder = tempfile::tempdir().unwrap();
        let open = || File::create(folder.path().join("lock")).unwrap();
        let (mine, other) = (open(), open());
        assert!(wait_for_turn(&other, Duration::ZERO));
        let start = Instant::now();
        assert!(!wait_for_turn(&mine, Duration::from_millis(300)));
        assert!(start.elapsed() < Duration::from_secs(3));
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(200));
                other.unlock().unwrap();
            });
            assert!(wait_for_turn(&mine, Duration::from_secs(5)));
        });
    }
}
