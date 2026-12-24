//! The Tempo and Chords rows (spec 035): two rows between the ruler and the first track, shown by
//! the button beside "Add track".
//!
//! - Tempo: the tempo map as a line. A double-click adds a point, a drag moves it (time and BPM),
//!   Delete removes the selected one. A new point joins its neighbours with ramps. The right-click
//!   menu sets a point's tempo by typing, makes it ramp or hold, or flattens the map to one tempo.
//!   The same map is the master row's "Song › Tempo" automation lane (src/automation.rs).
//! - Chords: the chord track (`dstudio_core::chord`). A double-click adds a chord or opens one in
//!   the chord editor (src/chord_editor.rs); chords drag, resize at both edges, split, duplicate,
//!   copy and paste. "Write chords" fills the row with what the song's MIDI clips play; an audio
//!   clip's menu has it too, to the row or to a new MIDI track.

use crate::AppWindow;
use crate::controller::{Controller, JobResult, MenuAction};
use crate::gpu::RectInst;
use crate::timeline::{self, Px, RULER_H, Scene};
use dstudio_core::chord::{self, ChordEvent, MIN_CHORD_LENGTH};
use dstudio_core::render_plan::{self, RenderMode};
use dstudio_core::{ClipId, Command, MidiClip, Note, PPQ, TempoPoint, Ticks, Track, TrackId, TrackKind};
use dstudio_engine::offline::{self, OfflineError, OfflineRender};
use slint::ComponentHandle as _;
use std::sync::atomic::{AtomicBool, AtomicUsize};
use std::time::{Duration, Instant};

/// Row heights (29 and 27 px at 100 % zoom).
pub const TEMPO_H: f32 = 24.65;
pub const CHORDS_H: f32 = 22.95;
/// Both rows.
pub const ROWS_H: f32 = TEMPO_H + CHORDS_H;
/// Room above and under the tempo line in its row.
const TEMPO_PAD: f32 = 5.0;
/// How near a tempo point or a chord's edge a press has to be.
const GRAB: f32 = 5.0;
const DOUBLE_CLICK: Duration = Duration::from_millis(450);

/// What the texture draws for the two rows (lane points).
#[derive(Debug, Clone, Default)]
pub struct SongRowsDraw {
    /// The tempo line's corners, left to right.
    pub line: Vec<(f32, f32)>,
    pub points: Vec<(f32, f32, bool)>,
    /// Chord blocks: x, width, selected.
    pub chords: Vec<(f32, f32, bool)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum ChordZone {
    Body,
    Left,
    Right,
}

#[derive(Debug, Clone)]
enum Gesture {
    /// Dragging tempo point `index` of `points` (the map with the point where it is now).
    Tempo { index: usize, points: Vec<TempoPoint>, x0: f32, y0: f32, from: TempoPoint, moved: bool },
    /// Moving the selected chords by `delta`, or an edge of one to `to`.
    Chords { grab: Ticks, zone: ChordZone, index: usize, x0: f32, delta: Ticks, moved: bool },
}

/// The number field over the Tempo row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TempoField {
    /// Set the tempo of this point.
    Point(usize),
    /// One tempo for the whole song.
    Flatten,
}

/// What a worker heard in an audio clip that lasts from `from` to `to`.
pub struct HeardChords {
    doc_epoch: u64,
    clip: ClipId,
    from: Ticks,
    to: Ticks,
    /// Onto a new instrument track instead of the chord track.
    new_track: bool,
    result: Result<Vec<ChordEvent>, OfflineError>,
}

/// View state of the two rows.
#[derive(Default)]
pub struct SongRows {
    pub shown: bool,
    /// The selected tempo point.
    pub tempo_sel: Option<usize>,
    /// Selected chords, by start time.
    pub chord_sel: Vec<Ticks>,
    gesture: Option<Gesture>,
    /// The Tempo row's scale in BPM (bottom, top) while a point is dragged.
    held_scale: Option<(f64, f64)>,
    last_down: Option<(Instant, f32, f32)>,
    /// Copied chords, starting at 0.
    pub clipboard: Vec<ChordEvent>,
    pub field: Option<TempoField>,
    /// Where the open row menu was opened (ticks), and in which row.
    pub menu: Option<(Ticks, bool)>,
    pub editor: Option<crate::chord_editor::ChordEditor>,
    /// An audio clip is being listened to for chords.
    listening: bool,
    pub draw: Option<SongRowsDraw>,
    /// Bumped when the number field opens: it then takes the tempo to edit.
    field_serial: i32,
    /// What the rows and the editor show.
    pub(crate) labels: std::rc::Rc<slint::VecModel<crate::ChordLabel>>,
    pub(crate) keys: crate::chord_editor::Keys,
    pub(crate) names: crate::chord_editor::Names,
    pub(crate) items: crate::chord_editor::Items,
}

/// The Tempo row's scale (bottom, top): the map's tempos on the next multiples of 5 BPM, at
/// least 10 BPM apart around a single tempo.
pub fn tempo_range(bpms: impl Iterator<Item = f64>) -> (f64, f64) {
    let (lo, hi) = bpms.fold((f64::MAX, f64::MIN), |(l, h), b| (l.min(b), h.max(b)));
    if lo > hi {
        return (115.0, 125.0);
    }
    let (lo, hi) = ((lo / 5.0).floor() * 5.0, (hi / 5.0).ceil() * 5.0);
    if hi - lo < 5.0 { (lo - 5.0, hi + 5.0) } else { (lo, hi) }
}

/// `points` with a point at `at` on the line, which ramps to its neighbours. The first change of a
/// song also gets a point at bar 1 with the song tempo. Returns the new point's index.
pub fn add_tempo_point(points: &[TempoPoint], song_bpm: f64, at: Ticks) -> (Vec<TempoPoint>, usize) {
    let map = dstudio_core::TempoMap::new(song_bpm, points);
    let mut out = points.to_vec();
    if out.first().is_none_or(|p| p.time > 0) {
        out.insert(0, TempoPoint { time: 0, bpm: map.first_bpm(), ramp: points.is_empty() });
    }
    if let Ok(i) = out.binary_search_by_key(&at, |p| p.time) {
        return (out, i);
    }
    let i = out.partition_point(|p| p.time < at);
    let bpm = (map.bpm_at(at as f64) * 100.0).round() / 100.0;
    out[i - 1].ramp = true;
    out.insert(i, TempoPoint { time: at, bpm, ramp: true });
    (out, i)
}

impl Controller {
    pub fn song_rows_toggle(&mut self) {
        self.song_rows.shown = !self.song_rows.shown;
        self.song_rows.gesture = None;
        self.song_rows.field = None;
        self.song_rows.editor = None;
        self.song_rows_sync_view();
        self.ui_dirty = true;
    }

    /// The rows' height in the view (scrolling and hit tests go by it).
    pub(crate) fn song_rows_sync_view(&mut self) {
        self.view.song_rows_h = if self.song_rows.shown { ROWS_H } else { 0.0 };
    }

    fn in_tempo_row(&self, y: f32) -> bool {
        self.song_rows.shown && (RULER_H..RULER_H + TEMPO_H).contains(&y)
    }

    fn in_chords_row(&self, y: f32) -> bool {
        self.song_rows.shown && (RULER_H + TEMPO_H..RULER_H + ROWS_H).contains(&y)
    }

    fn row_x(&self, t: Ticks) -> f32 {
        self.view.x_of(t as f64 / PPQ as f64)
    }

    /// Timeline position under `x`, on the grid unless snapping is off.
    fn row_ticks(&self, x: f32) -> Ticks {
        let beat = self.view.beat_at(x).max(0.0);
        let beat = if self.snap_active() { self.ruler_steps().snap(beat).max(0.0) } else { beat };
        (beat * PPQ as f64).round() as Ticks
    }

    /// One step of the timeline grid, at least a thirty-second note.
    fn row_step(&self) -> Ticks {
        let r = self.ruler_steps();
        let step = r.snap(r.snap(1.0) + 0.75 * (r.snap(1.0) - r.snap(0.0)).max(1e-3)) - r.snap(0.0);
        ((step * PPQ as f64) as Ticks).clamp(MIN_CHORD_LENGTH, self.project().ticks_per_bar())
    }

    // ---------------------------------------------------------------- tempo

    /// The tempo map as displayed: the song's, or the one being dragged. A song with one tempo has
    /// one point at bar 1.
    fn tempo_shown(&self) -> Vec<TempoPoint> {
        if let Some(Gesture::Tempo { points, .. }) = &self.song_rows.gesture {
            return points.clone();
        }
        let tr = &self.project().transport;
        if tr.tempo.is_empty() { vec![TempoPoint { time: 0, bpm: tr.bpm, ramp: false }] } else { tr.tempo.clone() }
    }

    /// The Tempo row's scale (bottom, top) in BPM.
    pub fn tempo_row_range(&self) -> (f64, f64) {
        self.song_rows.held_scale.unwrap_or_else(|| tempo_range(self.tempo_shown().iter().map(|p| p.bpm)))
    }

    fn tempo_y(&self, bpm: f64) -> f32 {
        let (lo, hi) = self.tempo_row_range();
        let n = ((bpm - lo) / (hi - lo)).clamp(-0.05, 1.05) as f32;
        RULER_H + TEMPO_H - TEMPO_PAD - n * (TEMPO_H - 2.0 * TEMPO_PAD)
    }

    fn tempo_point_near(&self, x: f32, y: f32) -> Option<usize> {
        let pts = self.tempo_shown();
        let d = |p: &TempoPoint| (self.row_x(p.time) - x).hypot((self.tempo_y(p.bpm) - y) * 0.5);
        (0..pts.len()).filter(|&i| d(&pts[i]) <= GRAB).min_by(|&a, &b| d(&pts[a]).total_cmp(&d(&pts[b])))
    }

    /// Commit an edited map. A lone point at bar 1 is just the song tempo.
    fn set_tempo_points(&mut self, points: Vec<TempoPoint>) -> bool {
        match points.as_slice() {
            [only] if only.time == 0 => {
                let bpm = only.bpm;
                if self.project().has_tempo_changes() {
                    self.execute(Command::SetTempoMap { points: Vec::new(), bpm: Some(bpm) })
                } else {
                    self.project().transport.bpm != bpm && self.execute(Command::SetTempo { bpm, at: None })
                }
            }
            _ => self.project().transport.tempo != points && self.execute(Command::SetTempoMap { points, bpm: None }),
        }
    }

    fn add_tempo_point_at(&mut self, at: Ticks) {
        let tr = &self.project().transport;
        let (points, i) = add_tempo_point(&tr.tempo, tr.bpm, at.min(dstudio_core::tempo::MAX_TEMPO_TICK));
        self.set_tempo_points(points);
        self.song_rows.tempo_sel = Some(i);
    }

    /// Delete the selected tempo point. The one at bar 1 stays, as the song needs a tempo.
    fn delete_tempo_point(&mut self) -> bool {
        let Some(i) = self.song_rows.tempo_sel.take() else { return false };
        self.ui_dirty = true;
        let mut points = self.project().transport.tempo.clone();
        if i == 0 || i >= points.len() {
            return true;
        }
        points.remove(i);
        self.set_tempo_points(points);
        true
    }

    /// The number typed in the Tempo row's field.
    pub fn tempo_field_commit(&mut self, text: &str) {
        let Some(field) = self.song_rows.field.take() else { return };
        self.ui_dirty = true;
        let Some(bpm) = text.trim().replace(',', ".").parse::<f64>().ok().filter(|b| b.is_finite()) else { return };
        let bpm = ((bpm * 100.0).round() / 100.0).clamp(dstudio_core::command::MIN_BPM, dstudio_core::command::MAX_BPM);
        match field {
            TempoField::Point(i) => {
                let mut points = self.tempo_shown();
                if let Some(p) = points.get_mut(i) {
                    p.bpm = bpm;
                    self.set_tempo_points(points);
                }
            }
            TempoField::Flatten => {
                self.song_rows.tempo_sel = None;
                self.set_tempo_points(vec![TempoPoint { time: 0, bpm, ramp: false }]);
            }
        }
    }

    fn open_tempo_field(&mut self, field: TempoField) {
        self.song_rows.field = Some(field);
        self.song_rows.field_serial += 1;
        self.ui_dirty = true;
    }

    // ---------------------------------------------------------------- chords

    /// The chord track as displayed (with a drag or the open editor applied), and which chords
    /// are selected.
    fn chords_shown(&self) -> Vec<(ChordEvent, bool)> {
        let (chords, starts) = match (&self.song_rows.gesture, &self.song_rows.editor) {
            (Some(Gesture::Chords { zone, index, delta, moved: true, .. }), _) => self.chords_after(*zone, *index, *delta),
            (_, Some(e)) => (self.chords_with_editor(self.project().chords.clone()), vec![e.start]),
            _ => (self.project().chords.clone(), self.song_rows.chord_sel.clone()),
        };
        chords.into_iter().map(|c| (c, starts.contains(&c.start))).collect()
    }

    /// The chords after moving the selected ones by `delta`, or an edge of chord `index`; and the
    /// starts of the chords that were edited.
    fn chords_after(&self, zone: ChordZone, index: usize, delta: Ticks) -> (Vec<ChordEvent>, Vec<Ticks>) {
        let chords = &self.project().chords;
        let sel = &self.song_rows.chord_sel;
        let (mut still, mut edited): (Vec<ChordEvent>, Vec<ChordEvent>) = (Vec::new(), Vec::new());
        for (i, c) in chords.iter().enumerate() {
            let mut c = *c;
            match zone {
                ChordZone::Body if sel.contains(&c.start) => c.start += delta,
                ChordZone::Left if i == index => (c.start, c.length) = (c.start + delta, c.length - delta),
                ChordZone::Right if i == index => c.length += delta,
                _ => {
                    still.push(c);
                    continue;
                }
            }
            edited.push(c);
        }
        let starts = edited.iter().map(|c| c.start).collect();
        (edited.into_iter().fold(still, |all, c| chord::place(&all, c)), starts)
    }

    fn chord_hit(&self, x: f32) -> Option<(usize, ChordZone)> {
        let chords = &self.project().chords;
        // The later of two touching chords wins its left edge only from its own side.
        chords.iter().position(|c| x >= self.row_x(c.start) && x < self.row_x(c.end())).map(|i| {
            let (x0, x1) = (self.row_x(chords[i].start), self.row_x(chords[i].end()));
            let edge = GRAB.min((x1 - x0) / 3.0);
            let zone = if x < x0 + edge {
                ChordZone::Left
            } else if x >= x1 - edge {
                ChordZone::Right
            } else {
                ChordZone::Body
            };
            (i, zone)
        })
    }

    pub(crate) fn set_chords(&mut self, label: &str, chords: Vec<ChordEvent>) -> bool {
        if self.project().chords == chords {
            return false;
        }
        self.execute(Command::Batch { label: label.into(), commands: vec![Command::SetChords { chords }] })
    }

    /// Whether chords are selected in the row (then Delete, Copy and the like act on them).
    pub fn chords_selected(&self) -> bool {
        self.song_rows.shown && self.project().chords.iter().any(|c| self.song_rows.chord_sel.contains(&c.start))
    }

    fn selected_chords(&self) -> Vec<ChordEvent> {
        self.project().chords.iter().filter(|c| self.song_rows.chord_sel.contains(&c.start)).copied().collect()
    }

    /// Delete the selected tempo point or chords. False when neither is selected.
    pub fn song_rows_delete(&mut self) -> bool {
        if self.song_rows.shown && self.delete_tempo_point() {
            return true;
        }
        if !self.chords_selected() {
            return false;
        }
        let keep = self.project().chords.iter().filter(|c| !self.song_rows.chord_sel.contains(&c.start)).copied().collect();
        self.song_rows.chord_sel.clear();
        self.set_chords("Delete Chord", keep)
    }

    pub fn chords_copy(&mut self) {
        let v = self.selected_chords();
        if let Some(from) = v.first().map(|c| c.start) {
            // The latest copy is what pastes, whatever it was of.
            (self.clipboard, self.tools.clipboard) = (None, None);
            self.clipboard_rest.clear();
            self.song_rows.clipboard = v.into_iter().map(|c| ChordEvent { start: c.start - from, ..c }).collect();
        }
    }

    /// Whether chords were the last thing copied.
    pub fn chords_paste_next(&self) -> bool {
        self.song_rows.shown && !self.song_rows.clipboard.is_empty()
    }

    pub fn chords_cut(&mut self) {
        self.chords_copy();
        self.song_rows_delete();
    }

    /// Put `new` on the chord track over what is there, and select it.
    fn chords_put(&mut self, label: &str, new: &[ChordEvent]) {
        let all = new.iter().fold(self.project().chords.clone(), |all, c| chord::place(&all, *c));
        if self.set_chords(label, all) {
            self.song_rows.chord_sel = new.iter().map(|c| c.start).collect();
        }
    }

    /// Paste the copied chords at `at` (the playhead when None).
    pub fn chords_paste(&mut self, at: Option<Ticks>) {
        let at = at.unwrap_or_else(|| self.playhead_ticks().max(0));
        let new: Vec<ChordEvent> = self.song_rows.clipboard.iter().map(|c| ChordEvent { start: c.start + at, ..*c }).collect();
        self.chords_put("Paste Chord", &new);
    }

    /// Copies of the selected chords right after them.
    pub fn chords_duplicate(&mut self) {
        let v = self.selected_chords();
        let (Some(first), Some(last)) = (v.first(), v.last()) else { return };
        let span = last.end() - first.start;
        let new: Vec<ChordEvent> = v.iter().map(|c| ChordEvent { start: c.start + span, ..*c }).collect();
        self.chords_put("Duplicate Chord", &new);
    }

    /// Where a selected chord splits: the playhead inside it, else `at`, else its middle.
    fn chord_split_at(&self, c: &ChordEvent, at: Option<Ticks>) -> Option<Ticks> {
        let inside = |t: &Ticks| *t - c.start >= MIN_CHORD_LENGTH && c.end() - *t >= MIN_CHORD_LENGTH;
        [Some(self.playhead_ticks()), at, Some(c.start + c.length / 2)].into_iter().flatten().find(inside)
    }

    pub fn chords_split(&mut self, at: Option<Ticks>) {
        let mut out = Vec::new();
        for c in &self.project().chords {
            match self.chord_split_at(c, at).filter(|_| self.song_rows.chord_sel.contains(&c.start)) {
                Some(t) => {
                    out.push(ChordEvent { length: t - c.start, ..*c });
                    out.push(ChordEvent { start: t, length: c.end() - t, chord: c.chord });
                }
                None => out.push(*c),
            }
        }
        self.set_chords("Split Chord", out);
    }

    /// The stretch "Write chords" reads for a place on the row: the chord there, or the room
    /// between its neighbours (to the end of the last MIDI clip).
    pub(crate) fn chord_room(&self, at: Ticks) -> (Ticks, Ticks) {
        let p = self.project();
        if let Some(c) = chord::chord_at(&p.chords, at) {
            return (c.start, c.end());
        }
        let end = p.tracks.iter().flat_map(|t| &t.midi_clips).map(|c| c.end()).max().unwrap_or(0);
        let from = p.chords.iter().filter(|c| c.end() <= at).map(|c| c.end()).max().unwrap_or(0);
        let to = p.chords.iter().filter(|c| c.start > at).map(|c| c.start).min().unwrap_or(end);
        (from, to)
    }

    /// Fill `from..to` of the chord track with the chords the song's MIDI clips play there.
    pub fn write_chords(&mut self, from: Ticks, to: Ticks) -> bool {
        let p = self.project();
        let found = if to > from { chord::chords_in_clips(p, from, to, true) } else { Vec::new() };
        self.put_chords(from, to, &found)
    }

    /// Something else was selected: Delete and the like act on that.
    pub(crate) fn song_rows_deselect(&mut self) {
        self.song_rows.tempo_sel = None;
        self.song_rows.chord_sel.clear();
    }

    /// Clip menu › Write chords to Chord Track: the chords of one MIDI clip, over its length.
    pub fn write_clip_chords(&mut self, id: dstudio_core::ClipId) {
        let p = self.project();
        let Some(c) = p.midi_clip(id) else { return };
        let (from, to) = (c.start, c.end());
        let notes: Vec<(Ticks, Ticks, u8)> =
            c.playing_notes().iter().map(|n| (from + n.start, (from + n.start + n.length).min(to), n.pitch)).collect();
        let found = chord::chords_in(&notes, from, to, p.ticks_per_bar(), true);
        self.put_chords(from, to, &found);
    }

    /// `found` on the chord track in place of what was there from `from` to `to`.
    fn put_chords(&mut self, from: Ticks, to: Ticks, found: &[ChordEvent]) -> bool {
        if found.is_empty() {
            self.set_status("No chords found to read there", 3);
            return false;
        }
        let all = chord::replace_range(&self.project().chords, from, to, found);
        self.song_rows.shown = true;
        self.song_rows_sync_view();
        self.set_chords("Write Chords", all);
        self.wrote_chords(found.len());
        true
    }

    fn wrote_chords(&mut self, n: usize) {
        self.set_status(format!("Wrote {n} chord{}", if n == 1 { "" } else { "s" }), 2);
    }

    /// Audio clip menu › Write chords: renders the clip as it plays (warped and pitched, without
    /// its track's devices) and listens for chords on a worker, then writes them to the chord
    /// track or, with `new_track`, as notes on a new instrument track.
    pub fn write_audio_chords(&mut self, id: ClipId, new_track: bool) {
        if self.song_rows.listening {
            return self.set_status("Still listening for chords. One moment.", 3);
        }
        let p = self.project();
        let Some(span) = render_plan::clip_span(p, id) else { return };
        let (from, to, bar, rate) = (span.start, span.end, p.ticks_per_bar(), self.rate);
        let mut project = render_plan::render_project(p, &span, RenderMode::Material);
        project.master.gain = 1.0;
        project.master.mute = false;
        let map = project.tempo_map();
        let start = map.ticks_to_frames(from, rate);
        let frames = (map.ticks_to_frames(to, rate) - start).max(0) as usize;
        let render = OfflineRender { project, rate, transients: self.transients_by_asset(), plugins: Vec::new(), start, frames };
        let (tx, doc_epoch) = (self.jobs_tx.clone(), self.doc_epoch);
        let spawned = std::thread::Builder::new().name("chords".into()).spawn(move || {
            let result = offline::render(render, &AtomicBool::new(false), &AtomicUsize::new(0)).map(|stereo| {
                let mono: Vec<f64> = stereo.chunks_exact(2).map(|f| 0.5 * (f64::from(f[0]) + f64::from(f[1]))).collect();
                chord::chords_in_audio(&mono, rate, (from, to), |t| (map.ticks_to_frames(t, rate) - start) as f64, bar, true)
            });
            let _ = tx.send(JobResult::AudioChords(HeardChords { doc_epoch, clip: id, from, to, new_track, result }));
        });
        match spawned {
            Ok(_) => {
                self.pending_jobs += 1;
                self.song_rows.listening = true;
                self.set_status("Listening for chords…", 60);
            }
            Err(e) => self.set_status(format!("Could not listen to the clip: {e}"), 5),
        }
    }

    pub(crate) fn finish_audio_chords(&mut self, heard: HeardChords) {
        self.song_rows.listening = false;
        // The project was closed, or the clip deleted, in the meantime.
        if heard.doc_epoch != self.doc_epoch || self.project().clip(heard.clip).is_none() {
            self.status = None;
            return;
        }
        let HeardChords { clip, from, to, new_track, result, .. } = heard;
        let found = match result {
            Ok(f) => f,
            Err(OfflineError::Cancelled) => return,
            Err(OfflineError::Failed(e)) => return self.set_status(format!("Could not listen to the clip: {e}"), 5),
        };
        if new_track && !found.is_empty() {
            self.add_chord_track(clip, from, to, &found);
        } else {
            self.put_chords(from, to, &found);
        }
    }

    /// A new instrument track under the clip's, with a MIDI clip that plays `chords`.
    fn add_chord_track(&mut self, source: ClipId, from: Ticks, to: Ticks, chords: &[ChordEvent]) {
        let p = self.project();
        let Some((t, _)) = p.find_clip(source) else { return };
        let (track, clip) = (TrackId(p.next_id), ClipId(p.next_id + 1));
        let mut notes = Vec::new();
        for c in chords {
            for pitch in c.chord.notes(48) {
                let id = notes.len() as u32 + 1;
                notes.push(Note { id, pitch, start: c.start - from, length: c.length, velocity: 100, muted: false });
            }
        }
        let mut new = Track::new(track, TrackKind::Instrument, "Chords", crate::controller::next_track_color(p));
        new.midi_clips.push(MidiClip { id: clip, name: "Chords".into(), notes, ..MidiClip::empty(from, to - from) });
        // Beside the clip's track, so in its group too.
        new.output = p.tracks[t].output;
        let add = Command::AddTrack { index: Some(t + 1), track: new };
        if self.execute(Command::Batch { label: "Write Chords".into(), commands: vec![add] }) {
            self.select_track(track);
            self.wrote_chords(chords.len());
        }
    }

    // ---------------------------------------------------------------- pointer

    /// Lane press, move and release (kind 0, 1, 2) in the two rows. True when a row took it.
    pub fn song_rows_pointer(&mut self, kind: i32, x: f32, y: f32, shift: bool) -> bool {
        match kind {
            0 => {
                let (tempo, chords) = (self.in_tempo_row(y), self.in_chords_row(y));
                if !tempo && !chords {
                    self.song_rows_deselect();
                    return false;
                }
                let near = |(t, lx, ly): (Instant, f32, f32)| t.elapsed() < DOUBLE_CLICK && (lx - x).abs() < 4.0 && (ly - y).abs() < 4.0;
                let double = self.song_rows.last_down.take().is_some_and(near);
                if !double {
                    self.song_rows.last_down = Some((Instant::now(), x, y));
                }
                self.select_clip(None);
                self.selected_section = None;
                self.song_rows.field = None;
                self.ui_dirty = true;
                if tempo {
                    self.tempo_press(x, y, double)
                } else {
                    self.chord_press(x, shift, double)
                }
                true
            }
            1 => self.song_rows_move(x, y),
            _ => {
                // The second press of a double-click is timed from this release.
                if let Some((t, lx, ly)) = self.song_rows.last_down.as_mut()
                    && (*lx - x).abs() < 4.0
                    && (*ly - y).abs() < 4.0
                {
                    *t = Instant::now();
                }
                let Some(g) = self.song_rows.gesture.take() else { return false };
                match g {
                    Gesture::Tempo { points, moved: true, .. } => {
                        self.set_tempo_points(points);
                    }
                    Gesture::Chords { zone, index, delta, moved: true, .. } => {
                        let (all, starts) = self.chords_after(zone, index, delta);
                        if self.set_chords(if zone == ChordZone::Body { "Move Chord" } else { "Resize Chord" }, all) {
                            self.song_rows.chord_sel = starts;
                        }
                    }
                    _ => {}
                }
                self.song_rows.held_scale = None;
                self.ui_dirty = true;
                true
            }
        }
    }

    fn tempo_press(&mut self, x: f32, y: f32, double: bool) {
        self.song_rows.chord_sel.clear();
        let hit = self.tempo_point_near(x, y);
        self.song_rows.tempo_sel = hit;
        let Some(index) = hit else {
            if double {
                self.add_tempo_point_at(self.row_ticks(x));
            }
            return;
        };
        let points = self.tempo_shown();
        self.song_rows.held_scale = Some(self.tempo_row_range());
        self.song_rows.gesture = Some(Gesture::Tempo { index, from: points[index], points, x0: x, y0: y, moved: false });
    }

    fn chord_press(&mut self, x: f32, shift: bool, double: bool) {
        self.song_rows.tempo_sel = None;
        let Some((index, zone)) = self.chord_hit(x) else {
            self.song_rows.chord_sel.clear();
            if double {
                self.open_chord_editor_new(self.row_ticks(x));
            }
            return;
        };
        let c = self.project().chords[index];
        if double {
            self.song_rows.chord_sel = vec![c.start];
            self.open_chord_editor(index);
            return;
        }
        let sel = &mut self.song_rows.chord_sel;
        match (shift, sel.iter().position(|&s| s == c.start)) {
            (true, Some(i)) => {
                sel.remove(i);
            }
            (true, None) => sel.push(c.start),
            (false, None) => *sel = vec![c.start],
            (false, Some(_)) => {}
        }
        if !shift {
            let grab = match zone {
                ChordZone::Right => c.end(),
                _ => c.start,
            };
            self.song_rows.gesture = Some(Gesture::Chords { grab, zone, index, x0: x, delta: 0, moved: false });
        }
    }

    fn song_rows_move(&mut self, x: f32, y: f32) -> bool {
        let Some(mut g) = self.song_rows.gesture.take() else { return false };
        match &mut g {
            Gesture::Tempo { index, points, x0, y0, from, moved } => {
                let i = *index;
                *moved |= (x - *x0).abs() > 2.0 || (y - *y0).abs() > 2.0;
                if *moved {
                    let (lo, hi) = self.tempo_row_range();
                    let per_px = (hi - lo) / (TEMPO_H - 2.0 * TEMPO_PAD) as f64;
                    let bpm = (from.bpm + (*y0 - y) as f64 * per_px).clamp(dstudio_core::command::MIN_BPM, dstudio_core::command::MAX_BPM);
                    // Whole tempos, like the transport's BPM drag.
                    points[i].bpm = if (y - *y0).abs() < 1.5 { from.bpm } else { bpm.round() };
                    // The point at bar 1 only moves up and down.
                    if from.time > 0 && (x - *x0).abs() > 2.0 {
                        let t = self.row_ticks(x + self.row_x(from.time) - *x0);
                        let step = MIN_CHORD_LENGTH;
                        let lo = i.checked_sub(1).map_or(0, |k| points[k].time + step);
                        let hi = points.get(i + 1).map_or(dstudio_core::tempo::MAX_TEMPO_TICK, |n| n.time - step);
                        points[i].time = t.clamp(lo, hi.max(lo));
                    }
                }
            }
            Gesture::Chords { grab, zone, index, x0, delta, moved } => {
                *moved |= (x - *x0).abs() > 2.0;
                if *moved {
                    let to = self.row_ticks(x + self.row_x(*grab) - *x0);
                    let c = self.project().chords[*index];
                    let step = self.row_step();
                    let d = to - *grab;
                    *delta = match zone {
                        ChordZone::Body => {
                            let first = self.selected_chords().first().map_or(c.start, |f| f.start);
                            d.max(-first)
                        }
                        ChordZone::Left => d.clamp(-c.start, (c.length - step.min(c.length)).max(0)),
                        ChordZone::Right => d.max(step.min(c.length) - c.length),
                    };
                }
            }
        }
        self.song_rows.gesture = Some(g);
        self.ui_dirty = true;
        true
    }

    /// Escape during a drag puts everything back.
    pub fn song_rows_cancel(&mut self) -> bool {
        if self.song_rows.gesture.take().is_some() || self.song_rows.field.take().is_some() {
            self.song_rows.held_scale = None;
            self.ui_dirty = true;
            return true;
        }
        false
    }

    /// The pointer's shape over the rows: 1 resize, 2 move, None outside them.
    pub fn song_rows_cursor(&self, x: f32, y: f32) -> Option<i32> {
        if self.in_tempo_row(y) {
            return Some(if self.tempo_point_near(x, y).is_some() { 2 } else { 0 });
        }
        self.in_chords_row(y).then(|| match self.chord_hit(x) {
            Some((_, ChordZone::Body)) => 2,
            Some(_) => 1,
            None => 0,
        })
    }

    // ---------------------------------------------------------------- menus

    pub fn song_rows_context(&mut self, x: f32, y: f32, wx: f32, wy: f32, win: (f32, f32)) -> bool {
        use MenuAction::*;
        let tempo = self.in_tempo_row(y);
        if !tempo && !self.in_chords_row(y) {
            return false;
        }
        self.select_clip(None);
        let items = if tempo {
            self.song_rows.chord_sel.clear();
            let hit = self.tempo_point_near(x, y);
            self.song_rows.tempo_sel = hit;
            let points = &self.project().transport.tempo;
            let point = hit.and_then(|i| points.get(i).map(|p| (i, p.ramp)));
            let mut v = vec![(TempoSet, hit.is_some())];
            if let Some((i, ramp)) = point {
                v.push(if ramp { (TempoHold, true) } else { (TempoRamp, i + 1 < points.len()) });
            }
            v.push((TempoDelete, point.is_some_and(|(i, _)| i > 0)));
            v.push((TempoFlatten, !points.is_empty()));
            v
        } else {
            self.song_rows.tempo_sel = None;
            match self.chord_hit(x) {
                Some((i, _)) => {
                    let start = self.project().chords[i].start;
                    if !self.song_rows.chord_sel.contains(&start) {
                        self.song_rows.chord_sel = vec![start];
                    }
                }
                None => self.song_rows.chord_sel.clear(),
            }
            let on = self.chords_selected();
            vec![
                (ChordEdit, on),
                (ChordWrite, true),
                (ChordSplit, on),
                (Duplicate, on),
                (Cut, on),
                (Copy, on),
                (Paste, !self.song_rows.clipboard.is_empty()),
                (Delete, on),
                (ChordsClear, !self.project().chords.is_empty()),
            ]
        };
        let at = self.row_ticks(x);
        self.open_menu(items, wx, wy, win);
        self.song_rows.menu = Some((at, tempo));
        true
    }

    /// A row menu entry was chosen. False when the open menu is not one of the rows'.
    pub fn song_rows_menu_activate(&mut self, action: MenuAction) -> bool {
        let Some((at, _)) = self.song_rows.menu else { return false };
        self.menu_close();
        match action {
            MenuAction::TempoSet => {
                if let Some(i) = self.song_rows.tempo_sel {
                    self.open_tempo_field(TempoField::Point(i));
                }
            }
            MenuAction::TempoRamp | MenuAction::TempoHold => {
                if let Some(i) = self.song_rows.tempo_sel {
                    self.tempo_set_ramp(i, action == MenuAction::TempoRamp);
                }
            }
            MenuAction::TempoDelete => {
                self.delete_tempo_point();
            }
            MenuAction::TempoFlatten => self.open_tempo_field(TempoField::Flatten),
            MenuAction::ChordEdit => {
                let sel = self.song_rows.chord_sel.clone();
                if let Some(i) = self.project().chords.iter().position(|c| sel.contains(&c.start)) {
                    self.open_chord_editor(i);
                }
            }
            MenuAction::ChordWrite => {
                let (from, to) = self.chord_room(at);
                self.write_chords(from, to);
            }
            MenuAction::ChordSplit => self.chords_split(Some(at)),
            MenuAction::Duplicate => self.chords_duplicate(),
            MenuAction::Cut => self.chords_cut(),
            MenuAction::Copy => self.chords_copy(),
            MenuAction::Paste => self.chords_paste(Some(at)),
            MenuAction::Delete => {
                self.song_rows_delete();
            }
            MenuAction::ChordsClear => {
                self.song_rows.chord_sel.clear();
                self.set_chords("Clear All Chords", Vec::new());
            }
            _ => {}
        }
        true
    }

    // ---------------------------------------------------------------- drawing

    /// The rows for the texture (rebuilt with the clips before each frame).
    pub(crate) fn rebuild_song_rows(&mut self) {
        self.song_rows_sync_view();
        if !self.song_rows.shown {
            self.song_rows.draw = None;
            return;
        }
        let w = self.lanes_size.0;
        let pts = self.tempo_shown();
        let mut d = self.song_rows.draw.take().unwrap_or_default();
        d.line.clear();
        d.points.clear();
        d.chords.clear();
        let at = |p: &TempoPoint| (self.row_x(p.time), self.tempo_y(p.bpm));
        d.line.push((self.row_x(0).max(-1.0), at(&pts[0]).1));
        for (i, p) in pts.iter().enumerate() {
            d.line.push(at(p));
            if let Some(n) = pts.get(i + 1).filter(|_| !p.ramp) {
                d.line.push((self.row_x(n.time), at(p).1));
            }
        }
        d.line.push((w.max(at(&pts[pts.len() - 1]).0), at(&pts[pts.len() - 1]).1));
        d.points.extend(pts.iter().enumerate().map(|(i, p)| (at(p).0, at(p).1, self.song_rows.tempo_sel == Some(i))));
        d.points.retain(|p| p.0 > -5.0 && p.0 < w + 5.0);
        d.chords.extend(self.chords_shown().iter().map(|(c, sel)| (self.row_x(c.start), self.row_x(c.end()) - self.row_x(c.start), *sel)));
        d.chords.retain(|c| c.0 < w && c.0 + c.1 > 0.0);
        self.song_rows.draw = Some(d);
    }

    /// Labels, the number field and the chord editor.
    pub(crate) fn bind_song_rows(&self, app: &AppWindow) {
        let g = app.global::<crate::SongUi>();
        g.set_chords(slint::ModelRc::from(self.song_rows.labels.clone()));
        g.set_ed_keys(slint::ModelRc::from(self.song_rows.keys.clone()));
        g.set_ed_names(slint::ModelRc::from(self.song_rows.names.clone()));
        g.set_ed_items(slint::ModelRc::from(self.song_rows.items.clone()));
    }

    pub(crate) fn push_song_rows(&mut self, app: &AppWindow) {
        let g = app.global::<crate::SongUi>();
        if g.get_shown() != self.song_rows.shown {
            g.set_shown(self.song_rows.shown);
        }
        let h = self.view.song_rows_h;
        if g.get_rows_h() != h {
            g.set_rows_h(h);
        }
        if self.song_rows.shown {
            let (lo, hi) = self.tempo_row_range();
            g.set_tempo_hi(format!("{hi:.0}").into());
            g.set_tempo_lo(format!("{lo:.0}").into());
            let w = self.lanes_size.0;
            let labels: Vec<crate::ChordLabel> = self
                .chords_shown()
                .iter()
                .filter_map(|&(c, lit)| {
                    let (x, x1) = (self.row_x(c.start), self.row_x(c.end()));
                    (x < w && x1 > 0.0).then(|| crate::ChordLabel { x, w: x1 - x, text: c.chord.symbol().into(), lit })
                })
                .collect();
            crate::controller::sync_model(&self.song_rows.labels, labels);
            // The point being dragged shows its tempo.
            let drag = match &self.song_rows.gesture {
                Some(Gesture::Tempo { index, points, moved: true, .. }) => Some(points[*index]),
                _ => None,
            };
            g.set_readout(drag.map(|p| format!("{:.2}", p.bpm)).unwrap_or_default().into());
            if let Some(p) = drag {
                g.set_readout_x(self.row_x(p.time));
            }
            let field = self.song_rows.field.and_then(|f| {
                let pts = self.tempo_shown();
                let p = *pts.get(if let TempoField::Point(i) = f { i } else { 0 })?;
                Some((self.row_x(p.time).clamp(0.0, (w - 40.0).max(0.0)), p.bpm))
            });
            if let Some((x, bpm)) = field {
                g.set_field_x(x);
                if g.get_field_serial() != self.song_rows.field_serial {
                    let text = format!("{bpm:.2}");
                    g.set_field_text(text.trim_end_matches('0').trim_end_matches('.').into());
                    g.set_field_serial(self.song_rows.field_serial);
                }
            }
            if g.get_field_open() != field.is_some() {
                g.set_field_open(field.is_some());
            }
        } else if g.get_field_open() {
            g.set_field_open(false);
        }
        self.push_chord_editor(&g);
    }
}

/// The rows' and the chord editor's callbacks.
pub fn bind(app: &AppWindow, ctl: &crate::Ctl) {
    let g = app.global::<crate::SongUi>();
    macro_rules! on {
        ($setter:ident, |$c:ident $(, $a:ident : $t:ty)*| $body:expr) => {{
            let (ctl, aw) = (ctl.clone(), app.as_weak());
            g.$setter(move |$($a: $t),*| {
                let $c = &mut *ctl.borrow_mut();
                $body;
                if let Some(a) = aw.upgrade() {
                    $c.update_ui(&a);
                    a.window().request_redraw();
                }
            });
        }};
    }
    on!(on_toggle, |c| c.song_rows_toggle());
    on!(on_field_commit, |c, t: slint::SharedString| c.tempo_field_commit(&t));
    on!(on_field_cancel, |c| c.song_rows_cancel());
    on!(on_ed_type, |c, t: slint::SharedString| c.chord_editor_text(&t));
    on!(on_ed_set_flats, |c, flats: bool| c.chord_editor_flats(flats));
    on!(on_ed_clear, |c| c.chord_editor_clear());
    on!(on_ed_toggle_builder, |c| c.chord_editor_builder());
    on!(on_ed_open_list, |c, list: i32| c.chord_editor_list(list));
    on!(on_ed_pick, |c, i: i32| c.chord_editor_pick(i));
    on!(on_ed_write, |c| c.chord_editor_write());
    on!(on_ed_cancel, |c| c.chord_editor_cancel());
    on!(on_ed_accept, |c| c.chord_editor_accept());
}

/// Draws the rows under the ruler: their grid, the tempo line with its points, and the chords.
pub fn draw(o: &mut Vec<RectInst>, sc: &Scene, px: &Px, d: &SongRowsDraw) {
    use timeline::{LANE, bands_and_grid, rgb, rgba};
    let w = sc.size.0;
    let (y0, y1, y2) = (RULER_H, RULER_H + TEMPO_H, RULER_H + ROWS_H);
    bands_and_grid(o, sc, px, y0, y2, LANE);
    for y in [y1, y2] {
        o.push(px.rect(0.0, y - 1.0, w, 1.0, rgba(rgb(0x2c2d30), 1.0)));
    }
    let ink = rgba(rgb(0xc9c9cc), 1.0);
    let half = 0.6;
    for s in d.line.windows(2) {
        let ((xa, ya), (xb, yb)) = (s[0], s[1]);
        if xb < 0.0 || xa > w || xb <= xa && (yb - ya).abs() < 1e-3 {
            continue;
        }
        if xb - xa < 1e-3 {
            o.push(px.rect(xa - half, ya.min(yb) - half, 2.0 * half, (yb - ya).abs() + 2.0 * half, ink));
            continue;
        }
        // A ramp is drawn in steps of one physical pixel of height (or of width when steeper).
        let slope = (yb - ya) / (xb - xa);
        let (a, b) = (xa.max(0.0), xb.min(w));
        let n = (((b - a) * slope).abs().min(b - a) * px.s).ceil().max(1.0);
        let dx = (b - a) / n;
        for i in 0..n as usize {
            let (l, r) = (a + i as f32 * dx, a + (i + 1) as f32 * dx);
            let (p, q) = (ya + (l - xa) * slope, ya + (r - xa) * slope);
            let (top, rise) = (p.min(q), (q - p).abs());
            // Shallow steps keep the line one thickness; steep ones cover their rise.
            let (top, h) = if rise <= 1.0 / px.s + 1e-3 { ((p + q) / 2.0 - half, 2.0 * half) } else { (top - half, rise + 2.0 * half) };
            o.push(px.rect(l, top, r - l, h, ink));
        }
    }
    for &(x, y, selected) in &d.points {
        let r = if selected { 3.2 } else { 2.4 };
        o.push(px.rounded(x - r, y - r, 2.0 * r, 2.0 * r, r, rgba(rgb(if selected { 0xffffff } else { 0xe1e1e4 }), 1.0)));
    }
    for &(x, cw, selected) in &d.chords {
        let color = if selected { rgb(0xcfcfd2) } else { rgb(0x37383b) };
        o.push(px.rounded(x + 0.4, y1 + 1.0, (cw - 0.8).max(1.0), CHORDS_H - 3.0, 1.7, rgba(color, 1.0)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tempo_row_scale_sits_on_fives_around_the_map() {
        assert_eq!(tempo_range([120.0].into_iter()), (115.0, 125.0));
        assert_eq!(tempo_range([122.0].into_iter()), (120.0, 125.0));
        assert_eq!(tempo_range([120.0, 127.0].into_iter()), (120.0, 130.0));
        assert_eq!(tempo_range(std::iter::empty()), (115.0, 125.0));
    }

    #[test]
    fn a_new_point_sits_on_the_line_and_ramps() {
        let (pts, i) = add_tempo_point(&[], 120.0, 16 * PPQ);
        assert_eq!((pts.len(), i), (2, 1));
        assert_eq!((pts[0].time, pts[0].bpm, pts[0].ramp), (0, 120.0, true));
        assert_eq!((pts[1].time, pts[1].bpm), (16 * PPQ, 120.0));
        let mut up = pts.clone();
        up[1].bpm = 160.0;
        let (more, i) = add_tempo_point(&up, 120.0, 8 * PPQ);
        assert_eq!((more.len(), i, more[1].bpm), (3, 1, 140.0));
        // On an existing point nothing is added.
        assert_eq!(add_tempo_point(&up, 120.0, 16 * PPQ), (up, 1));
    }
}
