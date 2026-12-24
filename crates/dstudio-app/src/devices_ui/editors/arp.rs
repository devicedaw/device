//! The Arpeggiator's card: the choices in two rows, one lane of step values
//! with its ties, the Gate, Swing and Chance dials, and the note range over a
//! small keyboard. Drawn and driven like the other custom views (see the
//! parent module).

use super::*;
use dstudio_core::builtin::arpeggiator::{self as ar, Lane};

const W: f32 = 823.0;
const ROW1: (f32, f32) = (38.0, 20.0); // top, height
const ROW2: (f32, f32) = (72.0, 20.0);
const FOOT: (f32, f32) = (280.5, 20.0);
/// Left edge of the captions, and how far a lit choice stands in from its row.
const X0: f32 = 11.5;
const INSET: f32 = 1.5;
/// The lane box, and inside it the steps (x0, y0, x1, y1).
const BOX: (f32, f32, f32, f32) = (11.5, 100.0, 739.5, 161.0);
const LANE: (f32, f32, f32, f32) = (37.5, 108.5, 745.5, 246.0);
const TIE_Y: (f32, f32) = (248.5, 10.5);
const DIAL_X: f32 = 785.0;
/// Range bar and keyboard: C1 to C7.
const KEYS: (f32, f32) = (344.5, 402.7);
const BAR_Y: (f32, f32) = (268.5, 12.5);
const KEY_Y: (f32, f32) = (284.0, 20.0);
const FIRST_KEY: i32 = 36;
const WHITE_KEYS: i32 = 43;

// Pills and tabs: left edge, width.
const PATTERN: (f32, f32) = (11.5, 149.5);
const PREV: f32 = 173.5;
const NEXT: f32 = 191.0;
const RATE: (f32, f32) = (217.0, 84.0);
const OCTAVES: (f32, f32) = (307.5, 68.0);
const REPEATS: (f32, f32) = (384.0, 66.0);
const LATCH: (f32, f32) = (458.5, 42.0);
const RETRIGGER: (f32, f32) = (508.5, 58.0);
/// The preset's name: its right edge and room; its arrows follow.
const PRESET_W: f32 = 180.0;
const PRESET_END: f32 = 786.0;
const PRESET_PREV: f32 = 795.5;
const PRESET_NEXT: f32 = 810.0;
const TABS: (f32, f32) = (43.0, 256.0);
const TAB_ENDS: [f32; 5] = [94.5, 145.5, 196.5, 247.5, 299.0];
const STEPS: (f32, f32) = (307.5, 62.0);
const MODES: (f32, f32) = (46.5, 120.7);
const MODE_ENDS: [f32; 3] = [86.7, 126.9, 167.2];
const KEY_NAME: f32 = 184.0;
const SYNC: (f32, f32) = (209.0, 39.5);
const KEY: (f32, f32) = (255.0, 70.0);

/// Size of the card's captions and values.
const TEXT: f32 = 11.0;

/// Short names of the scale types, in their menu order.
const SCALE_SHORT: [&str; 17] = [
    "maj", "min", "dor", "phr", "lyd", "mix", "loc", "h min", "m min", "h maj", "phr d", "pent", "m pent", "blues", "whole", "dim w",
    "dim h",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ArpHit {
    Pattern,
    PatternBy(i32),
    Preset,
    PresetBy(i32),
    Rate,
    Octaves,
    Repeats,
    Latch,
    Retrigger,
    Tab(usize),
    Steps,
    Step(usize),
    Tie(usize),
    Mode(usize),
    KeySync,
    Root,
    Scale,
    Low,
    High,
    Span,
}

/// Lane values as they show: percent of the dial applied.
fn shown(lane: Lane, values: &[f32], i: usize) -> f32 {
    let v = values[lane.param(i)];
    lane.dial().map_or(v, |d| v * values[d] / 100.0)
}

/// The dial and step values after step `i` is drawn at `v`: a step above the dial raises it, and
/// the others keep what they show.
fn drawn(lane: Lane, values: &[f32], i: usize, v: f32) -> Vec<(usize, f32)> {
    let Some(dial) = lane.dial() else { return vec![(lane.param(i), v)] };
    if v <= values[dial] {
        return vec![(lane.param(i), if values[dial] > 0.0 { v / values[dial] * 100.0 } else { 0.0 })];
    }
    let mut out: Vec<(usize, f32)> = (0..ar::MAX_STEPS).map(|k| (lane.param(k), shown(lane, values, k) / v * 100.0)).collect();
    out[i].1 = 100.0;
    out.push((dial, v));
    out
}

fn top(lane: Lane) -> f32 {
    if lane == Lane::Swing { 75.0 } else { 100.0 }
}

/// Lane value under a card y.
fn value_at(lane: Lane, y: f32) -> f32 {
    let t = ((LANE.3 - y) / (LANE.3 - LANE.1)).clamp(0.0, 1.0);
    if lane == Lane::Octave { (t * 5.0 - 2.5).round().clamp(-2.0, 2.0) } else { (t * top(lane)).round() }
}

/// Card y of an octave line.
fn octave_y(o: f32) -> f32 {
    LANE.3 - (o + 2.5) / 5.0 * (LANE.3 - LANE.1)
}

/// Left edge of the `rel`-th key from a C, in white keys, and whether it is black.
pub(super) fn key_left(rel: i32) -> (f32, bool) {
    const BEFORE: [f32; 12] = [0.0, 0.65, 1.0, 1.75, 2.0, 3.0, 3.6, 4.0, 4.68, 5.0, 5.75, 6.0];
    let (o, pc) = (rel.div_euclid(12), rel.rem_euclid(12));
    (o as f32 * 7.0 + BEFORE[pc as usize], matches!(pc, 1 | 3 | 6 | 8 | 10))
}

/// Left edge of a key and whether it is black.
fn key_x(pitch: i32) -> (f32, bool) {
    let (at, black) = key_left(pitch - FIRST_KEY);
    (KEYS.0 + at * KEYS.1 / WHITE_KEYS as f32, black)
}

/// Right edge of a key's white-key place (the range bar ends there).
fn key_end(pitch: i32) -> f32 {
    let w = KEYS.1 / WHITE_KEYS as f32;
    let (x, black) = key_x(pitch);
    if black { x + 0.6 * w } else { x + w }
}

fn pitch_at(x: f32) -> i32 {
    let w = KEYS.1 / WHITE_KEYS as f32;
    let k = ((x - KEYS.0) / w).floor().clamp(0.0, WHITE_KEYS as f32 - 1.0) as i32;
    FIRST_KEY + 12 * (k / 7) + [0, 2, 4, 5, 7, 9, 11][(k % 7) as usize]
}

/// The keys six readouts carry as bits, 22 to each.
pub(super) fn key_bits(r: &[f32]) -> u128 {
    r.iter().enumerate().fold(0, |m, (i, v)| m | u128::from(v.max(0.0) as u32) << (22 * i))
}

pub(super) fn cursor(hit: ArpHit) -> i32 {
    match hit {
        ArpHit::Step(_) | ArpHit::Octaves | ArpHit::Repeats | ArpHit::Steps => CURSOR_NS,
        ArpHit::Low | ArpHit::High | ArpHit::Span => CURSOR_EW,
        _ => CURSOR_POINTER,
    }
}

impl Controller {
    fn arp_lane(&self, id: DeviceId) -> Lane {
        Lane::ALL[self.devices.panel.editors.lane.get(&id).copied().unwrap_or(0).min(Lane::ALL.len() - 1)]
    }

    pub(super) fn arp_card(&self, d: &Device, def: &'static DeviceDef, card: &mut DeviceCard) {
        let (hit, _) = self.hover_of(d.id);
        let mut c = Canvas::default();
        let v = self.values(d, def);
        self.arp_draw(d, def, &v, card.accent, &mut c);
        let knobs: Vec<PanelKnob> = [(ar::GATE, 65.0), (ar::SWING, 150.0), (ar::CHANCE, 235.0)]
            .into_iter()
            .map(|(i, y)| PanelKnob { y: y * Z, ..knob(def, v[i], i, DIAL_X) })
            .collect();
        card.knobs = ModelRc::from(Rc::new(VecModel::from(knobs)));
        let cursor = if let Hit::Arp(h) = hit { cursor(h) } else { 0 };
        card.canvas = c.into_canvas(W, cursor);
    }

    fn arp_draw(&self, d: &Device, def: &'static DeviceDef, v: &[f32], accent: Color, c: &mut Canvas) {
        let hot = |h: ArpHit| self.hover_of(d.id).0 == Hit::Arp(h);
        let on_accent =
            if crate::devices_ui::modulation::is_light(accent) { rgba(0x14, 0x15, 0x18, 1.0) } else { rgba(255, 255, 255, 1.0) };
        let well = rgba(0x18, 0x19, 0x1d, 1.0);
        let int = |i: usize| v[i].round().max(0.0) as usize;
        let text = |i: usize| def.params[i].format(v[i]);

        // Row 1: a caption and a value in one pill.
        let caption = |c: &mut Canvas, x: (f32, f32), row: (f32, f32), name: &str, value: String, at: f32, menu: bool, hit: ArpHit| {
            c.pill(x.0, row.0, x.1, row.1, hot(hit));
            c.text(x.0 + 9.0, row.0, at, row.1, name, ink(0.45), TEXT, 500, 0);
            let col = if menu { ink(0.95) } else { accent };
            c.text(x.0 + at, row.0, x.1 - at - if menu { 18.0 } else { 0.0 }, row.1, value, col, TEXT, 600, 0);
            if menu {
                c.chevron(x.0 + x.1 - 11.0, row.0 + row.1 / 2.0, true, ink(0.6));
            }
        };
        caption(c, PATTERN, ROW1, "Pattern", text(ar::PATTERN), 47.5, true, ArpHit::Pattern);
        for (x, by) in [(PREV, -1), (NEXT, 1)] {
            let (s, y) = (by as f32, ROW1.0 + ROW1.1 / 2.0);
            let col = ink(if hot(ArpHit::PatternBy(by)) { 0.95 } else { 0.5 });
            c.stroke(PathData::default().m(x - 1.75 * s, y - 3.5).l(x + 1.75 * s, y).l(x - 1.75 * s, y + 3.5), col, 1.4);
        }
        caption(c, RATE, ROW1, "Rate", text(ar::RATE), 35.0, true, ArpHit::Rate);
        caption(c, OCTAVES, ROW1, "Octaves", text(ar::OCTAVE_COUNT), 52.0, false, ArpHit::Octaves);
        caption(c, REPEATS, ROW1, "Repeats", text(ar::REPEATS), 52.0, false, ArpHit::Repeats);
        let latch = |c: &mut Canvas, x: (f32, f32), row: (f32, f32), name: &str, on: bool, dim: f32, hit: ArpHit| {
            if on {
                c.fill(PathData::default().rrect(x.0, row.0, x.1, row.1, row.1 / 2.0), alpha(accent, dim));
            } else {
                c.pill(x.0, row.0, x.1, row.1, hot(hit));
            }
            c.text(x.0, row.0, x.1, row.1, name, if on { alpha(on_accent, dim) } else { ink(0.8 * dim) }, TEXT, 600, 1);
        };
        latch(c, LATCH, ROW1, "Latch", v[ar::LATCH] >= 0.5, 1.0, ArpHit::Latch);
        latch(c, RETRIGGER, ROW1, "Retrigger", v[ar::RETRIGGER] >= 0.5, 1.0, ArpHit::Retrigger);

        // The preset, a dot before a loaded one's name.
        let (y, name) = (ROW1.0 + ROW1.1 / 2.0, d.preset.clone().unwrap_or_else(|| "Presets".into()));
        let shade = |on: bool| ink(if on { 0.8 } else { 0.45 });
        let w = crate::text_measure::value_width(&name);
        c.text(PRESET_END - PRESET_W, ROW1.0, PRESET_W, ROW1.1, name, shade(hot(ArpHit::Preset)), 12.0, 600, 2);
        if d.preset.is_some() {
            c.fill(PathData::default().circle((PRESET_END - w - 9.0).max(PRESET_END - PRESET_W), y, 2.0), ink(0.45));
        }
        for (x, by) in [(PRESET_PREV, -1), (PRESET_NEXT, 1)] {
            let s = by as f32;
            c.stroke(
                PathData::default().m(x - 1.75 * s, y - 3.5).l(x + 1.75 * s, y).l(x - 1.75 * s, y + 3.5),
                shade(hot(ArpHit::PresetBy(by))),
                1.4,
            );
        }

        // Row 2 and the footer: choices side by side.
        let tabs =
            |c: &mut Canvas, x: (f32, f32), row: (f32, f32), ends: &[f32], names: &[&str], cur: usize, hit: &dyn Fn(usize) -> ArpHit| {
                c.pill(x.0, row.0, x.1, row.1, false);
                let mut left = x.0;
                for (i, (end, name)) in ends.iter().zip(names).enumerate() {
                    if i == cur {
                        let (w, h) = (end - left - 2.0 * INSET, row.1 - 2.0 * INSET);
                        c.fill(PathData::default().rrect(left + INSET, row.0 + INSET, w, h, h / 2.0), accent);
                    }
                    let col = if i == cur { on_accent } else { ink(if hot(hit(i)) { 0.95 } else { 0.7 }) };
                    c.text(left, row.0, end - left, row.1, *name, col, TEXT, 600, 1);
                    left = *end;
                }
            };
        let lane = self.arp_lane(d.id);
        c.text(X0, ROW2.0, 30.0, ROW2.1, "Lane", ink(0.45), TEXT, 500, 0);
        tabs(c, TABS, ROW2, &TAB_ENDS, &Lane::ALL.map(Lane::name), lane as usize, &ArpHit::Tab);
        caption(c, STEPS, ROW2, "Steps", text(ar::STEPS), 40.0, false, ArpHit::Steps);

        // The lane.
        c.fill(PathData::default().rrect(BOX.0, BOX.1, BOX.2, BOX.3, 5.0), well);
        let (x0, y0, x1, y1) = LANE;
        let label = |c: &mut Canvas, y: f32, t: &str| c.text(BOX.0 + 4.0, y - 8.0, 22.0, 16.0, t, ink(0.55), 10.0, 600, 0);
        match lane {
            Lane::Octave => {
                for o in -2..=2 {
                    let t = if o > 0 { format!("+{o}") } else { o.to_string().replace('-', "\u{2212}") };
                    label(c, octave_y(o as f32), &t);
                }
            }
            Lane::Swing => {
                for (t, y) in [("75", y0 + 1.0), ("50", y0 + (y1 - y0) / 3.0), ("25", y0 + (y1 - y0) * 2.0 / 3.0)] {
                    label(c, y, t);
                }
            }
            _ => {
                label(c, y0 + 1.0, "100");
                label(c, (y0 + y1) / 2.0, "50");
            }
        }
        label(c, TIE_Y.0 + TIE_Y.1 / 2.0, "Tie");
        let steps = int(ar::STEPS).clamp(1, ar::MAX_STEPS);
        let w = (x1 - x0) / steps as f32;
        let mut grid = PathData::default();
        for i in (4..steps).step_by(4) {
            grid = grid.m(x0 + i as f32 * w, BOX.1 + 3.0).l(x0 + i as f32 * w, y1);
        }
        for y in [0.0, 0.5, 1.0].map(|t| y0 + t * (y1 - y0)) {
            grid = grid.m(x0, y).l(x1, y);
        }
        c.stroke(grid, ink(0.05), 1.0);
        let playing = self.arp_readout(d.id).map_or(-1, |(step, _)| step);
        let (mut rest, mut hover, mut now, mut ties) = (PathData::default(), PathData::default(), PathData::default(), PathData::default());
        for i in 0..steps {
            let x = x0 + i as f32 * w + 1.0;
            let bw = (w - 2.0).max(1.5);
            let val = shown(lane, v, i);
            let (y, h) = if lane == Lane::Octave {
                (octave_y(val) - 1.5, 3.0)
            } else {
                let h = (val / top(lane) * (y1 - y0)).max(2.5);
                (y1 - h, h)
            };
            let to = if i as i32 == playing {
                &mut now
            } else if hot(ArpHit::Step(i)) {
                &mut hover
            } else {
                &mut rest
            };
            *to = std::mem::take(to).rrect(x, y, bw, h, 2.5);
            ties = ties.rrect(x, TIE_Y.0, bw, TIE_Y.1, 2.0);
        }
        c.fill(rest, alpha(accent, 0.62));
        c.fill(hover, alpha(accent, 0.8));
        c.fill(now, accent);
        c.fill(ties, ink(0.04));
        // A tied run is one bar with an arrow at its end.
        let mut i = 0;
        while i < steps {
            let from = i;
            while i + 1 < steps && v[ar::tie(i)] >= 0.5 {
                i += 1;
            }
            if i > from {
                let (a, b) = (x0 + from as f32 * w + 1.0, x0 + (i + 1) as f32 * w - 1.0);
                c.fill(PathData::default().rrect(a, TIE_Y.0, b - a, TIE_Y.1, 3.0), alpha(accent, 0.62));
                let y = TIE_Y.0 + TIE_Y.1 / 2.0;
                c.stroke(PathData::default().m(b - 6.0, y - 2.0).l(b - 4.0, y).l(b - 6.0, y + 2.0), ink(0.95), 1.2);
            }
            i += 1;
        }

        // Footer: mode, key, range.
        c.text(X0, FOOT.0, 34.0, FOOT.1, "Mode", ink(0.45), TEXT, 500, 0);
        tabs(c, MODES, FOOT, &MODE_ENDS, ar::MODES, int(ar::MODE), &ArpHit::Mode);
        let sync = v[ar::KEY_SYNC] >= 0.5;
        let dim = if int(ar::MODE) == 0 { 0.4 } else { 1.0 };
        c.text(KEY_NAME, FOOT.0, 24.0, FOOT.1, "Key", ink(0.45 * dim), TEXT, 500, 0);
        latch(c, SYNC, FOOT, "Sync", sync, dim, ArpHit::KeySync);
        let key = ar::scale_key(d, self.project().transport.key);
        let kd = if sync { 0.5 * dim } else { dim };
        c.pill(KEY.0, FOOT.0, KEY.1, FOOT.1, dim == 1.0 && !sync && (hot(ArpHit::Root) || hot(ArpHit::Scale)));
        let name = format!("{} {}", key.root_name(), SCALE_SHORT[key.kind as usize % SCALE_SHORT.len()]);
        c.text(KEY.0 + 9.0, FOOT.0, KEY.1 - 24.0, FOOT.1, name, ink(0.95 * kd), TEXT, 600, 0);
        c.chevron(KEY.0 + KEY.1 - 13.0, FOOT.0 + FOOT.1 / 2.0, true, ink(0.6 * kd));
        self.arp_keys(d, v, accent, on_accent, c);
    }

    fn arp_keys(&self, d: &Device, v: &[f32], accent: Color, on_accent: Color, c: &mut Canvas) {
        let (lo, hi) = (v[ar::LOW].round() as i32, v[ar::HIGH].round() as i32);
        c.fill(PathData::default().rrect(KEYS.0, BAR_Y.0, KEYS.1, BAR_Y.1, 1.5), ink(0.14));
        let (a, b) = (key_x(lo).0.clamp(KEYS.0, KEYS.0 + KEYS.1), key_end(hi).clamp(KEYS.0, KEYS.0 + KEYS.1));
        c.fill(PathData::default().rrect(a, BAR_Y.0, (b - a).max(2.0), BAR_Y.1, 1.5), accent);
        let name = |p: i32| dstudio_core::builtin::note_name(p);
        if b - a > 40.0 {
            c.text(a + 5.0, BAR_Y.0, 30.0, BAR_Y.1, name(lo), on_accent, 10.0, 600, 0);
            c.text(b - 35.0, BAR_Y.0, 30.0, BAR_Y.1, name(hi), on_accent, 10.0, 600, 2);
        }
        let lit = self.arp_readout(d.id).map_or(0, |(_, keys)| keys);
        let w = KEYS.1 / WHITE_KEYS as f32;
        let mut sets: [PathData; 4] = Default::default(); // white, lit white, black, lit black
        for p in FIRST_KEY..=FIRST_KEY + 72 {
            let (x, black) = key_x(p);
            let on = lit >> p & 1 != 0;
            let k = 2 * usize::from(black) + usize::from(on);
            let (kw, kh) = if black { (0.6 * w, 0.6 * KEY_Y.1) } else { (w - 0.8, KEY_Y.1) };
            sets[k] = std::mem::take(&mut sets[k]).rrect(x, KEY_Y.0, kw, kh, 0.8);
        }
        let [white, white_on, black, black_on] = sets;
        c.fill(white, rgba(0x4a, 0x4b, 0x50, 1.0));
        c.fill(white_on, accent);
        // See-through black stays darker than the white keys in the light theme too.
        c.fill(black, rgba(0, 0, 0, 0.7));
        c.fill(black_on, accent);
    }

    /// The step that plays (-1 none) and the keys the pattern runs over, from the engine.
    fn arp_readout(&self, id: DeviceId) -> Option<(i32, u128)> {
        let r = self.devices.panel.canvas.readouts.get(&id).filter(|r| r.len() >= 7)?;
        Some((r[0].round() as i32, key_bits(&r[1..7])))
    }

    pub(super) fn arp_hit(&self, d: &Device, def: &DeviceDef, p: (f32, f32)) -> Hit {
        let v = self.values(d, def);
        let on = |x: (f32, f32), row: (f32, f32)| in_rect(p, x.0, row.0, x.1, row.1);
        let index = |ends: &[f32]| ends.iter().position(|e| p.0 <= *e).unwrap_or(ends.len() - 1);
        for (x, row, hit) in [
            (PATTERN, ROW1, ArpHit::Pattern),
            ((PREV - 7.5, 15.0), ROW1, ArpHit::PatternBy(-1)),
            ((NEXT - 7.5, 15.0), ROW1, ArpHit::PatternBy(1)),
            (RATE, ROW1, ArpHit::Rate),
            (OCTAVES, ROW1, ArpHit::Octaves),
            (REPEATS, ROW1, ArpHit::Repeats),
            (LATCH, ROW1, ArpHit::Latch),
            (RETRIGGER, ROW1, ArpHit::Retrigger),
            ((PRESET_END - 60.0, 62.0), ROW1, ArpHit::Preset),
            ((PRESET_PREV - 7.0, 14.0), ROW1, ArpHit::PresetBy(-1)),
            ((PRESET_NEXT - 7.0, 14.0), ROW1, ArpHit::PresetBy(1)),
            (TABS, ROW2, ArpHit::Tab(index(&TAB_ENDS))),
            (STEPS, ROW2, ArpHit::Steps),
            (MODES, FOOT, ArpHit::Mode(index(&MODE_ENDS))),
        ] {
            if on(x, row) {
                return Hit::Arp(hit);
            }
        }
        // The key belongs to Snap and Climb.
        if v[ar::MODE] >= 0.5 {
            if on(SYNC, FOOT) {
                return Hit::Arp(ArpHit::KeySync);
            }
            if v[ar::KEY_SYNC] < 0.5 && on(KEY, FOOT) {
                return Hit::Arp(if p.0 < KEY.0 + 20.0 { ArpHit::Root } else { ArpHit::Scale });
            }
        }
        let steps = v[ar::STEPS].round().clamp(1.0, ar::MAX_STEPS as f32);
        let step = (((p.0 - LANE.0) / (LANE.2 - LANE.0) * steps).max(0.0) as usize).min(steps as usize - 1);
        if in_rect(p, LANE.0, LANE.1 - 4.0, LANE.2 - LANE.0, LANE.3 - LANE.1 + 5.0) {
            return Hit::Arp(ArpHit::Step(step));
        }
        if in_rect(p, LANE.0, TIE_Y.0 - 2.0, LANE.2 - LANE.0, TIE_Y.1 + 4.0) {
            return Hit::Arp(ArpHit::Tie(step));
        }
        if in_rect(p, KEYS.0 - 4.0, BAR_Y.0 - 2.0, KEYS.1 + 8.0, BAR_Y.1 + 3.0) {
            let (a, b) = (key_x(v[ar::LOW].round() as i32).0, key_end(v[ar::HIGH].round() as i32));
            return match p.0 {
                x if (x - a).abs() <= 6.0 && (x - a).abs() <= (x - b).abs() => Hit::Arp(ArpHit::Low),
                x if (x - b).abs() <= 6.0 => Hit::Arp(ArpHit::High),
                x if x > a && x < b => Hit::Arp(ArpHit::Span),
                _ => Hit::None,
            };
        }
        Hit::None
    }

    pub(super) fn arp_event(&mut self, device: DeviceId, def: &'static DeviceDef, e: CanvasEvent, hit: Hit) {
        let Some((d, _)) = self.panel_def(device) else { return };
        let v = self.values(d, def);
        let Hit::Arp(h) = hit else { return };
        let p = e.pt();
        let flip = |i: usize| i32::from(v[i] < 0.5);
        let dir = if e.wheel > 0.0 { 1 } else { -1 };
        let number = match h {
            ArpHit::Octaves => Some(ar::OCTAVE_COUNT),
            ArpHit::Repeats => Some(ar::REPEATS),
            ArpHit::Steps => Some(ar::STEPS),
            _ => None,
        };
        match (e.kind, h) {
            (DOWN, ArpHit::Pattern) => self.editor_menu(device, def, MENU_CHOICE + ar::PATTERN as i32, e.wx, e.wy),
            (DOWN, ArpHit::PatternBy(by)) => {
                let n = ar::PATTERNS.len() as i32;
                self.panel_choice(device, ar::PATTERN as i32, (v[ar::PATTERN].round() as i32 + by).rem_euclid(n));
            }
            (DOWN, ArpHit::Preset) => self.panel_menu(device, -2, e.wx, e.wy),
            (DOWN, ArpHit::PresetBy(by)) => self.panel_preset_step(device, by),
            (DOWN, ArpHit::Rate) => self.begin_param(device, ar::RATE, hit, p, e, Some(MENU_CHOICE + ar::RATE as i32)),
            (DOWN, ArpHit::Octaves | ArpHit::Repeats | ArpHit::Steps) => {
                if let Some(i) = number {
                    self.begin_param(device, i, hit, p, e, None);
                }
            }
            (DOWN, ArpHit::Latch) => self.panel_choice(device, ar::LATCH as i32, flip(ar::LATCH)),
            (DOWN, ArpHit::Retrigger) => self.panel_choice(device, ar::RETRIGGER as i32, flip(ar::RETRIGGER)),
            (DOWN, ArpHit::Tab(l)) => {
                self.devices.panel.editors.lane.insert(device, l);
                self.ui_dirty = true;
            }
            (DOWN, ArpHit::Mode(m)) => self.panel_choice(device, ar::MODE as i32, m as i32),
            (DOWN, ArpHit::KeySync) => self.panel_choice(device, ar::KEY_SYNC as i32, flip(ar::KEY_SYNC)),
            (DOWN, ArpHit::Root) => self.editor_menu(device, def, MENU_CHOICE + ar::ROOT as i32, e.wx, e.wy),
            (DOWN, ArpHit::Scale) => self.editor_menu(device, def, MENU_CHOICE + ar::SCALE as i32, e.wx, e.wy),
            (DOWN, ArpHit::Step(_) | ArpHit::Tie(_) | ArpHit::Low | ArpHit::High | ArpHit::Span) => {
                let start = match h {
                    ArpHit::Tie(i) => flip(ar::tie(i)) as f32,
                    _ => pitch_at(p.0) as f32,
                };
                self.devices.panel.editors.gesture = Some(Gesture::Arp { device, hit: h, start, from: v });
                self.arp_drag(device, def, p);
            }
            (DOUBLE, ArpHit::Step(i)) => {
                let index = self.arp_lane(device).param(i);
                self.panel_reset(device, index as i32);
            }
            (DOUBLE, _) if number.is_some() => self.panel_reset(device, number.unwrap_or(0) as i32),
            (WHEEL, _) if number.is_some() => self.panel_step(device, number.unwrap_or(0) as i32, dir, false),
            (WHEEL, ArpHit::Pattern) => self.panel_step(device, ar::PATTERN as i32, -dir, false),
            (WHEEL, ArpHit::Rate) => self.panel_step(device, ar::RATE as i32, dir, false),
            _ => {}
        }
    }

    /// A drag over the steps, the ties or the range bar; the release commits it.
    pub(super) fn arp_drag(&mut self, device: DeviceId, def: &'static DeviceDef, p: (f32, f32)) {
        let Some(Gesture::Arp { hit, start, from, .. }) = self.devices.panel.editors.gesture.clone() else { return };
        let Some((d, _)) = self.panel_def(device) else { return };
        let v = self.values(d, def);
        let steps = (v[ar::STEPS].round() as usize).clamp(1, ar::MAX_STEPS);
        let step = |x: f32| (((x - LANE.0) / (LANE.2 - LANE.0) * steps as f32).max(0.0) as usize).min(steps - 1);
        let mut writes = Vec::new();
        let mut next = hit;
        match hit {
            ArpHit::Step(last) => {
                let (lane, to) = (self.arp_lane(device), step(p.0));
                let mut v = v;
                // Every step crossed since the last event gets the value under the pointer.
                for i in last.min(to)..=last.max(to) {
                    if i == last && to != last {
                        continue;
                    }
                    for (k, x) in drawn(lane, &v, i, value_at(lane, p.1)) {
                        v[k] = x;
                        writes.push((k, x));
                    }
                }
                next = ArpHit::Step(to);
            }
            ArpHit::Tie(last) => {
                let to = step(p.0);
                writes.extend((last.min(to)..=last.max(to)).filter(|i| i + 1 < steps).map(|i| (ar::tie(i), start)));
                next = ArpHit::Tie(to);
            }
            ArpHit::Low => writes.push((ar::LOW, (pitch_at(p.0) as f32).min(from[ar::HIGH] - 11.0))),
            ArpHit::High => writes.push((ar::HIGH, (pitch_at(p.0) as f32).max(from[ar::LOW] + 11.0))),
            ArpHit::Span => {
                // The whole range moves by octaves, inside the keyboard.
                let by = ((pitch_at(p.0) as f32 - start) / 12.0).round() * 12.0;
                let (lo, hi) = (from[ar::LOW], from[ar::HIGH]);
                let (least, most) = (FIRST_KEY as f32, FIRST_KEY as f32 + 72.0);
                if lo + by >= least && hi + by <= most {
                    writes.extend([(ar::LOW, lo + by), (ar::HIGH, hi + by)]);
                }
            }
            _ => {}
        }
        for (i, x) in writes {
            self.live_set(device, def, i, x);
        }
        self.devices.panel.editors.gesture = Some(Gesture::Arp { device, hit: next, start, from });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_drawn_above_its_dial_raises_it_and_leaves_the_others() {
        let mut v = vec![0.0; ar::tie(31) + 1];
        v[ar::GATE] = 80.0;
        for i in 0..32 {
            v[Lane::Gate.param(i)] = 50.0;
        }
        for (k, x) in drawn(Lane::Gate, &v.clone(), 3, 100.0) {
            v[k] = x;
        }
        assert_eq!((v[ar::GATE], shown(Lane::Gate, &v, 3)), (100.0, 100.0));
        assert!((0..32).filter(|i| *i != 3).all(|i| (shown(Lane::Gate, &v, i) - 40.0).abs() < 1e-3));
        // Below the dial only the step itself changes.
        assert_eq!(drawn(Lane::Gate, &v, 5, 25.0), [(Lane::Gate.param(5), 25.0)]);
        assert_eq!(drawn(Lane::Velocity, &v, 5, 25.0), [(Lane::Velocity.param(5), 25.0)]);
    }

    #[test]
    fn the_keyboard_finds_its_keys() {
        for p in [36, 48, 60, 65, 96, 108] {
            assert_eq!(pitch_at(key_x(p).0 + 1.0), p);
        }
        assert!((key_end(108) - (KEYS.0 + KEYS.1)).abs() < 0.01);
    }
}
