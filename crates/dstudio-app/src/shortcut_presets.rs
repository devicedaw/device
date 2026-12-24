//! Shortcut presets (Settings › Shortcuts › Preset): the keys other DAWs use for the same
//! actions, so people can keep their habits. A preset is the default keymap with these
//! actions' keys replaced (an empty list leaves the action unmapped); the user's own
//! changes go on top of the chosen preset.

/// One preset: its name and the actions whose keys differ from the defaults.
pub struct Preset {
    pub name: &'static str,
    pub keys: &'static [(&'static str, &'static [&'static str])],
}

/// Logic Pro and GarageBand share their keys.
const LOGIC: &[(&str, &[&str])] = &[
    ("transport.record", &["r", "*"]),
    ("transport.loop_selection", &["primary+u"]),
    ("transport.loop_toggle", &["c"]),
    ("transport.metronome", &["k"]),
    ("transport.tap_tempo", &[]),
    ("clip.split_at_range", &["primary+alt+t"]),
    ("clip.split_at_marker", &["primary+t"]),
    ("clip.reverse", &["ctrl+shift+r"]),
    ("clip.bounce_to_track", &["ctrl+b"]),
    ("fx.duplicate", &["primary+r"]),
    ("range.duplicate", &["primary+r"]),
    ("clip.duplicate", &["primary+r"]),
    ("midi.pen", &["b", "e"]),
    ("midi.paint_pen", &[]),
    ("fx.unpack", &[]),
    ("clip.transpose_up", &["alt+up"]),
    ("clip.transpose_down", &["alt+down"]),
    ("clip.quantize", &["q"]),
    ("clip.nudge_fine_left", &["alt+left"]),
    ("clip.nudge_fine_right", &["alt+right"]),
    ("track.group", &["primary+shift+g"]),
    ("track.ungroup", &[]),
    ("track.duplicate_with_clips", &["primary+shift+alt+d"]),
    ("track.add_instrument", &["primary+alt+s"]),
    ("track.add_audio", &["primary+alt+a"]),
    ("track.arm", &["ctrl+r"]),
    ("clip.mute", &["ctrl+m"]),
    ("track.instrument_window", &["v"]),
    ("track.monitor", &["i", "ctrl+i"]),
    ("track.fold", &[]),
    ("view.toggle_mixer", &["x"]),
    ("view.fit_width", &["w", "z"]),
    ("file.export_audio", &["primary+b"]),
    ("view.musical_typing", &["shift+k"]),
    ("midi.transpose_up", &["alt+up"]),
    ("midi.transpose_down", &["alt+down"]),
    ("midi.octave_up", &["shift+alt+up"]),
    ("midi.octave_down", &["shift+alt+down"]),
    ("midi.velocity_up_10", &[]),
    ("midi.velocity_down_10", &[]),
    ("midi.nudge_fine_left", &["alt+left"]),
    ("midi.nudge_fine_right", &["alt+right"]),
];

pub static PRESETS: &[Preset] = &[
    Preset { name: "Device", keys: &[] },
    Preset {
        name: "Ableton Live",
        keys: &[
            ("transport.stop_return", &[]),
            ("transport.record", &["f9"]),
            ("transport.tap_tempo", &[]),
            ("clip.reverse", &["r"]),
            ("midi.paint_pen", &["b"]),
            ("clip.transpose_up", &[]),
            ("clip.transpose_down", &[]),
            ("clip.octave_up", &[]),
            ("clip.octave_down", &[]),
            ("clip.quantize", &["primary+u"]),
            ("clip.nudge_bar_left", &[]),
            ("clip.nudge_bar_right", &[]),
            ("track.duplicate_with_clips", &["primary+d"]),
            ("track.duplicate", &[]),
            ("track.arm", &["c"]),
            ("clip.mute", &["0"]),
            ("track.mute", &["0"]),
            ("track.monitor", &[]),
            ("view.toggle_bottom_panel", &["primary+alt+4"]),
            ("view.switch_bottom_tab", &["shift+tab", "f12"]),
            ("view.fit_width", &["w"]),
            ("view.fit_height", &["h"]),
            ("mixer.select_prev", &["left"]),
            ("mixer.select_next", &["right"]),
            ("file.export_audio", &["primary+shift+r"]),
            ("view.musical_typing", &["m"]),
        ],
    },
    Preset { name: "Logic Pro", keys: LOGIC },
    Preset { name: "GarageBand", keys: LOGIC },
    Preset {
        name: "FL Studio",
        keys: &[
            ("transport.stop_return", &["home"]),
            ("transport.metronome", &["primary+m"]),
            ("transport.tap_tempo", &[]),
            ("edit.redo", &["primary+alt+z"]),
            ("clip.split_at_marker", &["enter"]),
            ("clip.reverse", &["9"]),
            ("clip.consolidate", &["primary+alt+c"]),
            ("clip.bounce_to_track", &[]),
            ("fx.duplicate", &["primary+b"]),
            ("range.duplicate", &["primary+b"]),
            ("clip.duplicate", &["primary+b"]),
            ("section.duplicate", &["primary+b"]),
            ("midi.pen", &["p"]),
            ("midi.paint_pen", &["b"]),
            ("tool.select_scissors", &["c"]),
            ("fx.group", &[]),
            ("fx.unpack", &[]),
            ("clip.transpose_up", &["8"]),
            ("clip.transpose_down", &["7"]),
            ("clip.quantize", &["alt+q"]),
            ("clip.move_to_track_above", &["shift+up"]),
            ("clip.move_to_track_below", &["shift+down"]),
            ("clip.nudge_left", &["shift+left"]),
            ("clip.nudge_right", &["shift+right"]),
            ("clip.nudge_bar_left", &[]),
            ("clip.nudge_bar_right", &[]),
            ("clip.nudge_fine_left", &["alt+left"]),
            ("clip.nudge_fine_right", &["alt+right"]),
            ("track.group", &[]),
            ("track.ungroup", &[]),
            ("track.duplicate", &["primary+b"]),
            ("track.add_audio", &["shift+t"]),
            ("track.arm", &[]),
            ("clip.mute", &["alt+m"]),
            ("view.toggle_mixer", &["f9"]),
            ("view.fit_width", &["shift+4"]),
            ("file.export_audio", &["primary+r", "primary+shift+r"]),
            ("view.musical_typing", &["primary+t"]),
            ("midi.transpose_up", &["shift+up"]),
            ("midi.transpose_down", &["shift+down"]),
            ("midi.octave_up", &["primary+up"]),
            ("midi.octave_down", &["primary+down"]),
            ("midi.velocity_up", &[]),
            ("midi.velocity_down", &[]),
            ("midi.nudge_left", &["shift+left"]),
            ("midi.nudge_right", &["shift+right"]),
            ("midi.nudge_bar_left", &[]),
            ("midi.nudge_bar_right", &[]),
            ("midi.nudge_fine_left", &["alt+left"]),
            ("midi.nudge_fine_right", &["alt+right"]),
        ],
    },
    Preset {
        name: "Fender Studio Pro",
        keys: &[
            ("transport.stop_return", &["comma", "period"]),
            ("transport.record", &["*", "shift+r"]),
            ("transport.loop_selection", &["p"]),
            ("transport.loop_toggle", &["/"]),
            ("transport.metronome", &["c"]),
            ("transport.tap_tempo", &[]),
            ("edit.redo", &["primary+shift+z", "primary+y"]),
            ("clip.split_at_range", &["primary+alt+x"]),
            ("clip.split_at_marker", &["alt+x"]),
            ("clip.consolidate", &["g"]),
            ("clip.bounce_to_track", &["primary+alt+b"]),
            ("fx.duplicate", &["d"]),
            ("range.duplicate", &["d"]),
            ("clip.duplicate", &["d"]),
            ("section.duplicate", &["d"]),
            ("clip.insert_midi", &["primary+p"]),
            ("tool.scissors", &[]),
            ("midi.pen", &["3"]),
            ("midi.paint_pen", &[]),
            ("tool.select_selector", &["1"]),
            ("tool.select_marquee", &["2"]),
            ("tool.select_scissors", &["3"]),
            ("fx.group", &[]),
            ("fx.unpack", &[]),
            ("clip.transpose_up", &[]),
            ("clip.transpose_down", &[]),
            ("clip.octave_up", &[]),
            ("clip.octave_down", &[]),
            ("clip.quantize", &["q"]),
            ("clip.nudge_left", &["alt+left"]),
            ("clip.nudge_right", &["alt+right"]),
            ("clip.nudge_bar_left", &["primary+alt+left"]),
            ("clip.nudge_bar_right", &["primary+alt+right"]),
            ("clip.nudge_fine_left", &[]),
            ("clip.nudge_fine_right", &[]),
            ("track.duplicate_with_clips", &["d"]),
            ("track.duplicate", &[]),
            ("track.add_instrument", &[]),
            ("track.add_audio", &["t"]),
            ("track.arm", &["r"]),
            ("clip.mute", &["shift+m"]),
            ("track.instrument_window", &["shift+f11"]),
            ("track.monitor", &["u"]),
            ("track.fold", &[]),
            ("view.toggle_bottom_panel", &[]),
            ("view.toggle_mixer", &["f3"]),
            ("view.switch_bottom_tab", &[]),
            ("view.fit_width", &["alt+z"]),
            ("view.fit_height", &[]),
            ("draw_mode.toggle", &[]),
            ("mixer.select_prev", &["left", "["]),
            ("mixer.select_next", &["right", "]"]),
            ("file.export_audio", &["primary+e"]),
            ("view.musical_typing", &["capslock"]),
            ("midi.velocity_up", &[]),
            ("midi.velocity_down", &[]),
            ("midi.velocity_up_10", &[]),
            ("midi.velocity_down_10", &[]),
            ("midi.nudge_left", &["alt+left"]),
            ("midi.nudge_right", &["alt+right"]),
            ("midi.nudge_bar_left", &["primary+alt+left"]),
            ("midi.nudge_bar_right", &["primary+alt+right"]),
            ("midi.nudge_fine_left", &[]),
            ("midi.nudge_fine_right", &[]),
        ],
    },
    Preset {
        name: "Bitwig",
        keys: &[
            ("transport.record", &["f9"]),
            ("transport.loop_toggle", &["shift+l"]),
            ("transport.metronome", &["c"]),
            ("transport.tap_tempo", &["ctrl+alt+space"]),
            ("midi.pen", &["3"]),
            ("midi.paint_pen", &[]),
            ("tool.select_selector", &["1"]),
            ("tool.select_marquee", &["2"]),
            ("tool.select_scissors", &["5"]),
            ("clip.octave_up", &["shift+up"]),
            ("clip.octave_down", &["shift+down"]),
            ("clip.transpose_up", &[]),
            ("clip.transpose_down", &[]),
            ("clip.quantize", &["q", "primary+u"]),
            ("clip.nudge_bar_left", &[]),
            ("clip.nudge_bar_right", &[]),
            ("clip.nudge_fine_left", &[]),
            ("clip.nudge_fine_right", &[]),
            ("track.duplicate_with_clips", &["primary+d"]),
            ("track.duplicate", &[]),
            ("track.add_instrument", &["primary+t"]),
            ("track.add_audio", &["primary+shift+t"]),
            ("track.arm", &[]),
            ("clip.mute", &["alt+a"]),
            ("track.mute", &["shift+m"]),
            ("view.toggle_mixer", &["alt+m"]),
            ("view.toggle_bottom_panel", &["p"]),
            ("view.fit_width", &["z", "primary+0"]),
            ("view.fit_height", &["shift+z"]),
            ("view.ui_zoom_reset", &[]),
            ("file.export_audio", &["primary+shift+b"]),
            ("view.musical_typing", &["capslock"]),
            ("midi.nudge_fine_left", &[]),
            ("midi.nudge_fine_right", &[]),
        ],
    },
    Preset {
        name: "Pro Tools",
        keys: &[
            ("transport.record", &["f12"]),
            ("transport.loop_selection", &["primary+shift+l"]),
            ("transport.loop_toggle", &["primary+shift+l"]),
            ("transport.metronome", &["7"]),
            ("transport.tap_tempo", &[]),
            ("clip.consolidate", &["shift+alt+3"]),
            ("clip.bounce_to_track", &["shift+alt+c"]),
            ("midi.pen", &["f10", "primary+6"]),
            ("midi.paint_pen", &[]),
            ("tool.select_selector", &["f8", "primary+4"]),
            ("tool.select_marquee", &["f7", "primary+3"]),
            ("clip.quantize", &["alt+0"]),
            ("clip.nudge_fine_left", &[]),
            ("clip.nudge_fine_right", &[]),
            ("track.duplicate_with_clips", &["shift+alt+d"]),
            ("track.duplicate", &[]),
            ("track.add_instrument", &[]),
            ("track.add_audio", &["primary+shift+n"]),
            ("clip.mute", &["primary+m"]),
            ("track.mute", &["shift+m"]),
            ("track.solo", &["shift+s"]),
            ("track.monitor", &["shift+i"]),
            ("view.toggle_bottom_panel", &["p"]),
            ("view.toggle_mixer", &["primary+="]),
            // ⌘= opens the mixer here, so the interface zooms with ⌘+ or ⌃=.
            ("view.ui_zoom_in", &["primary+plus", "ctrl+="]),
            ("view.fit_width", &["alt+a"]),
            ("file.save_as", &["primary+ctrl+s"]),
            ("file.export_audio", &["primary+alt+b"]),
            ("view.musical_typing", &["shift+k"]),
            ("midi.nudge_fine_left", &[]),
            ("midi.nudge_fine_right", &[]),
        ],
    },
    Preset {
        name: "BandLab",
        keys: &[
            ("transport.loop_toggle", &["c"]),
            ("transport.metronome", &["m"]),
            ("transport.tap_tempo", &[]),
            ("clip.split_at_range", &["s"]),
            ("clip.split_at_marker", &["s"]),
            ("midi.pen", &["b", "e"]),
            ("midi.paint_pen", &[]),
            ("clip.quantize", &["q"]),
            ("clip.nudge_fine_left", &[]),
            ("clip.nudge_fine_right", &[]),
            ("track.duplicate_with_clips", &["shift+d"]),
            ("track.add_audio", &["shift+t"]),
            ("clip.mute", &["shift+m"]),
            ("track.mute", &["shift+m"]),
            ("track.solo", &["shift+s"]),
            ("view.toggle_bottom_panel", &["p"]),
            ("view.fit_width", &["w", "z"]),
            ("view.musical_typing", &["k"]),
            ("midi.nudge_fine_left", &[]),
            ("midi.nudge_fine_right", &[]),
        ],
    },
];

/// The preset called `name` (an unknown or empty name is the default).
pub fn find(name: &str) -> &'static Preset {
    PRESETS.iter().find(|p| p.name == name).unwrap_or(&PRESETS[0])
}

/// The default keymap with the preset's keys applied.
pub fn keymap(name: &str) -> dstudio_core::keymap::Keymap {
    let mut map = crate::app_keymap();
    for (action, chords) in find(name).keys {
        let chords = chords.iter().map(|c| dstudio_core::keymap::Chord::parse(c).expect("valid preset chord")).collect();
        map.set_chords(action, chords);
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_parses_names_known_actions_and_has_no_conflicts() {
        let defaults = crate::app_keymap();
        for p in PRESETS {
            for (action, _) in p.keys {
                assert!(defaults.condition_of(action).is_some(), "{}: {action} is not an action", p.name);
            }
            let map = keymap(p.name);
            assert!(map.conflicts().is_empty(), "{}: {:?}", p.name, map.conflicts());
        }
    }

    #[test]
    fn presets_change_the_keys_they_list() {
        use dstudio_core::keymap::{Chord, Context};
        let ch = |s: &str| Chord::parse(s).unwrap();
        let ctx = Context::default();
        assert_eq!(keymap("Device"), crate::app_keymap());
        assert_eq!(keymap("nonsense"), crate::app_keymap());
        assert_eq!(keymap("Logic Pro").resolve(&ch("c"), &ctx), Some("transport.loop_toggle"));
        assert_eq!(keymap("Logic Pro").resolve(&ch("x"), &ctx), Some("view.toggle_mixer"));
        assert_eq!(keymap("Ableton Live").resolve(&ch("f9"), &ctx), Some("transport.record"));
        assert_eq!(keymap("FL Studio").resolve(&ch("f9"), &ctx), Some("view.toggle_mixer"));
        assert_eq!(keymap("Pro Tools").resolve(&ch("primary+="), &ctx), Some("view.toggle_mixer"));
        assert!(keymap("Logic Pro").chords_for("track.fold").is_empty());
    }
}
