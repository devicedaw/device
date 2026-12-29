//! Several selected tracks: ⌘-click a track header or a mixer strip to add it or take it out,
//! ⇧-click for all the tracks up to it. One of them, `Controller::selected_track`, is the track the
//! bottom panel shows. What you do to one of them (group, duplicate, delete, fold, colour, M S R I,
//! volume, pan, dragging the header) is done to all, as one undo step.

use crate::controller::Controller;
use dstudio_core::command::MAX_GAIN;
use dstudio_core::{AutomationTarget, ColorIndex, Command, Project, Track, TrackId, TrackKind, db_to_gain, gain_to_db};

/// The tracks of `ids` that are not inside another of them, in track order.
pub fn outermost(p: &Project, ids: &[TrackId]) -> Vec<TrackId> {
    let outer = |t: &&Track| ids.contains(&t.id) && !p.groups_around(t).any(|g| ids.contains(&g.id));
    p.tracks.iter().filter(outer).map(|t| t.id).collect()
}

/// The buttons of a track that switch every selected track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Switch {
    Mute,
    Solo,
    Arm,
    Monitor,
}

/// A drag of a fader or a pan knob that moves the other selected tracks along.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkedDrag {
    lead: TrackId,
    pan: bool,
    /// Every track's value when it began: dB, or −1 to 1.
    from: Vec<(TrackId, f32)>,
}

/// The level that counts as silence, where the faders end.
const SILENT_DB: f32 = -60.0;

impl Controller {
    /// The selected tracks in track order, the one the bottom panel shows included.
    pub fn selected_tracks(&self) -> Vec<TrackId> {
        let Some(lead) = self.selected_track else { return Vec::new() };
        if lead == TrackId::MASTER {
            return vec![lead];
        }
        self.project().tracks.iter().map(|t| t.id).filter(|&t| self.is_track_selected(t)).collect()
    }

    pub fn is_track_selected(&self, id: TrackId) -> bool {
        // The others were selected beside one track: with another one selected they are not.
        self.selected_track.is_some_and(|lead| id == lead || (self.also_tracks.0 == Some(lead) && self.also_tracks.1.contains(&id)))
    }

    /// The tracks that an edit of `id` changes: all selected ones when it is one of them.
    pub fn tracks_with(&self, id: TrackId) -> Vec<TrackId> {
        if self.is_track_selected(id) { self.selected_tracks() } else { vec![id] }
    }

    /// Select `lead`, with `others` beside it.
    pub(crate) fn select_tracks(&mut self, lead: TrackId, others: Vec<TrackId>) {
        self.select_track(lead);
        self.also_tracks = (Some(lead), others);
        self.ui_dirty = true;
    }

    /// A click on a track header or a mixer strip, with ⌘ (`toggle`) or ⇧ (`range`) held.
    pub fn track_click(&mut self, id: TrackId, toggle: bool, range: bool) {
        let lead = match self.selected_track {
            Some(lead) if (toggle || range) && lead != TrackId::MASTER && id != TrackId::MASTER => lead,
            _ => return self.select_track(id),
        };
        let mut now = self.selected_tracks();
        if range {
            let p = self.project();
            let shown: Vec<TrackId> = p.tracks.iter().filter(|t| !self.hidden_by_fold(t)).map(|t| t.id).collect();
            let place = |id| shown.iter().position(|&t| t == id);
            if let (Some(a), Some(b)) = (place(lead), place(id)) {
                self.select_tracks(lead, shown[a.min(b)..=a.max(b)].to_vec());
            }
        } else if !now.contains(&id) {
            self.select_tracks(id, now);
        } else if now.len() > 1 {
            now.retain(|&t| t != id);
            self.select_tracks(if id == lead { now[0] } else { lead }, now);
        }
    }

    /// The M, S, R or I button of track `id`, or its key: on or off for all the tracks it is
    /// selected with.
    pub fn switch_track(&mut self, id: TrackId, switch: Switch) {
        let ids = self.tracks_with(id);
        if ids.len() < 2 {
            return match switch {
                Switch::Mute => self.toggle_mute(id),
                Switch::Solo => self.toggle_solo(id),
                Switch::Arm => self.toggle_arm(id),
                Switch::Monitor => self.toggle_monitor(id),
            };
        }
        let on = |c: &Controller, t: &Track| match switch {
            Switch::Mute => c.switch_now(Some(t.id), &AutomationTarget::Mute, t.mute),
            Switch::Solo => t.solo,
            Switch::Arm => t.arm,
            Switch::Monitor => t.monitor,
        };
        let p = self.project();
        let Some(was) = p.track(id).map(|t| on(self, t)) else { return };
        // Buses have no R and no I.
        let has = |t: &Track| matches!(switch, Switch::Mute | Switch::Solo) || !t.is_bus();
        let turned: Vec<(TrackId, TrackKind, bool)> =
            ids.iter().filter_map(|&t| p.track(t)).filter(|t| has(t) && on(self, t) == was).map(|t| (t.id, t.kind, t.mute)).collect();
        if switch == Switch::Arm && self.midi_in.pass.is_some() && turned.iter().any(|(_, kind, _)| *kind == TrackKind::Instrument) {
            self.set_status("Stop recording to arm or disarm instrument tracks", 4);
            return;
        }
        let mut commands = Vec::new();
        for (track, _, mute) in turned {
            commands.push(match switch {
                // A track whose mute is automated takes it there.
                Switch::Mute if self.auto_switch(Some(track), AutomationTarget::Mute, mute) => continue,
                Switch::Mute => Command::SetTrackMute { track, mute: !was },
                Switch::Solo => Command::SetTrackSolo { track, solo: !was },
                Switch::Arm => Command::SetTrackArm { track, arm: !was },
                Switch::Monitor => Command::SetTrackMonitor { track, monitor: !was },
            });
        }
        let label = match switch {
            Switch::Mute => "Mute Tracks",
            Switch::Solo => "Solo Tracks",
            Switch::Arm => "Arm Tracks",
            Switch::Monitor => "Monitor Tracks",
        };
        if !commands.is_empty() {
            self.execute(Command::Batch { label: label.into(), commands });
        }
    }

    /// Volume of track `id`; the tracks it is selected with go up or down by as many dB. Until
    /// [`linked_drag_end`](Self::linked_drag_end) they keep the distance they started with, also
    /// past an end of the scale, and it is one undo step.
    pub fn set_linked_gain(&mut self, id: TrackId, gain: f32) {
        let Some(from) = self.linked_from(id, false, |t| gain_to_db(t.gain).max(SILENT_DB)) else {
            return self.set_track_gain(id, gain);
        };
        let lead = from.iter().find(|(t, _)| *t == id).map_or(SILENT_DB, |(_, db)| *db);
        let by = gain_to_db(gain).max(SILENT_DB) - lead;
        let mut commands = Vec::new();
        for (track, db) in from {
            // A silent track stays silent unless the one that is dragged was silent as well.
            let db = if db <= SILENT_DB && lead > SILENT_DB { SILENT_DB } else { db + by };
            let gain = if db <= SILENT_DB { 0.0 } else { db_to_gain(db).min(MAX_GAIN) };
            if !self.auto_intercept(Some(track), AutomationTarget::Volume, gain_to_db(gain)) {
                commands.push(Command::SetTrackGain { track, gain });
            }
        }
        self.set_linked(commands);
    }

    /// Pan of track `id`; the tracks it is selected with move as far.
    pub fn set_linked_pan(&mut self, id: TrackId, pan: f32) {
        let Some(from) = self.linked_from(id, true, |t| t.pan) else { return self.set_track_pan(id, pan) };
        let by = pan - from.iter().find(|(t, _)| *t == id).map_or(0.0, |(_, pan)| *pan);
        let mut commands = Vec::new();
        for (track, was) in from {
            let pan = ((was + by).clamp(-1.0, 1.0) * 100.0).round() / 100.0;
            if !self.auto_intercept(Some(track), AutomationTarget::Pan, pan) {
                commands.push(Command::SetTrackPan { track, pan });
            }
        }
        self.set_linked(commands);
    }

    /// The values that a drag of track `id` started from; None when it is not one of several
    /// selected tracks.
    fn linked_from(&mut self, id: TrackId, pan: bool, value: impl Fn(&Track) -> f32) -> Option<Vec<(TrackId, f32)>> {
        let ids = self.tracks_with(id);
        if ids.len() < 2 {
            return None;
        }
        let running = self
            .linked_drag
            .as_ref()
            .is_some_and(|d| d.lead == id && d.pan == pan && d.from.iter().map(|(t, _)| *t).eq(ids.iter().copied()));
        if !running {
            self.linked_drag_end();
            let from = ids.iter().filter_map(|&t| self.project().track(t)).map(|t| (t.id, value(t))).collect();
            self.linked_drag = Some(LinkedDrag { lead: id, pan, from });
        }
        self.linked_drag.as_ref().map(|d| d.from.clone())
    }

    fn set_linked(&mut self, commands: Vec<Command>) {
        let p = self.project();
        let changes = commands.iter().any(|c| match c {
            Command::SetTrackGain { track, gain } => p.track(*track).is_some_and(|t| (t.gain - gain).abs() > 1e-7),
            Command::SetTrackPan { track, pan } => p.track(*track).is_some_and(|t| t.pan != *pan),
            _ => false,
        });
        if changes
            && let Some(label) = commands.first().map(Command::label)
            && self.execute(Command::Batch { label, commands })
        {
            self.doc.hold_coalescing();
        }
    }

    /// The fader or the pan knob was let go: the next drag starts from the values as they are.
    pub fn linked_drag_end(&mut self) {
        if self.linked_drag.take().is_some() {
            self.doc.seal_coalescing();
        }
    }

    /// Colour `id` and the tracks it is selected with.
    pub fn set_track_colors(&mut self, id: TrackId, color: ColorIndex) {
        let changed = |t: &TrackId| self.project().track(*t).is_some_and(|t| t.color != color);
        let mut commands: Vec<Command> =
            self.tracks_with(id).into_iter().filter(changed).map(|track| Command::SetTrackColor { track, color }).collect();
        match commands.len() {
            0 => {}
            1 => {
                self.execute(commands.remove(0));
            }
            _ => {
                self.execute(Command::Batch { label: "Track Color Change".into(), commands });
            }
        }
    }

    /// Delete the selected tracks, a group with everything in it (Ungroup keeps its tracks).
    pub fn delete_tracks(&mut self) {
        let p = self.project();
        let ids = outermost(p, &self.selected_tracks());
        let Some(first) = ids.first().and_then(|&t| p.track_index(t)) else { return };
        // What is inside goes first: a group that is removed hands its tracks on.
        let all = ids.iter().flat_map(|&t| p.group_contents(t).map(|t| t.id).chain([t]));
        let mut commands: Vec<Command> = all.map(|track| Command::RemoveTrack { track }).collect();
        let done = if commands.len() == 1 {
            self.execute(commands.remove(0))
        } else {
            self.execute(Command::Batch { label: "Delete Tracks".into(), commands })
        };
        if done {
            let p = self.project();
            self.selected_track = p.tracks.get(first.min(p.tracks.len().saturating_sub(1))).map(|t| t.id);
            self.ui_dirty = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn four_tracks() -> (Controller, Vec<TrackId>) {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let tracks = (1..=4).map(|i| Track::new(TrackId(i), TrackKind::Audio, &format!("Track {i}"), ColorIndex(0))).collect();
        let p = Project { tracks, next_id: 5, ..Default::default() };
        let ids = p.tracks.iter().map(|t| t.id).collect();
        (Controller::new(engine, p), ids)
    }

    fn order(c: &Controller) -> Vec<u64> {
        c.project().tracks.iter().map(|t| t.id.0).collect()
    }

    #[test]
    fn clicks_add_take_out_and_span_tracks() {
        let (mut c, t) = four_tracks();
        c.track_click(t[3], false, false);
        c.track_click(t[1], true, false);
        assert_eq!((c.selected_tracks(), c.selected_track), (vec![t[1], t[3]], Some(t[1])), "the bottom panel shows the last one");
        c.track_click(t[1], true, false);
        assert_eq!((c.selected_tracks(), c.selected_track), (vec![t[3]], Some(t[3])));
        c.track_click(t[3], true, false);
        assert_eq!(c.selected_tracks(), [t[3]], "one always stays");
        c.track_click(t[1], false, true);
        assert_eq!((c.selected_tracks(), c.selected_track), (t[1..].to_vec(), Some(t[3])));
        c.track_click(t[2], false, true);
        assert_eq!(c.selected_tracks(), t[2..], "a second range starts where the first did");
        c.track_click(t[0], false, false);
        assert_eq!(c.selected_tracks(), [t[0]]);
    }

    #[test]
    fn deleting_a_group_takes_its_tracks_and_undo_selects_them_again() {
        let (mut c, t) = four_tracks();
        c.group_tracks(&t[1..3]);
        let group = c.selected_track.unwrap();
        c.select_track(group);
        c.delete_tracks();
        assert_eq!((order(&c), c.selected_track), (vec![1, 4], Some(t[3])), "the next track is selected");
        c.select_track(t[0]);
        c.undo();
        assert_eq!(order(&c), [1, group.0, 2, 3, 4]);
        assert_eq!((c.selected_tracks(), c.selected_track), (vec![group, t[1], t[2]], Some(group)));
    }

    #[test]
    fn record_arms_the_selected_tracks_first() {
        let (mut c, t) = four_tracks();
        c.select_tracks(t[1], vec![t[3]]);
        let armed = |c: &Controller| c.project().tracks.iter().filter(|t| t.arm).map(|t| t.id).collect::<Vec<_>>();
        c.record_toggle();
        assert_eq!((armed(&c), c.rec.recording), (vec![t[1], t[3]], false));
        assert_eq!(c.doc.undo_label(), Some("Arm Tracks"));
        c.record_toggle();
        assert_eq!(armed(&c), [t[1], t[3]], "the next one records on the armed tracks");
        c.undo();
        c.select_track(t[0]);
        c.record_toggle();
        assert!(armed(&c).is_empty(), "one selected track is ready as it is");
    }

    #[test]
    fn faders_and_pans_of_selected_tracks_keep_their_distance() {
        let (mut c, t) = four_tracks();
        c.set_track_gain(t[1], db_to_gain(-6.0));
        c.set_track_gain(t[3], 0.0);
        c.set_track_pan(t[2], 0.5);
        c.select_tracks(t[0], t[1..].to_vec());
        let db = |c: &Controller| c.project().tracks.iter().map(|t| gain_to_db(t.gain).max(SILENT_DB).round()).collect::<Vec<_>>();
        let start = db(&c);
        for to in [3.0, 6.0, -58.0, -10.0] {
            c.set_linked_gain(t[0], db_to_gain(to));
        }
        assert_eq!(db(&c), [-10.0, -16.0, -10.0, SILENT_DB], "as at the start, though the drag went past both ends");
        c.linked_drag_end();
        c.set_linked_gain(t[1], db_to_gain(-14.0));
        assert_eq!(db(&c), [-8.0, -14.0, -8.0, SILENT_DB]);
        c.linked_drag_end();
        c.undo();
        c.undo();
        assert_eq!(db(&c), start, "each drag is one step");

        c.set_linked_pan(t[0], -0.25);
        assert_eq!(c.project().tracks.iter().map(|t| t.pan).collect::<Vec<_>>(), [-0.25, -0.25, 0.25, -0.25]);
        c.linked_drag_end();
        c.select_track(t[0]);
        c.set_linked_pan(t[0], 0.0);
        assert_eq!(c.project().tracks[1].pan, -0.25, "alone when it is selected alone");
    }

    #[test]
    fn an_edit_of_one_selected_track_changes_all_in_one_step() {
        let (mut c, t) = four_tracks();
        c.select_tracks(t[1], vec![t[3]]);
        c.toggle_mute(t[3]);
        c.switch_track(t[1], Switch::Mute);
        let muted = |c: &Controller| c.project().tracks.iter().map(|t| t.mute).collect::<Vec<_>>();
        assert_eq!(muted(&c), [false, true, false, true], "to the state the clicked one gets");
        c.switch_track(t[0], Switch::Mute);
        assert_eq!(muted(&c), [true, true, false, true], "a track that isn't selected changes alone");
        c.set_track_colors(t[1], ColorIndex(6));
        assert_eq!(c.project().tracks.iter().map(|t| t.color.0).collect::<Vec<_>>(), [0, 6, 0, 6]);

        c.drop_track(t[3], 0, None);
        assert_eq!(order(&c), [2, 4, 1, 3], "dragged together, in their order");
        c.undo();
        c.duplicate_tracks(t[1], false);
        assert_eq!(order(&c), [1, 2, 5, 3, 4, 6], "each copy below its track");
        assert_eq!(c.selected_tracks(), [TrackId(5), TrackId(6)]);
        c.delete_tracks();
        assert_eq!(order(&c), [1, 2, 3, 4]);

        c.select_tracks(t[1], vec![t[3]]);
        let g = c.group_tracks(&c.selected_tracks()).unwrap();
        assert_eq!(c.project().group_members(g).map(|t| t.id).collect::<Vec<_>>(), [t[1], t[3]]);
        c.undo();
        assert_eq!(order(&c), [1, 2, 3, 4]);
    }

    #[test]
    fn u_folds_the_selected_tracks_to_one_line_and_a_drag_opens_one() {
        let (mut c, t) = four_tracks();
        c.lanes_size = (1000.0, 600.0);
        let rows = |c: &mut Controller| {
            c.auto_sync_view();
            c.view.pitches.clone()
        };
        let (line, row) = (crate::timeline::MIN_TRACK_PITCH, crate::timeline::TRACK_PITCH);
        c.track_click(t[0], false, false);
        c.track_click(t[1], true, false);
        c.slim_selected_tracks();
        assert_eq!(rows(&mut c), [line, line, row, row]);
        assert_eq!(c.doc.undo_depth(), 0, "a view setting");
        // The row height slider works on the open rows.
        c.timeline_zoom_reset(0);
        assert_eq!(rows(&mut c)[..2], [line, line]);
        // Automation needs taller rows.
        c.auto_toggle_shown();
        assert_eq!(rows(&mut c)[..2], [crate::timeline::MIN_AUTO_PITCH; 2]);
        c.auto_toggle_shown();
        assert_eq!(rows(&mut c)[..2], [line, line]);

        let id = t[1].0 as i32;
        c.track_resize_drag(id, 0, 100.0);
        c.track_resize_drag(id, 2, 100.0);
        assert_eq!(rows(&mut c)[1], line, "a click on the edge changes nothing");
        c.track_resize_drag(id, 0, 100.0);
        c.track_resize_drag(id, 1, 120.4);
        c.track_resize_drag(id, 2, 120.4);
        assert!((rows(&mut c)[1] - 37.4).abs() < 0.01);
        c.track_click(t[0], false, false);
        c.slim_selected_tracks();
        assert_eq!(rows(&mut c)[0], row);
    }
}
