// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! What kind of computer this is. Only reads, and needs no rights. The helper
//! and the service both use this, so they can never disagree.

use std::{fs, path::Path};

/// The first Linux whose driver is known to take 0 as on and 4 as off. Older
/// ones exist that do it the other way round.
pub const OLDEST_LINUX: Version = (7, 3, 4);
/// The only laptop that InkDock was tested on, by the name of its main board.
pub const TESTED_MODEL: &str = "UX8402VV";

pub type Version = (u32, u32, u32);

/// The first three numbers, such as 7.3.11 in `7.3.11-300.fc45.x86_64`.
#[must_use]
pub fn version(text: &str) -> Option<Version> {
    let numbers = text
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .next()?;
    let mut numbers = numbers.split('.').map(|n| n.parse().ok());
    Some((numbers.next()??, numbers.next()??, numbers.next()??))
}

/// `root` is `/`, except in tests. A version that cannot be read is too old.
#[must_use]
pub fn is_linux_new_enough(root: &Path) -> bool {
    let text = fs::read_to_string(root.join("proc/sys/kernel/osrelease"));
    text.is_ok_and(|t| version(&t).is_some_and(|v| v >= OLDEST_LINUX))
}

#[must_use]
pub fn is_tested_model(root: &Path) -> bool {
    let name = fs::read_to_string(root.join("sys/class/dmi/id/board_name"));
    name.is_ok_and(|n| n.trim_end() == TESTED_MODEL)
}

/// Silverblue and other versions of Fedora whose system files are one image.
#[must_use]
pub fn is_image_based(root: &Path) -> bool {
    root.join("run/ostree-booted").exists()
}

/// Whether the user chose to try InkDock on another laptop. `config` is the
/// user's `.config` folder. This never allows switching the lower screen.
#[must_use]
pub fn is_untested_allowed(config: &Path) -> bool {
    config.join("inkdock/untested-hardware").exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(file: &str, text: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
        dir
    }

    #[test]
    fn reads_the_first_three_numbers() {
        assert_eq!(version("7.3.11-300.fc45.x86_64\n"), Some((7, 3, 11)));
        assert_eq!(version("7.4.0-0.rc1"), Some((7, 4, 0)));
        assert_eq!(version("7.3.4"), Some((7, 3, 4)));
        for bad in [
            "",
            "\n",
            "nonsense",
            "7",
            "7.3",
            "7.4-rc1",
            "7..4",
            ".7.3.4",
            "-7.3.4",
            "v7.3.4",
            "7.3.99999999999",
        ] {
            assert_eq!(version(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn only_linux_from_7_3_4_is_new_enough() {
        for (text, wanted) in [
            ("7.3.4\n", true),
            ("7.3.11\n", true),
            ("7.3.11-300.fc45.x86_64\n", true),
            ("7.4.0-0.rc1\n", true),
            ("7.10.0\n", true),
            ("8.0.0\n", true),
            ("7.3.3\n", false),
            ("7.2.40\n", false),
            // Has the right driver, but there is no simple rule for these.
            ("6.12.117\n", false),
            ("", false),
            ("nonsense\n", false),
        ] {
            let dir = root("proc/sys/kernel/osrelease", text);
            assert_eq!(is_linux_new_enough(dir.path()), wanted, "{text:?}");
        }
        assert!(!is_linux_new_enough(Path::new("/nowhere")));
    }

    #[test]
    fn only_the_exact_model_is_the_tested_one() {
        for (text, wanted) in [
            ("UX8402VV\n", true),
            ("UX8402VU\n", false),
            ("UX8402VV2\n", false),
            ("ux8402vv\n", false),
            ("\n", false),
        ] {
            let dir = root("sys/class/dmi/id/board_name", text);
            assert_eq!(is_tested_model(dir.path()), wanted, "{text:?}");
        }
        assert!(!is_tested_model(Path::new("/nowhere")));
    }

    #[test]
    fn knows_image_based_fedora_and_the_testers_choice() {
        let dir = root("run/ostree-booted", "");
        assert!(is_image_based(dir.path()));
        assert!(!is_image_based(Path::new("/nowhere")));
        let dir = root("inkdock/untested-hardware", "");
        assert!(is_untested_allowed(dir.path()));
        assert!(!is_untested_allowed(Path::new("/nowhere")));
    }
}
