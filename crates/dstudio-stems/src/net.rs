//! The network: Hybrid Transformer Demucs (Rouard, Massa and Défossez, 2022). It hears a stretch of
//! the mix twice, as a wave and as a spectrogram. Four steps on each side make it shorter and richer,
//! a transformer in the middle lets the two sides compare notes, and four steps lead back up to a
//! wave and a spectrogram of every stem, which are added.

use crate::gguf::{Tensor, Weights};
use crate::ops::{self, PLAIN, Picture, Walk};
use crate::spectrum::{self, BANDS};
use crate::{STEMS, StemsError};
use rayon::prelude::*;

/// Frames at 44.1 kHz the network hears at once (7.8 s).
pub const HEARS: usize = 343_980;
/// Rows of the first step's output; each step doubles them.
const FIRST: usize = 48;
const STEPS: usize = 4;
/// Features of the transformer, its attention heads and its layers.
const FEATURES: usize = 512;
const HEADS: usize = 8;
const LAYERS: usize = 5;
/// How much of the frequency's own mark goes into the first step.
const MARK: f32 = 0.2 * 10.0;

struct Affine {
    weight: Tensor,
    bias: Tensor,
}

/// Two small convolutions beside the signal, the second reaching twice as far.
struct Aside {
    narrow: Affine,
    norm: Affine,
    widen: Affine,
    norm_wide: Affine,
    scale: Tensor,
}

/// One step down or up. `resize` is the convolution that changes the length.
struct Step {
    resize: Affine,
    rewrite: Affine,
    aside: [Aside; 2],
}

struct Layer {
    /// Queries, keys and values.
    split: [Affine; 3],
    join: Affine,
    grow: Affine,
    shrink: Affine,
    norm: Affine,
    /// For what a layer that looks at the other side finds there.
    norm_other: Option<Affine>,
    norm_grow: Affine,
    norm_out: Affine,
    scale: [Tensor; 2],
}

/// The wave's side and the spectrogram's of something.
struct Both<T> {
    wave: T,
    bands: T,
}

pub struct Net {
    down: Both<Vec<Step>>,
    up: Both<Vec<Step>>,
    mark: Tensor,
    /// To the transformer's features and back.
    enter: Both<Affine>,
    leave: Both<Affine>,
    norm_in: Both<Affine>,
    layers: Both<Vec<Layer>>,
}

/// Takes layers out of the file's weights, checking their sizes.
struct Taker(Weights);

impl Taker {
    fn tensor(&mut self, name: &str, dims: &[usize]) -> Result<Tensor, StemsError> {
        self.0.remove(name).filter(|t| t.dims == dims).ok_or(StemsError::Damaged)
    }
    fn affine(&mut self, name: &str, dims: &[usize], out: usize) -> Result<Affine, StemsError> {
        Ok(Affine { weight: self.tensor(&format!("{name}.weight"), dims)?, bias: self.tensor(&format!("{name}.bias"), &[out])? })
    }
    fn aside(&mut self, name: &str, size: usize) -> Result<Aside, StemsError> {
        let small = size / 8;
        Ok(Aside {
            narrow: self.affine(&format!("{name}.0"), &[3, size, small], small)?,
            norm: self.affine(&format!("{name}.1"), &[small], small)?,
            widen: self.affine(&format!("{name}.3"), &[1, small, 2 * size], 2 * size)?,
            norm_wide: self.affine(&format!("{name}.4"), &[2 * size], 2 * size)?,
            scale: self.tensor(&format!("{name}.6.scale"), &[size])?,
        })
    }
    /// Step `i` counted from the outside in. `resize` and `rewrite` are the kernels' dimensions.
    fn step(&mut self, name: &str, resize: (&str, &[usize]), out: usize, rewrite: &[usize], size: usize) -> Result<Step, StemsError> {
        let rewrite: Vec<usize> = rewrite.iter().copied().chain([size, 2 * size]).collect();
        Ok(Step {
            resize: self.affine(&format!("{name}.{}", resize.0), resize.1, out)?,
            rewrite: self.affine(&format!("{name}.rewrite"), &rewrite, 2 * size)?,
            aside: [self.aside(&format!("{name}.dconv.layers.0"), size)?, self.aside(&format!("{name}.dconv.layers.1"), size)?],
        })
    }
    fn layer(&mut self, name: &str, across: bool) -> Result<Layer, StemsError> {
        let f = FEATURES;
        let attention = if across { "cross_attn" } else { "self_attn" };
        let split = |part: usize| -> Result<Affine, StemsError> {
            let (weight, bias) = (format!("{name}.{attention}.in_proj_weight"), format!("{name}.{attention}.in_proj_bias"));
            let weight = self.0.get(&weight).filter(|t| t.dims == [f, 3 * f]).ok_or(StemsError::Damaged)?;
            let bias = self.0.get(&bias).filter(|t| t.dims == [3 * f]).ok_or(StemsError::Damaged)?;
            Ok(Affine {
                weight: Tensor { dims: vec![f, f], data: weight.data[part * f * f..(part + 1) * f * f].to_vec() },
                bias: Tensor { dims: vec![f], data: bias.data[part * f..(part + 1) * f].to_vec() },
            })
        };
        let split = [split(0)?, split(1)?, split(2)?];
        Ok(Layer {
            split,
            join: self.affine(&format!("{name}.{attention}.out_proj"), &[f, f], f)?,
            grow: self.affine(&format!("{name}.linear1"), &[f, 4 * f], 4 * f)?,
            shrink: self.affine(&format!("{name}.linear2"), &[4 * f, f], f)?,
            norm: self.affine(&format!("{name}.norm1"), &[f], f)?,
            norm_other: if across { Some(self.affine(&format!("{name}.norm2"), &[f], f)?) } else { None },
            norm_grow: self.affine(&format!("{name}.norm{}", if across { 3 } else { 2 }), &[f], f)?,
            norm_out: self.affine(&format!("{name}.norm_out"), &[f], f)?,
            scale: [self.tensor(&format!("{name}.gamma_1.scale"), &[f])?, self.tensor(&format!("{name}.gamma_2.scale"), &[f])?],
        })
    }
}

impl Net {
    pub fn new(weights: Weights) -> Result<Self, StemsError> {
        let mut t = Taker(weights);
        let size = |i: usize| FIRST << i;
        let mut down = Both { wave: Vec::new(), bands: Vec::new() };
        let mut up = Both { wave: Vec::new(), bands: Vec::new() };
        for i in 0..STEPS {
            // The spectrogram has a real and an imaginary part of each side.
            let (wave_in, bands_in) = if i == 0 { (2, 4) } else { (size(i - 1), size(i - 1)) };
            down.wave.push(t.step(&format!("tencoder.{i}"), ("conv", &[8, wave_in, size(i)]), size(i), &[1], size(i))?);
            down.bands.push(t.step(&format!("encoder.{i}"), ("conv", &[1, 8, bands_in, size(i)]), size(i), &[1, 1], size(i))?);
        }
        for i in 0..STEPS {
            let inner = size(STEPS - 1 - i);
            let (wave_out, bands_out) = if i == STEPS - 1 { (2 * STEMS.len(), 4 * STEMS.len()) } else { (inner / 2, inner / 2) };
            up.wave.push(t.step(&format!("tdecoder.{i}"), ("conv_tr", &[8, wave_out, inner]), wave_out, &[3], inner)?);
            up.bands.push(t.step(&format!("decoder.{i}"), ("conv_tr", &[1, 8, bands_out, inner]), bands_out, &[3, 3], inner)?);
        }
        let (deep, f) = (size(STEPS - 1), FEATURES);
        let mut layers = Both { wave: Vec::new(), bands: Vec::new() };
        for i in 0..LAYERS {
            layers.wave.push(t.layer(&format!("crosstransformer.layers_t.{i}"), i % 2 == 1)?);
            layers.bands.push(t.layer(&format!("crosstransformer.layers.{i}"), i % 2 == 1)?);
        }
        Ok(Self {
            down,
            up,
            mark: t.tensor("freq_emb.embedding.weight", &[FIRST, BANDS / 4])?,
            enter: Both {
                wave: t.affine("channel_upsampler_t", &[1, deep, f], f)?,
                bands: t.affine("channel_upsampler", &[1, deep, f], f)?,
            },
            leave: Both {
                wave: t.affine("channel_downsampler_t", &[1, f, deep], deep)?,
                bands: t.affine("channel_downsampler", &[1, f, deep], deep)?,
            },
            norm_in: Both { wave: t.affine("crosstransformer.norm_in_t", &[f], f)?, bands: t.affine("crosstransformer.norm_in", &[f], f)? },
            layers,
        })
    }

    /// The stems of `mix` (left then right, [`HEARS`] frames each): left and right of each in turn.
    /// `go_on` hears how much is done, 0..1; None once it answers false.
    pub fn split(&self, mix: &[f32], go_on: &mut impl FnMut(f32) -> bool) -> Option<Vec<f32>> {
        // The transformer takes about 60 % of the time, the way down 15 % and the way up 25 %.
        let mut go_on = |from: f32, share: f32, i: usize, of: usize| go_on(from + share * i as f32 / of as f32).then_some(());
        let mut bands = spectrum::analyze(mix, HEARS);
        let (mean, spread) = even_out(&mut bands.data);
        let mut wave = mix.to_vec();
        let (wave_mean, wave_spread) = even_out(&mut wave);

        let mut len = HEARS;
        let (mut kept_wave, mut kept_bands, mut lens) = (Vec::new(), Vec::new(), Vec::new());
        for (i, (step_wave, step_bands)) in self.down.wave.iter().zip(&self.down.bands).enumerate() {
            go_on(0.0, 0.15, i, STEPS)?;
            lens.push(len);
            (wave, len) = step_wave.down(&wave, len);
            bands = step_bands.down_bands(&bands);
            if i == 0 {
                self.mark_bands(&mut bands);
            }
            kept_wave.push(wave.clone());
            kept_bands.push(Picture { bands: bands.bands, len: bands.len, data: bands.data.clone() });
        }
        self.compare(&mut wave, len, &mut bands, &mut |i| go_on(0.15, 0.6, i, LAYERS))?;
        for (i, (step_wave, step_bands)) in self.up.wave.iter().zip(&self.up.bands).enumerate() {
            go_on(0.75, 0.25, i, STEPS)?;
            let last = i == STEPS - 1;
            if let (Some(w), Some(b), Some(to)) = (kept_wave.pop(), kept_bands.pop(), lens.pop()) {
                add(&mut wave, &w);
                add(&mut bands.data, &b.data);
                wave = step_wave.up(&wave, len, to, last);
                bands = step_bands.up_bands(&bands, last);
                len = to;
            }
        }
        bands.data.par_iter_mut().for_each(|v| *v = *v * spread + mean);
        let mut out = spectrum::compose(&bands, HEARS);
        out.par_iter_mut().zip(&wave).for_each(|(o, w)| *o += w * wave_spread + wave_mean);
        Some(out)
    }

    /// Tells the bands apart: each gets a mark of its own.
    fn mark_bands(&self, x: &mut Picture) {
        let len = x.len;
        x.data.par_chunks_mut(FIRST * len).zip(self.mark.data.par_chunks(FIRST)).for_each(|(band, mark)| {
            for (row, m) in band.chunks_exact_mut(len).zip(mark) {
                row.iter_mut().for_each(|v| *v += MARK * m);
            }
        });
    }

    /// The transformer: every moment of the wave and every moment and band of the spectrogram as a
    /// token. In turn they look at their own side and at the other. Layer by layer it asks `go_on`.
    fn compare(&self, wave: &mut Vec<f32>, len: usize, bands: &mut Picture, go_on: &mut impl FnMut(usize) -> Option<()>) -> Option<()> {
        let (count, width) = (bands.bands, bands.len);
        let mut tokens = turn(&ops::conv(wave, len, &self.enter.wave.weight, &self.enter.wave.bias, PLAIN), len);
        let mut tokens_bands: Vec<f32> = (0..count)
            .flat_map(|b| turn(&ops::conv(bands.band(b), width, &self.enter.bands.weight, &self.enter.bands.bias, PLAIN), width))
            .collect();
        ops::normalize_each(&mut tokens, &self.norm_in.wave.weight, &self.norm_in.wave.bias);
        ops::normalize_each(&mut tokens_bands, &self.norm_in.bands.weight, &self.norm_in.bands.bias);
        tokens.par_chunks_mut(FEATURES).enumerate().for_each(|(i, token)| place(token, i));
        tokens_bands.par_chunks_mut(FEATURES).enumerate().for_each(|(i, token)| place_in_picture(token, i % width, i / width));
        for (i, (layer_wave, layer_bands)) in self.layers.wave.iter().zip(&self.layers.bands).enumerate() {
            go_on(i)?;
            if layer_wave.norm_other.is_some() {
                let before = tokens_bands.clone();
                layer_bands.run(&mut tokens_bands, Some(&tokens));
                layer_wave.run(&mut tokens, Some(&before));
            } else {
                layer_bands.run(&mut tokens_bands, None);
                layer_wave.run(&mut tokens, None);
            }
        }
        *wave = ops::conv(&turn(&tokens, FEATURES), len, &self.leave.wave.weight, &self.leave.wave.bias, PLAIN);
        let back = tokens_bands
            .chunks_exact(FEATURES * width)
            .flat_map(|t| ops::conv(&turn(t, FEATURES), width, &self.leave.bands.weight, &self.leave.bands.bias, PLAIN));
        bands.data = back.collect();
        Some(())
    }
}

impl Aside {
    /// Adds what the two convolutions make of `x` to it.
    fn run(&self, x: &mut [f32], len: usize, reach: usize) {
        let walk = Walk { stride: 1, dilation: reach, pad: reach };
        let mut y = ops::conv(x, len, &self.narrow.weight, &self.narrow.bias, walk);
        ops::normalize_all(&mut y, len, &self.norm.weight, &self.norm.bias);
        ops::soft_gate(&mut y);
        let mut y = ops::conv(&y, len, &self.widen.weight, &self.widen.bias, PLAIN);
        ops::normalize_all(&mut y, len, &self.norm_wide.weight, &self.norm_wide.bias);
        let y = ops::halve(&y);
        for ((x, y), scale) in x.chunks_exact_mut(len).zip(y.chunks_exact(len)).zip(&self.scale.data) {
            x.iter_mut().zip(y).for_each(|(x, y)| *x += scale * y);
        }
    }
}

impl Step {
    fn asides(&self, x: &mut [f32], len: usize) {
        for (i, aside) in self.aside.iter().enumerate() {
            aside.run(x, len, 1 << i);
        }
    }

    fn asides_bands(&self, x: &mut Picture) {
        let (size, len) = (x.data.len() / x.bands, x.len);
        x.data.par_chunks_mut(size).for_each(|band| self.asides(band, len));
    }

    fn down(&self, x: &[f32], len: usize) -> (Vec<f32>, usize) {
        // Silence at the end, to a multiple of the step.
        let whole = len.next_multiple_of(4);
        let padded: Vec<f32>;
        let x = if whole == len {
            x
        } else {
            padded = x.chunks_exact(len).flat_map(|row| row.iter().copied().chain(std::iter::repeat_n(0.0, whole - len))).collect();
            &padded
        };
        let mut y = ops::conv(x, whole, &self.resize.weight, &self.resize.bias, Walk { stride: 4, dilation: 1, pad: 2 });
        let len = whole / 4;
        ops::soft_gate(&mut y);
        self.asides(&mut y, len);
        (ops::halve(&ops::conv(&y, len, &self.rewrite.weight, &self.rewrite.bias, PLAIN)), len)
    }

    fn down_bands(&self, x: &Picture) -> Picture {
        let mut y = ops::conv_bands(x, &self.resize.weight, &self.resize.bias);
        ops::soft_gate(&mut y.data);
        self.asides_bands(&mut y);
        self.rewrite_bands(&y)
    }

    fn rewrite_bands(&self, x: &Picture) -> Picture {
        let y = ops::conv_square(x, &self.rewrite.weight, &self.rewrite.bias);
        Picture::new(y.bands, y.data.len() / (2 * y.bands * y.len), y.len, |i, band| band.copy_from_slice(&ops::halve(y.band(i))))
    }

    fn up(&self, x: &[f32], len: usize, to: usize, last: bool) -> Vec<f32> {
        let around = Walk { stride: 1, dilation: 1, pad: 1 };
        let mut y = ops::halve(&ops::conv(x, len, &self.rewrite.weight, &self.rewrite.bias, around));
        self.asides(&mut y, len);
        let mut y = ops::spread(&y, len, &self.resize.weight, &self.resize.bias, to);
        if !last {
            ops::soft_gate(&mut y);
        }
        y
    }

    fn up_bands(&self, x: &Picture, last: bool) -> Picture {
        let mut y = self.rewrite_bands(x);
        self.asides_bands(&mut y);
        let mut y = ops::spread_bands(&y, &self.resize.weight, &self.resize.bias);
        if !last {
            ops::soft_gate(&mut y.data);
        }
        y
    }
}

impl Layer {
    /// The tokens look at `other`, or at each other, and then each thinks for itself.
    fn run(&self, x: &mut [f32], other: Option<&[f32]>) {
        let through = |x: &[f32], by: &Affine| ops::dense(x, &by.weight.data, &by.bias.data);
        let mut asking = x.to_vec();
        ops::normalize_each(&mut asking, &self.norm.weight, &self.norm.bias);
        let answering = match (other, &self.norm_other) {
            (Some(other), Some(norm)) => {
                let mut other = other.to_vec();
                ops::normalize_each(&mut other, &norm.weight, &norm.bias);
                other
            }
            _ => asking.clone(),
        };
        let [q, k, v] = &self.split;
        let found = ops::attend(&through(&asking, q), &through(&answering, k), &through(&answering, v), FEATURES, HEADS);
        add_scaled(x, &through(&found, &self.join), &self.scale[0]);
        let mut y = x.to_vec();
        ops::normalize_each(&mut y, &self.norm_grow.weight, &self.norm_grow.bias);
        let mut y = through(&y, &self.grow);
        ops::soft_gate(&mut y);
        add_scaled(x, &through(&y, &self.shrink), &self.scale[1]);
        // The last norm is over all tokens together, feature by feature in its scale.
        let mut rows = turn(x, FEATURES);
        ops::normalize_all(&mut rows, x.len() / FEATURES, &self.norm_out.weight, &self.norm_out.bias);
        x.copy_from_slice(&turn(&rows, x.len() / FEATURES));
    }
}

/// Rows of `len` as columns.
fn turn(x: &[f32], len: usize) -> Vec<f32> {
    let rows = x.len() / len;
    let mut out = vec![0.0; x.len()];
    out.par_chunks_mut(rows).enumerate().for_each(|(i, row)| {
        for (v, from) in row.iter_mut().zip(x.iter().skip(i).step_by(len)) {
            *v = *from;
        }
    });
    out
}

fn add(x: &mut [f32], y: &[f32]) {
    x.par_iter_mut().zip(y).for_each(|(x, y)| *x += y);
}

/// Adds `y` to the tokens `x`, each feature by its share.
fn add_scaled(x: &mut [f32], y: &[f32], scale: &Tensor) {
    x.par_chunks_mut(FEATURES).zip(y.par_chunks(FEATURES)).for_each(|(x, y)| {
        for ((x, y), s) in x.iter_mut().zip(y).zip(&scale.data) {
            *x += s * y;
        }
    });
}

/// Takes the mean away and brings the numbers to a spread of 1; gives back both.
fn even_out(x: &mut [f32]) -> (f32, f32) {
    let n = x.len() as f64;
    let mean = x.par_iter().map(|&v| f64::from(v)).sum::<f64>() / n;
    let spread = (x.par_iter().map(|&v| (f64::from(v) - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt();
    let (mean, spread) = (mean as f32, spread as f32);
    x.par_iter_mut().for_each(|v| *v = (*v - mean) / (1e-5 + spread));
    (mean, spread)
}

/// Adds where in time a token of the wave is: waves from fast to slow.
fn place(token: &mut [f32], at: usize) {
    let half = token.len() / 2;
    let (cos, sin) = token.split_at_mut(half);
    for (i, (c, s)) in cos.iter_mut().zip(sin).enumerate() {
        let phase = at as f64 / 10_000f64.powf(i as f64 / (half - 1) as f64);
        *c += phase.cos() as f32;
        *s += phase.sin() as f32;
    }
}

/// The same for a token of the spectrogram: half of the features say when, half say how high.
fn place_in_picture(token: &mut [f32], at: usize, band: usize) {
    let half = token.len() / 2;
    let (when, high) = token.split_at_mut(half);
    for (features, at) in [(when, at), (high, band)] {
        for (i, pair) in features.chunks_exact_mut(2).enumerate() {
            let phase = at as f64 * (-(2.0 * i as f64) * 10_000f64.ln() / half as f64).exp();
            pair[0] += phase.sin() as f32;
            pair[1] += phase.cos() as f32;
        }
    }
}
