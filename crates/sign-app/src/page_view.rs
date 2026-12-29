// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! One page of a PDF. It is rendered only while the viewer says it is near the
//! screen, at the resolution of the device.

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{cairo, gdk, graphene, gsk};

use crate::layout::page_pixels;

/// Draws over a page. The context is in displayed page points: origin top
/// left, y down, after crop and rotation. The second value is widget pixels
/// per point, for things that must keep a size on screen.
pub type Overlay = Box<dyn Fn(&cairo::Context, f64)>;

/// Limits the memory one page can take. Beyond this it is drawn softer.
const MAX_PIXELS: f64 = 20e6;
const MAX_SIDE: f64 = 16_000.0;

/// Device pixels per point for a page of this size.
fn render_scale(size: (f64, f64), view_scale: f64, device_scale: f64) -> f64 {
    let wanted = view_scale * device_scale;
    let area_limit = (MAX_PIXELS / (size.0 * size.1)).sqrt();
    let side_limit = MAX_SIDE / size.0.max(size.1);
    wanted.min(area_limit).min(side_limit)
}

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use super::*;

    #[derive(Default)]
    pub struct PageView {
        pub pdf: OnceCell<poppler::Document>,
        pub index: Cell<usize>,
        pub size: Cell<(f64, f64)>,
        pub view_scale: Cell<f64>,
        pub active: Cell<bool>,
        /// The rendered page and the device pixels per point it was made at.
        pub cache: RefCell<Option<(f64, gdk::MemoryTexture)>>,
        pub overlay: RefCell<Option<Overlay>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PageView {
        const NAME: &'static str = "InkDockPageView";
        type Type = super::PageView;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for PageView {}

    impl WidgetImpl for PageView {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let (width, height) = page_pixels(self.size.get(), self.view_scale.get());
            let size = if orientation == gtk::Orientation::Horizontal {
                width
            } else {
                height
            };
            (size, size, -1, -1)
        }

        fn realize(&self) {
            self.parent_realize();
            let widget = self.obj();
            if let Some(surface) = widget.native().and_then(|native| native.surface()) {
                let weak = widget.downgrade();
                surface.connect_scale_notify(move |_| {
                    if let Some(widget) = weak.upgrade() {
                        widget.queue_draw();
                    }
                });
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let (width, height) = (widget.width() as f32, widget.height() as f32);
            if width <= 0.0 || height <= 0.0 {
                return;
            }
            let bounds = graphene::Rect::new(0.0, 0.0, width, height);
            // Puts edges on whole device pixels at fractional scales.
            let round = gsk::SnapDirection::Round;
            snapshot.set_snap(gsk::RectSnap::new(round, round, round, round));
            snapshot.append_color(&gdk::RGBA::WHITE, &bounds);

            if self.active.get() {
                self.update_cache();
                if let Some((scale, texture)) = self.cache.borrow().as_ref() {
                    // One texture pixel to one device pixel.
                    let (view, device) = (self.view_scale.get(), widget.device_scale());
                    let exact = *scale >= view * device - f64::EPSILON;
                    let to_widget = if exact { 1.0 / device } else { view / scale };
                    let area = graphene::Rect::new(
                        0.0,
                        0.0,
                        (f64::from(texture.width()) * to_widget) as f32,
                        (f64::from(texture.height()) * to_widget) as f32,
                    );
                    snapshot.push_clip(&bounds);
                    snapshot.append_texture(texture, &area);
                    snapshot.pop();
                }
            }

            // Far away pages have nothing to show, so long files stay fast.
            if self.active.get()
                && let Some(overlay) = self.overlay.borrow().as_ref()
            {
                let scale = self.view_scale.get();
                let cr = snapshot.append_cairo(&bounds);
                cr.scale(scale, scale);
                overlay(&cr, scale);
            }
        }
    }

    impl PageView {
        fn update_cache(&self) {
            let scale = render_scale(
                self.size.get(),
                self.view_scale.get(),
                self.obj().device_scale(),
            );
            let fresh = matches!(self.cache.borrow().as_ref(), Some((s, _)) if *s == scale);
            if !fresh {
                let texture = self.render(scale);
                self.cache.replace(texture.map(|texture| (scale, texture)));
            }
        }

        fn render(&self, scale: f64) -> Option<gdk::MemoryTexture> {
            let page = self.pdf.get()?.page(self.index.get() as i32)?;
            let (width, height) = self.size.get();
            let width = (width * scale).ceil().max(1.0) as i32;
            let height = (height * scale).ceil().max(1.0) as i32;
            let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).ok()?;
            {
                let cr = cairo::Context::new(&surface).ok()?;
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.paint().ok()?;
                cr.scale(scale, scale);
                page.render(&cr);
            }
            surface.flush();
            let stride = surface.stride() as usize;
            let data = surface.take_data().ok()?;
            let bytes = glib::Bytes::from_owned(data);
            // Cairo's ARGB32 is stored as BGRA on little endian machines.
            Some(gdk::MemoryTexture::new(
                width,
                height,
                gdk::MemoryFormat::B8g8r8a8Premultiplied,
                &bytes,
                stride,
            ))
        }
    }
}

glib::wrapper! {
    pub struct PageView(ObjectSubclass<imp::PageView>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl PageView {
    /// `size` is the displayed page size in points.
    pub fn new(pdf: &poppler::Document, index: usize, size: (f64, f64)) -> Self {
        let view: Self = glib::Object::builder()
            .property("halign", gtk::Align::Center)
            .property("valign", gtk::Align::Start)
            .property("overflow", gtk::Overflow::Hidden)
            .build();
        let imp = view.imp();
        // A new widget has no document yet, so this cannot fail.
        let _ = imp.pdf.set(pdf.clone());
        imp.index.set(index);
        imp.size.set(size);
        imp.view_scale.set(1.0);
        view.update_property(&[gtk::accessible::Property::Label(&format!(
            "Page {}",
            index + 1
        ))]);
        view
    }

    /// Zero for the first page.
    pub fn page_index(&self) -> usize {
        self.imp().index.get()
    }

    /// Displayed page size in points.
    pub fn page_size(&self) -> (f64, f64) {
        self.imp().size.get()
    }

    /// Widget pixels per PDF point, as displayed.
    pub fn view_scale(&self) -> f64 {
        self.imp().view_scale.get()
    }

    pub(crate) fn set_view_scale(&self, scale: f64) {
        if self.imp().view_scale.replace(scale) != scale {
            self.imp().cache.take();
            self.queue_resize();
            // The size may round to the same pixels, which would not redraw.
            self.queue_draw();
        }
    }

    /// Draws above the page. Call `queue_draw` when what it draws changes.
    pub fn set_overlay(&self, overlay: Overlay) {
        self.imp().overlay.replace(Some(overlay));
        self.queue_draw();
    }

    /// Whether the page should be rendered. Turning it off frees the image.
    pub(crate) fn set_active(&self, active: bool) {
        if self.imp().active.replace(active) != active {
            if !active {
                self.imp().cache.take();
            }
            self.queue_draw();
        }
    }

    /// Size in device pixels of the rendered image, if there is one.
    pub fn rendered_size(&self) -> Option<(i32, i32)> {
        let cache = self.imp().cache.borrow();
        cache.as_ref().map(|(_, t)| (t.width(), t.height()))
    }

    /// Device pixels per widget pixel, which may be fractional.
    fn device_scale(&self) -> f64 {
        self.native()
            .and_then(|native| native.surface())
            .map_or_else(|| f64::from(self.scale_factor()), |surface| surface.scale())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_at_device_resolution() {
        assert_eq!(render_scale((595.0, 842.0), 2.0, 1.5), 3.0);
    }

    #[test]
    fn huge_pages_are_limited() {
        let size = (595.0, 842.0);
        let scale = render_scale(size, 4.0, 3.0);
        assert!(size.0 * scale * size.1 * scale <= MAX_PIXELS * 1.001);
        let strip = render_scale((14_400.0, 10.0), 4.0, 2.0);
        assert!(14_400.0 * strip <= MAX_SIDE * 1.001);
    }
}
