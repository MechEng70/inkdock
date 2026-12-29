// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Which cameras can be used now, and what the Camera button may say about it.
//!
//! Off is shown only when no camera can be used. Any doubt counts as usable.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap},
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use helper::Failure;
use rustix::fs::{Access, access};
use rustix::net::{
    AddressFamily, RecvFlags, SocketFlags, SocketType, bind,
    netlink::{self, SocketAddrNetlink},
    recv, socket_with,
};

use crate::{
    screen::{self, Helped, Sys, wait_for},
    store,
};

const VIDEO_CLASS: &str = "0e";
const UDEVADM: &str = "/usr/bin/udevadm";
/// How long a new camera that nobody can open yet may go unmentioned.
pub const PATIENCE: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    On,
    Off,
    /// Off was asked for, but a camera can still be used.
    Blocked,
    /// Being switched right now.
    Switching,
    /// Allowed again, but no picture device came back.
    Failed,
    Absent,
    /// The root helper or its policy is not installed.
    Unavailable,
}

impl State {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Blocked => "blocked",
            Self::Switching => "switching",
            Self::Failed => "failed",
            Self::Absent => "absent",
            Self::Unavailable => "unavailable",
        }
    }
}

/// The cameras as the kernel lists them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cameras {
    /// True if any camera is connected, usable or not.
    pub any: bool,
    /// Names of USB cameras that are not switched off.
    pub usb: BTreeSet<String>,
    /// Names of other cameras, such as virtual ones. These cannot be switched.
    pub other: BTreeSet<String>,
    /// True if a program could get a picture.
    pub works: bool,
    /// Allowed, but just plugged in and not open to the user yet. The udev rule
    /// is about to switch it off, or udev is about to open it.
    pub fresh: BTreeSet<String>,
    /// Something new was left out for now, so look again after the patience.
    pub is_waiting: bool,
}

impl Cameras {
    #[must_use]
    pub fn is_usable(&self) -> bool {
        !self.usb.is_empty() || !self.other.is_empty()
    }

    /// Whether a USB camera still has to be switched off.
    #[must_use]
    pub fn is_any_allowed(&self) -> bool {
        !self.usb.is_empty() || !self.fresh.is_empty()
    }

    #[must_use]
    pub fn names(&self) -> Vec<String> {
        self.usb.union(&self.other).cloned().collect()
    }

    #[must_use]
    pub fn state(&self, want_off: bool, is_switching: bool) -> State {
        if !self.any {
            State::Absent
        } else if !self.is_usable() && (want_off || self.fresh.is_empty()) {
            State::Off
        } else if is_switching {
            State::Switching
        } else if want_off {
            State::Blocked
        } else if self.works {
            State::On
        } else {
            State::Failed
        }
    }
}

/// Where the kernel and udev list devices.
#[derive(Debug, Clone)]
pub struct Finder {
    sys: Sys,
    udev: PathBuf,
    dev: PathBuf,
    patience: Duration,
    /// When each USB part and picture device was first noticed.
    seen: RefCell<HashMap<String, Instant>>,
}

impl Default for Finder {
    fn default() -> Self {
        Self {
            sys: Sys::default(),
            udev: PathBuf::from("/run/udev/data"),
            dev: PathBuf::from("/dev"),
            patience: Duration::ZERO,
            seen: RefCell::default(),
        }
    }
}

fn text(path: &Path) -> Option<String> {
    Some(fs::read_to_string(path).ok()?.trim().to_owned())
}

fn entries(folder: &Path) -> impl Iterator<Item = (String, PathBuf)> {
    let list = fs::read_dir(folder).into_iter().flatten().flatten();
    list.filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
}

impl Finder {
    /// For a program that keeps running and looks again after the patience.
    #[must_use]
    pub fn patient() -> Self {
        Self {
            patience: PATIENCE,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn look(&self) -> Cameras {
        let mut found = Cameras::default();
        let mut seen = HashMap::new();
        let mut is_new = |name: &str| {
            let first = self.seen.borrow().get(name).copied();
            let first = first.unwrap_or_else(Instant::now);
            seen.insert(name.to_owned(), first);
            first.elapsed() < self.patience
        };
        let nodes: Vec<_> = entries(&self.sys.join("class/video4linux"))
            .map(|(node, path)| {
                let part = fs::canonicalize(path.join("device")).ok();
                let part = part.as_deref().and_then(Path::file_name);
                let part = part.and_then(OsStr::to_str).map(str::to_owned);
                let is_open = access(self.dev.join(&node), Access::READ_OK).is_ok();
                (node, path, part, is_open)
            })
            .collect();
        // One open picture device makes the whole camera count.
        let open: BTreeSet<&str> = nodes
            .iter()
            .filter(|(.., is_open)| *is_open)
            .filter_map(|(_, _, part, _)| part.as_deref()?.split(':').next())
            .collect();
        // Each USB video part, and whether it is allowed.
        let mut parts = BTreeMap::new();
        let devices = self.sys.join("bus/usb/devices");
        for (part, path) in entries(&devices) {
            if text(&path.join("bInterfaceClass")).as_deref() != Some(VIDEO_CLASS) {
                continue;
            }
            found.any = true;
            let is_allowed = text(&path.join("authorized")).as_deref() != Some("0");
            if is_allowed {
                let device = part.split(':').next().unwrap_or(&part);
                let name = text(&devices.join(device).join("product"));
                let name = name.unwrap_or_else(|| "USB camera".into());
                if is_new(&part) && !open.contains(device) {
                    found.is_waiting = true;
                    found.fresh.insert(name);
                } else {
                    found.usb.insert(name);
                }
            }
            parts.insert(part, is_allowed);
        }
        // Everything that gives a picture, whatever it is connected to.
        for (node, path, part, is_open) in nodes {
            if !node.starts_with("video") || !self.gives_picture(&path) {
                continue;
            }
            found.any = true;
            found.works = true;
            // One that should be gone but is still there counts as well.
            if part.and_then(|p| parts.get(&p)) == Some(&true) {
                continue;
            }
            if is_new(&node) && !is_open {
                found.is_waiting = true;
            } else {
                let name = text(&path.join("name"));
                found.other.insert(name.unwrap_or(node));
            }
        }
        self.seen.replace(seen);
        found
    }

    /// Cameras also have a device for technical data, which gives no picture.
    /// udev has already asked each device. If it has not, assume a camera.
    fn gives_picture(&self, node: &Path) -> bool {
        let abilities = text(&node.join("dev"))
            .and_then(|number| text(&self.udev.join(format!("c{number}"))))
            .and_then(|data| {
                data.lines()
                    .find_map(|l| l.strip_prefix("E:ID_V4L_CAPABILITIES=").map(str::to_owned))
            });
        abilities.is_none_or(|a| a.contains(":capture:"))
    }
}

/// True if the camera switch is installed. Without its policy, asking for it
/// would bring up a password window.
#[must_use]
pub fn is_installed() -> bool {
    screen::helper_installed() && screen::has_policy("camera-off")
}

/// Whether there is anything to switch.
pub fn check(finder: &Finder) -> Result<(), String> {
    if !is_installed() {
        return Err("InkDock's camera switch is not installed".into());
    }
    if !finder.look().any {
        return Err("No camera was found".into());
    }
    Ok(())
}

/// The marker for the udev rule, which keeps new cameras off while it is there.
///
/// Its folder is made and removed by systemd together with the service. It is
/// never made here, so no marker can outlive the service.
pub fn block_new(block: bool) {
    let marker = glib::user_runtime_dir().join("inkdock/camera-off");
    let done = if block {
        fs::write(&marker, "")
    } else {
        fs::remove_file(&marker)
    };
    match done {
        Err(e) if !block && e.kind() == io::ErrorKind::NotFound => {}
        // Everything still works, but new cameras are only cut off afterwards.
        Err(e) => eprintln!("camera marker: {e}"),
        Ok(()) => {}
    }
}

/// First the marker goes, then udev finishes what it began while the marker was
/// there. Only then are the cameras allowed, so none is left blocked.
pub async fn turn_on(finder: &Finder) -> Result<(), String> {
    block_new(false);
    let settle = [UDEVADM, "settle", "--timeout=3"].map(OsStr::new);
    if let Ok(settle) = gio::Subprocess::newv(&settle, gio::SubprocessFlags::STDERR_SILENCE) {
        let _ = glib::future_with_timeout(Duration::from_secs(4), settle.wait_future()).await;
    }
    let helped = screen::run_helper("camera-on").await;
    if helped == Helped::Refused {
        return Err(screen::REFUSED.into());
    }
    if wait_for(5000, || finder.look().works).await {
        // One that works says nothing about the others.
        let none_to_switch = Helped::Failed(Some(Failure::NoDevice.code().into()));
        if helped == Helped::Done || helped == none_to_switch {
            Ok(())
        } else {
            Err("Not every camera could be turned on".into())
        }
    } else {
        Err("The camera could not be turned on".into())
    }
}

#[must_use]
pub fn load_want_off(path: &Path) -> bool {
    store::read(path).boolean("camera", "off").unwrap_or(false)
}

pub fn save_want_off(path: &Path, off: bool) -> io::Result<()> {
    let file = glib::KeyFile::new();
    file.set_boolean("camera", "off", off);
    store::write(path, &file)
}

/// Tells about every USB or video device that comes, goes or changes. Runs on
/// a thread of its own.
pub fn watch() -> io::Result<UnboundedReceiver<()>> {
    // From the kernel at once, and from udev when it has looked at the device.
    const KERNEL_AND_UDEV: u32 = 1 | 2;
    let socket = socket_with(
        AddressFamily::NETLINK,
        SocketType::DGRAM,
        SocketFlags::CLOEXEC,
        Some(netlink::KOBJECT_UEVENT),
    )?;
    bind(&socket, &SocketAddrNetlink::new(0, KERNEL_AND_UDEV))?;
    let (tell, changes) = unbounded();
    std::thread::Builder::new()
        .name("devices".into())
        .spawn(move || {
            let mut message = vec![0_u8; 16 * 1024];
            loop {
                let is_ours = match recv(&socket, &mut message[..], RecvFlags::empty()) {
                    Ok((length, _)) => is_about_cameras(&message[..length]),
                    // Some messages were lost, so look to be sure.
                    Err(rustix::io::Errno::NOBUFS) => true,
                    Err(rustix::io::Errno::INTR) => continue,
                    Err(_) => return,
                };
                if is_ours && tell.unbounded_send(()).is_err() {
                    return;
                }
            }
        })?;
    Ok(changes)
}

/// The content is only a hint to look. Nothing in it is trusted.
fn is_about_cameras(message: &[u8]) -> bool {
    message
        .split(|b| *b == 0)
        .any(|field| matches!(field, b"SUBSYSTEM=usb" | b"SUBSYSTEM=video4linux"))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(tempfile::TempDir);

    /// Long enough for any test.
    const LONG: Duration = Duration::from_secs(600);

    impl Fake {
        fn new() -> Self {
            Self(tempfile::tempdir().unwrap())
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.0.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        /// A part of a USB device: class and whether it is allowed.
        fn part(&self, name: &str, class: &str, allowed: &str) {
            let folder = format!("sys/bus/usb/devices/{name}");
            self.write(&format!("{folder}/bInterfaceClass"), class);
            self.write(&format!("{folder}/authorized"), allowed);
        }

        fn node(&self, number: u32, name: &str, part: Option<&str>, abilities: Option<&str>) {
            let folder = format!("sys/class/video4linux/video{number}");
            self.write(&format!("{folder}/name"), name);
            self.write(&format!("{folder}/dev"), &format!("81:{number}\n"));
            if let Some(part) = part {
                let target = self.0.path().join("sys/bus/usb/devices").join(part);
                let link = self.0.path().join(folder).join("device");
                std::os::unix::fs::symlink(target, link).unwrap();
            }
            if let Some(a) = abilities {
                let data = format!("E:ID_V4L_VERSION=2\nE:ID_V4L_CAPABILITIES={a}\n");
                self.write(&format!("udev/c81:{number}"), &data);
            }
        }

        fn finder(&self, patience: Duration) -> Finder {
            Finder {
                sys: Sys::at(self.0.path()),
                udev: self.0.path().join("udev"),
                dev: self.0.path().join("dev"),
                patience,
                seen: RefCell::default(),
            }
        }

        fn look(&self) -> Cameras {
            self.finder(Duration::ZERO).look()
        }
    }

    fn webcam(allowed: &str) -> Fake {
        let fake = Fake::new();
        fake.write("sys/bus/usb/devices/3-2.3.4/product", "Test Webcam\n");
        fake.part("3-2.3.4:1.0", "0e\n", allowed);
        fake.part("3-2.3.4:1.1", "0e\n", allowed);
        fake.part("3-2.3.4:1.3", "01\n", "1\n");
        fake
    }

    #[test]
    fn a_working_camera_is_on() {
        let fake = webcam("1\n");
        fake.node(4, "Test Webcam", Some("3-2.3.4:1.0"), Some(":capture:"));
        fake.node(5, "Test Webcam", Some("3-2.3.4:1.0"), Some(":"));
        let found = fake.look();
        assert_eq!(found.names(), ["Test Webcam"]);
        assert!(found.other.is_empty());
        assert_eq!(found.state(false, false), State::On);
        assert_eq!(found.state(true, false), State::Blocked);
        assert_eq!(found.state(true, true), State::Switching);
    }

    #[test]
    fn off_needs_every_part_switched_off() {
        let fake = webcam("0\n");
        assert_eq!(fake.look().state(true, false), State::Off);
        // Also when someone else did it.
        assert_eq!(fake.look().state(false, false), State::Off);
        fake.part("3-2.3.4:1.1", "0e\n", "1\n");
        assert_eq!(fake.look().state(true, false), State::Blocked);
        fake.part("3-2.3.4:1.1", "0e\n", "");
        assert_eq!(fake.look().state(true, false), State::Blocked);
    }

    #[test]
    fn one_other_camera_is_enough_to_block() {
        let fake = webcam("0\n");
        fake.node(9, "Virtual camera", None, Some(":capture:"));
        assert_eq!(fake.look().names(), ["Virtual camera"]);
        assert_eq!(fake.look().state(true, false), State::Blocked);
        // Unknown to udev, so it may be a camera.
        let fake = webcam("0\n");
        fake.node(9, "New thing", None, None);
        assert_eq!(fake.look().state(true, false), State::Blocked);
        // Certainly not a camera.
        let fake = webcam("0\n");
        fake.node(9, "Technical data", None, Some(":"));
        fake.node(10, "Player", None, Some(":video_output:"));
        assert_eq!(fake.look().state(true, false), State::Off);
    }

    #[test]
    fn a_picture_device_that_stays_counts() {
        let fake = webcam("0\n");
        fake.node(4, "Test Webcam", Some("3-2.3.4:1.0"), Some(":capture:"));
        assert_eq!(fake.look().state(true, false), State::Blocked);
    }

    #[test]
    fn allowed_without_a_picture_is_not_on() {
        assert_eq!(webcam("1\n").look().state(false, false), State::Failed);
    }

    #[test]
    fn a_new_camera_that_nobody_can_open_is_still_off() {
        let fake = webcam("1\n");
        let finder = fake.finder(LONG);
        fake.node(4, "Test Webcam", Some("3-2.3.4:1.0"), Some(":capture:"));
        let found = finder.look();
        assert_eq!(found.state(true, false), State::Off);
        assert!(found.is_any_allowed(), "it is switched off all the same");
        assert!(found.is_waiting);
        // Not wanted off: never called off.
        assert_eq!(found.state(false, false), State::On);
        // udev opened it for the user.
        fake.write("dev/video4", "");
        assert_eq!(finder.look().state(true, false), State::Blocked);
        assert_eq!(finder.look().state(true, true), State::Switching);
    }

    #[test]
    fn patience_ends() {
        let fake = webcam("1\n");
        fake.node(4, "Test Webcam", Some("3-2.3.4:1.0"), Some(":capture:"));
        let finder = fake.finder(Duration::from_millis(40));
        assert_eq!(finder.look().state(true, false), State::Off);
        std::thread::sleep(Duration::from_millis(50));
        // Looking often does not start it again.
        for _ in 0..2 {
            assert_eq!(finder.look().state(true, false), State::Blocked);
        }
    }

    #[test]
    fn a_new_camera_of_another_kind_counts_once_it_can_be_opened() {
        let fake = webcam("0\n");
        let finder = fake.finder(LONG);
        fake.node(9, "Virtual camera", None, Some(":capture:"));
        assert_eq!(finder.look().state(true, false), State::Off);
        assert!(finder.look().is_waiting);
        fake.write("dev/video9", "");
        assert_eq!(finder.look().state(true, false), State::Blocked);
    }

    #[test]
    fn no_camera() {
        assert_eq!(Fake::new().look().state(true, false), State::Absent);
    }

    #[test]
    fn remembers_the_wish() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("camera.ini");
        assert!(!load_want_off(&file));
        save_want_off(&file, true).unwrap();
        assert!(load_want_off(&file));
    }

    #[test]
    fn knows_which_messages_matter() {
        assert!(is_about_cameras(
            b"add@/devices/x\0ACTION=add\0SUBSYSTEM=usb\0"
        ));
        assert!(is_about_cameras(
            b"libudev\0\xfe\xed\0SUBSYSTEM=video4linux\0"
        ));
        assert!(!is_about_cameras(
            b"change@/x\0SUBSYSTEM=backlight\0NAME=usb\0"
        ));
        assert!(!is_about_cameras(b""));
    }
}
