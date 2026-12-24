//! Controller lanes in MIDI clips (spec 039).

use dstudio_core::controllers::{Controller, ControllerPoint};
use dstudio_core::snapshot;
use dstudio_core::*;

const BAR: Ticks = 4 * PPQ;

fn at(at: Ticks, value: u16) -> ControllerPoint {
    ControllerPoint { at, value }
}

/// A document with one one-bar clip at bar 1 (looping off) whose lanes hold `points`.
fn doc(lanes: &[(Controller, Vec<ControllerPoint>)]) -> (Document, ClipId) {
    let mut d = Document::new(Project::default());
    let track = Track::new(TrackId(0), TrackKind::Instrument, "Keys", ColorIndex::FIRST);
    d.execute(Command::AddTrack { index: None, track }, Origin::User).unwrap();
    let track = d.project().tracks.last().unwrap().id;
    let clip = MidiClip { id: ClipId(500), clip_loop: None, ..MidiClip::empty(0, BAR) };
    d.execute(Command::AddMidiClip { track, clip }, Origin::User).unwrap();
    for (controller, points) in lanes {
        d.execute(Command::SetControllerPoints { clip: ClipId(500), controller: *controller, points: points.clone() }, Origin::User)
            .unwrap();
    }
    (d, ClipId(500))
}

#[test]
fn points_are_one_undo_step_and_stay_in_order() {
    let (mut d, clip) = doc(&[(Controller::PitchBend, vec![at(PPQ, 16_383), at(0, 0), at(PPQ, 9_000)])]);
    let points = |d: &Document| d.project().midi_clip(clip).unwrap().controller_points(Controller::PitchBend).to_vec();
    assert_eq!(points(&d), [at(0, 0), at(PPQ, 9_000)]);
    d.undo().unwrap();
    assert!(d.project().midi_clip(clip).unwrap().controllers.is_empty());
    d.redo().unwrap();
    assert_eq!(points(&d), [at(0, 0), at(PPQ, 9_000)]);
    let too_high = Command::SetControllerPoints { clip, controller: Controller::Sustain, points: vec![at(0, 128)] };
    assert!(d.execute(too_high, Origin::User).is_err());
}

#[test]
fn a_loop_repeats_its_points_from_the_value_it_started_with() {
    let (d, clip) = doc(&[(Controller::ModWheel, vec![at(0, 10), at(PPQ, 60), at(3 * PPQ, 90)])]);
    let mut c = d.project().midi_clip(clip).unwrap().clone();
    // Off: as written, and back at rest at the clip's end.
    assert_eq!(c.playing_points(Controller::ModWheel), [at(0, 10), at(PPQ, 60), at(3 * PPQ, 90), at(BAR, 0)]);
    // Beats 2 to 3 loop: the second pass starts at the value beat 2 starts with.
    c.clip_loop = Some(midi::ClipLoop { on: true, start: PPQ + PPQ / 2, end: 3 * PPQ + PPQ / 2, span: 0 });
    let got = c.playing_points(Controller::ModWheel);
    assert_eq!(got, [at(0, 10), at(PPQ, 60), at(3 * PPQ, 90), at(3 * PPQ + PPQ / 2, 60), at(BAR, 0)]);
}

#[test]
fn a_split_keeps_the_value_at_the_cut() {
    let (mut d, clip) = doc(&[(Controller::Expression, vec![at(0, 100), at(3 * PPQ, 20)])]);
    let new_id = ClipId(501);
    d.execute(Command::SplitClip { clip, at: 2 * PPQ, new_id }, Origin::User).unwrap();
    let points = |id| d.project().midi_clip(id).unwrap().controller_points(Controller::Expression).to_vec();
    assert_eq!(points(clip), [at(0, 100)]);
    assert_eq!(points(new_id), [at(0, 100), at(PPQ, 20)]);
}

#[test]
fn the_next_clip_wins_where_two_clips_meet() {
    let (mut d, clip) = doc(&[(Controller::PitchBend, vec![at(0, 0)])]);
    let track = d.project().tracks.last().unwrap().id;
    let next = MidiClip { id: ClipId(502), start: BAR, ..d.project().midi_clip(clip).unwrap().clone() };
    d.execute(Command::AddMidiClip { track, clip: next }, Origin::User).unwrap();
    let (s, _) = snapshot::build(d.project(), 48_000.0, &Default::default());
    let got: Vec<(i64, u16)> = s.tracks.last().unwrap().controllers.iter().map(|q| (q.frame, q.value)).collect();
    assert_eq!(got, [(0, 0), (96_000, 0), (192_000, 8_192)]);
}
