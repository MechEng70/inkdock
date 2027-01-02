// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Finds the lower screen by its vendor and product, never by connector.

use gtk::{gdk, prelude::*};

const VENDOR: &str = "BOE";
const PRODUCT: &str = "0x0a8d";

pub fn find() -> Option<gdk::Monitor> {
    let monitors = gdk::Display::default()?.monitors();
    (0..monitors.n_items())
        .filter_map(|i| monitors.item(i).and_downcast::<gdk::Monitor>())
        .find(|m| match test_connector() {
            Some(name) => m.connector().as_deref() == Some(name.as_str()),
            None => is_match(m.manufacturer().as_deref(), m.model().as_deref()),
        })
}

/// The lower screen, if it is there and lit.
pub fn find_lit() -> Option<gdk::Monitor> {
    find().filter(|_| test_connector().is_some() || !is_dark())
}

/// The laptop's own main screen, whichever one GNOME calls primary. Not there
/// when it is off or the lid is closed. On a laptop that `InkDock` does not know
/// it is the one that is built in.
pub fn find_main() -> Option<gdk::Monitor> {
    let monitors = gdk::Display::default()?.monitors();
    let all: Vec<_> = (0..monitors.n_items())
        .filter_map(|i| monitors.item(i).and_downcast::<gdk::Monitor>())
        .collect();
    if let Some(name) = test_value("INKDOCK_TEST_MAIN_SCREEN") {
        return all
            .into_iter()
            .find(|m| m.connector().as_deref() == Some(name.as_str()));
    }
    let is_known = |m: &&gdk::Monitor| {
        m.manufacturer().as_deref() == Some("SDC")
            && m.model().is_some_and(|m| m.eq_ignore_ascii_case("0x4190"))
    };
    let is_own = |m: &&gdk::Monitor| {
        !is_match(m.manufacturer().as_deref(), m.model().as_deref())
            && m.connector().is_some_and(|c| is_built_in(&c))
    };
    let found = all
        .iter()
        .find(is_known)
        .or_else(|| all.iter().find(is_own));
    found.cloned()
}

/// Whether a screen on this connector belongs to the laptop, by the same names as
/// in GNOME.
fn is_built_in(connector: &str) -> bool {
    ["eDP", "LVDS", "DSI"]
        .iter()
        .any(|kind| connector.starts_with(kind))
}

/// Any screen that is there. For a window that opens before all others.
pub fn find_any() -> Option<gdk::Monitor> {
    let monitors = gdk::Display::default()?.monitors();
    monitors.item(0).and_downcast()
}

fn is_dark() -> bool {
    let read = |name: &str| {
        std::fs::read_to_string(format!("/sys/class/backlight/asus_screenpad/{name}"))
            .unwrap_or_default()
    };
    looks_dark(&read("brightness"), &read("bl_power"))
}

/// The panel is dark at brightness 0. It was seen lit with power 0, and what
/// other power values do is not known yet, so those count as dark: a box on the
/// main screen is better than one that cannot be seen.
fn looks_dark(brightness: &str, power: &str) -> bool {
    let is_zero = |s: &str| s.trim().parse::<i64>().map(|v| v == 0);
    is_zero(brightness) == Ok(true) || is_zero(power) == Ok(false)
}

/// Pixels per millimetre on a monitor, with a sensible guess if unknown.
pub fn pixels_per_mm(monitor: Option<&gdk::Monitor>) -> f64 {
    if let Some(v) = test_value("INKDOCK_TEST_MAIN_PER_MM").and_then(|v| v.parse().ok())
        && monitor.is_some()
        && monitor == find_main().as_ref()
    {
        return v;
    }
    monitor
        .filter(|m| m.width_mm() > 0 && m.geometry().width() > 0)
        .map_or(6.0, |m| {
            f64::from(m.geometry().width()) / f64::from(m.width_mm())
        })
        .clamp(2.0, 20.0)
}

fn is_match(manufacturer: Option<&str>, model: Option<&str>) -> bool {
    manufacturer == Some(VENDOR) && model.is_some_and(|m| m.eq_ignore_ascii_case(PRODUCT))
}

/// Virtual monitors in a test session all have the same IDs, so tests name the
/// connector instead. Only debug builds listen to this.
fn test_connector() -> Option<String> {
    test_value("INKDOCK_TEST_LOWER_SCREEN")
}

fn test_value(name: &str) -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var(name).ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_when_the_panel_is_dark() {
        assert!(!looks_dark("203\n", "0\n"));
        assert!(looks_dark("0\n", "0\n"));
        assert!(looks_dark("203\n", "4\n"));
        // Unreadable files must not hide a working screen.
        assert!(!looks_dark("", ""));
    }

    #[test]
    fn knows_the_connectors_inside_a_laptop() {
        for name in ["eDP-1", "eDP-2", "LVDS-1", "DSI-1"] {
            assert!(is_built_in(name), "{name}");
        }
        for name in ["DP-1", "HDMI-A-1", "DVI-D-1", "VGA-1", "Meta-0", ""] {
            assert!(!is_built_in(name), "{name}");
        }
    }

    #[test]
    fn matches_both_ids_only() {
        assert!(is_match(Some("BOE"), Some("0x0a8d")));
        assert!(is_match(Some("BOE"), Some("0x0A8D")));
        assert!(!is_match(Some("SDC"), Some("0x4190")));
        assert!(!is_match(Some("BOE"), Some("0x4190")));
        assert!(!is_match(None, Some("0x0a8d")));
        assert!(!is_match(Some("BOE"), None));
    }
}
