// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the small windows for the pen share: the screen and place, the frame that
//! moves and resizes them, and buttons that ignore a resting palm.
//!
//! The InkDock extension places them. Without the extension they still open on
//! the right screen, but only their size is remembered.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use gtk::{cairo, gdk, gio, glib, prelude::*};

use crate::{
    box_place::{Memory, Pixels, Screen, Sizes},
    lower_screen,
    palm::PalmGuard,
    paper::Paper,
    shell,
};

/// Width of the frame that resizes a window. A fingertip needs about 7 mm.
const HANDLE: f64 = 7.0;

/// One kind of window.
pub struct What {
    /// The extension finds a window by its title, which gets a number too.
    pub title: &'static str,
    /// File that remembers the place.
    pub file: &'static str,
    pub sizes: Sizes,
    /// Stays above other windows.
    pub on_top: bool,
}

/// One of the laptop's own screens, or another one in use.
struct Here {
    /// Name used to remember the place.
    kind: &'static str,
    monitor: Option<gdk::Monitor>,
    screen: Screen,
}

impl Here {
    fn new(kind: &'static str, monitor: Option<gdk::Monitor>, sizes: Sizes) -> Self {
        let size = monitor.as_ref().map(MonitorExt::geometry);
        let (width, height) = size.map_or((1920, 1080), |g| (g.width(), g.height()));
        let room = monitor
            .as_ref()
            .and_then(|m| shell::room(&m.connector()?))
            .unwrap_or_else(|| usual_room(kind, width, height));
        Self {
            kind,
            screen: Screen {
                width,
                height,
                per_mm: lower_screen::pixels_per_mm(monitor.as_ref()),
                sizes,
                room,
            },
            monitor,
        }
    }

    fn connector(&self) -> Option<glib::GString> {
        self.monitor.as_ref()?.connector()
    }
}

/// Without a new enough extension nobody can say where the top bar and a dock
/// are, so this leaves room for them at their usual places.
fn usual_room(kind: &str, width: i32, height: i32) -> Pixels {
    const TOP_BAR: i32 = 32;
    const DOCK: i32 = 72;
    let top = if kind == LOWER { 0 } else { TOP_BAR };
    let bottom = if has_dock() { DOCK } else { 0 };
    Pixels {
        x: 0,
        y: top,
        width,
        height: height - top - bottom,
    }
}

fn has_dock() -> bool {
    const SHELL: &str = "org.gnome.shell";
    let is_known =
        gio::SettingsSchemaSource::default().is_some_and(|s| s.lookup(SHELL, true).is_some());
    is_known
        && gio::Settings::new(SHELL)
            .strv("enabled-extensions")
            .iter()
            .any(|e| e.starts_with("dash-to-dock@") || e.starts_with("ubuntu-dock@"))
}

const LOWER: &str = "lower";
const MAIN: &str = "main";
const OTHER: &str = "other";

fn own_screen(kind: &str) -> Option<gdk::Monitor> {
    match kind {
        LOWER => lower_screen::find_lit(),
        MAIN => lower_screen::find_main(),
        _ => None,
    }
}

/// What the shared code needs to know about the drawing in a window.
pub struct Content {
    /// The view or the screen has changed.
    pub changed: Box<dyn Fn()>,
    /// Whether the window should not get smaller on another screen, because
    /// what is out of sight cannot be reached.
    pub keeps_size: Box<dyn Fn() -> bool>,
    /// Whether the middle of the view stays in the middle on another screen.
    pub keeps_middle: bool,
}

/// Widget, size in millimetres, and the least number of pixels.
type Sized = (glib::WeakRef<gtk::Widget>, (f64, f64), i32);

/// Where the box is, and what is remembered about it.
pub struct Spot {
    pub title: String,
    pub sizes: Sizes,
    pub paper: Rc<Paper>,
    here: RefCell<Here>,
    per_mm: Rc<Cell<f64>>,
    memory: Memory,
    pub with_shell: bool,
    on_top: bool,
    /// Moves the window to the other screen.
    button: gtk::Button,
    content: RefCell<Option<Content>>,
    sized: RefCell<Vec<Sized>>,
    /// The window is on its way to a place, so where it is now says nothing.
    is_moving: Cell<bool>,
    is_looking: Cell<bool>,
}

impl Spot {
    /// `parent` tells the screen in use, if neither built-in screen is there.
    pub fn find(what: &What, parent: Option<&gtk::Window>) -> Self {
        thread_local!(static COUNT: Cell<u32> = const { Cell::new(0) });
        COUNT.set(COUNT.get() + 1);
        let memory = Memory::new(what.file);
        let order = if memory.last_screen().as_deref() == Some(MAIN) {
            [MAIN, LOWER]
        } else {
            [LOWER, MAIN]
        };
        let own = order
            .into_iter()
            .find_map(|kind| Some((kind, own_screen(kind)?)));
        let (kind, monitor) = own.map_or_else(
            || {
                let in_use = parent.and_then(|p| {
                    let surface = p.surface()?;
                    surface.display().monitor_at_surface(&surface)
                });
                (OTHER, in_use.or_else(lower_screen::find_any))
            },
            |(kind, monitor)| (kind, Some(monitor)),
        );
        let here = Here::new(kind, monitor, what.sizes);
        let spot = Self {
            // The extension finds the window by this, so it must be unique.
            title: format!("{} {}", what.title, COUNT.get()),
            sizes: what.sizes,
            per_mm: Rc::new(Cell::new(here.screen.per_mm)),
            // The ink keeps the pixels of the first screen. Others zoom.
            paper: Rc::new(Paper::new(here.screen.per_mm)),
            here: RefCell::new(here),
            memory,
            with_shell: shell::is_available(),
            on_top: what.on_top,
            button: gtk::Button::builder()
                .name("other-screen")
                .focus_on_click(false)
                .build(),
            content: RefCell::default(),
            sized: RefCell::default(),
            is_moving: Cell::default(),
            is_looking: Cell::default(),
        };
        spot.name_button();
        spot
    }

    /// Pixels in a millimetre of the screen the window is on.
    pub fn per_mm(&self) -> f64 {
        self.per_mm.get()
    }

    /// The same, following the window.
    pub fn per_mm_cell(&self) -> Rc<Cell<f64>> {
        self.per_mm.clone()
    }

    pub fn is_lower(&self) -> bool {
        self.here.borrow().kind == LOWER
    }

    pub fn set_content(&self, content: Content) {
        self.content.replace(Some(content));
    }

    /// Gives a widget a real size that stays the same on every screen.
    pub fn keep_size(&self, widget: &impl IsA<gtk::Widget>, size: (f64, f64), least: i32) {
        let sized = (widget.as_ref().downgrade(), size, least);
        self.apply_size(&sized);
        self.sized.borrow_mut().push(sized);
    }

    fn apply_size(&self, (widget, (width, height), least): &Sized) {
        if let Some(w) = widget.upgrade() {
            let real = |mm: f64| pixels(mm * self.per_mm()).max(*least);
            w.set_size_request(real(*width), real(*height));
        }
    }

    /// The own screen the button goes to, if it is there and lit.
    fn elsewhere(&self) -> Option<(&'static str, gdk::Monitor)> {
        let kind = if self.is_lower() { MAIN } else { LOWER };
        let is_other = self.here.borrow().kind == OTHER;
        own_screen(kind)
            .map(|m| (kind, m))
            .or_else(|| Some((MAIN, own_screen(MAIN).filter(|_| is_other)?)))
    }

    fn name_button(&self) {
        let to = self.elsewhere();
        self.button.set_visible(to.is_some());
        if let Some((kind, _)) = to {
            self.button.set_label(if kind == LOWER {
                "Lower screen"
            } else {
                "Main screen"
            });
        }
    }

    pub fn first_place(&self) -> Pixels {
        let here = self.here.borrow();
        self.place_on(&here)
    }

    fn place_on(&self, here: &Here) -> Pixels {
        self.memory.load(here.kind).map_or_else(
            || here.screen.default_box(),
            |saved| here.screen.remembered_box(&saved),
        )
    }

    /// Shows the window at its place.
    pub fn show(self: &Rc<Self>, window: &gtk::Window, at: Pixels) {
        if self.with_shell {
            window.present();
            self.place(window, at);
        } else {
            self.show_without_shell(window);
        }
    }

    /// An app may only choose the screen of a fullscreen window. The window
    /// stays on that screen when it stops being fullscreen.
    fn show_without_shell(self: &Rc<Self>, window: &gtk::Window) {
        let target = self.here.borrow().monitor.clone();
        if let Some(m) = &target {
            self.is_moving.set(true);
            window.fullscreen_on_monitor(m);
        }
        window.present();
        // Leaving fullscreen before the window is really there would put it on
        // the screen in use instead.
        if let (Some(surface), Some(target)) = (window.surface(), target) {
            let (once, window, spot) = (Cell::new(true), window.downgrade(), Rc::downgrade(self));
            surface.connect_enter_monitor(move |_, monitor| {
                if *monitor == target && once.take() {
                    let (window, spot) = (window.clone(), spot.clone());
                    glib::idle_add_local_once(move || {
                        if let Some(w) = window.upgrade() {
                            w.unfullscreen();
                        }
                        if let Some(s) = spot.upgrade() {
                            s.is_moving.set(false);
                        }
                    });
                }
            });
        }
    }

    fn place(self: &Rc<Self>, window: &gtk::Window, at: Pixels) {
        self.place_from(window, at, None);
    }

    /// `from` is where the window was, if the ink should not follow it.
    fn place_from(self: &Rc<Self>, window: &gtk::Window, at: Pixels, from: Option<Pixels>) {
        let Some(connector) = self.here.borrow().connector() else {
            return;
        };
        self.is_moving.set(true);
        self.paper.hold(false, false);
        let (spot, window) = (self.clone(), window.downgrade());
        glib::spawn_future_local(async move {
            // The shell needs a moment before it knows a new window, and then
            // gives it a place of its own once. So look, and ask again if needed.
            let mut from = from;
            for attempt in 0..40 {
                if window.upgrade().is_none() {
                    return;
                }
                // Meanwhile it was sent to another screen.
                if spot.here.borrow().connector().as_ref() != Some(&connector) {
                    return;
                }
                let chosen = shell::place(&spot.title, &connector, at, spot.on_top).await;
                if let (Some(to), Some(old)) = (chosen, from) {
                    from = None;
                    spot.paper
                        .move_ink(f64::from(old.x - to.x), f64::from(old.y - to.y));
                    spot.changed();
                }
                glib::timeout_future(Duration::from_millis(50)).await;
                let now = shell::where_is(&spot.title);
                // The smallest size of the last screen can still count at first.
                // Later a wrong size is one that the window cannot have.
                if chosen.zip(now).is_some_and(|(to, (c, p))| {
                    c == connector
                        && (p.x, p.y) == (to.x, to.y)
                        && (attempt > 8 || (p.width, p.height) == (to.width, to.height))
                }) {
                    break;
                }
            }
            spot.is_moving.set(false);
        });
    }

    pub fn reset(self: &Rc<Self>, window: &gtk::Window) {
        let at = self.here.borrow().screen.default_box();
        self.paper.grip(false, false);
        if self.with_shell {
            // The ink stays where it is on the screen, as with any new size.
            let from = shell::where_is(&self.title).map(|(_, p)| p);
            self.place_from(window, at, from);
        } else {
            window.set_default_size(at.width, at.height);
        }
    }

    /// Remembers the size, and the place if it is known.
    pub fn remember(&self, window: &gtk::Window) {
        let (width, height) = (window.width(), window.height());
        if window.is_fullscreen() || width <= 0 || height <= 0 {
            return;
        }
        let here = self.here.borrow();
        let place = if self.with_shell {
            shell::where_is(&self.title)
                .filter(|(connector, _)| here.connector().as_deref() == Some(connector.as_str()))
                .map(|(_, p)| p)
        } else {
            None
        };
        // Without a known place, keep the one from last time.
        let place = place.unwrap_or_else(|| Pixels {
            width,
            height,
            ..self.place_on(&here)
        });
        // Not being able to remember is no reason to disturb signing.
        let _ = self
            .memory
            .save(here.kind, &here.screen.to_millimetres(&place));
    }

    /// Sends the window to the other own screen, with everything in it.
    fn change_screen(self: &Rc<Self>, window: &gtk::Window) {
        let Some((kind, monitor)) = self.elsewhere() else {
            self.name_button();
            return;
        };
        let there = Here::new(kind, Some(monitor), self.sizes);
        let mut at = self.place_on(&there);
        let keeps_size = self
            .content
            .borrow()
            .as_ref()
            .is_some_and(|c| (c.keeps_size)());
        if keeps_size {
            let now = Pixels {
                width: window.width(),
                height: window.height(),
                ..at
            };
            let mut now = self.here.borrow().screen.to_millimetres(&now);
            let saved = there.screen.to_millimetres(&at);
            now.width = now.width.max(saved.width);
            now.height = now.height.max(saved.height);
            (now.left, now.top) = (saved.left, saved.top);
            at = there.screen.remembered_box(&now);
        }
        self.remember(window);
        let _ = self.memory.save_last_screen(kind);
        self.switch(there);
        if self.with_shell {
            self.place(window, at);
        } else {
            // GNOME puts a window back where it was before it was fullscreen, so
            // it has to be a new one for GNOME.
            window.set_visible(false);
            window.set_default_size(at.width, at.height);
            self.show_without_shell(window);
        }
    }

    fn changed(&self) {
        if let Some(content) = &*self.content.borrow() {
            (content.changed)();
        }
    }

    /// From now on the window belongs to this screen.
    fn switch(&self, there: Here) {
        self.per_mm.set(there.screen.per_mm);
        self.here.replace(there);
        for sized in self.sized.borrow().iter() {
            self.apply_size(sized);
        }
        if self
            .content
            .borrow()
            .as_ref()
            .is_some_and(|c| c.keeps_middle)
        {
            self.paper.hold_middle();
        }
        self.paper.set_base(self.per_mm() / self.paper.per_mm());
        self.changed();
        self.name_button();
    }

    /// Notices screens that come and go, and a window that was dragged to
    /// another screen or moved there by GNOME.
    fn watch(self: &Rc<Self>, window: &gtk::Window) {
        let look = {
            let (spot, window) = (Rc::downgrade(self), window.downgrade());
            move || {
                if let (Some(spot), Some(window)) = (spot.upgrade(), window.upgrade()) {
                    spot.look_soon(&window);
                }
            }
        };
        window.connect_realize({
            let look = look.clone();
            move |window| {
                let Some(surface) = window.surface() else {
                    return;
                };
                // Not with connect_leave_monitor: a screen that was switched off
                // is gone by then, and that would end the program.
                for signal in ["enter-monitor", "leave-monitor"] {
                    let look = look.clone();
                    surface.connect_local(signal, false, move |_| {
                        look();
                        None
                    });
                }
            }
        });
        // GNOME says nothing when a drag ends, but then the pointer comes back.
        let motion = gtk::EventControllerMotion::new();
        motion.connect_enter({
            let look = look.clone();
            move |_, _, _| look()
        });
        window.add_controller(motion);
        let touch = gtk::EventControllerLegacy::new();
        touch.set_propagation_phase(gtk::PropagationPhase::Capture);
        touch.connect_event({
            let look = look.clone();
            move |_, event| {
                if event.event_type() == gdk::EventType::TouchBegin {
                    look();
                }
                glib::Propagation::Proceed
            }
        });
        window.add_controller(touch);
        let monitors = WidgetExt::display(window).monitors();
        let handler = monitors.connect_items_changed({
            let (look, spot) = (look.clone(), Rc::downgrade(self));
            move |_, _, _, _| {
                look();
                // The lower screen lights up a moment after it is there.
                let spot = spot.clone();
                glib::timeout_add_local_once(Duration::from_millis(1500), move || {
                    if let Some(spot) = spot.upgrade() {
                        spot.name_button();
                    }
                });
            }
        });
        let handler = Cell::new(Some(handler));
        window.connect_unrealize(move |_| {
            if let Some(handler) = handler.take() {
                monitors.disconnect(handler);
            }
        });
    }

    fn look_soon(self: &Rc<Self>, window: &gtk::Window) {
        if self.is_looking.replace(true) {
            return;
        }
        let (spot, window) = (Rc::downgrade(self), window.downgrade());
        glib::timeout_add_local_once(Duration::from_millis(150), move || {
            let Some(spot) = spot.upgrade() else { return };
            spot.is_looking.set(false);
            if let Some(window) = window.upgrade() {
                spot.name_button();
                spot.follow(&window);
            }
        });
    }

    fn follow(&self, window: &gtk::Window) {
        if self.is_moving.get() || window.is_fullscreen() {
            return;
        }
        let Some(surface) = window.surface() else {
            return;
        };
        let monitor = if self.with_shell {
            let Some((name, _)) = shell::where_is(&self.title) else {
                return;
            };
            let all = surface.display().monitors();
            (0..all.n_items())
                .filter_map(|i| all.item(i).and_downcast::<gdk::Monitor>())
                .find(|m| m.connector().as_deref() == Some(name.as_str()))
        } else {
            surface.display().monitor_at_surface(&surface)
        };
        let Some(monitor) = monitor else { return };
        if self.here.borrow().monitor.as_ref() == Some(&monitor) {
            return;
        }
        let kind = [LOWER, MAIN]
            .into_iter()
            .find(|k| own_screen(k).as_ref() == Some(&monitor))
            .unwrap_or(OTHER);
        // Moved by the user, not because its screen went away.
        let before = self.here.borrow().kind;
        if kind != OTHER && own_screen(before).is_some() {
            let _ = self.memory.save_last_screen(kind);
        }
        self.switch(Here::new(kind, Some(monitor), self.sizes));
    }
}

#[allow(clippy::cast_possible_truncation)]
pub fn pixels(v: f64) -> i32 {
    v.ceil() as i32
}

/// What dragging a part of the frame does.
#[derive(Clone, Copy)]
enum Grip {
    Move,
    Resize(gdk::SurfaceEdge),
}

/// Puts the handles around the content. They are widgets of their own, outside
/// the writing area, so dragging one cannot leave ink.
pub fn frame(
    window: &gtk::Window,
    guard: &Rc<PalmGuard>,
    spot: &Rc<Spot>,
    content: &impl IsA<gtk::Widget>,
    buttons: &[&gtk::Button],
) -> gtk::Grid {
    use gdk::SurfaceEdge as Edge;
    let grip = |what: Grip| grip(window, guard, spot, what);

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    let bar = grip(Grip::Move);
    let title = gtk::Label::new(Some("Move"));
    title.set_can_target(false);
    let bar_with_title = gtk::Overlay::builder().child(&bar).hexpand(true).build();
    bar_with_title.add_overlay(&title);
    let upper_edge = grip(Grip::Resize(Edge::North));
    upper_edge.set_hexpand(true);
    for wide in [&bar, &upper_edge] {
        spot.keep_size(wide, (2.0 * HANDLE, HANDLE), 40);
    }
    top.append(&upper_edge);
    top.append(&bar_with_title);
    for b in [&spot.button].iter().chain(buttons) {
        // A fingertip needs about 9 mm.
        spot.keep_size(*b, (9.0, 9.0), 44);
        top.append(*b);
    }

    let grid = gtk::Grid::builder().css_classes(["tool-frame"]).build();
    for (column, row, edge) in [
        (0, 0, Edge::NorthWest),
        (2, 0, Edge::NorthEast),
        (0, 1, Edge::West),
        (2, 1, Edge::East),
        (0, 2, Edge::SouthWest),
        (1, 2, Edge::South),
        (2, 2, Edge::SouthEast),
    ] {
        grid.attach(&grip(Grip::Resize(edge)), column, row, 1, 1);
    }
    grid.attach(&top, 1, 0, 1, 1);
    grid.attach(content, 1, 1, 1, 1);
    spot.keep_size(&grid, spot.sizes.smallest, 0);
    spot.watch(window);
    on_click(&spot.button, guard, {
        let (spot, window) = (Rc::downgrade(spot), window.downgrade());
        move || {
            if let (Some(spot), Some(window)) = (spot.upgrade(), window.upgrade()) {
                spot.change_screen(&window);
            }
        }
    });
    grid
}

fn grip(window: &gtk::Window, guard: &Rc<PalmGuard>, spot: &Spot, what: Grip) -> gtk::DrawingArea {
    use gdk::SurfaceEdge as Edge;
    let (cursor, name) = match what {
        Grip::Move => ("move", "Move the box"),
        Grip::Resize(Edge::North) => ("n-resize", "Resize from the top"),
        Grip::Resize(Edge::South) => ("s-resize", "Resize from the bottom"),
        Grip::Resize(Edge::West) => ("w-resize", "Resize from the left"),
        Grip::Resize(Edge::East) => ("e-resize", "Resize from the right"),
        Grip::Resize(Edge::NorthWest) => ("nw-resize", "Resize from the top left corner"),
        Grip::Resize(Edge::NorthEast) => ("ne-resize", "Resize from the top right corner"),
        Grip::Resize(Edge::SouthWest) => ("sw-resize", "Resize from the bottom left corner"),
        Grip::Resize(_) => ("se-resize", "Resize from the bottom right corner"),
    };
    let area = gtk::DrawingArea::builder()
        .name(cursor)
        .css_classes(["grip"])
        .build();
    spot.keep_size(&area, (HANDLE, HANDLE), 40);
    area.set_cursor_from_name(Some(cursor));
    area.update_property(&[gtk::accessible::Property::Label(name)]);
    if let Grip::Resize(edge) = what {
        area.set_draw_func(move |area, cr, w, h| {
            let color = area.color();
            cr.set_source_rgba(
                color.red().into(),
                color.green().into(),
                color.blue().into(),
                0.55,
            );
            // Not worth a crash if it fails.
            let _ = paint_grip(cr, f64::from(w), f64::from(h), edge);
        });
    }

    let press = gtk::GestureClick::builder()
        .button(0)
        .propagation_phase(gtk::PropagationPhase::Capture)
        .build();
    press.connect_pressed({
        let (window, guard, paper) = (window.downgrade(), guard.clone(), spot.paper.clone());
        move |g, _, x, y| {
            let (Some(window), Some(event), Some(area)) =
                (window.upgrade(), g.current_event(), g.widget())
            else {
                return;
            };
            let is_touch = event.event_type() == gdk::EventType::TouchBegin;
            // A resting palm must not drag the box away while signing.
            if is_touch && guard.pen_active(glib::monotonic_time()) {
                return;
            }
            #[allow(clippy::cast_possible_truncation)]
            let at = gtk::graphene::Point::new(x as f32, y as f32);
            let (Some(at), Some(device), Some(surface)) = (
                area.compute_point(&window, &at),
                event.device(),
                window.surface().and_downcast::<gdk::Toplevel>(),
            ) else {
                return;
            };
            g.set_state(gtk::EventSequenceState::Claimed);
            let button = i32::try_from(g.current_button()).unwrap_or(1);
            let (x, y, time) = (f64::from(at.x()), f64::from(at.y()), event.time());
            // From here GNOME moves or resizes the window until the release.
            match what {
                Grip::Move => surface.begin_move(&device, button, x, y, time),
                Grip::Resize(edge) => {
                    paper.grip(
                        matches!(edge, Edge::West | Edge::NorthWest | Edge::SouthWest),
                        matches!(edge, Edge::North | Edge::NorthWest | Edge::NorthEast),
                    );
                    surface.begin_resize(edge, Some(&device), button, x, y, time);
                }
            }
            g.reset();
        }
    });
    area.add_controller(press);
    area
}

/// Short lines along an edge, or an angle in a corner.
fn paint_grip(
    cr: &cairo::Context,
    w: f64,
    h: f64,
    edge: gdk::SurfaceEdge,
) -> Result<(), cairo::Error> {
    use gdk::SurfaceEdge as Edge;
    let (cx, cy) = (w / 2.0, h / 2.0);
    cr.set_line_width(3.0);
    cr.set_line_cap(cairo::LineCap::Round);
    let line = |x0: f64, y0: f64, x1: f64, y1: f64| {
        cr.move_to(x0, y0);
        cr.line_to(x1, y1);
        cr.stroke()
    };
    let r = 9.0;
    // Which way the corner points.
    let corner = match edge {
        Edge::North | Edge::South => return line(cx - 22.0, cy, cx + 22.0, cy),
        Edge::West | Edge::East => return line(cx, cy - 22.0, cx, cy + 22.0),
        Edge::NorthWest => (-r, -r),
        Edge::NorthEast => (r, -r),
        Edge::SouthWest => (-r, r),
        _ => (r, r),
    };
    let (x, y) = (cx + corner.0, cy + corner.1);
    line(x, y, x - 2.0 * corner.0, y)?;
    line(x, y, x, y - 2.0 * corner.1)
}

pub fn add_style() {
    thread_local!(static DONE: Cell<bool> = const { Cell::new(false) });
    if DONE.replace(true) {
        return;
    }
    let css = gtk::CssProvider::new();
    css.load_from_string(
        "window.tool-window { background: #ffffff; color: #1c1c24; }
         window.tool-window .tool-frame { border: 2px solid #5a5a68; }
         window.tool-window .grip { background: #dcdce4; }
         window.tool-window .grip:hover { background: #c8c8d4; }
         window.tool-window .tool-frame button { min-height: 0; padding: 4px 10px; }",
    );
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

/// Gives widgets a size that a finger can hit.
pub trait KeepSize {
    /// `size` is in millimetres, `least` in pixels.
    fn keep(&self, widget: &gtk::Widget, size: (f64, f64), least: i32);
}

impl KeepSize for Spot {
    fn keep(&self, widget: &gtk::Widget, size: (f64, f64), least: i32) {
        self.keep_size(widget, size, least);
    }
}

/// A number for the finger of a touch event, the same until it is lifted.
pub fn finger(event: &gdk::Event) -> usize {
    use glib::translate::ToGlibPtr;

    let sequence = event.event_sequence();
    let pointer: *const gdk::ffi::GdkEventSequence = sequence.to_glib_none().0;
    pointer as usize
}

/// Notes pen, touch and mouse activity anywhere in the window.
pub fn watch_pointer(window: &impl IsA<gtk::Window>, guard: &Rc<PalmGuard>) {
    let watcher = gtk::EventControllerLegacy::new();
    watcher.set_propagation_phase(gtk::PropagationPhase::Capture);
    watcher.connect_event({
        let guard = guard.clone();
        move |_, event| {
            if event.device_tool().is_some() {
                guard.pen_seen(glib::monotonic_time());
            }
            match event.event_type() {
                gdk::EventType::TouchBegin => {
                    guard.touched(finger(event), glib::monotonic_time());
                }
                gdk::EventType::TouchEnd | gdk::EventType::TouchCancel => {
                    guard.lifted(finger(event));
                }
                gdk::EventType::ButtonPress | gdk::EventType::KeyPress => guard.pressed(false),
                _ => {}
            }
            glib::Propagation::Proceed
        }
    });
    window.upcast_ref::<gtk::Window>().add_controller(watcher);
}

/// Runs `run` on a click, unless a palm did it.
pub fn on_click(button: &gtk::Button, guard: &Rc<PalmGuard>, run: impl Fn() + 'static) {
    let guard = guard.clone();
    button.connect_clicked(move |_| {
        if guard.accepts_click(glib::monotonic_time()) {
            run();
        }
    });
}
