// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Passes on which commit is built.

fn main() {
    println!("cargo::rerun-if-env-changed=INKDOCK_COMMIT");
    let commit = std::env::var("INKDOCK_COMMIT").unwrap_or_else(|_| "unknown".into());
    println!("cargo::rustc-env=INKDOCK_COMMIT={commit}");
}
