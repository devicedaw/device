//! The arithmetic of the network, on plain slices. A signal is rows of channels, each `len` long;
//! everything here splits its rows over the processor's cores.

use crate::gguf::Tensor;
use rayon::prelude::*;

/// Where the numbers of a matrix lie: how far it is to the next row and the next column.
#[derive(Clone, Copy)]
struct Stride(usize, usize);

/// Adds `a` (rows x inner) times `b` (inner x cols) to `c`.
fn add_product(
    (rows, inner, cols): (usize, usize, usize),
    (a, sa): (&[f32], Stride),
    (b, sb): (&[f32], Stride),
    (c, sc): (&mut [f32], Stride),
) {
    if rows == 0 || inner == 0 || cols == 0 {
        return;
    }
    let last = |n: usize, m: usize, s: Stride| (n - 1) * s.0 + (m - 1) * s.1;
    assert!(last(rows, inner, sa) < a.len() && last(inner, cols, sb) < b.len() && last(rows, cols, sc) < c.len());
    // SAFETY: the last number of each matrix is inside its slice, and `c` is borrowed for writing.
    unsafe {
        matrixmultiply::sgemm(
            rows,
            inner,
            cols,
            1.0,
            a.as_ptr(),
            sa.0 as isize,
            sa.1 as isize,
            b.as_ptr(),
            sb.0 as isize,
            sb.1 as isize,
            1.0,
            c.as_mut_ptr(),
            sc.0 as isize,
            sc.1 as isize,
        );
    }
}

/// Splits `rows` rows of `out` over the cores: `each(first row, those rows)`.
fn by_rows(out: &mut [f32], len: usize, each: impl Fn(usize, &mut [f32]) + Sync) {
    let some = (out.len() / len).div_ceil(rayon::current_num_threads()).max(1);
    out.par_chunks_mut(some * len).enumerate().for_each(|(i, rows)| each(i * some, rows));
}

/// How a convolution walks over its input.
#[derive(Clone, Copy)]
pub struct Walk {
    pub stride: usize,
    pub dilation: usize,
    pub pad: usize,
}

pub const PLAIN: Walk = Walk { stride: 1, dilation: 1, pad: 0 };

/// Adds the convolution of `x` with `w` (taps, in, out) to `out`, `len` long, from tap `at` of a
/// larger kernel on (`w` holds `taps` of them).
fn add_conv(out: &mut [f32], len: usize, first: usize, x: &[f32], x_len: usize, w: &[f32], taps: usize, walk: Walk) {
    let channels = x.len() / x_len;
    let rows = out.len() / len;
    for tap in 0..taps {
        // Column j of the output hears column j * stride + shift of the input, where there is one.
        let shift = (tap * walk.dilation) as isize - walk.pad as isize;
        let from = (-shift).max(0) as usize;
        let from = from.div_ceil(walk.stride);
        let end = x_len as isize - shift;
        let to = if end <= 0 { 0 } else { (end as usize).div_ceil(walk.stride) }.min(len);
        if from >= to {
            continue;
        }
        let at = ((from * walk.stride) as isize + shift) as usize;
        let weights = (&w[first * channels * taps + tap..], Stride(channels * taps, taps));
        add_product((rows, channels, to - from), weights, (&x[at..], Stride(x_len, walk.stride)), (&mut out[from..], Stride(len, 1)));
    }
}

fn fill_bias(rows: &mut [f32], len: usize, first: usize, bias: &Tensor) {
    for (row, b) in rows.chunks_exact_mut(len).zip(&bias.data[first..]) {
        row.fill(*b);
    }
}

/// A convolution along the rows of `x`.
pub fn conv(x: &[f32], x_len: usize, weight: &Tensor, bias: &Tensor, walk: Walk) -> Vec<f32> {
    let taps = weight.dims[0];
    let len = (x_len + 2 * walk.pad - walk.dilation * (taps - 1) - 1) / walk.stride + 1;
    let mut out = vec![0.0; bias.data.len() * len];
    by_rows(&mut out, len, |first, rows| {
        fill_bias(rows, len, first, bias);
        add_conv(rows, len, first, x, x_len, &weight.data, taps, walk);
    });
    out
}

/// A picture: `bands` of frequency, each a signal of `channels` rows, `len` long.
pub struct Picture {
    pub bands: usize,
    pub len: usize,
    pub data: Vec<f32>,
}

impl Picture {
    pub fn band(&self, i: usize) -> &[f32] {
        let size = self.data.len() / self.bands;
        &self.data[i * size..(i + 1) * size]
    }
    /// Another picture of `channels` rows a band, each band made by `each(band, its rows)`.
    pub fn new(bands: usize, channels: usize, len: usize, each: impl Fn(usize, &mut [f32]) + Sync) -> Self {
        let mut data = vec![0.0; bands * channels * len];
        data.par_chunks_mut(channels * len).enumerate().for_each(|(i, band)| each(i, band));
        Self { bands, len, data }
    }
}

/// A convolution over frequency: eight taps, every fourth band.
pub fn conv_bands(x: &Picture, weight: &Tensor, bias: &Tensor) -> Picture {
    let (taps, channels, out) = (weight.dims[1], weight.dims[2], weight.dims[3]);
    Picture::new(x.bands / 4, out, x.len, |band, rows| {
        fill_bias(rows, x.len, 0, bias);
        for tap in 0..taps {
            let Some(from) = (4 * band + tap).checked_sub(taps / 4).filter(|&b| b < x.bands) else { continue };
            let weights = (&weight.data[tap..], Stride(channels * taps, taps));
            add_product((out, channels, x.len), weights, (x.band(from), Stride(x.len, 1)), (rows, Stride(x.len, 1)));
        }
    })
}

/// A convolution over time and the neighbouring bands (three by three).
pub fn conv_square(x: &Picture, weight: &Tensor, bias: &Tensor) -> Picture {
    let (taps, rows_, channels, out) = (weight.dims[0], weight.dims[1], weight.dims[2], weight.dims[3]);
    Picture::new(x.bands, out, x.len, |band, rows| {
        fill_bias(rows, x.len, 0, bias);
        for near in 0..rows_ {
            let Some(from) = (band + near).checked_sub(rows_ / 2).filter(|&b| b < x.bands) else { continue };
            for tap in 0..taps {
                let shift = tap as isize - (taps / 2) as isize;
                let (at, to) = (shift.max(0) as usize, (-shift).max(0) as usize);
                let weights = (&weight.data[near * taps + tap..], Stride(channels * rows_ * taps, rows_ * taps));
                let cols = x.len - shift.unsigned_abs();
                add_product((out, channels, cols), weights, (&x.band(from)[at..], Stride(x.len, 1)), (&mut rows[to..], Stride(x.len, 1)));
            }
        }
    })
}

/// The way back up from every fourth band, the opposite of [`conv_bands`].
pub fn spread_bands(x: &Picture, weight: &Tensor, bias: &Tensor) -> Picture {
    let (taps, out, channels) = (weight.dims[1], weight.dims[2], weight.dims[3]);
    Picture::new(x.bands * 4, out, x.len, |band, rows| {
        fill_bias(rows, x.len, 0, bias);
        for tap in 0..taps {
            let at = band + taps / 4;
            if at < tap || !(at - tap).is_multiple_of(4) || (at - tap) / 4 >= x.bands {
                continue;
            }
            let weights = (&weight.data[tap..], Stride(taps, taps * out));
            add_product((out, channels, x.len), weights, (x.band((at - tap) / 4), Stride(x.len, 1)), (rows, Stride(x.len, 1)));
        }
    })
}

/// The way back up in time, four times as long and cut to `len`.
pub fn spread(x: &[f32], x_len: usize, weight: &Tensor, bias: &Tensor, len: usize) -> Vec<f32> {
    let (taps, out, channels) = (weight.dims[0], weight.dims[1], weight.dims[2]);
    let full = (x_len - 1) * 4 + taps;
    let mut y = vec![0.0; out * len];
    by_rows(&mut y, len, |first, rows| {
        let count = rows.len() / len;
        let mut whole = vec![0.0; count * full];
        for tap in 0..taps {
            let weights = (&weight.data[first * taps + tap..], Stride(taps, taps * out));
            add_product((count, channels, x_len), weights, (x, Stride(x_len, 1)), (&mut whole[tap..], Stride(full, 4)));
        }
        for ((row, whole), b) in rows.chunks_exact_mut(len).zip(whole.chunks_exact(full)).zip(&bias.data[first..]) {
            for (y, x) in row.iter_mut().zip(&whole[taps / 4..]) {
                *y = x + b;
            }
        }
    });
    y
}

/// Evens out the loudness of all rows together, then scales and shifts each.
pub fn normalize_all(x: &mut [f32], len: usize, weight: &Tensor, bias: &Tensor) {
    let n = x.len() as f64;
    let (sum, squares) = x
        .par_chunks(4096)
        .map(|part| part.iter().fold((0.0f64, 0.0f64), |(s, q), &v| (s + f64::from(v), q + f64::from(v) * f64::from(v))))
        .reduce(|| (0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
    let mean = sum / n;
    let by = 1.0 / (squares / n - mean * mean + 1e-5).sqrt() as f32;
    let mean = mean as f32;
    x.par_chunks_mut(len).enumerate().for_each(|(i, row)| {
        let (w, b) = (weight.data[i], bias.data[i]);
        for v in row {
            *v = (*v - mean) * by * w + b;
        }
    });
}

/// Evens out each token of `x` by itself, then scales and shifts its features.
pub fn normalize_each(x: &mut [f32], weight: &Tensor, bias: &Tensor) {
    let size = weight.data.len();
    x.par_chunks_mut(size).for_each(|token| {
        let mean = token.iter().sum::<f32>() / size as f32;
        let var = token.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / size as f32;
        let by = 1.0 / (var + 1e-5).sqrt();
        for ((v, w), b) in token.iter_mut().zip(&weight.data).zip(&bias.data) {
            *v = (*v - mean) * by * w + b;
        }
    });
}

/// e to the `x`, to about 7 digits, in a form that compilers turn into vector code.
fn exp(x: f32) -> f32 {
    // Adding this leaves no room for a fraction, so it rounds, and the whole number is in the last bits.
    const ROUND: f32 = 12_582_912.0;
    // Smaller results would end up as numbers too small for the processor's fast path.
    let x = x.clamp(-60.0, 88.0);
    let n = x * std::f32::consts::LOG2_E + ROUND;
    let power = f32::from_bits(n.to_bits().wrapping_add(127) << 23);
    let n = n - ROUND;
    // ln 2 in two parts, so the remainder keeps its digits.
    let r = (x - n * 0.693_359_4) + n * 2.121_944_4e-4;
    power * (1.0 + r * (1.0 + r * (0.5 + r * (0.166_666_67 + r * (0.041_666_67 + r * (0.008_333_33 + r * 0.001_388_89))))))
}

/// `with` over all of `x`, in lanes that compilers turn into vector code.
fn over_all(x: &[f32], start: f32, with: impl Fn(f32, f32) -> f32) -> f32 {
    let mut lanes = [start; 16];
    let parts = x.chunks_exact(lanes.len());
    let rest = parts.remainder().iter().fold(start, |a, &b| with(a, b));
    for part in parts {
        lanes.iter_mut().zip(part).for_each(|(a, &b)| *a = with(*a, b));
    }
    lanes.into_iter().fold(rest, with)
}

/// The soft gate of the network: `x` times the share of a bell curve below it.
fn gelu(x: f32) -> f32 {
    // The error function after Abramowitz and Stegun, 7.1.26.
    let z = x.abs() * std::f32::consts::FRAC_1_SQRT_2;
    let t = 1.0 / (1.0 + 0.327_591_1 * z);
    let tail = t * (0.254_829_6 + t * (-0.284_496_72 + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4)))) * exp(-z * z);
    let below = if x > 0.0 { 1.0 - 0.5 * tail } else { 0.5 * tail };
    x * below
}

pub fn soft_gate(x: &mut [f32]) {
    x.par_chunks_mut(4096).for_each(|part| part.iter_mut().for_each(|v| *v = gelu(*v)));
}

/// The first half of the rows, each opened as far as its partner in the second half says.
pub fn halve(x: &[f32]) -> Vec<f32> {
    let (keep, open) = x.split_at(x.len() / 2);
    let mut out = keep.to_vec();
    out.par_chunks_mut(4096).zip(open.par_chunks(4096)).for_each(|(out, open)| {
        for (v, o) in out.iter_mut().zip(open) {
            *v /= 1.0 + exp(-o);
        }
    });
    out
}

/// `x` (tokens x features) through a layer that mixes the features.
pub fn dense(x: &[f32], weight: &[f32], bias: &[f32]) -> Vec<f32> {
    let out = bias.len();
    let size = weight.len() / out;
    let tokens = x.len() / size;
    let mut y = vec![0.0; tokens * out];
    by_rows(&mut y, out, |first, rows| {
        let count = rows.len() / out;
        rows.chunks_exact_mut(out).for_each(|row| row.copy_from_slice(bias));
        add_product((count, size, out), (&x[first * size..], Stride(size, 1)), (weight, Stride(1, size)), (rows, Stride(out, 1)));
    });
    y
}

/// One head's part of what `attend` has put side by side.
fn of_head(x: &[f32], head: usize, heads: usize) -> &[f32] {
    &x[x.len() / heads * head..][..x.len() / heads]
}

/// What each token of `q` finds in `v` by comparing itself with `k`, in `heads` parts of the features.
pub fn attend(q: &[f32], k: &[f32], v: &[f32], size: usize, heads: usize) -> Vec<f32> {
    let part = size / heads;
    let there = k.len() / size;
    let by = 1.0 / (part as f32).sqrt();
    // Each head's part of every token side by side: far quicker to read than tokens apart.
    let by_head = |x: &[f32]| -> Vec<f32> {
        (0..heads)
            .into_par_iter()
            .flat_map_iter(|h| x.chunks_exact(size).flat_map(move |token| &token[h * part..(h + 1) * part]))
            .copied()
            .collect()
    };
    let (q, k, v) = (by_head(q), by_head(k), by_head(v));
    let mut out = vec![0.0; q.len()];
    // Some tokens at a time: every one of them looks at every other.
    const SOME: usize = 96;
    out.par_chunks_mut(SOME * size).enumerate().for_each(|(i, out)| {
        let here = out.len() / size;
        let mut match_ = vec![0.0; here * there];
        for head in 0..heads {
            match_.fill(0.0);
            let q = &of_head(&q, head, heads)[i * SOME * part..];
            add_product(
                (here, part, there),
                (q, Stride(part, 1)),
                (of_head(&k, head, heads), Stride(1, part)),
                (&mut match_, Stride(there, 1)),
            );
            for row in match_.chunks_exact_mut(there) {
                let top = over_all(row, f32::MIN, |a, b| if a > b { a } else { b });
                row.iter_mut().for_each(|m| *m = exp((*m - top) * by));
                let share = 1.0 / over_all(row, 0.0, |a, b| a + b);
                row.iter_mut().for_each(|m| *m *= share);
            }
            let found = (&mut out[head * part..], Stride(size, 1));
            add_product((here, there, part), (&match_, Stride(there, 1)), (of_head(&v, head, heads), Stride(part, 1)), found);
        }
    });
    out
}
