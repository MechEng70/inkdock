// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Placing signatures and drawing on the pages of one document. Several viewers
//! can show the same document, for example one on each screen.

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use gtk::{cairo, glib, prelude::*};
use ink_core::{
    PenStyle, Point, Rect, Stroke,
    erase::steps,
    placement::{Corner, PT_PER_MM, PageGeometry, Target},
};
use pdf_ink::Mark;

use crate::{
    marks::{Hit, Item, Kind, Marks},
    page_view::PageView,
    palm::PalmGuard,
    pen::{self, PenControllers, PenEvent, Phase},
    signing_box::{Signature, fill},
    viewer::Viewer,
};

/// Line width when writing on the page.
const PAGE_STYLE: PenStyle = PenStyle {
    min_width: 0.3 * PT_PER_MM,
    max_width: 1.2 * PT_PER_MM,
};
const ERASER_RADIUS: f64 = 1.5 * PT_PER_MM;
/// How far from a corner a press still counts, in pixels.
const CORNER_REACH: f64 = 24.0;
const HANDLE_RADIUS: f64 = 7.0;
/// Smaller movements in pixels are a shaky click, not a move.
const MIN_MOVE: f64 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Select, move and resize signatures.
    #[default]
    Select,
    /// The next click or drag says where a signature goes.
    Place,
    /// The signing box is open.
    Sign,
    Draw,
    Erase,
}

#[derive(Clone, Copy)]
struct Page {
    geometry: PageGeometry,
    /// Our points per point of the viewer, which ignores `UserUnit`.
    ratio: f64,
}

#[derive(Clone, Copy)]
struct Drag {
    hit: Hit,
    start: Rect,
    from: Point,
    moved: bool,
}

type Callback = Box<dyn Fn()>;

#[derive(Default)]
struct Inner {
    marks: RefCell<Marks>,
    mode: Cell<Mode>,
    pages: RefCell<Vec<Option<Page>>>,
    views: RefCell<Vec<View>>,
    guard: Rc<PalmGuard>,
    preview: Cell<Option<(usize, Rect)>>,
    drag: Cell<Option<Drag>>,
    live: RefCell<Option<(usize, Stroke)>>,
    erased: Cell<bool>,
    eraser_at: Cell<Option<Point>>,
    target: Cell<Option<(usize, Target)>>,
    changed: RefCell<Option<Callback>>,
    placed: RefCell<Option<Callback>>,
}

struct View {
    viewer: Viewer,
    pens: Vec<PenControllers>,
    drags: Vec<gtk::GestureDrag>,
}

#[derive(Clone, Default)]
pub struct Editor(Rc<Inner>);

impl Editor {
    /// Called after every change of mode, selection or content.
    pub fn connect_changed(&self, run: impl Fn() + 'static) {
        self.0.changed.replace(Some(Box::new(run)));
    }

    /// Called when the user picked a spot for a signature.
    pub fn connect_placed(&self, run: impl Fn() + 'static) {
        self.0.placed.replace(Some(Box::new(run)));
    }

    /// Sets the page layout read from the file. `shown` holds the page sizes the
    /// viewer uses. A page where the two disagree cannot be signed.
    pub fn set_pages(&self, geometry: &[Option<PageGeometry>], shown: &[(f64, f64)]) {
        let pages = geometry
            .iter()
            .zip(shown)
            .map(|(g, s)| page_for((*g)?, *s))
            .collect();
        self.0.pages.replace(pages);
    }

    pub fn attach(&self, viewer: &Viewer) {
        let mut view = View {
            viewer: viewer.clone(),
            pens: Vec::new(),
            drags: Vec::new(),
        };
        for page in viewer.pages() {
            let weak = Rc::downgrade(&self.0);
            let index = page.page_index();
            page.set_overlay(Box::new({
                let weak = weak.clone();
                move |cr, scale| {
                    if let Some(inner) = weak.upgrade() {
                        // A failed drawing only leaves the overlay incomplete.
                        let _ = inner.paint(cr, index, scale);
                    }
                }
            }));
            view.pens.push(pen::attach(&page, &self.0.guard, {
                let (weak, page) = (weak.clone(), page.downgrade());
                move |event| {
                    if let (Some(inner), Some(page)) = (weak.upgrade(), page.upgrade()) {
                        inner.pen(&page, &event);
                    }
                }
            }));
            view.drags.push(add_drag(&page, &weak));
        }
        block_palm_scrolling(viewer, &self.0);
        self.0.views.borrow_mut().push(view);
        self.0.apply_mode();
    }

    pub fn detach(&self, viewer: &Viewer) {
        self.0
            .views
            .borrow_mut()
            .retain(|v| v.viewer.widget() != viewer.widget());
    }

    pub fn mode(&self) -> Mode {
        self.0.mode.get()
    }

    pub fn set_mode(&self, mode: Mode) {
        self.0.mode.set(mode);
        self.0.preview.set(None);
        self.0.drag.set(None);
        self.0.live.replace(None);
        if mode != Mode::Select {
            self.0.marks.borrow_mut().select(None);
        }
        if mode != Mode::Sign {
            self.0.target.set(None);
        }
        self.0.apply_mode();
        self.0.notify();
    }

    /// Picks the spot for a signature, as a click or drag on the page does.
    pub fn choose(&self, page: usize, target: Target) {
        self.0.choose(page, target);
    }

    /// Puts a signature on the chosen spot. False if there is no such spot.
    pub fn finish_signature(&self, signature: Signature) -> bool {
        let chosen = self.0.target.take();
        let done = chosen.is_some_and(|(index, target)| {
            self.0.page(index).is_some_and(|page| {
                self.0.marks.borrow_mut().add_signature(
                    index,
                    signature.shapes,
                    signature.bounds,
                    target,
                    &page.geometry,
                )
            })
        });
        self.0.mode.set(Mode::Select);
        self.0.apply_mode();
        self.0.notify();
        done
    }

    pub fn undo(&self) {
        self.0.drag.set(None);
        self.0.marks.borrow_mut().undo();
        self.0.notify();
    }

    pub fn delete_selected(&self) {
        self.0.drag.set(None);
        self.0.marks.borrow_mut().delete_selected();
        self.0.notify();
    }

    pub fn can_undo(&self) -> bool {
        self.0.marks.borrow().can_undo()
    }

    pub fn has_selection(&self) -> bool {
        self.0.marks.borrow().selected().is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.0.marks.borrow().is_empty()
    }

    pub fn unsaved(&self) -> bool {
        self.0.marks.borrow().unsaved()
    }

    pub fn mark_saved(&self) {
        self.0.marks.borrow_mut().mark_saved();
        self.0.notify();
    }

    pub fn items(&self) -> Vec<Item> {
        self.0.marks.borrow().items().to_vec()
    }

    pub fn to_save(&self) -> Vec<Mark> {
        let pages: Vec<_> = self
            .0
            .pages
            .borrow()
            .iter()
            .map(|p| p.map(|p| p.geometry))
            .collect();
        self.0.marks.borrow().to_save(&pages)
    }
}

fn page_for(geometry: PageGeometry, shown: (f64, f64)) -> Option<Page> {
    let (w, h) = geometry.view_size();
    let (rx, ry) = (w / shown.0, h / shown.1);
    let same_shape = rx.is_finite() && rx > 0.0 && (rx / ry - 1.0).abs() < 0.01;
    same_shape.then_some(Page {
        geometry,
        ratio: rx,
    })
}

fn add_drag(page: &PageView, inner: &Weak<Inner>) -> gtk::GestureDrag {
    let gesture = gtk::GestureDrag::new();
    let with = |run: fn(&Inner, &PageView, &gtk::GestureDrag, f64, f64)| {
        let (inner, page) = (inner.clone(), page.downgrade());
        move |g: &gtk::GestureDrag, x: f64, y: f64| {
            if let (Some(inner), Some(page)) = (inner.upgrade(), page.upgrade()) {
                run(&inner, &page, g, x, y);
            }
        }
    };
    gesture.connect_drag_begin(with(Inner::drag_begin));
    gesture.connect_drag_update(with(Inner::drag_update));
    gesture.connect_drag_end(with(Inner::drag_end));
    page.add_controller(gesture.clone());
    gesture
}

/// While the pen is in use, a palm must not scroll the page away.
fn block_palm_scrolling(viewer: &Viewer, inner: &Rc<Inner>) {
    let touch = gtk::GestureDrag::new();
    touch.set_touch_only(true);
    touch.set_propagation_phase(gtk::PropagationPhase::Capture);
    let weak = Rc::downgrade(inner);
    touch.connect_drag_begin(move |g, _, _| {
        let palm = weak.upgrade().is_some_and(|i| {
            matches!(i.mode.get(), Mode::Draw | Mode::Erase)
                && i.guard.pen_active(glib::monotonic_time())
        });
        g.set_state(if palm {
            gtk::EventSequenceState::Claimed
        } else {
            gtk::EventSequenceState::Denied
        });
    });
    viewer.widget().add_controller(touch);
}

impl Inner {
    fn page(&self, index: usize) -> Option<Page> {
        self.pages.borrow().get(index).copied().flatten()
    }

    fn notify(&self) {
        for view in self.views.borrow().iter() {
            view.viewer.pages().iter().for_each(PageView::queue_draw);
        }
        if let Some(run) = self.changed.borrow().as_ref() {
            run();
        }
    }

    fn redraw(&self, index: usize) {
        for view in self.views.borrow().iter() {
            if let Some(page) = view.viewer.pages().get(index) {
                page.queue_draw();
            }
        }
    }

    fn apply_mode(&self) {
        let mode = self.mode.get();
        let drawing = matches!(mode, Mode::Draw | Mode::Erase);
        for view in self.views.borrow().iter() {
            view.pens.iter().for_each(|p| p.set_enabled(drawing));
            for drag in &view.drags {
                drag.set_propagation_phase(if matches!(mode, Mode::Select | Mode::Place) {
                    gtk::PropagationPhase::Bubble
                } else {
                    gtk::PropagationPhase::None
                });
            }
            let cursor = (mode != Mode::Select).then_some("crosshair");
            for page in view.viewer.pages() {
                page.set_cursor_from_name(cursor);
            }
        }
    }

    fn choose(&self, index: usize, target: Target) {
        if self.mode.get() != Mode::Place || self.page(index).is_none() {
            return;
        }
        self.preview.set(None);
        self.target.set(Some((index, target)));
        self.mode.set(Mode::Sign);
        self.apply_mode();
        self.notify();
        if let Some(run) = self.placed.borrow().as_ref() {
            run();
        }
    }

    fn drag_begin(&self, view: &PageView, g: &gtk::GestureDrag, x: f64, y: f64) {
        let index = view.page_index();
        let Some(page) = self.page(index) else {
            g.set_state(gtk::EventSequenceState::Denied);
            return;
        };
        if self.mode.get() == Mode::Place {
            g.set_state(gtk::EventSequenceState::Claimed);
            return;
        }
        let per_pixel = page.ratio / view.view_scale();
        let at = Point::new(x * per_pixel, y * per_pixel);
        let hit = self.marks.borrow().hit(index, at, CORNER_REACH * per_pixel);
        let Some(hit) = hit else {
            // Leaves the press to the scrolling behind the page.
            g.set_state(gtk::EventSequenceState::Denied);
            self.marks.borrow_mut().select(None);
            self.notify();
            return;
        };
        g.set_state(gtk::EventSequenceState::Claimed);
        let start = self.marks.borrow().items()[hit.index()].rect;
        self.marks.borrow_mut().select(Some(hit.index()));
        self.drag.set(Some(Drag {
            hit,
            start,
            from: at,
            moved: false,
        }));
        self.notify();
    }

    fn drag_update(&self, view: &PageView, g: &gtk::GestureDrag, dx: f64, dy: f64) {
        let index = view.page_index();
        let Some(page) = self.page(index) else { return };
        let per_pixel = page.ratio / view.view_scale();
        let Some((x, y)) = g.start_point() else {
            return;
        };
        let from = Point::new(x * per_pixel, y * per_pixel);
        let to = Point::new((x + dx) * per_pixel, (y + dy) * per_pixel);
        if self.mode.get() == Mode::Place {
            let preview = match Target::from_drag(from, to) {
                Target::Drag(r) => Some((index, r)),
                Target::Click(_) => None,
            };
            self.preview.set(preview);
            self.redraw(index);
        } else if let Some(mut drag) = self.drag.get() {
            // A plain click should not become an undo step.
            if !drag.moved && dx.hypot(dy) > MIN_MOVE {
                self.marks.borrow_mut().begin_change();
                drag.moved = true;
                self.drag.set(Some(drag));
            }
            if drag.moved {
                self.marks
                    .borrow_mut()
                    .drag(drag.hit, drag.start, drag.from, to, &page.geometry);
                self.redraw(index);
            }
        }
    }

    fn drag_end(&self, view: &PageView, g: &gtk::GestureDrag, dx: f64, dy: f64) {
        let index = view.page_index();
        if self.mode.get() == Mode::Place {
            if let (Some(page), Some((x, y))) = (self.page(index), g.start_point()) {
                let per_pixel = page.ratio / view.view_scale();
                let from = Point::new(x * per_pixel, y * per_pixel);
                let to = Point::new((x + dx) * per_pixel, (y + dy) * per_pixel);
                self.choose(index, Target::from_drag(from, to));
            }
        } else if self.drag.take().is_some() {
            self.notify();
        }
    }

    fn pen(&self, view: &PageView, event: &PenEvent<'_>) {
        let index = view.page_index();
        let Some(page) = self.page(index) else { return };
        let per_pixel = page.ratio / view.view_scale();
        if event.eraser || self.mode.get() == Mode::Erase {
            self.erase(index, per_pixel, event);
            return;
        }
        if event.phase == Phase::Down {
            self.live.replace(Some((index, Stroke::new())));
        }
        {
            let mut live = self.live.borrow_mut();
            let Some((_, stroke)) = live.as_mut().filter(|(i, _)| *i == index) else {
                return;
            };
            for s in event.samples {
                let mut s = *s;
                s.x *= per_pixel;
                s.y *= per_pixel;
                stroke.push(s);
            }
        }
        if matches!(event.phase, Phase::Up | Phase::Cancel) {
            if let Some((_, stroke)) = self.live.take() {
                self.marks
                    .borrow_mut()
                    .add_stroke(index, stroke, &PAGE_STYLE);
            }
            self.notify();
        } else {
            self.redraw(index);
        }
    }

    fn erase(&self, index: usize, per_pixel: f64, event: &PenEvent<'_>) {
        if event.phase == Phase::Down {
            self.erased.set(false);
            self.eraser_at.set(None);
        }
        let mut marks = self.marks.borrow_mut();
        for s in event.samples {
            let at = Point::new(s.x * per_pixel, s.y * per_pixel);
            let from = self.eraser_at.replace(Some(at)).unwrap_or(at);
            for at in steps(from, at, ERASER_RADIUS) {
                if !marks.would_erase(index, at, ERASER_RADIUS) {
                    continue;
                }
                // One sweep of the eraser is one undo step.
                if !self.erased.replace(true) {
                    marks.begin_change();
                }
                marks.erase(index, at, ERASER_RADIUS);
            }
        }
        drop(marks);
        if event.phase == Phase::Up {
            self.notify();
        } else {
            self.redraw(index);
        }
    }

    fn paint(&self, cr: &cairo::Context, index: usize, scale: f64) -> Result<(), cairo::Error> {
        let Some(page) = self.page(index) else {
            return Ok(());
        };
        cr.scale(1.0 / page.ratio, 1.0 / page.ratio);
        let pixel = page.ratio / scale;
        let marks = self.marks.borrow();
        for (i, item) in marks.items().iter().enumerate() {
            if item.page == index {
                paint_item(cr, item)?;
                if marks.selected() == Some(i) && item.kind == Kind::Signature {
                    paint_frame(cr, &item.rect, pixel)?;
                }
            }
        }
        if let Some((_, stroke)) = self.live.borrow().as_ref().filter(|(i, _)| *i == index) {
            ink_colour(cr);
            fill(cr, &stroke.outline(&PAGE_STYLE))?;
        }
        if let Some((_, r)) = self.preview.get().filter(|(i, _)| *i == index) {
            accent(cr);
            cr.set_line_width(2.0 * pixel);
            cr.set_dash(&[6.0 * pixel, 4.0 * pixel], 0.0);
            cr.rectangle(r.x0, r.y0, r.width(), r.height());
            cr.stroke()?;
        }
        Ok(())
    }
}

fn ink_colour(cr: &cairo::Context) {
    cr.set_source_rgb(0.04, 0.04, 0.16);
}

fn accent(cr: &cairo::Context) {
    cr.set_source_rgb(0.11, 0.44, 0.85);
}

fn paint_item(cr: &cairo::Context, item: &Item) -> Result<(), cairo::Error> {
    cr.save()?;
    cr.translate(item.rect.x0, item.rect.y0);
    cr.scale(
        item.rect.width() / item.bounds.width(),
        item.rect.height() / item.bounds.height(),
    );
    cr.translate(-item.bounds.x0, -item.bounds.y0);
    ink_colour(cr);
    fill(cr, &item.shapes)?;
    cr.restore()
}

fn paint_frame(cr: &cairo::Context, r: &Rect, pixel: f64) -> Result<(), cairo::Error> {
    accent(cr);
    cr.set_line_width(1.5 * pixel);
    cr.rectangle(r.x0, r.y0, r.width(), r.height());
    cr.stroke()?;
    for corner in Corner::ALL {
        let p = corner.of(r);
        cr.arc(p.x, p.y, HANDLE_RADIUS * pixel, 0.0, std::f64::consts::TAU);
        cr.fill()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry(unit: f64) -> PageGeometry {
        let media = Rect {
            x0: 0.0,
            y0: 0.0,
            x1: 200.0,
            y1: 300.0,
        };
        PageGeometry::new(media, None, 0, unit).unwrap()
    }

    #[test]
    fn user_unit_becomes_a_ratio() {
        assert_eq!(page_for(geometry(2.0), (200.0, 300.0)).unwrap().ratio, 2.0);
    }

    #[test]
    fn a_page_shown_in_another_shape_cannot_be_signed() {
        assert!(page_for(geometry(1.0), (300.0, 200.0)).is_none());
        assert!(page_for(geometry(1.0), (0.0, 0.0)).is_none());
    }
}
