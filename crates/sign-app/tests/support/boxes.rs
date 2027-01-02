// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The adjustable signing box, with a real mouse and a finger.

use std::{
    cell::Cell,
    path::Path,
    rc::Rc,
    time::{Duration, Instant},
};

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use sign_app::{
    box_place::{DEFAULT_SIZE, MIN_SIZE, Pixels},
    editor::Mode,
    shell,
    window::SignWindow,
};

use super::{
    buttons, close_all,
    pointer::Pointer,
    settle,
    signing::{LOWER_TOP, box_window, button, middle_of, place_target, press, ready, scribble},
    wait,
};

const LOWER: &str = "Meta-1";
/// Width of the toolbar, at the left edge.
pub const TOOLBAR: i32 = 208;

pub fn probe(method: &str, args: Option<glib::Variant>) -> glib::Variant {
    // Asynchronous, because the shell may need an answer from this program.
    let answer = Rc::new(std::cell::RefCell::new(None));
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).unwrap();
    bus.call(
        Some("org.inkdock.Probe"),
        "/probe",
        "org.inkdock.Probe",
        method,
        args.as_ref(),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        gio::Cancellable::NONE,
        {
            let answer = answer.clone();
            move |r| {
                answer.replace(Some(r.unwrap()));
            }
        },
    );
    wait("test helper", || answer.borrow().is_some());
    answer.take().unwrap()
}

/// Runs the main loop for a moment.
pub fn pause(ms: u64) {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(ms) {
        super::pump();
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn finger(from: (f64, f64), to: (f64, f64)) {
    touch_with("Touch", from, to);
}

/// Two fingers next to each other.
pub fn two_fingers(from: (f64, f64), to: (f64, f64)) {
    touch_with("Fingers", from, to);
}

/// Two fingers, each on its own way. Both go in small steps.
pub fn pinch(a: [(f64, f64); 2], b: [(f64, f64); 2]) {
    let touch = |what: &str, a: (f64, f64), b: (f64, f64)| {
        probe("Pinch", Some((what, a.0, a.1, b.0, b.1).to_variant()));
    };
    let at = |way: [(f64, f64); 2], t: f64| {
        let [from, to] = way;
        (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
    };
    touch("down", a[0], b[0]);
    pause(100);
    for i in 1..=16 {
        let t = f64::from(i) / 16.0;
        touch("move", at(a, t), at(b, t));
        pause(15);
    }
    pause(50);
    touch("up", a[1], b[1]);
    pause(100);
}

fn touch_with(method: &str, from: (f64, f64), to: (f64, f64)) {
    let touch = |what: &str, x: f64, y: f64| {
        probe(method, Some((what, x, y).to_variant()));
    };
    touch("down", from.0, from.1);
    pause(100);
    for i in 1..=8 {
        let t = f64::from(i) / 8.0;
        touch(
            "move",
            from.0 + (to.0 - from.0) * t,
            from.1 + (to.1 - from.1) * t,
        );
        pause(15);
    }
    pause(50);
    touch("up", 0.0, 0.0);
    pause(100);
}

pub fn desktop_picture(name: &str) {
    if let Some(dir) = std::env::var_os("INKDOCK_UI_SHOTS") {
        let path = Path::new(&dir).join(name);
        probe("Screenshot", Some((path.to_str().unwrap(),).to_variant()));
    }
}

/// Opens the box for a click in the middle of the page.
pub fn open_box(window: &SignWindow) -> gtk::Window {
    window.add_signature();
    place_target(window);
    settle();
    assert_eq!(window.editor().mode(), Mode::Sign);
    box_window(window)
}

/// Where the box is on the lower screen, once it has stopped moving.
pub fn place_of(sign: &gtk::Window) -> Pixels {
    let (screen, place) = steady_place(sign);
    assert_eq!(screen, LOWER);
    place
}

/// Waits until the box has stopped moving. Gives its screen and place.
pub fn steady_place(sign: &gtk::Window) -> (String, Pixels) {
    let title = sign.title().unwrap();
    let last = std::cell::RefCell::new(None);
    let same = Cell::new(0);
    wait("box in place", || {
        pause(40);
        let now = shell::where_is(&title);
        let is_same = now.is_some() && *last.borrow() == now;
        last.replace(now);
        same.set(if is_same { same.get() + 1 } else { 0 });
        same.get() >= 3
    });
    last.take().unwrap()
}

/// A part of the frame, by its name.
pub fn grip_of(sign: &gtk::Window, name: &str) -> gtk::Widget {
    fn find(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
        if w.widget_name() == name {
            return Some(w.clone());
        }
        let mut child = w.first_child();
        while let Some(c) = child {
            if let Some(found) = find(&c, name) {
                return Some(found);
            }
            child = c.next_sibling();
        }
        None
    }
    find(sign.upcast_ref(), name).unwrap()
}

fn handle(sign: &gtk::Window, name: &str) -> (f64, f64) {
    let grip = grip_of(sign, name);
    assert!(
        grip.width() >= 40 && grip.height() >= 40,
        "{name} is too small for a finger"
    );
    let at = middle_of(&grip, sign);
    let p = place_of(sign);
    (f64::from(p.x) + at.0, f64::from(p.y) + at.1 + LOWER_TOP)
}

/// Without it there is no other screen to go to.
fn has_lower() -> bool {
    std::env::var("INKDOCK_TEST_LOWER_SCREEN").as_deref() == Ok(LOWER)
}

fn assert_buttons_visible(sign: &gtk::Window) {
    for label in ["Accept", "Clear", "Cancel", "Reset size", "Main screen"] {
        if label == "Main screen" && !has_lower() {
            continue;
        }
        let b = button(sign, label).compute_bounds(sign).unwrap();
        assert!(b.x() >= 0.0 && b.y() >= 0.0, "{label}");
        assert!(b.x() + b.width() <= sign.width() as f32, "{label}");
        assert!(b.y() + b.height() <= sign.height() as f32, "{label}");
        assert!(b.height() >= 40.0, "{label} is too small for a finger");
    }
}

pub fn near(a: i32, b: f64) -> bool {
    (f64::from(a) - b).abs() <= 2.0
}

/// Pixels per millimetre. Virtual screens have no real size, so the app uses
/// its usual guess.
pub const PER_MM: f64 = 6.0;

pub fn monitor(w: &impl IsA<gtk::Window>) -> gdk::Monitor {
    let surface = w.as_ref().surface().unwrap();
    surface.display().monitor_at_surface(&surface).unwrap()
}

/// Another program's window on the lower screen. Counts its clicks.
fn other_window(app: &adw::Application) -> (gtk::Window, Rc<Cell<u32>>) {
    let clicks = Rc::new(Cell::new(0));
    let b = gtk::Button::with_label("other");
    b.connect_clicked({
        let clicks = clicks.clone();
        move |_| clicks.set(clicks.get() + 1)
    });
    let w = gtk::Window::builder()
        .application(app)
        .title("other")
        .child(&b)
        .build();
    let monitors = gdk::Display::default().unwrap().monitors();
    let lower = (0..monitors.n_items())
        .filter_map(|i| monitors.item(i).and_downcast::<gdk::Monitor>())
        .find(|m| m.connector().as_deref() == Some(LOWER))
        .unwrap();
    w.fullscreen_on_monitor(&lower);
    w.present();
    wait("other window", || w.width() == 1920);
    settle();
    w.unfullscreen();
    wait("other window normal", || w.width() < 1920);
    settle();
    w.maximize();
    // The toolbar keeps its space, so a maximized window is narrower.
    wait("other window maximized", || {
        !w.is_fullscreen() && w.width() == 1920 - TOOLBAR
    });
    (w, clicks)
}

/// Drags a handle and returns the place before and after.
pub fn drag(
    mouse: &Pointer,
    sign: &gtk::Window,
    by_finger: bool,
    name: &str,
    by: (f64, f64),
) -> (Pixels, Pixels) {
    let before = place_of(sign);
    let from = handle(sign, name);
    let to = (from.0 + by.0, from.1 + by.1);
    if by_finger {
        finger(from, to);
    } else {
        mouse.drag(&[from, to]);
    }
    (before, place_of(sign))
}

pub fn first_window(app: &adw::Application, dir: &Path) -> SignWindow {
    let path = dir.join("box.pdf");
    std::fs::write(&path, test_pdfs::simple()).unwrap();
    ready(app, &path)
}

/// Size, place and surroundings of the box. Needs the extension.
pub fn sizes(app: &adw::Application, dir: &Path) {
    let mouse = Pointer::new();
    let window = first_window(app, dir);
    let (_other, clicks) = other_window(app);

    // First time: the usual size, in the middle.
    let sign = open_box(&window);
    let first = place_of(&sign);
    let mm = PER_MM;
    assert!(near(first.width, DEFAULT_SIZE.0 * mm), "{first:?}");
    assert!(near(first.height, DEFAULT_SIZE.1 * mm), "{first:?}");
    assert!(near(first.x * 2 + first.width, 1920.0), "{first:?}");
    assert!(near(first.y * 2 + first.height, 576.0), "{first:?}");
    assert_buttons_visible(&sign);
    desktop_picture("adjustable-box.png");

    // The rest of the screen works, and the box stays on top of it.
    mouse.click(300.0, LOWER_TOP + 300.0);
    mouse.click(1860.0, LOWER_TOP + 300.0);
    assert_eq!(clicks.get(), 2);
    let stack: (Vec<String>,) = probe("Stack", None).get().unwrap();
    let title = sign.title().unwrap();
    let at = |t: &str| stack.0.iter().position(|s| s == t);
    assert!(at(&title) > at("other"), "{stack:?}");

    let drag = |by_finger, name, dx, dy| drag(&mouse, &sign, by_finger, name, (dx, dy));

    // Smallest size: still 105 by 40 mm, with every button.
    drag(true, "se-resize", -900.0, -400.0);
    let small = place_of(&sign);
    assert!(near(small.width, MIN_SIZE.0 * mm), "{small:?}");
    assert!(near(small.height, MIN_SIZE.1 * mm), "{small:?}");
    assert_buttons_visible(&sign);
    desktop_picture("smallest-box.png");
    press(&mouse, &sign, "Reset size");
    assert_eq!(place_of(&sign), first);

    // Dragged over the toolbar, it comes back next to it, buttons included.
    for by_finger in [true, false] {
        drag(by_finger, "move", -500.0, 0.0);
        wait("box beside the toolbar", || place_of(&sign).x == TOOLBAR);
        assert_buttons_visible(&sign);
        press(&mouse, &sign, "Reset size");
        wait("box in the middle", || place_of(&sign) == first);
    }
    desktop_picture("box-and-toolbar.png");

    // Sign, then make the box as small as it goes: the ink stays whole.
    scribble(&mouse, &sign);
    assert!(button(&sign, "Accept").is_sensitive());
    drag(true, "se-resize", -900.0, -400.0);
    drag(false, "move", 80.0, 60.0);
    let last = place_of(&sign);
    assert!(last.width < first.width, "{last:?}");
    desktop_picture("signed-small-box.png");
    press(&mouse, &sign, "Accept");
    let small_ink = window.editor().items().pop().unwrap();

    // It comes back where it was left.
    let sign = open_box(&window);
    let again = place_of(&sign);
    for (a, b) in [
        (again.x, last.x),
        (again.y, last.y),
        (again.width, last.width),
        (again.height, last.height),
    ] {
        assert!((a - b).abs() <= 1, "{again:?} is not {last:?}");
    }

    // The same signature from a much larger box is just as large on the page.
    press(&mouse, &sign, "Reset size");
    place_of(&sign);
    let (from, to) = (handle(&sign, "se-resize"), (1900.0, LOWER_TOP + 560.0));
    finger(from, to);
    place_of(&sign);
    scribble(&mouse, &sign);
    press(&mouse, &sign, "Accept");
    let large_ink = window.editor().items().pop().unwrap();
    // Only the width: a fast virtual mouse skips points, so the two scribbles
    // are not the same height. A unit test compares equal ink exactly.
    let (a, b) = (small_ink.rect.width(), large_ink.rect.width());
    assert!((a - b).abs() < 1.0, "{a} {b}");
    close_all(app);
}

/// Every handle moves the right edges and leaves no ink. Needs the extension.
pub fn handles(app: &adw::Application, dir: &Path, by_finger: bool) {
    let mouse = Pointer::new();
    let window = first_window(app, dir);
    let sign = open_box(&window);
    let drag = |by_finger, name, dx, dy| drag(&mouse, &sign, by_finger, name, (dx, dy));
    for (name, moves_left, moves_top) in [
        ("nw-resize", true, true),
        ("n-resize", false, true),
        ("ne-resize", false, true),
        ("e-resize", false, false),
        ("se-resize", false, false),
        ("s-resize", false, false),
        ("sw-resize", true, false),
        ("w-resize", true, false),
    ] {
        // Outward by 30, then back.
        let side = |c: char| name.split('-').next().unwrap().contains(c);
        let dx = f64::from(i32::from(side('e')) - i32::from(side('w'))) * 30.0;
        let dy = f64::from(i32::from(side('s')) - i32::from(side('n'))) * 30.0;
        let (a, b) = drag(by_finger, name, dx, dy);
        let what = format!("{name} finger={by_finger}: {a:?} to {b:?}");
        assert!(near(b.width - a.width, dx.abs()), "{what}");
        assert!(near(b.height - a.height, dy.abs()), "{what}");
        assert!(
            near(a.x - b.x, if moves_left { 30.0 } else { 0.0 }),
            "{what}"
        );
        assert!(
            near(a.y - b.y, if moves_top { 30.0 } else { 0.0 }),
            "{what}"
        );
        drag(by_finger, name, -dx, -dy);
    }
    let (a, b) = drag(by_finger, "move", 200.0, 40.0);
    assert!(
        near(b.x - a.x, 200.0) && near(b.y - a.y, 40.0),
        "{a:?} {b:?}"
    );
    assert_eq!((a.width, a.height), (b.width, b.height));
    drag(by_finger, "move", -200.0, -40.0);
    assert!(
        !button(&sign, "Accept").is_sensitive(),
        "a handle left ink behind"
    );

    close_all(app);
}

/// The lower screen is off, so GNOME does not have it. A whole signature is
/// made and saved on the main screen. Needs the extension.
pub fn screen_off(app: &adw::Application, dir: &Path) {
    let mouse = Pointer::new();
    let window = first_window(app, dir);
    let sign = open_box(&window);
    let title = sign.title().unwrap();
    wait("box on the main screen", || {
        settle();
        shell::where_is(&title).is_some_and(|(screen, at)| {
            screen == "Meta-0" && at.x > 100 && near(at.width, DEFAULT_SIZE.0 * PER_MM)
        })
    });
    assert_buttons_visible(&sign);
    let stack: (Vec<String>,) = probe("Stack", None).get().unwrap();
    assert_eq!(stack.0.last(), Some(&title.to_string()), "{stack:?}");
    scribble(&mouse, &sign);
    desktop_picture("screen-off.png");
    press(&mouse, &sign, "Accept");
    assert_eq!(window.editor().items().len(), 1);
    WidgetExt::activate_action(&window, "win.save", None).unwrap();
    let saved = dir.join("box-signed.pdf");
    wait("saved", || saved.exists() && !window.editor().unsaved());
    close_all(app);
}

/// Without the extension the box still opens on the right screen, as a normal
/// window. Also used with the lower screen missing.
pub fn without_extension(app: &adw::Application, dir: &Path, screen: &str) {
    let path = dir.join("plain.pdf");
    std::fs::write(&path, test_pdfs::simple()).unwrap();
    let window = ready(app, &path);
    assert!(!shell::is_available());
    let sign = open_box(&window);
    let mm = PER_MM;
    let usual = |sign: &gtk::Window| {
        near(sign.width(), DEFAULT_SIZE.0 * mm) && near(sign.height(), DEFAULT_SIZE.1 * mm)
    };
    wait("box at its size", || !sign.is_fullscreen() && usual(&sign));
    settle();
    assert_eq!(monitor(&sign).connector().as_deref(), Some(screen));
    assert_buttons_visible(&sign);
    // The size is remembered without help too.
    let (w, h) = (sign.width() + 60, sign.height() + 30);
    sign.set_default_size(w, h);
    wait("larger", || sign.width() == w && sign.height() == h);
    button(&sign, "Cancel").emit_clicked();
    settle();
    let sign = open_box(&window);
    wait("remembered size", || {
        !sign.is_fullscreen() && (sign.width() - w).abs() <= 1 && (sign.height() - h).abs() <= 1
    });
    button(&sign, "Reset size").emit_clicked();
    wait("usual size", || usual(&sign));
    let mut all = Vec::new();
    buttons(sign.upcast_ref(), &mut all);
    // The one for the other screen is only there if the screen is.
    all.retain(WidgetExt::is_visible);
    assert_eq!(all.len(), if screen == LOWER { 5 } else { 4 });
    button(&sign, "Cancel").emit_clicked();
    close_all(app);
}
