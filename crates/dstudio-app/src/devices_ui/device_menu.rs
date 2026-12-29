//! The menu a device is chosen from (spec 082): the "+" between two cards, a card's name, the pills
//! of the mixer strips and the instrument field all open it. Under a search field stand what can be
//! done with the device that is there, the effects used last and the folders, which open beside it.

use dstudio_core::{DeviceId, PluginFormat, PluginKind, PluginRef, TrackKind, builtin, modulation as modu};

use super::add_panel::{Page, folder_of, source};
use super::browser_tree::liked_key;
use super::chain_gaps::InsertAt;
use super::effect_select::CardAction;
use crate::controller::Controller;
use crate::devices::{DevMenu, Item, MENU_PAD, MENU_ROW, MenuEntry, MenuPick, is_builtin_synth};
use crate::ui_helpers::sync_model;
use crate::{DevMenuSide, MenuItem, Studio};

const W: f32 = 200.0;
/// The title and the search field over the list.
pub const HEAD_H: f32 = 56.5;
/// Space the list keeps to the window's edges.
const EDGE: f32 = 5.0;

/// Where the picked device goes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Slot {
    Effect(InsertAt),
    /// The selected track's instrument.
    Instrument,
}

/// The state of an open menu, beside its rows ([DevMenu]).
#[derive(Debug, Clone)]
pub struct DeviceMenu {
    slot: Slot,
    /// The device whose actions stand on top.
    of: Option<DeviceId>,
    search: String,
    /// The row Return picks.
    current: Option<usize>,
    /// The open folder and the folder open in that.
    sides: Vec<Side>,
}

/// A list beside another one.
#[derive(Debug, Clone)]
struct Side {
    /// Its folder's row in the list before it, and where that row is in the window.
    row: usize,
    y: f32,
    folder: Folder,
    rows: Vec<MenuEntry>,
}

/// A page, or a folder on it.
pub type Folder = (Page, Option<String>);

impl DeviceMenu {
    /// The rows of the `k`th list that is open beside the menu.
    pub fn rows_beside(&self, k: usize) -> Option<&Vec<MenuEntry>> {
        self.sides.get(k).map(|s| &s.rows)
    }
}

fn head(label: &str, line: bool) -> MenuEntry {
    (label.to_string(), String::new(), None, line)
}

impl Controller {
    /// "+" between two cards (gap `gap` of the last push), at window (x, y).
    pub fn chain_insert_menu(&mut self, gap: usize, x: f32, y: f32) {
        if let Some(at) = self.devices.gaps.get(gap).and_then(|g| g.plus) {
            self.open_device_menu(Slot::Effect(at), None, (x, y));
        }
    }

    /// The slot of an empty chain.
    pub fn chain_add_effect(&mut self, chain: DeviceId, x: f32, y: f32) {
        let Some(t) = self.track_of(chain) else { return };
        let Some(i) = t.devices.iter().position(|d| d.id == chain) else { return };
        let at = InsertAt { track: t.id, index: i + 1, chain: Some(chain), replaces: None, mixer: false };
        self.open_device_menu(Slot::Effect(at), None, (x, y));
    }

    /// A card's name: another effect in its place. A chain has a menu of its own.
    pub fn device_swap_menu(&mut self, id: DeviceId, x: f32, y: f32) {
        let Some(d) = self.project().device(id) else { return };
        if modu::is_rack(d) {
            return self.chain_card_menu(id, x, y);
        }
        let (chain, modulator) = (d.chain, modu::outputs(d) > 0);
        let Some(t) = self.track_of(id).filter(|_| !modulator) else { return };
        let Some(index) = t.devices.iter().position(|d| d.id == id) else { return };
        let at = InsertAt { track: t.id, index, chain, replaces: Some(id), mixer: false };
        self.open_effect_menu(at, Some(id), (x, y));
    }

    /// The effects for `at`, and what can be done with the effect `of`, which gets selected.
    pub(crate) fn open_effect_menu(&mut self, at: InsertAt, of: Option<DeviceId>, pos: (f32, f32)) {
        if let Some(id) = of {
            self.effect_select(id, false);
        }
        self.open_device_menu(Slot::Effect(at), of, pos);
    }

    /// The selected track's instrument (inspector "Inst", an instrument card's name).
    pub fn open_inst_menu(&mut self, x: f32, y: f32) {
        let track = self.selected_track.and_then(|t| self.project().track(t)).filter(|t| t.kind == TrackKind::Instrument);
        let Some(of) = track.map(|t| t.instrument_plugin.as_ref().map(|d| d.id)) else { return };
        self.open_device_menu(Slot::Instrument, of, (x, y));
    }

    fn open_device_menu(&mut self, slot: Slot, of: Option<DeviceId>, pos: (f32, f32)) {
        let menu = DeviceMenu { slot, of, search: String::new(), current: None, sides: Vec::new() };
        let rows = self.device_menu_rows(&menu);
        // The menu keeps this place while the search makes its list longer or shorter.
        let top = pos.1.min(self.devices.win.1 - EDGE - HEAD_H - menu_items(&rows).1).max(EDGE);
        self.devices.menu = Some(DevMenu { device: Some(menu), ..DevMenu::list((pos.0, top), W, rows) });
        self.ui_dirty = true;
    }

    // ---------------------------------------------------------------- rows

    /// Only MIDI effects fit in front of one.
    fn takes_notes(&self, at: InsertAt) -> bool {
        self.project().track(at.track).is_some_and(|t| at.index < builtin::note_effects(&t.devices))
    }

    fn slot_takes(&self, slot: Slot, item: &Item) -> bool {
        match slot {
            Slot::Effect(at) => item.kind() == PluginKind::Effect && item.is_note_effect() == self.takes_notes(at),
            Slot::Instrument => item.kind() == PluginKind::Instrument,
        }
    }

    /// The row that picks `item`, with a check on the device that is there.
    fn device_row(&self, menu: &DeviceMenu, item: Item, right: String) -> MenuEntry {
        let there = |d: &PluginRef| match &item {
            Item::BuiltinSynth(_) => d.format == PluginFormat::Builtin && d.id == builtin::synth_v2::SYNTH_V2.id,
            Item::Builtin(def) => d.format == PluginFormat::Builtin && d.id == def.id,
            Item::Plugin(p) => d.format == p.format && d.id == p.id,
            _ => false,
        };
        let checked = menu.of.and_then(|id| self.project().device(id)).is_some_and(|d| there(&d.plugin));
        let name = item.name().to_string();
        let pick = match menu.slot {
            Slot::Effect(at) => MenuPick::Insert(at, item),
            Slot::Instrument => MenuPick::Add(item),
        };
        (name, if checked { "✓".to_string() } else { right }, Some(pick), false)
    }

    fn device_menu_rows(&self, menu: &DeviceMenu) -> Vec<MenuEntry> {
        let mut rows = self.device_actions(menu);
        let first = rows.len();
        if !menu.search.trim().is_empty() {
            let found = self.add_panel_found(&menu.search, |i| self.slot_takes(menu.slot, i));
            rows.extend(found.into_iter().map(|i| self.device_row(menu, i.clone(), source(&i).to_string())));
            if rows.len() == first {
                rows.push(head("No devices match", false));
            }
        } else if let Slot::Effect(at) = menu.slot
            && self.takes_notes(at)
        {
            rows.extend(self.folder_rows(menu, &(Page::MidiEffects, None)));
        } else {
            if menu.slot != Slot::Instrument {
                let recent: Vec<Item> = self.recent_items().into_iter().filter(|i| self.slot_takes(menu.slot, i)).collect();
                if !recent.is_empty() {
                    rows.push(head("Recent", false));
                }
                rows.extend(recent.into_iter().map(|i| self.device_row(menu, i, String::new())));
            }
            let line = rows.len();
            for page in Page::ALL {
                let effects = matches!(page, Page::Chains | Page::Modulators);
                if page != Page::MidiEffects && (!effects || menu.slot != Slot::Instrument) {
                    rows.push((page.title().to_string(), String::new(), Some(MenuPick::Folder((page, None))), false));
                }
            }
            rows[line].3 = line > 0;
        }
        if let Some(row) = rows.get_mut(first) {
            row.3 = first > 0;
        }
        rows
    }

    /// What can be done with the device that is there, or in the slot of none.
    fn device_actions(&self, menu: &DeviceMenu) -> Vec<MenuEntry> {
        let device = menu.of.and_then(|id| self.project().device(id));
        let mut rows = Vec::new();
        let mut row = |label: &str, keys: String, pick: Option<MenuPick>| rows.push((label.to_string(), keys, pick, false));
        let card = |action, on: bool| menu.of.filter(|_| on).map(|id| MenuPick::Card(id, action));
        match menu.slot {
            Slot::Effect(at) => {
                if device.is_some() {
                    row("Remove", self.key_text("clip.delete", ""), card(CardAction::Remove, true));
                }
                let paste = !self.effects_clipboard.is_empty();
                row("Copy", self.key_text("edit.copy", ""), card(CardAction::Copy, true));
                row(
                    "Paste",
                    self.key_text("edit.paste", ""),
                    card(CardAction::Paste, paste).or(paste.then_some(MenuPick::PasteEffects(at))),
                );
                let alone = device.is_some_and(|d| d.chain.is_none() && !modu::is_rack(d) && !builtin::is_note_effect(d));
                row("Create chain", self.key_text("fx.group", ""), card(CardAction::Group, alone));
            }
            Slot::Instrument => {
                if device.is_some_and(|d| !is_builtin_synth(d)) {
                    row("Remove", String::new(), card(CardAction::Remove, true));
                }
                // A plugin with extra outputs (spec 033): an audio track for each one not played yet.
                if let Some(t) = self.selected_track.filter(|t| !self.plugin_output_names(*t).is_empty()) {
                    let left = self.unrouted_outputs(t).len();
                    row("Create Tracks for Outputs", left.to_string(), (left > 0).then_some(MenuPick::OutputTracks(t)));
                }
            }
        }
        if let Some(key) = device.and_then(|d| liked_key(&d.plugin)) {
            let liked = self.settings.prefs.liked_devices.contains(&key);
            row(if liked { "Remove from favorites" } else { "Add to favorites" }, String::new(), Some(MenuPick::Like(key)));
        }
        rows
    }

    /// The rows of an open folder.
    fn folder_rows(&self, menu: &DeviceMenu, (page, sub): &Folder) -> Vec<MenuEntry> {
        let folder = |name: String, line: bool| {
            let pick = MenuPick::Folder((*page, Some(name.clone())));
            (name, String::new(), Some(pick), line)
        };
        let lib = &self.devices.chains;
        if *page == Page::Chains {
            if let Some(sub) = sub {
                return lib.in_folder(sub).into_iter().map(|c| self.device_row(menu, Item::Chain(c), String::new())).collect();
            }
            let mut empty = self.device_row(menu, Item::Builtin(&builtin::rack::RACK), String::new());
            empty.0 = "Empty chain".to_string();
            let folders = lib.folders().into_iter().enumerate().map(|(i, f)| folder(f.to_string(), i == 0));
            return std::iter::once(empty).chain(folders).collect();
        }
        let on_page = |i: &Item| match page {
            Page::BuiltIn if menu.slot == Slot::Instrument => matches!(i, Item::Builtin(_) | Item::BuiltinSynth(_)),
            _ => page.holds(i),
        };
        let mut items: Vec<Item> = self.offered(None, "").into_iter().filter(|i| self.slot_takes(menu.slot, i) && on_page(i)).collect();
        let group = |i: &Item| folder_of(i).unwrap_or_default();
        match page {
            _ if menu.slot == Slot::Instrument && *page == Page::BuiltIn => {}
            Page::BuiltIn => items.sort_by_key(|i| (builtin::EFFECT_CATEGORIES.iter().position(|c| *c == group(i)), i.name().to_string())),
            Page::Plugins(PluginFormat::AudioUnit) => items.sort_by_key(|i| i.name().to_lowercase()),
            Page::Plugins(_) => items.sort_by_key(|i| (group(i).to_lowercase(), i.name().to_lowercase())),
            _ => {}
        }
        if items.is_empty() {
            return vec![head(&self.empty_page_note(*page), false)];
        }
        match page {
            Page::Plugins(PluginFormat::AudioUnit) => items.into_iter().map(|i| self.device_row(menu, i.clone(), group(&i))).collect(),
            Page::Plugins(_) if sub.is_none() => items.chunk_by(|a, b| group(a) == group(b)).map(|v| folder(group(&v[0]), false)).collect(),
            Page::Plugins(_) => {
                items.into_iter().filter(|i| Some(group(i)) == *sub).map(|i| self.device_row(menu, i, String::new())).collect()
            }
            Page::BuiltIn if menu.slot != Slot::Instrument => {
                let mut rows = Vec::new();
                for list in items.chunk_by(|a, b| group(a) == group(b)) {
                    rows.push(head(&group(&list[0]), !rows.is_empty()));
                    rows.extend(list.iter().map(|i| self.device_row(menu, i.clone(), String::new())));
                }
                rows
            }
            _ => items.into_iter().map(|i| self.device_row(menu, i, String::new())).collect(),
        }
    }

    // ---------------------------------------------------------------- input

    /// The text of the search field changed: the first device found is the one Return picks.
    pub fn device_menu_search(&mut self, text: &str) {
        let Some(mut menu) = self.devices.menu.as_mut().and_then(|m| m.device.take()) else { return };
        menu.search = text.to_string();
        menu.sides.clear();
        let rows = self.device_menu_rows(&menu);
        menu.current = if text.trim().is_empty() {
            None
        } else {
            rows.iter().position(|r| matches!(r.2, Some(MenuPick::Insert(..) | MenuPick::Add(_))))
        };
        if let Some(m) = &mut self.devices.menu {
            (m.rows, m.device) = (rows, Some(menu));
        }
        self.ui_dirty = true;
    }

    /// Down and Up in the search field: the next row that does something.
    pub fn device_menu_step(&mut self, by: i32) {
        let Some(m) = &mut self.devices.menu else { return };
        let Some(menu) = &mut m.device else { return };
        let on: Vec<usize> = (0..m.rows.len()).filter(|&i| m.rows[i].2.is_some()).collect();
        let at = menu.current.and_then(|c| on.iter().position(|&i| i == c));
        let to = match at {
            Some(at) => (at as i32 + by).rem_euclid(on.len().max(1) as i32) as usize,
            None if by > 0 => 0,
            None => on.len().saturating_sub(1),
        };
        menu.current = on.get(to).copied();
        menu.sides.clear();
        self.ui_dirty = true;
    }

    /// The pointer came over row `i` of list `level` (0 the menu, then the open folders); the row
    /// is at `y` in the window. A folder opens, and what was open beside the list closes.
    pub fn device_menu_hover(&mut self, level: usize, i: usize, y: f32) {
        let Some(m) = &self.devices.menu else { return };
        let Some(menu) = m.device.clone() else { return };
        let rows = level.checked_sub(1).and_then(|k| menu.rows_beside(k)).unwrap_or(&m.rows);
        let folder = match rows.get(i).and_then(|r| r.2.as_ref()) {
            Some(MenuPick::Folder(f)) => Some(f.clone()),
            _ => None,
        };
        let open = menu.sides.get(level).is_some_and(|s| Some(&s.folder) == folder.as_ref());
        let side = folder.filter(|_| !open).map(|folder| Side { row: i, y, rows: self.folder_rows(&menu, &folder), folder });
        let Some(menu) = self.devices.menu.as_mut().and_then(|m| m.device.as_mut()) else { return };
        menu.sides.truncate(level + usize::from(open));
        menu.sides.extend(side);
        if level == 0 {
            menu.current = Some(i);
        }
        self.ui_dirty = true;
    }

    /// Return in the search field.
    pub fn device_menu_accept(&mut self) {
        if let Some(i) = self.devices.menu.as_ref().and_then(|m| m.device.as_ref()?.current) {
            self.devmenu_pick(i);
        }
    }

    // ---------------------------------------------------------------- view models

    /// The title, the search field and the open folders of `menu`, whose list is `x` from the left.
    pub(crate) fn push_device_menu(&self, s: &Studio, menu: Option<&DeviceMenu>, x: f32) {
        let title = match menu.map(|m| m.slot) {
            None => "",
            Some(Slot::Effect(_)) => "Add effect",
            Some(Slot::Instrument) => "Add instrument",
        };
        s.set_devmenu_title(title.into());
        s.set_devmenu_hint(if title == "Add instrument" { "Search instruments" } else { "Search effects" }.into());
        let open = |k: usize| menu.and_then(|m| m.sides.get(k)).map(|s| s.row);
        s.set_devmenu_current(open(0).or(menu.and_then(|m| m.current)).map_or(-1, |i| i as i32));
        if s.get_devmenu_search().as_str() != menu.map_or("", |m| &m.search) {
            s.set_devmenu_search(menu.map_or("", |m| &m.search).into());
        }
        let win = self.devices.win;
        let mut left = x;
        let sides: Vec<DevMenuSide> = (menu.map_or(&[][..], |m| &m.sides).iter().zip(&self.devmenu_side_models).enumerate())
            .map(|(k, (side, model))| {
                let (items, content) = menu_items(&side.rows);
                sync_model(model, items);
                let h = content.min(win.1 - 2.0 * EDGE);
                // On the other side of the list where there is no room to its right.
                left = if left + 2.0 * W <= win.0 - EDGE { left + W } else { left - W };
                DevMenuSide {
                    x: left,
                    y: (side.y - MENU_PAD).min(win.1 - EDGE - h).max(EDGE),
                    w: W,
                    h,
                    content_h: content,
                    items: slint::ModelRc::from(model.clone()),
                    current: open(k + 1).map_or(-1, |i| i as i32),
                    name: side.folder.1.as_deref().unwrap_or(side.folder.0.title()).into(),
                }
            })
            .collect();
        sync_model(&self.devmenu_sides_model, sides);
    }
}

/// Rows of a device popup under one another, and the height they take.
pub(crate) fn menu_items(rows: &[MenuEntry]) -> (Vec<MenuItem>, f32) {
    let item = |(i, (label, right, pick, line)): (usize, &MenuEntry)| MenuItem {
        swatch: Default::default(),
        label: label.into(),
        shortcut: right.into(),
        enabled: pick.is_some(),
        separator: *line,
        submenu: matches!(pick, Some(MenuPick::Folder(_))),
        y: MENU_PAD + i as f32 * MENU_ROW,
    };
    (rows.iter().enumerate().map(item).collect(), MENU_PAD * 2.0 + rows.len() as f32 * MENU_ROW)
}

/// Tests: picks the row labelled `label` in the list opened last that has it; a folder opens.
#[cfg(test)]
pub(crate) fn pick_row(c: &mut Controller, label: &str) {
    let m = c.devices.menu.as_ref().expect("menu open");
    let beside = m.device.iter().flat_map(|d| d.sides.iter().map(|s| &s.rows));
    let lists: Vec<&Vec<MenuEntry>> = std::iter::once(&m.rows).chain(beside).collect();
    let find = |rows: &Vec<MenuEntry>| rows.iter().position(|r| r.0 == label && r.2.is_some());
    let Some((list, i)) = (0..lists.len()).rev().find_map(|k| Some((k, find(lists[k])?))) else { panic!("no row {label}") };
    if matches!(lists[list][i].2, Some(MenuPick::Folder(_))) {
        c.device_menu_hover(list, i, 0.0);
    } else {
        c.devmenu_pick_in(list, i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::tests::catalog;
    use dstudio_core::{Command, Project};

    fn controller(kind: TrackKind, effects: &[&str]) -> (Controller, Vec<DeviceId>) {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, Project::default());
        c.devices.catalog = catalog();
        let t = c.project().tracks.iter().find(|t| t.kind == kind).unwrap().id;
        for id in effects {
            assert!(c.execute(Command::AddDevice { track: t, index: None, device: builtin::find(id).unwrap().instantiate() }));
        }
        c.select_track(t);
        let ids = c.project().track(t).unwrap().devices.iter().map(|d| d.id).collect();
        (c, ids)
    }

    fn labels(rows: &[MenuEntry]) -> Vec<&str> {
        rows.iter().map(|r| r.0.as_str()).collect()
    }

    fn names(c: &Controller) -> Vec<String> {
        c.project().track(c.selected_track.unwrap()).unwrap().devices.iter().map(|d| d.plugin.name.clone()).collect()
    }

    /// Typing keeps the actions and lists what is found under them; Return takes the first, which
    /// goes in the place of the card's effect.
    #[test]
    fn return_puts_the_first_effect_found_in_the_place_of_the_card() {
        let (mut c, ids) = controller(TrackKind::Audio, &["delay", "compressor"]);
        c.device_swap_menu(ids[1], 0.0, 0.0);
        let actions = ["Remove", "Copy", "Paste", "Create chain", "Add to favorites"];
        assert!(labels(&c.devices.menu.as_ref().unwrap().rows).starts_with(&actions));
        c.device_menu_search("rev");
        let rows = &c.devices.menu.as_ref().unwrap().rows;
        assert_eq!(labels(&rows[..6]), [&actions[..], &["Reverb"]].concat());
        assert!(!labels(rows).contains(&"Modulators"));
        c.device_menu_accept();
        assert_eq!(names(&c), ["Delay", "Reverb"]);
        assert!(c.devices.menu.is_none());
        c.device_swap_menu(ids[0], 0.0, 0.0);
        c.device_menu_search("no such thing");
        c.device_menu_accept();
        assert_eq!(names(&c), ["Delay", "Reverb"]);
    }

    /// A folder opens beside its list and closes what was open there; another row closes it.
    #[test]
    fn folders_open_beside_the_menu_one_at_a_time() {
        let (mut c, ids) = controller(TrackKind::Audio, &["delay"]);
        c.device_swap_menu(ids[0], 0.0, 0.0);
        let open = |c: &Controller| c.devices.menu.as_ref().unwrap().device.as_ref().unwrap().sides.len();
        pick_row(&mut c, "Chains");
        assert_eq!(open(&c), 1);
        let folder = c.devices.menu.as_ref().unwrap().device.as_ref().unwrap().sides[0].rows[1].0.clone();
        pick_row(&mut c, &folder);
        assert_eq!(open(&c), 2);
        pick_row(&mut c, "Built-in");
        assert_eq!(open(&c), 1);
        let side = &c.devices.menu.as_ref().unwrap().device.as_ref().unwrap().sides[0].rows;
        assert!(side.iter().any(|r| r.0 == "Delay" && r.1 == "✓"), "{side:?}");
        c.device_menu_hover(0, 0, 0.0);
        assert_eq!(open(&c), 0);
    }

    /// Paste in the menu of a "+" puts the copies at that slot, also in front of all the others.
    #[test]
    fn paste_goes_in_at_the_slot() {
        let (mut c, ids) = controller(TrackKind::Audio, &["delay", "compressor"]);
        c.device_swap_menu(ids[1], 0.0, 0.0);
        pick_row(&mut c, "Copy");
        let at = InsertAt { track: c.selected_track.unwrap(), index: 0, chain: None, replaces: None, mixer: false };
        c.open_effect_menu(at, None, (0.0, 0.0));
        pick_row(&mut c, "Paste");
        assert_eq!(names(&c), ["Compressor", "Delay", "Compressor"]);
    }

    /// The instrument menu finds instruments only.
    #[test]
    fn the_instrument_menu_lists_instruments() {
        let (mut c, _) = controller(TrackKind::Instrument, &[]);
        c.open_inst_menu(0.0, 0.0);
        pick_row(&mut c, "Built-in");
        c.device_menu_search("drum rack");
        c.device_menu_accept();
        let t = c.project().track(c.selected_track.unwrap()).unwrap();
        assert_eq!(t.instrument_plugin.as_ref().map(|d| d.plugin.name.as_str()), Some("Drum Rack"));
        c.open_inst_menu(0.0, 0.0);
        c.device_menu_search("compressor");
        assert!(!labels(&c.devices.menu.as_ref().unwrap().rows).contains(&"Compressor"));
    }
}
