//! Clips put over others on their track: the others lose what is covered, or blend over a fade.

use dstudio_core::overlap::over;
use dstudio_core::*;

const BAR: Ticks = 4 * PPQ;

/// The default project with a MIDI clip and an audio clip over each of bars `at` (start, end).
fn doc(at: &[(Ticks, Ticks)]) -> (Document, TrackId, TrackId) {
    let mut d = Document::new(Project::default());
    let (audio, keys) = (d.project().tracks[0].id, d.project().tracks[1].id);
    let asset = Asset {
        id: AssetId(1),
        relative_path: None,
        absolute_path: "/nonexistent/t.wav".into(),
        sample_rate: 48_000.0,
        channels: 2,
        frames: 48_000 * 100,
    };
    d.execute(Command::AddAsset { asset }, Origin::User).unwrap();
    for (i, &(start, end)) in at.iter().enumerate() {
        let clip = Clip {
            id: ClipId(100 + i as u64),
            asset: AssetId(1),
            name: format!("{i}"),
            start: start * BAR,
            source_offset: 0,
            // 120 bpm at 48 kHz: one bar is 2 s.
            source_length: 96_000 * (end - start) as u64,
            gain: 1.0,
            warp: Default::default(),
            disabled: false,
            clip_loop: None,
            fades: Default::default(),
            takes: Vec::new(),
            comp: Vec::new(),
        };
        d.execute(Command::AddClip { track: audio, clip }, Origin::User).unwrap();
        let clip = MidiClip { id: ClipId(200 + i as u64), ..MidiClip::empty(start * BAR, (end - start) * BAR) };
        d.execute(Command::AddMidiClip { track: keys, clip }, Origin::User).unwrap();
    }
    (d, audio, keys)
}

fn put(d: &mut Document, edit: Command) {
    let edit = over(d.project(), edit);
    d.execute(edit, Origin::User).unwrap();
}

/// (start, end) in bars of the clips on `track`, from left to right.
fn bars(d: &Document, track: TrackId) -> Vec<(f64, f64)> {
    let p = d.project();
    let t = p.track(track).unwrap();
    let audio = t.clips.iter().map(|c| (c.start, c.start + p.clip_length_ticks(c)));
    let mut v: Vec<_> = audio.chain(t.midi_clips.iter().map(|c| (c.start, c.end()))).collect();
    v.sort();
    v.iter().map(|&(a, b)| (a as f64 / BAR as f64, b as f64 / BAR as f64)).collect()
}

fn fades(d: &Document, clip: u64) -> (f64, f64) {
    let f = d.project().clip(ClipId(clip)).unwrap().fades;
    (f.fade_in as f64 / BAR as f64, f.fade_out as f64 / BAR as f64)
}

#[test]
fn a_clip_put_over_others_cuts_them_in_one_undo_step() {
    let (mut d, audio, keys) = doc(&[(0, 2), (2, 6), (6, 7), (8, 10)]);
    let before = d.project().clone();
    for (track, id, midi) in [(audio, 103, false), (keys, 203, true)] {
        let depth = d.undo_depth();
        let to = |bar| {
            let (clip, start) = (ClipId(id), bar * BAR);
            if midi { Command::MoveMidiClip { clip, track, start } } else { Command::MoveClip { clip, track, start } }
        };
        put(&mut d, to(3));
        assert_eq!(bars(&d, track), [(0.0, 2.0), (2.0, 3.0), (3.0, 5.0), (5.0, 6.0), (6.0, 7.0)], "a long clip is cut in two");
        put(&mut d, to(5));
        assert_eq!(bars(&d, track), [(0.0, 2.0), (2.0, 3.0), (5.0, 7.0)], "covered clips go");
        put(&mut d, to(1));
        assert_eq!(bars(&d, track), [(0.0, 1.0), (1.0, 3.0)]);
        assert_eq!((d.undo_depth(), d.undo_label()), (depth + 3, Some("Move Clip")));
        for _ in 0..3 {
            d.undo().unwrap();
        }
    }
    assert_eq!(d.project().tracks, before.tracks);
}

#[test]
fn clips_put_down_together_and_clips_elsewhere_stay_whole() {
    let (mut d, _, keys) = doc(&[(0, 2), (2, 4), (4, 6)]);
    let start = |clip, bar| Command::MoveMidiClip { clip: ClipId(clip), track: keys, start: bar * BAR };
    put(&mut d, Command::Batch { label: "Move 2 Clips".into(), commands: vec![start(200, 2), start(201, 3)] });
    assert_eq!(bars(&d, keys), [(2.0, 4.0), (3.0, 5.0), (5.0, 6.0)]);
    let edit = start(202, 8);
    assert_eq!(over(d.project(), edit.clone()), edit, "nothing in the way, nothing added");
}

#[test]
fn a_faded_edge_blends_with_the_clip_it_reaches() {
    let (mut d, audio, _) = doc(&[(0, 4), (4, 8)]);
    let fade = |f_in, f_out| ClipFades { fade_in: f_in * BAR, fade_out: f_out * BAR, ..Default::default() };
    let to = |clip, bar| Command::MoveClip { clip: ClipId(clip), track: audio, start: bar * BAR };
    d.execute(Command::SetClipFades { clip: ClipId(101), fades: fade(2, 0) }, Origin::User).unwrap();
    put(&mut d, to(101, 3));
    assert_eq!(bars(&d, audio), [(0.0, 4.0), (3.0, 7.0)], "less than the fade: both stay whole");
    assert_eq!((fades(&d, 100), fades(&d, 101)), ((0.0, 1.0), (1.0, 0.0)), "and cross over the bar they share");
    put(&mut d, to(101, 1));
    assert_eq!(bars(&d, audio), [(0.0, 2.0), (1.0, 5.0)], "more: the other ends with the fade");
    assert_eq!((fades(&d, 100), fades(&d, 101)), ((0.0, 1.0), (1.0, 0.0)));
    put(&mut d, to(101, 6));
    assert_eq!((fades(&d, 100), fades(&d, 101)), ((0.0, 0.0), (0.0, 0.0)), "apart again, both edges are plain");

    // The fade of a clip that is only in the way doesn't blend; it moves to the new edge.
    d.execute(Command::SetClipFades { clip: ClipId(101), fades: fade(1, 0) }, Origin::User).unwrap();
    put(&mut d, to(100, 5));
    assert_eq!(bars(&d, audio), [(5.0, 7.0), (7.0, 10.0)]);
    let right = d.project().track(audio).unwrap().clips.iter().find(|c| c.start == 7 * BAR).unwrap();
    assert_eq!(right.fades, fade(1, 0));
}
