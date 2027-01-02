// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The row of buttons below the pages, pictures only. Each has its name when the
//! mouse or the pen is over it, while a finger holds it, and for screen readers.

use std::{cell::Cell, rc::Rc, time::Duration};

use gtk::{gdk, glib, graphene, prelude::*};
use ink_core::sketch::Color;

use crate::{
    palm::PalmGuard,
    pdf_icons::{Icon, paint},
    pdf_tools::{Tool, Tools},
    sketch_pad::choose,
};

/// Shown this long after the finger is gone.
const NAME_STAYS: Duration = Duration::from_millis(1200);

/// Each button: what it does in the window, its name, and its picture.
const BUTTONS: [(&str, &str, Icon); 10] = [
    ("add-signature", "Signature", Icon::Signature),
    ("pen", "Pen", Icon::Pen),
    ("pen-look", "Pen: color and width", Icon::Arrow),
    ("highlighter", "Highlighter", Icon::Highlighter),
    (
        "highlighter-look",
        "Highlighter: color and width",
        Icon::Arrow,
    ),
    ("erase", "Erase", Icon::Eraser),
    ("clear-page", "Clear page", Icon::ClearPage),
    ("undo", "Undo", Icon::Undo),
    ("redo", "Redo", Icon::Redo),
    ("save", "Save a copy", Icon::Save),
];

pub struct Bar {
    row: gtk::Box,
    buttons: Vec<(&'static str, gtk::Button)>,
}

impl Bar {
    pub fn new(guard: &Rc<PalmGuard>, tools: &Rc<Tools>, names: &Rc<Names>) -> Self {
        let row = gtk::Box::builder()
            .spacing(6)
            .css_classes(["toolbar", "pdf-bar"])
            .build();
        let mut buttons = Vec::new();
        for (action, name, icon) in BUTTONS {
            let button = picture(name, icon, tools);
            on_tap(&button, guard, names, action);
            // An arrow belongs to the button before it.
            if icon == Icon::Arrow
                && let Some(pair) = row.last_child().and_downcast::<gtk::Box>()
            {
                pair.append(&button);
            } else {
                let pair = gtk::Box::builder().css_classes(["linked"]).build();
                pair.append(&button);
                row.append(&pair);
            }
            if action == "save" {
                // At the other end, if there is room.
                if let Some(pair) = button.parent() {
                    pair.set_hexpand(true);
                    pair.set_halign(gtk::Align::End);
                }
            }
            buttons.push((action, button));
        }
        Self { row, buttons }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.row
    }

    pub fn button(&self, action: &str) -> Option<&gtk::Button> {
        self.buttons
            .iter()
            .find(|(a, _)| *a == action)
            .map(|(_, b)| b)
    }

    /// Shows which of the tools is on.
    pub fn show_on(&self, action: &str, is_on: bool) {
        if let Some(button) = self.button(action) {
            choose(button, is_on);
        }
    }

    /// The colors have changed.
    pub fn redraw(&self) {
        for (_, button) in &self.buttons {
            if let Some(picture) = button.child() {
                picture.queue_draw();
            }
        }
    }
}

/// A button with a picture instead of words.
pub fn picture(name: &str, icon: Icon, tools: &Rc<Tools>) -> gtk::Button {
    let area = gtk::DrawingArea::new();
    area.set_can_target(false);
    let tools = tools.clone();
    area.set_draw_func(move |area, cr, w, h| {
        let color = match icon {
            Icon::Pen => tools.look(Tool::Pen).color,
            Icon::Highlighter => tools.look(Tool::Highlighter).color,
            _ => Color(0, 0, 0),
        };
        // Drawing errors are not worth a crash.
        let _ = paint(cr, (w.into(), h.into()), icon, &area.color(), color);
    });
    let button = gtk::Button::builder()
        .child(&area)
        .name(name)
        .tooltip_text(name)
        // Keeps the space bar from pressing a button by accident.
        .focus_on_click(false)
        .css_classes(["picture"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(name)]);
    button
}

/// Activates an action of the window on a tap, unless a palm did it.
///
/// The press belongs to the button at once. Otherwise the top bar of a window
/// would take it as soon as it slides a little, to move the window. Holding the
/// button shows its name and does nothing else.
pub fn on_tap(
    button: &gtk::Button,
    guard: &Rc<PalmGuard>,
    names: &Rc<Names>,
    action: &'static str,
) {
    let is_held = Rc::new(Cell::new(false));
    let hold = gtk::GestureLongPress::builder()
        .touch_only(true)
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    hold.connect_pressed({
        let (is_held, names, button) = (is_held.clone(), names.clone(), button.downgrade());
        move |_, _, _| {
            if let Some(button) = button.upgrade() {
                is_held.set(true);
                names.show(&button);
            }
        }
    });
    hold.connect_end({
        let (is_held, names) = (is_held.clone(), names.clone());
        move |_, _| {
            names.hide_soon();
            // After the click, if there is one. Without it the next key would
            // be lost.
            let is_held = is_held.clone();
            glib::idle_add_local_once(move || is_held.set(false));
        }
    });
    // Only gestures of one button can be a group.
    button.add_controller(hold.clone());
    for click in button
        .observe_controllers()
        .iter::<glib::Object>()
        .flatten()
        .filter_map(|c| c.downcast::<gtk::GestureClick>().ok())
        .filter(|c| c.button() == gdk::BUTTON_PRIMARY)
    {
        let is_held = is_held.clone();
        click.connect_pressed(move |g, _, _, _| {
            is_held.set(false);
            g.set_state(gtk::EventSequenceState::Claimed);
        });
        // Or the claim would end the other one.
        hold.group_with(&click);
    }
    let guard = guard.clone();
    button.connect_clicked(move |button| {
        if !is_held.take() && guard.accepts_click(glib::monotonic_time()) {
            // It is only missing while the window is closed.
            let _ = button.activate_action(&format!("win.{action}"), None);
        }
    });
}

/// Shows the name of a button over the pages while a finger holds it.
pub struct Names {
    label: gtk::Label,
    shown: Cell<u32>,
}

impl Names {
    /// The label has to go into `over`.
    pub fn new(over: &gtk::Overlay) -> Rc<Self> {
        let label = gtk::Label::builder()
            .css_classes(["button-name", "osd"])
            .halign(gtk::Align::Start)
            .can_target(false)
            .visible(false)
            .build();
        over.add_overlay(&label);
        Rc::new(Self {
            label,
            shown: Cell::default(),
        })
    }

    fn show(&self, button: &gtk::Button) {
        let Some(over) = self.label.parent() else {
            return;
        };
        let middle = graphene::Point::new(button.width() as f32 / 2.0, 0.0);
        let Some(at) = button.compute_point(&over, &middle) else {
            return;
        };
        self.label.set_label(&button.widget_name());
        self.label.set_visible(true);
        self.shown.set(self.shown.get().wrapping_add(1));
        // What is measured has the margin from last time in it.
        self.label.set_margin_start(0);
        let (_, width, ..) = self.label.measure(gtk::Orientation::Horizontal, -1);
        let most = (over.width() - width - 6).max(6);
        self.label
            .set_margin_start((at.x() as i32 - width / 2).clamp(6, most));
        let is_below = at.y() > 0.0;
        self.label.set_valign(if is_below {
            gtk::Align::End
        } else {
            gtk::Align::Start
        });
        self.label.set_margin_top(6);
        self.label.set_margin_bottom(6);
    }

    fn hide_soon(self: &Rc<Self>) {
        let (weak, now) = (Rc::downgrade(self), self.shown.get());
        glib::timeout_add_local_once(NAME_STAYS, move || {
            if let Some(names) = weak.upgrade()
                && names.shown.get() == now
            {
                names.label.set_visible(false);
            }
        });
    }
}
