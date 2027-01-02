// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The application: one process, one window per file.

use std::path::{Path, PathBuf};

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::{sketch_pad, window::SignWindow};

pub const APP_ID: &str = "org.inkdock.Sign";

/// Controls must be easy to hit with a finger or a pen. The shade behind the
/// pages makes their edges visible.
const CSS: &str = "button, entry { min-height: 44px; } button { min-width: 44px; }
    .pages { background-color: alpha(currentColor, 0.1); }
    button.picture { padding: 0; }
    .pdf-bar button.chosen { background: alpha(@accent_bg_color, 0.25); \
        box-shadow: inset 0 0 0 3px @accent_bg_color; }
    .button-name { padding: 6px 12px; border-radius: 8px; }
    .pdf-panel { background: #ffffff; color: #1c1c24; padding: 8px; \
        border: 2px solid #5a5a68; border-radius: 12px; }
    .pdf-panel button { padding: 4px; }
    .pdf-panel button.chosen { background: #cfe0ff; box-shadow: inset 0 0 0 3px #1a4fc4; }
    .pdf-panel .color-picker { background: #ffffff; }
    .pdf-panel .color-hint { font-size: 0.75em; }";

const ACCELS: [(&str, &[&str]); 10] = [
    ("win.open", &["<Ctrl>o"]),
    ("win.save", &["<Ctrl>s"]),
    ("win.undo", &["<Ctrl>z"]),
    ("win.redo", &["<Ctrl><Shift>z", "<Ctrl>y"]),
    (
        "win.zoom-in",
        &["<Ctrl>plus", "<Ctrl>equal", "<Ctrl>KP_Add"],
    ),
    ("win.zoom-out", &["<Ctrl>minus", "<Ctrl>KP_Subtract"]),
    ("win.zoom-fit", &["<Ctrl>0", "<Ctrl>KP_0"]),
    ("window.close", &["<Ctrl>w"]),
    ("win.page-up", &["Page_Up"]),
    ("win.page-down", &["Page_Down"]),
];

pub fn run() -> glib::ExitCode {
    build_app().run()
}

/// The application with all its handlers, not yet running.
pub fn build_app() -> adw::Application {
    glib::set_application_name("InkDock Sign");
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();

    app.connect_startup(|app| {
        load_css();
        for (action, accels) in ACCELS {
            app.set_accels_for_action(action, accels);
        }
        // Also reachable over D-Bus. The button PDF of the toolbar sends this. The
        // name is from when it started a signature, and older extensions know it.
        let sign = gio::SimpleAction::new("add-signature", None);
        let weak = app.downgrade();
        sign.connect_activate(move |_, _| {
            if let Some(app) = weak.upgrade() {
                show_pdf(&app);
            }
        });
        app.add_action(&sign);
        let sketch = gio::SimpleAction::new("sketch", None);
        let weak = app.downgrade();
        sketch.connect_activate(move |_, _| {
            if let Some(app) = weak.upgrade() {
                sketch_pad::show(&app);
            }
        });
        app.add_action(&sketch);
    });
    app.connect_activate(|app| {
        // The list starts with the window that had the focus last. A sketch is
        // opened with its own button.
        match app.windows().iter().find(|w| !sketch_pad::is_pad(*w)) {
            Some(window) => window.present(),
            None => SignWindow::new(app).present(),
        }
    });
    app.connect_open(|app, files, _hint| {
        for file in files {
            match file.path() {
                Some(path) => {
                    open_path(app, &path);
                }
                None => {
                    let window = window_for_new_file(app);
                    window.present();
                    window.show_message("Only files on this computer can be opened");
                }
            }
        }
    });
    app
}

fn load_css() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    let provider = gtk::CssProvider::new();
    provider.load_from_string(CSS);
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

/// The name under which an open file is remembered, so links and relative
/// paths to the same file count as one.
pub fn file_key(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn sign_windows(app: &adw::Application) -> Vec<SignWindow> {
    app.windows()
        .into_iter()
        .filter_map(|window| window.downcast::<SignWindow>().ok())
        .collect()
}

/// Shows the PDF used last as it is, or asks for a file if none is open.
pub fn show_pdf(app: &adw::Application) {
    // The list starts with the window that had the focus last.
    let windows = sign_windows(app);
    let window = windows
        .iter()
        .find(|w| !w.is_empty())
        .or(windows.first())
        .cloned()
        .unwrap_or_else(|| SignWindow::new(app));
    window.present();
    window.ask_for_file();
}

/// An empty window if there is one, otherwise a new one.
fn window_for_new_file(app: &adw::Application) -> SignWindow {
    sign_windows(app)
        .into_iter()
        .find(SignWindow::is_empty)
        .unwrap_or_else(|| SignWindow::new(app))
}

/// Shows the file, focusing its window if it is already open.
pub fn open_path(app: &adw::Application, path: &Path) -> SignWindow {
    let key = file_key(path);
    let existing = sign_windows(app)
        .into_iter()
        .find(|window| window.file_key().as_ref() == Some(&key));
    if let Some(window) = existing {
        window.present();
        return window;
    }
    let window = window_for_new_file(app);
    window.present();
    window.load(path);
    window
}
