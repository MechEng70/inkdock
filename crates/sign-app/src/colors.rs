// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The person's own colors, kept in the app's own settings folder and shared with
//! Markup, and the numbers behind the color picker.

use gtk::{gio, prelude::*};
use ink_core::sketch::Color;

use crate::box_place::Memory;

/// How many custom colors there can be. Markup has the same number, in inks.js.
pub const PLACES: usize = 8;
const FILE: &str = "sketch-colors.ini";
/// The name is from when only the last four were kept. It stays, so that they are
/// found.
const KEY: (&str, &str) = ("colors", "recent");

/// Hue, saturation and value, each from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Hsv {
    pub hue: f64,
    pub saturation: f64,
    pub value: f64,
}

impl Hsv {
    #[must_use]
    pub fn color(self) -> Color {
        let sector = self.hue.rem_euclid(1.0) * 6.0;
        let part = |n: f64| {
            let k = (n + sector) % 6.0;
            let share = self.saturation * k.min(4.0 - k).clamp(0.0, 1.0);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let byte = (self.value * (1.0 - share) * 255.0).round() as u8;
            byte
        };
        Color(part(5.0), part(3.0), part(1.0))
    }

    /// Grey has no hue of its own, so it gets `hue`.
    #[must_use]
    pub fn of(Color(r, g, b): Color, hue: f64) -> Self {
        let [r, g, b] = [r, g, b].map(|v| f64::from(v) / 255.0);
        let most = r.max(g).max(b);
        let range = most - r.min(g).min(b);
        if range <= 0.0 {
            return Self {
                hue,
                saturation: 0.0,
                value: most,
            };
        }
        let sector = if most <= r {
            (g - b) / range
        } else if most <= g {
            (b - r) / range + 2.0
        } else {
            (r - g) / range + 4.0
        };
        Self {
            hue: (sector / 6.0).rem_euclid(1.0),
            saturation: range / most,
            value: most,
        }
    }
}

#[must_use]
pub fn hex(Color(r, g, b): Color) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn parse(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some(Color(r, g, b))
}

/// What became of a color that should be added or put in the place of another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// It has a place already, and the list is as it was.
    There,
    /// No place is free, and the list is as it was.
    Full,
}

/// The custom colors, each only once. A color keeps its place until the person
/// changes or deletes one. Colors are named by themselves and not by their place,
/// because Markup can change the list too.
pub struct Custom {
    memory: Memory,
    colors: Vec<Color>,
    /// What was in the file last time. Nothing if it had no list.
    in_file: Option<Vec<Color>>,
}

impl Custom {
    #[must_use]
    pub fn load() -> Self {
        Self::from(Memory::new(FILE))
    }

    fn from(memory: Memory) -> Self {
        let in_file = Self::read(&memory);
        Self {
            memory,
            colors: in_file.clone().unwrap_or_default(),
            in_file,
        }
    }

    /// Whatever cannot be a color is left out. An empty list is a list too: the
    /// last color was deleted.
    fn read(memory: &Memory) -> Option<Vec<Color>> {
        let mut colors = Vec::new();
        for color in memory.list(KEY)?.iter().filter_map(|t| parse(t)) {
            if !colors.contains(&color) && colors.len() < PLACES {
                colors.push(color);
            }
        }
        Some(colors)
    }

    /// Markup keeps its custom colors in the same file. If it is as before, those
    /// here count: they can differ, if the file could not be written.
    pub fn look_again(&mut self) {
        let found = Self::read(&self.memory);
        if let Some(colors) = found.as_ref().filter(|_| found != self.in_file) {
            self.colors.clone_from(colors);
            self.in_file = found;
        }
    }

    #[must_use]
    pub fn colors(&self) -> &[Color] {
        &self.colors
    }

    /// Tells `run` when the file may have changed, for as long as the watch is kept.
    pub fn watch(&self, run: impl Fn() + 'static) -> Option<gio::FileMonitor> {
        let monitor = self.memory.watch()?;
        monitor.connect_changed(move |_, _, _, _| run());
        Some(monitor)
    }

    #[must_use]
    pub fn is_full(&self) -> bool {
        self.colors.len() >= PLACES
    }

    /// At the end.
    pub fn add(&mut self, color: Color) -> Outcome {
        self.put_back(color, PLACES)
    }

    /// At its old place, after it was deleted.
    pub fn put_back(&mut self, color: Color, at: usize) -> Outcome {
        self.look_again();
        if self.colors.contains(&color) {
            return Outcome::There;
        }
        if self.is_full() {
            return Outcome::Full;
        }
        self.colors.insert(at.min(self.colors.len()), color);
        self.save();
        Outcome::Done
    }

    /// Puts `new` where `old` is. If Markup has deleted that meanwhile, `new` is
    /// added.
    pub fn change(&mut self, old: Color, new: Color) -> Outcome {
        self.look_again();
        if self.colors.contains(&new) {
            return Outcome::There;
        }
        let Some(place) = self.colors.iter_mut().find(|c| **c == old) else {
            return self.add(new);
        };
        *place = new;
        self.save();
        Outcome::Done
    }

    /// The later ones move up. Gives the place it had.
    pub fn delete(&mut self, color: Color) -> Option<usize> {
        self.look_again();
        let at = self.colors.iter().position(|c| *c == color)?;
        self.colors.remove(at);
        self.save();
        Some(at)
    }

    fn save(&mut self) {
        let texts: Vec<_> = self.colors.iter().map(|c| hex(*c)).collect();
        // Not being able to remember is no reason to disturb drawing.
        if self.memory.save_list(KEY, &texts).is_ok() {
            self.in_file = Some(self.colors.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_color_comes_back_exactly() {
        for r in (0..=255).step_by(5) {
            for g in (0..=255).step_by(3) {
                for b in 0..=255 {
                    let color = Color(r, g, b);
                    assert_eq!(Hsv::of(color, 0.3).color(), color);
                }
            }
        }
    }

    #[test]
    fn known_colors() {
        for (hue, saturation, value, wanted) in [
            (0.0, 1.0, 1.0, Color(255, 0, 0)),
            (1.0, 1.0, 1.0, Color(255, 0, 0)),
            (1.0 / 6.0, 1.0, 1.0, Color(255, 255, 0)),
            (1.0 / 3.0, 1.0, 1.0, Color(0, 255, 0)),
            (2.0 / 3.0, 1.0, 1.0, Color(0, 0, 255)),
            (0.5, 0.5, 1.0, Color(128, 255, 255)),
            (0.7, 0.0, 1.0, Color(255, 255, 255)),
            (0.7, 1.0, 0.0, Color(0, 0, 0)),
        ] {
            let at = Hsv {
                hue,
                saturation,
                value,
            };
            assert_eq!(at.color(), wanted, "{at:?}");
        }
        // The hue strip does not jump when the color becomes grey.
        assert!((Hsv::of(Color(9, 9, 9), 0.7).hue - 0.7).abs() < 1e-9);
    }

    const fn grey(n: u8) -> Color {
        Color(n, n, n)
    }

    #[test]
    fn five_colors_stay_in_their_places() {
        let dir = tempfile::tempdir().unwrap();
        let open = || Custom::from(Memory::at(dir.path(), FILE));
        let mut custom = open();
        assert!(custom.colors().is_empty());
        for n in [1, 2, 3, 4, 5] {
            assert_eq!(custom.add(grey(n)), Outcome::Done);
        }
        // Chosen once more, it is neither moved nor there twice.
        assert_eq!(custom.add(grey(2)), Outcome::There);
        assert_eq!(custom.colors(), [1, 2, 3, 4, 5].map(grey));
        assert_eq!(open().colors(), custom.colors());
        assert!(dir.path().join("inkdock/sketch-colors.ini").exists());
    }

    #[test]
    fn a_ninth_color_replaces_none() {
        let dir = tempfile::tempdir().unwrap();
        let mut custom = Custom::from(Memory::at(dir.path(), FILE));
        let all = [1, 2, 3, 4, 5, 6, 7, 8].map(grey);
        for color in all {
            assert!(!custom.is_full());
            custom.add(color);
        }
        assert!(custom.is_full());
        assert_eq!(custom.add(grey(9)), Outcome::Full);
        assert_eq!(custom.add(grey(8)), Outcome::There);
        assert_eq!(custom.colors(), all);
        // Changing one needs no free place.
        assert_eq!(custom.change(grey(3), grey(9)), Outcome::Done);
        assert_eq!(custom.colors(), [1, 2, 9, 4, 5, 6, 7, 8].map(grey));
    }

    #[test]
    fn change_delete_and_undo() {
        let dir = tempfile::tempdir().unwrap();
        let open = || Custom::from(Memory::at(dir.path(), FILE));
        let mut custom = open();
        for n in [1, 2, 3] {
            custom.add(grey(n));
        }
        assert_eq!(custom.change(grey(2), grey(7)), Outcome::Done);
        assert_eq!(custom.colors(), [1, 7, 3].map(grey));
        assert_eq!(custom.change(grey(1), grey(3)), Outcome::There);
        assert_eq!(custom.change(grey(1), grey(1)), Outcome::There);
        assert_eq!(custom.colors(), [1, 7, 3].map(grey));
        assert_eq!(custom.delete(grey(7)), Some(1));
        assert_eq!(custom.delete(grey(7)), None);
        assert_eq!(open().colors(), [1, 3].map(grey));
        assert_eq!(custom.put_back(grey(7), 1), Outcome::Done);
        assert_eq!(open().colors(), [1, 7, 3].map(grey));
        // The last place may be gone meanwhile.
        custom.delete(grey(3));
        custom.delete(grey(7));
        custom.put_back(grey(3), 2);
        assert_eq!(custom.colors(), [1, 3].map(grey));
    }

    #[test]
    fn neither_program_undoes_what_the_other_did() {
        let dir = tempfile::tempdir().unwrap();
        let open = || Custom::from(Memory::at(dir.path(), FILE));
        let (mut pad, mut markup) = (open(), open());
        pad.add(grey(1));
        markup.add(grey(2));
        pad.add(grey(3));
        assert_eq!(pad.colors(), [1, 2, 3].map(grey));
        markup.change(grey(1), grey(4));
        pad.delete(grey(2));
        assert_eq!(pad.colors(), [4, 3].map(grey));
        // It is no longer there to be changed.
        assert_eq!(markup.change(grey(2), grey(5)), Outcome::Done);
        assert_eq!(markup.colors(), [4, 3, 5].map(grey));
        // Deleting all of them counts as well.
        for n in [4, 3, 5] {
            markup.delete(grey(n));
        }
        pad.look_again();
        assert!(pad.colors().is_empty());
        pad.add(grey(6));
        assert_eq!(open().colors(), [grey(6)]);
    }

    #[test]
    fn a_file_that_cannot_be_written_costs_no_color() {
        let dir = tempfile::tempdir().unwrap();
        let mut custom = Custom::from(Memory::at(dir.path(), FILE));
        custom.add(grey(1));
        // The new file is written there first.
        std::fs::create_dir(dir.path().join("inkdock/sketch-colors.new")).unwrap();
        custom.add(grey(2));
        custom.add(grey(3));
        assert_eq!(custom.colors(), [1, 2, 3].map(grey));
        custom.delete(grey(1));
        custom.look_again();
        assert_eq!(custom.colors(), [2, 3].map(grey));
    }

    #[test]
    fn a_damaged_file_does_no_harm() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("inkdock");
        std::fs::create_dir(&folder).unwrap();
        for (text, wanted) in [
            ("nonsense", vec![]),
            ("[colors]\nrecent=", vec![]),
            (
                "[colors]\nrecent=red;#12345;#1234567;#+12345;#12345g;\u{e9}\u{e9}\u{e9};#0a0B0c;",
                vec![Color(10, 11, 12)],
            ),
            (
                // As InkDock wrote it when it kept the last four.
                "[colors]\nrecent=#040404;#030303;#020202;#010101",
                [4, 3, 2, 1].map(grey).to_vec(),
            ),
            (
                "[colors]\nrecent=#010101;#010101;#020202;#030303;#040404;#050505;#060606;#070707;#080808;#090909;",
                [1, 2, 3, 4, 5, 6, 7, 8].map(grey).to_vec(),
            ),
        ] {
            std::fs::write(folder.join(FILE), text).unwrap();
            let custom = Custom::from(Memory::at(dir.path(), FILE));
            assert_eq!(custom.colors(), wanted, "{text}");
        }
    }

    #[test]
    fn drawing_goes_on_if_nothing_can_be_remembered() {
        let dir = tempfile::tempdir().unwrap();
        // A file where the folder should be.
        std::fs::write(dir.path().join("inkdock"), "").unwrap();
        let mut custom = Custom::from(Memory::at(dir.path(), FILE));
        custom.add(Color(1, 2, 3));
        custom.look_again();
        assert_eq!(custom.colors(), [Color(1, 2, 3)]);
    }
}
