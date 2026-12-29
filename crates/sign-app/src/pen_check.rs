// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! A quick look at what the pen reports: its tip, eraser end and side button.

use std::cell::Cell;

use gtk::{gdk, pango, prelude::*};

use crate::pen;

/// One thing the pen may report, and what the sketch pad does with it.
#[derive(Clone, Copy)]
enum Signal {
    Tip,
    Eraser,
    Side,
}

const SIGNALS: [(Signal, &str, &str); 3] = [
    (Signal::Tip, "Tip", "draws"),
    (Signal::Eraser, "Eraser", "removes whole lines"),
    (
        Signal::Side,
        "Side button",
        "removes whole lines while you hold it and draw",
    ),
];

pub struct PenCheck {
    panel: gtk::Box,
    pressure: gtk::LevelBar,
    rows: [(gtk::Label, Cell<bool>); 3],
}

impl PenCheck {
    pub fn new() -> Self {
        let panel = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(10)
            .css_classes(["pen-check"])
            .visible(false)
            .build();
        let label = |text: &str| {
            gtk::Label::builder()
                .label(text)
                .xalign(0.0)
                .wrap(true)
                .wrap_mode(pango::WrapMode::WordChar)
                .build()
        };
        panel.append(&label(
            "Touch here with the tip, then with the other end. Then hold each button on the \
             pen and touch again. Tap Check pen when you are done.",
        ));
        let rows = SIGNALS.map(|_| (label(""), Cell::new(false)));
        for (row, _) in &rows {
            panel.append(row);
        }
        panel.append(&label("Pressure"));
        let pressure = gtk::LevelBar::new();
        pressure.set_widget_name("pressure");
        panel.append(&pressure);
        let check = Self {
            panel,
            pressure,
            rows,
        };
        check.reset();
        check
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.panel
    }

    pub fn is_open(&self) -> bool {
        self.panel.is_visible()
    }

    pub fn toggle(&self) {
        self.reset();
        self.panel.set_visible(!self.is_open());
    }

    fn reset(&self) {
        self.pressure.set_value(0.0);
        for (i, (_, seen)) in self.rows.iter().enumerate() {
            seen.set(false);
            self.show(i);
        }
    }

    fn show(&self, i: usize) {
        let (_, name, does) = SIGNALS[i];
        let (row, seen) = &self.rows[i];
        row.set_label(&if seen.get() {
            format!("\u{2713} {name}: works, {does}")
        } else {
            format!("\u{2013} {name}: not seen yet")
        });
    }

    /// Looks at any event in the window.
    pub fn look(&self, event: &gdk::Event) {
        if !self.is_open() {
            return;
        }
        let Some(tool) = event.device_tool() else {
            return;
        };
        let is_eraser = tool.tool_type() == gdk::DeviceToolType::Eraser;
        let pressure = event.axis(gdk::AxisUse::Pressure).unwrap_or(0.0);
        let is_side = pen::has_side_button(event.modifier_state())
            || event
                .downcast_ref::<gdk::ButtonEvent>()
                .is_some_and(|b| b.button() != gdk::BUTTON_PRIMARY);
        self.saw(is_eraser, is_side, pressure);
    }

    fn saw(&self, is_eraser: bool, is_side: bool, pressure: f64) {
        self.pressure.set_value(pressure.clamp(0.0, 1.0));
        for (i, (signal, _, _)) in SIGNALS.iter().enumerate() {
            let is_seen = match signal {
                Signal::Tip => !is_eraser && !is_side && pressure > 0.0,
                Signal::Eraser => is_eraser,
                Signal::Side => is_side,
            };
            if is_seen && !self.rows[i].1.replace(true) {
                self.show(i);
            }
        }
    }
}
