// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The finished lines around the view as a picture, so that a full sketch does
//! not slow the pen, panning or zooming down.

use std::{
    collections::HashSet,
    rc::Rc,
    time::{Duration, Instant},
};

use gtk::cairo;
use ink_core::{Point, Rect, View, sketch::Line};

use crate::{export::paint_line, tool_window::pixels};

/// Of the view, on every side. So panning a little needs nothing new.
const AROUND: f64 = 0.25;
/// Below this many pixels a line gets a thin core, or it could not be seen.
const FAINT: f64 = 0.8;
/// More changed places than this are painted as one.
const MANY: usize = 20;
/// The longest that painting may hold up the pen each time.
const SLICE: Duration = Duration::from_millis(8);

struct Kept {
    surface: cairo::ImageSurface,
    lines: Vec<Rc<Line>>,
    /// The part of the sheet in it.
    part: Rect,
    /// Pixels of the window for one unit of the sheet.
    scale: f64,
    /// Pixels of the screen for one of the window's.
    device: f64,
}

#[derive(Default)]
pub struct Picture {
    kept: Option<Kept>,
    /// The one for another view, while it is not finished.
    next: Option<Kept>,
}

impl Picture {
    /// Paints the lines. Many of them take a moment, so a picture for a new view is
    /// made in small steps, and until it is finished the last one is stretched.
    /// Returns true if there is more to do, so that it should be painted again.
    pub fn paint(
        &mut self,
        cr: &cairo::Context,
        lines: &[Rc<Line>],
        view: &View,
        device: f64,
    ) -> Result<bool, cairo::Error> {
        self.paint_within(cr, lines, view, device, SLICE)
    }

    fn paint_within(
        &mut self,
        cr: &cairo::Context,
        lines: &[Rc<Line>],
        view: &View,
        device: f64,
        slice: Duration,
    ) -> Result<bool, cairo::Error> {
        let start = Instant::now();
        let is_over = || start.elapsed() >= slice;
        // A new or erased line shows at once, also in the old picture.
        if let Some(kept) = &mut self.kept {
            kept.change(lines, is_over)?;
        }
        if self.kept.as_ref().is_some_and(|k| k.is_for(view, device)) {
            self.next = None;
        } else {
            self.prepare(lines, view, device, is_over)?;
        }
        let Some(kept) = &self.kept else {
            return Ok(false);
        };
        let is_done = kept.is_for(view, device);
        let corner = view.on_screen(&kept.part);
        cr.save()?;
        if is_done {
            // On whole pixels of the screen, or it would be blurred.
            let whole = |v: f64| (v * device).round() / device;
            cr.set_source_surface(&kept.surface, whole(corner.x0), whole(corner.y0))?;
        } else {
            cr.translate(corner.x0, corner.y0);
            cr.scale(view.scale() / kept.scale, view.scale() / kept.scale);
            cr.set_source_surface(&kept.surface, 0.0, 0.0)?;
        }
        cr.paint()?;
        cr.restore()?;
        Ok(!is_done || kept.lines.len() < lines.len())
    }

    /// Goes on with the next picture. While the zoom keeps changing it is finished
    /// for a view that is no longer right, because it is still better than the old
    /// one.
    fn prepare(
        &mut self,
        lines: &[Rc<Line>],
        view: &View,
        device: f64,
        is_over: impl Fn() -> bool,
    ) -> Result<(), cairo::Error> {
        let mut next = match self.next.take() {
            Some(next) if starts_with(lines, &next.lines) => next,
            _ => Kept::new(view, device)?,
        };
        while let Some(line) = lines.get(next.lines.len()) {
            if self.kept.is_some() && is_over() {
                self.next = Some(next);
                return Ok(());
            }
            next.add(std::slice::from_ref(line))?;
        }
        self.kept = Some(next);
        Ok(())
    }
}

impl Kept {
    fn new(view: &View, device: f64) -> Result<Self, cairo::Error> {
        let (seen, scale) = (view.part(), view.scale());
        let (w, h) = (seen.width() * AROUND, seen.height() * AROUND);
        let part = Rect {
            x0: seen.x0 - w,
            y0: seen.y0 - h,
            x1: seen.x1 + w,
            y1: seen.y1 + h,
        };
        let real = |v: f64| pixels(v * scale * device).max(1);
        let surface = cairo::ImageSurface::create(
            cairo::Format::ARgb32,
            real(part.width()),
            real(part.height()),
        )?;
        surface.set_device_scale(device, device);
        Ok(Self {
            surface,
            lines: Vec::new(),
            part,
            scale,
            device,
        })
    }

    /// Whether it is sharp and has all that is in view.
    fn is_for(&self, view: &View, device: f64) -> bool {
        self.part.union(&view.part()) == self.part
            && is_same(self.device, device)
            && is_same(self.scale, view.scale())
    }

    fn context(&self) -> Result<cairo::Context, cairo::Error> {
        let cr = cairo::Context::new(&self.surface)?;
        cr.scale(self.scale, self.scale);
        cr.translate(-self.part.x0, -self.part.y0);
        Ok(cr)
    }

    fn add(&mut self, new: &[Rc<Line>]) -> Result<(), cairo::Error> {
        let cr = self.context()?;
        for line in new.iter().filter(|l| l.bounds.intersects(&self.part)) {
            paint_at(&cr, line, self.scale * self.device)?;
        }
        self.lines.extend_from_slice(new);
        Ok(())
    }

    /// Paints only what is new. Where a line went away, only its place. After an
    /// undo there can be many new ones, so they stop when the time is over.
    fn change(
        &mut self,
        lines: &[Rc<Line>],
        is_over: impl Fn() -> bool,
    ) -> Result<(), cairo::Error> {
        if starts_with(lines, &self.lines) {
            while let Some(line) = lines.get(self.lines.len()) {
                self.add(std::slice::from_ref(line))?;
                if is_over() {
                    break;
                }
            }
            return Ok(());
        }
        let (old, new) = (pointers(&self.lines), pointers(lines));
        let gone = self.lines.iter().filter(|l| !new.contains(&Rc::as_ptr(l)));
        let come = lines.iter().filter(|l| !old.contains(&Rc::as_ptr(l)));
        let mut places: Vec<_> = gone
            .chain(come)
            .map(|l| l.bounds)
            .filter(|b| b.intersects(&self.part))
            .collect();
        // Two far corners are not everything between them.
        if places.len() > MANY {
            places = places
                .into_iter()
                .reduce(|a, b| a.union(&b))
                .into_iter()
                .collect();
        }
        self.lines = lines.to_vec();
        if places.is_empty() {
            return Ok(());
        }
        // Whole pixels, and one more for soft edges.
        let real = self.scale * self.device;
        let low = |v: f64, from: f64| ((v - from) * real - 2.0).floor() / real + from;
        let high = |v: f64, from: f64| ((v - from) * real + 2.0).ceil() / real + from;
        for place in &mut places {
            *place = Rect {
                x0: low(place.x0, self.part.x0),
                y0: low(place.y0, self.part.y0),
                x1: high(place.x1, self.part.x0),
                y1: high(place.y1, self.part.y0),
            };
        }
        let cr = self.context()?;
        cr.set_antialias(cairo::Antialias::None);
        for place in &places {
            cr.rectangle(place.x0, place.y0, place.width(), place.height());
        }
        cr.clip();
        cr.set_antialias(cairo::Antialias::Default);
        cr.set_operator(cairo::Operator::Clear);
        cr.paint()?;
        cr.set_operator(cairo::Operator::Over);
        let is_hit = |l: &&Rc<Line>| places.iter().any(|p| l.bounds.intersects(p));
        for line in lines.iter().filter(is_hit) {
            paint_at(&cr, line, real)?;
        }
        Ok(())
    }
}

fn is_same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn starts_with(lines: &[Rc<Line>], known: &[Rc<Line>]) -> bool {
    known.len() <= lines.len() && known.iter().zip(lines).all(|(a, b)| Rc::ptr_eq(a, b))
}

fn pointers(lines: &[Rc<Line>]) -> HashSet<*const Line> {
    lines.iter().map(Rc::as_ptr).collect()
}

/// Paints a line for a screen with `real` pixels for one unit. A thin one stays
/// visible when a large drawing is shown small.
pub fn paint_at(cr: &cairo::Context, line: &Line, real: f64) -> Result<(), cairo::Error> {
    paint_line(cr, line)?;
    if line.least_width * real >= FAINT {
        return Ok(());
    }
    cr.set_line_width(FAINT / real);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_line_join(cairo::LineJoin::Round);
    let start = line.path.first().copied().unwrap_or_default();
    cr.move_to(start.x, start.y);
    for Point { x, y } in &line.path {
        cr.line_to(*x, *y);
    }
    cr.stroke()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ink_core::{
        PenStyle, Sample,
        sketch::{Color, Pen, Sketch},
    };

    const SIZE: (f64, f64) = (400.0, 200.0);

    fn view() -> View {
        let mut v = View::default();
        v.set_area(SIZE, (4000.0, 2000.0));
        v
    }

    fn line(s: &mut Sketch, width: f64, y: f64) {
        s.start_line(Pen {
            color: Color(200, 0, 0),
            style: PenStyle {
                min_width: width,
                max_width: width,
            },
        });
        for x in [20.0, 200.0, 380.0] {
            let y = y + x / 40.0;
            s.add(Sample {
                x,
                y,
                pressure: 0.5,
            });
        }
        s.end_line();
    }

    /// What the window shows.
    fn shown(p: &mut Picture, lines: &[Rc<Line>], v: &View) -> Vec<u8> {
        let mut s = cairo::ImageSurface::create(cairo::Format::ARgb32, 400, 200).unwrap();
        let cr = cairo::Context::new(&s).unwrap();
        p.paint(&cr, lines, v, 1.0).unwrap();
        drop(cr);
        s.data().unwrap().to_vec()
    }

    #[test]
    fn changing_a_part_gives_the_same_as_painting_all() {
        let mut s = Sketch::default();
        let mut kept = Picture::default();
        for zoom in [1.0, 0.3, 2.5] {
            let mut v = view();
            v.zoom_to(zoom);
            let mut look = |s: &Sketch, what: &str| {
                let part = shown(&mut kept, s.lines(), &v);
                let whole = shown(&mut Picture::default(), s.lines(), &v);
                // The soft edge of a line can differ by one step of brightness.
                let most = part.iter().zip(&whole).map(|(a, b)| a.abs_diff(*b)).max();
                assert!(most <= Some(1), "{what} at {zoom}: {most:?}");
                assert!(whole.iter().any(|v| *v > 0) || s.is_empty());
            };
            for y in [60.0, 64.0, 90.0, 120.0] {
                line(&mut s, 6.0, y);
                look(&s, "a new line");
            }
            s.erase(Point::new(200.0, 95.0), 4.0);
            s.end_sweep();
            assert_eq!(s.lines().len() % 4, 3);
            look(&s, "erased");
            s.undo();
            look(&s, "undo");
            s.redo();
            look(&s, "redo");
            // Two places at once, far from each other.
            for y in [10.0, 180.0] {
                line(&mut s, 6.0, y);
            }
            look(&s, "two more");
            s.erase(Point::new(200.0, 15.0), 4.0);
            s.erase(Point::new(200.0, 185.0), 4.0);
            s.end_sweep();
            look(&s, "two erased at once");
            s.undo();
            look(&s, "undo two");
            s.clear();
            look(&s, "clear");
            s.undo();
            look(&s, "undo clear");
            s.clear();
        }
    }

    #[test]
    fn a_thin_line_can_still_be_seen_when_it_is_shown_small() {
        let mut s = Sketch::default();
        line(&mut s, 1.2, 100.0);
        let mut v = view();
        v.zoom_to(0.1);
        let data = shown(&mut Picture::default(), s.lines(), &v);
        let most = data.iter().skip(3).step_by(4).max().unwrap();
        assert!(*most > 100, "{most}");
    }

    #[test]
    fn a_new_view_never_holds_up_the_pen() {
        let mut s = Sketch::default();
        for i in 0..5 {
            line(&mut s, 6.0, 40.0 + 20.0 * f64::from(i));
        }
        let v = view();
        let mut p = Picture::default();
        shown(&mut p, s.lines(), &v);
        let mut other = v;
        other.zoom_to(2.0);
        let target = cairo::ImageSurface::create(cairo::Format::ARgb32, 400, 200).unwrap();
        let cr = cairo::Context::new(&target).unwrap();
        // No time at all: it shows the old one, and never misses a line.
        let now = |p: &mut Picture, s: &Sketch, time| {
            p.paint_within(&cr, s.lines(), &other, 1.0, Duration::from_millis(time))
                .unwrap()
        };
        assert!(now(&mut p, &s, 0));
        assert!(is_same(p.kept.as_ref().unwrap().scale, 1.0));
        line(&mut s, 6.0, 150.0);
        assert!(now(&mut p, &s, 0));
        assert_eq!(p.kept.as_ref().unwrap().lines.len(), 6);
        // Erased in the meantime, so what was begun is wrong.
        s.erase(Point::new(200.0, 45.0), 4.0);
        s.end_sweep();
        assert!(now(&mut p, &s, 0));
        assert_eq!(p.kept.as_ref().unwrap().lines.len(), 5);
        assert!(!now(&mut p, &s, 10_000), "finished");
        // All of them come back, one after the other.
        s.clear();
        assert!(!now(&mut p, &s, 0));
        s.undo();
        for _ in 1..5 {
            assert!(now(&mut p, &s, 0));
        }
        assert!(!now(&mut p, &s, 0), "all are back");
        assert!(p.next.is_none());
        drop(cr);
        let sharp = shown(&mut p, s.lines(), &other);
        assert!(sharp == shown(&mut Picture::default(), s.lines(), &other));
    }
}
