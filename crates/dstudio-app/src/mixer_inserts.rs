//! The effects on the mixer's strips: a pill each, with a power button, the name, which opens the
//! effect's window, and a menu, then an empty pill that adds one. A chain is one pill. Note
//! effects and modulators have none: they are on the Devices tab.

use crate::StripInsert;
use crate::controller::{BottomTab, Controller};
use crate::devices::{DevMenu, Item, MenuEntry, MenuPick};
use crate::devices_ui::chain_gaps::InsertAt;
use crate::devices_ui::effect_select::CardAction;
use dstudio_core::{Device, DeviceId, PluginFormat, Track, TrackId, builtin, modulation as modu};
use std::ops::Range;

/// The devices of `track` that have a pill, with their places in its chain.
fn shown(track: &Track) -> impl Iterator<Item = (usize, &Device)> {
    track.devices.iter().enumerate().filter(|(_, d)| d.chain.is_none() && !modu::is_modulator(d) && !builtin::is_note_effect(d))
}

impl Controller {
    /// The pills of every strip, the range of each track's, and the master's.
    pub(crate) fn strip_inserts(&self) -> (Vec<StripInsert>, Vec<Range<usize>>, Range<usize>) {
        let mut pills = Vec::new();
        let mut add = |t: &Track| {
            let first = pills.len();
            pills.extend(shown(t).map(|(_, d)| StripInsert {
                device: d.id.0 as i32,
                name: d.display_name().into(),
                on: self.device_on_now(d),
            }));
            first..pills.len()
        };
        let tracks = self.project().tracks.iter().map(&mut add).collect();
        let master = self.project().track(TrackId::MASTER).map_or(0..0, &mut add);
        (pills, tracks, master)
    }

    /// Click on a pill's name: its track and the effect are selected and its window opens, or
    /// closes when it was open. A chain has no window: it shows on the Devices tab.
    pub fn strip_insert_open(&mut self, track: TrackId, device: DeviceId) {
        self.select_track(track);
        self.effect_select(device, false);
        let Some(d) = self.project().device(device) else { return };
        if d.plugin.format != PluginFormat::Builtin {
            self.device_edit(device);
        } else if builtin::def_of(d).is_some_and(crate::devices_ui::window::has_window) {
            self.device_window(device);
        } else {
            self.mixer_open = false;
            self.set_bottom_tab(BottomTab::Devices);
        }
    }

    /// The menu of a pill, or of the empty one (`device` None), at window (x, y): what to do with
    /// the effect, then what to put in its place. A chain stays, and what is picked goes after it.
    pub fn strip_insert_menu(&mut self, track: TrackId, device: Option<DeviceId>, x: f32, y: f32) {
        self.select_track(track);
        let mut rows: Vec<MenuEntry> = Vec::new();
        let paste = !self.effects_clipboard.is_empty();
        if let Some(id) = device {
            self.effect_select(id, false);
            let mut row = |label: &str, keys: String, action: CardAction, on: bool| {
                rows.push((label.to_string(), keys, on.then_some(MenuPick::Card(id, action)), false));
            };
            row("Remove", self.key_text("clip.delete", ""), CardAction::Remove, true);
            row("Copy", self.key_text("edit.copy", ""), CardAction::Copy, true);
            row("Paste", self.key_text("edit.paste", ""), CardAction::Paste, paste);
            row(
                "Create chain",
                self.key_text("fx.group", ""),
                CardAction::Group,
                self.project().device(id).is_some_and(|d| !modu::is_rack(d)),
            );
        } else {
            let paste = paste.then_some(MenuPick::PasteEffects(track));
            for (label, key, pick) in [("Copy", "edit.copy", None), ("Paste", "edit.paste", paste), ("Create chain", "fx.group", None)] {
                rows.push((label.to_string(), self.key_text(key, ""), pick, false));
            }
        }
        let Some(devices) = self.project().track(track).map(|t| &t.devices) else { return };
        // In the place of the pill's effect, for a chain after what is in it; the empty pill adds at
        // the end.
        let of = device.and_then(|id| devices.iter().position(|d| d.id == id));
        let replaces = of.map(|i| &devices[i]).filter(|d| !modu::is_rack(d)).map(|d| d.id);
        let index = of.map_or(devices.len(), |i| if replaces.is_some() { i } else { modu::members(devices, i).end.max(i + 1) });
        let mut add = self.insert_rows(InsertAt { track, index, chain: None, replaces, mixer: true });
        if let Some(first) = add.first_mut() {
            first.3 = true;
        }
        rows.append(&mut add);
        self.devices.menu = Some(DevMenu { pos: (x, y), w: 200.0, rows });
        self.ui_dirty = true;
    }

    /// `item` picked from a pill's menu, for slot `at`. An effect's window opens, as no card of it
    /// shows beside the mixer.
    pub(crate) fn strip_insert_pick(&mut self, at: InsertAt, item: Item) -> bool {
        let effect = item.is_plain_effect();
        if !self.insert_item(at, item) {
            return false;
        }
        let new = self.project().track(at.track).and_then(|t| t.devices.get(at.index)).filter(|_| effect);
        let Some((id, builtin)) = new.map(|d| (d.id, builtin::def_of(d))) else { return true };
        if builtin.is_some_and(crate::devices_ui::window::has_window) {
            self.devices.windows.insert(id);
        } else if builtin.is_none() && !self.settings.headless && !self.engine.plugin_editor_is_open(id) {
            self.device_edit(id);
        }
        self.ui_dirty = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dstudio_core::{ColorIndex, Project, TrackKind};

    fn names(c: &Controller) -> Vec<String> {
        let (pills, tracks, _) = c.strip_inserts();
        pills[tracks[0].clone()].iter().map(|p| p.name.to_string()).collect()
    }

    fn pick(c: &mut Controller, label: &str) {
        let row = c.devices.menu.as_ref().and_then(|m| m.rows.iter().position(|r| r.0 == label && r.2.is_some()));
        c.devmenu_pick(row.unwrap_or_else(|| panic!("no row {label}")));
    }

    /// Pills in chain order without the modulator and the chain's own effects; the menu puts
    /// an effect in the place of the pill's, and after a chain with all that is in it.
    #[test]
    fn pills_show_the_effects_and_their_menu_replaces_or_adds() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let id = TrackId(1);
        let p = Project { tracks: vec![Track::new(id, TrackKind::Audio, "Vox", ColorIndex(0))], next_id: 2, ..Default::default() };
        let mut c = Controller::new(engine, p);
        for effect in ["lfo", "compressor", "reverb"] {
            c.add_item_to_track(&Item::Builtin(builtin::find(effect).unwrap()), id, None);
        }
        assert_eq!(names(&c), ["Compressor", "Reverb"]);

        let first = |c: &Controller| c.strip_inserts().0[0].device as u64;
        let compressor = DeviceId(first(&c));
        c.strip_insert_menu(id, Some(compressor), 0.0, 0.0);
        pick(&mut c, "Create chain");
        assert_eq!(names(&c), ["Chain", "Reverb"], "one pill for the chain");

        let chain = DeviceId(first(&c));
        c.strip_insert_menu(id, Some(chain), 0.0, 0.0);
        pick(&mut c, "Built-in");
        pick(&mut c, "Delay");
        assert_eq!(names(&c), ["Chain", "Delay", "Reverb"]);

        c.strip_insert_menu(id, Some(chain), 0.0, 0.0);
        pick(&mut c, "Copy");
        c.strip_insert_menu(id, None, 0.0, 0.0);
        pick(&mut c, "Paste");
        assert_eq!(names(&c), ["Chain", "Delay", "Reverb", "Chain"]);
        c.strip_insert_menu(id, Some(chain), 0.0, 0.0);
        pick(&mut c, "Remove");
        assert_eq!(names(&c), ["Delay", "Reverb", "Chain"]);

        let delay = DeviceId(first(&c));
        c.strip_insert_menu(id, Some(delay), 0.0, 0.0);
        pick(&mut c, "Built-in");
        pick(&mut c, "Compressor");
        assert_eq!(names(&c), ["Compressor", "Reverb", "Chain"], "in the place of the pill's effect");
        assert!(c.devices.windows.contains(&DeviceId(first(&c))), "and its window opens");
    }
}
