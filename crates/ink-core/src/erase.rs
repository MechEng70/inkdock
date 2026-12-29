// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! What an eraser touches.

use crate::{Point, Rect};

/// Points from `a` to `b`, close enough together that a fast sweep of the
/// eraser does not jump over a line.
pub fn steps(a: Point, b: Point, spacing: f64) -> impl Iterator<Item = Point> {
    let count = (a.distance(b) / spacing).ceil().clamp(1.0, 10_000.0);
    (1..=count as u32).map(move |i| {
        let t = f64::from(i) / count;
        Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
    })
}

/// True if the eraser at a point touches filled convex shapes. `bounds` is the
/// box around them.
#[must_use]
pub fn touches(shapes: &[Vec<Point>], bounds: &Rect, at: Point, radius: f64) -> bool {
    at.x >= bounds.x0 - radius
        && at.x <= bounds.x1 + radius
        && at.y >= bounds.y0 - radius
        && at.y <= bounds.y1 + radius
        && shapes.iter().any(|s| near_shape(s, at, radius))
}

/// True if a point is inside a convex shape or within `radius` of its edge.
fn near_shape(shape: &[Point], at: Point, radius: f64) -> bool {
    let edges = || shape.iter().zip(shape.iter().cycle().skip(1));
    let side =
        |(a, b): (&Point, &Point)| (b.x - a.x) * (at.y - a.y) - (b.y - a.y) * (at.x - a.x) >= 0.0;
    edges().all(side) || edges().any(|(a, b)| distance_to_line(*a, *b, at) <= radius)
}

fn distance_to_line(a: Point, b: Point, p: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Point::new(a.x + t * dx, a.y + t * dy).distance(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fast_eraser_leaves_no_gaps() {
        let (a, b) = (Point::new(0.0, 0.0), Point::new(300.0, 400.0));
        let all: Vec<_> = std::iter::once(a).chain(steps(a, b, 4.0)).collect();
        assert!(all.windows(2).all(|w| w[0].distance(w[1]) <= 4.0 + 1e-9));
        assert_eq!(all.last(), Some(&b));
        assert_eq!(steps(b, b, 4.0).collect::<Vec<_>>(), [b]);
    }
}
