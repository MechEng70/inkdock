// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sketch pad with a real mouse and a finger.

use std::path::Path;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use ink_core::Rect;
use sign_app::{
    app::sign_windows,
    shell,
    sketch_pad::{self, Format, PAD_MIN, PAD_SIZE},
};

use super::{
    boxes::{
        PER_MM, TOOLBAR, desktop_picture, drag, finger, first_window, monitor, near, open_box,
        place_of, probe, two_fingers,
    },
    pointer::Pointer,
    settle,
    signing::{button, middle_of, on_desktop, press},
    wait,
};

pub fn pads(app: &adw::Application) -> Vec<adw::Window> {
    app.windows()
        .into_iter()
        .filter(sketch_pad::is_pad)
        .filter_map(|w| w.downcast().ok())
        .collect()
}

pub fn open_pad(app: &adw::Application) -> adw::Window {
    app.activate_action("sketch", None);
    wait("sketch pad", || !pads(app).is_empty());
    settle();
    pads(app).remove(0)
}

pub fn lines() -> usize {
    sketch_pad::line_count().expect("no sketch pad")
}

/// One line in the pad, in the window's own coordinates.
pub fn draw(mouse: &Pointer, pad: &adw::Window, from: (f64, f64), to: (f64, f64)) {
    mouse.drag(&[
        on_desktop(pad.upcast_ref(), from),
        on_desktop(pad.upcast_ref(), to),
    ]);
}

pub fn tap(mouse: &Pointer, pad: &adw::Window, label: &str) {
    press(mouse, pad.upcast_ref(), label);
}

/// Presses a button that has a name instead of a label.
pub fn tap_named(mouse: &Pointer, pad: &adw::Window, name: &str) {
    let mut all = Vec::new();
    super::buttons(pad.upcast_ref(), &mut all);
    let b = all.iter().find(|b| b.widget_name() == name).unwrap();
    let (x, y) = on_desktop(pad.upcast_ref(), middle_of(b, pad));
    mouse.click(x, y);
}

/// The picture on the clipboard: its size and a pixel's red, green, blue, alpha.
pub fn clipboard_picture() -> (gdk::Texture, Vec<u8>) {
    let clipboard = gdk::Display::default().unwrap().clipboard();
    assert_eq!(clipboard.formats().mime_types(), ["image/png"]);
    let texture = glib::MainContext::default()
        .block_on(clipboard.read_texture_future())
        .unwrap()
        .unwrap();
    let mut download = gdk::TextureDownloader::new(&texture);
    download.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, _) = download.download_bytes();
    (texture, bytes.to_vec())
}

fn assert_all_reachable(pad: &adw::Window) {
    let mut all = Vec::new();
    super::buttons(pad.upcast_ref(), &mut all);
    let all: Vec<_> = all
        .iter()
        // The one that closes a message is not ours.
        .filter(|b| b.is_mapped() && !b.has_css_class("circular"))
        .collect();
    let has_lower = std::env::var("INKDOCK_TEST_LOWER_SCREEN").as_deref() == Ok("Meta-1");
    assert_eq!(all.len(), if has_lower { 22 } else { 21 });
    for b in all {
        let r = b.compute_bounds(pad).unwrap();
        let what = format!("{:?} {} {r:?}", b.label(), b.widget_name());
        assert!(r.x() >= 0.0 && r.y() >= 0.0, "{what}");
        assert!(r.x() + r.width() <= pad.width() as f32, "{what}");
        assert!(r.y() + r.height() <= pad.height() as f32, "{what}");
        assert!(r.height() >= 40.0 && r.width() >= 54.0, "{what}");
    }
}

pub fn flow(app: &adw::Application, dir: &Path) {
    let mouse = Pointer::new();
    let pad = open_pad(app);
    assert!(sign_windows(app).is_empty(), "a sketch needs no PDF");
    let first = place_of(pad.upcast_ref());
    assert_eq!(first.x, TOOLBAR);
    assert!(near(first.width, PAD_SIZE.0 * PER_MM), "{first:?}");
    assert!(near(first.height, PAD_SIZE.1 * PER_MM), "{first:?}");
    assert_all_reachable(&pad);
    for label in ["Send", "Save PNG", "Save SVG", "Undo", "Redo", "Clear"] {
        assert!(!button(&pad, label).is_sensitive(), "{label} without ink");
    }
    app.activate_action("sketch", None);
    settle();
    assert_eq!(pads(app).len(), 1, "one at a time");

    drawing(&mouse, &pad);
    sending(&mouse, &pad);
    saving(&mouse, &pad, dir);
    resizing(&mouse, app, &pad);
    closing(&mouse, app);
}

fn drawing(mouse: &Pointer, pad: &adw::Window) {
    draw(mouse, pad, (150.0, 120.0), (500.0, 120.0));
    tap_named(mouse, pad, "Red");
    tap_named(mouse, pad, "Thick");
    draw(mouse, pad, (150.0, 220.0), (500.0, 220.0));
    tap_named(mouse, pad, "Blue");
    draw(mouse, pad, (150.0, 320.0), (500.0, 320.0));
    assert_eq!(lines(), 3);
    desktop_picture("sketch-pad.png");
    // One sweep takes whole lines, and is one step.
    tap(mouse, pad, "Eraser");
    draw(mouse, pad, (300.0, 80.0), (300.0, 260.0));
    assert_eq!(lines(), 1);
    tap(mouse, pad, "Undo");
    assert_eq!(lines(), 3);
    tap(mouse, pad, "Redo");
    assert_eq!(lines(), 1);
    tap(mouse, pad, "Undo");
    tap(mouse, pad, "Clear");
    assert_eq!(lines(), 0);
    tap(mouse, pad, "Undo");
    assert_eq!(lines(), 3);
    // Choosing a color goes back to drawing.
    tap_named(mouse, pad, "Green");
    draw(mouse, pad, (600.0, 120.0), (600.0, 320.0));
    assert_eq!(lines(), 4);
    tap(mouse, pad, "Undo");
    // While the pen is checked, nothing is drawn.
    tap(mouse, pad, "Check pen");
    desktop_picture("sketch-pen-check.png");
    draw(mouse, pad, (300.0, 420.0), (500.0, 420.0));
    tap(mouse, pad, "Check pen");
    assert_eq!(lines(), 3);
}

fn sending(mouse: &Pointer, pad: &adw::Window) {
    tap(mouse, pad, "Send");
    let (picture, pixels) = clipboard_picture();
    // As many pixels as the screen has, so it is as large as it was drawn.
    tap_named(mouse, pad, "High resolution");
    tap(mouse, pad, "Send");
    let fine = clipboard_picture().0;
    tap_named(mouse, pad, "High resolution");
    // 350 long and 200 high on a screen with 6 pixels in a millimetre, plus the
    // width of the lines and 3 mm on each side.
    for (picture, per_mm) in [(&picture, PER_MM), (&fine, 300.0 / 25.4)] {
        let mm = |v: i32| f64::from(v) / per_mm;
        let (w, h) = (mm(picture.width()), mm(picture.height()));
        assert!(
            (64.0..70.0).contains(&w) && (39.0..44.0).contains(&h),
            "{w} {h}"
        );
    }
    assert_eq!(pixels[..4], [255; 4]);
    desktop_picture("sketch-sent.png");
    tap(mouse, pad, "Transparent");
    tap(mouse, pad, "Send");
    assert_eq!(clipboard_picture().1[3], 0);
    tap(mouse, pad, "Transparent");
    // Sent, so there is nothing to ask.
    assert!(!sketch_pad::is_unkept());
}

/// Answers the question with a real press.
fn answer(mouse: &Pointer, pad: &adw::Window, label: &str) {
    let dialog = pad.visible_dialog().expect("no question");
    let spot = middle_of(&button(&dialog, label), pad);
    let (x, y) = on_desktop(pad.upcast_ref(), spot);
    mouse.click(x, y);
    wait("answered", || pad.visible_dialog().is_none());
    settle();
}

fn saving(mouse: &Pointer, pad: &adw::Window, dir: &Path) {
    draw(mouse, pad, (600.0, 120.0), (600.0, 320.0));
    assert!(sketch_pad::is_unkept());
    // Without an ending: the dialog has not seen the whole name.
    let (typed, real) = (dir.join("plan"), dir.join("plan.png"));
    std::fs::write(&real, "mine").unwrap();
    sketch_pad::save_to(&typed, Format::Png);
    settle();
    answer(mouse, pad, "Cancel");
    assert_eq!(std::fs::read(&real).unwrap(), b"mine");
    assert!(sketch_pad::is_unkept());
    sketch_pad::save_to(&typed, Format::Png);
    settle();
    desktop_picture("sketch-replace.png");
    answer(mouse, pad, "Replace");
    assert!(std::fs::read(&real).unwrap().starts_with(b"\x89PNG"));
    // For tests/manual/paste-size.sh.
    if let Some(folder) = std::env::var_os("INKDOCK_UI_SHOTS") {
        std::fs::copy(&real, Path::new(&folder).join("sketch-itself.png")).unwrap();
    }
    assert!(!sketch_pad::is_unkept());
    sketch_pad::save_to(&dir.join("plan.svg"), Format::Png);
    let svg = std::fs::read_to_string(dir.join("plan.svg")).unwrap();
    assert_eq!(svg.matches("<path").count(), 4);
}

fn resizing(mouse: &Pointer, app: &adw::Application, pad: &adw::Window) {
    let window: &gtk::Window = pad.upcast_ref();
    let far = f64::from(pad.width()) - 330.0;
    draw(mouse, pad, (far - 60.0, 200.0), (far, 200.0));
    let before = lines();
    tap(mouse, pad, "Send");
    let sent = clipboard_picture().0;
    // As small as it goes, also smaller than the ink. All of it is still there.
    let (_, small) = drag(mouse, window, true, "w-resize", (900.0, 0.0));
    assert!(near(small.width, PAD_MIN.0 * PER_MM), "{small:?}");
    let (_, low) = drag(mouse, window, true, "n-resize", (0.0, 200.0));
    assert!(near(low.height, PAD_MIN.1 * PER_MM), "{low:?}");
    assert_all_reachable(pad);
    desktop_picture("sketch-small.png");
    assert_eq!(lines(), before);
    tap(mouse, pad, "Send");
    let again = clipboard_picture().0;
    assert_eq!(
        (again.width(), again.height()),
        (sent.width(), sent.height())
    );
    // A new pad opens in the same place.
    tap(mouse, pad, "Clear");
    let (_, last) = drag(mouse, window, false, "move", (-300.0, 10.0));
    assert!(near(last.width, PAD_MIN.0 * PER_MM), "{last:?}");
    assert_all_reachable(pad);
    tap(mouse, pad, "Close");
    wait("closed", || pads(app).is_empty());
    let pad = open_pad(app);
    let again = place_of(pad.upcast_ref());
    for (a, b) in [
        (again.x, last.x),
        (again.y, last.y),
        (again.width, last.width),
        (again.height, last.height),
    ] {
        assert!((a - b).abs() <= 1, "{again:?} is not {last:?}");
    }
    tap(mouse, &pad, "Reset size");
    wait("usual size", || place_of(pad.upcast_ref()).x == TOOLBAR);
}

fn closing(mouse: &Pointer, app: &adw::Application) {
    let pad = pads(app).remove(0);
    draw(mouse, &pad, (150.0, 120.0), (500.0, 120.0));
    tap(mouse, &pad, "Close");
    settle();
    desktop_picture("sketch-close.png");
    answer(mouse, &pad, "Cancel");
    assert_eq!(lines(), 1);
    tap(mouse, &pad, "Close");
    settle();
    let dialog = pad.visible_dialog().unwrap();
    let spot = middle_of(&button(&dialog, "Close"), &pad);
    let (x, y) = on_desktop(pad.upcast_ref(), spot);
    mouse.click(x, y);
    wait("closed", || pads(app).is_empty());
}

/// Where the ink is on the desktop.
fn ink_at(pad: &adw::Window) -> Rect {
    let p = place_of(pad.upcast_ref());
    let ink = sketch_pad::ink_in_window().expect("no ink");
    let (x, y) = (f64::from(p.x), f64::from(p.y));
    Rect {
        x0: ink.x0 + x,
        y0: ink.y0 + y,
        x1: ink.x1 + x,
        y1: ink.y1 + y,
    }
}

fn moved(a: &Rect, b: &Rect) -> (f64, f64) {
    assert!((a.width() - b.width()).abs() < 1.0, "{a:?} {b:?}");
    (b.x0 - a.x0, b.y0 - a.y0)
}

fn assert_moved(what: &str, a: &Rect, b: &Rect, by: (f64, f64), about: f64) {
    let (x, y) = moved(a, b);
    assert!(
        (x - by.0).abs() <= about && (y - by.1).abs() <= about,
        "{what}: moved by {x} {y}, not {by:?}"
    );
}

/// Resizing never moves the ink on the screen. Panning and Center do.
pub fn view(app: &adw::Application) {
    let mouse = Pointer::new();
    let pad = open_pad(app);
    let window: &gtk::Window = pad.upcast_ref();
    drag(&mouse, window, false, "nw-resize", (100.0, 20.0));
    drag(&mouse, window, false, "se-resize", (-100.0, -10.0));
    draw(&mouse, &pad, (150.0, 130.0), (650.0, 280.0));
    let start = ink_at(&pad);
    let size = place_of(window);
    for (name, dx, dy) in [
        ("nw-resize", 1.0, 1.0),
        ("n-resize", 0.0, 1.0),
        ("ne-resize", -1.0, 1.0),
        ("e-resize", -1.0, 0.0),
        ("se-resize", -1.0, -1.0),
        ("s-resize", 0.0, -1.0),
        ("sw-resize", 1.0, -1.0),
        ("w-resize", 1.0, 0.0),
    ] {
        // Far more than there is, so it stops at its smallest size.
        let by = (dx * 1500.0, dy * 300.0);
        let (_, small) = drag(&mouse, window, true, name, by);
        println!("{name} {small:?} {:?}", ink_at(&pad));
        assert_moved(name, &start, &ink_at(&pad), (0.0, 0.0), 1.0);
        let by = (
            f64::from(small.width - size.width) * dx.abs() * dx.signum(),
            f64::from(small.height - size.height) * dy.abs() * dy.signum(),
        );
        drag(&mouse, window, true, name, by);
        assert_moved(name, &start, &ink_at(&pad), (0.0, 0.0), 1.0);
    }
    for (name, dx) in [("nw-resize", 90.0), ("e-resize", -90.0)] {
        drag(&mouse, window, false, name, (dx, 0.0));
        assert_moved(name, &start, &ink_at(&pad), (0.0, 0.0), 1.0);
        drag(&mouse, window, false, name, (-dx, 0.0));
        assert_moved(name, &start, &ink_at(&pad), (0.0, 0.0), 1.0);
    }
}

/// Panning, Center and the dock.
pub fn pan(app: &adw::Application) {
    let mouse = Pointer::new();
    let pad = open_pad(app);
    // It is moved to its place after it opens. Drawing sooner misses it.
    place_of(pad.upcast_ref());
    let window: &gtk::Window = pad.upcast_ref();
    draw(&mouse, &pad, (150.0, 130.0), (650.0, 280.0));
    let start = ink_at(&pad);
    drag(&mouse, window, true, "w-resize", (700.0, 0.0));
    assert_moved("small", &start, &ink_at(&pad), (0.0, 0.0), 1.0);
    desktop_picture("sketch-smaller-than-ink.png");
    drag(&mouse, window, true, "w-resize", (-700.0, 0.0));
    assert_moved("back", &start, &ink_at(&pad), (0.0, 0.0), 1.0);
    // Pulled over the toolbar, it ends beside it.
    drag(&mouse, window, true, "w-resize", (60.0, 0.0));
    drag(&mouse, window, true, "w-resize", (-150.0, 0.0));
    wait("beside the toolbar", || place_of(window).x == TOOLBAR);
    assert_moved("toolbar", &start, &ink_at(&pad), (0.0, 0.0), 1.0);
    panning(&mouse, &pad);
    above_dock(&mouse, app, &pad);
}

fn panning(mouse: &Pointer, pad: &adw::Window) {
    let at = |x, y| on_desktop(pad.upcast_ref(), (x, y));
    tap(mouse, pad, "Send");
    let sent = clipboard_picture().1;
    let start = ink_at(pad);
    // One finger does nothing, two pan, and neither leaves ink.
    finger(at(300.0, 200.0), at(500.0, 250.0));
    assert_moved("one finger", &start, &ink_at(pad), (0.0, 0.0), 0.5);
    two_fingers(at(300.0, 200.0), at(500.0, 250.0));
    let two = ink_at(pad);
    let (x, y) = moved(&start, &two);
    assert!((150.0..=200.0).contains(&x), "two fingers: {x}");
    assert!((35.0..=50.0).contains(&y), "two fingers: {y}");
    // With the button: mouse and one finger, every way.
    tap(mouse, pad, "Pan");
    for (dx, dy) in [(100.0, 0.0), (-100.0, 0.0), (0.0, 60.0), (0.0, -60.0)] {
        let before = ink_at(pad);
        mouse.drag(&[at(400.0, 200.0), at(400.0 + dx, 200.0 + dy)]);
        settle();
        assert_moved("mouse", &before, &ink_at(pad), (dx, dy), 3.0);
    }
    let before = ink_at(pad);
    finger(at(600.0, 200.0), at(200.0, 200.0));
    let (x, _) = moved(&before, &ink_at(pad));
    assert!((-400.0..=-300.0).contains(&x), "finger: {x}");
    mouse.drag(&[at(600.0, 200.0), at(100.0, 200.0)]);
    mouse.drag(&[at(600.0, 200.0), at(100.0, 200.0)]);
    settle();
    desktop_picture("sketch-ink-out-of-view.png");
    assert_eq!(lines(), 1);
    // Out of view, and still sent whole.
    tap(mouse, pad, "Send");
    assert!(clipboard_picture().1 == sent, "another picture");
    tap(mouse, pad, "Center");
    let ink = sketch_pad::ink_in_window().unwrap();
    assert_moved(
        "size",
        &start,
        &ink_at(pad),
        moved(&start, &ink_at(pad)),
        0.1,
    );
    assert!(ink.x0 > 0.0 && ink.x1 < f64::from(pad.width()), "{ink:?}");
    desktop_picture("sketch-centered.png");
    // Undo is about lines, not about the view.
    let centered = ink_at(pad);
    tap(mouse, pad, "Undo");
    assert_eq!(lines(), 0);
    assert!(!button(pad, "Center").is_sensitive());
    tap(mouse, pad, "Redo");
    assert_moved("undo", &centered, &ink_at(pad), (0.0, 0.0), 0.5);
    // A color goes back to drawing, under the mouse.
    tap_named(mouse, pad, "Blue");
    draw(mouse, pad, (300.0, 150.0), (400.0, 150.0));
    assert_eq!(lines(), 2);
}

/// A dock covers the bottom of the screen without reserving space.
fn above_dock(mouse: &Pointer, app: &adw::Application, pad: &adw::Window) {
    const DOCK: i32 = 70;
    let window: &gtk::Window = pad.upcast_ref();
    let is_free = |w: &gtk::Window| {
        let p = place_of(w);
        p.y >= 0 && p.y + p.height <= 576 - DOCK
    };
    probe("Dock", Some((DOCK,).to_variant()));
    tap(mouse, pad, "Reset size");
    wait("above the dock, reset", || is_free(window));
    // Dragged under it, only that part goes, and the ink stays.
    let start = ink_at(pad);
    drag(mouse, window, true, "s-resize", (0.0, 300.0));
    wait("above the dock, dragged", || is_free(window));
    assert_moved("dock", &start, &ink_at(pad), (0.0, 0.0), 1.0);
    settle();
    desktop_picture("sketch-above-dock.png");
    assert_all_reachable(pad);
    drag(mouse, window, true, "s-resize", (0.0, -30.0));
    tap(mouse, pad, "Send");
    tap(mouse, pad, "Close");
    wait("closed", || pads(app).is_empty());
    let pad = open_pad(app);
    wait("above the dock, opened", || is_free(pad.upcast_ref()));
}

/// PDF windows and the signing box, while a sketch pad is open.
pub fn beside_signing(app: &adw::Application, dir: &Path) {
    let mouse = Pointer::new();
    let pad = open_pad(app);
    // It is moved to its place after it opens. Drawing sooner misses it.
    place_of(pad.upcast_ref());
    draw(&mouse, &pad, (150.0, 120.0), (500.0, 120.0));
    // Starting InkDock opens its own window, not the sketch.
    app.activate();
    wait("InkDock's window", || sign_windows(app).len() == 1);
    let window = first_window(app, dir);
    assert_eq!(sign_windows(app).len(), 1);
    let sign = open_box(&window);
    let at = place_of(&sign);
    // A click on the sketch does not bring it over the signing box.
    mouse.click(230.0, super::signing::LOWER_TOP + 560.0);
    let stack: (Vec<String>,) = probe("Stack", None).get().unwrap();
    let place = |t: glib::GString| stack.0.iter().position(|s| *s == t).unwrap();
    assert!(
        place(sign.title().unwrap()) > place(pad.title().unwrap()),
        "{stack:?}"
    );
    desktop_picture("sketch-and-signing.png");
    super::signing::scribble(&mouse, &sign);
    press(&mouse, &sign, "Accept");
    assert_eq!(window.editor().items().len(), 1);
    assert_eq!(lines(), 1, "signing left ink on the sketch");
    assert!(at.width > 0);
}

/// The lower screen is off or missing.
pub fn on_main_screen(app: &adw::Application) {
    let mouse = Pointer::new();
    let pad = open_pad(app);
    let title = pad.title().unwrap();
    wait("on the main screen", || {
        settle();
        shell::where_is(&title)
            .is_some_and(|(screen, p)| screen == "Meta-0" && near(p.height, PAD_SIZE.1 * PER_MM))
    });
    assert_all_reachable(&pad);
    draw(&mouse, &pad, (150.0, 120.0), (300.0, 120.0));
    assert_eq!(lines(), 1);
    desktop_picture("sketch-screen-off.png");
}

pub fn without_extension(app: &adw::Application) {
    assert!(!shell::is_available());
    let pad = open_pad(app);
    wait("at its size", || {
        !pad.is_fullscreen() && near(pad.width(), PAD_SIZE.0 * PER_MM)
    });
    settle();
    assert_eq!(monitor(&pad).connector().as_deref(), Some("Meta-1"));
    assert!(gio::Application::default().is_some());
}
