// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The area a pen writes on: a window onto a larger canvas. Resizing the window
//! never moves the ink on the screen, and only panning moves the view.

use std::cell::Cell;

use gtk::cairo;
use ink_core::{Point, Rect, Sample};

use crate::pen::{PenEvent, Phase};

/// Size of the canvas, in millimetres. The view starts in its middle.
const CANVAS: (f64, f64) = (900.0, 600.0);

/// Edges of the view where ink is out of sight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Hidden {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

pub struct Paper {
    drawing: Cell<bool>,
    /// The pen is down but outside the area.
    outside: Cell<bool>,
    area: Cell<(f64, f64)>,
    /// Where the ink's corner is on the screen, from the corner of the area.
    shift: Cell<Point>,
    /// Pixels of the screen for one of the ink's. Not 1 when the window went to
    /// a screen with other pixels, so that lines keep their real size.
    zoom: Cell<f64>,
    /// Whether the right and the bottom edge stay where they are on the screen
    /// while the size changes. Otherwise it is the left and the top edge.
    held: Cell<(bool, bool)>,
    /// The canvas, in the ink's pixels.
    canvas: Cell<Option<Rect>>,
    per_mm: f64,
}

impl Paper {
    /// `per_mm` is the number of the ink's pixels in a millimetre.
    pub fn new(per_mm: f64) -> Self {
        Self {
            drawing: Cell::default(),
            outside: Cell::default(),
            area: Cell::default(),
            shift: Cell::default(),
            zoom: Cell::new(1.0),
            held: Cell::default(),
            canvas: Cell::default(),
            per_mm,
        }
    }

    /// Pixels of the ink in a millimetre.
    pub fn per_mm(&self) -> f64 {
        self.per_mm
    }

    /// Passes on the readings that are on the paper, in the ink's own
    /// coordinates. The second value says whether a new line starts there.
    /// Returns true if there were any.
    pub fn follow(&self, event: &PenEvent<'_>, mut add: impl FnMut(Sample, bool)) -> bool {
        match event.phase {
            Phase::Down => {
                self.drawing.set(true);
                self.outside.set(true);
            }
            Phase::Cancel => {
                // Keep what was drawn. A lost pen should not lose ink.
                self.drawing.set(false);
                return false;
            }
            Phase::Move | Phase::Up if !self.drawing.get() => return false,
            Phase::Move | Phase::Up => {}
        }
        let (width, height) = self.area.get();
        let mut changed = false;
        for s in event.samples {
            // Like paper: what runs over the edge leaves no ink.
            if !((0.0..=width).contains(&s.x) && (0.0..=height).contains(&s.y)) {
                self.outside.set(true);
                continue;
            }
            let Point { x, y } = self.to_ink(Point::new(s.x, s.y));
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

    /// Notes a new size. The ink stays where it is on the screen, also when it
    /// is out of sight then.
    pub fn resized(&self, width: f64, height: f64) {
        let (old_width, old_height) = self.area.replace((width, height));
        if self.canvas.get().is_none() {
            let (w, h) = (CANVAS.0 * self.per_mm, CANVAS.1 * self.per_mm);
            let zoom = self.zoom.get();
            let (x, y) = (width / 2.0 / zoom, height / 2.0 / zoom);
            self.canvas.set(Some(Rect {
                x0: x - w / 2.0,
                y0: y - h / 2.0,
                x1: x + w / 2.0,
                y1: y + h / 2.0,
            }));
            return;
        }
        let (right, bottom) = self.held.get();
        self.move_ink(
            if right { width - old_width } else { 0.0 },
            if bottom { height - old_height } else { 0.0 },
        );
    }

    /// Moves the ink on the screen, without any limit.
    pub fn move_ink(&self, dx: f64, dy: f64) {
        let Point { x, y } = self.shift.get();
        self.shift.set(Point::new(x + dx, y + dy));
    }

    /// Pans, up to the edge of the canvas.
    pub fn pan(&self, dx: f64, dy: f64) {
        let Some(canvas) = self.canvas.get() else {
            return;
        };
        let zoom = self.zoom.get();
        let (width, height) = self.area.get();
        // Resizing can leave the view past the edge. Then it may only go back.
        let one = |shift: f64, by: f64, low: f64, high: f64, room: f64| {
            let most = (-low * zoom).max(shift);
            let least = (room - high * zoom).min(shift);
            (shift + by).clamp(least, most)
        };
        let Point { x, y } = self.shift.get();
        self.shift.set(Point::new(
            one(x, dx, canvas.x0, canvas.x1, width),
            one(y, dy, canvas.y0, canvas.y1, height),
        ));
    }

    /// Puts the middle of the ink in the middle of the view.
    pub fn center(&self, ink: &Rect) {
        let (width, height) = self.area.get();
        let (middle, zoom) = (ink.center(), self.zoom.get());
        self.shift.set(Point::new(
            width / 2.0 - middle.x * zoom,
            height / 2.0 - middle.y * zoom,
        ));
    }

    /// The edges with ink behind them.
    pub fn hidden(&self, ink: Option<&Rect>) -> Hidden {
        // Less than this cannot be seen anyway.
        const LITTLE: f64 = 1.0;
        let Some(ink) = ink.map(|b| self.on_screen(b)) else {
            return Hidden::default();
        };
        let (width, height) = self.area.get();
        Hidden {
            left: ink.x0 < -LITTLE,
            right: ink.x1 > width + LITTLE,
            top: ink.y0 < -LITTLE,
            bottom: ink.y1 > height + LITTLE,
        }
    }

    pub fn shift(&self) -> Point {
        self.shift.get()
    }

    pub fn zoom(&self) -> f64 {
        self.zoom.get()
    }

    /// For another screen. What is at the corner of the view stays there.
    pub fn set_zoom(&self, zoom: f64) {
        let grown = zoom / self.zoom.replace(zoom);
        let Point { x, y } = self.shift.get();
        self.shift.set(Point::new(x * grown, y * grown));
    }

    /// Where a place on the screen is in the ink.
    pub fn to_ink(&self, at: Point) -> Point {
        let (shift, zoom) = (self.shift.get(), self.zoom.get());
        Point::new((at.x - shift.x) / zoom, (at.y - shift.y) / zoom)
    }

    /// Where the ink is in the view.
    pub fn on_screen(&self, ink: &Rect) -> Rect {
        let (shift, zoom) = (self.shift.get(), self.zoom.get());
        Rect {
            x0: ink.x0 * zoom + shift.x,
            y0: ink.y0 * zoom + shift.y,
            x1: ink.x1 * zoom + shift.x,
            y1: ink.y1 * zoom + shift.y,
        }
    }

    /// The pen is no longer drawing.
    pub fn lift(&self) {
        self.drawing.set(false);
    }

    /// Shows with small arrows where ink is out of sight.
    pub fn paint_arrows(
        &self,
        cr: &cairo::Context,
        ink: Option<&Rect>,
    ) -> Result<(), cairo::Error> {
        const LONG: f64 = 14.0;
        const GAP: f64 = 6.0;
        let hidden = self.hidden(ink);
        let (w, h) = self.area.get();
        for (is_hidden, x, y, angle) in [
            (hidden.right, w - GAP, h / 2.0, 0.0),
            (hidden.bottom, w / 2.0, h - GAP, 90.0_f64),
            (hidden.left, GAP, h / 2.0, 180.0),
            (hidden.top, w / 2.0, GAP, 270.0),
        ] {
            if !is_hidden {
                continue;
            }
            cr.save()?;
            cr.translate(x, y);
            cr.rotate(angle.to_radians());
            cr.move_to(0.0, 0.0);
            cr.line_to(-LONG, -LONG);
            cr.line_to(-LONG, LONG);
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

    #[test]
    fn resizing_keeps_the_ink_at_its_place_on_the_screen() {
        for (right, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
            let p = paper();
            p.hold(right, bottom);
            let start = p.on_screen(&INK);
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
                let now = p.on_screen(&INK);
                assert!((x + now.x0 - start.x0).abs() < 1e-9, "{w} {right}");
                assert!((y + now.y0 - start.y0).abs() < 1e-9, "{h} {bottom}");
            }
            assert_eq!(p.on_screen(&INK), start);
        }
    }

    #[test]
    fn arrows_point_to_hidden_ink() {
        let p = paper();
        assert_eq!(p.hidden(Some(&INK)), Hidden::default());
        assert_eq!(p.hidden(None), Hidden::default());
        p.resized(200.0, 200.0);
        let right = Hidden {
            right: true,
            ..Hidden::default()
        };
        assert_eq!(p.hidden(Some(&INK)), right);
        p.hold(true, true);
        p.resized(40.0, 40.0);
        let hidden = p.hidden(Some(&INK));
        assert!(hidden.left && hidden.top && hidden.right && !hidden.bottom);
        // All of it, in the middle, at the same size.
        p.resized(400.0, 200.0);
        p.pan(-350.0, 90.0);
        p.center(&INK);
        assert_eq!(p.hidden(Some(&INK)), Hidden::default());
        let now = p.on_screen(&INK);
        assert_eq!(now.center(), Point::new(200.0, 100.0));
        assert!((now.width() - 200.0).abs() < 1e-9);
    }

    #[test]
    fn pans_every_way_up_to_the_edge_of_the_canvas() {
        for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let p = paper();
            p.pan(dx * 200.0, dy * 200.0);
            assert_eq!(p.shift(), Point::new(dx * 200.0, dy * 200.0));
            p.pan(dx * 1e6, dy * 1e6);
            let far = p.shift();
            // Half the canvas, less half the view.
            assert!((far.x.abs() - dx.abs() * 2500.0).abs() < 1e-6, "{far:?}");
            assert!((far.y.abs() - dy.abs() * 1700.0).abs() < 1e-6, "{far:?}");
            p.pan(-dx * 10.0, -dy * 10.0);
            assert!(p.shift() != far);
        }
    }

    #[test]
    fn another_screen_keeps_ink_under_the_pen() {
        let p = paper();
        p.pan(-30.0, 20.0);
        let before = p.on_screen(&INK);
        p.set_zoom(1.5);
        let now = p.on_screen(&INK);
        assert!((now.width() - before.width() * 1.5).abs() < 1e-9);
        assert!((now.x0 - before.x0 * 1.5).abs() < 1e-9);
        let back = p.to_ink(Point::new(now.x0, now.y1));
        assert!((back.x - INK.x0).abs() < 1e-9 && (back.y - INK.y1).abs() < 1e-9);
        p.set_zoom(1.0);
        assert!((p.on_screen(&INK).x0 - before.x0).abs() < 1e-9);
    }
}
