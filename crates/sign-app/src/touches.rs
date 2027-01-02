// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tells fingers that move the view from a resting palm.
//!
//! Two fingers pan and zoom at any time, one finger only pans, and only while the
//! Pan button is on. A pen near the screen means that whatever else touches it is
//! a palm. If the pen turns up while fingers move the view, that was a palm too,
//! and all of it is taken back.

use ink_core::Point;

/// How far fingers must go before they do anything, in millimetres.
const START: f64 = 3.0;
/// Fingers that slide side by side never keep exactly the same distance. Only
/// more than this zooms, in millimetres.
const LOOSE: f64 = 6.0;
/// Two fingers come down together, in microseconds.
const TOGETHER: i64 = 400_000;
/// A tap is shorter than this, in microseconds. A palm rests longer.
const TAP: i64 = 500_000;

struct Finger {
    id: usize,
    start: Point,
    at: Point,
    began: i64,
}

/// What the fingers have done to the view since the last time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    pub by: Point,
    /// How much larger everything gets around the middle of the fingers.
    pub grown: f64,
    pub around: Point,
    /// The first one since the fingers came down.
    pub is_first: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Doing {
    /// Only this, until the distance between the fingers has clearly changed.
    /// It was this much when they started.
    Sliding(f64),
    Pinching,
}

#[derive(Default)]
pub struct Touches {
    fingers: Vec<Finger>,
    doing: Option<Doing>,
    has_moved: bool,
    /// Nothing counts until every finger is up.
    is_spoiled: bool,
}

impl Touches {
    pub fn begin(&mut self, id: usize, at: Point, now: i64, is_pen_near: bool) {
        let is_late = self
            .fingers
            .first()
            .is_some_and(|f| now - f.began > TOGETHER);
        if is_pen_near || is_late || self.fingers.len() == 2 {
            self.is_spoiled = true;
        }
        self.fingers.push(Finger {
            id,
            start: at,
            at,
            began: now,
        });
        // Both have to show what they do, also if one was already panning.
        self.doing = None;
        for finger in &mut self.fingers {
            finger.start = finger.at;
        }
    }

    /// Gives what to do. `one` finger is enough while the Pan button is on.
    pub fn moved(&mut self, id: usize, at: Point, one: bool, per_mm: f64) -> Option<Step> {
        let (old_middle, old_apart) = self.spread();
        let count = self.fingers.len();
        let finger = self.fingers.iter_mut().find(|f| f.id == id)?;
        finger.at = at;
        if self.is_spoiled || !(count == 2 || (one && count == 1)) {
            return None;
        }
        let (around, apart) = self.spread();
        let Some(doing) = self.doing else {
            // From here, so that it does not start with a jump.
            self.doing = self.start(START * per_mm, apart);
            return None;
        };
        if let Doing::Sliding(first) = doing
            && count == 2
            && (apart - first).abs() > LOOSE * per_mm
        {
            self.doing = Some(Doing::Pinching);
        }
        let zooms = doing == Doing::Pinching && old_apart > 0.0 && apart > 0.0;
        Some(Step {
            by: Point::new(around.x - old_middle.x, around.y - old_middle.y),
            grown: if zooms { apart / old_apart } else { 1.0 },
            around,
            is_first: !std::mem::replace(&mut self.has_moved, true),
        })
    }

    /// The middle of the fingers, and how far they are from each other.
    fn spread(&self) -> (Point, f64) {
        match self.fingers.as_slice() {
            [] => (Point::default(), 0.0),
            [one] => (one.at, 0.0),
            [a, b, ..] => (
                Point::new(f64::midpoint(a.at.x, b.at.x), f64::midpoint(a.at.y, b.at.y)),
                a.at.distance(b.at),
            ),
        }
    }

    /// Every finger has gone far enough, and in about the same direction or
    /// about the opposite one.
    fn start(&self, far: f64, apart: f64) -> Option<Doing> {
        let ways: Vec<_> = self
            .fingers
            .iter()
            .map(|f| Point::new(f.at.x - f.start.x, f.at.y - f.start.y))
            .collect();
        if ways.iter().any(|w| w.x.hypot(w.y) < far) {
            return None;
        }
        let &[a, b] = ways.as_slice() else {
            return Some(Doing::Sliding(apart));
        };
        // 1 is the same direction, -1 the opposite one.
        let alike = (a.x * b.x + a.y * b.y) / (a.x.hypot(a.y) * b.x.hypot(b.y));
        let first = self.fingers[0].start.distance(self.fingers[1].start);
        if alike > 0.7 {
            Some(Doing::Sliding(apart))
        } else if alike < -0.5 && (apart - first).abs() >= far {
            Some(Doing::Pinching)
        } else {
            None
        }
    }

    /// Gives where a single finger has tapped, if it did.
    pub fn end(&mut self, id: usize, now: i64, per_mm: f64) -> Option<Point> {
        let tap = match self.fingers.as_slice() {
            [f] if f.id == id && !self.is_spoiled && self.doing.is_none() => {
                (now - f.began < TAP && f.at.distance(f.start) < START * per_mm).then_some(f.at)
            }
            _ => None,
        };
        self.fingers.retain(|f| f.id != id);
        self.doing = None;
        self.is_spoiled = !self.fingers.is_empty();
        // While one of them is still there, it can turn out to be a palm.
        self.has_moved &= self.is_spoiled;
        tap
    }

    /// A pen is there, so this was a palm. Returns true if it has moved the view,
    /// which is to be taken back.
    pub fn pen_came(&mut self) -> bool {
        self.is_spoiled = !self.fingers.is_empty();
        self.doing = None;
        std::mem::take(&mut self.has_moved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    const A: Point = Point::new(100.0, 0.0);
    const B: Point = Point::new(200.0, 0.0);

    fn two(now: i64) -> Touches {
        let mut t = Touches::default();
        t.begin(1, A, 0, false);
        t.begin(2, B, now, false);
        t
    }

    /// Moves the fingers to these places in small steps. Gives the whole pan and
    /// how much it was zoomed.
    fn go(t: &mut Touches, one: bool, a: (Point, Point), b: (Point, Point)) -> (Point, f64) {
        let (mut sum, mut zoom) = (Point::default(), 1.0);
        for i in 1..=50 {
            let part = f64::from(i) / 50.0;
            for (id, (from, to)) in [(1, a), (2, b)] {
                let at = p(
                    from.x + (to.x - from.x) * part,
                    from.y + (to.y - from.y) * part,
                );
                if let Some(step) = t.moved(id, at, one, 6.0) {
                    sum = p(sum.x + step.by.x, sum.y + step.by.y);
                    zoom *= step.grown;
                }
            }
        }
        (sum, zoom)
    }

    fn drag(t: &mut Touches, one: bool) -> Point {
        let (by, zoom) = go(t, one, (A, p(220.0, 0.0)), (B, p(320.0, 0.0)));
        assert!((zoom - 1.0).abs() < 1e-9, "a slide zoomed by {zoom}");
        by
    }

    #[test]
    fn two_fingers_pan_after_a_few_millimetres() {
        let mut t = two(100_000);
        let by = drag(&mut t, false);
        assert!((by.x - 100.0).abs() < 5.0, "{by:?}");
        // The finger that stays behind does nothing.
        assert!(t.end(1, 900_000, 6.0).is_none());
        assert!(t.moved(2, p(400.0, 100.0), false, 6.0).is_none());
        assert!(t.end(2, 900_000, 6.0).is_none());
        assert!(!t.is_spoiled);
    }

    #[test]
    fn two_fingers_zoom_apart_and_together() {
        // It starts after 3 mm, 18 pixels here, for each finger. So the rest is a
        // little less than 3 times and more than 0.4 times.
        for (a, b, wanted) in [
            (p(0.0, 0.0), p(300.0, 0.0), 1.9..2.4),
            (p(130.0, 0.0), p(170.0, 0.0), 0.5..0.75),
            // Turning a little as well.
            (p(20.0, 40.0), p(280.0, -40.0), 1.7..2.2),
        ] {
            let (by, zoom) = go(&mut two(0), false, (A, a), (B, b));
            assert!(wanted.contains(&zoom), "{zoom} is not {wanted:?}");
            assert!(by.x.hypot(by.y) < 3.0, "{by:?}");
        }
    }

    #[test]
    fn a_slide_can_turn_into_a_zoom_and_the_other_way() {
        let mut t = two(0);
        // Side by side, not at exactly the same distance.
        let (by, zoom) = go(&mut t, false, (A, p(200.0, 0.0)), (B, p(320.0, 0.0)));
        assert!(by.x > 80.0 && (zoom - 1.0).abs() < 1e-9, "{zoom}");
        // Then clearly apart, while they go on.
        let (a, b) = (
            (p(200.0, 0.0), p(250.0, 0.0)),
            (p(320.0, 0.0), p(570.0, 0.0)),
        );
        let (by, zoom) = go(&mut t, false, a, b);
        assert!(by.x > 140.0 && zoom > 1.8, "{by:?} {zoom}");
    }

    #[test]
    fn one_finger_pans_only_with_the_button() {
        for one in [false, true] {
            let mut t = Touches::default();
            t.begin(1, A, 0, false);
            let by = go(&mut t, one, (A, p(220.0, 0.0)), (B, B)).0;
            assert_eq!(by.x > 90.0, one);
        }
    }

    #[test]
    fn a_palm_neither_pans_nor_zooms() {
        let nothing = (Point::default(), 1.0);
        let apart = |t: &mut Touches, one| go(t, one, (A, p(0.0, 0.0)), (B, p(300.0, 0.0)));
        // The pen is near.
        let mut t = Touches::default();
        t.begin(1, A, 0, true);
        t.begin(2, B, 0, false);
        assert_eq!(apart(&mut t, true), nothing);
        // Resting, with small movements.
        let mut t = two(0);
        for i in 0..50 {
            let x = f64::from(i % 3) * 5.0;
            assert!(t.moved(1, p(100.0 + x, 0.0), true, 6.0).is_none());
            assert!(t.moved(2, p(200.0 - x, 0.0), true, 6.0).is_none());
        }
        // A palm that rests, and one finger that moves, whichever came first.
        for (a, b) in [(A, p(400.0, 30.0)), (p(-200.0, 30.0), B)] {
            assert_eq!(go(&mut two(100_000), false, (A, a), (B, b)), nothing);
        }
        // Three places at once, or one after the other.
        for third in [0, 900_000] {
            let mut t = two(third);
            if third == 0 {
                t.begin(3, p(50.0, 50.0), 0, false);
            }
            assert_eq!(apart(&mut t, false), nothing);
            assert_eq!(drag(&mut t, false), nothing.0);
        }
    }

    #[test]
    fn a_pan_or_zoom_is_taken_back_when_the_pen_comes() {
        for (a, b) in [(p(200.0, 0.0), p(300.0, 0.0)), (p(0.0, 0.0), p(300.0, 0.0))] {
            let mut t = two(0);
            assert!(!t.pen_came(), "nothing has moved yet");
            t.end(1, 0, 6.0);
            t.end(2, 0, 6.0);
            let mut t = two(0);
            assert!(go(&mut t, false, (A, a), (B, b)) != (Point::default(), 1.0));
            assert!(t.pen_came());
            assert!(!t.pen_came());
            assert!(t.moved(1, p(500.0, 0.0), false, 6.0).is_none());
            t.end(1, 0, 6.0);
            t.end(2, 0, 6.0);
            t.begin(1, A, 2_000_000, false);
            t.begin(2, B, 2_000_000, false);
            assert!(drag(&mut t, false).x > 50.0);
        }
    }

    #[test]
    fn a_palm_beside_a_panning_finger_does_not_zoom() {
        let mut t = Touches::default();
        t.begin(1, A, 0, false);
        assert!(go(&mut t, true, (A, p(160.0, 0.0)), (B, B)).0.x > 20.0);
        let palm = p(400.0, 0.0);
        t.begin(2, palm, 300_000, false);
        let more = go(
            &mut t,
            true,
            (p(160.0, 0.0), p(20.0, 0.0)),
            (palm, p(403.0, 0.0)),
        );
        assert_eq!(more, (Point::default(), 1.0));
        assert!(t.pen_came(), "the pan before it is taken back too");
    }

    #[test]
    fn a_pan_is_taken_back_while_one_finger_is_still_there() {
        let mut t = two(0);
        drag(&mut t, false);
        t.end(1, 900_000, 6.0);
        assert!(t.pen_came());
        let mut t = two(0);
        drag(&mut t, false);
        t.end(1, 900_000, 6.0);
        t.end(2, 900_000, 6.0);
        assert!(!t.pen_came(), "they were fingers");
    }

    #[test]
    fn a_short_touch_of_one_finger_is_a_tap() {
        let tap = |long: i64, by: f64, is_pen_near: bool| {
            let mut t = Touches::default();
            t.begin(1, A, 0, is_pen_near);
            t.moved(1, p(A.x + by, 0.0), true, 6.0);
            t.end(1, long, 6.0)
        };
        assert_eq!(tap(100_000, 4.0, false), Some(p(104.0, 0.0)));
        assert_eq!(tap(100_000, 30.0, false), None);
        assert_eq!(tap(900_000, 0.0, false), None, "a palm rests");
        assert_eq!(tap(100_000, 0.0, true), None, "the pen is near");
        // Neither of two.
        let mut t = two(0);
        assert_eq!(t.end(1, 100_000, 6.0), None);
        assert_eq!(t.end(2, 100_000, 6.0), None);
    }
}
