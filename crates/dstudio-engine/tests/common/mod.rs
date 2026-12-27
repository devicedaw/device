//! Setup shared by the integration tests: WAV fixtures, test plugins, document edits and
//! offline renders.
#![allow(dead_code)] // each test crate uses a part of it

use dstudio_core::*;
use dstudio_engine::{Config, Engine};
use std::path::Path;

pub const RATE: u32 = 48_000;
/// Gain of a centred pan.
pub const PAN_C: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// 16-bit PCM WAV from interleaved samples.
pub fn write_wav(path: &Path, rate: u32, channels: u16, samples: &[i16]) {
    let data_len = samples.len() as u32 * 2;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&channels.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
    b.extend_from_slice(&(channels * 2).to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for v in samples {
        b.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

/// WAV with a constant value.
pub fn write_dc_wav(path: &Path, channels: u16, frames: u32, v: i16) {
    write_wav(path, RATE, channels, &vec![v; frames as usize * channels as usize]);
}

/// Mono WAV whose sample i is `(i % 30000) as i16`, so every decoded value is
/// exact in f32 and distinct within the first 30000 frames.
pub fn write_ramp_wav(path: &Path, frames: u32) -> Vec<f32> {
    let samples: Vec<i16> = (0..frames).map(|i| (i % 30_000) as i16).collect();
    write_wav(path, RATE, 1, &samples);
    samples.iter().map(|&v| v as f32 / 32768.0).collect()
}

/// Stereo WAV, silent except one sample of 0.5 at `at`.
pub fn write_impulse_wav(path: &Path, frames: u32, at: u32) {
    let mut samples = vec![0i16; frames as usize * 2];
    samples[at as usize * 2..][..2].fill(16384);
    write_wav(path, RATE, 2, &samples);
}

/// An engine at [`RATE`] without an audio device.
pub fn engine(max_block_size: u32) -> Engine {
    Engine::new(Config { sample_rate: RATE as f64, max_block_size }).unwrap()
}

/// Render `total` frames in odd-sized chunks; returns interleaved stereo.
pub fn render(e: &Engine, total: usize) -> Vec<f32> {
    let mut out = vec![0f32; total * 2];
    let sizes = [7usize, 333, 64, 1, 129, 500];
    let mut done = 0;
    let mut k = 0;
    while done < total {
        let n = sizes[k % sizes.len()].min(total - done);
        e.render_offline(&mut out[done * 2..(done + n) * 2]).unwrap();
        done += n;
        k += 1;
    }
    out
}

/// Left channel of `frames` frames rendered from the start.
pub fn render_left(e: &Engine, frames: usize) -> Vec<f32> {
    e.seek(0).unwrap();
    e.play().unwrap();
    let mut out = vec![0f32; frames * 2];
    for chunk in out.chunks_mut(2 * 300) {
        e.render_offline(chunk).unwrap();
    }
    out.iter().step_by(2).copied().collect()
}

/// A CLAP test effect built with the engine (`bundle` in the test plugin folder).
fn clap_effect(bundle: &str, id: &str, name: &str) -> PluginRef {
    PluginRef {
        format: PluginFormat::Clap,
        id: id.into(),
        path: Some(dstudio_engine::test_plugin_dir().join(bundle).to_string_lossy().into_owned()),
        name: name.into(),
        vendor: "DStudio".into(),
        version: "1.0.0".into(),
        kind: PluginKind::Effect,
    }
}

pub fn clap_gain() -> PluginRef {
    clap_effect("DStudioTestGain.clap", "studio.dstudio.test.gain", "DStudio Test Gain")
}

/// Delays its input by the frame count in its state, and reports that latency.
pub fn clap_latency() -> PluginRef {
    clap_effect("DStudioTestLatency.clap", "studio.dstudio.test.latency", "DStudio Test Latency")
}

pub fn clap_sine() -> PluginRef {
    PluginRef { kind: PluginKind::Instrument, ..clap_effect("DStudioTestSine.clap", "studio.dstudio.test.sine", "DStudio Test Sine") }
}

/// Adds the audio file at `path` to the project.
pub fn add_asset(doc: &mut Document, path: &Path, channels: u32, frames: u64) -> AssetId {
    let asset = Asset {
        id: AssetId(0),
        relative_path: None,
        absolute_path: path.to_string_lossy().into(),
        sample_rate: RATE as f64,
        channels,
        frames,
    };
    doc.execute(Command::AddAsset { asset }, Origin::User).unwrap();
    doc.project().assets.last().unwrap().id
}

/// Adds a clip playing the first `frames` frames of `asset` from the start of the timeline.
pub fn add_clip(doc: &mut Document, track: TrackId, asset: AssetId, name: &str, frames: u64) {
    let clip = Clip {
        id: ClipId(0),
        asset,
        name: name.into(),
        start: 0,
        source_offset: 0,
        source_length: frames,
        gain: 1.0,
        warp: Default::default(),
        disabled: false,
        clip_loop: None,
        fades: Default::default(),
        takes: Vec::new(),
        comp: Vec::new(),
    };
    doc.execute(Command::AddClip { track, clip }, Origin::User).unwrap();
}
