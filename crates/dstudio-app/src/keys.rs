//! Keyboard shortcuts: Slint key events to keymap chords, the app's keymap, and the actions they run.

use crate::controller::ImportTarget;
use crate::selection::Nudge;
use crate::track_select::Switch;
use crate::{AppWindow, Ctl, Studio, tools, window_buttons, zoom};
use dstudio_core::keymap::{Chord, Context, Keymap};
use slint::platform::Key;
use slint::winit_030::winit::{
    event::{ElementState, WindowEvent},
    keyboard::{Key as WinitKey, KeyLocation, NamedKey},
};
use slint::{ComponentHandle, SharedString};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

/// macOS turns ⌥+letter into another character (⌥M = "µ"). Map the US layout's ones back
/// to their key so ⌥ shortcuts (⌘⌥M, ⌘⌥4) work there. Dead keys (⌥E, ⌥I, ⌥N, ⌥U, ⌥`) type
/// nothing and can't be mapped.
fn option_base(text: &str) -> Option<&'static str> {
    const LETTERS: [(&str, &str); 24] = [
        ("å", "A"),
        ("∫", "B"),
        ("ç", "C"),
        ("Ç", "C"),
        ("∂", "D"),
        ("Î", "D"),
        ("ƒ", "F"),
        ("©", "G"),
        ("˙", "H"),
        ("∆", "J"),
        ("˚", "K"),
        ("¬", "L"),
        ("µ", "M"),
        ("ø", "O"),
        ("π", "P"),
        ("œ", "Q"),
        ("®", "R"),
        ("ß", "S"),
        ("†", "T"),
        ("√", "V"),
        ("∑", "W"),
        ("≈", "X"),
        ("¥", "Y"),
        ("Ω", "Z"),
    ];
    const DIGITS: [(&str, &str); 10] =
        [("¡", "1"), ("™", "2"), ("£", "3"), ("¢", "4"), ("∞", "5"), ("§", "6"), ("¶", "7"), ("•", "8"), ("ª", "9"), ("º", "0")];
    LETTERS.iter().chain(DIGITS.iter()).find(|(c, _)| *c == text).map(|(_, k)| *k)
}

/// The digit under a US layout's shifted symbol ("$" = ⇧4), also with ⌥ held on macOS, so ⇧ shortcuts
/// on digits work. (The number pad types its * and + without ⇧.)
fn shifted_digit(text: &str) -> Option<String> {
    const ROWS: [[&str; 10]; 2] =
        [[")", "!", "@", "#", "$", "%", "^", "&", "*", "("], ["\u{201a}", "⁄", "€", "‹", "›", "ﬁ", "ﬂ", "‡", "°", "·"]];
    ROWS.iter().find_map(|r| r.iter().position(|c| *c == text)).map(|d| d.to_string())
}

/// Slint key text -> keymap key name.
fn key_name(text: &str) -> Option<String> {
    let k = match text {
        " " => "Space",
        "\n" | "\r" => "Enter",
        "\u{7f}" => "Delete",
        "\u{8}" => "Backspace",
        "\u{1b}" => "Escape",
        // Slint sends ⇧Tab as Backtab.
        "\t" | "\u{19}" => "Tab",
        "\u{F700}" => "Up",
        "\u{F701}" => "Down",
        "\u{F702}" => "Left",
        "\u{F703}" => "Right",
        "\u{F729}" => "Home",
        "," => "Comma",
        "." => "Period",
        "\u{14}" => "CapsLock",
        // F1..F12 (Slint sends them as private-use characters).
        t if t.chars().count() == 1 && ('\u{F704}'..='\u{F70F}').contains(&t.chars().next().unwrap_or(' ')) => {
            return Some(format!("F{}", t.chars().next().unwrap_or(' ') as u32 - 0xF704 + 1));
        }
        t if t.chars().count() == 1 && t.chars().all(|c| c.is_ascii_graphic()) => return Some(t.to_ascii_uppercase()),
        _ => return None,
    };
    Some(k.into())
}

/// The core default preset plus app-level view bindings that `dstudio_core::keymap`
/// does not define.
pub(crate) fn app_keymap() -> Keymap {
    use dstudio_core::keymap::{Binding, Condition};
    let mut k = Keymap::default_preset();
    for (action, chords) in [
        ("view.toggle_mixer", &["primary+alt+m"][..]),
        ("view.toggle_assistant", &["primary+k", "primary+shift+a"][..]),
        ("view.escape", &["escape"][..]),
        ("clip.select_all", &["primary+a"][..]),
    ] {
        let chords = chords.iter().map(|c| Chord::parse(c).expect("valid chord")).collect();
        k.bindings.push(Binding { action: action.into(), chords, when: Condition::Always });
    }
    // Arm / input monitoring on the selected track (the core preset has no bindings for them).
    // Added only if the core lacks them.
    for (action, chord) in [("track.arm", "shift+r"), ("track.monitor", "i"), ("track.rename", "primary+r"), ("track.group", "primary+g")] {
        if k.chords_for(action).is_empty() {
            k.bindings.push(Binding {
                action: action.into(),
                chords: vec![Chord::parse(chord).expect("valid chord")],
                when: Condition::TrackSelected,
            });
        }
    }
    // Zoom to fit: W (or Z, ⇧W) the song's width, H (or ⇧H) the tracks' height (View menu).
    // A shows or hides automation, P (⌘⌥4, ⇧P) the bottom panel.
    for (action, chords) in [
        ("view.fit_width", &["w", "z", "shift+w"][..]),
        ("view.fit_height", &["h", "shift+h"][..]),
        ("view.toggle_automation", &["a"][..]),
        ("view.toggle_bottom_panel", &["p", "primary+alt+4", "shift+p"][..]),
    ] {
        let chords = chords.iter().map(|c| Chord::parse(c).expect("valid chord")).collect();
        k.bindings.push(Binding { action: action.into(), chords, when: Condition::Always });
    }
    // Tracks: ↑/↓ select the track above or below, U folds the selected tracks.
    for (action, chords) in [("track.select_prev", "up"), ("track.select_next", "down"), ("track.fold", "u")] {
        let chords = vec![Chord::parse(chords).expect("valid chord")];
        k.bindings.push(Binding { action: action.into(), chords, when: Condition::TrackSelected });
    }
    // With a track header selected (no clip): duplicate it, with or without its clips, or ungroup it.
    for (action, chord) in
        [("track.duplicate", "primary+d"), ("track.duplicate_with_clips", "primary+shift+d"), ("track.ungroup", "primary+shift+g")]
    {
        let chords = vec![Chord::parse(chord).expect("valid chord")];
        k.bindings.push(Binding { action: action.into(), chords, when: Condition::TrackHeaderSelected });
    }
    // A MIDI clip selected on the timeline: transpose its notes, quantize them.
    for (action, chords) in [
        ("clip.transpose_up", &["shift+up"][..]),
        ("clip.transpose_down", &["shift+down"][..]),
        ("clip.octave_up", &["primary+shift+up"][..]),
        ("clip.octave_down", &["primary+shift+down"][..]),
        ("clip.quantize", &["primary+u", "q"][..]),
    ] {
        let chords = chords.iter().map(|c| Chord::parse(c).expect("valid chord")).collect();
        k.bindings.push(Binding { action: action.into(), chords, when: Condition::MidiClipSelected });
    }
    // Selected clips move with the arrow keys: a grid step, ⇧ a bar, ⌘ off the grid.
    for (action, chord) in [
        ("clip.nudge_left", "left"),
        ("clip.nudge_right", "right"),
        ("clip.nudge_bar_left", "shift+left"),
        ("clip.nudge_bar_right", "shift+right"),
        ("clip.nudge_fine_left", "primary+left"),
        ("clip.nudge_fine_right", "primary+right"),
    ] {
        let chords = vec![Chord::parse(chord).expect("valid chord")];
        k.bindings.push(Binding { action: action.into(), chords, when: Condition::ClipsSelected });
    }
    // The transport bar's metronome and TAP, the instrument's plugin window, the assistant and
    // the browser's preview.
    for (action, chord, when) in [
        ("transport.metronome", "o", Condition::Always),
        ("transport.tap_tempo", "shift+t", Condition::Always),
        ("track.instrument_window", "primary+alt+p", Condition::TrackSelected),
        ("assistant.ask_track", "primary+k", Condition::TrackSelected),
        ("assistant.switch_mode", "shift+tab", Condition::ChatFocused),
        ("browser.solo", "s", Condition::CatalogFocused),
    ] {
        k.bindings.push(Binding { action: action.into(), chords: vec![Chord::parse(chord).expect("valid chord")], when });
    }
    // Musical typing: the tooltip reads "K / ⇧K"; the core preset has only K.
    k.bindings.push(Binding {
        action: "view.musical_typing".into(),
        chords: vec![Chord::parse("shift+k").expect("valid chord")],
        when: Condition::Always,
    });
    // Piano roll (↑/↓ transpose, Delete, B/E, the toolbar's R = Reverse
    // and the other chords). While typing is on, its keys are taken before these.
    for (action, chords) in [
        ("midi.delete_notes", &["delete", "backspace"][..]),
        ("midi.transpose_up", &["up", "primary+alt+up"][..]),
        ("midi.transpose_down", &["down", "primary+alt+down"][..]),
        ("midi.octave_up", &["shift+up", "primary+shift+up", "shift+alt+up"][..]),
        ("midi.octave_down", &["shift+down", "primary+shift+down", "shift+alt+down"][..]),
        ("midi.velocity_up", &["primary+up"][..]),
        ("midi.velocity_down", &["primary+down"][..]),
        ("midi.velocity_up_10", &["alt+up"][..]),
        ("midi.velocity_down_10", &["alt+down"][..]),
        ("midi.nudge_left", &["left"][..]),
        ("midi.nudge_right", &["right"][..]),
        ("midi.nudge_bar_left", &["shift+left"][..]),
        ("midi.nudge_bar_right", &["shift+right"][..]),
        ("midi.nudge_fine_left", &["primary+left"][..]),
        ("midi.nudge_fine_right", &["primary+right"][..]),
        ("midi.mute", &["0", "m"][..]),
        ("midi.select_all", &["primary+a"][..]),
        ("midi.reverse", &["r"][..]),
    ] {
        let chords = chords.iter().map(|c| Chord::parse(c).expect("valid chord")).collect();
        k.bindings.push(Binding { action: action.into(), chords, when: Condition::MidiEditorFocused });
    }
    // The Marquee tool's range: Delete, ⌘X, ⌘C and ⌘L act on it (⌘E and ⌘D are in the core preset).
    for (action, chords) in [
        ("range.delete", &["delete", "backspace"][..]),
        ("range.cut", &["primary+x"][..]),
        ("range.copy", &["primary+c"][..]),
        ("range.loop", &["primary+l"][..]),
    ] {
        let chords = chords.iter().map(|c| Chord::parse(c).expect("valid chord")).collect();
        k.bindings.push(Binding { action: action.into(), chords, when: Condition::RangeSelected });
    }
    // Listed with no default key (record one in Settings › Shortcuts).
    for (action, when) in [
        ("tool.select_selector", Condition::Always),
        ("tool.select_marquee", Condition::Always),
        ("tool.select_scissors", Condition::Always),
        ("clip.move_to_track_above", Condition::ClipsSelected),
        ("clip.move_to_track_below", Condition::ClipsSelected),
        ("midi.pen", Condition::MidiEditorFocused),
        ("midi.glue", Condition::MidiEditorFocused),
    ] {
        k.bindings.push(Binding { action: action.into(), chords: Vec::new(), when });
    }
    // The open mixer: ←/↑ and →/↓ select the strip before or after the selected one.
    // ⇧Tab switches the bottom panel between the clip editor and the devices.
    // Interface zoom: ⌘= (⌘+, ⌃=) in, ⌘- (⌃-) out, ⌘0 (⌃0) back to 100 %.
    for (action, chords, when) in [
        ("mixer.select_prev", &["left", "up"][..], Condition::MixerOpen),
        ("mixer.select_next", &["right", "down"][..], Condition::MixerOpen),
        ("view.switch_bottom_tab", &["shift+tab"][..], Condition::ClipOrDevicesFocused),
        ("view.ui_zoom_in", &["primary+=", "primary+plus", "ctrl+="][..], Condition::Always),
        ("view.ui_zoom_out", &["primary+-", "ctrl+-"][..], Condition::Always),
        ("view.ui_zoom_reset", &["primary+0", "ctrl+0"][..], Condition::Always),
    ] {
        let chords = chords.iter().map(|c| Chord::parse(c).expect("valid chord")).collect();
        k.bindings.push(Binding { action: action.into(), chords, when });
    }
    k
}

pub(crate) fn app_text_focused(aw: &slint::Weak<AppWindow>) -> bool {
    aw.upgrade()
        .map(|a| {
            let s = a.global::<Studio>();
            s.get_chat_focused()
                || s.get_rename_open()
                || s.get_search_focused()
                || s.get_picker_focused()
                || s.get_feedback_open()
                || s.get_title_focused()
        })
        .unwrap_or(false)
}

fn pick_import() -> Vec<PathBuf> {
    rfd::FileDialog::new().set_title("Import audio").add_filter("Audio", &crate::files::dialog_exts()).pick_files().unwrap_or_default()
}

/// `projects` is the projects folder (Settings › General), where Save starts.
/// `name` is the project's name (renamed from the title bar before its first save, or "Untitled").
pub(crate) fn pick_project_dir(save: bool, projects: Option<PathBuf>, name: &str) -> Option<PathBuf> {
    if save {
        // A project is a directory; ask for its name and create it.
        // Start in the projects folder the browser's Projects tab lists.
        let dialog = rfd::FileDialog::new().set_title("Save project").set_file_name(format!("{name}.{}", dstudio_core::persist::EXTENSION));
        let dialog = match projects.filter(|d| std::fs::create_dir_all(d).is_ok()) {
            Some(d) => dialog.set_directory(d),
            None => dialog,
        };
        dialog.save_file()
    } else {
        rfd::FileDialog::new().set_title("Open project folder (.dsproj)").pick_folder()
    }
}

/// Whether a held key's auto-repeat runs `action` again (all actions except tap tempo, where
/// each repeat would count as a tap).
fn repeats(action: &str) -> bool {
    action != "transport.tap_tempo"
}

/// Run a keymap action. File dialogs run with the controller NOT borrowed,
/// since the modal loop keeps rendering (and the renderer borrows it).
pub(crate) fn run_action(ctl: &Ctl, action: &str) -> bool {
    match action {
        "transport.play_pause" => ctl.borrow_mut().play_toggle(),
        "transport.stop_return" => ctl.borrow_mut().stop_return(),
        "transport.loop_toggle" => ctl.borrow_mut().toggle_loop(),
        "edit.undo" => ctl.borrow_mut().undo(),
        "edit.redo" => ctl.borrow_mut().redo(),
        "clip.delete" | "track.delete" => {
            let mut c = ctl.borrow_mut();
            if c.fx_slot_selected() {
                c.delete_selected_effects();
            } else if !c.song_rows_delete() && !c.auto_delete_selected() {
                c.delete_selection();
            }
        }
        "draw_mode.toggle" => ctl.borrow_mut().auto_toggle_draw(),
        "clip.insert_midi" => {
            ctl.borrow_mut().insert_and_open_midi_clip();
        }
        "clip.duplicate" => {
            let mut c = ctl.borrow_mut();
            if c.chords_selected() { c.chords_duplicate() } else { c.duplicate_clip() }
        }
        "clip.split_at_marker" => {
            let mut c = ctl.borrow_mut();
            if c.chords_selected() { c.chords_split(None) } else { c.split_clip() }
        }
        "clip.select_all" => ctl.borrow_mut().select_all_clips(),
        "clip.mute" => ctl.borrow_mut().toggle_clip_disabled(),
        "clip.cut" => {
            let mut c = ctl.borrow_mut();
            match c.marker_shortcut_target() {
                Some(s) => c.cut_section(s),
                None if c.fx_slot_selected() => c.cut_selected_effects(),
                None if c.chords_selected() => c.chords_cut(),
                None => c.cut_clip(),
            }
        }
        "clip.remove_silence" => ctl.borrow_mut().remove_silence(),
        "clip.consolidate" | "clip.bounce_to_track" => {
            let mut c = ctl.borrow_mut();
            let Some(id) = c.selected_clip else { return true };
            if action == "clip.consolidate" { c.consolidate_clip(id) } else { c.bounce_clip(id) }
        }
        "edit.copy" => {
            let mut c = ctl.borrow_mut();
            match c.marker_shortcut_target() {
                Some(s) => c.copy_section(s),
                None if c.fx_slot_selected() => c.copy_selected_effects(),
                None if c.chords_selected() => c.chords_copy(),
                None => {
                    c.copy_clip();
                }
            }
        }
        "tool.scissors" => ctl.borrow_mut().toggle_scissors(),
        "tool.select_selector" => ctl.borrow_mut().set_tool(tools::Tool::Selector),
        "tool.select_marquee" => ctl.borrow_mut().set_tool(tools::Tool::Marquee),
        "tool.select_scissors" => ctl.borrow_mut().set_tool(tools::Tool::Scissors),
        "range.delete" => ctl.borrow_mut().range_delete(),
        "range.cut" => ctl.borrow_mut().range_cut(),
        "range.copy" => {
            ctl.borrow_mut().range_copy();
        }
        "range.duplicate" => ctl.borrow_mut().range_duplicate(),
        "range.loop" => ctl.borrow_mut().range_loop(),
        "clip.split_at_range" => ctl.borrow_mut().range_split(),
        "edit.paste" if ctl.borrow().effects_paste_next => ctl.borrow_mut().paste_effects(None),
        "edit.paste" if ctl.borrow().tools.clipboard.is_some() => {
            ctl.borrow_mut().range_paste();
        }
        "edit.paste" => {
            let mut c = ctl.borrow_mut();
            match c.marker_shortcut_target().filter(|_| c.section_clipboard.is_some()) {
                Some(s) => c.paste_section(Some(s)),
                None if c.chords_paste_next() => c.chords_paste(None),
                None => c.paste_clip(),
            }
        }
        "midi.paint_pen" => ctl.borrow_mut().pr_action("pen"),
        "midi.pen" => ctl.borrow_mut().pr_action("pen_single"),
        "midi.mute" => ctl.borrow_mut().pr_mute_notes(),
        "midi.delete_notes" => {
            let mut c = ctl.borrow_mut();
            if !c.pr_delete_notes() {
                c.delete_selection();
            }
        }
        "midi.transpose_up" => ctl.borrow_mut().pr_transpose(1),
        "midi.transpose_down" => ctl.borrow_mut().pr_transpose(-1),
        "midi.octave_up" => ctl.borrow_mut().pr_transpose(12),
        "midi.octave_down" => ctl.borrow_mut().pr_transpose(-12),
        "midi.velocity_up" => ctl.borrow_mut().pr_velocity_step(1),
        "midi.velocity_down" => ctl.borrow_mut().pr_velocity_step(-1),
        "midi.velocity_up_10" => ctl.borrow_mut().pr_velocity_step(10),
        "midi.velocity_down_10" => ctl.borrow_mut().pr_velocity_step(-10),
        "midi.nudge_left" => ctl.borrow_mut().pr_nudge(-1, Nudge::Grid),
        "midi.nudge_right" => ctl.borrow_mut().pr_nudge(1, Nudge::Grid),
        "midi.nudge_bar_left" => ctl.borrow_mut().pr_nudge(-1, Nudge::Bar),
        "midi.nudge_bar_right" => ctl.borrow_mut().pr_nudge(1, Nudge::Bar),
        "midi.nudge_fine_left" => ctl.borrow_mut().pr_nudge(-1, Nudge::Fine),
        "midi.nudge_fine_right" => ctl.borrow_mut().pr_nudge(1, Nudge::Fine),
        "clip.nudge_left" => ctl.borrow_mut().nudge_clips(-1, Nudge::Grid),
        "clip.nudge_right" => ctl.borrow_mut().nudge_clips(1, Nudge::Grid),
        "clip.nudge_bar_left" => ctl.borrow_mut().nudge_clips(-1, Nudge::Bar),
        "clip.nudge_bar_right" => ctl.borrow_mut().nudge_clips(1, Nudge::Bar),
        "clip.nudge_fine_left" => ctl.borrow_mut().nudge_clips(-1, Nudge::Fine),
        "clip.nudge_fine_right" => ctl.borrow_mut().nudge_clips(1, Nudge::Fine),
        "clip.transpose_up" => ctl.borrow_mut().transpose_selected_clips(1),
        "clip.transpose_down" => ctl.borrow_mut().transpose_selected_clips(-1),
        "clip.octave_up" => ctl.borrow_mut().transpose_selected_clips(12),
        "clip.octave_down" => ctl.borrow_mut().transpose_selected_clips(-12),
        "clip.quantize" => ctl.borrow_mut().pr_action("quantize"),
        "track.select_prev" => ctl.borrow_mut().select_track_step(-1),
        "track.select_next" => ctl.borrow_mut().select_track_step(1),
        "track.fold" => ctl.borrow_mut().slim_selected_tracks(),
        "track.ungroup" => ctl.borrow_mut().ungroup_selected(),
        "fx.duplicate" => ctl.borrow_mut().duplicate_selected_effects(),
        "fx.group" => ctl.borrow_mut().group_selected_effects(),
        "fx.unpack" => ctl.borrow_mut().unpack_selected_chain(),
        "track.duplicate" | "track.duplicate_with_clips" => {
            let mut c = ctl.borrow_mut();
            if let Some(t) = c.selected_track {
                c.duplicate_tracks(t, action == "track.duplicate_with_clips");
            }
        }
        "view.toggle_automation" => ctl.borrow_mut().auto_toggle_shown(),
        "view.toggle_bottom_panel" => ctl.borrow_mut().toggle_bottom_collapse(),
        "midi.select_all" => ctl.borrow_mut().pr_select_all(),
        "midi.reverse" => ctl.borrow_mut().pr_action("reverse"),
        "view.musical_typing" => ctl.borrow_mut().typing_toggle(),
        "transport.metronome" => ctl.borrow_mut().toggle_metronome(),
        "transport.tap_tempo" => ctl.borrow_mut().tap_tempo(),
        "view.escape" => {
            let mut c = ctl.borrow_mut();
            if c.cancel_take_drag()
                || c.cancel_loop_drag()
                || c.song_rows_cancel()
                || c.chord_editor_cancel()
                || c.devmm_cancel()
                || c.editor_cancel()
                || c.panel_cancel_drag()
                || c.panel_cancel_field()
                || c.panel_cancel_canvas()
                || c.mod_disarm()
                || (c.synth.menu.is_none() && c.synth_cancel())
            {
                return true;
            }
            let popup_open = c.settings.open
                || c.settings.menu.is_some()
                || c.menu.open
                || c.rec.input_menu.is_some()
                || c.rec.options
                || c.routing.menu.is_some()
                || c.synth.menu.is_some()
                || c.devices.menu.is_some()
                || c.auto.picker.is_some()
                || c.rename.is_some()
                || c.rename_section.is_some()
                || c.templates.naming
                || c.pr.menu >= 0
                || c.tf.sig_menu
                || c.tf.key_menu;
            if !popup_open && c.cancel_clip_render() {
                return true;
            }
            if c.ask.is_some() {
                c.ask_dismiss();
                return true;
            }
            if c.settings.menu.is_some() {
                c.settings_menu_dismiss();
            } else if c.settings.open && c.settings_search_clear() {
                // Escape with text in Search settings clears it and keeps Settings open.
            } else if c.settings.open {
                c.close_settings();
            }
            c.input_menu_close();
            c.record_options(false);
            c.route_menu_close();
            c.menu_close();
            c.synth_menu_dismiss();
            c.devmenu_dismiss();
            c.auto_picker_close();
            c.transport_menus_dismiss();
            c.tool_menu_dismiss();
            if c.smart_close() || (!popup_open && c.walk_close()) {
                return true;
            }
            if !popup_open && c.tools.range.is_none() {
                c.let_go();
            }
            c.range_clear();
            c.effect_select_clear();
            c.rename = None;
            c.rename_section = None;
            c.templates.naming = false;
            c.pr.menu = -1;
            c.ui_dirty = true;
        }
        "clip.reverse" => ctl.borrow_mut().reverse_clip(),
        "clip.move_to_track_above" => ctl.borrow_mut().move_clips_to_next_track(-1),
        "clip.move_to_track_below" => ctl.borrow_mut().move_clips_to_next_track(1),
        "transport.loop_selection" => ctl.borrow_mut().loop_selection(),
        "track.add_instrument" => {
            ctl.borrow_mut().add_instrument_track();
        }
        "section.duplicate" => {
            let mut c = ctl.borrow_mut();
            if let Some(s) = c.selected_section {
                c.duplicate_section(s);
            }
        }
        "assistant.ask" => {
            let mut c = ctl.borrow_mut();
            if let Some(id) = c.selected_clip {
                c.ask_about_clip(id);
            }
        }
        "assistant.ask_track" => {
            let mut c = ctl.borrow_mut();
            if let Some(t) = c.selected_track {
                c.ask_about_track(t);
            }
        }
        "assistant.switch_mode" => ctl.borrow_mut().assistant_switch_mode(),
        "browser.solo" => ctl.borrow_mut().audition_solo(),
        "track.instrument_window" => {
            let mut c = ctl.borrow_mut();
            let track = c.selected_track.and_then(|t| c.project().track(t));
            match track.and_then(|t| t.instrument_plugin.as_ref()).map(|d| d.id) {
                Some(id) => c.device_edit(id),
                None => c.set_status("The selected track has no instrument plugin", 3),
            }
        }
        a if a.starts_with("clip.") => ctl.borrow_mut().set_status(format!("{a}: not implemented yet"), 3),
        "track.add_audio" => {
            ctl.borrow_mut().add_audio_track();
        }
        "track.rename" => ctl.borrow_mut().open_rename_field(),
        "track.group" => {
            let mut c = ctl.borrow_mut();
            let tracks = c.selected_tracks();
            c.group_tracks(&tracks);
        }
        "track.mute" => {
            let mut c = ctl.borrow_mut();
            if let Some(t) = c.selected_track {
                c.switch_track(t, Switch::Mute)
            }
        }
        "midi.glue" => ctl.borrow_mut().pr_glue(),
        "mixer.select_prev" => ctl.borrow_mut().select_strip_step(-1),
        "mixer.select_next" => ctl.borrow_mut().select_strip_step(1),
        "view.switch_bottom_tab" => ctl.borrow_mut().switch_bottom_tab(),
        "transport.record" => ctl.borrow_mut().record_toggle(),
        "app.settings" => ctl.borrow_mut().toggle_settings(),
        "track.arm" => {
            let mut c = ctl.borrow_mut();
            if let Some(t) = c.selected_track {
                c.switch_track(t, Switch::Arm)
            }
        }
        "track.monitor" => {
            let mut c = ctl.borrow_mut();
            if let Some(t) = c.selected_track {
                c.switch_track(t, Switch::Monitor)
            }
        }
        "track.solo" => {
            let mut c = ctl.borrow_mut();
            if let Some(t) = c.selected_track {
                c.switch_track(t, Switch::Solo)
            }
        }
        "view.zoom_in" => ctl.borrow_mut().view.zoom_at(1.25, 0.0),
        "view.fit_width" => ctl.borrow_mut().zoom_to_fit_width(),
        "view.fit_height" => ctl.borrow_mut().zoom_to_fit_height(),
        "view.toggle_mixer" => ctl.borrow_mut().toggle_mixer(),
        "view.toggle_assistant" => ctl.borrow_mut().toggle_assistant(),
        "file.import_audio" => {
            let files = pick_import();
            if !files.is_empty() {
                ctl.borrow_mut().import_many(files, ImportTarget::Selected, None, false);
            }
        }
        "file.collect" => {
            let existing = ctl.borrow().project_dir.clone();
            let (projects, name) = (ctl.borrow().files.projects_dir.clone(), ctl.borrow().project().name.clone());
            if let Some(dir) = existing.or_else(|| pick_project_dir(true, projects, &name)) {
                ctl.borrow_mut().collect_all_and_save(&dir);
            }
        }
        "file.save" | "file.save_as" => {
            let existing = ctl.borrow().project_dir.clone().filter(|_| action == "file.save");
            let projects = ctl.borrow().files.projects_dir.clone();
            let name = ctl.borrow().project().name.clone();
            if let Some(dir) = existing.or_else(|| pick_project_dir(true, projects, &name)) {
                ctl.borrow_mut().save_to(&dir);
            }
        }
        "file.open" => {
            if let Some(dir) = pick_project_dir(false, None, "") {
                ctl.borrow_mut().open_request(dir);
            }
        }
        "file.new" => ctl.borrow_mut().new_project_request(),
        "file.export_audio" => ctl.borrow_mut().export_open(),
        _ => return false,
    }
    true
}

/// The primary (Ctrl, ⌘ on macOS) and Shift keys, left then right. Slint keeps one flag for each
/// key, so a second press of a key it knows is down changes nothing and one release lifts it.
const PRIMARY_KEYS: [Key; 2] = [Key::Control, Key::ControlR];
const SHIFT_KEYS: [Key; 2] = [Key::Shift, Key::ShiftR];

thread_local! {
    /// Which of those keys the user holds down. Slint doesn't tell, and [replay_shortcut] has to
    /// leave the window with exactly these.
    static HELD: RefCell<Vec<Key>> = const { RefCell::new(Vec::new()) };
}

/// The keyboard pressed or released `text`; anything but a primary or Shift key is ignored.
pub(crate) fn note_modifier(text: &str, down: bool) {
    let Some(k) = PRIMARY_KEYS.into_iter().chain(SHIFT_KEYS).find(|k| SharedString::from(*k) == text) else { return };
    HELD.with_borrow_mut(|h| {
        h.retain(|o| *o != k);
        if down {
            h.push(k);
        }
    });
}

/// Whether ⌘ (Ctrl) is down while files are dropped on the window. A drag from another app
/// leaves the window without the keyboard, so macOS is asked itself.
pub(crate) fn primary_held() -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc2::{class, msg_send};
        const COMMAND: usize = 1 << 20; // NSEventModifierFlagCommand
        let flags: usize = unsafe { msg_send![class!(NSEvent), modifierFlags] };
        flags & COMMAND != 0
    }
    #[cfg(not(target_os = "macos"))]
    PRIMARY_KEYS.into_iter().any(is_held)
}

fn is_held(k: Key) -> bool {
    HELD.with_borrow(|h| h.contains(&k))
}

/// The Slint key a real modifier key arrives as: Slint swaps ⌘ and ⌃ on macOS.
fn modifier_key(key: &WinitKey, location: KeyLocation) -> Option<Key> {
    let primary = if cfg!(target_os = "macos") { NamedKey::Super } else { NamedKey::Control };
    let [left, right] = match key {
        WinitKey::Named(k) if *k == primary => PRIMARY_KEYS,
        WinitKey::Named(NamedKey::Shift) => SHIFT_KEYS,
        _ => return None,
    };
    Some(if location == KeyLocation::Right { right } else { left })
}

/// Follow the held modifiers in the window's own events. A native menu takes a shortcut's key,
/// but its modifiers still arrive here, before Slint sees them.
pub(crate) fn track_modifiers(window: &slint::Window, ev: &WindowEvent) {
    match ev {
        WindowEvent::KeyboardInput { event, .. } => {
            if let Some(k) = modifier_key(&event.logical_key, event.location) {
                note_modifier(&SharedString::from(k), event.state == ElementState::Pressed);
            }
        }
        // Slint forgets its modifiers when the window loses the focus; on macOS it asks the
        // window, because winit's flag can be wrong (winit issue 4371).
        WindowEvent::Focused(focused) => {
            use slint::winit_030::WinitWindowAccessor;
            let asked = if cfg!(target_os = "macos") { window.with_winit_window(|w| w.has_focus()) } else { None };
            if !asked.unwrap_or(*focused) {
                HELD.with_borrow_mut(Vec::clear);
            }
        }
        _ => {}
    }
}

/// Press and release `text` with exactly the given modifiers down, through `send` (key, pressed),
/// then put back the modifiers the user holds. The user may still hold the shortcut's modifiers,
/// and the next key needs them, or may have let go of them before this replay ran.
pub(crate) fn replay_shortcut(text: &SharedString, primary: bool, shift: bool, mut send: impl FnMut(SharedString, bool)) {
    let mut changed = Vec::new();
    for (keys, want) in [(PRIMARY_KEYS, primary), (SHIFT_KEYS, shift)] {
        if want && !keys.into_iter().any(is_held) {
            changed.push(keys[0]);
            send(keys[0].into(), true);
        } else if !want {
            for k in keys.into_iter().filter(|k| is_held(*k)) {
                changed.push(k);
                send(k.into(), false);
            }
        }
    }
    send(text.clone(), true);
    send(text.clone(), false);
    // Asked again: the key may have run a file dialog, and the user pressed or released keys in it.
    for k in changed.into_iter().rev() {
        send(k.into(), is_held(k));
    }
}

/// Handle the window's key presses.
pub(crate) fn connect(app: &AppWindow, ctl: &Ctl, zoom: &Rc<RefCell<zoom::Zoom>>) {
    let ctl = ctl.clone();
    let aw = app.as_weak();
    let zm = zoom.clone();
    app.global::<Studio>().on_key(move |text, primary, shift, alt, ctrl, repeat| {
        let base = option_base(text.as_str()).filter(|_| alt).map(str::to_string);
        let key = match base.or_else(|| shifted_digit(text.as_str()).filter(|_| shift)) {
            Some(k) => k,
            None => match key_name(text.as_str()) {
                Some(k) => k,
                None => return false,
            },
        };
        // ⌘+ is ⇧= on most layouts: the chord is "⌘ +", without the shift.
        let shift = shift && key != "+";
        let chord = Chord { key, primary, shift, alt, ctrl };
        // Settings › Shortcuts is recording keys for an action: this chord is them.
        if !repeat
            && let Ok(mut c) = ctl.try_borrow_mut()
            && c.shortcut_key(&chord)
        {
            if let Some(a) = aw.upgrade() {
                c.update_ui(&a);
            }
            return true;
        }
        // View › Zoom In (⌘= / ⌘+ / ⌃=), Zoom Out (⌘- / ⌃-), Reset Zoom (⌘0 / ⌃0): any time,
        // Settings included.
        {
            let zoom_action = ctl.try_borrow().ok().and_then(|c| {
                c.settings
                    .keys
                    .map
                    .resolve(&chord, &Context { text_input_focused: app_text_focused(&aw), ..Default::default() })
                    .map(str::to_owned)
            });
            let step = match zoom_action.as_deref() {
                Some("view.ui_zoom_in") => Some(1),
                Some("view.ui_zoom_out") => Some(-1),
                Some("view.ui_zoom_reset") => Some(0),
                _ => None,
            };
            if let Some(step) = step {
                let percent = {
                    let mut z = zm.borrow_mut();
                    if step == 0 {
                        z.reset()
                    } else {
                        z.step(step)
                    }
                    z.percent
                };
                if let Some(a) = aw.upgrade() {
                    zm.borrow_mut().sync(a.window());
                    window_buttons::place(a.window(), percent);
                    a.window().request_redraw();
                }
                if let Ok(mut c) = ctl.try_borrow_mut() {
                    c.set_interface_zoom(percent);
                }
                return true;
            }
        }
        // The open Sig menu or key picker takes arrows, Enter, Space (and M, Delete in the picker),
        // a clip's pattern list ↑ and ↓ once it was used, and the Smart Fill box Enter to record.
        // (Not behind a modal: Settings and the dialogs keep their keys.)
        if !primary && !alt && !ctrl {
            let typing = app_text_focused(&aw);
            let used = ctl.try_borrow_mut().is_ok_and(|mut c| {
                let modal = c.modal_open();
                !modal
                    && (c.transport_menu_key(&chord.key) || (!shift && !typing && (c.composer_key(&chord.key) || c.smart_key(&chord.key))))
            });
            if used {
                if let Some(a) = aw.upgrade()
                    && let Ok(mut c) = ctl.try_borrow_mut()
                {
                    c.update_ui(&a);
                }
                return true;
            }
        }
        // ⌘F with Settings open: the cursor goes to Search settings (spec 014).
        if primary && !shift && !alt && !ctrl && chord.key.eq_ignore_ascii_case("f") && ctl.borrow().settings.open {
            if let Some(a) = aw.upgrade() {
                let s = a.global::<Studio>();
                s.set_settings_search_focus(s.get_settings_search_focus() + 1);
            }
            return true;
        }
        let chat = aw.upgrade().is_some_and(|a| a.global::<Studio>().get_chat_focused());
        let cx = {
            let c = ctl.borrow();
            Context {
                mixer_open: c.mixer_open,
                text_input_focused: app_text_focused(&aw),
                // A selected clip counts as its track selected.
                track_selected: c.selected_track.is_some() || !c.selected_clips().is_empty(),
                track_header_selected: c.selected_track.is_some() && c.selected_clip.is_none() && !c.pr.focused,
                // Selected chords take the clip keys (split, duplicate, cut, copy).
                clips_selected: c.selected_clips().len().max(usize::from(c.chords_selected())),
                midi_clip_selected: c.selected_clips().iter().any(|id| c.project().midi_clip(*id).is_some()),
                midi_editor_focused: c.pr_visible() && c.pr.focused,
                section_selected: c.selected_section.is_some(),
                range_selected: c.tools.range.is_some(),
                fx_slot_selected: c.fx_slot_selected(),
                clip_or_devices_focused: c.bottom_panel_shown(),
                chat_focused: chat,
                catalog_focused: c.files.focused,
            }
        };
        let Some(action) = ctl.borrow().settings.keys.map.resolve(&chord, &cx).map(str::to_owned) else { return false };
        // ⌘K asks about the selection; pressed again in the open chat it closes the panel.
        let action = if chat && action.starts_with("assistant.ask") { "view.toggle_assistant".to_owned() } else { action };
        // A held key repeats: tap tempo counts only real presses.
        if repeat && !repeats(&action) {
            return true;
        }
        // Settings is modal: only Escape and ⌘, reach the app while it is open.
        if ctl.borrow().settings.open && action != "view.escape" && action != "app.settings" {
            return true;
        }
        // "Device quit unexpectedly" waits for one of its buttons: Enter is the blue one.
        if ctl.borrow().autosave.crash.is_some() {
            if chord.key == "Enter" {
                let mut c = ctl.borrow_mut();
                c.crash_answer(true);
                if let Some(a) = aw.upgrade() {
                    c.update_ui(&a);
                }
            }
            return true;
        }
        // The export dialog and the unsaved-changes prompt are modal: Escape closes them (Cancel).
        {
            let mut c = ctl.borrow_mut();
            if c.export.open || c.unsaved_open || c.updates_open || c.undo_history_open || c.key_change.is_some() || c.feedback.open {
                if c.key_change.is_some() && chord.key == "Enter" {
                    c.key_change_choice(crate::transport_fields::KeyChoice::Transpose);
                } else if action == "view.escape" && !c.export_close_menu() {
                    c.dialogs_close();
                }
                drop(c);
                if let Some(a) = aw.upgrade()
                    && let Ok(mut c) = ctl.try_borrow_mut()
                {
                    c.update_ui(&a);
                }
                return true;
            }
        }
        let handled = run_action(&ctl, &action);
        if let Some(a) = aw.upgrade() {
            if let Ok(mut c) = ctl.try_borrow_mut() {
                c.update_ui(&a);
            }
            a.window().request_redraw();
        }
        handled
    });
}

#[cfg(test)]
mod tests {
    /// The modifiers the window sees with a replayed Z, and those it is left with, when the
    /// user holds `held`.
    fn replay(held: &[super::Key], primary: bool, shift: bool) -> (Vec<super::Key>, Vec<super::Key>) {
        let all = || super::PRIMARY_KEYS.into_iter().chain(super::SHIFT_KEYS);
        for k in all() {
            super::note_modifier(&super::SharedString::from(k), held.contains(&k));
        }
        let mut window = held.to_vec();
        let mut with_z = Vec::new();
        super::replay_shortcut(&"z".into(), primary, shift, |text, down| match all().find(|k| text == super::SharedString::from(*k)) {
            Some(k) => {
                window.retain(|w| *w != k);
                if down {
                    window.push(k);
                }
            }
            None if down => with_z = window.clone(),
            None => {}
        });
        (with_z, window)
    }

    #[test]
    fn a_replayed_shortcut_leaves_the_modifiers_the_user_holds() {
        use super::Key::{Control, ControlR, Shift};
        // Still held (either Ctrl key), and let go before the replay.
        assert_eq!(replay(&[Control], true, false), (vec![Control], vec![Control]));
        assert_eq!(replay(&[ControlR], true, false), (vec![ControlR], vec![ControlR]));
        assert_eq!(replay(&[], true, true), (vec![Control, Shift], vec![]));
        // Shift pressed since, for the next shortcut: undo stays undo.
        assert_eq!(replay(&[Control, Shift], true, false), (vec![Control], vec![Control, Shift]));
    }

    #[test]
    fn real_modifier_keys_are_told_apart_by_side() {
        use super::{KeyLocation, NamedKey, WinitKey, modifier_key};
        let (primary, other) =
            if cfg!(target_os = "macos") { (NamedKey::Super, NamedKey::Control) } else { (NamedKey::Control, NamedKey::Super) };
        assert_eq!(modifier_key(&WinitKey::Named(primary), KeyLocation::Left), Some(super::Key::Control));
        assert_eq!(modifier_key(&WinitKey::Named(primary), KeyLocation::Right), Some(super::Key::ControlR));
        assert_eq!(modifier_key(&WinitKey::Named(NamedKey::Shift), KeyLocation::Right), Some(super::Key::ShiftR));
        assert_eq!(modifier_key(&WinitKey::Named(other), KeyLocation::Left), None);
    }

    #[test]
    fn option_characters_map_back_to_their_keys() {
        assert_eq!(super::option_base("µ"), Some("M"));
        assert_eq!(super::option_base("¢"), Some("4"));
        assert_eq!(super::option_base("m"), None);
        assert_eq!(super::shifted_digit("$").as_deref(), Some("4"));
        assert_eq!(super::shifted_digit("‹").as_deref(), Some("3"));
    }

    #[test]
    fn app_keymap_adds_panel_toggles_without_conflicts() {
        let k = super::app_keymap();
        assert!(k.conflicts().is_empty(), "{:?}", k.conflicts());
        assert_eq!(k.chords_for("view.toggle_mixer").len(), 1);
        assert_eq!(k.chords_for("view.toggle_assistant").len(), 2);
        assert_eq!(k.chords_for("track.arm").len(), 1);
        assert_eq!(k.chords_for("track.monitor").len(), 1);
        assert_eq!(k.chords_for("track.rename").len(), 1);
        assert_eq!(k.chords_for("transport.record").len(), 1);
        assert_eq!(k.chords_for("app.settings").len(), 1);
    }

    #[test]
    fn piano_roll_keys_win_over_the_selected_clips() {
        use dstudio_core::keymap::{Chord, Context};
        let k = super::app_keymap();
        let ch = |s: &str| Chord::parse(s).unwrap();
        let timeline = Context { track_selected: true, clips_selected: 1, midi_clip_selected: true, ..Default::default() };
        let editor = Context { midi_editor_focused: true, ..timeline };
        assert_eq!(k.resolve(&ch("shift+up"), &timeline), Some("clip.transpose_up"));
        assert_eq!(k.resolve(&ch("shift+up"), &editor), Some("midi.octave_up"));
        assert_eq!(k.resolve(&ch("primary+shift+down"), &timeline), Some("clip.octave_down"));
        assert_eq!(k.resolve(&ch("up"), &timeline), Some("track.select_prev"));
        assert_eq!(k.resolve(&ch("up"), &editor), Some("midi.transpose_up"));
        assert_eq!(k.resolve(&ch("q"), &timeline), Some("clip.quantize"));
        assert_eq!(k.resolve(&ch("m"), &timeline), Some("clip.mute"));
        assert_eq!(k.resolve(&ch("m"), &editor), Some("midi.mute"));
        assert_eq!(k.resolve(&ch("left"), &timeline), Some("clip.nudge_left"));
        assert_eq!(k.resolve(&ch("left"), &Context { mixer_open: true, ..timeline }), Some("mixer.select_prev"));
        let header = Context { track_selected: true, track_header_selected: true, ..Default::default() };
        assert_eq!(k.resolve(&ch("primary+d"), &header), Some("track.duplicate"));
        assert_eq!(k.resolve(&ch("primary+d"), &timeline), Some("clip.duplicate"));
        assert_eq!(k.resolve(&ch("i"), &header), Some("track.monitor"));
        assert_eq!(k.resolve(&ch("m"), &header), Some("track.mute"));
        assert_eq!(k.resolve(&ch("s"), &Context { catalog_focused: true, ..header }), Some("browser.solo"));
        assert_eq!(k.resolve(&ch("primary+alt+m"), &Context::default()), Some("view.toggle_mixer"));
    }

    #[test]
    fn a_held_key_repeats_every_action_but_tap_tempo() {
        assert!(!super::repeats("transport.tap_tempo"));
        assert!(super::repeats("edit.undo"));
        assert!(super::repeats("timeline.zoom_in"));
    }
}
