// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Inspects PDFs, inserts vector ink and saves a new copy safely.

mod balance;
mod fields;
mod insert;
mod open;
mod save;

pub use fields::{Blocked, CoveredField, FieldId, FieldState, covered_fields};
pub use insert::{Copy, Mark, insert};
pub use open::{PdfError, PdfInfo, inspect};
pub use save::{SaveError, replace, save_copy, save_copy_in, save_new};
