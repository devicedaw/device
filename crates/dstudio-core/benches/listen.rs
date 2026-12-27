//! Cost of "Let the assistant listen to audio" (roadmap G20): `listen::analyze` on the longest
//! stretch a turn measures (30 s of stereo at 48 kHz), a chord over a 120 BPM click so the key
//! and tempo searches do real work. Runs on the assistant's worker thread, once per turn. Then
//! `chord::chords_in_audio` on the same stretch (15 bars), what Write chords does on its worker.
//! `transcribe::notes` on it is what Transcribe to new track does there. Prints measurements only.
//!
//! usage: cargo bench -p dstudio-core --bench listen

use dstudio_core::{PPQ, Ticks, chord, listen, transcribe};
use std::f64::consts::PI;
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let rate = 48_000.0;
    let frames = (listen::MAX_SECONDS * rate) as usize;
    let samples: Vec<f32> = (0..frames)
        .flat_map(|i| {
            let t = i as f64 / rate;
            let chord: f64 = [220.0, 261.63, 329.63].iter().map(|f| 0.1 * (2.0 * PI * f * t).sin()).sum();
            let p = t % 0.5;
            let click = if p < 0.02 { 0.4 * (2.0 * PI * 2000.0 * t).sin() } else { 0.0 };
            let v = (chord + click) as f32;
            [v, v]
        })
        .collect();
    measure("listen::analyze 30 s stereo 48 kHz", || {
        black_box(listen::analyze(black_box(&samples), rate));
    });
    let mono: Vec<f64> = samples.chunks_exact(2).map(|f| f64::from(f[0])).collect();
    let frame = |t: Ticks| t as f64 / PPQ as f64 * rate / 2.0;
    measure("chord::chords_in_audio 30 s mono 48 kHz", || {
        black_box(chord::chords_in_audio(black_box(&mono), rate, (0, 60 * PPQ), frame, 4 * PPQ, true));
    });
    measure("transcribe::notes 30 s mono 48 kHz", || {
        black_box(transcribe::notes(black_box(&mono), rate));
    });
}

/// Median, fastest and slowest of five runs, after one to warm up.
fn measure(what: &str, run: impl Fn()) {
    run();
    let runs = 5;
    let mut ms = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t0 = Instant::now();
        run();
        ms.push(t0.elapsed().as_secs_f64() * 1e3);
    }
    ms.sort_by(f64::total_cmp);
    println!("{what}: median {:.1} ms, min {:.1} ms, max {:.1} ms ({runs} runs)", ms[runs / 2], ms[0], ms[runs - 1]);
}
