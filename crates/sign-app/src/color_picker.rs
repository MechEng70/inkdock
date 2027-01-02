// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The color picker of the sketch pad. It lies over the tool buttons while it is
//! open, inside the same window. So it works on both screens, takes the focus
//! from nothing, and the sketch stays in view.

use std::{cell::Cell, f64::consts::TAU, rc::Rc};

use gtk::{cairo, gdk, glib, prelude::*};
use ink_core::sketch::Color;

use crate::{
    colors::Hsv,
    palm::PalmGuard,
    sketch_pad::{BUTTON, plain},
    tool_window::{KeepSize, on_click},
};

/// Least size of the field for saturation and brightness, in millimetres.
const FIELD: (f64, f64) = (30.0, 18.0);

/// What a finger, pen or mouse sets by dragging.
#[derive(Clone, Copy)]
enum Part {
    Field,
    Hue,
}

pub struct Picker {
    panel: gtk::Box,
    field: gtk::DrawingArea,
    hue: gtk::DrawingArea,
    sample: gtk::DrawingArea,
    done: gtk::Button,
    /// The custom color that gets another one. Nothing if one is added.
    old: Cell<Option<Color>>,
    at: Cell<Hsv>,
    /// The color itself, so that one that is only looked at stays exact.
    color: Cell<Color>,
}

impl Picker {
    /// `choose` gets the color to change, if it is not a new one, and the color the
    /// person has decided for.
    pub fn new(
        sizes: &dyn KeepSize,
        guard: &Rc<PalmGuard>,
        choose: impl Fn(Option<Color>, Color) + 'static,
    ) -> Rc<Self> {
        let panel = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .margin_start(6)
            .css_classes(["color-picker"])
            .visible(false)
            .build();
        let row = || gtk::Box::builder().homogeneous(true).spacing(4).build();
        let area = |name: &str, label: &str| {
            let area = gtk::DrawingArea::builder().name(name).build();
            area.update_property(&[gtk::accessible::Property::Label(label)]);
            area
        };

        let field = area("color-field", "Saturation and brightness");
        field.set_vexpand(true);
        sizes.keep(field.upcast_ref(), FIELD, 0);
        let hue = area("color-hue", "Hue");
        sizes.keep(hue.upcast_ref(), (FIELD.0, BUTTON), 44);
        let sample = area("color-sample", "New color");
        let (cancel, done) = (plain("Cancel"), plain("Add"));
        done.add_css_class("suggested-action");
        let bottom = row();
        bottom.append(&sample);
        for button in [&cancel, &done] {
            sizes.keep(button.upcast_ref(), (BUTTON, BUTTON), 44);
            bottom.append(button);
        }
        panel.append(&field);
        panel.append(&hue);
        panel.append(&bottom);

        let picker = Rc::new(Self {
            panel,
            field,
            hue,
            sample,
            done,
            old: Cell::default(),
            at: Cell::default(),
            color: Cell::new(Color(0, 0, 0)),
        });
        picker.connect(guard, &cancel, choose);
        picker
    }

    fn connect(
        self: &Rc<Self>,
        guard: &Rc<PalmGuard>,
        cancel: &gtk::Button,
        choose: impl Fn(Option<Color>, Color) + 'static,
    ) {
        // The panel's own parts must not keep the picker alive.
        let weak = Rc::downgrade(self);
        let paint = |area: &gtk::DrawingArea, how: fn(&Self, &cairo::Context, f64, f64)| {
            let weak = weak.clone();
            area.set_draw_func(move |_, cr, w, h| {
                if let Some(picker) = weak.upgrade() {
                    how(&picker, cr, f64::from(w), f64::from(h));
                }
            });
        };
        // Drawing errors are not worth a crash.
        paint(&self.field, |p, cr, w, h| {
            let _ = paint_field(cr, w, h, p.at.get());
        });
        paint(&self.hue, |p, cr, w, h| {
            let _ = paint_hue(cr, w, h, p.at.get().hue);
        });
        paint(&self.sample, |p, cr, w, h| {
            set_color(cr, p.color.get());
            cr.rectangle(0.0, 0.0, w, h);
            let _ = cr.fill();
        });
        self.follow(guard, &self.field, Part::Field);
        self.follow(guard, &self.hue, Part::Hue);

        on_click(cancel, guard, {
            let weak = weak.clone();
            move || {
                if let Some(picker) = weak.upgrade() {
                    picker.close();
                }
            }
        });
        on_click(&self.done, guard, move || {
            if let Some(picker) = weak.upgrade() {
                picker.close();
                choose(picker.old.get(), picker.color.get());
            }
        });
    }

    /// Sets a part of the color for as long as something is held on `area`.
    fn follow(self: &Rc<Self>, guard: &Rc<PalmGuard>, area: &gtk::DrawingArea, part: Part) {
        let drag = gtk::GestureDrag::new();
        drag.set_button(gdk::BUTTON_PRIMARY);
        let weak = Rc::downgrade(self);
        drag.connect_drag_begin({
            let (guard, weak) = (guard.clone(), weak.clone());
            move |g, x, y| {
                let is_touch = g
                    .current_event()
                    .is_some_and(|e| e.event_type() == gdk::EventType::TouchBegin);
                // A resting palm must not change the color.
                if is_touch && guard.pen_active(glib::monotonic_time()) {
                    g.set_state(gtk::EventSequenceState::Denied);
                    return;
                }
                g.set_state(gtk::EventSequenceState::Claimed);
                if let Some(picker) = weak.upgrade() {
                    picker.set(part, x, y);
                }
            }
        });
        drag.connect_drag_update(move |g, dx, dy| {
            if let (Some(picker), Some((x, y))) = (weak.upgrade(), g.start_point()) {
                picker.set(part, x + dx, y + dy);
            }
        });
        area.add_controller(drag);
    }

    fn set(&self, part: Part, x: f64, y: f64) {
        let area = match part {
            Part::Field => &self.field,
            Part::Hue => &self.hue,
        };
        let share = |v: f64, all: i32| (v / f64::from(all.max(1))).clamp(0.0, 1.0);
        let (x, y) = (share(x, area.width()), share(y, area.height()));
        let mut at = self.at.get();
        match part {
            Part::Field => (at.saturation, at.value) = (x, 1.0 - y),
            Part::Hue => at.hue = x,
        }
        self.at.set(at);
        self.color.set(at.color());
        self.draw();
    }

    fn draw(&self) {
        for area in [&self.field, &self.hue, &self.sample] {
            area.queue_draw();
        }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.panel
    }

    pub fn is_open(&self) -> bool {
        self.panel.is_visible()
    }

    pub fn close(&self) {
        self.panel.set_visible(false);
    }

    /// Opens at `color`, to add one or to change `old`.
    pub fn open(&self, color: Color, old: Option<Color>) {
        self.color.set(color);
        self.at.set(Hsv::of(color, self.at.get().hue));
        self.old.set(old);
        self.done
            .set_label(if old.is_some() { "Change" } else { "Add" });
        self.draw();
        self.panel.set_visible(true);
    }
}

pub fn set_color(cr: &cairo::Context, Color(r, g, b): Color) {
    let part = |v: u8| f64::from(v) / 255.0;
    cr.set_source_rgb(part(r), part(g), part(b));
}

/// The colored dot of a button.
pub fn paint_dot(cr: &cairo::Context, w: f64, h: f64, color: Color) {
    set_color(cr, color);
    cr.arc(w / 2.0, h / 2.0, radius(w, h), 0.0, TAU);
    let _ = cr.fill();
}

fn radius(w: f64, h: f64) -> f64 {
    (w.min(h) / 2.0).min(14.0)
}

/// The edge of a dot.
pub fn outline(cr: &cairo::Context, w: f64, h: f64) {
    cr.set_source_rgb(0.45, 0.45, 0.5);
    cr.set_line_width(1.0);
    cr.arc(w / 2.0, h / 2.0, radius(w, h) - 0.5, 0.0, TAU);
    let _ = cr.stroke();
}

fn pure(hue: f64) -> Color {
    Hsv {
        hue,
        saturation: 1.0,
        value: 1.0,
    }
    .color()
}

fn paint_field(cr: &cairo::Context, w: f64, h: f64, at: Hsv) -> Result<(), cairo::Error> {
    let Color(r, g, b) = pure(at.hue);
    let part = |v: u8| f64::from(v) / 255.0;
    let across = cairo::LinearGradient::new(0.0, 0.0, w, 0.0);
    across.add_color_stop_rgb(0.0, 1.0, 1.0, 1.0);
    across.add_color_stop_rgb(1.0, part(r), part(g), part(b));
    let down = cairo::LinearGradient::new(0.0, 0.0, 0.0, h);
    down.add_color_stop_rgba(0.0, 0.0, 0.0, 0.0, 0.0);
    down.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, 1.0);
    for shade in [across, down] {
        cr.set_source(&shade)?;
        cr.paint()?;
    }
    mark(cr, |cr| {
        let (x, y) = (at.saturation * w, (1.0 - at.value) * h);
        cr.arc(x, y, 9.0, 0.0, TAU);
    })
}

fn paint_hue(cr: &cairo::Context, w: f64, h: f64, hue: f64) -> Result<(), cairo::Error> {
    let all = cairo::LinearGradient::new(0.0, 0.0, w, 0.0);
    for i in 0..=6 {
        let at = f64::from(i) / 6.0;
        let Color(r, g, b) = pure(at);
        let part = |v: u8| f64::from(v) / 255.0;
        all.add_color_stop_rgb(at, part(r), part(g), part(b));
    }
    cr.set_source(&all)?;
    cr.paint()?;
    mark(cr, |cr| {
        let x = (hue * w).clamp(4.0, (w - 4.0).max(4.0));
        cr.rectangle(x - 4.0, 2.0, 8.0, h - 4.0);
    })
}

/// White with a dark edge, so that it shows on every color.
fn mark(cr: &cairo::Context, shape: impl Fn(&cairo::Context)) -> Result<(), cairo::Error> {
    for (width, shade) in [(5.0, 0.1), (2.5, 1.0)] {
        cr.set_source_rgb(shade, shade, shade);
        cr.set_line_width(width);
        shape(cr);
        cr.stroke()?;
    }
    Ok(())
}
