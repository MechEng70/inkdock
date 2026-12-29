// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! InkDock signing app: a PDF viewer for signing and writing on pages.

pub mod app;
pub mod box_place;
pub mod document;
pub mod editor;
pub mod export;
pub mod layout;
mod logout;
mod lower_page;
mod lower_screen;
pub mod marks;
pub mod page_view;
mod palm;
mod paper;
pub mod pen;
mod pen_check;
pub mod saving;
pub mod shell;
pub mod signing_box;
pub mod sketch_pad;
mod tool_window;
mod touches;
pub mod viewer;
pub mod window;

pub use app::{APP_ID, build_app, run};
