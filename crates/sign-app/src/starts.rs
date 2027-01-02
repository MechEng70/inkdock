// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the sketch pad and the pen for PDFs start with, as chosen in InkDock's
//! Settings. They belong to the extension, which may be missing or older. Then
//! nothing is chosen.

use std::path::{Path, PathBuf};

use gtk::{gio, gio::prelude::*, glib};

const SCHEMA: &str = "org.gnome.shell.extensions.inkdock";
const EXTENSION: &str = "gnome-shell/extensions/inkdock@inkdock.org/schemas";

pub fn folder() -> PathBuf {
    glib::user_data_dir().join(EXTENSION)
}

pub struct Starts {
    settings: gio::Settings,
    schema: gio::SettingsSchema,
}

impl Starts {
    /// `folder` has the compiled settings of the extension.
    pub fn read(folder: &Path, backend: Option<&gio::SettingsBackend>) -> Option<Self> {
        let usual = gio::SettingsSchemaSource::default();
        let source =
            gio::SettingsSchemaSource::from_directory(folder, usual.as_ref(), false).ok()?;
        let schema = source.lookup(SCHEMA, false)?;
        let settings = gio::Settings::new_full(&schema, backend, None);
        Some(Self { settings, schema })
    }

    /// Which of `names` is chosen. The settings have them in small letters.
    pub fn choice<'a>(&self, key: &str, names: impl IntoIterator<Item = &'a str>) -> Option<usize> {
        // GLib ends the program if one asks for a key that is not there.
        if !self.schema.has_key(key) {
            return None;
        }
        let chosen = self.settings.string(key);
        names
            .into_iter()
            .position(|name| chosen.eq_ignore_ascii_case(name))
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;
    use crate::sketch_pad::{COLORS, WIDTHS};

    const COLOR: &str = "sketch-color";
    const WIDTH: &str = "sketch-width";

    /// The real settings of the extension, kept in memory only.
    fn real() -> (tempfile::TempDir, Starts) {
        let folder = tempfile::tempdir().unwrap();
        let from = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../extension/inkdock@inkdock.org/schemas"
        );
        let status = Command::new("glib-compile-schemas")
            .arg(format!("--targetdir={}", folder.path().display()))
            .arg(from)
            .status()
            .unwrap();
        assert!(status.success());
        let backend = gio::memory_settings_backend_new();
        let starts = Starts::read(folder.path(), Some(&backend)).unwrap();
        (folder, starts)
    }

    fn chosen(starts: &Starts) -> (Option<usize>, Option<usize>) {
        (
            starts.choice(COLOR, COLORS.map(|c| c.0)),
            starts.choice(WIDTH, WIDTHS.map(|w| w.0)),
        )
    }

    #[test]
    fn every_choice_is_known_to_the_sketch_pad() {
        let (_folder, starts) = real();
        // Black and Medium, as before there was a choice.
        assert_eq!(chosen(&starts), (Some(0), Some(1)));
        for (i, (name, _)) in COLORS.iter().enumerate() {
            starts
                .settings
                .set_string(COLOR, &name.to_lowercase())
                .unwrap();
            assert_eq!(chosen(&starts).0, Some(i));
        }
        for (i, (name, ..)) in WIDTHS.iter().enumerate() {
            starts
                .settings
                .set_string(WIDTH, &name.to_lowercase())
                .unwrap();
            assert_eq!(chosen(&starts).1, Some(i));
        }
    }

    /// The same names as in inks.js, in the same order.
    #[test]
    fn the_pen_for_pdfs_starts_red_and_thin() {
        let (_folder, starts) = real();
        let colors = ["Red", "Blue", "Green", "Black", "White", "Yellow"];
        let widths = ["Thin", "Medium", "Thick"];
        for (key, names) in [("pdf-color", &colors[..]), ("pdf-width", &widths[..])] {
            assert_eq!(starts.choice(key, names.iter().copied()), Some(0));
            for (i, name) in names.iter().enumerate() {
                starts
                    .settings
                    .set_string(key, &name.to_lowercase())
                    .unwrap();
                assert_eq!(starts.choice(key, names.iter().copied()), Some(i));
            }
        }
    }

    #[test]
    fn without_the_settings_nothing_is_chosen() {
        let folder = tempfile::tempdir().unwrap();
        assert!(Starts::read(folder.path(), None).is_none());
        let (_folder, starts) = real();
        assert_eq!(starts.choice("not-there-yet", ["Black"]), None);
    }
}
