//! The built-in instrument "Synth" (id synth-v2): a polyphonic
//! subtractive synthesizer with two oscillators, sub and noise sources, a
//! multimode filter, two envelopes, two LFOs, a 32-slot modulation matrix,
//! 8 macros with 16 mappings, unison and four effect slots.
//!
//! This module defines the parameters (params.rs), ranges, defaults, the panel pages and
//! the factory presets (presets.rs, factory.rs); the DSP is in engine/src/devices/synth_v2.cpp.
//!
//! Modulation (shared by the engine and the panel):
//! * a route is [source, target, amount -1..1, on]; its offset is
//!   amount × source × the target's depth ([TARGET_DEPTH]: semitones for
//!   pitch targets, octaves for cutoff / high-pass / LFO rates, the target's
//!   0..1 control range otherwise);
//! * a macro mapping holds its target parameter while the macro is assigned:
//!   the target's normalized value is from + (to − from) × macro.

mod factory;
mod legacy;
mod params;
mod presets;

pub use legacy::{device_from_legacy, upgrade_project, upgrade_track, values_from_legacy};
pub use params::*;
pub use presets::{CATEGORIES, PRESETS, category};

use super::{DeviceDef, Layout, View};
use crate::device::PluginKind;
use factory::FACTORY;

pub const MOD_SLOTS: usize = 32;
pub const MACROS: usize = 8;
pub const MAP_SLOTS: usize = 16;
/// Most modulation sources (routes + a macro) one control takes.
pub const MAX_SOURCES_PER_TARGET: usize = 3;

/// Modulation sources (index = MOD_SOURCES index).
pub mod source {
    pub const NONE: usize = 0;
    pub const ENV2: usize = 1;
    pub const AMP_ENV: usize = 2;
    pub const LFO1: usize = 3;
    pub const LFO2: usize = 4;
    pub const VELOCITY: usize = 5;
    pub const KEY: usize = 6;
    pub const MOD_WHEEL: usize = 7;
    pub const AFTERTOUCH: usize = 8;
    pub const RANDOM: usize = 9;
}

/// Sources whose output swings around zero (the panel shows ±|amount|);
/// the others are one-sided.
pub fn bipolar_source(s: usize) -> bool {
    matches!(s, source::LFO1 | source::LFO2 | source::KEY | source::RANDOM)
}

/// Depth of each modulation target at amount 1 (index = MOD_TARGETS index).
pub const TARGET_DEPTH: [f32; 30] = [
    0.0, 24.0, 24.0, 24.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 8.0, 1.0, 1.0, 6.0, 1.0, 1.0, 1.0, 4.0, 4.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
    1.0, 1.0, 1.0, 1.0,
];

/// The parameter a modulation target moves (None for Pitch, Amp and Pan,
/// which have no knob of their own, and for FX targets: see [fx_target_param]).
pub fn target_param(target: usize) -> Option<&'static str> {
    Some(match target {
        2 => "osc1_semi",
        3 => "osc2_semi",
        4 => "osc1_shape",
        5 => "osc2_shape",
        6 => "osc1_level",
        7 => "osc2_level",
        8 => "cross_fm",
        9 => "sub_level",
        10 => "noise_level",
        11 => "cutoff",
        12 => "resonance",
        13 => "filter_drive",
        14 => "high_pass",
        17 => "unison_detune",
        18 => "lfo1_rate",
        19 => "lfo2_rate",
        20 => "lfo1_depth",
        21 => "lfo2_depth",
        _ => return None,
    })
}

/// The "Amount" parameter of an effect type (FX n Amount targets move it).
pub fn fx_amount_param(fx_type: usize) -> &'static str {
    [
        "tape_drive",
        "distortion_drive",
        "bitcrusher_downsample",
        "chorus_depth",
        "flanger_depth",
        "phaser_depth",
        "filter_cutoff",
        "delay_feedback",
        "reverb_size",
        "compressor_threshold",
        "widener_width",
    ][fx_type.min(10)]
}

/// Parameter id of an effect slot (1..=4) setting, e.g. ("mix") -> "fx2_mix".
pub fn fx_param(slot: usize, name: &str) -> String {
    format!("fx{slot}_{name}")
}

/// Modulation target index of a parameter, if it has one (the inverse of
/// [target_param] plus the FX mix / amount targets).
pub fn target_of(param: &str, fx_types: [usize; 4]) -> Option<usize> {
    if let Some(t) = (0..30).find(|&t| target_param(t) == Some(param)) {
        return Some(t);
    }
    let rest = param.strip_prefix("fx")?;
    let slot: usize = rest.get(..1)?.parse().ok()?;
    let name = rest.get(2..)?;
    if !(1..=4).contains(&slot) {
        return None;
    }
    if name == "mix" {
        return Some(21 + slot);
    }
    let ty = fx_types[slot - 1];
    (fx_amount_param(ty) == name).then_some(25 + slot)
}

/// Index of the first parameter a "Map n Parameter" choice can't name (the
/// choice list covers parameters 0..=500; later ones go through the late list).
const MAP_PARAM_SPAN: usize = 501;

/// The parameter index a mapping slot targets, from its "param" and
/// "late_param" choices (late wins when set).
pub fn map_target(param_choice: usize, late_choice: usize) -> Option<usize> {
    if late_choice > 0 {
        let id = LATE_PARAMS.get(late_choice).copied()?;
        return PARAMS.iter().position(|p| p.name == id);
    }
    (param_choice > 0 && param_choice <= MAP_PARAM_SPAN).then(|| param_choice - 1)
}

/// The (param, late) choices that name parameter index i.
pub fn map_choices_for(i: usize) -> Option<(usize, usize)> {
    if i < MAP_PARAM_SPAN {
        return Some((i + 1, 0));
    }
    let name = PARAMS.get(i)?.name;
    LATE_PARAMS.iter().position(|l| *l == name).map(|late| (0, late))
}

/// Parameters a macro can map: continuous ones outside the macro / mapping /
/// preset block.
pub fn macro_mappable(i: usize) -> bool {
    let macro1 = PARAMS.iter().position(|p| p.id == "macro1").unwrap_or(0);
    let preset = PARAMS.iter().position(|p| p.id == "preset").unwrap_or(0);
    PARAMS.get(i).is_some_and(|p| !p.is_discrete() && (i < macro1 || i > preset) && map_choices_for(i).is_some())
}

pub static SYNTH_V2: DeviceDef = DeviceDef {
    id: "synth-v2",
    name: "Synth",
    kind: PluginKind::Instrument,
    category: "Instruments",
    purpose: "Polyphonic subtractive synth with two oscillators, sub and noise, a multimode filter, two envelopes, two LFOs, a modulation matrix, macros, unison and four effect slots.",
    params: &PARAMS,
    layout: Layout {
        picker: &[],
        view: Some(View::Custom("synth-v2")),
        sliders: &[],
        clusters: &[],
        faces: &[],
        min_height: 265.0,
        shown_when: &[],
        fixed_width: 0.0,
        ..Layout::EMPTY
    },
    factory: &FACTORY,
    sidechain: false,
    samples: 0,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_shape() {
        assert_eq!(PARAMS.len(), 605);
        assert_eq!(PRESETS.len(), 128);
        assert_eq!(PARAMS[581].id, "preset");
        assert_eq!(PARAMS[499].id, "volume");
        assert_eq!(MAP_PARAMS.len(), 502);
        for (i, name) in MAP_PARAMS.iter().enumerate().skip(1) {
            assert_eq!(PARAMS[i - 1].name, *name, "map param choice {i}");
        }
        assert_eq!(LATE_PARAMS[3], "Sub Shape");
        for f in FACTORY.iter() {
            assert!(PRESETS.contains(&f.name), "{} is a preset choice", f.name);
            assert!(category(f.name).is_some(), "{} has a category", f.name);
        }
        // 100 named sounds, each in exactly one category.
        assert_eq!(FACTORY.len(), 100);
        assert_eq!(CATEGORIES.iter().map(|(_, n)| n.len()).sum::<usize>(), 100);
        let named = PRESETS.iter().skip(1).filter(|n| !n.starts_with("Preset ")).count();
        assert_eq!(named, 100);
    }

    #[test]
    fn defaults_follow_the_spec() {
        let v = |id: &str| PARAMS.iter().find(|p| p.id == id).unwrap();
        assert_eq!(v("osc1_wave").format(v("osc1_wave").default), "Saw");
        assert_eq!(v("sub_tune").format(v("sub_tune").default), "\u{2212}12 st");
        assert_eq!(v("osc2_fine").format(7.0), "+7 ct");
        assert_eq!(v("cutoff").format(1800.0), "1.80 kHz");
        assert_eq!(v("lfo1_rate").format(0.18), "0.18 Hz");
        assert_eq!(v("high_pass").format(10.0), "10.0 Hz");
        assert_eq!(v("amp_attack").format(0.004), "4.0 ms");
        assert_eq!(v("amp_decay").format(0.9), "900 ms");
        assert_eq!(v("amp_decay").format(1.2), "1.20 s");
        assert_eq!(v("volume").format(-0.7), "\u{2212}0.7 dB");
        assert_eq!(v("volume").format(0.0), "0.0 dB");
        assert_eq!(v("filter_env").format(0.25), "+25%");
        assert_eq!(v("resonance").format(0.1), "10%");
        assert_eq!(v("fx2_type").format(v("fx2_type").default), "Chorus");
        assert!(!v("map1_param").automatable && !v("preset").automatable && v("mod1_amount").automatable);
    }

    #[test]
    fn parsing() {
        let p = |id: &str| PARAMS.iter().find(|p| p.id == id).unwrap();
        assert_eq!(p("resonance").parse("30%"), Some(0.3));
        assert_eq!(p("resonance").parse("30"), Some(0.3));
        assert_eq!(p("amp_attack").parse("250 ms"), Some(0.25));
        assert_eq!(p("cutoff").parse("2.4k"), Some(2400.0));
        assert_eq!(p("sub_tune").parse("-12 st"), Some(12.0));
        assert_eq!(p("osc1_fine").parse("+7 ct"), Some(7.0));
    }

    #[test]
    fn modulation_tables() {
        assert_eq!(MOD_TARGETS.len(), TARGET_DEPTH.len());
        assert_eq!(target_param(11), Some("cutoff"));
        assert_eq!(TARGET_DEPTH[11], 8.0);
        assert_eq!(target_of("cutoff", [0; 4]), Some(11));
        assert_eq!(target_of("fx2_mix", [0; 4]), Some(23));
        assert_eq!(target_of("fx1_tape_drive", [0; 4]), Some(26));
        assert_eq!(target_of("fx1_tape_drive", [1, 0, 0, 0]), None);
        for t in 1..30 {
            if let Some(p) = target_param(t) {
                assert!(PARAMS.iter().any(|q| q.id == p), "{p}");
            }
        }
        for ty in 0..FX_TYPES.len() {
            assert!(PARAMS.iter().any(|q| q.id == fx_param(1, fx_amount_param(ty))));
        }
    }

    #[test]
    fn macro_mapping_targets() {
        let idx = |id: &str| PARAMS.iter().position(|p| p.id == id).unwrap();
        assert_eq!(map_target(idx("cutoff") + 1, 0), Some(idx("cutoff")));
        assert_eq!(map_target(0, 3), Some(idx("sub_shape")));
        assert_eq!(map_choices_for(idx("noise_width")), Some((0, 4)));
        assert!(macro_mappable(idx("cutoff")) && macro_mappable(idx("sub_shape")) && macro_mappable(idx("volume")));
        assert!(!macro_mappable(idx("osc1_wave")) && !macro_mappable(idx("macro1")) && !macro_mappable(idx("map1_from")));
    }
}
