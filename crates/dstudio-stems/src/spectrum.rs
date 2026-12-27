//! The spectrogram the network looks at, and the way back to a wave. Each look is 4096 frames long
//! and 1024 after the one before; the first is centred a look's quarter into the wave.

use crate::ops::Picture;
use rayon::prelude::*;
use std::f32::consts::TAU;

const LOOK: usize = 4096;
const STEP: usize = LOOK / 4;
/// How far the first look reaches back before the wave starts.
const BEFORE: usize = STEP / 2 * 3;
/// Bands of a look; the topmost, half the sample rate, is left out.
pub const BANDS: usize = LOOK / 2;

/// A fast Fourier transform of [`LOOK`] complex numbers.
struct Fourier {
    turns: Vec<(f32, f32)>,
    window: Vec<f32>,
}

impl Fourier {
    fn new() -> Self {
        Self {
            turns: (0..LOOK / 2).map(|i| (TAU * i as f32 / LOOK as f32).sin_cos()).map(|(s, c)| (c, -s)).collect(),
            window: (0..LOOK).map(|i| 0.5 - 0.5 * (TAU * i as f32 / LOOK as f32).cos()).collect(),
        }
    }

    fn run(&self, x: &mut [(f32, f32)]) {
        let bits = LOOK.trailing_zeros();
        for i in 0..LOOK {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if i < j {
                x.swap(i, j);
            }
        }
        let mut half = 1;
        while half < LOOK {
            for part in x.chunks_exact_mut(2 * half) {
                let (a, b) = part.split_at_mut(half);
                for ((a, b), t) in a.iter_mut().zip(b).zip(self.turns.iter().step_by(LOOK / 2 / half)) {
                    let turned = (b.0 * t.0 - b.1 * t.1, b.0 * t.1 + b.1 * t.0);
                    *b = (a.0 - turned.0, a.1 - turned.1);
                    *a = (a.0 + turned.0, a.1 + turned.1);
                }
            }
            half *= 2;
        }
    }
}

/// The spectrogram of the sides in `wave`, `len` frames each: real and imaginary part of each.
pub fn analyze(wave: &[f32], len: usize) -> Picture {
    let looks = len.div_ceil(STEP);
    let fourier = Fourier::new();
    let sides = wave.len() / len;
    // Look by look first; the picture wants band by band.
    let mut seen = vec![(0.0f32, 0.0f32); sides * looks * LOOK];
    seen.par_chunks_mut(LOOK).enumerate().for_each(|(i, look)| {
        let side = &wave[i / looks * len..][..len];
        let start = ((i % looks) * STEP) as isize - BEFORE as isize;
        for ((at, v), w) in (start..).zip(look.iter_mut()).zip(&fourier.window) {
            // The wave is mirrored at its ends.
            let at = at.unsigned_abs();
            let at = if at < len { at } else { 2 * (len - 1) - at };
            *v = (side[at] * w, 0.0);
        }
        fourier.run(look);
    });
    let by = 1.0 / (LOOK as f32).sqrt();
    Picture::new(BANDS, 2 * sides, looks, |band, rows| {
        for (side, rows) in rows.chunks_exact_mut(2 * looks).enumerate() {
            let (re, im) = rows.split_at_mut(looks);
            for (i, (re, im)) in re.iter_mut().zip(im).enumerate() {
                let v = seen[(side * looks + i) * LOOK + band];
                (*re, *im) = (v.0 * by, v.1 * by);
            }
        }
    })
}

/// The waves, `len` frames each, of what [`analyze`] would show as `bands`.
pub fn compose(bands: &Picture, len: usize) -> Vec<f32> {
    let looks = bands.len;
    let fourier = Fourier::new();
    let waves = bands.data.len() / (2 * bands.bands * looks);
    let mut out = vec![0.0; waves * len];
    // The windows of four looks on top of each other add up to 1.5 when squared.
    let by = 1.0 / (1.5 * (LOOK as f32).sqrt());
    out.par_chunks_mut(len).enumerate().for_each(|(wave, out)| {
        let mut look = vec![(0.0, 0.0); LOOK];
        for i in 0..looks {
            look.fill((0.0, 0.0));
            for band in 0..bands.bands {
                let at = |part: usize| bands.band(band)[(2 * wave + part) * looks + i];
                // The transform back is the same one on mirrored numbers.
                let v = if band == 0 { (at(0), 0.0) } else { (at(0), -at(1)) };
                look[band] = v;
                if band > 0 {
                    look[LOOK - band] = (v.0, -v.1);
                }
            }
            fourier.run(&mut look);
            let start = (i * STEP) as isize - BEFORE as isize;
            for ((at, v), w) in (start..).zip(&look).zip(&fourier.window) {
                if let Some(out) = usize::try_from(at).ok().and_then(|at| out.get_mut(at)) {
                    *out += v.0 * w * by;
                }
            }
        }
    });
    out
}
