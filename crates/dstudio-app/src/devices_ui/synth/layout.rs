//! Page layout: where each page's knobs, faders, pills and pictures sit on the card.

use super::effect_pictures::fx_has_curve;
use super::modulation::{LiveMod, group_of, knob_arc, mod_band, mod_rings, page_of, target_index};
use super::{
    DISP_H, DISP_W, FADER_DX, FADER_Y, FX_CURVE_W, FX_GAP, FX_WAVE_W, HEAD_Y, KNOB_Y, M1, M2, MACRO_COLOR, PIC_Y, SPLIT, WIDE_W, col4,
    col5, disp, ix, page, pdef, rgb,
};
use crate::{
    SynthArc, SynthFaderItem, SynthKnobItem, SynthLatchItem, SynthMapRow, SynthPillItem, SynthRouteRow, SynthScopeItem, SynthSegItem,
    SynthTextItem,
};
use dstudio_core::builtin::ParamDef;
use dstudio_core::builtin::synth_v2 as sv;
use slint::{Color, ModelRc, VecModel};

/// Everything one page shows (card coordinates).
#[derive(Default)]
pub(super) struct Page {
    pub(super) knobs: Vec<SynthKnobItem>,
    pub(super) faders: Vec<SynthFaderItem>,
    pub(super) pills: Vec<SynthPillItem>,
    pub(super) texts: Vec<SynthTextItem>,
    pub(super) segs: Vec<SynthSegItem>,
    pub(super) scopes: Vec<SynthScopeItem>,
    pub(super) latches: Vec<SynthLatchItem>,
    pub(super) routes: Vec<SynthRouteRow>,
    pub(super) maps: Vec<SynthMapRow>,
    pub(super) split: f32,
    pub(super) add_y: f32,
    pub(super) add_show: bool,
}

/// Values and modulation facts a page is built from.
pub(super) struct Ctx<'a> {
    pub(super) v: &'a [f32],
    pub(super) routes: Vec<(usize, usize, usize, f32, bool)>,
    pub(super) maps: Vec<(usize, usize, usize, f32, f32)>,
    pub(super) fx: [usize; 4],
    pub(super) accent: Color,
    pub(super) lit: usize,
    pub(super) live: LiveMod<'a>,
}

/// Radius of a dial's own ring centre line (32 pt ring, 1.76 pt stroke) and the
/// step out to each modulation ring (1.7 strokes), at the card's 776.5 / 920 scale.
const RING_R: f32 = 12.76;
const RING_STEP: f32 = 2.525;

/// Pill menu actions (ui/synth.slint Studio.synth-pill).
pub mod act {
    pub const CHOICE: i32 = 0;
    pub const PRESETS: i32 = 1;
    pub const TARGETS: i32 = 2;
    pub const TIMEBASE: i32 = 3;
    pub const MACRO_NAME: i32 = 4;
    pub const ADD_MAPPING: i32 = 5;
    pub const ROUTE_SOURCE: i32 = 6;
    pub const ROUTE_TARGET: i32 = 7;
    pub const ADD_ROUTE: i32 = 8;
    pub const FX_TAB: i32 = 9;
    pub const TOGGLE: i32 = 10;
}

/// Text styles (ui/synth.slint): module title, header caption.
const TITLE: i32 = 0;
const CAPTION: i32 = 1;

impl Page {
    fn knob_at(&mut self, c: &Ctx, i: usize, x: f32, y: f32, label: &str, accent: Color) {
        let rings = mod_rings(c.v, i, c);
        // Per ring (the ringed "xs" dial): the groove, the reach at 30 %, and a fill from
        // the dial's origin to where the source holds it now. Rings sit 1.7 strokes apart.
        let origin: f32 = if pdef(i).is_bipolar() { 0.5 } else { 0.0 };
        let arcs: Vec<SynthArc> = rings
            .iter()
            .enumerate()
            .flat_map(|(k, r)| {
                let radius = RING_R + RING_STEP * (k + 1) as f32;
                let col = rgb(r.color);
                [
                    SynthArc { d: knob_arc(0.0, 1.0, radius).into(), c: Color::from_argb_u8(0x0d, 0xff, 0xff, 0xff) },
                    SynthArc { d: knob_arc(r.lo, r.hi, radius).into(), c: col.with_alpha(0.3) },
                    SynthArc { d: knob_arc(origin.min(r.at), origin.max(r.at), radius).into(), c: col },
                ]
            })
            .collect();
        let dots: Vec<Color> = rings.iter().map(|r| rgb(r.color)).collect();
        let band = mod_band(c.v, i, c);
        let lit = c.lit > 0 && c.routes.iter().any(|&(_, s, t, _, _)| s == c.lit && target_index(t, c.fx) == Some(i));
        self.knobs.push(SynthKnobItem {
            idx: i as i32,
            x,
            y,
            label: label.into(),
            accent,
            dim: false,
            lit,
            arcs: ModelRc::new(VecModel::from(arcs)),
            dots: ModelRc::new(VecModel::from(dots)),
            band_on: band.is_some_and(|b| b.1 - b.0 > 0.002),
            band_lo: band.map_or(0.0, |b| b.0),
            band_hi: band.map_or(0.0, |b| b.1),
            dot_on: band.is_some_and(|b| b.2.is_some()),
            dot: band.and_then(|b| b.2).unwrap_or(0.0),
        });
    }

    fn knob(&mut self, c: &Ctx, id: &str, x: f32, label: &str) {
        self.knob_at(c, ix(id), x, KNOB_Y, label, c.accent);
    }

    fn fader(&mut self, id: &str, x: f32, label: &str) {
        self.faders.push(SynthFaderItem { idx: ix(id) as i32, x, y: FADER_Y, label: label.into() });
    }

    fn pill(&mut self, x: f32, y: f32, w: f32, label: &str, value: impl Into<String>, action: i32, arg: usize) {
        self.pills.push(SynthPillItem {
            x,
            y,
            w,
            label: label.into(),
            value: value.into().into(),
            action,
            arg: arg as i32,
            ring: -1,
            ring_idx: 0,
            outline: false,
            chevron: true,
        });
    }

    fn choice(&mut self, c: &Ctx, id: &str, x: f32, w: f32, label: &str) {
        let i = ix(id);
        self.pill(x, HEAD_Y, w, label, pdef(i).format(c.v[i]), act::CHOICE, i);
    }

    fn text(&mut self, x: f32, y: f32, text: &str, style: i32) {
        self.texts.push(SynthTextItem { x, y, w: 200.0, text: text.into(), style, align: 0 });
    }

    fn seg(&mut self, c: &Ctx, id: &str, x: f32, w: f32) {
        let i = ix(id);
        let p = pdef(i);
        let options: Vec<slint::SharedString> = p.choices.iter().map(|s| (*s).into()).collect();
        self.segs.push(SynthSegItem {
            idx: i as i32,
            x,
            y: HEAD_Y,
            w,
            options: ModelRc::new(VecModel::from(options)),
            sel: (c.v[i] - p.min).round() as i32,
            first: p.min as i32,
        });
    }

    fn scope(&mut self, slot: usize, x: f32, w: f32, grid: i32, zero: bool) {
        self.scopes.push(SynthScopeItem { slot: slot as i32, x, y: PIC_Y, w, h: DISP_H, grid, hgrid: 1, zero });
    }

    fn latch(&mut self, c: &Ctx, id: &str, x: f32, label: &str) {
        let i = ix(id);
        self.latches.push(SynthLatchItem { idx: i as i32, x, y: KNOB_Y, label: label.into(), on: c.v[i] >= 0.5 });
    }

    /// "Targets n" pill of a modulation source.
    fn targets(&mut self, c: &Ctx, x: f32, w: f32, src: usize) {
        let n = c.routes.iter().filter(|r| r.1 == src && r.2 != 0).count();
        self.pill(x, HEAD_Y, w, "", format!("Targets {n}"), act::TARGETS, src);
    }

    /// Free / Sync pill of a sync parameter.
    fn timebase(&mut self, c: &Ctx, sync: usize, x: f32) {
        self.pill(x, HEAD_Y, 44.7, "", if c.v[sync] >= 0.5 { "Sync" } else { "Free" }, act::TIMEBASE, sync);
    }
}

/// Approximate caption width (8.25 pt semibold) for the effect header row.
fn caption_w(text: &str) -> f32 {
    text.chars().count() as f32 * 5.0 + 2.0
}

/// Mapping row texts: the target's value at a normalized position.
fn value_at(i: usize, n: f32) -> String {
    let p = pdef(i);
    p.format(p.from_normalized(n))
}

pub(super) fn layout(c: &Ctx, page_ix: usize, fx_slot: usize, macro_sel: usize) -> Page {
    let mut g = Page::default();
    let v = c.v;
    match page_ix {
        page::OSC => {
            g.split = SPLIT;
            for k in 0..2 {
                let m = [M1, M2][k];
                let n = k + 1;
                let id = |s: &str| format!("osc{n}_{s}");
                g.choice(c, &id("wave"), m, 80.0, &format!("Osc {n}"));
                g.text(m + 93.7, HEAD_Y, "Octave", CAPTION);
                g.choice(c, &id("octave"), m + 131.7, 36.5, "");
                g.text(m + 181.5, HEAD_Y, "Semitones", CAPTION);
                g.choice(c, &id("semi"), m + 232.7, 49.0, "");
                g.scope(disp::OSC1 + k, m, DISP_W, 4, true);
                g.fader(&id("level"), m + FADER_DX, "Level");
                g.knob(c, &id("shape"), col4(m, 0), "Shape");
                g.knob(c, &id("fine"), col4(m, 1), "Fine");
                if k == 0 {
                    g.knob(c, "cross_fm", col4(m, 2), "Cross FM");
                }
            }
        }
        page::SUB_NOISE => {
            g.split = SPLIT;
            g.text(M1, HEAD_Y, "Sub", TITLE);
            g.text(M1 + 32.1, HEAD_Y, "Wave", CAPTION);
            g.seg(c, "sub_waveform", M1 + 63.3, 178.0);
            g.scope(disp::SUB, M1, DISP_W, 4, false);
            g.fader("sub_level", M1 + FADER_DX, "Level");
            g.knob(c, "sub_tune", col4(M1, 0), "Tune");
            g.knob(c, "sub_shape", col4(M1, 1), "Shape");
            g.text(M2, HEAD_Y, "Noise", TITLE);
            g.text(M2 + 39.6, HEAD_Y, "Type", CAPTION);
            g.choice(c, "noise_type", M2 + 68.0, 56.0, "");
            g.scope(disp::NOISE, M2, DISP_W, 1, false);
            g.fader("noise_level", M2 + FADER_DX, "Level");
            g.knob(c, "noise_color", col4(M2, 0), "Color");
            g.knob(c, "noise_width", col4(M2, 1), "Width");
        }
        page::FILTER => {
            g.split = SPLIT;
            g.choice(c, "filter_type", M1, 98.0, "Filter");
            g.scope(disp::FILTER, M1, WIDE_W, 1, false);
            for (k, (id, l)) in [("cutoff", "Cutoff"), ("resonance", "Resonance"), ("filter_drive", "Drive"), ("high_pass", "High-pass")]
                .into_iter()
                .enumerate()
            {
                g.knob(c, id, col4(M1, k), l);
            }
            g.text(M2, HEAD_Y, "Filter Mods", TITLE);
            g.scope(disp::FILTER_MOD, M2, WIDE_W, 1, false);
            for (k, (id, l)) in
                [("filter_env", "Amount"), ("env2_attack", "Attack"), ("key_track", "Key Track"), ("filter_velocity", "Velocity")]
                    .into_iter()
                    .enumerate()
            {
                g.knob(c, id, col4(M2, k), l);
            }
        }
        page::ENV => {
            g.split = SPLIT;
            g.text(M1, HEAD_Y, "Amp Envelope", TITLE);
            g.scope(disp::AMP_ENV, M1, DISP_W, 1, false);
            g.fader("volume", M1 + FADER_DX, "Volume");
            for (k, (id, l)) in [
                ("amp_attack", "Attack"),
                ("amp_decay", "Decay"),
                ("amp_sustain", "Sustain"),
                ("amp_release", "Release"),
                ("amp_velocity", "Velocity"),
            ]
            .into_iter()
            .enumerate()
            {
                g.knob(c, id, col5(M1, k), l);
            }
            g.text(M2, HEAD_Y, "Env 2", TITLE);
            g.targets(c, M2 + 38.8, 60.8, sv::source::ENV2);
            g.scope(disp::ENV2, M2, WIDE_W, 1, false);
            for (k, (id, l)) in
                [("env2_attack", "Attack"), ("env2_decay", "Decay"), ("env2_sustain", "Sustain"), ("env2_release", "Release")]
                    .into_iter()
                    .enumerate()
            {
                g.knob(c, id, col5(M2, k), l);
            }
        }
        page::LFO => {
            g.split = SPLIT;
            for k in 1..=2 {
                let m = [M1, M2][k - 1];
                let id = |s: &str| format!("lfo{k}_{s}");
                g.choice(c, &id("shape"), m, 113.0, &format!("LFO {k}"));
                g.targets(c, m + 126.7, 59.0, if k == 1 { sv::source::LFO1 } else { sv::source::LFO2 });
                g.text(m + 201.7, HEAD_Y, "Timebase", CAPTION);
                g.timebase(c, ix(&id("sync")), m + 250.7);
                g.scope(if k == 1 { disp::LFO1 } else { disp::LFO2 }, m, WIDE_W, 1, false);
                let synced = v[ix(&id("sync"))] >= 0.5;
                g.knob(c, &id(if synced { "note" } else { "rate" }), col4(m, 0), if synced { "Note" } else { "Rate" });
                g.knob(c, &id("depth"), col4(m, 1), "Depth");
                g.knob(c, &id("fade"), col4(m, 2), "Fade In");
                g.latch(c, &id("retrigger"), col4(m, 3), "Retrigger");
            }
        }
        page::MODULATION => {
            let rs = &c.routes;
            for (row, &(n, s, t, a, on)) in rs.iter().enumerate() {
                let b = ix("mod1_source") + 4 * (n - 1);
                g.routes.push(SynthRouteRow {
                    slot: n as i32,
                    y: 2.5 + row as f32 * 20.25,
                    on,
                    on_idx: (b + 3) as i32,
                    source: s as i32,
                    source_text: sv::MOD_SOURCES[s.min(9)].into(),
                    target_text: sv::MOD_TARGETS[t.min(29)].into(),
                    amount: a,
                    amount_idx: (b + 2) as i32,
                    text: pdef(b + 2).format(a).into(),
                });
            }
            g.add_y = 2.5 + rs.len() as f32 * 20.25 + 5.8;
            g.add_show = rs.len() < sv::MOD_SLOTS;
        }
        page::MACROS => {
            g.split = SPLIT;
            g.text(M1, HEAD_Y, "Macros", TITLE);
            for m in 0..sv::MACROS {
                let i = ix(&format!("macro{}", m + 1));
                let name = pdef(i + sv::MACROS).format(v[i + sv::MACROS]);
                g.knob_at(c, i, 151.5 + 75.5 * (m % 4) as f32, 102.5 + 81.0 * (m / 4) as f32, &name, rgb(MACRO_COLOR));
            }
            let name_ix = ix("macro1_name") + macro_sel;
            g.text(M2, HEAD_Y, &pdef(name_ix).format(v[name_ix]), TITLE);
            let mut rows: Vec<(String, usize, usize, f32, f32)> =
                c.maps.iter().filter(|m| m.1 == macro_sel + 1).map(|&(n, _, t, f, to)| (group_of(pdef(t).id), n, t, f, to)).collect();
            rows.sort_by_key(|r| (page_of(pdef(r.2).id), r.0.clone(), r.2));
            let mut y = 0.4;
            let mut last = String::new();
            for (group, n, t, from, to) in rows {
                if group != last {
                    g.maps.push(SynthMapRow {
                        heading: true,
                        slot: 0,
                        y,
                        label: group.clone().into(),
                        from: 0.0,
                        to: 0.0,
                        from_idx: 0,
                        to_idx: 0,
                        from_text: "".into(),
                        to_text: "".into(),
                    });
                    y += 16.6;
                    last = group;
                }
                let b = ix("map1_macro") + 4 * (n - 1);
                g.maps.push(SynthMapRow {
                    heading: false,
                    slot: n as i32,
                    y,
                    label: short_name(pdef(t)).into(),
                    from,
                    to,
                    from_idx: (b + 2) as i32,
                    to_idx: (b + 3) as i32,
                    from_text: value_at(t, from).into(),
                    to_text: value_at(t, to).into(),
                });
                y += 23.6;
            }
            g.add_y = y;
            g.add_show = c.maps.len() < sv::MAP_SLOTS;
        }
        page::VOICE => {
            g.split = SPLIT;
            g.text(M1, HEAD_Y, "Voices", CAPTION);
            g.seg(c, "voice_mode", M1 + 35.5, 119.2);
            g.text(M1 + 167.7, HEAD_Y, "Priority", CAPTION);
            g.choice(c, "note_priority", M1 + 205.7, 43.0, "");
            g.scope(disp::GLIDE, M1, WIDE_W, 1, false);
            for (k, (id, l)) in
                [("glide", "Glide"), ("bend_range", "Bend"), ("drift", "Drift"), ("mod_wheel", "Mod Wheel")].into_iter().enumerate()
            {
                g.knob(c, id, col4(M1, k), l);
            }
            g.text(M2, HEAD_Y, "Unison", CAPTION);
            g.seg(c, "unison_voices", M2 + 36.0, 151.0);
            g.scope(disp::UNISON, M2, WIDE_W, 1, false);
            let single = v[ix("unison_voices")] < 0.5;
            for (k, (id, l)) in [("unison_detune", "Detune"), ("unison_spread", "Spread")].into_iter().enumerate() {
                g.knob(c, id, col4(M2, k), l);
                if let Some(last) = g.knobs.last_mut() {
                    last.dim = single;
                }
            }
        }
        _ => fx_layout(&mut g, c, fx_slot),
    }
    g
}

/// Name of a parameter inside its module: the effect prefix and slot dropped
/// ("FX 1 Tape Drive" -> "Tape Drive"), otherwise the full name.
pub(super) fn short_name(p: &ParamDef) -> String {
    p.name.strip_prefix("FX ").and_then(|r| r.get(2..)).map(str::to_string).unwrap_or_else(|| p.name.to_string())
}

/// Effects page: four slot tabs, the type's header controls, pictures, mix and dials.
fn fx_layout(g: &mut Page, c: &Ctx, slot: usize) {
    let v = c.v;
    let s = slot.clamp(1, 4);
    let f = |name: &str| ix(&sv::fx_param(s, name));
    for j in 1..=4 {
        let on = v[ix(&sv::fx_param(j, "on"))] >= 0.5;
        let ty = c.fx[j - 1].min(10);
        g.pills.push(SynthPillItem {
            x: 118.2 + 93.3 * (j - 1) as f32,
            y: HEAD_Y,
            w: 87.0,
            label: "".into(),
            value: sv::FX_TYPES[ty].into(),
            action: act::FX_TAB,
            arg: j as i32,
            ring: on as i32,
            ring_idx: ix(&sv::fx_param(j, "on")) as i32,
            outline: j == s,
            chevron: true,
        });
    }
    let ty = c.fx[s - 1].min(10);
    let mut x = 500.5;
    let caption = |g: &mut Page, x: &mut f32, t: &str| {
        g.text(*x, HEAD_Y, t, CAPTION);
        *x += caption_w(t) + 6.0;
    };
    let choice = |g: &mut Page, x: &mut f32, name: &str, w: f32| {
        let i = f(name);
        g.pill(*x, HEAD_Y, w, "", pdef(i).format(v[i]), act::CHOICE, i);
        *x += w + 8.0;
    };
    let timebase = |g: &mut Page, x: &mut f32, name: &str| {
        g.timebase(c, f(name), *x);
        *x += 52.0;
    };
    match ty {
        0 => {
            caption(g, &mut x, "Machine");
            let i = f("tape_mode");
            let options: Vec<slint::SharedString> = sv::TAPE_MODES.iter().map(|s| (*s).into()).collect();
            g.segs.push(SynthSegItem {
                idx: i as i32,
                x: 544.0,
                y: HEAD_Y,
                w: 182.0,
                options: ModelRc::new(VecModel::from(options)),
                sel: v[i].round() as i32,
                first: 0,
            });
        }
        1 => {
            caption(g, &mut x, "Mode");
            choice(g, &mut x, "distortion_mode", 76.0);
        }
        3 => {
            caption(g, &mut x, "Voices");
            choice(g, &mut x, "chorus_voices", 40.0);
            timebase(g, &mut x, "chorus_sync");
        }
        4 => {
            caption(g, &mut x, "Mode");
            choice(g, &mut x, "flanger_mode", 74.0);
            timebase(g, &mut x, "flanger_sync");
        }
        5 => {
            caption(g, &mut x, "Stages");
            choice(g, &mut x, "phaser_stages", 40.0);
            timebase(g, &mut x, "phaser_sync");
        }
        6 => {
            caption(g, &mut x, "Type");
            choice(g, &mut x, "filter_type", 92.0);
            timebase(g, &mut x, "filter_lfo_sync");
        }
        7 => {
            caption(g, &mut x, "Mode");
            choice(g, &mut x, "delay_mode", 62.0);
            let link = f("delay_link");
            g.pills.push(SynthPillItem {
                x,
                y: HEAD_Y,
                w: 52.0,
                label: "".into(),
                value: "Link".into(),
                action: act::TOGGLE,
                arg: link as i32,
                ring: (v[link] >= 0.5) as i32,
                ring_idx: link as i32,
                outline: false,
                chevron: false,
            });
            x += 60.0;
            timebase(g, &mut x, "delay_sync");
        }
        8 => {
            caption(g, &mut x, "Space");
            let i = f("reverb_mode");
            let options: Vec<slint::SharedString> = sv::REVERB_MODES.iter().map(|s| (*s).into()).collect();
            g.segs.push(SynthSegItem {
                idx: i as i32,
                x,
                y: HEAD_Y,
                w: 726.0 - x,
                options: ModelRc::new(VecModel::from(options)),
                sel: v[i].round() as i32,
                first: 0,
            });
        }
        9 => {
            caption(g, &mut x, "Style");
            choice(g, &mut x, "compressor_style", 68.0);
        }
        _ => {}
    }
    if fx_has_curve(ty) {
        g.scope(disp::FX_CURVE, M1, FX_CURVE_W, 1, false);
        g.scope(disp::FX_WAVE, M1 + FX_CURVE_W + FX_GAP, FX_WAVE_W, 1, ty != 9);
    } else {
        g.scope(disp::FX_WAVE, M1, FX_CURVE_W + FX_GAP + FX_WAVE_W, 1, matches!(ty, 2 | 7));
    }
    g.faders.push(SynthFaderItem { idx: f("mix") as i32, x: M2 + FADER_DX, y: FADER_Y, label: "Mix".into() });
    let sync = |name: &str| v[f(name)] >= 0.5;
    let rate = |pre: &str| -> (String, &'static str) {
        if sync(&format!("{pre}_sync")) { (format!("{pre}_note"), "Note") } else { (format!("{pre}_rate"), "Rate") }
    };
    let mut dials: Vec<(String, String)> = Vec::new();
    let mut add = |id: &str, l: &str| dials.push((id.to_string(), l.to_string()));
    match ty {
        0 => ["drive", "warmth", "compression", "noise", "output"]
            .iter()
            .zip(["Drive", "Warmth", "Compression", "Noise", "Output"])
            .for_each(|(i, l)| add(&format!("tape_{i}"), l)),
        1 => ["drive", "tone", "bias", "level"]
            .iter()
            .zip(["Drive", "Tone", "Bias", "Level"])
            .for_each(|(i, l)| add(&format!("distortion_{i}"), l)),
        2 => ["bits", "downsample", "dither", "jitter"]
            .iter()
            .zip(["Bits", "Downsample", "Dither", "Jitter"])
            .for_each(|(i, l)| add(&format!("bitcrusher_{i}"), l)),
        3..=5 => {
            let pre = ["chorus", "flanger", "phaser"][ty - 3];
            let (r, l) = rate(pre);
            add(&r, l);
            add(&format!("{pre}_depth"), "Depth");
            if ty == 3 {
                add("chorus_width", "Width");
                add("chorus_feedback", "Feedback");
            } else {
                add(&format!("{pre}_feedback"), "Feedback");
                add(&format!("{pre}_width"), "Width");
            }
        }
        6 => {
            add("filter_cutoff", "Cutoff");
            add("filter_resonance", "Resonance");
            add("filter_drive", "Drive");
            add("filter_env", "Envelope");
            add("filter_lfo_amount", "LFO Amount");
            if sync("filter_lfo_sync") {
                add("filter_lfo_note", "LFO Note");
            } else {
                add("filter_lfo_rate", "LFO Rate");
            }
            add("filter_lfo_shape", "LFO Shape");
        }
        7 => {
            let (synced, linked) = (sync("delay_sync"), sync("delay_link"));
            let (kind, word) = if synced { ("note", "Note") } else { ("time", "Time") };
            if linked {
                add(&format!("delay_{kind}_l"), word);
            } else {
                add(&format!("delay_{kind}_l"), &format!("{word} L"));
                add(&format!("delay_{kind}_r"), &format!("{word} R"));
            }
            add("delay_feedback", "Feedback");
            add("delay_grit", "Grit");
            add("delay_mod_depth", "Mod Depth");
            add("delay_width", "Width");
        }
        8 => ["size", "decay", "pre_delay", "damping", "width", "low_cut", "high_cut"]
            .iter()
            .zip(["Size", "Decay", "Pre-Delay", "Damping", "Width", "Low Cut", "High Cut"])
            .for_each(|(i, l)| add(&format!("reverb_{i}"), l)),
        9 => ["threshold", "ratio", "attack", "release", "knee", "makeup"]
            .iter()
            .zip(["Threshold", "Ratio", "Attack", "Release", "Knee", "Makeup"])
            .for_each(|(i, l)| add(&format!("compressor_{i}"), l)),
        _ => ["width", "mid", "side", "low_cut"]
            .iter()
            .zip(["Width", "Mid", "Side", "Low Cut"])
            .for_each(|(i, l)| add(&format!("widener_{i}"), l)),
    }
    for (k, (id, l)) in dials.iter().enumerate() {
        g.knob_at(c, f(id), 153.6 + 76.8 * k as f32, KNOB_Y, l, c.accent);
    }
}
