// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! A vertically scrolling column of pages with zoom.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gtk::glib;
use gtk::prelude::*;

use crate::document::Document;
use crate::layout::{self, Layout};
use crate::page_view::PageView;

/// How much of the view Page Up and Page Down move by.
const PAGE_KEY_STEP: f64 = 0.9;

type Listener = Box<dyn Fn()>;

struct Inner {
    scroller: gtk::ScrolledWindow,
    column: gtk::Box,
    pages: RefCell<Vec<PageView>>,
    sizes: RefCell<Vec<(f64, f64)>>,
    layout: RefCell<Layout>,
    scale: Cell<f64>,
    fit: Cell<bool>,
    refit_queued: Cell<bool>,
    active: RefCell<std::ops::Range<usize>>,
    listener: RefCell<Option<Listener>>,
}

#[derive(Clone)]
pub struct Viewer(Rc<Inner>);

impl Default for Viewer {
    fn default() -> Self {
        Self::new()
    }
}

impl Viewer {
    pub fn new() -> Self {
        let column = gtk::Box::new(gtk::Orientation::Vertical, layout::GAP);
        column.set_margin_top(layout::MARGIN);
        column.set_margin_bottom(layout::MARGIN);
        column.set_margin_start(layout::MARGIN);
        column.set_margin_end(layout::MARGIN);
        let scroller = gtk::ScrolledWindow::builder()
            .child(&column)
            .hexpand(true)
            .vexpand(true)
            // Always present, so that fit width does not change with it.
            .vscrollbar_policy(gtk::PolicyType::Always)
            .build();
        scroller.add_css_class("pages");
        let viewer = Self(Rc::new(Inner {
            scroller,
            column,
            pages: RefCell::default(),
            sizes: RefCell::default(),
            layout: RefCell::default(),
            scale: Cell::new(layout::ACTUAL_SIZE),
            fit: Cell::new(true),
            refit_queued: Cell::new(false),
            active: RefCell::new(0..0),
            listener: RefCell::default(),
        }));
        for adjustment in [
            viewer.0.scroller.vadjustment(),
            viewer.0.scroller.hadjustment(),
        ] {
            let weak = Rc::downgrade(&viewer.0);
            adjustment.connect_value_changed(move |_| update_from(&weak));
            let weak = Rc::downgrade(&viewer.0);
            adjustment.connect_changed(move |_| update_from(&weak));
        }
        viewer
    }

    pub fn widget(&self) -> &gtk::ScrolledWindow {
        &self.0.scroller
    }

    /// Called when the visible pages or the zoom change.
    pub fn connect_changed(&self, listener: impl Fn() + 'static) {
        self.0.listener.replace(Some(Box::new(listener)));
    }

    pub fn set_document(&self, document: &Document) {
        let inner = &self.0;
        for page in inner.pages.take() {
            inner.column.remove(&page);
        }
        inner.active.replace(0..0);
        inner.sizes.replace(document.page_sizes().to_vec());
        inner.fit.set(true);
        let pages: Vec<_> = document
            .page_sizes()
            .iter()
            .enumerate()
            .map(|(index, &size)| {
                let page = PageView::new(document.pdf(), index, size);
                page.set_view_scale(inner.scale.get());
                inner.column.append(&page);
                page
            })
            .collect();
        inner.pages.replace(pages);
        inner
            .layout
            .replace(Layout::new(document.page_sizes(), inner.scale.get()));
        inner.scroller.hadjustment().set_value(0.0);
        inner.scroller.vadjustment().set_value(0.0);
        self.update();
    }

    /// The page widgets in order. Signing attaches to these.
    pub fn pages(&self) -> Vec<PageView> {
        self.0.pages.borrow().clone()
    }

    pub fn page_count(&self) -> usize {
        self.0.pages.borrow().len()
    }

    /// Zero based.
    pub fn current_page(&self) -> usize {
        let v = self.0.scroller.vadjustment();
        self.0
            .layout
            .borrow()
            .current_page(v.value(), v.page_size())
    }

    pub fn view_scale(&self) -> f64 {
        self.0.scale.get()
    }

    pub fn zoom_in(&self) {
        self.0.fit.set(false);
        self.set_scale(layout::zoom_in(self.0.scale.get()));
    }

    pub fn zoom_out(&self) {
        self.0.fit.set(false);
        self.set_scale(layout::zoom_out(self.0.scale.get()));
    }

    pub fn fit_width(&self) {
        self.0.fit.set(true);
        self.refit();
    }

    pub fn page_down(&self) {
        self.scroll_by_screens(PAGE_KEY_STEP);
    }

    pub fn page_up(&self) {
        self.scroll_by_screens(-PAGE_KEY_STEP);
    }

    /// Scrolls to the top of a page. False if the pages have no size yet.
    pub fn show_page(&self, index: usize) -> bool {
        let v = self.0.scroller.vadjustment();
        let width = f64::from(self.0.scroller.width());
        let layout = self.0.layout.borrow();
        if index >= self.page_count() || self.0.refit_queued.get() {
            return false;
        }
        let (_, top, _, height) = layout.page_rect(index, width);
        if v.page_size() <= 0.0 || v.upper() < top + height {
            return false;
        }
        drop(layout);
        v.set_value(top);
        true
    }

    fn scroll_by_screens(&self, screens: f64) {
        let v = self.0.scroller.vadjustment();
        v.set_value(v.value() + screens * v.page_size());
    }

    fn refit(&self) {
        let width = self.0.scroller.hadjustment().page_size();
        if width > 0.0 {
            self.set_scale(layout::fit_scale(&self.0.sizes.borrow(), width));
        }
        self.update();
    }

    /// Changes the zoom, keeping the spot in the middle of the view in place.
    fn set_scale(&self, scale: f64) {
        let inner = &self.0;
        if inner.scale.replace(scale) == scale {
            return;
        }
        let h = inner.scroller.hadjustment();
        let v = inner.scroller.vadjustment();
        let (width, height) = (h.page_size(), v.page_size());
        let at_top = v.value() <= 0.0;
        let anchor = inner.layout.borrow().anchor_at(
            h.value() + width / 2.0,
            v.value() + height / 2.0,
            width,
        );
        let new = Layout::new(&inner.sizes.borrow(), scale);
        let target = anchor.map(|anchor| new.position_of(anchor, width));
        let (content_width, content_height) = (new.content_width(), new.content_height());
        inner.layout.replace(new);
        for page in inner.pages.borrow().iter() {
            page.set_view_scale(scale);
        }
        // The new range is set now, so the position can be set before GTK has
        // laid the pages out again.
        if let Some((x, y)) = target {
            h.set_upper(f64::from(content_width).max(width));
            v.set_upper(f64::from(content_height).max(height));
            h.set_value(x - width / 2.0);
            v.set_value(if at_top { 0.0 } else { y - height / 2.0 });
        }
        self.update();
    }

    /// Marks the pages near the screen for rendering and frees the others.
    fn update(&self) {
        let inner = &self.0;
        let width = inner.scroller.hadjustment().page_size();
        if inner.fit.get() && width > 0.0 {
            let wanted = layout::fit_scale(&inner.sizes.borrow(), width);
            if wanted != inner.scale.get() {
                self.queue_refit();
                return;
            }
        }
        let v = inner.scroller.vadjustment();
        let keep = inner.layout.borrow().keep(v.value(), v.page_size());
        let old = inner.active.replace(keep.clone());
        {
            let pages = inner.pages.borrow();
            for index in old.filter(|i| !keep.contains(i)) {
                if let Some(page) = pages.get(index) {
                    page.set_active(false);
                }
            }
            for page in pages.get(keep).unwrap_or_default() {
                page.set_active(true);
            }
        }
        if let Some(listener) = inner.listener.borrow().as_ref() {
            listener();
        }
    }

    /// Adjustments change while GTK is laying out, when sizes must not be
    /// changed, so the refit waits until that is over.
    fn queue_refit(&self) {
        if self.0.refit_queued.replace(true) {
            return;
        }
        let weak = Rc::downgrade(&self.0);
        glib::idle_add_local_once(move || {
            if let Some(inner) = weak.upgrade() {
                inner.refit_queued.set(false);
                if inner.fit.get() {
                    Viewer(inner).refit();
                }
            }
        });
    }
}

fn update_from(weak: &Weak<Inner>) {
    if let Some(inner) = weak.upgrade() {
        Viewer(inner).update();
    }
}
