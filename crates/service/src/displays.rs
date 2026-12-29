// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Reads and sets GNOME's monitor layout over D-Bus.
//!
//! Layouts are only ever applied as temporary, so GNOME's saved file,
//! monitors.xml, is never changed by InkDock and no question is shown.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use gio::prelude::*;

use crate::{
    layout::{Area, Id, Keeper, Layout, Output},
    screen::{LOWER, MAIN, ScreenId},
};

pub const NAME: &str = "org.gnome.Mutter.DisplayConfig";
pub const PATH: &str = "/org/gnome/Mutter/DisplayConfig";
const TEMPORARY: u32 = 1;
/// How long nothing may change before a layout is worth remembering.
const QUIET: Duration = Duration::from_secs(2);
/// More corrections than this in a row, for the same monitors, means that
/// something else disagrees.
const MOST_CORRECTIONS: u32 = 4;

type Properties = HashMap<String, glib::Variant>;
type MonitorName = (String, String, String, String);
type Mode = (String, i32, i32, f64, f64, Vec<f64>, Properties);
type Monitor = (MonitorName, Vec<Mode>, Properties);
type LogicalMonitor = (i32, i32, f64, u32, bool, Vec<MonitorName>, Properties);
type State = (u32, Vec<Monitor>, Vec<LogicalMonitor>, Properties);
type NewMonitor = (String, String, Properties);

fn number(properties: &Properties, name: &str) -> Option<u32> {
    properties.get(name)?.get()
}

fn flag(properties: &Properties, name: &str) -> bool {
    properties.get(name).and_then(glib::Variant::get) == Some(true)
}

fn id((connector, vendor, product, serial): &MonitorName) -> Id {
    Id {
        connector: connector.clone(),
        vendor: vendor.clone(),
        product: product.clone(),
        serial: serial.clone(),
    }
}

/// `None` if GNOME's answer does not make sense.
fn layout(state: &State) -> Option<Layout> {
    let (_, monitors, logical, properties) = state;
    let output = |name: &MonitorName| {
        let (_, modes, about) = monitors.iter().find(|(n, ..)| n == name)?;
        let mode = modes.iter().find(|m| flag(&m.6, "is-current"))?;
        let maybe = |name| number(about, name).map_or(-1, i64::from);
        Some(Output {
            id: id(name),
            mode: mode.0.clone(),
            underscanning: flag(about, "is-underscanning"),
            color_mode: maybe("color-mode"),
            rgb_range: maybe("rgb-range"),
        })
    };
    let areas = logical
        .iter()
        .map(|(x, y, scale, transform, primary, names, _)| {
            Some(Area {
                x: *x,
                y: *y,
                scale: *scale,
                transform: *transform,
                primary: *primary,
                outputs: names.iter().map(output).collect::<Option<_>>()?,
            })
        })
        .collect::<Option<_>>()?;
    Some(Layout {
        connected: monitors.iter().map(|(name, ..)| id(name)).collect(),
        areas,
        layout_mode: number(properties, "layout-mode").unwrap_or(0),
    })
}

/// The arguments of ApplyMonitorsConfig.
fn request(serial: u32, layout: &Layout, can_set_mode: bool) -> glib::Variant {
    let monitor = |o: &Output| -> NewMonitor {
        let mut about = Properties::new();
        if o.underscanning {
            about.insert("enable_underscanning".into(), true.to_variant());
        }
        for (name, value) in [("color-mode", o.color_mode), ("rgb-range", o.rgb_range)] {
            if let Ok(value) = u32::try_from(value) {
                about.insert(name.into(), value.to_variant());
            }
        }
        (o.id.connector.clone(), o.mode.clone(), about)
    };
    let areas: Vec<_> = layout
        .areas
        .iter()
        .map(|a| {
            let monitors: Vec<_> = a.outputs.iter().map(monitor).collect();
            (a.x, a.y, a.scale, a.transform, a.primary, monitors)
        })
        .collect();
    let mut properties = Properties::new();
    if can_set_mode {
        properties.insert("layout-mode".into(), layout.layout_mode.to_variant());
    }
    (serial, TEMPORARY, areas, properties).to_variant()
}

fn is(id: &Id, screen: ScreenId, test_name: &str) -> bool {
    // Only test builds can call another monitor the lower or main screen.
    if cfg!(debug_assertions)
        && let Ok(connector) = std::env::var(test_name)
    {
        return id.connector == connector;
    }
    id.vendor == screen.vendor && id.product == screen.product_text()
}

pub struct Displays {
    bus: gio::DBusConnection,
    keeper: RefCell<Keeper>,
    file: PathBuf,
    is_busy: Cell<bool>,
    again: Cell<bool>,
    corrections: Cell<u32>,
    corrected: RefCell<Vec<Id>>,
    quiet: RefCell<Option<glib::SourceId>>,
}

impl Displays {
    #[must_use]
    pub fn new(bus: &gio::DBusConnection, file: PathBuf) -> Rc<Self> {
        let keeper = Keeper::new(
            |id| is(id, LOWER, "INKDOCK_TEST_LOWER_SCREEN"),
            |id| is(id, MAIN, "INKDOCK_TEST_MAIN_SCREEN"),
            load(&file),
        );
        Rc::new(Self {
            bus: bus.clone(),
            keeper: RefCell::new(keeper),
            file,
            is_busy: Cell::new(false),
            again: Cell::new(false),
            corrections: Cell::new(0),
            corrected: RefCell::default(),
            quiet: RefCell::default(),
        })
    }

    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.is_busy.get()
    }

    /// Looks at the monitors now, and corrects them if needed.
    pub fn check(self: &Rc<Self>) {
        self.again.set(true);
        if self.is_busy.replace(true) {
            return;
        }
        let this = self.clone();
        glib::spawn_future_local(async move {
            while this.again.take() {
                if let Err(e) = this.correct().await {
                    eprintln!("monitor layout: {}", e.message());
                }
            }
            this.is_busy.set(false);
            this.wait_until_quiet();
        });
    }

    fn wait_until_quiet(self: &Rc<Self>) {
        let this = self.clone();
        let timer = glib::timeout_add_local_once(QUIET, move || {
            this.quiet.take();
            this.corrections.set(0);
            let is_new = this.keeper.borrow_mut().settled();
            if is_new && save(&this.file, this.keeper.borrow().known()).is_err() {
                eprintln!("monitor layout could not be remembered");
            }
        });
        if let Some(old) = self.quiet.replace(Some(timer)) {
            old.remove();
        }
    }

    async fn correct(&self) -> Result<(), glib::Error> {
        let state = self.call("GetCurrentState", None).await?;
        let state: State = state
            .get()
            .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::InvalidData, "unknown answer"))?;
        let Some(current) = layout(&state) else {
            // In the middle of a change. Another signal follows.
            return Ok(());
        };
        let wanted = self.keeper.borrow_mut().update(current.clone());
        let Some(wanted) = wanted else { return Ok(()) };
        if self.corrected.replace(current.connected.clone()) != current.connected {
            self.corrections.set(0);
        }
        self.corrections.set(self.corrections.get() + 1);
        if self.corrections.get() > MOST_CORRECTIONS {
            self.keeper.borrow_mut().failed(current);
            eprintln!("monitor layout: giving up, something else keeps changing it");
            return Ok(());
        }
        let can_set_mode = flag(&state.3, "supports-changing-layout-mode");
        let request = request(state.0, &wanted, can_set_mode);
        match self.call("ApplyMonitorsConfig", Some(&request)).await {
            Ok(_) => {
                println!("monitor layout kept");
                Ok(())
            }
            Err(e) if e.matches(gio::DBusError::AccessDenied) => {
                // The monitors changed again in between. Look again.
                self.again.set(true);
                Ok(())
            }
            Err(e) => {
                self.keeper.borrow_mut().failed(current);
                Err(e)
            }
        }
    }

    async fn call(
        &self,
        method: &str,
        arguments: Option<&glib::Variant>,
    ) -> Result<glib::Variant, glib::Error> {
        self.bus
            .call_future(
                Some(NAME),
                PATH,
                NAME,
                method,
                arguments,
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                10_000,
            )
            .await
    }
}

fn load(file: &Path) -> Vec<Layout> {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| {
            glib::Variant::parse(Some(&Vec::<Layout>::static_variant_type()), &text).ok()
        })
        .and_then(|v| v.get())
        .unwrap_or_default()
}

fn save(file: &Path, known: &[Layout]) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("new");
    std::fs::write(&new, known.to_variant().print(true))?;
    std::fs::rename(new, file)
}
