// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Everything the user added to the document and has not saved into it yet.
//! Lives in memory only.

use std::rc::Rc;

use ink_core::{
    Point, Rect, Stroke, erase,
    placement::{Corner, Matrix, PageGeometry, Target, ink_to_page, moved, place, resized},
    sketch::{Color, Pen},
};
use pdf_ink::{Line, LineId, Mark, StoredLine};

/// Undo steps kept.
const MAX_HISTORY: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Can be moved and resized.
    Signature,
    /// One line of the pen or the highlighter, with its own color.
    Redline,
}

/// What a redline has besides its shapes. In page-as-shown points.
pub struct Redline {
    pub color: Color,
    pub width: f64,
    /// Along the middle of the line.
    pub path: Vec<Point>,
    /// True for the highlighter. It lies below everything else.
    pub darkens: bool,
    /// Set for a line that is in the opened file.
    pub stored: Option<LineId>,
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
    /// Only for [`Kind::Redline`].
    pub redline: Option<Rc<Redline>>,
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

/// Everything at one moment. The number tells moments apart.
#[derive(Clone, Default)]
struct Moment {
    number: u64,
    items: Vec<Item>,
}

#[derive(Default)]
pub struct Marks {
    now: Moment,
    past: Vec<Moment>,
    future: Vec<Moment>,
    newest: u64,
    /// The moment that was saved last. The first one has nothing to save.
    saved: u64,
    selected: Option<usize>,
    /// The redlines in the opened file, also those erased since.
    stored: Vec<LineId>,
}

impl Marks {
    pub fn items(&self) -> &[Item] {
        &self.now.items
    }

    pub fn is_empty(&self) -> bool {
        self.now.items.is_empty()
    }

    /// True when there is something a save would keep. Taking a redline out of
    /// the file is such a change too, also the last one.
    pub fn unsaved(&self) -> bool {
        let is_new = |i: &Item| i.redline.as_ref().is_none_or(|r| r.stored.is_none());
        self.now.number != self.saved
            && (self.now.items.iter().any(is_new) || self.erased().next().is_some())
    }

    /// The redlines of the opened file that are not here any more.
    fn erased(&self) -> impl Iterator<Item = &LineId> {
        let has = |id: &LineId| {
            self.now.items.iter().any(|i| {
                i.redline
                    .as_ref()
                    .is_some_and(|r| r.stored.as_ref() == Some(id))
            })
        };
        self.stored.iter().filter(move |id| !has(id))
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.now.number;
    }

    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    pub fn select(&mut self, index: Option<usize>) {
        self.selected = index.filter(|&i| {
            self.now
                .items
                .get(i)
                .is_some_and(|item| item.kind == Kind::Signature)
        });
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Remembers the current state as one undo step. Call before a change.
    pub fn begin_change(&mut self) {
        if self.past.len() == MAX_HISTORY {
            self.past.remove(0);
        }
        self.past.push(self.now.clone());
        self.future.clear();
        self.newest += 1;
        self.now.number = self.newest;
    }

    pub fn undo(&mut self) {
        if let Some(before) = self.past.pop() {
            self.future.push(std::mem::replace(&mut self.now, before));
            self.selected = None;
        }
    }

    pub fn redo(&mut self) {
        if let Some(after) = self.future.pop() {
            self.past.push(std::mem::replace(&mut self.now, after));
            self.selected = None;
        }
    }

    /// True if something was added to this page.
    pub fn has_page(&self, page: usize) -> bool {
        self.now.items.iter().any(|i| i.page == page)
    }

    /// Takes away everything that was added to a page, as one undo step.
    pub fn clear_page(&mut self, page: usize) {
        if self.has_page(page) {
            self.begin_change();
            self.now.items.retain(|i| i.page != page);
            self.selected = None;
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
        self.now.items.push(Item {
            page,
            kind: Kind::Signature,
            shapes: Rc::new(shapes),
            bounds,
            rect,
            redline: None,
        });
        self.selected = Some(self.now.items.len() - 1);
        true
    }

    /// Adds a line of the pen, or of the highlighter if it `darkens`, in
    /// page-as-shown points.
    pub fn add_line(&mut self, page: usize, stroke: &Stroke, pen: &Pen, darkens: bool) -> bool {
        let Some(bounds) = stroke.bounds(&pen.style) else {
            return false;
        };
        self.begin_change();
        self.now.items.push(Item {
            page,
            kind: Kind::Redline,
            shapes: Rc::new(stroke.outline(&pen.style)),
            bounds,
            rect: bounds,
            redline: Some(Rc::new(Redline {
                color: pen.color,
                width: pen.style.max_width.max(pen.style.min_width),
                path: stroke.path(&pen.style),
                darkens,
                stored: None,
            })),
        });
        true
    }

    /// Takes over the redlines of a file that was just opened. They can be
    /// erased like new ones. Forgets everything that was here before.
    pub fn open(&mut self, lines: &[StoredLine], pages: &[Option<PageGeometry>]) {
        *self = Self::default();
        for StoredLine { id, line } in lines {
            let Some(Some(geometry)) = pages.get(line.page) else {
                continue;
            };
            let to_view = line.to_page.then(&geometry.page_to_view());
            let shown = |points: &Vec<Point>| points.iter().map(|p| to_view.apply(*p)).collect();
            let shapes: Vec<Vec<Point>> = line.shapes.iter().map(shown).collect();
            let bounds = shapes
                .iter()
                .flatten()
                .map(|p| Rect::from_corners(*p, *p))
                .reduce(|a, b| a.union(&b));
            let Some(bounds) = bounds else { continue };
            self.stored.push(id.clone());
            self.now.items.push(Item {
                page: line.page,
                kind: Kind::Redline,
                shapes: Rc::new(shapes),
                bounds,
                rect: bounds,
                redline: Some(Rc::new(Redline {
                    color: line.color,
                    width: line.width * to_view.scale(),
                    path: shown(&line.path),
                    darkens: false,
                    stored: Some(id.clone()),
                })),
            });
        }
    }

    /// True if [`Marks::erase`] would remove something.
    pub fn would_erase(&self, page: usize, at: Point, radius: f64) -> bool {
        self.now.items.iter().any(|i| touches(i, page, at, radius))
    }

    /// Removes lines near a point, and signatures whose ink is there.
    pub fn erase(&mut self, page: usize, at: Point, radius: f64) {
        self.now.items.retain(|i| !touches(i, page, at, radius));
        self.selected = None;
    }

    pub fn delete_selected(&mut self) {
        if let Some(i) = self.selected.filter(|&i| i < self.now.items.len()) {
            self.begin_change();
            self.now.items.remove(i);
        }
        self.selected = None;
    }

    /// What is under a point. Corners count only for the selected signature,
    /// and reach `reach` points out so a finger can hit them.
    pub fn hit(&self, page: usize, at: Point, reach: f64) -> Option<Hit> {
        if let Some(i) = self.selected
            && let Some(item) = self.now.items.get(i).filter(|item| item.page == page)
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
        self.now
            .items
            .iter()
            .rposition(|item| {
                item.page == page && item.kind == Kind::Signature && item.rect.contains(at)
            })
            .map(Hit::Body)
    }

    /// Moves or resizes from `start`, the box at the beginning of the drag.
    pub fn drag(&mut self, hit: Hit, start: Rect, from: Point, to: Point, geometry: &PageGeometry) {
        if let Some(item) = self.now.items.get_mut(hit.index()) {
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

    /// What a redline changes in the opened file: the lines to take out, and the
    /// new ones. Lines that stay are not touched.
    pub fn redlines(&self, pages: &[Option<PageGeometry>]) -> (Vec<LineId>, Vec<Line>) {
        let new = self.now.items.iter().filter_map(|item| {
            // Lines of the highlighter can't be stored yet.
            let r = item.redline.as_ref()?;
            if r.stored.is_some() || r.darkens {
                return None;
            }
            // Without a place, saving says that the page can't be used.
            let geometry = pages.get(item.page).copied().flatten();
            Some(Line {
                page: item.page,
                color: r.color,
                width: r.width,
                path: r.path.clone(),
                shapes: item.shapes.to_vec(),
                to_page: geometry.map_or(Matrix::SAME, |g| g.view_to_page()),
            })
        });
        (self.erased().cloned().collect(), new.collect())
    }

    /// What is on a page, as it is painted and saved: the highlighter first, one
    /// group for each color, then the pen, then signatures. Lines in one group are
    /// filled together, so that the highlighter gets no darker where they cross.
    pub fn layers(&self, page: usize) -> Layers<'_> {
        let mut layers = Layers::default();
        for item in self.now.items.iter().filter(|i| i.page == page) {
            match &item.redline {
                None => layers.signatures.push(item),
                Some(r) if r.darkens => {
                    let same = layers.highlights.iter_mut().find(|(c, _)| *c == r.color);
                    match same {
                        Some((_, items)) => items.push(item),
                        None => layers.highlights.push((r.color, vec![item])),
                    }
                }
                // A line stays above older ones of another color.
                Some(r) => match layers.pen.last_mut() {
                    Some((c, items)) if *c == r.color => items.push(item),
                    _ => layers.pen.push((r.color, vec![item])),
                },
            }
        }
        layers
    }

    /// The marks to write into the PDF.
    pub fn to_save(&self, pages: &[Option<PageGeometry>]) -> Vec<Mark> {
        let mut out: Vec<Mark> = Vec::new();
        for (page, geometry) in pages.iter().enumerate() {
            let Some(geometry) = geometry else { continue };
            let layers = self.layers(page);
            for (groups, darkens) in [(&layers.highlights, true), (&layers.pen, false)] {
                out.extend(groups.iter().map(|(color, items)| Mark {
                    page,
                    shapes: items.iter().flat_map(|i| i.shapes.to_vec()).collect(),
                    to_page: geometry.view_to_page(),
                    color: *color,
                    darkens,
                }));
            }
            out.extend(layers.signatures.iter().map(|i| Mark {
                page,
                shapes: i.shapes.to_vec(),
                to_page: ink_to_page(i.bounds, i.rect, geometry),
                color: pdf_ink::INK,
                darkens: false,
            }));
        }
        out
    }

    pub fn has_signature(&self) -> bool {
        self.now.items.iter().any(|i| i.kind == Kind::Signature)
    }
}

/// See [`Marks::layers`].
#[derive(Default)]
pub struct Layers<'a> {
    pub highlights: Vec<(Color, Vec<&'a Item>)>,
    pub pen: Vec<(Color, Vec<&'a Item>)>,
    pub signatures: Vec<&'a Item>,
}

fn touches(item: &Item, page: usize, at: Point, radius: f64) -> bool {
    if item.page != page {
        return false;
    }
    // Its ink keeps its own units when a signature is made larger or smaller.
    let scale = item.rect.width() / item.bounds.width();
    let at = Point::new(
        (at.x - item.rect.x0) / scale + item.bounds.x0,
        (at.y - item.rect.y0) / scale + item.bounds.y0,
    );
    erase::touches(&item.shapes, &item.bounds, at, radius / scale)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ink_core::{PenStyle, Sample};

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
        m.redo();
        m.redo();
        assert!((m.items()[0].rect.x0 - start.x0 - 10.0).abs() < 1e-9);
        m.redo();
        assert!(m.is_empty() && !m.can_redo());
        m.undo();
        m.add_line(0, &line((1.0, 1.0), (5.0, 5.0)), &PEN, false);
        assert!(!m.can_redo(), "a new line ends redo");
    }

    #[test]
    fn the_eraser_takes_one_line_or_one_signature() {
        let mut m = signed();
        m.add_line(0, &line((10.0, 10.0), (400.0, 10.0)), &PEN, false);
        m.add_line(0, &line((10.0, 60.0), (400.0, 60.0)), &PEN, true);
        // The middle of a long line has no corner points nearby.
        let middle = Point::new(200.0, 12.0);
        assert!(m.would_erase(0, middle, 3.0));
        assert!(!m.would_erase(1, middle, 3.0));
        assert!(!m.would_erase(0, Point::new(200.0, 35.0), 3.0));
        m.begin_change();
        m.erase(0, middle, 3.0);
        assert_eq!(m.items().len(), 2);
        // A signature goes as a whole, where its ink is on the page.
        let r = m.items()[0].rect;
        assert!(!m.would_erase(0, Point::new(r.x1 + 4.0, r.center().y), 3.0));
        assert!(m.would_erase(0, Point::new(r.x1 + 2.0, r.center().y), 3.0));
        m.begin_change();
        m.erase(0, r.center(), 3.0);
        assert_eq!(m.items().len(), 1);
        m.undo();
        m.undo();
        assert_eq!(m.items().len(), 3);
    }

    #[test]
    fn clearing_a_page_is_one_step_and_leaves_the_others() {
        let mut m = signed();
        m.add_line(0, &line((10.0, 10.0), (40.0, 10.0)), &PEN, false);
        m.add_line(1, &line((10.0, 10.0), (40.0, 10.0)), &PEN, true);
        m.clear_page(0);
        assert!(!m.has_page(0) && m.has_page(1) && m.unsaved());
        m.undo();
        assert_eq!(m.items().len(), 3);
        // Nothing there, so there is no step either.
        m.clear_page(7);
        assert!(m.can_redo());
    }

    #[test]
    fn saved_in_the_order_in_which_it_is_painted() {
        const YELLOW: Pen = Pen {
            color: Color(255, 230, 0),
            style: STYLE,
        };
        const BLUE: Pen = Pen {
            color: Color(0, 0, 200),
            style: STYLE,
        };
        let mut m = signed();
        let l = line((10.0, 10.0), (40.0, 10.0));
        for (page, pen, darkens) in [
            (0, &PEN, false),
            (0, &PEN, false),
            (0, &YELLOW, true),
            (0, &BLUE, false),
            (0, &PEN, false),
            (0, &YELLOW, true),
            (1, &PEN, false),
        ] {
            m.add_line(page, &l, pen, darkens);
        }
        let marks = m.to_save(&[Some(page()), Some(page())]);
        let look: Vec<_> = marks.iter().map(|m| (m.page, m.color, m.darkens)).collect();
        let want = [
            (0, YELLOW.color, true),
            (0, PEN.color, false),
            (0, BLUE.color, false),
            (0, PEN.color, false),
            (0, pdf_ink::INK, false),
            (1, PEN.color, false),
        ];
        assert_eq!(look, want);
        let one = l.outline(&STYLE).len();
        assert_eq!(
            (marks[0].shapes.len(), marks[1].shapes.len()),
            (2 * one, 2 * one)
        );
    }

    #[test]
    fn a_saved_document_has_no_unsaved_work_until_the_next_change() {
        let mut m = signed();
        m.mark_saved();
        assert!(!m.unsaved());
        m.add_line(0, &line((1.0, 1.0), (5.0, 5.0)), &PEN, false);
        assert!(m.unsaved());
        m.undo();
        assert!(!m.unsaved(), "as it was saved");
        m.redo();
        assert!(m.unsaved());
    }

    const PEN: Pen = Pen {
        color: Color(214, 0, 12),
        style: STYLE,
    };

    /// Two redlines in a file, on a page that is turned, cropped and has a unit.
    fn redlined() -> (Vec<u8>, Marks, Vec<Option<PageGeometry>>) {
        let bytes = test_pdfs::cropped_unit(90, 2.5);
        let pages = pdf_ink::inspect(&bytes, None).unwrap().pages;
        let mut m = Marks::default();
        assert!(m.add_line(0, &line((100.0, 100.0), (400.0, 100.0)), &PEN, false));
        assert!(m.add_line(0, &line((100.0, 300.0), (400.0, 300.0)), &PEN, false));
        let bytes = write(&bytes, &m, &pages);
        (bytes, m, pages)
    }
    fn write(bytes: &[u8], m: &Marks, pages: &[Option<PageGeometry>]) -> Vec<u8> {
        let (erase, add) = m.redlines(pages);
        let change = pdf_ink::Change {
            erase: &erase,
            add: &add,
            author: None,
            when: std::time::SystemTime::now(),
            permanent: false,
        };
        pdf_ink::redline(bytes, None, &change).unwrap().bytes
    }
    fn opened(bytes: &[u8], pages: &[Option<PageGeometry>]) -> Marks {
        let mut m = Marks::default();
        m.open(&pdf_ink::stored_lines(bytes, None).unwrap(), pages);
        m
    }

    #[test]
    fn redlines_come_back_where_they_were_drawn() {
        let (bytes, drawn, pages) = redlined();
        let back = opened(&bytes, &pages);
        assert!(!back.unsaved() && !back.can_undo());
        assert_eq!(back.items().len(), 2);
        for (a, b) in drawn.items().iter().zip(back.items()) {
            assert!(a.kind == Kind::Redline && b.kind == Kind::Redline);
            let (x, y) = (a.redline.as_ref().unwrap(), b.redline.as_ref().unwrap());
            assert_eq!(x.color, y.color);
            assert!((x.width - y.width).abs() < 0.01);
            assert!(x.stored.is_none() && y.stored.is_some());
            let all = |i: &Item, r: &Redline| -> Vec<Point> {
                i.shapes.iter().flatten().chain(&r.path).copied().collect()
            };
            let (old, new) = (all(a, x), all(b, y));
            assert_eq!(old.len(), new.len());
            assert!(old.iter().zip(new).all(|(p, q)| p.distance(q) < 0.01));
        }
        // Nothing changed, so there is nothing to write.
        let (erase, add) = back.redlines(&pages);
        assert!(erase.is_empty() && add.is_empty());
    }

    #[test]
    fn a_stored_redline_can_be_erased_and_brought_back() {
        let (bytes, _, pages) = redlined();
        let mut m = opened(&bytes, &pages);
        // The middle of the line, and beside it.
        let (on, beside) = (Point::new(250.0, 100.5), Point::new(250.0, 110.0));
        assert!(m.would_erase(0, on, 1.0) && !m.would_erase(0, beside, 1.0));
        m.begin_change();
        m.erase(0, on, 1.0);
        assert_eq!((m.items().len(), m.unsaved()), (1, true));
        assert_eq!(m.redlines(&pages).0.len(), 1);
        m.undo();
        assert!(m.redlines(&pages).0.is_empty());
        // As in the file again, so there is nothing to save.
        assert!(!m.unsaved());
        m.add_line(0, &line((100.0, 500.0), (400.0, 500.0)), &PEN, false);
        assert!(m.unsaved());
        m.undo();
        assert!(!m.unsaved());

        // Erased for good, and a new one drawn.
        m.begin_change();
        m.erase(0, on, 1.0);
        m.add_line(0, &line((100.0, 500.0), (400.0, 500.0)), &PEN, false);
        let bytes = write(&bytes, &m, &pages);
        let again = opened(&bytes, &pages);
        let heights: Vec<f64> = again.items().iter().map(|i| i.rect.center().y).collect();
        assert!((heights[0] - 300.0).abs() < 0.01 && (heights[1] - 500.0).abs() < 0.01);
    }

    #[test]
    fn erasing_the_last_redline_is_a_change_to_save() {
        let (bytes, _, pages) = redlined();
        let mut m = opened(&bytes, &pages);
        m.begin_change();
        m.erase(0, Point::new(250.0, 100.0), 1.0);
        m.erase(0, Point::new(250.0, 300.0), 1.0);
        assert!(m.is_empty() && m.unsaved());
        let bytes = write(&bytes, &m, &pages);
        assert!(pdf_ink::stored_lines(&bytes, None).unwrap().is_empty());
        m.mark_saved();
        assert!(!m.unsaved());
    }

    #[test]
    fn a_line_can_not_be_moved_like_a_signature() {
        let mut m = signed();
        m.add_line(0, &line((10.0, 10.0), (40.0, 10.0)), &PEN, false);
        m.add_line(0, &line((10.0, 50.0), (40.0, 50.0)), &PEN, true);
        // For a file with lines that can be erased later, without the highlighter.
        assert_eq!(m.redlines(&[Some(page())]).1.len(), 1);
        assert_eq!(m.hit(0, Point::new(20.0, 10.0), 1.0), None);
        m.select(Some(1));
        assert_eq!(m.selected(), None);
    }

    #[test]
    fn history_is_limited() {
        let mut m = Marks::default();
        for _ in 0..MAX_HISTORY + 50 {
            m.begin_change();
        }
        assert_eq!(m.past.len(), MAX_HISTORY);
    }
}
