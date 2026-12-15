//! The Effects page's pictures: transfer curves and what each effect does to a wave.

use super::pictures::{circles, display, env_span, filter_db, freq_x, label, path, time_ticks};
use super::{DISP_H, FX_CURVE_W, disp, ix};
use crate::{SynthDisplay, SynthLabel};
use dstudio_core::builtin::synth_v2 as sv;
use std::f32::consts::PI;

/// Effect setting of slot s (1..=4) by name.
pub(super) fn fxv(v: &[f32], s: usize, name: &str) -> f32 {
    v[ix(&sv::fx_param(s, name))]
}

fn db_to_amp(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

fn amp_to_db(a: f32) -> f32 {
    20.0 * a.abs().max(1e-6).log10()
}

/// Sample shaper of the tape / distortion drawing models (input amplitude
/// to output amplitude).
fn shaper(v: &[f32], s: usize, ty: usize, x: f32) -> f32 {
    if ty == 0 {
        let g = 1.0 + 7.0 * fxv(v, s, "tape_drive");
        let soft = (g * x).tanh() / g.tanh().max(1e-3);
        let warm = fxv(v, s, "tape_warmth");
        (soft + 0.12 * warm * soft * soft) * db_to_amp(fxv(v, s, "tape_output"))
    } else {
        let g = 1.0 + 24.0 * fxv(v, s, "distortion_drive");
        let b = 0.4 * fxv(v, s, "distortion_bias");
        let y = match fxv(v, s, "distortion_mode").round() as usize {
            1 => ((g * x + b).clamp(-1.0, 1.0) * 1.4).tanh() / 1.4f32.tanh(),
            2 => {
                let u = g * x + b;
                if u >= 0.0 { u.tanh() } else { 0.7 * (u / 0.7).tanh() }
            }
            3 => (g * x + b).clamp(-1.0, 1.0),
            _ => (g * x + b).tanh(),
        } - b.tanh();
        y * db_to_amp(fxv(v, s, "distortion_level"))
    }
}

const FX_DB: (f32, f32) = (-36.0, 12.0);

/// Transfer curve (input dB -> output dB) for tape, distortion and the compressor.
pub(super) fn fx_curve(v: &[f32], s: usize, ty: usize, labels: &mut Vec<SynthLabel>) -> SynthDisplay {
    let (lo, hi) = FX_DB;
    let (w, h) = (FX_CURVE_W, DISP_H);
    let (x0, y0, y1) = (22.0, 8.0, h - 8.0);
    let px = |db: f32| x0 + (db - lo) / (hi - lo) * (w - x0 - 4.0);
    let py = |db: f32| y1 - (db.clamp(lo, hi) - lo) / (hi - lo) * (y1 - y0);
    let n = 120;
    let pts: Vec<(f32, f32)> = (0..=n)
        .map(|i| {
            let din = lo + (hi - lo) * i as f32 / n as f32;
            let dout = if ty == 9 {
                let (t, r, k, m) = (
                    fxv(v, s, "compressor_threshold"),
                    fxv(v, s, "compressor_ratio"),
                    fxv(v, s, "compressor_knee"),
                    fxv(v, s, "compressor_makeup"),
                );
                din + crate::devices_ui::panel::soft_knee_gr(din, t, r, k) + m
            } else {
                amp_to_db(shaper(v, s, ty, db_to_amp(din)))
            };
            (px(din), py(dout))
        })
        .collect();
    let mut d = display(&pts, y1);
    d.ghost = format!("M{:.2} {:.2} L{:.2} {:.2}", px(lo), py(lo), px(hi), py(hi)).into();
    let mut grid = String::new();
    for db in [0.0f32, -12.0, -24.0] {
        grid.push_str(&format!("M{x0} {:.2} L{w} {:.2} M{:.2} {y0} L{:.2} {y1} ", py(db), py(db), px(db), px(db)));
    }
    d.grid = grid.into();
    for db in [12.0f32, 0.0, -12.0, -24.0, -36.0] {
        let t = if db > 0.0 {
            format!("+{db:.0}")
        } else if db < 0.0 {
            format!("\u{2212}{:.0}", -db)
        } else {
            "0".into()
        };
        labels.push(label(disp::FX_CURVE, 18.0, py(db) - 6.5, t, 2));
    }
    d
}

/// Wave picture: two cycles of a sine through the effect (dry dashed), or
/// the effect's own picture (response, echoes, decay, stereo field).
pub(super) fn fx_wave(v: &[f32], s: usize, ty: usize, w: f32, bpm: f32, labels: &mut Vec<SynthLabel>) -> SynthDisplay {
    let h = DISP_H;
    let mid = h / 2.0;
    let slot = disp::FX_WAVE;
    let sine = |n: usize, f: &dyn Fn(f32) -> f32| -> Vec<(f32, f32)> {
        (0..=n)
            .map(|i| {
                let u = i as f32 / n as f32;
                (8.0 + u * (w - 16.0), mid - f((2.0 * PI * 2.0 * u).sin() * 0.9).clamp(-1.3, 1.3) * (mid - 14.0))
            })
            .collect()
    };
    let resp = |f: &dyn Fn(f32) -> f32, lo: f32, hi: f32| -> Vec<(f32, f32)> {
        let n = (w * 1.5) as usize;
        (0..=n)
            .map(|i| {
                let x = i as f32 / n as f32 * w;
                let hz = 20.0 * 1000f32.powf(x / w);
                (x, 6.0 + (hi - f(hz).clamp(lo - 3.0, hi)) / (hi - lo) * (h - 22.0))
            })
            .collect()
    };
    let hz_labels = |labels: &mut Vec<SynthLabel>| {
        for (f, t) in [(100.0, "100"), (1000.0, "1k"), (10_000.0, "10k")] {
            labels.push(label(slot, freq_x(f, w) + 4.0, h - 14.0, t, 0));
        }
    };
    let rate_hz = |name: &str| -> f32 {
        let sync = fxv(v, s, &format!("{name}_sync")) >= 0.5;
        if sync {
            const BEATS: [f32; 17] =
                [32.0, 16.0, 8.0, 4.0, 3.0, 2.0, 4.0 / 3.0, 1.5, 1.0, 2.0 / 3.0, 0.75, 0.5, 1.0 / 3.0, 0.375, 0.25, 1.0 / 6.0, 0.125];
            bpm / 60.0 / BEATS[(fxv(v, s, &format!("{name}_note")).round() as usize).min(16)]
        } else {
            fxv(v, s, &format!("{name}_rate"))
        }
    };
    match ty {
        0 | 1 | 9 | 2 => {
            let mut d = if ty == 2 {
                let bits = fxv(v, s, "bitcrusher_bits");
                let q = 2f32.powf(bits - 1.0).max(1.0);
                let hold = (fxv(v, s, "bitcrusher_downsample") * 0.6).max(1.0) as usize;
                let n = (w * 2.0) as usize;
                let mut held = 0.0;
                let pts: Vec<(f32, f32)> = (0..=n)
                    .map(|i| {
                        if i % hold == 0 {
                            let u = i as f32 / n as f32;
                            held = ((2.0 * PI * 2.0 * u).sin() * 0.9 * q).round() / q;
                        }
                        (8.0 + i as f32 / n as f32 * (w - 16.0), mid - held * (mid - 14.0))
                    })
                    .collect();
                display(&pts, mid)
            } else if ty == 9 {
                let (t, r, k, m) = (
                    fxv(v, s, "compressor_threshold"),
                    fxv(v, s, "compressor_ratio"),
                    fxv(v, s, "compressor_knee"),
                    fxv(v, s, "compressor_makeup"),
                );
                display(
                    &sine((w * 2.0) as usize, &|x| x * db_to_amp(crate::devices_ui::panel::soft_knee_gr(amp_to_db(0.9), t, r, k) + m)),
                    mid,
                )
            } else {
                display(&sine((w * 2.0) as usize, &|x| shaper(v, s, ty, x)), mid)
            };
            d.ghost = path(&sine(200, &|x| x)).into();
            labels.push(label(slot, w - 10.0, 6.0, "Wave", 2));
            d
        }
        3..=5 => {
            let (name, depth) = match ty {
                3 => ("chorus", fxv(v, s, "chorus_depth") / 8.0),
                4 => ("flanger", fxv(v, s, "flanger_depth") / 10.0),
                _ => ("phaser", fxv(v, s, "phaser_depth")),
            };
            let fb = match ty {
                3 => fxv(v, s, "chorus_feedback"),
                4 => fxv(v, s, "flanger_feedback"),
                _ => fxv(v, s, "phaser_feedback"),
            };
            let curve = |sweep: f32| -> Vec<(f32, f32)> {
                if ty == 5 {
                    let stages = [2.0f32, 4.0, 6.0, 12.0][(fxv(v, s, "phaser_stages").round() as usize).min(3)];
                    let centre = 200.0 * 2f32.powf(4.0 * (0.5 + 0.5 * sweep * depth));
                    resp(
                        &|hz| {
                            let notches = (stages / 2.0).max(1.0);
                            let mut db = 0.0;
                            for k in 0..notches as usize {
                                let fc = centre * 2f32.powf(k as f32 * 1.2);
                                let x = (hz / fc).log2();
                                db -= (18.0 + 10.0 * fb.abs()) / (1.0 + 40.0 * x * x);
                            }
                            db
                        },
                        -30.0,
                        6.0,
                    )
                } else {
                    let base_ms = if ty == 3 { 7.0 } else { 0.6 };
                    let tau = (base_ms + (if ty == 3 { 8.0 } else { 10.0 }) * depth * (0.5 + 0.5 * sweep)) / 1000.0;
                    resp(
                        &|hz| {
                            let ph = 2.0 * PI * hz * tau;
                            let (re, im) = (1.0 + ph.cos() * 0.7, -ph.sin() * 0.7);
                            let fbm = 1.0 - fb * 0.6 * ph.cos();
                            amp_to_db((re * re + im * im).sqrt() / 1.7 / fbm.abs().max(0.2))
                        },
                        -30.0,
                        6.0,
                    )
                }
            };
            let mut d = display(&curve(1.0), h);
            d.ghost = path(&curve(-1.0)).into();
            hz_labels(labels);
            labels.push(label(slot, w - 10.0, 6.0, format!("{:.2} Hz", rate_hz(name)), 2));
            d
        }
        6 => {
            let kind = fxv(v, s, "filter_type").round() as usize;
            let (k, steep) = match kind {
                0 => (1, false),
                1 => (0, false),
                2 => (3, false),
                3 => (3, true),
                4 => (2, false),
                5 => (2, true),
                6 => (4, false),
                _ => (4, true),
            };
            let fc = fxv(v, s, "filter_cutoff");
            let res = fxv(v, s, "filter_resonance");
            let at = |c: f32| -> Vec<(f32, f32)> {
                resp(
                    &|hz| {
                        let db = filter_db(k, c, res, 1.0, hz);
                        if steep && k != 0 { 2.0 * db } else { db }
                    },
                    -48.0,
                    24.0,
                )
            };
            let mut d = display(&at(fc), h);
            let reach = (fxv(v, s, "filter_lfo_amount") + fxv(v, s, "filter_env").abs()) / 12.0;
            if reach > 0.01 {
                let mut g = path(&at((fc * 2f32.powf(reach)).min(20_000.0)));
                g.push(' ');
                g.push_str(&path(&at((fc / 2f32.powf(reach)).max(20.0))));
                d.ghost = g.into();
            }
            d.dots = circles(&[(freq_x(fc, w), 6.0 + (24.0 - filter_db(k, fc, res, 1.0, fc).clamp(-51.0, 24.0)) / 72.0 * (h - 22.0))], 3.0)
                .into();
            hz_labels(labels);
            d
        }
        7 => {
            let sync = fxv(v, s, "delay_sync") >= 0.5;
            const NOTE_BEATS: [f32; 13] = [0.125, 1.0 / 6.0, 0.25, 0.375, 1.0 / 3.0, 0.5, 0.75, 2.0 / 3.0, 1.0, 1.5, 2.0, 3.0, 4.0];
            let time = |side: &str| -> f32 {
                let link = fxv(v, s, "delay_link") >= 0.5;
                let side = if link { "l" } else { side };
                if sync {
                    NOTE_BEATS[(fxv(v, s, &format!("delay_note_{side}")).round() as usize).min(12)] * 60.0 / bpm.max(1.0)
                } else {
                    fxv(v, s, &format!("delay_time_{side}"))
                }
            };
            let (tl, tr) = (time("l"), time("r"));
            let fb = fxv(v, s, "delay_feedback");
            let span = env_span(tl.max(tr) * 6.0);
            let x = |t: f32| 8.0 + t / span * (w - 16.0);
            let mut taps = format!("M{:.2} {mid:.2} L{:.2} 10 ", x(0.0), x(0.0));
            let mut dots = vec![(x(0.0), 10.0)];
            for (t, up) in [(tl, true), (tr, false)] {
                let mut g = 1.0f32;
                let mut k = 1.0;
                while t * k < span * 0.98 && g > 0.02 {
                    let y = if up { mid - g * (mid - 10.0) } else { mid + g * (mid - 24.0) };
                    taps.push_str(&format!("M{:.2} {mid:.2} L{:.2} {y:.2} ", x(t * k), x(t * k)));
                    dots.push((x(t * k), y));
                    g *= fb;
                    k += 1.0;
                }
            }
            let mut d = SynthDisplay {
                line: taps.into(),
                fill: "M0 0".into(),
                ghost: format!("M8 {mid:.2} L{:.2} {mid:.2}", w - 8.0).into(),
                dots: circles(&dots, 2.5).into(),
                grid: "M0 0".into(),
                marks: "M0 0".into(),
                dim: false,
            };
            d.grid = time_ticks(slot, span, w, labels, h).into();
            labels.push(label(slot, w - 10.0, 6.0, "L", 2));
            labels.push(label(slot, w - 10.0, h - 30.0, "R", 2));
            d
        }
        8 => {
            let (size, decay, pre) = (fxv(v, s, "reverb_size"), fxv(v, s, "reverb_decay"), fxv(v, s, "reverb_pre_delay") / 1000.0);
            let damp = fxv(v, s, "reverb_damping");
            let span = env_span(pre + decay * 1.1);
            let x = |t: f32| 8.0 + t / span * (w - 16.0);
            let (top, bot) = (10.0, h - 22.0);
            let n = 300;
            let pts: Vec<(f32, f32)> = (0..=n)
                .map(|i| {
                    let t = span * i as f32 / n as f32;
                    let a = if t < pre {
                        0.0
                    } else {
                        (-(t - pre) * 6.9 / decay.max(0.05)).exp() * (1.0 - 0.3 * damp * ((t - pre) / decay.max(0.05)).min(1.0))
                    };
                    let build = ((t - pre).max(0.0) / (0.01 + 0.05 * size)).min(1.0);
                    (x(t), bot - a * build * (bot - top))
                })
                .collect();
            let mut d = display(&pts, bot);
            let mut early = String::new();
            for k in 1..8 {
                let t = pre + k as f32 * (0.004 + 0.012 * size);
                let a = (0.75 - 0.08 * k as f32).max(0.1);
                early.push_str(&format!("M{:.2} {bot:.2} L{:.2} {:.2} ", x(t), x(t), bot - a * (bot - top)));
            }
            d.ghost = early.into();
            d.grid = time_ticks(slot, span, w, labels, h).into();
            d
        }
        _ => {
            let width = fxv(v, s, "widener_width");
            let side = db_to_amp(fxv(v, s, "widener_side")) * width;
            let midg = db_to_amp(fxv(v, s, "widener_mid"));
            let (cx, cy) = (w / 2.0, mid);
            let r = mid - 12.0;
            let pts: Vec<(f32, f32)> = (0..=160)
                .map(|i| {
                    let a = 2.0 * PI * i as f32 / 160.0;
                    let (m, sd) = (a.cos() * midg, a.sin() * side * 0.5);
                    (cx + sd.clamp(-1.0, 1.0) * r * 1.6, cy - m.clamp(-1.2, 1.2) * r * 0.8)
                })
                .collect();
            let mut d = display(&pts, cy);
            d.fill = format!("{} Z", path(&pts)).into();
            d.ghost = format!("M{cx:.2} 8 L{cx:.2} {:.2} M{:.2} {cy:.2} L{:.2} {cy:.2}", h - 8.0, cx - r * 1.6, cx + r * 1.6).into();
            labels.push(label(slot, cx - r * 1.6, cy - 16.0, "L", 0));
            labels.push(label(slot, cx + r * 1.6, cy - 16.0, "R", 2));
            d
        }
    }
}

/// Effect types drawn with a transfer curve beside the wave.
pub(super) fn fx_has_curve(ty: usize) -> bool {
    matches!(ty, 0 | 1 | 9)
}
