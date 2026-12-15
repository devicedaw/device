//! End-to-end plugin delay compensation from the project model: two audio
//! tracks play the same impulse clip; `AddDevice` puts DStudioTestLatency
//! (CLAP, N = 1000 frames from its state) on one of them → snapshot →
//! publish → offline render. With compensation the impulses line up (one
//! impulse of double amplitude, L = 1000 frames late); switched off they
//! are N frames apart, as before compensation existed.

mod common;

use common::{PAN_C, add_asset, add_clip, clap_effect, engine, render_left, write_impulse_wav};
use dstudio_core::*;
use dstudio_engine::{LatencyReport, PluginInfo};
use std::collections::HashMap;

const N: u32 = 1000;
const IMPULSE_AT: usize = 4800;

fn latency_plugin() -> PluginRef {
    clap_effect("DStudioTestLatency.clap", "studio.dstudio.test.latency", "DStudio Test Latency")
}

fn nonzero(v: &[f32]) -> Vec<usize> {
    v.iter().enumerate().filter(|(_, x)| **x != 0.0).map(|(i, _)| i).collect()
}

#[test]
fn latency_plugin_on_one_of_two_tracks_is_compensated_and_toggle_off_restores_the_offset() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("impulse.wav");
    write_impulse_wav(&wav, 9600, IMPULSE_AT as u32);

    let engine = engine(512);
    engine.set_plugin_catalog(&[PluginInfo { plugin: latency_plugin(), has_editor: false, audio_inputs: 2, audio_outputs: 2 }]);
    assert!(engine.delay_compensation_enabled(), "on by default");
    let mut doc = Document::new(Project::default());
    let info = engine.load_file(&wav).unwrap();
    let asset = add_asset(&mut doc, &wav, 2, info.frames);
    let mut map = HashMap::new();
    map.insert(asset, info.asset_id);

    // A second audio track; both get the same clip.
    doc.execute(Command::AddTrack { index: None, track: Track::new(TrackId(0), TrackKind::Audio, "Audio 2", ColorIndex(2)) }, Origin::User)
        .unwrap();
    let audio: Vec<TrackId> = doc.project().tracks.iter().filter(|t| t.kind == TrackKind::Audio).map(|t| t.id).collect();
    assert_eq!(audio.len(), 2);
    for &track in &audio {
        add_clip(&mut doc, track, asset, "impulse", 9600);
    }
    let mut dev = Device::new(latency_plugin());
    dev.state = Some(device::b64::encode(&N.to_le_bytes()));
    doc.execute(Command::AddDevice { track: audio[0], index: None, device: dev }, Origin::User).unwrap();
    let dev_id = doc.project().tracks.iter().find(|t| t.id == audio[0]).unwrap().devices[0].id;

    let (snap, skipped) = snapshot::build(doc.project(), engine.sample_rate(), &map);
    assert!(skipped.is_empty());
    engine.publish(&snap).unwrap();
    assert!(engine.plugin_load_errors().is_empty(), "{:?}", engine.plugin_load_errors());
    assert_eq!(engine.plugin_latency(dev_id), N);

    // Compensated: one impulse of double amplitude at t + L.
    let report = engine.latency_report();
    let expected_tracks: Vec<(u64, u32)> = snap.tracks.iter().map(|t| (t.track_id, if t.track_id == audio[0].0 { N } else { 0 })).collect();
    assert_eq!(report, LatencyReport { total_frames: N, tracks: expected_tracks.clone(), clamped: false });
    let on = render_left(&engine, 9600);
    assert_eq!(nonzero(&on), vec![IMPULSE_AT + N as usize]);
    assert!((on[IMPULSE_AT + N as usize] - 2.0 * 0.5 * PAN_C).abs() < 1e-6, "{}", on[IMPULSE_AT + N as usize]);
    assert_eq!(engine.transport().position, 9600);
    assert_eq!(engine.audible_position(), 9600 - N as i64);

    // Off: misaligned by N, exactly like the engine without compensation.
    engine.set_delay_compensation(false);
    assert!(!engine.delay_compensation_enabled());
    assert_eq!(engine.latency_report(), LatencyReport { total_frames: 0, tracks: expected_tracks, clamped: false });
    let off = render_left(&engine, 9600);
    assert_eq!(nonzero(&off), vec![IMPULSE_AT, IMPULSE_AT + N as usize]);
    assert!((off[IMPULSE_AT] - 0.5 * PAN_C).abs() < 1e-6);
    assert_eq!(engine.audible_position(), 9600);

    // Bypassing the device keeps the compensated timing (the slot delays by N).
    engine.set_delay_compensation(true);
    doc.execute(Command::SetDeviceEnabled { device: dev_id, enabled: false }, Origin::User).unwrap();
    let (snap, _) = snapshot::build(doc.project(), engine.sample_rate(), &map);
    engine.publish(&snap).unwrap();
    assert_eq!(engine.latency_report().total_frames, N);
    assert_eq!(nonzero(&render_left(&engine, 9600)), vec![IMPULSE_AT + N as usize]);
}
