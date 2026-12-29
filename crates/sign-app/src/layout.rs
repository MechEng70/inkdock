// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where pages sit in the scrolling column, and zoom. Plain numbers only, in
//! widget pixels unless stated.

use std::ops::Range;

/// Space around the column and between pages.
pub const MARGIN: i32 = 12;
pub const GAP: i32 = 12;

/// Widget pixels per PDF point at 100 percent.
pub const ACTUAL_SIZE: f64 = 96.0 / 72.0;

const ZOOM_STEP: f64 = 1.25;
const MIN_ZOOM: f64 = 0.25 * ACTUAL_SIZE;
const MAX_ZOOM: f64 = 3.0 * ACTUAL_SIZE;
/// Fit width may go further, for very small or very large pages.
const MIN_FIT: f64 = 0.02;

pub fn zoom_in(scale: f64) -> f64 {
    // Never steps backwards when fit width has gone past the limit.
    (scale * ZOOM_STEP).min(MAX_ZOOM).max(scale)
}

pub fn zoom_out(scale: f64) -> f64 {
    (scale / ZOOM_STEP).max(MIN_ZOOM).min(scale)
}

/// The scale at which the widest page fills the view.
pub fn fit_scale(sizes: &[(f64, f64)], view_width: f64) -> f64 {
    let widest = sizes.iter().map(|s| s.0).fold(0.0, f64::max);
    if widest <= 0.0 {
        return ACTUAL_SIZE;
    }
    ((view_width - f64::from(2 * MARGIN)) / widest).clamp(MIN_FIT, MAX_ZOOM)
}

/// Widget size of one page.
pub fn page_pixels(size: (f64, f64), scale: f64) -> (i32, i32) {
    let pixels = |points: f64| (points * scale).round().max(1.0) as i32;
    (pixels(size.0), pixels(size.1))
}

/// A spot on a page, as fractions of its width and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub page: usize,
    pub fx: f64,
    pub fy: f64,
}

#[derive(Debug, Default, Clone)]
pub struct Layout {
    pages: Vec<(i32, i32)>,
    tops: Vec<i32>,
    widest: i32,
    height: i32,
}

impl Layout {
    pub fn new(sizes: &[(f64, f64)], scale: f64) -> Self {
        let pages: Vec<_> = sizes.iter().map(|&s| page_pixels(s, scale)).collect();
        let mut y = MARGIN;
        let tops = pages
            .iter()
            .map(|page| {
                let top = y;
                y = y.saturating_add(page.1 + GAP);
                top
            })
            .collect();
        Self {
            widest: pages.iter().map(|p| p.0).max().unwrap_or(0),
            height: if pages.is_empty() {
                0
            } else {
                y - GAP + MARGIN
            },
            pages,
            tops,
        }
    }

    pub fn content_width(&self) -> i32 {
        self.widest + 2 * MARGIN
    }

    pub fn content_height(&self) -> i32 {
        self.height
    }

    /// Left, top, width and height of a page when the view is this wide.
    pub fn page_rect(&self, index: usize, view_width: f64) -> (f64, f64, f64, f64) {
        let (w, h) = self.pages[index];
        let column = view_width.max(f64::from(self.content_width()));
        let x = ((column - f64::from(w)) / 2.0).floor();
        (x, f64::from(self.tops[index]), f64::from(w), f64::from(h))
    }

    fn bottom(&self, index: usize) -> f64 {
        f64::from(self.tops[index] + self.pages[index].1)
    }

    /// Pages that are at least partly between `top` and `top + height`.
    pub fn visible(&self, top: f64, height: f64) -> Range<usize> {
        if height <= 0.0 {
            return 0..0;
        }
        let count = self.pages.len();
        let first = partition(count, |i| self.bottom(i) <= top);
        let end = partition(count, |i| f64::from(self.tops[i]) < top + height);
        first..end.max(first)
    }

    /// The visible pages and one neighbour on each side: those worth keeping
    /// rendered.
    pub fn keep(&self, top: f64, height: f64) -> Range<usize> {
        let visible = self.visible(top, height);
        if visible.is_empty() {
            return visible;
        }
        visible.start.saturating_sub(1)..(visible.end + 1).min(self.pages.len())
    }

    /// The page to name in the page indicator: the one showing the most,
    /// or the last one when scrolled to the end.
    pub fn current_page(&self, top: f64, height: f64) -> usize {
        let visible = self.visible(top, height);
        if top > 0.0 && top + height >= f64::from(self.height) - 1.0 {
            return self.pages.len().saturating_sub(1);
        }
        let shown = |i: usize| self.bottom(i).min(top + height) - f64::from(self.tops[i]).max(top);
        visible.clone().fold(
            visible.start,
            |best, i| {
                if shown(i) > shown(best) { i } else { best }
            },
        )
    }

    /// The page spot under a point of the column.
    pub fn anchor_at(&self, x: f64, y: f64, view_width: f64) -> Option<Anchor> {
        let count = self.pages.len();
        if count == 0 {
            return None;
        }
        let page = partition(count, |i| self.bottom(i) <= y).min(count - 1);
        let (left, top, w, h) = self.page_rect(page, view_width);
        Some(Anchor {
            page,
            fx: (x - left) / w,
            fy: (y - top) / h,
        })
    }

    /// The column point of a page spot.
    pub fn position_of(&self, anchor: Anchor, view_width: f64) -> (f64, f64) {
        let (left, top, w, h) = self.page_rect(anchor.page, view_width);
        (left + anchor.fx * w, top + anchor.fy * h)
    }
}

/// First index in `0..count` for which `before` is false.
fn partition(count: usize, before: impl Fn(usize) -> bool) -> usize {
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low + (high - low) / 2;
        if before(middle) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn mixed() -> Layout {
        Layout::new(&[(100.0, 200.0), (300.0, 100.0), (100.0, 200.0)], 2.0)
    }

    #[test]
    fn pages_stack_with_margins_and_centre() {
        let layout = mixed();
        assert_eq!(layout.content_width(), 624);
        assert_eq!(layout.content_height(), 12 + 400 + 12 + 200 + 12 + 400 + 12);
        assert_eq!(layout.page_rect(0, 1000.0), (400.0, 12.0, 200.0, 400.0));
        assert_eq!(layout.page_rect(1, 100.0), (12.0, 424.0, 600.0, 200.0));
    }

    #[test]
    fn visible_and_kept_pages() {
        let layout = mixed();
        assert_eq!(layout.visible(0.0, 100.0), 0..1);
        assert_eq!(layout.keep(0.0, 100.0), 0..2);
        assert_eq!(layout.visible(400.0, 100.0), 0..2);
        assert_eq!(layout.visible(424.0, 100.0), 1..2);
        assert_eq!(layout.keep(424.0, 100.0), 0..3);
        assert_eq!(layout.visible(0.0, 0.0), 0..0);
        assert_eq!(layout.keep(0.0, 0.0), 0..0);
        assert_eq!(Layout::default().visible(0.0, 100.0), 0..0);
    }

    #[test]
    fn a_long_document_keeps_only_a_few_pages() {
        let layout = Layout::new(&vec![(595.0, 842.0); 500], ACTUAL_SIZE);
        let kept = layout.keep(f64::from(layout.content_height()) / 2.0, 900.0);
        assert!(kept.len() <= 4, "{kept:?}");
    }

    #[test]
    fn page_indicator() {
        let layout = mixed();
        assert_eq!(layout.current_page(0.0, 500.0), 0);
        assert_eq!(layout.current_page(380.0, 200.0), 1);
        assert_eq!(layout.current_page(560.0, 500.0), 2);
        let height = f64::from(layout.content_height());
        assert_eq!(layout.current_page(height - 650.0, 650.0), 2);
        assert_eq!(layout.current_page(0.0, 2000.0), 0);
    }

    #[test]
    fn an_anchor_stays_on_the_same_spot_after_zoom() {
        let sizes = [(100.0, 200.0), (300.0, 100.0)];
        let before = Layout::new(&sizes, 2.0);
        let after = Layout::new(&sizes, 2.5);
        let anchor = before.anchor_at(312.0, 474.0, 624.0).unwrap();
        assert_eq!(anchor.page, 1);
        assert!(close(anchor.fx, 0.5) && close(anchor.fy, 0.25));
        let (x, y) = after.position_of(anchor, 624.0);
        let (left, top, w, h) = after.page_rect(1, 624.0);
        assert!(close(x, left + w * 0.5) && close(y, top + h * 0.25));
        assert_eq!(Layout::default().anchor_at(0.0, 0.0, 1.0), None);
    }

    #[test]
    fn zoom_steps_stay_within_limits() {
        assert!(close(zoom_in(1.0), 1.25));
        assert!(close(zoom_out(1.25), 1.0));
        assert!(close(zoom_in(MAX_ZOOM), MAX_ZOOM));
        assert!(close(zoom_out(MIN_ZOOM), MIN_ZOOM));
        // A fitted scale outside the limits does not jump the wrong way.
        assert!(close(zoom_out(0.1), 0.1));
        assert!(close(zoom_in(9.0), 9.0));
    }

    #[test]
    fn fit_width_uses_the_widest_page() {
        let sizes = [(100.0, 200.0), (300.0, 100.0)];
        assert!(close(fit_scale(&sizes, 624.0), 2.0));
        assert!(close(fit_scale(&[], 624.0), ACTUAL_SIZE));
        assert!(close(fit_scale(&[(10.0, 10.0)], 5000.0), MAX_ZOOM));
        assert!(close(fit_scale(&sizes, 0.0), MIN_FIT));
    }
}
