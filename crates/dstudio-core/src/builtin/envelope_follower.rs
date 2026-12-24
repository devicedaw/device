//! Envelope Follower: a modulation source that moves parameters with the
//! loudness of its own track or of another one (`Device::sidechain`).
//!
//! Like the LFO it passes audio through and owns its `Device::links`
//! (crate::modulation), but it only pushes a target one way: from the set value
//! at silence to the link's amount at full level. This file defines the
//! parameters; the panel is the custom "envelope-follower" view.

use super::{DeviceDef, Format, LINEAR, Layout, MODULATOR_CATEGORY, ParamDef, Taper, View};
use crate::device::PluginKind;

const PARAMS: &[ParamDef] = &[
    ParamDef::new("attack", "Attack", 0.1, 1000.0, 10.0, Taper::Log, "ms", Format::Time)
        .help("How fast the envelope rises with the sound."),
    ParamDef::new("release", "Release", 1.0, 5000.0, 150.0, Taper::Log, "ms", Format::Time).help("How fast the envelope falls after it."),
    ParamDef::new("gain", "Gain", -48.0, 48.0, 0.0, LINEAR, "dB", Format::Db).help("Level of the sound before it is measured."),
    ParamDef::new("depth", "Depth", 0.0, 100.0, 100.0, LINEAR, "%", Format::Percent).help("Scales how far every target moves."),
];

pub static ENVELOPE_FOLLOWER: DeviceDef = DeviceDef {
    id: "envelope-follower",
    name: "Envelope Follower",
    kind: PluginKind::Effect,
    category: MODULATOR_CATEGORY,
    purpose: "Moves other parameters on the track with the loudness of this track or another one.",
    params: PARAMS,
    layout: Layout {
        picker: &[],
        view: Some(View::Custom("envelope-follower")),
        sliders: &[],
        clusters: &[],
        faces: &[],
        min_height: 0.0,
        shown_when: &[],
        fixed_width: 0.0,
        ..Layout::EMPTY
    },
    factory: &[],
    sidechain: true,
    samples: 0,
};
