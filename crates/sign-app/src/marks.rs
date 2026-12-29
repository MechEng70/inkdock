// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Everything the user added to the document and has not saved into it yet.
//! Lives in memory only.

use std::rc::Rc;

use ink_core::{
    Ink, PenStyle, Point, Rect, Stroke, erase,
    placement::{Corner, PageGeometry, Target, ink_to_page, moved, place, resized},
};
use pdf_ink::Mark;

/// Undo steps kept.
const MAX_HISTORY: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Can be moved and resized.
    Signature,
    /// One stroke drawn on the page. Can be erased.
    Drawing,
}

/// One thing on a page. Boxes are in page-as-shown points.
#[derive(Clone)]
pub struct Item {
    pub page: usize,
    pub kind: Kind,
    /// Filled shapes in their own units.
    pub shapes: Rc<Vec<Vec<Point>>>,
    /// The box around `shapes`.
    pub bounds: Rect,
    /// Where that box goes on the page.
    pub rect: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    Corner(usize, Corner),
    Body(usize),
}

impl Hit {
    pub fn index(self) -> usize {
        match self {
            Self::Corner(i, _) | Self::Body(i) => i,
        }
    }
}

#[derive(Default)]
pub struct Marks {
    items: Vec<Item>,
    selected: Option<usize>,
    history: Vec<Vec<Item>>,
    changed: bool,
}

impl Marks {
    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// True when there is something a save would keep.
    pub fn unsaved(&self) -> bool {
        self.changed && !self.items.is_empty()
    }

    pub fn mark_saved(&mut self) {
        self.changed = false;
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn select(&mut self, index: Option<usize>) {
        self.selected = index.filter(|&i| {
            self.items
                .get(i)
                .is_some_and(|item| item.kind == Kind::Signature)
        });
    }

    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Remembers the current state as one undo step. Call before a change.
    pub fn begin_change(&mut self) {
        if self.history.len() == MAX_HISTORY {
            self.history.remove(0);
        }
        self.history.push(self.items.clone());
        self.changed = true;
    }

    pub fn undo(&mut self) {
        if let Some(items) = self.history.pop() {
            self.items = items;
            self.selected = None;
            self.changed = true;
        }
    }

    /// Places a signature and selects it. False if it cannot be placed.
    pub fn add_signature(
        &mut self,
        page: usize,
        shapes: Vec<Vec<Point>>,
        bounds: Rect,
        target: Target,
        geometry: &PageGeometry,
    ) -> bool {
        let Some(rect) = place(target, (bounds.width(), bounds.height()), geometry) else {
            return false;
        };
        self.begin_change();
        self.items.push(Item {
            page,
            kind: Kind::Signature,
            shapes: Rc::new(shapes),
            bounds,
            rect,
        });
        self.selected = Some(self.items.len() - 1);
        true
    }

    /// Adds a stroke drawn on the page, in page-as-shown points.
    pub fn add_stroke(&mut self, page: usize, stroke: Stroke, style: &PenStyle) -> bool {
        let ink = Ink {
            strokes: vec![stroke],
        };
        let Some(bounds) = ink.bounds(style) else {
            return false;
        };
        self.begin_change();
        self.items.push(Item {
            page,
            kind: Kind::Drawing,
            shapes: Rc::new(ink.outline(style)),
            bounds,
            rect: bounds,
        });
        true
    }

    /// True if [`Marks::erase`] would remove something.
    pub fn would_erase(&self, page: usize, at: Point, radius: f64) -> bool {
        self.items.iter().any(|i| touches(i, page, at, radius))
    }

    /// Removes drawn strokes near a point. Signatures stay.
    pub fn erase(&mut self, page: usize, at: Point, radius: f64) {
        self.items.retain(|i| !touches(i, page, at, radius));
        self.selected = None;
    }

    pub fn delete_selected(&mut self) {
        if let Some(i) = self.selected.filter(|&i| i < self.items.len()) {
            self.begin_change();
            self.items.remove(i);
        }
        self.selected = None;
    }

    /// What is under a point. Corners count only for the selected signature,
    /// and reach `reach` points out so a finger can hit them.
    pub fn hit(&self, page: usize, at: Point, reach: f64) -> Option<Hit> {
        if let Some(i) = self.selected
            && let Some(item) = self.items.get(i).filter(|item| item.page == page)
        {
            // On a small signature the corners must not cover all of it.
            let inside = reach.min(item.rect.width().min(item.rect.height()) / 3.0);
            let corner = Corner::ALL
                .into_iter()
                .map(|c| (c, c.of(&item.rect).distance(at)))
                .filter(|(_, d)| {
                    *d <= if item.rect.contains(at) {
                        inside
                    } else {
                        reach
                    }
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((c, _)) = corner {
                return Some(Hit::Corner(i, c));
            }
        }
        self.items
            .iter()
            .rposition(|item| {
                item.page == page && item.kind == Kind::Signature && item.rect.contains(at)
            })
            .map(Hit::Body)
    }

    /// Moves or resizes from `start`, the box at the beginning of the drag.
    pub fn drag(&mut self, hit: Hit, start: Rect, from: Point, to: Point, geometry: &PageGeometry) {
        if let Some(item) = self.items.get_mut(hit.index()) {
            item.rect = match hit {
                Hit::Body(_) => moved(start, to.x - from.x, to.y - from.y, geometry),
                Hit::Corner(_, c) => {
                    // The corner keeps its distance to the pointer, so it does not jump.
                    let old = c.of(&start);
                    let goal = Point::new(old.x + to.x - from.x, old.y + to.y - from.y);
                    resized(start, c, goal, geometry)
                }
            };
        }
    }

    /// The marks to write into the PDF. All drawing on a page becomes one mark.
    pub fn to_save(&self, pages: &[Option<PageGeometry>]) -> Vec<Mark> {
        let mut out: Vec<Mark> = Vec::new();
        for (page, geometry) in pages.iter().enumerate() {
            let Some(geometry) = geometry else { continue };
            let here = || self.items.iter().filter(move |i| i.page == page);
            let shapes: Vec<_> = here()
                .filter(|i| i.kind == Kind::Drawing)
                .flat_map(|i| i.shapes.iter().cloned())
                .collect();
            if !shapes.is_empty() {
                out.push(Mark {
                    page,
                    shapes,
                    to_page: geometry.view_to_page(),
                });
            }
            out.extend(here().filter(|i| i.kind == Kind::Signature).map(|i| Mark {
                page,
                shapes: i.shapes.to_vec(),
                to_page: ink_to_page(i.bounds, i.rect, geometry),
            }));
        }
        out
    }
}

fn touches(item: &Item, page: usize, at: Point, radius: f64) -> bool {
    item.page == page
        && item.kind == Kind::Drawing
        && erase::touches(&item.shapes, &item.rect, at, radius)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ink_core::Sample;

    const STYLE: PenStyle = PenStyle {
        min_width: 1.0,
        max_width: 3.0,
    };

    fn page() -> PageGeometry {
        let media = Rect {
            x0: 0.0,
            y0: 0.0,
            x1: 612.0,
            y1: 792.0,
        };
        PageGeometry::new(media, None, 0, 1.0).unwrap()
    }
    fn shape() -> (Vec<Vec<Point>>, Rect) {
        let r = Rect {
            x0: 0.0,
            y0: 0.0,
            x1: 300.0,
            y1: 100.0,
        };
        let corners = [(0.0, 0.0), (300.0, 0.0), (300.0, 100.0), (0.0, 100.0)];
        (
            vec![corners.iter().map(|c| Point::new(c.0, c.1)).collect()],
            r,
        )
    }
    fn signed() -> Marks {
        let mut m = Marks::default();
        let (s, b) = shape();
        assert!(m.add_signature(0, s, b, Target::Click(Point::new(300.0, 400.0)), &page()));
        m
    }
    fn line(from: (f64, f64), to: (f64, f64)) -> Stroke {
        let mut s = Stroke::new();
        for (x, y) in [from, to] {
            s.push(Sample {
                x,
                y,
                pressure: 0.5,
            });
        }
        s
    }

    #[test]
    fn a_new_signature_is_selected_where_it_was_clicked() {
        let m = signed();
        assert_eq!(m.selected(), Some(0));
        assert!(
            m.items()[0]
                .rect
                .center()
                .distance(Point::new(300.0, 400.0))
                < 1e-9
        );
        assert!(m.unsaved());
    }

    #[test]
    fn hits_corner_body_and_nothing() {
        let m = signed();
        let r = m.items()[0].rect;
        let corner = Point::new(r.x1 + 5.0, r.y1 + 5.0);
        assert_eq!(
            m.hit(0, corner, 15.0),
            Some(Hit::Corner(0, Corner::BottomRight))
        );
        assert_eq!(m.hit(0, r.center(), 15.0), Some(Hit::Body(0)));
        assert_eq!(m.hit(1, r.center(), 15.0), None);
        assert_eq!(m.hit(0, Point::new(1.0, 1.0), 15.0), None);
    }

    #[test]
    fn a_huge_reach_still_leaves_room_to_move() {
        let m = signed();
        assert_eq!(
            m.hit(0, m.items()[0].rect.center(), 500.0),
            Some(Hit::Body(0))
        );
    }

    #[test]
    fn unselected_signatures_have_no_corners() {
        let mut m = signed();
        m.select(None);
        let r = m.items()[0].rect;
        assert_eq!(m.hit(0, Point::new(r.x1 + 5.0, r.y1 + 5.0), 15.0), None);
    }

    #[test]
    fn grabbing_beside_a_corner_does_not_make_it_jump() {
        let mut m = signed();
        let start = m.items()[0].rect;
        let grab = Point::new(start.x1 + 8.0, start.y1 + 6.0);
        m.drag(
            Hit::Corner(0, Corner::BottomRight),
            start,
            grab,
            grab,
            &page(),
        );
        assert!((m.items()[0].rect.x1 - start.x1).abs() < 1e-9);
    }

    #[test]
    fn move_delete_and_undo() {
        let mut m = signed();
        let start = m.items()[0].rect;
        m.begin_change();
        m.drag(
            Hit::Body(0),
            start,
            Point::new(0.0, 0.0),
            Point::new(10.0, 20.0),
            &page(),
        );
        assert!((m.items()[0].rect.x0 - start.x0 - 10.0).abs() < 1e-9);
        m.delete_selected();
        assert!(m.is_empty() && !m.unsaved());
        m.undo();
        assert_eq!(m.items().len(), 1);
        m.undo();
        assert_eq!(m.items()[0].rect, start);
        m.undo();
        assert!(m.is_empty() && !m.can_undo());
    }

    #[test]
    fn eraser_takes_strokes_but_not_signatures() {
        let mut m = signed();
        m.add_stroke(0, line((10.0, 10.0), (400.0, 10.0)), &STYLE);
        m.add_stroke(0, line((10.0, 60.0), (400.0, 60.0)), &STYLE);
        // The middle of a long line has no corner points nearby.
        let middle = Point::new(200.0, 12.0);
        assert!(m.would_erase(0, middle, 3.0));
        assert!(!m.would_erase(1, middle, 3.0));
        assert!(!m.would_erase(0, Point::new(200.0, 35.0), 3.0));
        assert!(!m.would_erase(0, m.items()[0].rect.center(), 3.0));
        m.erase(0, middle, 3.0);
        assert_eq!(m.items().len(), 2);
    }

    #[test]
    fn drawing_is_saved_as_one_mark_per_page() {
        let mut m = signed();
        for page in [0, 0, 1] {
            m.add_stroke(page, line((10.0, 10.0), (40.0, 10.0)), &STYLE);
        }
        let marks = m.to_save(&[Some(page()), Some(page())]);
        assert_eq!(marks.iter().map(|m| m.page).collect::<Vec<_>>(), [0, 0, 1]);
        assert_eq!(marks[0].shapes.len(), 2);
    }

    #[test]
    fn a_saved_document_has_no_unsaved_work_until_the_next_change() {
        let mut m = signed();
        m.mark_saved();
        assert!(!m.unsaved());
        m.add_stroke(0, line((1.0, 1.0), (5.0, 5.0)), &STYLE);
        assert!(m.unsaved());
    }

    #[test]
    fn history_is_limited() {
        let mut m = Marks::default();
        for _ in 0..MAX_HISTORY + 50 {
            m.begin_change();
        }
        assert_eq!(m.history.len(), MAX_HISTORY);
    }
}
