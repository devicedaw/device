//! The "Add device" panel at the end of the device chain (spec 049): a list to drill into
//! (built-in effects by category, plugins by vendor, chains by folder) with a search over the page
//! that is open. While the chain is wider than the panel it folds to a strip at the right edge.

use dstudio_core::builtin;
use dstudio_core::{PluginFormat, PluginKind, TrackKind};

use crate::controller::Controller;
use crate::devices::{ADD_W, CHAIN_AREA_X, Item, ScanState, format_badge};
use crate::ui_helpers::sync_model;
use crate::{AddRow, Studio};

/// Row heights: a folder's row is a little taller than a row to add.
const ROW_H: f32 = 22.0;
const FOLDER_H: f32 = 23.8;
/// The list's room under the search field.
const LIST_H: f32 = 204.0;
/// Space between the panel, when it stands over the cards, and the right edge.
const MARGIN: f32 = 12.0;

/// A page of the list, opened from the top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    BuiltIn,
    Plugins(PluginFormat),
    Chains,
    Modulators,
    MidiEffects,
}

impl Page {
    pub(super) const ALL: [Page; 7] = [
        Page::BuiltIn,
        Page::Plugins(PluginFormat::AudioUnit),
        Page::Plugins(PluginFormat::Vst3),
        Page::Plugins(PluginFormat::Clap),
        Page::Chains,
        Page::Modulators,
        Page::MidiEffects,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Page::BuiltIn => "Built-in",
            Page::Plugins(PluginFormat::AudioUnit) => "Audio Units",
            Page::Plugins(PluginFormat::Vst3) => "VST3",
            Page::Plugins(_) => "CLAP",
            Page::Chains => "Chains",
            Page::Modulators => builtin::MODULATOR_CATEGORY,
            Page::MidiEffects => "MIDI Effects",
        }
    }

    /// Whether `item` is listed on this page.
    pub(super) fn holds(self, item: &Item) -> bool {
        match (self, item) {
            (Page::BuiltIn, Item::Builtin(d)) => d.kind == PluginKind::Effect && !d.is_note_effect() && !d.is_modulator(),
            (Page::Plugins(f), Item::Plugin(p)) => p.format == f,
            (Page::Chains, Item::Chain(_)) => true,
            (Page::Modulators, item) => item.is_modulator(),
            (Page::MidiEffects, item) => item.is_note_effect(),
            _ => false,
        }
    }
}

/// What a row does.
#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Page(Page),
    Folder(String),
    Add(Item),
    Note,
}

/// The panel's state.
#[derive(Debug, Default)]
pub struct AddPanel {
    pub page: Option<Page>,
    /// The open folder of the page; one at a time.
    pub folder: Option<String>,
    pub search: String,
    pub scroll: f32,
    /// The strip was clicked: the whole panel stands over the cards.
    pub shown: bool,
    pub rows: Vec<Row>,
    content_h: f32,
}

/// Folder of an item on its page; none where the page is a plain list.
pub(super) fn folder_of(item: &Item) -> Option<String> {
    match item {
        Item::Builtin(d) if d.is_note_effect() || d.is_modulator() => None,
        Item::Builtin(d) => Some(d.category.to_string()),
        Item::Plugin(p) if p.vendor.is_empty() => Some("Unknown vendor".to_string()),
        Item::Plugin(p) => Some(p.vendor.clone()),
        _ => None,
    }
}

/// The right column of a search result: where it is from.
pub(super) fn source(item: &Item) -> &'static str {
    match item {
        Item::Plugin(p) => format_badge(p.format),
        Item::Chain(_) => Page::Chains.title(),
        item if item.is_modulator() => Page::Modulators.title(),
        item if item.is_note_effect() => Page::MidiEffects.title(),
        _ => Page::BuiltIn.title(),
    }
}

impl Controller {
    /// Everything the selected track can take, in list order, matching `search`.
    fn add_panel_items(&self, search: &str) -> Vec<Item> {
        let mut items = self.offered(None, search);
        let words = search.trim().to_lowercase();
        let lib = &self.devices.chains;
        for folder in lib.folders() {
            let fits = |name: &str| words.is_empty() || name.to_lowercase().contains(&words) || folder.to_lowercase().contains(&words);
            items.extend(lib.in_folder(folder).into_iter().filter(|c| fits(&c.name)).map(Item::Chain));
        }
        items
    }

    /// What `search` finds among the devices that `keep` lets through. Names that begin with the
    /// text come first.
    pub(super) fn add_panel_found(&self, search: &str, keep: impl Fn(&Item) -> bool) -> Vec<Item> {
        let mut found: Vec<Item> = self.add_panel_items(search).into_iter().filter(keep).collect();
        let words = search.trim().to_lowercase();
        found.sort_by_key(|i| {
            let name = i.name().to_lowercase();
            (!name.starts_with(&words), name)
        });
        found
    }

    /// The one row of a page of plugins that lists none.
    pub(super) fn empty_page_note(&self, page: Page) -> String {
        match &self.devices.catalog.state {
            ScanState::Scanning => "Scanning plugins…".to_string(),
            ScanState::Failed(_) => "Plugin scan unavailable".to_string(),
            _ => format!("No {} plugins found", page.title()),
        }
    }

    fn on_instrument_track(&self) -> bool {
        self.selected_track.and_then(|t| self.project().track(t)).is_some_and(|t| t.kind == TrackKind::Instrument)
    }

    /// (row, label, right column, in an open folder) of the page that is open.
    fn add_panel_rows(&self) -> Vec<(Row, String, String, bool)> {
        let ui = &self.devices.add;
        let line = |row: Row, label: &str| (row, label.to_string(), String::new(), false);
        let search = ui.search.trim();
        if !search.is_empty() {
            let found = self.add_panel_found(search, |i| ui.page.is_none_or(|page| page.holds(i)));
            if found.is_empty() {
                return vec![line(Row::Note, "No devices match")];
            }
            return found.into_iter().map(|i| (Row::Add(i.clone()), i.name().to_string(), source(&i).to_string(), false)).collect();
        }
        let Some(page) = ui.page else {
            let offered = |p: &&Page| **p != Page::MidiEffects || self.on_instrument_track();
            return Page::ALL.iter().filter(offered).map(|p| line(Row::Page(*p), p.title())).collect();
        };
        let lib = &self.devices.chains;
        let folders: Vec<(String, Vec<Item>)> = if page == Page::Chains {
            lib.folders().into_iter().map(|f| (f.to_string(), lib.in_folder(f).into_iter().map(Item::Chain).collect())).collect()
        } else {
            let mut items: Vec<Item> = self.offered(None, "").into_iter().filter(|i| page.holds(i)).collect();
            if page == Page::BuiltIn {
                items.sort_by_key(|i| {
                    (builtin::EFFECT_CATEGORIES.iter().position(|c| Some(*c) == folder_of(i).as_deref()), i.name().to_string())
                });
            } else if matches!(page, Page::Plugins(_)) {
                items.sort_by_key(|i| (folder_of(i).unwrap_or_default().to_lowercase(), i.name().to_lowercase()));
            }
            if items.iter().all(|i| folder_of(i).is_none()) {
                if items.is_empty() {
                    return vec![line(Row::Note, &self.empty_page_note(page))];
                }
                return items.into_iter().map(|i| (Row::Add(i.clone()), i.name().to_string(), String::new(), false)).collect();
            }
            items
                .chunk_by(|a, b| folder_of(a) == folder_of(b))
                .map(|list| (folder_of(&list[0]).unwrap_or_default(), list.to_vec()))
                .collect()
        };
        let mut rows = Vec::new();
        for (name, items) in folders {
            rows.push(line(Row::Folder(name.clone()), &name));
            if ui.folder.as_deref() == Some(name.as_str()) {
                rows.extend(items.into_iter().map(|i| (Row::Add(i.clone()), i.name().to_string(), String::new(), true)));
            }
        }
        rows
    }

    pub fn add_panel_search(&mut self, text: &str) {
        self.devices.add.search = text.to_string();
        self.devices.add.scroll = 0.0;
        self.ui_dirty = true;
    }

    pub fn add_panel_click(&mut self, i: usize) {
        let Some(row) = self.devices.add.rows.get(i).cloned() else { return };
        self.ui_dirty = true;
        let ui = &mut self.devices.add;
        match row {
            Row::Page(page) => {
                // The page keeps the folder that was open on it.
                if ui.page != Some(page) {
                    ui.scroll = 0.0;
                }
                ui.page = Some(page);
            }
            Row::Folder(name) => ui.folder = Some(name).filter(|n| ui.folder.as_ref() != Some(n)),
            Row::Add(item) => match self.selected_track {
                Some(t) => {
                    self.add_item_to_track(&item, t, None);
                }
                None => self.set_status("Select a track first", 3),
            },
            Row::Note => {}
        }
    }

    /// The header's back arrow.
    pub fn add_panel_back(&mut self) {
        self.devices.add.page = None;
        self.add_panel_search("");
    }

    /// The Chains page's "+": an empty chain at the end of the track.
    pub fn add_panel_new_chain(&mut self) {
        let Some(t) = self.selected_track else { return };
        self.add_item_to_track(&Item::Builtin(&builtin::rack::RACK), t, None);
    }

    pub fn add_panel_scroll(&mut self, dy: f32) {
        let ui = &mut self.devices.add;
        ui.scroll = (ui.scroll - dy).clamp(0.0, (ui.content_h - LIST_H).max(0.0));
        self.ui_dirty = true;
    }

    /// The strip opens the panel over the cards; a click beside it folds it again.
    pub fn add_panel_show(&mut self, shown: bool) {
        self.devices.add.shown = shown;
        self.ui_dirty = true;
    }

    /// `x` is where the panel stands after the last card, scroll included.
    pub(crate) fn push_add_panel(&mut self, s: &Studio, x: f32) {
        let folds = x + ADD_W > CHAIN_AREA_X + self.chain_view_w();
        if !folds {
            self.devices.add.shown = false;
        }
        s.set_add_device_x(x);
        s.set_add_strip(folds && !self.devices.add.shown);
        s.set_add_over(self.devices.add.shown);
        s.set_add_over_x(CHAIN_AREA_X + self.chain_view_w() - MARGIN - ADD_W);

        let rows = self.add_panel_rows();
        let ui = &mut self.devices.add;
        let mut y = 0.0;
        let view: Vec<AddRow> = rows
            .iter()
            .map(|(row, label, right, inside)| {
                let folder = matches!(row, Row::Folder(_));
                let h = if folder { FOLDER_H } else { ROW_H };
                y += h;
                AddRow {
                    y: y - h,
                    h,
                    label: label.into(),
                    right: right.into(),
                    page: matches!(row, Row::Page(_)),
                    folder,
                    open: matches!(row, Row::Folder(f) if ui.folder.as_ref() == Some(f)),
                    inside: *inside,
                    enabled: *row != Row::Note,
                }
            })
            .collect();
        ui.content_h = y;
        ui.scroll = ui.scroll.clamp(0.0, (y - LIST_H).max(0.0));
        ui.rows = rows.into_iter().map(|r| r.0).collect();
        s.set_add_title(ui.page.map_or("Add device", Page::title).into());
        s.set_add_back(ui.page.is_some());
        s.set_add_new_chain(ui.page == Some(Page::Chains));
        s.set_add_hint(ui.page.map_or("Search devices".to_string(), |p| format!("Search {}", p.title())).into());
        s.set_add_scroll(ui.scroll);
        s.set_add_content_h(y);
        if s.get_add_search().as_str() != ui.search {
            s.set_add_search(ui.search.clone().into());
        }
        sync_model(&self.add_rows_model, view);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(c: &mut Controller) -> Vec<String> {
        let rows = c.add_panel_rows();
        c.devices.add.rows = rows.iter().map(|r| r.0.clone()).collect();
        rows.into_iter().map(|r| r.1).collect()
    }

    fn click(c: &mut Controller, label: &str) {
        let i = labels(c).iter().position(|l| l == label).unwrap_or_else(|| panic!("no row {label}"));
        c.add_panel_click(i);
    }

    #[test]
    fn pages_open_one_folder_at_a_time_and_stay_open_after_an_add() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        let track = |c: &Controller, kind| c.project().tracks.iter().find(|t| t.kind == kind).unwrap().id;
        let audio = track(&c, TrackKind::Audio);
        c.select_track(audio);
        assert!(!labels(&mut c).contains(&"MIDI Effects".to_string()), "an audio track has no notes to change");
        click(&mut c, "Built-in");
        assert_eq!(labels(&mut c), builtin::EFFECT_CATEGORIES);
        click(&mut c, "Dynamics");
        click(&mut c, "Restoration");
        let open = labels(&mut c);
        assert_eq!(open.len(), builtin::EFFECT_CATEGORIES.len() + 4, "Dynamics closed again: {open:?}");
        click(&mut c, "De-Esser");
        assert_eq!(c.project().track(audio).unwrap().devices[0].plugin.id, "deesser");
        assert_eq!(labels(&mut c), open);

        // The search covers the open page; from the top it finds chains and modulators too.
        c.add_panel_search("lfo");
        assert_eq!(labels(&mut c), ["No devices match"]);
        c.add_panel_back();
        c.add_panel_search("e");
        let found = labels(&mut c);
        let first = found.iter().take_while(|l| l.starts_with('E')).count();
        assert!(found[..first].contains(&"Echo".to_string()) && found[..first].contains(&"Envelope Follower".to_string()), "{found:?}");
        assert!(found[first..].contains(&"Compressor".to_string()) && !found[first..].iter().any(|l| l.starts_with('E')), "{found:?}");
        c.add_panel_search("");
        let instrument = track(&c, TrackKind::Instrument);
        c.select_track(instrument);
        click(&mut c, "MIDI Effects");
        assert_eq!(labels(&mut c), ["Arpeggiator", "Follow"]);
    }
}
