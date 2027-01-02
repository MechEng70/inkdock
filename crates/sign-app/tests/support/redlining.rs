// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The tools of the PDF window, with a real mouse on their buttons.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

use adw::prelude::*;
use gtk::{gdk_pixbuf, gio};
use ink_core::{Point, Rect, sketch::Color};
use sign_app::{editor::Mode, marks::Kind, pdf_tools::Tool, window::SignWindow};
use test_pdfs::DRAWING_NOTES;

use super::{
    close_all,
    pointer::Pointer,
    pump, rendered, screenshot, settle, shot,
    signing::{
        button, close_to, colored, find_button, middle_of, place_ink, question, ready, spot,
    },
    wait,
};

const RED: Color = Color(0xe0, 0x1b, 0x24);
const BLUE: Color = Color(0x1c, 0x5f, 0xd6);

fn tap(mouse: &Pointer, window: &SignWindow, name: &str) {
    let b = button(window, name);
    assert!(b.is_mapped() && b.is_sensitive(), "{name} can't be used");
    let (x, y) = middle_of(&b, window);
    mouse.click(x, y);
    settle();
}

fn is_ready(window: &SignWindow, name: &str) -> bool {
    button(window, name).is_sensitive()
}

/// Draws from one spot of the first page to another.
fn line(mouse: &Pointer, window: &SignWindow, a: (f64, f64), b: (f64, f64)) {
    mouse.drag(&[spot(window, 0, a.0, a.1), spot(window, 0, b.0, b.1)]);
    settle();
}

fn colors(window: &SignWindow) -> Vec<Color> {
    let items = window.editor().items();
    items
        .iter()
        .filter_map(|i| i.redline.as_ref().map(|r| r.color))
        .collect()
}

fn save(window: &SignWindow, saved: &Path) {
    wait("can save", || is_ready(window, "Save a copy"));
    WidgetExt::activate_action(window, "win.save", None).unwrap();
    wait("saved", || saved.exists() && !window.editor().unsaved());
}

/// The message that shows at the bottom of the window.
fn message(root: &gtk::Widget, in_toast: bool) -> Option<String> {
    let in_toast = in_toast || root.css_name() == "toast";
    if in_toast && let Some(label) = root.downcast_ref::<gtk::Label>() {
        return label.is_mapped().then(|| label.text().into());
    }
    let mut child = root.first_child();
    while let Some(w) = child {
        if let Some(found) = message(&w, in_toast) {
            return Some(found);
        }
        child = w.next_sibling();
    }
    None
}

/// What the button PDF of the toolbar does.
fn press_pdf(app: &adw::Application) {
    app.activate_action("add-signature", None);
    settle();
}

pub fn tools(app: &adw::Application, dir: &Path) {
    let mouse = &Pointer::new();
    let path = dir.join("plan.pdf");
    let original = test_pdfs::rotated(270);
    std::fs::write(&path, &original).unwrap();
    let window = &ready(app, &path);
    let editor = window.editor();

    // Nothing is chosen, and nothing draws.
    press_pdf(app);
    assert_eq!(sign_app::app::sign_windows(app).len(), 1);
    assert_eq!(editor.mode(), Mode::Select);
    line(mouse, window, (100.0, 200.0), (300.0, 200.0));
    assert!(editor.is_empty());
    for name in ["Undo", "Redo", "Clear page", "Save a copy"] {
        assert!(!is_ready(window, name), "{name}");
    }

    tap(mouse, window, "Pen");
    assert_eq!(editor.mode(), Mode::Draw(Tool::Pen));
    line(mouse, window, (100.0, 100.0), (300.0, 140.0));
    let items = editor.items();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].kind, Kind::Redline);
    let want = Rect {
        x0: 100.0,
        y0: 100.0,
        x1: 300.0,
        y1: 140.0,
    };
    close_to(&items[0].rect, &want, 3.0);
    assert_eq!(colors(window), [RED]);
    // The button of the toolbar changes nothing in an open window.
    press_pdf(app);
    assert_eq!(editor.mode(), Mode::Draw(Tool::Pen));

    panel(mouse, window);

    tap(mouse, window, "Highlighter");
    line(mouse, window, (80.0, 120.0), (320.0, 120.0));
    let bar = editor.items()[2].clone();
    assert!(bar.redline.unwrap().darkens);
    assert!((bar.rect.height() - 14.0).abs() < 1.5, "{:?}", bar.rect);
    tap(mouse, window, "Highlighter: color and width");
    settle();
    shot(window, "highlighter.png");
    tap(mouse, window, "For large text");
    assert!(window.open_panel().is_some(), "more can be chosen there");
    tap(mouse, window, "Highlighter: color and width");
    assert!(window.open_panel().is_none());
    line(mouse, window, (80.0, 220.0), (320.0, 220.0));
    let bar = editor.items()[3].rect;
    assert!((bar.height() - 18.0).abs() < 1.5, "{bar:?}");

    back_and_again(mouse, window);

    let saved = dir.join("plan-redline.pdf");
    save(window, &saved);
    // At once, and not after the one of Clear page.
    let start = Instant::now();
    wait("the name of the copy", || {
        message(window.upcast_ref(), false)
            .is_some_and(|m| m.starts_with("Saved as plan-redline.pdf"))
    });
    assert!(start.elapsed() < Duration::from_secs(2), "an old message");
    let red = colored(&saved, 0, RED, 1.0).expect("no red line");
    close_to(&red, &want, 3.0);
    assert!(colored(&saved, 0, BLUE, 1.0).is_some());
    assert!(colored(&saved, 0, pdf_ink::HIGHLIGHTER, 0.4).is_some());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    shot(window, "redline.png");
    if let Some(folder) = std::env::var_os("INKDOCK_UI_SHOTS") {
        std::fs::copy(&saved, Path::new(&folder).join("plan-redline.pdf")).unwrap();
    }

    // With a signature it has the other name.
    place_ink(window, Point::new(200.0, 400.0));
    save(window, &dir.join("plan-signed.pdf"));
    close_all(app);
}

/// The drop-down of the pen.
fn panel(mouse: &Pointer, window: &SignWindow) {
    let editor = window.editor();
    tap(mouse, window, "Pen: color and width");
    assert!(window.open_panel().is_some());
    shot(window, "pen.png");
    // A press beside it only closes it.
    line(mouse, window, (100.0, 60.0), (400.0, 60.0));
    assert!(window.open_panel().is_none());
    assert_eq!(editor.items().len(), 1, "it drew below the panel");
    assert_eq!(editor.mode(), Mode::Draw(Tool::Pen));

    // A choice there turns the tool on.
    tap(mouse, window, "Pen");
    assert_eq!(editor.mode(), Mode::Select);
    tap(mouse, window, "Pen: color and width");
    tap(mouse, window, "Blue");
    assert_eq!(editor.mode(), Mode::Draw(Tool::Pen));
    tap(mouse, window, "Thick");
    tap(mouse, window, "Pen: color and width");
    assert!(window.open_panel().is_none());
    line(mouse, window, (100.0, 180.0), (300.0, 180.0));
    assert_eq!(colors(window), [RED, BLUE]);
}

/// Erase, Undo, Redo and Clear page.
fn back_and_again(mouse: &Pointer, window: &SignWindow) {
    let editor = window.editor();
    let count = || editor.items().len();
    assert_eq!(count(), 4);
    tap(mouse, window, "Erase");
    line(mouse, window, (200.0, 205.0), (200.0, 235.0));
    assert_eq!(count(), 3);
    tap(mouse, window, "Undo");
    assert_eq!(count(), 4);
    tap(mouse, window, "Redo");
    assert_eq!(count(), 3);
    assert!(!is_ready(window, "Redo"));

    // A signature goes with the page too.
    place_ink(window, Point::new(200.0, 400.0));
    assert_eq!(count(), 4);
    tap(mouse, window, "Clear page");
    assert!(editor.is_empty());
    assert!(!is_ready(window, "Clear page") && !is_ready(window, "Save a copy"));
    tap(mouse, window, "Undo");
    assert_eq!(count(), 4);
    tap(mouse, window, "Undo");
    assert_eq!(count(), 3);
    assert!(!editor.has_signature());
}

/// How many points of a picture of the window have this color.
fn points(window: &SignWindow, dir: &Path, want: [u8; 3]) -> usize {
    settle();
    let file = dir.join("window.png");
    screenshot(window, &file);
    let picture = gdk_pixbuf::Pixbuf::from_file(&file).unwrap();
    let (row, step) = (picture.rowstride() as usize, picture.n_channels() as usize);
    let width = picture.width() as usize * step;
    picture
        .read_pixel_bytes()
        .chunks(row)
        .flat_map(|line| line[..width.min(line.len())].chunks_exact(step))
        .filter(|p| p.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 12))
        .count()
}

/// Clouds, a line and a text of another program: shown, never erased, and still
/// there in the copy, also below new marks.
pub fn foreign(app: &adw::Application, dir: &Path) {
    let mouse = &Pointer::new();
    for (name, degrees, have_looks) in [
        ("upright", 0, true),
        ("turned", 270, true),
        ("no-looks", 270, false),
    ] {
        let path = dir.join(format!("{name}.pdf"));
        let original = test_pdfs::drawing_notes(degrees, have_looks);
        std::fs::write(&path, &original).unwrap();
        let window = &ready(app, &path);
        let editor = window.editor();
        // The whole page has to be in view.
        let corner = test_pdfs::shown_at(degrees, 612.0, 0.0);
        let low = corner.1.max(test_pdfs::shown_at(degrees, 0.0, 0.0).1);
        while spot(window, 0, 0.0, low).1 > 740.0 {
            tap(mouse, window, "Zoom out");
        }
        wait("page shown", || rendered(window).contains(&0));
        let all_shown = |when: &str| {
            for (kind, _, color) in DRAWING_NOTES {
                let n = points(window, dir, color);
                assert!(n > 80, "{name}, {when}: {kind} is not shown, {n}");
            }
        };
        all_shown("at first");
        shot(window, &format!("notes-{name}.png"));
        // From the left of each one to its right, a little above its middle.
        let sweep = |[x0, y0, x1, y1]: [u32; 4]| {
            let y = f64::from(y0 + y1) / 2.0 + 8.0;
            let at = |x: u32, by: f64| test_pdfs::shown_at(degrees, f64::from(x) + by, y);
            line(mouse, window, at(x0, -15.0), at(x1, 15.0));
        };

        tap(mouse, window, "Erase");
        DRAWING_NOTES.iter().for_each(|n| sweep(n.1));
        assert!(editor.is_empty() && !is_ready(window, "Undo"));
        assert!(!is_ready(window, "Clear page"));
        all_shown("after Erase");

        for tool in ["Highlighter", "Pen"] {
            tap(mouse, window, tool);
            DRAWING_NOTES.iter().for_each(|n| sweep(n.1));
        }
        assert_eq!(editor.items().len(), 8);
        tap(mouse, window, "Erase");
        sweep(DRAWING_NOTES[0].1);
        assert!(editor.items().len() < 8);
        tap(mouse, window, "Undo");
        assert_eq!(editor.items().len(), 8);
        tap(mouse, window, "Clear page");
        assert!(editor.is_empty());
        all_shown("after Clear page");
        tap(mouse, window, "Undo");
        let [x0, y0, ..] = DRAWING_NOTES[0].1.map(f64::from);
        let at = test_pdfs::shown_at(degrees, x0 + 40.0, y0 + 12.0);
        place_ink(window, Point::new(at.0, at.1));
        assert_eq!(editor.items().len(), 9);
        shot(window, &format!("notes-{name}-marked.png"));

        let saved = dir.join(format!("{name}-signed.pdf"));
        save(window, &saved);
        for (kind, _, [r, g, b]) in DRAWING_NOTES {
            let color = Color(r, g, b);
            let before = colored(&path, 0, color, 1.0).expect(kind);
            let after = colored(&saved, 0, color, 1.0).expect(kind);
            close_to(&after, &before, 1.0);
        }
        assert!(colored(&saved, 0, RED, 1.0).is_some());
        assert!(colored(&saved, 0, pdf_ink::INK, 1.0).is_some());
        assert_eq!(std::fs::read(&path).unwrap(), original);
        close_all(app);
    }
}

/// The bar in the smallest window, and the button PDF without a file.
pub fn narrow(app: &adw::Application, dir: &Path) {
    press_pdf(app);
    let windows = sign_app::app::sign_windows(app);
    assert_eq!(windows.len(), 1);
    assert!(windows[0].is_empty());
    // A second press does not ask twice.
    press_pdf(app);
    assert_eq!(sign_app::app::sign_windows(app).len(), 1);
    close_all(app);

    let path = dir.join("narrow.pdf");
    std::fs::write(&path, test_pdfs::simple()).unwrap();
    let window = &SignWindow::new(app);
    window.set_default_size(400, 600);
    window.present();
    super::open(app, &path);
    wait("file checked", || window.can_sign());
    settle();
    let width = window.width();
    println!("narrowest window: {width}");
    // Two of them fit beside each other on the lower screen of the laptop.
    assert!(width <= 640, "{width}");
    for name in [
        "Open",
        "Signature",
        "Pen",
        "Pen: color and width",
        "Highlighter",
        "Highlighter: color and width",
        "Erase",
        "Clear page",
        "Undo",
        "Redo",
        "Save a copy",
        "Zoom in",
    ] {
        let b = button(window, name);
        assert_eq!(b.tooltip_text().as_deref(), Some(name));
        let r = b.compute_bounds(window).unwrap();
        assert!(r.x() >= 0.0 && r.x() + r.width() <= width as f32, "{name}");
        assert!(r.width() >= 44.0 && r.height() >= 44.0, "{name}: {r:?}");
        println!(
            "{name}: {:.0} from the left, {:.0} from the right, {:.0} high",
            r.center().x(),
            width as f32 - r.center().x(),
            r.center().y(),
        );
    }
    shot(window, "narrow.png");
    // The drop-down fits as well.
    button(window, "Highlighter: color and width").emit_clicked();
    settle();
    let r = window
        .open_panel()
        .expect("no panel")
        .compute_bounds(window)
        .unwrap();
    assert!(r.x() >= 0.0 && r.x() + r.width() <= width as f32, "{r:?}");
    shot(window, "narrow-panel.png");
    close_all(app);
}

const MANAGER: &str = r#"<node><interface name="org.gnome.SessionManager">
  <method name="Inhibit">
    <arg type="s" direction="in"/><arg type="u" direction="in"/>
    <arg type="s" direction="in"/><arg type="u" direction="in"/>
    <arg type="u" direction="out"/>
  </method>
  <method name="Uninhibit"><arg type="u" direction="in"/></method>
</interface></node>"#;

/// Unsaved marks: closing asks, and logging out waits. The part of GNOME that
/// logs out is imitated.
pub fn unsaved(app: &adw::Application, dir: &Path) {
    let calls: Rc<RefCell<Vec<String>>> = Rc::default();
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).unwrap();
    let info = gio::DBusNodeInfo::for_xml(MANAGER).unwrap();
    let interface = info.lookup_interface("org.gnome.SessionManager").unwrap();
    bus.register_object("/org/gnome/SessionManager", &interface)
        .method_call({
            let calls = calls.clone();
            move |_, _, _, _, method, _, answer| {
                calls.borrow_mut().push(method.to_owned());
                let with = (method == "Inhibit").then(|| (7_u32,).to_variant());
                answer.return_value(with.as_ref());
            }
        })
        .build()
        .unwrap();
    gio::bus_own_name_on_connection(
        &bus,
        "org.gnome.SessionManager",
        gio::BusNameOwnerFlags::NONE,
        |_, _| {},
        |_, _| panic!("the name is taken"),
    );
    settle();
    let seen = |want: &[&str]| {
        wait(&format!("{want:?}"), || *calls.borrow() == want);
    };

    let mouse = &Pointer::new();
    let path: PathBuf = dir.join("unsaved.pdf");
    std::fs::write(&path, test_pdfs::simple()).unwrap();
    let window = &ready(app, &path);
    assert!(calls.borrow().is_empty());
    tap(mouse, window, "Pen");
    line(mouse, window, (100.0, 100.0), (300.0, 140.0));
    seen(&["Inhibit"]);
    line(mouse, window, (100.0, 200.0), (300.0, 240.0));
    save(window, &dir.join("unsaved-redline.pdf"));
    seen(&["Inhibit", "Uninhibit"]);
    shot(window, "saved-redline.png");

    // Back before the save is a change as well.
    tap(mouse, window, "Undo");
    seen(&["Inhibit", "Uninhibit", "Inhibit"]);
    window.close();
    wait("question", || question(window).is_some());
    settle();
    let ask = question(window).unwrap();
    assert_eq!(ask.heading().as_deref(), Some("Close without saving?"));
    shot(window, "close.png");
    find_button(&ask, "Close").unwrap().emit_clicked();
    wait("closed", || sign_app::app::sign_windows(app).is_empty());
    seen(&["Inhibit", "Uninhibit", "Inhibit", "Uninhibit"]);
    close_all(app);
}

/// One page of 11 x 17 inches that is a picture of `dpi` points per inch, in color,
/// as a scanner makes it: paper that is not quite white, and a drawing on it.
fn scan(path: &Path, dpi: usize) {
    let (w, h) = (17 * dpi, 11 * dpi);
    // The same strip again and again, or making it would take longer than the test.
    let strip = dpi / 2;
    let mut pixels = Vec::with_capacity(w * h * 3);
    let mut noise = 1_u32;
    for y in 0..strip {
        for x in 0..w {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let paper = 236 + (noise >> 28) as u8;
            let is_line = y % 75 < 4 || (x + y) % 311 < 5;
            pixels.extend(if is_line {
                [40, 60, 120]
            } else {
                [paper, paper, paper - 8]
            });
        }
    }
    while pixels.len() < w * h * 3 {
        pixels.extend_from_within(..w * strip * 3);
    }
    let picture = gdk_pixbuf::Pixbuf::from_mut_slice(
        pixels,
        gdk_pixbuf::Colorspace::Rgb,
        false,
        8,
        w as i32,
        h as i32,
        (w * 3) as i32,
    );
    let jpeg = picture
        .save_to_bufferv("jpeg", &[("quality", "85")])
        .unwrap();
    println!(
        "SPEED scan: {w} x {h} points, {} MB",
        jpeg.len() / 1_000_000
    );
    let show = "q 1224 0 0 792 0 0 cm /I Do Q";
    let objects: [Vec<u8>; 5] = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1224 792] /Contents 4 0 R \
          /Resources << /XObject << /I 5 0 R >> >> >>"
            .to_vec(),
        format!("<< /Length {} >>\nstream\n{show}\nendstream", show.len()).into_bytes(),
        [
            format!(
                "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /BitsPerComponent 8 \
                 /ColorSpace /DeviceRGB /Filter /DCTDecode /Length {} >>\nstream\n",
                jpeg.len()
            )
            .into_bytes(),
            jpeg,
            b"\nendstream".to_vec(),
        ]
        .concat(),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut table = String::from("xref\n0 6\n0000000000 65535 f \n");
    for (i, object) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        out.extend(object);
        out.extend(b"\nendobj\n");
    }
    let start = out.len();
    table += &format!("trailer << /Size 6 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n");
    out.extend(table.bytes());
    std::fs::write(path, out).unwrap();
}

/// How long after a movement of the mouse the line is painted, in order.
fn behind(mouse: &Pointer, window: &SignWindow, y: f64) -> Vec<Duration> {
    let arrived: Rc<Cell<bool>> = Rc::default();
    let painted: Rc<Cell<bool>> = Rc::default();
    let motion = gtk::EventControllerMotion::builder()
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    motion.connect_motion({
        let arrived = arrived.clone();
        move |_, _, _| arrived.set(true)
    });
    window.add_controller(motion.clone());
    let clock = window.frame_clock().unwrap();
    let id = clock.connect_after_paint({
        let (arrived, painted) = (arrived.clone(), painted.clone());
        move |_| painted.set(arrived.get())
    });
    let (x, y) = spot(window, 0, 100.0, y);
    mouse.go(x, y);
    mouse.button(true);
    let mut all: Vec<_> = (0..40)
        .map(|_| {
            arrived.set(false);
            painted.set(false);
            let start = Instant::now();
            mouse.by(12.0, 2.0);
            while !painted.get() && start.elapsed() < Duration::from_secs(5) {
                pump();
                std::thread::sleep(Duration::from_micros(200));
            }
            start.elapsed()
        })
        .collect();
    mouse.button(false);
    clock.disconnect(id);
    window.remove_controller(&motion);
    all.sort_unstable();
    all
}

/// Prints how far the pen is behind on a plain page and on a heavy scan. Stops only
/// if it is far too slow, because every computer is different.
pub fn speed(app: &adw::Application, dir: &Path) {
    let mouse = &Pointer::new();
    for (name, dpi) in [("a scan of 75 dpi", 75), ("a scan of 600 dpi", 600)] {
        let path = dir.join(format!("scan-{dpi}.pdf"));
        scan(&path, dpi);
        let start = Instant::now();
        let window = &ready(app, &path);
        println!("SPEED {name}: {:.1?} until the page shows", start.elapsed());
        window.editor().set_mode(Mode::Draw(Tool::Pen));
        let report = |what: &str, y: f64| {
            let all = behind(mouse, window, y);
            let (middle, most) = (all[all.len() / 2], all[all.len() - 1]);
            println!("SPEED {name}, {what}: {middle:.1?} behind, at most {most:.1?}");
            assert!(middle < Duration::from_millis(400), "{middle:?}");
        };
        report("fit width, first line", 100.0);
        for i in 0..20 {
            line(
                mouse,
                window,
                (80.0, 120.0 + f64::from(i) * 8.0),
                (700.0, 130.0),
            );
        }
        report("fit width, 21 lines", 200.0);
        for _ in 0..3 {
            let start = Instant::now();
            button(window, "Zoom in").emit_clicked();
            pump();
            wait("page again", || rendered(window).contains(&0));
            println!("SPEED {name}: {:.1?} to zoom in", start.elapsed());
        }
        settle();
        report("zoomed in 3 times", 200.0);
        close_all(app);
    }
}
