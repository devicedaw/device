//! Track header menu (right-click a track header): Open instrument, Rename, Duplicate track, Duplicate with clips,
//! Bounce track in place, Show automation, Group track, Delete track, the add-track rows (Audio,
//! Instrument, Sampler, Drum and Return track, inserted below the track) and Color; the Add track
//! menu with the same add-track rows; and dragging a track header up or down to reorder the tracks,
//! into a group or out of one.

use crate::Studio;
use crate::controller::{BottomTab, Controller, MenuAction, slint_color, track_color, track_palette_len};
use crate::groups::{DropSpot, drop_spot};
use crate::track_select::outermost;
use dstudio_core::{ColorIndex, Command, PluginFormat, TrackId, TrackKind};

/// Pointer travel (px) before a press on a track header becomes a reorder drag.
const DRAG_START: f32 = 4.0;
/// Window y of the top of the track header list (the timeline panel at 78.2, rows from 66.5; ui/app.slint).
const LIST_TOP: f32 = 78.2 + 66.5;

/// A press on a track header that may become a reorder drag.
#[derive(Debug, Clone, Copy)]
pub struct TrackDrag {
    pub track: TrackId,
    start_y: f32,
    /// Past [DRAG_START]: the drop line shows at `spot`.
    pub active: bool,
    /// Where the track would land; None where it already is.
    pub spot: Option<DropSpot>,
}

impl Controller {
    /// The track header menu's rows for track `id`, in order (also the end of the empty-lane menu).
    pub(crate) fn track_menu_items(&self, id: TrackId) -> Vec<(MenuAction, bool)> {
        let Some(t) = self.project().track(id) else { return Vec::new() };
        let (is_return, is_bus, is_group) = (t.is_return(), t.is_bus(), t.is_group());
        let p = self.project();
        let buses = p.tracks.iter().filter(|t| t.is_bus()).count();
        let copied = p.track_copies(&outermost(p, &self.tracks_with(id)), false).iter().filter(|t| t.is_bus()).count();
        let can_copy = buses + copied <= dstudio_core::MAX_RETURNS;
        // Always offered on audio and instrument tracks; it says why when there is nothing to bounce.
        let can_bounce = !is_bus;
        use MenuAction::*;
        let mut items = Vec::new();
        if t.kind == TrackKind::Instrument {
            items.push((OpenInstrument, true));
        }
        items.extend([(TrackRename, true), (TrackDuplicate, can_copy), (TrackDuplicateClips, true)]);
        if !is_bus {
            items.push((TrackBounce, can_bounce));
        }
        items.push((TrackAutomation, true));
        if !is_return {
            items.push((TrackGroup, true));
        }
        if is_group {
            items.push((TrackUngroup, true));
        }
        if !is_bus {
            items.push((TrackCopyEffects, true));
            if !self.effects_clipboard.is_empty() {
                items.push((TrackPasteEffects, true));
            }
        }
        items.push((TrackDelete, true));
        items.extend(Self::add_track_items());
        items
    }

    /// Select instrument track `id` and open its instrument: its plugin's window, or for a
    /// built-in one its card in the Devices view.
    pub fn open_instrument(&mut self, id: TrackId) {
        let Some(t) = self.project().track(id).filter(|t| t.kind == TrackKind::Instrument) else { return };
        let plugin = t.instrument_plugin.as_ref().filter(|d| d.plugin.format != PluginFormat::Builtin).map(|d| d.id);
        self.select_track(id);
        match plugin {
            Some(d) if self.engine.plugin_editor_is_open(d) => {}
            Some(d) => self.device_edit(d),
            None => {
                self.select_clip(None);
                self.set_bottom_tab(BottomTab::Devices);
                if self.bottom_collapsed() {
                    self.toggle_bottom_collapse();
                }
            }
        }
        self.ui_dirty = true;
    }

    /// The add-track rows: Audio, Instrument, Sampler, Drum and Return track.
    pub(crate) fn add_track_items() -> [(MenuAction, bool); 5] {
        use MenuAction::*;
        [(AddAudioTrack, true), (AddInstrumentTrack, true), (AddSamplerTrack, true), (AddDrumTrack, true), (AddReturnTrack, true)]
    }

    /// Right press on a track header at window (wx, wy).
    pub fn open_track_menu(&mut self, id: TrackId, wx: f32, wy: f32) {
        if self.project().track(id).is_none() {
            return;
        }
        // Over one of several selected tracks the menu is for all of them.
        if !self.is_track_selected(id) {
            self.select_track(id);
        }
        let items = self.track_menu_items(id);
        let win = self.devices.win;
        self.open_menu(items, wx, wy, win);
        self.menu.track = Some(id);
    }

    /// An add-track row: the new track goes right below `below` (the clicked track), or at the end
    /// of the ordinary tracks; a return track always joins the returns. The new track is selected.
    pub fn add_track_action(&mut self, action: MenuAction, below: Option<TrackId>) {
        let at = below.and_then(|t| self.project().track_index(t)).map(|i| i + 1).filter(|&i| i <= self.project().ordinary_track_count());
        match action {
            MenuAction::AddAudioTrack => {
                self.add_audio_track_at(at);
            }
            MenuAction::AddInstrumentTrack => {
                self.add_instrument_track_at(at, None);
            }
            MenuAction::AddSamplerTrack => {
                self.add_instrument_track_at(at, dstudio_core::builtin::find("sampler-steam"));
            }
            MenuAction::AddDrumTrack => {
                self.add_instrument_track_at(at, dstudio_core::builtin::find("drum-rack"));
            }
            MenuAction::AddReturnTrack => {
                self.add_return_track(true);
            }
            _ => {}
        }
    }

    /// Copies of the copied effects at the end of `track`'s chain, with fresh ids (chain members
    /// keep their head, macro and LFO links their targets among the copies). One undo step.
    pub fn paste_effects(&mut self, track: TrackId) {
        let src = self.effects_clipboard.clone();
        if src.is_empty() || self.project().track(track).is_none_or(|t| t.is_bus()) {
            return;
        }
        let first = self.project().next_id;
        let map: std::collections::HashMap<dstudio_core::DeviceId, dstudio_core::DeviceId> =
            src.iter().enumerate().map(|(i, d)| (d.id, dstudio_core::DeviceId(first + i as u64))).collect();
        let commands = src
            .iter()
            .map(|d| {
                let mut d = d.clone();
                d.id = map[&d.id];
                d.chain = d.chain.and_then(|c| map.get(&c).copied());
                d.links.retain_mut(|l| match map.get(&l.target) {
                    Some(t) => {
                        l.target = *t;
                        true
                    }
                    None => false,
                });
                Command::AddDevice { track, index: None, device: d }
            })
            .collect();
        let label = if src.len() == 1 { "Paste Effect" } else { "Paste Effects" };
        self.execute(Command::Batch { label: label.into(), commands });
    }

    /// A new audio track at index `at` (the end of the ordinary tracks when None), selected.
    pub fn add_audio_track_at(&mut self, at: Option<usize>) -> Option<TrackId> {
        let id = TrackId(self.project().next_id);
        let track =
            dstudio_core::Track::new(id, dstudio_core::TrackKind::Audio, "Audio", crate::controller::next_track_color(self.project()));
        if self.execute(Command::AddTrack { index: at, track }) {
            self.select_track(id);
            return Some(id);
        }
        None
    }

    /// A new instrument track at index `at` playing `instrument` (a built-in: the Sampler or the
    /// Drum Rack), or the default instrument when None; named after its instrument. One undo step.
    pub fn add_instrument_track_at(
        &mut self,
        at: Option<usize>,
        instrument: Option<&'static dstudio_core::builtin::DeviceDef>,
    ) -> Option<TrackId> {
        let id = TrackId(self.project().next_id);
        let (mut commands, fallback) = match instrument {
            Some(def) => {
                let track = dstudio_core::Track::new(
                    id,
                    dstudio_core::TrackKind::Instrument,
                    def.name,
                    crate::controller::next_track_color(self.project()),
                );
                let cmds = vec![
                    Command::AddTrack { index: None, track },
                    Command::SetInstrumentPlugin { track: id, device: Some(def.instantiate()) },
                ];
                (cmds, None)
            }
            None => self.new_instrument_track(id),
        };
        if let Some(Command::AddTrack { index, .. }) = commands.first_mut() {
            *index = at;
        }
        let label = match instrument {
            Some(def) => format!("Add {} Track", def.name),
            None => "Add Instrument Track".into(),
        };
        if !self.execute(Command::Batch { label, commands }) {
            return None;
        }
        if let Some(why) = fallback {
            self.set_status(why, 5);
        }
        self.select_track(id);
        Some(id)
    }

    pub fn track_menu_activate(&mut self, id: TrackId, action: MenuAction) {
        self.menu_close();
        match action {
            MenuAction::TrackRename => {
                self.selected_track = Some(id);
                self.open_rename_field();
            }
            MenuAction::TrackDuplicate => self.duplicate_tracks(id, false),
            MenuAction::TrackDuplicateClips => self.duplicate_tracks(id, true),
            MenuAction::TrackGroup => {
                self.group_tracks(&self.tracks_with(id));
            }
            MenuAction::TrackUngroup => {
                self.ungroup(id);
            }
            MenuAction::TrackDelete => {
                self.select_clip(None);
                self.selected_section = None;
                self.delete_tracks();
            }
            MenuAction::OpenInstrument => self.open_instrument(id),
            MenuAction::TrackBounce => self.bounce_track_in_place(id),
            MenuAction::TrackCopyEffects => {
                self.effects_clipboard = self.project().track(id).map(|t| t.devices.clone()).unwrap_or_default();
                let n = self.effects_clipboard.len();
                self.set_status(format!("Copied {n} effect{}", if n == 1 { "" } else { "s" }), 3);
            }
            MenuAction::TrackPasteEffects => self.paste_effects(id),
            MenuAction::TrackAutomation => self.auto_toggle_shown(),
            a @ (MenuAction::AddAudioTrack
            | MenuAction::AddInstrumentTrack
            | MenuAction::AddSamplerTrack
            | MenuAction::AddDrumTrack
            | MenuAction::AddReturnTrack) => self.add_track_action(a, Some(id)),
            _ => {}
        }
    }

    /// Copy track `id` and those it is selected with (devices, automation, sends and mix settings;
    /// their clips too with `with_clips`), each into a new track right below it, and select the
    /// copies. A group's copy comes with copies of its tracks, below the group's own. One undo
    /// step.
    pub fn duplicate_tracks(&mut self, id: TrackId, with_clips: bool) {
        let p = self.project();
        let ids = outermost(p, &self.tracks_with(id));
        let copies = p.track_copies(&ids, with_clips);
        // The originals and what is inside them, as `track_copies` lists them.
        let mut left = copies.into_iter();
        let mut new = Vec::new();
        let mut commands = Vec::new();
        let mut added = 0;
        for &id in &ids {
            let at = p.group_end(id);
            let copy: Vec<_> = left.by_ref().take(1 + p.group_contents(id).count()).collect();
            new.extend(copy.first().map(|t| t.id));
            for (i, track) in copy.into_iter().enumerate() {
                commands.push(Command::AddTrack { index: Some(at + added + i), track });
            }
            added = commands.len();
        }
        let Some(&lead) = new.first() else { return };
        let label = if with_clips { "Duplicate Track with Clips" } else { "Duplicate Track" };
        if self.execute(Command::Batch { label: label.into(), commands }) {
            self.select_tracks(lead, new);
        }
    }

    /// The colour grid under the track menu: each palette colour in grid order, the track's own
    /// marked (`controller::TRACK_COLOR_GRID`).
    pub fn track_swatches(&self, track: TrackId) -> Vec<crate::MenuSwatch> {
        let cur = self.project().track(track).map(|t| t.color.0 as usize % track_palette_len());
        crate::controller::TRACK_COLOR_GRID
            .iter()
            .map(|&i| crate::MenuSwatch { color: slint_color(track_color(ColorIndex(i))), selected: cur == Some(i as usize) })
            .collect()
    }

    /// A swatch of the grid (position `cell`) picked for `track`: its colour, one undo step.
    pub fn track_swatch_pick(&mut self, track: TrackId, cell: usize) {
        self.menu_close();
        let Some(&i) = crate::controller::TRACK_COLOR_GRID.get(cell) else { return };
        self.set_track_colors(track, ColorIndex(i));
    }

    /// Track header press (window y): phase 0 press, 1 move, 2 release, 3 cancel. A press
    /// that travels [DRAG_START] becomes a drag that shows a drop line between two rows
    /// (ordinary tracks, or the returns), indented as the track would be there; release moves the
    /// track, and into or out of a group.
    pub fn track_drag(&mut self, id: TrackId, phase: i32, y: f32) {
        match phase {
            0 => {
                // Pinned return rows don't scroll with the list; they keep their order.
                let pinned = self.project().track_index(id).is_none_or(|i| self.view.is_pinned(i));
                self.track_drag = (!pinned).then_some(TrackDrag { track: id, start_y: y, active: false, spot: None });
            }
            1 => {
                let Some(mut d) = self.track_drag else { return };
                if !d.active && (y - d.start_y).abs() < DRAG_START {
                    return;
                }
                d.active = true;
                d.spot = self.track_spot(d.track, y);
                self.track_drag = Some(d);
                self.ui_dirty = true;
            }
            2 => {
                let Some(d) = self.track_drag.take() else { return };
                self.ui_dirty |= d.active;
                if let Some(at) = d.spot.filter(|_| d.active) {
                    self.drop_track(d.track, at.gap, at.group);
                }
            }
            _ => {
                self.ui_dirty |= self.track_drag.take().is_some_and(|d| d.active);
            }
        }
    }

    /// Where `track` lands when it is let go at window y (src/groups.rs).
    fn track_spot(&self, track: TrackId, y: f32) -> Option<DropSpot> {
        let row = |i: usize| (self.view.track_offset(i), if self.view.is_pinned(i) { 0.0 } else { self.view.track_span(i) });
        drop_spot(self.project(), track, &self.tracks_with(track), y - LIST_TOP + self.view.scroll_y as f32, row, |g| {
            self.collapsed.contains(&g)
        })
    }

    /// Drop line for the header list (content y, and how many groups deep), while a reorder drag
    /// is on.
    pub fn push_track_drag(&self, s: &Studio) {
        let spot = self.track_drag.filter(|d| d.active).and_then(|d| d.spot);
        s.set_track_drop_on(spot.is_some());
        if let Some(at) = spot {
            let depth = at.group.and_then(|g| self.project().track(g)).map_or(0, |g| 1 + self.project().groups_around(g).count());
            s.set_track_drop_y(at.line);
            s.set_track_drop_depth(depth as i32);
        }
    }
}
