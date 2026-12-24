//! Questions about an edit: "Include automation?" after copying or moving clips, "Delete automation
//! too?" after deleting them, how to import several files, and where clips added to a folded group
//! go. Each has a setting (Settings › General › Automation, Files & projects) that "Remember my
//! choice" fills in, and that answers without asking when it isn't Ask.
//!
//! The automation questions come after the edit, under the clip: leaving one open changes nothing,
//! the next edit closes it, and the answer joins the edit's own undo step.

use crate::controller::{ClipboardItem, Controller, ImportTarget};
use crate::prefs::{Bring, ImportMany, IntoGroups};
use dstudio_core::clip_automation::{self, Carried, Place};
use dstudio_core::{ClipId, Command, PPQ, Ticks, Track, TrackId, TrackKind};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipEdit {
    Copy,
    Move,
    Delete,
}

/// Clips on their way into a group: each with the start it gets.
#[derive(Debug, Clone)]
pub enum Incoming {
    /// Clips dragged there from other tracks.
    Moved(Vec<(ClipId, Ticks)>),
    /// Copied clips.
    Pasted(Vec<(ClipboardItem, Ticks)>),
    /// Audio files, imported at the given time.
    Files(Vec<PathBuf>, Ticks),
}

#[derive(Debug, Clone)]
pub enum Question {
    /// `at` is the document revision the edit made: any later change closes the question.
    Automation {
        edit: ClipEdit,
        places: Vec<Place>,
        at: u64,
    },
    ImportMany {
        paths: Vec<PathBuf>,
        target: ImportTarget,
        at: Option<Ticks>,
    },
    IntoGroup {
        group: TrackId,
        clips: Incoming,
    },
}

#[derive(Debug, Clone)]
pub struct Ask {
    pub question: Question,
    pub remember: bool,
}

/// The names of the lanes in `places`, as read in a sentence: "volume", "volume and pan",
/// "volume, pan and 2 more".
fn lane_names(places: &[Place]) -> String {
    let mut names: Vec<String> = Vec::new();
    for (target, _) in places.iter().flat_map(|p| &p.from.lanes) {
        let name = target.labels().1.to_lowercase();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    match &names[..] {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [a, b, c] => format!("{a}, {b} and {c}"),
        [a, b, rest @ ..] => format!("{a}, {b} and {} more", rest.len()),
    }
}

/// What a question shows: title, text, its bold part and the rest, then the buttons (blue last).
#[derive(Debug, PartialEq)]
pub struct Shown {
    pub title: String,
    pub text: [String; 3],
    pub no: &'static str,
    pub yes: &'static str,
}

impl Question {
    pub fn shown(&self, group_name: &str) -> Shown {
        match self {
            Question::Automation { edit, places, .. } => {
                let one = places.len() == 1;
                let (title, text, tail, no, yes) = match (edit, one) {
                    (ClipEdit::Delete, _) => (
                        "Delete automation too?",
                        if one { "The deleted clip had automation for " } else { "The deleted clips had automation for " },
                        if one { " under it." } else { " under them." },
                        "Keep automation",
                        "Delete",
                    ),
                    (_, true) => ("Include automation?", "This clip contains automation for ", ".", "Don't include", "Include"),
                    (_, false) => ("Include automation?", "These clips contain automation for ", ".", "Don't include", "Include"),
                };
                Shown { title: title.into(), text: [text.into(), lane_names(places), tail.into()], no, yes }
            }
            Question::ImportMany { paths, .. } => Shown {
                title: format!("Import {} files", paths.len()),
                text: ["Put them on a track each, or one after the other on one track?".into(), String::new(), String::new()],
                no: "Separate tracks",
                yes: "One track",
            },
            Question::IntoGroup { .. } => Shown {
                title: "Add to this group?".into(),
                text: ["Use the tracks already in ".into(), group_name.into(), " or make new ones?".into()],
                no: "New tracks",
                yes: "Existing tracks",
            },
        }
    }
}

impl Controller {
    // ---------------------------------------------------------------- automation under clips

    /// The automation under each of `clips` that has some, read before an edit moves or deletes them.
    pub(crate) fn automation_under(&self, clips: &[ClipId]) -> Vec<(ClipId, Carried)> {
        clips.iter().filter_map(|&id| Some((id, self.carried(id)?))).collect()
    }

    /// Track, start and length of a clip.
    fn clip_span(&self, id: ClipId) -> Option<(TrackId, Ticks, Ticks)> {
        let p = self.project();
        if let Some((t, c)) = p.find_midi_clip(id) {
            let c = &p.tracks[t].midi_clips[c];
            return Some((p.tracks[t].id, c.start, c.length));
        }
        p.find_clip(id).map(|(t, c)| {
            let c = &p.tracks[t].clips[c];
            (p.tracks[t].id, c.start, p.clip_length_ticks(c))
        })
    }

    pub(crate) fn carried(&self, id: ClipId) -> Option<Carried> {
        let (track, start, length) = self.clip_span(id)?;
        clip_automation::carry(self.project(), track, start, length)
    }

    /// After clips moved: `before` is their [automation_under](Self::automation_under).
    pub(crate) fn automation_moved(&mut self, before: Vec<(ClipId, Carried)>) {
        let places = before
            .into_iter()
            .filter_map(|(id, from)| {
                let (track, start, _) = self.clip_span(id)?;
                ((track, start) != (from.track, from.start)).then_some(Place { from, to: Some((track, start)), clear: true })
            })
            .collect();
        self.offer_automation(ClipEdit::Move, places);
    }

    /// After clips were deleted.
    pub(crate) fn automation_deleted(&mut self, before: Vec<(ClipId, Carried)>) {
        let places = before.into_iter().map(|(_, from)| Place { from, to: None, clear: true }).collect();
        self.offer_automation(ClipEdit::Delete, places);
    }

    /// After clips were copied: each copy with the automation under its original.
    pub(crate) fn automation_copied(&mut self, copies: Vec<(ClipId, Carried)>) {
        let places = copies
            .into_iter()
            .filter_map(|(id, from)| self.clip_span(id).map(|(track, start, _)| Place { from, to: Some((track, start)), clear: false }))
            .collect();
        self.offer_automation(ClipEdit::Copy, places);
    }

    fn automation_command(&self, places: &[Place]) -> Option<Command> {
        clip_automation::bring(self.project(), places, &|track, target| self.static_value(Some(track), target))
    }

    /// Bring the automation, ask, or leave it, as the setting for `edit` says. Nothing to ask when
    /// the lanes would stay as they are.
    fn offer_automation(&mut self, edit: ClipEdit, places: Vec<Place>) {
        if places.is_empty() || self.automation_command(&places).is_none() {
            return;
        }
        let g = &self.settings.prefs.general;
        match match edit {
            ClipEdit::Copy => g.copy_automation,
            ClipEdit::Move => g.move_automation,
            ClipEdit::Delete => g.delete_automation,
        } {
            Bring::Always => self.bring_automation(&places),
            Bring::Ask => self.ask_open(Question::Automation { edit, places, at: self.doc.revision() }),
            Bring::Never => {}
        }
    }

    fn bring_automation(&mut self, places: &[Place]) {
        let Some(cmd) = self.automation_command(places) else { return };
        match self.doc.amend(cmd) {
            Ok(()) => self.after_change(),
            Err(e) => self.set_status(format!("Edit rejected: {e}"), 4),
        }
    }

    // ---------------------------------------------------------------- importing

    /// Import audio files as clips: one as [import_files](Self::import_files) does; several on a
    /// track each or on one track, as "When importing multiple files" says. ⌘ (Ctrl) held while
    /// dropping them gives the other of the two.
    pub fn import_many(&mut self, paths: Vec<PathBuf>, target: ImportTarget, at: Option<Ticks>, other: bool) {
        if paths.len() < 2 {
            return self.import_files(paths, target, at);
        }
        let one_track = match (self.settings.prefs.general.import_many, other) {
            (ImportMany::Ask, _) => return self.ask_open(Question::ImportMany { paths, target, at }),
            (ImportMany::SeparateTracks, other) => other,
            (ImportMany::OneTrack, other) => !other,
        };
        self.import_some(paths, target, at, one_track);
    }

    fn import_some(&mut self, paths: Vec<PathBuf>, target: ImportTarget, at: Option<Ticks>, one_track: bool) {
        if one_track { self.import_in_a_row(paths, target, at) } else { self.import_files(paths, target, at) }
    }

    // ---------------------------------------------------------------- into a folded group

    /// The folded group whose row is at lane height `y`.
    pub(crate) fn folded_group_at(&self, y: f32) -> Option<TrackId> {
        let t = self.view.track_at(y).and_then(|i| self.project().tracks.get(i))?;
        self.is_folded_group(t.id).then_some(t.id)
    }

    pub(crate) fn is_folded_group(&self, id: TrackId) -> bool {
        self.collapsed.contains(&id) && self.project().track(id).is_some_and(Track::is_group)
    }

    /// Put clips or audio files into folded group `group`, on its tracks or on new ones, as "When
    /// adding clips to track groups" says. A group without a track for them gets new ones.
    pub(crate) fn add_to_group(&mut self, group: TrackId, clips: Incoming) {
        let kinds = self.incoming_tracks(&clips);
        let fits = self.project().group_members(group).any(|t| kinds.iter().any(|(_, k)| *k == t.kind));
        match self.settings.prefs.general.into_groups {
            IntoGroups::Ask if fits => self.ask_open(Question::IntoGroup { group, clips }),
            IntoGroups::ExistingTracks if fits => self.place_in_group(group, clips, false),
            _ => self.place_in_group(group, clips, true),
        }
    }

    /// The tracks the clips come from, in the order they come, with their kinds.
    fn incoming_tracks(&self, clips: &Incoming) -> Vec<(TrackId, TrackKind)> {
        let p = self.project();
        let mut v: Vec<(TrackId, TrackKind)> = Vec::new();
        let mut add = |t: (TrackId, TrackKind)| {
            if !v.contains(&t) {
                v.push(t);
            }
        };
        match clips {
            Incoming::Moved(m) => {
                let mut from: Vec<usize> = m.iter().filter_map(|(id, _)| p.track_index(self.clip_track(*id)?)).collect();
                from.sort();
                from.into_iter().for_each(|i| add((p.tracks[i].id, p.tracks[i].kind)));
            }
            Incoming::Pasted(items) => items.iter().for_each(|(item, _)| add(item.track())),
            Incoming::Files(..) => add((TrackId(0), TrackKind::Audio)),
        }
        v
    }

    fn place_in_group(&mut self, group: TrackId, clips: Incoming, new_tracks: bool) {
        if let Incoming::Files(paths, at) = clips {
            let first = self.project().group_members(group).find(|t| t.kind == TrackKind::Audio).map(|t| t.id);
            let target = first.filter(|_| !new_tracks).map_or(ImportTarget::NewInGroup(group), ImportTarget::Track);
            return self.import_files(paths, target, Some(at));
        }
        let p = self.project();
        // Each track the clips come from gets one in the group: its next track of that kind, or a new one.
        let mut next = p.next_id;
        let mut commands = Vec::new();
        let mut free: Vec<(TrackId, TrackKind)> =
            if new_tracks { Vec::new() } else { p.group_members(group).map(|t| (t.id, t.kind)).collect() };
        let mut index = p.group_members(group).filter_map(|t| p.track_index(t.id)).max().or_else(|| p.track_index(group)).unwrap_or(0);
        let mut goes = Vec::new();
        for (from, kind) in self.incoming_tracks(&clips) {
            let to = match free.iter().position(|(_, k)| *k == kind) {
                Some(i) => free.remove(i).0,
                None => {
                    let id = TrackId(next);
                    next += 1;
                    index += 1;
                    let like = p.track(from);
                    let name = like.map_or(if kind == TrackKind::Audio { "Audio" } else { "Instrument" }, |t| t.name.as_str());
                    let mut track = Track::new(id, kind, name, crate::controller::next_track_color(p));
                    track.output = Some(group);
                    if kind == TrackKind::Instrument
                        && let Some(t) = like
                    {
                        track.synth = t.synth.clone();
                    }
                    commands.push(Command::AddTrack { index: Some(index), track });
                    id
                }
            };
            goes.push((from, to));
        }
        let to = |from: TrackId| goes.iter().find(|g| g.0 == from).map(|g| g.1);
        match clips {
            Incoming::Moved(moved) => {
                let ids: Vec<ClipId> = moved.iter().map(|m| m.0).collect();
                let before = self.automation_under(&ids);
                for &(clip, start) in &moved {
                    let Some(track) = self.clip_track(clip).and_then(to) else { continue };
                    let midi = p.find_midi_clip(clip).is_some();
                    commands.push(if midi {
                        Command::MoveMidiClip { clip, track, start }
                    } else {
                        Command::MoveClip { clip, track, start }
                    });
                }
                if self.execute(Command::Batch { label: "Move Clips to Group".into(), commands }) {
                    self.set_clip_selection(ids);
                    self.automation_moved(before);
                }
            }
            Incoming::Pasted(items) => {
                let mut copies = Vec::new();
                let mut ids = Vec::new();
                for (item, start) in items {
                    let (from, id) = (item.track().0, ClipId(next));
                    let Some(track) = to(from) else { continue };
                    next += 1;
                    ids.push(id);
                    copies.extend(self.clipboard_automation.get(&item.clip()).map(|c| (id, c.clone())));
                    commands.push(match item {
                        ClipboardItem::Audio { clip, .. } => Command::AddClip { track, clip: dstudio_core::Clip { id, start, ..clip } },
                        ClipboardItem::Midi { clip, .. } => {
                            Command::AddMidiClip { track, clip: dstudio_core::MidiClip { id, start, ..clip } }
                        }
                    });
                }
                if self.execute(Command::Batch { label: "Paste Clips into Group".into(), commands }) {
                    self.set_clip_selection(ids);
                    self.automation_copied(copies);
                }
            }
            Incoming::Files(..) => {}
        }
    }

    // ---------------------------------------------------------------- the question itself

    fn ask_open(&mut self, question: Question) {
        self.ask = Some(Ask { question, remember: false });
        self.ui_dirty = true;
    }

    pub fn ask_dismiss(&mut self) {
        if self.ask.take().is_some() {
            self.ui_dirty = true;
        }
    }

    pub fn ask_toggle_remember(&mut self) {
        if let Some(a) = &mut self.ask {
            a.remember = !a.remember;
            self.ui_dirty = true;
        }
    }

    /// The edit an automation question is about is no longer the last one: close it.
    pub(crate) fn ask_edited(&mut self) {
        if matches!(&self.ask, Some(Ask { question: Question::Automation { at, .. }, .. }) if *at != self.doc.revision()) {
            self.ask_dismiss();
        }
    }

    /// The blue button (`yes`) or the other one.
    pub fn ask_answer(&mut self, yes: bool) {
        let Some(Ask { question, remember }) = self.ask.take() else { return };
        self.ui_dirty = true;
        if remember {
            let g = &mut self.settings.prefs.general;
            let bring = if yes { Bring::Always } else { Bring::Never };
            match &question {
                Question::Automation { edit: ClipEdit::Copy, .. } => g.copy_automation = bring,
                Question::Automation { edit: ClipEdit::Move, .. } => g.move_automation = bring,
                Question::Automation { edit: ClipEdit::Delete, .. } => g.delete_automation = bring,
                Question::ImportMany { .. } => g.import_many = if yes { ImportMany::OneTrack } else { ImportMany::SeparateTracks },
                Question::IntoGroup { .. } => g.into_groups = if yes { IntoGroups::ExistingTracks } else { IntoGroups::NewTracks },
            }
            self.save_prefs();
        }
        match question {
            Question::Automation { places, .. } if yes => self.bring_automation(&places),
            Question::Automation { .. } => {}
            Question::ImportMany { paths, target, at } => self.import_some(paths, target, at, yes),
            Question::IntoGroup { group, clips } => self.place_in_group(group, clips, !yes),
        }
    }

    /// Where an automation question goes (lane coordinates): the middle of its clip and the bottom
    /// of its row. None: the middle of the window.
    fn ask_place(&self, q: &Question) -> Option<(f32, f32)> {
        let Question::Automation { places, .. } = q else { return None };
        let place = places.first()?;
        let (track, start) = place.to.unwrap_or((place.from.track, place.from.start));
        let v = &self.view;
        let i = self.project().track_index(track)?;
        let x = v.x_of((start + place.from.length / 2) as f64 / PPQ as f64).clamp(0.0, self.lanes_size.0);
        Some((x, (v.track_top(i) + v.pitch(i)).max(v.tracks_top())))
    }

    pub(crate) fn push_ask(&self, s: &crate::Studio) {
        s.set_ask_open(self.ask.is_some());
        let Some(a) = &self.ask else { return };
        let group = match &a.question {
            Question::IntoGroup { group, .. } => self.project().track(*group).map_or("", |t| t.name.as_str()),
            _ => "",
        };
        let Shown { title, text: [text, bold, tail], no, yes } = a.question.shown(group);
        s.set_ask_title(title.into());
        s.set_ask_text(text.into());
        s.set_ask_bold(bold.into());
        s.set_ask_tail(tail.into());
        s.set_ask_no(no.into());
        s.set_ask_yes(yes.into());
        s.set_ask_remember(a.remember);
        let (x, y) = self.ask_place(&a.question).unwrap_or((-1.0, -1.0));
        s.set_ask_x(x);
        s.set_ask_y(y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dstudio_core::automation::{AutoPoint, AutomationLane, AutomationTarget};
    use dstudio_core::{MidiClip, Project};
    use std::sync::Arc;

    /// The default project with a one-bar MIDI clip at bar 1 of its instrument track, over a volume lane.
    fn controller() -> (Controller, TrackId, ClipId) {
        let engine = Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, Project::default());
        let track = c.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument).unwrap().id;
        let id = ClipId(c.project().next_id);
        assert!(c.execute(Command::AddMidiClip { track, clip: MidiClip { id, ..MidiClip::empty(0, 4 * PPQ) } }));
        let point = |beat: i64, value| AutoPoint { time: beat * PPQ, value, curve: 0.0 };
        let target = AutomationTarget::Volume;
        let lane = AutomationLane { target: target.clone(), enabled: true, points: vec![point(0, -12.0), point(4, 0.0)] };
        assert!(c.execute(Command::SetAutomationLane { track: Some(track), target, lane: Some(lane) }));
        c.select_clip(Some(id));
        (c, track, id)
    }

    fn last_point(c: &Controller, track: TrackId) -> Ticks {
        c.project().track(track).unwrap().automation[0].points.iter().filter(|p| p.time % PPQ == 0).map(|p| p.time / PPQ).max().unwrap()
    }

    #[test]
    fn the_answer_joins_the_edits_undo_step_and_is_remembered() {
        let (mut c, track, _) = controller();
        c.duplicate_clip();
        assert!(c.ask.is_some() && last_point(&c, track) == 4, "asked, nothing brought yet");
        c.ask_toggle_remember();
        let steps = c.doc.undo_depth();
        c.ask_answer(true);
        assert_eq!((last_point(&c, track), c.doc.undo_depth()), (8, steps));
        assert_eq!(c.settings.prefs.general.copy_automation, Bring::Always);
        c.undo();
        assert_eq!((last_point(&c, track), c.project().track(track).unwrap().midi_clips.len()), (4, 1), "one step took both back");
        c.redo();
        assert_eq!(last_point(&c, track), 8);
        // Always: no question.
        let copy = c.project().track(track).unwrap().midi_clips.iter().find(|m| m.start == 4 * PPQ).unwrap().id;
        c.select_clip(Some(copy));
        c.duplicate_clip();
        assert!(c.ask.is_none() && last_point(&c, track) == 12);
    }

    #[test]
    fn another_edit_closes_the_question() {
        let (mut c, track, _) = controller();
        c.delete_selection();
        assert!(matches!(&c.ask, Some(Ask { question: Question::Automation { edit: ClipEdit::Delete, .. }, .. })));
        c.toggle_mute(track);
        assert!(c.ask.is_none());
        c.ask_answer(true);
        assert_eq!(last_point(&c, track), 4, "an answer after that does nothing");
    }

    #[test]
    fn a_folded_group_takes_clips_on_its_tracks_or_new_ones() {
        let (mut c, track, id) = controller();
        c.settings.prefs.general.move_automation = Bring::Never;
        c.settings.prefs.general.copy_automation = Bring::Never;
        let inside = c.add_instrument_track().unwrap();
        let group = c.group_tracks(&[inside]).unwrap();
        c.toggle_group_folded(group);
        c.set_clip_selection(vec![id]);
        c.drop_clips_in_group(id, 4 * PPQ, group);
        assert!(matches!(&c.ask, Some(Ask { question: Question::IntoGroup { .. }, .. })));
        c.ask_answer(true);
        let clips = |c: &Controller, t: TrackId| c.project().track(t).unwrap().midi_clips.iter().map(|m| m.start / PPQ).collect::<Vec<_>>();
        assert_eq!((clips(&c, track), clips(&c, inside)), (vec![], vec![4]), "moved onto the group's track");
        // Copied back in with New tracks: the group gets one more track, right after its own.
        c.settings.prefs.general.into_groups = IntoGroups::NewTracks;
        c.set_clip_selection(vec![id]);
        assert!(c.copy_clip());
        c.select_track(group);
        c.paste_clip();
        let members: Vec<_> = c.project().group_members(group).map(|t| (t.id == inside, t.midi_clips.len())).collect();
        assert_eq!(members, [(true, 1), (false, 1)]);
    }

    #[test]
    fn questions_name_the_lanes() {
        let place = |targets: &[AutomationTarget]| Place {
            from: Carried { track: TrackId(1), start: 0, length: PPQ, lanes: targets.iter().map(|t| (t.clone(), Vec::new())).collect() },
            to: None,
            clear: true,
        };
        use AutomationTarget::{Mute, Pan, Trim, Volume};
        assert_eq!(lane_names(&[place(&[Volume])]), "volume");
        assert_eq!(lane_names(&[place(&[Volume, Pan]), place(&[Pan])]), "volume and pan");
        assert_eq!(lane_names(&[place(&[Volume, Pan, Mute, Trim])]), "volume, pan and 2 more");
    }
}
