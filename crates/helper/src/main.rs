// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

use std::{ffi::OsString, path::Path, process::ExitCode};

fn main() -> ExitCode {
    // The program name, which can be faked, is skipped and never used.
    // nosemgrep: rust.lang.security.args-os.args-os
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match helper::run(&args, Path::new("/")) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("{}", failure.message());
            ExitCode::from(failure.code())
        }
    }
}
