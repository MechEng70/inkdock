// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the arrows beside the pen and the highlighter open: colors, the person's
//! own colors, and widths. It lies over the pages inside the same window, so it
//! takes the focus from nothing. A tap beside it closes it and does nothing else.

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use gtk::{cairo, prelude::*};
use ink_core::sketch::Color;

use crate::{
    color_picker::{Picker, outline, paint_dot, set_color},
    colors::{Custom, Outcome},
    custom_colors::{CustomColors, Wish},
    palm::PalmGuard,
    pdf_tools::{BAR_WIDTHS, Look, Tool, Tools, WIDTHS, quick_colors},
    sketch_pad::{ALL_USED, choose, drawn},
    tool_window::{KeepSize, on_click},
};

/// Places for own colors beside each other.
const COLUMNS: usize = 4;
const TOOLS: [Tool; 2] = [Tool::Pen, Tool::Highlighter];

/// Pixels in a millimetre. The window follows the size of GNOME's text, not that
/// of the screen.
struct Plain;

impl KeepSize for Plain {
    fn keep(&self, widget: &gtk::Widget, (width, height): (f64, f64), least: i32) {
        let real = |mm: f64| ((mm * 5.0) as i32).max(least);
        widget.set_size_request(real(width), real(height));
    }
}

/// The buttons that only one of the tools has.
struct Choices {
    tool: Tool,
    rows: gtk::Box,
    colors: Vec<(Color, gtk::Button)>,
    widths: Vec<gtk::Button>,
}

type Listener<T> = RefCell<Option<Box<dyn Fn(T)>>>;

pub struct Panel {
    root: gtk::Overlay,
    /// Lies over the pages, below the panel.
    shield: gtk::Box,
    choices: Vec<Choices>,
    custom: Rc<CustomColors>,
    picker: Rc<Picker>,
    tools: Rc<Tools>,
    tool: Cell<Tool>,
    changed: Listener<Option<Tool>>,
    message: Listener<adw::Toast>,
}

impl Panel {
    /// Puts itself into `over`, which has to have the pages.
    pub fn new(over: &gtk::Overlay, guard: &Rc<PalmGuard>, tools: &Rc<Tools>) -> Rc<Self> {
        let this = Rc::new_cyclic(|weak: &Weak<Self>| {
            let column = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(6)
                .build();
            let choices: Vec<_> = TOOLS
                .into_iter()
                .map(|tool| make_choices(tool, guard, weak))
                .collect();
            choices.iter().for_each(|c| column.append(&c.rows));
            let custom = CustomColors::new(&Plain, COLUMNS, guard, {
                let weak = weak.clone();
                move |wish| {
                    if let Some(panel) = weak.upgrade() {
                        panel.grant(wish);
                    }
                }
            });
            custom.block().set_margin_start(0);
            column.append(custom.block());
            let picker = Picker::new(&Plain, guard, {
                let weak = weak.clone();
                move |old, color| {
                    if let Some(panel) = weak.upgrade() {
                        panel.picked(old, color);
                    }
                }
            });
            let root = gtk::Overlay::builder()
                .name("pdf-panel")
                .child(&column)
                .css_classes(["pdf-panel"])
                .halign(gtk::Align::Start)
                .valign(gtk::Align::End)
                .visible(false)
                .build();
            for over in [picker.widget(), custom.menu()] {
                over.set_margin_start(0);
                root.add_overlay(over);
                // The keyboard must not reach the buttons below it.
                over.bind_property("visible", &column, "sensitive")
                    .invert_boolean()
                    .build();
            }
            Self {
                root,
                shield: gtk::Box::builder().visible(false).build(),
                choices,
                custom,
                picker,
                tools: tools.clone(),
                tool: Cell::new(Tool::Pen),
                changed: RefCell::default(),
                message: RefCell::default(),
            }
        });
        over.add_overlay(&this.shield);
        over.add_overlay(&this.root);
        this.close_beside();
        let weak = Rc::downgrade(&this);
        // Markup or the sketch pad has changed the colors.
        this.custom.watch(move || {
            if let Some(panel) = weak.upgrade() {
                panel.with_custom(Custom::look_again);
            }
        });
        this.show_state();
        this
    }

    fn close_beside(self: &Rc<Self>) {
        // All buttons, and every kind of device. The whole press belongs to it, so
        // the page below gets no line.
        let press = gtk::GestureDrag::builder()
            .button(0)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        press.connect_drag_begin(|g, _, _| {
            g.set_state(gtk::EventSequenceState::Claimed);
        });
        let weak = Rc::downgrade(self);
        press.connect_end(move |_, _| {
            if let Some(panel) = weak.upgrade() {
                panel.close();
            }
        });
        self.shield.add_controller(press);
    }

    /// Called when a color or a width was chosen for a tool, and with `None` when
    /// colors only look different.
    pub fn connect_changed(&self, run: impl Fn(Option<Tool>) + 'static) {
        self.changed.replace(Some(Box::new(run)));
    }

    /// Called with something to tell the person.
    pub fn connect_message(&self, run: impl Fn(adw::Toast) + 'static) {
        self.message.replace(Some(Box::new(run)));
    }

    pub fn widget(&self) -> &gtk::Overlay {
        &self.root
    }

    pub fn is_open(&self) -> bool {
        self.root.is_visible()
    }

    pub fn close(&self) {
        self.picker.close();
        self.custom.close_menu();
        self.root.set_visible(false);
        self.shield.set_visible(false);
    }

    /// Opens it for a tool, above `button`. Closes it if that is open already.
    pub fn toggle(&self, tool: Tool, button: &gtk::Button) {
        let was_open = self.is_open() && self.tool.get() == tool;
        self.close();
        if was_open {
            return;
        }
        self.tool.set(tool);
        self.show_state();
        self.shield.set_visible(true);
        self.root.set_visible(true);
        let Some(over) = self.root.parent() else {
            return;
        };
        let corner = gtk::graphene::Point::new(0.0, 0.0);
        let at = button.compute_point(&over, &corner).map_or(0.0, |p| p.x());
        // What is measured has the margin from last time in it.
        self.root.set_margin_start(0);
        let (_, width, ..) = self.root.measure(gtk::Orientation::Horizontal, -1);
        self.root
            .set_margin_start((at as i32 - width / 2).clamp(0, (over.width() - width).max(0)));
    }

    /// Makes the buttons show what is in use.
    fn show_state(&self) {
        let tool = self.tool.get();
        let Look { color, width } = self.tools.look(tool);
        for c in &self.choices {
            c.rows.set_visible(c.tool == tool);
            for (quick, button) in &c.colors {
                choose(button, *quick == color);
            }
            for (i, button) in c.widths.iter().enumerate() {
                choose(button, i == width);
                if let Some(picture) = button.child() {
                    picture.queue_draw();
                }
            }
        }
        self.custom.show(Some(color));
    }

    fn notify(&self, chosen: Option<Tool>) {
        self.show_state();
        if let Some(run) = self.changed.borrow().as_ref() {
            run(chosen);
        }
    }

    fn use_color(&self, color: Color) {
        self.tools.set_color(self.tool.get(), color);
        self.notify(Some(self.tool.get()));
    }

    fn use_width(&self, width: usize) {
        self.tools.set_width(self.tool.get(), width);
        self.notify(Some(self.tool.get()));
    }

    fn tell(&self, toast: adw::Toast) {
        if let Some(run) = self.message.borrow().as_ref() {
            run(toast);
        }
    }

    fn say(&self, text: &str) {
        self.tell(adw::Toast::builder().title(text).timeout(6).build());
    }

    /// What was chosen among the own colors.
    fn grant(self: &Rc<Self>, wish: Wish) {
        match wish {
            Wish::Use(color) => self.use_color(color),
            Wish::Add => {
                let is_full = self.with_custom(|list| {
                    list.look_again();
                    list.is_full()
                });
                if is_full {
                    self.say(ALL_USED);
                } else {
                    self.picker
                        .open(self.tools.look(self.tool.get()).color, None);
                }
            }
            Wish::Hold => {}
            Wish::Change(color) => self.picker.open(color, Some(color)),
            Wish::Delete(color) => self.delete_color(color),
        }
    }

    /// The picker has a color, a new one or one in the place of `old`.
    fn picked(&self, old: Option<Color>, color: Color) {
        let outcome = if self.is_quick(color) {
            Outcome::There
        } else {
            self.with_custom(|list| match old {
                Some(old) => list.change(old, color),
                None => list.add(color),
            })
        };
        match outcome {
            Outcome::Done => {}
            // Holding a color and leaving it as it is needs no message.
            Outcome::There if old == Some(color) => {}
            Outcome::There => self.say("You have that color already. It is chosen now."),
            // Markup was faster.
            Outcome::Full => return self.say(ALL_USED),
        }
        self.use_color(color);
    }

    fn delete_color(self: &Rc<Self>, color: Color) {
        let used: Vec<Tool> = TOOLS
            .into_iter()
            .filter(|t| self.tools.look(*t).color == color)
            .collect();
        let Some(at) = self.with_custom(|list| list.delete(color)) else {
            return;
        };
        let toast = adw::Toast::builder()
            .title("Color deleted")
            .button_label("Undo")
            .timeout(6)
            .build();
        let weak = Rc::downgrade(self);
        toast.connect_button_clicked(move |_| {
            let Some(panel) = weak.upgrade() else { return };
            if panel.with_custom(|list| list.put_back(color, at)) == Outcome::Full {
                return panel.say(ALL_USED);
            }
            for tool in &used {
                panel.tools.set_color(*tool, color);
            }
            panel.notify(None);
        });
        self.tell(toast);
    }

    fn is_quick(&self, color: Color) -> bool {
        quick_colors(self.tool.get())
            .iter()
            .any(|(_, quick)| *quick == color)
    }

    /// Something with the list of own colors. A tool whose color is no longer in it
    /// after that gets its first one back.
    fn with_custom<T>(&self, run: impl FnOnce(&mut Custom) -> T) -> T {
        let (result, gone) = self.custom.with(|list| {
            let before = list.colors().to_vec();
            let result = run(list);
            let gone = TOOLS.into_iter().filter(|t| {
                let color = self.tools.look(*t).color;
                before.contains(&color) && !list.colors().contains(&color)
            });
            (result, gone.collect::<Vec<_>>())
        });
        for tool in gone {
            self.tools.reset_color(tool);
        }
        self.notify(None);
        result
    }
}

fn make_choices(tool: Tool, guard: &Rc<PalmGuard>, panel: &Weak<Panel>) -> Choices {
    let rows = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .build();
    let row = |buttons: &[&gtk::Button]| {
        let row = gtk::Box::builder().homogeneous(true).spacing(4).build();
        for b in buttons {
            b.set_size_request(44, 44);
            row.append(*b);
        }
        rows.append(&row);
    };
    let colors: Vec<_> = quick_colors(tool)
        .iter()
        .map(|&(name, color)| {
            let button = drawn(name, move |cr, w, h| {
                paint_dot(cr, w, h, color);
                // White would not be seen on the button without it.
                outline(cr, w, h);
            });
            let panel = panel.clone();
            on_click(&button, guard, move || {
                if let Some(panel) = panel.upgrade() {
                    panel.use_color(color);
                }
            });
            (color, button)
        })
        .collect();
    let widths: Vec<(&str, f64)> = match tool {
        // As thick as at full pressure, about as on the page.
        Tool::Pen => WIDTHS.iter().map(|w| (w.0, w.2 * 3.0)).collect(),
        Tool::Highlighter => BAR_WIDTHS.to_vec(),
    };
    let widths: Vec<_> = widths
        .into_iter()
        .enumerate()
        .map(|(i, (name, width))| {
            let picture = panel.clone();
            let button = drawn(name, move |cr, w, h| {
                if let Some(panel) = picture.upgrade() {
                    let color = panel.tools.look(tool).color;
                    // Drawing errors are not worth a crash.
                    let _ = paint_line(cr, (w, h), width, color);
                }
            });
            let panel = panel.clone();
            on_click(&button, guard, move || {
                if let Some(panel) = panel.upgrade() {
                    panel.use_width(i);
                }
            });
            button
        })
        .collect();
    row(&widths.iter().collect::<Vec<_>>());
    row(&colors.iter().map(|(_, b)| b).collect::<Vec<_>>());
    Choices {
        tool,
        rows,
        colors,
        widths,
    }
}

/// A line as thick as one on the page, with an edge for white.
fn paint_line(
    cr: &cairo::Context,
    (w, h): (f64, f64),
    width: f64,
    color: Color,
) -> Result<(), cairo::Error> {
    cr.set_line_cap(cairo::LineCap::Round);
    for more in [1.5, 0.0] {
        if more > 0.0 {
            cr.set_source_rgb(0.45, 0.45, 0.5);
        } else {
            set_color(cr, color);
        }
        cr.set_line_width(width + more);
        cr.move_to(w * 0.25, h / 2.0);
        cr.line_to(w * 0.75, h / 2.0);
        cr.stroke()?;
    }
    Ok(())
}
