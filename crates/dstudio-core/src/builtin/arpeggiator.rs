//! Arpeggiator: a note effect. It plays the keys held on the track one after
//! the other into the instrument behind it, in a pattern of up to 32 steps.
//!
//! Lane storage: step n keeps its velocity, octave, gate, chance and swing in
//! `v{n}`, `o{n}`, `g{n}`, `c{n}` and `s{n}`, and `t{n}` ties it into the next
//! step. Gate, chance and swing are percent of their dials, which is how the
//! panel draws them. They are not automatable; the dials are.
//!
//! The scale of the Snap and Climb modes is the project's while `keySync` is
//! on, else `root` and `scale`. The engine only reads `notes`, the pitch
//! classes of that scale as bits, which [`engine_values`] fills in.

use super::*;
use crate::device::PluginKind;
use crate::model::ProjectKey;
use crate::scale::{ROOTS, SCALES, ScaleKey};

pub const ID: &str = "arpeggiator";
pub const MAX_STEPS: usize = 32;
pub const PATTERNS: &[&str] = &[
    "Up",
    "Down",
    "Up & down",
    "Down & up",
    "Up & down repeat",
    "Down & up repeat",
    "Converge",
    "Diverge",
    "Random",
    "Thumb",
    "Pinky",
    "Chord",
    "As played",
];
pub const MODES: &[&str] = &["Held", "Snap", "Climb"];

// Parameter indexes (engine order).
pub const PATTERN: usize = 0;
pub const RATE: usize = 1;
pub const OCTAVE_COUNT: usize = 2;
pub const REPEATS: usize = 3;
pub const LATCH: usize = 4;
pub const RETRIGGER: usize = 5;
pub const STEPS: usize = 6;
pub const GATE: usize = 7;
pub const SWING: usize = 8;
pub const CHANCE: usize = 9;
pub const MODE: usize = 10;
pub const KEY_SYNC: usize = 11;
pub const ROOT: usize = 12;
pub const SCALE: usize = 13;
pub const LOW: usize = 15;
pub const HIGH: usize = 16;

/// A row of step values the panel shows one at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lane {
    #[default]
    Velocity,
    Octave,
    Gate,
    Chance,
    Swing,
}

impl Lane {
    pub const ALL: [Lane; 5] = [Lane::Velocity, Lane::Octave, Lane::Gate, Lane::Chance, Lane::Swing];

    pub fn name(self) -> &'static str {
        ["Velocity", "Octave", "Gate", "Chance", "Swing"][self as usize]
    }
    /// Parameter index of step `i`'s value.
    pub fn param(self, i: usize) -> usize {
        17 + self as usize * MAX_STEPS + i.min(MAX_STEPS - 1)
    }
    /// The dial its values are percent of.
    pub fn dial(self) -> Option<usize> {
        match self {
            Lane::Gate => Some(GATE),
            Lane::Chance => Some(CHANCE),
            Lane::Swing => Some(SWING),
            _ => None,
        }
    }
}

/// Parameter index of step `i`'s tie into the next one.
pub fn tie(i: usize) -> usize {
    17 + 5 * MAX_STEPS + i.min(MAX_STEPS - 1)
}

macro_rules! arpeggiator_params {
    ($($n:literal)*) => {
        [
            ParamDef::choice("pattern", "Pattern", PATTERNS, 2).help("The order the held notes play in."),
            ParamDef::choice("rate", "Rate", DIVISIONS, 14).help("Length of one step as a note value."),
            ParamDef::new("octaves", "Octaves", 1.0, 4.0, 2.0, LINEAR, "", Format::Plain(0)).step(1.0).help("How many octaves the pattern climbs through."),
            ParamDef::new("repeats", "Repeats", 1.0, 8.0, 1.0, LINEAR, "", Format::Plain(0)).step(1.0).help("How often each note plays before the next one."),
            ParamDef::choice("latch", "Latch", &["Off", "On"], 0).help("Keeps a chord playing after its keys are let go, until the next one."),
            ParamDef::choice("retrigger", "Retrigger", &["Off", "On"], 1)
                .help("On: a new chord starts the pattern over. Off: the steps stay on the song's grid."),
            ParamDef::new("steps", "Steps", 1.0, MAX_STEPS as f32, 16.0, LINEAR, "", Format::Plain(0)).step(1.0).help("Number of steps before the lanes repeat."),
            ParamDef::new("gate", "Gate", 0.0, 100.0, 85.0, LINEAR, "%", Format::Percent0).help("How long the notes are, as a part of their step."),
            ParamDef::new("swing", "Swing", 0.0, 75.0, 0.0, LINEAR, "%", Format::Percent0).help("How late every second step comes, as a part of a step."),
            ParamDef::new("chance", "Chance", 0.0, 100.0, 100.0, LINEAR, "%", Format::Percent0).help("How likely each step is to play."),
            ParamDef::choice("mode", "Mode", MODES, 0)
                .help("Held plays the keys as they are, Snap moves them onto the scale, Climb walks up the scale from the lowest one."),
            ParamDef::choice("keySync", "Key Sync", &["Off", "On"], 1).help("Uses the project's key for Snap and Climb."),
            ParamDef::choice("root", "Root", &ROOTS, 0).help("Root of the scale while Key Sync is off."),
            ParamDef::choice("scale", "Scale", &SCALES, 0).help("Scale type while Key Sync is off."),
            ParamDef::new("notes", "Scale Notes", 0.0, 4095.0, 2741.0, LINEAR, "", Format::Plain(0)).step(1.0).internal()
                .help("The scale's pitch classes as bits; follows Key Sync, Root and Scale."),
            ParamDef::new("low", "Lowest Note", 0.0, 127.0, 36.0, LINEAR, "", Format::Note).step(1.0).not_automatable()
                .help("Notes below come in by octaves."),
            ParamDef::new("high", "Highest Note", 0.0, 127.0, 96.0, LINEAR, "", Format::Note).step(1.0).not_automatable()
                .help("Notes above come in by octaves."),
            $(ParamDef::new(concat!("v", $n), concat!("Step ", $n, " Velocity"), 0.0, 100.0, 100.0, LINEAR, "%", Format::Percent0)
                .internal().help("Loudness of this step, as a part of the key's."),)*
            $(ParamDef::new(concat!("o", $n), concat!("Step ", $n, " Octave"), -2.0, 2.0, 0.0, LINEAR, "", Format::Plain(0)).step(1.0)
                .internal().help("Octaves this step plays higher or lower."),)*
            $(ParamDef::new(concat!("g", $n), concat!("Step ", $n, " Gate"), 0.0, 100.0, 100.0, LINEAR, "%", Format::Percent)
                .internal().help("Length of this step, as a part of Gate."),)*
            $(ParamDef::new(concat!("c", $n), concat!("Step ", $n, " Chance"), 0.0, 100.0, 100.0, LINEAR, "%", Format::Percent)
                .internal().help("Likelihood of this step, as a part of Chance."),)*
            $(ParamDef::new(concat!("s", $n), concat!("Step ", $n, " Swing"), 0.0, 100.0, 100.0, LINEAR, "%", Format::Percent)
                .internal().help("Lateness of this step, as a part of Swing."),)*
            $(ParamDef::choice(concat!("t", $n), concat!("Step ", $n, " Tie"), &["Off", "On"], 0)
                .internal().help("Holds this step's note through the next step."),)*
        ]
    };
}

static PARAMS: [ParamDef; 17 + 6 * MAX_STEPS] =
    arpeggiator_params!(1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32);

/// The scale Snap and Climb use: the project's (C major without one) or the device's own.
pub fn scale_key(device: &Device, project: Option<ProjectKey>) -> ScaleKey {
    let v = |i: usize| ARPEGGIATOR.value(device, &PARAMS[i]).round() as u8;
    if v(KEY_SYNC) > 0 { ScaleKey::from_project(project) } else { ScaleKey { root: v(ROOT), kind: v(SCALE) } }
}

/// The values the engine runs with: the device's, with `notes` from its scale.
pub(super) fn engine_values(device: &mut Device, project: Option<ProjectKey>) {
    let key = scale_key(device, project);
    let notes = (0..12).filter(|p| key.contains(*p)).fold(0u32, |m, p| m | 1 << p);
    device.params.insert("notes".into(), notes as f32);
}

pub static ARPEGGIATOR: DeviceDef = DeviceDef {
    id: ID,
    name: "Arpeggiator",
    kind: PluginKind::Effect,
    category: super::MIDI_CATEGORY,
    purpose: "Plays held chords note by note into the instrument, in a pattern of steps with their own loudness, octave, length, chance and swing.",
    params: &PARAMS,
    layout: Layout {
        picker: &[],
        view: Some(View::Custom(ID)),
        sliders: &[],
        clusters: &[],
        faces: &[],
        min_height: 220.0,
        shown_when: &[],
        fixed_width: 823.0,
        ..Layout::EMPTY
    },
    factory: &[
        FactoryPreset { name: "Plain Sixteenths", values: &[("pattern", 0.0), ("rate", 14.0), ("octaves", 2.0), ("gate", 70.0)] },
        FactoryPreset {
            name: "Offbeat Pluck",
            values: &[
                ("pattern", 2.0),
                ("rate", 14.0),
                ("octaves", 1.0),
                ("steps", 8.0),
                ("gate", 45.0),
                ("v1", 45.0),
                ("v2", 60.0),
                ("v4", 60.0),
                ("v5", 45.0),
                ("v6", 60.0),
                ("v8", 80.0),
            ],
        },
        FactoryPreset {
            name: "Long and Short",
            values: &[
                ("pattern", 0.0),
                ("rate", 11.0),
                ("steps", 8.0),
                ("gate", 90.0),
                ("t1", 1.0),
                ("g3", 40.0),
                ("t5", 1.0),
                ("g7", 40.0),
                ("g8", 40.0),
            ],
        },
        FactoryPreset {
            name: "Lazy Shuffle",
            values: &[
                ("pattern", 4.0),
                ("rate", 14.0),
                ("octaves", 1.0),
                ("steps", 8.0),
                ("gate", 60.0),
                ("swing", 33.0),
                ("v2", 65.0),
                ("v4", 65.0),
                ("v6", 65.0),
                ("v8", 65.0),
            ],
        },
        FactoryPreset {
            name: "Octave Hops",
            values: &[
                ("pattern", 0.0),
                ("rate", 14.0),
                ("octaves", 1.0),
                ("steps", 4.0),
                ("gate", 55.0),
                ("o2", 1.0),
                ("o4", 2.0),
                ("v2", 75.0),
                ("v4", 70.0),
            ],
        },
        FactoryPreset {
            name: "Triplet Cascade",
            values: &[
                ("pattern", 1.0),
                ("rate", 15.0),
                ("octaves", 3.0),
                ("steps", 12.0),
                ("gate", 80.0),
                ("v2", 70.0),
                ("v3", 55.0),
                ("v5", 70.0),
                ("v6", 55.0),
                ("v8", 70.0),
                ("v9", 55.0),
                ("v11", 70.0),
                ("v12", 55.0),
            ],
        },
        FactoryPreset {
            name: "Scale Stairs",
            values: &[("pattern", 2.0), ("rate", 14.0), ("octaves", 2.0), ("mode", 2.0), ("gate", 75.0)],
        },
        FactoryPreset {
            name: "Scattered Rain",
            values: &[("pattern", 8.0), ("rate", 14.0), ("octaves", 3.0), ("gate", 35.0), ("chance", 65.0), ("mode", 1.0)],
        },
        FactoryPreset { name: "Pedal Bass", values: &[("pattern", 9.0), ("rate", 11.0), ("octaves", 1.0), ("gate", 65.0), ("high", 71.0)] },
        FactoryPreset {
            name: "Stab Gate",
            values: &[
                ("pattern", 11.0),
                ("rate", 14.0),
                ("octaves", 1.0),
                ("steps", 16.0),
                ("gate", 50.0),
                ("c2", 0.0),
                ("c3", 0.0),
                ("c5", 0.0),
                ("c6", 0.0),
                ("c8", 0.0),
                ("c10", 0.0),
                ("c12", 0.0),
                ("c13", 0.0),
                ("c16", 0.0),
            ],
        },
        FactoryPreset {
            name: "Slow Bloom",
            values: &[("pattern", 6.0), ("rate", 8.0), ("octaves", 2.0), ("gate", 100.0), ("latch", 1.0), ("steps", 8.0)],
        },
        FactoryPreset {
            name: "Double Tap",
            values: &[("pattern", 0.0), ("rate", 16.0), ("octaves", 2.0), ("repeats", 2.0), ("gate", 60.0), ("steps", 2.0), ("v2", 60.0)],
        },
    ],
    sidechain: false,
    samples: 0,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lanes_and_dials_find_their_parameters() {
        for (lane, first, last) in [
            (Lane::Velocity, "v1", "v32"),
            (Lane::Octave, "o1", "o32"),
            (Lane::Gate, "g1", "g32"),
            (Lane::Chance, "c1", "c32"),
            (Lane::Swing, "s1", "s32"),
        ] {
            assert_eq!((PARAMS[lane.param(0)].id, PARAMS[lane.param(31)].id), (first, last));
        }
        assert_eq!((PARAMS[tie(0)].id, PARAMS[tie(31)].id), ("t1", "t32"));
        assert_eq!([PARAMS[STEPS].id, PARAMS[KEY_SYNC].id, PARAMS[LOW].id, PARAMS[HIGH].id], ["steps", "keySync", "low", "high"]);
        assert_eq!(DIVISIONS[PARAMS[RATE].default as usize], "1/16");
    }

    #[test]
    fn the_engine_gets_the_scale_in_force() {
        let mut d = ARPEGGIATOR.instantiate();
        let notes = |d: &Device, key| engine_device(d, key).params["notes"];
        assert_eq!(notes(&d, None), 2741.0, "C major");
        let a_minor = Some(ProjectKey { root: 9, minor: true });
        assert_eq!(notes(&d, a_minor), 2741.0, "the same notes");
        d.params.insert("keySync".into(), 0.0);
        d.params.insert("root".into(), 3.0); // D
        d.params.insert("scale".into(), 11.0); // major pentatonic
        assert_eq!(notes(&d, a_minor), f32::from(1u16 << 2 | 1 << 4 | 1 << 6 | 1 << 9 | 1 << 11));
        assert_eq!(d.params["notes"], ARPEGGIATOR.param("notes").unwrap().default, "only the engine's copy changes");
    }
}
