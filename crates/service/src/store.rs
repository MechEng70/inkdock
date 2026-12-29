// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Small files under the user's state folder.

use std::path::{Path, PathBuf};

#[must_use]
pub fn folder() -> PathBuf {
    glib::user_state_dir().join("inkdock")
}

/// Missing or damaged files read as empty.
#[must_use]
pub fn read(path: &Path) -> glib::KeyFile {
    let file = glib::KeyFile::new();
    let _ = file.load_from_file(path, glib::KeyFileFlags::NONE);
    file
}

/// Written beside it first, so a crash cannot leave half a file.
pub fn write(path: &Path, file: &glib::KeyFile) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = path.with_extension("new");
    std::fs::write(&new, file.to_data())?;
    std::fs::rename(new, path)
}

/// GNOME settings, or a private copy in memory for tests.
#[derive(Default)]
pub struct Settings(Option<gio::SettingsBackend>);

impl Settings {
    #[must_use]
    pub fn in_memory() -> Self {
        Self(Some(gio::functions::memory_settings_backend_new()))
    }

    /// `None` if this GNOME does not have these settings. Asking for them
    /// anyway would end the program.
    #[must_use]
    pub fn open(&self, schema: &str, path: &str) -> Option<gio::Settings> {
        let schema = gio::SettingsSchemaSource::default()?.lookup(schema, true)?;
        Some(gio::Settings::new_full(
            &schema,
            self.0.as_ref(),
            Some(path),
        ))
    }
}
