//! Clip sidebar, Patterns tab: Type and Genre fields, the pattern list and, at the foot, the
//! Controls, the description and the button that makes patterns, backed by DStudio's own library (`dstudio_core::library`; no online
//! service is called). Every action is one `SetComposer` command, so one undo step.
//!
//! A MIDI clip lists the Type's set (Chords, Pads, Bass, Lead, Arp); a pattern clip
//! (Drum Rack) lists drum grooves and shows Genre only. Loading a row plays it
//! in place of the clip's own notes, which the card keeps behind its Original pill.
//!
//! The strip's menu picks how patterns are made. Detailed has the description: with an API key it
//! goes to the Assistant with the clip as its context, without one it is read by its words
//! (`dstudio_core::steer`). Quick has one button and goes by the fields and the Controls alone.
//!
//! Shape tab (MIDI clips): the rack and its curves are in `devices_ui/shape_rack.rs`. Each
//! part, and the kept notes, keep their own Shape; a loaded pattern plays under it.

use crate::controller::Controller;
use dstudio_core::command::ComposerEdit;
use dstudio_core::library::{self, Composer, LibPattern, MadeSet, PartType};
use dstudio_core::midi::{MidiClip, Note};
use dstudio_core::shape::{self, Shape};
use dstudio_core::steer::{self, Control, Controls};
use dstudio_core::{ClipId, Command, PPQ};
use slint::{Model, VecModel};
use std::rc::Rc;

/// The strip's menu: how patterns are made.
pub(crate) const WAYS: [&str; 2] = ["Detailed", "Quick"];

/// What a slider callback does (`Studio.composer-control`); any other op sets the value.
pub(crate) mod control_op {
    pub const RELEASE: i32 = 1;
    pub const RESET: i32 = 2;
}

/// The foot's view state; the Controls themselves are saved with the clip.
#[derive(Default)]
pub struct ComposerUi {
    /// The strip says Quick: no description.
    pub quick: bool,
    pub text: String,
    pub controls_open: bool,
    pub controls: Rc<VecModel<crate::PatternControl>>,
    /// The clip whose pattern list was used last, and the press count then: ↑ and ↓ step through
    /// the list until the next press elsewhere.
    keys: Option<(ClipId, i32)>,
}

/// One list row: name, lit while it plays, and up to PREVIEW_MAX notes as
/// (x, y, w) fractions of the preview box.
#[derive(Debug, Clone, PartialEq)]
pub struct RowView {
    pub name: String,
    pub playing: bool,
    pub preview: Vec<(f32, f32, f32)>,
}

const PREVIEW_MAX: usize = 96;

/// The value a slider callback sets a control to. The middle holds a little, so a control is easy
/// to put back.
pub(crate) fn control_value(op: i32, value: f32) -> i32 {
    let to = if op == control_op::RESET { 0 } else { ((2.0 * value - 1.0) * steer::MAX as f32).round() as i32 };
    if to.abs() < 6 { 0 } else { to }
}

/// The sliders of `controls`. Rows are changed in place: a new model would take the slider from
/// under a drag.
pub(crate) fn push_controls(model: &VecModel<crate::PatternControl>, controls: &[(Control, i8)]) {
    let rows =
        controls.iter().map(|&(c, v)| crate::PatternControl { label: c.label().into(), value: v as f32 / steer::MAX as f32 / 2.0 + 0.5 });
    if model.row_count() != controls.len() {
        model.set_vec(rows.collect::<Vec<_>>());
        return;
    }
    for (i, row) in rows.enumerate() {
        if model.row_data(i).as_ref() != Some(&row) {
            model.set_row_data(i, row);
        }
    }
}

/// The Controls that are set, in words for the Assistant.
pub(crate) fn controls_said(which: &[Control], controls: &Controls) -> String {
    let said = |&k: &Control| (controls.get(k) != 0).then(|| format!("{} {:+}", k.label().to_lowercase(), controls.get(k)));
    let set: Vec<String> = which.iter().filter_map(said).collect();
    if set.is_empty() { String::new() } else { format!(" ({}, each from -100 to +100)", set.join(", ")) }
}

pub struct SidebarView {
    pub drums: bool,
    pub part: i32,
    pub genre: i32,
    pub rows: Vec<RowView>,
    /// The kept notes' pill (shown while a pattern plays).
    pub original: bool,
    pub create_label: String,
    pub controls: Vec<(Control, i8)>,
    /// Shape can open (a MIDI clip with notes) and is the tab showing.
    pub shape_ok: bool,
    pub shape_tab: bool,
    pub shape_rows: Vec<crate::devices_ui::shape_rack::ShapeRowView>,
}

fn preview(notes: &[dstudio_core::Note], length: i64) -> Vec<(f32, f32, f32)> {
    let (lo, hi) = notes.iter().fold((127u8, 0u8), |(lo, hi), n| (lo.min(n.pitch), hi.max(n.pitch)));
    let span = (hi.saturating_sub(lo) as f32).max(6.0);
    let len = length.max(PPQ) as f32;
    notes
        .iter()
        .take(PREVIEW_MAX)
        .map(|n| (n.start as f32 / len, 1.0 - (n.pitch - lo) as f32 / span, (n.length as f32 / len).max(0.01)))
        .collect()
}

impl Controller {
    pub(crate) fn composer_clip(&self) -> Option<MidiClip> {
        self.pr_clip().cloned()
    }

    pub(crate) fn is_drum_clip(c: &MidiClip) -> bool {
        c.pattern.as_ref().is_some_and(|p| p.rows == dstudio_core::steps::StepRows::Pads)
    }

    /// The shown part's made set, if any.
    fn shown_set(c: &MidiClip) -> Option<MadeSet> {
        let comp = c.composer.as_ref()?;
        comp.set_for(if Self::is_drum_clip(c) { None } else { Some(comp.part) })
    }

    fn set_patterns(&self, c: &MidiClip, made: MadeSet) -> Vec<LibPattern> {
        let p = self.project();
        library::patterns_of(made, p.transport.key, c.length, p.ticks_per_bar())
    }

    pub fn sidebar_view(&self) -> Option<SidebarView> {
        let c = self.composer_clip()?;
        let drums = Self::is_drum_clip(&c);
        let comp = c.composer.clone().unwrap_or_default();
        let made = Self::shown_set(&c);
        let rows: Vec<RowView> = made
            .map(|m| self.set_patterns(&c, m))
            .unwrap_or_default()
            .into_iter()
            .enumerate()
            .map(|(i, lp)| RowView { name: lp.name, playing: comp.playing == Some(i as u8), preview: preview(&lp.notes, c.length) })
            .collect();
        let create_label = if drums {
            "Create new patterns".to_string()
        } else if rows.is_empty() {
            format!("Create {}", comp.part.plural())
        } else {
            format!("Create new {}", comp.part.plural())
        };
        // Shape is there for every MIDI clip, an empty one too (its rack has nothing to shape yet);
        // an empty clip opens on Patterns.
        let shape_ok = !drums && c.pattern.is_none();
        let (base, source, shape) = self.shape_state(&c);
        Some(SidebarView {
            drums,
            part: PartType::ALL.iter().position(|&p| p == comp.part).unwrap_or(0) as i32,
            genre: comp.genre as i32,
            original: comp.playing.is_some(),
            rows,
            create_label,
            controls: Self::controls_of(drums).iter().map(|&c| (c, comp.controls.get(c))).collect(),
            shape_ok,
            shape_tab: shape_ok && self.composer_shape_tab.unwrap_or(comp.playing.is_none() && !c.notes.is_empty()),
            shape_rows: if shape_ok { self.shape_rows(&base, source, &shape) } else { Vec::new() },
        })
    }

    pub(crate) fn shaped(&self, notes: &[Note], shape: &Shape, source: Option<PartType>, c: &MidiClip) -> Vec<Note> {
        shape::apply(notes, shape, source, self.project().transport.key, c.length)
    }

    /// The unshaped notes of what plays, its source and its Shape. Notes edited
    /// since they were shaped play as they are, under a neutral Shape.
    pub(crate) fn shape_state(&self, c: &MidiClip) -> (Vec<Note>, Option<PartType>, Shape) {
        let comp = c.composer.clone().unwrap_or_default();
        let source = comp.shape_source();
        let shape = comp.shape_of(source);
        if shape == Shape::neutral(source) {
            return (c.notes.clone(), source, shape);
        }
        if !comp.base.is_empty() && self.shaped(&comp.base, &shape, source, c) == c.notes {
            return (comp.base, source, shape);
        }
        (c.notes.clone(), source, Shape::neutral(source))
    }

    /// Commit a composer edit; a loaded pattern plays under its source's Shape.
    fn commit_composer(&mut self, c: &MidiClip, edit: ComposerEdit, mut comp: Composer, load: Option<LibPattern>) {
        let (notes, pattern) = match load {
            Some(lp) => {
                let source = comp.shape_source();
                let shape = comp.shape_of(source);
                comp.base.clear();
                if lp.pattern.is_some() || shape == Shape::neutral(source) {
                    (lp.notes, lp.pattern)
                } else {
                    let notes = self.shaped(&lp.notes, &shape, source, c);
                    comp.base = lp.notes;
                    (notes, lp.pattern)
                }
            }
            None => (c.notes.clone(), c.pattern.clone()),
        };
        self.execute(Command::SetComposer { clip: c.id, edit, composer: Some(comp), notes, pattern });
        self.ui_dirty = true;
    }

    /// The composer with the clip's own (unshaped) notes kept, when they are the ones playing.
    fn composer_keeping(&self, c: &MidiClip) -> Composer {
        let mut comp = c.composer.clone().unwrap_or_default();
        if comp.playing.is_none() {
            let (base, _, shape) = self.shape_state(c);
            if shape == Shape::neutral(None) {
                comp.set_shape(None, shape);
            }
            comp.kept = base;
            comp.kept_pattern = c.pattern.clone();
        }
        comp
    }

    /// The button: a new set of six for the shown part; the first plays. The set follows the
    /// Controls and what the description says; its genre wins over the Genre field's.
    pub fn composer_create(&mut self) {
        let Some(c) = self.composer_clip() else { return };
        let text = if self.composer_ui.quick { "" } else { self.composer_ui.text.trim() };
        if !text.is_empty() && self.provider.available() {
            self.composer_ask(&c);
            return;
        }
        let text = text.to_string();
        let mut comp = self.composer_keeping(&c);
        let part = if Self::is_drum_clip(&c) { None } else { Some(comp.part) };
        let wish = self.read_wish(&text, part);
        let set = comp.set_for(part).map_or(0, |m| m.set + 1);
        comp.made.retain(|m| m.part != part);
        let made = MadeSet {
            part,
            genre: wish.genre.unwrap_or(comp.genre),
            set,
            last: 0,
            controls: comp.controls.plus(wish.controls),
            style: wish.style,
        };
        comp.made.push(made);
        comp.playing = Some(0);
        let first = self.set_patterns(&c, made).into_iter().next();
        self.composer_ui.keys = Some((c.id, self.press_epoch));
        self.commit_composer(&c, ComposerEdit::Create, comp, first);
    }

    /// What a description says by its words, with a note when that is nothing.
    pub(crate) fn read_wish(&mut self, text: &str, part: Option<PartType>) -> steer::Wish {
        let wish = steer::read_wish(text, part);
        if wish.is_empty() && !text.trim().is_empty() {
            self.set_status(
                "Create found no genre, style or feel in the description. With an API key the Assistant reads whole sentences.",
                6,
            );
        }
        wish
    }

    /// The Assistant writes the part (in Assist mode, whatever the panel's): told the clip, Type, Genre and Controls.
    fn composer_ask(&mut self, c: &MidiClip) {
        let text = self.composer_ui.text.trim().to_string();
        let comp = c.composer.clone().unwrap_or_default();
        let drums = Self::is_drum_clip(c);
        let kind = if drums { "drum groove".into() } else { format!("{} part", comp.part.label().to_lowercase()) };
        let genre = if comp.genre == 0 { String::new() } else { format!(" in a {} style", library::GENRES[comp.genre as usize]) };
        let controls = controls_said(Self::controls_of(drums), &comp.controls);
        self.ask_about_clip(c.id);
        if self.assistant_do(&format!("Write a {kind}{genre}{controls} in this clip, in place of its notes: {text}")) {
            self.composer_ui.text.clear();
        }
        self.ui_dirty = true;
    }

    /// The strip's menu (`WAYS`).
    pub(crate) fn composer_way(&mut self, quick: bool) {
        self.composer_ui.quick = quick;
        self.ui_dirty = true;
    }

    pub fn composer_describe(&mut self, text: &str) {
        self.composer_ui.text = text.to_string();
        self.ui_dirty = true;
    }

    pub fn composer_controls_toggle(&mut self) {
        self.composer_ui.controls_open = !self.composer_ui.controls_open;
        self.ui_dirty = true;
    }

    fn controls_of(drums: bool) -> &'static [Control] {
        if drums { &Control::DRUMS } else { &Control::ALL }
    }

    /// A slider of the Controls (`control_op`): a drag is one undo step, a double-click centres it.
    /// The list stays as it is; the next Create follows.
    pub fn composer_control(&mut self, i: i32, op: i32, value: f32) {
        self.ui_dirty = true;
        if op == control_op::RELEASE {
            self.doc.seal_coalescing();
            return;
        }
        let Some(c) = self.composer_clip() else { return };
        let Some(&control) = Self::controls_of(Self::is_drum_clip(&c)).get(i.max(0) as usize) else { return };
        let mut comp = c.composer.clone().unwrap_or_default();
        let old: Controls = comp.controls;
        comp.controls.set(control, control_value(op, value));
        if comp.controls != old {
            self.execute(Command::SetComposer {
                clip: c.id,
                edit: ComposerEdit::Controls,
                composer: Some(comp),
                notes: c.notes.clone(),
                pattern: c.pattern.clone(),
            });
        }
        if op == control_op::RESET {
            self.doc.seal_coalescing();
        }
    }

    /// Who reads the description of a Detailed part (Patterns tab, Smart Fill box).
    pub(crate) fn push_words_hint(&self, s: &crate::Studio) {
        s.set_composer_words_hint(if self.provider.available() { "Ask the Assistant" } else { "In your own words" }.into());
    }

    pub(crate) fn push_composer_foot(&self, s: &crate::Studio, controls: &[(Control, i8)]) {
        let ui = &self.composer_ui;
        s.set_composer_quick(ui.quick);
        self.push_words_hint(s);
        if s.get_composer_text() != ui.text.as_str() {
            s.set_composer_text(ui.text.as_str().into());
        }
        s.set_composer_controls_open(ui.controls_open);
        push_controls(&ui.controls, controls);
    }

    /// Click a list row: it plays in place of the clip.
    pub fn composer_load(&mut self, row: usize) {
        let Some(c) = self.composer_clip() else { return };
        let Some(made) = Self::shown_set(&c) else { return };
        let Some(lp) = self.set_patterns(&c, made).into_iter().nth(row) else { return };
        self.composer_ui.keys = Some((c.id, self.press_epoch));
        let mut comp = self.composer_keeping(&c);
        if comp.playing == Some(row as u8) {
            return;
        }
        comp.playing = Some(row as u8);
        if let Some(m) = comp.made.iter_mut().find(|m| m.part == made.part) {
            m.last = row as u8;
        }
        self.commit_composer(&c, ComposerEdit::Load, comp, Some(lp));
    }

    /// ↑ or ↓ after the list was used: the row above or below plays. False when the key is not for
    /// the list.
    pub(crate) fn composer_key(&mut self, key: &str) -> bool {
        let step = match key {
            "Up" => -1,
            "Down" => 1,
            _ => return false,
        };
        let Some(c) = self.composer_clip().filter(|c| self.pr_visible() && self.composer_ui.keys == Some((c.id, self.press_epoch))) else {
            return false;
        };
        let Some(playing) = c.composer.and_then(|k| k.playing) else { return false };
        self.composer_load((playing as i32 + step).clamp(0, library::SET_SIZE as i32 - 1) as usize);
        true
    }

    /// The Keep pill of the row that plays: its notes, as they sound now, become the clip's own.
    pub fn composer_keep(&mut self) {
        let Some(c) = self.composer_clip() else { return };
        let Some(mut comp) = c.composer.clone().filter(|k| k.playing.is_some()) else { return };
        comp.playing = None;
        comp.kept.clear();
        comp.kept_pattern = None;
        comp.base.clear();
        comp.set_shape(None, Shape::neutral(None));
        self.commit_composer(&c, ComposerEdit::Keep, comp, None);
    }

    /// The card's Original pill: the kept notes play again.
    pub fn composer_original(&mut self) {
        let Some(c) = self.composer_clip() else { return };
        let Some(mut comp) = c.composer.clone().filter(|k| k.playing.is_some()) else { return };
        comp.playing = None;
        let kept = LibPattern { name: String::new(), notes: std::mem::take(&mut comp.kept), pattern: comp.kept_pattern.take() };
        self.commit_composer(&c, ComposerEdit::Original, comp, Some(kept));
    }

    /// Type field: show another part and play the row of it last played; a part with no
    /// set yet gets one at once (its first row plays).
    pub fn composer_type(&mut self, index: usize) {
        let Some(c) = self.composer_clip() else { return };
        let Some(&part) = PartType::ALL.get(index) else { return };
        let mut comp = self.composer_keeping(&c);
        if comp.part == part {
            return;
        }
        comp.part = part;
        let made = match comp.set_for(Some(part)) {
            Some(m) => m,
            None => {
                let m = MadeSet::first(Some(part), comp.genre);
                comp.made.push(m);
                m
            }
        };
        comp.playing = Some(made.last);
        let lp = self.set_patterns(&c, made).into_iter().nth(made.last as usize);
        self.commit_composer(&c, ComposerEdit::Type, comp, lp);
    }

    /// Genre field: the genre the next Create builds on.
    pub fn composer_genre(&mut self, index: usize) {
        let Some(c) = self.composer_clip() else { return };
        if index >= library::GENRES.len() {
            return;
        }
        let mut comp = c.composer.clone().unwrap_or_default();
        if comp.genre as usize == index {
            return;
        }
        comp.genre = index as u8;
        self.execute(Command::SetComposer {
            clip: c.id,
            edit: ComposerEdit::Genre,
            composer: Some(comp),
            notes: c.notes.clone(),
            pattern: c.pattern.clone(),
        });
        self.ui_dirty = true;
    }

    /// Active rows of the Type and Genre menus.
    pub fn composer_menu_active(&self, genre: bool) -> i32 {
        self.sidebar_view().map_or(0, |v| if genre { v.genre } else { v.part })
    }

    pub fn composer_is_drums(&self) -> bool {
        self.pr_clip().is_some_and(Self::is_drum_clip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dstudio_core::Project;

    #[test]
    fn arrows_step_through_the_patterns_and_keep_makes_one_the_clips_own() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, Project::default());
        let track = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).unwrap().id;
        c.select_track(track);
        let id = c.insert_and_open_midi_clip().unwrap();
        let playing = |c: &Controller| c.project().midi_clip(id).unwrap().composer.as_ref().and_then(|k| k.playing);
        assert!(!c.composer_key("Down"), "nothing to step through yet");
        c.composer_create();
        assert!(c.composer_key("Down") && c.composer_key("Down") && c.composer_key("Up"));
        assert_eq!(playing(&c), Some(1));
        c.press_epoch += 1;
        assert!(!c.composer_key("Down"), "a press elsewhere takes the arrows back");
        let heard = c.project().midi_clip(id).unwrap().notes.clone();
        c.composer_keep();
        let clip = c.project().midi_clip(id).unwrap();
        assert!(playing(&c).is_none() && clip.notes == heard && !heard.is_empty());
        assert_eq!(c.doc.undo_label(), Some("Keep Pattern"));
        c.composer_original();
        assert_eq!(c.project().midi_clip(id).unwrap().notes, heard, "there is nothing to go back to");
    }
}
