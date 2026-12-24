//! Carve: turns a sound down in the parts of the spectrum where another track is loud, and only
//! while it is, so that the two stop covering each other.

use super::*;
use crate::device::PluginKind;

pub static CARVE: DeviceDef = DeviceDef {
    id: "carve",
    name: "Carve",
    kind: PluginKind::Effect,
    category: "Dynamics",
    purpose: "Makes room for another track: dips only the frequencies where that track is loud, while it plays.",
    params: &[
        ParamDef::new("amount", "Amount", 0.0, 100.0, 50.0, LINEAR, "%", Format::Percent)
            .help("How much of the Range the deepest dip uses."),
        ParamDef::new("range", "Range", 3.0, 24.0, 12.0, LINEAR, "dB", Format::DbNoPlus)
            .help("The deepest dip there can be, at 100 % Amount."),
        ParamDef::new("focus", "Focus", 0.0, 100.0, 50.0, LINEAR, "%", Format::Percent)
            .help("Low values dip broad regions, high values narrow ones around the other track's peaks."),
        ParamDef::new("low_limit", "Low Limit", 20.0, 20000.0, 20.0, Taper::Log, "Hz", Format::Hz).help("Nothing below this is dipped."),
        ParamDef::new("high_limit", "High Limit", 20.0, 20000.0, 20000.0, Taper::Log, "Hz", Format::Hz)
            .help("Nothing above this is dipped."),
        ParamDef::choice("speed", "Speed", &["Fast", "Medium", "Slow"], 1).help("How quickly the dips follow the other track."),
        ParamDef::choice("listen", "Listen", OFF_ON, 0).reset_on_load().help("Plays only what is taken out."),
        ParamDef::new("output", "Output", -15.0, 15.0, 0.0, LINEAR, "dB", Format::Db).help("Output level."),
        ParamDef::choice("sidechain", "Sidechain", OFF_ON, 0).not_automatable().help("Set while there is a track to make room for."),
    ],
    layout: Layout {
        picker: &[Control::Menu("speed"), Control::Toggle("listen"), Control::Sidechain],
        view: Some(View::Custom("carve-graph")),
        sliders: &[Control::Slider("output")],
        clusters: &[&[
            Control::Knob("amount"),
            Control::Knob("range"),
            Control::Knob("focus"),
            Control::Knob("low_limit"),
            Control::Knob("high_limit"),
        ]],
        min_height: 202.0,
        shown_when: &[],
        fixed_width: 459.0,
        spread_dials: true,
        ..Layout::EMPTY
    },
    factory: &[
        FactoryPreset { name: "Bass Under Kick", values: &[("amount", 70.0), ("focus", 60.0), ("high_limit", 220.0), ("speed", 0.0)] },
        FactoryPreset {
            name: "Pads Behind Voice",
            values: &[("amount", 55.0), ("range", 9.0), ("focus", 35.0), ("low_limit", 180.0), ("high_limit", 9000.0)],
        },
        FactoryPreset { name: "Guitars Aside", values: &[("amount", 60.0), ("focus", 45.0), ("low_limit", 700.0), ("high_limit", 6000.0)] },
        FactoryPreset { name: "Whole Mix, Gently", values: &[("amount", 40.0), ("range", 6.0), ("focus", 20.0), ("speed", 2.0)] },
        FactoryPreset {
            name: "Open the Top",
            values: &[("amount", 65.0), ("range", 10.0), ("focus", 30.0), ("low_limit", 5000.0), ("speed", 0.0)],
        },
        FactoryPreset { name: "Deep and Narrow", values: &[("amount", 100.0), ("range", 24.0), ("focus", 90.0), ("speed", 0.0)] },
        FactoryPreset { name: "Slow Tide", values: &[("amount", 80.0), ("range", 14.0), ("focus", 10.0), ("speed", 2.0)] },
    ],
    sidechain: true,
    samples: 0,
};
