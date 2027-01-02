// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pure stroke and placement logic. No I/O, no GTK, no PDF library.

pub mod erase;
pub mod geom;
pub mod placement;
pub mod sketch;
pub mod stroke;
pub mod view;

pub use geom::{Point, Rect};
pub use stroke::{Ink, PenStyle, Sample, Stroke};
pub use view::{Side, View};
