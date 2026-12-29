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
use crate::lower_page;
use crate::saving::{Failure, Job, damage, to_flatten, warning};
use crate::signing_box::{self, SigningBox};
use crate::viewer::Viewer;

const TITLE: &str = "InkDock Sign";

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
        /// Start a signature as soon as a file is ready.
        pub sign_when_ready: Cell<bool>,
        pub saving: Cell<bool>,
        pub signing: RefCell<Option<SigningBox>>,
        pub lower: RefCell<Option<gtk::Window>>,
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
        pub bar: gtk::Stack,
        pub hint: gtk::Label,
        pub draw: gtk::Button,
        pub erase: gtk::Button,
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

        let open = gtk::Button::with_label("Open");
        open.set_action_name(Some("win.open"));
        let zoom = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        zoom.add_css_class("linked");
        for (icon, action, name) in [
            ("zoom-out-symbolic", "win.zoom-out", "Zoom out"),
            ("zoom-fit-best-symbolic", "win.zoom-fit", "Fit width"),
            ("zoom-in-symbolic", "win.zoom-in", "Zoom in"),
        ] {
            let button = gtk::Button::from_icon_name(icon);
            button.set_action_name(Some(action));
            button.set_tooltip_text(Some(name));
            button.update_property(&[gtk::accessible::Property::Label(name)]);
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

        let stack = gtk::Stack::new();
        stack.add_named(&status, Some("status"));
        stack.add_named(viewer.widget(), Some("pages"));

        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&stack));
        view.set_content(Some(&toasts));

        let tools = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        tools.add_css_class("toolbar");
        let tool = |label: &str, action: &str| {
            let button = gtk::Button::with_label(label);
            button.set_action_name(Some(action));
            tools.append(&button);
            button
        };
        tool("Add Visual Signature", "win.add-signature").add_css_class("suggested-action");
        let draw = tool("Draw", "win.draw");
        let erase = tool("Erase", "win.erase");
        tool("Undo", "win.undo");
        tool("Delete", "win.delete");
        tool("Lower screen", "win.lower-screen")
            .set_tooltip_text(Some("Show page on lower screen"));
        let gap = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        gap.set_hexpand(true);
        tools.append(&gap);
        tool("Save", "win.save").set_tooltip_text(Some("Save a signed copy"));

        let hint = gtk::Label::new(None);
        hint.add_css_class("heading");
        hint.set_hexpand(true);
        let cancel = gtk::Button::with_label("Cancel");
        let hint_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        hint_row.add_css_class("toolbar");
        hint_row.append(&hint);
        hint_row.append(&cancel);
        let bar = gtk::Stack::new();
        bar.add_named(&tools, Some("tools"));
        bar.add_named(&hint_row, Some("hint"));
        view.add_bottom_bar(&bar);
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
        self.add_keys();

        let weak = self.downgrade();
        viewer.connect_changed(move || {
            if let Some(window) = weak.upgrade() {
                window.show_page_number();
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
            bar,
            hint,
            draw,
            erase,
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
        add("draw", |w| w.toggle_mode(Mode::Draw));
        add("erase", |w| w.toggle_mode(Mode::Erase));
        add("undo", |w| w.editor().undo());
        add("delete", |w| w.editor().delete_selected());
        add("lower-screen", Self::show_on_lower_screen);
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
            ("draw", free),
            ("erase", free),
            ("lower-screen", free),
            ("undo", free && editor.can_undo()),
            ("delete", free && editor.has_selection()),
            (
                "save",
                free && !editor.is_empty() && !self.imp().saving.get(),
            ),
        ] {
            self.enable(name, on);
        }
        widgets.bar.set_visible(self.document().is_some());
        for (button, on) in [
            (&widgets.draw, mode == Mode::Draw),
            (&widgets.erase, mode == Mode::Erase),
        ] {
            if on {
                button.add_css_class("accent");
            } else {
                button.remove_css_class("accent");
            }
        }
        let hint = match mode {
            Mode::Place => Some("Click or drag where the signature goes"),
            Mode::Sign => Some("Sign in the box, then tap Accept"),
            _ => None,
        };
        if let Some(text) = hint {
            widgets.hint.set_label(text);
        }
        let child = if hint.is_some() { "hint" } else { "tools" };
        widgets.bar.set_visible_child_name(child);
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
        let next = if self.editor().mode() == mode {
            Mode::Select
        } else {
            mode
        };
        self.editor().set_mode(next);
    }

    /// Lets the user pick a spot. Without a file it asks for one first.
    pub fn add_signature(&self) {
        if let Some(signing) = self.imp().signing.borrow().as_ref() {
            signing.present();
            return;
        }
        if self.can_sign() {
            self.editor().set_mode(Mode::Place);
        } else if self.is_empty() {
            self.choose(true);
        } else if self.document().is_none() || self.imp().info.borrow().is_none() {
            // Still asking for a password, or still being checked.
            self.imp().sign_when_ready.set(true);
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

    fn show_on_lower_screen(&self) {
        if let Some(window) = self.imp().lower.borrow().as_ref() {
            window.present();
            return;
        }
        let (Some(app), Some(document)) = (self.application(), self.document()) else {
            return;
        };
        let weak = self.downgrade();
        let page = self.viewer().current_page();
        let lower = lower_page::open(&app, &document, self.editor(), page, move || {
            if let Some(window) = weak.upgrade() {
                window.imp().lower.take();
            }
        });
        self.imp().lower.replace(Some(lower));
    }

    pub fn lower_window(&self) -> Option<gtk::Window> {
        self.imp().lower.borrow().clone()
    }

    fn close_helpers(&self) {
        let signing = self.imp().signing.take();
        if let Some(signing) = signing {
            signing.close();
        }
        let lower = self.imp().lower.take();
        if let Some(lower) = lower {
            lower.close();
        }
    }

    fn toast(&self, message: &str) {
        self.widgets().toasts.add_toast(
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
            "Your signatures and drawing will be lost.",
            ("Close", adw::ResponseAppearance::Destructive),
            |window| {
                window.editor().mark_saved();
                window.close();
            },
        );
    }

    /// Saves a signed copy, after any warnings.
    pub fn save(&self) {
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
                        window.toast(&format!("Saved as {}", saved.name()));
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
                    if window.imp().sign_when_ready.take() {
                        window.add_signature();
                    }
                }
                Err(_) => window.toast("You can read this file, but not sign it"),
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
        self.choose(false);
    }

    fn choose(&self, then_sign: bool) {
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

        let weak = self.downgrade();
        dialog.open_multiple(Some(self), gio::Cancellable::NONE, move |result| {
            // An error here means the picker was closed.
            let (Some(window), Ok(files)) = (weak.upgrade(), result) else {
                return;
            };
            let Some(app) = window.application().and_downcast::<adw::Application>() else {
                return;
            };
            let mut then_sign = then_sign;
            for file in files.iter::<gio::File>().flatten() {
                match file.path() {
                    Some(path) => {
                        let opened = open_path(&app, &path);
                        if std::mem::take(&mut then_sign) {
                            opened.add_signature();
                        }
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
        self.imp().sign_when_ready.set(false);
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
