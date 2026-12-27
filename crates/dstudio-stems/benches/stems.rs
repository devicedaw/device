//! Cost of Split into stems: a stretch of 7.8 s, the least the network hears at once. A clip takes
//! this for every 5.9 s of it, on the render worker. Prints measurements only.
//!
//! usage: DSTUDIO_STEM_MODEL=stems-htdemucs-f16.gguf cargo bench -p dstudio-stems

use dstudio_stems::{RATE, Splitter};
use std::f32::consts::TAU;
use std::hint::black_box;
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let Some(model) = std::env::var_os("DSTUDIO_STEM_MODEL").map(PathBuf::from) else {
        return eprintln!("DSTUDIO_STEM_MODEL not set: nothing to measure");
    };
    let start = Instant::now();
    let splitter = Splitter::open(&model).expect("a stem model");
    println!("reading the model                 {:9.1} ms", start.elapsed().as_secs_f64() * 1e3);
    let mix: Vec<f32> = (0..(5.8 * RATE) as usize)
        .flat_map(|i| {
            let t = i as f32 / RATE as f32;
            [0.3 * (TAU * 55.0 * t).sin(), 0.2 * (TAU * 440.0 * t).sin()]
        })
        .collect();
    let mut runs: Vec<f64> = (0..5)
        .map(|_| {
            let start = Instant::now();
            black_box(splitter.split(black_box(&mix), |_| true)).expect("stems");
            start.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    runs.sort_by(f64::total_cmp);
    println!("Splitter::split 5.8 s stereo      {:9.1} ms (median of {})", runs[runs.len() / 2], runs.len());
}
