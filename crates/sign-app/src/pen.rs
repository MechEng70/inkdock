// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pen input. A pen draws with pressure, a mouse draws at an even width, and
//! touch never draws.

use std::rc::Rc;

use gtk::{gdk, glib, prelude::*};
use ink_core::Sample;

use crate::palm::PalmGuard;

/// Pressure used for a mouse.
const MOUSE_PRESSURE: f64 = 0.5;

/// True while a button on the pen is held. The tip counts as the first button.
/// GNOME decides which of the others a pen's button is, by default the third.
#[must_use]
pub fn has_side_button(state: gdk::ModifierType) -> bool {
    use gdk::ModifierType as M;
    state.intersects(M::BUTTON2_MASK | M::BUTTON3_MASK | M::BUTTON4_MASK | M::BUTTON5_MASK)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Down,
    Move,
    Up,
    Cancel,
}

/// One step of a stroke, in widget coordinates.
pub struct PenEvent<'a> {
    pub phase: Phase,
    pub samples: &'a [Sample],
    /// The eraser end of the pen is being used.
    pub eraser: bool,
    /// A button on the pen is held.
    pub side_button: bool,
}

/// Input controllers added to a widget.
pub struct PenControllers {
    stylus: gtk::GestureStylus,
    mouse: gtk::GestureDrag,
}

impl PenControllers {
    /// Turns drawing on or off. While off, input goes to other controllers.
    pub fn set_enabled(&self, on: bool) {
        let phase = if on {
            gtk::PropagationPhase::Capture
        } else {
            gtk::PropagationPhase::None
        };
        self.stylus.set_propagation_phase(phase);
        self.mouse.set_propagation_phase(phase);
    }
}

/// Sends pen and mouse strokes on `widget` to `handler`.
pub fn attach(
    widget: &impl IsA<gtk::Widget>,
    guard: &Rc<PalmGuard>,
    handler: impl Fn(PenEvent<'_>) + 'static,
) -> PenControllers {
    let handler = Rc::new(move |event: PenEvent<'_>| {
        crate::shell::writing();
        handler(event);
    });
    let controllers = PenControllers {
        stylus: stylus(guard, handler.clone()),
        mouse: mouse(handler),
    };
    controllers.set_enabled(true);
    widget.add_controller(controllers.stylus.clone());
    widget.add_controller(controllers.mouse.clone());
    controllers
}

fn stylus(
    guard: &Rc<PalmGuard>,
    handler: Rc<impl Fn(PenEvent<'_>) + 'static>,
) -> gtk::GestureStylus {
    let gesture = gtk::GestureStylus::new();
    let send = {
        let handler = handler.clone();
        move |g: &gtk::GestureStylus, phase: Phase, x: f64, y: f64| {
            let mut samples = if phase == Phase::Move {
                backlog(g)
            } else {
                Vec::new()
            };
            samples.push(Sample {
                x,
                y,
                pressure: g.axis(gdk::AxisUse::Pressure).unwrap_or(MOUSE_PRESSURE),
            });
            let eraser = g
                .device_tool()
                .is_some_and(|t| t.tool_type() == gdk::DeviceToolType::Eraser);
            handler(PenEvent {
                phase,
                samples: &samples,
                eraser,
                side_button: has_side_button(g.current_event_state()),
            });
        }
    };
    let send = Rc::new(send);
    gesture.connect_down({
        let (guard, send) = (guard.clone(), send.clone());
        move |g, x, y| {
            guard.pen_down(glib::monotonic_time());
            // Keeps a scrolling parent from taking over the stroke.
            g.set_state(gtk::EventSequenceState::Claimed);
            send(g, Phase::Down, x, y);
        }
    });
    gesture.connect_motion({
        let (guard, send) = (guard.clone(), send.clone());
        move |g, x, y| {
            guard.pen_seen(glib::monotonic_time());
            send(g, Phase::Move, x, y);
        }
    });
    gesture.connect_up({
        let guard = guard.clone();
        move |g, x, y| {
            guard.pen_up(glib::monotonic_time());
            send(g, Phase::Up, x, y);
        }
    });
    gesture.connect_proximity({
        let guard = guard.clone();
        move |_, _, _| guard.pen_seen(glib::monotonic_time())
    });
    gesture.connect_cancel({
        let guard = guard.clone();
        move |_, _| {
            guard.pen_up(glib::monotonic_time());
            handler(PenEvent {
                phase: Phase::Cancel,
                samples: &[],
                eraser: false,
                side_button: false,
            });
        }
    });
    gesture
}

/// Readings that arrived since the last frame, so fast strokes stay smooth.
fn backlog(g: &gtk::GestureStylus) -> Vec<Sample> {
    let axis = |c: &gdk::TimeCoord, a: gdk::AxisUse| {
        use gtk::glib::translate::IntoGlib;
        usize::try_from(a.into_glib())
            .ok()
            .and_then(|i| c.axes().get(i).copied())
    };
    g.backlog()
        .unwrap_or_default()
        .iter()
        .filter_map(|c| {
            Some(Sample {
                x: axis(c, gdk::AxisUse::X)?,
                y: axis(c, gdk::AxisUse::Y)?,
                pressure: axis(c, gdk::AxisUse::Pressure)?,
            })
        })
        .collect()
}

fn mouse(handler: Rc<impl Fn(PenEvent<'_>) + 'static>) -> gtk::GestureDrag {
    let gesture = gtk::GestureDrag::new();
    gesture.set_button(gdk::BUTTON_PRIMARY);
    gesture.connect_drag_begin({
        let handler = handler.clone();
        move |g, x, y| {
            if !is_mouse(g) {
                g.set_state(gtk::EventSequenceState::Denied);
                return;
            }
            g.set_state(gtk::EventSequenceState::Claimed);
            send_mouse(&*handler, Phase::Down, x, y);
        }
    });
    let follow = move |phase: Phase| {
        let handler = handler.clone();
        move |g: &gtk::GestureDrag, dx: f64, dy: f64| {
            if let (true, Some((x, y))) = (is_mouse(g), g.start_point()) {
                send_mouse(&*handler, phase, x + dx, y + dy);
            }
        }
    };
    gesture.connect_drag_update(follow(Phase::Move));
    gesture.connect_drag_end(follow(Phase::Up));
    gesture
}

fn send_mouse(handler: &impl Fn(PenEvent<'_>), phase: Phase, x: f64, y: f64) {
    handler(PenEvent {
        phase,
        samples: &[Sample {
            x,
            y,
            pressure: MOUSE_PRESSURE,
        }],
        eraser: false,
        side_button: false,
    });
}

/// False for touch, and for a pen, which has its own gesture.
fn is_mouse(g: &gtk::GestureDrag) -> bool {
    g.current_event().is_some_and(|e| {
        e.device_tool().is_none()
            && e.device().is_some_and(|d| {
                matches!(
                    d.source(),
                    gdk::InputSource::Mouse
                        | gdk::InputSource::Touchpad
                        | gdk::InputSource::Trackpoint
                )
            })
    })
}
