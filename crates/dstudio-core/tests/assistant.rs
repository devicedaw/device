use dstudio_core::assistant::*;
use dstudio_core::*;

fn doc() -> Document {
    Document::new(Project::default())
}

#[test]
fn assist_mode_executes_validated_edits_as_one_undo_step() {
    let mut d = doc();
    let audio = d.project().tracks[0].id.0;
    let raw = format!(
        r#"{{"actions":[
        {{"type":"edit","command":{{"op":"add_track","index":null,"track":{{"id":0,"kind":"audio","name":"Drums","color":2,"gain":1.0,"pan":0.0,"mute":false,"solo":false,"clips":[]}}}}}},
        {{"type":"set_track_volume_db","track":{audio},"db":-6.0}},
        {{"type":"edit","command":{{"op":"set_tempo","bpm":128.0}}}},
        {{"type":"explain","text":"Added drums and turned the audio track down."}}
    ]}}"#
    );
    let turn = parse_turn(&raw).unwrap();
    let plan = plan(&d, Mode::Assist, &turn).unwrap();
    assert_eq!(plan.summary, vec!["Added an audio track, Drums.", "Set Audio volume to -6.0 dB.", "Changed tempo to 128 BPM."]);
    assert_eq!(d.project().tracks.len(), 2, "planning must not modify the document");

    commit(&mut d, &plan).unwrap();
    assert_eq!(d.project().tracks.len(), 3);
    assert_eq!(d.project().tracks[2].name, "Drums");
    assert_eq!(d.project().transport.bpm, 128.0);
    assert_eq!(d.undo_label(), Some("Assistant Edit"));
    d.undo().unwrap();
    assert_eq!(d.project().tracks.len(), 2);
    assert_eq!(d.project().transport.bpm, 120.0);
    assert_eq!(d.project().tracks[0].gain, 1.0);
}

#[test]
fn teach_mode_rejects_any_edit_but_allows_highlights() {
    let d = doc();
    let t = d.project().tracks[0].id.0;
    let ok = parse_turn(&format!(
        r#"{{"actions":[{{"type":"highlight","target":"transport.bpm","note":"Double-click to type a tempo"}},
                        {{"type":"highlight","target":"track:{t}:volume","note":"Drag to set level"}},
                        {{"type":"explain","text":"Tempo lives in the transport bar."}}]}}"#
    ))
    .unwrap();
    let p = plan(&d, Mode::Teach, &ok).unwrap();
    assert!(p.batch.is_none());
    assert_eq!(p.highlights.len(), 2);

    let bad = parse_turn(r#"{"actions":[{"type":"explain","text":"x"},{"type":"edit","command":{"op":"set_tempo","bpm":90.0}}]}"#).unwrap();
    assert_eq!(plan(&d, Mode::Teach, &bad), Err(AssistantError::EditInTeachMode { index: 1 }));
}

#[test]
fn invalid_targets_and_edits_are_rejected_before_execution() {
    let d = doc();
    let t = parse_turn(r#"{"actions":[{"type":"highlight","target":"window.self_destruct","note":""}]}"#).unwrap();
    assert!(matches!(plan(&d, Mode::Assist, &t), Err(AssistantError::UnknownTarget(_))));
    let t = parse_turn(r#"{"actions":[{"type":"highlight","target":"track:999:volume","note":""}]}"#).unwrap();
    assert!(matches!(plan(&d, Mode::Assist, &t), Err(AssistantError::UnknownTarget(_))));
    let t = parse_turn(r#"{"actions":[{"type":"edit","command":{"op":"set_tempo","bpm":90.0}},{"type":"edit","command":{"op":"set_tempo","bpm":5000.0}}]}"#).unwrap();
    assert!(matches!(plan(&d, Mode::Assist, &t), Err(AssistantError::InvalidEdit { index: 1, .. })));
    assert!(matches!(parse_turn("not json"), Err(AssistantError::Malformed(_))));
}

#[test]
fn later_edits_may_reference_tracks_created_earlier_in_the_turn() {
    let mut d = doc();
    // The model can't know the new id, so it creates with an explicit id.
    let next = d.project().next_id;
    let raw = format!(
        r#"{{"actions":[
        {{"type":"edit","command":{{"op":"add_track","index":null,"track":{{"id":{next},"kind":"audio","name":"Vox","color":3,"gain":1.0,"pan":0.0,"mute":false,"solo":false,"clips":[]}}}}}},
        {{"type":"edit","command":{{"op":"set_track_pan","track":{next},"pan":-0.25}}}}]}}"#
    );
    let p = plan(&d, Mode::Assist, &parse_turn(&raw).unwrap()).unwrap();
    assert_eq!(p.summary[1], "Panned Vox 25% left.");
    commit(&mut d, &p).unwrap();
    assert_eq!(d.project().track(TrackId(next)).unwrap().pan, -0.25);
}

#[test]
fn state_description_and_schema_are_well_formed() {
    let d = doc();
    let s = describe_state(d.project());
    assert_eq!(s["tracks"].as_array().unwrap().len(), 2);
    assert_eq!(s["tracks"][0]["volume_db"], 0.0);
    assert_eq!(s["tempo_bpm"], 120.0);
    let schema = project_tool_schema();
    assert_eq!(schema["properties"]["actions"]["items"]["oneOf"].as_array().unwrap().len(), 6);
    // The model sees each track's chain and the built-ins it may add, with their parameters.
    assert!(s["tracks"][1]["instrument"]["builtin"].is_string());
    let cat = builtin_catalog();
    let cat = cat.as_array().unwrap();
    assert!(cat.iter().any(|d| d["id"] == "compressor" && d["params"].as_array().is_some_and(|p| !p.is_empty())));
}

#[test]
fn the_assistant_adds_a_built_in_effect_and_sets_its_parameters_in_one_step() {
    let mut d = doc();
    let audio = d.project().tracks[0].id.0;
    let raw = format!(
        r#"{{"actions":[
        {{"type":"add_builtin_device","track":{audio},"device":"compressor","params":{{"threshold":-18.0}}}},
        {{"type":"add_builtin_device","track":{audio},"device":"no-such-device"}}
    ]}}"#
    );
    // An unknown device fails the whole turn: nothing half-applies.
    assert!(matches!(plan(&d, Mode::Assist, &parse_turn(&raw).unwrap()), Err(AssistantError::InvalidEdit { index: 1, .. })));
    let raw =
        format!(r#"{{"actions":[{{"type":"add_builtin_device","track":{audio},"device":"compressor","params":{{"threshold":-18.0}}}}]}}"#);
    let p = plan(&d, Mode::Assist, &parse_turn(&raw).unwrap()).unwrap();
    assert!(p.summary[0].starts_with("Added Compressor to Audio"), "{:?}", p.summary);
    commit(&mut d, &p).unwrap();
    let dev = &d.project().tracks[0].devices[0];
    assert_eq!(dev.params.get("threshold"), Some(&-18.0));
    // Its parameter is now in the state, and editable by id.
    let s = describe_state(d.project());
    assert_eq!(s["tracks"][0]["devices"][0]["params"]["threshold"], -18.0);
    let raw = format!(
        r#"{{"actions":[{{"type":"edit","command":{{"op":"set_device_param","device":{},"param":"threshold","value":-12.0}}}}]}}"#,
        dev.id.0
    );
    let p = plan(&d, Mode::Assist, &parse_turn(&raw).unwrap()).unwrap();
    commit(&mut d, &p).unwrap();
    assert_eq!(d.project().tracks[0].devices[0].params.get("threshold"), Some(&-12.0));
    // Point mode may not add devices.
    let raw = format!(r#"{{"actions":[{{"type":"add_builtin_device","track":{audio},"device":"compressor"}}]}}"#);
    assert!(matches!(plan(&d, Mode::Teach, &parse_turn(&raw).unwrap()), Err(AssistantError::EditInTeachMode { index: 0 })));
}

#[test]
fn the_state_lists_only_changed_device_parameters() {
    // The catalogue (every parameter and default) is sent once and cached; each turn's state
    // carries only what a device changed, so it stays small however many devices there are.
    let d = doc();
    let s = describe_state(d.project()).to_string();
    assert!(s.len() < 8_000, "{} bytes", s.len());
    assert!(!s.contains("builtin_devices"));
}

#[test]
fn a_real_reply_that_colours_and_points_at_a_new_track_is_accepted() {
    // A real reply (Nov 2026) gave a new track "color":"#3a7bd5" and highlighted that track's
    // lane; both rejected the whole turn.
    let d = doc();
    let next = d.project().next_id;
    let raw = format!(
        r##"{{"actions":[{{"type":"edit","command":{{"op":"add_track","index":null,"track":{{"id":{next},"kind":"instrument","name":"Bass","color":"#3a7bd5","gain":1.0,"pan":0.0,"mute":false,"solo":false,"clips":[]}}}}}},
            {{"type":"highlight","target":"track:{next}:lane","note":"Your new bassline"}}]}}"##
    );
    let p = plan(&d, Mode::Assist, &parse_turn(&raw).unwrap()).unwrap();
    assert_eq!(p.summary, vec!["Added an instrument track, Bass."]);
    assert_eq!(p.highlights.len(), 1);
    // Numeric colours are untouched, including a section's 0xRRGGBB.
    let t = parse_turn(r#"{"actions":[{"type":"edit","command":{"op":"set_section_color","section":1,"color":16711680}}]}"#).unwrap();
    assert!(matches!(&t.actions[0], AssistantAction::Edit { command: Command::SetSectionColor { color: 16711680, .. } }));
}

#[test]
fn notes_sent_with_id_zero_get_their_own_ids() {
    // A real reply (Nov 2026, through an AI app) gave every note of a new bassline id 0, which
    // failed the whole edit as "duplicate note id 0".
    let d = doc();
    let next = d.project().next_id;
    let raw = format!(
        r#"{{"actions":[{{"type":"edit","command":{{"op":"add_track","track":{{"id":{next},"kind":"instrument","name":"Bass","color":0,"gain":1.0,"pan":0.0,"mute":false,"solo":false,"clips":[]}}}}}},
            {{"type":"edit","command":{{"op":"add_midi_clip","track":{next},"clip":{{"id":{clip},"name":"Bassline","start":0,"length":3840,"notes":[
                {{"id":0,"pitch":36,"start":0,"length":400,"velocity":100}},
                {{"id":7,"pitch":43,"start":480,"length":400,"velocity":100}},
                {{"pitch":41,"start":960,"length":400,"velocity":100}},
                {{"id":0,"pitch":39,"start":1440,"length":400,"velocity":100}}]}}}}}}]}}"#,
        clip = next + 1
    );
    let turn = parse_turn(&raw).unwrap();
    let AssistantAction::Edit { command: Command::AddMidiClip { clip, .. } } = &turn.actions[1] else { panic!("{:?}", turn.actions[1]) };
    let ids: Vec<u32> = clip.notes.iter().map(|n| n.id).collect();
    assert_eq!(ids, [8, 7, 9, 10], "new notes are numbered after the largest id sent; sent ids are kept");
    let p = plan(&d, Mode::Assist, &turn).unwrap();
    assert!(p.batch.is_some());
}

/// Every action and edit command in the tool schema, as the model reads it, is accepted.
#[test]
fn every_documented_action_and_command_is_accepted() {
    // The project the examples are about (see `EDIT_EXAMPLES`).
    let mut d = doc();
    let mut run = |cmd| d.execute(cmd, Origin::User).unwrap();
    run(Command::AddTrack { index: None, track: Track::new(TrackId(4), TrackKind::Return, "Return", ColorIndex::FIRST) });
    let asset = Asset {
        id: AssetId(5),
        relative_path: None,
        absolute_path: "/take.wav".into(),
        sample_rate: 48_000.0,
        channels: 2,
        frames: 96_000,
    };
    run(Command::AddAsset { asset });
    let clip =
        r#"{"op":"add_clip","track":1,"clip":{"id":6,"asset":5,"name":"","start":0,"source_offset":0,"source_length":96000,"gain":1}}"#;
    run(serde_json::from_str(clip).unwrap());
    run(Command::AddMidiClip { track: TrackId(2), clip: MidiClip { id: ClipId(7), ..MidiClip::empty(0, 4 * PPQ) } });
    let compressor = Device { id: DeviceId(8), ..builtin::find("compressor").unwrap().instantiate() };
    run(Command::AddDevice { track: TrackId(1), index: None, device: compressor });
    let section = Section { id: SectionId(9), name: "Intro".into(), color: 0, length: 16 * PPQ };
    run(Command::InsertSection { index: None, section });

    let schema = tool_schema();
    let mut examples = 0;
    for action in schema["properties"]["actions"]["items"]["oneOf"].as_array().unwrap() {
        let props = action["properties"].as_object().unwrap();
        if let Some((kind, field)) = [("edit", "command"), ("app", "action")].into_iter().find(|(kind, _)| props["type"]["const"] == *kind)
        {
            for line in props[field]["description"].as_str().unwrap().lines().filter(|l| l.starts_with('{')) {
                let example = serde_json::Deserializer::from_str(line).into_iter::<serde_json::Value>().next().unwrap().unwrap();
                let turn = serde_json::json!({"actions": [{"type": kind, field: example}]});
                let turn = parse_turn(&turn.to_string()).unwrap_or_else(|e| panic!("{e}: {line}"));
                plan(&d, Mode::Assist, &turn).unwrap_or_else(|e| panic!("{e}: {line}"));
                examples += 1;
            }
            continue;
        }
        // The other actions are described field by field: a value of each documented type must parse.
        let value = |p: &serde_json::Value| match p["type"].as_str() {
            None => p["const"].clone(),
            Some("string") => "x".into(),
            Some("object") => serde_json::json!({}),
            Some("array") => serde_json::json!([]),
            Some(_) => 1.into(),
        };
        let action: serde_json::Map<_, _> = props.iter().map(|(k, p)| (k.clone(), value(p))).collect();
        parse_turn(&serde_json::json!({"actions": [action]}).to_string()).unwrap_or_else(|e| panic!("{e}: {action:?}"));
    }
    assert!(examples > 35, "only {examples} examples found in the schema");
}

#[test]
fn a_lesson_is_for_point_mode_and_points_at_real_controls() {
    let d = doc();
    let run = |mode, steps: &str| {
        let turn =
            parse_turn(&format!(r#"{{"actions":[{{"type":"lesson","title":"Beat","parts":[{{"title":"Tempo","steps":[{steps}]}}]}}]}}"#));
        plan(&d, mode, &turn.unwrap()).map(|p| p.lesson.map(|l| l.parts.len()))
    };
    let tempo = r#"{"target":"transport.bpm","note":"Type 84."}"#;
    assert_eq!(run(Mode::Teach, tempo), Ok(Some(1)));
    assert_eq!(run(Mode::Teach, r#"{"target":"track:selected:lane","note":"Draw a clip."}"#), Ok(Some(1)));
    assert_eq!(run(Mode::Assist, tempo), Ok(None));
    assert_eq!(run(Mode::Teach, ""), Err(AssistantError::EmptyLesson));
    let wrong = |s| matches!(run(Mode::Teach, s), Err(AssistantError::UnknownTarget(_)));
    assert!(wrong(r#"{"target":"transport.magic","note":""}"#) && wrong(r#"{"target":"inspector.pan","note":"","track":99}"#));
}

#[test]
fn what_the_assistant_does_to_the_app_is_checked_like_its_edits() {
    let mut d = doc();
    let section = Section { id: SectionId(40), name: "Chorus".into(), color: 0, length: 16 * PPQ };
    d.execute(Command::InsertSection { index: None, section }, Origin::User).unwrap();
    let run = |mode, action: &str| {
        let turn = parse_turn(&format!(r#"{{"actions":[{{"type":"app","action":{action}}}]}}"#)).unwrap();
        plan(&d, mode, &turn).map(|p| p.app)
    };
    let mp3 = AppAction::Export { format: Some(ExportFormat::Mp3), section: Some(SectionId(40)), bars: None };
    assert_eq!(run(Mode::Assist, r#"{"do":"export","format":"mp3","section":40}"#), Ok(vec![mp3]));
    for wrong in
        [r#"{"do":"export","section":41}"#, r#"{"do":"export","bars":[5,4]}"#, r#"{"do":"play","bar":0}"#, r#"{"do":"record","track":99}"#]
    {
        assert!(matches!(run(Mode::Assist, wrong), Err(AssistantError::InvalidEdit { index: 0, .. })), "{wrong}");
    }
    // Point leaves the work to the user, but may play and change the mode.
    assert_eq!(run(Mode::Teach, r#"{"do":"save"}"#), Err(AssistantError::EditInTeachMode { index: 0 }));
    assert!(run(Mode::Teach, r#"{"do":"play"}"#).is_ok() && run(Mode::Teach, r#"{"do":"set_mode","mode":"assist"}"#).is_ok());
    // Other apps that control Device are not told about any of it.
    let theirs = project_tool_schema().to_string();
    assert!(!theirs.contains(r#""const":"app""#) && tool_schema().to_string().contains(r#""const":"app""#));
}

#[test]
fn a_huge_note_id_is_refused() {
    // Numbering the new note after it overflowed.
    for id in [u64::MAX, u32::MAX as u64] {
        let raw = format!(
            r#"{{"actions":[{{"type":"edit","command":{{"op":"add_midi_clip","track":2,"clip":{{"id":0,"name":"","start":0,"length":3840,"notes":[
                {{"id":{id},"pitch":60,"start":0,"length":480,"velocity":100}},{{"id":0,"pitch":62,"start":0,"length":480,"velocity":100}}]}}}}}}]}}"#
        );
        assert!(parse_turn(&raw).and_then(|t| plan(&doc(), Mode::Assist, &t)).is_err(), "{id}");
    }
}
