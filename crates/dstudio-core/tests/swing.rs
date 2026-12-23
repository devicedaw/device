//! A MIDI clip's swing (spec 039): notes stay as written and play late on every second step.

use dstudio_core::midi::{ClipLoop, ClipSwing, MidiClip, Note};
use dstudio_core::*;

const SIXTEENTH: i64 = PPQ / 4;

fn note(id: u32, start: i64) -> Note {
    Note { id, pitch: 60, start, length: 100, velocity: 100, muted: false }
}

/// A one-bar clip at bar 1 with sixteenths 0 to 3 and one in between, swung by half.
fn doc(clip_loop: Option<ClipLoop>) -> (Document, ClipId) {
    let mut d = Document::new(Project::default());
    let track = Track::new(TrackId(0), TrackKind::Instrument, "Keys", ColorIndex::FIRST);
    d.execute(Command::AddTrack { index: None, track }, Origin::User).unwrap();
    let track = d.project().tracks.last().unwrap().id;
    let notes = vec![note(1, 0), note(2, SIXTEENTH), note(3, SIXTEENTH + SIXTEENTH / 2), note(4, 2 * SIXTEENTH), note(5, 3 * SIXTEENTH)];
    let clip = MidiClip { id: ClipId(500), notes, clip_loop, ..MidiClip::empty(0, 4 * PPQ) };
    d.execute(Command::AddMidiClip { track, clip }, Origin::User).unwrap();
    let swing = Some(ClipSwing { grid: 16, amount: 50 });
    d.execute(Command::SetClipSwing { clip: ClipId(500), swing }, Origin::User).unwrap();
    (d, ClipId(500))
}

fn plays(d: &Document, clip: ClipId) -> Vec<i64> {
    let c = d.project().midi_clip(clip).unwrap();
    c.playing_notes().iter().map(|n| c.start + n.start).collect()
}

#[test]
fn every_second_step_plays_late() {
    let (mut d, clip) = doc(None);
    let late = SIXTEENTH / 4;
    let want = [0, SIXTEENTH + late, SIXTEENTH + SIXTEENTH / 2, 2 * SIXTEENTH, 3 * SIXTEENTH + late];
    assert_eq!(plays(&d, clip), want);
    // The engine gets the same.
    let (s, _) = snapshot::build(d.project(), 48_000.0, &Default::default());
    let frames: Vec<i64> = s.tracks.last().unwrap().notes.iter().map(|n| n.start).collect();
    let mut want: Vec<i64> = want.iter().map(|t| t * 48_000 / (2 * PPQ)).collect();
    want.sort_unstable();
    assert_eq!(frames, want);
    d.undo().unwrap();
    assert_eq!(plays(&d, clip)[1], SIXTEENTH);
    let too_much = Command::SetClipSwing { clip, swing: Some(ClipSwing { grid: 16, amount: 101 }) };
    assert!(d.execute(too_much, Origin::User).is_err());
}

#[test]
fn the_parts_of_a_split_play_what_the_clip_played() {
    for clip_loop in [None, Some(ClipLoop::whole(PPQ))] {
        // An odd step in, where the right part would swing the other way round.
        for at in [2 * SIXTEENTH, 3 * SIXTEENTH] {
            let (mut d, clip) = doc(clip_loop);
            let mut whole = plays(&d, clip);
            d.execute(Command::SplitClip { clip, at, new_id: ClipId(501) }, Origin::User).unwrap();
            let mut parts = plays(&d, clip);
            parts.extend(plays(&d, ClipId(501)));
            whole.sort_unstable();
            parts.sort_unstable();
            assert_eq!(parts, whole, "cut at {at}, loop {clip_loop:?}");
        }
    }
}
