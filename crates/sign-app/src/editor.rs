// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Placing signatures, and writing on the pages of one document. Several viewers
//! can show the same document, for example one on each screen.

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use gtk::{cairo, glib, prelude::*};
use ink_core::{
    Point, Rect, Stroke,
    erase::steps,
    placement::{Corner, PT_PER_MM, PageGeometry, Target},
    sketch::{Color, Pen},
};
use pdf_ink::{HIGHLIGHTER_STRENGTH, Mark};

use crate::{
    marks::{Hit, Item, Marks},
    page_view::PageView,
    palm::PalmGuard,
    pdf_tools::{Tool, Tools},
    pen::{self, PenControllers, PenEvent, Phase},
    signing_box::{Signature, add_shapes},
    viewer::Viewer,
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
    /// The pen or the highlighter.
    Draw(Tool),
    Erase,
}

impl Mode {
    /// The pen does something on the page.
    const fn is_writing(self) -> bool {
        matches!(self, Self::Draw(_) | Self::Erase)
    }
}

/// A line while it is drawn.
struct Live {
    page: usize,
    stroke: Stroke,
    pen: Pen,
    darkens: bool,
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

struct Inner {
    marks: RefCell<Marks>,
    mode: Cell<Mode>,
    pages: RefCell<Vec<Option<Page>>>,
    views: RefCell<Vec<View>>,
    guard: Rc<PalmGuard>,
    tools: Rc<Tools>,
    preview: Cell<Option<(usize, Rect)>>,
    drag: Cell<Option<Drag>>,
    live: RefCell<Option<Live>>,
    erased: Cell<bool>,
    eraser_at: Cell<Option<Point>>,
    target: Cell<Option<(usize, Target)>>,
    changed: RefCell<Option<Callback>>,
    placed: RefCell<Option<Callback>>,
}

impl Default for Inner {
    fn default() -> Self {
        Self {
            marks: RefCell::default(),
            mode: Cell::default(),
            pages: RefCell::default(),
            views: RefCell::default(),
            guard: Rc::new(PalmGuard::quick()),
            tools: Rc::default(),
            preview: Cell::default(),
            drag: Cell::default(),
            live: RefCell::default(),
            erased: Cell::default(),
            eraser_at: Cell::default(),
            target: Cell::default(),
            changed: RefCell::default(),
            placed: RefCell::default(),
        }
    }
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

    pub fn guard(&self) -> &Rc<PalmGuard> {
        &self.0.guard
    }

    pub fn tools(&self) -> &Rc<Tools> {
        &self.0.tools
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

    fn change(&self, run: impl FnOnce(&mut Marks)) {
        self.0.drag.set(None);
        // The pen can still be down.
        self.0.live.replace(None);
        self.0.erased.set(false);
        run(&mut self.0.marks.borrow_mut());
        self.0.notify();
    }

    pub fn undo(&self) {
        self.change(Marks::undo);
    }

    pub fn redo(&self) {
        self.change(Marks::redo);
    }

    pub fn delete_selected(&self) {
        self.change(Marks::delete_selected);
    }

    pub fn clear_page(&self, page: usize) {
        self.change(|m| m.clear_page(page));
    }

    pub fn has_page(&self, page: usize) -> bool {
        self.0.marks.borrow().has_page(page)
    }

    pub fn can_redo(&self) -> bool {
        self.0.marks.borrow().can_redo()
    }

    pub fn has_signature(&self) -> bool {
        self.0.marks.borrow().has_signature()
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
        // The eraser can still be down. What it takes from now on is not saved.
        self.0.erased.set(false);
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
            i.mode.get().is_writing() && i.guard.pen_active(glib::monotonic_time())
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
        let drawing = mode.is_writing();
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
        if event.phase == Phase::Down
            && let Mode::Draw(tool) = self.mode.get()
        {
            self.live.replace(Some(Live {
                page: index,
                stroke: Stroke::new(),
                pen: self.tools.pen(tool),
                darkens: tool == Tool::Highlighter,
            }));
        }
        {
            let mut live = self.live.borrow_mut();
            let Some(live) = live.as_mut().filter(|l| l.page == index) else {
                return;
            };
            for s in event.samples {
                let mut s = *s;
                s.x *= per_pixel;
                s.y *= per_pixel;
                live.stroke.push(s);
            }
        }
        if matches!(event.phase, Phase::Up | Phase::Cancel) {
            if let Some(l) = self.live.take() {
                self.marks
                    .borrow_mut()
                    .add_line(index, &l.stroke, &l.pen, l.darkens);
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
        if matches!(event.phase, Phase::Up | Phase::Cancel) {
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
        let live = self.live.borrow();
        let live = live.as_ref().filter(|l| l.page == index);
        let layers = marks.layers(index);
        // The same order and the same look as in the saved file. To darken the
        // page instead, these need a layer of their own in page_view.rs.
        let mut new = live.filter(|l| l.darkens);
        for (color, items) in &layers.highlights {
            add_items(cr, items);
            if let Some(l) = new.take_if(|l| l.pen.color == *color) {
                add_shapes(cr, &l.stroke.outline(&l.pen.style));
            }
            fill_in(cr, *color, HIGHLIGHTER_STRENGTH)?;
        }
        if let Some(l) = new {
            add_shapes(cr, &l.stroke.outline(&l.pen.style));
            fill_in(cr, l.pen.color, HIGHLIGHTER_STRENGTH)?;
        }
        for (color, items) in &layers.pen {
            // One by one is faster than all at once, and looks the same.
            for item in items {
                add_shapes(cr, &item.shapes);
                fill_in(cr, *color, 1.0)?;
            }
        }
        if let Some(l) = live.filter(|l| !l.darkens) {
            add_shapes(cr, &l.stroke.outline(&l.pen.style));
            fill_in(cr, l.pen.color, 1.0)?;
        }
        let selected = marks.selected().map(|i| &marks.items()[i]);
        for item in layers.signatures {
            paint_signature(cr, item)?;
            if selected.is_some_and(|s| std::ptr::eq(s, item)) {
                paint_frame(cr, &item.rect, pixel)?;
            }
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

fn add_items(cr: &cairo::Context, items: &[&Item]) {
    items.iter().for_each(|i| add_shapes(cr, &i.shapes));
}

fn fill_in(cr: &cairo::Context, color: Color, strength: f64) -> Result<(), cairo::Error> {
    let Color(r, g, b) = color;
    let part = |v: u8| f64::from(v) / 255.0;
    cr.set_source_rgba(part(r), part(g), part(b), strength);
    cr.fill()
}

fn accent(cr: &cairo::Context) {
    cr.set_source_rgb(0.11, 0.44, 0.85);
}

fn paint_signature(cr: &cairo::Context, item: &Item) -> Result<(), cairo::Error> {
    cr.save()?;
    cr.translate(item.rect.x0, item.rect.y0);
    cr.scale(
        item.rect.width() / item.bounds.width(),
        item.rect.height() / item.bounds.height(),
    );
    cr.translate(-item.bounds.x0, -item.bounds.y0);
    add_shapes(cr, &item.shapes);
    fill_in(cr, pdf_ink::INK, 1.0)?;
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
