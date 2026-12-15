//! Modulation facts: the routes and mappings in use, what they move, and the rings they draw on the dials.

use super::layout::Ctx;
use super::{MACRO_COLOR, PAGES, SOURCE_COLORS, ix, page, pdef};
use dstudio_core::builtin::synth_v2 as sv;

/// Routes in use: (slot 1..=32, source, target, amount, on).
pub fn routes(v: &[f32]) -> Vec<(usize, usize, usize, f32, bool)> {
    (1..=sv::MOD_SLOTS)
        .filter_map(|n| {
            let b = ix("mod1_source") + 4 * (n - 1);
            let (s, t) = (v[b].round() as usize, v[b + 1].round() as usize);
            (s != 0 || t != 0).then_some((n, s, t, v[b + 2], v[b + 3] >= 0.5))
        })
        .collect()
}

pub(super) fn fx_types(v: &[f32]) -> [usize; 4] {
    let t = |s: usize| v[ix(&sv::fx_param(s, "type"))].round() as usize;
    [t(1), t(2), t(3), t(4)]
}

/// Parameter a target index moves, if it has a knob.
pub fn target_index(t: usize, fx: [usize; 4]) -> Option<usize> {
    if let Some(id) = sv::target_param(t) {
        return Some(ix(id));
    }
    match t {
        22..=25 => Some(ix(&sv::fx_param(t - 21, "mix"))),
        26..=29 => Some(ix(&sv::fx_param(t - 25, sv::fx_amount_param(fx[t - 26])))),
        _ => None,
    }
}

/// Modulation target of a parameter index.
pub(super) fn target_for(i: usize, fx: [usize; 4]) -> Option<usize> {
    sv::target_of(pdef(i).id, fx)
}

/// Macro mappings in use: (slot 1..=16, macro 1..=8, target index, from, to).
pub fn mappings(v: &[f32]) -> Vec<(usize, usize, usize, f32, f32)> {
    (1..=sv::MAP_SLOTS)
        .filter_map(|n| {
            let b = ix("map1_macro") + 4 * (n - 1);
            let m = v[b].round() as usize;
            let late = v[ix("map1_late_param") + n - 1].round() as usize;
            let t = sv::map_target(v[b + 1].round() as usize, late)?;
            (m > 0).then_some((n, m, t, v[b + 2], v[b + 3]))
        })
        .collect()
}

/// One ring around a dial: a modulator's colour, the normalized span it
/// sweeps and where it holds the parameter now (live, else the knob's value).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Ring {
    pub(super) color: u32,
    pub(super) lo: f32,
    pub(super) hi: f32,
    pub(super) at: f32,
}

/// Live modulation the dials draw: summed per target and each source's value
/// (engine readouts; empty at rest).
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct LiveMod<'a> {
    pub(super) mods: &'a [f32],
    pub(super) srcs: &'a [f32],
}

/// Normalized offset of x (amount x source) on target t for parameter i at plain
/// value v: octaves on log targets, the plain range otherwise.
fn mod_offset(v: f32, i: usize, t: usize, x: f32) -> f32 {
    let p = pdef(i);
    let depth = sv::TARGET_DEPTH[t];
    if depth == 1.0 || p.min <= 0.0 {
        let span = if depth == 1.0 { 1.0 } else { depth / (p.max - p.min) };
        x * span
    } else {
        p.to_normalized((v * 2f32.powf(x * depth)).clamp(p.min, p.max)) - p.to_normalized(v)
    }
}

/// The rings of parameter i: one per source (its routes
/// to i summed), in source order, then its macro; at most three.
pub(super) fn mod_rings(v: &[f32], i: usize, c: &Ctx) -> Vec<Ring> {
    let base = pdef(i).to_normalized(v[i]);
    let mut by_source: Vec<(usize, usize, f32)> = Vec::new();
    for &(_, s, t, a, on) in &c.routes {
        if !on || s == 0 || target_index(t, c.fx) != Some(i) {
            continue;
        }
        match by_source.iter_mut().find(|e| e.0 == s) {
            Some(e) => e.2 += a,
            None => by_source.push((s, t, a)),
        }
    }
    by_source.sort_by_key(|e| e.0);
    let mut out: Vec<Ring> = by_source
        .iter()
        .map(|&(s, t, a)| {
            let off = |x: f32| mod_offset(v[i], i, t, x);
            let (d0, d1) = if sv::bipolar_source(s) { (off(-a.abs()), off(a.abs())) } else { (0.0, off(a)) };
            let at = c.live.srcs.get(s - 1).map_or(base, |&x| base + off(a * x));
            Ring {
                color: SOURCE_COLORS[s.min(9)],
                lo: (base + d0.min(d1)).clamp(0.0, 1.0),
                hi: (base + d0.max(d1)).clamp(0.0, 1.0),
                at: at.clamp(0.0, 1.0),
            }
        })
        .collect();
    for &(_, m, t, from, to) in &c.maps {
        if t == i {
            let held = v[ix("macro1") + m - 1].clamp(0.0, 1.0);
            out.push(Ring { color: MACRO_COLOR, lo: from.min(to), hi: from.max(to), at: from + (to - from) * held });
        }
    }
    out.truncate(sv::MAX_SOURCES_PER_TARGET);
    out
}

/// The span the routes to parameter i sweep together and, while the engine
/// reports modulation, where they hold it now (the band and dot on the
/// dial's own ring).
pub(super) fn mod_band(v: &[f32], i: usize, c: &Ctx) -> Option<(f32, f32, Option<f32>)> {
    let base = pdef(i).to_normalized(v[i]);
    let (mut up, mut down, mut target) = (0.0f32, 0.0f32, None);
    for &(_, s, t, a, on) in &c.routes {
        if !on || s == 0 || target_index(t, c.fx) != Some(i) {
            continue;
        }
        target = Some(t);
        if sv::bipolar_source(s) {
            up += mod_offset(v[i], i, t, a.abs());
            down -= mod_offset(v[i], i, t, -a.abs());
        } else if a > 0.0 {
            up += mod_offset(v[i], i, t, a);
        } else {
            down -= mod_offset(v[i], i, t, a);
        }
    }
    let t = target?;
    let depth = sv::TARGET_DEPTH[t];
    let now = c.live.mods.get(t).filter(|_| depth != 0.0).map(|&m| (base + mod_offset(v[i], i, t, m / depth)).clamp(0.0, 1.0));
    Some(((base - down).clamp(0.0, 1.0), (base + up).clamp(0.0, 1.0), now))
}

/// Arc around a dial (knob-local coordinates, centre (30, 19)) from lo to hi
/// at radius r; empty when the span is.
pub(super) fn knob_arc(lo: f32, hi: f32, r: f32) -> String {
    if hi - lo < 0.002 {
        return String::new();
    }
    let pt = |n: f32| {
        let a = (-135.0 + 270.0 * n).to_radians();
        (30.0 + r * a.sin(), 19.0 - r * a.cos())
    };
    let (p0, p1) = (pt(lo), pt(hi));
    let large = (hi - lo) * 270.0 > 180.0;
    format!("M{:.2} {:.2} A{r} {r} 0 {} 1 {:.2} {:.2}", p0.0, p0.1, large as u8, p1.0, p1.1)
}

/// Page a parameter is shown on (mapping groups, "show" menu rows).
pub(super) fn page_of(id: &str) -> usize {
    if id.starts_with("osc") || id == "cross_fm" {
        page::OSC
    } else if id.starts_with("sub_") || id.starts_with("noise_") {
        page::SUB_NOISE
    } else if ["filter_type", "cutoff", "resonance", "filter_drive", "high_pass", "key_track", "filter_env", "filter_velocity"]
        .contains(&id)
    {
        page::FILTER
    } else if id.starts_with("amp_") || id.starts_with("env2_") || id == "volume" {
        page::ENV
    } else if id.starts_with("lfo") {
        page::LFO
    } else if id.starts_with("fx") {
        page::EFFECTS
    } else if id.starts_with("macro") || id.starts_with("map") {
        page::MACROS
    } else if id.starts_with("mod") && id != "mod_wheel" {
        page::MODULATION
    } else {
        page::VOICE
    }
}

/// Mapping list group of a parameter: the effect slot for FX settings, else its page.
pub(super) fn group_of(id: &str) -> String {
    match page_of(id) {
        page::EFFECTS => format!("Effect {}", &id[2..3]),
        page::SUB_NOISE => {
            if id.starts_with("sub") {
                "Sub".into()
            } else {
                "Noise".into()
            }
        }
        page::ENV => {
            if id.starts_with("env2") {
                "Env 2".into()
            } else {
                "Amp Envelope".into()
            }
        }
        p => PAGES[p].trim_end_matches('s').to_string(),
    }
}

/// Target menu groups (MOD_TARGETS indices).
pub(super) const TARGET_GROUPS: [(&str, &[usize]); 7] = [
    ("Pitch", &[1, 2, 3]),
    ("Oscillators", &[4, 5, 6, 7, 8, 9, 10]),
    ("Filter", &[11, 12, 13, 14]),
    ("Amp", &[15, 16]),
    ("Voice", &[17]),
    ("LFOs", &[18, 19, 20, 21]),
    ("Effects", &[22, 23, 24, 25, 26, 27, 28, 29]),
];

/// Default amount of a new route by target.
pub(super) fn default_amount(t: usize) -> f32 {
    match t {
        1..=3 => 0.0125,
        11 | 14 | 18 | 19 => 0.25,
        _ => 0.3,
    }
}

/// Macro name list groups (indices into the name choices; 0 is "Macro n").
pub(super) const NAME_GROUPS: [(&str, &[&str]); 5] = [
    ("Tone", &["Brightness", "Tone", "Color", "Air", "Edge", "Focus", "Warmth", "Body"]),
    ("Character", &["Bite", "Grit", "Drive", "Dirt", "Fizz", "Growl", "Squelch", "Character", "Texture", "Thickness", "Tension"]),
    ("Motion", &["Movement", "Wobble", "Sweep", "Motion", "Speed", "Vibrato", "Detune", "Glide", "Pitch"]),
    ("Space", &["Width", "Space", "Spread", "Shimmer", "Depth", "Wet", "Bloom"]),
    ("Envelope", &["Swell", "Punch", "Attack", "Release", "Decay"]),
];
