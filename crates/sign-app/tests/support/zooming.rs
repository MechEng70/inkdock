// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Zoom in the sketch pad, with mouse, fingers and keyboard.

use std::time::Duration;

use adw::prelude::*;
use gtk::gdk;
use ink_core::Rect;
use sign_app::sketch_pad;

use super::{
    boxes::{desktop_picture, drag, finger, pause, pinch, place_of, probe, two_fingers},
    pointer::Pointer,
    screens::on,
    settle,
    signing::{button, middle_of, on_desktop},
    sketching::{clipboard_picture, draw, lines, open_pad, tap, tap_extra, tap_named},
};

const OUT: &str = "Zoom out";
const REAL: &str = "Zoom 100%";
const IN: &str = "Zoom in";

fn zoom() -> f64 {
    sketch_pad::zoom().expect("no sketch pad")
}

#[track_caller]
fn assert_zoom(wanted: f64) {
    assert!((zoom() - wanted).abs() < 0.001, "{} not {wanted}", zoom());
}

fn ink() -> Rect {
    sketch_pad::ink_in_window().expect("no ink")
}

/// A pad in its place. Drawing sooner misses it.
fn new_pad(app: &adw::Application) -> adw::Window {
    let pad = open_pad(app);
    place_of(pad.upcast_ref());
    pad
}

/// Pans with the button, by many drags if it is far.
fn pan(mouse: &Pointer, pad: &adw::Window, dx: f64, dy: f64) {
    let at = |x, y| on_desktop(pad.upcast_ref(), (x, y));
    tap(mouse, pad, "Pan");
    let parts = (dx.abs() / 500.0).max(dy.abs() / 200.0).ceil();
    for _ in 0..parts as u32 {
        let (x, y) = (dx / parts, dy / parts);
        mouse.drag(&[
            at(600.0 - x / 2.0, 270.0 - y / 2.0),
            at(600.0 + x / 2.0, 270.0 + y / 2.0),
        ]);
    }
    tap(mouse, pad, "Pan");
}

/// Ink in two far corners, and the view between them where there is none.
fn two_corners(mouse: &Pointer, pad: &adw::Window) {
    tap_named(mouse, pad, "Thick");
    draw(mouse, pad, (300.0, 150.0), (400.0, 250.0));
    pan(mouse, pad, -1800.0, -1000.0);
    tap_named(mouse, pad, "Blue");
    draw(mouse, pad, (700.0, 350.0), (800.0, 250.0));
    pan(mouse, pad, 900.0, 500.0);
    assert_eq!(lines(), 2);
}

/// Somebody draws, pans, and draws more. Then one tap shows all of it.
pub fn lost(app: &adw::Application) {
    let mouse = &Pointer::new();
    let pad = &new_pad(app);
    two_corners(mouse, pad);
    assert!(!sketch_pad::is_ink_in_view(), "this is the empty place");
    let before = ink();
    tap(mouse, pad, "Show all");
    desktop_picture("zoom-show-all.png");
    assert!(sketch_pad::is_ink_in_view(), "an empty page");
    assert!(zoom() < 0.9, "{}", zoom());
    let all = ink();
    assert!(all.x0 > 43.0 && all.y0 > 54.0, "{all:?}");
    assert!(
        all.x1 < f64::from(pad.width()) - 300.0 && all.y1 < f64::from(pad.height()) - 43.0,
        "{all:?}"
    );
    let text = format!("{:.0}%", zoom() * 100.0);
    assert!(button(pad, &text).is_mapped());
    assert!(button(pad, "Show all").has_css_class("chosen"));
    // Again: back to the same place.
    tap(mouse, pad, "Show all");
    assert_zoom(1.0);
    let after = ink();
    assert!((after.x0 - before.x0).abs() < 1.0 && (after.y1 - before.y1).abs() < 1.0);
    assert!(!sketch_pad::is_ink_in_view());

    // While all is shown, that stays so in a smaller window.
    tap(mouse, pad, "Show all");
    drag(mouse, pad.upcast_ref(), false, "e-resize", (-600.0, 0.0));
    let small = ink();
    assert!(small.width() < all.width() * 0.8, "{small:?}");
    assert!(small.x0 > 43.0 && small.x1 < f64::from(pad.width()) - 300.0);
    drag(mouse, pad.upcast_ref(), false, "e-resize", (600.0, 0.0));
    tap(mouse, pad, "Show all");

    // Undo leaves nobody on an empty place.
    tap(mouse, pad, "Undo");
    assert_eq!(lines(), 1);
    assert!(sketch_pad::is_ink_in_view(), "after undo");
    tap(mouse, pad, "Redo");
    assert!(sketch_pad::is_ink_in_view(), "after redo");
    // Undo has shown all of one line. Now both are there, so it is both.
    assert!(button(pad, "Show all").has_css_class("chosen"));
    let both = ink();
    assert!(
        both.x0 > 43.0 && both.x1 < f64::from(pad.width()) - 300.0,
        "{both:?}"
    );
    // A new sketch is at its real size.
    tap(mouse, pad, "Clear");
    assert_zoom(1.0);
    assert!(!button(pad, "Show all").is_sensitive());
    tap(mouse, pad, "Undo");
    assert_eq!(lines(), 2);
    assert!(sketch_pad::is_ink_in_view(), "after undoing Clear");
}

/// Drawing, erasing and copying at several zooms, by mouse.
pub fn buttons(app: &adw::Application) {
    let mouse = &Pointer::new();
    let pad = &new_pad(app);
    let size = |pad: &adw::Window| {
        tap(mouse, pad, "Copy");
        let picture = clipboard_picture().0;
        (picture.width(), picture.height())
    };
    assert_zoom(1.0);
    tap_named(mouse, pad, "Thick");
    draw(mouse, pad, (400.0, 200.0), (700.0, 300.0));
    let real = ink();
    let copied = size(pad);
    desktop_picture("zoom-100.png");

    // A line is under the mouse, and is as thick on the paper as any other.
    for (name, times, wanted) in [(OUT, 3, 0.4), (IN, 6, 3.0)] {
        for _ in 0..times {
            tap_named(mouse, pad, name);
        }
        assert_zoom(wanted);
        let now = ink();
        assert!((now.width() - real.width() * wanted).abs() < 1.0, "{now:?}");
        assert_eq!(size(pad), copied, "the picture is not the view");
        tap_named(mouse, pad, "Red");
        let far = if wanted < 1.0 { 1100.0 } else { 1120.0 };
        draw(mouse, pad, (far - 100.0, 100.0), (far, 100.0));
        desktop_picture(&format!("zoom-{:.0}.png", wanted * 100.0));
        let new = sketch_pad::last_line_in_window().unwrap();
        // A thick line is 2.5 mm wide for the mouse, so half of that sticks out.
        let half = 1.25 * 6.0 * wanted;
        assert!((new.x1 - far - half).abs() < 1.5, "{new:?} at {wanted}");
        assert!((new.y0 - 100.0 + half).abs() < 1.5, "{new:?} at {wanted}");
        // The eraser is as large on the screen as ever: 1.5 mm, or 9 pixels.
        tap(mouse, pad, "Eraser");
        let miss = 100.0 + half + 9.0 + 4.0;
        draw(mouse, pad, (far - 50.0, miss), (far - 40.0, miss));
        assert_eq!(lines(), 2, "missed at {wanted}");
        let hit = 100.0 + half + 9.0 - 4.0;
        draw(mouse, pad, (far - 50.0, hit), (far - 40.0, hit));
        assert_eq!(lines(), 1, "hit at {wanted}");
        tap(mouse, pad, "Eraser");
        tap_named(mouse, pad, "Black");
    }
    tap_named(mouse, pad, REAL);
    assert_zoom(1.0);

    // As far as it goes.
    for (name, last) in [(IN, 4.0), (OUT, 0.1)] {
        while button_named(pad, name).is_sensitive() {
            tap_named(mouse, pad, name);
        }
        assert_zoom(last);
    }
    desktop_picture("zoom-10.png");
    // A small drawing gets its real size, in the middle.
    tap(mouse, pad, "Show all");
    assert_zoom(1.0);
    assert!((ink().width() - real.width()).abs() < 0.5);
}

fn button_named(pad: &adw::Window, name: &str) -> gtk::Button {
    let mut all = Vec::new();
    super::buttons(pad.upcast_ref(), &mut all);
    all.into_iter().find(|b| b.widget_name() == name).unwrap()
}

fn key(name: &str) {
    probe("Key", Some((name,).to_variant()));
}

fn hold(name: &str, is_down: bool) {
    probe("Hold", Some((name, is_down).to_variant()));
    pause(50);
}

/// Control with the wheel and with keys.
pub fn keys(app: &adw::Application) {
    let mouse = &Pointer::new();
    let pad = &new_pad(app);
    // Programs miss the first key of a keyboard that has only just come.
    key("Shift_L");
    settle();
    draw(mouse, pad, (400.0, 200.0), (700.0, 300.0));
    let real = ink();
    let at = on_desktop(pad.upcast_ref(), (real.x0, real.y0));
    mouse.go(at.0, at.1);
    let scroll = |steps: i32| {
        probe("Scroll", Some((f64::from(steps),).to_variant()));
        settle();
    };
    scroll(-2);
    assert_zoom(1.0);
    hold("Control_L", true);
    for (steps, wanted) in [(-2, 2.0), (3, 0.8), (1, 0.6)] {
        scroll(steps);
        assert_zoom(wanted);
        // Around the mouse.
        let now = ink();
        assert!(
            (now.x0 - real.x0).abs() < 1.5 && (now.y0 - real.y0).abs() < 1.5,
            "{now:?} {real:?} at {wanted}"
        );
    }
    for (name, wanted) in [
        ("0", 1.0),
        ("plus", 1.5),
        ("minus", 1.0),
        ("minus", 0.8),
        ("equal", 1.0),
        ("KP_Add", 1.5),
        // Not KP_0, which needs Num Lock.
        ("KP_Subtract", 1.0),
        ("0", 1.0),
    ] {
        key(name);
        settle();
        assert_zoom(wanted);
    }
    // Zooming ends a line, or it would jump to another place of the paper.
    let at = |x, y| on_desktop(pad.upcast_ref(), (x, y));
    let (from, to, more) = (at(500.0, 330.0), at(560.0, 330.0), at(620.0, 330.0));
    mouse.go(from.0, from.1);
    mouse.button(true);
    mouse.go(to.0, to.1);
    key("plus");
    settle();
    mouse.go(more.0, more.1);
    mouse.button(false);
    assert_eq!(lines(), 2);
    let line = sketch_pad::last_line_in_window().expect("no line");
    assert!((line.width() / 1.5 - 60.0).abs() < 12.0, "{line:?}");
    key("0");
    settle();
    // Ctrl+C is the same as the button.
    assert!(sketch_pad::is_unkept());
    key("c");
    settle();
    assert!(!sketch_pad::is_unkept());
    let by_key = clipboard_picture().1;
    hold("Control_L", false);
    assert_eq!(lines(), 2);
    tap(mouse, pad, "Copy");
    assert!(clipboard_picture().1 == by_key, "another picture");
}

/// Fingers zoom, pan, and do both. A palm does neither.
pub fn fingers(app: &adw::Application) {
    let mouse = &Pointer::new();
    let pad = &new_pad(app);
    draw(mouse, pad, (500.0, 200.0), (700.0, 300.0));
    let at = |x, y| on_desktop(pad.upcast_ref(), (x, y));
    let still = |x, y| [at(x, y), at(x, y)];
    let real = ink();

    // One rests, the other one moves.
    pinch(still(500.0, 250.0), [at(700.0, 250.0), at(1000.0, 250.0)]);
    assert_zoom(1.0);
    assert!((ink().x0 - real.x0).abs() < 0.5, "a palm moved it");
    two_fingers(at(500.0, 250.0), at(600.0, 250.0));
    assert_zoom(1.0);
    let slid = ink();
    assert!(slid.x0 - real.x0 > 60.0, "{slid:?}");
    two_fingers(at(600.0, 250.0), at(500.0, 250.0));

    // Apart around the middle of the ink, which stays there.
    let middle = ink().center();
    let (x, y) = (middle.x, middle.y);
    pinch(
        [at(x - 60.0, y), at(x - 200.0, y)],
        [at(x + 60.0, y), at(x + 200.0, y)],
    );
    let large = zoom();
    assert!((1.8..=3.4).contains(&large), "{large}");
    let now = ink().center();
    assert!(
        (now.x - x).abs() < 25.0 && (now.y - y).abs() < 8.0,
        "{now:?}"
    );
    desktop_picture("zoom-pinched.png");
    // Together, and to the right at the same time.
    pinch(
        [at(x - 200.0, y), at(x + 40.0, y)],
        [at(x + 200.0, y), at(x + 130.0, y)],
    );
    assert!(zoom() < large * 0.6, "{}", zoom());
    tap_named(mouse, pad, REAL);

    // Arrows lead to the nearest ink, and leave none.
    pan(mouse, pad, -1500.0, 0.0);
    assert!(!sketch_pad::is_ink_in_view());
    let arrow = (
        43.0 + 14.0,
        f64::midpoint(54.0, f64::from(pad.height()) - 43.0),
    );
    // Next to it, a finger has room and the mouse does not.
    let (x, y) = at(arrow.0 + 20.0, arrow.1);
    finger((x, y), (x, y));
    settle();
    assert!(sketch_pad::is_ink_in_view(), "by finger");
    pan(mouse, pad, -1500.0, 0.0);
    let (x, y) = at(arrow.0, arrow.1);
    mouse.click(x, y);
    assert!(sketch_pad::is_ink_in_view(), "by mouse");
    let middle = ink().center();
    desktop_picture("zoom-arrow.png");
    assert!(middle.x > 300.0 && middle.x < f64::from(pad.width()) - 500.0);
    assert_eq!(lines(), 1);
    assert_zoom(1.0);
}

/// The view on the other screen.
pub fn other_screen(app: &adw::Application) {
    const LOWER: &str = "Meta-1";
    const MAIN: &str = "Meta-0";
    let mouse = &Pointer::new();
    let pad = &open_pad(app);
    on(pad, LOWER);
    draw(mouse, pad, (500.0, 200.0), (800.0, 350.0));
    tap_named(mouse, pad, OUT);
    // Of the paper, which ends at the first color of one's own.
    let there = |pad: &adw::Window| {
        let first = button_named(pad, "Custom color 1");
        let end = middle_of(&first, pad).0 - f64::from(first.width()) / 2.0;
        ink().center().x / end
    };
    let before = there(pad);
    tap(mouse, pad, "Main screen");
    on(pad, MAIN);
    assert_zoom(0.8);
    let after = there(pad);
    assert!((before - after).abs() < 0.03, "{before} {after}");
    desktop_picture("zoom-main.png");
    tap(mouse, pad, "Lower screen");
    on(pad, LOWER);

    pan(mouse, pad, -1500.0, 0.0);
    draw(mouse, pad, (900.0, 300.0), (1000.0, 200.0));
    tap(mouse, pad, "Show all");
    desktop_picture("zoom-lower-all.png");
    for (button, screen) in [("Main screen", MAIN), ("Lower screen", LOWER)] {
        tap(mouse, pad, button);
        on(pad, screen);
        let all = ink();
        assert!(
            all.x0 > 36.0 && all.x1 < f64::from(pad.width()) - 200.0,
            "{all:?}"
        );
        let share = all.width() / f64::from(pad.width());
        assert!(share > 0.4, "{share} on {screen}");
        desktop_picture(&format!("zoom-all-on-{screen}.png"));
    }
    tap_extra(mouse, pad, "Reset size");
    assert!(gdk::Display::default().is_some());
}

/// How long painting takes with a lot of ink. Prints it, and stops only if it is
/// far too slow, because every computer is different.
pub fn speed(app: &adw::Application) {
    let mouse = &Pointer::new();
    let pad = &new_pad(app);
    tap_named(mouse, pad, "Medium");
    let at = |x, y| on_desktop(pad.upcast_ref(), (x, y));
    sketch_pad::add_lines(1000);
    settle();
    // Until all of them are painted.
    pause(1500);
    let report = |what: &str| {
        let (count, sum, most) = sketch_pad::paint_times();
        let each = sum / count.max(1);
        println!("SPEED {what}: {count} times, {each:.1?} each, at most {most:.1?}");
        each
    };
    report("first");
    draw(mouse, pad, (200.0, 100.0), (900.0, 400.0));
    let drawing = report("drawing");
    assert!(drawing < Duration::from_millis(40), "{drawing:?}");
    tap(mouse, pad, "Eraser");
    report("buttons");
    draw(mouse, pad, (300.0, 100.0), (400.0, 100.0));
    report("erasing");
    tap(mouse, pad, "Undo");
    report("undo");
    tap(mouse, pad, "Eraser");
    two_fingers(at(500.0, 250.0), at(700.0, 250.0));
    report("panning");
    let (x, y) = (600.0, 270.0);
    let near = [at(x - 50.0, y), at(x + 50.0, y)];
    let far = [at(x - 250.0, y), at(x + 250.0, y)];
    pinch([near[0], far[0]], [near[1], far[1]]);
    report("zooming in");
    settle();
    draw(mouse, pad, (200.0, 100.0), (900.0, 400.0));
    report("drawing, large");
    pinch([far[0], near[0]], [far[1], near[1]]);
    pinch([far[0], near[0]], [far[1], near[1]]);
    report("zooming out");
    settle();
    draw(mouse, pad, (200.0, 100.0), (900.0, 400.0));
    let small = report("drawing, small");
    assert!(small < Duration::from_millis(40), "{small:?}");
    desktop_picture("zoom-many-lines.png");
}
