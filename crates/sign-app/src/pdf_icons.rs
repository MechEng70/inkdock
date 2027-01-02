// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pictures on the buttons of the PDF window. Drawn here, because not every
//! icon theme has them, and because two of them show a color.

use std::f64::consts::{PI, TAU};

use gtk::{cairo, gdk};
use ink_core::sketch::Color;

use crate::color_picker::set_color;

/// All are drawn in a square of this size.
const SIDE: f64 = 24.0;
/// How large that square is on a button.
const SHOWN: f64 = 28.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Open,
    Signature,
    Pen,
    Highlighter,
    Arrow,
    Eraser,
    ClearPage,
    Undo,
    Redo,
    Save,
}

/// Paints into the middle of `w` by `h`. `text` is the color of text there, and
/// `color` the one that the pen or the highlighter has.
pub fn paint(
    cr: &cairo::Context,
    (w, h): (f64, f64),
    icon: Icon,
    text: &gdk::RGBA,
    color: Color,
) -> Result<(), cairo::Error> {
    let size = SHOWN.min(w).min(h);
    cr.translate((w - size) / 2.0, (h - size) / 2.0);
    cr.scale(size / SIDE, size / SIDE);
    cr.set_line_width(1.8);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_line_join(cairo::LineJoin::Round);
    let [r, g, b, a] = [text.red(), text.green(), text.blue(), text.alpha()].map(f64::from);
    cr.set_source_rgba(r, g, b, a);
    match icon {
        Icon::Open => {
            closed(
                cr,
                &[
                    (2.5, 19.0),
                    (2.5, 5.0),
                    (9.0, 5.0),
                    (11.0, 7.5),
                    (20.0, 7.5),
                    (20.0, 19.0),
                ],
            );
            lines(cr, &[(2.5, 11.0), (20.0, 11.0)]);
        }
        Icon::Signature => {
            cr.move_to(2.5, 14.5);
            cr.curve_to(6.0, 13.0, 9.5, 3.0, 7.0, 3.0);
            cr.curve_to(4.5, 3.0, 5.0, 16.0, 8.0, 15.5);
            cr.curve_to(10.5, 15.0, 11.0, 8.5, 12.5, 8.5);
            cr.curve_to(14.0, 8.5, 11.5, 14.5, 13.5, 14.5);
            cr.curve_to(15.5, 14.5, 16.0, 10.0, 17.2, 10.0);
            cr.curve_to(18.3, 10.0, 17.0, 14.5, 21.5, 12.5);
            cr.stroke()?;
            cr.set_line_width(1.2);
            lines(cr, &[(2.5, 20.0), (21.5, 20.0)]);
        }
        Icon::Pen => {
            closed(
                cr,
                &[
                    (5.0, 16.5),
                    (6.2, 12.2),
                    (15.8, 2.6),
                    (18.9, 5.7),
                    (9.3, 15.3),
                ],
            );
            lines(cr, &[(13.6, 4.8), (16.7, 7.9)]);
            cr.stroke()?;
            line_below(cr, color, 2.6)?;
        }
        Icon::Highlighter => {
            closed(cr, &[(9.0, 9.0), (15.2, 2.4), (20.0, 7.2), (13.4, 13.4)]);
            closed(cr, &[(9.0, 9.0), (6.6, 12.2), (10.2, 15.8), (13.4, 13.4)]);
            cr.stroke()?;
            line_below(cr, color, 4.6)?;
        }
        Icon::Arrow => lines(cr, &[(7.0, 14.5), (12.0, 9.5), (17.0, 14.5)]),
        Icon::Eraser => {
            closed(
                cr,
                &[
                    (2.8, 14.2),
                    (12.6, 4.4),
                    (19.8, 11.6),
                    (12.0, 19.4),
                    (8.0, 19.4),
                ],
            );
            lines(cr, &[(7.6, 9.4), (14.8, 16.6)]);
            lines(cr, &[(12.0, 19.4), (21.0, 19.4)]);
        }
        Icon::ClearPage => {
            closed(
                cr,
                &[
                    (4.5, 2.5),
                    (14.0, 2.5),
                    (19.5, 8.0),
                    (19.5, 21.5),
                    (4.5, 21.5),
                ],
            );
            lines(cr, &[(14.0, 2.5), (14.0, 8.0), (19.5, 8.0)]);
            lines(cr, &[(8.8, 11.5), (15.2, 17.9)]);
            lines(cr, &[(15.2, 11.5), (8.8, 17.9)]);
        }
        Icon::Undo | Icon::Redo => {
            if icon == Icon::Redo {
                cr.translate(SIDE, 0.0);
                cr.scale(-1.0, 1.0);
            }
            lines(cr, &[(8.0, 3.5), (3.5, 8.0), (8.0, 12.5)]);
            cr.move_to(3.5, 8.0);
            cr.line_to(14.0, 8.0);
            cr.arc(14.0, 13.5, 5.5, -PI / 2.0, PI / 2.0);
            cr.line_to(8.0, 19.0);
        }
        Icon::Save => {
            closed(
                cr,
                &[
                    (3.0, 3.0),
                    (17.0, 3.0),
                    (21.0, 7.0),
                    (21.0, 21.0),
                    (3.0, 21.0),
                ],
            );
            lines(cr, &[(7.5, 3.0), (7.5, 8.5), (15.5, 8.5), (15.5, 3.0)]);
            lines(cr, &[(6.5, 21.0), (6.5, 13.0), (17.5, 13.0), (17.5, 21.0)]);
        }
    }
    cr.stroke()
}

fn lines(cr: &cairo::Context, points: &[(f64, f64)]) {
    for (i, (x, y)) in points.iter().enumerate() {
        if i == 0 {
            cr.move_to(*x, *y);
        } else {
            cr.line_to(*x, *y);
        }
    }
}

fn closed(cr: &cairo::Context, points: &[(f64, f64)]) {
    lines(cr, points);
    cr.close_path();
}

/// What the tool draws like. With an edge, or white would not be seen.
fn line_below(cr: &cairo::Context, color: Color, width: f64) -> Result<(), cairo::Error> {
    let y = 20.5;
    for more in [1.0, 0.0] {
        if more > 0.0 {
            cr.set_source_rgba(0.45, 0.45, 0.5, 0.9);
        } else {
            set_color(cr, color);
        }
        let r = (width + more) / 2.0;
        cr.arc(4.0, y, r, TAU / 4.0, TAU * 0.75);
        cr.arc(20.0, y, r, -TAU / 4.0, TAU / 4.0);
        cr.close_path();
        cr.fill()?;
    }
    Ok(())
}
