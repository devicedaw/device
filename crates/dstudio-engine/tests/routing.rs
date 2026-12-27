//! End-to-end routing through the Rust wrapper (spec 002, A7): a track's send
//! and its Out reach the master through a return track, and the routing goes
//! through `Engine::publish` on ABI v9.
//!
//! Every track is panned hard left (left gain 1, right gain 0), so the left
//! channel carries the signal unscaled.

mod common;

use common::{engine, render, write_ramp_wav};
use dstudio_core::snapshot::{ClipSnapshot, SendSnapshot, SessionSnapshot, TrackSnapshot};
use dstudio_engine::Engine;

fn track(id: u64) -> TrackSnapshot {
    TrackSnapshot {
        track_id: id,
        is_return: false,
        is_master: false,
        output: None,
        sends: Vec::new(),
        gain: 1.0,
        pan: -1.0,
        trim: 1.0,
        width: 1.0,
        mono: false,
        mute: false,
        solo: false,
        instrument: false,
        notes: vec![],
        controllers: vec![],
        synth: None,
        devices: vec![],
        instrument_plugin: None,
        automation: vec![],
        arm: false,
        monitor: false,
        input: None,
        plugin_input: None,
        clips: vec![],
    }
}

/// Track 1 plays the ramp; track 9 is a return. `route` adjusts the tracks.
fn publish(e: &Engine, asset: u64, frames: u32, route: impl FnOnce(&mut TrackSnapshot, &mut TrackSnapshot)) {
    let mut t = track(1);
    t.clips = vec![ClipSnapshot {
        clip_id: 1,
        engine_asset: asset,
        timeline_start: 0,
        source_offset: 0,
        length: frames as i64,
        gain: 1.0,
        warp: None,
        clip_loop: None,
        fades: Default::default(),
        fade_curves: Default::default(),
    }];
    let mut r = track(9);
    r.is_return = true;
    route(&mut t, &mut r);
    let snap = SessionSnapshot {
        tracks: vec![t, r],
        master_gain: 1.0,
        master_automation: vec![],
        device_assets: Default::default(),
        tempo: vec![],
        click_quarters: 1.0,
    };
    e.publish(&snap).unwrap();
}

fn left(e: &Engine, total: usize) -> Vec<f32> {
    e.seek(0).unwrap();
    e.play().unwrap();
    let out = render(e, total);
    e.stop().unwrap();
    out.iter().step_by(2).copied().collect()
}

#[test]
fn send_and_output_reach_the_master_through_a_return() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ramp.wav");
    let frames = 4_000;
    let src = write_ramp_wav(&path, frames);
    let e = engine(256);
    let asset = e.load_file(&path).unwrap().asset_id;
    let n = frames as usize;

    // Post-fader send at 0.5 into a return at gain 0.5: direct + 0.25.
    publish(&e, asset, frames, |t, r| {
        t.gain = 0.5;
        t.sends.push(SendSnapshot { target: 9, gain: 0.5, pre_fader: false });
        r.gain = 0.5;
    });
    let l = left(&e, n);
    for i in (0..n).step_by(97) {
        let want = src[i] * 0.5 + src[i] * 0.5 * 0.5 * 0.5;
        assert!((l[i] - want).abs() < 1e-6, "post send frame {i}: {} vs {want}", l[i]);
    }

    // Pre-fader: the send ignores the track's fader.
    publish(&e, asset, frames, |t, _| {
        t.gain = 0.5;
        t.sends.push(SendSnapshot { target: 9, gain: 0.5, pre_fader: true });
    });
    let l = left(&e, n);
    for i in (0..n).step_by(97) {
        let want = src[i] * 0.5 + src[i] * 0.5;
        assert!((l[i] - want).abs() < 1e-6, "pre send frame {i}: {} vs {want}", l[i]);
    }

    // Out to the return: the master hears the track only through it, so
    // muting the return silences the track.
    publish(&e, asset, frames, |t, r| {
        t.output = Some(9);
        r.gain = 0.25;
    });
    let l = left(&e, n);
    for i in (0..n).step_by(97) {
        assert!((l[i] - src[i] * 0.25).abs() < 1e-6, "output frame {i}");
    }
    publish(&e, asset, frames, |t, r| {
        t.output = Some(9);
        r.mute = true;
    });
    assert!(left(&e, n).iter().all(|&v| v == 0.0), "a muted return silences what is routed to it");
}

#[test]
fn routing_to_a_track_that_is_not_a_return_is_refused() {
    let e = engine(256);
    let mut t = track(1);
    t.sends.push(SendSnapshot { target: 2, gain: 1.0, pre_fader: false });
    let snap = SessionSnapshot {
        tracks: vec![t, track(2)],
        master_gain: 1.0,
        master_automation: vec![],
        device_assets: Default::default(),
        tempo: vec![],
        click_quarters: 1.0,
    };
    assert!(e.publish(&snap).is_err());
}
