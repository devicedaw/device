//! Settings › Shortcuts: every keyboard shortcut, grouped by section, with its keys and the
//! context it works in. Click a row's keys to record new ones (Escape cancels), × leaves the
//! action unmapped, Reset to defaults drops every change. Changes apply at once and are saved
//! with the app preferences (`Preferences::shortcuts`), never in a project.

use crate::controller::Controller;
use crate::settings::{Choice, Field};
use crate::shortcut_presets::PRESETS;
use crate::{KeyHints, ShortcutKey, ShortcutRow, Studio};
use dstudio_core::keymap::{Chord, Condition, Keymap};
use slint::{ModelRc, SharedString, VecModel};

/// Settings sidebar index of the page.
pub const SHORTCUTS_PAGE: usize = 4;

/// Row heights in the list (design units): a section header block (its bar plus the gaps
/// around it) and an action row.
pub const HEADER_H: f32 = 34.0;
pub const ROW_H: f32 = 27.2;

/// The page's sections in order, each with its actions (keymap id, label). Only actions
/// the app runs are listed; `view.escape` (closes menus and dialogs) is not rebindable.
pub const SECTIONS: &[(&str, &[(&str, &str)])] = &[
    (
        "Transport",
        &[
            ("transport.play_pause", "Play / pause"),
            ("transport.stop_return", "Stop and return to start"),
            ("transport.record", "Start / stop recording"),
            ("transport.loop_selection", "Loop selection"),
            ("transport.loop_toggle", "Loop on / off"),
            ("transport.metronome", "Metronome on / off"),
            ("transport.tap_tempo", "Tap tempo"),
        ],
    ),
    (
        "Editing",
        &[
            ("edit.undo", "Undo last action"),
            ("edit.redo", "Redo last action"),
            ("clip.split_at_range", "Split clip at selection range"),
            ("clip.split_at_marker", "Split clip at insert marker"),
            ("clip.reverse", "Reverse selected clip"),
            ("clip.consolidate", "Consolidate clips"),
            ("clip.bounce_to_track", "Bounce to new track"),
            ("clip.remove_silence", "Remove silence"),
            ("fx.duplicate", "Duplicate selected effects"),
            ("range.duplicate", "Duplicate selected region"),
            ("clip.duplicate", "Duplicate selected clips"),
            ("section.duplicate", "Duplicate selected sections"),
            ("clip.insert_midi", "Insert empty MIDI clip"),
            ("clip.cut", "Cut selected clips or effects"),
            ("edit.copy", "Copy selected clips or effects"),
            ("edit.paste", "Paste"),
            ("clip.select_all", "Select all clips"),
            ("clip.delete", "Delete selected clips or effects"),
            ("tool.scissors", "Scissors tool"),
            ("midi.pen", "MIDI pen"),
            ("midi.paint_pen", "MIDI paint pen"),
            ("tool.select_selector", "Select timeline Selector tool"),
            ("tool.select_marquee", "Select timeline Marquee tool"),
            ("tool.select_scissors", "Select timeline Scissors tool"),
            ("fx.group", "Create chain from selected effects"),
            ("fx.unpack", "Unpack selected chain"),
            ("clip.octave_up", "Transpose clip up one octave"),
            ("clip.octave_down", "Transpose clip down one octave"),
            ("clip.transpose_up", "Transpose clip up one semitone"),
            ("clip.transpose_down", "Transpose clip down one semitone"),
            ("clip.quantize", "Quantize notes"),
            ("clip.move_to_track_above", "Move clips to track above"),
            ("clip.move_to_track_below", "Move clips to track below"),
            ("clip.nudge_left", "Move clips left a grid step"),
            ("clip.nudge_right", "Move clips right a grid step"),
            ("clip.nudge_bar_left", "Move clips left a bar"),
            ("clip.nudge_bar_right", "Move clips right a bar"),
            ("clip.nudge_fine_left", "Nudge clips left off the grid"),
            ("clip.nudge_fine_right", "Nudge clips right off the grid"),
        ],
    ),
    (
        "Tracks",
        &[
            ("track.group", "Group tracks"),
            ("track.ungroup", "Ungroup tracks"),
            ("track.duplicate_with_clips", "Duplicate tracks with clips"),
            ("track.duplicate", "Duplicate tracks"),
            ("track.add_instrument", "Add instrument track"),
            ("track.add_audio", "Add audio track"),
            ("track.arm", "Arm / disarm selected track"),
            ("view.toggle_automation", "Show / hide automation"),
            ("clip.mute", "Mute clip"),
            ("track.mute", "Mute track"),
            ("track.solo", "Solo selected track"),
            ("track.instrument_window", "Show / hide instrument window"),
            ("track.monitor", "Input monitoring on / off"),
            ("track.fold", "Fold / unfold selected tracks"),
            ("track.rename", "Rename track"),
            ("track.delete", "Delete track"),
        ],
    ),
    (
        "Navigation",
        &[
            ("view.toggle_bottom_panel", "Show / hide bottom panel"),
            ("view.toggle_mixer", "Show / hide mixer"),
            ("view.switch_bottom_tab", "Switch between clip editor and devices"),
            ("view.fit_width", "Zoom to fit the song or the selected clips, and back"),
            ("view.fit_height", "Fit track heights to view, and back"),
            ("draw_mode.toggle", "Draw mode (automation pencil)"),
            ("mixer.select_prev", "Select previous mixer strip"),
            ("mixer.select_next", "Select next mixer strip"),
            ("track.select_prev", "Select previous track"),
            ("track.select_next", "Select next track"),
            ("view.ui_zoom_in", "Zoom interface in"),
            ("view.ui_zoom_out", "Zoom interface out"),
            ("view.ui_zoom_reset", "Reset interface zoom"),
            ("view.zoom_in", "Zoom timeline in"),
        ],
    ),
    (
        "General",
        &[
            ("file.new", "New project"),
            ("file.open", "Open project"),
            ("file.save", "Save project"),
            ("file.save_as", "Save project as"),
            ("app.settings", "Open settings"),
            ("file.import_audio", "Import audio"),
            ("file.export_audio", "Export audio"),
        ],
    ),
    (
        "Assistant",
        &[
            ("assistant.ask", "Ask about clip"),
            ("assistant.ask_track", "Ask about track"),
            ("view.toggle_assistant", "Open or close"),
            ("assistant.switch_mode", "Switch between Assist and Point"),
        ],
    ),
    (
        "MIDI Editor",
        &[
            ("view.musical_typing", "Musical typing on / off"),
            ("midi.transpose_up", "Move notes up a semitone"),
            ("midi.transpose_down", "Move notes down a semitone"),
            ("midi.octave_up", "Move notes up an octave"),
            ("midi.octave_down", "Move notes down an octave"),
            ("midi.velocity_up", "Raise note velocity by 1"),
            ("midi.velocity_down", "Lower note velocity by 1"),
            ("midi.velocity_up_10", "Raise note velocity by 10"),
            ("midi.velocity_down_10", "Lower note velocity by 10"),
            ("midi.nudge_left", "Move notes left a grid step"),
            ("midi.nudge_right", "Move notes right a grid step"),
            ("midi.nudge_bar_left", "Move notes left a bar"),
            ("midi.nudge_bar_right", "Move notes right a bar"),
            ("midi.nudge_fine_left", "Nudge notes left off the grid"),
            ("midi.nudge_fine_right", "Nudge notes right off the grid"),
            ("midi.glue", "Glue notes"),
            ("midi.mute", "Mute or unmute notes"),
            ("midi.select_all", "Select all notes"),
            ("midi.delete_notes", "Delete selected notes"),
            ("midi.reverse", "Reverse selected notes"),
        ],
    ),
    ("Browser", &[("browser.solo", "Solo the preview")]),
];

/// The context column: when a shortcut works.
pub fn condition_text(c: Condition) -> &'static str {
    match c {
        Condition::Always => "Always",
        Condition::TrackSelected => "Track selected",
        Condition::TrackHeaderSelected => "Track header selected",
        Condition::ClipSelected => "Clip selected",
        Condition::ClipsSelected => "Clips selected",
        Condition::ClipsOrEffectsSelected => "Clips or effects selected",
        Condition::ClipOrSectionSelected => "Clip or section selected",
        Condition::RangeSelected => "Range selected",
        Condition::SectionSelected => "Section selected",
        Condition::FxSlotSelected => "FX slot selected",
        Condition::MidiClipSelected => "MIDI clip selected",
        Condition::MidiEditorFocused => "MIDI editor focused",
        Condition::ClipOrDevicesFocused => "Clip or Devices focused",
        Condition::MixerOpen => "Mixer open",
        Condition::ChatFocused => "Chat focused",
        Condition::CatalogFocused => "Browser focused",
    }
}

#[derive(Debug)]
pub struct ShortcutsUi {
    /// The live keymap: the defaults with the saved changes applied.
    pub map: Keymap,
    /// The action whose keys are being recorded ("Press keys").
    pub recording: Option<&'static str>,
    /// The action whose keys the open list compares across the presets (⇄ on its row).
    pub compared: Option<&'static str>,
    pub search: String,
    /// What each shown row is (None = a section header), in list order (set when the
    /// rows are pushed).
    pub shown: std::cell::RefCell<Vec<Option<&'static str>>>,
}

impl Default for ShortcutsUi {
    fn default() -> Self {
        ShortcutsUi { map: crate::app_keymap(), recording: None, compared: None, search: String::new(), shown: Default::default() }
    }
}

/// The preset's keys with `saved` applied (unknown actions and chords that no longer parse are skipped).
pub fn keymap_with(preset: &str, saved: &std::collections::BTreeMap<String, Vec<String>>) -> Keymap {
    let mut map = crate::shortcut_presets::keymap(preset);
    for (action, chords) in saved {
        let chords: Vec<Chord> = chords.iter().filter_map(|c| Chord::parse(c)).collect();
        map.set_chords(action, chords);
    }
    map
}

/// The saved form of `map`: the listed actions whose chords differ from the preset's.
pub fn changes(map: &Keymap, preset: &str) -> std::collections::BTreeMap<String, Vec<String>> {
    let defaults = crate::shortcut_presets::keymap(preset);
    SECTIONS
        .iter()
        .flat_map(|(_, rows)| rows.iter())
        .filter_map(|(action, _)| {
            let now: Vec<&Chord> = map.chords_for(action);
            (now != defaults.chords_for(action)).then(|| (action.to_string(), now.iter().map(|c| c.spec()).collect()))
        })
        .collect()
}

/// Mouse gestures with modifiers (label, gesture), shown under "Mouse & modifiers". They are
/// fixed: the timeline, piano roll and knobs handle them directly.
pub const GESTURES: &[(&str, &str)] = &[
    ("Move off the grid (ignore snap)", "⌘ + drag"),
    ("Duplicate clip in place", "⌥ + drag clip"),
    ("Delete a piano roll note", "Double-click note"),
    ("Time-stretch clip", "⇧ + drag trim edge"),
    ("Zoom timeline", "⌘ + scroll"),
    ("Zoom track height", "⌥ + scroll"),
    ("Loop / extend clip", "Drag top-right corner"),
    ("Scrub playhead", "Drag in the ruler"),
    ("Fine-tune any knob", "⇧ + drag"),
    ("Reset a knob to default", "⌥ + click"),
    ("Add clip to selection", "⇧ + click"),
];

/// The key that starts and stops voice input (src/voice.rs), with the assistant's keys.
const TALK: (&str, &str) = ("Talk", if cfg!(target_os = "macos") { "⌃⌥" } else { "Ctrl+Alt" });

fn gesture_matches(query: &str, label: &str, gesture: &str) -> bool {
    let q = query.trim().to_lowercase();
    // The section's name finds them all ("mouse", "modifiers").
    q.is_empty() || label.to_lowercase().contains(&q) || gesture.to_lowercase().contains(&q) || "mouse & modifiers".contains(&q)
}

/// Whether a row matches the search text (its label, context or keys).
fn matches(query: &str, label: &str, context: &str, chords: &[&Chord]) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    let keys: String = chords.iter().map(|c| c.badges().concat()).collect::<Vec<_>>().join(" ").to_lowercase();
    label.to_lowercase().contains(&q) || context.to_lowercase().contains(&q) || keys.contains(&q)
}

impl Controller {
    /// ↑/↓ with a track selected: the track drawn above or below it on the timeline (tracks in
    /// a folded group and hidden return rows are skipped), the master last.
    pub fn select_track_step(&mut self, dir: i32) {
        let p = self.project();
        let rows: Vec<dstudio_core::TrackId> =
            p.tracks[..self.lane_tracks()].iter().chain([&p.master]).filter(|t| !self.hidden_by_fold(t)).map(|t| t.id).collect();
        let Some(cur) = self.selected_track.and_then(|id| rows.iter().position(|t| *t == id)) else { return };
        let next = (cur as i32 + dir).clamp(0, rows.len() as i32 - 1) as usize;
        if next != cur {
            self.select_track(rows[next]);
            self.ui_dirty = true;
        }
    }

    /// ←/↑ and →/↓ with the mixer open: the strip before or after the selected one (every track
    /// and return, then the master; strips hidden in a folded group skipped). With none selected,
    /// the first or last.
    pub fn select_strip_step(&mut self, dir: i32) {
        let p = self.project();
        let strips: Vec<dstudio_core::TrackId> = p.with_master().filter(|t| !self.hidden_by_fold(t)).map(|t| t.id).collect();
        let Some(&edge) = (if dir < 0 { strips.first() } else { strips.last() }) else { return };
        let next = match self.selected_track.and_then(|id| strips.iter().position(|t| *t == id)) {
            Some(cur) => strips[(cur as i32 + dir).clamp(0, strips.len() as i32 - 1) as usize],
            None => {
                if dir < 0 {
                    edge
                } else {
                    strips[0]
                }
            }
        };
        if Some(next) != self.selected_track {
            self.select_track(next);
            self.ui_dirty = true;
        }
    }

    /// The bottom panel shows the clip editor or the devices (not the mixer, not shut).
    pub fn bottom_panel_shown(&self) -> bool {
        !self.mixer_open && self.selected_track.is_some() && !self.bottom_collapsed()
    }

    /// ⇧Tab: switch the bottom panel between the clip editor and the devices.
    pub fn switch_bottom_tab(&mut self) {
        use crate::controller::BottomTab;
        let tab = if self.bottom_tab == BottomTab::Clip { BottomTab::Devices } else { BottomTab::Clip };
        self.set_bottom_tab(tab);
    }

    /// U: fold the selected tracks' rows to one line, or open them again when the last one
    /// selected is folded.
    pub fn slim_selected_tracks(&mut self) {
        let Some(slim) = self.selected_track.and_then(|id| self.project().track(id)).map(|t| !t.slim) else { return };
        for id in self.selected_tracks() {
            // Return rows, pinned at the bottom, keep their height.
            if self.project().track(id).is_some_and(|t| !t.is_return()) {
                let _ = self.doc.set_track_slim(id, slim);
            }
        }
        self.ui_dirty = true;
    }

    /// ⌘⇧G: ungroup the selected group.
    pub fn ungroup_selected(&mut self) {
        if let Some(g) = self.selected_track.filter(|id| self.project().track(*id).is_some_and(|t| t.is_group())) {
            self.ungroup(g);
        }
    }

    /// Startup: apply the saved shortcut changes.
    pub fn shortcuts_load(&mut self) {
        let p = &self.settings.prefs;
        self.settings.keys.map = keymap_with(&p.shortcut_preset, &p.shortcuts);
    }

    fn shortcuts_save(&mut self) {
        self.settings.prefs.shortcuts = changes(&self.settings.keys.map, &self.settings.prefs.shortcut_preset);
        self.save_prefs();
        self.ui_dirty = true;
    }

    /// Click on a row's keys: record new keys for it (a second click cancels).
    pub fn shortcut_record(&mut self, row: usize) {
        let Some(Some(action)) = self.settings.keys.shown.borrow().get(row).copied() else { return };
        self.settings.keys.recording = if self.settings.keys.recording == Some(action) { None } else { Some(action) };
        self.ui_dirty = true;
    }

    /// × on a row: the action keeps no keys ("Unmapped").
    pub fn shortcut_clear(&mut self, row: usize) {
        let Some(Some(action)) = self.settings.keys.shown.borrow().get(row).copied() else { return };
        self.settings.keys.map.set_chords(action, Vec::new());
        self.settings.keys.recording = None;
        self.shortcuts_save();
    }

    /// ⇄ on a row: list its keys in every preset (again to close the list).
    pub fn shortcut_compare(&mut self, row: usize) {
        let Some(Some(action)) = self.settings.keys.shown.borrow().get(row).copied() else { return };
        self.settings.keys.compared = Some(action);
        self.settings.keys.recording = None;
        self.settings_dropdown(Field::CompareKeys as i32);
    }

    /// The compared action's keys in each preset.
    pub(crate) fn shortcut_choices(&self) -> Vec<(String, Choice)> {
        let Some(action) = self.settings.keys.compared else { return Vec::new() };
        PRESETS
            .iter()
            .map(|p| {
                let map = crate::shortcut_presets::keymap(p.name);
                let keys: Vec<String> = map.chords_for(action).iter().map(|c| c.badges().concat()).collect();
                let keys = if keys.is_empty() { "Unmapped".into() } else { keys.join(" / ") };
                (p.name.to_string(), Choice::PresetKeys(p.name, keys))
            })
            .collect()
    }

    /// The row of the list that has the compared action's keys now: the chosen preset's, or else the
    /// first with the same keys.
    pub(crate) fn shortcut_active_preset(&self, items: &[(String, Choice)]) -> i32 {
        let Some(action) = self.settings.keys.compared else { return -1 };
        let now = self.settings.keys.map.chords_for(action);
        let chosen = crate::shortcut_presets::find(&self.settings.prefs.shortcut_preset).name;
        let same = |name: &str| crate::shortcut_presets::keymap(name).chords_for(action) == now;
        let at = |name: &str| items.iter().position(|(n, _)| n == name);
        at(chosen).filter(|_| same(chosen)).or_else(|| items.iter().position(|(n, _)| same(n))).map_or(-1, |i| i as i32)
    }

    /// Pick from that list: the action takes the preset's keys.
    pub(crate) fn shortcut_use_preset_keys(&mut self, preset: &str) {
        let Some(action) = self.settings.keys.compared.take() else { return };
        let keys = crate::shortcut_presets::keymap(preset).chords_for(action).into_iter().cloned().collect();
        self.shortcut_assign(action, keys);
    }

    /// `chords` become the action's only keys, and are taken off other actions that work in the same
    /// context (so one key never runs two actions).
    fn shortcut_assign(&mut self, action: &str, chords: Vec<Chord>) {
        let map = &mut self.settings.keys.map;
        let when = map.condition_of(action);
        for b in map.bindings.iter_mut().filter(|b| b.action != action && Some(b.when) == when) {
            b.chords.retain(|c| !chords.contains(c));
        }
        map.set_chords(action, chords);
        self.shortcuts_save();
    }

    /// Reset to defaults: the chosen preset's keys, without the user's changes.
    pub fn shortcuts_reset(&mut self) {
        self.settings.keys.map = crate::shortcut_presets::keymap(&self.settings.prefs.shortcut_preset);
        self.settings.keys.recording = None;
        self.shortcuts_save();
    }

    /// Preset menu: start from another DAW's keys (the changes made on the old preset are dropped).
    pub fn shortcuts_set_preset(&mut self, name: &str) {
        let preset = crate::shortcut_presets::find(name);
        let saved = if preset.name == crate::shortcut_presets::PRESETS[0].name { String::new() } else { preset.name.to_string() };
        self.settings.prefs.shortcut_preset = saved;
        self.settings.keys.map = crate::shortcut_presets::keymap(preset.name);
        self.settings.keys.recording = None;
        self.shortcuts_save();
    }

    pub fn shortcuts_search(&mut self, text: &str) {
        self.settings.keys.search = text.to_string();
        self.ui_dirty = true;
    }

    /// A key pressed while recording: Escape cancels; any other chord becomes the action's
    /// only keys. Returns false when nothing is being recorded.
    pub fn shortcut_key(&mut self, chord: &Chord) -> bool {
        let Some(action) = self.settings.keys.recording.take() else { return false };
        if chord.key == "Escape" && !chord.primary && !chord.shift && !chord.alt && !chord.ctrl {
            self.ui_dirty = true;
            return true;
        }
        self.shortcut_assign(action, vec![chord.clone()]);
        true
    }

    /// The keys of `action` as menus and tooltips show them ("⌘⇧ M" with `gap` a space), empty
    /// when it has none.
    pub(crate) fn key_text(&self, action: &str, gap: &str) -> String {
        let chords = self.settings.keys.map.chords_for(action);
        let Some(mut badges) = chords.first().map(|c| c.badges()) else { return String::new() };
        let key = badges.pop().unwrap_or_default();
        let key = if matches!(key.as_str(), "⌫" | "⌦") { "Del" } else { &key };
        if badges.is_empty() { key.to_string() } else { format!("{}{gap}{key}", badges.concat()) }
    }

    /// The keys that the hints of buttons with a shortcut end with: " (⌘L)", or nothing.
    pub(crate) fn push_key_hints(&self, s: &Studio) {
        let hint = |action: &str| match self.key_text(action, "") {
            keys if keys.is_empty() => SharedString::new(),
            keys => format!(" ({keys})").into(),
        };
        let hints = KeyHints {
            play: hint("transport.play_pause"),
            stop: hint("transport.stop_return"),
            record: hint("transport.record"),
            toggle_loop: hint("transport.loop_toggle"),
            assistant: hint("view.toggle_assistant"),
            mixer: hint("view.toggle_mixer"),
            panel: hint("view.switch_bottom_tab"),
            typing: hint("view.musical_typing"),
            settings: hint("app.settings"),
            mute: hint("track.mute"),
            solo: hint("track.solo"),
            arm: hint("track.arm"),
            monitor: hint("track.monitor"),
            metronome: hint("transport.metronome"),
            automation: hint("view.toggle_automation"),
            draw: hint("draw_mode.toggle"),
            solo_preview: hint("browser.solo"),
            quantize: hint("clip.quantize"),
            reverse: hint("midi.reverse"),
            pen: hint("midi.pen"),
        };
        if s.get_key_hints() != hints {
            s.set_key_hints(hints);
        }
    }

    pub(crate) fn push_shortcuts(&self, s: &Studio) {
        let keys = &self.settings.keys;
        let mut rows = Vec::new();
        let mut shown = Vec::new();
        let mut y = 0.0f32;
        for (section, actions) in SECTIONS {
            let mut section_rows = Vec::new();
            for (action, label) in actions.iter() {
                let Some(when) = keys.map.condition_of(action) else { continue };
                let context = condition_text(when);
                let chords = keys.map.chords_for(action);
                if !matches(&keys.search, label, context, &chords) {
                    continue;
                }
                let chord_rows: Vec<ShortcutKey> = chords
                    .iter()
                    .map(|c| ShortcutKey {
                        parts: ModelRc::new(VecModel::from(c.badges().into_iter().map(SharedString::from).collect::<Vec<_>>())),
                    })
                    .collect();
                section_rows.push((
                    *action,
                    ShortcutRow {
                        header: false,
                        label: (*label).into(),
                        context: context.into(),
                        chords: ModelRc::new(VecModel::from(chord_rows)),
                        recording: keys.recording == Some(*action),
                        y: 0.0,
                        h: ROW_H,
                        ..Default::default()
                    },
                ));
            }
            // The talk key is two modifiers alone, which no action can have: it is listed as it is.
            let talk = *section == "Assistant" && matches(&keys.search, TALK.0, TALK.1, &[]);
            if section_rows.is_empty() && !talk {
                continue;
            }
            let end = y + HEADER_H + (section_rows.len() + usize::from(talk)) as f32 * ROW_H;
            rows.push(ShortcutRow { header: true, label: (*section).into(), y, h: HEADER_H, end, ..Default::default() });
            shown.push(None);
            y += HEADER_H;
            for (action, mut row) in section_rows {
                row.y = y;
                y += ROW_H;
                rows.push(row);
                shown.push(Some(action));
            }
            if talk {
                rows.push(ShortcutRow { label: TALK.0.into(), gesture: TALK.1.into(), y, h: ROW_H, ..Default::default() });
                shown.push(None);
                y += ROW_H;
            }
        }
        // Mouse & modifiers: fixed gestures, listed after the keys.
        let gestures: Vec<&(&str, &str)> =
            GESTURES.iter().filter(|(label, gesture)| gesture_matches(&keys.search, label, gesture)).collect();
        if !gestures.is_empty() {
            rows.push(ShortcutRow { header: true, label: "Mouse & modifiers".into(), y, h: HEADER_H, end: f32::MAX, ..Default::default() });
            shown.push(None);
            y += HEADER_H;
            for (label, gesture) in gestures {
                rows.push(ShortcutRow { label: (*label).into(), gesture: (*gesture).into(), y, h: ROW_H, ..Default::default() });
                shown.push(None);
                y += ROW_H;
            }
        }
        let empty = shown.is_empty();
        *keys.shown.borrow_mut() = shown;
        s.set_shortcut_rows(ModelRc::new(VecModel::from(rows)));
        s.set_shortcut_list_h(y + 12.0);
        s.set_shortcut_recording(keys.recording.is_some());
        s.set_shortcut_reset_enabled(!self.settings.prefs.shortcuts.is_empty());
        s.set_shortcut_preset(crate::shortcut_presets::find(&self.settings.prefs.shortcut_preset).name.into());
        s.set_shortcut_empty(empty);
        if s.get_shortcut_search().as_str() != keys.search {
            s.set_shortcut_search(keys.search.as_str().into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_action_is_in_the_keymap() {
        let map = crate::app_keymap();
        for (section, rows) in SECTIONS {
            for (action, label) in rows.iter() {
                assert!(map.condition_of(action).is_some(), "{section} › {label}: {action} has no binding");
            }
        }
    }

    #[test]
    fn gestures_are_listed_and_searchable() {
        assert_eq!(GESTURES.len(), 11);
        assert!(gesture_matches("", "Zoom track height", "⌥ + scroll"));
        assert!(gesture_matches("SCROLL", "Zoom track height", "⌥ + scroll"));
        assert!(gesture_matches("height", "Zoom track height", "⌥ + scroll"));
        assert!(gesture_matches("mouse", "Zoom track height", "⌥ + scroll"));
        assert!(!gesture_matches("transpose", "Zoom track height", "⌥ + scroll"));
    }

    #[test]
    fn saved_changes_round_trip() {
        let mut map = crate::app_keymap();
        assert!(changes(&map, "").is_empty());
        map.set_chords("transport.record", vec![Chord::parse("primary+shift+r").unwrap()]);
        map.set_chords("clip.cut", Vec::new());
        let saved = changes(&map, "");
        assert_eq!(saved.get("transport.record"), Some(&vec!["primary+shift+r".to_string()]));
        assert_eq!(saved.get("clip.cut"), Some(&Vec::new()));
        assert_eq!(saved.len(), 2);
        assert_eq!(keymap_with("", &saved), map);
        // On a preset, the changes are relative to its keys.
        let mut logic = crate::shortcut_presets::keymap("Logic Pro");
        assert!(changes(&logic, "Logic Pro").is_empty());
        logic.set_chords("transport.loop_toggle", vec![Chord::parse("primary+l").unwrap()]);
        let saved = changes(&logic, "Logic Pro");
        assert_eq!(saved.len(), 1);
        assert_eq!(keymap_with("Logic Pro", &saved), logic);
    }

    #[test]
    fn a_row_takes_another_presets_keys() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        let keys = |c: &Controller, a: &str| c.settings.keys.map.chords_for(a).iter().map(|c| c.spec()).collect::<Vec<_>>();
        c.settings.keys.compared = Some("transport.metronome");
        let items = c.shortcut_choices();
        assert_eq!(items.len(), PRESETS.len());
        assert_eq!(items[0].1, Choice::PresetKeys("Device", "O".into()));
        assert!(items.contains(&("Logic Pro".into(), Choice::PresetKeys("Logic Pro", "K".into()))));
        assert_eq!(c.shortcut_active_preset(&items), 0);
        // K was musical typing's, which works in the same places: it keeps its other key.
        c.shortcut_use_preset_keys("Logic Pro");
        assert_eq!(keys(&c, "transport.metronome"), ["k"]);
        assert_eq!(keys(&c, "view.musical_typing"), ["shift+k"]);
        // Menus and tooltips name the keys in use.
        assert_eq!((c.key_text("track.group", " "), c.key_text("clip.delete", " ")), ("⌘ G".into(), "Del".into()));
        c.shortcuts_set_preset("Logic Pro");
        assert_eq!((c.key_text("track.group", " "), c.key_text("transport.loop_toggle", "")), ("⌘⇧ G".into(), "C".into()));
    }

    #[test]
    fn search_matches_label_context_and_keys() {
        let space = Chord::parse("space").unwrap();
        assert!(matches("play", "Play / pause", "Always", &[&space]));
        assert!(matches("SPACE", "Play / pause", "Always", &[&space]));
        assert!(matches("always", "Play / pause", "Always", &[&space]));
        assert!(!matches("undo", "Play / pause", "Always", &[&space]));
        assert!(matches("  ", "Play / pause", "Always", &[]));
    }
}
