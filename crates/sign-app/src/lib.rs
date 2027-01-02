// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! InkDock signing app: a PDF viewer for signing and redlining.

pub mod app;
pub mod box_place;
mod color_picker;
mod colors;
mod custom_colors;
pub mod document;
pub mod editor;
pub mod export;
pub mod layout;
mod logout;
mod lower_screen;
pub mod marks;
pub mod page_view;
mod palm;
mod paper;
mod pdf_bar;
mod pdf_icons;
mod pdf_panel;
pub mod pdf_tools;
pub mod pen;
mod pen_check;
mod picture;
pub mod saving;
pub mod shell;
pub mod signing_box;
pub mod sketch_pad;
mod starts;
mod tool_window;
mod touches;
pub mod viewer;
pub mod window;

pub use app::{APP_ID, build_app, run};
