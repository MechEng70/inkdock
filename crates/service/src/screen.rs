// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The lower screen's brightness and power. Reading needs no rights. Brightness
//! is written by logind, power by the root helper.

use std::{
    ffi::OsStr,
    fs,
    io::{self, Read, Seek},
    path::{Path, PathBuf},
    time::Duration,
};

use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use gio::prelude::*;
use helper::{Failure, facts};
use rustix::event::{PollFd, PollFlags, poll};

pub const HELPER: &str = "/usr/local/libexec/inkdock/helper";
pub const PKEXEC: &str = "/usr/bin/pkexec";
const POLICY: &str = "/usr/share/polkit-1/actions/org.inkdock.policy";
/// Name of the backlight, as logind wants it.
pub const DEVICE: &str = "asus_screenpad";
/// Lowest brightness InkDock sets. Below this the picture is hard to see.
const DARKEST: u32 = 13;

/// A screen, by the vendor and product numbers in its EDID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenId {
    pub vendor: &'static str,
    pub product: u16,
}

impl ScreenId {
    /// As GNOME writes it.
    #[must_use]
    pub fn product_text(self) -> String {
        format!("0x{:04x}", self.product)
    }
}

pub const LOWER: ScreenId = ScreenId {
    vendor: "BOE",
    product: 0x0a8d,
};
pub const MAIN: ScreenId = ScreenId {
    vendor: "SDC",
    product: 0x4190,
};

/// Whether the lower screen is lit. That is another question than whether
/// InkDock may switch it, see [`Reason`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lit {
    On,
    Off,
    /// This computer has no such screen.
    Absent,
    NotSure,
}

impl Lit {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Absent => "absent",
            Self::NotSure => "unknown",
        }
    }
}

/// Why InkDock does not switch the lower screen. On most computers this is
/// normal and not a fault, and everything else works. Another model rules out
/// its brightness too, see [`may_dim`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    OtherModel,
    OldLinux,
    NoScreen,
    NoHelper,
    OldHelper,
    CannotAsk,
    NotSure,
    /// Only for now, for example while another user has the screen.
    Refused,
}

impl Reason {
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Self::OtherModel => {
                "InkDock switches the lower screen and changes its brightness only on the ASUS UX8402VV. For the main screen, use the brightness in GNOME's own menu. Everything else can still be used."
            }
            Self::OldLinux => {
                "The lower screen can't be switched with this Linux version. Update to 7.3.4 or newer."
            }
            Self::NoScreen => "The lower screen was not found",
            Self::NoHelper => "InkDock's screen helper is not installed. Run install.sh",
            Self::OldHelper => {
                "InkDock's screen helper is too old. Run the two commands from install.sh again."
            }
            Self::CannotAsk => {
                "InkDock can't check the state of the lower screen, usually because Secure Boot is on. It leaves the screen alone. Everything else still works."
            }
            Self::NotSure => {
                "InkDock can't tell how this computer switches the lower screen, so it leaves it alone. See the README."
            }
            Self::Refused => REFUSED,
        }
    }
}

/// The system's files. `/`, except in tests.
#[derive(Debug, Clone)]
pub struct Sys(PathBuf);

impl Default for Sys {
    fn default() -> Self {
        Self(PathBuf::from("/"))
    }
}

impl Sys {
    #[must_use]
    pub fn at(root: &Path) -> Self {
        Self(root.to_owned())
    }

    #[must_use]
    pub fn join(&self, path: &str) -> PathBuf {
        self.0.join("sys").join(path)
    }

    #[must_use]
    pub fn backlight(&self, file: &str) -> PathBuf {
        self.join("class/backlight").join(DEVICE).join(file)
    }

    fn number(&self, file: &str) -> Option<u32> {
        fs::read_to_string(self.backlight(file))
            .ok()?
            .trim()
            .parse()
            .ok()
    }

    /// On only when the switch says so and the screen is really connected. An
    /// older Linux may use the switch the other way round, so it says nothing.
    #[must_use]
    pub fn lit(&self) -> Lit {
        if !self.backlight("bl_power").is_file() {
            return Lit::Absent;
        }
        if !facts::is_linux_new_enough(&self.0) {
            return Lit::NotSure;
        }
        match self.number("bl_power") {
            Some(0) if self.connector(LOWER).is_some() => Lit::On,
            Some(4) => Lit::Off,
            _ => Lit::NotSure,
        }
    }

    /// What is known without asking the helper. On another laptop it is never
    /// asked anything about the screen.
    fn reason(&self) -> Option<Reason> {
        if !facts::is_tested_model(&self.0) {
            Some(Reason::OtherModel)
        } else if !facts::is_linux_new_enough(&self.0) {
            Some(Reason::OldLinux)
        } else if self.lit() == Lit::Absent {
            Some(Reason::NoScreen)
        } else if !helper_installed() {
            Some(Reason::NoHelper)
        } else if !has_policy("screen-check") {
            Some(Reason::OldHelper)
        } else if self.lit() == Lit::NotSure {
            // Also a panel that InkDock does not know.
            Some(Reason::NotSure)
        } else {
            None
        }
    }

    /// 0 to 100, where 0 is the darkest InkDock allows, not black.
    #[must_use]
    pub fn brightness(&self) -> Option<u32> {
        let max = self.number("max_brightness").filter(|m| *m > DARKEST)?;
        let raw = self.number("brightness")?.clamp(DARKEST, max);
        let range = max - DARKEST;
        Some(((raw - DARKEST) * 100 + range / 2) / range)
    }

    /// The device value for a percentage.
    #[must_use]
    pub fn raw_brightness(&self, percent: u32) -> Option<u32> {
        let max = self.number("max_brightness").filter(|m| *m > DARKEST)?;
        Some(DARKEST + ((max - DARKEST) * percent.min(100) + 50) / 100)
    }

    /// The connector a screen is on now, such as DP-1.
    #[must_use]
    pub fn connector(&self, id: ScreenId) -> Option<String> {
        let folder = fs::read_dir(self.join("class/drm")).ok()?;
        folder.flatten().find_map(|entry| {
            let edid = fs::read(entry.path().join("edid")).ok()?;
            let name = entry.file_name();
            (edid_id(&edid)? == (id.vendor.to_owned(), id.product))
                .then(|| connector_name(&name).map(str::to_owned))?
        })
    }
}

/// `card1-DP-1` is DP-1 to the rest of the system.
fn connector_name(folder: &OsStr) -> Option<&str> {
    Some(folder.to_str()?.split_once('-')?.1)
}

fn edid_id(edid: &[u8]) -> Option<(String, u16)> {
    let id = edid.get(8..12)?;
    let packed = u16::from_be_bytes([id[0], id[1]]);
    let letter = |shift: u16| char::from(b'@' + ((packed >> shift) & 31) as u8);
    let vendor = [10, 5, 0].map(letter).iter().collect();
    Some((vendor, u16::from_le_bytes([id[2], id[3]])))
}

/// The one argument the helper takes.
#[must_use]
pub fn action(on: bool) -> &'static str {
    if on { "screen-on" } else { "screen-off" }
}

#[must_use]
pub fn helper_installed() -> bool {
    Path::new(HELPER).is_file()
}

/// Whether the installed policy knows this action. Without that, asking for it
/// would bring up a password window.
#[must_use]
pub fn has_policy(action: &str) -> bool {
    fs::read_to_string(POLICY).is_ok_and(|p| p.contains(&format!("\"org.inkdock.{action}\"")))
}

pub const REFUSED: &str = "Not allowed. This works only at this computer";

/// What the root helper said. What really happened is always read back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Helped {
    Done,
    Refused,
    /// With its exit code, if it ran at all.
    Failed(Option<i32>),
}

impl Helped {
    fn reason(self) -> Option<Reason> {
        let Self::Failed(code) = self else {
            return (self == Self::Refused).then_some(Reason::Refused);
        };
        let is = |failure: Failure| code == Some(i32::from(failure.code()));
        [
            (Failure::Usage, Reason::OldHelper),
            (Failure::NoDevice, Reason::NoScreen),
            (Failure::OldLinux, Reason::OldLinux),
            (Failure::OtherModel, Reason::OtherModel),
            (Failure::CannotAsk, Reason::CannotAsk),
            (Failure::NotSure, Reason::NotSure),
        ]
        .into_iter()
        .find_map(|(failure, reason)| is(failure).then_some(reason))
    }
}

pub async fn run_helper(action: &str) -> Helped {
    let command = [PKEXEC, HELPER, action].map(OsStr::new);
    let quiet = gio::SubprocessFlags::STDOUT_SILENCE | gio::SubprocessFlags::STDERR_SILENCE;
    let Ok(helper) = gio::Subprocess::newv(&command, quiet) else {
        return Helped::Failed(None);
    };
    match glib::future_with_timeout(Duration::from_secs(10), helper.wait_future()).await {
        Ok(Ok(())) if helper.has_exited() => match helper.exit_status() {
            0 => Helped::Done,
            126 | 127 => Helped::Refused,
            code => Helped::Failed(Some(code)),
        },
        _ => Helped::Failed(None),
    }
}

/// Why the screen can't be switched now, or `None` if it can. The helper asks
/// the firmware, and asks again by itself before every switch.
pub async fn why_not(sys: &Sys) -> Option<Reason> {
    if let Some(reason) = sys.reason() {
        return Some(reason);
    }
    match run_helper("screen-check").await {
        Helped::Done => None,
        other => Some(other.reason().unwrap_or(Reason::NotSure)),
    }
}

/// Switches the screen and returns once it really has. If there is any doubt
/// about how it is now, the helper is not even started.
pub async fn set_power(sys: &Sys, on: bool) -> Result<(), String> {
    let wanted = if on { Lit::On } else { Lit::Off };
    let now = sys.lit();
    if now == wanted {
        return Ok(());
    }
    if let Some(reason) = sys.reason() {
        return Err(reason.text().into());
    }
    if now == Lit::NotSure {
        return Err(Reason::NotSure.text().into());
    }
    let helped = run_helper(action(on)).await;
    if helped != Helped::Done {
        let reason = helped.reason().map(Reason::text);
        return Err(reason
            .unwrap_or("The lower screen could not be switched")
            .into());
    }
    // The screen needs a moment to appear or disappear.
    if wait_for(8000, || sys.lit() == wanted).await {
        Ok(())
    } else {
        Err("The lower screen did not switch".into())
    }
}

/// The same, but asks for a switch only if a look at the screen allows one. For
/// when nobody has looked yet, or the last look said no.
pub async fn check_and_set_power(sys: &Sys, on: bool) -> Result<(), String> {
    if sys.lit() != if on { Lit::On } else { Lit::Off }
        && let Some(reason) = why_not(sys).await
    {
        return Err(reason.text().into());
    }
    set_power(sys, on).await
}

/// Whether InkDock may write the brightness now, or why not. The model comes
/// first, with the same test as in the helper: no other lower screen was tried.
fn may_dim(sys: &Sys) -> Result<(), &'static str> {
    if !facts::is_tested_model(&sys.0) {
        return Err(Reason::OtherModel.text());
    }
    // The driver sends the present power value again with every brightness, so
    // this is only for a screen that is certainly lit.
    match sys.lit() {
        Lit::On => Ok(()),
        Lit::Off => Err("The lower screen is off"),
        Lit::Absent => Err(Reason::NoScreen.text()),
        Lit::NotSure => {
            Err("InkDock can't tell if the lower screen is on, so it leaves the brightness alone")
        }
    }
}

/// Sets the brightness through logind, which needs no extra rights. Nothing else
/// here writes it.
pub async fn set_brightness(
    sys: &Sys,
    system_bus: &gio::DBusConnection,
    percent: u32,
) -> Result<(), String> {
    may_dim(sys)?;
    let raw = sys
        .raw_brightness(percent)
        .ok_or("The brightness could not be read")?;
    system_bus
        .call_future(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1/session/auto",
            "org.freedesktop.login1.Session",
            "SetBrightness",
            Some(&("backlight", DEVICE, raw).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            3000,
        )
        .await
        .map_err(|_| "The brightness could not be changed")?;
    if sys.brightness() == Some(percent.min(100)) {
        Ok(())
    } else {
        Err("The brightness did not change".into())
    }
}

/// Checks often until the condition holds. False if it takes too long.
pub async fn wait_for(limit_ms: u64, condition: impl Fn() -> bool) -> bool {
    for _ in 0..limit_ms / 50 {
        if condition() {
            return true;
        }
        glib::timeout_future(Duration::from_millis(50)).await;
    }
    condition()
}

/// Watches a sysfs file for changes made by anyone, on a thread of its own.
pub fn watch(path: &Path) -> io::Result<UnboundedReceiver<()>> {
    let mut file = fs::File::open(path)?;
    let (tell, changes) = unbounded();
    std::thread::Builder::new()
        .name("brightness".into())
        .spawn(move || {
            let mut text = String::new();
            loop {
                // Reading is what arms the next notice.
                text.clear();
                if file
                    .rewind()
                    .and_then(|()| file.read_to_string(&mut text))
                    .is_err()
                {
                    return;
                }
                let mut wait = [PollFd::new(&file, PollFlags::PRI)];
                match poll(&mut wait, None) {
                    Ok(_) => {}
                    Err(rustix::io::Errno::INTR) => continue,
                    Err(_) => return,
                }
                if !wait[0].revents().contains(PollFlags::PRI) || tell.unbounded_send(()).is_err() {
                    return;
                }
            }
        })?;
    Ok(changes)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn fake(screens: &[(&str, [u8; 4])], power: &str, brightness: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let sys = Sys::at(dir.path());
        fs::create_dir_all(sys.backlight("")).unwrap();
        for (file, text) in [
            ("proc/sys/kernel/osrelease", "7.3.11-300.fc45.x86_64\n"),
            ("sys/class/dmi/id/board_name", "UX8402VV\n"),
        ] {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        fs::write(sys.backlight("bl_power"), power).unwrap();
        fs::write(sys.backlight("brightness"), brightness).unwrap();
        fs::write(sys.backlight("max_brightness"), "255\n").unwrap();
        for (name, id) in screens {
            let folder = dir.path().join("sys/class/drm").join(name);
            fs::create_dir_all(&folder).unwrap();
            let mut edid = vec![0; 128];
            edid[8..12].copy_from_slice(id);
            fs::write(folder.join("edid"), edid).unwrap();
        }
        dir
    }

    pub const BOE: [u8; 4] = [0x09, 0xe5, 0x8d, 0x0a];
    pub const SDC: [u8; 4] = [0x4c, 0x83, 0x90, 0x41];

    #[test]
    fn finds_screens_by_id() {
        let dir = fake(&[("card1-DP-1", BOE), ("card1-eDP-1", SDC)], "0", "203");
        fs::create_dir_all(dir.path().join("sys/class/drm/card1-DP-9")).unwrap();
        let sys = Sys::at(dir.path());
        assert_eq!(sys.connector(LOWER).as_deref(), Some("DP-1"));
        assert_eq!(sys.connector(MAIN).as_deref(), Some("eDP-1"));
    }

    #[test]
    fn doubt_is_neither_on_nor_off() {
        let lit =
            |power, screens: &[(&str, [u8; 4])]| Sys::at(fake(screens, power, "203").path()).lit();
        assert_eq!(lit("0\n", &[("card1-DP-1", BOE)]), Lit::On);
        // The panel takes a moment to go.
        assert_eq!(lit("4\n", &[("card1-DP-1", BOE)]), Lit::Off);
        assert_eq!(lit("4\n", &[]), Lit::Off);
        assert_eq!(lit("0\n", &[("card1-eDP-1", SDC)]), Lit::NotSure);
        assert_eq!(lit("1\n", &[("card1-DP-1", BOE)]), Lit::NotSure);
        assert_eq!(lit("", &[("card1-DP-1", BOE)]), Lit::NotSure);
        assert_eq!(Sys::at(Path::new("/nowhere")).lit(), Lit::Absent);
    }

    #[test]
    fn an_older_linux_may_mean_the_opposite() {
        for power in ["0\n", "1\n", "4\n"] {
            let dir = fake(&[("card1-DP-1", BOE)], power, "203");
            fs::write(dir.path().join("proc/sys/kernel/osrelease"), "7.3.3\n").unwrap();
            let sys = Sys::at(dir.path());
            assert_eq!(sys.lit(), Lit::NotSure);
            assert_eq!(sys.reason(), Some(Reason::OldLinux));
        }
    }

    #[test]
    fn another_laptop_needs_no_question() {
        let dir = fake(&[("card1-DP-1", BOE)], "0\n", "203");
        fs::write(dir.path().join("sys/class/dmi/id/board_name"), "UX582\n").unwrap();
        let sys = Sys::at(dir.path());
        assert_eq!(sys.reason(), Some(Reason::OtherModel));
        // Looking is still allowed.
        assert_eq!(sys.lit(), Lit::On);
        assert_eq!(sys.brightness(), Some(79));
    }

    #[test]
    fn only_the_tested_model_may_be_dimmed() {
        for (board, power, wanted) in [
            ("UX8402VV\n", "0", Ok(())),
            ("UX8402VV\n", "4", Err("The lower screen is off")),
            ("UX8402V\n", "0", Err(Reason::OtherModel.text())),
            ("UX8402VVA\n", "0", Err(Reason::OtherModel.text())),
            ("UX582ZW\n", "0", Err(Reason::OtherModel.text())),
            // The model comes first, whatever the screen does.
            ("UX582ZW\n", "4", Err(Reason::OtherModel.text())),
            ("", "0", Err(Reason::OtherModel.text())),
        ] {
            let dir = fake(&[("card1-DP-1", BOE)], power, "203");
            fs::write(dir.path().join("sys/class/dmi/id/board_name"), board).unwrap();
            assert_eq!(may_dim(&Sys::at(dir.path())), wanted, "{board:?} {power}");
        }
        let dir = fake(&[("card1-DP-1", BOE)], "0", "203");
        fs::remove_file(dir.path().join("sys/class/dmi/id/board_name")).unwrap();
        assert_eq!(
            may_dim(&Sys::at(dir.path())),
            Err(Reason::OtherModel.text())
        );
    }

    #[test]
    fn every_answer_of_the_helper_has_its_reason() {
        for (code, reason) in [
            (2, Some(Reason::OldHelper)),
            (3, Some(Reason::NoScreen)),
            (5, None),
            (7, Some(Reason::OldLinux)),
            (8, Some(Reason::OtherModel)),
            (9, Some(Reason::CannotAsk)),
            (10, Some(Reason::NotSure)),
        ] {
            assert_eq!(Helped::Failed(Some(code)).reason(), reason, "{code}");
        }
        assert_eq!(Helped::Refused.reason(), Some(Reason::Refused));
        assert_eq!(Helped::Failed(None).reason(), None);
    }

    #[test]
    fn the_slider_never_reaches_black() {
        let dir = fake(&[], "0", "0");
        let sys = Sys::at(dir.path());
        assert_eq!(sys.brightness(), Some(0));
        assert_eq!(sys.raw_brightness(0), Some(DARKEST));
        assert_eq!(sys.raw_brightness(100), Some(255));
        assert_eq!(sys.raw_brightness(4000), Some(255));
        // What is set is what is shown.
        for percent in 0..=100 {
            let raw = sys.raw_brightness(percent).unwrap();
            fs::write(sys.backlight("brightness"), raw.to_string()).unwrap();
            assert_eq!(sys.brightness(), Some(percent));
        }
    }
}
