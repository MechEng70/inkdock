// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sketch pad: a small window for drawing on either own screen. The drawing
//! is copied to the clipboard or saved as a file. Nothing else keeps it.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    time::{Duration, Instant},
};

use adw::prelude::*;
use gtk::{cairo, gdk, gio, glib};
use ink_core::{
    PenStyle, Point, Rect, View,
    sketch::{Color, Pen, Sketch},
    view::SIDES,
};
use pdf_ink::{SaveError, replace, save_new};

use crate::{
    box_place::Sizes,
    color_picker::{Picker, paint_dot},
    colors::{Custom, Outcome},
    custom_colors::{CustomColors, Wish},
    export::{Export, Exported, FINE},
    logout::Logout,
    palm::PalmGuard,
    paper::Paper,
    pen::{self, PenEvent, Phase},
    pen_check::PenCheck,
    picture::{Picture, paint_at},
    starts::{self, Starts},
    tool_window::{Content, Spot, What, add_style, finger, frame, on_click, watch_pointer},
    touches::{Step, Touches},
};

/// First size, and the smallest that has room for every button, in millimetres.
pub const PAD_SIZE: (f64, f64) = (270.0, 85.0);
pub const PAD_MIN: (f64, f64) = (155.0, 76.0);

const WHAT: What = What {
    title: "Sketch pad",
    file: "sketch-pad.ini",
    sizes: Sizes {
        usual: PAD_SIZE,
        smallest: PAD_MIN,
    },
    on_top: false,
};
/// Marks the window, because the program has other windows too.
const NAME: &str = "sketch-pad";

/// Settings offers the same names, see inks.js of the extension.
pub const COLORS: [(&str, Color); 4] = [
    ("Black", Color(0x14, 0x14, 0x1c)),
    ("Blue", Color(0x1a, 0x4f, 0xc4)),
    ("Red", Color(0xc8, 0x1e, 0x1e)),
    ("Green", Color(0x1b, 0x7a, 0x36)),
];
/// Widths at the lightest and the full pressure, in millimetres.
pub const WIDTHS: [(&str, f64, f64); 3] = [
    ("Thin", 0.2, 0.8),
    ("Medium", 0.4, 1.6),
    ("Thick", 1.0, 4.0),
];
pub const ALL_USED: &str = "All 8 places are used. Hold a color to change or delete it.";
/// On the screen, at every zoom.
const ERASER_RADIUS: f64 = 1.5;
/// A finger can be this far from an arrow, in millimetres.
const NEAR_ARROW: f64 = 4.0;
/// Side of a button. A fingertip needs about 9 mm.
pub const BUTTON: f64 = 9.0;
const REASON: &str = "A sketch was not copied or saved";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Svg,
}

impl Format {
    fn ending(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Svg => "svg",
        }
    }

    fn of(path: &Path) -> Option<Self> {
        let ending = path.extension()?;
        [Self::Png, Self::Svg]
            .into_iter()
            .find(|f| ending.eq_ignore_ascii_case(f.ending()))
    }
}

/// What to write for a name from the file dialog. The ending decides. A name
/// without a known ending gets the one that was asked for.
fn target(chosen: &Path, wanted: Format) -> (PathBuf, Format) {
    if let Some(format) = Format::of(chosen) {
        return (chosen.to_path_buf(), format);
    }
    let mut name = chosen.as_os_str().to_os_string();
    name.push(".");
    name.push(wanted.ending());
    (name.into(), wanted)
}

struct Tools {
    colors: Vec<gtk::Button>,
    widths: Vec<gtk::Button>,
    pan: gtk::Button,
    /// Shows all ink.
    all: gtk::Button,
    smaller: gtk::Button,
    /// Shows the zoom, and goes back to the real size.
    percent: gtk::Button,
    larger: gtk::Button,
    /// Shows the tools that are needed less often.
    extra: gtk::Button,
    eraser: gtk::Button,
    undo: gtk::Button,
    redo: gtk::Button,
    clear: gtk::Button,
    close: gtk::Button,
    transparent: gtk::Button,
    fine: gtk::Button,
    /// Copy, Save PNG and Save SVG.
    export: [gtk::Button; 3],
}

struct Pad {
    window: glib::WeakRef<adw::Window>,
    spot: Rc<Spot>,
    canvas: gtk::DrawingArea,
    toasts: adw::ToastOverlay,
    tools: Tools,
    check: PenCheck,
    /// Lies over the paper, with the tools that are needed less often.
    extra: gtk::Box,
    picker: Rc<Picker>,
    custom: Rc<CustomColors>,
    sketch: RefCell<Sketch>,
    paper: Rc<Paper>,
    guard: Rc<PalmGuard>,
    touches: RefCell<Touches>,
    is_pan: Cell<bool>,
    /// Where the pen or mouse that pans was last.
    pan_at: Cell<Option<Point>>,
    picture: RefCell<Picture>,
    color: Cell<Color>,
    width: Cell<usize>,
    is_eraser: Cell<bool>,
    is_transparent: Cell<bool>,
    /// Copy with more pixels than the screen has.
    is_fine: Cell<bool>,
    /// While the pen is down: whether it erases.
    erasing: Cell<Option<bool>>,
    eraser_at: Cell<Option<Point>>,
    logout: Rc<Logout>,
}

thread_local!(static PAINTED: Cell<(u32, Duration, Duration)> = Cell::default());
thread_local!(static OPEN: RefCell<Weak<Pad>> = const { RefCell::new(Weak::new()) });

/// How many lines the open sketch has. For tests.
#[must_use]
pub fn line_count() -> Option<usize> {
    let pad = OPEN.with_borrow(Weak::upgrade)?;
    let count = pad.sketch.borrow().lines().len();
    Some(count)
}

/// The box around the ink in the window, in pixels of the screen. For tests.
#[must_use]
pub fn ink_in_window() -> Option<Rect> {
    let pad = OPEN.with_borrow(Weak::upgrade)?;
    let ink = pad.sketch.borrow().bounds()?;
    pad.in_window(&ink)
}

/// The same, of the last line only. For tests.
#[must_use]
pub fn last_line_in_window() -> Option<Rect> {
    let pad = OPEN.with_borrow(Weak::upgrade)?;
    let line = pad.sketch.borrow().lines().last()?.bounds;
    pad.in_window(&line)
}

/// How large the drawing is shown. 1 is its real size. For tests.
#[must_use]
pub fn zoom() -> Option<f64> {
    Some(OPEN.with_borrow(Weak::upgrade)?.paper.view().zoom())
}

/// Whether any ink can be seen. For tests.
#[must_use]
pub fn is_ink_in_view() -> bool {
    OPEN.with_borrow(Weak::upgrade)
        .is_some_and(|pad| pad.sees_ink())
}

/// Adds many lines like handwriting, all over the view. For tests.
pub fn add_lines(count: u32) {
    let Some(pad) = OPEN.with_borrow(Weak::upgrade) else {
        return;
    };
    let view = pad.paper.view();
    let (w, h) = view.area();
    let pen = pad.current_pen();
    let mut sketch = pad.sketch.borrow_mut();
    for i in 0..count {
        let i = f64::from(i);
        let (x, y) = (
            (i * 0.618).fract() * w * 0.9,
            (i * 0.7549).fract() * h * 0.9,
        );
        sketch.start_line(pen);
        for k in 0..60 {
            let t = f64::from(k) / 5.0;
            let at = Point::new(x + t * 10.0 + 8.0 * t.cos(), y + 12.0 * (t + i).sin());
            let Point { x, y } = view.to_sheet(at);
            sketch.add(ink_core::Sample {
                x,
                y,
                pressure: 0.5 + 0.4 * t.sin(),
            });
        }
        sketch.end_line();
    }
    drop(sketch);
    pad.refresh();
}

/// How often the paper was painted since the last call, how long that took in
/// all, and the longest time. For tests.
#[must_use]
pub fn paint_times() -> (u32, Duration, Duration) {
    PAINTED.take()
}

/// The color the pen draws with. For tests.
#[must_use]
pub fn color() -> Option<Color> {
    Some(OPEN.with_borrow(Weak::upgrade)?.color.get())
}

/// Whether the open sketch has ink that was not copied or saved. For tests.
#[must_use]
pub fn is_unkept() -> bool {
    OPEN.with_borrow(Weak::upgrade)
        .is_some_and(|pad| pad.sketch.borrow().is_unkept())
}

/// What the file dialog does with the name the user chose. For tests.
pub fn save_to(chosen: &Path, wanted: Format) {
    if let Some(pad) = OPEN.with_borrow(Weak::upgrade) {
        pad.save_to(chosen, wanted);
    }
}

pub fn is_pad(window: &impl IsA<gtk::Widget>) -> bool {
    window.widget_name() == NAME
}

/// Opens the sketch pad, or brings it to the front.
pub fn show(app: &adw::Application) {
    if let Some(window) = app.windows().into_iter().find(is_pad) {
        window.present();
        return;
    }
    open(app);
}

fn open(app: &adw::Application) {
    add_style();
    add_pad_style();
    let spot = Rc::new(Spot::find(&WHAT, None));
    let guard: Rc<PalmGuard> = Rc::default();
    let window = adw::Window::builder()
        .application(app)
        .title(&spot.title)
        .name(NAME)
        .decorated(false)
        .css_classes(["tool-window"])
        .build();

    let canvas = gtk::DrawingArea::builder()
        .hexpand(true)
        .vexpand(true)
        .build();
    canvas.set_cursor_from_name(Some("crosshair"));
    let (tools, column) = make_tools(&spot);
    let check = PenCheck::new();
    let over = gtk::Overlay::builder().child(&canvas).build();
    over.add_overlay(check.widget());
    let extra = gtk::Box::builder()
        .spacing(4)
        .halign(gtk::Align::End)
        .valign(gtk::Align::Start)
        .css_classes(["extra-tools"])
        .visible(false)
        .build();
    over.add_overlay(&extra);
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&over));
    let middle = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    middle.append(&toasts);
    // The picker is as large as the buttons, and lies over them.
    let picker = Picker::new(&*spot, &guard, |old, color| {
        if let Some(pad) = OPEN.with_borrow(Weak::upgrade) {
            pad.picked(old, color);
        }
    });
    let custom = CustomColors::new(&*spot, 2, &guard, |wish| {
        if let Some(pad) = OPEN.with_borrow(Weak::upgrade) {
            pad.grant(wish);
        }
    });
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    buttons.append(custom.block());
    buttons.append(&column);
    let side = gtk::Overlay::builder().child(&buttons).build();
    for over in [picker.widget(), custom.menu()] {
        side.add_overlay(over);
        // The keyboard must not reach the buttons below it. Only one is open.
        over.bind_property("visible", &buttons, "sensitive")
            .invert_boolean()
            .build();
    }
    middle.append(&side);

    let reset = plain("Reset size");
    let check_button = plain("Check pen");
    let content = frame(
        window.upcast_ref(),
        &guard,
        &spot,
        &middle,
        &[
            &tools.pan,
            &tools.all,
            &tools.smaller,
            &tools.percent,
            &tools.larger,
            &tools.extra,
        ],
    );
    for button in [&check_button, &reset] {
        spot.keep_size(button, (BUTTON, BUTTON), 44);
        extra.append(button);
    }
    window.set_content(Some(&content));

    let starts = Starts::read(&starts::folder(), None);
    let width = starts
        .as_ref()
        .and_then(|s| s.choice("sketch-width", WIDTHS.map(|w| w.0)));
    let pad = Rc::new(Pad {
        window: window.downgrade(),
        spot: spot.clone(),
        canvas,
        toasts,
        tools,
        check,
        extra,
        picker,
        custom,
        sketch: RefCell::default(),
        paper: {
            spot.paper.show_edge();
            spot.paper.clone()
        },
        guard: guard.clone(),
        touches: RefCell::default(),
        is_pan: Cell::new(false),
        pan_at: Cell::new(None),
        picture: RefCell::default(),
        color: Cell::new(first_color(starts.as_ref())),
        width: Cell::new(width.unwrap_or(1)),
        is_eraser: Cell::new(false),
        is_transparent: Cell::new(false),
        is_fine: Cell::new(false),
        erasing: Cell::new(None),
        eraser_at: Cell::new(None),
        logout: Rc::default(),
    });
    OPEN.set(Rc::downgrade(&pad));
    pad.connect(&window, &guard);
    spot.set_content(pad.content());
    for (button, run) in [
        (
            &check_button,
            (|p| {
                p.extra.set_visible(false);
                p.end_line();
                p.check.toggle();
                p.refresh();
            }) as fn(&Rc<Pad>),
        ),
        (&reset, |p| {
            p.extra.set_visible(false);
            p.refresh();
            if let Some(w) = p.window.upgrade() {
                p.spot.reset(w.upcast_ref());
            }
        }),
    ] {
        on_click(button, &guard, pad.with(run));
    }
    pad.refresh();

    let at = spot.first_place();
    window.set_default_size(at.width, at.height);
    spot.show(window.upcast_ref(), at);
}

impl Pad {
    /// Runs something with the pad, without keeping it alive.
    fn with(self: &Rc<Self>, run: impl Fn(&Rc<Self>) + 'static) -> impl Fn() + 'static {
        let weak = Rc::downgrade(self);
        move || {
            if let Some(pad) = weak.upgrade() {
                run(&pad);
            }
        }
    }

    fn connect(self: &Rc<Self>, window: &adw::Window, guard: &Rc<PalmGuard>) {
        let weak = Rc::downgrade(self);
        self.canvas.set_draw_func({
            let weak = weak.clone();
            move |area, cr, _, _| {
                if let Some(pad) = weak.upgrade() {
                    // Drawing errors are not worth a crash.
                    let _ = pad.paint(area, cr);
                }
            }
        });
        self.canvas.connect_resize({
            let weak = weak.clone();
            move |_, w, h| {
                if let Some(pad) = weak.upgrade() {
                    pad.paper.resized(f64::from(w), f64::from(h));
                    pad.fit_again();
                }
            }
        });
        pen::attach(&self.canvas, guard, {
            let weak = weak.clone();
            move |event| {
                if let Some(pad) = weak.upgrade() {
                    pad.pen(&event);
                }
            }
        });
        let fingers = gtk::EventControllerLegacy::new();
        fingers.connect_event({
            let weak = weak.clone();
            move |_, event| {
                if let Some(pad) = weak.upgrade() {
                    pad.finger(event);
                }
                glib::Propagation::Proceed
            }
        });
        self.canvas.add_controller(fingers);
        // The wheel does not say where it was turned, so the last place counts.
        let mouse_at = Rc::new(Cell::new(None));
        let mouse = gtk::EventControllerMotion::new();
        mouse.connect_enter({
            let mouse_at = mouse_at.clone();
            move |_, x, y| mouse_at.set(Some(Point::new(x, y)))
        });
        mouse.connect_motion({
            let mouse_at = mouse_at.clone();
            move |_, x, y| mouse_at.set(Some(Point::new(x, y)))
        });
        mouse.connect_leave({
            let mouse_at = mouse_at.clone();
            move |_| mouse_at.set(None)
        });
        self.canvas.add_controller(mouse);
        let wheel = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
        );
        wheel.connect_scroll({
            let weak = weak.clone();
            move |wheel, _, down| {
                let has_control = wheel
                    .current_event_state()
                    .contains(gdk::ModifierType::CONTROL_MASK);
                let Some(pad) = weak.upgrade().filter(|_| has_control) else {
                    return glib::Propagation::Proceed;
                };
                if down != 0.0 && !pad.check.is_open() {
                    pad.look(|view| view.step(down < 0.0, mouse_at.get()));
                }
                glib::Propagation::Stop
            }
        });
        self.canvas.add_controller(wheel);
        watch_pointer(window, guard);
        let watcher = gtk::EventControllerLegacy::new();
        watcher.set_propagation_phase(gtk::PropagationPhase::Capture);
        watcher.connect_event({
            let weak = weak.clone();
            move |_, event| {
                if let Some(pad) = weak.upgrade() {
                    pad.check.look(event);
                }
                glib::Propagation::Proceed
            }
        });
        window.add_controller(watcher);

        let tools = &self.tools;
        for (b, (_, color)) in tools.colors.iter().zip(COLORS) {
            on_click(b, guard, self.with(move |p| p.choose_color(color)));
        }
        self.custom
            .watch(self.with(|p| p.with_custom(Custom::look_again)));
        for (i, b) in tools.widths.iter().enumerate() {
            on_click(
                b,
                guard,
                self.with(move |p| {
                    p.width.set(i);
                    p.is_eraser.set(false);
                    p.is_pan.set(false);
                    p.refresh();
                }),
            );
        }
        for (b, run) in [
            (
                &tools.eraser,
                (|p| {
                    p.is_eraser.set(!p.is_eraser.get());
                    p.is_pan.set(false);
                }) as fn(&Rc<Self>),
            ),
            (&tools.pan, |p| {
                p.is_pan.set(!p.is_pan.get());
                p.is_eraser.set(false);
            }),
            (&tools.all, |p| {
                p.end_line();
                if let Some(ink) = p.sketch.borrow().bounds() {
                    p.paper.toggle_all(&ink);
                }
            }),
            (&tools.smaller, |p| p.look(|view| view.step(false, None))),
            (&tools.percent, |p| p.look(|view| view.zoom_to(1.0))),
            (&tools.larger, |p| p.look(|view| view.step(true, None))),
            (&tools.extra, |p| {
                if p.check.is_open() {
                    p.check.toggle();
                } else {
                    p.extra.set_visible(!p.extra.is_visible());
                }
            }),
            (&tools.transparent, |p| {
                p.is_transparent.set(!p.is_transparent.get());
            }),
            (&tools.fine, |p| {
                p.is_fine.set(!p.is_fine.get());
            }),
            (&tools.undo, |p| p.go_through(Sketch::undo)),
            (&tools.redo, |p| p.go_through(Sketch::redo)),
            (&tools.clear, |p| {
                p.sketch.borrow_mut().clear();
                p.look(|view| view.zoom_to(1.0));
            }),
            (&tools.close, |p| {
                if let Some(w) = p.window.upgrade() {
                    w.close();
                }
            }),
            (&tools.export[0], Self::copy),
            (&tools.export[1], |p| p.save(Format::Png)),
            (&tools.export[2], |p| p.save(Format::Svg)),
        ] {
            on_click(
                b,
                guard,
                self.with(move |p| {
                    run(p);
                    p.refresh();
                }),
            );
        }

        // The window keeps the pad alive.
        let pad = self.clone();
        window.connect_close_request(move |window| pad.close(window));
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(pad) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let has_control = state.contains(gdk::ModifierType::CONTROL_MASK);
            // A question is about something else.
            let is_asked = pad
                .window
                .upgrade()
                .is_some_and(|w| w.visible_dialog().is_some());
            match key.to_lower() {
                gdk::Key::Escape if pad.picks_color() => pad.close_colors(),
                gdk::Key::Escape if pad.extra.is_visible() => pad.extra.set_visible(false),
                gdk::Key::Escape => {
                    if let Some(w) = pad.window.upgrade() {
                        w.close();
                    }
                }
                gdk::Key::z if has_control && state.contains(gdk::ModifierType::SHIFT_MASK) => {
                    pad.go_through(Sketch::redo);
                }
                gdk::Key::z if has_control => pad.go_through(Sketch::undo),
                gdk::Key::c if has_control && !is_asked && !pad.is_typing() => {
                    if !pad.sketch.borrow().is_empty() {
                        pad.end_line();
                        pad.copy();
                    }
                }
                // Plus without Shift is the equal sign on many keyboards.
                gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add if has_control && !is_asked => {
                    pad.look(|view| view.step(true, None));
                }
                gdk::Key::minus | gdk::Key::KP_Subtract if has_control && !is_asked => {
                    pad.look(|view| view.step(false, None));
                }
                gdk::Key::_0 | gdk::Key::KP_0 if has_control && !is_asked => {
                    pad.look(|view| view.zoom_to(1.0));
                }
                _ => return glib::Propagation::Proceed,
            }
            pad.refresh();
            glib::Propagation::Stop
        });
        window.add_controller(keys);
    }

    /// What the shared window code asks of the pad when it changes screens.
    fn content(self: &Rc<Self>) -> Content {
        let weak = Rc::downgrade(self);
        Content {
            changed: Box::new(move || {
                if let Some(pad) = weak.upgrade() {
                    pad.end_line();
                    pad.fit_again();
                    pad.canvas.queue_draw();
                }
            }),
            // Panning reaches everything.
            keeps_size: Box::new(|| false),
            keeps_middle: true,
        }
    }

    /// Changes the view because the user wants to.
    fn look(&self, change: impl FnOnce(&mut View)) {
        // A line in the making would go on at another place of the paper.
        self.end_line();
        self.paper.look(change);
        self.show_zoom();
    }

    /// While all ink is shown, that stays so when the window changes.
    fn fit_again(self: &Rc<Self>) {
        if !self.paper.view().is_all() {
            return;
        }
        self.end_line();
        if let Some(ink) = self.sketch.borrow().bounds() {
            self.paper.fit_again(&ink);
        }
        // Not now, because GTK is giving the buttons their places.
        glib::idle_add_local_once(self.with(|pad| pad.show_zoom()));
    }

    fn in_window(&self, part: &Rect) -> Option<Rect> {
        let corner = self.canvas.compute_point(
            &self.window.upgrade()?,
            &gtk::graphene::Point::new(0.0, 0.0),
        )?;
        let (x, y) = (f64::from(corner.x()), f64::from(corner.y()));
        let part = self.paper.view().on_screen(part);
        Some(Rect {
            x0: part.x0 + x,
            y0: part.y0 + y,
            x1: part.x1 + x,
            y1: part.y1 + y,
        })
    }

    /// Whether any finished line is in view.
    fn sees_ink(&self) -> bool {
        let (view, sketch) = (self.paper.view(), self.sketch.borrow());
        let mut lines = sketch.lines().iter();
        lines.any(|l| view.sees(&l.bounds, &l.shapes))
    }

    /// Undo and redo. Shows all if there is ink, but none of it in view.
    fn go_through(&self, step: fn(&mut Sketch)) {
        step(&mut self.sketch.borrow_mut());
        let sketch = self.sketch.borrow();
        let Some(ink) = sketch.bounds() else { return };
        let view = self.paper.view();
        if view.is_all() {
            // It says that all is shown, so that stays true.
            if SIDES.into_iter().any(|side| view.hides(side, &ink)) {
                self.paper.fit_again(&ink);
            }
        } else if !self.sees_ink() {
            self.paper.toggle_all(&ink);
        }
    }

    /// Whether the keyboard is in a text field, which copies its own text.
    fn is_typing(&self) -> bool {
        self.window
            .upgrade()
            .and_then(|w| gtk::prelude::GtkWindowExt::focus(&w))
            .is_some_and(|w| w.is::<gtk::Text>() || w.is::<gtk::TextView>())
    }

    /// Makes the buttons match the view.
    fn show_zoom(&self) {
        let (tools, view) = (&self.tools, self.paper.view());
        let text = format!("{:.0}%", view.zoom() * 100.0);
        if tools.percent.label().as_deref() != Some(&text) {
            tools.percent.set_label(&text);
            let name = format!("Zoom {text}. Back to 100%");
            tools
                .percent
                .update_property(&[gtk::accessible::Property::Label(&name)]);
        }
        tools.smaller.set_sensitive(view.can_shrink());
        tools.larger.set_sensitive(view.can_grow());
        choose(&tools.all, view.is_all());
        self.canvas.queue_draw();
    }

    /// Where an event is on the paper.
    fn place_of(&self, event: &gdk::Event) -> Option<Point> {
        let (x, y) = event.position()?;
        let native = self.canvas.native()?;
        let (left, top) = native.surface_transform();
        #[allow(clippy::cast_possible_truncation)]
        let at = gtk::graphene::Point::new((x - left) as f32, (y - top) as f32);
        let at = native.compute_point(&self.canvas, &at)?;
        Some(Point::new(at.x().into(), at.y().into()))
    }

    /// Goes to the nearest ink if there is an arrow at this place.
    fn tap_arrow(&self, at: Point, reach: f64) -> bool {
        self.end_line();
        let sketch = self.sketch.borrow();
        let Some(side) = self.paper.arrow_at(sketch.bounds().as_ref(), at, reach) else {
            return false;
        };
        self.look(|view| {
            let parts = sketch.lines().iter();
            view.go_to(side, parts.map(|l| (l.bounds, l.shapes.as_slice())));
        });
        true
    }

    /// Whether the picker, or the menu of a custom color, lies over the tools.
    fn picks_color(&self) -> bool {
        self.picker.is_open() || self.custom.is_menu_open()
    }

    fn close_colors(&self) {
        self.picker.close();
        self.custom.close_menu();
    }

    fn open_picker(&self, color: Color, old: Option<Color>) {
        // The pen or mouse can still be down.
        self.end_line();
        self.pan_at.set(None);
        self.extra.set_visible(false);
        self.picker.open(color, old);
        self.refresh();
    }

    /// What was chosen among the custom colors.
    fn grant(self: &Rc<Self>, wish: Wish) {
        match wish {
            Wish::Use(color) => self.choose_color(color),
            Wish::Add
                if self.with_custom(|list| {
                    list.look_again();
                    list.is_full()
                }) =>
            {
                self.toast(ALL_USED);
            }
            Wish::Add => self.open_picker(self.color.get(), None),
            Wish::Hold => {
                self.end_line();
                self.pan_at.set(None);
                self.extra.set_visible(false);
                self.refresh();
            }
            Wish::Change(color) => self.open_picker(color, Some(color)),
            Wish::Delete(color) => self.delete_color(color),
        }
    }

    /// The picker has a color, a new one or one in the place of `old`.
    fn picked(&self, old: Option<Color>, color: Color) {
        let outcome = if is_quick(color) {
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
            Outcome::There => self.toast("You have that color already. It is chosen now."),
            // Markup was faster.
            Outcome::Full => {
                self.toast(ALL_USED);
                return;
            }
        }
        self.choose_color(color);
    }

    fn delete_color(self: &Rc<Self>, color: Color) {
        let was_in_use = self.color.get() == color;
        let Some(at) = self.with_custom(|list| list.delete(color)) else {
            return;
        };
        self.toasts.dismiss_all();
        let toast = adw::Toast::builder()
            .title("Color deleted")
            .button_label("Undo")
            .timeout(6)
            .build();
        let weak = Rc::downgrade(self);
        toast.connect_button_clicked(move |_| {
            let Some(pad) = weak.upgrade() else { return };
            if !pad.guard.accepts_click(glib::monotonic_time()) {
                return;
            }
            if pad.with_custom(|list| list.put_back(color, at)) == Outcome::Full {
                pad.toast(ALL_USED);
            } else if was_in_use && pad.color.get() == first_color_now() {
                pad.color.set(color);
                pad.refresh();
            }
        });
        self.toasts.add_toast(toast);
    }

    /// Something with the list of custom colors. If the color in use is no longer
    /// in it after that, the pen goes back to the one from Settings. That can also
    /// be because Markup has deleted it.
    fn with_custom<T>(&self, run: impl FnOnce(&mut Custom) -> T) -> T {
        let color = self.color.get();
        let (result, is_gone) = self.custom.with(|list| {
            let was_there = list.colors().contains(&color);
            let result = run(list);
            (result, was_there && !list.colors().contains(&color))
        });
        if is_gone && !is_quick(color) {
            self.color.set(first_color_now());
        }
        self.refresh();
        result
    }

    /// Draws with this color from now on.
    fn choose_color(&self, color: Color) {
        self.color.set(color);
        self.is_eraser.set(false);
        self.is_pan.set(false);
        self.refresh();
    }

    fn current_pen(&self) -> Pen {
        let (_, min, max) = WIDTHS[self.width.get()];
        Pen {
            color: self.color.get(),
            style: PenStyle {
                min_width: min * self.paper.per_mm(),
                max_width: max * self.paper.per_mm(),
            },
        }
    }

    fn pen(&self, event: &PenEvent<'_>) {
        if event.phase == Phase::Down {
            // Fingers that were moving the view were a palm.
            if self.touches.borrow_mut().pen_came() {
                self.paper.take_back();
                self.show_zoom();
            }
        }
        // Touching the paper closes the extra tools and the picker, and leaves no
        // ink yet.
        if event.phase == Phase::Down && self.extra.is_visible() {
            self.extra.set_visible(false);
            self.refresh();
            return;
        }
        if self.picks_color() {
            if event.phase == Phase::Down {
                self.close_colors();
            }
            return;
        }
        if let (Phase::Down, false, Some(s)) =
            (event.phase, self.check.is_open(), event.samples.first())
            && self.tap_arrow(Point::new(s.x, s.y), 0.0)
        {
            return;
        }
        if self.pan_by_pen(event) {
            return;
        }
        // While the pen is being checked, it leaves no ink.
        if self.check.is_open() {
            self.end_line();
            return;
        }
        let erases = self.is_eraser.get() || event.eraser || event.side_button;
        let was = match event.phase {
            Phase::Down => None,
            Phase::Cancel => {
                self.end_line();
                return;
            }
            Phase::Move | Phase::Up => match self.erasing.get() {
                Some(was) => Some(was),
                None => return, // Hovering.
            },
        };
        // The side button can be pressed or let go in the middle of a line.
        let phase = if was == Some(erases) {
            event.phase
        } else {
            self.finish();
            self.erasing.set(Some(erases));
            Phase::Down
        };
        let event_now = PenEvent { phase, ..*event };
        if erases {
            self.erase(&event_now);
        } else {
            let mut sketch = self.sketch.borrow_mut();
            let pen = self.current_pen();
            self.paper.follow(&event_now, |sample, is_new| {
                if is_new {
                    sketch.start_line(pen);
                }
                sketch.add(sample);
            });
        }
        if event.phase == Phase::Up {
            self.end_line();
        } else {
            self.canvas.queue_draw();
        }
    }

    /// While the Pan button is on, the pen or mouse moves the view. The other end
    /// of a pen still erases. Returns true if it was used for that.
    fn pan_by_pen(&self, event: &PenEvent<'_>) -> bool {
        let starts = event.phase == Phase::Down
            && self.is_pan.get()
            && !event.eraser
            && !self.check.is_open();
        if !starts && self.pan_at.get().is_none() {
            return false;
        }
        for s in event.samples {
            let at = Point::new(s.x, s.y);
            if let Some(last) = self.pan_at.replace(Some(at)) {
                self.look(|view| view.pan(at.x - last.x, at.y - last.y));
            }
        }
        if matches!(event.phase, Phase::Up | Phase::Cancel) {
            self.pan_at.set(None);
        }
        self.canvas.queue_draw();
        true
    }

    /// Fingers pan and zoom. They never draw.
    fn finger(&self, event: &gdk::Event) {
        use gdk::EventType as E;
        let kind = event.event_type();
        let now = glib::monotonic_time();
        let is_pen_near = self.guard.pen_active(now);
        if kind == E::TouchBegin && self.extra.is_visible() && !is_pen_near {
            // Like the pen, it only closes them. A palm does not.
            self.extra.set_visible(false);
            self.refresh();
            return;
        }
        // A finger that is lifted always counts, or it would seem to stay down.
        let counts = match kind {
            E::TouchBegin | E::TouchUpdate => !self.check.is_open() && !self.picks_color(),
            E::TouchEnd | E::TouchCancel => true,
            _ => false,
        };
        if !counts {
            return;
        }
        let Some(at) = self.place_of(event) else {
            return;
        };
        let per_mm = self.spot.per_mm();
        let id = finger(event);
        let mut touches = self.touches.borrow_mut();
        // The system takes touches away when the pen comes, or when they turn out
        // to be something else.
        let is_palm = is_pen_near || kind == E::TouchCancel;
        if is_palm && kind != E::TouchBegin && touches.pen_came() {
            self.paper.take_back();
            self.show_zoom();
        }
        match kind {
            E::TouchBegin => touches.begin(id, at, now, is_pen_near),
            E::TouchUpdate if is_pen_near => {}
            E::TouchUpdate => {
                if let Some(step) = touches.moved(id, at, self.is_pan.get(), per_mm) {
                    self.follow(&step);
                }
            }
            _ => {
                let tap = touches.end(id, now, per_mm);
                if let Some(at) = tap.filter(|_| kind == E::TouchEnd && !is_pen_near) {
                    self.tap_arrow(at, NEAR_ARROW * per_mm);
                }
            }
        }
    }

    /// Moves the view with the fingers.
    fn follow(&self, step: &Step) {
        if step.is_first {
            self.paper.note_view();
        }
        self.end_line();
        self.paper.look_by_fingers(|view| {
            view.pan(step.by.x, step.by.y);
            if (step.grown - 1.0).abs() > f64::EPSILON {
                view.zoom_at(step.around, view.zoom() * step.grown);
            }
        });
        self.show_zoom();
    }

    /// Radius of the eraser in pixels of the screen.
    fn eraser_radius(&self) -> f64 {
        ERASER_RADIUS * self.spot.per_mm()
    }

    fn erase(&self, event: &PenEvent<'_>) {
        let view = self.paper.view();
        let radius = self.eraser_radius() / view.scale();
        let mut sketch = self.sketch.borrow_mut();
        for s in event.samples {
            let at = Point::new(s.x, s.y);
            self.eraser_at.set(Some(at));
            sketch.erase(view.to_sheet(at), radius);
        }
    }

    /// Ends the line or the sweep of the eraser.
    fn finish(&self) {
        let mut sketch = self.sketch.borrow_mut();
        sketch.end_line();
        sketch.end_sweep();
        self.eraser_at.set(None);
    }

    /// The pen was lifted or lost.
    fn end_line(&self) {
        if self.erasing.take().is_some() {
            self.finish();
            self.paper.lift();
            self.refresh();
        }
    }

    /// Makes the buttons match the sketch.
    fn refresh(&self) {
        let sketch = self.sketch.borrow();
        let tools = &self.tools;
        let draws = !self.is_eraser.get() && !self.is_pan.get();
        let color = self.color.get();
        for (b, (_, quick)) in tools.colors.iter().zip(COLORS) {
            choose(b, draws && color == quick);
        }
        self.custom.show(draws.then_some(color));
        for (i, b) in tools.widths.iter().enumerate() {
            choose(b, draws && i == self.width.get());
        }
        choose(&tools.eraser, self.is_eraser.get());
        choose(&tools.pan, self.is_pan.get());
        self.canvas.set_cursor_from_name(Some(if self.is_pan.get() {
            "grab"
        } else {
            "crosshair"
        }));
        choose(&tools.transparent, self.is_transparent.get());
        choose(&tools.fine, self.is_fine.get());
        choose(
            &tools.extra,
            self.extra.is_visible() || self.check.is_open(),
        );
        tools.undo.set_sensitive(sketch.can_undo());
        tools.redo.set_sensitive(sketch.can_redo());
        for b in tools.export.iter().chain([&tools.clear, &tools.all]) {
            b.set_sensitive(!sketch.is_empty());
        }
        self.logout.hold(sketch.is_unkept(), REASON);
        self.show_zoom();
    }

    fn paint(
        self: &Rc<Self>,
        area: &gtk::DrawingArea,
        cr: &cairo::Context,
    ) -> Result<(), cairo::Error> {
        let start = Instant::now();
        let view = self.paper.view();
        // Beside the canvas nothing can be drawn.
        cr.set_source_rgb(0.86, 0.86, 0.89);
        cr.paint()?;
        cr.set_source_rgb(1.0, 1.0, 1.0);
        if let Some(sheet) = view.sheet().map(|sheet| view.on_screen(&sheet)) {
            cr.rectangle(sheet.x0, sheet.y0, sheet.width(), sheet.height());
            cr.fill()?;
        }
        let sketch = self.sketch.borrow();
        let device = area
            .native()
            .and_then(|n| n.surface())
            .map_or(1.0, |s| s.scale());
        let has_more = self
            .picture
            .borrow_mut()
            .paint(cr, sketch.lines(), &view, device)?;
        if has_more {
            glib::idle_add_local_once(self.with(|pad| pad.canvas.queue_draw()));
        }
        let live = sketch.live_line();
        if let Some(line) = &live {
            cr.save()?;
            cr.translate(view.shift().x, view.shift().y);
            cr.scale(view.scale(), view.scale());
            paint_at(cr, line, view.scale() * device)?;
            cr.restore()?;
        }
        if let Some(at) = self.eraser_at.get() {
            cr.set_source_rgb(0.45, 0.45, 0.5);
            cr.set_line_width(1.5);
            cr.arc(at.x, at.y, self.eraser_radius(), 0.0, std::f64::consts::TAU);
            cr.stroke()?;
        }
        let ink = sketch
            .lines()
            .iter()
            .map(|l| l.bounds)
            .chain(live.map(|l| l.bounds))
            .reduce(|a, b| a.union(&b));
        self.paper.paint_arrows(cr, ink.as_ref())?;
        let took = start.elapsed();
        let (count, sum, most) = PAINTED.get();
        PAINTED.set((count.saturating_add(1), sum + took, most.max(took)));
        Ok(())
    }

    /// The sketch in a file format, and which moment of it that is. A PNG has
    /// `dots` in a millimetre.
    fn export(&self, format: Format, dots: f64) -> Option<(Exported, u64)> {
        let sketch = self.sketch.borrow();
        let export = Export {
            lines: sketch.lines(),
            per_mm: self.paper.per_mm(),
            transparent: self.is_transparent.get(),
        };
        let data = match format {
            Format::Png => export.png(dots, self.spot.per_mm())?,
            Format::Svg => Exported {
                data: export.svg()?.into_bytes(),
                is_coarser: false,
            },
        };
        Some((data, sketch.moment()))
    }

    fn toast(&self, text: &str) {
        self.toasts.dismiss_all();
        self.toasts.add_toast(
            adw::Toast::builder()
                .title(text)
                .use_markup(false)
                .timeout(5)
                .build(),
        );
    }

    fn mark_kept(&self, moment: u64) {
        self.sketch.borrow_mut().mark_kept(moment);
        self.refresh();
    }

    fn copy(self: &Rc<Self>) {
        // Most apps show one pixel of a picture for each of the screen's, so with
        // the screen's own resolution it is as large as it was drawn.
        let dots = if self.is_fine.get() {
            FINE
        } else {
            self.spot.per_mm()
        };
        let done =
            self.export(Format::Png, dots)
                .and_then(|(Exported { data, is_coarser }, moment)| {
                    // Only this format, so that GNOME keeps exactly this picture for
                    // pasting after the program has ended.
                    let content = gdk::ContentProvider::for_bytes(
                        "image/png",
                        &glib::Bytes::from_owned(data),
                    );
                    let clipboard = self.canvas.clipboard();
                    clipboard
                        .set_content(Some(&content))
                        .ok()
                        .map(|()| (moment, is_coarser))
                });
        match done {
            Some((moment, is_coarser)) => {
                self.mark_kept(moment);
                self.toast(if is_coarser {
                    "Copied with less detail, because it is so large."
                } else {
                    "Copied. Paste it with Ctrl+V."
                });
            }
            None => self.toast("The sketch could not be copied"),
        }
    }

    fn save(self: &Rc<Self>, format: Format) {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(match format {
            Format::Png => "PNG pictures",
            Format::Svg => "SVG drawings",
        }));
        filter.add_suffix(format.ending());
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::builder()
            .title("Save the sketch")
            .initial_name(format!("sketch.{}", format.ending()))
            .filters(&filters)
            .build();
        let pad = Rc::downgrade(self);
        dialog.save(
            self.window.upgrade().as_ref(),
            gio::Cancellable::NONE,
            move |chosen| {
                // An error here means the dialog was closed.
                let (Some(pad), Ok(file)) = (pad.upgrade(), chosen) else {
                    return;
                };
                match file.path() {
                    Some(path) => pad.save_to(&path, format),
                    None => pad.toast("Only folders on this computer can be used"),
                }
            },
        );
    }

    /// Saves under a name from the file dialog.
    fn save_to(self: &Rc<Self>, chosen: &Path, wanted: Format) {
        let (path, format) = target(chosen, wanted);
        // The dialog has asked about a file that has exactly this name.
        let was_asked = path == chosen && path.exists();
        self.write(&path, format, was_asked);
    }

    fn write(self: &Rc<Self>, path: &Path, format: Format, may_replace: bool) {
        let Some((Exported { data, is_coarser }, moment)) = self.export(format, FINE) else {
            self.toast("The sketch could not be saved");
            return;
        };
        let result = if may_replace {
            replace(path, &data)
        } else {
            save_new(path, &data)
        };
        match result {
            Ok(()) => {
                self.mark_kept(moment);
                self.toast(if is_coarser {
                    "Saved with less detail. SVG keeps all of it."
                } else {
                    "Sketch saved"
                });
            }
            Err(SaveError::Exists) => self.ask_replace(path, format),
            Err(e) => self.toast(&e.to_string()),
        }
    }

    fn ask_replace(self: &Rc<Self>, path: &Path, format: Format) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let (pad, path) = (self.clone(), path.to_path_buf());
        self.ask(
            &format!("Replace \"{name}\"?"),
            "A file with this name is already there.",
            "Replace",
            move || pad.write(&path, format, true),
        );
    }

    /// Asks a question, then runs `yes` if the user agrees. Cancel is the default.
    fn ask(&self, heading: &str, body: &str, agree: &str, yes: impl Fn() + 'static) {
        let dialog = adw::AlertDialog::new(Some(heading), Some(body));
        dialog.add_responses(&[("cancel", "Cancel"), ("yes", agree)]);
        dialog.set_response_appearance("yes", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        dialog.connect_response(Some("yes"), move |_, _| yes());
        dialog.present(self.window.upgrade().as_ref());
    }

    fn close(self: &Rc<Self>, window: &adw::Window) -> glib::Propagation {
        if self.sketch.borrow().is_unkept() {
            if window.visible_dialog().is_none() {
                let pad = self.clone();
                self.ask(
                    "Close without keeping this sketch?",
                    "It was not copied or saved.",
                    "Close",
                    move || {
                        let moment = pad.sketch.borrow().moment();
                        pad.sketch.borrow_mut().mark_kept(moment);
                        if let Some(w) = pad.window.upgrade() {
                            w.close();
                        }
                    },
                );
            }
            return glib::Propagation::Stop;
        }
        self.spot.remember(window.upcast_ref());
        self.logout.hold(false, REASON);
        glib::Propagation::Proceed
    }
}

/// The color from Settings.
fn first_color(starts: Option<&Starts>) -> Color {
    let chosen = starts.and_then(|s| s.choice("sketch-color", COLORS.map(|c| c.0)));
    COLORS[chosen.unwrap_or(0)].1
}

/// For when the one in use is deleted. Settings may have changed since the start.
fn first_color_now() -> Color {
    first_color(Starts::read(&starts::folder(), None).as_ref())
}

fn is_quick(color: Color) -> bool {
    COLORS.iter().any(|(_, quick)| *quick == color)
}

pub fn choose(button: &gtk::Button, is_chosen: bool) {
    if is_chosen {
        button.add_css_class("chosen");
    } else {
        button.remove_css_class("chosen");
    }
    // Screen readers hear it as pressed.
    button.update_state(&[gtk::accessible::State::Pressed(if is_chosen {
        gtk::AccessibleTristate::True
    } else {
        gtk::AccessibleTristate::False
    })]);
}

pub fn plain(label: &str) -> gtk::Button {
    gtk::Button::builder()
        .label(label)
        // Keeps the space bar from pressing a button by accident.
        .focus_on_click(false)
        .build()
}

/// A button with a sign, and a name for screen readers.
pub fn signed(sign: &str, name: &str) -> gtk::Button {
    let b = plain(sign);
    b.set_widget_name(name);
    b.update_property(&[gtk::accessible::Property::Label(name)]);
    b
}

/// A button with a small line of explanation.
fn with_note(label: &str, note: &str) -> gtk::Button {
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::Center)
        .build();
    words.append(&gtk::Label::new(Some(label)));
    let note_label = gtk::Label::new(Some(note));
    note_label.add_css_class("note");
    words.append(&note_label);
    let b = gtk::Button::builder()
        .child(&words)
        .name(label)
        .focus_on_click(false)
        .build();
    b.update_property(&[
        gtk::accessible::Property::Label(label),
        gtk::accessible::Property::Description(note),
    ]);
    b
}

/// A button that shows a color or a line width instead of words.
pub fn drawn(name: &str, paint: impl Fn(&cairo::Context, f64, f64) + 'static) -> gtk::Button {
    let picture = gtk::DrawingArea::new();
    picture.set_draw_func(move |_, cr, w, h| paint(cr, f64::from(w), f64::from(h)));
    picture.set_can_target(false);
    let b = gtk::Button::builder()
        .child(&picture)
        .name(name)
        .tooltip_text(name)
        .focus_on_click(false)
        .build();
    b.update_property(&[gtk::accessible::Property::Label(name)]);
    b
}

fn make_tools(spot: &Spot) -> (Tools, gtk::Box) {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .homogeneous(true)
        .spacing(4)
        .margin_start(6)
        .build();
    let row = |buttons: &[&gtk::Button]| {
        let row = gtk::Box::builder().homogeneous(true).spacing(4).build();
        for b in buttons {
            spot.keep_size(*b, (BUTTON, BUTTON), 44);
            row.append(*b);
        }
        column.append(&row);
    };
    let colors: Vec<_> = COLORS
        .iter()
        .map(|&(name, color)| drawn(name, move |cr, w, h| paint_dot(cr, w, h, color)))
        .collect();
    let widths: Vec<_> = WIDTHS
        .iter()
        .map(|&(name, _, max)| {
            let per_mm = spot.per_mm_cell();
            drawn(name, move |cr, w, h| {
                cr.set_source_rgb(0.1, 0.1, 0.15);
                cr.set_line_width((max * per_mm.get() / 2.0).max(1.5));
                cr.set_line_cap(cairo::LineCap::Round);
                cr.move_to(w * 0.2, h / 2.0);
                cr.line_to(w * 0.8, h / 2.0);
                let _ = cr.stroke();
            })
        })
        .collect();
    let tools = Tools {
        pan: plain("Pan"),
        all: plain("Show all"),
        smaller: signed("\u{2212}", "Zoom out"),
        percent: signed("100%", "Zoom 100%"),
        larger: signed("+", "Zoom in"),
        extra: plain("More"),
        eraser: plain("Eraser"),
        undo: plain("Undo"),
        redo: plain("Redo"),
        clear: plain("Clear"),
        close: plain("Close"),
        transparent: plain("Transparent"),
        fine: with_note("High resolution", "Larger in some apps"),
        export: [
            with_note("Copy", "to clipboard"),
            plain("Save PNG"),
            plain("Save SVG"),
        ],
        colors,
        widths,
    };
    tools.export[0].add_css_class("suggested-action");
    // As wide for 40% as for 100%, so that the button next to it never moves away
    // from under a finger.
    if let Some(text) = tools.percent.child().and_downcast::<gtk::Label>() {
        text.set_width_chars(5);
    }
    row(&tools.colors.iter().collect::<Vec<_>>());
    row(&tools
        .widths
        .iter()
        .chain([&tools.eraser])
        .collect::<Vec<_>>());
    row(&[&tools.undo, &tools.redo, &tools.clear]);
    row(&[&tools.export[1], &tools.export[2]]);
    row(&[&tools.transparent, &tools.fine]);
    row(&[&tools.close, &tools.export[0]]);
    (tools, column)
}

fn add_pad_style() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if DONE.replace(true) {
        return;
    }
    let css = gtk::CssProvider::new();
    css.load_from_string(
        ".tool-frame button.chosen { background: #cfe0ff; box-shadow: inset 0 0 0 3px #1a4fc4; }
         .tool-frame button .note { font-size: 0.75em; font-weight: normal; }
         .color-picker { background: #ffffff; }
         .color-hint { font-size: 0.75em; }
         toast button { min-width: 44px; min-height: 44px; }
         .extra-tools { background: #ffffff; padding: 6px; border: 2px solid #5a5a68; \
                        border-top-width: 0; border-right-width: 0; }
         .pen-check { background: #ffffff; padding: 16px; font-size: 1.1em; }",
    );
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ending_of_the_name_decides() {
        let go = |name: &str, wanted| target(Path::new(name), wanted);
        assert_eq!(
            go("/a/x.png", Format::Png),
            ("/a/x.png".into(), Format::Png)
        );
        assert_eq!(
            go("/a/x.SVG", Format::Png),
            ("/a/x.SVG".into(), Format::Svg)
        );
        assert_eq!(go("/a/x", Format::Svg), ("/a/x.svg".into(), Format::Svg));
        assert_eq!(
            go("/a/plan v1.2", Format::Png),
            ("/a/plan v1.2.png".into(), Format::Png)
        );
    }
}
