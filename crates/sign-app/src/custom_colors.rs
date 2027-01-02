// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The person's own colors beside the tools of the sketch pad: a place for each,
//! the button that adds one, and what holding a color opens. It shows and
//! reports, the sketch pad decides.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::{gdk, gio, glib, prelude::*};
use ink_core::sketch::Color;

use crate::{
    color_picker::{outline, paint_dot, set_color},
    colors::{Custom, PLACES, hex},
    palm::PalmGuard,
    sketch_pad::{BUTTON, choose, drawn, plain, signed},
    tool_window::{KeepSize, on_click},
};

/// How long a color is held to change it, in milliseconds.
const HOLD: f64 = 700.0;
const HINT: &str = "Hold a color to change it";

/// What the person wants.
#[derive(Clone, Copy)]
pub enum Wish {
    Use(Color),
    Add,
    /// The menu for a color. It is open already.
    Hold,
    Change(Color),
    Delete(Color),
}

struct Place {
    button: gtk::Button,
    color: Rc<Cell<Option<Color>>>,
}

pub struct CustomColors {
    block: gtk::Box,
    places: Vec<Place>,
    hint: gtk::Label,
    /// Lies over all tools.
    menu: gtk::Box,
    sample: gtk::DrawingArea,
    change: gtk::Button,
    held: Cell<Color>,
    /// Gets the keyboard back, if that has opened the menu.
    from: RefCell<Option<gtk::Button>>,
    list: RefCell<Custom>,
    watch: RefCell<Option<gio::FileMonitor>>,
}

impl CustomColors {
    /// With `columns` places beside each other.
    pub fn new(
        sizes: &dyn KeepSize,
        columns: usize,
        guard: &Rc<PalmGuard>,
        wish: impl Fn(Wish) + 'static,
    ) -> Rc<Self> {
        let column = |name: &str| {
            gtk::Box::builder()
                .name(name)
                .orientation(gtk::Orientation::Vertical)
                .spacing(4)
                .margin_start(6)
                .build()
        };
        // Its rows are as high as those of the tools beside it.
        let block = column("custom-colors");
        block.set_homogeneous(true);
        let places: Vec<_> = (0..PLACES)
            .map(|i| {
                let color = Rc::new(Cell::new(None));
                let button = drawn(&format!("Custom color {}", i + 1), {
                    let color = color.clone();
                    move |cr, w, h| {
                        if let Some(color) = color.get() {
                            paint_dot(cr, w, h, color);
                        } else {
                            // An empty circle for a place that is free.
                            cr.set_dash(&[3.0, 3.0], 0.0);
                        }
                        // White would not be seen on the button without it.
                        outline(cr, w, h);
                    }
                });
                sizes.keep(button.upcast_ref(), (BUTTON, BUTTON), 44);
                Place { button, color }
            })
            .collect();
        let row = || gtk::Box::builder().homogeneous(true).spacing(4).build();
        for some in places.chunks(columns) {
            let row = row();
            for place in some {
                row.append(&place.button);
            }
            block.append(&row);
        }
        let add = signed("+ Add color", "Add color");
        add.set_tooltip_text(Some("Add a color of your own"));
        sizes.keep(add.upcast_ref(), (BUTTON, BUTTON), 44);
        block.append(&add);
        let hint = gtk::Label::builder()
            .label(HINT)
            .wrap(true)
            .justify(gtk::Justification::Center)
            // Only as wide as the buttons above it.
            .width_chars(1)
            .max_width_chars(1)
            .css_classes(["color-hint"])
            .build();
        block.append(&hint);

        let menu = column("color-menu");
        menu.add_css_class("color-picker");
        menu.set_visible(false);
        let sample = gtk::DrawingArea::builder()
            .name("color-held")
            .vexpand(true)
            .build();
        menu.append(&sample);
        let [change, delete, cancel] = ["Change", "Delete", "Cancel"].map(plain);
        for button in [&change, &delete, &cancel] {
            sizes.keep(button.upcast_ref(), (BUTTON, BUTTON), 44);
            menu.append(button);
        }

        let custom = Rc::new(Self {
            block,
            places,
            hint,
            menu,
            sample,
            change,
            held: Cell::new(Color(0, 0, 0)),
            from: RefCell::default(),
            list: RefCell::new(Custom::load()),
            watch: RefCell::default(),
        });
        custom.connect(guard, &add, &delete, &cancel, &Rc::new(wish));
        custom
    }

    fn connect(
        self: &Rc<Self>,
        guard: &Rc<PalmGuard>,
        add: &gtk::Button,
        delete: &gtk::Button,
        cancel: &gtk::Button,
        wish: &Rc<impl Fn(Wish) + 'static>,
    ) {
        // The parts must not keep this alive.
        let weak = Rc::downgrade(self);
        self.sample.set_draw_func({
            let weak = weak.clone();
            move |_, cr, w, h| {
                if let Some(custom) = weak.upgrade() {
                    set_color(cr, custom.held.get());
                    cr.rectangle(0.0, 0.0, f64::from(w), f64::from(h));
                    // Drawing errors are not worth a crash.
                    let _ = cr.fill();
                }
            }
        });
        for Place { button, color } in &self.places {
            on_click(button, guard, {
                let (color, wish) = (color.clone(), wish.clone());
                move || {
                    if let Some(color) = color.get() {
                        wish(Wish::Use(color));
                    }
                }
            });
            on_hold(button, guard, {
                let (weak, color, wish) = (weak.clone(), color.clone(), wish.clone());
                let button = button.downgrade();
                move |is_by_key| {
                    if let (Some(custom), Some(color)) = (weak.upgrade(), color.get()) {
                        custom.from.replace(button.upgrade().filter(|_| is_by_key));
                        custom.open_menu(color, is_by_key);
                        wish(Wish::Hold);
                    }
                }
            });
        }
        on_click(add, guard, {
            let wish = wish.clone();
            move || wish(Wish::Add)
        });
        for (button, what) in [
            (&self.change, Some(Wish::Change as fn(Color) -> Wish)),
            (delete, Some(Wish::Delete)),
            (cancel, None),
        ] {
            let (weak, wish) = (weak.clone(), wish.clone());
            on_click(button, guard, move || {
                if let Some(custom) = weak.upgrade() {
                    custom.close_menu();
                    if let Some(what) = what {
                        wish(what(custom.held.get()));
                    }
                }
            });
        }
    }

    fn open_menu(&self, color: Color, is_by_key: bool) {
        self.held.set(color);
        self.sample
            .update_property(&[gtk::accessible::Property::Label(&hex(color))]);
        self.sample.queue_draw();
        self.menu.set_visible(true);
        // Otherwise the space bar could press it by accident.
        if is_by_key {
            self.change.grab_focus();
        }
    }

    pub fn close_menu(&self) {
        self.menu.set_visible(false);
        if let Some(button) = self.from.take() {
            button.grab_focus();
        }
    }

    pub fn is_menu_open(&self) -> bool {
        self.menu.is_visible()
    }

    pub const fn block(&self) -> &gtk::Box {
        &self.block
    }

    pub const fn menu(&self) -> &gtk::Box {
        &self.menu
    }

    /// Runs `run` whenever Markup has written the list.
    pub fn watch(&self, run: impl Fn() + 'static) {
        self.watch.replace(self.list.borrow().watch(run));
    }

    /// Something with the list. Call `show` after it.
    pub fn with<T>(&self, run: impl FnOnce(&mut Custom) -> T) -> T {
        let mut list = self.list.borrow_mut();
        let result = run(&mut list);
        drop(list);
        result
    }

    /// `in_use` is the color the pen has, if it draws.
    pub fn show(&self, in_use: Option<Color>) {
        let list = self.list.borrow();
        for (i, Place { button, color }) in self.places.iter().enumerate() {
            let now = list.colors().get(i).copied();
            choose(button, now.is_some() && now == in_use);
            if button.get_sensitive() == now.is_some() && color.replace(now) == now {
                continue;
            }
            color.set(now);
            button.set_sensitive(now.is_some());
            let (name, tip) = now.map_or_else(
                || ("No color yet".to_owned(), None),
                |c| {
                    let name = format!("Custom color {}, {}", i + 1, hex(c));
                    let tip = format!("{}\nHold to change or delete it", hex(c));
                    (name, Some(tip))
                },
            );
            button.set_tooltip_text(tip.as_deref());
            button.update_property(&[
                gtk::accessible::Property::Label(&name),
                gtk::accessible::Property::Description(if now.is_some() { HINT } else { "" }),
            ]);
            if let Some(picture) = button.child() {
                picture.queue_draw();
            }
        }
        // It keeps its room, so that nothing moves.
        self.hint
            .set_opacity(if list.colors().is_empty() { 0.0 } else { 1.0 });
    }
}

/// Runs `run` if the button is held, with a finger, the pen or the mouse, and for
/// the right button and the menu key too. It gets whether that was a key. A hold is
/// no click.
fn on_hold(button: &gtk::Button, guard: &Rc<PalmGuard>, run: impl Fn(bool) + 'static) {
    let run = Rc::new(run);
    let usual = f64::from(button.settings().gtk_long_press_time().max(1));
    let hold = gtk::GestureLongPress::builder()
        .button(gdk::BUTTON_PRIMARY)
        .delay_factor(HOLD / usual)
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    // What holds it. Something else can touch the window meanwhile.
    let is_touch = Rc::new(Cell::new(false));
    hold.connect_begin({
        let is_touch = is_touch.clone();
        move |hold, _| {
            is_touch.set(
                hold.current_event()
                    .is_some_and(|e| e.event_type() == gdk::EventType::TouchBegin),
            );
        }
    });
    hold.connect_pressed({
        let (guard, run) = (guard.clone(), run.clone());
        move |hold, _, _| {
            // A resting palm holds nothing.
            if !(is_touch.get() && guard.pen_active(glib::monotonic_time())) {
                hold.set_state(gtk::EventSequenceState::Claimed);
                run(false);
            }
        }
    });
    button.add_controller(hold);
    let right = gtk::GestureClick::builder()
        .button(gdk::BUTTON_SECONDARY)
        .build();
    right.connect_pressed({
        let run = run.clone();
        move |right, _, _, _| {
            right.set_state(gtk::EventSequenceState::Claimed);
            run(false);
        }
    });
    button.add_controller(right);
    let keys = gtk::ShortcutController::new();
    keys.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string("Menu|<Shift>F10"),
        Some(gtk::CallbackAction::new(move |_, _| {
            run(true);
            glib::Propagation::Stop
        })),
    ));
    button.add_controller(keys);
}
