// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Fixed actions that need root. Takes one word and nothing else: no paths, no
//! numbers, no settings and no environment. Uses only the standard library.
//! For the lower screen it also looks at the Linux version, the laptop model and
//! the firmware, see [`power`].

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};

pub mod facts;
mod power;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// Not exactly one known action.
    Usage,
    /// No lower screen, or no camera.
    NoDevice,
    Write,
    /// The write was accepted, but reading it back gave something else.
    NotApplied,
    /// Some cameras were switched and some were not.
    Partial,
    /// The rest are reasons to leave the lower screen alone. Nothing was
    /// written. This Linux may use the power switch the other way round.
    OldLinux,
    /// Not the laptop that switching was tested on.
    OtherModel,
    /// The firmware can't be asked, for example because of Secure Boot.
    CannotAsk,
    /// The firmware and the power switch do not agree, or make no sense.
    NotSure,
}

impl Failure {
    #[must_use]
    pub fn code(self) -> u8 {
        match self {
            Self::Usage => 2,
            Self::NoDevice => 3,
            Self::Write => 4,
            Self::NotApplied => 5,
            Self::Partial => 6,
            Self::OldLinux => 7,
            Self::OtherModel => 8,
            Self::CannotAsk => 9,
            Self::NotSure => 10,
        }
    }

    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Self::Usage => {
                "usage: inkdock-helper screen-check | screen-on | screen-off | camera-on | camera-off"
            }
            Self::NoDevice => "device not found",
            Self::Write => "could not switch the device",
            Self::NotApplied => "the device did not switch",
            Self::Partial => "not every camera was switched",
            Self::OldLinux => "left alone: this needs Linux 7.3.4 or newer",
            Self::OtherModel => "left alone: this is not a UX8402VV",
            Self::CannotAsk => "left alone: the firmware can't be asked",
            Self::NotSure => "left alone: the firmware and the power switch do not agree",
        }
    }
}

const USB: &str = "sys/bus/usb";
const VIDEO_CLASS: &str = "0e";

/// Runs one action. `root` is `/`, except in tests.
pub fn run(args: &[OsString], root: &Path) -> Result<(), Failure> {
    let [action] = args else {
        return Err(Failure::Usage);
    };
    match action.to_str() {
        Some("screen-check") => power::check(root).map(|_| ()),
        Some("screen-on") => power::switch(root, true),
        Some("screen-off") => power::switch(root, false),
        Some("camera-on") => cameras(&root.join(USB), true),
        Some("camera-off") => cameras(&root.join(USB), false),
        _ => Err(Failure::Usage),
    }
}

/// Switches the video parts of every USB camera. All other parts, such as a
/// camera's microphone, are never touched.
fn cameras(usb: &Path, on: bool) -> Result<(), Failure> {
    let parts = video_parts(&usb.join("devices"));
    if parts.is_empty() {
        return Err(Failure::NoDevice);
    }
    let wanted = if on { "1" } else { "0" };
    // One that fails must not stop the others.
    let failed = parts
        .iter()
        .filter(|part| {
            let switch = part.join("authorized");
            write(&switch, wanted).is_err() || read(&switch).as_deref() != Ok(wanted)
        })
        .count();
    if on {
        // Only now, because a driver needs all parts of its camera. The kernel
        // does not look for a driver by itself. Parts without a driver of their
        // own give an error here, which means nothing.
        for part in parts.iter().filter(|p| !p.join("driver").exists()) {
            if let Some(name) = part.file_name().and_then(|n| n.to_str()) {
                let _ = write(&usb.join("drivers_probe"), name);
            }
        }
    }
    match failed {
        0 => Ok(()),
        n if n == parts.len() => Err(Failure::NotApplied),
        _ => Err(Failure::Partial),
    }
}

/// USB interfaces of the video class, as listed by the kernel.
fn video_parts(devices: &Path) -> Vec<PathBuf> {
    let mut parts: Vec<_> = fs::read_dir(devices)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|part| read(&part.join("bInterfaceClass")).as_deref() == Ok(VIDEO_CLASS))
        .collect();
    parts.sort();
    parts
}

fn write(path: &Path, value: &str) -> Result<(), Failure> {
    // Never creates a file.
    let open = fs::OpenOptions::new().write(true).truncate(true).open(path);
    open.and_then(|mut f| io::Write::write_all(&mut f, value.as_bytes()))
        .map_err(|_| Failure::Write)
}

fn read(path: &Path) -> Result<String, Failure> {
    fs::read_to_string(path)
        .map(|s| s.trim().to_owned())
        .map_err(|_| Failure::NotApplied)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(dir: &tempfile::TempDir, args: &[&str]) -> Result<(), Failure> {
        let args: Vec<_> = args.iter().map(OsString::from).collect();
        run(&args, dir.path())
    }

    /// The two cameras of the real computer: name, class.
    const PARTS: [(&str, &str); 10] = [
        ("3-8:1.0", "0e"),
        ("3-8:1.1", "0e"),
        ("3-8:1.2", "0e"),
        ("3-8:1.3", "0e"),
        ("3-2.3.4:1.0", "0e"),
        ("3-2.3.4:1.1", "0e"),
        ("3-2.3.4:1.2", "0e"),
        ("3-2.3.4:1.3", "01"),
        ("3-2.3.4:1.4", "01"),
        ("3-4:1.0", "03"),
    ];

    fn usb(parts: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("sys/bus/usb/devices/3-8")).unwrap();
        fs::write(dir.path().join("sys/bus/usb/drivers_probe"), "").unwrap();
        for (name, class) in parts {
            let part = dir.path().join("sys/bus/usb/devices").join(name);
            fs::create_dir_all(&part).unwrap();
            fs::write(part.join("bInterfaceClass"), format!("{class}\n")).unwrap();
            fs::write(part.join("authorized"), "1\n").unwrap();
        }
        dir
    }

    fn part(dir: &tempfile::TempDir, name: &str) -> PathBuf {
        dir.path().join("sys/bus/usb/devices").join(name)
    }

    fn authorized(dir: &tempfile::TempDir, name: &str) -> String {
        let text = fs::read_to_string(part(dir, name).join("authorized")).unwrap();
        text.trim().to_owned()
    }

    #[test]
    fn switches_every_camera_and_nothing_else() {
        let dir = usb(&PARTS);
        act(&dir, &["camera-off"]).unwrap();
        for (name, class) in PARTS {
            let wanted = if class == "0e" { "0" } else { "1" };
            assert_eq!(authorized(&dir, name), wanted, "{name}");
        }
        act(&dir, &["camera-on"]).unwrap();
        for (name, _) in PARTS {
            assert_eq!(authorized(&dir, name), "1", "{name}");
        }
    }

    #[test]
    fn a_microphone_someone_else_switched_off_stays_off() {
        let dir = usb(&PARTS);
        fs::write(part(&dir, "3-2.3.4:1.3").join("authorized"), "0").unwrap();
        act(&dir, &["camera-off"]).unwrap();
        act(&dir, &["camera-on"]).unwrap();
        assert_eq!(authorized(&dir, "3-2.3.4:1.3"), "0");
    }

    #[test]
    fn on_asks_for_a_driver_only_where_there_is_none() {
        let dir = usb(&[("1-1:1.0", "0e"), ("1-1:1.1", "0e"), ("1-1:1.2", "01")]);
        fs::create_dir(part(&dir, "1-1:1.1").join("driver")).unwrap();
        let asked = || fs::read_to_string(dir.path().join("sys/bus/usb/drivers_probe")).unwrap();
        act(&dir, &["camera-off"]).unwrap();
        assert_eq!(asked(), "");
        act(&dir, &["camera-on"]).unwrap();
        assert_eq!(asked(), "1-1:1.0");
    }

    #[test]
    fn one_bad_camera_does_not_stop_the_others() {
        let dir = usb(&[("1-1:1.0", "0e"), ("1-2:1.0", "0e")]);
        // A folder cannot be written, like a switch that refuses.
        let bad = part(&dir, "1-1:1.0").join("authorized");
        fs::remove_file(&bad).unwrap();
        fs::create_dir(&bad).unwrap();
        assert_eq!(act(&dir, &["camera-off"]), Err(Failure::Partial));
        assert_eq!(authorized(&dir, "1-2:1.0"), "0");

        let dir = usb(&[("1-1:1.0", "0e")]);
        let bad = part(&dir, "1-1:1.0").join("authorized");
        fs::remove_file(&bad).unwrap();
        // It accepts everything and keeps nothing.
        std::os::unix::fs::symlink("/dev/null", &bad).unwrap();
        assert_eq!(act(&dir, &["camera-off"]), Err(Failure::NotApplied));
    }

    #[test]
    fn no_camera_is_not_success() {
        let dir = usb(&[("3-4:1.0", "03")]);
        assert_eq!(act(&dir, &["camera-off"]), Err(Failure::NoDevice));
        assert_eq!(authorized(&dir, "3-4:1.0"), "1");
    }

    #[test]
    fn refuses_anything_else() {
        let dir = usb(&PARTS);
        for args in [
            &[][..],
            &[""],
            &["on"],
            &["screen-off "],
            &["SCREEN-OFF"],
            &["screen-off", "screen-off"],
            &["screen-off", "/etc/passwd"],
            &["../screen-off"],
            &["screen-check", "UX8402VV"],
            &["screen-check", "--untested-hardware"],
            &["camera"],
            &["camera-off", "3-8:1.0"],
        ] {
            assert_eq!(act(&dir, args), Err(Failure::Usage), "{args:?}");
        }
        assert_eq!(authorized(&dir, "3-8:1.0"), "1");
    }

    /// The service tells these apart, and an older helper gives 2 for a word it
    /// does not know. So a number never changes its meaning.
    #[test]
    fn every_failure_has_its_own_number() {
        let all = [
            (Failure::Usage, 2),
            (Failure::NoDevice, 3),
            (Failure::Write, 4),
            (Failure::NotApplied, 5),
            (Failure::Partial, 6),
            (Failure::OldLinux, 7),
            (Failure::OtherModel, 8),
            (Failure::CannotAsk, 9),
            (Failure::NotSure, 10),
        ];
        for (failure, code) in all {
            assert_eq!(failure.code(), code, "{failure:?}");
        }
    }
}
