// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sketch pad: a small window for drawing on either own screen. The drawing
//! is sent to the clipboard or saved as a file. Nothing else keeps it.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
};

use adw::prelude::*;
use gtk::{cairo, gdk, gio, glib};
use ink_core::{
    PenStyle, Point, Rect,
    sketch::{Color, Line, Pen, Sketch},
};
use pdf_ink::{SaveError, replace, save_new};

use crate::{
    box_place::Sizes,
    export::{Export, FINE, paint_line},
    logout::Logout,
    palm::PalmGuard,
    paper::Paper,
    pen::{self, PenEvent, Phase},
    pen_check::PenCheck,
    tool_window::{Content, Spot, What, add_style, frame, on_click, pixels, watch_pointer},
    touches::Touches,
};

/// First size, and the smallest that has room for every button, in millimetres.
pub const PAD_SIZE: (f64, f64) = (270.0, 85.0);
pub const PAD_MIN: (f64, f64) = (135.0, 76.0);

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

const COLORS: [(&str, Color); 4] = [
    ("Black", Color(0x14, 0x14, 0x1c)),
    ("Blue", Color(0x1a, 0x4f, 0xc4)),
    ("Red", Color(0xc8, 0x1e, 0x1e)),
    ("Green", Color(0x1b, 0x7a, 0x36)),
];
/// Widths at the lightest and the full pressure, in millimetres.
const WIDTHS: [(&str, f64, f64); 3] = [
    ("Thin", 0.2, 0.8),
    ("Medium", 0.4, 1.6),
    ("Thick", 1.0, 4.0),
];
const ERASER_RADIUS: f64 = 1.5;
/// Side of a button. A fingertip needs about 9 mm.
const BUTTON: f64 = 9.0;
const REASON: &str = "A sketch was not sent or saved";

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

/// The finished lines around the view as a picture, so that a full sketch does
/// not slow the pen or panning down.
struct Picture {
    surface: cairo::ImageSurface,
    lines: Vec<Rc<Line>>,
    /// The part of the drawing in it, in the ink's own pixels.
    part: Rect,
    zoom: f64,
    scale: f64,
}

struct Tools {
    colors: Vec<gtk::Button>,
    widths: Vec<gtk::Button>,
    pan: gtk::Button,
    center: gtk::Button,
    eraser: gtk::Button,
    undo: gtk::Button,
    redo: gtk::Button,
    clear: gtk::Button,
    close: gtk::Button,
    transparent: gtk::Button,
    fine: gtk::Button,
    /// Send, Save PNG and Save SVG.
    export: [gtk::Button; 3],
}

struct Pad {
    window: glib::WeakRef<adw::Window>,
    spot: Rc<Spot>,
    canvas: gtk::DrawingArea,
    toasts: adw::ToastOverlay,
    tools: Tools,
    check: PenCheck,
    sketch: RefCell<Sketch>,
    paper: Rc<Paper>,
    guard: Rc<PalmGuard>,
    touches: RefCell<Touches>,
    is_pan: Cell<bool>,
    /// Where the pen or mouse that pans was last.
    pan_at: Cell<Option<Point>>,
    picture: RefCell<Option<Picture>>,
    color: Cell<usize>,
    width: Cell<usize>,
    is_eraser: Cell<bool>,
    is_transparent: Cell<bool>,
    /// Send with more pixels than the screen has.
    is_fine: Cell<bool>,
    /// While the pen is down: whether it erases.
    erasing: Cell<Option<bool>>,
    eraser_at: Cell<Option<Point>>,
    logout: Rc<Logout>,
}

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
    let corner = pad
        .canvas
        .compute_point(&pad.window.upgrade()?, &gtk::graphene::Point::new(0.0, 0.0))?;
    let (x, y) = (f64::from(corner.x()), f64::from(corner.y()));
    let ink = pad.paper.on_screen(&ink);
    Some(Rect {
        x0: ink.x0 + x,
        y0: ink.y0 + y,
        x1: ink.x1 + x,
        y1: ink.y1 + y,
    })
}

/// Whether the open sketch has ink that was not sent or saved. For tests.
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
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&over));
    let middle = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    middle.append(&toasts);
    middle.append(&column);

    let reset = plain("Reset size");
    let check_button = plain("Check pen");
    let content = frame(
        window.upcast_ref(),
        &guard,
        &spot,
        &middle,
        &[&tools.pan, &tools.center, &check_button, &reset],
    );
    window.set_content(Some(&content));

    let pad = Rc::new(Pad {
        window: window.downgrade(),
        spot: spot.clone(),
        canvas,
        toasts,
        tools,
        check,
        sketch: RefCell::default(),
        paper: spot.paper.clone(),
        guard: guard.clone(),
        touches: RefCell::default(),
        is_pan: Cell::new(false),
        pan_at: Cell::new(None),
        picture: RefCell::default(),
        color: Cell::new(0),
        width: Cell::new(1),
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
        (&check_button, (|p| p.check.toggle()) as fn(&Rc<Pad>)),
        (&reset, |p| {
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
            move |area, cr, w, h| {
                if let Some(pad) = weak.upgrade() {
                    // Drawing errors are not worth a crash.
                    let _ = pad.paint(area, cr, w, h);
                }
            }
        });
        self.canvas.connect_resize({
            let weak = weak.clone();
            move |_, w, h| {
                if let Some(pad) = weak.upgrade() {
                    pad.paper.resized(f64::from(w), f64::from(h));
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
        watch_pointer(window.upcast_ref(), guard);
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
        for (i, b) in tools.colors.iter().enumerate() {
            on_click(
                b,
                guard,
                self.with(move |p| {
                    p.color.set(i);
                    p.is_eraser.set(false);
                    p.is_pan.set(false);
                    p.refresh();
                }),
            );
        }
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
            (&tools.center, |p| {
                if let Some(ink) = p.sketch.borrow().bounds() {
                    p.paper.center(&ink);
                }
            }),
            (&tools.transparent, |p| {
                p.is_transparent.set(!p.is_transparent.get());
            }),
            (&tools.fine, |p| {
                p.is_fine.set(!p.is_fine.get());
            }),
            (&tools.undo, |p| p.sketch.borrow_mut().undo()),
            (&tools.redo, |p| p.sketch.borrow_mut().redo()),
            (&tools.clear, |p| p.sketch.borrow_mut().clear()),
            (&tools.close, |p| {
                if let Some(w) = p.window.upgrade() {
                    w.close();
                }
            }),
            (&tools.export[0], Self::send),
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
            match key.to_lower() {
                gdk::Key::Escape => {
                    if let Some(w) = pad.window.upgrade() {
                        w.close();
                    }
                }
                gdk::Key::z if has_control && state.contains(gdk::ModifierType::SHIFT_MASK) => {
                    pad.sketch.borrow_mut().redo();
                }
                gdk::Key::z if has_control => pad.sketch.borrow_mut().undo(),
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
                    pad.canvas.queue_draw();
                }
            }),
            // Panning reaches everything.
            keeps_size: Box::new(|| false),
        }
    }

    fn current_pen(&self) -> Pen {
        let (_, min, max) = WIDTHS[self.width.get()];
        Pen {
            color: COLORS[self.color.get()].1,
            style: PenStyle {
                min_width: min * self.paper.per_mm(),
                max_width: max * self.paper.per_mm(),
            },
        }
    }

    fn pen(&self, event: &PenEvent<'_>) {
        if event.phase == Phase::Down {
            // Fingers that were panning were a palm.
            let back = self.touches.borrow_mut().pen_came();
            if let Some(Point { x, y }) = back {
                self.paper.move_ink(x, y);
            }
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
                self.paper.pan(at.x - last.x, at.y - last.y);
            }
        }
        if matches!(event.phase, Phase::Up | Phase::Cancel) {
            self.pan_at.set(None);
        }
        self.canvas.queue_draw();
        true
    }

    /// Fingers pan. They never draw.
    fn finger(&self, event: &gdk::Event) {
        use gdk::EventType as E;
        let kind = event.event_type();
        if !matches!(
            kind,
            E::TouchBegin | E::TouchUpdate | E::TouchEnd | E::TouchCancel
        ) || self.check.is_open()
        {
            return;
        }
        let Some((x, y)) = event.position() else {
            return;
        };
        let (at, now) = (Point::new(x, y), glib::monotonic_time());
        let id = {
            use glib::translate::ToGlibPtr;
            let sequence = event.event_sequence();
            let pointer: *const gdk::ffi::GdkEventSequence = sequence.to_glib_none().0;
            pointer as usize
        };
        let is_pen_near = self.guard.pen_active(now);
        let mut touches = self.touches.borrow_mut();
        let by = match kind {
            E::TouchBegin => {
                touches.begin(id, at, now, is_pen_near);
                None
            }
            E::TouchUpdate if is_pen_near => {
                let back = touches.pen_came();
                if let Some(Point { x, y }) = back {
                    self.paper.move_ink(x, y);
                    self.canvas.queue_draw();
                }
                return;
            }
            E::TouchUpdate => touches.moved(id, at, self.is_pan.get(), self.spot.per_mm()),
            _ => {
                touches.end(id);
                None
            }
        };
        if let Some(Point { x, y }) = by {
            self.paper.pan(x, y);
            self.canvas.queue_draw();
        }
    }

    fn erase(&self, event: &PenEvent<'_>) {
        let radius = ERASER_RADIUS * self.paper.per_mm();
        let mut sketch = self.sketch.borrow_mut();
        for s in event.samples {
            let at = Point::new(s.x, s.y);
            self.eraser_at.set(Some(at));
            sketch.erase(self.paper.to_ink(at), radius);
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
        for (all, chosen) in [
            (&tools.colors, self.color.get()),
            (&tools.widths, self.width.get()),
        ] {
            for (i, b) in all.iter().enumerate() {
                choose(
                    b,
                    i == chosen && !self.is_eraser.get() && !self.is_pan.get(),
                );
            }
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
        tools.undo.set_sensitive(sketch.can_undo());
        tools.redo.set_sensitive(sketch.can_redo());
        for b in tools.export.iter().chain([&tools.clear, &tools.center]) {
            b.set_sensitive(!sketch.is_empty());
        }
        self.logout.hold(sketch.is_unkept(), REASON);
        self.canvas.queue_draw();
    }

    fn paint(
        &self,
        area: &gtk::DrawingArea,
        cr: &cairo::Context,
        width: i32,
        height: i32,
    ) -> Result<(), cairo::Error> {
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.paint()?;
        let sketch = self.sketch.borrow();
        let shift = self.paper.shift();
        let scale = area
            .native()
            .and_then(|n| n.surface())
            .map_or(1.0, |s| s.scale());
        self.update_picture(sketch.lines(), (width, height), scale)?;
        if let Some(picture) = self.picture.borrow().as_ref() {
            // On whole pixels of the screen, or it would be blurred.
            let whole = |v: f64| (v * scale).round() / scale;
            let corner = self.paper.on_screen(&picture.part);
            cr.set_source_surface(&picture.surface, whole(corner.x0), whole(corner.y0))?;
            cr.paint()?;
        }
        if let Some(line) = sketch.live_line() {
            cr.save()?;
            cr.translate(shift.x, shift.y);
            cr.scale(self.paper.zoom(), self.paper.zoom());
            paint_line(cr, &line)?;
            cr.restore()?;
        }
        if let Some(at) = self.eraser_at.get() {
            cr.set_source_rgb(0.45, 0.45, 0.5);
            cr.set_line_width(1.5);
            let radius = ERASER_RADIUS * self.spot.per_mm();
            cr.arc(at.x, at.y, radius, 0.0, std::f64::consts::TAU);
            cr.stroke()?;
        }
        self.paper.paint_arrows(cr, sketch.bounds().as_ref())
    }

    /// Adds only the new lines to the picture, if nothing else changed.
    fn update_picture(
        &self,
        lines: &[Rc<Line>],
        size: (i32, i32),
        scale: f64,
    ) -> Result<(), cairo::Error> {
        let zoom = self.paper.zoom();
        let (width, height) = (f64::from(size.0), f64::from(size.1));
        // The view and some space around it, in the ink's pixels.
        let part = |around: f64| Rect {
            x0: self.paper.to_ink(Point::new(-width * around, 0.0)).x,
            y0: self.paper.to_ink(Point::new(0.0, -height * around)).y,
            x1: self.paper.to_ink(Point::new(width * (1.0 + around), 0.0)).x,
            y1: self
                .paper
                .to_ink(Point::new(0.0, height * (1.0 + around)))
                .y,
        };
        let view = part(0.0);
        let mut kept = self.picture.borrow_mut();
        let still_good = kept.as_ref().is_some_and(|p| {
            p.part.union(&view) == p.part
                && (p.scale - scale).abs() < 1e-9
                && (p.zoom - zoom).abs() < 1e-9
                && p.lines.len() <= lines.len()
                && p.lines.iter().zip(lines).all(|(a, b)| Rc::ptr_eq(a, b))
        });
        if !still_good {
            *kept = None;
            let part = part(0.25);
            let real = |v: f64| pixels(v * zoom * scale).max(1);
            let surface = cairo::ImageSurface::create(
                cairo::Format::ARgb32,
                real(part.width()),
                real(part.height()),
            )?;
            surface.set_device_scale(scale, scale);
            *kept = Some(Picture {
                surface,
                lines: Vec::new(),
                part,
                zoom,
                scale,
            });
        }
        if let Some(picture) = kept.as_mut() {
            let new = &lines[picture.lines.len()..];
            if !new.is_empty() {
                let cr = cairo::Context::new(&picture.surface)?;
                cr.scale(zoom, zoom);
                cr.translate(-picture.part.x0, -picture.part.y0);
                for line in new.iter().filter(|l| l.bounds.intersects(&picture.part)) {
                    paint_line(&cr, line)?;
                }
                picture.lines.extend_from_slice(new);
            }
        }
        Ok(())
    }

    /// The sketch in a file format, and which moment of it that is. A PNG has
    /// `dots` in a millimetre.
    fn export(&self, format: Format, dots: f64) -> Option<(Vec<u8>, u64)> {
        let sketch = self.sketch.borrow();
        let export = Export {
            lines: sketch.lines(),
            per_mm: self.paper.per_mm(),
            transparent: self.is_transparent.get(),
        };
        let data = match format {
            Format::Png => export.png(dots, self.spot.per_mm())?,
            Format::Svg => export.svg()?.into_bytes(),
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

    fn send(self: &Rc<Self>) {
        // Most apps show one pixel of a picture for each of the screen's, so with
        // the screen's own resolution it is as large as it was drawn.
        let dots = if self.is_fine.get() {
            FINE
        } else {
            self.spot.per_mm()
        };
        let done = self.export(Format::Png, dots).and_then(|(png, moment)| {
            // Only this format, so that GNOME keeps exactly this picture for
            // pasting after the program has ended.
            let content =
                gdk::ContentProvider::for_bytes("image/png", &glib::Bytes::from_owned(png));
            let clipboard = self.canvas.clipboard();
            clipboard.set_content(Some(&content)).ok().map(|()| moment)
        });
        match done {
            Some(moment) => {
                self.mark_kept(moment);
                self.toast("Sketch copied. Paste it with Ctrl+V.");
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
        let Some((data, moment)) = self.export(format, FINE) else {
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
                self.toast("Sketch saved");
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
                    "It was not sent or saved.",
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

fn choose(button: &gtk::Button, is_chosen: bool) {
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

fn plain(label: &str) -> gtk::Button {
    gtk::Button::builder()
        .label(label)
        // Keeps the space bar from pressing a button by accident.
        .focus_on_click(false)
        .build()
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
fn drawn(name: &str, paint: impl Fn(&cairo::Context, f64, f64) + 'static) -> gtk::Button {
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
        .map(|&(name, Color(r, g, b))| {
            drawn(name, move |cr, w, h| {
                let part = |v: u8| f64::from(v) / 255.0;
                cr.set_source_rgb(part(r), part(g), part(b));
                let radius = (w.min(h) / 2.0).min(14.0);
                cr.arc(w / 2.0, h / 2.0, radius, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
            })
        })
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
        center: plain("Center"),
        eraser: plain("Eraser"),
        undo: plain("Undo"),
        redo: plain("Redo"),
        clear: plain("Clear"),
        close: plain("Close"),
        transparent: plain("Transparent"),
        fine: with_note("High resolution", "Larger in some apps"),
        export: [plain("Send"), plain("Save PNG"), plain("Save SVG")],
        colors,
        widths,
    };
    tools.export[0].add_css_class("suggested-action");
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
