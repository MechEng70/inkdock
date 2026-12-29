// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tells a pan by finger from a resting palm.
//!
//! Two fingers pan at any time, one finger only while the Pan button is on. A
//! pen near the screen means that whatever else touches it is a palm. If the pen
//! turns up during a pan, that was a palm too, and the pan is taken back.

use ink_core::Point;

/// How far fingers must go before they pan, in millimetres.
const START: f64 = 3.0;
/// Two fingers come down together, in microseconds.
const TOGETHER: i64 = 400_000;

struct Finger {
    id: usize,
    start: Point,
    at: Point,
    began: i64,
}

#[derive(Default)]
pub struct Touches {
    fingers: Vec<Finger>,
    /// How far this pan has gone.
    panned: Option<Point>,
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
    }

    /// Gives how far to pan. `one` finger is enough while the Pan button is on.
    pub fn moved(&mut self, id: usize, at: Point, one: bool, per_mm: f64) -> Option<Point> {
        let count = self.fingers.len();
        let finger = self.fingers.iter_mut().find(|f| f.id == id)?;
        let step = Point::new(at.x - finger.at.x, at.y - finger.at.y);
        finger.at = at;
        if self.is_spoiled || !(count == 2 || (one && count == 1)) {
            return None;
        }
        if self.panned.is_none() {
            if !self.go_together(START * per_mm) {
                return None;
            }
            // From here, so that it does not start with a jump.
            self.panned = Some(Point::default());
            return None;
        }
        #[allow(clippy::cast_precision_loss)]
        let share = 1.0 / count as f64;
        let by = Point::new(step.x * share, step.y * share);
        let sum = self.panned.get_or_insert_default();
        *sum = Point::new(sum.x + by.x, sum.y + by.y);
        Some(by)
    }

    /// Every finger has gone far enough, and in about the same direction.
    fn go_together(&self, far: f64) -> bool {
        let ways: Vec<_> = self
            .fingers
            .iter()
            .map(|f| (f.at.x - f.start.x, f.at.y - f.start.y))
            .collect();
        ways.iter().all(|w| w.0.hypot(w.1) >= far)
            && ways.windows(2).all(|w| {
                let (a, b) = (w[0], w[1]);
                a.0 * b.0 + a.1 * b.1 > 0.7 * a.0.hypot(a.1) * b.0.hypot(b.1)
            })
    }

    pub fn end(&mut self, id: usize) {
        self.fingers.retain(|f| f.id != id);
        self.panned = None;
        self.is_spoiled = !self.fingers.is_empty();
    }

    /// A pen is there, so this was a palm. Gives how far to pan back.
    pub fn pen_came(&mut self) -> Option<Point> {
        self.is_spoiled = !self.fingers.is_empty();
        let sum = self.panned.take()?;
        Some(Point::new(-sum.x, -sum.y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    /// Moves both fingers by 10 pixels at a time and gives the whole pan.
    fn drag(t: &mut Touches, one: bool, steps: i32) -> Point {
        let mut sum = Point::default();
        for i in 1..=steps {
            let x = f64::from(i) * 10.0;
            for (id, y) in [(1, 0.0), (2, 100.0)] {
                if let Some(by) = t.moved(id, p(x, y), one, 6.0) {
                    sum = p(sum.x + by.x, sum.y + by.y);
                }
            }
        }
        sum
    }

    #[test]
    fn two_fingers_pan_after_a_few_millimetres() {
        let mut t = Touches::default();
        t.begin(1, p(0.0, 0.0), 0, false);
        t.begin(2, p(0.0, 100.0), 100_000, false);
        assert_eq!(drag(&mut t, false, 1), Point::default());
        assert!((drag(&mut t, false, 12).x - 100.0).abs() < 10.1);
        // The finger that stays behind does nothing.
        t.end(1);
        assert!(t.moved(2, p(400.0, 100.0), false, 6.0).is_none());
        t.end(2);
        assert!(!t.is_spoiled);
    }

    #[test]
    fn one_finger_pans_only_with_the_button() {
        for one in [false, true] {
            let mut t = Touches::default();
            t.begin(1, p(0.0, 0.0), 0, false);
            assert_eq!(drag(&mut t, one, 12).x > 90.0, one);
        }
    }

    #[test]
    fn a_palm_does_not_pan() {
        // The pen is near.
        let mut t = Touches::default();
        t.begin(1, p(0.0, 0.0), 0, true);
        t.begin(2, p(0.0, 100.0), 0, false);
        assert_eq!(drag(&mut t, true, 12), Point::default());
        // Resting, with small movements.
        let mut t = Touches::default();
        t.begin(1, p(0.0, 0.0), 0, false);
        t.begin(2, p(0.0, 100.0), 0, false);
        for i in 0..50 {
            let x = f64::from(i % 3) * 5.0;
            assert!(t.moved(1, p(x, 0.0), true, 6.0).is_none());
        }
        // Three places at once, or one after the other.
        for third in [0, 900_000] {
            let mut t = Touches::default();
            t.begin(1, p(0.0, 0.0), 0, false);
            t.begin(2, p(0.0, 100.0), third, false);
            if third == 0 {
                t.begin(3, p(50.0, 50.0), 0, false);
            }
            assert_eq!(drag(&mut t, false, 12), Point::default());
        }
    }

    #[test]
    fn a_pan_is_taken_back_when_the_pen_comes() {
        let mut t = Touches::default();
        t.begin(1, p(0.0, 0.0), 0, false);
        t.begin(2, p(0.0, 100.0), 0, false);
        let went = drag(&mut t, false, 12);
        let back = t.pen_came().unwrap();
        assert!((went.x + back.x).abs() < 1e-9 && went.x > 50.0);
        assert!(t.moved(1, p(500.0, 0.0), false, 6.0).is_none());
        assert!(t.pen_came().is_none());
        t.end(1);
        t.end(2);
        t.begin(1, p(0.0, 0.0), 2_000_000, false);
        t.begin(2, p(0.0, 100.0), 2_000_000, false);
        assert!(drag(&mut t, false, 12).x > 50.0);
    }
}
