//! The chord editor (spec 035): the pop-up under a chord of the Chords row. It shows the chord's
//! notes on a keyboard and edits it by symbol ("G♭m7♭5/B"), by root and chord name, or part by part
//! in the chord builder. The row shows the chord as it is edited; the project changes with "Add
//! chord" or "Update chord". The rows themselves are in src/song_rows.rs.

use crate::ChoiceItem;
use crate::controller::Controller;
use dstudio_core::chord::{self, Chord, Extension, Modifier, PRESETS, Quality, pitch_name};
use dstudio_core::{ChordEvent, PPQ, Ticks};
use slint::VecModel;

const ROW_H: f32 = 18.7;
const PAD: f32 = 4.0;
/// Extra room above a new group of rows.
const GROUP_GAP: f32 = 6.0;

/// The editor's drop-down lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    Root = 1,
    Chord,
    Quality,
    Modifier,
    Extension,
    Bass,
}

impl List {
    const ALL: [List; 6] = [List::Root, List::Chord, List::Quality, List::Modifier, List::Extension, List::Bass];

    pub fn from_ui(i: i32) -> Option<List> {
        List::ALL.get(usize::try_from(i - 1).ok()?).copied()
    }
}

#[derive(Debug, Clone)]
pub struct ChordEditor {
    /// The start of the chord being edited; None while adding one.
    pub edits: Option<Ticks>,
    pub start: Ticks,
    pub length: Ticks,
    pub chord: Chord,
    /// The symbol field. Text that is no chord keeps the last one that was.
    pub text: String,
    pub builder: bool,
    pub list: Option<List>,
}

impl ChordEditor {
    fn event(&self) -> ChordEvent {
        ChordEvent { start: self.start, length: self.length, chord: self.chord }
    }

    /// The rows of a list and which one is chosen.
    fn rows(&self, list: List) -> (Vec<String>, Option<usize>) {
        let c = &self.chord;
        let names = |n: &mut dyn Iterator<Item = &'static str>| n.map(String::from).collect::<Vec<_>>();
        let notes = |flats: bool| (0..12).map(move |pc| pitch_name(pc, flats).to_string());
        match list {
            List::Root => (notes(c.flats).collect(), Some(c.root as usize)),
            List::Chord => (names(&mut PRESETS.iter().map(|p| p.0)), c.preset()),
            List::Quality => (names(&mut Quality::ALL.iter().map(|q| q.label())), Quality::ALL.iter().position(|q| *q == c.quality)),
            List::Modifier => (names(&mut Modifier::ALL.iter().map(|m| m.label())), Modifier::ALL.iter().position(|m| *m == c.modifier)),
            List::Extension => {
                (names(&mut Extension::ALL.iter().map(|e| e.label())), Extension::ALL.iter().position(|e| *e == c.extension))
            }
            List::Bass => (std::iter::once("None".to_string()).chain(notes(c.flats)).collect(), Some(c.bass.map_or(0, |b| b as usize + 1))),
        }
    }

    fn pick(&mut self, list: List, i: usize) {
        let c = &mut self.chord;
        match list {
            List::Root if i < 12 => c.root = i as u8,
            List::Chord if i < PRESETS.len() => {
                (c.quality, c.modifier, c.extension) = (PRESETS[i].1, PRESETS[i].2, Extension::None);
            }
            List::Quality if i < Quality::ALL.len() => c.quality = Quality::ALL[i],
            List::Modifier if i < Modifier::ALL.len() => c.modifier = Modifier::ALL[i],
            List::Extension if i < Extension::ALL.len() => c.extension = Extension::ALL[i],
            List::Bass if i <= 12 => c.bass = i.checked_sub(1).map(|b| b as u8),
            _ => {}
        }
    }
}

impl Controller {
    /// Edit chord `index` of the chord track.
    pub fn open_chord_editor(&mut self, index: usize) {
        let Some(c) = self.project().chords.get(index).copied() else { return };
        self.show_chord_editor(ChordEditor {
            edits: Some(c.start),
            start: c.start,
            length: c.length,
            chord: c.chord,
            text: c.chord.symbol(),
            builder: false,
            list: None,
        });
    }

    /// Add a half-note C at `at`.
    pub fn open_chord_editor_new(&mut self, at: Ticks) {
        let chord = Chord::new(0, Quality::Major, Modifier::None);
        self.song_rows.chord_sel.clear();
        self.show_chord_editor(ChordEditor {
            edits: None,
            start: at,
            length: 2 * PPQ,
            chord,
            text: chord.symbol(),
            builder: false,
            list: None,
        });
    }

    fn show_chord_editor(&mut self, e: ChordEditor) {
        self.menu_close();
        self.song_rows.editor = Some(e);
        self.ui_dirty = true;
    }

    pub fn chord_editor_cancel(&mut self) -> bool {
        self.ui_dirty = true;
        match &mut self.song_rows.editor {
            // An open list closes first.
            Some(e) if e.list.is_some() => e.list = None,
            Some(_) => self.song_rows.editor = None,
            None => return false,
        }
        true
    }

    /// Typing in the symbol field.
    pub fn chord_editor_text(&mut self, text: &str) {
        let Some(e) = &mut self.song_rows.editor else { return };
        e.text = text.into();
        if let Some(c) = chord::parse(text, e.chord.flats) {
            e.chord = c;
        }
        self.ui_dirty = true;
    }

    /// Change the chord with a control: the field then shows its symbol.
    fn chord_editor_change(&mut self, f: impl FnOnce(&mut ChordEditor)) {
        let Some(e) = &mut self.song_rows.editor else { return };
        f(e);
        e.text = e.chord.symbol();
        self.ui_dirty = true;
    }

    /// Spell black keys with flats or sharps.
    pub fn chord_editor_flats(&mut self, flats: bool) {
        self.chord_editor_change(|e| e.chord.flats = flats);
    }

    /// Clear: back to a plain major triad on the same root.
    pub fn chord_editor_clear(&mut self) {
        self.chord_editor_change(|e| {
            e.chord = Chord { flats: e.chord.flats, ..Chord::new(e.chord.root, Quality::Major, Modifier::None) };
        });
    }

    pub fn chord_editor_builder(&mut self) {
        if let Some(e) = &mut self.song_rows.editor {
            e.builder = !e.builder;
            e.list = None;
            self.ui_dirty = true;
        }
    }

    /// Open or close one of the lists (`List`; 0 closes).
    pub fn chord_editor_list(&mut self, list: i32) {
        if let Some(e) = &mut self.song_rows.editor {
            let list = List::from_ui(list);
            e.list = if e.list == list { None } else { list };
            self.ui_dirty = true;
        }
    }

    pub fn chord_editor_pick(&mut self, i: i32) {
        self.chord_editor_change(|e| {
            if let (Some(list), Ok(i)) = (e.list.take(), usize::try_from(i)) {
                e.pick(list, i);
            }
        });
    }

    /// Add chord / Update chord.
    pub fn chord_editor_accept(&mut self) {
        let Some(e) = self.song_rows.editor.take() else { return };
        self.ui_dirty = true;
        let kept: Vec<ChordEvent> = self.project().chords.iter().filter(|c| Some(c.start) != e.edits).copied().collect();
        let label = if e.edits.is_some() { "Edit Chord" } else { "Add Chord" };
        self.set_chords(label, chord::place(&kept, e.event()));
        self.song_rows.chord_sel = vec![e.start];
    }

    /// Write chords (while adding): read them from the song's clips instead.
    pub fn chord_editor_write(&mut self) {
        let Some(e) = self.song_rows.editor.take() else { return };
        self.ui_dirty = true;
        let (from, to) = self.chord_room(e.start);
        self.write_chords(from, to);
    }

    /// The chord track with the editor's chord in it.
    pub(crate) fn chords_with_editor(&self, chords: Vec<ChordEvent>) -> Vec<ChordEvent> {
        let Some(e) = &self.song_rows.editor else { return chords };
        let kept: Vec<ChordEvent> = chords.into_iter().filter(|c| Some(c.start) != e.edits).collect();
        chord::place(&kept, e.event())
    }

    pub(crate) fn push_chord_editor(&self, g: &crate::SongUi) {
        let Some(e) = &self.song_rows.editor else {
            if g.get_ed_open() {
                g.set_ed_open(false);
            }
            return;
        };
        g.set_ed_x(self.view.x_of((e.start + e.length / 2) as f64 / PPQ as f64));
        g.set_ed_adding(e.edits.is_none());
        g.set_ed_flats(e.chord.flats);
        g.set_ed_builder(e.builder);
        let notes = e.chord.notes(0);
        let mask = notes.iter().filter(|n| **n < 36).fold(0u64, |m, n| m | 1 << n);
        let keys: Vec<bool> = (0..36).map(|k| mask >> k & 1 == 1).collect();
        crate::controller::sync_model(&self.song_rows.keys, keys);
        crate::controller::sync_model(&self.song_rows.names, note_names(&notes, e.chord.flats));
        if e.list.is_none_or(|l| l != List::Root) {
            let (rows, on) = e.list.map(|l| e.rows(l)).unwrap_or_default();
            let mut y = PAD;
            let items: Vec<ChoiceItem> = rows
                .into_iter()
                .enumerate()
                .map(|(i, label)| {
                    let group = e.list == Some(List::Extension) && matches!(i, 1 | 4 | 6) || e.list == Some(List::Bass) && i == 1;
                    y += if group { GROUP_GAP } else { 0.0 };
                    y += ROW_H;
                    ChoiceItem { label: label.into(), checked: on == Some(i), hint: false, y: y - ROW_H, h: ROW_H, ..Default::default() }
                })
                .collect();
            g.set_ed_items_h(y + PAD);
            crate::controller::sync_model(&self.song_rows.items, items);
        }
        g.set_ed_root(e.chord.root as i32);
        g.set_ed_list(e.list.map_or(0, |l| l as i32));
        let value = |l: List| {
            let (rows, on) = e.rows(l);
            slint::SharedString::from(on.map_or("Custom", |i| rows[i].as_str()))
        };
        g.set_ed_root_text(value(List::Root));
        g.set_ed_chord_text(value(List::Chord));
        g.set_ed_quality_text(if e.chord.quality == Quality::Power { "5".into() } else { value(List::Quality) });
        g.set_ed_modifier_text(value(List::Modifier));
        g.set_ed_extension_text(value(List::Extension));
        g.set_ed_bass_text(value(List::Bass));
        if g.get_ed_text() != e.text.as_str() {
            g.set_ed_text(e.text.as_str().into());
        }
        if !g.get_ed_open() {
            g.set_ed_open(true);
        }
    }
}

/// The names under the keyboard, each at its key (white keys are 1 wide). A name with no room
/// beside the one before it is left out.
fn note_names(notes: &[u8], flats: bool) -> Vec<crate::KeyName> {
    let mut out: Vec<crate::KeyName> = Vec::new();
    for &n in notes.iter().filter(|n| **n < 36) {
        // Middle of the key, in white keys.
        let at = [0.5, 1.0, 1.5, 2.0, 2.5, 3.5, 4.0, 4.5, 5.0, 5.5, 6.0, 6.5][n as usize % 12] + (n / 12) as f32 * 7.0;
        if out.last().is_none_or(|l| at - l.at >= 0.95) {
            out.push(crate::KeyName { at, text: pitch_name(n % 12, flats).into() });
        }
    }
    out
}

/// Models the editor shows (part of `SongRows`).
pub type Keys = std::rc::Rc<VecModel<bool>>;
pub type Names = std::rc::Rc<VecModel<crate::KeyName>>;
pub type Items = std::rc::Rc<VecModel<ChoiceItem>>;

#[cfg(test)]
mod tests {
    use super::*;

    fn editor() -> ChordEditor {
        let chord = Chord::new(0, Quality::Major, Modifier::None);
        ChordEditor { edits: None, start: 0, length: 960, chord, text: "C".into(), builder: false, list: None }
    }

    #[test]
    fn lists_name_and_set_every_part_of_the_chord() {
        let mut e = editor();
        for (list, i, symbol) in
            [(List::Root, 6, "G♭"), (List::Chord, 5, "G♭m7♭5"), (List::Bass, 12, "G♭m7♭5/B"), (List::Quality, 0, "G♭7/B")]
        {
            e.pick(list, i);
            assert_eq!(e.chord.symbol(), symbol, "{list:?}");
            assert!(e.rows(list).1 == Some(i) || list == List::Chord, "{list:?}");
        }
        assert_eq!(List::from_ui(6), Some(List::Bass));
        assert_eq!(List::from_ui(0), None);
    }

    #[test]
    fn key_names_stand_at_their_keys() {
        let names = note_names(&[0, 4, 7, 11, 14], true);
        let at: Vec<(f32, String)> = names.iter().map(|n| (n.at, n.text.to_string())).collect();
        assert_eq!(at, [(0.5, "C".into()), (2.5, "E".into()), (4.5, "G".into()), (6.5, "B".into()), (8.5, "D".into())]);
    }
}
