// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The blank box the user signs in. A small window on either own screen that can
//! be moved and resized, with everything around it still usable.
//!
//! The InkDock extension places it and keeps it on top. Without the extension it
//! still opens on the right screen, but other windows can cover it.

use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use gtk::{cairo, gdk, glib};
use ink_core::{Ink, PenStyle, Point, Rect, Stroke};

use crate::{
    box_place::{DEFAULT_SIZE, MIN_SIZE, Sizes},
    palm::PalmGuard,
    paper::Paper,
    pen::{self, PenEvent},
    tool_window::{Content, Spot, What, add_style, frame, on_click, watch_pointer},
};

const WHAT: What = What {
    title: "Signing box",
    file: "signing-box.ini",
    sizes: Sizes {
        usual: DEFAULT_SIZE,
        smallest: MIN_SIZE,
    },
    on_top: true,
};
/// Line width on the box, in millimetres.
const MIN_LINE: f64 = 0.4;
const MAX_LINE: f64 = 1.6;
/// Smallest writing area.
const MIN_AREA: (f64, f64) = (62.0, 18.0);

/// A finished signature: filled shapes and the box around them.
pub struct Signature {
    pub shapes: Vec<Vec<Point>>,
    pub bounds: Rect,
}

struct State {
    ink: RefCell<Ink>,
    paper: Rc<Paper>,
    style: PenStyle,
    guard: Rc<PalmGuard>,
}

impl State {
    fn new(style: PenStyle, paper: Rc<Paper>) -> Self {
        Self {
            ink: RefCell::default(),
            paper,
            style,
            guard: Rc::default(),
        }
    }

    /// Applies one pen step. Returns true if the picture changed.
    fn handle(&self, event: &PenEvent<'_>) -> bool {
        let mut ink = self.ink.borrow_mut();
        self.paper.follow(event, |sample, is_new| {
            if is_new {
                ink.strokes.push(Stroke::new());
            }
            if let Some(stroke) = ink.strokes.last_mut() {
                stroke.push(sample);
            }
        })
    }

    fn clear(&self) {
        self.ink.borrow_mut().clear();
        self.paper.lift();
    }

    fn take(&self) -> Option<Signature> {
        let mut ink = self.ink.borrow_mut();
        let bounds = ink.bounds(&self.style);
        let shapes = ink.outline(&self.style);
        ink.clear();
        bounds.map(|bounds| Signature { shapes, bounds })
    }
}

/// Lets the owner bring the box back or close it early.
pub struct SigningBox {
    window: gtk::Window,
}

impl SigningBox {
    pub fn present(&self) {
        self.window.present();
    }

    pub fn window(&self) -> &gtk::Window {
        &self.window
    }

    /// Closing counts as Cancel.
    pub fn close(&self) {
        self.window.close();
    }
}

/// Opens the box. `done` runs exactly once, with `None` for Cancel.
pub fn open(
    app: &gtk::Application,
    parent: &impl IsA<gtk::Window>,
    done: impl FnOnce(Option<Signature>) + 'static,
) -> SigningBox {
    add_style();
    let spot = Rc::new(Spot::find(&WHAT, Some(parent.upcast_ref())));
    let px = spot.paper.per_mm();
    let style = PenStyle {
        min_width: MIN_LINE * px,
        max_width: MAX_LINE * px,
    };
    let state = Rc::new(State::new(style, spot.paper.clone()));
    let done = Rc::new(RefCell::new(Some(done)));

    let area = gtk::DrawingArea::builder()
        .hexpand(true)
        .vexpand(true)
        .build();
    spot.keep_size(&area, MIN_AREA, 0);
    area.set_cursor_from_name(Some("crosshair"));
    area.set_draw_func({
        let state = state.clone();
        move |_, cr, w, h| draw(cr, f64::from(w), f64::from(h), &state)
    });
    area.connect_resize({
        let state = state.clone();
        move |_, w, h| state.paper.resized(f64::from(w), f64::from(h))
    });

    let accept = big_button("Accept", "suggested-action");
    accept.set_sensitive(false);
    let clear = big_button("Clear", "");
    let cancel = big_button("Cancel", "");
    let buttons = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .homogeneous(true)
        .spacing(4)
        .margin_start(6)
        .build();
    for b in [&accept, &clear, &cancel] {
        buttons.append(b);
    }
    let middle = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    middle.append(&area);
    middle.append(&buttons);

    let window = gtk::Window::builder()
        .application(app)
        .title(&spot.title)
        .decorated(false)
        .css_classes(["tool-window"])
        .build();
    // Keeps the box above the PDF. Without the extension GNOME would also put it
    // on the PDF's screen, so then only when it belongs there anyway.
    if spot.with_shell || !spot.is_lower() {
        window.set_transient_for(Some(parent));
    }
    let reset = gtk::Button::builder()
        .label("Reset size")
        .focus_on_click(false)
        .build();
    let content = frame(&window, &state.guard, &spot, &middle, &[&reset]);
    window.set_child(Some(&content));
    spot.set_content(Content {
        changed: Box::new({
            let area = area.downgrade();
            move || {
                if let Some(area) = area.upgrade() {
                    area.queue_draw();
                }
            }
        }),
        keeps_size: Box::new({
            let state = state.clone();
            move || !state.ink.borrow().is_empty()
        }),
        // Nothing can be out of sight, so the ink stays where it is.
        keeps_middle: false,
    });

    pen::attach(&area, &state.guard, {
        let (state, area, accept) = (state.clone(), area.clone(), accept.clone());
        move |event| {
            if state.handle(&event) {
                accept.set_sensitive(true);
                area.queue_draw();
            }
        }
    });
    watch_pointer(&window, &state.guard);

    let finish = {
        let (state, spot, window) = (state.clone(), spot.clone(), window.downgrade());
        Rc::new(move |keep: bool| {
            let window = window.upgrade();
            // Only the first call counts. Closing the window calls this again.
            let Some(done) = done.borrow_mut().take() else {
                return;
            };
            if let Some(w) = &window {
                spot.remember(w);
            }
            done(state.take().filter(|_| keep));
            if let Some(w) = window {
                w.destroy();
            }
        })
    };
    on_click(&accept, &state.guard, {
        let finish = finish.clone();
        move || finish(true)
    });
    on_click(&cancel, &state.guard, {
        let finish = finish.clone();
        move || finish(false)
    });
    on_click(&clear, &state.guard, {
        let (state, area, accept) = (state.clone(), area.clone(), accept.clone());
        move || {
            state.clear();
            accept.set_sensitive(false);
            area.queue_draw();
        }
    });
    on_click(&reset, &state.guard, {
        let (spot, window) = (spot.clone(), window.downgrade());
        move || {
            if let Some(w) = window.upgrade() {
                spot.reset(&w);
            }
        }
    });
    window.connect_close_request({
        let finish = finish.clone();
        move |_| {
            finish(false);
            glib::Propagation::Stop
        }
    });
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape {
            finish(false);
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(keys);

    let at = spot.first_place();
    window.set_default_size(at.width, at.height);
    spot.show(&window, at);
    SigningBox { window }
}

fn big_button(label: &str, class: &str) -> gtk::Button {
    let b = gtk::Button::builder()
        .label(label)
        .width_request(120)
        .height_request(44)
        // Keeps the space bar from pressing a button by accident.
        .focus_on_click(false)
        .build();
    if !class.is_empty() {
        b.add_css_class(class);
    }
    b
}

fn draw(cr: &cairo::Context, w: f64, h: f64, state: &State) {
    // Drawing errors leave the context unusable but are not worth a crash.
    let _ = paint(cr, w, h, state);
}

fn paint(cr: &cairo::Context, w: f64, h: f64, state: &State) -> Result<(), cairo::Error> {
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.paint()?;
    let line = h * 0.75;
    cr.set_source_rgb(0.75, 0.75, 0.78);
    cr.set_line_width(1.5);
    cr.move_to(w * 0.06, line);
    cr.line_to(w * 0.94, line);
    cr.stroke()?;
    let ink = state.ink.borrow();
    let shift = state.paper.shift();
    if ink.is_empty() {
        cr.set_source_rgb(0.45, 0.45, 0.5);
        cr.set_font_size(16.0);
        cr.move_to(w * 0.06, line + 22.0);
        cr.show_text("Sign above the line")?;
    }
    cr.set_source_rgb(0.04, 0.04, 0.16);
    cr.save()?;
    cr.translate(shift.x, shift.y);
    cr.scale(state.paper.scale(), state.paper.scale());
    fill(cr, &ink.outline(&state.style))?;
    cr.restore()?;
    state
        .paper
        .paint_arrows(cr, ink.bounds(&state.style).as_ref())
}

/// Fills shapes with the current colour.
pub fn fill(cr: &cairo::Context, shapes: &[Vec<Point>]) -> Result<(), cairo::Error> {
    add_shapes(cr, shapes);
    cr.fill()
}

/// Adds shapes to what is filled next.
pub fn add_shapes(cr: &cairo::Context, shapes: &[Vec<Point>]) {
    for shape in shapes {
        for (i, p) in shape.iter().enumerate() {
            if i == 0 {
                cr.move_to(p.x, p.y);
            } else {
                cr.line_to(p.x, p.y);
            }
        }
        cr.close_path();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the pieces of a line meet, its soft edge must not be painted twice, or
    /// there are dots. The signature, the sketch pad and its pictures all use `fill`.
    #[test]
    fn the_pieces_of_a_line_do_not_show() {
        let painted = |radius: f64, pieces: u32| {
            let mut ink = Ink::default();
            let mut stroke = ink_core::Stroke::new();
            for i in 0..=pieces {
                let part = f64::from(i) / f64::from(pieces);
                stroke.push(Sample {
                    x: 10.3 + 200.6 * part,
                    y: 12.7 + 54.5 * part,
                    pressure: 0.5,
                });
            }
            ink.strokes.push(stroke);
            let style = PenStyle {
                min_width: 2.0 * radius,
                max_width: 2.0 * radius,
            };
            let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 240, 90).unwrap();
            let cr = cairo::Context::new(&surface).unwrap();
            fill(&cr, &ink.outline(&style)).unwrap();
            drop(cr);
            surface.data().unwrap().to_vec()
        };
        for radius in [0.8, 1.5, 3.0, 8.0] {
            let whole = painted(radius, 1);
            for pieces in [45, 350] {
                let most = whole
                    .iter()
                    .zip(painted(radius, pieces))
                    .map(|(a, b)| a.abs_diff(b))
                    .max();
                // The tips have corners, so a piece is a little narrower.
                assert!(most < Some(40), "{radius} {pieces}: {most:?}");
            }
        }
    }
    use crate::pen::Phase;
    use ink_core::Sample;

    fn state() -> State {
        let style = PenStyle {
            min_width: 2.0,
            max_width: 8.0,
        };
        let s = State::new(style, Rc::new(Paper::new(6.0)));
        s.paper.resized(600.0, 200.0);
        s
    }
    fn step(s: &State, phase: Phase, x: f64) -> bool {
        s.handle(&PenEvent {
            phase,
            samples: &[Sample {
                x,
                y: 10.0,
                pressure: 0.5,
            }],
            eraser: false,
            side_button: false,
        })
    }

    #[test]
    fn a_stroke_becomes_a_signature_and_the_ink_is_gone() {
        let s = state();
        assert!(step(&s, Phase::Down, 0.0));
        assert!(step(&s, Phase::Move, 50.0));
        assert!(step(&s, Phase::Up, 100.0));
        let got = s.take().unwrap();
        assert!(got.bounds.width() > 100.0 && !got.shapes.is_empty());
        assert!(s.ink.borrow().is_empty());
        assert!(s.take().is_none());
    }

    #[test]
    fn hovering_after_the_pen_lifts_draws_nothing() {
        let s = state();
        step(&s, Phase::Down, 0.0);
        step(&s, Phase::Up, 10.0);
        assert!(!step(&s, Phase::Move, 500.0));
        assert!(s.take().unwrap().bounds.x1 < 20.0);
    }

    #[test]
    fn a_cancelled_stroke_keeps_its_ink() {
        let s = state();
        step(&s, Phase::Down, 0.0);
        step(&s, Phase::Move, 40.0);
        assert!(!s.handle(&PenEvent {
            phase: Phase::Cancel,
            samples: &[],
            eraser: false,
            side_button: false,
        }));
        assert!(s.take().unwrap().bounds.width() > 40.0);
    }

    fn sign(s: &State) {
        step(s, Phase::Down, 300.0);
        step(s, Phase::Up, 500.0);
    }

    #[test]
    fn resizing_keeps_the_ink_whole() {
        let s = state();
        sign(&s);
        let before = s.ink.borrow().clone();
        s.paper.resized(250.0, 100.0);
        assert!(s.ink.borrow().clone() == before);
        assert_eq!(s.paper.shift(), Point::default());
        let bounds = s.ink.borrow().bounds(&s.style);
        assert!(
            s.paper
                .view()
                .hides(ink_core::Side::Right, &bounds.unwrap())
        );
        // From the left, the ink moves in the box and so not on the screen.
        s.paper.hold(true, false);
        s.paper.resized(350.0, 100.0);
        step(&s, Phase::Down, 110.0);
        step(&s, Phase::Up, 120.0);
        let x = s.ink.borrow().strokes[1].samples()[0].x;
        assert!((x - 10.0).abs() < 1e-9);
    }

    #[test]
    fn the_signature_does_not_depend_on_the_box() {
        let sizes = [(600.0, 200.0), (1900.0, 500.0), (520.0, 60.0)];
        let made: Vec<_> = sizes
            .iter()
            .map(|&(w, h)| {
                let s = state();
                s.paper.resized(w, h);
                sign(&s);
                // Also when most of it is out of sight.
                s.paper.resized(320.0, 30.0);
                s.take().unwrap()
            })
            .collect();
        for m in &made {
            // Trimmed to the ink: 200 long plus the line's own width.
            assert!(m.bounds.width() > 200.0 && m.bounds.width() < 210.0);
            assert!(m.bounds.height() < 10.0);
            assert_eq!(m.bounds, made[0].bounds);
            assert_eq!(m.shapes, made[0].shapes);
        }
    }

    #[test]
    fn ink_stops_at_the_edge_of_the_writing_area() {
        let s = state();
        step(&s, Phase::Down, 500.0);
        for x in [590.0, 640.0, 700.0] {
            step(&s, Phase::Move, x);
        }
        // Coming back starts a new line instead of joining the two.
        step(&s, Phase::Move, 550.0);
        step(&s, Phase::Up, 540.0);
        assert_eq!(s.ink.borrow().strokes.len(), 2);
        assert!(s.ink.borrow().bounds(&s.style).unwrap().x1 < 600.0);
    }

    #[test]
    fn strokes_stay_separate() {
        let s = state();
        for x in [0.0, 200.0] {
            step(&s, Phase::Down, x);
            step(&s, Phase::Up, x + 10.0);
        }
        assert_eq!(s.ink.borrow().strokes.len(), 2);
    }
}
