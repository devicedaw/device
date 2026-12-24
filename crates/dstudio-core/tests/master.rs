//! The master as a track of its own: inserts, pan, trim and their automation (spec 041).
use dstudio_core::snapshot::{self, MASTER_BUS};
use dstudio_core::*;
use std::collections::HashMap;

const M: TrackId = TrackId::MASTER;

/// A fresh built-in, by definition id (id 0: adding or loading it gives it one).
fn effect(id: &str) -> Device {
    builtin::find(id).unwrap().instantiate()
}

fn run(d: &mut Document, c: Command) {
    d.execute(c, Origin::User).unwrap();
}

fn build(p: &Project) -> snapshot::SessionSnapshot {
    snapshot::build(p, 48_000.0, &HashMap::new()).0
}

fn lane(target: AutomationTarget) -> Command {
    let mut lane = AutomationLane::new(target.clone());
    lane.points = vec![AutoPoint { time: 0, value: 0.5, curve: 0.0 }];
    Command::SetAutomationLane { track: Some(M), target, lane: Some(lane) }
}

#[test]
fn the_master_takes_inserts_pan_and_trim() {
    let mut d = Document::new(Project::default());
    let bare = build(d.project());
    assert_eq!(bare.tracks.len(), 2, "a bare master adds nothing to play");
    run(&mut d, Command::AddDevice { track: M, index: None, device: effect("reverb") });
    let id = d.project().master.devices[0].id;
    run(&mut d, Command::SetDeviceEnabled { device: id, enabled: false });
    run(&mut d, Command::SetTrackPan { track: M, pan: -0.5 });
    run(&mut d, Command::SetTrackTrim { track: M, trim_db: 3.0 });
    run(&mut d, Command::SetTrackGain { track: M, gain: 0.5 });
    run(&mut d, lane(AutomationTarget::Volume));
    run(&mut d, lane(AutomationTarget::DeviceOn { device: id, name: "Reverb".into() }));

    let snap = build(d.project());
    let bus = snap.tracks.last().unwrap();
    assert!(snap.tracks.len() == 3 && bus.is_master && bus.track_id == MASTER_BUS);
    assert!(!bus.devices[0].enabled && bus.pan == -0.5 && (bus.trim - 1.4125).abs() < 1e-3);
    // Volume, its lane and mute stay after the inserts.
    assert_eq!((bus.automation.len(), snap.master_automation.len(), snap.master_gain), (1, 1, 0.5));
    run(&mut d, Command::SetTrackMute { track: M, mute: true });
    let muted = build(d.project());
    assert!(!muted.tracks[2].mute && muted.master_gain == 0.0 && muted.master_automation.is_empty());

    // A device can move to a track and back, and every step undoes.
    let track = d.project().tracks[0].id;
    run(&mut d, Command::MoveDevice { device: id, track, index: 0 });
    assert!(d.project().master.devices.is_empty() && d.project().find_device(id).unwrap().0.id == track);
    while d.can_undo() {
        d.undo().unwrap();
    }
    assert_eq!(build(d.project()), bare);
}

#[test]
fn the_master_refuses_what_it_does_not_have() {
    let mut d = Document::new(Project::default());
    let track = d.project().tracks[0].id;
    for c in [
        Command::SetTrackSolo { track: M, solo: true },
        Command::SetTrackArm { track: M, arm: true },
        Command::SetTrackWidth { track: M, width: 0.5 },
        Command::RenameTrack { track: M, name: "Mix".into() },
        Command::RemoveTrack { track: M },
        Command::SetTrackOutput { track, output: Some(M) },
        Command::AddTrack { index: None, track: Track::master() },
        lane(AutomationTarget::Width),
    ] {
        assert!(d.execute(c.clone(), Origin::User).is_err(), "{c:?}");
    }
    assert!(!d.can_undo());
}

#[test]
fn the_master_is_saved_in_the_old_shape_until_it_has_more_than_volume() {
    let mut p = Project::default();
    p.master.gain = 0.5;
    let json = serde_json::to_value(&p).unwrap();
    assert!(json["master_gain"] == 0.5 && json.get("master_devices").is_none() && json.get("master").is_none());
    assert_eq!((persist::schema_version_for(&p), serde_json::from_value::<Project>(json).unwrap()), (1, p.clone()));

    p.master.pan = 0.25;
    p.master.devices.push(effect("reverb"));
    let dir = std::env::temp_dir().join(format!("dstudio-master-{}", std::process::id()));
    persist::save(&p, &dir).unwrap();
    let back = persist::load(&dir).unwrap().project;
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(persist::schema_version_for(&p), 3, "older versions would drop the effects");
    assert!(back.master.pan == 0.25 && back.master.devices[0].id.0 > 0 && back.next_id > back.master.devices[0].id.0);
}
