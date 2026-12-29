//! Track header menu (right-click a track header): Open instrument, Insert empty MIDI clip, Rename, Duplicate
//! track, Duplicate with clips, Bounce track in place, Reset track height, Reset all track heights,
//! Show automation, Group track, Copy effects, Delete track, the add-track rows (Audio,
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

/// What a track menu for `n` tracks calls row `a`: "Delete 2 tracks".
pub(crate) fn several_tracks_label(a: MenuAction, n: usize) -> String {
    match a {
        MenuAction::TrackDuplicate => format!("Duplicate {n} tracks"),
        MenuAction::TrackDuplicateClips => format!("Duplicate {n} tracks with clips"),
        MenuAction::TrackHeightReset => format!("Reset {n} track heights"),
        MenuAction::TrackGroup => format!("Group {n} tracks"),
        MenuAction::TrackDelete => format!("Delete {n} tracks"),
        _ => a.label().to_string(),
    }
}

impl Controller {
    /// The track header menu's rows for track `id`, in order (also in the empty-lane menu). For
    /// several selected tracks it has the rows that act on all of them.
    pub(crate) fn track_menu_items(&self, id: TrackId) -> Vec<(MenuAction, bool)> {
        let Some(t) = self.project().track(id) else { return Vec::new() };
        let (is_return, is_bus, is_group) = (t.is_return(), t.is_bus(), t.is_group());
        let one = self.tracks_with(id).len() == 1;
        let p = self.project();
        let buses = p.tracks.iter().filter(|t| t.is_bus()).count();
        let copied = p.track_copies(&outermost(p, &self.tracks_with(id)), false).iter().filter(|t| t.is_bus()).count();
        let can_copy = buses + copied <= dstudio_core::MAX_RETURNS;
        // Always offered on audio and instrument tracks; it says why when there is nothing to bounce.
        let can_bounce = !is_bus;
        use MenuAction::*;
        let mut items = Vec::new();
        if one && t.kind == TrackKind::Instrument {
            items.extend([(OpenInstrument, true), (InsertMidiClip, true)]);
        }
        items.extend([(TrackRename, true), (TrackDuplicate, can_copy), (TrackDuplicateClips, true)]);
        if one && !is_bus {
            items.push((TrackBounce, can_bounce));
        }
        // The return rows at the bottom keep their height.
        if !is_return {
            items.push((TrackHeightReset, true));
        }
        items.push((TrackHeightsReset, true));
        items.push((TrackAutomation, true));
        if !is_return {
            items.push((TrackGroup, true));
        }
        if is_group {
            items.push((TrackUngroup, true));
        }
        if one && !is_bus {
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

    /// A new audio track at index `at` (the end of the ordinary tracks when None), selected.
    pub fn add_audio_track_at(&mut self, at: Option<usize>) -> Option<TrackId> {
        let id = TrackId(self.project().next_id);
        let track =
            dstudio_core::Track::new(id, dstudio_core::TrackKind::Audio, "Audio", crate::controller::next_track_color(self.project()));
        if self.execute(Command::AddTrack { index: at, track }) {
            self.show_new_track(id);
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
        self.show_new_track(id);
        Some(id)
    }

    /// Select a track that was just added, with its row in view.
    fn show_new_track(&mut self, id: TrackId) {
        self.select_track(id);
        self.auto_sync_view(); // its row counts from now on
        self.reveal_track(id);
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
            MenuAction::InsertMidiClip => {
                self.insert_and_open_midi_clip();
            }
            MenuAction::TrackHeightReset => self.reset_track_heights(&self.tracks_with(id)),
            MenuAction::TrackHeightsReset => {
                let all: Vec<_> = self.project().tracks.iter().map(|t| t.id).collect();
                self.reset_track_heights(&all);
            }
            MenuAction::TrackBounce => self.bounce_track_in_place(id),
            MenuAction::TrackCopyEffects => {
                let devices = self.project().track(id).map(|t| t.devices.clone()).unwrap_or_default();
                self.effects_copied(devices);
            }
            MenuAction::TrackPasteEffects => self.paste_effects(Some(id)),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_track_scrolls_into_view() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        c.lanes_size = (800.0, 330.0);
        for _ in 0..4 {
            let id = c.add_instrument_track_at(None, None).unwrap();
            let i = c.project().track_index(id).unwrap();
            let bottom = c.view.track_top(i) + c.view.pitch(i);
            assert!(bottom <= c.view.pinned_top() + 0.5, "track {i} ends at {bottom}");
        }
        // One added at the top scrolls back up.
        let id = c.add_audio_track_at(Some(0)).unwrap();
        assert_eq!((c.project().track_index(id), c.view.scroll_y), (Some(0), 0.0));
    }

    /// For several tracks the menu has only what acts on all of them, and says how many.
    #[test]
    fn the_menu_counts_several_tracks_and_resets_their_heights() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        let t: Vec<_> = (0..3).map(|_| c.add_instrument_track_at(None, None).unwrap()).collect();
        for &id in &t {
            c.doc.set_track_height(id, 2.0).unwrap();
        }
        c.doc.set_track_slim(t[1], true).unwrap();

        c.track_click(t[0], false, false);
        c.track_click(t[1], false, true);
        c.open_track_menu(t[1], 100.0, 100.0);
        let labels: Vec<String> = c.menu.items.iter().map(|&(a, _)| c.menu_label(a)).collect();
        assert_eq!(
            labels[..8],
            [
                "Rename…",
                "Duplicate 2 tracks",
                "Duplicate 2 tracks with clips",
                "Reset 2 track heights",
                "Reset all track heights",
                "Show automation",
                "Group 2 tracks",
                "Delete 2 tracks"
            ]
        );
        let heights =
            |c: &Controller| -> Vec<(f32, bool)> { t.iter().filter_map(|&id| c.project().track(id)).map(|t| (t.height, t.slim)).collect() };
        c.menu_activate(3);
        assert_eq!(heights(&c), [(1.0, false), (1.0, false), (2.0, false)]);

        c.open_track_menu(t[2], 100.0, 100.0);
        assert_eq!(c.menu.items[1].0, MenuAction::InsertMidiClip, "one track: its own rows too");
        let all = c.menu.items.iter().position(|r| r.0 == MenuAction::TrackHeightsReset).unwrap();
        c.menu_activate(all);
        assert_eq!(heights(&c), [(1.0, false); 3]);
        assert_eq!(c.doc.undo_label(), Some("Add Instrument Track"), "no undo step");
    }
}
