//! Weave: replays what has just been played, rearranged in one of twelve styles in four families.
//!
//! Amount and Length mean something else in every style: how many loops and how long, how many
//! grains and of what size. The laws are those of engine/src/devices/weave_styles.hpp.

use super::*;
use crate::device::PluginKind;

/// The styles in families of three, in the order of their parameter's values.
pub const FAMILIES: [&str; 4] = ["Loops", "Clouds", "Cuts", "Taps"];
pub const STYLES: &[&str] =
    &["Stack", "Shuffle", "Bend", "Mist", "Drone", "Cascade", "Stutter", "Swap", "Ladder", "Echoes", "Skip", "Prism"];
pub const STACK: usize = 0;
pub const SHUFFLE: usize = 1;
pub const BEND: usize = 2;
pub const MIST: usize = 3;
pub const DRONE: usize = 4;
pub const CASCADE: usize = 5;
pub const STUTTER: usize = 6;
pub const SWAP: usize = 7;
pub const LADDER: usize = 8;
pub const ECHOES: usize = 9;
pub const SKIP: usize = 10;
pub const PRISM: usize = 11;

pub const TIMES: &[&str] = &["1/1", "1/2.", "1/2", "1/4.", "1/4", "1/8.", "1/8", "1/16.", "1/16", "1/32"];
/// Their lengths in quarter notes.
pub const TIME_BEATS: [f32; 10] = [4.0, 3.0, 2.0, 1.5, 1.0, 0.75, 0.5, 0.375, 0.25, 0.125];
pub const OCTAVES: &[&str] = &["Unison", "Up", "Down", "Up + Down"];
const COLORS: &[&str] = &["Clean", "Crush", "Filter", "Warm"];
const SPACES: &[&str] = &["Room", "Hall", "Plate", "Haze"];

/// Readouts: the input's peak, then per voice how far back it reads (s), its pitch (st), its level.
pub const SHOWN: usize = 12;

/// Whole steps in a loop of Stack and Bend, and in what Shuffle picks from. `t` is Length, 0 .. 1.
pub fn loop_steps(style: usize, t: f32) -> i32 {
    whole(1.0 + 15.0 * if style == SHUFFLE { t } else { t.powf(1.585) })
}
pub fn stack_loops(t: f32) -> i32 {
    (1.0 + 3.0 * t + 1e-4) as i32
}
pub fn bend_semitones(t: f32) -> f32 {
    12.0 * t.powf(1.78)
}
/// Grains a second, and a grain's length in seconds.
pub fn mist_rate(t: f32) -> f32 {
    3.0 + 47.0 * t * t
}
pub fn mist_seconds(t: f32) -> f32 {
    0.03 + 6.0 * t * t
}
pub fn drone_spread(t: f32) -> f32 {
    (0.5 * t).max(0.01)
}
/// How long a drone hangs in seconds; for ever at 1.
pub fn drone_seconds(t: f32) -> f32 {
    0.4 + 14.0 * t * t
}
pub fn cascade_copies(t: f32) -> i32 {
    whole(2.0 + 10.0 * t)
}
pub fn cascade_gain(t: f32) -> f32 {
    0.55 + 0.405 * t
}
/// Stutter's slices: the length in steps, its text, and whether a run halves it on the way.
pub const STUTTER_SIZES: [(f32, &str, bool); 5] =
    [(0.5, "1/2", false), (1.0 / 3.0, "1/3", false), (0.25, "1/4", false), (0.125, "1/8", false), (0.25, "1/4\u{2013}1/8", true)];
pub fn stutter_size(t: f32) -> usize {
    ((5.0 * t) as usize).min(4)
}
pub fn stutter_times(t: f32) -> i32 {
    whole(2.0 + 14.0 * t)
}
pub fn swap_kinds(t: f32) -> i32 {
    (1.0 + 3.0 * t + 1e-4) as i32
}
pub fn swap_chance(t: f32) -> f32 {
    0.08 + 0.62 * t
}
/// Ladder's notes in semitones.
pub const LADDER_NOTES: [f32; 8] = [0.0, 5.0, 7.0, 12.0, 17.0, 19.0, 24.0, 12.0];
pub fn ladder_notes(t: f32) -> i32 {
    whole(2.0 + 6.0 * t)
}
pub fn ladder_length(t: f32) -> f32 {
    0.3 + 1.3 * t
}
pub fn tap_count(style: usize, t: f32) -> i32 {
    whole(if style == SKIP { 2.0 + 6.0 * t } else { 1.0 + 7.0 * t })
}
/// How much of the last tap goes round again.
pub fn tap_feedback(style: usize, t: f32) -> f32 {
    t * match style {
        ECHOES => 0.85,
        SKIP => 0.7,
        _ => 0.6,
    }
}
/// Steps back of tap `k`.
pub fn tap_step(style: usize, k: usize) -> f32 {
    const UNEVEN: [f32; 8] = [0.75, 1.5, 2.5, 3.25, 4.5, 5.25, 6.25, 7.5];
    if style == SKIP { UNEVEN[k] } else { (k + 1) as f32 }
}
/// Semitones of Prism's tap `k`; `octaves` is the parameter's value.
pub fn prism_semitones(octaves: usize, k: usize) -> f32 {
    match octaves {
        1 => 12.0,
        2 => -12.0,
        _ if k.is_multiple_of(2) => 12.0,
        _ => -12.0,
    }
}

fn whole(v: f32) -> i32 {
    (v + 0.5).floor() as i32
}

/// How many steps back a style reads, for the panel.
pub fn reach(style: usize, amount: f32, length: f32, step_seconds: f32) -> f32 {
    match style {
        STACK | BEND | SHUFFLE => (loop_steps(style, length) + 1) as f32,
        MIST => mist_seconds(length) / step_seconds.max(1e-3) + 2.0,
        DRONE => 4.0,
        CASCADE => 2.0,
        STUTTER => (stutter_times(length) + 1) as f32 * STUTTER_SIZES[stutter_size(amount)].0,
        SWAP if swap_kinds(amount) == 4 => 3.0,
        SWAP | LADDER => 2.0,
        _ => tap_step(style, tap_count(style, amount) as usize - 1),
    }
}

fn count(n: i32, one: &str, many: &str) -> Option<String> {
    Some(format!("{n} {}", if n == 1 { one } else { many }))
}

fn percent(t: f32) -> Option<String> {
    Some(format!("{}%", (100.0 * t).round()))
}

fn seconds(s: f32) -> String {
    if s < 1.0 { format!("{:.0} ms", s * 1000.0) } else { format!("{s:.2} s") }
}

fn amount_text(style: usize, octaves: usize, t: f32) -> Option<String> {
    match style {
        STACK => count(stack_loops(t), "loop", "loops"),
        SHUFFLE => percent(t),
        BEND => {
            let sign = ["\u{2212}", "+", "\u{2212}", "\u{b1}"][octaves.min(3)];
            Some(format!("{sign}{:.1} st", bend_semitones(t)))
        }
        MIST => Some(format!("{:.0}/s", mist_rate(t))),
        DRONE => Some(format!("\u{b1}{:.0}%", 100.0 * drone_spread(t))),
        CASCADE => count(cascade_copies(t), "copy", "copies"),
        STUTTER => Some(format!("{} step", STUTTER_SIZES[stutter_size(t)].1)),
        SWAP => count(swap_kinds(t), "kind", "kinds"),
        LADDER => count(ladder_notes(t), "note", "notes"),
        _ => count(tap_count(style, t), "tap", "taps"),
    }
}

fn length_text(style: usize, t: f32) -> Option<String> {
    match style {
        STACK | SHUFFLE | BEND => count(loop_steps(style, t), "step", "steps"),
        MIST => Some(seconds(mist_seconds(t))),
        DRONE if t >= 1.0 => Some("Forever".into()),
        DRONE => Some(seconds(drone_seconds(t))),
        CASCADE => Some(format!("\u{2212}{:.1} dB", -20.0 * cascade_gain(t).log10())),
        STUTTER => count(stutter_times(t), "time", "times"),
        SWAP => percent(swap_chance(t)),
        LADDER => Some(format!("{:.1} step", ladder_length(t))),
        _ => percent(tap_feedback(style, t)),
    }
}

/// Values of the parameters Amount and Length depend on.
fn state(def: &DeviceDef, d: &Device) -> (usize, usize) {
    let index = |id: &str| def.param(id).map_or(0, |p| def.value(d, p).round() as usize);
    (index("style").min(STYLES.len() - 1), index("octaves"))
}

pub(super) static BEHAVIOR: Behavior = Behavior {
    text: |def, d, p, v| {
        let (style, octaves) = state(def, d);
        match p.id {
            "amount" => amount_text(style, octaves, v / 100.0),
            "length" => length_text(style, v / 100.0),
            _ => None,
        }
    },
    // The value whose text comes closest to the number typed.
    read: |def, d, p, text| {
        let (style, octaves) = state(def, d);
        let number = |t: &str| -> Option<f32> {
            let digits: String = t.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit() || *c == '.').collect();
            let v: f32 = digits.parse().ok()?;
            Some(if t.contains("ms") { v / 1000.0 } else { v })
        };
        let shown = |t: f32| match p.id {
            "amount" if style != STUTTER => amount_text(style, octaves, t),
            "length" => length_text(style, t),
            _ => None,
        };
        let wanted = number(text)?;
        (0..=100)
            .filter_map(|i| Some((i as f32, (number(&shown(i as f32 / 100.0)?)? - wanted).abs())))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(v, _)| v)
    },
    ..Behavior::NONE
};

pub static WEAVE: DeviceDef = DeviceDef {
    id: "weave",
    name: "Weave",
    kind: PluginKind::Effect,
    category: "Reverb & Delay",
    purpose: "Plays back what it has just heard in another order: loops, clouds, cuts and echoes, all in time with the song.",
    params: &[
        ParamDef::choice("style", "Style", STYLES, 0).help("How the last few steps come back."),
        ParamDef::new("amount", "Amount", 0.0, 100.0, 50.0, LINEAR, "%", Format::Percent)
            .help("The style's first setting: how many loops, grains, notes or echoes, or how far it bends."),
        ParamDef::new("length", "Length", 0.0, 100.0, 50.0, LINEAR, "%", Format::Percent)
            .help("The style's second setting: how long a loop or grain is, or how long the echoes last."),
        ParamDef::choice("time", "Time", TIMES, 6).help("Length of a step."),
        ParamDef::new("smooth", "Smooth", 0.0, 100.0, 70.0, LINEAR, "%", Format::Percent)
            .help("Soft crossfades between the pieces, or hard cuts at 0 %."),
        ParamDef::choice("octaves", "Octaves", OCTAVES, 0).help("Plays the pieces an octave up, down or both."),
        ParamDef::choice("reverse", "Reverse", OFF_ON, 0).help("Plays the pieces backwards."),
        ParamDef::choice("hold", "Hold", OFF_ON, 0).help("Stops recording and goes on with what is there."),
        ParamDef::choice("color", "Color", COLORS, 0).help("Leaves the pieces clean, or makes them gritty, thin or warm."),
        ParamDef::new("wobble", "Wobble", 0.0, 100.0, 0.0, LINEAR, "%", Format::Percent)
            .help("Slow drift of the pitch, as on a worn tape."),
        ParamDef::new("wobble_rate", "Wobble Rate", 0.1, 8.0, 1.0, Taper::Log, "Hz", Format::Rate)
            .label("Rate")
            .help("Speed of the Wobble."),
        ParamDef::new("width", "Width", 0.0, 100.0, 60.0, LINEAR, "%", Format::Percent).help("Spreads the pieces to the left and right."),
        ParamDef::new("tone", "Tone", -100.0, 100.0, 0.0, LINEAR, "%", Format::Percent).help("Darker or brighter."),
        ParamDef::new("space", "Space", 0.0, 100.0, 20.0, LINEAR, "%", Format::Percent).help("Reverb on the pieces."),
        ParamDef::choice("space_mode", "Space Mode", SPACES, 1).label("Mode").help("The kind of reverb."),
        ParamDef::new("mix", "Mix", 0.0, 100.0, 50.0, LINEAR, "%", Format::Percent).help("The pieces against the dry sound."),
        ParamDef::choice("mix_lock", "Mix Lock", OFF_ON, 0).locks(&["mix"]).help("Keep Mix when loading presets."),
        ParamDef::new("output", "Output", -24.0, 12.0, 0.0, LINEAR, "dB", Format::Db).help("Output level."),
    ],
    layout: Layout {
        picker: &[
            Control::Dropdown("style"),
            Control::Dropdown("time"),
            Control::Dropdown("octaves"),
            Control::Dropdown("color"),
            Control::Toggle("reverse"),
            Control::Toggle("hold"),
        ],
        view: Some(View::Custom("weave")),
        sliders: &[Control::Slider("mix")],
        clusters: &[&[
            Control::Knob("amount"),
            Control::Knob("length"),
            Control::Knob("smooth"),
            Control::Knob("wobble"),
            Control::Knob("tone"),
            Control::Knob("space"),
            Control::Knob("width"),
        ]],
        min_height: 220.0,
        shown_when: &[],
        fixed_width: 624.0,
        spread_dials: true,
        ..Layout::EMPTY
    },
    factory: &[
        FactoryPreset { name: "Two High", values: &[("octaves", 1.0), ("amount", 40.0), ("length", 35.0), ("space", 30.0), ("mix", 35.0)] },
        FactoryPreset { name: "Slow Twin", values: &[("octaves", 2.0), ("length", 60.0), ("tone", -20.0), ("smooth", 85.0)] },
        FactoryPreset {
            name: "One Bar Again",
            values: &[("amount", 0.0), ("length", 65.0), ("smooth", 20.0), ("space", 0.0), ("mix", 60.0)],
        },
        FactoryPreset {
            name: "Lost Order",
            values: &[("style", 1.0), ("amount", 65.0), ("length", 65.0), ("time", 8.0), ("smooth", 10.0), ("space", 10.0), ("mix", 80.0)],
        },
        FactoryPreset {
            name: "Tape Runs Out",
            values: &[("style", 2.0), ("amount", 75.0), ("length", 55.0), ("color", 3.0), ("wobble", 25.0), ("mix", 70.0)],
        },
        FactoryPreset {
            name: "Morning Fog",
            values: &[
                ("style", 3.0),
                ("amount", 55.0),
                ("length", 40.0),
                ("smooth", 100.0),
                ("width", 95.0),
                ("space", 55.0),
                ("space_mode", 3.0),
            ],
        },
        FactoryPreset {
            name: "Endless Chord",
            values: &[("style", 4.0), ("length", 90.0), ("smooth", 100.0), ("tone", -15.0), ("space", 45.0), ("mix", 60.0)],
        },
        FactoryPreset {
            name: "Down the Stairwell",
            values: &[("style", 5.0), ("amount", 60.0), ("length", 60.0), ("octaves", 2.0), ("space", 40.0), ("space_mode", 0.0)],
        },
        FactoryPreset {
            name: "Stuck Key",
            values: &[("style", 6.0), ("amount", 45.0), ("length", 30.0), ("smooth", 5.0), ("space", 0.0), ("width", 20.0), ("mix", 100.0)],
        },
        FactoryPreset {
            name: "Backs and Fronts",
            values: &[("style", 7.0), ("amount", 80.0), ("length", 70.0), ("time", 8.0), ("smooth", 15.0), ("mix", 85.0)],
        },
        FactoryPreset {
            name: "Climbing Fifths",
            values: &[("style", 8.0), ("amount", 70.0), ("length", 40.0), ("time", 8.0), ("space", 35.0), ("mix", 45.0)],
        },
        FactoryPreset {
            name: "Dusty Repeats",
            values: &[("style", 9.0), ("amount", 40.0), ("length", 55.0), ("color", 1.0), ("tone", -25.0), ("wobble", 15.0), ("mix", 40.0)],
        },
        FactoryPreset {
            name: "Off the Grid",
            values: &[("style", 10.0), ("amount", 70.0), ("length", 45.0), ("time", 6.0), ("mix", 45.0)],
        },
        FactoryPreset {
            name: "Glass Octaves",
            values: &[
                ("style", 11.0),
                ("amount", 60.0),
                ("length", 50.0),
                ("tone", 20.0),
                ("space", 50.0),
                ("space_mode", 2.0),
                ("mix", 40.0),
            ],
        },
    ],
    sidechain: false,
    samples: 0,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amount_and_length_read_as_the_style_uses_them() {
        let mut d = WEAVE.instantiate();
        let (amount, length) = (WEAVE.param("amount").unwrap(), WEAVE.param("length").unwrap());
        for (style, a, l) in [
            (STACK, "2 loops", "6 steps"),
            (SHUFFLE, "50%", "9 steps"),
            (BEND, "\u{2212}3.5 st", "6 steps"),
            (MIST, "15/s", "1.53 s"),
            (DRONE, "\u{b1}25%", "3.90 s"),
            (CASCADE, "7 copies", "\u{2212}2.5 dB"),
            (STUTTER, "1/4 step", "9 times"),
            (SWAP, "2 kinds", "39%"),
            (LADDER, "5 notes", "0.9 step"),
            (ECHOES, "5 taps", "43%"),
            (SKIP, "5 taps", "35%"),
            (PRISM, "5 taps", "30%"),
        ] {
            d.params.insert("style".into(), style as f32);
            assert_eq!(WEAVE.text(&d, amount, 50.0), a, "{}", STYLES[style]);
            assert_eq!(WEAVE.text(&d, length, 50.0), l, "{}", STYLES[style]);
            // What is typed comes back as that text.
            if style != STUTTER {
                let v = WEAVE.parse_of(&d, amount, a).unwrap();
                assert_eq!(WEAVE.text(&d, amount, v), a, "{}", STYLES[style]);
            }
        }
        d.params.insert("style".into(), DRONE as f32);
        assert_eq!(WEAVE.text(&d, length, 100.0), "Forever");
    }
}
