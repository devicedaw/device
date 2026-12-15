//! The pages' pictures: oscillator waves, filter response, envelopes, LFOs, glide and unison.

use super::effect_pictures::{fx_curve, fx_has_curve, fx_wave, fxv};
use super::{DISP_H, DISP_W, FX_CURVE_W, FX_GAP, FX_WAVE_W, WIDE_W, disp, ix, page};
use crate::{SynthDisplay, SynthLabel};
use std::f32::consts::PI;

pub(super) fn path(points: &[(f32, f32)]) -> String {
    let mut s = String::with_capacity(points.len() * 14);
    for (i, (x, y)) in points.iter().enumerate() {
        s.push_str(if i == 0 { "M" } else { " L" });
        s.push_str(&format!("{x:.2} {y:.2}"));
    }
    if s.is_empty() { "M0 0".into() } else { s }
}

/// Small circles (handles) at the given points.
pub(super) fn circles(points: &[(f32, f32)], r: f32) -> String {
    let mut s = String::new();
    for (x, y) in points {
        s.push_str(&format!("M{:.2} {y:.2} a{r} {r} 0 1 0 {:.2} 0 a{r} {r} 0 1 0 {:.2} 0 ", x - r, 2.0 * r, -2.0 * r));
    }
    if s.is_empty() { "M0 0".into() } else { s }
}

pub(super) fn display(points: &[(f32, f32)], base_y: f32) -> SynthDisplay {
    let mut fill = points.to_vec();
    if let (Some(first), Some(last)) = (points.first(), points.last()) {
        fill.push((last.0, base_y));
        fill.push((first.0, base_y));
    }
    let mut f = path(&fill);
    f.push_str(" Z");
    SynthDisplay {
        line: path(points).into(),
        fill: f.into(),
        ghost: "M0 0".into(),
        dots: "M0 0".into(),
        grid: "M0 0".into(),
        marks: "M0 0".into(),
        dim: false,
    }
}

pub(super) fn label(slot: usize, x: f32, y: f32, text: impl Into<String>, align: i32) -> SynthLabel {
    SynthLabel { slot: slot as i32, x, y, text: text.into().into(), align, accent: false }
}

fn saw(t: f32) -> f32 {
    2.0 * t - 1.0
}

fn sin_t(t: f32) -> f32 {
    (2.0 * PI * t).sin()
}

/// One oscillator sample as the Synth pictures draw it (phase in turns; pm in turns):
/// Sine folds into a sine of itself, Triangle leans into a saw, Saw thickens with two offset
/// copies, Square narrows its pulse (DC removed), Sync replays the saw 2^(3·shape) times
/// a cycle and FM bends the phase by a sine.
pub fn osc_sample(wave: usize, shape: f32, ph: f32, pm: f32) -> f32 {
    let t = (ph + pm).rem_euclid(1.0);
    let sh = shape.clamp(0.0, 1.0);
    match wave {
        0 => {
            let y = sin_t(t);
            if sh <= 5e-4 {
                return y;
            }
            let folded = (0.5 * PI * (1.0 + 4.5 * sh) * y).sin();
            y + (3.0 * sh).min(1.0) * (folded - y)
        }
        1 => {
            let tri = if t < 0.5 { 4.0 * t - 1.0 } else { 3.0 - 4.0 * t };
            tri + sh * (saw(t) - tri)
        }
        2 => {
            if sh <= 5e-4 {
                return saw(t);
            }
            let mix = 0.7 * sh;
            (saw(t) + mix * (saw((t + 0.37).rem_euclid(1.0)) + saw((t + 0.71).rem_euclid(1.0)))) / (1.0 + 1.1 * mix)
        }
        3 => {
            let w = 0.5 - 0.45 * sh;
            (if t < w { 1.0 } else { -1.0 }) - (2.0 * w - 1.0)
        }
        4 => saw((t * 2f32.powf(3.0 * sh)).rem_euclid(1.0)),
        _ => sin_t(t + 2.2 * sh * sin_t(t) * 0.25),
    }
}

fn wave_points(w: f32, h: f32, cycles: f32, amp: f32, f: impl Fn(f32) -> f32) -> Vec<(f32, f32)> {
    let mid = h / 2.0;
    let n = (w * 2.0) as usize;
    (0..=n).map(|i| (i as f32 / n as f32 * w, mid - f(i as f32 / n as f32 * cycles).clamp(-1.2, 1.2) * amp * mid * 0.8)).collect()
}

fn osc_display(v: &[f32], k: usize) -> SynthDisplay {
    let o = |id: &str| v[ix(&format!("osc{}_{id}", k + 1))];
    let (wave, shape, level) = (o("wave").round() as usize, o("shape"), o("level"));
    let xfm = if k == 0 { v[ix("cross_fm")] } else { 0.0 };
    let note = |n: usize| {
        let p = |id: &str| v[ix(&format!("osc{n}_{id}"))];
        12.0 * (p("octave") - 2.0) + p("semi") - 12.0 + p("fine") * 0.01
    };
    let ratio = 2f32.powf((note(2) - note(1)) / 12.0);
    let (w2, s2) = (v[ix("osc2_wave")].round() as usize, v[ix("osc2_shape")]);
    // The trace is scaled by the level (at least 4 %) inside a 10 px inset (card scale).
    let amp = (DISP_H / 2.0 - 10.0 * 0.844) * level.clamp(0.04, 1.0) / (DISP_H / 2.0 * 0.8);
    let mut d = display(
        &wave_points(DISP_W, DISP_H, 2.0, amp, |ph| {
            let pm = if xfm > 0.0 { xfm * xfm * 0.8 * osc_sample(w2, s2, ph * ratio, 0.0) } else { 0.0 };
            osc_sample(wave, shape, ph, pm)
        }),
        DISP_H / 2.0,
    );
    d.dim = level <= 0.001;
    d
}

fn sub_display(v: &[f32]) -> SynthDisplay {
    let wave = v[ix("sub_waveform")].round() as usize;
    let h = v[ix("sub_shape")];
    let tune = v[ix("sub_tune")] - 24.0;
    let amp = 0.04 + 0.96 * v[ix("sub_level")];
    let cycles = 4.0 * 2f32.powf(tune / 12.0);
    display(
        &wave_points(DISP_W, DISP_H, cycles, amp, |p| {
            let t = p.rem_euclid(1.0);
            let y = match wave {
                1 => 1.0 - 4.0 * (t - 0.5).abs(),
                2 => saw(t),
                3 => {
                    if t < 0.5 {
                        1.0
                    } else {
                        -1.0
                    }
                }
                _ => sin_t(t),
            };
            (y + h * (0.7 * sin_t(2.0 * t) + 0.45 * sin_t(3.0 * t))) / (1.0 + 0.6 * h)
        }),
        DISP_H / 2.0,
    )
}

/// Noise of a type through the colour tilt (drawing model, fixed seed).
fn noise_trace(kind: usize, color: f32, seed: u32, n: usize) -> Vec<f32> {
    let mut s = seed;
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        s as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    let (mut b0, mut b1, mut b2, mut br, mut hold, mut crack, mut tone) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let a = if color <= 0.5 {
        1.0 - (-2.0 * PI * 150.0 * 2f32.powf(color * 14.0) / 48_000.0).exp()
    } else {
        1.0 - (-2.0 * PI * 30.0 * 2f32.powf((color - 0.5) * 14.0) / 48_000.0).exp()
    };
    (0..n)
        .map(|i| {
            let w = rnd();
            let x = match kind {
                1 => {
                    b0 = 0.99765 * b0 + w * 0.099046;
                    b1 = 0.963 * b1 + w * 0.2965164;
                    b2 = 0.57 * b2 + w * 1.0526913;
                    (b0 + b1 + b2 + w * 0.1848) * 0.3
                }
                2 => {
                    br = 0.97 * br + 0.25 * w;
                    br
                }
                3 => w * (0.4 + 0.6 * sin_t(i as f32 / 160.0).abs()),
                4 => {
                    let sq = |f: f32| if (i as f32 * f / 4000.0).rem_euclid(1.0) < 0.5 { 1.0 } else { -1.0 };
                    0.3 * (sq(410.6) * sq(608.8) + sq(739.2) * sq(1045.4) + sq(1080.0) * sq(1600.0))
                }
                5 => {
                    if i % 6 == 0 {
                        hold = w;
                    }
                    hold
                }
                6 => {
                    if rnd() > 0.96 {
                        crack = 1.4 * w;
                    }
                    let y = crack;
                    crack *= 0.5;
                    y
                }
                _ => w * 0.6,
            };
            tone += a * (x - tone);
            if color <= 0.5 { tone } else { (x - tone) * (1.0 + 2.0 * (color - 0.5)) }
        })
        .collect()
}

fn noise_display(v: &[f32]) -> SynthDisplay {
    let kind = v[ix("noise_type")].round() as usize;
    let color = v[ix("noise_color")];
    let amp = 0.04 + 0.96 * v[ix("noise_level")];
    let n = WIDE_W as usize;
    let mid = DISP_H / 2.0;
    let to_pts = |tr: Vec<f32>| -> Vec<(f32, f32)> {
        tr.iter().enumerate().map(|(i, y)| (i as f32 * DISP_W / n as f32, mid - y.clamp(-1.0, 1.0) * amp * mid * 0.8)).collect()
    };
    let a = noise_trace(kind, color, 0x9e37_79b9, n);
    let mut d = display(&to_pts(a.clone()), mid);
    let width = v[ix("noise_width")];
    if width > 0.0 {
        let b = noise_trace(kind, color, 0x2545_f491, n);
        d.ghost = path(&to_pts(a.iter().zip(&b).map(|(x, y)| x + width * (y - x)).collect())).into();
    }
    d
}

/// Filter magnitude (dB) of the drawing model: LP24 = four one-poles with
/// resonance feedback, the others second order with damping 2 - 1.94 r;
/// times the one-pole high-pass.
pub fn filter_db(kind: usize, cutoff: f32, res: f32, hp: f32, f: f32) -> f32 {
    use cplx::C;
    let s = C(0.0, f / cutoff);
    let one = C(1.0, 0.0);
    let h = if kind == 0 {
        let k = 4.0 * res.clamp(0.0, 1.0);
        let p = (one + s) * (one + s) * (one + s) * (one + s);
        C(1.0 + k, 0.0) / (p + C(k, 0.0))
    } else {
        let d = (2.0 - 1.94 * res.clamp(0.0, 1.0)).max(0.06);
        let den = s * s + C(d, 0.0) * s + one;
        let num = match kind {
            1 => one,
            2 => C(d, 0.0) * s,
            3 => s * s,
            _ => s * s + one,
        };
        num / den
    };
    let sh = C(0.0, f / hp.max(1.0));
    let hpf = if hp > 10.5 { sh / (sh + one) } else { one };
    20.0 * (h * hpf).abs().max(1e-9).log10()
}

/// Minimal complex arithmetic for the response plots.
mod cplx {
    #[derive(Clone, Copy)]
    pub struct C(pub f32, pub f32);
    impl std::ops::Add for C {
        type Output = C;
        fn add(self, o: C) -> C {
            C(self.0 + o.0, self.1 + o.1)
        }
    }
    impl std::ops::Mul for C {
        type Output = C;
        fn mul(self, o: C) -> C {
            C(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
        }
    }
    impl std::ops::Div for C {
        type Output = C;
        fn div(self, o: C) -> C {
            let d = (o.0 * o.0 + o.1 * o.1).max(1e-30);
            C((self.0 * o.0 + self.1 * o.1) / d, (self.1 * o.0 - self.0 * o.1) / d)
        }
    }
    impl C {
        pub fn abs(self) -> f32 {
            (self.0 * self.0 + self.1 * self.1).sqrt()
        }
    }
}

pub const FILTER_DB: (f32, f32) = (-48.0, 24.0);

pub(super) fn freq_x(f: f32, w: f32) -> f32 {
    (f / 20.0).log10() / 3.0 * w
}

fn filter_display(v: &[f32], labels: &mut Vec<SynthLabel>) -> SynthDisplay {
    let (kind, fc, res, hp) = (v[ix("filter_type")].round() as usize, v[ix("cutoff")], v[ix("resonance")], v[ix("high_pass")]);
    let (lo, hi) = FILTER_DB;
    let y = |db: f32| (hi - db.clamp(lo - 4.0, hi)) / (hi - lo) * DISP_H;
    let n = (WIDE_W * 1.5) as usize;
    let pts: Vec<(f32, f32)> = (0..=n)
        .map(|i| {
            let x = i as f32 / n as f32 * WIDE_W;
            (x, y(filter_db(kind, fc, res, hp, 20.0 * 1000f32.powf(x / WIDE_W))))
        })
        .collect();
    let mut d = display(&pts, DISP_H + 2.0);
    let mut handles = vec![(freq_x(fc, WIDE_W), y(filter_db(kind, fc, res, hp, fc)))];
    if hp > 10.5 {
        handles.push((freq_x(hp, WIDE_W), DISP_H - 7.0));
    }
    d.dots = circles(&handles, 3.0).into();
    let mut grid = String::new();
    for db in [12.0, 0.0, -24.0] {
        grid.push_str(&format!("M0 {:.2} L{WIDE_W} {:.2} ", y(db), y(db)));
    }
    for f in [100.0, 1000.0, 10_000.0] {
        let x = freq_x(f, WIDE_W);
        grid.push_str(&format!("M{x:.2} 0 L{x:.2} {DISP_H} "));
    }
    d.grid = grid.into();
    let s = disp::FILTER;
    for (db, t) in [(12.0, "+12"), (0.0, "0"), (-24.0, "−24")] {
        labels.push(label(s, 4.0, y(db) - 7.0, t, 0));
    }
    for (f, t) in [(20.0, "Hz"), (100.0, "100"), (1000.0, "1k"), (10_000.0, "10k")] {
        labels.push(label(s, freq_x(f, WIDE_W) + 4.0, DISP_H - 14.0, t, 0));
    }
    d
}

/// ADSR level at time t (s) with the key released at off (drawing model of
/// the engine envelope: convex attack, -60 dB decay / release times).
fn adsr(a: f32, d: f32, s: f32, r: f32, off: f32, t: f32) -> f32 {
    let att = |t: f32| (1.3 * (1.0 - (-t / (a.max(1e-4) / (1.3f32 / 0.3).ln())).exp())).min(1.0);
    let held = |t: f32| if t < a { att(t) } else { s + (1.0 - s) * (-(t - a) * 6.9 / d.max(1e-3)).exp() };
    if t < off { held(t) } else { held(off) * (-(t - off) * 6.9 / r.max(1e-3)).exp() }
}

/// Time span of an envelope picture: the smallest of 2, 4, 10, 20, 50 x a
/// decade in which attack + decay + release fit in 85%.
pub(super) fn env_span(total: f32) -> f32 {
    for decade in [0.01f32, 0.1, 1.0, 10.0] {
        for m in [2.0f32, 4.0, 10.0, 20.0, 50.0] {
            if total <= 0.85 * m * decade {
                return m * decade;
            }
        }
    }
    500.0
}

/// Seconds only ("0", "0.5 s", "1 s"), for the filter envelope picture.
fn fmt_secs_plain(t: f32) -> String {
    if t == 0.0 {
        "0".into()
    } else if t.fract().abs() < 1e-3 {
        format!("{t:.0} s")
    } else {
        format!("{t:.1} s")
    }
}

fn fmt_secs(t: f32) -> String {
    if t == 0.0 {
        "0".into()
    } else if t < 1.0 {
        format!("{:.0} ms", t * 1000.0)
    } else if t.fract().abs() < 1e-3 {
        format!("{t:.0} s")
    } else {
        format!("{t:.1} s")
    }
}

/// Time axis labels (at most 5 ticks); returns the tick grid lines.
pub(super) fn time_ticks(slot: usize, span: f32, w: f32, labels: &mut Vec<SynthLabel>, h: f32) -> String {
    time_ticks_between(slot, span, 8.0, w - 8.0, labels, h, fmt_secs)
}

/// Time ticks for a picture whose time axis runs from x0 (t = 0) to x1 (t = span).
fn time_ticks_between(slot: usize, span: f32, x0: f32, x1: f32, labels: &mut Vec<SynthLabel>, h: f32, fmt: fn(f32) -> String) -> String {
    let step =
        [0.005f32, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0].into_iter().find(|s| span / s <= 5.0).unwrap_or(50.0);
    let mut grid = String::new();
    let mut t = 0.0;
    while t < span * 0.96 {
        let x = x0 + t / span * (x1 - x0);
        labels.push(label(slot, x, h - 14.0, fmt(t), 0));
        if t > 0.0 {
            grid.push_str(&format!("M{x:.2} 0 L{x:.2} {:.2} ", h - 16.0));
        }
        t += step;
    }
    if grid.is_empty() { "M0 0".into() } else { grid }
}

fn env_display(v: &[f32], pre: &str, slot: usize, w: f32, labels: &mut Vec<SynthLabel>) -> SynthDisplay {
    let g = |k: &str| v[ix(&format!("{pre}{k}"))];
    let (a, d, s, r) = (g("attack"), g("decay"), g("sustain"), g("release"));
    let span = env_span(a + d + r);
    let off = a + d + 0.15 * span;
    let (x0, x1) = (8.0, w - 8.0);
    let (top, bot) = (8.0, DISP_H - 22.0);
    let x = |t: f32| x0 + t / span * (x1 - x0);
    let y = |l: f32| bot - l * (bot - top);
    let n = 240;
    let pts: Vec<(f32, f32)> = (0..=n).map(|i| span * i as f32 / n as f32).map(|t| (x(t), y(adsr(a, d, s, r, off, t)))).collect();
    let mut dsp = display(&pts, bot);
    dsp.dots = circles(&[(x(a), y(1.0)), (x(a + d), y(adsr(a, d, s, r, off, a + d))), (x((off + r).min(span)), y(0.0))], 3.0).into();
    dsp.ghost = format!("M{:.2} {top} L{:.2} {bot}", x(off), x(off)).into();
    dsp.grid = time_ticks(slot, span, w, labels, DISP_H).into();
    dsp
}

/// LFO cycle length in seconds (synced: the note value at the project tempo).
fn lfo_period(v: &[f32], k: usize, bpm: f32) -> f32 {
    let p = |id: &str| v[ix(&format!("lfo{k}_{id}"))];
    if p("sync") >= 0.5 {
        const BEATS: [f32; 17] =
            [32.0, 16.0, 8.0, 4.0, 3.0, 2.0, 4.0 / 3.0, 1.5, 1.0, 2.0 / 3.0, 0.75, 0.5, 1.0 / 3.0, 0.375, 0.25, 1.0 / 6.0, 0.125];
        BEATS[(p("note").round() as usize).min(16)] * 60.0 / bpm.max(1.0)
    } else {
        1.0 / p("rate").max(1e-3)
    }
}

/// LFO shape of the drawing model; random shapes step through a fixed
/// pseudo-random sequence.
pub fn lfo_value(shape: usize, ph: f32) -> f32 {
    let t = ph.rem_euclid(1.0);
    let rnd = |i: i64| -> f32 {
        let mut s = (i as u32).wrapping_mul(2_654_435_761).wrapping_add(0x6d2b_79f5);
        s ^= s >> 15;
        s = s.wrapping_mul(0x2c1b_3c6d);
        s ^= s >> 12;
        s as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    match shape {
        1 => {
            if t < 0.25 {
                4.0 * t
            } else if t < 0.75 {
                2.0 - 4.0 * t
            } else {
                4.0 * t - 4.0
            }
        }
        2 => 2.0 * t - 1.0,
        3 => 1.0 - 2.0 * t,
        4 => {
            if t < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        5 => rnd(ph.floor() as i64),
        6 => {
            let (a, b) = (rnd(ph.floor() as i64), rnd(ph.floor() as i64 + 1));
            a + (b - a) * (0.5 - 0.5 * (PI * t).cos())
        }
        _ => sin_t(t),
    }
}

fn lfo_display(v: &[f32], k: usize, bpm: f32, labels: &mut Vec<SynthLabel>) -> SynthDisplay {
    let p = |id: &str| v[ix(&format!("lfo{k}_{id}"))];
    let shape = p("shape").round() as usize;
    let cycles = if shape >= 5 { 8.0 } else { 2.0 };
    let span = lfo_period(v, k, bpm) * cycles;
    let depth = p("depth").max(0.03);
    let fade = p("fade");
    let (x0, x1) = (8.0, WIDE_W - 8.0);
    let mid = (DISP_H - 16.0) / 2.0;
    let n = 300;
    let pts: Vec<(f32, f32)> = (0..=n)
        .map(|i| {
            let u = i as f32 / n as f32;
            let ramp = if fade > 0.0 { (u * span / fade).min(1.0) } else { 1.0 };
            (x0 + u * (x1 - x0), mid - lfo_value(shape, u * cycles) * depth * ramp * (mid - 6.0))
        })
        .collect();
    let slot = if k == 1 { disp::LFO1 } else { disp::LFO2 };
    labels.push(label(slot, x0, DISP_H - 14.0, "0", 0));
    labels.push(label(slot, WIDE_W / 2.0, DISP_H - 14.0, fmt_secs(span / 2.0), 1));
    labels.push(label(slot, x1, DISP_H - 14.0, fmt_secs(span), 2));
    let mut d = display(&pts, mid);
    d.grid = format!("M{:.2} 0 L{:.2} {:.2} M0 {mid:.2} L{WIDE_W} {mid:.2}", WIDE_W / 2.0, WIDE_W / 2.0, DISP_H - 18.0).into();
    d
}

/// Filter envelope over time: the cutoff (log Hz) of a middle note, with
/// ghost curves for C2 and C6 (key tracking) and the velocity range.
pub(super) fn filter_mod_display(v: &[f32], labels: &mut Vec<SynthLabel>) -> SynthDisplay {
    let g = |k: &str| v[ix(k)];
    let (a, d, s, r) = (g("env2_attack"), g("env2_decay"), g("env2_sustain"), g("env2_release"));
    let (amt, kt, vel, fc) = (g("filter_env"), g("key_track"), g("filter_velocity"), g("cutoff"));
    let span = 2.0;
    let off = span * 0.6;
    // A 5.15 octave window, 2.85 octaves above and 2.3 below the cutoff (inside 20 Hz .. 20 kHz).
    let hi = (fc.max(20.0).log2() + 2.85).clamp(20f32.log2() + 5.15, 20_000f32.log2());
    let lo = hi - 5.15;
    let (x0, x1) = (6.0, WIDE_W - 3.0);
    let (top, bot) = (0.0, DISP_H - 16.0);
    let x = |t: f32| x0 + t / span * (x1 - x0);
    let y = |hz: f32| bot - ((hz.max(1.0).log2() - lo) / (hi - lo)).clamp(-0.02, 1.02) * (bot - top);
    let level = |note: f32, velocity: f32, t: f32| {
        let vs = 1.0 - vel * (1.0 - velocity);
        fc * 2f32.powf(kt * (note - 60.0) / 12.0 + amt * vs * adsr(a, d, s, r, off, t) * 7.0)
    };
    let curve = |note: f32, velocity: f32| -> Vec<(f32, f32)> {
        (0..=200).map(|i| span * i as f32 / 200.0).map(|t| (x(t), y(level(note, velocity, t)))).collect()
    };
    let mut dsp = display(&curve(60.0, 1.0), bot);
    // Shaded band from the cutoff to the envelope's peak, across the whole picture.
    let (cut_y, peak_y) = (y(fc), y(fc * 2f32.powf(amt * 7.0)));
    dsp.fill = format!("M{x0:.2} {peak_y:.2} L{x1:.2} {peak_y:.2} L{x1:.2} {cut_y:.2} L{x0:.2} {cut_y:.2} Z").into();
    // C2 and C6 dashed, C3 and C5 solid, so the key tracking spread reads at a glance.
    let mut ghost = [36.0, 84.0].map(|n| dashed(&curve(n, 1.0), 3.0, 2.5)).join(" ");
    for n in [48.0, 72.0] {
        ghost.push(' ');
        ghost.push_str(&path(&curve(n, 1.0)));
    }
    dsp.ghost = ghost.into();
    dsp.marks = dashed(&[(x0, cut_y), (x1, cut_y)], 1.5, 1.5).into();
    let peak = (x(a), peak_y);
    dsp.dots = circles(&[peak], 3.0).into();
    let sl = disp::FILTER_MOD;
    let mut hgrid = String::new();
    // The four highest reference frequencies inside the window, each label sitting just
    // above its grid line; low cutoffs get 1k .. 100 instead of a lone 1k.
    let mut freq = Vec::new();
    for &(hz, t) in FILTER_MOD_FREQS.iter().filter(|&&(hz, _)| y(hz) - 12.0 >= 0.0 && y(hz) <= bot - 4.0).take(4) {
        freq.push(label(sl, 9.5, y(hz) - 12.0, t, 0));
        hgrid.push_str(&format!("M0 {:.2} L{WIDE_W} {:.2} ", y(hz), y(hz)));
    }
    // The "+N oct" readout sits up and right of the peak dot, moved right past any frequency
    // label it would cover.
    let text = format!("{}{:.1} oct", if amt < 0.0 { "−" } else { "+" }, (amt * 7.0).abs());
    let (mut rx, ry) = (peak.0 + 8.0, (peak.1 - 14.0).max(0.0));
    for f in &freq {
        if ry < f.y + 13.0 && f.y < ry + 13.0 && rx < f.x + label_w(&f.text) {
            rx = f.x + label_w(&f.text) + 3.0;
        }
    }
    let mut reach = label(sl, rx, ry, text, 0);
    reach.accent = true;
    labels.extend(freq);
    labels.push(reach);
    // Note names beside the C6 / C2 curves, kept inside the plot and above the time axis
    // when a curve runs off the top or bottom, with C2 at least a line below C6.
    let max_y = DISP_H - 14.0 - 13.0;
    let c6 = (y(level(84.0, 1.0, span * 0.5)) - 11.5).clamp(0.0, max_y - 13.0);
    let c2 = (y(level(36.0, 1.0, span * 0.5)) - 1.0).clamp(c6 + 13.0, max_y);
    labels.push(label(sl, x(span * 0.5), c6, "C6", 0));
    labels.push(label(sl, x(span * 0.5), c2, "C2", 0));
    dsp.grid = format!("{hgrid}{}", time_ticks_between(sl, span, x0, x1, labels, DISP_H, fmt_secs_plain)).into();
    dsp
}

/// Reference frequencies of the filter envelope picture, highest first.
pub(super) const FILTER_MOD_FREQS: [(f32, &str); 8] =
    [(10_000.0, "10k"), (5_000.0, "5k"), (2_000.0, "2k"), (1_000.0, "1k"), (500.0, "500"), (200.0, "200"), (100.0, "100"), (50.0, "50")];

/// Rough width of a picture label (7.75 pt text, about 4.7 pt per character).
pub(super) fn label_w(text: &str) -> f32 {
    text.chars().count() as f32 * 4.7
}

/// A polyline as dashes: `on` points drawn, `off` points skipped, measured along the line.
pub(super) fn dashed(points: &[(f32, f32)], on: f32, off: f32) -> String {
    let mut s = String::new();
    let mut pos = 0.0f32;
    for w in points.windows(2) {
        let ((ax, ay), (bx, by)) = (w[0], w[1]);
        let len = (bx - ax).hypot(by - ay);
        let mut t = 0.0;
        while t < len {
            let phase = pos % (on + off);
            let step = if phase < on { on - phase } else { on + off - phase }.min(len - t).max(1e-3);
            if phase < on {
                let p = |u: f32| (ax + (bx - ax) * u / len, ay + (by - ay) * u / len);
                let ((px, py), (qx, qy)) = (p(t), p(t + step));
                s.push_str(&format!("M{px:.2} {py:.2} L{qx:.2} {qy:.2} "));
            }
            t += step;
            pos += step;
        }
    }
    if s.is_empty() { "M0 0".into() } else { s }
}

fn glide_display(v: &[f32], labels: &mut Vec<SynthLabel>) -> SynthDisplay {
    let glide = v[ix("glide")];
    let bend = v[ix("bend_range")];
    let (x0, x1) = (10.0, WIDE_W - 10.0);
    let (hi_y, lo_y) = (40.0, 90.0);
    // First note (grey) held under the second, which glides up from it.
    let start = x0 + 0.4 * (x1 - x0);
    let gw = glide / 2.0 * 0.5 * (x1 - x0);
    let mut pts = Vec::new();
    if gw > 0.0 {
        for i in 0..=40 {
            let u = i as f32 / 40.0;
            let e = (1.0 - (-3.0 * u).exp()) / (1.0 - (-3.0f32).exp());
            pts.push((start + u * gw, lo_y + (hi_y - lo_y) * e));
        }
    } else {
        pts.push((start, hi_y));
    }
    pts.push((x1, hi_y));
    let mut d = display(&pts, DISP_H);
    d.fill = "M0 0".into();
    let bh = bend / 24.0 * 34.0;
    d.ghost = format!("M{:.2} {:.2} L{:.2} {:.2}", x1 - 2.0, hi_y - bh, x1 - 2.0, hi_y + bh).into();
    d.grid = format!("M{x0:.2} {lo_y:.2} L{:.2} {lo_y:.2}", x0 + 0.6 * (x1 - x0)).into();
    d.dots = circles(&[(start, if gw > 0.0 { lo_y } else { hi_y })], 3.0).into();
    labels.push(label(disp::GLIDE, 8.0, 6.0, "Pitch", 0));
    labels.push(label(disp::GLIDE, WIDE_W - 8.0, DISP_H - 16.0, "Time", 2));
    d
}

fn unison_display(v: &[f32], labels: &mut Vec<SynthLabel>) -> SynthDisplay {
    let n = v[ix("unison_voices")].round() as usize + 1;
    let det = v[ix("unison_detune")];
    let spread = v[ix("unison_spread")];
    let (cx, cy) = (WIDE_W / 2.0, DISP_H / 2.0);
    let mut stems = String::new();
    let mut dots = Vec::new();
    for u in 0..n {
        let x = if n > 1 { 2.0 * u as f32 / (n - 1) as f32 - 1.0 } else { 0.0 };
        let px = cx + x * det * det * 0.6 * (WIDE_W / 2.0 - 16.0);
        let py = cy - x * spread * (cy - 18.0);
        stems.push_str(&format!("M{px:.2} {cy:.2} L{px:.2} {py:.2} "));
        dots.push((px, py));
    }
    let d = SynthDisplay {
        line: stems.into(),
        fill: "M0 0".into(),
        ghost: "M0 0".into(),
        dots: circles(&dots, 3.0).into(),
        grid: format!("M8 {cy:.2} L{:.2} {cy:.2} M{cx:.2} 6 L{cx:.2} {:.2}", WIDE_W - 8.0, DISP_H - 6.0).into(),
        marks: "M0 0".into(),
        dim: false,
    };
    let s = disp::UNISON;
    labels.push(label(s, 10.0, cy - 16.0, "Flat", 0));
    labels.push(label(s, WIDE_W - 10.0, cy - 16.0, "Sharp", 2));
    labels.push(label(s, cx + 4.0, 2.0, "L", 0));
    labels.push(label(s, cx + 4.0, DISP_H - 16.0, "R", 0));
    d
}

/// The pictures (and their labels) of one page; the other slots stay empty.
pub fn displays(v: &[f32], bpm: f32, page_ix: usize, fx_slot: usize) -> (Vec<SynthDisplay>, Vec<SynthLabel>) {
    let mut labels = Vec::new();
    let empty = || SynthDisplay {
        line: "M0 0".into(),
        fill: "M0 0".into(),
        ghost: "M0 0".into(),
        dots: "M0 0".into(),
        grid: "M0 0".into(),
        marks: "M0 0".into(),
        dim: false,
    };
    let mut d: Vec<SynthDisplay> = (0..disp::COUNT).map(|_| empty()).collect();
    match page_ix {
        page::OSC => {
            d[disp::OSC1] = osc_display(v, 0);
            d[disp::OSC2] = osc_display(v, 1);
        }
        page::SUB_NOISE => {
            d[disp::SUB] = sub_display(v);
            d[disp::NOISE] = noise_display(v);
        }
        page::FILTER => {
            d[disp::FILTER] = filter_display(v, &mut labels);
            d[disp::FILTER_MOD] = filter_mod_display(v, &mut labels);
        }
        page::ENV => {
            d[disp::AMP_ENV] = env_display(v, "amp_", disp::AMP_ENV, DISP_W, &mut labels);
            d[disp::ENV2] = env_display(v, "env2_", disp::ENV2, WIDE_W, &mut labels);
        }
        page::LFO => {
            d[disp::LFO1] = lfo_display(v, 1, bpm, &mut labels);
            d[disp::LFO2] = lfo_display(v, 2, bpm, &mut labels);
        }
        page::VOICE => {
            d[disp::GLIDE] = glide_display(v, &mut labels);
            d[disp::UNISON] = unison_display(v, &mut labels);
        }
        page::EFFECTS => {}
        _ => return (d, labels),
    }
    if page_ix != page::EFFECTS {
        return (d, labels);
    }
    let s = fx_slot.clamp(1, 4);
    let ty = fxv(v, s, "type").round() as usize;
    if fx_has_curve(ty) {
        d[disp::FX_CURVE] = fx_curve(v, s, ty, &mut labels);
        d[disp::FX_WAVE] = fx_wave(v, s, ty, FX_WAVE_W, bpm, &mut labels);
    } else {
        d[disp::FX_WAVE] = fx_wave(v, s, ty, FX_CURVE_W + FX_GAP + FX_WAVE_W, bpm, &mut labels);
    }
    let off = fxv(v, s, "on") < 0.5;
    d[disp::FX_CURVE].dim = off;
    d[disp::FX_WAVE].dim = off;
    (d, labels)
}
