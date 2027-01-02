// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Moving the sketch pad and the signing box between the two own screens. In
//! these tests the main screen has 5 pixels in a millimetre, the lower one 6.

use std::path::Path;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use sign_app::{box_place::Pixels, shell};

use super::{
    boxes::{
        desktop_picture, finger, first_window, grip_of, monitor, near, open_box, probe,
        steady_place,
    },
    pointer::Pointer,
    settle,
    signing::{LOWER_TOP, button, find_button, middle_of, on_desktop, press, scribble},
    sketching::{clipboard_picture, draw, lines, open_pad, pads, tap, tap_named},
    wait,
};

const LOWER: &str = "Meta-1";
const MAIN: &str = "Meta-0";

#[track_caller]
pub fn on(window: &impl IsA<gtk::Window>, screen: &str) -> Pixels {
    let window = window.as_ref();
    wait(&format!("window on {screen}"), || {
        steady_place(window).0 == screen
    });
    // Its new size takes a moment too.
    settle();
    steady_place(window).1
}

fn drag(mouse: &Pointer, window: &impl IsA<gtk::Window>, grip: &str, to: (f64, f64)) {
    let window = window.as_ref();
    let from = on_desktop(window, middle_of(&grip_of(window, grip), window));
    mouse.drag(&[from, to]);
    settle();
}

fn is_chosen(pad: &adw::Window, name: &str) -> bool {
    let mut all = Vec::new();
    super::buttons(pad.upcast_ref(), &mut all);
    let b = all.iter().find(|b| b.widget_name() == name).unwrap();
    b.has_css_class("chosen")
}

/// Millimetres of the copied picture on a screen with these pixels.
fn sent(mouse: &Pointer, pad: &adw::Window, per_mm: f64) -> (f64, f64) {
    tap(mouse, pad, "Copy");
    let picture = clipboard_picture().0;
    keep_sent(&format!("sent-{per_mm}.png"));
    (
        f64::from(picture.width()) / per_mm,
        f64::from(picture.height()) / per_mm,
    )
}

/// The file itself, for tests/manual/paste-size.sh.
fn keep_sent(name: &str) {
    if let Some(folder) = std::env::var_os("INKDOCK_UI_SHOTS") {
        let (_, bytes): (Vec<String>, Vec<u8>) = probe("Clipboard", None).get().unwrap();
        std::fs::write(Path::new(&folder).join(name), bytes).unwrap();
    }
}

fn has_other_screen(window: &impl IsA<gtk::Widget>) -> bool {
    let mut all = Vec::new();
    super::buttons(window.upcast_ref(), &mut all);
    let b = all.iter().find(|b| b.widget_name() == "other-screen");
    b.unwrap().is_visible()
}

/// Turns screens off or on. Without the main one it is as with a closed lid.
fn set_screens(has_main: bool, has_lower: bool) {
    let name = "org.gnome.Mutter.DisplayConfig";
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).unwrap();
    let call = |method: &str, args: Option<&glib::Variant>| {
        bus.call_sync(
            Some(name),
            "/org/gnome/Mutter/DisplayConfig",
            name,
            method,
            args,
            None,
            gio::DBusCallFlags::NONE,
            5000,
            gio::Cancellable::NONE,
        )
        .unwrap()
    };
    let state = call("GetCurrentState", None);
    let serial: u32 = state.child_value(0).get().unwrap();
    let mode = |connector: &str, size: &str| {
        let monitor = state
            .child_value(1)
            .iter()
            .find(|m| m.child_value(0).child_value(0).str() == Some(connector))
            .unwrap();
        monitor
            .child_value(1)
            .iter()
            .filter_map(|m| m.child_value(0).str().map(String::from))
            .find(|m| m.starts_with(size))
            .unwrap()
    };
    let (main, lower) = (mode(MAIN, "1920x1200@"), mode(LOWER, "2880x864@"));
    let one = |y: i32, is_first: bool, name: &str, mode: &str| {
        format!("(0, {y}, 1.5, uint32 0, {is_first}, [('{name}', '{mode}', @a{{sv}} {{}})])")
    };
    let layout = match (has_main, has_lower) {
        (true, true) => format!(
            "[{}, {}]",
            one(0, true, MAIN, &main),
            one(800, false, LOWER, &lower)
        ),
        (true, false) => format!("[{}]", one(0, true, MAIN, &main)),
        _ => format!("[{}]", one(0, true, LOWER, &lower)),
    };
    let args = format!("(uint32 {serial}, uint32 1, {layout}, @a{{sv}} {{}})");
    let args = glib::Variant::parse(None, &args).unwrap();
    call("ApplyMonitorsConfig", Some(&args));
}

pub fn sketch(app: &adw::Application) {
    let mouse = Pointer::new();
    let pad = open_pad(app);
    let first = on(&pad, LOWER);
    tap_named(&mouse, &pad, "Red");
    tap_named(&mouse, &pad, "Thick");
    draw(&mouse, &pad, (150.0, 120.0), (510.0, 120.0));
    draw(&mouse, &pad, (150.0, 300.0), (510.0, 300.0));
    tap(&mouse, &pad, "Undo");
    let before = sent(&mouse, &pad, 6.0);
    assert!((before.0 - 68.5).abs() < 0.5, "{before:?}");
    tap_named(&mouse, &pad, "High resolution");
    tap(&mouse, &pad, "Copy");
    keep_sent("sent-fine.png");
    tap_named(&mouse, &pad, "High resolution");

    // Everything comes along, and lines keep their real size.
    tap(&mouse, &pad, "Main screen");
    let main = on(&pad, MAIN);
    desktop_picture("sketch-on-main.png");
    assert!(near(main.height, 85.0 * 5.0), "{main:?}");
    button(&pad, "Lower screen");
    assert!(is_chosen(&pad, "Red") && is_chosen(&pad, "Thick"));
    assert_eq!(lines(), 1);
    let after = sent(&mouse, &pad, 5.0);
    assert!(
        (before.0 - after.0).abs() < 0.5 && (before.1 - after.1).abs() < 0.5,
        "{before:?} {after:?}"
    );
    tap(&mouse, &pad, "Redo");
    assert_eq!(lines(), 2);
    desktop_picture("sketch-on-main.png");
    // New lines land under the pen, and are as thick as before: the eraser
    // finds a line where it was drawn.
    draw(&mouse, &pad, (600.0, 100.0), (600.0, 300.0));
    tap(&mouse, &pad, "Eraser");
    draw(&mouse, &pad, (590.0, 200.0), (610.0, 200.0));
    assert_eq!(lines(), 2);
    tap(&mouse, &pad, "Eraser");

    // It is remembered for each screen, and opens where it was used last.
    drag(&mouse, &pad, "w-resize", (250.0, 300.0));
    let left = on(&pad, MAIN);
    assert!(left.width < main.width, "{left:?}");
    tap(&mouse, &pad, "Copy");
    tap(&mouse, &pad, "Close");
    wait("closed", || pads(app).is_empty());
    let pad = open_pad(app);
    assert_eq!(on(&pad, MAIN), left);
    tap(&mouse, &pad, "Lower screen");
    assert_eq!(on(&pad, LOWER), first);
    tap(&mouse, &pad, "Main screen");
    assert_eq!(on(&pad, MAIN), left);

    too_tall(&mouse, &pad);
    dragged(&mouse, &pad);
}

/// The window gets lower there. The drawing is whole, also out of view.
fn too_tall(mouse: &Pointer, pad: &adw::Window) {
    drag(mouse, pad, "n-resize", (700.0, 40.0));
    drag(mouse, pad, "s-resize", (700.0, 780.0));
    let tall = on(pad, MAIN);
    assert!(tall.height > 576, "{tall:?}");
    draw(mouse, pad, (300.0, 80.0), (300.0, 600.0));
    let before = sent(mouse, pad, 5.0);
    tap(mouse, pad, "Lower screen");
    let low = on(pad, LOWER);
    assert!(low.height <= 576, "{low:?}");
    desktop_picture("sketch-too-tall.png");
    let after = sent(mouse, pad, 6.0);
    assert!(
        (before.0 - after.0).abs() < 0.5 && (before.1 - after.1).abs() < 0.5,
        "{before:?} {after:?}"
    );
    tap(mouse, pad, "Main screen");
    on(pad, MAIN);
    tap(mouse, pad, "Undo");
}

/// Dragging it across is the same as the button.
fn dragged(mouse: &Pointer, pad: &adw::Window) {
    draw(mouse, pad, (300.0, 100.0), (550.0, 100.0));
    let before = sent(mouse, pad, 5.0);
    drag(mouse, pad, "n-resize", (700.0, 400.0));
    drag(mouse, pad, "move", (900.0, LOWER_TOP + 60.0));
    let (x, y) = on_desktop(pad.upcast_ref(), (300.0, 200.0));
    mouse.click(x, y);
    settle();
    on(pad, LOWER);
    button(pad, "Main screen");
    tap(mouse, pad, "Undo");
    let after = sent(mouse, pad, 6.0);
    assert!(
        (before.0 - after.0).abs() < 0.5,
        "{before:?} is not {after:?}"
    );
}

/// The lid is closed, then opened again.
pub fn lid(app: &adw::Application) {
    let mouse = Pointer::new();
    let pad = &open_pad(app);
    // It is moved to its place after it opens. Drawing sooner misses it.
    on(pad, LOWER);
    draw(&mouse, pad, (300.0, 100.0), (550.0, 100.0));
    assert!(has_other_screen(pad));
    set_screens(false, true);
    wait("no button", || !has_other_screen(pad));
    set_screens(true, true);
    wait("button again", || has_other_screen(pad));
    // On the main screen when it goes away: the drawing moves, whole.
    on(pad, LOWER);
    // By finger: the virtual mouse is elsewhere after the screens changed.
    let at = on_desktop(
        pad.upcast_ref(),
        middle_of(&button(pad, "Main screen"), pad),
    );
    finger(at, at);
    on(pad, MAIN);
    let count = lines();
    set_screens(false, true);
    on(pad, LOWER);
    wait("no button", || !has_other_screen(pad));
    assert_eq!(lines(), count);
    set_screens(true, true);
    wait("button again", || has_other_screen(pad));
}

pub fn signing(app: &adw::Application, dir: &Path) {
    let mouse = Pointer::new();
    let window = first_window(app, dir);
    let sign = open_box(&window);
    let first = on(&sign, LOWER);
    scribble(&mouse, &sign);
    press(&mouse, &sign, "Main screen");
    let main = on(&sign, MAIN);
    assert!(near(main.width, 150.0 * 5.0), "{main:?}");
    desktop_picture("box-on-main.png");
    assert!(button(&sign, "Accept").is_sensitive(), "the ink is gone");
    press(&mouse, &sign, "Lower screen");
    assert_eq!(on(&sign, LOWER), first);
    press(&mouse, &sign, "Main screen");
    on(&sign, MAIN);
    press(&mouse, &sign, "Accept");
    assert_eq!(window.editor().items().len(), 1);
    // The box opens there again. The sketch pad has a choice of its own.
    let sign = open_box(&window);
    assert_eq!(on(&sign, MAIN), main);
    scribble(&mouse, &sign);
    press(&mouse, &sign, "Accept");
    assert_eq!(window.editor().items().len(), 2);
    let pad = open_pad(app);
    on(&pad, LOWER);
}

/// The same button without the extension.
pub fn without_extension(app: &adw::Application) {
    assert!(!shell::is_available());
    let pad = open_pad(app);
    let is_at =
        |screen: &str| !pad.is_fullscreen() && monitor(&pad).connector().as_deref() == Some(screen);
    wait("on the lower screen", || is_at(LOWER));
    settle();
    for (label, screen) in [("Main screen", MAIN), ("Lower screen", LOWER)] {
        // Its words change a moment after the pad has come to the other screen.
        wait(label, || find_button(&pad, label).is_some());
        button(&pad, label).emit_clicked();
        wait(screen, || is_at(screen));
        settle();
        assert!(is_at(screen));
        assert!(gdk::Display::default().is_some());
    }
}
