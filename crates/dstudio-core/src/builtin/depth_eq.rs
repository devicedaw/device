//! Depth EQ: eight bands that can also move their range back on the stage. At the front a band
//! works on the whole sound; further back a boost keeps to what the two sides share and a cut to
//! what they don't (see [`super::eq::split`]). Drawn as a stage in perspective, from its front or
//! from above.

use super::eq::{EqBand, EqView, NodeDoubleClick, Shape};
use super::*;
use crate::device::PluginKind;

const TYPES: &[&str] = &["Bell", "Low Shelf", "High Shelf", "Notch", "High Pass", "Low Pass"];
const SLOPES: &[&str] = &["12 dB/oct", "24 dB/oct", "36 dB/oct", "48 dB/oct"];
const LISTEN: &[&str] = &["Off", "Band 1", "Band 2", "Band 3", "Band 4", "Band 5", "Band 6", "Band 7", "Band 8"];

const fn freq(id: &'static str, name: &'static str, default: f32) -> ParamDef {
    ParamDef::new(id, name, 20.0, 20_000.0, default, Taper::Log, "Hz", Format::Freq)
        .label("Freq")
        .help("Centre or corner frequency of the band.")
}
const fn gain(id: &'static str, name: &'static str) -> ParamDef {
    ParamDef::new(id, name, -48.0, 30.0, 0.0, LINEAR, "dB", Format::Db).label("Gain").help("Boost or cut of the band (bells and shelves).")
}
const fn q(id: &'static str, name: &'static str, default: f32) -> ParamDef {
    ParamDef::new(id, name, 0.1, 20.0, default, Taper::Log, "", Format::Plain(2))
        .label("Q")
        .help("Width of a bell or notch; resonance of a shelf or pass filter.")
}
const fn on(id: &'static str, name: &'static str, default: u32) -> ParamDef {
    ParamDef::choice(id, name, OFF_ON, default).label("On").help("Switches the band in or out.")
}
const fn kind(id: &'static str, name: &'static str, default: u32) -> ParamDef {
    ParamDef::choice(id, name, TYPES, default).label("Type").help("Filter shape of the band.")
}
const fn depth(id: &'static str, name: &'static str) -> ParamDef {
    ParamDef::new(id, name, 0.0, 100.0, 0.0, LINEAR, "%", Format::Percent)
        .label("Depth")
        .help("How far back the band stands: a boost then keeps to the middle of the sound, a cut to its sides.")
}

const fn band(n: &'static [&'static str; 5], depth: &'static str) -> EqBand {
    EqBand { depth: Some(depth), ..EqBand::new(n[0], n[1], n[2], n[3], n[4]) }
}

static VIEW: EqView = EqView {
    bands: &[
        band(&["band1_on", "band1_type", "band1_freq", "band1_gain", "band1_q"], "band1_depth"),
        band(&["band2_on", "band2_type", "band2_freq", "band2_gain", "band2_q"], "band2_depth"),
        band(&["band3_on", "band3_type", "band3_freq", "band3_gain", "band3_q"], "band3_depth"),
        band(&["band4_on", "band4_type", "band4_freq", "band4_gain", "band4_q"], "band4_depth"),
        band(&["band5_on", "band5_type", "band5_freq", "band5_gain", "band5_q"], "band5_depth"),
        band(&["band6_on", "band6_type", "band6_freq", "band6_gain", "band6_q"], "band6_depth"),
        band(&["band7_on", "band7_type", "band7_freq", "band7_gain", "band7_q"], "band7_depth"),
        band(&["band8_on", "band8_type", "band8_freq", "band8_gain", "band8_q"], "band8_depth"),
    ],
    shapes: &[Shape::Bell, Shape::LowShelf, Shape::HighShelf, Shape::Notch, Shape::HighPass, Shape::LowPass],
    picker_order: &[Shape::HighPass, Shape::LowShelf, Shape::Bell, Shape::Notch, Shape::HighShelf, Shape::LowPass],
    hp_slope: Some("hp_slope"),
    lp_slope: Some("lp_slope"),
    output: "output",
    bank: None,
    auto_gain: None,
    top_db: 30.0,
    bottom_db: -48.0,
    rung_db: 12.0,
    slider_w: 80.0,
    cells: [84.0, 90.0, 64.0],
    first_band: 1,
    double_click: NodeDoubleClick::Park,
    create_on_click: false,
    prominent_nodes: false,
};

pub static DEPTH_EQ: DeviceDef = DeviceDef {
    samples: 0,
    id: "depth-eq",
    name: "Depth EQ",
    kind: PluginKind::Effect,
    category: "EQ & Filter",
    purpose: "Shapes tone with eight bands that also place their range nearer or further away, by what they do to the middle and the sides.",
    params: &[
        freq("band1_freq", "Band 1 Freq", 20.0),
        gain("band1_gain", "Band 1 Gain"),
        q("band1_q", "Band 1 Q", 0.71),
        on("band1_on", "Band 1 On", 0),
        kind("band1_type", "Band 1 Type", 4),
        depth("band1_depth", "Band 1 Depth"),
        freq("band2_freq", "Band 2 Freq", 75.0),
        gain("band2_gain", "Band 2 Gain"),
        q("band2_q", "Band 2 Q", 1.0),
        on("band2_on", "Band 2 On", 1),
        kind("band2_type", "Band 2 Type", 1),
        depth("band2_depth", "Band 2 Depth"),
        freq("band3_freq", "Band 3 Freq", 100.0),
        gain("band3_gain", "Band 3 Gain"),
        q("band3_q", "Band 3 Q", 0.6),
        on("band3_on", "Band 3 On", 1),
        kind("band3_type", "Band 3 Type", 0),
        depth("band3_depth", "Band 3 Depth"),
        freq("band4_freq", "Band 4 Freq", 250.0),
        gain("band4_gain", "Band 4 Gain"),
        q("band4_q", "Band 4 Q", 0.3),
        on("band4_on", "Band 4 On", 1),
        kind("band4_type", "Band 4 Type", 0),
        depth("band4_depth", "Band 4 Depth"),
        freq("band5_freq", "Band 5 Freq", 1040.0),
        gain("band5_gain", "Band 5 Gain"),
        q("band5_q", "Band 5 Q", 0.41),
        on("band5_on", "Band 5 On", 1),
        kind("band5_type", "Band 5 Type", 0),
        depth("band5_depth", "Band 5 Depth"),
        freq("band6_freq", "Band 6 Freq", 2500.0),
        gain("band6_gain", "Band 6 Gain"),
        q("band6_q", "Band 6 Q", 0.2),
        on("band6_on", "Band 6 On", 1),
        kind("band6_type", "Band 6 Type", 0),
        depth("band6_depth", "Band 6 Depth"),
        freq("band7_freq", "Band 7 Freq", 7500.0),
        gain("band7_gain", "Band 7 Gain"),
        q("band7_q", "Band 7 Q", 1.0),
        on("band7_on", "Band 7 On", 1),
        kind("band7_type", "Band 7 Type", 2),
        depth("band7_depth", "Band 7 Depth"),
        freq("band8_freq", "Band 8 Freq", 20_000.0),
        gain("band8_gain", "Band 8 Gain"),
        q("band8_q", "Band 8 Q", 0.71),
        on("band8_on", "Band 8 On", 0),
        kind("band8_type", "Band 8 Type", 5),
        depth("band8_depth", "Band 8 Depth"),
        ParamDef::new("output", "Output Gain", -15.0, 15.0, 0.0, LINEAR, "dB", Format::Db).help("Level after the EQ."),
        ParamDef::choice("hp_slope", "HP Slope", SLOPES, 0).label("Slope").help("Steepness of every high-pass band."),
        ParamDef::choice("lp_slope", "LP Slope", SLOPES, 0).label("Slope").help("Steepness of every low-pass band."),
        ParamDef::choice("listen", "Listen", LISTEN, 0)
            .reset_on_load()
            .help("Solos the region one band works on, to find what to cut or boost."),
    ],
    layout: Layout {
        view: Some(View::Eq(&VIEW)),
        min_height: 155.0,
        fixed_width: 581.0,
        views: &["Front", "Stage", "Top"],
        first_view: 1,
        ..Layout::EMPTY
    },
    factory: &[
        FactoryPreset {
            name: "Air at the Back",
            values: &[("band7_freq", 9000.0), ("band7_gain", 4.0), ("band7_q", 0.7), ("band7_depth", 70.0)],
        },
        FactoryPreset {
            name: "Singer Forward",
            values: &[
                ("band1_on", 1.0),
                ("band1_freq", 90.0),
                ("band5_freq", 1800.0),
                ("band5_gain", 3.5),
                ("band5_q", 0.7),
                ("band5_depth", 85.0),
                ("band4_freq", 300.0),
                ("band4_gain", -2.0),
                ("band4_q", 0.9),
                ("band4_depth", 40.0),
            ],
        },
        FactoryPreset {
            name: "Tight Low Middle",
            values: &[
                ("band2_freq", 140.0),
                ("band2_gain", -9.0),
                ("band2_q", 0.7),
                ("band2_depth", 100.0),
                ("band3_freq", 65.0),
                ("band3_gain", 2.0),
                ("band3_depth", 60.0),
            ],
        },
        FactoryPreset {
            name: "Far Pad",
            values: &[
                ("band5_freq", 1500.0),
                ("band5_gain", -6.0),
                ("band5_q", 0.5),
                ("band7_freq", 6000.0),
                ("band7_gain", -5.0),
                ("band7_q", 0.7),
                ("band2_freq", 160.0),
                ("band2_gain", -4.0),
                ("band2_depth", 50.0),
            ],
        },
        FactoryPreset {
            name: "Hollow Room",
            values: &[
                ("band4_freq", 420.0),
                ("band4_gain", -8.0),
                ("band4_q", 0.8),
                ("band4_depth", 100.0),
                ("band7_gain", 2.0),
                ("band7_depth", 50.0),
            ],
        },
        FactoryPreset {
            name: "Drums in Front",
            values: &[
                ("band3_freq", 70.0),
                ("band3_gain", 3.0),
                ("band3_q", 1.1),
                ("band3_depth", 100.0),
                ("band6_freq", 4200.0),
                ("band6_gain", 2.5),
                ("band6_q", 0.8),
                ("band6_depth", 60.0),
            ],
        },
    ],
    sidechain: false,
};
