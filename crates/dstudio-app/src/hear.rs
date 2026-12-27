//! What Device hears in an audio clip, written down as chords or notes:
//!
//! - Write chords › To Chord Track, or To new MIDI track (`dstudio_core::chord`)
//! - Transcribe to new track: the notes it plays (`dstudio_core::transcribe`)
//!
//! The clip is rendered as it plays (warped and pitched, without its track's devices) and listened
//! to on a worker, one clip at a time.

use crate::controller::{Controller, JobResult, next_track_color};
use dstudio_core::chord::{self, ChordEvent};
use dstudio_core::render_plan::{self, RenderMode};
use dstudio_core::transcribe;
use dstudio_core::{ClipId, Command, MidiClip, Note, Ticks, Track, TrackId, TrackKind};
use dstudio_engine::offline::{self, OfflineError, OfflineRender};
use std::sync::atomic::{AtomicBool, AtomicUsize};

/// What to listen for, and where it goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ListenFor {
    ChordTrack,
    /// The chords as notes on a new instrument track.
    ChordNotes,
    /// Every note, on a new instrument track.
    Notes,
}

enum Heard {
    ChordTrack(Vec<ChordEvent>),
    /// The notes for a new track, and how many chords they are if they are chords.
    NewTrack(Vec<Note>, Option<usize>),
}

/// What a worker heard in an audio clip that lasts from `from` to `to`.
pub struct HeardClip {
    doc_epoch: u64,
    clip: ClipId,
    from: Ticks,
    to: Ticks,
    result: Result<Heard, OfflineError>,
}

/// The loudest note's velocity.
const LOUDEST: f64 = 112.0;

impl Controller {
    pub fn listen_to_clip(&mut self, id: ClipId, what: ListenFor) {
        if self.listening {
            return self.set_status("Still listening to a clip. One moment.", 3);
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
        let spawned = std::thread::Builder::new().name("listen".into()).spawn(move || {
            let result = offline::render(render, &AtomicBool::new(false), &AtomicUsize::new(0)).map(|stereo| {
                let mono: Vec<f64> = stereo.chunks_exact(2).map(|f| 0.5 * (f64::from(f[0]) + f64::from(f[1]))).collect();
                if what == ListenFor::Notes {
                    let tick = |seconds: f64| map.frames_to_ticks(start + (seconds * rate) as i64, rate).clamp(from, to) - from;
                    return Heard::NewTrack(as_notes(&transcribe::notes(&mono, rate), tick), None);
                }
                let frame = |t: Ticks| (map.ticks_to_frames(t, rate) - start) as f64;
                let chords = chord::chords_in_audio(&mono, rate, (from, to), frame, bar, true);
                match what {
                    ListenFor::ChordTrack => Heard::ChordTrack(chords),
                    _ => Heard::NewTrack(as_held(&chords, from), Some(chords.len())),
                }
            });
            let _ = tx.send(JobResult::Heard(HeardClip { doc_epoch, clip: id, from, to, result }));
        });
        match spawned {
            Ok(_) => {
                self.pending_jobs += 1;
                self.listening = true;
                self.set_status(if what == ListenFor::Notes { "Listening for notes…" } else { "Listening for chords…" }, 60);
            }
            Err(e) => self.set_status(format!("Could not listen to the clip: {e}"), 5),
        }
    }

    pub(crate) fn finish_listening(&mut self, heard: HeardClip) {
        self.listening = false;
        let HeardClip { doc_epoch, clip, from, to, result } = heard;
        // The project was closed, or the clip deleted, in the meantime.
        if doc_epoch != self.doc_epoch || self.project().clip(clip).is_none() {
            self.status = None;
            return;
        }
        match result {
            Ok(Heard::ChordTrack(chords)) => {
                self.put_chords(from, to, &chords);
            }
            Ok(Heard::NewTrack(notes, Some(_))) if notes.is_empty() => self.set_status("No chords found to read there", 3),
            Ok(Heard::NewTrack(notes, None)) if notes.is_empty() => self.set_status("No notes heard in the clip", 3),
            Ok(Heard::NewTrack(notes, Some(chords))) => {
                if self.add_heard_track(clip, from, to, notes, "Chords", "Write Chords") {
                    self.wrote_chords(chords);
                }
            }
            Ok(Heard::NewTrack(notes, None)) => {
                let (n, name) = (notes.len(), format!("{} notes", self.project().clip(clip).map_or("Clip", |c| c.name.as_str())));
                if self.add_heard_track(clip, from, to, notes, &name, "Transcribe to New Track") {
                    self.set_status(format!("Wrote {n} note{}", if n == 1 { "" } else { "s" }), 2);
                }
            }
            Err(OfflineError::Cancelled) => {}
            Err(OfflineError::Failed(e)) => self.set_status(format!("Could not listen to the clip: {e}"), 5),
        }
    }

    /// A new instrument track under the clip's, with a MIDI clip that plays `notes`.
    fn add_heard_track(&mut self, source: ClipId, from: Ticks, to: Ticks, notes: Vec<Note>, name: &str, undo: &str) -> bool {
        let p = self.project();
        let Some((t, _)) = p.find_clip(source) else { return false };
        let (track, clip) = (TrackId(p.next_id), ClipId(p.next_id + 1));
        let mut new = Track::new(track, TrackKind::Instrument, name, next_track_color(p));
        new.midi_clips.push(MidiClip { id: clip, name: name.into(), notes, ..MidiClip::empty(from, to - from) });
        // Beside the clip's track, so in its group too.
        new.output = p.tracks[t].output;
        let add = Command::AddTrack { index: Some(t + 1), track: new };
        let added = self.execute(Command::Batch { label: undo.into(), commands: vec![add] });
        if added {
            self.select_track(track);
        }
        added
    }
}

/// `heard` as a clip's notes; `tick` places a second in the clip.
fn as_notes(heard: &[transcribe::HeardNote], tick: impl Fn(f64) -> Ticks) -> Vec<Note> {
    let placed = heard.iter().map(|h| (h, tick(h.start), tick(h.end))).filter(|(_, start, end)| end > start);
    placed
        .zip(1..)
        .map(|((h, start, end), id)| {
            // Loudness goes by the square of the velocity.
            let velocity = (LOUDEST * h.level.sqrt()).round().clamp(1.0, 127.0) as u8;
            Note { id, pitch: h.pitch, start, length: end - start, velocity, muted: false }
        })
        .collect()
}

/// `chords` as held notes in a clip that starts at `from`.
fn as_held(chords: &[ChordEvent], from: Ticks) -> Vec<Note> {
    let pitches = chords.iter().flat_map(|c| c.chord.notes(48).into_iter().map(move |pitch| (c, pitch)));
    pitches
        .zip(1..)
        .map(|((c, pitch), id)| Note { id, pitch, start: c.start - from, length: c.length, velocity: 100, muted: false })
        .collect()
}
