// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where ink goes on a page.
//!
//! Two coordinate systems are used:
//! - *view*: the page as shown, in points of 1/72 inch, origin top left, y down,
//!   after cropping, rotation and `UserUnit`.
//! - *page*: PDF user space, origin wherever the file puts it, y up.

use crate::geom::{Point, Rect};

/// Points in one millimetre.
pub const PT_PER_MM: f64 = 72.0 / 25.4;
/// Largest size of a signature placed with a click.
pub const CLICK_MAX_WIDTH: f64 = 50.0 * PT_PER_MM;
pub const CLICK_MAX_HEIGHT: f64 = 20.0 * PT_PER_MM;
/// Drags smaller than this in both directions count as a click.
pub const MIN_DRAG: f64 = 3.0 * PT_PER_MM;
/// Smallest side a placed signature can be resized to.
pub const MIN_SIDE: f64 = 2.0 * PT_PER_MM;

/// An affine transform in PDF order: `x' = a*x + c*y + e`, `y' = b*x + d*y + f`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Matrix {
    /// Changes nothing.
    pub const SAME: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    /// How many times longer a length gets, on average over all directions.
    #[must_use]
    pub fn scale(&self) -> f64 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }

    #[must_use]
    pub fn apply(&self, p: Point) -> Point {
        Point::new(
            self.a * p.x + self.c * p.y + self.e,
            self.b * p.x + self.d * p.y + self.f,
        )
    }

    /// The transform that does `self` first and `next` second.
    #[must_use]
    pub fn then(&self, next: &Self) -> Self {
        Self {
            a: next.a * self.a + next.c * self.b,
            b: next.b * self.a + next.d * self.b,
            c: next.a * self.c + next.c * self.d,
            d: next.b * self.c + next.d * self.d,
            e: next.a * self.e + next.c * self.f + next.e,
            f: next.b * self.e + next.d * self.f + next.f,
        }
    }
}

/// The parts of a PDF page that decide how it is shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageGeometry {
    crop: Rect,
    quarter_turns: u8,
    user_unit: f64,
}

impl PageGeometry {
    /// `media` and `crop` are in page space. A crop box that is missing or does
    /// not overlap the media box falls back to the media box. Returns `None`
    /// when the page has no usable area.
    #[must_use]
    pub fn new(media: Rect, crop: Option<Rect>, rotate: i64, user_unit: f64) -> Option<Self> {
        let clipped = crop
            .map(|c| Rect {
                x0: c.x0.max(media.x0),
                y0: c.y0.max(media.y0),
                x1: c.x1.min(media.x1),
                y1: c.y1.min(media.y1),
            })
            .filter(usable)
            .unwrap_or(media);
        if !usable(&clipped) {
            return None;
        }
        let quarter_turns = match rotate.rem_euclid(360) {
            90 => 1,
            180 => 2,
            270 => 3,
            _ => 0,
        };
        let user_unit = if user_unit.is_finite() && user_unit > 0.0 {
            user_unit
        } else {
            1.0
        };
        Some(Self {
            crop: clipped,
            quarter_turns,
            user_unit,
        })
    }

    /// Size of the page as shown.
    #[must_use]
    pub fn view_size(&self) -> (f64, f64) {
        let (w, h) = (
            self.crop.width() * self.user_unit,
            self.crop.height() * self.user_unit,
        );
        if self.quarter_turns % 2 == 1 {
            (h, w)
        } else {
            (w, h)
        }
    }

    #[must_use]
    pub fn view_rect(&self) -> Rect {
        let (x1, y1) = self.view_size();
        Rect {
            x0: 0.0,
            y0: 0.0,
            x1,
            y1,
        }
    }

    /// Maps the page as shown to PDF user space.
    #[must_use]
    pub fn view_to_page(&self) -> Matrix {
        let s = 1.0 / self.user_unit;
        let r = self.crop;
        match self.quarter_turns {
            1 => Matrix {
                a: 0.0,
                b: s,
                c: s,
                d: 0.0,
                e: r.x0,
                f: r.y0,
            },
            2 => Matrix {
                a: -s,
                b: 0.0,
                c: 0.0,
                d: s,
                e: r.x1,
                f: r.y0,
            },
            3 => Matrix {
                a: 0.0,
                b: -s,
                c: -s,
                d: 0.0,
                e: r.x1,
                f: r.y1,
            },
            _ => Matrix {
                a: s,
                b: 0.0,
                c: 0.0,
                d: -s,
                e: r.x0,
                f: r.y1,
            },
        }
    }

    /// Maps PDF user space to the page as shown.
    #[must_use]
    pub fn page_to_view(&self) -> Matrix {
        let s = self.user_unit;
        let r = self.crop;
        match self.quarter_turns {
            1 => Matrix {
                a: 0.0,
                b: s,
                c: s,
                d: 0.0,
                e: -r.y0 * s,
                f: -r.x0 * s,
            },
            2 => Matrix {
                a: -s,
                b: 0.0,
                c: 0.0,
                d: s,
                e: r.x1 * s,
                f: -r.y0 * s,
            },
            3 => Matrix {
                a: 0.0,
                b: -s,
                c: -s,
                d: 0.0,
                e: r.y1 * s,
                f: r.x1 * s,
            },
            _ => Matrix {
                a: s,
                b: 0.0,
                c: 0.0,
                d: -s,
                e: -r.x0 * s,
                f: r.y1 * s,
            },
        }
    }
}

fn usable(r: &Rect) -> bool {
    [r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite()) && r.width() > 0.0 && r.height() > 0.0
}

/// What the user pointed at, in view coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    Click(Point),
    Drag(Rect),
}

impl Target {
    /// Turns a press and release into a click or a box.
    #[must_use]
    pub fn from_drag(start: Point, end: Point) -> Self {
        let rect = Rect::from_corners(start, end);
        if rect.width() < MIN_DRAG || rect.height() < MIN_DRAG {
            // A flat drag has no usable box, so treat it as a click in its middle.
            Self::Click(rect.center())
        } else {
            Self::Drag(rect)
        }
    }
}

/// Finds the box for ink of the given size. Keeps the ink's proportions.
/// `None` when the ink or page has no area.
#[must_use]
pub fn place(target: Target, ink_size: (f64, f64), page: &PageGeometry) -> Option<Rect> {
    let (w, h) = ink_size;
    if !(w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0) {
        return None;
    }
    let view = page.view_rect();
    let (center, max_w, max_h) = match target {
        Target::Click(p) => (p, CLICK_MAX_WIDTH, CLICK_MAX_HEIGHT),
        Target::Drag(r) => (r.center(), r.width(), r.height()),
    };
    let scale = (max_w.min(view.width()) / w).min(max_h.min(view.height()) / h);
    Some(keep_inside(centered(center, w * scale, h * scale), &view))
}

/// Moves a placed box, keeping it on the page.
#[must_use]
pub fn moved(rect: Rect, dx: f64, dy: f64, page: &PageGeometry) -> Rect {
    keep_inside(
        Rect {
            x0: rect.x0 + dx,
            y0: rect.y0 + dy,
            x1: rect.x1 + dx,
            y1: rect.y1 + dy,
        },
        &page.view_rect(),
    )
}

/// The corner being dragged when resizing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    #[must_use]
    pub fn of(self, r: &Rect) -> Point {
        match self {
            Self::TopLeft => Point::new(r.x0, r.y0),
            Self::TopRight => Point::new(r.x1, r.y0),
            Self::BottomLeft => Point::new(r.x0, r.y1),
            Self::BottomRight => Point::new(r.x1, r.y1),
        }
    }

    #[must_use]
    pub fn opposite(self) -> Self {
        match self {
            Self::TopLeft => Self::BottomRight,
            Self::TopRight => Self::BottomLeft,
            Self::BottomLeft => Self::TopRight,
            Self::BottomRight => Self::TopLeft,
        }
    }
}

/// Resizes by dragging a corner to `to`. The opposite corner stays put, the
/// proportions never change, and the result stays on the page.
#[must_use]
pub fn resized(rect: Rect, corner: Corner, to: Point, page: &PageGeometry) -> Rect {
    let (w, h) = (rect.width(), rect.height());
    if w <= 0.0 || h <= 0.0 {
        return rect;
    }
    let view = page.view_rect();
    let fixed = corner.opposite().of(&rect);
    let old = corner.of(&rect);
    let (sx, sy) = ((old.x - fixed.x).signum(), (old.y - fixed.y).signum());
    // Project the pointer onto the box diagonal, so the corner follows it smoothly.
    let wanted = ((to.x - fixed.x) * sx * w + (to.y - fixed.y) * sy * h) / (w * w + h * h);
    let room_x = if sx > 0.0 {
        view.x1 - fixed.x
    } else {
        fixed.x - view.x0
    };
    let room_y = if sy > 0.0 {
        view.y1 - fixed.y
    } else {
        fixed.y - view.y0
    };
    let largest = (room_x / w).min(room_y / h);
    let smallest = (MIN_SIDE / w.min(h)).min(largest);
    let scale = wanted.clamp(smallest, largest);
    Rect::from_corners(
        fixed,
        Point::new(fixed.x + sx * w * scale, fixed.y + sy * h * scale),
    )
}

/// The transform that puts ink with bounds `ink` into the view box `target`,
/// expressed in page space. Assumes both have the same proportions, as
/// [`place`], [`moved`] and [`resized`] guarantee.
#[must_use]
pub fn ink_to_page(ink: Rect, target: Rect, page: &PageGeometry) -> Matrix {
    let sx = target.width() / ink.width();
    let sy = target.height() / ink.height();
    Matrix {
        a: sx,
        b: 0.0,
        c: 0.0,
        d: sy,
        e: target.x0 - ink.x0 * sx,
        f: target.y0 - ink.y0 * sy,
    }
    .then(&page.view_to_page())
}

fn centered(c: Point, w: f64, h: f64) -> Rect {
    Rect {
        x0: c.x - w / 2.0,
        y0: c.y - h / 2.0,
        x1: c.x + w / 2.0,
        y1: c.y + h / 2.0,
    }
}

fn keep_inside(r: Rect, view: &Rect) -> Rect {
    let shift = |lo: f64, hi: f64, min: f64, max: f64| {
        if hi - lo >= max - min || lo < min {
            min - lo
        } else if hi > max {
            max - hi
        } else {
            0.0
        }
    };
    let dx = shift(r.x0, r.x1, view.x0, view.x1);
    let dy = shift(r.y0, r.y1, view.y0, view.y1);
    Rect {
        x0: r.x0 + dx,
        y0: r.y0 + dy,
        x1: r.x1 + dx,
        y1: r.y1 + dy,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INK: (f64, f64) = (300.0, 100.0);

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
        Rect { x0, y0, x1, y1 }
    }
    fn page(rotate: i64) -> PageGeometry {
        PageGeometry::new(
            rect(-50.0, -20.0, 700.0, 900.0),
            Some(rect(100.0, 150.0, 500.0, 650.0)),
            rotate,
            1.0,
        )
        .unwrap()
    }
    fn near(a: Point, b: Point) {
        assert!(a.distance(b) < 1e-9, "{a:?} is not {b:?}");
    }
    fn same_shape(r: Rect, (w, h): (f64, f64)) {
        assert!((r.width() / r.height() - w / h).abs() < 1e-9, "{r:?}");
    }
    fn inside(r: Rect, p: &PageGeometry) {
        let v = p.view_rect();
        assert!(
            r.x0 >= v.x0 - 1e-9
                && r.y0 >= v.y0 - 1e-9
                && r.x1 <= v.x1 + 1e-9
                && r.y1 <= v.y1 + 1e-9,
            "{r:?} is off the page"
        );
    }

    #[test]
    fn top_left_of_the_view_is_the_right_page_corner() {
        // A page turned clockwise by 90 shows its bottom left corner at the top left.
        let expected = [
            (0, Point::new(100.0, 650.0)),
            (90, Point::new(100.0, 150.0)),
            (180, Point::new(500.0, 150.0)),
            (270, Point::new(500.0, 650.0)),
        ];
        for (rotate, corner) in expected {
            near(page(rotate).view_to_page().apply(Point::default()), corner);
        }
    }

    #[test]
    fn view_right_and_down_point_the_right_way() {
        for (rotate, right, down) in [
            (0, (10.0, 0.0), (0.0, -10.0)),
            (90, (0.0, 10.0), (10.0, 0.0)),
            (180, (-10.0, 0.0), (0.0, 10.0)),
            (270, (0.0, -10.0), (-10.0, 0.0)),
        ] {
            let m = page(rotate).view_to_page();
            let o = m.apply(Point::default());
            near(
                m.apply(Point::new(10.0, 0.0)),
                Point::new(o.x + right.0, o.y + right.1),
            );
            near(
                m.apply(Point::new(0.0, 10.0)),
                Point::new(o.x + down.0, o.y + down.1),
            );
        }
    }

    #[test]
    fn view_to_page_and_back_is_the_same_point() {
        for rotate in [0, 90, 180, 270, -90, 450] {
            for unit in [1.0, 2.5] {
                let g =
                    PageGeometry::new(rect(5.0, 7.0, 205.0, 307.0), None, rotate, unit).unwrap();
                for p in [Point::new(0.0, 0.0), Point::new(13.0, 77.0)] {
                    near(g.page_to_view().apply(g.view_to_page().apply(p)), p);
                    near(g.view_to_page().then(&g.page_to_view()).apply(p), p);
                }
            }
        }
    }

    #[test]
    fn lengths_change_with_the_unit_only() {
        assert_eq!(Matrix::SAME.scale(), 1.0);
        assert_eq!(
            Matrix::SAME.apply(Point::new(3.0, 4.0)),
            Point::new(3.0, 4.0)
        );
        for rotate in [0, 90, 180, 270] {
            let g = PageGeometry::new(rect(5.0, 7.0, 205.0, 307.0), None, rotate, 2.5).unwrap();
            assert!((g.page_to_view().scale() - 2.5).abs() < 1e-12);
            assert!((g.view_to_page().scale() - 0.4).abs() < 1e-12);
        }
    }

    #[test]
    fn view_size_follows_rotation_and_user_unit() {
        assert_eq!(page(0).view_size(), (400.0, 500.0));
        assert_eq!(page(90).view_size(), (500.0, 400.0));
        let g = PageGeometry::new(rect(0.0, 0.0, 100.0, 200.0), None, 0, 2.0).unwrap();
        assert_eq!(g.view_size(), (200.0, 400.0));
    }

    #[test]
    fn bad_boxes_fall_back_or_fail() {
        let media = rect(0.0, 0.0, 100.0, 200.0);
        let off = PageGeometry::new(media, Some(rect(500.0, 500.0, 600.0, 600.0)), 0, 1.0).unwrap();
        assert_eq!(off.view_size(), (100.0, 200.0));
        let big = PageGeometry::new(media, Some(rect(-9.0, -9.0, 900.0, 900.0)), 0, 1.0).unwrap();
        assert_eq!(big.view_size(), (100.0, 200.0));
        assert!(PageGeometry::new(rect(0.0, 0.0, 0.0, 10.0), None, 0, 1.0).is_none());
        assert!(PageGeometry::new(rect(0.0, 0.0, f64::NAN, 10.0), None, 0, 1.0).is_none());
        let unit = PageGeometry::new(media, None, 45, f64::NAN).unwrap();
        assert_eq!(unit.view_size(), (100.0, 200.0));
    }

    #[test]
    fn click_centres_a_normal_size_signature() {
        let r = place(Target::Click(Point::new(200.0, 250.0)), INK, &page(0)).unwrap();
        near(r.center(), Point::new(200.0, 250.0));
        same_shape(r, INK);
        assert!((r.width() - CLICK_MAX_WIDTH).abs() < 1e-9);
        let tall = place(
            Target::Click(Point::new(200.0, 250.0)),
            (10.0, 100.0),
            &page(0),
        )
        .unwrap();
        assert!((tall.height() - CLICK_MAX_HEIGHT).abs() < 1e-9);
    }

    #[test]
    fn click_near_an_edge_stays_on_the_page() {
        for rotate in [0, 90, 180, 270] {
            let g = page(rotate);
            let (w, h) = g.view_size();
            for p in [Point::new(0.0, 0.0), Point::new(w, h), Point::new(w, 0.0)] {
                let r = place(Target::Click(p), INK, &g).unwrap();
                inside(r, &g);
                same_shape(r, INK);
            }
        }
    }

    #[test]
    fn drag_fits_without_distortion() {
        let area = rect(50.0, 50.0, 150.0, 250.0);
        let r = place(Target::Drag(area), INK, &page(0)).unwrap();
        same_shape(r, INK);
        near(r.center(), area.center());
        assert!((r.width() - 100.0).abs() < 1e-9);
    }

    #[test]
    fn tiny_pages_shrink_the_signature() {
        let g = PageGeometry::new(rect(0.0, 0.0, 30.0, 30.0), None, 0, 1.0).unwrap();
        let r = place(Target::Click(Point::new(15.0, 15.0)), INK, &g).unwrap();
        inside(r, &g);
        same_shape(r, INK);
    }

    #[test]
    fn small_or_flat_drags_are_clicks() {
        let a = Point::new(100.0, 100.0);
        assert_eq!(Target::from_drag(a, a), Target::Click(a));
        assert!(matches!(
            Target::from_drag(a, Point::new(300.0, 101.0)),
            Target::Click(_)
        ));
        assert_eq!(
            Target::from_drag(Point::new(200.0, 180.0), a),
            Target::Drag(rect(100.0, 100.0, 200.0, 180.0))
        );
    }

    #[test]
    fn empty_ink_is_refused() {
        for size in [(0.0, 5.0), (5.0, 0.0), (f64::NAN, 1.0)] {
            assert!(place(Target::Click(Point::default()), size, &page(0)).is_none());
        }
    }

    #[test]
    fn moving_stops_at_the_edge_and_keeps_size() {
        let g = page(0);
        let r = rect(10.0, 10.0, 110.0, 60.0);
        let m = moved(r, 5000.0, -5000.0, &g);
        assert_eq!(m, rect(300.0, 0.0, 400.0, 50.0));
    }

    #[test]
    fn resizing_keeps_shape_anchor_and_page() {
        let g = page(0);
        let r = rect(100.0, 100.0, 220.0, 140.0);
        for corner in Corner::ALL {
            let fixed = corner.opposite();
            for to in [
                Point::new(-900.0, -900.0),
                Point::new(900.0, 900.0),
                Point::new(160.0, 120.0),
                Point::new(300.0, 20.0),
            ] {
                let n = resized(r, corner, to, &g);
                same_shape(n, (r.width(), r.height()));
                near(fixed.of(&n), fixed.of(&r));
                inside(n, &g);
                assert!(n.width().min(n.height()) >= MIN_SIDE - 1e-9);
            }
        }
    }

    #[test]
    fn resizing_to_the_same_corner_changes_nothing() {
        let r = rect(100.0, 100.0, 220.0, 140.0);
        let n = resized(r, Corner::BottomRight, Point::new(220.0, 140.0), &page(0));
        near(Corner::BottomRight.of(&n), Point::new(220.0, 140.0));
    }

    #[test]
    fn ink_lands_in_the_target_box_for_every_rotation() {
        let ink = rect(20.0, 30.0, 320.0, 130.0);
        for rotate in [0, 90, 180, 270] {
            let g = page(rotate);
            let t = place(Target::Click(Point::new(200.0, 200.0)), INK, &g).unwrap();
            let m = ink_to_page(ink, t, &g).then(&g.page_to_view());
            near(m.apply(Point::new(20.0, 30.0)), Point::new(t.x0, t.y0));
            near(m.apply(Point::new(320.0, 130.0)), Point::new(t.x1, t.y1));
        }
    }
}
