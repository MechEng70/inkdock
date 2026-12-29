// Copyright (C) 2026 MechEng70
// SPDX-License-Identifier: GPL-3.0-or-later

//! Decides how the monitors should be arranged when the lower screen goes away
//! or comes back. Pure decisions, no D-Bus.
//!
//! GNOME keeps one layout for each exact set of connected monitors, connector
//! names included. Turning the lower screen off makes a different set, so GNOME
//! picks another layout and the other monitors move. This puts them back.

use std::collections::BTreeSet;

#[cfg(test)]
use gio::prelude::*;

/// Who made a monitor and which one it is. The connector is only used to tell
/// apart two monitors that are otherwise the same, because it can change each
/// time a dock is plugged in.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, glib::Variant)]
pub struct Id {
    pub connector: String,
    pub vendor: String,
    pub product: String,
    pub serial: String,
}

impl Id {
    fn model(&self) -> (&str, &str, &str) {
        (&self.vendor, &self.product, &self.serial)
    }
}

/// One monitor and its mode, colour and range settings.
#[derive(Debug, Clone, PartialEq, glib::Variant)]
pub struct Output {
    pub id: Id,
    pub mode: String,
    pub underscanning: bool,
    /// -1 when GNOME did not say.
    pub color_mode: i64,
    pub rgb_range: i64,
}

/// A place on the desktop. Mirrored monitors share one.
#[derive(Debug, Clone, PartialEq, glib::Variant)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub transform: u32,
    pub primary: bool,
    pub outputs: Vec<Output>,
}

/// Every connected monitor, and how the ones in use are arranged.
#[derive(Debug, Clone, PartialEq, glib::Variant)]
pub struct Layout {
    pub connected: Vec<Id>,
    pub areas: Vec<Area>,
    pub layout_mode: u32,
}

/// A set of monitors, whatever connectors they are on.
type Set = BTreeSet<(String, String, String, String)>;

impl Layout {
    fn set(&self) -> Set {
        self.connected
            .iter()
            .map(|id| {
                let twins = self.connected.iter().filter(|o| o.model() == id.model());
                let connector = if twins.count() > 1 { &id.connector } else { "" };
                (
                    id.vendor.clone(),
                    id.product.clone(),
                    id.serial.clone(),
                    connector.to_owned(),
                )
            })
            .collect()
    }

    fn position(&self, of: &Id) -> Option<&Area> {
        self.areas
            .iter()
            .find(|a| a.outputs.iter().any(|o| o.id == *of))
    }

    /// The same arrangement, whatever the order and the connectors.
    #[must_use]
    pub fn same_as(&self, other: &Self) -> bool {
        self.set() == other.set()
            && other
                .on_connectors_of(self)
                .is_some_and(|o| o.sorted() == self.sorted() && o.layout_mode == self.layout_mode)
    }

    fn sorted(&self) -> Vec<Area> {
        let mut areas = self.areas.clone();
        for a in &mut areas {
            a.outputs.sort_by(|a, b| a.id.cmp(&b.id));
        }
        areas.sort_by_key(|a| (a.x, a.y, a.outputs.first().map(|o| o.id.clone())));
        areas
    }

    /// This layout with the connector names of another one with the same set.
    fn on_connectors_of(&self, now: &Self) -> Option<Self> {
        let mut layout = self.clone();
        layout.connected.clone_from(&now.connected);
        for output in layout.areas.iter_mut().flat_map(|a| &mut a.outputs) {
            let exact = now.connected.iter().find(|id| **id == output.id);
            let model = || {
                now.connected
                    .iter()
                    .find(|id| id.model() == output.id.model())
            };
            output.id = exact.or_else(model)?.clone();
        }
        Some(layout)
    }

    fn without(&self, gone: &Id) -> Self {
        let mut layout = self.clone();
        layout.connected.retain(|id| id != gone);
        for area in &mut layout.areas {
            area.outputs.retain(|o| o.id != *gone);
        }
        layout.areas.retain(|a| !a.outputs.is_empty());
        // There must be a primary monitor.
        if !layout.areas.iter().any(|a| a.primary)
            && let Some(first) = layout.areas.first_mut()
        {
            first.primary = true;
        }
        layout.at_origin()
    }

    /// GNOME wants the top left corner of the whole desktop at 0, 0.
    fn at_origin(mut self) -> Self {
        let x = self.areas.iter().map(|a| a.x).min().unwrap_or(0);
        let y = self.areas.iter().map(|a| a.y).min().unwrap_or(0);
        for a in &mut self.areas {
            a.x -= x;
            a.y -= y;
        }
        self
    }
}

/// Follows the monitors and says when to step in.
pub struct Keeper {
    is_lower: fn(&Id) -> bool,
    is_main: fn(&Id) -> bool,
    /// How things are, or how they were just asked to be.
    now: Option<Layout>,
    /// What GNOME chose by itself when it was last corrected. If the same comes
    /// back, for example after sleep, it was GNOME again and not the user.
    refused: Vec<Layout>,
    /// Newest first. One for each set of monitors.
    known: Vec<Layout>,
}

const MOST_KNOWN: usize = 30;

impl Keeper {
    #[must_use]
    pub fn new(is_lower: fn(&Id) -> bool, is_main: fn(&Id) -> bool, known: Vec<Layout>) -> Self {
        Self {
            is_lower,
            is_main,
            now: None,
            refused: Vec::new(),
            known,
        }
    }

    /// The layouts to remember.
    #[must_use]
    pub fn known(&self) -> &[Layout] {
        &self.known
    }

    fn lower<'a>(&self, layout: &'a Layout) -> Option<&'a Id> {
        layout.connected.iter().find(|id| (self.is_lower)(id))
    }

    /// Takes the layout GNOME uses now. Returns the one it should use instead,
    /// or `None` if all is well.
    pub fn update(&mut self, current: Layout) -> Option<Layout> {
        let wanted = self.wanted(&current).and_then(|w| {
            let w = w.on_connectors_of(&current)?;
            (!w.same_as(&current)).then_some(w)
        });
        if let Some(wanted) = &wanted {
            self.refused.retain(|r| r.set() != current.set());
            self.refused.push(current);
            self.now = Some(wanted.clone());
        } else {
            self.now = Some(current);
        }
        wanted
    }

    /// GNOME did not accept the change. Take what there is.
    pub fn failed(&mut self, current: Layout) {
        self.refused.retain(|r| r.set() != current.set());
        self.now = Some(current);
    }

    /// Nothing has changed for a while, so this is how the user wants it.
    /// Returns true if there is something new to save.
    pub fn settled(&mut self) -> bool {
        let Some(now) = &self.now else { return false };
        if self.known.first() == Some(now) {
            return false;
        }
        let set = now.set();
        self.known.retain(|k| k.set() != set);
        self.known.insert(0, now.clone());
        self.known.truncate(MOST_KNOWN);
        true
    }

    /// Without a lower screen that InkDock knows, the monitors are none of its
    /// business.
    fn has_seen_lower(&self) -> bool {
        let mut seen = self.now.iter().chain(&self.known);
        seen.any(|layout| self.lower(layout).is_some())
    }

    fn wanted(&self, current: &Layout) -> Option<Layout> {
        if self.lower(current).is_none() && !self.has_seen_lower() {
            return None;
        }
        let set = current.set();
        if let Some(now) = self.now.as_ref().filter(|n| n.set() == set) {
            // The same monitors. A new arrangement is the user's, unless GNOME
            // is repeating the choice that was corrected before, or has just
            // chosen again because a connector got another name.
            let is_renamed = !now
                .connected
                .iter()
                .all(|id| current.connected.contains(id));
            let is_refused = self.refused.iter().any(|r| r.same_as(current));
            return (is_renamed || is_refused).then(|| now.clone());
        }
        match self.lower(current) {
            None => self.lower_gone(&set),
            Some(lower) => self.lower_back(current, lower),
        }
    }

    /// The newest known layout that has these monitors, with or without the
    /// lower screen.
    fn lower_gone(&self, set: &Set) -> Option<Layout> {
        self.now.iter().chain(&self.known).find_map(|k| {
            let k = match self.lower(k) {
                Some(lower) => k.without(lower),
                None => k.clone(),
            };
            (k.set() == *set).then_some(k)
        })
    }

    fn lower_back(&self, current: &Layout, lower: &Id) -> Option<Layout> {
        let others = current.without(lower).set();
        let known = self.known.iter().find(|k| k.set() == current.set());
        let Some(before) = self.now.as_ref().filter(|n| n.set() == others) else {
            // More than the lower screen changed, or InkDock has just started.
            // GNOME's own choice stands.
            return None;
        };
        if let Some(known) = known.and_then(|k| k.on_connectors_of(current)) {
            if known.without(lower).same_as(before) {
                return Some(known);
            }
            // The others were rearranged meanwhile. Keep that, and put the
            // lower screen where it was next to the main one.
            return self.add(before, current, lower, &known);
        }
        // Never seen with the lower screen: keep the others, and put it below
        // the main screen, where it is in the computer.
        self.add_below(before, current, lower)
    }

    fn main_area<'a>(&self, layout: &'a Layout) -> Option<&'a Area> {
        layout
            .areas
            .iter()
            .find(|a| a.outputs.iter().any(|o| (self.is_main)(&o.id)))
    }

    fn add(&self, before: &Layout, current: &Layout, lower: &Id, known: &Layout) -> Option<Layout> {
        let mut area = known.position(lower)?.clone();
        let was = self.main_area(known)?;
        let is = self.main_area(before)?;
        area.x += is.x - was.x;
        area.y += is.y - was.y;
        area.primary = false;
        area.outputs.retain(|o| o.id == *lower);
        self.joined(before, current, area)
    }

    fn add_below(&self, before: &Layout, current: &Layout, lower: &Id) -> Option<Layout> {
        let mut area = current.position(lower)?.clone();
        let main = self.main_area(before)?;
        area.x = main.x;
        area.y = main.y + height(main)?;
        area.scale = main.scale;
        area.primary = false;
        area.outputs.retain(|o| o.id == *lower);
        self.joined(before, current, area)
    }

    #[allow(clippy::unused_self)]
    fn joined(&self, before: &Layout, current: &Layout, area: Area) -> Option<Layout> {
        let mut layout = before.clone();
        layout.areas.push(area);
        layout.connected.clone_from(&current.connected);
        layout.on_connectors_of(current).map(Layout::at_origin)
    }
}

/// Height on the desktop. Mode names look like 2880x1800@120.001.
#[allow(clippy::cast_possible_truncation)]
fn height(area: &Area) -> Option<i32> {
    let mode = &area.outputs.first()?.mode;
    let (w, rest) = mode.split_once('x')?;
    let h = rest.split('@').next()?;
    let is_turned = area.transform % 2 == 1;
    let pixels: f64 = if is_turned { w } else { h }.parse().ok()?;
    Some((pixels / area.scale).round() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(connector: &str, vendor: &str) -> Id {
        Id {
            connector: connector.into(),
            vendor: vendor.into(),
            product: "p".into(),
            serial: "s".into(),
        }
    }

    fn area(connector: &str, vendor: &str, x: i32, y: i32) -> Area {
        let (mode, scale) = match vendor {
            "SDC" => ("2880x1800@120.001", 1.5),
            "BOE" => ("2880x864@120.016", 1.5),
            "SAM" => ("2560x1440@164.835", 1.0),
            _ => ("2560x1440@59.951", 1.0),
        };
        Area {
            x,
            y,
            scale,
            transform: 0,
            primary: vendor == "SDC",
            outputs: vec![Output {
                id: id(connector, vendor),
                mode: mode.into(),
                underscanning: false,
                color_mode: 0,
                rgb_range: 1,
            }],
        }
    }

    fn layout(areas: Vec<Area>) -> Layout {
        Layout {
            connected: areas.iter().map(|a| a.outputs[0].id.clone()).collect(),
            areas,
            layout_mode: 1,
        }
    }

    /// The user's desk.
    fn four() -> Layout {
        layout(vec![
            area("DP-5", "SAM", 2560, 0),
            area("eDP-1", "SDC", 1562, 1440),
            area("DP-7", "HPN", 0, 0),
            area("DP-1", "BOE", 1562, 2640),
        ])
    }

    fn three() -> Layout {
        four().without(&id("DP-1", "BOE"))
    }

    /// What GNOME picked on the user's desk without the lower screen.
    fn moved() -> Layout {
        layout(vec![
            area("DP-5", "SAM", 2560, 0),
            area("DP-7", "HPN", 0, 0),
            area("eDP-1", "SDC", 1842, 1440),
        ])
    }

    fn keeper() -> Keeper {
        with(Vec::new())
    }

    fn with(known: Vec<Layout>) -> Keeper {
        Keeper::new(|id| id.vendor == "BOE", |id| id.vendor == "SDC", known)
    }

    fn started(layout: Layout) -> Keeper {
        let mut k = keeper();
        assert_eq!(k.update(layout), None);
        assert!(k.settled());
        k
    }

    #[test]
    fn the_others_stay_when_the_lower_screen_goes() {
        let mut k = started(four());
        let wanted = k.update(moved()).unwrap();
        assert!(wanted.same_as(&three()));
        // Its own change comes back as the new state.
        assert_eq!(k.update(wanted), None);
    }

    #[test]
    fn every_setting_of_the_others_stays() {
        let mut full = four();
        full.areas[0].transform = 1;
        full.areas[0].scale = 1.25;
        full.areas[2].primary = true;
        full.areas[1].primary = false;
        full.areas[2].outputs[0].color_mode = 1;
        let mut k = started(full.clone());
        let wanted = k.update(moved()).unwrap();
        for a in &full.areas[..3] {
            assert!(wanted.areas.contains(a), "{a:?}");
        }
    }

    #[test]
    fn the_full_layout_returns() {
        let mut k = started(four());
        k.update(moved());
        k.settled();
        let mut gnome = four();
        gnome.areas[3].x = 0;
        gnome.areas[0].x = 5000;
        assert!(k.update(gnome).unwrap().same_as(&four()));
        // Nothing to do if GNOME gets it right.
        let mut k = started(four());
        k.update(moved());
        assert_eq!(k.update(four()), None);
    }

    #[test]
    fn a_change_made_while_off_is_kept() {
        let mut k = started(four());
        let off = k.update(moved()).unwrap();
        k.update(off);
        let mut mine = three();
        mine.areas[1].x = 1000;
        mine.areas[1].y = 1440;
        assert_eq!(k.update(mine.clone()), None, "the user's change is refused");
        k.settled();
        let wanted = k.update(four()).unwrap();
        assert!(wanted.without(&id("DP-1", "BOE")).same_as(&mine));
        let lower = wanted.position(&id("DP-1", "BOE")).unwrap();
        assert_eq!((lower.x, lower.y), (1000, 2640));
    }

    #[test]
    fn gnome_repeating_itself_is_corrected_again() {
        let mut k = started(four());
        let off = k.update(moved()).unwrap();
        k.update(off);
        k.settled();
        // For example after sleep, with no change in between.
        assert!(k.update(moved()).unwrap().same_as(&three()));
    }

    #[test]
    fn docking_with_the_lower_screen_off_uses_the_known_layout() {
        let mut k = started(four());
        let alone = layout(vec![area("eDP-1", "SDC", 0, 0)]);
        let off = k.update(moved()).unwrap();
        k.update(off);
        k.settled();
        assert_eq!(k.update(alone), None);
        k.settled();
        // Back at the desk, on other connectors.
        let mut again = moved();
        again.connected[1].connector = "DP-9".into();
        again.areas[1].outputs[0].id.connector = "DP-9".into();
        let wanted = k.update(again.clone()).unwrap();
        assert!(wanted.same_as(&three()));
        assert_eq!(wanted.connected, again.connected);
    }

    #[test]
    fn a_renamed_connector_changes_nothing() {
        let rename = |mut l: Layout| {
            let name = "DP-9".to_owned();
            l.connected
                .iter_mut()
                .filter(|i| i.vendor == "HPN")
                .for_each(|i| i.connector.clone_from(&name));
            let outputs = l.areas.iter_mut().flat_map(|a| &mut a.outputs);
            outputs
                .filter(|o| o.id.vendor == "HPN")
                .for_each(|o| o.id.connector.clone_from(&name));
            l
        };
        let mut k = started(four());
        assert_eq!(k.update(rename(four())), None);
        k.update(rename(moved())).unwrap();
        // Straight back to the old name, and GNOME's old idea.
        assert!(k.update(moved()).unwrap().same_as(&three()));
    }

    /// Another laptop. Its layout is GNOME's and the user's business alone.
    #[test]
    fn without_a_known_lower_screen_nothing_is_changed() {
        let mut keeper = with(Vec::new());
        assert_eq!(keeper.update(three()), None);
        keeper.settled();
        assert_eq!(keeper.update(moved()), None);
        let mut renamed = three();
        for area in &mut renamed.areas {
            area.outputs[0].id.connector += "9";
        }
        renamed.connected = renamed
            .areas
            .iter()
            .map(|a| a.outputs[0].id.clone())
            .collect();
        renamed.areas[0].x += 5000;
        assert_eq!(keeper.update(renamed), None);
        let mut alone = three();
        alone.connected.truncate(1);
        let left = alone.connected[0].clone();
        alone.areas.retain(|a| a.outputs[0].id == left);
        assert_eq!(keeper.update(alone), None);
        assert_eq!(keeper.update(moved()), None);
    }

    #[test]
    fn the_laptop_alone_works() {
        let both = layout(vec![
            area("eDP-1", "SDC", 0, 0),
            area("DP-1", "BOE", 0, 1200),
        ]);
        let alone = layout(vec![area("eDP-1", "SDC", 0, 0)]);
        let mut k = started(both.clone());
        assert_eq!(k.update(alone), None);
        k.settled();
        let mut side = both.clone();
        side.areas[1] = area("DP-1", "BOE", 1920, 0);
        assert!(k.update(side).unwrap().same_as(&both));
    }

    #[test]
    fn a_new_login_with_the_screen_off() {
        // The panel is dark at login, and GNOME uses the wrong layout.
        let mut k = with(vec![four()]);
        assert!(k.update(moved()).unwrap().same_as(&three()));
        let mut gnome = four();
        gnome.areas[1].x = 0;
        assert!(k.update(gnome).unwrap().same_as(&four()));
        // With the panel lit at login, GNOME's own layout is left alone.
        let mut other = four();
        other.areas[1].x = 100;
        assert_eq!(with(vec![four()]).update(other), None);
    }

    #[test]
    fn an_unknown_desk_keeps_the_others_and_adds_it_below() {
        let mut k = started(three());
        let mut gnome = four();
        gnome.areas[1].x = 7000;
        gnome.areas[3].scale = 2.25;
        assert!(k.update(gnome).unwrap().same_as(&four()));
    }

    #[test]
    fn other_changes_are_left_to_gnome() {
        let mut k = started(four());
        let mut mine = four();
        mine.areas[1].x = 1600;
        assert_eq!(k.update(mine), None);
        // A monitor is unplugged while the lower screen is on.
        let less = layout(vec![
            area("eDP-1", "SDC", 0, 0),
            area("DP-7", "HPN", 0, 1200),
            area("DP-1", "BOE", 1920, 0),
        ]);
        assert_eq!(k.update(less), None);
        // Nothing known about this set at all.
        assert_eq!(keeper().update(moved()), None);
    }

    #[test]
    fn a_primary_lower_screen_hands_over() {
        let mut full = four();
        full.areas[1].primary = false;
        full.areas[3].primary = true;
        let mut k = started(full);
        let wanted = k.update(moved()).unwrap();
        assert_eq!(wanted.areas.iter().filter(|a| a.primary).count(), 1);
    }

    #[test]
    fn a_failed_change_is_not_repeated() {
        let mut k = started(four());
        k.update(moved()).unwrap();
        k.failed(moved());
        assert_eq!(k.update(moved()), None);
    }

    #[test]
    fn layouts_survive_saving() {
        let text = vec![four(), moved()].to_variant().print(true);
        let back = glib::Variant::parse(Some(&Vec::<Layout>::static_variant_type()), &text);
        assert_eq!(
            back.unwrap().get::<Vec<Layout>>().unwrap(),
            [four(), moved()]
        );
    }
}
