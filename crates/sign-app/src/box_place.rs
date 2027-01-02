// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where a window on the lower screen goes and how large it is.
//!
//! Sizes are kept in millimetres, so the window stays the same real size when the
//! display scale changes. Only the size and place are ever stored.

use std::path::{Path, PathBuf};

use gtk::{gio, glib, prelude::*};

/// Size of the signing box when nothing is remembered, in millimetres.
pub const DEFAULT_SIZE: (f64, f64) = (150.0, 55.0);
/// Leaves about 65 by 25 mm to write on.
pub const MIN_SIZE: (f64, f64) = (105.0, 40.0);

/// A box on a screen, counted from the screen's top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Millimetres {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pixels {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Sizes of one kind of window, in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sizes {
    /// When nothing is remembered.
    pub usual: (f64, f64),
    pub smallest: (f64, f64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    pub width: i32,
    pub height: i32,
    pub per_mm: f64,
    pub sizes: Sizes,
    /// The part of the screen without the top bar and a dock.
    pub room: Pixels,
}

impl Screen {
    /// The usual size, in the middle of the room.
    #[must_use]
    pub fn default_box(&self) -> Pixels {
        let (width, height) = self.size(self.sizes.usual);
        Pixels {
            x: self.room.x + (self.room.width - width) / 2,
            y: self.room.y + (self.room.height - height) / 2,
            width,
            height,
        }
    }

    /// The remembered box, made to fit this screen.
    #[must_use]
    pub fn remembered_box(&self, saved: &Millimetres) -> Pixels {
        let (width, height) = self.size((saved.width, saved.height));
        Pixels {
            x: self
                .round(saved.left)
                .clamp(self.room.x, self.room.x + self.room.width - width),
            y: self
                .round(saved.top)
                .clamp(self.room.y, self.room.y + self.room.height - height),
            width,
            height,
        }
    }

    #[must_use]
    pub fn to_millimetres(&self, p: &Pixels) -> Millimetres {
        let mm = |v: i32| f64::from(v) / self.per_mm;
        Millimetres {
            left: mm(p.x),
            top: mm(p.y),
            width: mm(p.width),
            height: mm(p.height),
        }
    }

    /// Never smaller than the minimum, never larger than the room.
    fn size(&self, (width, height): (f64, f64)) -> (i32, i32) {
        let least = self.sizes.smallest;
        (
            self.round(width.max(least.0)).min(self.room.width),
            self.round(height.max(least.1)).min(self.room.height),
        )
    }

    #[allow(clippy::cast_possible_truncation)]
    fn round(&self, mm: f64) -> i32 {
        (mm * self.per_mm).round() as i32
    }
}

/// Remembers one box for each kind of screen.
pub struct Memory(PathBuf);

const KEYS: [&str; 4] = ["left", "top", "width", "height"];

impl Memory {
    #[must_use]
    pub fn new(file: &str) -> Self {
        Self::at(&glib::user_config_dir(), file)
    }

    #[must_use]
    pub fn at(config: &Path, file: &str) -> Self {
        Self(config.join("inkdock").join(file))
    }

    /// `None` if nothing usable is stored.
    #[must_use]
    pub fn load(&self, screen: &str) -> Option<Millimetres> {
        let file = self.read();
        let mut values = [0.0; 4];
        for (value, key) in values.iter_mut().zip(KEYS) {
            *value = file.double(screen, key).ok().filter(|v| v.is_finite())?;
        }
        let [left, top, width, height] = values;
        (width > 0.0 && height > 0.0 && values.iter().all(|v| v.abs() < 10_000.0)).then_some(
            Millimetres {
                left,
                top,
                width,
                height,
            },
        )
    }

    /// The screen the user chose last.
    #[must_use]
    pub fn last_screen(&self) -> Option<String> {
        self.read().string("choice", "screen").ok().map(Into::into)
    }

    pub fn save_last_screen(&self, screen: &str) -> std::io::Result<()> {
        let file = self.read();
        file.set_string("choice", "screen", screen);
        self.write(&file)
    }

    pub fn save(&self, screen: &str, place: &Millimetres) -> std::io::Result<()> {
        let file = self.read();
        let values = [place.left, place.top, place.width, place.height];
        for (key, value) in KEYS.into_iter().zip(values) {
            file.set_double(screen, key, (value * 100.0).round() / 100.0);
        }
        self.write(&file)
    }

    /// Texts stored under a group and a name. An empty list is something else than
    /// none at all.
    #[must_use]
    pub fn list(&self, (group, name): (&str, &str)) -> Option<Vec<String>> {
        let all = self.read().string_list(group, name).ok()?;
        Some(all.iter().map(|t| t.as_str().to_owned()).collect())
    }

    /// Tells when another program writes the file.
    #[must_use]
    pub fn watch(&self) -> Option<gio::FileMonitor> {
        gio::File::for_path(&self.0)
            .monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE)
            .ok()
    }

    /// The texts must not have a semicolon, which is what separates them.
    pub fn save_list(&self, (group, name): (&str, &str), all: &[String]) -> std::io::Result<()> {
        let file = self.read();
        file.set_string(group, name, &all.join(";"));
        self.write(&file)
    }

    fn write(&self, file: &glib::KeyFile) -> std::io::Result<()> {
        if let Some(folder) = self.0.parent() {
            std::fs::create_dir_all(folder)?;
        }
        // Written beside it first, so a crash cannot leave half a file.
        let new = self.0.with_extension("new");
        std::fs::write(&new, file.to_data())?;
        std::fs::rename(new, &self.0)
    }

    fn read(&self) -> glib::KeyFile {
        let file = glib::KeyFile::new();
        // A missing or damaged file is the same as an empty one.
        let _ = file.load_from_file(&self.0, glib::KeyFileFlags::NONE);
        file
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real lower screen: 1920 by 576 on 310 mm.
    const LOWER: Screen = Screen {
        width: 1920,
        height: 576,
        per_mm: 1920.0 / 310.0,
        sizes: Sizes {
            usual: DEFAULT_SIZE,
            smallest: MIN_SIZE,
        },
        room: Pixels {
            x: 0,
            y: 0,
            width: 1920,
            height: 576,
        },
    };

    #[test]
    fn opens_at_the_usual_size_in_the_middle() {
        let p = LOWER.default_box();
        let mm = LOWER.to_millimetres(&p);
        assert!((mm.width - 150.0).abs() < 0.1 && (mm.height - 55.0).abs() < 0.1);
        assert!((p.x * 2 + p.width - LOWER.width).abs() <= 1);
        assert!((p.y * 2 + p.height - LOWER.height).abs() <= 1);
    }

    #[test]
    fn a_remembered_box_comes_back_exactly() {
        let dir = tempfile::tempdir().unwrap();
        let memory = Memory::at(dir.path(), "signing-box.ini");
        let p = Pixels {
            x: 33,
            y: 71,
            width: 1203,
            height: 402,
        };
        memory.save("lower", &LOWER.to_millimetres(&p)).unwrap();
        let back = memory.load("lower").unwrap();
        assert_eq!(LOWER.remembered_box(&back), p);
        // Each screen has its own.
        assert_eq!(memory.load("main"), None);
        memory
            .save("main", &LOWER.to_millimetres(&LOWER.default_box()))
            .unwrap();
        assert_eq!(memory.load("lower"), Some(back));
        // The choice of screen is kept beside the places.
        assert_eq!(memory.last_screen(), None);
        memory.save_last_screen("main").unwrap();
        assert_eq!(memory.last_screen().as_deref(), Some("main"));
        assert_eq!(memory.load("lower"), Some(back));
    }

    #[test]
    fn a_remembered_box_is_made_to_fit() {
        let far = Millimetres {
            left: 900.0,
            top: -50.0,
            width: 10.0,
            height: 900.0,
        };
        let p = LOWER.remembered_box(&far);
        assert_eq!((p.y, p.height), (0, 576));
        assert_eq!(p.x + p.width, 1920);
        assert_eq!(p.width, LOWER.size(MIN_SIZE).0);
    }

    #[test]
    fn a_dock_stays_free() {
        let with_dock = Screen {
            room: Pixels {
                height: 506,
                ..LOWER.room
            },
            ..LOWER
        };
        // Remembered from before there was a dock.
        let low = Millimetres {
            left: 0.0,
            top: 1.3,
            width: 275.0,
            height: 88.0,
        };
        let p = with_dock.remembered_box(&low);
        assert_eq!((p.y, p.height), (0, 506));
        let p = with_dock.default_box();
        assert!(p.y + p.height < 506);
    }

    #[test]
    fn damaged_memory_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let memory = Memory::at(dir.path(), "signing-box.ini");
        assert_eq!(memory.load("lower"), None);
        std::fs::create_dir(dir.path().join("inkdock")).unwrap();
        for text in [
            "nonsense",
            "[lower]\nleft=1\ntop=1\nwidth=9",
            "[lower]\nleft=nan\ntop=1\nwidth=9\nheight=9",
            "[lower]\nleft=1\ntop=1\nwidth=-9\nheight=9",
            "[lower]\nleft=1e300\ntop=1\nwidth=9\nheight=9",
        ] {
            std::fs::write(&memory.0, text).unwrap();
            assert_eq!(memory.load("lower"), None, "{text}");
        }
        memory
            .save("lower", &LOWER.to_millimetres(&LOWER.default_box()))
            .unwrap();
        assert!(memory.load("lower").is_some());
    }
}
