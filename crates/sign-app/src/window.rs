// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! One window showing one file.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, gio, glib};
use pdf_ink::{CoveredField, FieldId};

use crate::app::{file_key, open_path};
use crate::document::{Document, DocumentError, SourceFile};
use crate::editor::{Editor, Mode};
use crate::logout::Logout;
use crate::pdf_bar::{Bar, Names, on_tap, picture};
use crate::pdf_icons::Icon;
use crate::pdf_panel::Panel;
use crate::pdf_tools::Tool;
use crate::saving::{Failure, Job, damage, to_flatten, warning};
use crate::signing_box::{self, SigningBox};
use crate::tool_window::watch_pointer;
use crate::viewer::Viewer;

const TITLE: &str = "InkDock Sign";

/// Shown by GNOME when somebody logs out.
const REASON: &str = "Marks in a PDF were not saved";

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use super::*;

    #[derive(Default)]
    pub struct SignWindow {
        /// Set while a file is shown or being asked about.
        pub key: RefCell<Option<PathBuf>>,
        pub document: RefCell<Option<std::rc::Rc<Document>>>,
        pub widgets: OnceCell<Widgets>,
        pub editor: Editor,
        /// What is special about the file. Set once it has been checked.
        pub info: RefCell<Option<pdf_ink::PdfInfo>>,
        /// The window that asks for a file is open.
        pub choosing: Cell<bool>,
        pub saving: Cell<bool>,
        pub signing: RefCell<Option<SigningBox>>,
        pub logout: std::rc::Rc<Logout>,
        pub holds_logout: Cell<bool>,
    }

    pub struct Widgets {
        pub title: adw::WindowTitle,
        pub page_label: gtk::Label,
        pub stack: gtk::Stack,
        pub status: adw::StatusPage,
        pub viewer: Viewer,
        pub toasts: adw::ToastOverlay,
        /// Shows the tools, or a hint while a signature is being placed. Both have
        /// the same height, so the page does not jump.
        pub row: gtk::Stack,
        pub hint: gtk::Label,
        pub bar: Bar,
        pub panel: std::rc::Rc<Panel>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SignWindow {
        const NAME: &'static str = "InkDockSignWindow";
        type Type = super::SignWindow;
        type ParentType = adw::ApplicationWindow;
    }

    impl ObjectImpl for SignWindow {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().build();
        }

        fn dispose(&self) {
            self.obj().close_helpers();
        }
    }
    impl WidgetImpl for SignWindow {}
    impl WindowImpl for SignWindow {
        fn close_request(&self) -> glib::Propagation {
            let window = self.obj();
            if self.editor.unsaved() {
                window.ask_discard();
                return glib::Propagation::Stop;
            }
            window.close_helpers();
            self.parent_close_request()
        }
    }
    impl ApplicationWindowImpl for SignWindow {}
    impl AdwApplicationWindowImpl for SignWindow {}
}

glib::wrapper! {
    pub struct SignWindow(ObjectSubclass<imp::SignWindow>)
        @extends adw::ApplicationWindow, gtk::ApplicationWindow, gtk::Window, gtk::Widget,
        @implements gio::ActionGroup, gio::ActionMap, gtk::Accessible, gtk::Buildable,
            gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

impl SignWindow {
    pub fn new(app: &adw::Application) -> Self {
        glib::Object::builder()
            .property("application", app)
            .property("default-width", 900)
            .property("default-height", 900)
            .property("title", TITLE)
            .build()
    }

    fn widgets(&self) -> &imp::Widgets {
        self.imp()
            .widgets
            .get()
            .expect("widgets are built with the window")
    }

    pub fn viewer(&self) -> &Viewer {
        &self.widgets().viewer
    }

    pub fn editor(&self) -> &Editor {
        &self.imp().editor
    }

    /// True once the file was checked and can be signed.
    pub fn can_sign(&self) -> bool {
        self.imp().info.borrow().is_some()
    }

    /// The open file, once it has been read and unlocked.
    pub fn document(&self) -> Option<std::rc::Rc<Document>> {
        self.imp().document.borrow().clone()
    }

    pub fn file_key(&self) -> Option<PathBuf> {
        self.imp().key.borrow().clone()
    }

    /// No file is shown or waiting for a password.
    pub fn is_empty(&self) -> bool {
        self.imp().key.borrow().is_none()
    }

    /// "3 / 12", or empty without a file.
    pub fn page_indicator(&self) -> glib::GString {
        self.widgets().page_label.label()
    }

    /// The text of the start or error page, if that is what is showing.
    pub fn message(&self) -> Option<glib::GString> {
        let widgets = self.widgets();
        (widgets.stack.visible_child_name().as_deref() == Some("status"))
            .then(|| widgets.status.title())
    }

    fn build(&self) {
        let viewer = Viewer::new();

        let editor = self.editor();
        let (guard, pens) = (editor.guard(), editor.tools());
        watch_pointer(self, guard);

        // The pages, and what lies over them.
        let stack = gtk::Stack::new();
        let over = gtk::Overlay::builder().child(&stack).build();
        let panel = Panel::new(&over, guard, pens);
        let names = Names::new(&over);

        let open = picture("Open", Icon::Open, pens);
        on_tap(&open, guard, &names, "open");
        let zoom = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        zoom.add_css_class("linked");
        for (icon, action, name) in [
            ("zoom-out-symbolic", "zoom-out", "Zoom out"),
            ("zoom-fit-best-symbolic", "zoom-fit", "Fit width"),
            ("zoom-in-symbolic", "zoom-in", "Zoom in"),
        ] {
            let button = gtk::Button::from_icon_name(icon);
            button.set_widget_name(name);
            button.set_tooltip_text(Some(name));
            button.update_property(&[gtk::accessible::Property::Label(name)]);
            on_tap(&button, guard, &names, action);
            self.follow_action(&button, action);
            zoom.append(&button);
        }
        let page_label = gtk::Label::new(None);
        page_label.add_css_class("numeric");
        page_label.set_margin_end(6);
        let title = adw::WindowTitle::new(TITLE, "");

        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&title));
        header.pack_start(&open);
        header.pack_end(&zoom);
        header.pack_end(&page_label);

        let start = gtk::Button::with_label("Open a PDF");
        start.set_action_name(Some("win.open"));
        start.set_halign(gtk::Align::Center);
        start.add_css_class("pill");
        start.add_css_class("suggested-action");
        let status = adw::StatusPage::builder()
            .icon_name("x-office-document-symbolic")
            .child(&start)
            .build();

        stack.add_named(&status, Some("status"));
        stack.add_named(viewer.widget(), Some("pages"));

        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&over));
        // Not a bottom bar of the view: that one moves the window as soon as a
        // press slides a little, and the button below it gets no tap.
        let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        page.append(&toasts);
        view.set_content(Some(&page));

        let bar = Bar::new(guard, pens, &names);
        let hint = gtk::Label::new(None);
        hint.add_css_class("heading");
        hint.set_hexpand(true);
        let cancel = gtk::Button::with_label("Cancel");
        let hint_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        hint_row.add_css_class("toolbar");
        hint_row.append(&hint);
        hint_row.append(&cancel);
        let row = gtk::Stack::new();
        row.add_named(bar.widget(), Some("tools"));
        row.add_named(&hint_row, Some("hint"));
        page.append(&row);
        self.set_content(Some(&view));

        let weak = self.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                window.cancel_signature();
            }
        });
        let weak = self.downgrade();
        self.editor().connect_changed(move || {
            if let Some(window) = weak.upgrade() {
                window.update_tools();
            }
        });
        let weak = self.downgrade();
        self.editor().connect_placed(move || {
            if let Some(window) = weak.upgrade() {
                window.open_signing_box();
            }
        });
        let weak = self.downgrade();
        panel.connect_changed(move |chosen| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            match chosen {
                Some(tool) => window.editor().set_mode(Mode::Draw(tool)),
                None => window.widgets().bar.redraw(),
            }
        });
        let weak = toasts.downgrade();
        panel.connect_message(move |toast| {
            if let Some(toasts) = weak.upgrade() {
                toasts.dismiss_all();
                toasts.add_toast(toast);
            }
        });
        self.add_keys();

        let weak = self.downgrade();
        viewer.connect_changed(move || {
            if let Some(window) = weak.upgrade() {
                window.show_page_number();
                window.update_clear();
            }
        });

        // Set only fails when already set, and this runs once.
        let _ = self.imp().widgets.set(imp::Widgets {
            title,
            page_label,
            stack,
            status,
            viewer,
            toasts,
            row,
            hint,
            bar,
            panel,
        });
        self.add_actions();
        self.show_status("");
    }

    fn add_actions(&self) {
        let add = |name: &str, run: fn(&Self)| {
            let action = gio::SimpleAction::new(name, None);
            let weak = self.downgrade();
            action.connect_activate(move |_, _| {
                if let Some(window) = weak.upgrade() {
                    run(&window);
                }
            });
            self.add_action(&action);
        };
        add("open", Self::choose_files);
        add("zoom-in", |w| w.viewer().zoom_in());
        add("zoom-out", |w| w.viewer().zoom_out());
        add("zoom-fit", |w| w.viewer().fit_width());
        add("page-up", |w| w.viewer().page_up());
        add("page-down", |w| w.viewer().page_down());
        add("add-signature", Self::add_signature);
        add("pen", |w| w.toggle_mode(Mode::Draw(Tool::Pen)));
        add("highlighter", |w| {
            w.toggle_mode(Mode::Draw(Tool::Highlighter));
        });
        add("pen-look", |w| w.toggle_panel(Tool::Pen, "pen-look"));
        add("highlighter-look", |w| {
            w.toggle_panel(Tool::Highlighter, "highlighter-look");
        });
        add("erase", |w| w.toggle_mode(Mode::Erase));
        add("clear-page", Self::clear_page);
        add("undo", |w| {
            w.widgets().panel.close();
            w.editor().undo();
        });
        add("redo", |w| {
            w.widgets().panel.close();
            w.editor().redo();
        });
        add("save", Self::save);
        self.set_document_actions(false);
        self.update_tools();
    }

    fn set_document_actions(&self, enabled: bool) {
        for name in ["zoom-in", "zoom-out", "zoom-fit", "page-up", "page-down"] {
            self.enable(name, enabled);
        }
    }

    fn enable(&self, name: &str, enabled: bool) {
        if let Some(action) = self.lookup_action(name).and_downcast::<gio::SimpleAction>() {
            action.set_enabled(enabled);
        }
    }

    /// Makes the tools and hints match what can be done now.
    fn update_tools(&self) {
        let Some(widgets) = self.imp().widgets.get() else {
            return;
        };
        let editor = self.editor();
        let mode = editor.mode();
        let ready = self.can_sign();
        let free = ready && mode != Mode::Sign;
        for (name, on) in [
            ("add-signature", ready),
            ("pen", free),
            ("pen-look", free),
            ("highlighter", free),
            ("highlighter-look", free),
            ("erase", free),
            ("undo", free && editor.can_undo()),
            ("redo", free && editor.can_redo()),
            (
                "save",
                free && !editor.is_empty() && !self.imp().saving.get(),
            ),
        ] {
            self.enable(name, on);
            if let Some(button) = widgets.bar.button(name) {
                button.set_sensitive(on);
            }
        }
        self.update_clear();
        if !free {
            widgets.panel.close();
        }
        widgets.row.set_visible(self.document().is_some());
        for (name, this) in [
            ("pen", Mode::Draw(Tool::Pen)),
            ("highlighter", Mode::Draw(Tool::Highlighter)),
            ("erase", Mode::Erase),
        ] {
            widgets.bar.show_on(name, mode == this);
        }
        widgets.bar.redraw();
        self.hold_logout(editor.unsaved());
        let hint = match mode {
            Mode::Place => Some("Click or drag where the signature goes"),
            Mode::Sign => Some("Sign in the box, then tap Accept"),
            _ => None,
        };
        if let Some(text) = hint {
            widgets.hint.set_label(text);
        }
        let child = if hint.is_some() { "hint" } else { "tools" };
        widgets.row.set_visible_child_name(child);
    }

    /// Which page is cleared depends on what is in view.
    fn update_clear(&self) {
        let Some(widgets) = self.imp().widgets.get() else {
            return;
        };
        let editor = self.editor();
        let on = self.can_sign()
            && editor.mode() != Mode::Sign
            && editor.has_page(widgets.viewer.current_page());
        self.enable("clear-page", on);
        if let Some(button) = widgets.bar.button("clear-page") {
            button.set_sensitive(on);
        }
    }

    /// Everything that was added to the page in view. Never what the file had.
    fn clear_page(&self) {
        self.widgets().panel.close();
        let page = self.viewer().current_page();
        self.editor().clear_page(page);
        self.toast(&format!("Page {} cleared. Undo brings it back.", page + 1));
    }

    fn toggle_panel(&self, tool: Tool, button: &str) {
        let widgets = self.widgets();
        if let Some(button) = widgets.bar.button(button) {
            widgets.panel.toggle(tool, button);
        }
    }

    /// The panel with colors and widths, if it is open.
    pub fn open_panel(&self) -> Option<gtk::Widget> {
        let panel = &self.widgets().panel;
        panel.is_open().then(|| panel.widget().clone().upcast())
    }

    fn hold_logout(&self, on: bool) {
        if self.imp().holds_logout.replace(on) != on {
            self.imp().logout.hold(on, REASON);
        }
    }

    /// Makes a button follow whether its action can be used.
    fn follow_action(&self, button: &gtk::Button, name: &'static str) {
        let button = button.downgrade();
        self.connect_action_enabled_changed(Some(name), move |_, _, on| {
            if let Some(button) = button.upgrade() {
                button.set_sensitive(on);
            }
        });
    }

    fn add_keys(&self) {
        let keys = gtk::EventControllerKey::new();
        let weak = self.downgrade();
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(window) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let editor = window.editor();
            match key {
                gdk::Key::Escape if window.widgets().panel.is_open() => {
                    window.widgets().panel.close();
                }
                gdk::Key::Escape if editor.mode() == Mode::Sign || editor.mode() == Mode::Place => {
                    window.cancel_signature();
                }
                gdk::Key::Escape if editor.mode() != Mode::Select => editor.set_mode(Mode::Select),
                gdk::Key::Delete | gdk::Key::BackSpace if editor.has_selection() => {
                    editor.delete_selected();
                }
                _ => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        });
        self.add_controller(keys);
    }

    fn toggle_mode(&self, mode: Mode) {
        self.widgets().panel.close();
        let next = if self.editor().mode() == mode {
            Mode::Select
        } else {
            mode
        };
        self.editor().set_mode(next);
    }

    /// Asks for a file, if there is none and nobody asks yet.
    pub fn ask_for_file(&self) {
        if self.is_empty() && !self.imp().choosing.get() {
            self.choose_files();
        }
    }

    /// Lets the user pick a spot for a signature.
    pub fn add_signature(&self) {
        self.widgets().panel.close();
        if let Some(signing) = self.imp().signing.borrow().as_ref() {
            signing.present();
            return;
        }
        if self.can_sign() {
            self.editor().set_mode(Mode::Place);
        }
    }

    fn cancel_signature(&self) {
        let signing = self.imp().signing.take();
        if let Some(signing) = signing {
            signing.close();
        }
        self.editor().set_mode(Mode::Select);
    }

    fn open_signing_box(&self) {
        let Some(app) = self.application() else {
            return;
        };
        let weak = self.downgrade();
        let signing = signing_box::open(&app, self, move |signature| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            window.imp().signing.take();
            match signature {
                Some(signature) => {
                    if !window.editor().finish_signature(signature) {
                        window.toast("The signature could not be placed");
                    }
                }
                None => window.editor().set_mode(Mode::Select),
            }
        });
        self.imp().signing.replace(Some(signing));
    }

    /// The signing box, while it is open.
    pub fn with_signing_box<T>(&self, run: impl FnOnce(&SigningBox) -> T) -> Option<T> {
        self.imp().signing.borrow().as_ref().map(run)
    }

    fn close_helpers(&self) {
        let signing = self.imp().signing.take();
        if let Some(signing) = signing {
            signing.close();
        }
        self.hold_logout(false);
    }

    /// A new message takes the place of an older one.
    fn toast(&self, message: &str) {
        let toasts = &self.widgets().toasts;
        toasts.dismiss_all();
        toasts.add_toast(
            adw::Toast::builder()
                .title(message)
                .use_markup(false)
                .timeout(6)
                .build(),
        );
    }

    /// Asks a question, then runs `yes` if the user agrees. Cancel is the default.
    fn confirm(
        &self,
        heading: &str,
        body: &str,
        (agree, look): (&str, adw::ResponseAppearance),
        yes: impl Fn(&Self) + 'static,
    ) {
        let dialog = adw::AlertDialog::new(Some(heading), Some(body));
        dialog.add_responses(&[("cancel", "Cancel"), ("yes", agree)]);
        dialog.set_response_appearance("yes", look);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        let weak = self.downgrade();
        dialog.connect_response(Some("yes"), move |_, _| {
            if let Some(window) = weak.upgrade() {
                yes(&window);
            }
        });
        dialog.present(Some(self));
    }

    fn ask_discard(&self) {
        self.confirm(
            "Close without saving?",
            "Your signatures and marks will be lost.",
            ("Close", adw::ResponseAppearance::Destructive),
            |window| {
                window.editor().mark_saved();
                window.close();
            },
        );
    }

    /// Saves a copy with the marks, after any warnings.
    pub fn save(&self) {
        self.widgets().panel.close();
        let Some(document) = self.document() else {
            return;
        };
        if self.imp().saving.get() {
            return;
        }
        let job = Arc::new(Job {
            original: document.source().path().to_path_buf(),
            bytes: document.source().bytes().to_vec(),
            password: document.password().map(str::to_owned),
            marks: self.editor().to_save(),
            has_signature: self.editor().has_signature(),
        });
        self.set_saving(true);
        let weak = self.downgrade();
        glib::spawn_future_local(async move {
            let work = job.clone();
            let result = gio::spawn_blocking(move || work.fields()).await;
            let Some(window) = weak.upgrade() else {
                return;
            };
            window.set_saving(false);
            match result {
                Ok(Ok(fields)) => window.ask_and_write(&job, fields),
                Ok(Err(failure)) => window.save_failed(&failure, &job, &[]),
                Err(_) => window.toast("The file could not be saved."),
            }
        });
    }

    pub fn is_saving(&self) -> bool {
        self.imp().saving.get()
    }

    fn set_saving(&self, saving: bool) {
        self.imp().saving.set(saving);
        self.update_tools();
    }

    fn ask_and_write(&self, job: &Arc<Job>, fields: Vec<CoveredField>) {
        let may_edit = self.document().is_none_or(|d| d.may_edit());
        let warning = self
            .imp()
            .info
            .borrow()
            .as_ref()
            .and_then(|info| warning(info, may_edit, &fields));
        let Some(w) = warning else {
            self.write(job, to_flatten(&fields, false), None);
            return;
        };
        let dialog = adw::AlertDialog::new(Some(w.heading), Some(&w.body));
        dialog.add_response("cancel", "Cancel");
        if w.signature_choice {
            dialog.add_responses(&[
                ("save", "Keep field and save"),
                ("remove", "Remove field and save"),
            ]);
            dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
        } else {
            dialog.add_response("save", "Save a copy");
            dialog.set_response_appearance("save", adw::ResponseAppearance::Destructive);
        }
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        let weak = self.downgrade();
        let job = job.clone();
        dialog.connect_response(None, move |_, answer| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if matches!(answer, "save" | "remove") {
                window.write(&job, to_flatten(&fields, answer == "remove"), None);
            }
        });
        dialog.present(Some(self));
    }

    fn write(&self, job: &Arc<Job>, flatten: Vec<FieldId>, folder: Option<PathBuf>) {
        self.set_saving(true);
        let weak = self.downgrade();
        let job = job.clone();
        glib::spawn_future_local(async move {
            let (work, fields) = (job.clone(), flatten.clone());
            let result = gio::spawn_blocking(move || work.run(&fields, folder.as_deref())).await;
            let Some(window) = weak.upgrade() else {
                return;
            };
            window.set_saving(false);
            match result {
                Ok(Ok(saved)) => {
                    // Anything drawn in the meantime is not in the copy.
                    if window.editor().to_save() == job.marks {
                        window.editor().mark_saved();
                    }
                    let info = window.imp().info.borrow();
                    let was_told = info.as_ref().is_some_and(|i| i.repaired);
                    if let Some(text) = damage(&saved, was_told) {
                        let dialog =
                            adw::AlertDialog::new(Some("Check the saved copy"), Some(&text));
                        dialog.add_response("close", "Close");
                        dialog.present(Some(&window));
                    } else {
                        window.toast(&format!(
                            "Saved as {}. Marks can be changed only until you close.",
                            saved.name()
                        ));
                    }
                }
                Ok(Err(failure)) => window.save_failed(&failure, &job, &flatten),
                Err(_) => window.toast("The file could not be saved."),
            }
        });
    }

    fn save_failed(&self, failure: &Failure, job: &Arc<Job>, flatten: &[FieldId]) {
        if !failure.is_folder_problem() {
            let dialog = adw::AlertDialog::new(Some("Not saved"), Some(&failure.message()));
            dialog.add_response("close", "Close");
            dialog.present(Some(self));
            return;
        }
        let (job, flatten) = (job.clone(), flatten.to_vec());
        self.confirm(
            "Save somewhere else?",
            &failure.message(),
            ("Choose a folder", adw::ResponseAppearance::Suggested),
            move |window| {
                let dialog = gtk::FileDialog::builder().title("Choose a folder").build();
                let weak = window.downgrade();
                let (job, flatten) = (job.clone(), flatten.clone());
                dialog.select_folder(Some(window), gio::Cancellable::NONE, move |result| {
                    let folder = result.ok().and_then(|f| f.path());
                    if let (Some(window), Some(folder)) = (weak.upgrade(), folder) {
                        window.write(&job, flatten, Some(folder));
                    }
                });
            },
        );
    }

    /// Reads what signing needs, away from the main thread.
    fn check_document(&self, document: &Document) {
        let bytes = document.source().bytes().to_vec();
        let password = document.password().map(str::to_owned);
        let weak = self.downgrade();
        glib::spawn_future_local(async move {
            let result =
                gio::spawn_blocking(move || pdf_ink::inspect(&bytes, password.as_deref())).await;
            let (Some(window), Ok(result)) = (weak.upgrade(), result) else {
                return;
            };
            let Some(document) = window.document() else {
                return;
            };
            match result {
                Ok(info) => {
                    let editor = window.editor();
                    editor.set_pages(&info.pages, document.page_sizes());
                    editor.attach(window.viewer());
                    window.imp().info.replace(Some(info));
                    window.update_tools();
                }
                Err(_) => window.toast("You can read this file, but not write on it"),
            }
        });
    }

    fn show_status(&self, message: &str) {
        let widgets = self.widgets();
        widgets
            .status
            .set_title(if message.is_empty() { TITLE } else { message });
        widgets.stack.set_visible_child_name("status");
    }

    /// Shows why nothing was opened. The window can then take another file.
    pub fn show_message(&self, message: &str) {
        if self.is_empty() {
            self.show_status(message);
        }
    }

    fn show_page_number(&self) {
        let widgets = self.widgets();
        let text = match widgets.viewer.page_count() {
            0 => String::new(),
            count => format!("{} / {count}", widgets.viewer.current_page() + 1),
        };
        if widgets.page_label.label() != text {
            widgets.page_label.set_label(&text);
        }
    }

    fn choose_files(&self) {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("PDF files"));
        filter.add_mime_type("application/pdf");
        filter.add_suffix("pdf");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::builder()
            .title("Open a PDF")
            .filters(&filters)
            .default_filter(&filter)
            .build();

        self.imp().choosing.set(true);
        let weak = self.downgrade();
        dialog.open_multiple(Some(self), gio::Cancellable::NONE, move |result| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            window.imp().choosing.set(false);
            // An error here means the picker was closed.
            let Ok(files) = result else {
                return;
            };
            let Some(app) = window.application().and_downcast::<adw::Application>() else {
                return;
            };
            for file in files.iter::<gio::File>().flatten() {
                match file.path() {
                    Some(path) => {
                        open_path(&app, &path);
                    }
                    None => window.show_message("Only files on this computer can be opened"),
                }
            }
        });
    }

    /// Reads the file into this window, which must be empty.
    pub(crate) fn load(&self, path: &Path) {
        self.imp().key.replace(Some(file_key(path)));
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.set_title(Some(&name));
        self.widgets().title.set_title(&name);
        match SourceFile::read(path) {
            Ok(source) => self.unlock(source, None),
            Err(error) => self.fail(error),
        }
    }

    fn unlock(&self, source: SourceFile, password: Option<&str>) {
        match Document::open(source.clone(), password) {
            Ok(document) => {
                let document = std::rc::Rc::new(document);
                self.imp().document.replace(Some(document.clone()));
                self.widgets().stack.set_visible_child_name("pages");
                self.viewer().set_document(&document);
                self.set_document_actions(true);
                self.show_page_number();
                self.update_tools();
                self.check_document(&document);
            }
            Err(error @ (DocumentError::NeedsPassword | DocumentError::WrongPassword)) => {
                self.ask_password(source, error);
            }
            Err(error) => self.fail(error),
        }
    }

    fn fail(&self, error: DocumentError) {
        self.imp().key.replace(None);
        self.set_title(Some(TITLE));
        self.widgets().title.set_title(TITLE);
        self.show_status(error.message());
    }

    fn ask_password(&self, source: SourceFile, why: DocumentError) {
        let entry = gtk::PasswordEntry::builder()
            .show_peek_icon(true)
            .activates_default(true)
            .build();
        let dialog = adw::AlertDialog::new(Some(why.message()), None);
        dialog.set_extra_child(Some(&entry));
        dialog.add_responses(&[("cancel", "Cancel"), ("open", "Open")]);
        dialog.set_response_appearance("open", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("open"));
        dialog.set_close_response("cancel");
        dialog.set_focus(Some(&entry));

        let weak = self.downgrade();
        dialog.connect_response(None, move |_, response| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            if response == "open" {
                let password = entry.text();
                entry.set_text("");
                window.unlock(source.clone(), Some(&password));
            } else {
                window.close();
            }
        });
        dialog.present(Some(self));
    }
}
