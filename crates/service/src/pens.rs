// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The pens and the screens they belong to. InkDock repairs only what cannot
//! be the user's choice, and puts back at uninstall only what it wrote itself.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use gio::prelude::*;

use crate::{
    screen::{LOWER, Lit, MAIN, ScreenId, Sys},
    store::{self, Settings as Store},
};

const SCHEMA: &str = "org.gnome.desktop.peripherals.tablet";
const PATH: &str = "/org/gnome/desktop/peripherals/tablets";
const SERIAL: &str = "0x00000000";
const NOT_CHANGED: &str = "The pen settings could not be changed";
pub const UNKNOWN: &str = "InkDock does not recognize the pens or screens of this computer.";

struct Pen {
    vendor: &'static str,
    product: &'static str,
    name: &'static str,
    screen: ScreenId,
    other: ScreenId,
    /// Used when the screen is not connected now.
    usual_connector: &'static str,
}

const PENS: [Pen; 2] = [
    Pen {
        vendor: "04f3",
        product: "2f2a",
        name: "The pen for the lower screen",
        screen: LOWER,
        other: MAIN,
        usual_connector: "DP-1",
    },
    Pen {
        vendor: "04f3",
        product: "2f29",
        name: "The pen for the main screen",
        screen: MAIN,
        other: LOWER,
        usual_connector: "eDP-1",
    },
];

impl Pen {
    fn id(&self) -> String {
        format!("{}:{}", self.vendor, self.product)
    }

    fn is_there(&self, sys: &Sys) -> bool {
        let is = |path: PathBuf, wanted| fs::read_to_string(path).is_ok_and(|t| t.trim() == wanted);
        let inputs = fs::read_dir(sys.join("class/input")).into_iter().flatten();
        inputs.flatten().any(|input| {
            let id = input.path().join("device/id");
            is(id.join("vendor"), self.vendor) && is(id.join("product"), self.product)
        })
    }
}

/// What a pen is set to now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Set {
    /// Never set, or not a setting that GNOME could use.
    Nothing,
    Own,
    /// The other built-in screen.
    Other,
    Elsewhere,
}

fn set_to(pen: &Pen, output: &[String]) -> Set {
    let [vendor, product, _, ..] = output else {
        return Set::Nothing;
    };
    let is = |screen: ScreenId| {
        *vendor == screen.vendor && product.eq_ignore_ascii_case(&screen.product_text())
    };
    if output.len() > 4 || vendor.is_empty() || product.is_empty() {
        Set::Nothing
    } else if is(pen.screen) {
        Set::Own
    } else if is(pen.other) {
        Set::Other
    } else {
        Set::Elsewhere
    }
}

fn value(screen: ScreenId, connector: &str) -> Vec<String> {
    [screen.vendor, &screen.product_text(), SERIAL, connector]
        .map(str::to_owned)
        .into()
}

pub struct Pens<'a> {
    sys: &'a Sys,
    store: &'a Store,
    /// What was there before InkDock, and what InkDock wrote by itself.
    first: PathBuf,
    /// Every value that was ever replaced, for a person to read.
    log: PathBuf,
}

impl<'a> Pens<'a> {
    #[must_use]
    pub fn new(sys: &'a Sys, store: &'a Store, folder: &Path) -> Self {
        Self {
            sys,
            store,
            first: folder.join("pens.ini"),
            log: folder.join("pens-backup.txt"),
        }
    }

    /// Whether this computer has both pens and both screens. The lower screen
    /// may be dark.
    #[must_use]
    pub fn is_known(&self) -> bool {
        PENS.iter().all(|pen| pen.is_there(self.sys))
            && self.sys.connector(MAIN).is_some()
            && (self.sys.connector(LOWER).is_some() || self.sys.lit() == Lit::Off)
    }

    fn settings(&self, pen: &Pen) -> io::Result<gio::Settings> {
        self.store
            .open(SCHEMA, &format!("{PATH}/{}/", pen.id()))
            .ok_or_else(|| io::Error::other("GNOME's pen settings are missing"))
    }

    fn output(&self, pen: &Pen) -> io::Result<Vec<String>> {
        let settings = self.settings(pen)?;
        Ok(settings
            .strv("output")
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    /// Saves how both pens are set, unless that was done before. Also that a
    /// setting was not there. Returns whether it saved anything.
    pub fn backup(&self) -> io::Result<bool> {
        let file = store::read(&self.first);
        let mut is_new = false;
        for pen in &PENS {
            let id = pen.id();
            if file.has_group(&id) {
                continue;
            }
            is_new = true;
            let settings = self.settings(pen)?;
            for key in ["output", "mapping"] {
                let old = settings.user_value(key);
                let old = old.map_or_else(String::new, |v| v.print(false).to_string());
                file.set_string(&id, key, &old);
            }
        }
        if is_new {
            store::write(&self.first, &file)?;
        }
        Ok(is_new)
    }

    /// Writes a new value and reads it back. Saves the old one first. The note
    /// says that InkDock did this by itself, so it may be undone later.
    fn set(&self, pen: &Pen, output: &[String], is_by_itself: bool) -> io::Result<()> {
        self.backup()?;
        let settings = self.settings(pen)?;
        let now = self.output(pen)?;
        self.save(pen, "output", &format!("{now:?}"))?;
        let file = store::read(&self.first);
        let id = pen.id();
        let old = settings.user_value("output");
        let old = old.map_or_else(String::new, |v| v.print(false).to_string());
        // A value that the user chose after installing stays the user's.
        let is_ours = old == file.string(&id, "output").unwrap_or_default()
            || file.string(&id, "ours").is_ok_and(|ours| ours == old);
        let new = output.to_variant().print(false).to_string();
        if is_by_itself && is_ours {
            file.set_string(&id, "ours", &new);
        } else {
            let _ = file.remove_key(&id, "ours");
        }
        store::write(&self.first, &file)?;
        let list: Vec<&str> = output.iter().map(String::as_str).collect();
        settings
            .set_strv("output", list)
            .map_err(io::Error::other)?;
        if self.output(pen)? == output {
            Ok(())
        } else {
            Err(io::Error::other(NOT_CHANGED))
        }
    }

    /// Only what cannot be a choice: a setting that is missing or damaged, or a
    /// screen whose connector got another name. Returns how many were changed.
    pub fn repair(&self) -> io::Result<usize> {
        let mut changed = 0;
        for pen in &PENS {
            if !pen.is_there(self.sys) {
                continue;
            }
            let now = self.output(pen)?;
            let screen = match set_to(pen, &now) {
                Set::Nothing | Set::Own => pen.screen,
                Set::Other => pen.other,
                Set::Elsewhere => continue,
            };
            let Some(connector) = self.sys.connector(screen) else {
                continue;
            };
            let wanted = value(screen, &connector);
            // GNOME also takes three parts, without a connector.
            if now != wanted && now != wanted[..3] {
                self.set(pen, &wanted, true)?;
                changed += 1;
            }
        }
        gio::Settings::sync();
        Ok(changed)
    }

    /// A line about each pen.
    pub fn report(&self) -> io::Result<Vec<String>> {
        PENS.iter()
            .map(|pen| {
                let is = match set_to(pen, &self.output(pen)?) {
                    Set::Nothing => "is not set to a screen",
                    Set::Own if self.settings(pen)?.string("mapping") != "absolute" => {
                        "is set to its screen, but moves like a mouse"
                    }
                    Set::Own => "is set to its screen",
                    Set::Other => return Ok(crossed(pen)),
                    Set::Elsewhere => "is assigned to another monitor",
                };
                Ok(format!("{} {is}", pen.name))
            })
            .collect()
    }

    /// What to ask the user about, if a pen is on the other built-in screen.
    pub fn crossed(&self) -> io::Result<Option<String>> {
        if !self.is_known() {
            return Ok(None);
        }
        let mut found = Vec::new();
        for pen in &PENS {
            if set_to(pen, &self.output(pen)?) == Set::Other {
                found.push(crossed(pen));
            }
        }
        Ok((!found.is_empty()).then(|| found.join(". ") + "."))
    }

    /// Sets each pen to its own screen, because the user asked for it. With
    /// `only_crossed`, only those that are on the other built-in screen.
    pub fn reset(&self, only_crossed: bool) -> io::Result<()> {
        if !self.is_known() {
            return Err(io::Error::other(UNKNOWN));
        }
        for pen in &PENS {
            let now = self.output(pen)?;
            let is = set_to(pen, &now);
            if only_crossed && is != Set::Other {
                continue;
            }
            // A dark screen has no connector. Login corrects it later.
            let kept = now.get(3).filter(|c| is == Set::Own && !c.is_empty());
            let connector = self
                .sys
                .connector(pen.screen)
                .or_else(|| kept.cloned())
                .unwrap_or_else(|| pen.usual_connector.to_owned());
            self.set(pen, &value(pen.screen, &connector), false)?;
            let settings = self.settings(pen)?;
            let mapping = settings.string("mapping");
            if !only_crossed && mapping != "absolute" {
                self.save(pen, "mapping", &format!("{:?}", mapping.as_str()))?;
                settings
                    .set_string("mapping", "absolute")
                    .map_err(io::Error::other)?;
                if settings.string("mapping") != "absolute" {
                    return Err(io::Error::other(NOT_CHANGED));
                }
            }
        }
        gio::Settings::sync();
        Ok(())
    }

    /// For uninstalling. Puts back what was there before InkDock, but only
    /// where the present value is still the one that InkDock wrote by itself.
    pub fn restore(&self) -> io::Result<()> {
        let file = store::read(&self.first);
        for pen in &PENS {
            let id = pen.id();
            let Ok(ours) = file.string(&id, "ours") else {
                continue;
            };
            let settings = self.settings(pen)?;
            let now = settings.user_value("output");
            if now.is_none_or(|v| v.print(false) != ours) {
                continue;
            }
            let old = file.string(&id, "output").unwrap_or_default();
            if old.is_empty() {
                settings.reset("output");
            } else {
                let old = glib::Variant::parse(Some(glib::VariantTy::STRING_ARRAY), &old)
                    .map_err(io::Error::other)?;
                settings
                    .set_value("output", &old)
                    .map_err(io::Error::other)?;
            }
        }
        gio::Settings::sync();
        // The next installation starts with what is there then.
        match fs::rename(&self.first, self.first.with_extension("old")) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    fn save(&self, pen: &Pen, key: &str, old: &str) -> io::Result<()> {
        if let Some(folder) = self.log.parent() {
            fs::create_dir_all(folder)?;
        }
        let when = glib::DateTime::now_local()
            .and_then(|t| t.format("%F %T"))
            .unwrap_or_default();
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log)?;
        writeln!(file, "{when} pen {} {key} was {old}", pen.id())
    }
}

fn crossed(pen: &Pen) -> String {
    let other = if pen.other == MAIN { "main" } else { "lower" };
    format!("{} is assigned to the {other} screen", pen.name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::tests::{BOE, SDC, fake};

    const LOWER_PEN: &str = "04f3:2f2a";
    const MAIN_PEN: &str = "04f3:2f29";
    const ON_LOWER: [&str; 4] = ["BOE", "0x0a8d", SERIAL, "DP-1"];
    const ON_MAIN: [&str; 4] = ["SDC", "0x4190", SERIAL, "eDP-1"];
    const ON_EXTERNAL: [&str; 4] = ["SAM", "0x7058", "0x01000e00", "DP-5"];

    struct Desk {
        dir: tempfile::TempDir,
        sys: Sys,
        store: Store,
    }

    impl Desk {
        fn new(screens: &[(&str, [u8; 4])], power: &str) -> Self {
            let dir = fake(screens, power, "203");
            for (event, product) in [("event4", "2f29"), ("event6", "2f2a")] {
                let id = dir
                    .path()
                    .join("sys/class/input")
                    .join(event)
                    .join("device/id");
                fs::create_dir_all(&id).unwrap();
                fs::write(id.join("vendor"), "04f3\n").unwrap();
                fs::write(id.join("product"), format!("{product}\n")).unwrap();
            }
            Self {
                sys: Sys::at(dir.path()),
                dir,
                store: Store::in_memory(),
            }
        }

        fn lit() -> Self {
            Self::new(&[("card1-DP-1", BOE), ("card1-eDP-1", SDC)], "0")
        }

        fn pens(&self) -> Pens<'_> {
            Pens::new(&self.sys, &self.store, &self.dir.path().join("state"))
        }

        /// The same settings on a computer that looks different.
        fn seen_by<'a>(&'a self, other: &'a Self) -> Pens<'a> {
            Pens::new(&other.sys, &self.store, &self.dir.path().join("state"))
        }

        fn pen(&self, id: &str) -> gio::Settings {
            self.store.open(SCHEMA, &format!("{PATH}/{id}/")).unwrap()
        }

        fn choose(&self, id: &str, output: &[&str]) {
            self.pen(id).set_strv("output", output).unwrap();
        }

        fn output(&self, id: &str) -> Vec<String> {
            let list = self.pen(id).strv("output");
            list.iter().map(ToString::to_string).collect()
        }

        fn is_unset(&self, id: &str) -> bool {
            self.pen(id).user_value("output").is_none()
        }
    }

    #[test]
    fn repairs_what_is_missing_or_damaged() {
        for damaged in [
            &[][..],
            &[""],
            &["", "", ""],
            &["BOE", "0x0a8d"],
            &["", "", "", "DP-1"],
            &["a", "b", "c", "d", "e"],
        ] {
            let desk = Desk::lit();
            desk.choose(LOWER_PEN, damaged);
            assert_eq!(desk.pens().repair().unwrap(), 2, "{damaged:?}");
            assert_eq!(desk.output(LOWER_PEN), ON_LOWER);
            assert_eq!(desk.output(MAIN_PEN), ON_MAIN);
            // Right now: nothing is written again.
            assert_eq!(desk.pens().repair().unwrap(), 0);
        }
    }

    #[test]
    fn keeps_every_choice() {
        let desk = Desk::lit();
        // Crossed, and an external monitor.
        desk.choose(LOWER_PEN, &ON_MAIN);
        desk.choose(MAIN_PEN, &ON_EXTERNAL);
        desk.pen(MAIN_PEN)
            .set_string("mapping", "relative")
            .unwrap();
        desk.pen(MAIN_PEN).set_boolean("left-handed", true).unwrap();
        assert_eq!(desk.pens().repair().unwrap(), 0);
        assert_eq!(desk.output(LOWER_PEN), ON_MAIN);
        assert_eq!(desk.output(MAIN_PEN), ON_EXTERNAL);
        assert_eq!(desk.pen(MAIN_PEN).string("mapping"), "relative");
        // As an older GNOME saves it.
        desk.choose(LOWER_PEN, &ON_LOWER[..3]);
        assert_eq!(desk.pens().repair().unwrap(), 0);
        assert_eq!(desk.output(LOWER_PEN), ON_LOWER[..3]);
    }

    #[test]
    fn follows_a_connector_with_a_new_name() {
        let desk = Desk::lit();
        desk.pens().repair().unwrap();
        let moved = Desk::new(&[("card0-DP-4", BOE), ("card1-eDP-1", SDC)], "0");
        assert_eq!(desk.seen_by(&moved).repair().unwrap(), 1);
        assert_eq!(desk.output(LOWER_PEN)[3], "DP-4");
        // Also for a crossed pen, which stays crossed.
        desk.choose(MAIN_PEN, &ON_LOWER);
        assert_eq!(desk.seen_by(&moved).repair().unwrap(), 1);
        assert_eq!(desk.output(MAIN_PEN)[..2], ON_LOWER[..2]);
        assert_eq!(desk.output(MAIN_PEN)[3], "DP-4");
    }

    #[test]
    fn writes_nothing_without_the_pen_or_its_screen() {
        // Dark: the screen can't be recognized now.
        let desk = Desk::new(&[("card1-eDP-1", SDC)], "4");
        assert_eq!(desk.pens().repair().unwrap(), 1);
        assert!(desk.is_unset(LOWER_PEN));
        let desk = Desk::lit();
        fs::remove_dir_all(desk.dir.path().join("sys/class/input")).unwrap();
        assert_eq!(desk.pens().repair().unwrap(), 0);
        assert!(desk.is_unset(LOWER_PEN) && desk.is_unset(MAIN_PEN));
        assert!(!desk.dir.path().join("state").exists());
    }

    #[test]
    fn asks_only_about_the_other_built_in_screen() {
        let desk = Desk::lit();
        assert_eq!(desk.pens().crossed().unwrap(), None);
        desk.choose(LOWER_PEN, &ON_EXTERNAL);
        assert_eq!(desk.pens().crossed().unwrap(), None);
        desk.choose(LOWER_PEN, &ON_MAIN);
        assert_eq!(
            desk.pens().crossed().unwrap().unwrap(),
            "The pen for the lower screen is assigned to the main screen."
        );
        desk.choose(MAIN_PEN, &ON_LOWER);
        assert_eq!(
            desk.pens().crossed().unwrap().unwrap(),
            "The pen for the lower screen is assigned to the main screen. The pen for the main screen is assigned to the lower screen."
        );
        fs::remove_dir_all(desk.dir.path().join("sys/class/input")).unwrap();
        assert_eq!(desk.pens().crossed().unwrap(), None);
    }

    #[test]
    fn a_yes_fixes_only_the_crossed_pen() {
        let desk = Desk::lit();
        desk.choose(LOWER_PEN, &ON_MAIN);
        desk.choose(MAIN_PEN, &ON_EXTERNAL);
        desk.pens().reset(true).unwrap();
        assert_eq!(desk.output(LOWER_PEN), ON_LOWER);
        assert_eq!(desk.output(MAIN_PEN), ON_EXTERNAL);
    }

    #[test]
    fn a_reset_sets_both_and_saves_the_old_values() {
        let desk = Desk::lit();
        desk.choose(LOWER_PEN, &ON_MAIN);
        desk.choose(MAIN_PEN, &ON_EXTERNAL);
        desk.pen(LOWER_PEN)
            .set_string("mapping", "relative")
            .unwrap();
        desk.pen(LOWER_PEN)
            .set_boolean("left-handed", true)
            .unwrap();
        desk.pens().reset(false).unwrap();
        assert_eq!(desk.output(LOWER_PEN), ON_LOWER);
        assert_eq!(desk.output(MAIN_PEN), ON_MAIN);
        assert_eq!(desk.pen(LOWER_PEN).string("mapping"), "absolute");
        assert!(desk.pen(LOWER_PEN).boolean("left-handed"));
        let log = fs::read_to_string(desk.dir.path().join("state/pens-backup.txt")).unwrap();
        for old in ["SDC", "SAM", "mapping was \"relative\""] {
            assert!(log.contains(old), "{old}: {log}");
        }
    }

    #[test]
    fn a_reset_works_while_the_lower_screen_is_dark() {
        let desk = Desk::new(&[("card1-eDP-1", SDC)], "4");
        desk.pens().reset(false).unwrap();
        assert_eq!(desk.output(LOWER_PEN), ON_LOWER);
        desk.choose(LOWER_PEN, &["BOE", "0x0a8d", SERIAL, "DP-4"]);
        desk.pens().reset(false).unwrap();
        assert_eq!(desk.output(LOWER_PEN)[3], "DP-4");
    }

    #[test]
    fn a_reset_refuses_an_unknown_computer() {
        let no_pens = Desk::lit();
        fs::remove_dir_all(no_pens.dir.path().join("sys/class/input")).unwrap();
        let no_lower = Desk::new(&[("card1-eDP-1", SDC)], "0");
        let no_main = Desk::new(&[("card1-DP-1", BOE)], "0");
        for desk in [no_pens, no_lower, no_main] {
            let problem = desk.pens().reset(false).unwrap_err();
            assert_eq!(problem.to_string(), UNKNOWN);
            assert!(desk.is_unset(LOWER_PEN) && desk.is_unset(MAIN_PEN));
        }
    }

    #[test]
    fn uninstalling_puts_back_what_was_there() {
        let desk = Desk::lit();
        let damaged = ["BOE", "0x0a8d"];
        desk.choose(MAIN_PEN, &damaged);
        assert!(desk.pens().backup().unwrap());
        assert!(!desk.pens().backup().unwrap(), "keeps the first one");
        desk.pens().repair().unwrap();
        // A later repair by itself is still InkDock's own.
        let moved = Desk::new(&[("card0-DP-4", BOE), ("card1-eDP-1", SDC)], "0");
        assert_eq!(desk.seen_by(&moved).repair().unwrap(), 1);
        desk.pens().restore().unwrap();
        assert!(desk.is_unset(LOWER_PEN));
        assert_eq!(desk.output(MAIN_PEN), damaged);
        // A new installation saves what is there then.
        assert!(desk.pens().backup().unwrap());
    }

    #[test]
    fn uninstalling_keeps_what_the_user_chose() {
        // Another choice after installing.
        let desk = Desk::lit();
        desk.pens().repair().unwrap();
        desk.choose(LOWER_PEN, &ON_EXTERNAL);
        desk.pens().restore().unwrap();
        assert_eq!(desk.output(LOWER_PEN), ON_EXTERNAL);

        // A reset, although InkDock had written the same by itself before.
        let desk = Desk::lit();
        desk.pens().repair().unwrap();
        desk.pens().reset(false).unwrap();
        desk.pens().restore().unwrap();
        assert_eq!(desk.output(LOWER_PEN), ON_LOWER);

        // A yes at install, and a new connector name after that.
        let desk = Desk::lit();
        desk.choose(LOWER_PEN, &ON_MAIN);
        desk.pens().backup().unwrap();
        desk.pens().reset(true).unwrap();
        let moved = Desk::new(&[("card0-DP-4", BOE), ("card1-eDP-1", SDC)], "0");
        desk.seen_by(&moved).repair().unwrap();
        desk.pens().restore().unwrap();
        assert_eq!(desk.output(LOWER_PEN)[..2], ON_LOWER[..2]);

        // Nothing was ever saved.
        Desk::lit().pens().restore().unwrap();
    }

    #[test]
    fn the_report_changes_nothing() {
        let desk = Desk::lit();
        desk.choose(LOWER_PEN, &ON_MAIN);
        assert_eq!(
            desk.pens().report().unwrap(),
            [
                "The pen for the lower screen is assigned to the main screen",
                "The pen for the main screen is not set to a screen"
            ]
        );
        assert!(desk.is_unset(MAIN_PEN));
        desk.pens().reset(false).unwrap();
        desk.pen(MAIN_PEN)
            .set_string("mapping", "relative")
            .unwrap();
        assert_eq!(
            desk.pens().report().unwrap(),
            [
                "The pen for the lower screen is set to its screen",
                "The pen for the main screen is set to its screen, but moves like a mouse"
            ]
        );
    }
}
