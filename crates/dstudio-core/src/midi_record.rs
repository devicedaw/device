//! MIDI recording: turn the note events captured during one recording pass
//! into MIDI clips (spec 003, "Recording").
//!
//! The engine reports what it delivered to armed instrument tracks while the
//! transport played, as note-on / note-off events at timeline frames (output
//! latency compensated, loop wraps already folded back into the loop). This
//! module pairs them into notes and builds one clip per armed track. Round a
//! loop the notes of each round are kept apart too, as takes (spec 074). It is
//! pure: the app wraps the result in the pass's "Record" batch, so the whole
//! pass is one undo step.

use crate::Command;
use crate::builtin::drum_rack::is_drum_rack;
use crate::midi::{ClipLoop, MidiClip, Note};
use crate::midi_takes::MidiTakeState;
use crate::model::{Project, Ticks, TrackId, TrackKind};
use crate::steps::{self, STEP_LIMIT, StepPattern, StepRows};

/// One captured note event at a timeline frame (engine rate).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapturedEvent {
    pub frame: i64,
    /// How often playback had gone round the loop by then.
    pub round: u32,
    pub on: bool,
    pub pitch: u8,
    pub velocity: u8,
}

/// What the transport did during the pass, in frames at the engine rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pass {
    /// Playhead when recording started.
    pub start: i64,
    /// Playhead when recording stopped.
    pub stop: i64,
    /// The loop range, when playback wrapped at least once during the pass.
    pub wrapped_loop: Option<(i64, i64)>,
    /// The round it stopped in.
    pub round: u32,
}

/// A recorded note in frames: `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameNote {
    pub start: i64,
    pub end: i64,
    /// The round it began in.
    pub round: u32,
    pub pitch: u8,
    pub velocity: u8,
}

/// Pair note-ons with note-offs (events in capture order). A note-on for a
/// pitch that is already held ends the held note first. Notes still held at
/// the end end at the stop position. In a looped pass a note held across the
/// wrap (its note-off comes in a later round) ends at the loop end.
/// A note whose on and off arrived in the same audio callback (same frame)
/// is kept as the shortest note, one frame long.
pub fn pair_notes(events: &[CapturedEvent], pass: &Pass) -> Vec<FrameNote> {
    let mut held: [Option<CapturedEvent>; 128] = [None; 128];
    let mut out = Vec::new();
    let close = |out: &mut Vec<FrameNote>, on: CapturedEvent, end: i64, round: u32| {
        let start = on.frame;
        let end = match pass.wrapped_loop {
            Some((_, loop_end)) if end < start || (round > on.round && start < loop_end) => loop_end,
            _ if end == start => start + 1,
            _ => end,
        };
        if end > start {
            out.push(FrameNote { start, end, round: on.round, pitch: on.pitch & 0x7F, velocity: on.velocity.min(127) });
        }
    };
    for e in events {
        let p = (e.pitch & 0x7F) as usize;
        if let Some(h) = held[p].take() {
            close(&mut out, h, e.frame, e.round);
        }
        if e.on && e.velocity > 0 {
            held[p] = Some(*e);
        }
    }
    for h in held.into_iter().flatten() {
        close(&mut out, h, pass.stop, pass.round);
    }
    out.sort_by_key(|n| (n.start, n.pitch));
    out
}

/// The clip a pass records on one track, in ticks: from the bar where
/// recording started (or the loop start, if earlier and playback wrapped) to
/// the bar after the last note end or the stop position, whichever is later,
/// and at least to the loop end when playback wrapped. Notes are relative to
/// the clip start. `None` when no note was played.
pub fn recorded_clip(project: &Project, rate: f64, name: &str, notes: &[FrameNote], pass: &Pass) -> Option<MidiClip> {
    if notes.is_empty() {
        return None;
    }
    let bar = project.ticks_per_bar().max(1);
    let t = |f: i64| project.frames_to_ticks(f.max(0), rate);
    let mut from = t(pass.start);
    let mut to = t(pass.stop);
    if let Some((ls, le)) = pass.wrapped_loop {
        from = from.min(t(ls));
        to = to.max(t(le));
    }
    for n in notes {
        from = from.min(t(n.start));
        to = to.max(t(n.end));
    }
    let start = from.div_euclid(bar) * bar;
    let mut end = (to.div_euclid(bar) + 1) * bar;
    // A stop exactly on a bar line needs no extra empty bar, unless a note ends there.
    if to % bar == 0 && to > start {
        end = to;
    }
    if let Some((_, le)) = pass.wrapped_loop {
        end = end.max(t(le));
    }
    let mut clip = MidiClip::empty(start, (end - start).max(bar));
    clip.name = name.to_string();
    clip.notes = notes.iter().zip(1..).map(|(n, id)| in_ticks(project, rate, n, id, start)).collect();
    Some(clip)
}

/// A recorded note as one of a clip that starts at `start`.
fn in_ticks(project: &Project, rate: f64, n: &FrameNote, id: u32, start: Ticks) -> Note {
    let t = |f: i64| project.frames_to_ticks(f.max(0), rate);
    let s = t(n.start);
    Note { id, pitch: n.pitch, start: s - start, length: (t(n.end) - s).max(1), velocity: n.velocity.clamp(1, 127), muted: false }
}

/// What recording does with the MIDI clips already on the track.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordMode {
    /// Notes played over a clip join it.
    #[default]
    Overdub,
    /// The same, and the clip's own notes in the time that was recorded go. Round a loop every
    /// round is a take of its own.
    Replace,
}

/// What one track recorded in a pass, before it joins the project (see [`land`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Recorded {
    pub track: TrackId,
    /// Every note of the pass in a clip of its own.
    pub clip: MidiClip,
    /// The time that was recorded over, in ticks.
    pub span: (Ticks, Ticks),
    /// Its rounds of the loop, when notes were played in more than one.
    pub rounds: Option<Rounds>,
}

/// A recording that went round the loop.
#[derive(Debug, Clone, PartialEq)]
pub struct Rounds {
    /// The loop, in ticks.
    pub start: Ticks,
    pub end: Ticks,
    /// The notes of each round that has any, relative to the loop start.
    pub takes: Vec<Vec<Note>>,
    /// The last round that was not cut off by Stop.
    pub last: usize,
    /// The notes before the loop, relative to the recording's clip.
    pub before: Vec<Note>,
}

/// The rounds of a recording whose own clip starts at `from`.
fn rounds(project: &Project, rate: f64, notes: &[FrameNote], pass: &Pass, from: Ticks) -> Option<Rounds> {
    let (ls, le) = pass.wrapped_loop?;
    let (before, inside): (Vec<&FrameNote>, Vec<&FrameNote>) = notes.iter().partition(|n| n.start < ls);
    let mut played: Vec<u32> = inside.iter().map(|n| n.round).collect();
    played.sort_unstable();
    played.dedup();
    if played.len() < 2 {
        return None;
    }
    let (start, end) = (project.frames_to_ticks(ls, rate), project.frames_to_ticks(le, rate));
    let mut ids = 1..;
    let mut take = |of: &[&FrameNote], start: Ticks, end: Ticks| -> Vec<Note> {
        let notes = of.iter().zip(&mut ids).map(|(n, id)| in_ticks(project, rate, n, id, start));
        notes.map(|n| Note { length: n.length.min(end - start - n.start).max(1), ..n }).collect()
    };
    let takes = played
        .iter()
        .map(|r| {
            let of: Vec<&FrameNote> = inside.iter().copied().filter(|n| n.round == *r).collect();
            take(&of, start, end)
        })
        .collect();
    let last = played.iter().rposition(|r| *r < pass.round).unwrap_or(played.len() - 1);
    Some(Rounds { start, end, takes, last, before: take(&before, from, start) })
}

impl Recorded {
    /// The recording as a clip that fills `start..end`: notes begun outside go, and one that rings
    /// on past the end stops there.
    pub fn fit(&mut self, start: Ticks, end: Ticks) {
        let shift = start - self.clip.start;
        let length = end - start;
        for n in &mut self.clip.notes {
            n.start -= shift;
            n.length = n.length.min(length - n.start);
        }
        self.clip.notes.retain(|n| n.start >= 0 && n.length > 0);
        if let Some(r) = &mut self.rounds {
            r.before.clear();
        }
        (self.clip.start, self.clip.length) = (start, length);
        self.span = (self.span.0.max(start), self.span.1.min(end));
    }
}

/// The recording of each track (in track order), each holding every note of the pass. `tracks`
/// are the instrument tracks that were armed when the pass started (the ones that received its
/// notes); tracks deleted or no longer instrument tracks since are skipped. Empty when nothing
/// was played.
pub fn recordings(project: &Project, rate: f64, tracks: &[TrackId], events: &[CapturedEvent], pass: &Pass) -> Vec<Recorded> {
    let notes = pair_notes(events, pass);
    let (from, to) = pass.wrapped_loop.map_or((pass.start, pass.stop), |(ls, le)| (pass.start.min(ls), pass.stop.max(le)));
    let t = |f: i64| project.frames_to_ticks(f.max(0), rate);
    project
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Instrument && tracks.contains(&t.id))
        .filter_map(|tr| {
            let clip = recorded_clip(project, rate, &tr.name, &notes, pass)?;
            let rounds = rounds(project, rate, &notes, pass, clip.start);
            Some(Recorded { track: tr.id, clip, span: (t(from), t(to)), rounds })
        })
        .collect()
}

/// The part of a clip's content that repeats until its end: a loop, a step pattern, or none.
fn repeating(c: &MidiClip) -> Option<(Ticks, Ticks)> {
    match (&c.pattern, c.clip_loop.filter(|l| l.on)) {
        (Some(p), _) => Some((0, p.length())),
        (None, Some(l)) => Some((l.start, l.end)),
        (None, None) => None,
    }
    .filter(|r| r.1 > r.0)
}

/// Whether a note `at` ticks into the content plays in `span` (ticks into the clip).
fn plays_in(c: &MidiClip, at: Ticks, span: (Ticks, Ticks)) -> bool {
    let (from, to) = (span.0.max(0), span.1.min(c.length));
    match repeating(c) {
        Some((_, end)) if at >= end => false,
        // The first repeat at or after the span's start.
        Some((start, end)) if at >= start && at < from => {
            let period = end - start;
            at + (from - at + period - 1) / period * period < to
        }
        _ => at >= from && at < to,
    }
}

/// `clip` with the recorded `notes` (relative to it) written in, without its own notes in `span`
/// when they are replaced.
fn merged(clip: &MidiClip, notes: &[Note], span: (Ticks, Ticks), mode: RecordMode) -> Vec<Note> {
    let mut out: Vec<Note> = clip.notes.iter().filter(|n| mode == RecordMode::Overdub || !plays_in(clip, n.start, span)).copied().collect();
    let first = clip.notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
    for (id, n) in (first..).zip(notes) {
        let (start, end) = match repeating(clip) {
            Some((from, to)) if n.start >= to => (from + (n.start - from) % (to - from), to),
            Some((_, to)) => (n.start, to),
            None => (n.start, clip.length),
        };
        out.push(Note { id, start, length: n.length.min(end - start).max(1), ..*n });
    }
    crate::midi::sort_notes(&mut out);
    out
}

/// A new clip recorded on a Drum Rack: a step pattern as long as the clip with every hit on its
/// step. Notes that no pad answers stay as they were played.
fn on_the_grid(clip: MidiClip) -> MidiClip {
    let empty = StepPattern::new(StepRows::Pads);
    let steps = (clip.length + empty.rate.ticks() - 1) / empty.rate.ticks();
    let pattern = StepPattern { steps: steps.clamp(1, STEP_LIMIT as Ticks) as u16, ..empty }.played(&clip.notes);
    MidiClip { notes: steps::bake_into(&pattern, &clip.notes), pattern: Some(pattern), ..clip }
}

/// Puts the rounds of a recording into the project as takes: of the clip that is on the loop, or
/// of a new one where nothing is. `None` when another clip is in the way.
fn land_rounds(clips: &[MidiClip], r: &Recorded, rounds: &Rounds) -> Option<Command> {
    let mut over = clips.iter().filter(|c| c.start < rounds.end && c.end() > rounds.start);
    let Some(c) = over.next() else {
        let empty = MidiClip { name: r.clip.name.clone(), ..MidiClip::empty(rounds.start, rounds.end - rounds.start) };
        let MidiTakeState { notes, takes } = empty.with_passes(&rounds.takes, rounds.last);
        return Some(Command::AddMidiClip { track: r.track, clip: MidiClip { notes, takes, ..empty } });
    };
    let on_it = (c.start, c.end()) == (rounds.start, rounds.end) && c.pattern.is_none();
    let once = c.clip_loop.is_none_or(|l| !l.on || l == ClipLoop::whole(c.length));
    (over.next().is_none() && on_it && once).then(|| Command::SetMidiTakes {
        clip: c.id,
        state: c.with_passes(&rounds.takes, rounds.last),
        label: "Record".into(),
    })
}

/// The commands that put recordings into the project: notes played over a clip go into it, the
/// others into new clips that end where the next clip starts. On a Drum Rack new clips are step
/// patterns, and what is played over a pattern of its pads goes on that pattern's steps. When
/// recording replaces, the rounds of a loop become takes. A recording whose track is gone (it
/// can be deleted while the pass's audio takes load) is dropped. New clips have id 0, so a batch
/// assigns them when it runs.
pub fn land(project: &Project, recorded: Vec<Recorded>, mode: RecordMode) -> Vec<Command> {
    let mut out = Vec::new();
    for mut r in recorded {
        let Some(track) = project.track(r.track).filter(|t| t.kind == TrackKind::Instrument) else { continue };
        let rack = track.instrument_plugin.as_ref().is_some_and(is_drum_rack);
        if mode == RecordMode::Replace
            && !rack
            && let Some(mut rounds) = r.rounds.take()
            && let Some(takes) = land_rounds(&track.midi_clips, &r, &rounds)
        {
            out.push(takes);
            // What was played on the way to the loop lands as usual, in front of it.
            r.clip.notes = std::mem::take(&mut rounds.before);
            r.clip.length = rounds.start - r.clip.start;
            r.span.1 = rounds.start;
        }
        let mut rest: Vec<Note> = r.clip.notes.iter().map(|n| Note { start: n.start + r.clip.start, ..*n }).collect();
        for c in &track.midi_clips {
            let over = |n: &Note| n.start >= c.start && n.start < c.end();
            let here: Vec<Note> = rest.iter().filter(|n| over(n)).map(|n| Note { start: n.start - c.start, ..*n }).collect();
            rest.retain(|n| !over(n));
            let span = (r.span.0 - c.start, r.span.1 - c.start);
            let notes = merged(c, &here, span, mode);
            if let Some(pattern) = c.pattern.as_ref().filter(|p| rack && p.rows == StepRows::Pads) {
                let kept = steps::rederive(pattern, &c.notes, &merged(c, &[], span, mode)).played(&here);
                if kept != *pattern || notes != c.notes {
                    let notes = steps::bake_into(&kept, &notes);
                    out.push(Command::SetMidiContent { clip: c.id, notes, pattern: Some(kept) });
                }
            } else if notes != c.notes {
                out.push(Command::SetMidiNotes { clip: c.id, notes });
            }
        }
        // What was played between the clips: a new clip for each gap.
        while let Some(first) = rest.first().map(|n| n.start) {
            let from = track.midi_clips.iter().map(|c| c.end()).filter(|&e| e <= first).max().unwrap_or(0).max(r.clip.start);
            let to = track.midi_clips.iter().map(|c| c.start).filter(|&s| s > first).min().unwrap_or(Ticks::MAX).min(r.clip.end());
            let (here, later): (Vec<Note>, Vec<Note>) = rest.into_iter().partition(|n| n.start < to);
            let notes = here.iter().map(|n| Note { start: n.start - from, length: n.length.min(to - n.start).max(1), ..*n }).collect();
            let clip = MidiClip { start: from, length: to - from, notes, ..r.clip.clone() };
            out.push(Command::AddMidiClip { track: r.track, clip: if rack { on_the_grid(clip) } else { clip } });
            rest = later;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::PPQ;

    const RATE: f64 = 48_000.0;
    // 120 BPM: one beat = 24 000 frames, one 4/4 bar = 96 000 frames.
    const BEAT: i64 = 24_000;
    const BAR: i64 = 4 * BEAT;

    fn on(frame: i64, pitch: u8, velocity: u8) -> CapturedEvent {
        CapturedEvent { frame, round: 0, on: true, pitch, velocity }
    }
    fn off(frame: i64, pitch: u8) -> CapturedEvent {
        CapturedEvent { frame, round: 0, on: false, pitch, velocity: 0 }
    }
    fn pass(start: i64, stop: i64) -> Pass {
        Pass { start, stop, wrapped_loop: None, round: 0 }
    }

    #[test]
    fn pairs_notes_and_closes_held_ones_at_stop() {
        let ev = [on(100, 60, 90), on(200, 64, 80), off(300, 60), on(400, 60, 70), off(500, 99)];
        let n = pair_notes(&ev, &pass(0, 1000));
        assert_eq!(
            n,
            vec![
                FrameNote { start: 100, end: 300, round: 0, pitch: 60, velocity: 90 },
                FrameNote { start: 200, end: 1000, round: 0, pitch: 64, velocity: 80 },
                FrameNote { start: 400, end: 1000, round: 0, pitch: 60, velocity: 70 },
            ]
        );
        // A repeated note-on ends the held note first; velocity 0 is a note-off.
        let n = pair_notes(&[on(0, 60, 100), on(50, 60, 90), on(80, 60, 0)], &pass(0, 1000));
        assert_eq!(n.iter().map(|n| (n.start, n.end)).collect::<Vec<_>>(), [(0, 50), (50, 80)]);
    }

    #[test]
    fn a_note_on_and_off_in_one_callback_is_the_shortest_note() {
        // Same frame: kept, one frame long, looped pass or not (not stretched to the loop end).
        let ev = [on(BAR + 10, 60, 100), off(BAR + 10, 60)];
        assert_eq!(
            pair_notes(&ev, &pass(0, 2 * BAR)),
            vec![FrameNote { start: BAR + 10, end: BAR + 11, round: 0, pitch: 60, velocity: 100 }]
        );
        let looped = Pass { start: BAR, stop: BAR + BEAT, wrapped_loop: Some((BAR, 3 * BAR)), round: 1 };
        assert_eq!(pair_notes(&ev, &looped)[0].end, BAR + 11);
    }

    #[test]
    fn clip_spans_from_start_bar_to_bar_after_last_note() {
        let p = Project::default();
        // Record from beat 2 of bar 1 to beat 2 of bar 2; one note in bar 2 held past stop.
        let notes = pair_notes(&[on(BAR + BEAT, 69, 100)], &pass(BEAT, BAR + 2 * BEAT));
        let c = recorded_clip(&p, RATE, "Keys", &notes, &pass(BEAT, BAR + 2 * BEAT)).unwrap();
        assert_eq!((c.start, c.length, c.name.as_str()), (0, 8 * PPQ, "Keys"));
        assert_eq!((c.notes[0].start, c.notes[0].length, c.notes[0].pitch), (5 * PPQ, PPQ, 69));
        // Stopping exactly on a bar line adds no empty bar.
        let pa = pass(BAR, 3 * BAR);
        let notes = pair_notes(&[on(BAR + 10, 60, 100), off(BAR + BEAT, 60)], &pa);
        let c = recorded_clip(&p, RATE, "Keys", &notes, &pa).unwrap();
        assert_eq!((c.start, c.length), (4 * PPQ, 8 * PPQ));
        // Nothing played: no clip.
        assert!(recorded_clip(&p, RATE, "Keys", &[], &pa).is_none());
    }

    #[test]
    fn looped_pass_covers_the_loop_and_overdubs() {
        let p = Project::default();
        // Loop bars 2..4; two passes through it, a note in each, one held across the wrap.
        let pa = Pass { start: BAR, stop: BAR + BEAT, wrapped_loop: Some((BAR, 3 * BAR)), round: 1 };
        let ev = [
            on(BAR + BEAT, 60, 100),
            off(BAR + 2 * BEAT, 60),
            on(3 * BAR - 1000, 62, 90),
            off(BAR + 500, 62),
            on(2 * BAR, 64, 80),
            off(2 * BAR + BEAT, 64),
        ];
        let notes = pair_notes(&ev, &pa);
        assert_eq!(notes.iter().find(|n| n.pitch == 62).unwrap().end, 3 * BAR, "held across the wrap ends at the loop end");
        let c = recorded_clip(&p, RATE, "Keys", &notes, &pa).unwrap();
        assert_eq!((c.start, c.length), (4 * PPQ, 8 * PPQ));
        assert_eq!(c.notes.len(), 3);
    }

    #[test]
    fn one_clip_per_recorded_instrument_track() {
        use crate::{Document, Origin};
        let mut doc = Document::new(Project::default());
        let inst = doc.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument).unwrap().id;
        let audio = doc.project().tracks.iter().find(|t| t.kind == TrackKind::Audio).unwrap().id;
        let pa = pass(0, 2 * BAR);
        let got = recordings(doc.project(), RATE, &[inst], &[on(BEAT, 60, 100), off(2 * BEAT, 60)], &pa);
        assert_eq!(got.len(), 1);
        assert!(recordings(doc.project(), RATE, &[inst], &[], &pa).is_empty());
        // Audio tracks never record notes.
        assert_eq!(recordings(doc.project(), RATE, &[inst, audio], &[on(BEAT, 60, 100)], &pa).len(), 1);
        assert!(recordings(doc.project(), RATE, &[audio], &[on(BEAT, 60, 100)], &pa).is_empty());
        // A track deleted before the recording lands is dropped.
        let gone = Project { tracks: vec![], ..doc.project().clone() };
        assert!(land(&gone, got.clone(), RecordMode::Overdub).is_empty());
        let cmds = land(doc.project(), got, RecordMode::Overdub);
        let before = doc.project().track(inst).unwrap().midi_clips.len();
        doc.execute(Command::Batch { label: "Record".into(), commands: cmds }, Origin::User).unwrap();
        let t = doc.project().track(inst).unwrap();
        assert_eq!(t.midi_clips.len(), before + 1);
        let c = t.midi_clips.iter().find(|c| c.notes.len() == 1 && c.notes[0].start == PPQ).unwrap();
        assert_eq!(c.length, 8 * PPQ);
        assert_eq!(doc.undo_label(), Some("Record"));
        assert!(doc.undo().unwrap());
        assert_eq!(doc.project().track(inst).unwrap().midi_clips.len(), before);
    }

    #[test]
    fn notes_over_a_clip_join_it_or_replace_its_own() {
        use crate::midi::ClipLoop;
        use crate::{ClipId, Document, Origin};
        let mut doc = Document::new(Project::default());
        let inst = doc.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument).unwrap().id;
        let note = |id: u32, start: i64| Note { id, pitch: 40, start, length: PPQ / 2, velocity: 80, muted: false };
        // Bars 2 and 3 play a one-bar loop with a note on each beat.
        let mut clip = MidiClip::empty(4 * PPQ, 8 * PPQ);
        clip.id = ClipId(77);
        clip.notes = (0..4).map(|b| note(b as u32 + 1, b * PPQ)).collect();
        clip.clip_loop = Some(ClipLoop { on: true, start: 0, end: 4 * PPQ, span: 0 });
        doc.execute(Command::AddMidiClip { track: inst, clip }, Origin::User).unwrap();
        // Recorded from bar 1 to the second beat of bar 3: a note before the clip, one in its repeat.
        let pa = pass(0, 2 * BAR + 2 * BEAT);
        let ev = [on(0, 60, 100), off(BEAT, 60), on(2 * BAR + BEAT, 62, 100), off(2 * BAR + 2 * BEAT, 62)];
        let got = recordings(doc.project(), RATE, &[inst], &ev, &pa);
        let written = |cmds: &[Command]| match &cmds[0] {
            Command::SetMidiNotes { clip: ClipId(77), notes } => notes.iter().map(|n| (n.pitch, n.start / PPQ)).collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        };
        let cmds = land(doc.project(), got.clone(), RecordMode::Overdub);
        assert_eq!(written(&cmds), [(40, 0), (40, 1), (62, 1), (40, 2), (40, 3)]);
        // The first note went into a clip that ends where the looping one starts.
        assert!(matches!(&cmds[1], Command::AddMidiClip { clip, .. } if (clip.start, clip.length, clip.notes.len()) == (0, 4 * PPQ, 1)));
        assert_eq!(cmds.len(), 2);
        // Every beat of the loop was recorded over once.
        assert_eq!(written(&land(doc.project(), got, RecordMode::Replace)), [(62, 1)]);
        // Recording only the second beat of the repeat replaces that one.
        let pa = pass(2 * BAR + BEAT, 2 * BAR + 2 * BEAT);
        let got = recordings(doc.project(), RATE, &[inst], &ev[2..], &pa);
        assert_eq!(written(&land(doc.project(), got, RecordMode::Replace)), [(40, 0), (62, 1), (40, 2), (40, 3)]);
    }
    /// Three rounds of bars 2 and 3 from bar 1 on, stopped in the third: a note on the way, one in
    /// the first round, two in the second (held over the wrap) and one in the third.
    #[test]
    fn replacing_round_a_loop_keeps_every_round_as_a_take() {
        use crate::{Document, Origin};
        let mut doc = Document::new(Project::default());
        let inst = doc.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument).unwrap().id;
        let at = |e: CapturedEvent, round| CapturedEvent { round, ..e };
        let ev = [
            on(BEAT, 50, 100),
            off(2 * BEAT, 50),
            on(BAR, 60, 100),
            off(BAR + BEAT, 60),
            // Later in the loop than the first round's: only the round tells them apart.
            at(on(2 * BAR, 61, 100), 1),
            at(off(2 * BAR + BEAT, 61), 1),
            at(on(3 * BAR - BEAT, 62, 100), 1),
            at(off(BAR + BEAT, 62), 2),
            at(on(BAR + BEAT, 63, 100), 2),
        ];
        let pa = Pass { start: 0, stop: BAR + 2 * BEAT, wrapped_loop: Some((BAR, 3 * BAR)), round: 2 };
        let record = |doc: &mut Document, mode| {
            let commands = land(doc.project(), recordings(doc.project(), RATE, &[inst], &ev, &pa), mode);
            doc.execute(Command::Batch { label: "Record".into(), commands }, Origin::User).unwrap();
            doc.project().track(inst).unwrap().midi_clips.clone()
        };
        let pitches = |n: &[Note]| n.iter().map(|n| n.pitch).collect::<Vec<_>>();
        let all = record(&mut doc, RecordMode::Overdub);
        assert_eq!((all.len(), pitches(&all[0].notes), all[0].takes.is_none()), (1, vec![50, 60, 63, 61, 62], true));
        assert!(doc.undo().unwrap());

        let clips = record(&mut doc, RecordMode::Replace);
        let spans: Vec<_> = clips.iter().map(|c| (c.start / PPQ, c.length / PPQ, pitches(&c.notes))).collect();
        assert_eq!(spans, [(0, 4, vec![50]), (4, 8, vec![61, 62])], "the last whole round plays");
        let takes = clips[1].takes.as_ref().unwrap();
        assert_eq!(takes.all.iter().map(|t| pitches(t)).collect::<Vec<_>>(), [vec![60], vec![61, 62], vec![63]]);
        assert_eq!(takes.all[1][1].length, PPQ, "held to the end of the loop");

        // Recording over the same bars again adds to the folder.
        let again = record(&mut doc, RecordMode::Replace);
        assert_eq!((again.len(), again[1].takes.as_ref().unwrap().all.len(), again[1].id), (2, 6, clips[1].id));
        assert_eq!(pitches(&again[1].notes), [61, 62]);
    }

    #[test]
    fn a_drum_rack_records_hits_on_steps() {
        use crate::{ClipId, Document, Origin, builtin};
        let mut doc = Document::new(Project::default());
        let inst = doc.project().tracks.iter().find(|t| t.kind == TrackKind::Instrument).unwrap().id;
        let rack = builtin::find("drum-rack").unwrap().instantiate();
        doc.execute(Command::SetInstrumentPlugin { track: inst, device: Some(rack) }, Origin::User).unwrap();
        let run = |doc: &mut Document, ev: &[CapturedEvent], pa: &Pass, mode: RecordMode| {
            let commands = land(doc.project(), recordings(doc.project(), RATE, &[inst], ev, pa), mode);
            doc.execute(Command::Batch { label: "Record".into(), commands }, Origin::User).unwrap();
        };
        let cells = |doc: &Document| -> Vec<(u8, u16, u8)> {
            let c = doc.project().track(inst).unwrap().midi_clips.last().unwrap();
            assert!(c.notes.iter().filter(|n| n.pitch < 60).all(|n| n.start % (PPQ / 4) == 0), "{:?}", c.notes);
            c.pattern.as_ref().unwrap().cells.iter().map(|c| (c.key, c.step, c.velocity)).collect()
        };
        // A kick a little late on beat 1, a snare a little early on beat 2, and a note no pad has.
        let hits =
            [on(900, 36, 110), off(4000, 36), on(BEAT - 800, 38, 90), off(BEAT + 9000, 38), on(BEAT + 777, 80, 60), off(BEAT + 9000, 80)];
        run(&mut doc, &hits, &pass(0, BAR), RecordMode::Overdub);
        assert_eq!(cells(&doc), [(36, 0, 110), (38, 4, 90)]);
        let c = doc.project().track(inst).unwrap().midi_clips[0].clone();
        assert_eq!((c.length, c.pattern.as_ref().unwrap().steps), (4 * PPQ, 16));
        assert!(c.notes.iter().any(|n| n.pitch == 80 && n.start % (PPQ / 4) != 0), "as it was played");
        // Another round on it: a hat, the snare again but harder, and a kick early for the next bar.
        let more = [on(BEAT + 100, 38, 120), off(BEAT + 200, 38), on(2 * BEAT, 42, 70), off(2 * BEAT + 10, 42), on(BAR - 300, 37, 50)];
        run(&mut doc, &more, &pass(0, BAR), RecordMode::Overdub);
        assert_eq!(cells(&doc), [(36, 0, 110), (37, 0, 50), (38, 4, 120), (42, 8, 70)]);
        // Replacing the second half of the bar takes the hat.
        run(&mut doc, &[on(3 * BEAT, 36, 80), off(3 * BEAT + 10, 36)], &pass(2 * BEAT, BAR), RecordMode::Replace);
        assert_eq!(cells(&doc), [(36, 0, 110), (36, 12, 80), (37, 0, 50), (38, 4, 120)]);
        assert_eq!(doc.project().track(inst).unwrap().midi_clips.len(), 1);
        assert_ne!(c.id, ClipId(0));
    }
}
