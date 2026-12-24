//! Ducker: one drawn volume curve that dips the sound on every beat, or on every hit of a key
//! signal, over the whole range or only below a split frequency.
//!
//! The curve is stored like a Shaper lane: `points` points are in use; point n has `p<n>_x` (0..1),
//! `p<n>_y` (0..100 %) and `p<n>_bend` (-100..100 %, the curvature of the segment it starts).

use super::shaper::{MAX_POINTS, Point, Shape, named_shape, read_points, sh, shape_points, write_points};
use super::*;
use crate::device::PluginKind;

/// Cycle lengths (plain value = index) and their quarter notes.
pub const LENGTHS: &[&str] = &["1/8", "1/4", "1/2", "1/1"];
pub const LENGTH_QUARTERS: [f64; 4] = [0.5, 1.0, 2.0, 4.0];

pub const TRIGGER: usize = 0;
pub const LENGTH: usize = 1;
pub const MIX: usize = 2;
pub const SHIFT: usize = 3;
pub const BAND: usize = 4;
pub const SPLIT: usize = 5;
pub const LISTEN: usize = 6;
pub const KEY_BAND: usize = 7;
pub const THRESHOLD: usize = 8;
pub const LOOP: usize = 9;
pub const SMOOTH: usize = 10;
pub const OUTPUT: usize = 11;
pub const SIDECHAIN: usize = 12;
/// Number of points in use; x, height and bend of each follow.
pub const POINTS: usize = 13;

macro_rules! ducker_params {
    ($( ($n:literal, $x:expr, $y:expr, $b:expr) ),* $(,)?) => {
        [
            ParamDef::choice("trigger", "Trigger", &["Sync", "Audio"], 0).help("Sync runs the curve with the song; Audio starts it when the key crosses the threshold."),
            ParamDef::choice("length", "Length", LENGTHS, 1).help("How long one pass of the curve takes."),
            ParamDef::new("mix", "Mix", 0.0, 100.0, 100.0, LINEAR, "%", Format::Percent).help("How far the curve turns the sound down."),
            ParamDef::new("shift", "Shift", -50.0, 50.0, 0.0, LINEAR, "%", Format::Percent).help("Moves the curve earlier or later within its length."),
            ParamDef::choice("band", "Band", &["Full", "Lows"], 0).help("Duck the whole sound, or only what lies below the split."),
            ParamDef::new("split", "Split", 40.0, 5120.0, 120.0, Taper::Log, "Hz", Format::Hz).help("With Band on Lows, everything above this stays as it is."),
            ParamDef::choice("listen", "Listen", OFF_ON, 0).help("With Band on Lows, hear only the part that ducks."),
            ParamDef::choice("key_band", "Key", &["Full", "Lows", "Highs"], 1).help("Which part of the key signal starts the curve."),
            ParamDef::new("threshold", "Threshold", -60.0, 0.0, -24.0, LINEAR, "dB", Format::Db).help("Key level that starts the curve when Trigger is Audio."),
            ParamDef::choice("loop", "Loop", OFF_ON, 0).help("After a hit, repeat the curve until the next one."),
            ParamDef::choice("smooth", "Smooth", OFF_ON, 1).help("Rounds the curve's jumps so that they do not click."),
            ParamDef::new("output", "Output", -12.0, 12.0, 0.0, LINEAR, "dB", Format::Db).help("Output level."),
            ParamDef::choice("sidechain", "Sidechain", OFF_ON, 0).not_automatable().help("Set while the key is another track."),
            ParamDef::new("points", "Points", 2.0, 16.0, 4.0, LINEAR, "", Format::Plain(0)).step(1.0).not_automatable().help("Number of points in the curve."),
            $(
                ParamDef::new(concat!("p", $n, "_x"), concat!("P", $n, " Position"), 0.0, 1.0, $x, LINEAR, "", Format::Plain(2)).label("Position"),
                ParamDef::new(concat!("p", $n, "_y"), concat!("P", $n, " Height"), 0.0, 100.0, $y, LINEAR, "%", Format::Percent).label("Height"),
                ParamDef::new(concat!("p", $n, "_bend"), concat!("P", $n, " Bend"), -100.0, 100.0, $b, LINEAR, "%", Format::Percent).label("Bend"),
            )*
        ]
    };
}

static PARAMS: [ParamDef; POINTS + 1 + 3 * MAX_POINTS] = ducker_params![
    (1, 0.0, 0.0, -35.0),
    (2, 0.18, 50.0, 45.0),
    (3, 0.5, 100.0, 0.0),
    (4, 1.0, 100.0, 0.0),
    (5, 1.0, 100.0, 0.0),
    (6, 1.0, 100.0, 0.0),
    (7, 1.0, 100.0, 0.0),
    (8, 1.0, 100.0, 0.0),
    (9, 1.0, 100.0, 0.0),
    (10, 1.0, 100.0, 0.0),
    (11, 1.0, 100.0, 0.0),
    (12, 1.0, 100.0, 0.0),
    (13, 1.0, 100.0, 0.0),
    (14, 1.0, 100.0, 0.0),
    (15, 1.0, 100.0, 0.0),
    (16, 1.0, 100.0, 0.0),
];

/// Engine readouts: the key's level (dB) and the place in the cycle (0..1).
pub const READ_KEY: usize = 0;
pub const READ_PHASE: usize = 1;

/// The two banks of ready curves: dips that open up again, and tails that close.
pub const BANKS: [&str; 2] = ["Duck", "Tail"];
pub static SHAPES: [&[Shape]; 2] = [
    &[
        sh("Round", &[(0.0, 0.0, -0.35), (0.18, 0.5, 0.45), (0.5, 1.0, 0.0), (1.0, 1.0, 0.0)]),
        sh("Kick", &[(0.0, 0.0, 0.0), (0.08, 0.0, -0.4), (0.24, 0.55, 0.5), (0.5, 1.0, 0.0), (1.0, 1.0, 0.0)]),
        sh("Breath", &[(0.0, 0.0, 0.0), (0.12, 0.0, -0.35), (0.38, 0.6, 0.4), (0.75, 1.0, 0.0), (1.0, 1.0, 0.0)]),
        sh("Blink", &[(0.0, 0.0, -0.2), (0.09, 0.6, 0.4), (0.25, 1.0, 0.0), (1.0, 1.0, 0.0)]),
        sh("Rest", &[(0.0, 0.0, 0.0), (0.38, 0.0, -0.3), (0.5, 0.55, 0.35), (0.66, 1.0, 0.0), (1.0, 1.0, 0.0)]),
        sh("Long Rest", &[(0.0, 0.0, 0.0), (0.6, 0.0, -0.3), (0.72, 0.55, 0.35), (0.88, 1.0, 0.0), (1.0, 1.0, 0.0)]),
        sh("Half Dip", &[(0.0, 0.4, -0.3), (0.2, 0.72, 0.4), (0.5, 1.0, 0.0), (1.0, 1.0, 0.0)]),
        sh("Touch", &[(0.0, 0.65, -0.25), (0.15, 0.84, 0.35), (0.4, 1.0, 0.0), (1.0, 1.0, 0.0)]),
        sh("Ease", &[(0.0, 0.0, 0.2), (0.8, 1.0, 0.0), (1.0, 1.0, 0.0)]),
        sh("Drift", &[(0.0, 0.0, 0.0), (0.15, 0.0, -0.3), (0.55, 0.6, 0.3), (1.0, 1.0, 0.0)]),
        sh("Flick", &[(0.0, 0.0, -0.4), (0.05, 0.5, 0.5), (0.14, 1.0, 0.0), (1.0, 1.0, 0.0)]),
        sh("Quickstep", &[(0.0, 0.0, 0.0), (0.16, 0.0, 0.0), (0.24, 1.0, 0.0), (1.0, 1.0, 0.0)]),
        sh("Cliff", &[(0.0, 0.0, 0.0), (0.25, 0.0, 0.0), (0.25, 1.0, 0.0), (1.0, 1.0, 0.0)]),
        sh("Deep", &[(0.0, 0.0, -0.55), (1.0, 1.0, 0.0)]),
        sh("Deep Rest", &[(0.0, 0.0, 0.0), (0.33, 0.0, -0.5), (1.0, 1.0, 0.0)]),
        sh("Twice", &[(0.0, 0.0, -0.3), (0.3, 1.0, 0.0), (0.5, 1.0, 0.0), (0.5, 0.0, -0.3), (0.8, 1.0, 0.0), (1.0, 1.0, 0.0)]),
    ],
    &[
        sh("Snip", &[(0.0, 1.0, 0.0), (0.08, 1.0, -0.3), (0.16, 0.0, 0.0), (1.0, 0.0, 0.0)]),
        sh("Cut", &[(0.0, 1.0, 0.0), (0.2, 1.0, -0.3), (0.3, 0.0, 0.0), (1.0, 0.0, 0.0)]),
        sh("Late Cut", &[(0.0, 1.0, 0.0), (0.4, 1.0, -0.3), (0.52, 0.0, 0.0), (1.0, 0.0, 0.0)]),
        sh("Edge", &[(0.0, 1.0, 0.0), (0.7, 1.0, -0.3), (0.84, 0.0, 0.0), (1.0, 0.0, 0.0)]),
        sh("Stub Gate", &[(0.0, 1.0, 0.0), (0.125, 1.0, 0.0), (0.125, 0.0, 0.0), (1.0, 0.0, 0.0)]),
        sh("Half Gate", &[(0.0, 1.0, 0.0), (0.5, 1.0, 0.0), (0.5, 0.0, 0.0), (1.0, 0.0, 0.0)]),
        sh("Wide Gate", &[(0.0, 1.0, 0.0), (0.75, 1.0, 0.0), (0.75, 0.0, 0.0), (1.0, 0.0, 0.0)]),
        sh(
            "Two Gates",
            &[
                (0.0, 1.0, 0.0),
                (0.25, 1.0, 0.0),
                (0.25, 0.0, 0.0),
                (0.5, 0.0, 0.0),
                (0.5, 1.0, 0.0),
                (0.75, 1.0, 0.0),
                (0.75, 0.0, 0.0),
                (1.0, 0.0, 0.0),
            ],
        ),
        sh("Short Fade", &[(0.0, 1.0, 0.4), (0.35, 0.0, 0.0), (1.0, 0.0, 0.0)]),
        sh("Fade", &[(0.0, 1.0, 0.35), (0.65, 0.0, 0.0), (1.0, 0.0, 0.0)]),
        sh("Long Fade", &[(0.0, 1.0, 0.2), (1.0, 0.0, 0.0)]),
        sh("Plink", &[(0.0, 1.0, 0.7), (0.5, 0.0, 0.0), (1.0, 0.0, 0.0)]),
        sh("Slide", &[(0.0, 1.0, -0.3), (0.5, 0.5, 0.3), (1.0, 0.0, 0.0)]),
        sh("Shoulder", &[(0.0, 1.0, 0.0), (0.3, 1.0, -0.35), (0.55, 0.45, 0.35), (0.85, 0.0, 0.0), (1.0, 0.0, 0.0)]),
        sh("Half Trim", &[(0.0, 1.0, 0.0), (0.5, 1.0, -0.3), (0.62, 0.5, 0.0), (1.0, 0.5, 0.0)]),
        sh("Low Trim", &[(0.0, 1.0, 0.0), (0.3, 1.0, -0.3), (0.42, 0.25, 0.0), (1.0, 0.25, 0.0)]),
    ],
];

/// The curve from plain parameter values in definition order.
pub fn points(values: &[f32]) -> Vec<Point> {
    read_points(values, POINTS, |plain| (plain / 100.0).clamp(0.0, 1.0))
}

/// Parameter writes (id, plain) that store `points` as the curve.
pub fn writes(points: &[Point]) -> Vec<(&'static str, f32)> {
    write_points(&PARAMS, POINTS, points, 1.0, |y| y.clamp(0.0, 1.0) * 100.0)
}

/// Bank and index of the ready curve a point list matches, if any.
pub fn matching_shape(points: &[Point]) -> Option<(usize, usize)> {
    SHAPES.iter().enumerate().find_map(|(bank, shapes)| {
        let name = named_shape(shapes, points)?;
        Some((bank, shapes.iter().position(|s| s.name == name)?))
    })
}

/// Parameter writes that put a ready curve in place.
pub fn shape_writes(bank: usize, index: usize) -> Vec<(&'static str, f32)> {
    SHAPES.get(bank).and_then(|b| b.get(index)).map_or_else(Vec::new, |s| writes(&shape_points(s)))
}

static FACTORY: [FactoryPreset; 9] = [
    FactoryPreset {
        name: "Kick Pocket",
        values: &[
            ("points", 5.0),
            ("p1_x", 0.0),
            ("p1_y", 0.0),
            ("p1_bend", 0.0),
            ("p2_x", 0.08),
            ("p2_y", 0.0),
            ("p2_bend", -40.0),
            ("p3_x", 0.24),
            ("p3_y", 55.0),
            ("p3_bend", 50.0),
            ("p4_x", 0.5),
            ("p4_y", 100.0),
            ("p4_bend", 0.0),
            ("p5_x", 1.0),
            ("p5_y", 100.0),
            ("p5_bend", 0.0),
        ],
    },
    FactoryPreset {
        name: "Bass Under Kick",
        values: &[
            ("band", 1.0),
            ("split", 160.0),
            ("points", 4.0),
            ("p1_x", 0.0),
            ("p1_y", 0.0),
            ("p1_bend", -35.0),
            ("p2_x", 0.18),
            ("p2_y", 50.0),
            ("p2_bend", 45.0),
            ("p3_x", 0.5),
            ("p3_y", 100.0),
            ("p3_bend", 0.0),
            ("p4_x", 1.0),
            ("p4_y", 100.0),
            ("p4_bend", 0.0),
        ],
    },
    FactoryPreset {
        name: "Slow Breath",
        values: &[
            ("length", 2.0),
            ("mix", 80.0),
            ("points", 5.0),
            ("p1_x", 0.0),
            ("p1_y", 0.0),
            ("p1_bend", 0.0),
            ("p2_x", 0.12),
            ("p2_y", 0.0),
            ("p2_bend", -35.0),
            ("p3_x", 0.38),
            ("p3_y", 60.0),
            ("p3_bend", 40.0),
            ("p4_x", 0.75),
            ("p4_y", 100.0),
            ("p4_bend", 0.0),
            ("p5_x", 1.0),
            ("p5_y", 100.0),
            ("p5_bend", 0.0),
        ],
    },
    FactoryPreset {
        name: "Gentle Pad",
        values: &[
            ("mix", 70.0),
            ("points", 4.0),
            ("p1_x", 0.0),
            ("p1_y", 40.0),
            ("p1_bend", -30.0),
            ("p2_x", 0.2),
            ("p2_y", 72.0),
            ("p2_bend", 40.0),
            ("p3_x", 0.5),
            ("p3_y", 100.0),
            ("p3_bend", 0.0),
            ("p4_x", 1.0),
            ("p4_y", 100.0),
            ("p4_bend", 0.0),
        ],
    },
    FactoryPreset {
        name: "Offbeat Lift",
        values: &[
            ("shift", 50.0),
            ("points", 4.0),
            ("p1_x", 0.0),
            ("p1_y", 0.0),
            ("p1_bend", -35.0),
            ("p2_x", 0.18),
            ("p2_y", 50.0),
            ("p2_bend", 45.0),
            ("p3_x", 0.5),
            ("p3_y", 100.0),
            ("p3_bend", 0.0),
            ("p4_x", 1.0),
            ("p4_y", 100.0),
            ("p4_bend", 0.0),
        ],
    },
    FactoryPreset {
        name: "Hard Steps",
        values: &[
            ("length", 0.0),
            ("points", 4.0),
            ("p1_x", 0.0),
            ("p1_y", 100.0),
            ("p1_bend", 0.0),
            ("p2_x", 0.5),
            ("p2_y", 100.0),
            ("p2_bend", 0.0),
            ("p3_x", 0.5),
            ("p3_y", 0.0),
            ("p3_bend", 0.0),
            ("p4_x", 1.0),
            ("p4_y", 0.0),
            ("p4_bend", 0.0),
        ],
    },
    FactoryPreset {
        name: "Listen for the Kick",
        values: &[
            ("trigger", 1.0),
            ("threshold", -28.0),
            ("points", 5.0),
            ("p1_x", 0.0),
            ("p1_y", 0.0),
            ("p1_bend", 0.0),
            ("p2_x", 0.08),
            ("p2_y", 0.0),
            ("p2_bend", -40.0),
            ("p3_x", 0.24),
            ("p3_y", 55.0),
            ("p3_bend", 50.0),
            ("p4_x", 0.5),
            ("p4_y", 100.0),
            ("p4_bend", 0.0),
            ("p5_x", 1.0),
            ("p5_y", 100.0),
            ("p5_bend", 0.0),
        ],
    },
    FactoryPreset {
        name: "Clipped Tails",
        values: &[
            ("trigger", 1.0),
            ("key_band", 0.0),
            ("points", 4.0),
            ("p1_x", 0.0),
            ("p1_y", 100.0),
            ("p1_bend", 0.0),
            ("p2_x", 0.4),
            ("p2_y", 100.0),
            ("p2_bend", -30.0),
            ("p3_x", 0.52),
            ("p3_y", 0.0),
            ("p3_bend", 0.0),
            ("p4_x", 1.0),
            ("p4_y", 0.0),
            ("p4_bend", 0.0),
        ],
    },
    FactoryPreset {
        name: "Bar Fade",
        values: &[
            ("length", 3.0),
            ("mix", 85.0),
            ("points", 2.0),
            ("p1_x", 0.0),
            ("p1_y", 100.0),
            ("p1_bend", 20.0),
            ("p2_x", 1.0),
            ("p2_y", 0.0),
            ("p2_bend", 0.0),
        ],
    },
];

pub static DUCKER: DeviceDef = DeviceDef {
    id: "ducker",
    name: "Ducker",
    kind: PluginKind::Effect,
    category: "Dynamics",
    purpose: "Dips a sound on every beat, or whenever another track hits, along a curve you draw.",
    params: &PARAMS,
    layout: Layout {
        picker: &[],
        view: Some(View::Custom("ducker")),
        sliders: &[],
        clusters: &[],
        min_height: 220.0,
        shown_when: &[],
        fixed_width: 501.0,
        ..Layout::EMPTY
    },
    factory: &FACTORY,
    sidechain: true,
    samples: 0,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_reads_back_and_names_itself() {
        let mut values: Vec<f32> = DUCKER.params.iter().map(|p| p.default).collect();
        assert_eq!(matching_shape(&points(&values)), Some((0, 0)), "the default is the first ready curve");
        for (bank, shapes) in SHAPES.iter().enumerate() {
            for i in 0..shapes.len() {
                for (id, v) in shape_writes(bank, i) {
                    values[DUCKER.index_of(id).unwrap()] = v;
                }
                assert_eq!(matching_shape(&points(&values)), Some((bank, i)));
            }
        }
        assert_eq!(LENGTHS.len(), LENGTH_QUARTERS.len());
    }
}
