// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The sketch pad with a real mouse and a finger.

use std::path::Path;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use ink_core::{Rect, sketch::Color};
use sign_app::{
    app::sign_windows,
    shell,
    sketch_pad::{self, Format, PAD_MIN, PAD_SIZE},
};

use super::{
    boxes::{
        PER_MM, TOOLBAR, desktop_picture, drag, finger, first_window, monitor, near, open_box,
        pause, place_of, probe, two_fingers,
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

/// Presses one of the tools behind More.
pub fn tap_extra(mouse: &Pointer, pad: &adw::Window, label: &str) {
    tap(mouse, pad, "More");
    assert!(button(pad, label).is_mapped(), "{label}");
    tap(mouse, pad, label);
    assert!(!button(pad, label).is_mapped(), "{label}");
}

/// Presses a button that has a name instead of a label.
pub fn tap_named(mouse: &Pointer, pad: &adw::Window, name: &str) {
    let (x, y) = on_desktop(pad.upcast_ref(), middle_of(&named(pad, name), pad));
    mouse.click(x, y);
}

fn named(pad: &adw::Window, name: &str) -> gtk::Button {
    let mut all = Vec::new();
    super::buttons(pad.upcast_ref(), &mut all);
    all.into_iter().find(|b| b.widget_name() == name).unwrap()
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
    assert_eq!(all.len(), if has_lower { 33 } else { 32 });
    for b in all {
        let r = b.compute_bounds(pad).unwrap();
        let what = format!("{:?} {} {r:?}", b.label(), b.widget_name());
        assert!(r.x() >= 0.0 && r.y() >= 0.0, "{what}");
        assert!(r.x() + r.width() <= pad.width() as f32, "{what}");
        assert!(r.y() + r.height() <= pad.height() as f32, "{what}");
        assert!(r.height() >= 40.0 && r.width() >= 54.0, "{what}");
    }
}

/// The tools behind More, also in the smallest pad. A touch on the paper closes
/// them and leaves no ink.
fn extra_reachable(mouse: &Pointer, pad: &adw::Window) {
    let before = lines();
    tap(mouse, pad, "More");
    desktop_picture("sketch-extra-tools.png");
    let mut left = 0.0;
    for label in ["Check pen", "Reset size"] {
        let b = button(pad, label);
        assert!(b.is_mapped(), "{label}");
        let r = b.compute_bounds(pad).unwrap();
        assert!(r.height() >= 54.0 && r.width() >= 54.0, "{label} {r:?}");
        assert!(r.x() > left && r.x() + r.width() < pad.width() as f32);
        left = r.x();
    }
    draw(mouse, pad, (80.0, 200.0), (180.0, 260.0));
    assert!(!button(pad, "Check pen").is_mapped());
    assert_eq!(lines(), before, "closing it left ink");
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
    for label in ["Copy", "Save PNG", "Save SVG", "Undo", "Redo", "Clear"] {
        assert!(!button(&pad, label).is_sensitive(), "{label} without ink");
    }
    app.activate_action("sketch", None);
    settle();
    assert_eq!(pads(app).len(), 1, "one at a time");

    drawing(&mouse, &pad);
    copying(&mouse, &pad);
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
    tap_extra(mouse, pad, "Check pen");
    desktop_picture("sketch-pen-check.png");
    draw(mouse, pad, (300.0, 420.0), (500.0, 420.0));
    tap(mouse, pad, "More");
    assert_eq!(lines(), 3);
}

fn copying(mouse: &Pointer, pad: &adw::Window) {
    tap(mouse, pad, "Copy");
    let (picture, pixels) = clipboard_picture();
    // As many pixels as the screen has, so it is as large as it was drawn.
    tap_named(mouse, pad, "High resolution");
    tap(mouse, pad, "Copy");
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
    assert!(says(pad, "Copied. Paste it with Ctrl+V."));
    assert!(says(pad, "to clipboard"));
    assert_eq!(pixels[..4], [255; 4]);
    desktop_picture("sketch-copied.png");
    tap(mouse, pad, "Transparent");
    tap(mouse, pad, "Copy");
    assert_eq!(clipboard_picture().1[3], 0);
    tap(mouse, pad, "Transparent");
    // Copied, so there is nothing to ask.
    assert!(!sketch_pad::is_unkept());
}

/// Whether these words are in the window.
pub fn says(root: &impl IsA<gtk::Widget>, words: &str) -> bool {
    let root: &gtk::Widget = root.upcast_ref();
    let label = root.downcast_ref::<gtk::Label>();
    if label.is_some_and(|l| l.is_mapped() && l.text() == words) {
        return true;
    }
    let mut child = root.first_child();
    while let Some(w) = child {
        if says(&w, words) {
            return true;
        }
        child = w.next_sibling();
    }
    false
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
    tap(mouse, pad, "Copy");
    let sent = clipboard_picture().0;
    // As small as it goes, also smaller than the ink. All of it is still there.
    let (_, small) = drag(mouse, window, true, "w-resize", (900.0, 0.0));
    assert!(near(small.width, PAD_MIN.0 * PER_MM), "{small:?}");
    let (_, low) = drag(mouse, window, true, "n-resize", (0.0, 200.0));
    assert!(near(low.height, PAD_MIN.1 * PER_MM), "{low:?}");
    assert_all_reachable(pad);
    desktop_picture("sketch-small.png");
    extra_reachable(mouse, pad);
    assert_eq!(lines(), before);
    tap(mouse, pad, "Copy");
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
    tap_extra(mouse, &pad, "Reset size");
    wait("usual size", || place_of(pad.upcast_ref()).x == TOOLBAR);
}

fn closing(mouse: &Pointer, app: &adw::Application) {
    let pad = pads(app).remove(0);
    draw(mouse, &pad, (150.0, 120.0), (500.0, 120.0));
    tap(mouse, &pad, "Close");
    settle();
    desktop_picture("sketch-close.png");
    let question = pad.visible_dialog().expect("no question");
    assert!(says(&question, "It was not copied or saved."));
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

/// A part of the window, by its name.
fn area(root: &impl IsA<gtk::Widget>, name: &str) -> Option<gtk::Widget> {
    let root: &gtk::Widget = root.upcast_ref();
    if root.widget_name() == name {
        return Some(root.clone());
    }
    let mut child = root.first_child();
    while let Some(w) = child {
        if let Some(found) = area(&w, name) {
            return Some(found);
        }
        child = w.next_sibling();
    }
    None
}

/// A spot in an area on the desktop. `x` and `y` are shares of its size.
fn spot_in(pad: &adw::Window, name: &str, x: f32, y: f32) -> (f64, f64) {
    let b = area(pad, name).unwrap().compute_bounds(pad).unwrap();
    let at = (b.x() + b.width() * x, b.y() + b.height() * y);
    on_desktop(pad.upcast_ref(), (at.0.into(), at.1.into()))
}

fn is_picking(pad: &adw::Window) -> bool {
    area(pad, "color-field").unwrap().is_mapped()
}

/// The color of the only line, as it was copied.
fn copied_color(mouse: &Pointer, pad: &adw::Window) -> Color {
    tap(mouse, pad, "Copy");
    let (picture, pixels) = clipboard_picture();
    let (w, h) = (picture.width() as usize, picture.height() as usize);
    let at = (h / 2 * w + w / 2) * 4;
    Color(pixels[at], pixels[at + 1], pixels[at + 2])
}

/// Where the last colors are kept.
fn kept_colors() -> String {
    let file = glib::user_config_dir().join("inkdock/sketch-colors.ini");
    std::fs::read_to_string(file).unwrap_or_default()
}

/// Custom colors, with mouse and finger, on both screens.
pub fn colors(app: &adw::Application, dir: &Path) {
    let mouse = Pointer::new();
    let pad = open_pad(app);
    place_of(pad.upcast_ref());
    tap_named(&mouse, &pad, "Thick");
    draw(&mouse, &pad, (150.0, 120.0), (500.0, 120.0));
    let ink = ink_at(&pad);

    // Programs miss the first key of a keyboard that has only just come.
    probe("Key", Some(("Shift_L",).to_variant()));
    settle();
    // Cancel, Escape and a touch on the paper change nothing.
    let black = sketch_pad::color();
    for how in ["cancel", "escape", "paper"] {
        tap_named(&mouse, &pad, "Add color");
        assert!(is_picking(&pad), "{how}");
        mouse.drag(&[
            spot_in(&pad, "color-field", 0.5, 0.5),
            spot_in(&pad, "color-field", 0.9, 0.1),
        ]);
        match how {
            "cancel" => tap(&mouse, &pad, "Cancel"),
            "escape" => {
                probe("Key", Some(("Escape",).to_variant()));
                settle();
            }
            _ => draw(&mouse, &pad, (200.0, 300.0), (400.0, 300.0)),
        }
        assert!(!is_picking(&pad), "{how}");
        assert_eq!((sketch_pad::color(), lines()), (black, 1), "{how}");
        assert_moved(how, &ink, &ink_at(&pad), (0.0, 0.0), 0.5);
    }
    assert_eq!(kept_colors(), "");

    let mut colors = Vec::new();
    for (i, x) in [0.1, 0.3, 0.5, 0.7, 0.9].into_iter().enumerate() {
        tap_named(&mouse, &pad, "Add color");
        let hue = spot_in(&pad, "color-hue", x, 0.5);
        let field = spot_in(&pad, "color-field", 0.95, 0.1);
        if i % 2 == 0 {
            mouse.click(hue.0, hue.1);
            mouse.click(field.0, field.1);
        } else {
            finger(spot_in(&pad, "color-hue", 0.02, 0.5), hue);
            finger(spot_in(&pad, "color-field", 0.2, 0.9), field);
        }
        if i == 4 {
            desktop_picture("color-picker.png");
        }
        tap(&mouse, &pad, "Add");
        assert!(!is_picking(&pad));
        let color = sketch_pad::color().unwrap();
        assert!(!colors.contains(&color), "{color:?} twice");
        colors.push(color);
        if i % 2 == 0 {
            // One line is one step.
            draw(&mouse, &pad, (150.0, 250.0), (500.0, 250.0));
            assert_eq!(lines(), 2);
            tap(&mouse, &pad, "Undo");
            assert_eq!(lines(), 1);
        }
    }
    // Using one again moves none, and none has dropped out.
    tap_named(&mouse, &pad, "Custom color 2");
    assert_eq!(sketch_pad::color(), Some(colors[1]));
    assert!(
        kept_colors().contains(&in_file(&colors)),
        "{}",
        kept_colors()
    );
    draw(&mouse, &pad, (150.0, 250.0), (500.0, 250.0));
    desktop_picture("sketch-custom-color.png");
    tap(&mouse, &pad, "Clear");

    // Exactly the same color in all three.
    draw(&mouse, &pad, (150.0, 250.0), (500.0, 250.0));
    let Color(r, g, b) = colors[1];
    assert_eq!(copied_color(&mouse, &pad), colors[1]);
    let hex = format!("#{r:02x}{g:02x}{b:02x}");
    sketch_pad::save_to(&dir.join("color.svg"), Format::Svg);
    let svg = std::fs::read_to_string(dir.join("color.svg")).unwrap();
    assert!(svg.contains(&hex), "{hex} is not in the drawing");
    let png = dir.join("color.png");
    sketch_pad::save_to(&png, Format::Png);
    let picture = gdk::Texture::from_filename(&png).unwrap();
    let mut download = gdk::TextureDownloader::new(&picture);
    download.set_format(gdk::MemoryFormat::R8g8b8a8);
    let (bytes, stride) = download.download_bytes();
    let at = picture.height() as usize / 2 * stride + picture.width() as usize / 2 * 4;
    assert_eq!(bytes[at..at + 4], [r, g, b, 255]);
}

/// The picker opens while something else is still held on the paper.
pub fn colors_while_held(app: &adw::Application) {
    let mouse = &Pointer::new();
    let pad = &open_pad(app);
    place_of(pad.upcast_ref());
    let at = |x, y| on_desktop(pad.upcast_ref(), (x, y));
    let touch = |what: &str, (x, y): (f64, f64)| {
        probe("Touch", Some((what, x, y).to_variant()));
        settle();
    };
    tap_named(mouse, pad, "Thick");
    draw(mouse, pad, (150.0, 120.0), (500.0, 120.0));

    // A finger that is lifted while the picker is open is forgotten.
    touch("down", at(300.0, 250.0));
    tap_named(mouse, pad, "Add color");
    assert!(is_picking(pad));
    // The buttons below it cannot be reached with the keyboard either.
    assert!(!button(pad, "Clear").is_sensitive());
    touch("up", (0.0, 0.0));
    tap(mouse, pad, "Cancel");
    assert!(button(pad, "Clear").is_sensitive());
    let before = ink_at(pad);
    two_fingers(at(300.0, 200.0), at(500.0, 200.0));
    let (x, _) = moved(&before, &ink_at(pad));
    assert!((150.0..=200.0).contains(&x), "two fingers: {x}");

    // A line ends when the picker opens, and does not go on after it.
    let from = at(200.0, 300.0);
    mouse.go(from.0, from.1);
    mouse.button(true);
    let to = at(400.0, 300.0);
    mouse.go(to.0, to.1);
    settle();
    assert_eq!(lines(), 1, "still drawing");
    let more = on_desktop(pad.upcast_ref(), middle_of(&named(pad, "Add color"), pad));
    finger(more, more);
    assert!(is_picking(pad));
    assert_eq!(lines(), 2, "the line has ended");
    mouse.button(false);
    let cancel = on_desktop(pad.upcast_ref(), middle_of(&button(pad, "Cancel"), pad));
    finger(cancel, cancel);
    assert!(!is_picking(pad));
    let ink = ink_at(pad);
    let far = at(600.0, 420.0);
    mouse.go(far.0, far.1);
    settle();
    assert_moved("hovering", &ink, &ink_at(pad), (0.0, 0.0), 0.5);
    let size = |r: &Rect| (r.x1 - r.x0, r.y1 - r.y0);
    assert_eq!(size(&ink), size(&ink_at(pad)));
    tap(mouse, pad, "Undo");
    assert_eq!(lines(), 1);
}

/// Colors as they are kept.
fn in_file(colors: &[Color]) -> String {
    let texts: Vec<_> = colors
        .iter()
        .map(|Color(r, g, b)| format!("#{r:02x}{g:02x}{b:02x}"))
        .collect();
    format!("recent={}", texts.join(";"))
}

/// The color file, as Markup or an older InkDock writes it.
fn keep_colors(colors: &[Color]) {
    let folder = glib::user_config_dir().join("inkdock");
    std::fs::create_dir_all(&folder).unwrap();
    let text = format!("[colors]\n{}\n", in_file(colors));
    let new = folder.join("from-markup");
    std::fs::write(&new, text).unwrap();
    std::fs::rename(new, folder.join("sketch-colors.ini")).unwrap();
}

const fn grey(n: u8) -> Color {
    Color(n, n, n)
}

/// The colors from before an update, by finger, and on the other screen.
pub fn colors_from_before(app: &adw::Application) {
    let mouse = &Pointer::new();
    let four = [
        Color(0xe8, 0x0b, 0x91),
        Color(0x3a, 0x0b, 0xe8),
        Color(0x0b, 0xe8, 0xe8),
        Color(0xff, 0xff, 0xff),
    ];
    keep_colors(&four);
    let pad = open_pad(app);
    place_of(pad.upcast_ref());
    let before = kept_colors();
    desktop_picture("sketch-four-colors.png");
    // The third one, by finger. It stays the third.
    let third = named(&pad, "Custom color 3");
    let at = on_desktop(pad.upcast_ref(), middle_of(&third, &pad));
    finger(at, at);
    assert_eq!(sketch_pad::color(), Some(four[2]));
    draw(mouse, &pad, (150.0, 120.0), (500.0, 120.0));
    tap_named(mouse, &pad, "Add color");
    // Open while it goes to the other screen, with the sketch.
    tap(mouse, &pad, "Main screen");
    let title = pad.title().unwrap();
    wait("on the main screen", || {
        settle();
        shell::where_is(&title).is_some_and(|(screen, _)| screen == "Meta-0")
    });
    settle();
    assert!(is_picking(&pad));
    desktop_picture("color-picker-main.png");
    tap(mouse, &pad, "Cancel");
    tap_named(mouse, &pad, "Custom color 2");
    assert_eq!(sketch_pad::color(), Some(four[1]));
    assert_eq!(lines(), 1, "the sketch is still there");
    assert_eq!(copied_color(mouse, &pad), four[2]);
    tap_named(mouse, &pad, "Red");
    assert_eq!(kept_colors(), before, "using colors changes nothing");
    assert_eq!(before.matches('#').count(), 4);
}

/// Whether what a held color opens is there.
fn is_menu(pad: &adw::Window) -> bool {
    area(pad, "color-held").unwrap().is_mapped()
}

fn touch(what: &str, (x, y): (f64, f64)) {
    probe("Touch", Some((what, x, y).to_variant()));
    settle();
}

/// Holding a color, with everything that can: finger, mouse, keyboard.
pub fn colors_held(app: &adw::Application) {
    let mouse = &Pointer::new();
    let three = [grey(0x31), Color(0xe8, 0x0b, 0x91), Color(0x0b, 0x81, 0xe8)];
    keep_colors(&three);
    let pad = &open_pad(app);
    place_of(pad.upcast_ref());
    probe("Key", Some(("Shift_L",).to_variant()));
    settle();
    let first = sketch_pad::color();
    let second = named(pad, "Custom color 2");
    let at = on_desktop(pad.upcast_ref(), middle_of(&second, pad));
    let hold = |name: &str, is_down: bool| probe("Hold", Some((name, is_down).to_variant()));
    for how in ["finger", "mouse", "right button", "menu key", "Shift+F10"] {
        match how {
            "finger" => {
                touch("down", at);
                pause(200);
                assert!(!is_menu(pad), "{how}: too early");
                pause(700);
                assert!(is_menu(pad), "{how}: while it is still held");
                touch("up", at);
            }
            "mouse" => {
                mouse.go(at.0, at.1);
                mouse.button(true);
                pause(900);
                assert!(is_menu(pad), "{how}: while it is still held");
                mouse.button(false);
            }
            "right button" => mouse.right_click(at.0, at.1),
            _ => {
                second.grab_focus();
                if how == "menu key" {
                    probe("Key", Some(("Menu",).to_variant()));
                } else {
                    hold("Shift_L", true);
                    probe("Key", Some(("F10",).to_variant()));
                    hold("Shift_L", false);
                }
            }
        }
        settle();
        assert!(is_menu(pad), "{how}");
        assert_eq!(sketch_pad::color(), first, "{how}: that was no tap");
        assert!(!button(pad, "Clear").is_sensitive());
        if how == "finger" {
            desktop_picture("sketch-color-held.png");
        }
        tap(mouse, pad, "Cancel");
        assert!(!is_menu(pad), "{how}");
        if how == "menu key" || how == "Shift+F10" {
            assert!(second.has_focus(), "{how}: the keyboard goes on from there");
        }
    }
    // Escape and the paper close it as well.
    for how in ["escape", "paper"] {
        mouse.right_click(at.0, at.1);
        assert!(is_menu(pad), "{how}");
        if how == "escape" {
            probe("Key", Some(("Escape",).to_variant()));
            settle();
        } else {
            draw(mouse, pad, (200.0, 300.0), (400.0, 300.0));
        }
        assert!(!is_menu(pad), "{how}");
        assert_eq!(lines(), 0);
    }
    // Moving away.
    touch("down", at);
    touch("move", (at.0 - 70.0, at.1));
    pause(900);
    touch("up", at);
    assert!(!is_menu(pad), "a finger that left");
    mouse.go(at.0, at.1);
    mouse.button(true);
    mouse.go(at.0 - 70.0, at.1);
    pause(900);
    mouse.button(false);
    assert!(!is_menu(pad), "the mouse has left");
    assert_eq!(sketch_pad::color(), first);
    // A short one is a tap.
    touch("down", at);
    pause(200);
    touch("up", at);
    assert!(!is_menu(pad));
    assert_eq!(sketch_pad::color(), Some(three[1]));
    // A quick color cannot be changed, so holding it is a tap.
    let red = on_desktop(pad.upcast_ref(), middle_of(&named(pad, "Red"), pad));
    touch("down", red);
    pause(900);
    touch("up", red);
    assert!(!is_menu(pad));
    assert_eq!(
        sketch_pad::color(),
        Some(sketch_pad::COLORS[2].1),
        "a quick color"
    );
    assert!(kept_colors().contains(&in_file(&three)));
}

/// Changing and deleting, with Undo, while Markup does the same.
pub fn colors_changed(app: &adw::Application) {
    let mouse = &Pointer::new();
    let pink = Color(0xe8, 0x0b, 0x91);
    let mut all = [grey(0x31), pink, grey(0x33)].to_vec();
    keep_colors(&all);
    let pad = &open_pad(app);
    place_of(pad.upcast_ref());
    let is_kept = |colors: &[Color]| {
        let wanted = in_file(colors);
        kept_colors()
            .lines()
            .any(|l| l.trim_end_matches(';') == wanted)
    };
    let hold = |n: usize| {
        let place = named(pad, &format!("Custom color {n}"));
        let (x, y) = on_desktop(pad.upcast_ref(), middle_of(&place, pad));
        mouse.right_click(x, y);
        assert!(is_menu(pad), "{n}");
    };
    let shown = || {
        (1..=8)
            .filter(|n| named(pad, &format!("Custom color {n}")).get_sensitive())
            .count()
    };
    tap_named(mouse, pad, "Thick");
    tap_named(mouse, pad, "Custom color 2");
    draw(mouse, pad, (150.0, 250.0), (500.0, 250.0));

    // Changed in its place, and the pen has it. The ink does not.
    hold(2);
    tap(mouse, pad, "Change");
    assert!(is_picking(pad));
    let blue = spot_in(pad, "color-hue", 0.6, 0.5);
    mouse.click(blue.0, blue.1);
    tap(mouse, pad, "Change");
    all[1] = sketch_pad::color().unwrap();
    assert_ne!(all[1], pink);
    assert!(is_kept(&all), "{}", kept_colors());
    assert_eq!(copied_color(mouse, pad), pink);

    // To one that is there: that one is chosen, and the list stays.
    hold(3);
    keep_colors(&[all[0], all[1], all[2], pink]);
    all.push(pink);
    wait("the one of Markup", || {
        settle();
        shown() == 4
    });
    tap(mouse, pad, "Change");
    // As the picker has only fields, Markup adds the very color meanwhile.
    let gray = spot_in(pad, "color-field", 0.0, 1.0);
    mouse.click(gray.0, gray.1);
    all.push(Color(0, 0, 0));
    keep_colors(&all);
    tap(mouse, pad, "Change");
    assert!(says(pad, "You have that color already. It is chosen now."));
    assert_eq!(sketch_pad::color(), Some(Color(0, 0, 0)));
    assert!(is_kept(&all), "{}", kept_colors());

    // Deleted while in use: the later ones move up, the pen starts anew.
    tap_named(mouse, pad, "Custom color 2");
    hold(2);
    tap(mouse, pad, "Delete");
    let mut less = all.clone();
    less.remove(1);
    assert!(is_kept(&less), "{}", kept_colors());
    assert_eq!(
        (shown(), sketch_pad::color()),
        (4, Some(sketch_pad::COLORS[0].1))
    );
    assert_eq!(lines(), 1);
    desktop_picture("sketch-color-deleted.png");
    // Two buttons say Undo now. The one of the tools is for the ink.
    let (x, y) = on_desktop(pad.upcast_ref(), middle_of(&undo_in(pad, false), pad));
    mouse.click(x, y);
    assert_eq!(lines(), 0);
    tap(mouse, pad, "Redo");
    let undo = undo_in(pad, true);
    let (x, y) = on_desktop(pad.upcast_ref(), middle_of(&undo, pad));
    finger((x, y), (x, y));
    assert!(is_kept(&all), "{}", kept_colors());
    assert_eq!(sketch_pad::color(), Some(all[1]));

    // Markup deletes what is in use here, and then all of them.
    keep_colors(&less);
    wait("the color is gone here too", || {
        settle();
        sketch_pad::color() == Some(sketch_pad::COLORS[0].1)
    });
    assert_eq!(shown(), 4);
    keep_colors(&[]);
    wait("all are gone here too", || {
        settle();
        shown() == 0
    });
    assert!(is_kept(&[]));

    // Eight are the most.
    let eight = [1, 2, 3, 4, 5, 6, 7, 8].map(|n| grey(n * 20));
    keep_colors(&eight);
    wait("eight", || {
        settle();
        shown() == 8
    });
    tap_named(mouse, pad, "Add color");
    assert!(!is_picking(pad));
    assert!(says(
        pad,
        "All 8 places are used. Hold a color to change or delete it."
    ));
    assert!(is_kept(&eight));
    desktop_picture("sketch-eight-colors.png");
    // Deleting the last one, here.
    keep_colors(&eight[..1]);
    wait("one", || {
        settle();
        shown() == 1
    });
    hold(1);
    tap(mouse, pad, "Delete");
    assert_eq!(shown(), 0);
    assert!(is_kept(&[]), "{}", kept_colors());
}

fn undo_in(pad: &adw::Window, message: bool) -> gtk::Button {
    let mut all = Vec::new();
    super::buttons(pad.upcast_ref(), &mut all);
    all.into_iter()
        .filter(|b| b.is_mapped() && b.label().as_deref() == Some("Undo"))
        .find(|b| {
            let mut above = b.parent();
            while let Some(w) = &above {
                if w.css_name() == "toast" {
                    break;
                }
                above = w.parent();
            }
            above.is_some() == message
        })
        .expect("no such Undo")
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

/// Resizing never moves the ink on the screen. Panning and zooming do.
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

/// Panning, Show all and the dock.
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
    tap(mouse, pad, "Copy");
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
    // Out of view, and still copied whole.
    tap(mouse, pad, "Copy");
    assert!(clipboard_picture().1 == sent, "another picture");
    tap(mouse, pad, "Show all");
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
    assert!(!button(pad, "Show all").is_sensitive());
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
    tap_extra(mouse, pad, "Reset size");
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
    tap(mouse, pad, "Copy");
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
