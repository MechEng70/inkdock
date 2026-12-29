// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! InkDock's user service: lower screen, microphone and pen settings.

/// Such as `0.2.0-beta.1 (1a2b3c4)`. `scripts/build.sh` gives the commit.
pub const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), " (", env!("INKDOCK_COMMIT"), ")");

pub mod alone;
pub mod audio;
pub mod bus;
pub mod camera;
pub mod displays;
pub mod layout;
pub mod mic;
pub mod pens;
pub mod screen;
pub mod shortcuts;
pub mod store;
