// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! InkDock signing app.

const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), " (", env!("INKDOCK_COMMIT"), ")");

fn main() -> gtk::glib::ExitCode {
    // Only compared with one fixed word.
    // nosemgrep: rust.lang.security.args.args
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("inkdock-sign {VERSION}");
        return gtk::glib::ExitCode::SUCCESS;
    }
    // A crash must not leave a signature in a memory dump.
    let none = rustix::process::Rlimit {
        current: Some(0),
        maximum: Some(0),
    };
    if rustix::process::setrlimit(rustix::process::Resource::Core, none).is_err() {
        eprintln!("inkdock-sign: could not turn off core dumps");
    }
    sign_app::run()
}
