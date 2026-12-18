//! Audio tracks playing an extra output of an instrument plugin (spec 032).
use dstudio_core::*;
use std::collections::HashMap;

fn pin(track: TrackId, output: u16) -> Option<PluginInput> {
    Some(PluginInput { track, output })
}

#[test]
fn plugin_input_is_validated_undoable_and_reaches_the_snapshot() {
    let mut d = Document::new(Project::default());
    let (audio, inst) = (d.project().tracks[0].id, d.project().tracks[1].id);
    let set = |d: &mut Document, track, input| d.execute(Command::SetTrackPluginInput { track, input }, Origin::User);
    // Only an audio track reads, only an instrument track is read, outputs count from 1.
    assert!(set(&mut d, inst, pin(audio, 1)).is_err());
    assert!(set(&mut d, audio, pin(audio, 1)).is_err());
    assert!(set(&mut d, audio, pin(inst, 0)).is_err());
    assert!(set(&mut d, audio, pin(inst, PluginInput::MAX_OUTPUT + 1)).is_err());
    assert!(set(&mut d, audio, pin(TrackId(999), 1)).is_err());
    assert_eq!(d.project().tracks[0].plugin_input, None);

    set(&mut d, audio, pin(inst, 2)).unwrap();
    assert_eq!(d.undo_label(), Some("Input Change"));
    let (snap, _) = snapshot::build(d.project(), 48_000.0, &HashMap::new());
    assert_eq!(snap.tracks[0].plugin_input, Some((inst.0, 2)));
    assert_eq!(snap.tracks[1].plugin_input, None);
    // A track takes a device input or a plugin output, not both.
    let device_in = Some(InputSource { channel: 0, stereo: false });
    assert!(d.execute(Command::SetTrackInput { track: audio, input: device_in }, Origin::User).is_err());
    d.undo().unwrap();
    assert_eq!(d.project().tracks[0].plugin_input, None);
    d.redo().unwrap();
    assert_eq!(d.project().tracks[0].plugin_input, pin(inst, 2));
    set(&mut d, audio, None).unwrap();
    d.execute(Command::SetTrackInput { track: audio, input: device_in }, Origin::User).unwrap();
    assert!(set(&mut d, audio, pin(inst, 1)).is_err());
}

#[test]
fn deleting_the_source_track_clears_its_readers_until_undone() {
    let mut d = Document::new(Project::default());
    let (audio, inst) = (d.project().tracks[0].id, d.project().tracks[1].id);
    d.execute(Command::SetTrackPluginInput { track: audio, input: pin(inst, 1) }, Origin::User).unwrap();
    d.execute(Command::RemoveTrack { track: inst }, Origin::User).unwrap();
    assert_eq!(d.project().tracks[0].plugin_input, None);
    d.undo().unwrap();
    assert_eq!(d.project().track(audio).unwrap().plugin_input, pin(inst, 1));
    assert!(d.project().track(inst).is_some());
}

#[test]
fn new_tracks_may_take_a_plugin_output_and_the_routing_is_saved() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Document::new(Project::default());
    let inst = d.project().tracks[1].id;
    let mut t = Track::new(TrackId(0), TrackKind::Audio, "Kick", ColorIndex::FIRST);
    t.plugin_input = pin(inst, 1);
    d.execute(Command::AddTrack { index: Some(2), track: t.clone() }, Origin::User).unwrap();
    let kick = d.project().tracks[2].id;
    let mut bad = t.clone();
    bad.plugin_input = pin(TrackId(999), 1);
    assert!(d.execute(Command::AddTrack { index: None, track: bad }, Origin::User).is_err());

    persist::save(d.project(), dir.path()).unwrap();
    let loaded = persist::load(dir.path()).unwrap().project;
    assert_eq!(loaded.track(kick).unwrap().plugin_input, pin(inst, 1));
    // Tracks without one don't write the field: older versions read these projects unchanged.
    let json = serde_json::to_string(&Project::default()).unwrap();
    assert!(!json.contains("plugin_input"));
}
