// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Window tests. They open real windows, so they are ignored by default and
//! run by tests/ui.sh inside a private headless session.

// Helpers outside the test function may fail loudly too.
#![allow(clippy::unwrap_used)]

#[path = "support/boxes.rs"]
mod boxes;
#[path = "support/pointer.rs"]
mod pointer;
#[path = "support/redlining.rs"]
mod redlining;
#[path = "support/screens.rs"]
mod screens;
#[path = "support/signing.rs"]
mod signing;
#[path = "support/sketching.rs"]
mod sketching;
#[path = "support/zooming.rs"]
mod zooming;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};
use sign_app::app::sign_windows;
use sign_app::window::SignWindow;

const SECOND: Duration = Duration::from_secs(1);

/// A small PDF with a line of text and a frame on each page. Sizes repeat.
fn pdf(path: &Path, sizes: &[(u32, u32)], count: usize) {
    let kids: String = (0..count).map(|i| format!("{} 0 R ", 4 + 2 * i)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Count {count} /Kids [{kids}] >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    for i in 0..count {
        let (width, height) = sizes[i % sizes.len()];
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] \
             /Resources << /Font << /F 3 0 R >> >> /Contents {} 0 R >>",
            5 + 2 * i
        ));
        let content = format!(
            "20 20 {} {} re S BT /F 28 Tf 48 {} Td (Test page {}) Tj ET",
            width - 40,
            height - 40,
            height - 72,
            i + 1
        );
        objects.push(format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ));
    }

    let mut out = String::from("%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        let _ = write!(out, "{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    let xref = out.len();
    let _ = write!(out, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in offsets {
        let _ = writeln!(out, "{offset:010} 00000 n ");
    }
    let _ = write!(
        out,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    );
    std::fs::write(path, out).unwrap();
}

fn pump() {
    let context = glib::MainContext::default();
    for _ in 0..200 {
        if !context.iteration(false) {
            break;
        }
    }
}

/// Runs the main loop until the condition holds.
#[track_caller]
fn wait(what: &str, condition: impl Fn() -> bool) {
    let start = Instant::now();
    while !condition() {
        assert!(start.elapsed() < 10 * SECOND, "timed out: {what}");
        pump();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn settle() {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(300) {
        pump();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn open(app: &adw::Application, path: &Path) {
    app.open(&[gio::File::for_path(path)], "");
}

fn window_for(app: &adw::Application, path: &Path) -> SignWindow {
    let key = std::fs::canonicalize(path).unwrap();
    sign_windows(app)
        .into_iter()
        .find(|window| window.file_key().as_ref() == Some(&key))
        .expect("no window for the file")
}

fn rendered(window: &SignWindow) -> Vec<usize> {
    window
        .viewer()
        .pages()
        .iter()
        .filter(|page| page.rendered_size().is_some())
        .map(|page| page.page_index())
        .collect()
}

fn close_all(app: &adw::Application) {
    for window in sign_windows(app) {
        window.destroy();
    }
    pump();
}

/// The open password prompt: its dialog and entry.
fn prompt(window: &SignWindow) -> Option<(adw::AlertDialog, gtk::PasswordEntry)> {
    let dialog = window.visible_dialog().and_downcast::<adw::AlertDialog>()?;
    let entry = dialog.extra_child().and_downcast::<gtk::PasswordEntry>()?;
    Some((dialog, entry))
}

/// Presses a button of the password prompt, as the user would.
fn press(window: &SignWindow, label: &str) {
    let (dialog, _) = prompt(window).expect("no password prompt");
    let mut found = Vec::new();
    buttons(dialog.upcast_ref(), &mut found);
    found
        .iter()
        .find(|button| button.label().as_deref() == Some(label))
        .expect("no such button")
        .emit_clicked();
    pump();
}

fn answer(window: &SignWindow, password: &str) {
    prompt(window)
        .expect("no password prompt")
        .1
        .set_text(password);
    press(window, "Open");
}

fn screenshot(window: &impl IsA<gtk::Window>, path: &Path) {
    let window = window.upcast_ref::<gtk::Window>();
    let (width, height) = (window.width(), window.height());
    let paintable = gtk::WidgetPaintable::new(Some(window));
    let snapshot = gtk::Snapshot::new();
    let scale = window.surface().map_or(1.0, |surface| surface.scale());
    snapshot.scale(scale as f32, scale as f32);
    paintable.snapshot(&snapshot, f64::from(width), f64::from(height));
    let node = snapshot.to_node().expect("nothing was drawn");
    let renderer = window.renderer().expect("window has no renderer");
    renderer
        .render_texture(node, None)
        .save_to_png(path)
        .unwrap();
}

fn shot(window: &SignWindow, name: &str) {
    if let Some(folder) = std::env::var_os("INKDOCK_UI_SHOTS") {
        settle();
        screenshot(window, &PathBuf::from(folder).join(name));
    }
}

fn buttons(widget: &gtk::Widget, found: &mut Vec<gtk::Button>) {
    if let Some(button) = widget.downcast_ref::<gtk::Button>() {
        found.push(button.clone());
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        buttons(&widget, found);
        child = widget.next_sibling();
    }
}

/// The app and a folder for files. GTK allows one per process, so tests/ui.sh
/// runs each test in its own private session.
fn start() -> (adw::Application, PathBuf) {
    assert!(
        std::env::var_os("INKDOCK_UI_TEST").is_some(),
        "run tests/ui.sh, which makes a private session"
    );
    let dir = PathBuf::from(std::env::var_os("TMPDIR").unwrap()).join("pdfs");
    std::fs::create_dir_all(&dir).unwrap();
    let app = sign_app::build_app();
    app.register(gio::Cancellable::NONE).unwrap();
    (app, dir)
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn signing_flow() {
    let (app, dir) = start();
    signing::sign(&app, &dir);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn box_sizes() {
    let (app, dir) = start();
    boxes::sizes(&app, &dir);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn box_by_finger() {
    let (app, dir) = start();
    boxes::handles(&app, &dir, true);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn box_by_mouse() {
    let (app, dir) = start();
    boxes::handles(&app, &dir, false);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn box_without_extension() {
    let (app, dir) = start();
    boxes::without_extension(&app, &dir, "Meta-1");
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn box_screen_off() {
    let (app, dir) = start();
    boxes::screen_off(&app, &dir);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn box_without_lower_screen() {
    let (app, dir) = start();
    boxes::without_extension(&app, &dir, "Meta-0");
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn fields_flow() {
    let (app, dir) = start();
    signing::fields(&app, &dir);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn redline_flow() {
    let (app, dir) = start();
    redlining::tools(&app, &dir);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn redline_foreign() {
    let (app, dir) = start();
    redlining::foreign(&app, &dir);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn redline_narrow() {
    let (app, dir) = start();
    redlining::narrow(&app, &dir);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn redline_speed() {
    let (app, dir) = start();
    redlining::speed(&app, &dir);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn redline_unsaved() {
    let (app, dir) = start();
    redlining::unsaved(&app, &dir);
    signing::warns_about_a_digital_signature(&app, &dir);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_flow() {
    let (app, dir) = start();
    sketching::flow(&app, &dir);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_colors() {
    let (app, dir) = start();
    sketching::colors(&app, &dir);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_colors_from_before() {
    let (app, _) = start();
    sketching::colors_from_before(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_colors_held() {
    let (app, _) = start();
    sketching::colors_held(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_colors_changed() {
    let (app, _) = start();
    sketching::colors_changed(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_colors_while_held() {
    let (app, _) = start();
    sketching::colors_while_held(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_beside_signing() {
    let (app, dir) = start();
    sketching::beside_signing(&app, &dir);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_screen_off() {
    let (app, _dir) = start();
    sketching::on_main_screen(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_without_extension() {
    let (app, _dir) = start();
    sketching::without_extension(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_pan() {
    let (app, _) = start();
    sketching::pan(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_view() {
    let (app, _) = start();
    sketching::view(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn screens_sketch() {
    let (app, _dir) = start();
    screens::sketch(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn screens_lid() {
    let (app, _) = start();
    screens::lid(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn screens_signing() {
    let (app, dir) = start();
    screens::signing(&app, &dir);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn screens_without_extension() {
    let (app, _dir) = start();
    screens::without_extension(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn viewing() {
    let (app, dir) = start();
    let simple = dir.join("simple.pdf");
    pdf(&simple, &[(595, 842), (842, 595), (300, 300)], 3);
    let long = dir.join("long.pdf");
    pdf(&long, &[(595, 842), (612, 792)], 500);
    let secret = dir.join("secret.pdf");
    let done = Command::new("qpdf")
        .args(["--encrypt", "--user-password=right", "--owner-password=own"])
        .args(["--bits=256", "--"])
        .args([&simple, &secret])
        .status()
        .unwrap();
    assert!(done.success());
    let garbage = dir.join("garbage.pdf");
    std::fs::write(&garbage, "this is not a PDF").unwrap();

    // Started without a file.
    app.activate();
    pump();
    let windows = sign_windows(&app);
    assert_eq!(windows.len(), 1);
    let empty = windows[0].clone();
    assert!(empty.is_empty());
    assert_eq!(empty.message().as_deref(), Some("InkDock Sign"));
    shot(&empty, "empty.png");

    // A simple file takes over the empty window.
    open(&app, &simple);
    let window = window_for(&app, &simple);
    assert_eq!(window, empty);
    wait("first page rendered", || rendered(&window).contains(&0));
    assert_eq!(window.page_indicator(), "1 / 3");
    assert_eq!(window.message(), None);
    let viewer = window.viewer().clone();
    let fitted = viewer.view_scale();
    let width = f64::from(viewer.widget().width());
    assert!(
        (fitted - (width - 24.0) / 842.0).abs() < 0.01,
        "not fit width: {fitted} in {width}"
    );
    let page = viewer.pages()[1].clone();
    assert_eq!(page.page_index(), 1);
    assert_eq!(page.width(), (842.0 * page.view_scale()).round() as i32);
    assert_eq!(page.height(), (595.0 * page.view_scale()).round() as i32);

    // The overlay gets page points and is drawn over the page.
    let seen = std::rc::Rc::new(std::cell::Cell::new(0.0));
    let report = seen.clone();
    viewer.pages()[0].set_overlay(Box::new(move |cr, scale| {
        report.set(scale);
        cr.set_source_rgba(0.1, 0.3, 0.9, 0.8);
        cr.rectangle(100.0, 200.0, 150.0, 60.0);
        let _ = cr.fill();
    }));
    wait("overlay drawn", || seen.get() > 0.0);
    assert_eq!(seen.get(), viewer.view_scale());
    shot(&window, "pages.png");

    // Rendered at the resolution of the device, here a fractional one.
    let scale = window.surface().unwrap().scale();
    assert_eq!(scale, 1.5, "tests/ui.sh sets this");
    let first = viewer.pages()[0].clone();
    let (pixels, _) = first.rendered_size().unwrap();
    assert!(
        (f64::from(pixels) - f64::from(first.width()) * scale).abs() <= 2.0,
        "{pixels} pixels for {} wide",
        first.width()
    );

    for button in {
        let mut found = Vec::new();
        buttons(window.upcast_ref(), &mut found);
        found
    } {
        if button.is_mapped() {
            assert!(button.height() >= 44, "button {} high", button.height());
        }
    }

    // Zoom keeps the middle of the view on the same spot.
    let v = viewer.widget().vadjustment();
    v.set_value(v.upper() / 2.0);
    settle();
    let middle = || {
        let page = viewer.pages()[viewer.current_page()].clone();
        let point = page
            .compute_point(viewer.widget(), &gtk::graphene::Point::new(0.0, 0.0))
            .unwrap();
        (viewer.widget().height() as f64 / 2.0 - f64::from(point.y())) / page.view_scale()
    };
    let (before_page, before) = (viewer.current_page(), middle());
    WidgetExt::activate_action(&window, "win.zoom-in", None).unwrap();
    settle();
    assert!(viewer.view_scale() > fitted);
    assert_eq!(viewer.current_page(), before_page);
    assert!((middle() - before).abs() < 3.0, "{before} -> {}", middle());
    WidgetExt::activate_action(&window, "win.zoom-fit", None).unwrap();
    settle();
    assert_eq!(viewer.view_scale(), fitted);

    // Opening it again focuses the same window.
    open(&app, &simple);
    open(&app, &dir.join("./simple.pdf"));
    pump();
    assert_eq!(sign_windows(&app).len(), 1);

    // So does starting the program again.
    let mut second = Command::new(env!("CARGO_BIN_EXE_inkdock-sign"))
        .arg(&simple)
        .spawn()
        .unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = second.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > 10 * SECOND {
            let _ = second.kill();
            panic!("the second program did not hand over");
        }
        pump();
    };
    assert!(status.success());
    settle();
    assert_eq!(sign_windows(&app).len(), 1);
    close_all(&app);

    // Password: wrong, then right.
    open(&app, &secret);
    let window = window_for(&app, &secret);
    wait("password prompt", || prompt(&window).is_some());
    assert!(window.document().is_none());
    shot(&window, "password.png");
    answer(&window, "wrong");
    wait("asked again", || {
        prompt(&window).is_some_and(|p| p.0.heading().as_deref() == Some("Wrong password"))
    });
    answer(&window, "right");
    wait("unlocked", || rendered(&window).contains(&0));
    assert_eq!(window.page_indicator(), "1 / 3");
    assert_eq!(window.document().unwrap().password(), Some("right"));
    close_all(&app);

    // Cancel closes the window.
    open(&app, &secret);
    let window = window_for(&app, &secret);
    wait("password prompt", || prompt(&window).is_some());
    press(&window, "Cancel");
    wait("closed", || sign_windows(&app).is_empty());

    // Not a PDF.
    open(&app, &garbage);
    pump();
    let window = sign_windows(&app)[0].clone();
    assert_eq!(window.message().as_deref(), Some("This file is not a PDF"));
    assert!(window.is_empty());
    assert_eq!(window.page_indicator(), "");
    shot(&window, "garbage.png");
    close_all(&app);

    // 500 pages open quickly and only a few are rendered.
    let start = Instant::now();
    open(&app, &long);
    let window = window_for(&app, &long);
    wait("first page rendered", || rendered(&window).contains(&0));
    let took = start.elapsed();
    println!("500 pages: first page rendered after {took:?}");
    assert!(took < 5 * SECOND, "{took:?}");
    assert_eq!(window.page_indicator(), "1 / 500");
    settle();
    assert!(rendered(&window).len() <= 4, "{:?}", rendered(&window));

    let v = window.viewer().widget().vadjustment();
    v.set_value(v.upper() / 2.0);
    wait("middle rendered", || rendered(&window).contains(&250));
    assert!(rendered(&window).len() <= 5, "{:?}", rendered(&window));
    assert!(!rendered(&window).contains(&0));
    v.set_value(v.upper());
    wait("end rendered", || rendered(&window).contains(&499));
    assert_eq!(window.page_indicator(), "500 / 500");
    WidgetExt::activate_action(&window, "win.page-up", None).unwrap();
    assert!(v.value() < v.upper() - v.page_size());
    close_all(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_lost() {
    let (app, _) = start();
    zooming::lost(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_zoom() {
    let (app, _) = start();
    zooming::buttons(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_zoom_keys() {
    let (app, _) = start();
    zooming::keys(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_pinch() {
    let (app, _) = start();
    zooming::fingers(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn screens_zoom() {
    let (app, _) = start();
    zooming::other_screen(&app);
}

#[test]
#[ignore = "opens windows: run tests/ui.sh"]
fn sketch_speed() {
    let (app, _) = start();
    zooming::speed(&app);
}
