//! Weave's buffer: the last sixteen steps of the input, where its style reads them, and at which pitch.

use super::*;
use dstudio_core::builtin::weave as wv;

/// Steps across the plot.
const STEPS: usize = 16;
/// Layers of the tint over what the style reads: each ends nearer to the present.
const LAYERS: usize = 10;

pub(super) fn draw(c: &mut Canvas, v: &dyn Fn(&str) -> f32, live: &Live, accent: Color, bpm: f32, w: f32, h: f32) {
    let index = |id: &str| v(id).round().max(0.0) as usize;
    let (style, octaves) = (index("style"), index("octaves"));
    let (amount, length) = (v("amount") / 100.0, v("length") / 100.0);
    let step = 60.0 / bpm.max(1.0) * wv::TIME_BEATS[index("time").min(wv::TIME_BEATS.len() - 1)];
    let span = step * STEPS as f32;
    let x_of = |steps: f32| grains_x(steps * step, span, w);
    let (left, right) = (x_of(STEPS as f32), x_of(0.0));
    // The octaves the style's pieces come back at.
    let used = |st: i32| match octaves {
        1 => st == 12,
        2 => st == -12,
        3 => st.abs() == 12,
        _ => st == 0,
    };

    let read = wv::reach(style, amount, length, step).min(STEPS as f32);
    if c.window {
        for i in 1..=LAYERS {
            let from = x_of(read * i as f32 / LAYERS as f32);
            let mut layer = String::new();
            rect(&mut layer, from, 0.0, right - from, h);
            c.fill(layer, accent.with_alpha(0.016));
        }
    }

    let mut grid = String::new();
    for k in 1..STEPS {
        seg(&mut grid, x_of(k as f32), 0.0, x_of(k as f32), h);
    }
    let mut lit = String::new();
    for st in [24, 12, 0, -12, -24] {
        let y = pitch_y(st as f32, h);
        seg(if used(st) { &mut lit } else { &mut grid }, left, y, right, y);
    }
    c.stroke(grid, ink(0.05), 1.0);
    c.stroke(lit, accent.with_alpha(0.35), 1.0);

    draw_capture(c, live, v("hold") >= 0.5, accent, (span, w, h), (x_of(read), right));

    // The taps stand still: a line each, lit at its pitch.
    if style >= wv::ECHOES {
        let (mut lines, mut ticks) = (String::new(), String::new());
        for k in 0..wv::tap_count(style, amount) as usize {
            let x = x_of(wv::tap_step(style, k));
            if style == wv::SKIP {
                dashed_v(&mut lines, x, 0.0, h, 3.0 * Z, 3.0 * Z);
            } else {
                seg(&mut lines, x, 0.0, x, h);
            }
            let mut tick = |st: f32| {
                let y = pitch_y(st, h);
                seg(&mut ticks, x, y - 7.0 * Z, x, y + 7.0 * Z);
            };
            if style == wv::PRISM {
                tick(wv::prism_semitones(octaves, k));
            } else {
                [-12, 0, 12].into_iter().filter(|st| used(*st)).for_each(|st| tick(st as f32));
            }
        }
        c.stroke(lines, accent.with_alpha(0.4), 1.0);
        c.stroke(ticks, accent, 2.5 * Z);
    }

    draw_played(c, live, accent, 10.0 * Z, &|back| grains_x(back.min(span), span, w), &|st| pitch_y(st, h));

    if c.window {
        let mut now = String::new();
        seg(&mut now, right, 0.0, right, h);
        c.stroke(now, ink(0.3), 1.0);
        capture_axes(c, span, w, h, &|st| used(st).then_some(accent));
    }
}
