// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The whole signing flow with a real mouse on two screens.

use std::path::Path;

use adw::prelude::*;
use gtk::graphene;
use ink_core::{Point, Rect};
use sign_app::{editor::Mode, marks::Kind, window::SignWindow};

use super::{buttons, close_all, open, pointer::Pointer, rendered, settle, shot, wait, window_for};

/// Desktop position of the lower screen in the test session.
pub const LOWER_TOP: f64 = 800.0;

/// Where a spot on a page is on the desktop. The window must be fullscreen on
/// the first screen, so that its corner is at 0, 0.
fn spot(window: &SignWindow, page: usize, x: f64, y: f64) -> (f64, f64) {
    let view = window.viewer().pages()[page].clone();
    let scale = view.view_scale();
    let p = view
        .compute_point(
            window,
            &graphene::Point::new((x * scale) as f32, (y * scale) as f32),
        )
        .unwrap();
    (f64::from(p.x()), f64::from(p.y()))
}

pub fn middle_of(widget: &impl IsA<gtk::Widget>, root: &impl IsA<gtk::Widget>) -> (f64, f64) {
    let b = widget.compute_bounds(root).unwrap();
    (f64::from(b.center().x()), f64::from(b.center().y()))
}

pub fn button(root: &impl IsA<gtk::Widget>, label: &str) -> gtk::Button {
    let mut found = Vec::new();
    buttons(root.upcast_ref(), &mut found);
    found
        .into_iter()
        .find(|b| b.label().as_deref() == Some(label))
        .unwrap_or_else(|| panic!("no button {label}"))
}

pub fn ready(app: &adw::Application, path: &Path) -> SignWindow {
    open(app, path);
    let window = window_for(app, path);
    // GNOME opens windows on the screen with the mouse, which may be the lower one.
    let screens = gtk::gdk::Display::default().unwrap().monitors();
    let main = (0..screens.n_items())
        .filter_map(|i| screens.item(i).and_downcast::<gtk::gdk::Monitor>())
        .find(|m| m.connector().as_deref() == Some("Meta-0"))
        .unwrap();
    window.fullscreen_on_monitor(&main);
    wait("file checked", || window.can_sign());
    settle();
    wait("page shown", || rendered(&window).contains(&0));
    window
}

pub fn box_window(window: &SignWindow) -> gtk::Window {
    window
        .with_signing_box(|b| b.window().clone())
        .expect("no signing box")
}

/// Where a spot in a window on the lower screen is on the desktop.
pub fn on_desktop(window: &gtk::Window, (x, y): (f64, f64)) -> (f64, f64) {
    if window.is_fullscreen() {
        return (x, y + LOWER_TOP);
    }
    let (screen, at) = sign_app::shell::where_is(&window.title().unwrap()).unwrap();
    let top = if screen == "Meta-1" { LOWER_TOP } else { 0.0 };
    (f64::from(at.x) + x, f64::from(at.y) + y + top)
}

/// Writes something in the open signing box.
pub fn scribble(mouse: &Pointer, sign: &gtk::Window) {
    let line = [(100.0, 90.0), (200.0, 190.0), (300.0, 90.0), (400.0, 150.0)];
    mouse.drag(&line.map(|p| on_desktop(sign, p)));
}

pub fn press(mouse: &Pointer, root: &gtk::Window, label: &str) {
    let (x, y) = on_desktop(root, middle_of(&button(root, label), root));
    mouse.click(x, y);
}

/// Clicks the middle of the first page, without the mouse.
pub fn place_target(window: &SignWindow) {
    let at = Point::new(300.0, 400.0);
    window
        .editor()
        .choose(0, ink_core::placement::Target::Click(at));
}

/// The box around the ink on a page of a saved file, in points.
fn ink_in(path: &Path, page: i32) -> Option<Rect> {
    const SCALE: f64 = 2.0;
    let bytes = gtk::glib::Bytes::from_owned(std::fs::read(path).unwrap());
    let pdf = poppler::Document::from_bytes(&bytes, None).unwrap();
    let page = pdf.page(page).unwrap();
    let (w, h) = page.size();
    let (w, h) = ((w * SCALE) as i32, (h * SCALE) as i32);
    let surface = gtk::cairo::ImageSurface::create(gtk::cairo::Format::Rgb24, w, h).unwrap();
    {
        let cr = gtk::cairo::Context::new(&surface).unwrap();
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.paint().unwrap();
        cr.scale(SCALE, SCALE);
        page.render(&cr);
    }
    let stride = surface.stride() as usize;
    let data = surface.take_data().unwrap();
    let mut found: Option<Rect> = None;
    for (i, p) in data.as_chunks::<4>().0.iter().enumerate() {
        let near = |v: u8, want: i32| (i32::from(v) - want).abs() < 14;
        if near(p[0], 41) && near(p[1], 10) && near(p[2], 10) {
            let x = (i % (stride / 4)) as f64 / SCALE;
            let y = (i / (stride / 4)) as f64 / SCALE;
            let here = Rect::from_corners(Point::new(x, y), Point::new(x, y));
            found = Some(found.map_or(here, |f| Rect {
                x0: f.x0.min(x),
                y0: f.y0.min(y),
                x1: f.x1.max(x),
                y1: f.y1.max(y),
            }));
        }
    }
    found
}

fn close_to(a: &Rect, b: &Rect, by: f64) {
    for (a, b) in [(a.x0, b.x0), (a.y0, b.y0), (a.x1, b.x1), (a.y1, b.y1)] {
        assert!((a - b).abs() < by, "{a} is not {b}");
    }
}

pub fn sign(app: &adw::Application, dir: &Path) {
    let mouse = Pointer::new();
    click_sign_move_save(app, dir, &mouse);
    drag_a_box_and_cancel(app, dir, &mouse);
}

pub fn draw(app: &adw::Application, dir: &Path) {
    let mouse = Pointer::new();
    draw_erase_undo(app, dir, &mouse);
    warns_about_a_digital_signature(app, dir);
    asks_for_a_file_first(app);
}

fn click_sign_move_save(app: &adw::Application, dir: &Path, mouse: &Pointer) {
    let path = dir.join("contract.pdf");
    let original = test_pdfs::cropped(90);
    std::fs::write(&path, &original).unwrap();
    let window = ready(app, &path);

    // As the toolbar does it.
    app.activate_action("add-signature", None);
    settle();
    assert_eq!(window.editor().mode(), Mode::Place);
    shot(&window, "place.png");
    let (x, y) = spot(&window, 0, 250.0, 200.0);
    mouse.click(x, y);
    assert_eq!(window.editor().mode(), Mode::Sign);

    let sign = box_window(&window);
    wait("box on the lower screen", || {
        sign_app::shell::where_is(&sign.title().unwrap())
            .is_some_and(|(screen, at)| screen == "Meta-1" && at.y > 50)
    });
    settle();
    assert!(!button(&sign, "Accept").is_sensitive());
    scribble(mouse, &sign);
    assert!(button(&sign, "Accept").is_sensitive());
    press(mouse, &sign, "Clear");
    assert!(!button(&sign, "Accept").is_sensitive());
    scribble(mouse, &sign);
    if let Some(folder) = std::env::var_os("INKDOCK_UI_SHOTS") {
        super::screenshot(&sign, &Path::new(&folder).join("box.png"));
    }
    press(mouse, &sign, "Accept");

    let items = window.editor().items();
    assert_eq!(items.len(), 1);
    let placed = items[0].rect;
    assert!(
        placed.center().distance(Point::new(250.0, 200.0)) < 1.0,
        "{placed:?}"
    );
    let shape = items[0].bounds.width() / items[0].bounds.height();
    assert!((placed.width() / placed.height() - shape).abs() < 1e-6);
    shot(&window, "placed.png");

    // Move it, then make it larger by a corner.
    let (dx, dy) = (60.0, 45.0);
    mouse.drag(&[(x, y), (x + dx, y + dy)]);
    let scale = window.viewer().view_scale();
    let moved = window.editor().items()[0].rect;
    assert!((moved.x0 - placed.x0 - dx / scale).abs() < 1.0, "{moved:?}");
    let corner = spot(&window, 0, moved.x1, moved.y1);
    mouse.drag(&[corner, (corner.0 + 60.0, corner.1 + 30.0)]);
    let larger = window.editor().items()[0].rect;
    assert!(larger.width() > moved.width() + 10.0);
    assert!((larger.width() / larger.height() - shape).abs() < 1e-6);
    assert!((larger.x0 - moved.x0).abs() < 1e-6);

    WidgetExt::activate_action(&window, "win.save", None).unwrap();
    let saved = dir.join("contract-signed.pdf");
    wait("saved", || saved.exists() && !window.editor().unsaved());
    close_to(
        &ink_in(&saved, 0).expect("no ink in the saved file"),
        &larger,
        1.5,
    );
    assert_eq!(
        std::fs::read(&path).unwrap(),
        original,
        "the original changed"
    );
    shot(&window, "saved.png");

    // A second save gets its own name.
    let first = std::fs::read(&saved).unwrap();
    WidgetExt::activate_action(&window, "win.save", None).unwrap();
    wait("saved again", || dir.join("contract-signed-2.pdf").exists());
    assert_eq!(std::fs::read(&saved).unwrap(), first);

    // Delete leaves nothing to save.
    window.editor().delete_selected();
    assert!(window.editor().is_empty());
    settle();
    close_all(app);
}

fn drag_a_box_and_cancel(app: &adw::Application, dir: &Path, mouse: &Pointer) {
    let path = dir.join("drag.pdf");
    std::fs::write(&path, test_pdfs::simple()).unwrap();
    let window = ready(app, &path);
    let area = Rect {
        x0: 100.0,
        y0: 100.0,
        x1: 400.0,
        y1: 160.0,
    };
    let from = spot(&window, 0, area.x0, area.y0);
    let to = spot(&window, 0, area.x1, area.y1);

    window.add_signature();
    mouse.drag(&[from, to]);
    settle();
    let sign = box_window(&window);
    scribble(mouse, &sign);
    press(mouse, &sign, "Cancel");
    assert!(window.editor().is_empty());
    assert_eq!(window.editor().mode(), Mode::Select);

    window.add_signature();
    mouse.drag(&[from, to]);
    settle();
    let sign = box_window(&window);
    scribble(mouse, &sign);
    press(mouse, &sign, "Accept");
    let r = window.editor().items()[0].rect;
    assert!(r.x0 > area.x0 - 1.0 && r.x1 < area.x1 + 1.0, "{r:?}");
    assert!(r.y0 > area.y0 - 1.0 && r.y1 < area.y1 + 1.0, "{r:?}");
    assert!(r.center().distance(area.center()) < 1.0);

    // Closing with unsaved work asks first.
    window.close();
    settle();
    let ask = window
        .visible_dialog()
        .and_downcast::<adw::AlertDialog>()
        .unwrap();
    assert_eq!(ask.heading().as_deref(), Some("Close without saving?"));
    // One real press is enough for each answer.
    let click = |label: &str| {
        let ask = question(&window).expect("no question");
        let (x, y) = middle_of(&button(&ask, label), &window);
        mouse.click(x, y);
    };
    click("Cancel");
    wait("question closed", || question(&window).is_none());
    settle();
    assert!(window.is_visible());
    assert_eq!(window.editor().items().len(), 1);
    window.close();
    settle();
    click("Close");
    wait("closed", || sign_app::app::sign_windows(app).is_empty());
    close_all(app);
}

fn draw_erase_undo(app: &adw::Application, dir: &Path, mouse: &Pointer) {
    let path = dir.join("draw.pdf");
    std::fs::write(&path, test_pdfs::rotated(270)).unwrap();
    let window = ready(app, &path);
    window.editor().set_mode(Mode::Draw);
    let line = [
        spot(&window, 0, 100.0, 100.0),
        spot(&window, 0, 300.0, 140.0),
    ];
    mouse.drag(&line);
    let items = window.editor().items();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].kind, Kind::Drawing);
    let want = Rect {
        x0: 100.0,
        y0: 100.0,
        x1: 300.0,
        y1: 140.0,
    };
    close_to(&items[0].rect, &want, 3.0);

    window.editor().set_mode(Mode::Erase);
    let (x, y) = spot(&window, 0, 200.0, 120.0);
    mouse.drag(&[(x, y - 40.0), (x, y + 40.0)]);
    assert!(window.editor().is_empty());
    window.editor().undo();
    assert_eq!(window.editor().items().len(), 1);

    WidgetExt::activate_action(&window, "win.save", None).unwrap();
    let saved = dir.join("draw-signed.pdf");
    wait("saved", || saved.exists() && !window.editor().unsaved());
    close_to(&ink_in(&saved, 0).unwrap(), &want, 3.0);

    // The same page on the lower screen.
    WidgetExt::activate_action(&window, "win.lower-screen", None).unwrap();
    let lower = window.lower_window().unwrap();
    wait("page on the lower screen", || {
        lower.is_fullscreen() && lower.width() == 1920
    });
    settle();
    let at = LOWER_TOP + 250.0;
    mouse.drag(&[(500.0, at), (900.0, at)]);
    assert_eq!(window.editor().items().len(), 2);
    if let Some(folder) = std::env::var_os("INKDOCK_UI_SHOTS") {
        super::screenshot(&lower, &Path::new(&folder).join("lower.png"));
    }
    press(mouse, &lower, "Done");
    assert!(window.lower_window().is_none());
    assert_eq!(window.editor().mode(), Mode::Select);
    close_all(app);
}

/// Puts a small filled shape on page 1, without the mouse.
fn place_ink(window: &SignWindow, at: Point) {
    window.editor().set_mode(Mode::Place);
    window
        .editor()
        .choose(0, ink_core::placement::Target::Click(at));
    settle();
    assert!(
        window
            .editor()
            .finish_signature(sign_app::signing_box::Signature {
                shapes: vec![vec![
                    Point::new(0.0, 0.0),
                    Point::new(90.0, 0.0),
                    Point::new(0.0, 30.0)
                ]],
                bounds: Rect {
                    x0: 0.0,
                    y0: 0.0,
                    x1: 90.0,
                    y1: 30.0
                },
            })
    );
}

fn question(window: &SignWindow) -> Option<adw::AlertDialog> {
    window.visible_dialog().and_downcast()
}

/// Presses Save and returns the question that follows.
fn save_and_wait(window: &SignWindow) -> adw::AlertDialog {
    WidgetExt::activate_action(window, "win.save", None).unwrap();
    wait("question", || question(window).is_some());
    settle();
    question(window).unwrap()
}

fn answer(window: &SignWindow, label: &str) {
    button(&question(window).unwrap(), label).emit_clicked();
    wait("question closed", || question(window).is_none());
    settle();
}

/// Names of the fields in a saved file.
fn fillable(path: &Path) -> Vec<String> {
    let out = std::process::Command::new("qpdf")
        .args(["--json", "--json-key=acroform"])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .filter_map(|l| l.trim().strip_prefix("\"fullname\": \""))
        .map(|l| l.trim_end_matches(['"', ',']).to_owned())
        .collect()
}

/// Ink on a form field asks first, naming the field, and changes only that one.
pub fn fields(app: &adw::Application, dir: &Path) {
    let path = dir.join("form.pdf");
    let original = test_pdfs::busy_form(&test_pdfs::FormParts::default());
    std::fs::write(&path, &original).unwrap();
    let saved = dir.join("form-signed.pdf");
    let window = ready(app, &path);
    place_ink(&window, Point::new(250.0, 172.0));

    let ask = save_and_wait(&window);
    assert!(
        ask.body().contains("\"Full name\" (page 1)"),
        "{}",
        ask.body()
    );
    assert_eq!(ask.default_response().as_deref(), Some("cancel"));
    shot(&window, "field.png");
    answer(&window, "Cancel");
    assert!(!saved.exists() && window.editor().unsaved());

    save_and_wait(&window);
    answer(&window, "Save a copy");
    wait("saved", || saved.exists() && !window.editor().unsaved());
    let names = fillable(&saved);
    assert!(!names.iter().any(|n| n == "person.name"), "{names:?}");
    assert!(names.iter().any(|n| n == "person.city"), "{names:?}");
    assert!(ink_in(&saved, 0).is_some());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    close_all(app);

    // An empty signature field: keep it, then remove it.
    let path = dir.join("contract-form.pdf");
    std::fs::write(&path, &original).unwrap();
    let window = ready(app, &path);
    place_ink(&window, Point::new(200.0, 660.0));
    let ask = save_and_wait(&window);
    assert!(ask.body().contains("certificate") && ask.body().contains("\"sig\""));
    shot(&window, "signature-field.png");
    answer(&window, "Keep field and save");
    let kept = dir.join("contract-form-signed.pdf");
    wait("saved", || kept.exists() && !window.is_saving());
    assert!(fillable(&kept).iter().any(|n| n == "sig"));
    save_and_wait(&window);
    answer(&window, "Remove field and save");
    let removed = dir.join("contract-form-signed-2.pdf");
    wait("saved again", || removed.exists() && !window.is_saving());
    assert!(!fillable(&removed).iter().any(|n| n == "sig"));
    assert!(ink_in(&removed, 0).is_some());
    close_all(app);

    // Not safe to flatten: says why and leaves the field alone.
    let path = dir.join("xfa.pdf");
    let xfa = test_pdfs::FormParts {
        acroform: "/XFA (x)",
        ..Default::default()
    };
    std::fs::write(&path, test_pdfs::busy_form(&xfa)).unwrap();
    let window = ready(app, &path);
    place_ink(&window, Point::new(250.0, 172.0));
    let ask = save_and_wait(&window);
    assert!(ask.body().contains("contains XFA data"), "{}", ask.body());
    answer(&window, "Save a copy");
    let saved = dir.join("xfa-signed.pdf");
    wait("saved", || saved.exists() && !window.is_saving());
    assert!(fillable(&saved).iter().any(|n| n == "person.name"));
    close_all(app);
}

fn warns_about_a_digital_signature(app: &adw::Application, dir: &Path) {
    let path = dir.join("sealed.pdf");
    std::fs::write(&path, test_pdfs::signed().unwrap()).unwrap();
    let window = ready(app, &path);
    place_ink(&window, Point::new(200.0, 200.0));
    let ask = save_and_wait(&window);
    assert_eq!(
        ask.heading().as_deref(),
        Some("Digital signature will break")
    );
    assert_eq!(ask.default_response().as_deref(), Some("cancel"));
    shot(&window, "warning.png");
    button(&ask, "Cancel").emit_clicked();
    settle();
    assert!(!dir.join("sealed-signed.pdf").exists());
    close_all(app);
}

fn asks_for_a_file_first(app: &adw::Application) {
    app.activate_action("add-signature", None);
    settle();
    let windows = sign_app::app::sign_windows(app);
    assert_eq!(windows.len(), 1);
    assert!(windows[0].is_empty());
    close_all(app);
}
