// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Decides when a touch is probably a palm.

use std::cell::{Cell, RefCell};

/// Touches are ignored this long after the pen was last seen, in microseconds.
const QUIET_TIME: i64 = 500_000;

/// Remembers when the pen was last near the screen. Times are in microseconds
/// from any steady clock.
#[derive(Debug, Default)]
pub struct PalmGuard {
    pen_down: Cell<bool>,
    last_seen: Cell<Option<i64>>,
    last_press_was_touch: Cell<bool>,
    /// When the pen wrote last.
    wrote: Cell<Option<i64>>,
    /// The fingers on the glass, and when each came.
    fingers: RefCell<Vec<(usize, i64)>>,
    /// When the finger came that was the last to come or go.
    touched: Cell<i64>,
    is_quick: bool,
}

impl PalmGuard {
    /// For buttons beside a page, where pen and finger take turns all the time. A
    /// touch is a palm only if the pen wrote while it lasted, so a finger never
    /// has to tap twice.
    pub fn quick() -> Self {
        Self {
            is_quick: true,
            ..Self::default()
        }
    }

    /// The pen hovered, moved or touched the screen.
    pub fn pen_seen(&self, now: i64) {
        self.last_seen.set(Some(now));
    }

    pub fn pen_down(&self, now: i64) {
        self.pen_down.set(true);
        self.wrote.set(Some(now));
        self.pen_seen(now);
    }

    pub fn pen_up(&self, now: i64) {
        self.pen_down.set(false);
        self.wrote.set(Some(now));
        self.pen_seen(now);
    }

    /// Notes what pressed last, so a button can tell a palm from a pen.
    pub fn pressed(&self, by_touch: bool) {
        self.last_press_was_touch.set(by_touch);
    }

    /// A finger or a palm came down. The number tells it from others.
    pub fn touched(&self, finger: usize, now: i64) {
        let mut fingers = self.fingers.borrow_mut();
        fingers.retain(|(f, _)| *f != finger);
        fingers.push((finger, now));
        self.pressed(true);
        self.touched.set(now);
    }

    /// It is gone. A button hears of its click after that, so this one counts,
    /// whatever the pen or another finger did in the meantime.
    pub fn lifted(&self, finger: usize) {
        let mut fingers = self.fingers.borrow_mut();
        if let Some(i) = fingers.iter().position(|(f, _)| *f == finger) {
            self.touched.set(fingers.remove(i).1);
            self.pressed(true);
        }
    }

    /// True while the pen is in use, or was a moment ago.
    pub fn pen_active(&self, now: i64) -> bool {
        self.pen_down.get()
            || self
                .last_seen
                .get()
                .is_some_and(|seen| now.saturating_sub(seen) < QUIET_TIME)
    }

    /// Whether a button click should count.
    pub fn accepts_click(&self, now: i64) -> bool {
        let is_writing = if self.is_quick {
            self.pen_down.get() || self.wrote.get().is_some_and(|t| t >= self.touched.get())
        } else {
            self.pen_active(now)
        };
        !(self.last_press_was_touch.get() && is_writing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_works_when_no_pen_was_used() {
        let g = PalmGuard::default();
        g.pressed(true);
        assert!(g.accepts_click(0));
    }

    #[test]
    fn palm_is_ignored_while_the_pen_is_down_or_near() {
        let g = PalmGuard::default();
        g.pen_down(0);
        g.pressed(true);
        // The pen can rest in one place for a long time.
        assert!(!g.accepts_click(60_000_000));
        g.pen_up(60_000_000);
        assert!(!g.accepts_click(60_499_999));
        assert!(g.accepts_click(60_500_000));
        g.pen_seen(70_000_000);
        assert!(!g.accepts_click(70_100_000));
    }

    #[test]
    fn beside_a_page_only_a_touch_during_writing_is_a_palm() {
        let g = PalmGuard::quick();
        g.pen_down(0);
        g.pen_up(10);
        // Right after the pen, and with the pen near.
        g.touched(1, 20);
        g.pen_seen(30);
        g.lifted(1);
        assert!(g.accepts_click(40));
    }

    #[test]
    fn a_palm_that_was_there_before_the_pen_presses_nothing() {
        let g = PalmGuard::quick();
        g.touched(1, 50);
        g.touched(2, 51);
        // The pen is a press too, and it counts.
        g.pen_down(60);
        g.pressed(false);
        assert!(g.accepts_click(60));
        g.lifted(1);
        assert!(!g.accepts_click(70));
        g.pen_up(80);
        g.pressed(false);
        // Another part of the palm came later.
        g.touched(3, 90);
        g.lifted(2);
        assert!(!g.accepts_click(95));
        g.lifted(3);
        assert!(g.accepts_click(100));
    }

    #[test]
    fn pen_and_mouse_can_always_press_buttons() {
        let g = PalmGuard::default();
        g.pen_down(0);
        g.pressed(false);
        assert!(g.accepts_click(1));
    }
}
