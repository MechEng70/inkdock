// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Decides when a touch is probably a palm.

use std::cell::Cell;

/// Touches are ignored this long after the pen was last seen, in microseconds.
const QUIET_TIME: i64 = 500_000;

/// Remembers when the pen was last near the screen. Times are in microseconds
/// from any steady clock.
#[derive(Debug, Default)]
pub struct PalmGuard {
    pen_down: Cell<bool>,
    last_seen: Cell<Option<i64>>,
    last_press_was_touch: Cell<bool>,
}

impl PalmGuard {
    /// The pen hovered, moved or touched the screen.
    pub fn pen_seen(&self, now: i64) {
        self.last_seen.set(Some(now));
    }

    pub fn pen_down(&self, now: i64) {
        self.pen_down.set(true);
        self.pen_seen(now);
    }

    pub fn pen_up(&self, now: i64) {
        self.pen_down.set(false);
        self.pen_seen(now);
    }

    /// Notes what pressed last, so a button can tell a palm from a pen.
    pub fn pressed(&self, by_touch: bool) {
        self.last_press_was_touch.set(by_touch);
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
        !(self.last_press_was_touch.get() && self.pen_active(now))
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
    fn pen_and_mouse_can_always_press_buttons() {
        let g = PalmGuard::default();
        g.pen_down(0);
        g.pressed(false);
        assert!(g.accepts_click(1));
    }
}
