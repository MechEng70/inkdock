// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Super+F8, Super+F4 and Super+F5. They run this program directly, so they
//! work even if the service or the toolbar does not.

use std::path::Path;

use gio::prelude::*;

use crate::store::{self, Settings};

const LIST_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
const LIST_PATH: &str = "/org/gnome/settings-daemon/plugins/media-keys/";
const SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
const LIST: &str = "custom-keybindings";

struct Shortcut {
    keys: &'static str,
    name: &'static str,
    arguments: &'static str,
    folder: &'static str,
}

const SHORTCUTS: [Shortcut; 3] = [
    Shortcut {
        keys: "<Super>F8",
        name: "InkDock: lower screen on or off",
        arguments: "screen toggle",
        folder: "inkdock-screen",
    },
    Shortcut {
        keys: "<Super>F4",
        name: "InkDock: lower screen darker",
        arguments: "brightness down",
        folder: "inkdock-darker",
    },
    Shortcut {
        keys: "<Super>F5",
        name: "InkDock: lower screen brighter",
        arguments: "brightness up",
        folder: "inkdock-brighter",
    },
];

fn missing() -> std::io::Error {
    std::io::Error::other("GNOME's shortcut settings are missing")
}

fn paths(list: &gio::Settings) -> Vec<String> {
    list.strv(LIST).iter().map(ToString::to_string).collect()
}

fn set_paths(list: &gio::Settings, paths: &[String]) -> std::io::Result<()> {
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    list.set_strv(LIST, paths).map_err(std::io::Error::other)
}

fn write(entry: &gio::Settings, name: &str, keys: &str, command: &str) -> std::io::Result<()> {
    for (key, value) in [("name", name), ("command", command), ("binding", keys)] {
        entry
            .set_string(key, value)
            .map_err(std::io::Error::other)?;
    }
    Ok(())
}

/// Takes over the three shortcuts and saves what they did before. Shortcuts on
/// other keys are never touched.
pub fn add(store: &Settings, program: &Path, backup: &Path) -> std::io::Result<()> {
    let list = store.open(LIST_SCHEMA, LIST_PATH).ok_or_else(missing)?;
    let saved = store::read(backup);
    let program = glib::shell_quote(program);
    let program = program.to_string_lossy();
    for s in &SHORTCUTS {
        let command = format!("{program} {}", s.arguments);
        let mut all = paths(&list);
        let mut found = None;
        for path in &all {
            let entry = store.open(SCHEMA, path).ok_or_else(missing)?;
            if entry.string("binding").eq_ignore_ascii_case(s.keys) {
                found = Some((path.clone(), entry));
                break;
            }
        }
        let (path, entry) = if let Some((path, entry)) = found {
            // Keep the first backup, or a second install would save our own.
            if !saved.has_group(&path) {
                for key in ["name", "command", "binding"] {
                    saved.set_string(&path, key, &entry.string(key));
                }
            }
            (path, entry)
        } else {
            let path = format!("{LIST_PATH}custom-keybindings/{}/", s.folder);
            let entry = store.open(SCHEMA, &path).ok_or_else(missing)?;
            saved.set_boolean(&path, "added", true);
            (path, entry)
        };
        saved.set_string(&path, "ours", &command);
        // Saved before anything changes.
        store::write(backup, &saved)?;
        write(&entry, s.name, s.keys, &command)?;
        if !all.contains(&path) {
            all.push(path);
            set_paths(&list, &all)?;
        }
    }
    gio::Settings::sync();
    Ok(())
}

/// Puts back what was there. A shortcut changed since then is left as it is.
pub fn remove(store: &Settings, backup: &Path) -> std::io::Result<()> {
    let list = store.open(LIST_SCHEMA, LIST_PATH).ok_or_else(missing)?;
    let saved = store::read(backup);
    for path in saved.groups().iter() {
        let path = path.as_str();
        let entry = store.open(SCHEMA, path).ok_or_else(missing)?;
        let get = |key| saved.string(path, key).unwrap_or_default();
        if entry.string("command") != get("ours") {
            continue;
        }
        if saved.boolean(path, "added").unwrap_or(false) {
            let mut all = paths(&list);
            all.retain(|p| p != path);
            set_paths(&list, &all)?;
            for key in ["name", "command", "binding"] {
                entry.reset(key);
            }
        } else {
            write(&entry, &get("name"), &get("binding"), &get("command"))?;
        }
    }
    gio::Settings::sync();
    match std::fs::remove_file(backup) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> String {
        format!("{LIST_PATH}custom-keybindings/{name}/")
    }

    /// Every shortcut as (keys, command), in order.
    fn all(store: &Settings) -> Vec<(String, String)> {
        paths(&store.open(LIST_SCHEMA, LIST_PATH).unwrap())
            .iter()
            .map(|p| store.open(SCHEMA, p).unwrap())
            .map(|e| (e.string("binding").into(), e.string("command").into()))
            .collect()
    }

    fn with(shortcuts: &[(&str, &str)]) -> Settings {
        let store = Settings::in_memory();
        let list = store.open(LIST_SCHEMA, LIST_PATH).unwrap();
        let mut names = Vec::new();
        for (i, (keys, command)) in shortcuts.iter().enumerate() {
            let path = folder(&format!("custom{i}"));
            write(&store.open(SCHEMA, &path).unwrap(), "old", keys, command).unwrap();
            names.push(path);
        }
        set_paths(&list, &names).unwrap();
        store
    }

    const PROGRAM: &str = "/home/me/.local/bin/inkdock";

    #[test]
    fn takes_over_and_gives_back() {
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("shortcuts.ini");
        let store = with(&[
            ("<Super>F5", "/usr/bin/screenpad up"),
            ("<super>f8", "/usr/bin/screenpad toggle"),
            ("<Super>q", "mine"),
        ]);
        let before = all(&store);
        // Twice: a second install must not save our own shortcuts.
        add(&store, Path::new(PROGRAM), &backup).unwrap();
        add(&store, Path::new(PROGRAM), &backup).unwrap();
        let now = all(&store);
        assert_eq!(now.len(), 4);
        assert!(now[0].1.ends_with("inkdock' brightness up"), "{now:?}");
        assert!(now[1].1.ends_with("inkdock' screen toggle"), "{now:?}");
        assert_eq!(now[2], before[2]);
        assert_eq!(now[3].0, "<Super>F4");
        remove(&store, &backup).unwrap();
        assert_eq!(all(&store), before);
        assert!(!backup.exists());
        remove(&store, &backup).unwrap();
        assert_eq!(all(&store), before);
    }

    #[test]
    fn leaves_a_shortcut_changed_since() {
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("shortcuts.ini");
        let store = with(&[("<Super>F8", "old")]);
        add(&store, Path::new(PROGRAM), &backup).unwrap();
        let entry = store.open(SCHEMA, &folder("custom0")).unwrap();
        entry.set_string("command", "newer").unwrap();
        remove(&store, &backup).unwrap();
        assert_eq!(all(&store), [("<Super>F8".into(), "newer".into())]);
    }
}
