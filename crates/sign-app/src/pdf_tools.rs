// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the pen and the highlighter of the PDF window draw with. Each remembers
//! its own color and width as long as the window is open.

use std::cell::Cell;

use ink_core::{
    PenStyle,
    placement::PT_PER_MM,
    sketch::{Color, Pen},
};

use crate::starts::{self, Starts};

/// Settings offers the same names, see inks.js of the extension.
pub const COLORS: [(&str, Color); 6] = [
    ("Red", Color(0xe0, 0x1b, 0x24)),
    ("Blue", Color(0x1c, 0x5f, 0xd6)),
    ("Green", Color(0x1f, 0x8f, 0x3f)),
    ("Black", Color(0x14, 0x14, 0x1c)),
    ("White", Color(0xff, 0xff, 0xff)),
    ("Yellow", Color(0xff, 0xd4, 0x00)),
];
/// On paper, in millimetres, at the lightest and the full pressure.
pub const WIDTHS: [(&str, f64, f64); 3] = [
    ("Thin", 0.2, 0.8),
    ("Medium", 0.4, 1.6),
    ("Thick", 1.0, 4.0),
];
/// Light ones, because text has to stay readable below them.
pub const LIGHT_COLORS: [(&str, Color); 6] = [
    ("Yellow", pdf_ink::HIGHLIGHTER),
    ("Green", Color(0x5c, 0xe0, 0x5c)),
    ("Blue", Color(0x4f, 0xc3, 0xff)),
    ("Pink", Color(0xff, 0x7a, 0xc0)),
    ("Orange", Color(0xff, 0xa6, 0x33)),
    ("Purple", Color(0xc0, 0x8c, 0xff)),
];
/// On the page, in points. As high as a line of text with letters of 8 to 12
/// points, and of 12 to 15 points.
pub const BAR_WIDTHS: [(&str, f64); 2] = [("For small text", 14.0), ("For large text", 18.0)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Highlighter,
}

/// A color, and the place of a width in its list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub color: Color,
    pub width: usize,
}

pub struct Tools {
    pen: Cell<Look>,
    highlighter: Cell<Look>,
}

impl Default for Tools {
    /// As chosen in Settings.
    fn default() -> Self {
        Self::from(Starts::read(&starts::folder(), None).as_ref())
    }
}

impl Tools {
    fn from(starts: Option<&Starts>) -> Self {
        let width = starts.and_then(|s| s.choice("pdf-width", WIDTHS.map(|w| w.0)));
        Self {
            pen: Cell::new(Look {
                color: first_color(starts),
                width: width.unwrap_or(0),
            }),
            highlighter: Cell::new(Look {
                color: LIGHT_COLORS[0].1,
                width: 0,
            }),
        }
    }

    fn of(&self, tool: Tool) -> &Cell<Look> {
        match tool {
            Tool::Pen => &self.pen,
            Tool::Highlighter => &self.highlighter,
        }
    }

    pub fn look(&self, tool: Tool) -> Look {
        self.of(tool).get()
    }

    pub fn set_color(&self, tool: Tool, color: Color) {
        let look = self.look(tool);
        self.of(tool).set(Look { color, ..look });
    }

    pub fn set_width(&self, tool: Tool, width: usize) {
        let look = self.look(tool);
        self.of(tool).set(Look { width, ..look });
    }

    /// The color a tool starts with, for when the one in use is deleted.
    pub fn reset_color(&self, tool: Tool) {
        let color = match tool {
            Tool::Pen => first_color(Starts::read(&starts::folder(), None).as_ref()),
            Tool::Highlighter => LIGHT_COLORS[0].1,
        };
        self.set_color(tool, color);
    }

    /// What it draws with, in points on the page.
    pub fn pen(&self, tool: Tool) -> Pen {
        let Look { color, width } = self.look(tool);
        let (min_width, max_width) = match tool {
            Tool::Pen => {
                let (_, min, max) = WIDTHS[width];
                (min * PT_PER_MM, max * PT_PER_MM)
            }
            // The same at every pressure.
            Tool::Highlighter => (BAR_WIDTHS[width].1, BAR_WIDTHS[width].1),
        };
        Pen {
            color,
            style: PenStyle {
                min_width,
                max_width,
            },
        }
    }
}

fn first_color(starts: Option<&Starts>) -> Color {
    let chosen = starts.and_then(|s| s.choice("pdf-color", COLORS.map(|c| c.0)));
    COLORS[chosen.unwrap_or(0)].1
}

/// The ready-made colors of a tool.
pub const fn quick_colors(tool: Tool) -> &'static [(&'static str, Color); 6] {
    match tool {
        Tool::Pen => &COLORS,
        Tool::Highlighter => &LIGHT_COLORS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_thin_and_red_and_remembers_each_tool() {
        let t = Tools::from(None);
        let pen = t.pen(Tool::Pen);
        assert_eq!(pen.color, Color(0xe0, 0x1b, 0x24));
        assert!((pen.style.max_width - 0.8 * PT_PER_MM).abs() < 1e-9);
        t.set_color(Tool::Highlighter, LIGHT_COLORS[2].1);
        t.set_width(Tool::Highlighter, 1);
        assert_eq!(t.pen(Tool::Pen), pen);
        let bar = t.pen(Tool::Highlighter);
        assert_eq!(bar.color, LIGHT_COLORS[2].1);
        assert_eq!((bar.style.min_width, bar.style.max_width), (18.0, 18.0));
        t.reset_color(Tool::Highlighter);
        assert_eq!(t.look(Tool::Highlighter).color, pdf_ink::HIGHLIGHTER);
    }
}
