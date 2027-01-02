// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! A drawing in several colors that can be erased, undone and redone. Lives in
//! memory only.

use std::{fmt, rc::Rc};

use crate::{PenStyle, Point, Rect, Sample, Stroke, erase};

/// Undo steps kept.
const MAX_HISTORY: usize = 200;

/// Red, green and blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8);

/// What the pen draws with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pen {
    pub color: Color,
    pub style: PenStyle,
}

/// One finished line.
#[derive(Clone, PartialEq)]
pub struct Line {
    pub color: Color,
    /// Filled shapes, see [`Stroke::outline`].
    pub shapes: Vec<Vec<Point>>,
    /// Along its middle. Shows a line that is too thin for a small picture.
    pub path: Vec<Point>,
    /// Width at the lightest pressure.
    pub least_width: f64,
    pub bounds: Rect,
}

impl Line {
    fn new(stroke: &Stroke, pen: &Pen) -> Option<Self> {
        Some(Self {
            color: pen.color,
            shapes: stroke.outline(&pen.style),
            path: stroke.path(&pen.style),
            least_width: pen.style.min_width,
            bounds: stroke.bounds(&pen.style)?,
        })
    }
}

impl Drop for Line {
    /// Overwrites the drawing with zeros. Best effort only.
    fn drop(&mut self) {
        for shape in &mut self.shapes {
            shape.fill(Point::default());
        }
        self.path.fill(Point::default());
        std::hint::black_box((&mut self.shapes, &mut self.path));
    }
}

// Sketches are private: print counts, never coordinates.
impl fmt::Debug for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Line")
            .field("shapes", &self.shapes.len())
            .finish()
    }
}

/// All lines at one moment. The number tells moments apart.
#[derive(Clone, Default)]
struct Moment {
    number: u64,
    lines: Vec<Rc<Line>>,
}

#[derive(Default)]
pub struct Sketch {
    now: Moment,
    past: Vec<Moment>,
    future: Vec<Moment>,
    newest: u64,
    /// The moment that was copied or saved last.
    kept: Option<u64>,
    /// The line being drawn.
    live: Option<(Stroke, Pen)>,
    /// Where the eraser was, and whether this sweep has removed something.
    sweep: Option<(Point, bool)>,
}

impl Sketch {
    /// The finished lines, oldest first.
    #[must_use]
    pub fn lines(&self) -> &[Rc<Line>] {
        &self.now.lines
    }

    /// The line being drawn.
    #[must_use]
    pub fn live_line(&self) -> Option<Line> {
        let (stroke, pen) = self.live.as_ref()?;
        Line::new(stroke, pen)
    }

    /// Changes whenever the finished lines do.
    #[must_use]
    pub fn moment(&self) -> u64 {
        self.now.number
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.now.lines.is_empty() && self.live.is_none()
    }

    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// The box around all ink, also of the line being drawn.
    #[must_use]
    pub fn bounds(&self) -> Option<Rect> {
        let live = self.live_line().map(|l| l.bounds);
        self.now
            .lines
            .iter()
            .map(|l| l.bounds)
            .chain(live)
            .reduce(|a, b| a.union(&b))
    }

    /// True if there is ink that was not copied or saved as it is now.
    #[must_use]
    pub fn is_unkept(&self) -> bool {
        !self.is_empty() && self.kept != Some(self.now.number)
    }

    /// The moment `number` was copied or saved.
    pub fn mark_kept(&mut self, number: u64) {
        self.kept = Some(number);
    }

    pub fn start_line(&mut self, pen: Pen) {
        self.end_line();
        self.live = Some((Stroke::new(), pen));
    }

    pub fn add(&mut self, sample: Sample) {
        if let Some((stroke, _)) = &mut self.live {
            stroke.push(sample);
        }
    }

    pub fn end_line(&mut self) {
        if let Some(line) = self.live_line() {
            self.begin_change();
            self.now.lines.push(Rc::new(line));
        }
        if let Some((mut stroke, _)) = self.live.take() {
            stroke.wipe();
        }
    }

    /// Moves the eraser. One sweep is one undo step. Whole lines go.
    pub fn erase(&mut self, at: Point, radius: f64) {
        let (from, mut has_changed) = self.sweep.unwrap_or((at, false));
        for at in erase::steps(from, at, radius) {
            let is_hit = |l: &Rc<Line>| erase::touches(&l.shapes, &l.bounds, at, radius);
            if !self.now.lines.iter().any(is_hit) {
                continue;
            }
            if !has_changed {
                self.begin_change();
                has_changed = true;
            }
            self.now.lines.retain(|l| !is_hit(l));
            self.now.number = self.next_number();
        }
        self.sweep = Some((at, has_changed));
    }

    pub fn end_sweep(&mut self) {
        self.sweep = None;
    }

    pub fn clear(&mut self) {
        self.end_line();
        if !self.now.lines.is_empty() {
            self.begin_change();
            self.now.lines.clear();
        }
    }

    pub fn undo(&mut self) {
        self.end_line();
        self.end_sweep();
        if let Some(before) = self.past.pop() {
            self.future.push(std::mem::replace(&mut self.now, before));
        }
    }

    pub fn redo(&mut self) {
        self.end_line();
        self.end_sweep();
        if let Some(next) = self.future.pop() {
            self.past.push(std::mem::replace(&mut self.now, next));
        }
    }

    fn begin_change(&mut self) {
        if self.past.len() == MAX_HISTORY {
            self.past.remove(0);
        }
        self.past.push(self.now.clone());
        self.future.clear();
        self.now.number = self.next_number();
    }

    fn next_number(&mut self) -> u64 {
        self.newest += 1;
        self.newest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = Color(200, 0, 0);
    const THIN: Pen = Pen {
        color: Color(0, 0, 0),
        style: PenStyle {
            min_width: 1.0,
            max_width: 2.0,
        },
    };
    const THICK: Pen = Pen {
        color: RED,
        style: PenStyle {
            min_width: 6.0,
            max_width: 20.0,
        },
    };

    fn line(s: &mut Sketch, pen: Pen, y: f64) {
        s.start_line(pen);
        for x in [0.0, 50.0, 100.0] {
            s.add(Sample {
                x,
                y,
                pressure: 1.0,
            });
        }
        s.end_line();
    }

    #[test]
    fn each_line_keeps_its_color_and_width() {
        let mut s = Sketch::default();
        line(&mut s, THIN, 0.0);
        line(&mut s, THICK, 100.0);
        assert_eq!(s.lines()[1].color, RED);
        assert!((s.lines()[0].bounds.height() - 2.0).abs() < 0.1);
        assert!((s.lines()[1].bounds.height() - 20.0).abs() < 0.5);
        let all = s.bounds().unwrap();
        assert!((all.y0 + 1.0).abs() < 0.1 && (all.y1 - 110.0).abs() < 0.5);
    }

    #[test]
    fn the_line_being_drawn_counts_as_ink() {
        let mut s = Sketch::default();
        s.start_line(THIN);
        s.add(Sample {
            x: 5.0,
            y: 5.0,
            pressure: 0.5,
        });
        assert!(!s.is_empty() && s.is_unkept() && s.bounds().is_some());
        assert!(s.lines().is_empty());
        s.end_line();
        assert_eq!(s.lines().len(), 1);
    }

    #[test]
    fn a_line_without_readings_is_nothing() {
        let mut s = Sketch::default();
        s.start_line(THIN);
        s.end_line();
        assert!(s.is_empty() && !s.can_undo() && s.bounds().is_none());
    }

    #[test]
    fn undo_and_redo_walk_through_everything() {
        let mut s = Sketch::default();
        line(&mut s, THIN, 0.0);
        line(&mut s, THIN, 50.0);
        s.clear();
        assert!(s.is_empty());
        s.undo();
        assert_eq!(s.lines().len(), 2);
        s.undo();
        s.undo();
        assert!(s.is_empty() && !s.can_undo());
        s.undo();
        for wanted in [1, 2, 0] {
            s.redo();
            assert_eq!(s.lines().len(), wanted);
        }
        assert!(!s.can_redo());
        s.undo();
        line(&mut s, THIN, 90.0);
        assert!(!s.can_redo(), "a new line ends redo");
    }

    #[test]
    fn one_sweep_removes_whole_lines_as_one_step() {
        let mut s = Sketch::default();
        for y in [0.0, 50.0, 100.0] {
            line(&mut s, THIN, y);
        }
        // Fast: only two readings, far apart. Misses the third line.
        s.erase(Point::new(20.0, -30.0), 3.0);
        s.erase(Point::new(20.0, 70.0), 3.0);
        s.end_sweep();
        assert_eq!(s.lines().len(), 1);
        assert_eq!(s.lines()[0].bounds.center().y.round(), 100.0);
        s.undo();
        assert_eq!(s.lines().len(), 3);
        // A sweep over nothing is not a step.
        s.redo();
        s.erase(Point::new(20.0, 0.0), 3.0);
        s.end_sweep();
        s.undo();
        assert_eq!(s.lines().len(), 3);
        // The next sweep does not start where the last one ended.
        s.erase(Point::new(300.0, 300.0), 3.0);
        assert_eq!(s.lines().len(), 3);
    }

    #[test]
    fn knows_what_was_kept() {
        let mut s = Sketch::default();
        assert!(!s.is_unkept());
        line(&mut s, THIN, 0.0);
        assert!(s.is_unkept());
        s.mark_kept(s.moment());
        assert!(!s.is_unkept());
        line(&mut s, THIN, 50.0);
        assert!(s.is_unkept());
        s.undo();
        assert!(!s.is_unkept(), "as it was copied");
        s.redo();
        assert!(s.is_unkept());
        s.erase(Point::new(20.0, 0.0), 3.0);
        assert!(s.is_unkept());
        s.clear();
        assert!(!s.is_unkept(), "nothing to lose");
    }

    #[test]
    fn history_has_a_limit() {
        let mut s = Sketch::default();
        for _ in 0..MAX_HISTORY + 20 {
            line(&mut s, THIN, 0.0);
        }
        for _ in 0..MAX_HISTORY + 20 {
            s.undo();
        }
        assert_eq!(s.lines().len(), 20);
    }

    #[test]
    fn printing_a_line_tells_nothing_about_it() {
        let mut s = Sketch::default();
        line(&mut s, THIN, 1234.0);
        let text = format!("{:?}", s.lines());
        assert!(text.contains("shapes") && !text.contains("12"), "{text}");
    }
}
