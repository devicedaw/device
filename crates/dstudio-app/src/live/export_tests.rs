//! Export › Project run whole: a small project through the engine, then the written set read back.
use super::{import, set};
use dstudio_core::{ClipId, ColorIndex, MidiClip, Note, PPQ, Project, Track, TrackId, TrackKind, TrackSend};

fn track(id: u64, kind: TrackKind, name: &str) -> Track {
    Track::new(TrackId(id), kind, name, ColorIndex(0))
}

fn player(id: u64, name: &str, output: u64) -> Track {
    let mut t = track(id, TrackKind::Instrument, name);
    t.output = Some(TrackId(output));
    t.midi_clips.push(MidiClip {
        id: ClipId(id + 100),
        name: name.into(),
        start: 0,
        length: PPQ,
        notes: vec![Note { id: 1, pitch: 60, start: 0, length: PPQ, velocity: 100, muted: false }],
        pattern: None,
        disabled: false,
        composer: None,
        scale: None,
        clip_loop: None,
    });
    t
}

/// Exports `p` and returns the set's XML and the notes.
fn export(name: &str, p: Project) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("dstudio-export-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
    let mut c = crate::controller::Controller::new(engine, p);
    c.export_pick_recipe(2);
    c.export.dir = dir.clone();
    c.export.name = "set".into();
    c.export_run();
    let folder = dir.join("set Project");
    let gz = std::fs::read(folder.join("set.als")).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&gz[..]), &mut xml).unwrap();
    let notes = std::fs::read_to_string(folder.join("Device Export Notes.txt")).unwrap_or_default();
    std::fs::remove_dir_all(&dir).unwrap();
    (xml, notes)
}

/// Each track of `kind`: its name, whether it is on, and its output.
fn tracks(xml: &str, kind: &str) -> Vec<(String, bool, String)> {
    let doc = roxmltree::Document::parse(xml).unwrap();
    let v = |t, p| set::value(t, p).unwrap().to_string();
    doc.descendants()
        .filter(|n| n.has_tag_name(kind))
        .map(|t| {
            let on = v(t, "DeviceChain/Mixer/Speaker/Manual") == "true";
            (v(t, "Name/EffectiveName"), on, v(t, "DeviceChain/AudioOutputRouting/UpperDisplayString"))
        })
        .collect()
}

#[test]
fn only_the_rendered_one_of_two_returns_with_one_name_is_turned_off() {
    let mut p = Project::empty("Returns");
    let mut keys = player(1, "Keys", 3);
    keys.sends.push(TrackSend::new(TrackId(2)));
    let mut wet = track(2, TrackKind::Return, "Verb");
    wet.devices.push(dstudio_core::builtin::find("utility").unwrap().instantiate());
    wet.devices[0].id = dstudio_core::DeviceId(50);
    p.tracks = vec![keys, wet, track(3, TrackKind::Return, "Verb")];
    p.next_id = 1000;
    let (xml, _) = export("returns", p);
    assert_eq!(tracks(&xml, "ReturnTrack").iter().map(|t| t.1).collect::<Vec<_>>(), [false, true]);
}

#[test]
fn groups_keep_their_mute_and_the_notes_name_what_they_lose() {
    let mut p = Project::empty("Groups");
    let mut drums = track(1, TrackKind::Group, "Drums");
    drums.gain = 0.5;
    drums.devices.push(dstudio_core::builtin::find("utility").unwrap().instantiate());
    drums.devices[0].id = dstudio_core::DeviceId(50);
    let mut pads = track(3, TrackKind::Group, "Pads");
    pads.mute = true;
    p.tracks = vec![drums, player(2, "Kick", 1), pads, player(4, "Pad", 3)];
    p.next_id = 1000;
    let (xml, notes) = export("groups", p);
    let audio = tracks(&xml, "AudioTrack");
    let out = |name: &str| audio.iter().find(|t| t.0 == name).map(|t| t.2.as_str());
    assert_eq!((out("Kick"), out("Pad")), (Some("Master"), Some("Sends Only")), "{audio:?}");
    assert!(notes.contains("Drums (effects, volume)") && !notes.contains("Pads ("), "{notes}");
    assert!(!notes.contains("The set sounds like"), "{notes}");
    // The renders' folder keeps its name.
    assert!(!notes.replace("Samples/Processed/DStudio", "").contains("DStudio"), "{notes}");
    assert_eq!(import::parse(&xml).unwrap().tracks.len(), 6);
}
