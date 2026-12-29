// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The lower screen's power switch. Some kernels use its values the other way
//! round, so it is only used after the firmware has confirmed what they mean.

use std::{
    fs::{File, TryLockError},
    path::Path,
    thread,
    time::{Duration, Instant},
};

use crate::{Failure, facts, read, write};

const BACKLIGHT: &str = "sys/class/backlight/asus_screenpad";
/// Known from the driver's source since Linux 7.3.4, and checked on the tested
/// laptop on 2026-12-27, see design.md section 2.
const ON: &str = "0";
const OFF: &str = "4";
/// Used when the stored brightness would leave the screen black.
const VISIBLE: &str = "128";

/// Where the kernel driver answers questions about the firmware. A file beside
/// these two can change devices. It is never used.
const FIRMWARE: &str = "sys/kernel/debug/asus-nb-wmi";
/// The number of the lower screen's power. Writing it only chooses what to read.
const QUESTION: &str = "0x50031";
const NO_QUESTION: &str = "0";
const ANSWER: &str = "DSTS(0x50031) = 0x";

/// Whether the screen is lit, if the firmware and the power switch agree on
/// it. `root` is `/`, except in tests. Changes nothing.
pub fn check(root: &Path) -> Result<bool, Failure> {
    if !facts::is_tested_model(root) {
        return Err(Failure::OtherModel);
    }
    if !facts::is_linux_new_enough(root) {
        return Err(Failure::OldLinux);
    }
    let power = root.join(BACKLIGHT).join("bl_power");
    if !power.is_file() {
        return Err(Failure::NoDevice);
    }
    let is_lit = ask(root)?;
    match read(&power).as_deref() {
        Ok(ON) if is_lit => Ok(true),
        Ok(OFF) if !is_lit => Ok(false),
        _ => Err(Failure::NotSure),
    }
}

/// Asks the firmware whether the screen is lit. One helper at a time, and the
/// question does not stay behind: another program that reads the file which can
/// change devices would then switch this very screen off.
fn ask(root: &Path) -> Result<bool, Failure> {
    let firmware = root.join(FIRMWARE);
    let question = firmware.join("dev_id");
    let lock = File::options().write(true).open(&question);
    let lock = lock.map_err(|_| Failure::CannotAsk)?;
    // Not forever, because a stopped helper would block all others.
    let mut tries = 0;
    while let Err(problem) = lock.try_lock() {
        if matches!(problem, TryLockError::Error(_)) {
            return Err(Failure::CannotAsk);
        }
        tries += 1;
        if tries == 40 {
            return Err(Failure::NotSure);
        }
        thread::sleep(Duration::from_millis(50));
    }
    write(&question, QUESTION).map_err(|_| Failure::CannotAsk)?;
    let answer = read(&firmware.join("dsts"));
    let _ = write(&question, NO_QUESTION);
    let answer = answer.map_err(|_| Failure::CannotAsk)?;
    // The answer names the question, in case another program just asked its own.
    answer
        .strip_prefix(ANSWER)
        .and_then(|value| u32::from_str_radix(value, 16).ok())
        // Any other value than 0 in the lowest byte means lit, as in the driver.
        .map(|value| value & 0xff != 0)
        .ok_or(Failure::NotSure)
}

pub fn switch(root: &Path, on: bool) -> Result<(), Failure> {
    if check(root)? == on {
        return Ok(());
    }
    let device = root.join(BACKLIGHT);
    let power = device.join("bl_power");
    let wanted = if on { ON } else { OFF };
    write(&power, wanted)?;
    if on {
        // The driver ignores a power value it thinks it already has. Writing
        // the brightness always applies the power again.
        let brightness = device.join("brightness");
        let level = read(&brightness)?;
        let level = match level.parse::<u32>() {
            Ok(1..) => level,
            _ => VISIBLE.to_owned(),
        };
        write(&brightness, &level)?;
    }
    // If the screen did not follow, no other value is tried.
    let start = Instant::now();
    for _ in 0..10 {
        if check(root) == Ok(on) {
            return Ok(());
        }
        // Another helper may be in the way each time.
        if start.elapsed() > Duration::from_secs(4) {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err(Failure::NotApplied)
}
#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeMap,
        ffi::OsString,
        fs,
        path::PathBuf,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
    };

    use super::*;

    const LIT: &str = "DSTS(0x50031) = 0x10001\n";
    const DARK: &str = "DSTS(0x50031) = 0x10000\n";
    const ACTIONS: [&str; 3] = ["screen-check", "screen-on", "screen-off"];

    /// The tested laptop: a file for everything the helper may look at.
    struct Computer(tempfile::TempDir);

    impl Computer {
        fn new(power: &str, answer: &str) -> Self {
            let this = Self(tempfile::tempdir().unwrap());
            this.set("proc/sys/kernel/osrelease", "7.3.11-300.fc45.x86_64\n");
            this.set("sys/class/dmi/id/board_name", "UX8402VV\n");
            this.set(&format!("{BACKLIGHT}/bl_power"), power);
            this.set(&format!("{BACKLIGHT}/brightness"), "203\n");
            this.set(&format!("{FIRMWARE}/dev_id"), "0x00000000\n");
            this.set(&format!("{FIRMWARE}/devs"), "");
            this.set(&format!("{FIRMWARE}/dsts"), answer);
            this
        }

        fn path(&self, file: &str) -> PathBuf {
            self.0.path().join(file)
        }

        fn set(&self, file: &str, text: &str) {
            fs::create_dir_all(self.path(file).parent().unwrap()).unwrap();
            fs::write(self.path(file), text).unwrap();
        }

        /// A folder in its place cannot be read or written, like a file that
        /// the kernel refuses.
        fn refuse(&self, file: &str) {
            fs::remove_file(self.path(file)).unwrap();
            fs::create_dir(self.path(file)).unwrap();
        }

        fn act(&self, action: &str) -> Result<(), Failure> {
            crate::run(&[OsString::from(action)], self.0.path())
        }

        fn screen(&self, file: &str) -> String {
            fs::read_to_string(self.path(BACKLIGHT).join(file)).unwrap()
        }

        /// Every file and when it was last written, without the question.
        fn files(&self) -> BTreeMap<PathBuf, (String, std::time::SystemTime)> {
            let mut found = BTreeMap::new();
            let mut folders = vec![self.0.path().to_owned()];
            while let Some(folder) = folders.pop() {
                for entry in fs::read_dir(folder).unwrap().flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        folders.push(path);
                    } else if !path.ends_with("dev_id") {
                        let written = entry.metadata().unwrap().modified().unwrap();
                        found.insert(path.clone(), (fs::read_to_string(path).unwrap(), written));
                    }
                }
            }
            found
        }

        /// Runs `work` while the firmware follows the power switch.
        fn follow<T>(&self, work: impl FnOnce() -> T) -> T {
            let stop = Arc::new(AtomicBool::new(false));
            let (power, dsts) = (
                self.path(BACKLIGHT).join("bl_power"),
                self.path(FIRMWARE).join("dsts"),
            );
            let panel = thread::spawn({
                let stop = stop.clone();
                move || {
                    while !stop.load(Ordering::Relaxed) {
                        let answer = match fs::read_to_string(&power).unwrap().trim() {
                            "0" => LIT,
                            "4" => DARK,
                            _ => "",
                        };
                        if !answer.is_empty() && fs::read_to_string(&dsts).unwrap() != answer {
                            // Never half written.
                            let new = dsts.with_extension("new");
                            fs::write(&new, answer).unwrap();
                            fs::rename(new, &dsts).unwrap();
                        }
                        thread::sleep(Duration::from_millis(5));
                    }
                }
            });
            let result = work();
            stop.store(true, Ordering::Relaxed);
            panel.join().unwrap();
            result
        }

        /// No action may write anything, not even the same value.
        fn is_left_alone(&self, wanted: Failure, why: &str) {
            for action in ACTIONS {
                let before = self.files();
                assert_eq!(self.act(action), Err(wanted), "{why}: {action}");
                assert_eq!(self.files(), before, "{why}: {action}");
            }
        }
    }

    #[test]
    fn switches_off_and_on() {
        let computer = Computer::new("0\n", LIT);
        computer.follow(|| {
            computer.act("screen-off").unwrap();
            assert_eq!(computer.screen("bl_power"), "4");
            computer.act("screen-check").unwrap();
            computer.act("screen-on").unwrap();
        });
        assert_eq!(computer.screen("bl_power"), "0");
        assert_eq!(computer.screen("brightness"), "203");
    }

    #[test]
    fn on_is_never_black() {
        for bad in ["0", "", "nonsense"] {
            let computer = Computer::new("4\n", DARK);
            computer.set(&format!("{BACKLIGHT}/brightness"), bad);
            computer.follow(|| computer.act("screen-on")).unwrap();
            assert_eq!(computer.screen("brightness"), VISIBLE);
        }
    }

    #[test]
    fn checking_changes_nothing() {
        for (power, answer) in [("0\n", LIT), ("4\n", DARK)] {
            let computer = Computer::new(power, answer);
            let before = computer.files();
            assert_eq!(computer.act("screen-check"), Ok(()));
            assert_eq!(computer.files(), before);
            // Reading the file beside it by accident would now do nothing here.
            let left = fs::read_to_string(computer.path(FIRMWARE).join("dev_id")).unwrap();
            assert_eq!(left, "0");
        }
    }

    /// Answers only when asked, through a pipe.
    #[test]
    fn asks_about_the_lower_screen() {
        let computer = Computer::new("0\n", LIT);
        let [question, answer] = ["dev_id", "dsts"].map(|f| computer.path(FIRMWARE).join(f));
        fs::remove_file(&answer).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&answer).status();
        assert!(made.unwrap().success());
        let firmware = thread::spawn(move || {
            let mut pipe = fs::File::options().write(true).open(answer).unwrap();
            let asked = fs::read_to_string(question).unwrap();
            std::io::Write::write_all(&mut pipe, LIT.as_bytes()).unwrap();
            asked
        });
        assert_eq!(computer.act("screen-check"), Ok(()));
        assert_eq!(firmware.join().unwrap(), QUESTION);
    }

    #[test]
    fn never_asks_while_another_helper_does() {
        let computer = Computer::new("0\n", LIT);
        let file = computer.path(FIRMWARE).join("dev_id");
        let other = fs::File::open(&file).unwrap();
        other.lock().unwrap();
        let before = computer.files();
        assert_eq!(computer.act("screen-off"), Err(Failure::NotSure));
        assert_eq!(computer.files(), before);
        assert_eq!(fs::read_to_string(&file).unwrap(), "0x00000000\n");
        drop(other);
        assert_eq!(computer.act("screen-check"), Ok(()));
    }

    #[test]
    fn a_screen_that_is_already_right_is_not_written() {
        for (power, answer, action) in [("0\n", LIT, "screen-on"), ("4\n", DARK, "screen-off")] {
            let computer = Computer::new(power, answer);
            let before = computer.files();
            assert_eq!(computer.act(action), Ok(()));
            assert_eq!(computer.files(), before);
        }
    }

    /// The first two are kernels where 0 means off.
    #[test]
    fn leaves_the_screen_alone_when_the_firmware_disagrees() {
        for (power, answer) in [
            ("1\n", LIT),
            ("0\n", DARK),
            ("4\n", LIT),
            ("1\n", DARK),
            ("2\n", LIT),
            ("\n", LIT),
            ("on\n", LIT),
        ] {
            let computer = Computer::new(power, answer);
            computer.is_left_alone(Failure::NotSure, &format!("{power:?} {answer:?}"));
        }
    }

    #[test]
    fn leaves_the_screen_alone_when_the_answer_is_nonsense() {
        for answer in [
            "",
            "\n",
            "0x10001\n",
            "DSTS(0x50031) = \n",
            "DSTS(0x50031) = on\n",
            "DSTS(0x50031) = 0x\n",
            "DSTS(0x50031) = 0x100010001\n",
            "DSTS(0x50031) = 0x10001 0x10000\n",
            // An answer to somebody else's question.
            "DSTS(0x50032) = 0x10001\n",
        ] {
            let computer = Computer::new("0\n", answer);
            computer.is_left_alone(Failure::NotSure, answer);
        }
    }

    /// The driver looks only at the lowest byte, so this must do the same.
    #[test]
    fn reads_the_answer_like_the_driver() {
        for (value, power) in [
            ("0x1", "0\n"),
            ("0x100ff", "0\n"),
            ("0x0", "4\n"),
            ("0x10100", "4\n"),
        ] {
            let computer = Computer::new(power, &format!("DSTS(0x50031) = {value}\n"));
            assert_eq!(computer.act("screen-check"), Ok(()), "{value}");
        }
    }

    #[test]
    fn leaves_the_screen_alone_when_the_firmware_cannot_be_asked() {
        for file in ["dev_id", "dsts"].map(|f| format!("{FIRMWARE}/{f}")) {
            let computer = Computer::new("0\n", LIT);
            computer.refuse(&file);
            computer.is_left_alone(Failure::CannotAsk, &format!("{file} refuses"));
            fs::remove_dir(computer.path(&file)).unwrap();
            computer.is_left_alone(Failure::CannotAsk, &format!("{file} is missing"));
            // Not made either.
            assert!(!computer.path(&file).exists());
        }
    }

    #[test]
    fn does_not_even_ask_on_an_older_linux_or_another_laptop() {
        for (file, text, wanted) in [
            ("proc/sys/kernel/osrelease", "7.3.3\n", Failure::OldLinux),
            ("proc/sys/kernel/osrelease", "6.12.117\n", Failure::OldLinux),
            ("proc/sys/kernel/osrelease", "", Failure::OldLinux),
            (
                "sys/class/dmi/id/board_name",
                "UX8402VU\n",
                Failure::OtherModel,
            ),
        ] {
            let computer = Computer::new("0\n", LIT);
            computer.set(file, text);
            // What the installer keeps for a tester. The helper does not care.
            computer.set("root/.config/inkdock/untested-hardware", "");
            computer.is_left_alone(wanted, text);
            let asked = fs::read_to_string(computer.path(FIRMWARE).join("dev_id")).unwrap();
            assert_eq!(asked, "0x00000000\n", "{text:?}");
        }
    }

    #[test]
    fn a_screen_that_does_not_follow_is_a_failure_and_nothing_else_is_tried() {
        let computer = Computer::new("0\n", LIT);
        assert_eq!(computer.act("screen-off"), Err(Failure::NotApplied));
        assert_eq!(computer.screen("bl_power"), "4");
        assert_eq!(computer.screen("brightness"), "203\n");
    }

    #[test]
    fn says_when_there_is_no_screen_and_creates_nothing() {
        let computer = Computer::new("0\n", LIT);
        fs::remove_dir_all(computer.path(BACKLIGHT)).unwrap();
        computer.is_left_alone(Failure::NoDevice, "no screen");
        assert!(!computer.path(BACKLIGHT).exists());
    }

    #[test]
    fn never_uses_the_file_that_changes_devices() {
        for file in [include_str!("lib.rs"), include_str!("power.rs")] {
            let program = file.split("#[cfg(test)]").next().unwrap();
            assert!(!program.contains("devs"));
        }
    }
}
