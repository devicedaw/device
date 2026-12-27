//! Takes from a looped recording: choosing a take, comping, undo, splitting and saving.

use dstudio_core::*;

/// A 2 s loop recorded three times round (a 6 s file): the clip at beat 4 plays the last pass.
fn doc() -> (Document, ClipId) {
    let mut d = Document::new(Project::default());
    let track = d.project().tracks[0].id;
    let asset = Asset {
        id: AssetId(0),
        relative_path: None,
        absolute_path: "/nonexistent/take.wav".into(),
        sample_rate: 48_000.0,
        channels: 1,
        frames: 48_000 * 6,
    };
    d.execute(Command::AddAsset { asset }, Origin::User).unwrap();
    let asset = d.project().assets[0].id;
    let clip = Clip {
        id: ClipId(0),
        asset,
        name: "Audio".into(),
        start: 4 * PPQ,
        source_offset: 2 * 96_000,
        source_length: 96_000,
        gain: 1.0,
        warp: Default::default(),
        disabled: false,
        clip_loop: None,
        fades: Default::default(),
        takes: vec![-192_000, -96_000, 0],
        comp: Vec::new(),
    };
    d.execute(Command::AddClip { track, clip }, Origin::User).unwrap();
    let c = d.project().tracks[0].clips[0].id;
    (d, c)
}

fn clip(d: &Document) -> &Clip {
    &d.project().tracks[0].clips[0]
}

#[test]
fn choosing_a_take_plays_its_pass_and_undoes() {
    let (mut d, c) = doc();
    assert_eq!(clip(&d).current_take(), Some(2));
    d.execute(Command::SetClipTake { clip: c, take: 0 }, Origin::User).unwrap();
    assert_eq!(d.undo_label(), Some("Choose Take"));
    assert_eq!(clip(&d).source_offset, 0, "take 1 is the first pass");
    assert_eq!(clip(&d).takes, vec![0, 96_000, 192_000]);
    assert_eq!(clip(&d).current_take(), Some(0));
    d.execute(Command::SetClipTake { clip: c, take: 1 }, Origin::User).unwrap();
    assert_eq!(clip(&d).source_offset, 96_000);
    d.undo().unwrap();
    d.undo().unwrap();
    assert_eq!(clip(&d).source_offset, 192_000);
    assert_eq!(clip(&d).takes, vec![-192_000, -96_000, 0]);
}

#[test]
fn a_missing_take_or_a_clip_without_takes_is_refused() {
    let (mut d, c) = doc();
    assert!(d.execute(Command::SetClipTake { clip: c, take: 3 }, Origin::User).is_err());
    let mut plain = clip(&d).clone();
    plain.id = ClipId(0);
    plain.takes.clear();
    let track = d.project().tracks[0].id;
    d.execute(Command::AddClip { track, clip: plain }, Origin::User).unwrap();
    let id = d.project().tracks[0].clips.iter().find(|c| c.takes.is_empty()).unwrap().id;
    assert!(d.execute(Command::SetClipTake { clip: id, take: 0 }, Origin::User).is_err());
}

#[test]
fn a_take_outside_the_recording_is_refused() {
    let (d, _) = doc();
    // Lengthened to 4 s from 2 s in: take 3 would need the file to run on to 8 s.
    let mut long = clip(&d).clone();
    long.source_length = 2 * 96_000;
    long.source_offset = 96_000;
    long.takes = vec![-96_000, 0, 96_000];
    assert!(long.with_take(2, 48_000 * 6).is_err(), "take 3 would run past the end of the file");
    assert!(long.with_take(0, 48_000 * 6).is_ok());
}

#[test]
fn splitting_keeps_the_takes_in_step_for_comping() {
    let (mut d, c) = doc();
    // Split at beat 6 (1 s into the clip), then play take 1 on the right part only.
    d.execute(Command::SplitClip { clip: c, at: 6 * PPQ, new_id: ClipId(0) }, Origin::User).unwrap();
    let right = d.project().tracks[0].clips[1].clone();
    assert_eq!(right.source_offset, 192_000 + 48_000);
    assert_eq!(right.takes, vec![-192_000, -96_000, 0]);
    d.execute(Command::SetClipTake { clip: right.id, take: 0 }, Origin::User).unwrap();
    let right = &d.project().tracks[0].clips[1];
    assert_eq!(right.source_offset, 48_000, "the second half of the first pass");
    assert_eq!(clip(&d).source_offset, 192_000, "the left part still plays take 3");
}

#[test]
fn a_comp_plays_a_copy_and_splits_with_the_clip() {
    let (mut d, c) = doc();
    let frames = 48_000 * 6;
    // Take 1 over the second half second, take 2 to the end.
    for (take, from, to) in [(0, 216_000, 240_000), (1, 240_000, 288_000)] {
        let takes = clip(&d).with_take_over(take, from, to, frames).unwrap();
        d.execute(Command::SetClipTakes { clip: c, takes, label: "Comp Takes".into() }, Origin::User).unwrap();
    }
    assert_eq!(d.undo_label(), Some("Comp Takes"));
    // It plays its own copy of the recording, once that is made.
    let key = clip(&d).copy_key().unwrap();
    let a = key.asset;
    let snap = |copies| snapshot::build_full(d.project(), 48_000.0, &[(a, 7)].into(), &copies, &Default::default());
    assert_eq!(snap(Default::default()).1, [c.0]);
    let (s, skipped) = snap([(key, 8)].into());
    let cs = &s.tracks[0].clips[0];
    assert_eq!((skipped.len(), cs.engine_asset, cs.source_offset, cs.length), (0, 8, 192_000, 96_000));
    // A split leaves each part its own share; a whole take ends the comp.
    d.execute(Command::SplitClip { clip: c, at: 6 * PPQ, new_id: ClipId(0) }, Origin::User).unwrap();
    let takes = |i: usize| d.project().tracks[0].clips[i].take_parts().iter().map(|p| p.2).collect::<Vec<_>>();
    assert_eq!((takes(0), takes(1)), (vec![2, 0], vec![1]));
    let before = clip(&d).clone();
    d.execute(Command::SetClipTake { clip: c, take: 1 }, Origin::User).unwrap();
    assert!(clip(&d).comp.is_empty());
    d.undo().unwrap();
    assert_eq!(clip(&d), &before, "undo brings the comp back");
}

#[test]
fn takes_save_only_when_present() {
    let (d, _) = doc();
    let json = serde_json::to_string(clip(&d)).unwrap();
    assert!(json.contains("\"takes\":[-192000,-96000,0]"));
    let back: Clip = serde_json::from_str(&json).unwrap();
    assert_eq!(&back, clip(&d));
    let mut plain = clip(&d).clone();
    plain.takes.clear();
    let json = serde_json::to_string(&plain).unwrap();
    assert!(!json.contains("takes"));
    let back: Clip = serde_json::from_str(&json).unwrap();
    assert!(back.takes.is_empty(), "clips saved without takes load without them");
}

#[test]
fn removing_silence_keeps_the_takes_in_step() {
    let (d, c) = doc();
    let whole = d.project().clip(c).unwrap().clone();
    // The recording in steps of 0.1 s: this pass is loud for its first and last half second.
    let peaks: Vec<[f32; 2]> = (0..60).map(|i| if (45..55).contains(&i) { [0.0, 0.0] } else { [-0.4, 0.4] }).collect();
    let (edit, ids) = dstudio_core::silence::remove(d.project(), &whole, &peaks, 4_800.0).unwrap();
    let mut after = Document::new(d.project().clone());
    after.execute(edit, Origin::User).unwrap();
    for id in ids {
        assert_eq!(after.project().clip(id).unwrap().takes, whole.takes);
    }
}
