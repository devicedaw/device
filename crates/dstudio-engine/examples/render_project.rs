//! Offline project renderer: renders a `.dsproj` folder through `dstudio-engine` to a 16-bit WAV.
//!
//! Usage:
//!   cargo run --release -p dstudio-engine --example render_project -- <project.dsproj> <out.wav> [start_bar] [bars]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize};

use dstudio_core::{PPQ, persist};
use dstudio_engine::offline::{OfflineRender, Session};

fn write_wav_16(path: &std::path::Path, rate: u32, samples: &[f32]) -> std::io::Result<()> {
    use std::io::Write;
    let data_bytes = (samples.len() * 2) as u32;
    let mut f = std::fs::File::create(path)?;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + data_bytes).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?; // PCM fmt chunk size
    f.write_all(&1u16.to_le_bytes())?; // PCM
    f.write_all(&2u16.to_le_bytes())?; // stereo
    f.write_all(&rate.to_le_bytes())?;
    f.write_all(&(rate * 4).to_le_bytes())?; // byte rate
    f.write_all(&4u16.to_le_bytes())?; // block align
    f.write_all(&16u16.to_le_bytes())?; // bits per sample
    f.write_all(b"data")?;
    f.write_all(&data_bytes.to_le_bytes())?;
    let mut out = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    f.write_all(&out)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: render_project <project.dsproj> <out.wav> [start_bar] [bars]");
        std::process::exit(2);
    }
    let dir = PathBuf::from(&args[0]);
    let out = PathBuf::from(&args[1]);
    let project = persist::load(&dir)?.project;
    let rate = 48_000.0;
    let bpb = project.transport.time_signature.numerator as f64 * (4.0 / project.transport.time_signature.denominator as f64);
    let bar_ticks = (bpb * PPQ as f64).round() as i64;
    let start_bar: i64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let total_bars = project.sections.iter().map(|s| s.length).sum::<i64>() / bar_ticks.max(1);
    let bars: i64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(total_bars.max(8));

    let start_ticks = start_bar * bar_ticks;
    let end_ticks = (start_bar + bars) * bar_ticks;
    let start_frame = (project.ticks_to_seconds(start_ticks) * rate).round() as i64;
    let end_frame = (project.ticks_to_seconds(end_ticks) * rate).round() as i64;
    let frames = (end_frame - start_frame).max(1) as usize;

    let mut session =
        Session::new(OfflineRender { project, rate, transients: HashMap::new(), plugins: Vec::new(), start: start_frame, frames })
            .map_err(|e| format!("offline session init: {e:?}"))?;
    while session.prepare_next(None).map_err(|e| format!("prepare plugin: {e:?}"))?.is_some() {}

    let cancel = AtomicBool::new(false);
    let progress = AtomicUsize::new(0);
    let samples = session.render(&cancel, &progress).map_err(|e| format!("render: {e:?}"))?;
    let peak = samples.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
    let rms = (samples.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / samples.len().max(1) as f64).sqrt();
    write_wav_16(&out, rate as u32, &samples)?;
    eprintln!("rendered {:.2} s to {} (peak={peak:.3}, rms={rms:.3})", frames as f64 / rate, out.display());
    Ok(())
}
