// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pen strokes and their filled outlines. Units are stated by the caller.

use std::fmt;

use crate::{Point, Rect};

/// One pen reading. Pressure runs from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub x: f64,
    pub y: f64,
    pub pressure: f64,
}

/// Line width at zero and full pressure, in the same units as the samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PenStyle {
    pub min_width: f64,
    pub max_width: f64,
}

/// One line drawn without lifting the pen.
#[derive(Clone, Default, PartialEq)]
pub struct Stroke {
    samples: Vec<Sample>,
}

/// Every stroke of one drawing.
#[derive(Clone, Default, PartialEq)]
pub struct Ink {
    pub strokes: Vec<Stroke>,
}
/// Readings closer than this to the last kept one are merged into it.
const MIN_SPACING: f64 = 0.01;
/// Larger coordinates or widths are nonsense and would overflow the geometry.
const LIMIT: f64 = 1e9;
/// Corners of the polygon that stands in for a round pen tip.
const TIP_SIDES: u32 = 16;
/// The same at the two ends of a line, where the corners would show when it is
/// zoomed in. A multiple of the other one, so that neighbours still fit.
const END_SIDES: u32 = 64;

impl Stroke {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a reading. Non-finite or absurdly large readings are ignored.
    pub fn push(&mut self, s: Sample) {
        let usable = |v: f64| v.is_finite() && v.abs() <= LIMIT;
        if !(usable(s.x) && usable(s.y) && s.pressure.is_finite()) {
            return;
        }
        let pressure = s.pressure.clamp(0.0, 1.0);
        match self.samples.last_mut() {
            Some(last) if (s.x - last.x).hypot(s.y - last.y) < MIN_SPACING => {
                last.pressure = last.pressure.max(pressure);
            }
            _ => self.samples.push(Sample { pressure, ..s }),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// The readings as kept, before smoothing.
    #[must_use]
    pub fn samples(&self) -> &[Sample] {
        &self.samples
    }

    /// Closed polygons to be filled with the nonzero winding rule.
    ///
    /// Each segment becomes the convex hull of the pen tip at its two ends.
    /// Neighbours share a whole tip, which gives round joins and caps with no
    /// gaps or spikes at any angle. All polygons have positive signed area.
    #[must_use]
    pub fn outline(&self, style: &PenStyle) -> Vec<Vec<Point>> {
        let tips = self.tips(style);
        let segments: Vec<_> = if tips.len() == 1 {
            vec![(tips[0], tips[0])]
        } else {
            tips.windows(2).map(|w| (w[0], w[1])).collect()
        };
        let last = segments.len().saturating_sub(1);
        let sides = |is_end| if is_end { END_SIDES } else { TIP_SIDES };
        segments
            .into_iter()
            .enumerate()
            .map(|(i, (a, b))| {
                let (a, b) = (
                    tip_corners(a, sides(i == 0)),
                    tip_corners(b, sides(i == last)),
                );
                hull(a.chain(b).collect())
            })
            // A zero-width stretch has no area to fill.
            .filter(|polygon| polygon.len() >= 3)
            .collect()
    }

    /// The box around the outline, or `None` when nothing would be drawn.
    #[must_use]
    pub fn bounds(&self, style: &PenStyle) -> Option<Rect> {
        self.outline(style)
            .into_iter()
            .flatten()
            .map(|p| Rect::from_corners(p, p))
            .reduce(|a, b| a.union(&b))
    }

    /// The middle of the line that [`Stroke::outline`] fills.
    #[must_use]
    pub fn path(&self, style: &PenStyle) -> Vec<Point> {
        self.tips(style).into_iter().map(|(p, _)| p).collect()
    }

    /// Smoothed centre and radius at each reading. The end points do not move.
    fn tips(&self, style: &PenStyle) -> Vec<(Point, f64)> {
        let width = |w: f64| {
            if w.is_finite() {
                w.clamp(0.0, LIMIT)
            } else {
                0.0
            }
        };
        let min = width(style.min_width);
        let max = width(style.max_width).max(min);
        // Kept below the smallest radius, so ink never leaves a raw reading.
        let max_shift = min / 4.0;
        let raw = &self.samples;
        (0..raw.len())
            .map(|i| {
                let here = raw[i];
                let mut centre = Point::new(here.x, here.y);
                let mut pressure = here.pressure;
                if i > 0 && i + 1 < raw.len() {
                    let (prev, next) = (raw[i - 1], raw[i + 1]);
                    let blend = |a: f64, b: f64, c: f64| (a + 2.0 * b + c) / 4.0;
                    pressure = blend(prev.pressure, here.pressure, next.pressure);
                    let dx = blend(prev.x, here.x, next.x) - here.x;
                    let dy = blend(prev.y, here.y, next.y) - here.y;
                    let shift = dx.hypot(dy);
                    if shift > 0.0 {
                        let scale = (max_shift / shift).min(1.0);
                        centre = Point::new(here.x + dx * scale, here.y + dy * scale);
                    }
                }
                (centre, (min + (max - min) * pressure) / 2.0)
            })
            .collect()
    }

    /// Overwrites the readings with zeros. Best effort only.
    pub(crate) fn wipe(&mut self) {
        self.samples.fill(Sample {
            x: 0.0,
            y: 0.0,
            pressure: 0.0,
        });
        std::hint::black_box(&mut self.samples);
    }
}

fn tip_corners((centre, radius): (Point, f64), sides: u32) -> impl Iterator<Item = Point> {
    (0..sides).map(move |i| {
        let angle = std::f64::consts::TAU * f64::from(i) / f64::from(sides);
        Point::new(
            centre.x + radius * angle.cos(),
            centre.y + radius * angle.sin(),
        )
    })
}

/// Convex hull by the monotone chain method, with positive signed area.
fn hull(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let mut out: Vec<Point> = Vec::new();
    // Lower side left to right, then upper side right to left.
    for _ in 0..2 {
        let start = out.len();
        for &p in &points {
            while out.len() >= start + 2 {
                let (o, a) = (out[out.len() - 2], out[out.len() - 1]);
                if (a.x - o.x) * (p.y - o.y) - (a.y - o.y) * (p.x - o.x) > 0.0 {
                    break;
                }
                out.pop();
            }
            out.push(p);
        }
        // The last point starts the other side.
        out.pop();
        points.reverse();
    }
    out
}

impl Ink {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.strokes.iter().all(Stroke::is_empty)
    }

    /// Removes every stroke, overwriting its readings first.
    pub fn clear(&mut self) {
        self.strokes.iter_mut().for_each(Stroke::wipe);
        self.strokes.clear();
    }

    /// The outlines of all strokes, filled together with the nonzero rule.
    #[must_use]
    pub fn outline(&self, style: &PenStyle) -> Vec<Vec<Point>> {
        self.strokes.iter().flat_map(|s| s.outline(style)).collect()
    }

    /// The box around the outline, or `None` when nothing would be drawn.
    #[must_use]
    pub fn bounds(&self, style: &PenStyle) -> Option<Rect> {
        self.strokes
            .iter()
            .filter_map(|s| s.bounds(style))
            .reduce(|a, b| a.union(&b))
    }
}

// Signatures are private: print counts, never coordinates.
impl fmt::Debug for Stroke {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stroke")
            .field("samples", &self.samples.len())
            .finish()
    }
}

impl fmt::Debug for Ink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let samples: usize = self.strokes.iter().map(|s| s.samples.len()).sum();
        f.debug_struct("Ink")
            .field("strokes", &self.strokes.len())
            .field("samples", &samples)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLE: PenStyle = PenStyle {
        min_width: 0.4,
        max_width: 1.6,
    };

    fn s(x: f64, y: f64, pressure: f64) -> Sample {
        Sample { x, y, pressure }
    }

    fn stroke(samples: &[(f64, f64, f64)]) -> Stroke {
        let mut out = Stroke::new();
        for &(x, y, p) in samples {
            out.push(s(x, y, p));
        }
        out
    }

    /// Nonzero winding rule, as the fill will apply it.
    fn covered(polys: &[Vec<Point>], p: Point) -> bool {
        let mut winding = 0;
        for poly in polys {
            for (i, &a) in poly.iter().enumerate() {
                let b = poly[(i + 1) % poly.len()];
                let side = (b.x - a.x) * (p.y - a.y) - (p.x - a.x) * (b.y - a.y);
                if a.y <= p.y && b.y > p.y && side > 0.0 {
                    winding += 1;
                } else if a.y > p.y && b.y <= p.y && side < 0.0 {
                    winding -= 1;
                }
            }
        }
        winding != 0
    }

    fn signed_area(poly: &[Point]) -> f64 {
        (0..poly.len())
            .map(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                a.x * b.y - b.x * a.y
            })
            .sum::<f64>()
            / 2.0
    }

    /// Covered height of the vertical line at `x`.
    fn thickness(polys: &[Vec<Point>], x: f64) -> f64 {
        let step = 0.001;
        let hits = (-3000..3000)
            .filter(|&i| covered(polys, Point::new(x, f64::from(i) * step)))
            .count();
        f64::from(u32::try_from(hits).unwrap()) * step
    }

    fn assert_sound(polys: &[Vec<Point>]) {
        for poly in polys {
            assert!(poly.len() >= 3);
            assert!(poly.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
            assert!(signed_area(poly) > 0.0, "winding differs or is flat");
        }
    }

    fn assert_line_covered(polys: &[Vec<Point>], samples: &[Sample]) {
        for pair in samples.windows(2) {
            for i in 0..=50 {
                let t = f64::from(i) / 50.0;
                let p = Point::new(
                    pair[0].x + (pair[1].x - pair[0].x) * t,
                    pair[0].y + (pair[1].y - pair[0].y) * t,
                );
                assert!(covered(polys, p), "hole in the line");
            }
        }
    }

    #[test]
    fn empty_stroke_draws_nothing() {
        let empty = Stroke::new();
        assert!(empty.is_empty());
        assert!(empty.outline(&STYLE).is_empty());
        assert!(Ink::default().is_empty());
        assert_eq!(Ink::default().bounds(&STYLE), None);
    }

    #[test]
    fn the_ends_stay_round_when_zoomed_in() {
        let style = PenStyle {
            min_width: 20.0,
            max_width: 20.0,
        };
        let line = [0.0, 30.0, 60.0, 90.0].map(|x| (x, 0.0, 1.0));
        for samples in [&line[..1], &line[..]] {
            let polygons = stroke(samples).outline(&style);
            let end = polygons.first().unwrap();
            let middles = end
                .iter()
                .zip(end.iter().cycle().skip(1))
                .map(|(a, b)| Point::new(f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y)))
                .filter(|p| p.x < -0.5);
            for p in middles {
                // At 400 percent this is a tenth of a pixel.
                assert!(p.x.hypot(p.y) > 10.0 - 0.025, "a corner shows at {p:?}");
            }
        }
    }

    #[test]
    fn single_sample_is_a_round_dot() {
        let dot = stroke(&[(2.0, 3.0, 1.0)]).outline(&STYLE);
        assert_sound(&dot);
        assert_eq!(dot.len(), 1);
        for i in 0..36 {
            let (sin, cos) = (f64::from(i) * 10.0).to_radians().sin_cos();
            assert!(covered(
                &dot,
                Point::new(2.0 + 0.77 * cos, 3.0 + 0.77 * sin)
            ));
            assert!(!covered(
                &dot,
                Point::new(2.0 + 0.81 * cos, 3.0 + 0.81 * sin)
            ));
        }
    }

    #[test]
    fn zero_pressure_still_marks_at_min_width() {
        let dot = stroke(&[(0.0, 0.0, 0.0)]).outline(&STYLE);
        assert!((thickness(&dot, 0.0) - 0.4).abs() < 0.02);
    }

    #[test]
    fn repeated_points_collapse_keeping_highest_pressure() {
        let st = stroke(&[(1.0, 1.0, 0.2), (1.0, 1.0, 0.9), (1.001, 1.0, 0.4)]);
        assert_eq!(st.samples(), [s(1.0, 1.0, 0.9)]);
        assert_sound(&st.outline(&STYLE));
    }

    #[test]
    fn bad_input_is_ignored_or_clamped() {
        let st = stroke(&[
            (f64::NAN, 0.0, 0.5),
            (0.0, f64::INFINITY, 0.5),
            (0.0, 0.0, f64::NAN),
            (1e300, 0.0, 0.5),
            (0.0, 0.0, -3.0),
            (5.0, 0.0, 7.0),
        ]);
        assert_eq!(st.samples(), [s(0.0, 0.0, 0.0), s(5.0, 0.0, 1.0)]);
        assert_sound(&st.outline(&STYLE));
    }

    #[test]
    fn bad_style_never_yields_invalid_numbers() {
        let st = stroke(&[(0.0, 0.0, 0.5), (5.0, 0.0, 0.5)]);
        for (min_width, max_width) in [
            (f64::NAN, 1.0),
            (0.4, f64::INFINITY),
            (-1.0, -2.0),
            (0.0, 0.0),
            (2.0, 1.0),
        ] {
            assert_sound(&st.outline(&PenStyle {
                min_width,
                max_width,
            }));
        }
    }

    #[test]
    fn two_points_make_a_capped_line() {
        let st = stroke(&[(0.0, 0.0, 0.5), (10.0, 0.0, 0.5)]);
        let polys = st.outline(&STYLE);
        assert_sound(&polys);
        assert_line_covered(&polys, st.samples());
        assert!(covered(&polys, Point::new(-0.45, 0.0)));
        assert!(covered(&polys, Point::new(10.45, 0.0)));
        assert!(!covered(&polys, Point::new(10.55, 0.0)));
    }

    #[test]
    fn width_follows_pressure() {
        let ramp: Vec<_> = (0..=20)
            .map(|i| (f64::from(i), 0.0, f64::from(i) / 20.0))
            .collect();
        let polys = stroke(&ramp).outline(&STYLE);
        for (x, width) in [(2.5, 0.55), (10.0, 1.0), (17.5, 1.45)] {
            assert!((thickness(&polys, x) - width).abs() < 0.06, "at {x}");
        }
    }

    #[test]
    fn jitter_is_smoothed_and_ends_stay_put() {
        let zigzag: Vec<_> = (0..=20)
            .map(|i| (f64::from(i) * 0.3, f64::from(i % 2) * 0.08, 0.5))
            .collect();
        let polys = stroke(&zigzag).outline(&STYLE);
        // Smoothed centre is y = 0.04, so the edges are level.
        for x in [1.5, 1.65, 3.0, 3.15] {
            assert!((thickness(&polys, x) - 1.0).abs() < 0.04, "at {x}");
        }
        assert!(covered(&polys, Point::new(-0.49, 0.0)));
        assert!(!covered(&polys, Point::new(-0.52, 0.0)));
        assert!(covered(&polys, Point::new(6.49, 0.0)));
    }

    #[test]
    fn pressure_is_smoothed() {
        let spike: Vec<_> = (0..=10)
            .map(|i| (f64::from(i) * 2.0, 0.0, if i == 5 { 1.0 } else { 0.0 }))
            .collect();
        let polys = stroke(&spike).outline(&STYLE);
        assert!((thickness(&polys, 10.0) - 1.0).abs() < 0.04);
    }

    #[test]
    fn sharp_turns_leave_no_gaps_or_spikes() {
        for path in [
            vec![(0.0, 0.0, 1.0), (10.0, 0.0, 1.0), (0.0, 0.0, 1.0)],
            vec![(0.0, 0.0, 0.1), (10.0, 0.0, 1.0), (0.0, 0.01, 0.1)],
            vec![
                (0.0, 0.0, 0.5),
                (8.0, 0.0, 0.5),
                (0.0, 4.0, 0.5),
                (8.0, 4.0, 0.5),
            ],
        ] {
            let st = stroke(&path);
            let polys = st.outline(&STYLE);
            assert_sound(&polys);
            // Smoothing may move a corner, but never off the raw sample.
            for sample in st.samples() {
                assert!(covered(&polys, Point::new(sample.x, sample.y)));
            }
            let ink = Ink { strokes: vec![st] };
            let b = ink.bounds(&STYLE).unwrap();
            assert!(b.x0 >= -0.8 && b.x1 <= 10.8 && b.y0 >= -0.8 && b.y1 <= 4.8);
        }
    }

    #[test]
    fn loops_and_overlaps_have_no_holes() {
        let loops: Vec<_> = (0..200)
            .map(|i| {
                let a = f64::from(i) * 0.13;
                let p = 0.5 + 0.5 * (a * 0.7).sin();
                (3.0 * a.cos() + a * 0.1, 3.0 * a.sin(), p)
            })
            .collect();
        let st = stroke(&loops);
        let polys = st.outline(&STYLE);
        assert_sound(&polys);
        // Position smoothing moves less than the smallest radius.
        for sample in st.samples() {
            assert!(covered(&polys, Point::new(sample.x, sample.y)));
        }
        for pair in st.samples().windows(2) {
            let mid = Point::new(
                f64::midpoint(pair[0].x, pair[1].x),
                f64::midpoint(pair[0].y, pair[1].y),
            );
            assert!(covered(&polys, mid));
        }
        let points: usize = polys.iter().map(Vec::len).sum();
        assert!(points <= st.samples().len() * 20);
    }

    #[test]
    fn bounds_contain_the_outline() {
        let ink = Ink {
            strokes: vec![
                stroke(&[(0.0, 0.0, 1.0), (5.0, 2.0, 1.0)]),
                stroke(&[(-4.0, 7.0, 0.0)]),
            ],
        };
        let b = ink.bounds(&STYLE).unwrap();
        let polys = ink.outline(&STYLE);
        assert!(polys.iter().flatten().all(|&p| b.contains(p)));
        assert!((b.x0 - -4.2).abs() < 0.01);
        assert!((b.y0 - -0.8).abs() < 0.01);
        assert!((b.x1 - 5.8).abs() < 0.01);
        assert!((b.y1 - 7.2).abs() < 0.01);
    }

    #[test]
    fn clear_empties_and_wipe_zeroes() {
        let mut st = stroke(&[(1.0, 2.0, 0.5), (3.0, 4.0, 0.5)]);
        st.wipe();
        assert!(st.samples().iter().all(|&v| v == s(0.0, 0.0, 0.0)));
        let mut ink = Ink { strokes: vec![st] };
        assert!(!ink.is_empty());
        ink.clear();
        assert!(ink.is_empty());
        assert!(ink.strokes.is_empty());
    }

    #[test]
    fn debug_hides_coordinates() {
        let st = stroke(&[(123.0, 456.0, 0.5), (789.0, 456.0, 0.5)]);
        assert_eq!(format!("{st:?}"), "Stroke { samples: 2 }");
        let ink = Ink { strokes: vec![st] };
        assert_eq!(
            format!("{ink:#?}"),
            "Ink {\n    strokes: 1,\n    samples: 2,\n}"
        );
    }
}
