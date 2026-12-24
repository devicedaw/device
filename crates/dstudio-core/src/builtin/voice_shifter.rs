//! Voice Shifter: a voice's pitch and formants moved apart from each other, snapped to a set of
//! notes, or held on one.

use super::*;
use crate::device::PluginKind;
use crate::model::ProjectKey;
use crate::scale::ScaleKey;

pub const ID: &str = "voice-shifter";
pub const MODE: usize = 0;
pub const PITCH: usize = 2;
pub const FORMANT: usize = 3;
pub const AIR: usize = 4;
pub const MIX: usize = 5;
pub const NOTES: usize = 6;
pub const NOTES_FOLLOW: usize = 7;

/// Values of Mode.
pub const TRANSPOSE: i32 = 0;
pub const KEY: i32 = 1;
pub const ROBOT: i32 = 2;

/// Engine readouts: whether a pitch was heard, the sung MIDI pitch, the shift in semitones and
/// the MIDI pitch the voice is taken to.
pub const READ_VOICED: usize = 0;
pub const READ_PITCH: usize = 1;

/// Every pitch class.
pub const ALL_NOTES: u32 = 0xFFF;

pub static VOICE_SHIFTER: DeviceDef = DeviceDef {
    id: ID,
    name: "Voice Shifter",
    kind: PluginKind::Effect,
    category: "Pitch",
    purpose: "Changes a voice: its pitch and its size (formants) apart from each other, on the notes of the key, or held on one note like a robot.",
    params: &[
        ParamDef::choice("mode", "Mode", &["Transpose", "Key", "Robot"], 0)
            .help("Transpose moves the voice by Pitch; Key first takes it to the nearest lit note; Robot holds it on one note."),
        ParamDef::choice("link", "Link", OFF_ON, 0).help("The formants move along with the pitch, as when a tape runs faster."),
        ParamDef::new("pitch", "Pitch", -24.0, 24.0, 0.0, LINEAR, "st", Format::SignedBareZero(0))
            .step(1.0)
            .help("How far the voice is moved; in Robot, the note above C."),
        ParamDef::new("formant", "Formant", -12.0, 12.0, 0.0, LINEAR, "st", Format::SignedBareZero(0))
            .step(1.0)
            .help("Makes the voice sound smaller (up) or larger (down) without changing its notes."),
        ParamDef::new("air", "Air", 0.0, 100.0, 0.0, LINEAR, "%", Format::Percent).help("Breath added over the voice's upper range."),
        ParamDef::new("mix", "Mix", 0.0, 100.0, 100.0, LINEAR, "%", Format::Percent).help("Blend of the changed and the original voice."),
        ParamDef::new("notes", "Notes", 0.0, ALL_NOTES as f32, ALL_NOTES as f32, LINEAR, "", Format::Plain(0))
            .step(1.0)
            .not_automatable()
            .help("The notes Key may pick, one bit for each from C (1) to B (2048)."),
        ParamDef::choice("notes_follow", "Follow Key", OFF_ON, 1).not_automatable().help("Take the notes from the project's key."),
    ],
    layout: Layout {
        picker: &[Control::Menu("mode"), Control::Toggle("link")],
        view: Some(View::Custom(ID)),
        clusters: &[&[Control::Knob("pitch"), Control::Knob("formant"), Control::Knob("air"), Control::Knob("mix")]],
        min_height: 202.0,
        fixed_width: 316.0,
        ..Layout::EMPTY
    },
    factory: &[
        FactoryPreset { name: "Small Creature", values: &[("pitch", 7.0), ("formant", 6.0)] },
        FactoryPreset { name: "Giant", values: &[("pitch", -5.0), ("formant", -5.0)] },
        FactoryPreset { name: "Octave Below", values: &[("pitch", -12.0), ("mix", 50.0)] },
        FactoryPreset { name: "Close Whisper", values: &[("formant", -1.0), ("air", 70.0)] },
        FactoryPreset { name: "Chest Voice", values: &[("formant", -3.0)] },
        FactoryPreset { name: "Locked to the Key", values: &[("mode", 1.0)] },
        FactoryPreset { name: "Upper Harmony", values: &[("mode", 1.0), ("pitch", 12.0), ("formant", 2.0), ("mix", 40.0)] },
        FactoryPreset { name: "One Note Machine", values: &[("mode", 2.0), ("formant", -2.0)] },
    ],
    sidechain: false,
    samples: 0,
};

/// The notes Key picks from, as a mask from C: those set on the device, or while it follows the
/// project's key the notes of its scale (every note without a key).
pub fn notes(device: &Device, project: Option<ProjectKey>) -> u32 {
    if !follows(device) {
        return VOICE_SHIFTER.value(device, &VOICE_SHIFTER.params[NOTES]).round() as u32 & ALL_NOTES;
    }
    let Some(key) = project else { return ALL_NOTES };
    let key = ScaleKey::from_project(Some(key));
    (0..12).filter(|p| key.contains(*p)).fold(0, |mask, p| mask | 1 << p)
}

/// Whether the notes come from the project's key.
pub fn follows(device: &Device) -> bool {
    VOICE_SHIFTER.value(device, &VOICE_SHIFTER.params[NOTES_FOLLOW]) >= 0.5
}

/// The values the engine runs with: the device's, with the notes it picks from.
pub(super) fn engine_values(device: &mut Device, project: Option<ProjectKey>) {
    device.params.insert("notes".into(), notes(device, project) as f32);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_come_from_the_key_until_they_are_set_by_hand() {
        let mut d = VOICE_SHIFTER.instantiate();
        assert_eq!(notes(&d, None), ALL_NOTES);
        let g_major = Some(ProjectKey { root: 7, minor: false });
        assert_eq!(notes(&d, g_major), 0b1010_1101_0101, "G A B C D E F#");
        assert_eq!(engine_device(&d, g_major).params.get("notes"), Some(&(0b1010_1101_0101 as f32)));
        d.params.insert("notes_follow".into(), 0.0);
        d.params.insert("notes".into(), 5.0);
        assert_eq!(notes(&d, g_major), 5);
    }
}
