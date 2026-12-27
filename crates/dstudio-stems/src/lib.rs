//! Splits a mix into stems: drums, bass, vocals and the rest. The network was trained by Meta
//! ([Demucs](https://github.com/facebookresearch/demucs), MIT); this crate runs it on the
//! processor, without anything else installed and without sending the audio anywhere.

mod gguf;
mod net;
mod ops;
mod spectrum;

use net::{HEARS, Net};
use std::path::Path;

/// The sample rate the network was trained at.
pub const RATE: f64 = 44_100.0;
/// What it splits a mix into, in the order of [`Splitter::split`]'s result.
pub const STEMS: [&str; 4] = ["Drums", "Bass", "Melodic", "Vocals"];

#[derive(Debug, thiserror::Error)]
pub enum StemsError {
    #[error("the stem model could not be read: {0}")]
    Read(#[from] std::io::Error),
    #[error("the stem model is damaged")]
    Damaged,
    #[error("cancelled")]
    Cancelled,
}

pub struct Splitter {
    net: Net,
    /// All cores but one: playback and the interface carry on meanwhile.
    cores: rayon::ThreadPool,
}

impl Splitter {
    /// Reads the network's weights.
    pub fn open(path: &Path) -> Result<Self, StemsError> {
        let net = Net::new(gguf::read(std::fs::File::open(path)?)?)?;
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        let cores = rayon::ThreadPoolBuilder::new().num_threads((cores - 1).max(1)).build().map_err(std::io::Error::other)?;
        Ok(Self { net, cores })
    }

    /// The stems of `mix` (left and right in turn, at [`RATE`]), each like `mix`. `progress` hears
    /// how much is done, 0..1, and stops the work by answering false.
    pub fn split(&self, mix: &[f32], mut progress: impl FnMut(f32) -> bool + Send) -> Result<[Vec<f32>; 4], StemsError> {
        let frames = mix.len() / 2;
        let mut out: [Vec<f32>; 4] = std::array::from_fn(|_| vec![0.0; mix.len()]);
        let mut heard = vec![0.0; frames];
        // The network hears a few seconds at once. Neighbouring stretches overlap by a quarter and
        // count most in their middle, so no seams are left.
        let step = HEARS / 4 * 3;
        let weight = |i: usize| (i + 1).min(HEARS - i) as f32 / (HEARS / 2) as f32;
        let mut stretch = vec![0.0; 2 * HEARS];
        for start in (0..frames).step_by(step) {
            let here = (frames - start).min(HEARS);
            // A shorter stretch stands in the middle, with what comes before it where there is some.
            let lead = (HEARS - here) / 2;
            for (side, row) in stretch.chunks_exact_mut(HEARS).enumerate() {
                for (i, v) in row.iter_mut().enumerate() {
                    let at = (start + i).checked_sub(lead).filter(|&at| at < frames);
                    *v = at.map_or(0.0, |at| mix[2 * at + side]);
                }
            }
            let mut go_on = |done: f32| progress((start as f32 + done * step.min(here) as f32) / frames as f32);
            let stems = self.cores.install(|| self.net.split(&stretch, &mut go_on)).ok_or(StemsError::Cancelled)?;
            for (out, stem) in out.iter_mut().zip(stems.chunks_exact(2 * HEARS)) {
                let (left, right) = stem.split_at(HEARS);
                for (i, frame) in out[2 * start..].chunks_exact_mut(2).take(here).enumerate() {
                    frame[0] += weight(i) * left[lead + i];
                    frame[1] += weight(i) * right[lead + i];
                }
            }
            heard[start..start + here].iter_mut().enumerate().for_each(|(i, h)| *h += weight(i));
        }
        for out in &mut out {
            for (frame, h) in out.chunks_exact_mut(2).zip(&heard) {
                frame.iter_mut().for_each(|v| *v /= h);
            }
        }
        progress(1.0);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    /// The network on a mix whose parts are known: a bass line and a click every half second. Needs
    /// the model: DSTUDIO_STEM_MODEL names it; CI downloads it (.github/workflows/ci.yml).
    #[test]
    fn a_known_mix_comes_apart() {
        let Some(model) = std::env::var_os("DSTUDIO_STEM_MODEL") else {
            return eprintln!("DSTUDIO_STEM_MODEL not set: stem splitting test not run");
        };
        // Longer than one stretch, so there is a seam.
        let frames = (9.0 * RATE) as usize;
        let mut noise = 1u32;
        let (mut bass, mut drums) = (Vec::new(), Vec::new());
        for i in 0..frames {
            let t = i as f32 / RATE as f32;
            let note = [55.0, 65.4, 49.0, 73.4][(t * 2.0) as usize % 4];
            bass.push(0.3 * (1..5).map(|n| (TAU * note * n as f32 * t).sin() / n as f32).sum::<f32>());
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            drums.push((noise as f32 / u32::MAX as f32 - 0.5) * (-(t % 0.5) * 40.0).exp());
        }
        let mix: Vec<f32> = bass.iter().zip(&drums).flat_map(|(b, d)| [b + d; 2]).collect();
        let mut told = Vec::new();
        let stems = Splitter::open(model.as_ref())
            .unwrap()
            .split(&mix, |done| {
                told.push(done);
                true
            })
            .unwrap();
        // How much of `part` is missing from or added to `stem`, in dB below `part`.
        let off = |stem: &[f32], part: &[f32]| {
            let power = |x: &mut dyn Iterator<Item = f32>| x.map(|v| v * v).sum::<f32>();
            let error = power(&mut stem.chunks_exact(2).zip(part).map(|(s, p)| s[0] - p));
            10.0 * (error / power(&mut part.iter().copied())).log10()
        };
        let (d, b) = (off(&stems[0], &drums), off(&stems[1], &bass));
        assert!(d < -8.0 && b < -12.0, "drums {d} dB, bass {b} dB");
        assert!(told.is_sorted() && told.first() == Some(&0.0) && told.last() == Some(&1.0), "{told:?}");
    }
}
