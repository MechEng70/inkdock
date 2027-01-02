// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

use std::{
    fs::File,
    io::{IsTerminal, Write},
    process::{Command, ExitCode, Stdio},
    time::Duration,
};

use gio::prelude::*;
use helper::facts;
use service::{
    alone, bus,
    pens::{self, Pens},
    screen::{self, Lit, Reason, Sys},
    shortcuts,
    store::{self, Settings},
};

const USAGE: &str = "\
Usage:
  inkdock status
  inkdock screen on | off | toggle
  inkdock brightness up | down | 0 to 100
  inkdock mic on | off | toggle
  inkdock camera on | off | toggle
  inkdock on | off | restart
  inkdock pens
  inkdock pens reset [--yes]
  inkdock shortcuts add | remove
  inkdock service
  inkdock --version";

const STEP: u32 = 10;
const SYSTEMCTL: &str = "/usr/bin/systemctl";
const UNIT: &str = "inkdock.service";
/// Printed when a dark screen has to stay dark. docs/get-it-back.md explains each step.
const RECOVERY: &str = "\
If the lower screen is dark, try this:
  1. Restart the computer.
  2. If it is still dark, see \"Lower screen dark?\" in the README.";
const NOT_RUNNING: &str = "InkDock's service is not running";

type Answer = Result<(), String>;

fn main() -> ExitCode {
    // The program name, which can be faked, is skipped and never used.
    // nosemgrep: rust.lang.security.args.args
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let answer = match arguments[..] {
        ["service"] => bus::run().map_err(|e| e.to_string()),
        ["--version"] => {
            println!("inkdock {}", service::VERSION);
            Ok(())
        }
        ["status"] => status(),
        ["screen", "on"] => power(Some(true)),
        ["screen", "off"] => power(Some(false)),
        ["screen", "toggle"] => power(None).inspect_err(|e| tell(e)),
        ["on"] => turn_on(),
        ["off"] => turn_off(),
        ["restart"] => restart(),
        ["pens"] => with_pens(show_pens),
        ["pens", "reset"] => with_pens(|p| ask_first().and_then(|()| reset_pens(p, false))),
        ["pens", "reset", "--yes"] => with_pens(|p| reset_pens(p, false)),
        // These are for install.sh and uninstall.sh.
        ["pens", "backup"] => with_pens(backup_pens),
        ["pens", "crossed"] => with_pens(show_crossed),
        ["pens", "uncross"] => with_pens(|p| reset_pens(p, true)),
        ["pens", "restore"] => with_pens(|p| p.restore().map_err(|e| e.to_string())),
        ["brightness", step @ ("up" | "down")] => {
            brightness(step).inspect_err(|e| tell_other_model(e))
        }
        ["brightness", level] => brightness(level),
        ["mic", word] => switch("Microphone", word),
        ["camera", word] => switch("Camera", word),
        ["shortcuts", action @ ("add" | "remove")] => change_shortcuts(action == "add"),
        _ => Err(USAGE.into()),
    };
    match answer {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn block_on<T>(work: impl Future<Output = T>) -> T {
    glib::MainContext::default().block_on(work)
}

fn systemctl(arguments: &[&str]) -> bool {
    Command::new(SYSTEMCTL)
        .args(["--user", "--quiet"])
        .args(arguments)
        .status()
        .is_ok_and(|s| s.success())
}

/// After several crashes systemd would refuse to start the service. Usually there
/// were none, and then this fails with a message that means nothing. If something
/// is really wrong, the command that follows says so.
fn forget_crashes() {
    let _ = Command::new(SYSTEMCTL)
        .args(["--user", "--quiet", "reset-failed", UNIT])
        .stderr(Stdio::null())
        .status();
}

/// Also now and after every restart of the computer.
fn turn_on() -> Answer {
    forget_crashes();
    if systemctl(&["enable", "--now", UNIT]) {
        Ok(())
    } else {
        Err("InkDock could not be turned on".into())
    }
}

/// Never leaves a dark screen behind that InkDock could light. What else is off
/// stays off.
fn turn_off() -> Answer {
    let sys = Sys::default();
    if matches!(sys.lit(), Lit::Off | Lit::NotSure) {
        match block_on(screen::why_not(&sys)) {
            // Can be switched, or could be a moment later.
            None | Some(Reason::Refused) if sys.lit() == Lit::Off => {
                let answer = block_on(alone::switch_screen(&sys, true, true));
                if sys.lit() == Lit::Off {
                    answer?;
                } else if let Err(problem) = answer {
                    // No longer dark, but perhaps a panel InkDock does not know.
                    println!("{problem}");
                }
            }
            Some(Reason::OtherModel) | None => {}
            Some(reason) => println!("{}\n{RECOVERY}", reason.text()),
        }
    }
    if systemctl(&["disable", "--now", UNIT]) {
        Ok(())
    } else {
        Err("InkDock could not be turned off".into())
    }
}

fn restart() -> Answer {
    forget_crashes();
    if systemctl(&["restart", UNIT]) {
        Ok(())
    } else {
        Err("InkDock could not be restarted".into())
    }
}

fn with_pens(work: impl Fn(&Pens) -> Answer) -> Answer {
    let (sys, settings) = (Sys::default(), Settings::default());
    work(&Pens::new(&sys, &settings, &store::folder()))
}

/// Only says how things are. The settings window also uses this to find out
/// whether a reset is possible.
fn show_pens(pens: &Pens) -> Answer {
    if !pens.is_known() {
        return Err(pens::UNKNOWN.into());
    }
    for line in pens.report().map_err(|e| e.to_string())? {
        println!("{line}");
    }
    Ok(())
}

fn ask_first() -> Answer {
    if !std::io::stdin().is_terminal() {
        return Err("Add --yes to reset the pen settings without a question".into());
    }
    print!(
        "Each pen will work on its own built-in screen. Your present settings are saved first.\nReset pen settings? [y/N] "
    );
    std::io::stdout().flush().map_err(|e| e.to_string())?;
    let mut answer = String::new();
    std::io::stdin()
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    if matches!(answer.trim(), "y" | "Y" | "yes") {
        Ok(())
    } else {
        Err("Nothing was changed".into())
    }
}

fn reset_pens(pens: &Pens, only_crossed: bool) -> Answer {
    pens.reset(only_crossed).map_err(|e| e.to_string())?;
    println!(
        "{}",
        if only_crossed {
            "Fixed"
        } else {
            "Each pen is set to its own screen"
        }
    );
    Ok(())
}

fn backup_pens(pens: &Pens) -> Answer {
    if pens.backup().map_err(|e| e.to_string())? {
        println!("saved");
    }
    Ok(())
}

fn show_crossed(pens: &Pens) -> Answer {
    if let Some(problem) = pens.crossed().map_err(|e| e.to_string())? {
        println!("{problem}");
    }
    Ok(())
}

/// Works without the service.
fn power(on: Option<bool>) -> Answer {
    // Holding the key down repeats it, and only one may switch at a time. A
    // clear on or off waits, so it never says it is done when it is not.
    let lock = File::create(glib::user_runtime_dir().join("inkdock-screen.lock"))
        .map_err(|e| e.to_string())?;
    if on.is_none() && !alone::wait_for_turn(&lock, Duration::ZERO) {
        return Ok(());
    }
    // Longer than a switch takes, also with a very slow desktop.
    if on.is_some() && !alone::wait_for_turn(&lock, Duration::from_secs(60)) {
        return Err("Another command is still switching the lower screen".into());
    }
    let sys = Sys::default();
    let on = on.unwrap_or_else(|| sys.lit() != Lit::On);
    block_on(alone::switch_screen(&sys, on, false))
}

/// A key press has no other place for a message.
fn tell(problem: &str) {
    const NAME: &str = "org.freedesktop.Notifications";
    if std::io::stderr().is_terminal() {
        return;
    }
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    let hints = glib::VariantDict::new(None);
    // Shown once, not kept in the list.
    hints.insert("transient", true);
    let message = glib::Variant::tuple_from_iter([
        "InkDock".to_variant(),
        0_u32.to_variant(),
        "org.inkdock.Sign".to_variant(),
        "Lower screen".to_variant(),
        problem.to_variant(),
        Vec::<String>::new().to_variant(),
        hints.end(),
        (-1_i32).to_variant(),
    ]);
    let _ = bus.call_sync(
        Some(NAME),
        "/org/freedesktop/Notifications",
        NAME,
        "Notify",
        Some(&message),
        None,
        gio::DBusCallFlags::NONE,
        3000,
        gio::Cancellable::NONE,
    );
}

/// Another laptop has these keys only if the user chose to try InkDock there, and
/// would see nothing at all. Holding a key down repeats it, so not every time.
fn tell_other_model(problem: &str) {
    if problem != Reason::OtherModel.text() {
        return;
    }
    let told = glib::user_runtime_dir().join("inkdock-told");
    let is_new = std::fs::metadata(&told)
        .and_then(|m| m.modified())
        .is_ok_and(|at| at.elapsed().is_ok_and(|t| t < Duration::from_secs(5)));
    if !is_new && File::create(&told).is_ok() {
        tell(problem);
    }
}

fn brightness(level: &str) -> Answer {
    let sys = Sys::default();
    let now = sys.brightness().ok_or("The lower screen was not found")?;
    let percent = match level {
        "up" => (now + STEP).min(100),
        "down" => now.saturating_sub(STEP),
        _ => level
            .parse()
            .ok()
            .filter(|p| *p <= 100)
            .ok_or("Give a number from 0 to 100")?,
    };
    let bus = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE)
        .map_err(|e| e.to_string())?;
    block_on(screen::set_brightness(&sys, &bus, percent))
}

fn change_shortcuts(add: bool) -> Answer {
    let backup = store::folder().join("shortcuts.ini");
    let settings = Settings::default();
    // Where install.sh puts it.
    let program = glib::home_dir().join(".local/bin/inkdock");
    let answer = if add {
        shortcuts::add(&settings, &program, &backup)
    } else {
        shortcuts::remove(&settings, &backup)
    };
    answer.map_err(|e| e.to_string())
}

fn call(interface: &str, method: &str, arguments: &glib::Variant) -> Result<glib::Variant, String> {
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .and_then(|bus| {
            bus.call_sync(
                Some(bus::NAME),
                bus::PATH,
                interface,
                method,
                Some(arguments),
                None,
                gio::DBusCallFlags::NONE,
                20_000,
                gio::Cancellable::NONE,
            )
        })
        .map_err(|mut e| {
            if gio::DBusError::is_remote_error(&e)
                && gio::DBusError::remote_error(&e).is_some_and(|n| n.starts_with("org.inkdock"))
            {
                gio::DBusError::strip_remote_error(&mut e);
                e.message().to_owned()
            } else {
                NOT_RUNNING.into()
            }
        })
}

fn ask(method: &str, value: &glib::Variant) -> Answer {
    let arguments = glib::Variant::tuple_from_iter([value]);
    call(bus::NAME, method, &arguments).map(drop)
}

/// The same rule as the toolbar: whatever is not on gets turned on.
fn switch(name: &str, word: &str) -> Answer {
    // Off needs the service, which also covers what is plugged in later.
    if word == "on" && !alone::is_service_running() {
        return match name {
            "Camera" => block_on(alone::camera_on()),
            _ => block_on(alone::microphone_on()),
        };
    }
    let on = match word {
        "on" => true,
        "off" => false,
        "toggle" => property(name)?.str() != Some("on"),
        _ => return Err(USAGE.into()),
    };
    ask(&format!("Set{name}"), &on.to_variant())
}

fn property(name: &str) -> Result<glib::Variant, String> {
    let arguments = (bus::NAME, name).to_variant();
    let reply = call("org.freedesktop.DBus.Properties", "Get", &arguments)?;
    reply
        .child_value(0)
        .as_variant()
        .ok_or_else(|| "Unexpected answer from the service".into())
}

/// Still says what it can while the service is not running.
fn status() -> Answer {
    let is_running = alone::is_service_running();
    let found = if is_running {
        let names = [
            "Camera",
            "CameraProblems",
            "Microphone",
            "ScreenBrightness",
            "ScreenPower",
            "ScreenReason",
            "TurnedOff",
        ];
        names
            .into_iter()
            .map(|name| Ok((name, property(name)?)))
            .collect::<Result<_, String>>()?
    } else {
        block_on(alone::properties())
    };
    for (name, value) in found {
        let text = value
            .get::<Vec<String>>()
            .map(|list| list.join(", "))
            .or_else(|| value.get::<u32>().map(|n| n.to_string()))
            .or_else(|| value.get::<String>());
        println!("{name}: {}", text.as_deref().unwrap_or("?"));
    }
    if facts::is_untested_allowed(&glib::user_config_dir()) {
        println!("UntestedHardware: allowed");
    }
    if is_running {
        Ok(())
    } else {
        Err(NOT_RUNNING.into())
    }
}
