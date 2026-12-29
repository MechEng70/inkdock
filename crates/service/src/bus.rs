// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The D-Bus service that the toolbar talks to.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

use futures_util::{FutureExt, StreamExt};
use gio::prelude::*;

use crate::{
    audio::Audio,
    camera,
    displays::{self, Displays},
    mic::{Microphone, State},
    pens::Pens,
    screen::{self, Helped, Lit, Reason, Sys, wait_for},
    store,
};

pub const NAME: &str = "org.inkdock.Service";
pub const PATH: &str = "/org/inkdock/Service";
const FAILED: &str = "org.inkdock.Error.Failed";

/// Methods answer only after the result has been read back. If something could
/// not be done, the error text can be shown to the user as it is.
const INTERFACE: &str = r#"
<node>
  <interface name="org.inkdock.Service">
    <method name="SetCamera"><arg type="b" direction="in" name="on"/></method>
    <method name="SetMicrophone"><arg type="b" direction="in" name="on"/></method>
    <method name="SetBrightness"><arg type="u" direction="in" name="percent"/></method>
    <method name="SetScreenPower"><arg type="b" direction="in" name="on"/></method>
    <property name="Camera" type="s" access="read"/>
    <property name="CameraProblems" type="as" access="read"/>
    <property name="Microphone" type="s" access="read"/>
    <property name="ScreenBrightness" type="u" access="read"/>
    <property name="ScreenPower" type="s" access="read"/>
    <property name="ScreenReason" type="s" access="read"/>
    <property name="TurnedOff" type="as" access="read"/>
  </interface>
</node>"#;

pub type Properties = Vec<(&'static str, glib::Variant)>;

/// What the toolbar and `inkdock status` show. `reason` is why the lower screen
/// can't be switched, if it can't. Whether it is lit is a separate question.
#[must_use]
pub fn properties(
    sys: &Sys,
    reason: Option<Reason>,
    cameras: &camera::Cameras,
    want_camera_off: bool,
    is_switching_camera: bool,
    microphone: &Microphone,
) -> Properties {
    let camera = if camera::is_installed() {
        cameras.state(want_camera_off, is_switching_camera)
    } else {
        camera::State::Unavailable
    };
    let problems = if camera == camera::State::Blocked {
        cameras.names()
    } else {
        Vec::new()
    };
    let mut turned_off = Vec::new();
    if want_camera_off && camera == camera::State::Off {
        turned_off.push("camera");
    }
    if microphone.is_turned_off() {
        turned_off.push("microphone");
    }
    vec![
        ("Camera", camera.as_str().to_variant()),
        ("CameraProblems", problems.to_variant()),
        ("Microphone", microphone.state().as_str().to_variant()),
        (
            "ScreenBrightness",
            sys.brightness().unwrap_or(0).to_variant(),
        ),
        ("ScreenPower", sys.lit().as_str().to_variant()),
        ("ScreenReason", reason.map_or("", Reason::text).to_variant()),
        ("TurnedOff", turned_off.to_variant()),
    ]
}

struct Service {
    bus: gio::DBusConnection,
    system_bus: Option<gio::DBusConnection>,
    sys: Sys,
    /// Why the lower screen can't be switched. Asked once, and again when it may
    /// have changed.
    reason: Cell<Option<Reason>>,
    is_asking_again: Cell<bool>,
    audio: Audio,
    displays: Rc<Displays>,
    cameras: camera::Finder,
    camera_file: PathBuf,
    want_camera_off: Cell<bool>,
    is_switching_camera: Cell<bool>,
    /// Something happened to the cameras during the switching.
    is_camera_news: Cell<bool>,
    microphone: RefCell<Microphone>,
    microphone_file: PathBuf,
    /// What the toolbar was last told.
    told: RefCell<Properties>,
    is_switching: Cell<bool>,
}

type Answer = Result<(), String>;

impl Service {
    fn properties(&self) -> Properties {
        properties(
            &self.sys,
            self.reason.get(),
            &self.cameras.look(),
            self.want_camera_off.get(),
            self.is_switching_camera.get(),
            &self.microphone.borrow(),
        )
    }

    /// Tells the toolbar what changed.
    fn publish(&self) {
        let now = self.properties();
        let before = self.told.replace(now.clone());
        let changed = glib::VariantDict::new(None);
        let mut any = false;
        for (name, value) in now {
            if !before.contains(&(name, value.clone())) {
                changed.insert_value(name, &value);
                any = true;
            }
        }
        if any {
            let _ = self.bus.emit_signal(
                None,
                PATH,
                "org.freedesktop.DBus.Properties",
                "PropertiesChanged",
                Some(&glib::Variant::tuple_from_iter([
                    NAME.to_variant(),
                    changed.end(),
                    Vec::<String>::new().to_variant(),
                ])),
            );
        }
    }

    fn save_microphone(&self) {
        if self
            .microphone
            .borrow()
            .save(&self.microphone_file)
            .is_err()
        {
            eprintln!("microphone state could not be saved");
        }
    }

    async fn set_microphone(&self, on: bool) -> Answer {
        if self.microphone.borrow().state() == State::Absent {
            return Err("No microphone was found".into());
        }
        let mutes = self.microphone.borrow_mut().set(on);
        self.save_microphone();
        self.audio.apply(mutes);
        let wanted = if on { State::On } else { State::Off };
        if wait_for(2000, || self.microphone.borrow().state() == wanted).await {
            Ok(())
        } else if on {
            Err("The microphone could not be turned on".into())
        } else {
            Err("Not every microphone could be turned off".into())
        }
    }

    async fn set_camera(&self, on: bool) -> Answer {
        if self.is_switching_camera.get() {
            return Err("The cameras are still switching".into());
        }
        // On takes back the wish and the marker even if nothing can be switched,
        // so no camera stays blocked by an InkDock that is only half there.
        let possible = camera::check(&self.cameras);
        if on || possible.is_ok() {
            self.want_camera_off.set(!on);
            if camera::save_want_off(&self.camera_file, !on).is_err() {
                eprintln!("camera state could not be saved");
            }
        }
        if on {
            camera::block_new(false);
        }
        possible?;
        self.is_switching_camera.set(true);
        if !on {
            // Before the switching, so a camera plugged in now is caught too.
            camera::block_new(true);
        }
        self.publish();
        let answer = if on {
            camera::turn_on(&self.cameras).await
        } else {
            self.cameras_off().await
        };
        self.is_switching_camera.set(false);
        answer
    }

    /// Repeated, because a camera may be plugged in at the same moment.
    async fn cameras_off(&self) -> Answer {
        for _ in 0..3 {
            if !self.cameras.look().is_any_allowed() {
                break;
            }
            if screen::run_helper("camera-off").await == Helped::Refused {
                return Err(screen::REFUSED.into());
            }
        }
        let is_off = || {
            let now = self.cameras.look();
            !now.is_usable() && !now.is_any_allowed()
        };
        if wait_for(1500, is_off).await {
            Ok(())
        } else {
            let names = self.cameras.look().names().join(", ");
            Err(format!("Can't turn off: {names}"))
        }
    }

    /// Something was plugged in, removed or changed. Off stays off.
    async fn cameras_changed(self: &Rc<Self>) {
        if self.is_switching_camera.get() {
            // Shown now, as it may just have become usable. Whoever is switching
            // looks again at the end.
            self.is_camera_news.set(true);
            self.publish();
            return;
        }
        let must_act = || self.want_camera_off.get() && self.cameras.look().is_any_allowed();
        if camera::is_installed() && must_act() {
            self.is_switching_camera.set(true);
            self.publish();
            self.look_again();
            // Missing if the camera switch was installed only now.
            camera::block_new(true);
            for _ in 0..3 {
                self.is_camera_news.set(false);
                if let Err(e) = self.cameras_off().await {
                    eprintln!("cameras: {e}");
                }
                if !self.is_camera_news.get() || !must_act() {
                    break;
                }
            }
            self.is_switching_camera.set(false);
            if must_act() {
                // For example while another user has the screen.
                let service = self.clone();
                glib::timeout_add_local_once(Duration::from_secs(10), move || {
                    glib::spawn_future_local(async move { service.cameras_changed().await });
                });
            }
        }
        self.publish();
        self.look_again();
    }

    /// A new camera may stay unmentioned only for a moment.
    fn look_again(self: &Rc<Self>) {
        if self.cameras.look().is_waiting {
            let service = self.clone();
            glib::timeout_add_local_once(camera::PATIENCE, move || service.publish());
        }
    }

    async fn set_power(self: &Rc<Self>, on: bool) -> Answer {
        if self.is_switching.replace(true) {
            return Err("The lower screen is still switching".into());
        }
        let answer = if self.reason.get().is_some() {
            // It could not be switched before, so look first.
            screen::check_and_set_power(&self.sys, on).await
        } else {
            screen::set_power(&self.sys, on).await
        };
        self.is_switching.set(false);
        if answer.is_err() {
            self.check_screen().await;
        }
        answer
    }

    /// Finds out whether the lower screen can be switched. Changes nothing on it.
    async fn check_screen(self: &Rc<Self>) {
        self.reason.set(screen::why_not(&self.sys).await);
        self.publish();
        if self.reason.get() == Some(Reason::Refused) && !self.is_asking_again.replace(true) {
            // For example while another user has the screen.
            let service = self.clone();
            glib::timeout_add_local_once(Duration::from_secs(10), move || {
                service.is_asking_again.set(false);
                glib::spawn_future_local(async move { service.check_screen().await });
            });
        }
    }

    /// A doubt may be over once something about the screen changes.
    fn screen_changed(self: &Rc<Self>) {
        self.publish();
        if self.reason.get() == Some(Reason::NotSure) && !self.is_switching.get() {
            let service = self.clone();
            glib::spawn_future_local(async move { service.check_screen().await });
        }
    }

    async fn set_brightness(&self, percent: u32) -> Answer {
        let bus = self
            .system_bus
            .as_ref()
            .ok_or("The brightness could not be changed")?;
        screen::set_brightness(&self.sys, bus, percent).await
    }

    async fn call(self: &Rc<Self>, method: &str, arguments: &glib::Variant) -> Answer {
        let value = arguments.child_value(0);
        let on = value.get::<bool>();
        let answer = match (method, on, value.get::<u32>()) {
            ("SetMicrophone", Some(on), _) => self.set_microphone(on).await,
            ("SetScreenPower", Some(on), _) => self.set_power(on).await,
            ("SetBrightness", _, Some(percent)) => self.set_brightness(percent).await,
            ("SetCamera", Some(on), _) => self.set_camera(on).await,
            _ => Err("Unknown request".into()),
        };
        self.publish();
        // One line for each click or command. The slider would give too many.
        if let Some(on) = on {
            let result = answer.as_ref().err().map_or("done", String::as_str);
            println!("{method} {}: {result}", if on { "on" } else { "off" });
        }
        answer
    }

    /// Different for every login on this screen. Empty if it is not known.
    async fn login_id(&self) -> String {
        let Some(bus) = &self.system_bus else {
            return String::new();
        };
        bus.call_future(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1/user/self",
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&("org.freedesktop.login1.User", "Display").to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            3000,
        )
        .await
        .ok()
        .and_then(|reply| reply.child_value(0).as_variant()?.child_value(0).get())
        .unwrap_or_default()
    }

    /// Once per login: a reboot or a new login always gives a lit screen and
    /// working pens. Not repeated if the service restarts.
    async fn at_login(self: &Rc<Self>) {
        let marker = glib::user_runtime_dir().join("inkdock-login-done");
        let login = self.login_id().await;
        // The folder can outlive a quick logout and login, so the file alone
        // says nothing.
        if std::fs::read_to_string(&marker).is_ok_and(|done| done == login) {
            return;
        }
        if self.sys.lit() == Lit::Off {
            // Never tried if it is not certain how.
            if let Some(reason) = self.reason.get() {
                println!("screen at login, left alone: {}", reason.text());
            } else if let Err(e) = self.set_power(true).await {
                eprintln!("screen at login: {e}");
            }
        }
        let settings = store::Settings::default();
        match Pens::new(&self.sys, &settings, &store::folder()).repair() {
            Ok(0) => println!("pen settings left as they are"),
            Ok(n) => println!("pen settings repaired: {n}"),
            Err(e) => eprintln!("pen settings: {e}"),
        }
        let _ = std::fs::write(marker, login);
        self.publish();
    }
}

/// Runs until the session ends.
pub fn run() -> Result<(), glib::Error> {
    let main_loop = glib::MainLoop::new(None, false);
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
    let (audio, mut snapshots) = Audio::start()
        .map_err(|e| glib::Error::new(gio::IOErrorEnum::Failed, &format!("audio: {e}")))?;
    let microphone_file = store::folder().join("microphone.ini");
    let camera_file = store::folder().join("camera.ini");
    let service = Rc::new(Service {
        bus: bus.clone(),
        system_bus: gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE).ok(),
        sys: Sys::default(),
        reason: Cell::new(None),
        is_asking_again: Cell::new(false),
        audio,
        displays: Displays::new(&bus, store::folder().join("monitor-layouts.txt")),
        cameras: camera::Finder::patient(),
        want_camera_off: Cell::new(camera::load_want_off(&camera_file)),
        camera_file,
        is_switching_camera: Cell::new(false),
        is_camera_news: Cell::new(false),
        microphone: RefCell::new(Microphone::load(&microphone_file)),
        microphone_file,
        told: RefCell::default(),
        is_switching: Cell::new(false),
    });

    glib::spawn_future_local({
        let service = service.clone();
        async move {
            while let Some(snapshot) = snapshots.next().await {
                let saved = snapshot.is_some();
                let mutes = {
                    let mut m = service.microphone.borrow_mut();
                    match snapshot {
                        Some(inputs) => m.update(inputs),
                        None => {
                            m.lost();
                            Vec::new()
                        }
                    }
                };
                service.audio.apply(mutes);
                if saved {
                    service.save_microphone();
                }
                service.publish();
            }
        }
    });
    watch_screen(&service);
    watch_cameras(&service);

    let interface = gio::DBusNodeInfo::for_xml(INTERFACE)?
        .lookup_interface(NAME)
        .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::Failed, "interface"))?;
    let _registration = bus
        .register_object(PATH, &interface)
        .method_call({
            let service = service.clone();
            move |_, _, _, _, method, arguments, invocation| {
                let (service, method) = (service.clone(), method.to_owned());
                glib::spawn_future_local(async move {
                    match service.call(&method, &arguments).await {
                        Ok(()) => invocation.return_value(None),
                        Err(e) => invocation.return_dbus_error(FAILED, &e),
                    }
                    if service.is_camera_news.take() {
                        service.cameras_changed().await;
                    }
                });
            }
        })
        .property({
            let service = service.clone();
            move |_, _, _, _, name| {
                service
                    .properties()
                    .into_iter()
                    .find(|(n, _)| *n == name)
                    .map_or_else(|| "".to_variant(), |(_, value)| value)
            }
        })
        .build()?;
    // Before anyone can ask, so no button comes and goes at every start.
    glib::MainContext::default().block_on(service.check_screen());
    claim_name(&bus)?;
    glib::spawn_future_local(async move {
        // First the layout as it is, then a dark screen may be lit.
        service.displays.check();
        wait_for(3000, || !service.displays.is_busy()).await;
        service.at_login().await;
    });
    main_loop.run();
    Ok(())
}

/// Asks the bus directly. The library's own call ends in a crash when the
/// session closes.
fn claim_name(bus: &gio::DBusConnection) -> Result<(), glib::Error> {
    const DO_NOT_QUEUE: u32 = 4;
    const IS_OWNER: u32 = 1;
    let reply = bus.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "RequestName",
        Some(&(NAME, DO_NOT_QUEUE).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        gio::Cancellable::NONE,
    )?;
    if reply.child_value(0).get() == Some(IS_OWNER) {
        Ok(())
    } else {
        Err(glib::Error::new(
            gio::IOErrorEnum::Exists,
            "The service is already running",
        ))
    }
}

fn watch_cameras(service: &Rc<Service>) {
    let service = service.clone();
    glib::spawn_future_local(async move {
        // Without the switch, nobody could bring a blocked camera back.
        camera::block_new(service.want_camera_off.get() && camera::is_installed());
        // Off from before this login is applied first.
        service.cameras_changed().await;
        match camera::watch() {
            Ok(mut changes) => {
                // Again, for what happened before the watch began.
                service.cameras_changed().await;
                while changes.next().await.is_some() {
                    // One camera gives many messages.
                    while changes.next().now_or_never().flatten().is_some() {}
                    // Not waited for, so news is seen during the switching too.
                    let service = service.clone();
                    glib::spawn_future_local(async move { service.cameras_changed().await });
                }
                eprintln!("camera changes can no longer be followed");
            }
            Err(e) => eprintln!("camera changes cannot be followed: {e}"),
        }
    });
}

/// Notices changes made by others: the shortcut, the old script or a cable.
fn watch_screen(service: &Rc<Service>) {
    let file = service.sys.backlight("actual_brightness");
    match screen::watch(&file) {
        Ok(mut changes) => {
            let service = service.clone();
            glib::spawn_future_local(async move {
                while changes.next().await.is_some() {
                    service.publish();
                }
            });
        }
        Err(e) => eprintln!("brightness changes cannot be followed: {e}"),
    }
    // Super+F8 and the command switch the panel without the service. GNOME sees
    // that a dark panel is gone only 3 to 4 seconds later. No thread is needed,
    // as unlike the brightness this is only ever written by a program.
    let file = gio::File::for_path(service.sys.backlight("bl_power"));
    match file.monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE) {
        Ok(monitor) => {
            let weak = Rc::downgrade(service);
            monitor.connect_changed(move |_, _, _, _| {
                if let Some(service) = weak.upgrade() {
                    service.screen_changed();
                }
            });
            // Kept for as long as the program runs.
            std::mem::forget(monitor);
        }
        Err(e) => eprintln!("screen changes cannot be followed: {e}"),
    }
    // Switching the panel off or on connects or disconnects it as a monitor.
    let weak = Rc::downgrade(service);
    let subscription = service.bus.subscribe_to_signal(
        Some(displays::NAME),
        Some(displays::NAME),
        Some("MonitorsChanged"),
        Some(displays::PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |_| {
            let Some(service) = weak.upgrade() else {
                return;
            };
            service.displays.check();
            service.publish();
            // Device files can be a moment behind.
            glib::timeout_add_local_once(Duration::from_secs(1), move || service.screen_changed());
        },
    );
    // Kept for as long as the program runs.
    std::mem::forget(subscription);

    // After sleep GNOME may have gone back to its own layout.
    let weak = Rc::downgrade(service);
    if let Some(bus) = &service.system_bus {
        let subscription = bus.subscribe_to_signal(
            Some("org.freedesktop.login1"),
            Some("org.freedesktop.login1.Manager"),
            Some("PrepareForSleep"),
            Some("/org/freedesktop/login1"),
            None,
            gio::DBusSignalFlags::NONE,
            move |signal| {
                let is_waking = signal.parameters.child_value(0).get() == Some(false);
                if let Some(service) = weak.upgrade().filter(|_| is_waking) {
                    glib::timeout_add_local_once(Duration::from_secs(2), move || {
                        service.displays.check();
                        glib::spawn_future_local(async move {
                            service.cameras_changed().await;
                            service.check_screen().await;
                        });
                    });
                }
            },
        );
        std::mem::forget(subscription);
    }
}
