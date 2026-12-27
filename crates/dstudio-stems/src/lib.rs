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
pub const STEMS: [&str; 4] = ["Drums", "Bass", "Other", "Vocals"];

#[derive(Debug, thiserror::Error)]
pub enum StemsError {
    #[error("the stem model could not be read: {0}")]
    Read(#[from] std::io::Error),
    #[error("the stem model is damaged")]
    Damaged,
    #[error("cancelled")]
    Cancelled,
}

pub struct Splitter(Net);

impl Splitter {
    /// Reads the network's weights.
    pub fn open(path: &Path) -> Result<Self, StemsError> {
        Ok(Self(Net::new(gguf::read(std::fs::File::open(path)?)?)?))
    }

    /// The stems of `mix` (left and right in turn, at [`RATE`]), each like `mix`. `progress` hears
    /// how much is done, 0..1, and stops the work by answering false.
    pub fn split(&self, mix: &[f32], mut progress: impl FnMut(f32) -> bool) -> Result<[Vec<f32>; 4], StemsError> {
        let frames = mix.len() / 2;
        let mut out: [Vec<f32>; 4] = std::array::from_fn(|_| vec![0.0; mix.len()]);
        let mut heard = vec![0.0; frames];
        // The network hears a few seconds at once. Neighbouring stretches overlap by a quarter and
        // count most in their middle, so no seams are left.
        let step = HEARS / 4 * 3;
        let weight = |i: usize| (i + 1).min(HEARS - i) as f32 / (HEARS / 2) as f32;
        let mut stretch = vec![0.0; 2 * HEARS];
        for start in (0..frames).step_by(step) {
            if !progress(start as f32 / frames as f32) {
                return Err(StemsError::Cancelled);
            }
            let here = (frames - start).min(HEARS);
            // A shorter stretch stands in the middle, with what comes before it where there is some.
            let lead = (HEARS - here) / 2;
            for (side, row) in stretch.chunks_exact_mut(HEARS).enumerate() {
                for (i, v) in row.iter_mut().enumerate() {
                    let at = (start + i).checked_sub(lead).filter(|&at| at < frames);
                    *v = at.map_or(0.0, |at| mix[2 * at + side]);
                }
            }
            let stems = self.0.split(&stretch);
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
