// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! The build script of both programs. Passes on the version as people see it, the
//! same as in the menu and in Settings, and which commit is built.

fn main() {
    println!("cargo::rerun-if-env-changed=INKDOCK_COMMIT");
    let commit = std::env::var("INKDOCK_COMMIT").unwrap_or_else(|_| "unknown".into());
    let version = shown(env!("CARGO_PKG_VERSION"));
    println!("cargo::rustc-env=INKDOCK_VERSION={version} ({commit})");
}

/// As in `scripts/version.sh`: 0.2.0-beta.1 is "0.2.0 beta 1", and
/// 0.2.0-beta.1.dev, on the way to the next one, is "0.2.0 beta 2 dev".
fn shown(version: &str) -> String {
    let Some((number, beta)) = version.split_once("-beta.") else {
        return version.to_owned();
    };
    beta.strip_suffix(".dev").map_or_else(
        || format!("{number} beta {beta}"),
        |last| {
            let last: u32 = last.parse().expect("a number after beta");
            format!("{number} beta {} dev", last + 1)
        },
    )
}
