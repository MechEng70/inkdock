// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the Microphone button means. Pure decisions, no sound code.
//!
//! Off is shown only when every input is muted.

use std::{
    collections::{BTreeSet, HashMap},
    path::Path,
};

use crate::store;

/// One sound input. Monitors of outputs are not inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub index: u32,
    pub name: String,
    pub muted: bool,
    /// The one that programs get if they ask for no other.
    pub is_used: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    On,
    Off,
    Absent,
}

impl State {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Absent => "absent",
        }
    }
}

/// A mute to apply to one input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mute {
    pub index: u32,
    pub muted: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Microphone {
    inputs: Vec<Input>,
    /// The user asked InkDock for off, and nobody has undone it since.
    want_off: bool,
    /// Inputs that InkDock muted. Others were muted already and stay muted.
    ours: BTreeSet<String>,
}

impl Microphone {
    #[must_use]
    pub fn state(&self) -> State {
        if self.inputs.is_empty() {
            State::Absent
        } else if self.inputs.iter().all(|i| i.muted) {
            State::Off
        } else {
            State::On
        }
    }

    /// Off because the user asked InkDock for it.
    #[must_use]
    pub fn is_turned_off(&self) -> bool {
        self.want_off && self.state() == State::Off
    }

    /// Whether the user's choice has arrived. On means the input in use as well, not
    /// just any.
    #[must_use]
    pub fn is_done(&self, on: bool) -> bool {
        match self.state() {
            State::On => on && !self.inputs.iter().any(|i| i.is_used && i.muted),
            State::Off => !on,
            State::Absent => false,
        }
    }

    /// Takes the inputs as they are now. Returns what must be muted.
    pub fn update(&mut self, inputs: Vec<Input>) -> Vec<Mute> {
        let before: HashMap<u32, bool> = self.inputs.iter().map(|i| (i.index, i.muted)).collect();
        // Someone turned an input back on elsewhere. That is their choice.
        if inputs
            .iter()
            .any(|i| !i.muted && before.get(&i.index) == Some(&true))
        {
            self.want_off = false;
        }
        let mut mutes = Vec::new();
        if self.want_off {
            for i in &inputs {
                if !i.muted && !before.contains_key(&i.index) {
                    self.ours.insert(i.name.clone());
                    mutes.push(Mute {
                        index: i.index,
                        muted: true,
                    });
                }
            }
        }
        self.inputs = inputs;
        mutes
    }

    /// The sound server went away. Inputs that return later count as new.
    pub fn lost(&mut self) {
        self.inputs.clear();
    }

    /// The user's choice. Returns what must change.
    pub fn set(&mut self, on: bool) -> Vec<Mute> {
        self.want_off = !on;
        let to = |i: &Input| Mute {
            index: i.index,
            muted: !on,
        };
        if !on {
            let live: Vec<_> = self.inputs.iter().filter(|i| !i.muted).collect();
            self.ours.extend(live.iter().map(|i| i.name.clone()));
            return live.into_iter().map(to).collect();
        }
        let muted = || self.inputs.iter().filter(|i| i.muted);
        let mut mutes: Vec<_> = muted()
            // The one in use always, also if GNOME muted it.
            .filter(|i| i.is_used || self.ours.contains(&i.name))
            .map(to)
            .collect();
        // On must mean that something can be heard.
        if mutes.is_empty() && self.state() == State::Off {
            mutes = muted().map(to).collect();
        }
        self.ours.clear();
        mutes
    }

    /// Remembers the choice across logins.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        let file = store::read(path);
        let ours = file
            .string("microphone", "muted-by-inkdock")
            .map(|names| names.lines().map(str::to_owned).collect())
            .unwrap_or_default();
        Self {
            inputs: Vec::new(),
            want_off: file.boolean("microphone", "off").unwrap_or(false),
            ours,
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let file = glib::KeyFile::new();
        file.set_boolean("microphone", "off", self.want_off);
        let ours: Vec<&str> = self.ours.iter().map(String::as_str).collect();
        file.set_string("microphone", "muted-by-inkdock", &ours.join("\n"));
        store::write(path, &file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(index: u32, muted: bool) -> Input {
        Input {
            index,
            name: format!("input{index}"),
            muted,
            is_used: false,
        }
    }

    fn used(index: u32, muted: bool) -> Input {
        Input {
            is_used: true,
            ..input(index, muted)
        }
    }

    fn mute(index: u32, muted: bool) -> Mute {
        Mute { index, muted }
    }

    #[test]
    fn off_needs_every_input_muted() {
        let mut m = Microphone::default();
        assert_eq!(m.state(), State::Absent);
        m.update(vec![input(1, true), input(2, false)]);
        assert_eq!(m.state(), State::On);
        assert_eq!(m.set(false), [mute(2, true)]);
        // Not off until it is confirmed.
        assert_eq!(m.state(), State::On);
        m.update(vec![input(1, true), input(2, true)]);
        assert_eq!(m.state(), State::Off);
        assert!(m.is_turned_off());
    }

    #[test]
    fn muted_elsewhere_is_not_turned_off_here() {
        let mut m = Microphone::default();
        m.update(vec![input(1, true)]);
        assert_eq!(m.state(), State::Off);
        assert!(!m.is_turned_off());
    }

    #[test]
    fn inputs_muted_before_stay_muted() {
        let mut m = Microphone::default();
        m.update(vec![input(1, true), input(2, false)]);
        m.set(false);
        m.update(vec![input(1, true), input(2, true)]);
        assert_eq!(m.set(true), [mute(2, false)]);
    }

    #[test]
    fn a_new_input_is_muted_while_off() {
        let mut m = Microphone::default();
        m.update(vec![input(1, false)]);
        m.set(false);
        m.update(vec![input(1, true)]);
        assert_eq!(
            m.update(vec![input(1, true), input(7, false)]),
            [mute(7, true)]
        );
        // One live input means on, however briefly.
        assert_eq!(m.state(), State::On);
        assert!(m.update(vec![input(1, true), input(7, true)]).is_empty());
        assert_eq!(m.state(), State::Off);
        assert_eq!(m.set(true), [mute(1, false), mute(7, false)]);
    }

    #[test]
    fn a_new_input_is_left_alone_while_on() {
        let mut m = Microphone::default();
        m.update(vec![input(1, false)]);
        assert!(m.update(vec![input(1, false), input(2, false)]).is_empty());
    }

    #[test]
    fn turning_one_on_elsewhere_wins() {
        let mut m = Microphone::default();
        m.update(vec![input(1, false), input(2, false)]);
        m.set(false);
        m.update(vec![input(1, true), input(2, true)]);
        assert!(m.update(vec![input(1, false), input(2, true)]).is_empty());
        assert_eq!(m.state(), State::On);
        // And new inputs are no longer muted.
        assert!(
            m.update(vec![input(1, false), input(2, true), input(3, false)])
                .is_empty()
        );
        // On still brings back the one InkDock muted.
        assert_eq!(m.set(true), [mute(2, false)]);
    }

    #[test]
    fn on_always_gives_a_live_input() {
        let mut m = Microphone::default();
        m.update(vec![input(1, true), input(2, true)]);
        assert_eq!(m.state(), State::Off);
        assert_eq!(m.set(true), [mute(1, false), mute(2, false)]);
    }

    #[test]
    fn on_brings_back_the_one_in_use_that_gnome_muted() {
        let mut m = Microphone::default();
        m.update(vec![used(1, true), input(2, false), input(3, true)]);
        assert_eq!(m.state(), State::On);
        assert_eq!(m.set(false), [mute(2, true)]);
        m.update(vec![used(1, true), input(2, true), input(3, true)]);
        assert_eq!(m.set(true), [mute(1, false), mute(2, false)]);
    }

    #[test]
    fn on_is_done_only_with_the_one_in_use() {
        let mut m = Microphone::default();
        assert!(!m.is_done(true) && !m.is_done(false));
        m.update(vec![used(1, true), input(2, false)]);
        assert!(!m.is_done(true) && !m.is_done(false));
        m.update(vec![used(1, false), input(2, true)]);
        assert!(m.is_done(true) && !m.is_done(false));
        m.update(vec![used(1, true), input(2, true)]);
        assert!(!m.is_done(true) && m.is_done(false));
    }

    #[test]
    fn on_turns_on_only_the_one_in_use_if_inkdock_muted_none() {
        let mut m = Microphone::default();
        m.update(vec![input(1, true), used(2, true)]);
        assert_eq!(m.set(true), [mute(2, false)]);
    }

    #[test]
    fn off_survives_a_new_login() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inkdock/microphone.ini");
        let mut m = Microphone::default();
        m.update(vec![input(1, false), input(2, true)]);
        m.set(false);
        m.save(&path).unwrap();
        let mut m = Microphone::load(&path);
        assert_eq!(m.state(), State::Absent);
        assert_eq!(
            m.update(vec![input(1, false), input(2, true)]),
            [mute(1, true)]
        );
        m.update(vec![input(1, true), input(2, true)]);
        assert_eq!(m.set(true), [mute(1, false)]);
        m.save(&path).unwrap();
        assert_eq!(Microphone::load(&path), Microphone::default());
    }

    #[test]
    fn a_restarted_sound_server_is_muted_again() {
        let mut m = Microphone::default();
        m.update(vec![input(1, false)]);
        m.set(false);
        m.update(vec![input(1, true)]);
        m.lost();
        assert_eq!(m.state(), State::Absent);
        assert_eq!(m.update(vec![input(1, false)]), [mute(1, true)]);
    }
}
