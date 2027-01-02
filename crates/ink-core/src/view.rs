// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! What part of a sheet of paper a window shows, and how large. Used by the
//! sketch pad and made for any other sheet, such as a page of a PDF. Knows
//! nothing about windows, only sizes.
//!
//! The sheet has units of its own. At 100 percent it has its real size, which is
//! `base` pixels of the screen for one unit.

use crate::{Point, Rect, erase::touches};

/// The smallest and the largest zoom that can be chosen. 1 is the real size.
pub const LEAST: f64 = 0.1;
pub const MOST: f64 = 4.0;
/// Where the buttons for smaller and larger stop.
const STEPS: [f64; 10] = [0.1, 0.2, 0.4, 0.6, 0.8, 1.0, 1.5, 2.0, 3.0, 4.0];
/// Closer than this is the same zoom.
const SAME: f64 = 0.001;

/// One edge of the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

pub const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// Width and height, in pixels of the screen.
    area: (f64, f64),
    /// Where the sheet's origin is, from the corner of the view.
    shift: Point,
    base: f64,
    zoom: f64,
    /// The whole sheet. Nothing is outside it.
    sheet: Option<Rect>,
    /// While everything is shown: the middle of what was in view before.
    before_all: Option<Point>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            area: (0.0, 0.0),
            shift: Point::default(),
            base: 1.0,
            zoom: 1.0,
            sheet: None,
            before_all: None,
        }
    }
}

impl View {
    #[must_use]
    pub fn area(&self) -> (f64, f64) {
        self.area
    }

    #[must_use]
    pub fn sheet(&self) -> Option<Rect> {
        self.sheet
    }

    /// 1 is the real size.
    #[must_use]
    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    /// Pixels of the screen for one unit of the sheet.
    #[must_use]
    pub fn scale(&self) -> f64 {
        self.base * self.zoom
    }

    #[must_use]
    pub fn shift(&self) -> Point {
        self.shift
    }

    /// Whether everything is shown because that was asked for.
    #[must_use]
    pub fn is_all(&self) -> bool {
        self.before_all.is_some()
    }

    #[must_use]
    pub fn can_shrink(&self) -> bool {
        self.zoom > LEAST + SAME
    }

    #[must_use]
    pub fn can_grow(&self) -> bool {
        self.zoom < MOST - SAME
    }

    /// Where a place on the screen is on the sheet.
    #[must_use]
    pub fn to_sheet(&self, at: Point) -> Point {
        let scale = self.scale();
        Point::new((at.x - self.shift.x) / scale, (at.y - self.shift.y) / scale)
    }

    /// Where a part of the sheet is in the view.
    #[must_use]
    pub fn on_screen(&self, part: &Rect) -> Rect {
        let (shift, scale) = (self.shift, self.scale());
        Rect {
            x0: part.x0 * scale + shift.x,
            y0: part.y0 * scale + shift.y,
            x1: part.x1 * scale + shift.x,
            y1: part.y1 * scale + shift.y,
        }
    }

    /// The part of the sheet in view, which can go past its edge.
    #[must_use]
    pub fn part(&self) -> Rect {
        Rect::from_corners(
            self.to_sheet(Point::default()),
            self.to_sheet(Point::new(self.area.0, self.area.1)),
        )
    }

    /// Notes the size of the view. With the first one the middle of a sheet of
    /// `size` is in the middle. Gives how much it has grown after that.
    pub fn set_area(&mut self, area: (f64, f64), size: (f64, f64)) -> Option<(f64, f64)> {
        let old = std::mem::replace(&mut self.area, area);
        if self.sheet.is_some() {
            return Some((area.0 - old.0, area.1 - old.1));
        }
        let Point { x, y } = self.part().center();
        self.sheet = Some(Rect {
            x0: x - size.0 / 2.0,
            y0: y - size.1 / 2.0,
            x1: x + size.0 / 2.0,
            y1: y + size.1 / 2.0,
        });
        None
    }

    /// For another screen. What is at the corner of the view stays there.
    pub fn set_base(&mut self, base: f64) {
        let grown = base / std::mem::replace(&mut self.base, base);
        self.shift = Point::new(self.shift.x * grown, self.shift.y * grown);
    }

    /// Moves the sheet on the screen, without any limit.
    pub fn shift_by(&mut self, dx: f64, dy: f64) {
        self.shift = Point::new(self.shift.x + dx, self.shift.y + dy);
    }

    /// Pans, up to the edge of the sheet.
    pub fn pan(&mut self, dx: f64, dy: f64) {
        let Some(sheet) = self.sheet else { return };
        self.before_all = None;
        let scale = self.scale();
        let one = |shift: f64, by: f64, low: f64, high: f64, room: f64| {
            let (a, b) = (-low * scale, room - high * scale);
            // A sheet smaller than the view can go anywhere in it. Past that it
            // may only go back.
            let (least, most) = (a.min(b).min(shift), a.max(b).max(shift));
            (shift + by).clamp(least, most)
        };
        self.shift = Point::new(
            one(self.shift.x, dx, sheet.x0, sheet.x1, self.area.0),
            one(self.shift.y, dy, sheet.y0, sheet.y1, self.area.1),
        );
    }

    /// Zooms, and keeps what is at this place on the screen there.
    pub fn zoom_at(&mut self, at: Point, zoom: f64) {
        if !zoom.is_finite() {
            return;
        }
        // Showing everything can have gone further than one can choose.
        let zoom = zoom.clamp(LEAST.min(self.zoom), MOST);
        self.before_all = None;
        let there = self.to_sheet(at);
        self.zoom = zoom;
        let scale = self.scale();
        self.shift = Point::new(at.x - there.x * scale, at.y - there.y * scale);
        self.stay_on_sheet();
    }

    /// Zoomed out, there can be space beside the sheet. The middle of the view is
    /// never there, or there would be nothing to see after zooming in.
    fn stay_on_sheet(&mut self) {
        let Some(sheet) = self.sheet else { return };
        let middle = self.part().center();
        let near = Point::new(
            middle.x.clamp(sheet.x0, sheet.x1),
            middle.y.clamp(sheet.y0, sheet.y1),
        );
        if near != middle {
            self.center(near);
        }
    }

    /// Zooms around the middle of the view.
    pub fn zoom_to(&mut self, zoom: f64) {
        self.zoom_at(self.middle(), zoom);
    }

    /// The next step smaller or larger, around the middle or around a place on
    /// the screen.
    pub fn step(&mut self, larger: bool, at: Option<Point>) {
        let next = if larger {
            STEPS.into_iter().find(|s| *s > self.zoom + SAME)
        } else {
            STEPS.into_iter().rev().find(|s| *s < self.zoom - SAME)
        };
        if let Some(next) = next {
            self.zoom_at(at.unwrap_or_else(|| self.middle()), next);
        }
    }

    /// Shows all of `ink` with this much room around it, or goes back to the
    /// real size and to where it was before. Something small stays at its real
    /// size.
    pub fn toggle_all(&mut self, ink: &Rect, margin: f64) {
        if let Some(back) = self.before_all.take() {
            self.zoom = 1.0;
            self.center(back);
        } else {
            let place = self.part().center();
            self.fit(ink, margin);
            self.before_all = Some(place);
        }
    }

    /// Fits it again, after the size of the view has changed.
    pub fn fit(&mut self, ink: &Rect, margin: f64) {
        let one = |room: f64, size: f64| {
            let free = (room - 2.0 * margin.min(room / 8.0)).max(1.0);
            free / (size * self.base).max(f64::MIN_POSITIVE)
        };
        let fits = one(self.area.0, ink.width()).min(one(self.area.1, ink.height()));
        self.zoom = fits.min(1.0);
        self.center(ink.center());
    }

    /// Puts a place of the sheet in the middle of the view.
    pub fn center(&mut self, place: Point) {
        let (middle, scale) = (self.middle(), self.scale());
        self.shift = Point::new(middle.x - place.x * scale, middle.y - place.y * scale);
    }

    /// Goes to what is nearest behind this edge. `shapes` are the corners of all
    /// that is there, one list for each part, with the box around it.
    pub fn go_to<'a>(
        &mut self,
        side: Side,
        shapes: impl Iterator<Item = (Rect, &'a [Vec<Point>])>,
    ) {
        let view = self.part();
        let is_behind = |p: &Point| match side {
            Side::Left => p.x < view.x0,
            Side::Right => p.x > view.x1,
            Side::Top => p.y < view.y0,
            Side::Bottom => p.y > view.y1,
        };
        let far = |p: &Point| {
            let dx = (view.x0 - p.x).max(p.x - view.x1).max(0.0);
            let dy = (view.y0 - p.y).max(p.y - view.y1).max(0.0);
            dx.hypot(dy)
        };
        let mut best: Option<(f64, Point, Rect)> = None;
        for (bounds, shapes) in shapes {
            for p in shapes.iter().flatten().filter(|p| is_behind(p)) {
                if best.is_none_or(|(least, ..)| far(p) < least) {
                    best = Some((far(p), *p, bounds));
                }
            }
        }
        if let Some((_, place, bounds)) = best {
            self.before_all = None;
            // All of it if there is room, or else the part that is nearest.
            let fits = bounds.width() <= view.width() && bounds.height() <= view.height();
            self.center(if fits { bounds.center() } else { place });
        }
    }

    /// Whether anything of these convex shapes is in view. `bounds` is the box
    /// around them.
    #[must_use]
    pub fn sees(&self, bounds: &Rect, shapes: &[Vec<Point>]) -> bool {
        let view = self.part();
        let middle = view.center();
        view.intersects(bounds)
            && shapes.iter().any(|shape| {
                shape
                    .iter()
                    .zip(shape.iter().cycle().skip(1))
                    .any(|(a, b)| crosses(&view, *a, *b))
                    // Thicker than the whole view.
                    || touches(std::slice::from_ref(shape), bounds, middle, 0.0)
            })
    }

    /// Whether there is something behind this edge.
    #[must_use]
    pub fn hides(&self, side: Side, ink: &Rect) -> bool {
        // Less than this cannot be seen anyway, unless there is nothing else.
        const LITTLE: f64 = 1.0;
        let ink = self.on_screen(ink);
        match side {
            Side::Left => ink.x0 < -LITTLE || ink.x1 < 0.0,
            Side::Right => ink.x1 > self.area.0 + LITTLE || ink.x0 > self.area.0,
            Side::Top => ink.y0 < -LITTLE || ink.y1 < 0.0,
            Side::Bottom => ink.y1 > self.area.1 + LITTLE || ink.y0 > self.area.1,
        }
    }

    fn middle(&self) -> Point {
        Point::new(self.area.0 / 2.0, self.area.1 / 2.0)
    }
}

/// Whether a part of the line from `a` to `b` is in the box.
fn crosses(r: &Rect, a: Point, b: Point) -> bool {
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for (start, step, low, high) in [(a.x, b.x - a.x, r.x0, r.x1), (a.y, b.y - a.y, r.y0, r.y1)] {
        if step.abs() < f64::EPSILON {
            if start < low || start > high {
                return false;
            }
            continue;
        }
        let (s, t) = ((low - start) / step, (high - start) / step);
        from = from.max(s.min(t));
        to = to.min(s.max(t));
    }
    from <= to
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: (f64, f64) = (5000.0, 3000.0);
    const INK: Rect = Rect {
        x0: 100.0,
        y0: 50.0,
        x1: 300.0,
        y1: 100.0,
    };

    fn view() -> View {
        let mut v = View::default();
        assert!(v.set_area((400.0, 200.0), SHEET).is_none());
        v
    }

    fn near(a: Point, b: Point) {
        assert!(a.distance(b) < 1e-6, "{a:?} is not {b:?}");
    }

    fn is_visible(v: &View, r: &Rect) -> bool {
        SIDES.into_iter().all(|s| !v.hides(s, r))
    }

    #[test]
    fn zooming_keeps_the_place_under_the_fingers() {
        let at = Point::new(310.0, 40.0);
        for base in [1.0, 1.3] {
            let mut v = view();
            v.set_base(base);
            let place = v.to_sheet(at);
            for zoom in [0.1, 0.35, 1.0, 2.7, 4.0] {
                v.zoom_at(at, zoom);
                assert!((v.zoom() - zoom).abs() < 1e-9);
                near(v.to_sheet(at), place);
            }
        }
    }

    #[test]
    fn zooming_never_ends_beside_the_sheet() {
        let mut v = view();
        v.zoom_to(0.1);
        // Beside the sheet, which is 500 by 300 pixels now. The view is 400 by 200.
        v.pan(1e6, 1e6);
        v.zoom_at(Point::new(0.0, 0.0), 0.1);
        v.set_area((1600.0, 900.0), SHEET);
        v.zoom_at(Point::new(1599.0, 899.0), 4.0);
        let middle = v.part().center();
        assert!(v.sheet().unwrap().contains(middle), "{middle:?}");
    }

    #[test]
    fn zoom_has_limits() {
        let mut v = view();
        for (wanted, got) in [(0.01, LEAST), (90.0, MOST), (f64::NAN, MOST)] {
            v.zoom_to(wanted);
            assert_eq!(v.zoom(), got);
        }
        assert!(v.can_shrink() && !v.can_grow());
    }

    #[test]
    fn steps_go_through_100_percent_both_ways() {
        let mut v = view();
        v.zoom_to(0.13);
        let mut seen = Vec::new();
        while v.can_grow() {
            v.step(true, None);
            seen.push(v.zoom());
        }
        assert_eq!(seen, STEPS[1..]);
        while v.can_shrink() {
            v.step(false, None);
            seen.push(v.zoom());
        }
        assert_eq!(seen.last(), Some(&LEAST));
        assert_eq!(seen.iter().filter(|z| **z == 1.0).count(), 2);
    }

    #[test]
    fn shows_ink_in_two_far_corners_and_goes_back() {
        let mut v = view();
        let ink = Rect {
            x0: -2200.0,
            y0: -1300.0,
            x1: 2500.0,
            y1: 1500.0,
        };
        v.pan(-37.0, 11.0);
        let before = v;
        v.toggle_all(&ink, 10.0);
        assert!(v.is_all() && is_visible(&v, &ink));
        assert!(v.zoom() < LEAST, "lower than one can choose");
        assert!(!v.can_shrink() && v.can_grow());
        let seen = v.on_screen(&ink);
        assert!(seen.x0 > 9.0 && seen.y0 > 9.0, "{seen:?}");
        near(seen.center(), Point::new(200.0, 100.0));
        v.toggle_all(&ink, 10.0);
        near(v.shift(), before.shift());
        assert_eq!(v.zoom(), 1.0);
        // After looking around it shows all again, and does not go back.
        v.toggle_all(&ink, 10.0);
        v.pan(5.0, 0.0);
        assert!(!v.is_all());
        v.toggle_all(&ink, 10.0);
        assert!(v.is_all());
        // One can zoom in from there, and not out.
        let zoom = v.zoom();
        v.zoom_to(zoom / 2.0);
        assert!((v.zoom() - zoom).abs() < 1e-12);
        v.step(true, None);
        assert_eq!(v.zoom(), LEAST);
    }

    #[test]
    fn a_small_drawing_is_centered_and_not_blown_up() {
        let mut v = view();
        v.zoom_to(3.0);
        v.toggle_all(&INK, 10.0);
        assert_eq!(v.zoom(), 1.0);
        near(v.on_screen(&INK).center(), Point::new(200.0, 100.0));
        // A single point too, and a view with hardly any room.
        for area in [(400.0, 200.0), (3.0, 1.0)] {
            v.set_area(area, SHEET);
            let dot = Rect::from_corners(Point::new(5.0, 5.0), Point::new(5.0, 5.0));
            v.fit(&dot, 10.0);
            assert_eq!(v.zoom(), 1.0);
            v.fit(&INK, 10.0);
            assert!(v.zoom() > 0.0 && v.zoom().is_finite());
        }
    }

    #[test]
    fn pans_up_to_the_edge_of_the_sheet_at_every_zoom() {
        for zoom in [0.1, 0.5, 1.0, 4.0] {
            let mut v = view();
            v.zoom_to(zoom);
            let sheet = v.sheet().unwrap();
            for (dx, dy) in [(1e6, 1e6), (-1e6, -1e6)] {
                v.pan(dx, dy);
                let (part, on) = (v.part(), v.on_screen(&sheet));
                let is_inside = |low: f64, high: f64, a: f64, b: f64| {
                    (low >= a - 1e-6 && high <= b + 1e-6) || (a >= low - 1e-6 && b <= high + 1e-6)
                };
                assert!(is_inside(part.x0, part.x1, sheet.x0, sheet.x1), "{part:?}");
                assert!(is_inside(part.y0, part.y1, sheet.y0, sheet.y1), "{part:?}");
                assert!(on.x1 > 0.0 && on.x0 < 400.0);
            }
        }
    }

    #[test]
    fn an_edge_leads_to_the_nearest_ink_behind_it() {
        let square = |x: f64, y: f64| {
            let r = Rect::from_corners(Point::new(x, y), Point::new(x + 20.0, y + 20.0));
            let corners = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)];
            (r, vec![corners.map(|(x, y)| Point::new(x, y)).to_vec()])
        };
        let ink = [
            square(900.0, 50.0),
            square(700.0, 700.0),
            square(-800.0, 60.0),
            square(150.0, 90.0),
            square(140.0, -900.0),
        ];
        for zoom in [0.3, 1.0] {
            for (side, wanted) in [
                (Side::Right, 0),
                (Side::Bottom, 1),
                (Side::Left, 2),
                (Side::Top, 4),
            ] {
                let mut v = view();
                v.zoom_to(zoom);
                v.go_to(side, ink.iter().map(|(r, s)| (*r, s.as_slice())));
                near(v.part().center(), ink[wanted].0.center());
                assert_eq!(v.zoom(), zoom);
            }
        }
        // One line that is larger than the view: to its nearest part.
        let long = vec![vec![Point::new(500.0, 20.0), Point::new(4000.0, 20.0)]];
        let bounds = Rect::from_corners(long[0][0], long[0][1]);
        let mut v = view();
        v.go_to(Side::Right, std::iter::once((bounds, long.as_slice())));
        near(v.part().center(), long[0][0]);
        // Nothing there: it stays.
        let before = v;
        v.go_to(Side::Top, std::iter::empty());
        assert_eq!(v, before);
    }

    #[test]
    fn knows_whether_anything_is_in_view() {
        // A thin frame around the view, with nothing in the middle.
        let bar = |x0: f64, y0: f64, x1: f64, y1: f64| {
            vec![
                Point::new(x0, y0),
                Point::new(x1, y0),
                Point::new(x1, y1),
                Point::new(x0, y1),
            ]
        };
        let around = Rect {
            x0: -100.0,
            y0: -100.0,
            x1: 500.0,
            y1: 300.0,
        };
        let frame = [
            bar(-100.0, -100.0, 500.0, -90.0),
            bar(-100.0, 290.0, 500.0, 300.0),
            bar(-100.0, -100.0, -90.0, 300.0),
            bar(490.0, -100.0, 500.0, 300.0),
        ];
        let mut v = view();
        assert!(!v.sees(&around, &frame));
        v.pan(95.0, 0.0);
        assert!(v.sees(&around, &frame));
        // One shape that covers all of the view, and one that only crosses it.
        for shape in [
            bar(-100.0, -100.0, 500.0, 300.0),
            bar(-100.0, 40.0, 500.0, 50.0),
        ] {
            assert!(view().sees(&around, &[shape]));
        }
        assert!(!view().sees(&around, &[]));
    }

    #[test]
    fn another_screen_keeps_the_zoom_and_the_corner() {
        let mut v = view();
        v.zoom_to(0.4);
        let corner = v.part();
        v.set_base(1.25);
        assert_eq!(v.zoom(), 0.4);
        near(
            Point::new(v.part().x0, v.part().y0),
            Point::new(corner.x0, corner.y0),
        );
    }
}
