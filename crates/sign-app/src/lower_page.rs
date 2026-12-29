// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Shows the page on the lower screen, for writing on it with that pen.

use adw::prelude::*;
use gtk::{gdk, glib};

use crate::{
    document::Document,
    editor::{Editor, Mode},
    lower_screen,
    viewer::Viewer,
};

/// Opens the window at `page`. `closed` runs once when it goes away.
pub fn open(
    app: &gtk::Application,
    document: &Document,
    editor: &Editor,
    page: usize,
    closed: impl Fn() + 'static,
) -> gtk::Window {
    let viewer = Viewer::new();
    viewer.set_document(document);
    editor.attach(&viewer);
    editor.set_mode(Mode::Draw);

    let bar = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(8)
        .margin_end(8)
        .valign(gtk::Align::Center)
        .build();
    let button = |label: &str, run: Box<dyn Fn()>| {
        let b = gtk::Button::builder()
            .label(label)
            .width_request(150)
            .height_request(72)
            .focus_on_click(false)
            .build();
        b.connect_clicked(move |_| run());
        bar.append(&b);
        b
    };
    let v = viewer.clone();
    button("Page up", Box::new(move || v.page_up()));
    let v = viewer.clone();
    button("Page down", Box::new(move || v.page_down()));
    let e = editor.clone();
    let erase = button(
        "Erase",
        Box::new(move || {
            let next = if e.mode() == Mode::Erase {
                Mode::Draw
            } else {
                Mode::Erase
            };
            e.set_mode(next);
        }),
    );
    erase.set_tooltip_text(Some("Switch between writing and erasing"));
    let e = editor.clone();
    button("Undo", Box::new(move || e.undo()));

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.append(viewer.widget());
    row.append(&bar);
    let window = gtk::Window::builder()
        .application(app)
        .title("Page")
        .default_width(1100)
        .default_height(560)
        .child(&row)
        .build();
    let weak = window.downgrade();
    button(
        "Done",
        Box::new(move || {
            if let Some(w) = weak.upgrade() {
                w.close();
            }
        }),
    )
    .add_css_class("suggested-action");

    let keys = gtk::EventControllerKey::new();
    let weak = window.downgrade();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gdk::Key::Escape
            && let Some(w) = weak.upgrade()
        {
            w.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(keys);
    window.connect_close_request({
        let editor = editor.clone();
        let viewer = viewer.clone();
        move |_| {
            editor.detach(&viewer);
            if matches!(editor.mode(), Mode::Draw | Mode::Erase) {
                editor.set_mode(Mode::Select);
            }
            closed();
            glib::Propagation::Proceed
        }
    });
    if let Some(m) = lower_screen::find() {
        window.fullscreen_on_monitor(&m);
    }
    window.present();
    // The pages only have a size once the window does, which takes a few frames.
    let frames = std::cell::Cell::new(0);
    window.add_tick_callback(move |window, _| {
        frames.set(frames.get() + 1);
        let settled = window.width() > 0 && frames.get() > 10;
        if (settled && viewer.show_page(page)) || frames.get() > 300 {
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
    window
}
