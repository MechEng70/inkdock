// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The area a pen writes on: a window onto a larger canvas. Resizing the window
//! never moves the ink on the screen. Only panning and zooming do. How that works
//! is in [`View`], which knows nothing about pens.

use std::cell::Cell;

use gtk::cairo;
use ink_core::{Point, Rect, Sample, Side, View, view::SIDES};

use crate::pen::{PenEvent, Phase};

/// Size of the canvas, in millimetres. The view starts in its middle.
const CANVAS: (f64, f64) = (900.0, 600.0);
/// Room around the ink when all of it is shown, in millimetres of the screen.
const MARGIN: f64 = 3.0;
/// How long an arrow is, in pixels. It is twice as wide.
const ARROW: f64 = 14.0;

pub struct Paper {
    drawing: Cell<bool>,
    /// The pen is down but outside the area.
    outside: Cell<bool>,
    /// 1 unit is a pixel of the ink. More than one of the screen go into it on a
    /// screen with other pixels, so that lines keep their real size.
    view: Cell<View>,
    /// Whether the right and the bottom edge stay where they are on the screen
    /// while the size changes. Otherwise it is the left and the top edge.
    held: Cell<(bool, bool)>,
    /// On its way to another screen, this stays in the middle instead.
    middle: Cell<Option<Point>>,
    /// The view before the fingers that move it now came.
    before: Cell<Option<View>>,
    /// Whether the space beside the canvas takes no ink.
    has_edge: Cell<bool>,
    per_mm: f64,
}

impl Paper {
    /// `per_mm` is the number of the ink's pixels in a millimetre.
    pub fn new(per_mm: f64) -> Self {
        Self {
            drawing: Cell::default(),
            outside: Cell::default(),
            view: Cell::default(),
            held: Cell::default(),
            middle: Cell::default(),
            before: Cell::default(),
            has_edge: Cell::default(),
            per_mm,
        }
    }

    /// Pixels of the ink in a millimetre.
    pub fn per_mm(&self) -> f64 {
        self.per_mm
    }

    /// From here on only the canvas takes ink. The space beside it is to look
    /// different then.
    pub fn show_edge(&self) {
        self.has_edge.set(true);
    }

    pub fn view(&self) -> View {
        self.view.get()
    }

    /// Changes the view because the user wants to. What fingers did before stays.
    pub fn look(&self, change: impl FnOnce(&mut View)) {
        self.before.set(None);
        self.look_by_fingers(change);
    }

    /// The same, but it can be taken back.
    pub fn look_by_fingers(&self, change: impl FnOnce(&mut View)) {
        self.middle.set(None);
        self.change(change);
    }

    fn change(&self, change: impl FnOnce(&mut View)) {
        let mut view = self.view.get();
        change(&mut view);
        self.view.set(view);
    }

    /// Passes on the readings that are on the paper, in the ink's own
    /// coordinates. The second value says whether a new line starts there.
    /// Returns true if there were any.
    pub fn follow(&self, event: &PenEvent<'_>, mut add: impl FnMut(Sample, bool)) -> bool {
        match event.phase {
            Phase::Down => {
                self.drawing.set(true);
                self.outside.set(true);
                self.middle.set(None);
            }
            Phase::Cancel => {
                // Keep what was drawn. A lost pen should not lose ink.
                self.drawing.set(false);
                return false;
            }
            Phase::Move | Phase::Up if !self.drawing.get() => return false,
            Phase::Move | Phase::Up => {}
        }
        let view = self.view();
        let (width, height) = view.area();
        // Zoomed out, there is space beside the canvas.
        let sheet = view.sheet().filter(|_| self.has_edge.get());
        let is_on_canvas = |p: Point| sheet.is_none_or(|sheet| sheet.contains(p));
        let mut changed = false;
        for s in event.samples {
            let at = view.to_sheet(Point::new(s.x, s.y));
            // Like paper: what runs over the edge leaves no ink.
            if !((0.0..=width).contains(&s.x) && (0.0..=height).contains(&s.y) && is_on_canvas(at))
            {
                self.outside.set(true);
                continue;
            }
            let Point { x, y } = at;
            add(Sample { x, y, ..*s }, self.outside.replace(false));
            changed = true;
        }
        if event.phase == Phase::Up {
            self.drawing.set(false);
        }
        changed
    }

    /// Which edges stay in place when the size changes from now on.
    pub fn hold(&self, right: bool, bottom: bool) {
        self.held.set((right, bottom));
    }

    /// The user takes the frame. From here on the ink stays on the screen.
    pub fn grip(&self, right: bool, bottom: bool) {
        self.middle.set(None);
        self.hold(right, bottom);
    }

    /// What is in the middle now stays there on the next screen, whatever size
    /// the window gets.
    pub fn hold_middle(&self) {
        self.middle.set(Some(self.view().part().center()));
    }

    /// Notes a new size. The ink stays where it is on the screen, also when it
    /// is out of sight then.
    pub fn resized(&self, width: f64, height: f64) {
        self.before.set(None);
        self.change(|view| {
            let size = (CANVAS.0 * self.per_mm, CANVAS.1 * self.per_mm);
            let Some((dx, dy)) = view.set_area((width, height), size) else {
                return;
            };
            if let Some(middle) = self.middle.get() {
                view.center(middle);
                return;
            }
            let (right, bottom) = self.held.get();
            view.shift_by(if right { dx } else { 0.0 }, if bottom { dy } else { 0.0 });
        });
    }

    /// Moves the ink on the screen, without any limit.
    pub fn move_ink(&self, dx: f64, dy: f64) {
        if self.middle.get().is_none() {
            self.change(|view| view.shift_by(dx, dy));
        }
    }

    /// The canvas goes to a screen with other pixels.
    pub fn set_base(&self, base: f64) {
        self.before.set(None);
        self.change(|view| {
            view.set_base(base);
            if let Some(middle) = self.middle.get() {
                view.center(middle);
            }
        });
    }

    /// Pixels of the screen for one of the ink's.
    pub fn scale(&self) -> f64 {
        self.view().scale()
    }

    pub fn shift(&self) -> Point {
        self.view().shift()
    }

    /// Room around the ink when all of it is shown, in pixels of the screen.
    fn margin(&self) -> f64 {
        let view = self.view();
        // Real millimetres, whatever the zoom.
        MARGIN * self.per_mm * view.scale() / view.zoom()
    }

    /// Shows all ink, or goes back.
    pub fn toggle_all(&self, ink: &Rect) {
        let margin = self.margin();
        self.look(|view| view.toggle_all(ink, margin));
    }

    /// Fits all ink again, after the window has changed.
    pub fn fit_again(&self, ink: &Rect) {
        self.before.set(None);
        let margin = self.margin();
        self.change(|view| view.fit(ink, margin));
    }

    /// Fingers start to move the view.
    pub fn note_view(&self) {
        self.before.set(Some(self.view()));
    }

    /// They were a palm. Puts everything back.
    pub fn take_back(&self) {
        if let Some(view) = self.before.take() {
            self.view.set(view);
        }
    }

    /// The pen is no longer drawing.
    pub fn lift(&self) {
        self.drawing.set(false);
    }

    /// The points of the arrows, with the angle they point at.
    fn arrows(&self, ink: Option<&Rect>) -> impl Iterator<Item = (Side, Point, f64)> {
        const GAP: f64 = 6.0;
        let view = self.view();
        let (w, h) = view.area();
        let ink = ink.copied();
        SIDES
            .into_iter()
            .filter(move |side| ink.is_some_and(|ink| view.hides(*side, &ink)))
            .map(move |side| {
                let (x, y, angle) = match side {
                    Side::Right => (w - GAP, h / 2.0, 0.0),
                    Side::Bottom => (w / 2.0, h - GAP, 90.0),
                    Side::Left => (GAP, h / 2.0, 180.0),
                    Side::Top => (w / 2.0, GAP, 270.0),
                };
                (side, Point::new(x, y), angle)
            })
    }

    /// The arrow at this place, or not further from it than `reach`.
    pub fn arrow_at(&self, ink: Option<&Rect>, at: Point, reach: f64) -> Option<Side> {
        self.arrows(ink)
            .map(|(side, tip, angle)| {
                let (sin, cos) = f64::to_radians(angle).sin_cos();
                let middle = Point::new(tip.x - cos * ARROW / 2.0, tip.y - sin * ARROW / 2.0);
                (side, middle.distance(at))
            })
            .filter(|(_, far)| *far <= ARROW + reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(side, _)| side)
    }

    /// Shows with small arrows where ink is out of sight.
    pub fn paint_arrows(
        &self,
        cr: &cairo::Context,
        ink: Option<&Rect>,
    ) -> Result<(), cairo::Error> {
        for (_, tip, angle) in self.arrows(ink) {
            cr.save()?;
            cr.translate(tip.x, tip.y);
            cr.rotate(angle.to_radians());
            cr.move_to(0.0, 0.0);
            cr.line_to(-ARROW, -ARROW);
            cr.line_to(-ARROW, ARROW);
            cr.close_path();
            // The light edge keeps it visible on top of ink.
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.set_line_width(4.0);
            cr.stroke_preserve()?;
            cr.set_source_rgb(0.1, 0.31, 0.77);
            cr.fill()?;
            cr.restore()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INK: Rect = Rect {
        x0: 100.0,
        y0: 50.0,
        x1: 300.0,
        y1: 100.0,
    };

    fn paper() -> Paper {
        let p = Paper::new(6.0);
        p.resized(400.0, 200.0);
        p
    }

    fn pan(p: &Paper, dx: f64, dy: f64) {
        p.look(|v| v.pan(dx, dy));
    }

    #[test]
    fn resizing_keeps_the_ink_at_its_place_on_the_screen() {
        for (right, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
            let p = paper();
            p.hold(right, bottom);
            let start = p.view().on_screen(&INK);
            for (w, h) in [
                (380.0, 190.0),
                (120.0, 40.0),
                (900.0, 460.0),
                (400.0, 200.0),
            ] {
                p.resized(w, h);
                // The held edge does not move, so the other one is the origin.
                let corner = |held: bool, old: f64, new: f64| if held { old - new } else { 0.0 };
                let (x, y) = (corner(right, 400.0, w), corner(bottom, 200.0, h));
                let now = p.view().on_screen(&INK);
                assert!((x + now.x0 - start.x0).abs() < 1e-9, "{w} {right}");
                assert!((y + now.y0 - start.y0).abs() < 1e-9, "{h} {bottom}");
            }
            assert_eq!(p.view().on_screen(&INK), start);
        }
    }

    fn hidden(p: &Paper, ink: Option<&Rect>) -> Vec<Side> {
        p.arrows(ink).map(|(side, ..)| side).collect()
    }

    #[test]
    fn arrows_point_to_hidden_ink() {
        let p = paper();
        assert_eq!(hidden(&p, Some(&INK)), []);
        assert_eq!(hidden(&p, None), []);
        p.resized(200.0, 200.0);
        assert_eq!(hidden(&p, Some(&INK)), [Side::Right]);
        p.hold(true, true);
        p.resized(40.0, 40.0);
        let sides = [Side::Left, Side::Right, Side::Top];
        assert_eq!(hidden(&p, Some(&INK)), sides);
        // All of it, in the middle, at the same size.
        p.resized(400.0, 200.0);
        pan(&p, -350.0, 90.0);
        p.toggle_all(&INK);
        assert_eq!(hidden(&p, Some(&INK)), []);
        let now = p.view().on_screen(&INK);
        assert_eq!(now.center(), Point::new(200.0, 100.0));
        assert!((now.width() - 200.0).abs() < 1e-9);
    }

    #[test]
    fn an_arrow_is_found_where_it_is_painted() {
        let p = paper();
        pan(&p, -350.0, 0.0);
        let ink = Some(&INK);
        assert_eq!(hidden(&p, ink), [Side::Left]);
        // The arrow is from 6 to 20 pixels from the edge.
        assert_eq!(
            p.arrow_at(ink, Point::new(13.0, 100.0), 0.0),
            Some(Side::Left)
        );
        assert_eq!(p.arrow_at(ink, Point::new(40.0, 100.0), 0.0), None);
        assert_eq!(
            p.arrow_at(ink, Point::new(40.0, 100.0), 20.0),
            Some(Side::Left)
        );
        // There is none on the other side, or without ink.
        assert_eq!(p.arrow_at(ink, Point::new(390.0, 100.0), 20.0), None);
        assert_eq!(p.arrow_at(None, Point::new(13.0, 100.0), 0.0), None);
    }

    #[test]
    fn a_box_that_does_not_show_the_edge_takes_ink_everywhere() {
        for has_edge in [false, true] {
            let p = paper();
            p.resized(9000.0, 200.0);
            if has_edge {
                p.show_edge();
            }
            let samples = [Sample {
                x: 8990.0,
                y: 100.0,
                pressure: 0.5,
            }];
            let event = PenEvent {
                phase: Phase::Down,
                samples: &samples,
                eraser: false,
                side_button: false,
            };
            assert_eq!(p.follow(&event, |_, _| {}), !has_edge);
        }
    }

    #[test]
    fn ink_belongs_to_the_paper_and_not_to_the_space_beside_it() {
        let p = paper();
        p.show_edge();
        let line = |at: [(f64, f64); 2]| {
            let samples = at.map(|(x, y)| Sample {
                x,
                y,
                pressure: 0.5,
            });
            let mut got = Vec::new();
            for (phase, samples) in [(Phase::Down, &samples[..1]), (Phase::Up, &samples[1..])] {
                let event = PenEvent {
                    phase,
                    samples,
                    eraser: false,
                    side_button: false,
                };
                p.follow(&event, |s, _| got.push(Point::new(s.x, s.y)));
            }
            got
        };
        let at = [(100.0, 50.0), (300.0, 150.0)];
        let real = line(at);
        p.look(|v| v.zoom_to(2.0));
        let near = line(at);
        // The same movement is half as long on the paper.
        let long = real[0].distance(real[1]);
        assert!((near[0].distance(near[1]) - long / 2.0).abs() < 1e-9);
        // The canvas is 540 by 360 pixels then, in a view that is wider.
        p.look(|v| v.zoom_to(0.1));
        p.resized(900.0, 200.0);
        let sheet = p.view().sheet().unwrap();
        for v in line([(1.0, 100.0), (899.0, 100.0)]) {
            assert!(sheet.contains(v));
        }
        assert!(line([(890.0, 100.0), (899.0, 100.0)]).is_empty());
    }

    #[test]
    fn another_screen_keeps_the_middle_until_the_user_moves_it() {
        let p = paper();
        pan(&p, -30.0, 20.0);
        let middle = p.view().part().center();
        let is_there = |p: &Paper| p.view().part().center().distance(middle) < 1e-9;
        p.hold_middle();
        p.set_base(1.5);
        for size in [(400.0, 200.0), (250.0, 120.0), (300.0, 100.0)] {
            p.resized(size.0, size.1);
            // The place is chosen by GNOME, not by the user.
            p.move_ink(5.0, 5.0);
            assert!(is_there(&p), "{size:?}");
        }
        p.grip(false, false);
        p.resized(500.0, 200.0);
        assert!(!is_there(&p));
    }

    #[test]
    fn a_palm_changes_nothing_in_the_end() {
        let p = paper();
        let before = p.view();
        p.note_view();
        p.look_by_fingers(|v| v.zoom_at(Point::new(10.0, 10.0), 0.4));
        p.look_by_fingers(|v| v.pan(30.0, 0.0));
        p.take_back();
        assert_eq!(p.view(), before);
        // A button in the meantime was not the palm.
        for change in [
            (|p| p.look(|v| v.zoom_to(2.0))) as fn(&Paper),
            |p| p.toggle_all(&INK),
            |p| p.fit_again(&INK),
        ] {
            p.note_view();
            p.look_by_fingers(|v| v.pan(30.0, 0.0));
            change(&p);
            let now = p.view();
            p.take_back();
            assert_eq!(p.view(), now);
        }
        // Not twice, and not after the window has changed.
        pan(&p, 30.0, 0.0);
        let now = p.view();
        p.take_back();
        assert_eq!(p.view(), now);
        p.note_view();
        p.resized(300.0, 200.0);
        let now = p.view();
        p.take_back();
        assert_eq!(p.view(), now);
    }

    #[test]
    fn pans_every_way_up_to_the_edge_of_the_canvas() {
        for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let p = paper();
            pan(&p, dx * 200.0, dy * 200.0);
            assert_eq!(p.shift(), Point::new(dx * 200.0, dy * 200.0));
            pan(&p, dx * 1e6, dy * 1e6);
            let far = p.shift();
            // Half the canvas, less half the view.
            assert!((far.x.abs() - dx.abs() * 2500.0).abs() < 1e-6, "{far:?}");
            assert!((far.y.abs() - dy.abs() * 1700.0).abs() < 1e-6, "{far:?}");
            pan(&p, -dx * 10.0, -dy * 10.0);
            assert!(p.shift() != far);
        }
    }

    #[test]
    fn another_screen_keeps_ink_under_the_pen() {
        let p = paper();
        pan(&p, -30.0, 20.0);
        let before = p.view().on_screen(&INK);
        p.set_base(1.5);
        let now = p.view().on_screen(&INK);
        assert!((now.width() - before.width() * 1.5).abs() < 1e-9);
        assert!((now.x0 - before.x0 * 1.5).abs() < 1e-9);
        let back = p.view().to_sheet(Point::new(now.x0, now.y1));
        assert!((back.x - INK.x0).abs() < 1e-9 && (back.y - INK.y1).abs() < 1e-9);
        p.set_base(1.0);
        assert!((p.view().on_screen(&INK).x0 - before.x0).abs() < 1e-9);
    }
}
