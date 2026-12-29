//! Review and reference states (`--state`, see `cli.rs`): the scripted setups screenshots are taken of.

use crate::cli::Args;
use crate::controller::{self, BottomTab, Controller, ImportTarget};
use crate::dialogs::{ExportMenu, ExportRange};
use crate::downloads::Download;
use crate::{
    AppWindow, Ctl, Studio, Tips, clip_editor, devices, devices_ui, files, midi_in, prefs, recording, relink, shortcuts, smart_fill, tools,
    wavgen,
};
use dstudio_core::Project;
use slint::{ComponentHandle, Model};
use std::cell::RefCell;
use std::time::{Duration, Instant};

static CLIP_MENU_AUDIO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// With `review-clip-bounce-menu`: the audio clip menu opens with its Bounce submenu showing.
pub(crate) static CLIP_MENU_BOUNCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// review-clip-fades: once the default project's audio clip is in, give it a bent
/// fade-in and a straight fade-out, with the pointer on it so that they show.
pub(crate) static CLIP_FADES_REVIEW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// review-clip-takes: a 2 s loop recorded three times round (each pass louder) on the Audio
/// track, playing take 3, with its menu's Takes submenu open.
pub(crate) static CLIP_TAKES_REVIEW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// With `review-take-lanes`: the clip's take lanes open instead of its menu, two of the takes put together.
/// (`review-midi-takes` in src/cli.rs is the same for a recorded MIDI clip.)
pub(crate) static CLIP_TAKES_LANES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// review-zoom-fit(-before): 2 = clips spread over 16 bars at a close zoom, 1 = then W and H.
pub(crate) static ZOOM_FIT_REVIEW: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// review-window-<id>'s test signal: a harmonic chord on 110 Hz over low-passed noise.
#[derive(Default)]
struct WindowSignal {
    n: u64,
    seed: u32,
    lp: f64,
}

impl WindowSignal {
    const STEP: usize = 1440;

    /// Renders the next 30 ms offline with the signal as the injected input, then polls the
    /// windows at `at`.
    fn step(&mut self, c: &mut controller::Controller, at: Instant) {
        let rate = 48_000.0f64;
        let input: Vec<f32> = (0..Self::STEP)
            .map(|_| {
                let t = self.n as f64 / rate;
                self.n += 1;
                self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (self.seed >> 8) as f64 / 8_388_608.0 - 1.0;
                self.lp += 0.08 * (noise - self.lp);
                let tones: f64 = [110.0, 220.0, 330.0, 440.0, 660.0, 1320.0]
                    .iter()
                    .enumerate()
                    .map(|(h, f)| (std::f64::consts::TAU * f * t).sin() / (h + 1) as f64)
                    .sum();
                (0.18 * tones + 0.25 * self.lp + 0.02 * noise) as f32
            })
            .collect();
        let mut out = vec![0f32; 2 * Self::STEP];
        if let Err(e) = c.engine.render_offline_with_input(&input, 1, &mut out) {
            c.set_status(format!("review-window: {e}"), 10);
            return;
        }
        c.panel_poll_views_at(at);
        c.poll_window_meters_at(at);
    }
}

/// Synth test state (osc 2 FM, LFO 1 slow, 2 routes, one macro
/// mapping, Tape off / Chorus / Delay / Reverb); not a factory sound.
fn synth_test_state(device: dstudio_core::DeviceId) -> dstudio_core::Command {
    let params = [
        ("osc1_wave", 1.0),
        ("osc1_shape", 0.1),
        ("osc1_level", 0.8),
        ("osc2_wave", 5.0),
        ("osc2_shape", 0.25),
        ("osc2_octave", 3.0),
        ("osc2_fine", 7.0),
        ("osc2_level", 0.3),
        ("sub_level", 0.0),
        ("cutoff", 2400.0),
        ("resonance", 0.1),
        ("filter_drive", 0.2),
        ("filter_env", 0.25),
        ("filter_velocity", 0.35),
        ("env2_attack", 0.002),
        ("amp_attack", 0.004),
        ("amp_decay", 0.9 * 1.0),
        ("amp_sustain", 0.35),
        ("amp_release", 1.1),
        ("volume", -0.74),
        ("env2_decay", 0.9),
        ("env2_sustain", 0.1),
        ("lfo1_rate", 0.18),
        ("lfo2_rate", 5.0),
        ("unison_voices", 2.0),
        ("unison_detune", 0.18),
        ("unison_spread", 0.8),
        ("mod1_source", 3.0),
        ("mod1_target", 5.0),
        ("mod1_amount", 0.2),
        ("mod2_source", 7.0),
        ("mod2_target", 11.0),
        ("mod2_amount", 0.35),
        ("mod3_source", 0.0),
        ("mod3_target", 0.0),
        ("mod3_amount", 0.0),
        ("macro1_name", 12.0),
        ("macro2_name", 18.0),
        ("macro3_name", 7.0),
        ("macro4_name", 6.0),
        ("map1_macro", 1.0),
        ("map1_param", 22.0),
        ("map1_from", 0.693),
        ("map1_to", 0.943),
        ("fx1_on", 0.0),
        ("fx3_type", 7.0),
        ("fx3_on", 1.0),
        ("fx4_type", 8.0),
        ("fx4_on", 1.0),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    dstudio_core::Command::SetDeviceParams { device, params, preset: Some("Test: reference-synth".into()) }
}

/// Four chords on the Chords row, and under them a clip on `track` that walks over white keys.
fn follow_review_song(track: dstudio_core::TrackId, id: dstudio_core::ClipId) -> dstudio_core::Command {
    use dstudio_core::chord::{Chord, ChordEvent, Modifier, Quality};
    use dstudio_core::{Command, MidiClip, PPQ};
    let bar = 4 * PPQ;
    let chords = [(0, Quality::Major), (9, Quality::Minor), (5, Quality::Major), (7, Quality::Major)];
    let chords = (0..).zip(chords).map(|(i, (root, quality))| ChordEvent {
        start: i * bar,
        length: bar,
        chord: Chord::new(root, quality, Modifier::None),
    });
    let notes = (0..).zip([60, 64, 62, 67, 60, 65, 64, 60]).map(|(i, pitch)| dstudio_core::midi::Note {
        id: i as u32 + 1,
        pitch,
        start: i * bar / 2,
        length: bar / 2 - PPQ / 4,
        velocity: 100,
        muted: false,
    });
    let clip = MidiClip { id, notes: notes.collect(), ..MidiClip::empty(0, 4 * bar) };
    let commands = vec![Command::SetChords { chords: chords.collect() }, Command::AddMidiClip { track, clip }];
    Command::Batch { label: "Review".into(), commands }
}

/// Set up the state `args` asks for, in the order the states build on each other. The returned
/// timer opens `--clip-menu`; it runs while it is held.
pub(crate) fn apply(args: &Args, app: &AppWindow, ctl: &Ctl) -> slint::Timer {
    midi_clip(args, app, ctl);
    synth_and_input_menu(args, ctl);
    clip_menus(args, ctl);
    patterns(args, app, ctl);
    lanes_and_files(args, ctl);
    automation(args, app, ctl);
    let clip_menu_timer = clip_menu(args, ctl);
    settings_pages(args, ctl);
    effect_chains(args, ctl);
    timeline_edits(args, app, ctl);
    devices(args, ctl);
    mixer(args, app, ctl);
    recording(args, ctl);
    settings_details(args, app, ctl);
    clip_menu_timer
}

/// A MIDI clip open in the piano roll.
fn midi_clip(args: &Args, app: &AppWindow, ctl: &Ctl) {
    if args.midi_state > 0 {
        // reference-midi-clip / reference-pianoroll: default project, Instrument track selected, 1-bar MIDI clip at bar 6.
        let mut c = ctl.borrow_mut();
        let inst = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id);
        if let Some(t) = inst {
            c.select_track(t);
        }
        c.seek_beats(20.0);
        let clip = c.insert_midi_clip();
        if args.midi_state == 2 {
            c.select_clip(clip);
            c.seek_beats(22.0); // 00:11.000
        }
        if let (5..=7 | 10..=14 | 17..=20, Some(id)) = (args.midi_state, clip) {
            // REVIEW STATE: an E minor line with one out-of-scale note (F4), the clip's scale set
            // to E Minor with the footer Scale on; 6 adds scale rows, 7 opens the Scale type menu.
            let line = [(64u8, 0i64), (67, 1), (71, 2), (69, 3), (67, 4), (65, 5), (66, 6), (64, 7), (59, 8), (62, 10), (64, 12), (71, 14)];
            let notes = line
                .iter()
                .enumerate()
                .map(|(i, &(pitch, s))| dstudio_core::midi::Note {
                    id: i as u32 + 1,
                    pitch,
                    start: s * 240,
                    length: 220,
                    velocity: 96,
                    muted: false,
                })
                .collect();
            c.execute(dstudio_core::Command::SetMidiNotes { clip: id, notes });
            c.execute(dstudio_core::Command::SetClipScale {
                clip: id,
                scale: Some(dstudio_core::scale::ClipScale {
                    key: Some(dstudio_core::scale::ScaleKey { root: 6, kind: 1 }),
                    highlight: true,
                    fold: false,
                }),
            });
            c.select_clip(clip);
            c.seek_beats(22.0);
            c.pr_sync_clip();
            if args.midi_state == 6 {
                c.pr_action("scale_fold");
            }
            if args.midi_state == 7 {
                c.clip_menu_open(9);
            }
            if args.midi_state == 17 {
                // REVIEW STATE: notes at different velocities, three muted, one of those and one
                // that plays selected, the pencil on.
                let mut notes = c.project().midi_clip(id).map(|m| m.notes.clone()).unwrap_or_default();
                for n in &mut notes {
                    n.velocity = [40, 64, 90, 127][n.id as usize % 4];
                    n.muted = matches!(n.id, 3 | 4 | 10);
                }
                c.execute(dstudio_core::Command::SetMidiNotes { clip: id, notes });
                c.pr.selected = [4, 5].into();
                c.pr.pen = true;
            }
            if (18..=19).contains(&args.midi_state) {
                // REVIEW STATE: a mod wheel swell in its lane, the last points selected; 19 opens
                // the lane list.
                let points = (0..16)
                    .map(|i| dstudio_core::ControllerPoint { at: i * 240, value: 20 + (90.0 * (i as f64 * 0.3).sin().abs()) as u16 })
                    .collect();
                let controller = dstudio_core::Controller::ModWheel;
                c.execute(dstudio_core::Command::SetControllerPoints { clip: id, controller, points });
                c.lane_pick(1);
                c.pr.lane_h = 110.0;
                c.pr.lane_selected = [12 * 240, 13 * 240, 14 * 240].into();
                if args.midi_state == 19 {
                    c.clip_menu_open(10);
                }
            }
            if args.midi_state == 20 {
                c.toggle_panels_stacked();
            }
            if args.midi_state == 11 {
                // REVIEW STATE: zoomed in with both toolbar sliders, panned a beat in, snap 1/8.
                c.snap_menu_pick(5);
                c.pr_zoom(1, 0.45);
                c.pr_zoom(0, 0.8);
                c.pr.hstart += 1.0;
            }
            if args.midi_state == 12 {
                // REVIEW STATE: musical typing on, C4, E4, G4 and C#4 held (octave up first).
                c.pr.focused = true;
                c.typing_toggle();
                for k in ["x", "a", "d", "g", "w"] {
                    c.typing_key(k, true, false, false);
                }
            }
            if args.midi_state == 13 {
                // REVIEW STATE: the line mirrored by Reverse (nothing selected, so every note).
                c.pr_action("reverse");
            }
            if args.midi_state == 14 {
                // REVIEW STATE: the velocity lane open under the line, accents on the beats,
                // two notes selected.
                let vels = [118u8, 64, 88, 52, 110, 60, 84, 46, 122, 72, 100, 90];
                let notes = c
                    .pr_clip()
                    .map(|m| m.notes.iter().zip(vels).map(|(n, v)| dstudio_core::midi::Note { velocity: v, ..*n }).collect())
                    .unwrap_or_default();
                c.execute(dstudio_core::Command::SetMidiNotes { clip: id, notes });
                c.pr.selected = [5, 6].into();
                c.pr_action("velocity_lane");
            }
        }
        if args.midi_state == 21 {
            c.select_clip(None);
            c.toggle_panels_stacked();
        }
        if let (8..=9, Some(id)) = (args.midi_state, clip) {
            // REVIEW STATE: a one-bar line in a four-bar clip that loops beats 2 to 4 of the
            // bar (the first pass plays the whole bar, then the loop repeats); 9 turns Loop off.
            let line = [(60u8, 0i64), (64, 2), (67, 4), (72, 6), (71, 8), (67, 10), (64, 12), (62, 14)];
            let notes = line
                .iter()
                .enumerate()
                .map(|(i, &(pitch, s))| dstudio_core::midi::Note {
                    id: i as u32 + 1,
                    pitch,
                    start: s * 240,
                    length: 220,
                    velocity: 96,
                    muted: false,
                })
                .collect();
            let bar = 4 * dstudio_core::PPQ;
            c.execute(dstudio_core::Command::SetMidiNotes { clip: id, notes });
            c.execute(dstudio_core::Command::SetMidiLoop {
                clip: id,
                clip_loop: Some(dstudio_core::midi::ClipLoop { on: true, start: bar / 4, end: bar, span: 0 }),
                length: 4 * bar,
            });
            c.select_clip(clip);
            c.seek_beats(22.0);
            c.pr_sync_clip();
            if args.midi_state == 9 {
                c.pr_action("loop");
            }
        }
        if let (15..=16, Some(id)) = (args.midi_state, clip) {
            // REVIEW STATE: a one-bar line with looping off (15), then as the clip's top-right
            // corner drag leaves it (16): looping on, repeated over a second bar.
            let line = [(60u8, 0i64), (64, 2), (67, 4), (72, 6), (71, 8), (67, 10), (64, 12), (62, 14)];
            let notes = line
                .iter()
                .enumerate()
                .map(|(i, &(pitch, s))| dstudio_core::midi::Note {
                    id: i as u32 + 1,
                    pitch,
                    start: s * 240,
                    length: 220,
                    velocity: 96,
                    muted: false,
                })
                .collect();
            let bar = 4 * dstudio_core::PPQ;
            let on = args.midi_state == 16;
            c.execute(dstudio_core::Command::SetMidiNotes { clip: id, notes });
            c.execute(dstudio_core::Command::SetMidiLoop {
                clip: id,
                clip_loop: Some(dstudio_core::midi::ClipLoop { on, ..dstudio_core::midi::ClipLoop::whole(bar) }),
                length: if on { 2 * bar } else { bar },
            });
            c.select_clip(clip);
            c.seek_beats(22.0);
            c.pr_sync_clip();
        }
        if (3..=4).contains(&args.midi_state) {
            // REVIEW STATE: a loosely played line (16ths, up to 40 ticks off), a ghost octave
            // and a blip, then (state 4) the toolbar's Smart Quantize on it.
            let jitter: [(u8, i64); 16] = [
                (60, 0),
                (63, 31),
                (67, -22),
                (70, 38),
                (72, -12),
                (70, 27),
                (67, -35),
                (63, 18),
                (60, 9),
                (63, -28),
                (67, 36),
                (70, -15),
                (72, 24),
                (75, -38),
                (72, 11),
                (67, -20),
            ];
            let mut notes: Vec<dstudio_core::midi::Note> = jitter
                .iter()
                .enumerate()
                .map(|(i, &(pitch, j))| dstudio_core::midi::Note {
                    id: i as u32 + 1,
                    pitch,
                    start: (i as i64 * 240 + j).max(0),
                    length: 200 + (i as i64 % 3) * 25,
                    velocity: 96,
                    muted: false,
                })
                .collect();
            notes.push(dstudio_core::midi::Note { id: 17, pitch: 84, start: 4 * 240 + 15, length: 180, velocity: 30, muted: false });
            notes.push(dstudio_core::midi::Note { id: 18, pitch: 55, start: 2210, length: 30, velocity: 8, muted: false });
            if let Some(clip) = clip {
                c.execute(dstudio_core::Command::SetMidiNotes { clip, notes });
            }
            c.select_clip(clip);
            c.seek_beats(22.0);
            if args.midi_state == 4 {
                c.pr_action("smart_quantize");
            }
        }
    }
    if args.midi_state == 10 {
        // REVIEW STATE: the scale state with the keyboard focus on the footer's Root note (Tab,
        // once the window is up and its shortcuts have taken the focus).
        let aw = app.as_weak();
        slint::Timer::single_shot(Duration::from_millis(400), move || {
            let Some(app) = aw.upgrade() else { return };
            for _ in 0..60 {
                if app.global::<Studio>().get_footer_focus() == 2 {
                    break;
                }
                app.window().dispatch_event(slint::platform::WindowEvent::KeyPressed { text: slint::platform::Key::Tab.into() });
                app.window().dispatch_event(slint::platform::WindowEvent::KeyReleased { text: slint::platform::Key::Tab.into() });
            }
        });
    }
}

/// Instrument track 1 with a one-bar MIDI clip at bar 6, Audio track 2 selected, playhead
/// 00:11.000, Devices tab.
fn instrument_and_audio_tracks(c: &mut Controller) {
    let mut p = Project::default();
    p.tracks.swap(0, 1);
    c.replace_project(p);
    let inst = c.project().tracks[0].id;
    let audio = c.project().tracks[1].id;
    c.select_track(inst);
    c.seek_beats(20.0);
    c.insert_midi_clip();
    c.select_track(audio);
    c.set_bottom_tab(BottomTab::Devices);
    c.seek_beats(22.0);
}

/// The Synth's card, the fake device listing and the input menu.
fn synth_and_input_menu(args: &Args, ctl: &Ctl) {
    if args.synth_state {
        // reference-synth: default project, Instrument track selected (playhead at bar 6), Devices tab,
        // Oscillators page. The oscillator values come from a TEST-STATE preset built here (not a
        // factory preset) so the displays show a fixed, known state.
        let mut c = ctl.borrow_mut();
        let inst = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id);
        if let Some(t) = inst {
            c.select_track(t);
            let device = c.project().track(t).and_then(|t| t.instrument_plugin.as_ref()).map(|d| d.id);
            if let Some(device) = device {
                c.execute(synth_test_state(device));
            }
        }
        c.set_bottom_tab(BottomTab::Devices);
        c.synth_page(args.synth_page.unwrap_or(0));
        c.seek_beats(20.0);
        if args.synth_presets_review {
            c.synth_pill(devices_ui::synth::act::PRESETS, 0, 1020.0, 520.0, 160.0);
        }
        if args.instrument_sounds_review {
            c.browser_tab(0);
            for k in ["i/builtin", "i/b/synth", "i/b/synth/Bass"] {
                c.devices.expanded.insert(k.into());
            }
            c.devices.selected = Some("i/b/synth/Bass/Rubber Acid".into());
            if args.sound_preview_review {
                c.devices.expanded.remove("i/b/synth/Bass");
                c.devices.expanded.insert("i/b/synth/Drums".into());
                c.devices.selected = Some("i/b/synth/Drums/Analog Kick".into());
                // Drums is the tenth category: scroll it to the top of the tree.
                c.devices.tree_scroll = 11.0 * devices::TREE_ROW;
                let factory = &dstudio_core::builtin::synth_v2::SYNTH_V2.factory;
                if let Some(i) = factory.iter().position(|f| f.name == "Analog Kick") {
                    c.preview_sound(i);
                }
            }
        }
    }
    if args.input_menu_state || (args.settings_state && !args.settings_devices_review) {
        // SCREENSHOT-ONLY fake device listing (recording::screenshot_fake_devices), never
        // configured on the engine: "Built-in Speakers" / "Built-in Microphone", 48 kHz, 1024.
        let mut c = ctl.borrow_mut();
        c.settings.fake_devices = true;
        let a = &mut c.settings.prefs.audio;
        (a.output, a.output_name) = (Some("fake:speakers".into()), Some("Built-in Speakers".into()));
        (a.input, a.input_name) = (Some("fake:microphone".into()), Some("Built-in Microphone".into()));
        (a.sample_rate, a.buffer_size) = (48_000.0, 1024);
    }
    if args.input_menu_state {
        // reference-input-menu: Instrument track 1 (1-bar MIDI clip at bar 6), Audio track 2 selected,
        // playhead 00:11.000, Devices tab, "In" popup open ("None ✓", "Input 1 (Mono)").
        let mut c = ctl.borrow_mut();
        instrument_and_audio_tracks(&mut c);
        c.open_input_menu();
    }
    if args.plugin_outputs_review > 0 {
        // review-plugin-outputs-*: the multi-output test CLAP (extra outputs "Kick" and "Snare") on
        // the instrument track, renamed "Drums". -in: "Create Tracks for Outputs" added Kick and
        // Snare; the Audio track is selected with its "In" popup open. -menu: the instrument menu
        // before that, offering the two outputs.
        let mut c = ctl.borrow_mut();
        instrument_and_audio_tracks(&mut c);
        let (inst, audio) = (c.project().tracks[0].id, c.project().tracks[1].id);
        let plugin = crate::plugin_outputs::test_plugin();
        c.trust_test_plugin(plugin.clone());
        c.execute(dstudio_core::Command::RenameTrack { track: inst, name: "Drums".into() });
        c.execute(dstudio_core::Command::SetInstrumentPlugin { track: inst, device: Some(dstudio_core::Device::new(plugin)) });
        if args.plugin_outputs_review == 1 {
            c.create_output_tracks(inst);
            c.select_track(audio);
            c.open_input_menu();
        } else {
            c.select_track(inst);
            c.open_inst_menu(260.0, 220.0);
        }
    }
}

/// Clip menus, and the audio the fades and takes states import.
fn clip_menus(args: &Args, ctl: &Ctl) {
    CLIP_MENU_AUDIO.store(args.clip_menu_audio, std::sync::atomic::Ordering::Relaxed);
    if CLIP_FADES_REVIEW.load(std::sync::atomic::Ordering::Relaxed) || args.clip_menu_audio {
        // A 4 s pad (three detuned sines) on the Audio track at bar 2 (review-clip-menu opens its menu).
        let dir = std::env::temp_dir().join("device-studio-review");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("Pad.wav");
        let pad: Vec<f32> = (0..192_000)
            .map(|i| {
                let t = i as f32 / 48_000.0;
                [220.0f32, 277.2, 329.6].iter().map(|f| 0.18 * (std::f32::consts::TAU * f * t).sin()).sum::<f32>()
                    * (1.0 + 0.3 * (std::f32::consts::TAU * 0.75 * t).sin())
            })
            .collect();
        if wavgen::write_wav_pcm(&path, 48_000, 1, 24, &pad).is_ok() {
            let mut c = ctl.borrow_mut();
            if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Audio).map(|t| t.id) {
                c.import_files(vec![path], controller::ImportTarget::Track(t), Some(4 * dstudio_core::PPQ));
            }
        }
    }
    if CLIP_TAKES_REVIEW.load(std::sync::atomic::Ordering::Relaxed) {
        // Three 2 s passes of a plucked phrase, each louder than the last, as one file.
        let dir = std::env::temp_dir().join("device-studio-review");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("Loop take.wav");
        let take: Vec<f32> = (0..288_000)
            .map(|i| {
                let (pass, j) = (i / 96_000, i % 96_000);
                let (note, k) = (j / 12_000, (j % 12_000) as f32 / 48_000.0);
                let f = [220.0f32, 261.6, 329.6, 392.0][(note + pass) % 4];
                [0.25f32, 0.5, 0.8][pass] * (-k * 9.0).exp() * (std::f32::consts::TAU * f * k).sin()
            })
            .collect();
        if wavgen::write_wav_pcm(&path, 48_000, 1, 24, &take).is_ok() {
            let mut c = ctl.borrow_mut();
            if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Audio).map(|t| t.id) {
                c.import_files(vec![path], controller::ImportTarget::Track(t), Some(4 * dstudio_core::PPQ));
            }
        }
    }
    if args.clip_menu_state {
        let mut c = ctl.borrow_mut();
        if let Some(inst) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            c.select_track(inst);
            c.seek_beats(20.0);
            if let Some(id) = c.insert_midi_clip() {
                c.open_clip_menu(id, 700.0, 215.0, (10_000.0, 10_000.0));
            }
        }
    }
}

/// Composer patterns and the step sequencer.
fn patterns(args: &Args, app: &AppWindow, ctl: &Ctl) {
    if let Some(state) = args.patterns_state {
        let mut c = ctl.borrow_mut();
        if let Some(inst) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            c.select_track(inst);
            if state == 2 {
                c.execute(dstudio_core::Command::SetInstrumentPlugin {
                    track: inst,
                    device: Some(dstudio_core::builtin::drum_rack::DRUM_RACK.instantiate()),
                });
            }
            c.seek_beats(20.0);
            if let Some(id) = c.insert_midi_clip() {
                c.select_clip(Some(id));
                if state >= 1 {
                    c.composer_create();
                }
                if state == 3 {
                    // Shape tab on a lead: two voices, shorter notes, a little late, eighth repeats.
                    c.composer_type(3);
                    c.composer_tab(true);
                    c.composer_shape(1, 4, 1.0);
                    c.composer_shape(3, 0, 0.3);
                    c.composer_shape(3, 2, 0.0);
                    c.composer_shape(6, 0, 0.6);
                    c.composer_shape(6, 2, 0.0);
                    c.composer_shape(7, 3, 1.0);
                    c.composer_shape(7, 3, 1.0);
                }
                if state == 4 {
                    c.clip_menu_open(5);
                }
                if state == 5 {
                    // Shape curves on chords: Velocity ramps up (edited), Density drawn beat by beat.
                    use dstudio_core::shape::ShapeKey;
                    c.composer_tab(true);
                    c.shape_draw_toggle();
                    c.shape_stroke(ShapeKey::Density, 1, &[(0.0, 1.0), (1.0, 0.55), (2.0, 0.9), (3.0, 0.4), (3.9, 0.4)]);
                    c.shape_stroke(ShapeKey::Velocity, 2, &[(0.0, 0.3), (2.0, 0.6), (4.0, 1.0)]);
                }
                if state == 7 {
                    c.clip_menu_open(13);
                }
                if state == 8 {
                    c.composer_way(true);
                    c.composer_controls_toggle();
                }
                if state == 6 {
                    // Chord controls and the arp: Air, Tension drawn per beat, a sixteenth arp.
                    use dstudio_core::shape::ShapeKey;
                    c.composer_tab(true);
                    c.composer_shape(8, 0, 0.67);
                    c.composer_shape(8, 2, 0.0);
                    for _ in 0..3 {
                        c.composer_shape(13, 3, 1.0);
                    }
                    c.shape_draw_toggle();
                    c.shape_stroke(ShapeKey::Tension, 1, &[(0.0, 0.0), (1.0, 0.0), (2.0, 0.5), (3.0, 0.9), (3.9, 0.9)]);
                    if let Some(mid) = c
                        .pr_clip()
                        .filter(|m| !m.notes.is_empty())
                        .map(|m| m.notes.iter().map(|n| n.pitch as f32).sum::<f32>() / m.notes.len() as f32)
                    {
                        use crate::clip_editor::pianoroll::{GRID_Y, ROW_H};
                        c.pr.scroll = (127.0 - mid) * ROW_H + ROW_H / 2.0 - (c.pr.size.1 - GRID_Y) / 2.0;
                    }
                }
            }
        }
    }
    if let Some(lane) = args.seq_state {
        // Drum Rack track with a one-bar drum pattern (Pad 1 on steps 1, 5, 9, 13, Pad 2 on 5, Pad 3 on 9), plus lane values to show.
        use dstudio_core::steps::StepLane;
        let mut c = ctl.borrow_mut();
        if let Some(inst) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            c.select_track(inst);
            c.execute(dstudio_core::Command::SetInstrumentPlugin {
                track: inst,
                device: Some(dstudio_core::builtin::drum_rack::DRUM_RACK.instantiate()),
            });
            c.seek_beats(16.0);
            if let Some(id) = c.insert_midi_clip() {
                let mut p = c.project().midi_clip(id).and_then(|m| m.pattern.clone()).unwrap_or_default();
                for (key, step) in [(36, 0), (36, 4), (36, 8), (36, 12), (37, 4), (38, 8)] {
                    p = p.toggled(key, step);
                }
                if lane == 5 {
                    // An 80-step pattern (a 20-beat clip converted past the 64-step Length choices),
                    // playing on step 69: Follow playhead shows page 3 with the ring on step 69.
                    let mut long = dstudio_core::steps::StepPattern { steps: 80, ..p.clone() };
                    for bar in 1..5 {
                        for c in &p.cells {
                            long = long.toggled(c.key, c.step + bar * 16);
                        }
                    }
                    p = long.toggled(42, 68).toggled(42, 70);
                    if let Some(m) = c.project().midi_clip(id).cloned() {
                        c.execute(dstudio_core::Command::ResizeMidiClip { clip: id, start: m.start, length: p.length() });
                    }
                }
                if (1..5).contains(&lane) || lane == 6 {
                    p = p.toggled(42, 2).toggled(42, 6).toggled(42, 10).toggled(42, 14).with_row_flag(39, false);
                    p = p.with_lane(42, 2, StepLane::Velocity, 60).with_lane(42, 10, StepLane::Velocity, 30);
                    p = p.with_lane(42, 6, StepLane::Offset, 25).with_lane(42, 14, StepLane::Offset, -20);
                    p = p.with_lane(37, 4, StepLane::Repeat, 3).with_lane(38, 8, StepLane::Tie, 2);
                }
                c.execute(dstudio_core::Command::SetStepPattern { clip: id, pattern: Some(p) });
                c.select_clip(Some(id));
                c.seq_lane(match lane {
                    5 => 0,
                    6 => 1,
                    l => l,
                });
                if lane == 5 {
                    c.seek_beats(16.0 + 17.0);
                    let _ = c.engine.play();
                }
                if lane == 6 {
                    // The Velocity tab's tooltip, as after a second of hover.
                    let tips = app.global::<Tips>();
                    let panel = app.window().size().to_logical(app.window().scale_factor()).height - 5.0 - c.bottom_h();
                    tips.invoke_enter(StepLane::Velocity.spec().tip.into(), 260.0 + 208.0 - 13.35, panel + 27.0 + 3.0, 21.0);
                    tips.set_on(true);
                }
            }
        }
    }
}

/// Automation lanes shown, track heights, sections and the Files browser.
fn lanes_and_files(args: &Args, ctl: &Ctl) {
    if args.automation_state {
        // reference-automation: same project layout as reference-input-menu (Instrument 1 with a MIDI clip at bar 6, Audio 2
        // selected, playhead 00:11.000, Devices tab) with the automation lanes shown.
        let mut c = ctl.borrow_mut();
        instrument_and_audio_tracks(&mut c);
        c.auto_toggle_shown();
    }
    if args.live_state {
        let mut c = ctl.borrow_mut();
        let first = c.project().tracks[0].id;
        c.select_track(first);
        c.auto_toggle_shown();
    }
    if args.splitters_review == 1 {
        let mut c = ctl.borrow_mut();
        let ids: Vec<_> = c.project().tracks.iter().map(|t| t.id).collect();
        for (track, height) in ids.into_iter().zip([0.25, 0.5, 2.0]) {
            let _ = c.doc.set_track_height(track, height);
        }
    }
    if args.sections_review > 0 {
        let mut c = ctl.borrow_mut();
        for _ in 0..args.sections_review.min(2) {
            c.insert_section(None);
        }
        if args.sections_review == 3 {
            // The first marker's menu with Color › open (window size of the review screenshots).
            if let Some(id) = c.project().sections.first().map(|s| s.id) {
                use controller::MenuAction::*;
                let items = [Cut, Copy, Paste, Duplicate, SectionRename, SectionColor, SectionInsert, SectionDelete, SectionClear];
                c.open_menu(items.iter().map(|&a| (a, a != Paste)).collect(), 560.0, 200.0, (1440.0, 820.0));
                c.menu.section = Some(id);
                c.menu.sub_for = Some(SectionColor);
                c.menu.sub_open = true;
            }
        }
        c.ui_dirty = true;
    }
    if args.splitters_review == 2 {
        ctl.borrow_mut().doc.set_bottom_panel_height("devices", Some(0.0));
    }
    if args.files_review > 0 {
        // Generated media and projects in a temporary folder, never the user's own files.
        let root = std::env::temp_dir().join(format!("dstudio-review-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let projects = root.join("Projects");
        let _ = std::fs::create_dir_all(&projects);
        let audio = root.join("audio");
        let _ = std::fs::create_dir_all(&audio);
        let rate = 48_000;
        let steady: Vec<f32> = (0..rate * 2).map(|i| 0.5 * (std::f32::consts::TAU * 220.0 * i as f32 / rate as f32).sin()).collect();
        let _ = wavgen::write_wav(&audio.join("sine-a220-steady.wav"), rate as u32, 1, &steady);
        let _ = wavgen::write_wav(&audio.join("sine-a440-pulsed.wav"), rate as u32, 1, &wavgen::sine_bursts(rate as u32));
        let mut c = ctl.borrow_mut();
        c.files.projects_dir = Some(projects.clone());
        if args.files_review == 3 {
            let mut p = c.project().clone();
            p.assets.push(dstudio_core::Asset {
                id: dstudio_core::AssetId(p.next_id),
                relative_path: None,
                absolute_path: audio.join("sine-a220-steady.wav").to_string_lossy().into_owned(),
                sample_rate: rate as f64,
                channels: 1,
                frames: rate as u64 * 2,
            });
            p.next_id += 1;
            p.tracks[1].midi_clips.push(dstudio_core::MidiClip::empty(0, 4 * dstudio_core::PPQ));
            let song = projects.join(format!("Song.{}", dstudio_core::persist::EXTENSION));
            let _ = dstudio_core::persist::save(&p, &song);
            c.browser_section(files::SECTION_FILES);
            c.files_tab(files::TAB_PROJECTS);
            c.files_expand(files::FileItem::Project(song));
        } else if args.files_review == 6 {
            let templates = root.join("Templates");
            for name in ["Band demo", "Beat sketch"] {
                let _ = dstudio_core::persist::save(c.project(), &templates.join(format!("{name}.{}", dstudio_core::persist::EXTENSION)));
            }
            c.files.sort_name = true;
            c.files.selected =
                Some(files::FileItem::Project(templates.join(format!("Beat sketch.{}", dstudio_core::persist::EXTENSION))).key());
            c.templates.dir = Some(templates);
            c.files_tab(files::TAB_TEMPLATES);
        } else if args.files_review >= 2 {
            c.files_add_folder(&audio);
            c.files_expand(files::FileItem::Folder(audio.clone()));
            c.files.sort_open = args.files_review == 5;
            if args.files_review == 4 {
                // Preview of the pulsed file, shown 30 % in (no audio device: the voice never advances).
                let path = audio.join("sine-a440-pulsed.wav");
                let loaded = c.engine.load_file(&path).map_err(|e| e.to_string());
                c.files.selected = Some(path.to_string_lossy().into_owned());
                c.files.audition.loading = Some(path.clone());
                c.finish_audition(path, loaded);
                if let Some((id, frames)) = c.files.audition.asset {
                    c.audition_play(id, frames * 3 / 10);
                }
            }
        } else {
            c.browser_section(files::SECTION_FILES);
            c.files_tab(files::TAB_PROJECTS);
        }
    }
}

/// Automation lanes with points, their picker and menus.
fn automation(args: &Args, app: &AppWindow, ctl: &Ctl) {
    if args.automation_review > 0 {
        use dstudio_core::{AutoPoint, AutomationLane, AutomationTarget, SynthParam};
        let pt = |beat: i64, value: f32, curve: f32| AutoPoint { time: beat * dstudio_core::PPQ, value, curve };
        let mut c = ctl.borrow_mut();
        let (audio, inst) = (c.project().tracks[0].id, c.project().tracks[1].id);
        c.select_track(inst);
        c.seek_beats(20.0);
        c.insert_midi_clip();
        let lanes = [
            (
                Some(audio),
                AutomationLane {
                    target: AutomationTarget::Volume,
                    enabled: true,
                    points: vec![pt(0, -24.0, 0.0), pt(8, 0.0, -0.6), pt(16, -12.0, 0.0), pt(24, -6.0, 0.5), pt(32, -60.0, 0.0)],
                },
            ),
            (
                Some(audio),
                AutomationLane { target: AutomationTarget::Pan, enabled: false, points: vec![pt(4, -0.5, 0.0), pt(20, 0.5, 0.0)] },
            ),
            (
                Some(inst),
                AutomationLane {
                    target: AutomationTarget::Synth { param: SynthParam::FilterCutoff },
                    enabled: true,
                    points: vec![pt(0, 200.0, 0.0), pt(16, 8000.0, 0.0), pt(20, 800.0, 0.0)],
                },
            ),
            (
                None,
                AutomationLane {
                    target: AutomationTarget::Volume,
                    enabled: true,
                    points: vec![pt(0, 0.0, 0.0), pt(28, 0.0, 0.0), pt(36, -60.0, 0.4)],
                },
            ),
        ];
        for (key, lane) in lanes {
            c.auto_commit(key, lane);
        }
        c.auto.targets.insert(Some(inst), AutomationTarget::Synth { param: SynthParam::FilterCutoff });
        c.auto.expanded.insert(audio);
        c.auto_toggle_shown();
        c.auto.sel = Some((Some(audio), AutomationTarget::Volume, vec![1]));
        c.set_bottom_tab(BottomTab::Devices);
        c.seek_beats(22.0);
        if args.automation_review == 2 {
            let y = 78.0 + 66.5 + c.view.track_offset(1) + 48.5 + 17.0;
            c.auto_open_picker(Some(inst), 262.0 + 42.0, y);
            c.auto_picker_pick(1);
        }
        // Audio's rows: Pan (it has points), then + adds Mute below it; the first row shows
        // its × and + (4), or its menu is open (5).
        if args.automation_review >= 4 {
            c.auto_add_extra(audio, 0);
            if args.automation_review == 4 {
                app.global::<Studio>().set_auto_extra_shown_hot(0);
            }
            if args.automation_review == 5 {
                let y = 78.0 + 66.5 + c.view.track_offset(0) + c.view.pitch(0) + 20.0;
                c.open_auto_lane_menu(audio, 0, 380.0, y);
            }
        }
        if args.automation_review == 3
            && let Some(dev) = c.synth_device()
        {
            let def = &dstudio_core::builtin::synth_v2::SYNTH_V2;
            let target = AutomationTarget::Builtin { device: dev, device_type: def.id.into(), param: "cutoff".into() };
            let points = vec![pt(0, 300.0, 0.0), pt(12, 4000.0, 0.0), pt(20, 900.0, 0.0)];
            c.auto_commit(Some(inst), AutomationLane { target: target.clone(), enabled: true, points });
            c.auto.targets.insert(Some(inst), target.clone());
            c.auto.hover = Some((Some(inst), target, 1));
            // Audio's lanes folded so the Instrument row (and its lane in Hz) is in view.
            c.auto.expanded.remove(&audio);
            if let Some(i) = def.index_of("cutoff") {
                c.synth_knob_menu(i, 560.0, 640.0);
            }
        }
    }
}

/// `--clip-menu`: the dropdown opens once its editor is on screen (the audio clip state imports first).
fn clip_menu(args: &Args, ctl: &Ctl) -> slint::Timer {
    let clip_menu_timer = slint::Timer::default();
    if let Some(m) = args.clip_menu {
        let ctl = ctl.clone();
        // Opens after its editor has been on screen for 10 ticks, so the editor is drawn first.
        let shown_ticks = std::cell::Cell::new(0u32);
        let started = Instant::now();
        clip_menu_timer.start(slint::TimerMode::Repeated, Duration::from_millis(20), move || {
            if shown_ticks.get() < 10 && started.elapsed() > Duration::from_secs(3) {
                eprintln!("device-studio: --clip-menu {m}: its editor never appeared; use a --state that shows it (0, 1: an audio clip; 3, 4, 5: a MIDI clip)");
                std::process::exit(2);
            }
            let Ok(mut c) = ctl.try_borrow_mut() else { return };
            if shown_ticks.get() > 10 || !c.clip_menu_shown(m) {
                shown_ticks.set(if c.clip_menu_shown(m) { shown_ticks.get() } else { 0 });
                return;
            }
            shown_ticks.set(shown_ticks.get() + 1);
            if shown_ticks.get() == 10 {
                c.clip_menu_open(m);
            }
        });
    }
    clip_menu_timer
}

/// Settings › Audio and Plugins, and the effects browser.
fn settings_pages(args: &Args, ctl: &Ctl) {
    if args.settings_state {
        let mut c = ctl.borrow_mut();
        c.open_settings();
        if args.settings_general_state {
            c.settings_page(0);
        }
        if args.settings_devices_review {
            c.settings_dropdown(0);
        }
        if args.rec_offset_review {
            c.settings_set_rec_offset(4.5); // the fake input; --state runs never save preferences
        }
    }
    if args.plugins_page_review {
        let mut c = ctl.borrow_mut();
        if args.plugin_folders_review {
            // Review only: the preferences are not saved in --state runs.
            let kept = std::env::temp_dir().join("Studio Plugins");
            let _ = std::fs::create_dir_all(&kept);
            let gone = std::env::temp_dir().join("Old Drive").join("Plugins");
            c.settings.prefs.plugin_folders = [kept, gone].iter().map(|d| d.to_string_lossy().into_owned()).collect();
        }
        c.open_settings();
        c.settings_page(3);
    }
    if args.devices_effects_state {
        // reference-devices-effects: default project, browser Devices › Effects (the catalogue as scanned).
        ctl.borrow_mut().browser_tab(1);
    }
}

/// Effects after the instrument or on the audio track.
fn effect_chains(args: &Args, ctl: &Ctl) {
    if args.chain_gaps_review > 0 {
        // Review only: two built-in effects after the instrument track's Synth (1) or on the
        // audio track (2), with fixed levels on the meters between the cards.
        let mut c = ctl.borrow_mut();
        let kind = if args.chain_gaps_review == 1 { dstudio_core::TrackKind::Instrument } else { dstudio_core::TrackKind::Audio };
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == kind).map(|t| t.id) {
            c.select_track(t);
            for id in ["channeleq", "compressor"] {
                if let Some(def) = dstudio_core::builtin::find(id) {
                    c.add_item_to_track(&devices::Item::Builtin(def), t, None);
                }
            }
        }
        c.set_bottom_tab(BottomTab::Devices);
        c.devices.windows.clear();
        c.review_chain_levels(vec![(0.5, 0.42), (0.32, 0.36), (0.2, 0.18)]);
    }
    if args.meter_clip_review {
        ctl.borrow_mut().review_meter_clip();
    }
    if args.device_chain_review {
        // Review only: Instrument track selected, Devices tab, the built-in
        // Synth followed by one Audio Unit effect (Apple's AULowpass, named by its AU identity).
        let mut c = ctl.borrow_mut();
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            c.select_track(t);
            let plugin = dstudio_core::PluginRef {
                format: dstudio_core::PluginFormat::AudioUnit,
                id: "aufx lpas appl".into(),
                path: None,
                name: "AULowpass".into(),
                vendor: "Apple".into(),
                version: String::new(),
                kind: dstudio_core::PluginKind::Effect,
            };
            c.trust_test_plugin(plugin.clone());
            c.add_item_to_track(&devices::Item::Plugin(plugin), t, None);
        }
        c.set_bottom_tab(BottomTab::Devices);
        c.seek_beats(20.0);
    }
    if args.effect_selection_review {
        let mut c = ctl.borrow_mut();
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Audio).map(|t| t.id) {
            c.select_track(t);
            for id in ["channeleq", "delay", "reverb"] {
                if let Some(d) = dstudio_core::builtin::find(id) {
                    c.add_item_to_track(&devices::Item::Builtin(d), t, None);
                }
            }
            let ids: Vec<_> = c.project().track(t).map(|t| t.devices.iter().map(|d| d.id).collect()).unwrap_or_default();
            if ids.len() >= 3 {
                c.effect_select(ids[ids.len() - 3], false);
                c.effect_select(ids[ids.len() - 2], true);
            }
        }
        c.set_bottom_tab(BottomTab::Devices);
        c.chain_scroll_by(10_000.0);
        c.seek_beats(20.0);
    }
}

/// Transport fields, track and clip edits, tools and their menus.
fn timeline_edits(args: &Args, app: &AppWindow, ctl: &Ctl) {
    if args.transport_review > 0 {
        // REVIEW STATE: the transport bar's project fields set, one of their popups open.
        let mut c = ctl.borrow_mut();
        c.tempo_text("97.5");
        c.sig_menu_toggle();
        c.sig_menu_pick(8);
        c.key_menu_toggle();
        c.key_mode(true);
        c.key_pick(9);
        if args.transport_review == 1 {
            c.sig_menu_toggle();
        }
    }
    if args.track_rename_review {
        let mut c = ctl.borrow_mut();
        let id = c.project().tracks[0].id;
        c.select_track(id);
        c.rename_track(id, "Lead vox");
        app.global::<Studio>().set_review_rename(true);
    }
    if args.clip_selection_review {
        let mut c = ctl.borrow_mut();
        let ppq = dstudio_core::PPQ;
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            let n = c.project().next_id;
            let notes = |k: i64| {
                (0..8)
                    .map(|i| dstudio_core::Note {
                        id: i as u32 + 1,
                        pitch: 60 + ((i * 5 + k) % 12) as u8,
                        start: i * ppq / 2,
                        length: ppq / 2,
                        velocity: 100,
                        muted: false,
                    })
                    .collect()
            };
            let cmds = (0..3)
                .map(|k| dstudio_core::Command::AddMidiClip {
                    track: t,
                    clip: dstudio_core::MidiClip {
                        id: dstudio_core::ClipId(n + k as u64),
                        notes: notes(k),
                        ..dstudio_core::MidiClip::empty(k * 6 * ppq, 4 * ppq)
                    },
                })
                .collect();
            c.execute(dstudio_core::Command::Batch { label: "review".into(), commands: cmds });
            c.set_clip_selection(vec![dstudio_core::ClipId(n), dstudio_core::ClipId(n + 1)]);
            // A box being drawn (Shift held, so it adds to the two) over empty space on track 1.
            let (x0, x1) = (c.view.x_of(20.0), c.view.x_of(28.0));
            let y = c.view.track_top(0) + c.view.pitch(0) * 0.2;
            c.marquee_press(x1, y + 40.0, true);
            c.marquee_move(x0, y);
        }
    }
    if args.track_menu_review > 0 {
        let mut c = ctl.borrow_mut();
        c.devices.win = (1440.0, 820.0);
        let id = c.project().tracks[0].id;
        let top = 78.2 + 66.5;
        if args.track_menu_review == 1 {
            c.open_track_menu(id, 120.0, top + 30.0);
        } else if args.track_menu_review == 3 {
            // Under the timeline's Add track button.
            c.open_add_track_menu(20.0, 78.2 + 27.5 + 30.0);
        } else if args.track_menu_review == 4 {
            // An empty spot on the instrument track's lane, at bar 5.
            let row = c.project().tracks.iter().position(|t| t.kind == dstudio_core::TrackKind::Instrument).unwrap_or(1);
            let x = c.view.x_of(16.0);
            let y = c.view.track_top(row) + c.view.pitch(row) * 0.6;
            c.lane_context(x, y, 262.65 + 191.0 + x, 78.2 + 27.5 + y, (1440.0, 820.0));
        } else {
            let (y0, y1) = (top + c.view.pitch(0) / 2.0, top + c.view.track_offset(1) + c.view.pitch(1) * 0.8);
            c.track_drag(id, 0, y0);
            c.track_drag(id, 1, y1);
        }
    }
    if args.relink_review {
        // Missing media after opening a project whose audio moved, one folder already searched.
        let mut c = ctl.borrow_mut();
        let rows = [
            ("Lead Vocal.wav", "/Users/me/Music/Night Drive/Recordings"),
            ("Drums Bus.wav", "/Users/me/Music/Night Drive/Bounces"),
            ("Pad Texture.wav", "/Volumes/Samples/Pads"),
        ];
        c.relink = relink::Relink {
            open: true,
            rows: rows
                .iter()
                .enumerate()
                .map(|(i, (name, was))| relink::Row {
                    asset: dstudio_core::AssetId(i as u64 + 1),
                    name: (*name).into(),
                    was: (*was).into(),
                })
                .collect(),
            searching: false,
            note: "Found 2 in /Users/me/Desktop/Old media. Locate the other 3 in another folder, or skip them.".into(),
        };
    }
    if args.key_change_review {
        // A project in C Major with two MIDI clips, then D Minor picked: the prompt asks.
        let mut c = ctl.borrow_mut();
        c.execute(dstudio_core::Command::SetProjectKey { key: Some(dstudio_core::model::ProjectKey { root: 0, minor: false }) });
        if let Some(track) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            for start in [0, 8] {
                let clip = dstudio_core::MidiClip::empty(start * 4 * dstudio_core::PPQ, 4 * 4 * dstudio_core::PPQ);
                c.execute(dstudio_core::Command::AddMidiClip { track, clip });
            }
        }
        c.key_menu_toggle();
        c.key_mode(true);
        c.key_pick(2);
    }
    if args.smart_fill_review > 0 {
        let mut c = ctl.borrow_mut();
        let tpb = c.project().ticks_per_bar();
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            c.smart.on = true;
            c.tools.range = Some(dstudio_core::range::TimeRange { start: 4 * tpb, end: 6 * tpb, tracks: vec![t] });
            use smart_fill::BoxMenu;
            let (tab, menu) =
                [(0, BoxMenu::None), (0, BoxMenu::Type), (1, BoxMenu::None), (0, BoxMenu::Controls), (0, BoxMenu::Way), (1, BoxMenu::None)]
                    [args.smart_fill_review as usize - 1];
            c.smart.fill = Some(smart_fill::FillBox { menu, ..smart_fill::FillBox::new(t, 4 * tpb, 6 * tpb, tab) });
            if args.smart_fill_review == 6 {
                c.rec.policy = recording::InputPolicy::InjectedOnly;
                c.smart_record();
            }
        }
    }
    if args.tools_review == 1 {
        // Opened below the tool button of the default 1440 x 820 window (anchors are not measured yet).
        ctl.borrow_mut().tool_menu_toggle(969.0, 98.0);
    }
    if args.tools_review == 2 {
        let mut c = ctl.borrow_mut();
        let ppq = dstudio_core::PPQ;
        let p = c.project();
        let (n, tracks): (u64, Vec<dstudio_core::TrackId>) = (p.next_id, p.tracks.iter().map(|t| t.id).collect());
        if let Some(&inst) = tracks.get(1) {
            let notes = (0..8).map(|i| dstudio_core::Note {
                id: i + 1,
                pitch: 60 + (i as u8 * 3) % 12,
                start: i as i64 * ppq,
                length: ppq / 2,
                velocity: 100,
                muted: false,
            });
            c.execute(dstudio_core::Command::AddMidiClip {
                track: inst,
                clip: dstudio_core::MidiClip {
                    id: dstudio_core::ClipId(n),
                    notes: notes.collect(),
                    ..dstudio_core::MidiClip::empty(0, 8 * ppq)
                },
            });
        }
        c.set_tool(tools::Tool::Marquee);
        c.tools.range = Some(dstudio_core::range::TimeRange { start: 4 * ppq, end: 12 * ppq, tracks });
    }
    if args.title_rename_review {
        app.global::<Studio>().set_title_editing(true);
    }
    if args.snap_menu_review {
        let mut c = ctl.borrow_mut();
        c.snap.pick(5);
        c.snap_menu_toggle(1211.0, 98.0);
    }
    if args.tempo_review {
        let mut c = ctl.borrow_mut();
        let ppq = dstudio_core::PPQ;
        let tp = |beat: i64, bpm: f64, ramp: bool| dstudio_core::TempoPoint { time: beat * ppq, bpm, ramp };
        c.execute(dstudio_core::Command::SetTempoMap {
            points: vec![tp(0, 120.0, false), tp(8, 140.0, true), tp(16, 96.0, false)],
            bpm: None,
        });
        let p = c.project();
        let (n, inst) = (p.next_id, p.tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id));
        if let Some(inst) = inst {
            let notes = (0..24).map(|i| dstudio_core::Note {
                id: i + 1,
                pitch: 60 + (i as u8 * 5) % 12,
                start: i as i64 * ppq,
                length: ppq / 2,
                velocity: 100,
                muted: false,
            });
            c.execute(dstudio_core::Command::AddMidiClip {
                track: inst,
                clip: dstudio_core::MidiClip {
                    id: dstudio_core::ClipId(n),
                    notes: notes.collect(),
                    ..dstudio_core::MidiClip::empty(0, 24 * ppq)
                },
            });
        }
        if !c.auto.shown {
            c.auto_toggle_shown();
        }
        c.auto_choose(None, dstudio_core::AutomationTarget::Tempo);
        c.seek_beats(12.0);
    }
    if args.ask_review == 1 {
        use dstudio_core::automation::{AutoPoint, AutomationLane, AutomationTarget};
        let mut c = ctl.borrow_mut();
        let ppq = dstudio_core::PPQ;
        if let Some(track) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            let id = dstudio_core::ClipId(c.project().next_id);
            let notes = [(0, 60), (4, 63), (8, 67), (12, 63)];
            let mut clip = dstudio_core::MidiClip { id, name: "Pad".into(), ..dstudio_core::MidiClip::empty(0, 16 * ppq) };
            clip.notes = (1..)
                .zip(notes)
                .map(|(id, (at, pitch))| dstudio_core::Note { id, start: at * ppq, length: 4 * ppq, pitch, velocity: 90, muted: false })
                .collect();
            c.execute(dstudio_core::Command::AddMidiClip { track, clip });
            let point = |beat: i64, value| AutoPoint { time: beat * ppq, value, curve: 0.0 };
            let target = AutomationTarget::Volume;
            let points = vec![point(0, -24.0), point(8, 0.0), point(16, -6.0)];
            let lane = Some(AutomationLane { target: target.clone(), enabled: true, points });
            c.execute(dstudio_core::Command::SetAutomationLane { track: Some(track), target, lane });
            c.view.px_per_beat = 12.0;
            c.select_clip(Some(id));
            c.duplicate_clip();
        }
    } else if args.ask_review > 1 {
        let mut c = ctl.borrow_mut();
        c.open_settings();
        c.settings_page(if args.ask_review == 4 { 0 } else { crate::settings_search::FILES_PAGE });
        if args.ask_review == 3 {
            // The list opens under its pill, which tells where it is when it is clicked.
            let aw = app.as_weak();
            slint::Timer::single_shot(Duration::ZERO, move || {
                let Some(a) = aw.upgrade() else { return };
                a.global::<Studio>().set_settings_menu_top(a.get_anchors().settings_y + 150.45);
                a.global::<Studio>().invoke_settings_dropdown(crate::settings::Field::ImportMany as i32);
            });
        }
    }
    if args.song_rows_review > 0 {
        let mut c = ctl.borrow_mut();
        let ppq = dstudio_core::PPQ;
        let tp = |beat: i64, bpm: f64, ramp: bool| dstudio_core::TempoPoint { time: beat * ppq, bpm, ramp };
        c.execute(dstudio_core::Command::SetTempoMap {
            points: vec![tp(0, 120.0, true), tp(24, 132.0, false), tp(40, 124.0, false)],
            bpm: None,
        });
        let chords = ["Cm9", "A♭maj7", "E♭", "B♭7sus4", "Cm9", "G♭m7♭5/B"];
        c.execute(dstudio_core::Command::SetChords {
            chords: chords
                .iter()
                .enumerate()
                .filter_map(|(i, s)| {
                    let chord = dstudio_core::chord::parse(s, true)?;
                    Some(dstudio_core::ChordEvent { start: i as i64 * 8 * ppq, length: if i == 5 { 4 } else { 8 } * ppq, chord })
                })
                .collect(),
        });
        c.song_rows_toggle();
        c.view.px_per_beat = 12.0;
        if args.song_rows_review > 1 {
            c.open_chord_editor(if args.song_rows_review == 2 { 0 } else { 5 });
        }
        if args.song_rows_review == 3 {
            c.chord_editor_builder();
        }
    }
    if args.count_in_menu_review {
        let mut c = ctl.borrow_mut();
        c.set_count_in_bars(1);
        c.record_options(true);
    }
}

/// One device (or analyser, LFO, rack) on a track; then --load-sample and --sampler-tab.
fn devices(args: &Args, ctl: &Ctl) {
    if args.devices_minimap_review {
        // Review and benchmark: the Instrument track's Synth followed by ten built-in effects, so the chain is
        // several panels wide.
        let mut c = ctl.borrow_mut();
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            c.select_track(t);
            for id in ["compressor", "channeleq", "delay", "reverb", "chorus", "auto-filter", "limiter", "utility", "widener", "phaser"] {
                if let Some(def) = dstudio_core::builtin::find(id) {
                    c.add_item_to_track(&devices::Item::Builtin(def), t, None);
                }
            }
            c.devices.chain_scroll = 700.0;
        }
        c.set_bottom_tab(BottomTab::Devices);
        c.seek_beats(20.0);
    }
    if let Some(id) = args.device_state {
        // reference-<id>: the built-in device at its
        // defaults, alone in an audio track's chain (an instrument or a note effect on an instrument track),
        // transport stopped.
        let mut c = ctl.borrow_mut();
        let def = dstudio_core::builtin::find(id).expect("built-in is registered");
        let kind = if def.kind == dstudio_core::PluginKind::Instrument || def.is_note_effect() {
            dstudio_core::TrackKind::Instrument
        } else {
            dstudio_core::TrackKind::Audio
        };
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == kind).map(|t| t.id) {
            c.select_track(t);
            c.add_item_to_track(&devices::Item::Builtin(def), t, None);
            let added = c.project().track(t).and_then(|t| t.instrument_plugin.as_ref().filter(|_| id == "synth-v2")).map(|d| d.id);
            if let Some(device) = added {
                c.execute(synth_test_state(device));
            }
            if id == dstudio_core::builtin::follow::ID {
                let clip = dstudio_core::ClipId(c.project().next_id);
                c.execute(follow_review_song(t, clip));
            }
            if let Some(d) = c.project().track(t).and_then(|t| t.devices.last()).map(|d| d.id) {
                if let Some((param, value)) = args.device_param {
                    c.execute(dstudio_core::Command::SetDeviceParam { device: d, param: param.into(), value });
                }
                if args.device_window {
                    c.device_window(d);
                }
            }
            if args.window_signal {
                // The test signal (WindowSignal) is injected as the track's monitored input and
                // rendered offline: one second now, then 30 ms every 30 ms until exit, the window
                // polled after each step, so its meters and analyser read as live.
                c.rec.policy = recording::InputPolicy::InjectedOnly;
                c.execute(dstudio_core::Command::SetTrackMonitor { track: t, monitor: true });
                c.set_track_input(t, Some(dstudio_core::InputSource { channel: 0, stereo: false }));
                let mut sig = WindowSignal::default();
                // Spectrum renders long enough to fill its window's 128-frame history.
                let pre = if id == "spectrum" { 160 } else { 33 };
                let mut at = Instant::now() - Duration::from_millis(30 * pre as u64);
                for _ in 0..pre {
                    sig.step(&mut c, at);
                    at += Duration::from_millis(30);
                }
                let ctl2 = ctl.clone();
                let sig = RefCell::new(sig);
                let timer = slint::Timer::default();
                timer.start(slint::TimerMode::Repeated, Duration::from_millis(30), move || {
                    if let Ok(mut c) = ctl2.try_borrow_mut() {
                        sig.borrow_mut().step(&mut c, Instant::now());
                    }
                });
                std::mem::forget(timer); // runs until the review exits
            }
        }
        c.set_bottom_tab(BottomTab::Devices);
        c.seek_beats(8.0);
    }
    if args.analyzers_review {
        // Offline engine + injected input monitored through the audio track: a harmonic line
        // (A3 +35 ct with vibrato, then C4 -30 ct) through Pitch Corrector (C major, fast),
        // Tuner and Spectrum, rendered in 30 ms steps with the views polled after each step.
        let mut c = ctl.borrow_mut();
        c.rec.policy = recording::InputPolicy::InjectedOnly;
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Audio).map(|t| t.id) {
            c.select_track(t);
            for id in ["pitch-corrector", "tuner", "spectrum"] {
                let def = dstudio_core::builtin::find(id).expect("built-in is registered");
                c.add_item_to_track(&devices::Item::Builtin(def), t, None);
            }
            let pc = c.project().track(t).and_then(|tr| tr.devices.first()).map(|d| d.id);
            if let Some(d) = pc {
                for (param, value) in [("key_follow", 0.0), ("scale", 1.0), ("speed", 100.0), ("retune_speed_ms", 20.0), ("humanize", 15.0)]
                {
                    c.execute(dstudio_core::Command::SetDeviceParam { device: d, param: param.into(), value });
                }
            }
            c.execute(dstudio_core::Command::SetTrackMonitor { track: t, monitor: true });
            c.set_track_input(t, Some(dstudio_core::InputSource { channel: 0, stereo: false }));
        }
        c.set_bottom_tab(BottomTab::Devices);
        let rate = 48_000.0f64;
        let mut phase = 0.0f64;
        let mut at = std::time::Instant::now() - std::time::Duration::from_secs(2);
        let step = 1440usize;
        for k in 0..(2 * 48_000 / step) {
            let input: Vec<f32> = (0..step)
                .map(|i| {
                    let t = (k * step + i) as f64 / rate;
                    let midi = if t < 1.0 { 57.35 + 0.25 * (std::f64::consts::TAU * 5.0 * t).sin() } else { 59.7 };
                    phase += std::f64::consts::TAU * 440.0 * 2f64.powf((midi - 69.0) / 12.0) / rate;
                    ((1..=8).map(|h| (phase * h as f64).sin() / h as f64).sum::<f64>() * 0.2) as f32
                })
                .collect();
            let mut out = vec![0f32; 2 * step];
            if let Err(e) = c.engine.render_offline_with_input(&input, 1, &mut out) {
                c.set_status(format!("review-analyzers: {e}"), 10);
                break;
            }
            at += std::time::Duration::from_millis(30);
            c.panel_poll_views_at(at);
        }
    }
    if args.modulation_state > 0 {
        // reference-lfo / reference-envelope-follower / reference-chain.
        let mut c = ctl.borrow_mut();
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Audio).map(|t| t.id) {
            c.select_track(t);
            let comp = dstudio_core::builtin::find("compressor").expect("compressor is registered");
            if matches!(args.modulation_state, 3 | 4) {
                c.browser_tab(2);
                c.devices.expanded.insert("c/Vocals".into());
                if args.modulation_state == 3 {
                    let r = devices_ui::chain_presets::ChainRef { user: false, name: "Lead Vocal Polish".into() };
                    c.add_item_to_track(&devices::Item::Chain(r), t, None);
                    let head = c.project().track(t).and_then(|t| t.devices.first()).map(|d| d.id);
                    if let Some(head) = head {
                        c.chain_card_menu(head, 300.0, 400.0);
                    }
                } else {
                    c.chain_folder_menu(None, "Vocals", 470.0, 540.0);
                }
            } else if matches!(args.modulation_state, 1 | 5) {
                c.add_item_to_track(&devices::Item::Builtin(comp), t, None);
                let id = c.project().track(t).and_then(|t| t.devices.last()).map(|d| d.id);
                if let Some(id) = id {
                    let source = if args.modulation_state == 1 { "lfo" } else { "envelope-follower" };
                    let source = dstudio_core::builtin::find(source).expect("modulators are registered");
                    c.mod_new(source, id, dstudio_core::ModParam::Builtin("threshold".into()));
                }
            } else {
                c.add_item_to_track(&devices::Item::Builtin(&dstudio_core::builtin::rack::RACK), t, None);
                let head = c.project().track(t).and_then(|t| t.devices.last()).map(|d| d.id);
                if let Some(head) = head {
                    c.add_to_chain(head, devices::Item::Builtin(comp));
                    let gain = dstudio_core::PluginRef {
                        format: dstudio_core::PluginFormat::Clap,
                        id: "studio.dstudio.test.gain".into(),
                        path: Some(dstudio_engine::test_plugin_dir().join("DStudioTestGain.clap").to_string_lossy().into_owned()),
                        name: "DStudio Test Gain".into(),
                        vendor: "DStudio".into(),
                        version: "1.0.0".into(),
                        kind: dstudio_core::PluginKind::Effect,
                    };
                    c.trust_test_plugin(gain.clone());
                    c.add_to_chain(head, devices::Item::Plugin(gain));
                    let ids: Vec<dstudio_core::DeviceId> =
                        c.project().track(t).map(|t| t.devices.iter().map(|d| d.id).collect()).unwrap_or_default();
                    if let [_, comp, plug] = ids[..] {
                        if let Some(p) = c.engine.plugin_params(plug).first().map(|p| p.id) {
                            c.card_toggle_param(plug, p);
                        }
                        c.mod_link(head, 0, comp, dstudio_core::ModParam::Builtin("threshold".into()));
                        c.macro_select(head, 0);
                    }
                }
            }
        }
        c.set_bottom_tab(BottomTab::Devices);
        c.seek_beats(8.0);
    }
    if !args.load_sample.is_empty() {
        ctl.borrow_mut().drop_files(args.load_sample.clone());
    }
    if let Some(tab) = args.sampler_tab {
        let mut c = ctl.borrow_mut();
        if let Some(d) = c.selected_sampler() {
            c.sampler_tab(d, tab);
        }
    }
}

/// Returns, groups and the channel strip.
fn mixer(args: &Args, app: &AppWindow, ctl: &Ctl) {
    if args.returns_review > 0 {
        let mut c = ctl.borrow_mut();
        let ids: Vec<_> = c.project().tracks.iter().map(|t| t.id).collect();
        if let [audio, inst, ..] = ids[..]
            && args.returns_review != 3
        {
            let a = c.new_return_with_send(audio);
            let b = c.new_return_with_send(audio);
            if let (Some(a), Some(b)) = (a, b) {
                c.set_send_level(audio, a, dstudio_core::db_to_gain(-6.0));
                c.send_gesture_end();
                c.set_send_level(audio, b, dstudio_core::db_to_gain(-12.0));
                c.send_gesture_end();
                c.toggle_send_pre(audio, b);
                c.add_send(inst, a);
                c.set_send_level(inst, a, dstudio_core::db_to_gain(-3.5));
                c.send_gesture_end();
                c.set_track_gain(b, dstudio_core::db_to_gain(-4.0));
                if args.returns_review == 4 {
                    // Anchored under the B tag of the Audio strip's Sends section.
                    c.open_send_options(audio, b, 16.0, 387.0);
                }
                if matches!(args.returns_review, 5 | 6) {
                    // Spec 016: Return A sends into Return B.
                    c.set_send_level(a, b, dstudio_core::db_to_gain(-6.0));
                    c.send_gesture_end();
                }
            }
            c.routing.sends_open = matches!(args.returns_review, 1 | 4 | 5);
            // Effects on the mixer's strips, more than one of them has room for.
            if args.returns_review == 1 {
                for (track, effects) in [(audio, &["channeleq", "compressor", "delay", "reverb"][..]), (inst, &["chorus"])] {
                    for def in effects.iter().filter_map(|id| dstudio_core::builtin::find(id)) {
                        c.add_item_to_track(&crate::devices::Item::Builtin(def), track, None);
                    }
                }
                if let Some(d) = c.project().tracks[1].devices.first().map(|d| d.id) {
                    c.device_power(d);
                }
            }
        }
        let first_return = c.project().returns().next().map(|r| r.id);
        if let Some(id) = if matches!(args.returns_review, 5 | 6) { first_return } else { ids.first().copied() } {
            c.select_track(id);
        }
        if matches!(args.returns_review, 2 | 3 | 6) {
            app.global::<Studio>().set_strip_tab(1);
        }
    }
    if args.groups_review > 0 {
        let mut c = ctl.borrow_mut();
        // Parts on the instrument tracks so the group row shows its summary.
        c.add_instrument_track();
        let inst: Vec<_> = c.project().tracks.iter().filter(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id).collect();
        let bar = 4 * dstudio_core::PPQ;
        for (k, track) in inst.into_iter().enumerate() {
            for (start, len) in [(k as i64 * 2 * bar, 4 * bar), ((8 + k as i64 * 2) * bar, 4 * bar)] {
                let mut clip = dstudio_core::MidiClip::empty(start, len);
                clip.name = format!("Part {}", start / bar + 1);
                c.execute(dstudio_core::Command::AddMidiClip { track, clip });
            }
        }
        let ids: Vec<_> = c.project().tracks.iter().filter(|t| !t.is_return()).map(|t| t.id).collect();
        if let Some(g) = c.group_tracks(&ids)
            && args.groups_review == 2
        {
            c.toggle_group_folded(g);
        }
        // The group sends half its signal into a new return.
        if args.groups_review == 4
            && let Some(g) = c.project().tracks.iter().find(|t| t.is_group()).map(|t| t.id)
            && let Some(r) = c.add_return_track(false)
        {
            c.set_send_level(g, r, 0.5);
            c.routing.sends_open = true;
            c.send_gesture_end();
            c.select_track(g);
        }
    }
    if args.master_review {
        let mut c = ctl.borrow_mut();
        let master = dstudio_core::TrackId::MASTER;
        for id in ["compressor", "reverb"] {
            if let Some(def) = dstudio_core::builtin::find(id) {
                c.add_item_to_track(&crate::devices::Item::Builtin(def), master, None);
            }
        }
        c.set_track_pan(master, -0.3);
        c.select_track(master);
        c.auto_toggle_shown();
    }
    if args.strip_review {
        let mut c = ctl.borrow_mut();
        let audio = c.project().tracks[0].id;
        c.set_track_trim(audio, -6.0);
        c.strip_gesture_end();
        c.set_track_width(audio, 1.5);
        c.strip_gesture_end();
        c.toggle_track_mono(audio);
        c.select_track(audio);
    }
}

/// A take in progress, from injected input.
fn recording(args: &Args, ctl: &Ctl) {
    if args.recording_review {
        // Offline engine + injected input (no input device): track 1 armed on Input 1,
        // recording from bar 2 with 3 s of a decaying 220 Hz tone rendered so far.
        let mut c = ctl.borrow_mut();
        c.rec.policy = recording::InputPolicy::InjectedOnly;
        c.rec.dir_override = Some(std::env::temp_dir().join(format!("dstudio-review-rec-{}", std::process::id())));
        let t = c.project().tracks[0].id;
        c.execute(dstudio_core::Command::SetTrackArm { track: t, arm: true });
        c.set_track_input(t, Some(dstudio_core::InputSource { channel: 0, stereo: false }));
        c.seek_beats(4.0);
        c.start_recording();
        if c.rec.recording {
            let n = 3 * 48_000;
            let input: Vec<f32> = (0..n)
                .map(|i| {
                    let t = i as f32 / 48_000.0;
                    0.8 * (0.25 + 0.75 * (-(t * 2.0).fract() * 4.0).exp()) * (std::f32::consts::TAU * 220.0 * t).sin()
                })
                .collect();
            let mut out = vec![0f32; 2 * n];
            if let Err(e) = c.engine.render_offline_with_input(&input, 1, &mut out) {
                c.set_status(format!("review-recording: {e}"), 10);
            }
        }
    }
    if args.midi_recording_review {
        // Offline engine + injected MIDI: the Instrument track armed and selected, recording
        // from bar 2 with a short phrase played so far (two beats rendered after the last note).
        let mut c = ctl.borrow_mut();
        c.rec.policy = recording::InputPolicy::InjectedOnly;
        if let Some(t) = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id) {
            c.select_track(t);
            c.execute(dstudio_core::Command::SetTrackArm { track: t, arm: true });
        }
        c.seek_beats(4.0);
        c.midi_tick();
        c.start_recording();
        if c.rec.recording {
            let beat = 24_000usize;
            let mut out = vec![0f32; 2 * beat / 2];
            for (pitch, vel) in [(60u8, 100u8), (64, 90), (67, 96), (72, 110), (67, 80), (64, 92)] {
                let _ = c.engine.midi_inject(0x90, pitch, vel);
                let _ = c.engine.render_offline(&mut out);
                let _ = c.engine.midi_inject(0x80, pitch, 0);
            }
            let _ = c.engine.midi_inject(0x90, 60, 100);
            for _ in 0..3 {
                let _ = c.engine.render_offline(&mut out);
            }
            c.midi_tick();
        }
    }
    if args.midi_takes_review > 0 {
        use dstudio_core::{Command, PPQ, midi_record::RecordMode};
        let mut c = ctl.borrow_mut();
        c.rec.policy = recording::InputPolicy::InjectedOnly;
        c.settings.prefs.midi_record = RecordMode::Replace;
        let track = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id);
        if let Some(t) = track {
            c.select_track(t);
            c.execute(Command::SetTrackArm { track: t, arm: true });
        }
        c.execute(Command::SetLoop { enabled: true, start: 4 * PPQ, end: 12 * PPQ });
        c.view.px_per_beat = 60.0;
        c.seek_beats(4.0);
        c.midi_tick();
        c.start_recording();
        // A phrase of eighths played three times round, each time a little differently.
        let mut out = vec![0f32; 2 * 12_000];
        let rounds = [[60u8, 64, 67, 72, 67, 64, 62, 59], [60, 63, 67, 70, 72, 70, 67, 63], [72, 67, 64, 60, 62, 65, 69, 74]];
        let eighths = if args.midi_takes_review == 2 { 38 } else { 48 };
        for i in 0..eighths {
            let pitch = rounds[i / 16][i % 8] - if i % 16 > 7 { 12 } else { 0 };
            let _ = c.engine.midi_inject(0x90, pitch, 100);
            let _ = c.engine.render_offline(&mut out);
            let _ = c.engine.midi_inject(0x80, pitch, 0);
            c.midi_tick();
        }
        if args.midi_takes_review == 1 {
            c.stop_recording();
            let clip = track.and_then(|t| c.project().track(t)?.midi_clips.iter().find(|m| m.takes.is_some()).cloned());
            if let Some((id, Ok(state))) = clip.map(|m| (m.id, m.with_midi_take_over(0, 2 * PPQ, 5 * PPQ))) {
                c.execute(Command::SetMidiTakes { clip: id, state, label: "Comp Takes".into() });
                c.select_clip(Some(id));
                c.toggle_bottom_collapse(); // room for the lanes
            }
        }
    }
    if args.drum_take_review {
        let mut c = ctl.borrow_mut();
        c.rec.policy = recording::InputPolicy::InjectedOnly;
        let track = c.project().tracks.iter().find(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| t.id);
        if let (Some(t), Some(rack)) = (track, dstudio_core::builtin::find("drum-rack")) {
            c.select_track(t);
            c.execute(dstudio_core::Command::SetInstrumentPlugin { track: t, device: Some(rack.instantiate()) });
            c.execute(dstudio_core::Command::SetTrackArm { track: t, arm: true });
        }
        c.midi_tick();
        c.start_recording();
        // Kick, snare and hats a little behind the sixteenths, as played: (step, pad, velocity).
        let late = 700usize;
        let mut out = vec![0f32; 2 * 6000];
        let _ = c.engine.render_offline(&mut out[..2 * late]);
        for step in 0..32u8 {
            for (pad, vel, on) in [
                (36u8, 112u8, matches!(step % 16, 0 | 7 | 10)),
                (38, 100, step % 8 == 4),
                (42, if step % 4 == 0 { 90 } else { 60 }, step % 2 == 0),
                (46, 80, step == 30),
            ] {
                if on {
                    let _ = c.engine.midi_inject(0x90, pad, vel);
                    let _ = c.engine.midi_inject(0x80, pad, 0);
                }
            }
            let frames = if step == 31 { 6000 - 2 * late } else { 6000 };
            let _ = c.engine.render_offline(&mut out[..2 * frames]);
        }
        c.midi_tick();
        c.stop_recording();
        let clip = track.and_then(|t| c.project().track(t)?.midi_clips.last().map(|m| m.id));
        c.select_clip(clip);
    }
}

/// Settings › Shortcuts, Privacy, search, help and MIDI.
fn settings_details(args: &Args, app: &AppWindow, ctl: &Ctl) {
    if args.shortcuts_review > 0 {
        let mut c = ctl.borrow_mut();
        c.open_settings();
        c.settings_page(shortcuts::SHORTCUTS_PAGE);
        if args.shortcuts_review == 2 {
            c.settings.keys.recording = Some("transport.tap_tempo");
        }
        // Searches that show the Tracks section, the piano roll's note keys, the clip transpose
        // keys, the strip and track selection keys, the zoom keys and the move keys.
        match args.shortcuts_review {
            4 => c.shortcuts_search("track"),
            5 => c.shortcuts_search("notes"),
            6 => c.shortcuts_search("transpose"),
            7 => c.shortcuts_search("strip"),
            8 => c.shortcuts_search("zoom"),
            9 => c.shortcuts_search("move"),
            10 => c.shortcuts_search("mouse"),
            // The Preset menu open; Logic Pro's keys in use (prefs are never saved in --state runs).
            11 => c.settings_dropdown(4),
            12 => c.shortcuts_set_preset("Logic Pro"),
            _ => {}
        }
        if args.shortcuts_review == 13 {
            // The metronome's row, compared as a click on its button would.
            // (Once the window has its size, which is where the list opens from.)
            let aw = app.as_weak();
            slint::Timer::single_shot(Duration::from_millis(300), move || {
                let Some(a) = aw.upgrade() else { return };
                let s = a.global::<Studio>();
                let Some(i) = s.get_shortcut_rows().iter().position(|r| r.label.starts_with("Metronome")) else { return };
                let y = s.get_shortcut_rows().row_data(i).map_or(0.0, |r| r.y + (r.h - 17.0) / 2.0);
                s.set_settings_menu_top(a.get_anchors().settings_y + 106.0 + y);
                s.set_shortcut_compared(i as i32);
                s.invoke_shortcut_compare(i as i32);
            });
        }
        if args.shortcuts_review == 3 {
            // SCREENSHOT-ONLY: a changed keymap (prefs are never saved in --state runs).
            c.settings.keys.map.set_chords("transport.tap_tempo", Vec::new());
            c.settings.prefs.shortcuts = shortcuts::changes(&c.settings.keys.map, &c.settings.prefs.shortcut_preset);
        }
    }
    if let Some(page) = args.settings_page_review {
        let mut c = ctl.borrow_mut();
        c.open_settings();
        c.settings_page(page);
        match args.speech_model_review {
            Some(true) => c.downloads.show_ready(Download::Speech),
            Some(false) => c.downloads.show_progress(Download::Speech, 31_400_000),
            None => {}
        }
    }
    if args.settings_help_review {
        let mut c = ctl.borrow_mut();
        c.open_settings();
        c.settings_page(1);
        drop(c);
        // Hover Buffer size's (i) as a person would: the pointer runs along the label until the
        // tip shows (window coordinates: below any in-window menu bar).
        let aw = app.as_weak();
        slint::Timer::single_shot(Duration::ZERO, move || {
            use slint::platform::WindowEvent;
            let Some(a) = aw.upgrade() else { return };
            let g = a.get_anchors();
            let full = a.window().size().to_logical(a.window().scale_factor()).height;
            let y = g.settings_y + 331.3 + 7.0 + (full - a.get_content_height()).max(0.0);
            for dx in 0..300 {
                let position = slint::LogicalPosition::new(g.settings_x + 153.0 + 20.5 + dx as f32, y);
                a.window().dispatch_event(WindowEvent::PointerMoved { position });
                if !a.global::<Studio>().get_settings_tip().is_empty() {
                    break;
                }
            }
        });
    }
    if let Some(q) = args.settings_search_review {
        let mut c = ctl.borrow_mut();
        c.open_settings();
        c.settings_page(1);
        c.settings_search(q);
        drop(c);
        app.global::<Studio>().set_settings_search(q.into());
    }
    if args.settings_midi_review {
        // SCREENSHOT-ONLY fake MIDI inputs (midi_in::screenshot_fake_ports), never opened:
        // "USB Keyboard" on and sending (light lit), "Pad Controller" switched off.
        let mut c = ctl.borrow_mut();
        c.midi_in.fake_ports = true;
        let mut ports = midi_in::screenshot_fake_ports();
        ports[0].lit_until = Some(Instant::now() + Duration::from_secs(3600));
        c.midi_in.ports = ports;
        c.settings.prefs.midi.disabled_inputs = vec!["fake:pads".into()];
        c.open_settings();
        c.settings_page(midi_in::MIDI_PAGE);
        if args.default_instrument_review > 0 {
            // SCREENSHOT-ONLY fake instrument plugins (never loaded); with 2, the choice is a
            // plugin no scan found.
            let fake = |name: &str, format| dstudio_core::PluginRef {
                format,
                id: format!("screenshot.{}", name.to_lowercase().replace(' ', "-")),
                path: None,
                name: name.into(),
                vendor: "Screenshot".into(),
                version: "1.0".into(),
                kind: dstudio_core::PluginKind::Instrument,
            };
            let plugins = [fake("Glass Keys", dstudio_core::PluginFormat::Clap), fake("Tape Choir", dstudio_core::PluginFormat::Vst3)];
            c.devices.catalog.plugins = plugins
                .iter()
                .map(|p| dstudio_engine::PluginInfo { plugin: p.clone(), has_editor: false, audio_inputs: 0, audio_outputs: 2 })
                .collect();
            c.settings.prefs.midi.default_instrument = Some(if args.default_instrument_review == 2 {
                prefs::InstrumentChoice::Plugin { plugin: fake("Felt Upright", dstudio_core::PluginFormat::Clap) }
            } else {
                prefs::InstrumentChoice::Builtin { id: "drum-rack".into() }
            });
            if args.default_instrument_review == 1 {
                c.settings_dropdown(5);
            }
        }
    }
}

/// Dialog states (reference-export, reference-unsaved, ...): an 8 s sine clip
/// at bar 3 of the Audio track (the export covers bars 1–6), then the dialog.
/// The returned timer runs while it is held.
pub(crate) fn dialog(args: &Args, ctl: &Ctl) -> Result<slint::Timer, Box<dyn std::error::Error>> {
    let dialog_timer = slint::Timer::default();
    if args.dialog_state > 0 {
        let dir = std::env::temp_dir().join(format!("dstudio-ref-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("sine-a220-steady.wav");
        let samples: Vec<f32> = (0..8 * 44_100).map(|i| (std::f32::consts::TAU * 220.0 * i as f32 / 44_100.0).sin() * 0.5).collect();
        wavgen::write_wav(&path, 44_100, 1, &samples)?;
        ctl.borrow_mut().import_files(vec![path], ImportTarget::Selected, Some(8 * dstudio_core::PPQ));
        let ctl = ctl.clone();
        let state = args.dialog_state;
        dialog_timer.start(slint::TimerMode::Repeated, Duration::from_millis(20), move || {
            let Ok(mut c) = ctl.try_borrow_mut() else { return };
            let imported = c.project().tracks.iter().any(|t| !t.clips.is_empty());
            if imported && !c.modal_open() {
                if state == 6 {
                    c.menu_action("options.check_updates");
                } else if state == 7 {
                    let tracks: Vec<_> = c.project().tracks.iter().map(|t| t.id).collect();
                    for t in tracks {
                        c.toggle_solo(t);
                    }
                    c.undo();
                    c.menu_action("edit.undo_history");
                } else if state != 2 {
                    c.export_open();
                    if (3..=5).contains(&state) || state == 11 {
                        c.export_pick_recipe(if state == 4 || state == 3 { 1 } else { 2 });
                    }
                    if state == 11 {
                        c.export.convert_fx = true;
                        c.export_toggle_menu(ExportMenu::Effects);
                    }
                    if state == 4 {
                        c.export_toggle_menu(ExportMenu::Tracks);
                    }
                    if state == 8 {
                        c.export_set_rate(false);
                    }
                    if state == 10 {
                        c.export_set_mp3(true);
                    }
                    if state == 9 {
                        let tpb = c.project().ticks_per_bar();
                        let _ = c.doc.execute(
                            dstudio_core::Command::SetLoop { enabled: true, start: 2 * tpb, end: 4 * tpb },
                            dstudio_core::Origin::User,
                        );
                        c.after_change();
                        c.export.range = ExportRange::Loop;
                        c.export_toggle_menu(ExportMenu::Range);
                    }
                } else {
                    c.new_project_request();
                }
            }
        });
    }
    Ok(dialog_timer)
}

/// reference-audio-clip: a 4-bar 220 Hz sine clip at bar 4 on the
/// Audio track, opened in the Clip tab once the import lands; playhead at bar 6.
/// The returned timer runs while it is held.
pub(crate) fn audio_clip(args: &Args, ctl: &Ctl) -> Result<slint::Timer, Box<dyn std::error::Error>> {
    let audio_clip_timer = slint::Timer::default();
    if args.audio_clip_state {
        let dir = std::env::temp_dir().join(format!("dstudio-ref-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("sine-a220-steady.wav");
        let hit = |i: usize| {
            if args.warp_state {
                (-((i % 22_050) as f32) / 900.0).exp() * (std::f32::consts::TAU * 90.0 * (i % 22_050) as f32 / 44_100.0).sin() * 0.6
            } else {
                0.0
            }
        };
        let samples: Vec<f32> = (0..8 * 44_100)
            .map(|i| (std::f32::consts::TAU * 220.0 * i as f32 / 44_100.0).sin() * if args.warp_state { 0.15 } else { 0.5 } + hit(i))
            .collect();
        if args.stereo_state {
            let lr: Vec<f32> = samples.iter().enumerate().flat_map(|(i, &s)| [s, s - hit(i)]).collect();
            wavgen::write_wav(&path, 44_100, 2, &lr)?;
        } else {
            wavgen::write_wav(&path, 44_100, 1, &samples)?;
        }
        let mut c = ctl.borrow_mut();
        c.import_files(vec![path], ImportTarget::Selected, Some(12 * dstudio_core::PPQ));
        c.seek_beats(20.0);
        drop(c);
        let ctl = ctl.clone();
        let warp = args.warp_state;
        let reverse = args.reverse_state;
        let mut resample = args.resample_state;
        let looped = args.audio_loop_state;
        let mut loop_drag = args.audio_loop_drag;
        let mut menu = args.clip_menu.filter(|_| warp);
        let mut edit = args.ac_edit.filter(|_| warp);
        let mut warp_hover = args.warp_hover;
        let mut warp_off = args.warp_off;
        // Warps the clip once (review-warp-off switches it off again afterwards).
        let mut warped = false;
        // Selects the clip once, after the import lands; later tab changes are the user's.
        let done = std::cell::Cell::new(false);
        audio_clip_timer.start(slint::TimerMode::Repeated, Duration::from_millis(20), move || {
            let Ok(mut c) = ctl.try_borrow_mut() else { return };
            let clip = c.project().tracks.iter().flat_map(|t| t.clips.iter()).next().cloned();
            if clip.is_some() && !done.get() {
                c.select_clip(clip.as_ref().map(|cl| cl.id));
                c.set_bottom_tab(BottomTab::Clip);
                done.set(true);
            } else if resample && c.ac_clip().is_some() {
                resample = false;
                c.resample_open_clip();
            }
            if let Some(cl) = clip.filter(|cl| warp && !warped && !cl.warp.enabled) {
                warped = true;
                let mut w = dstudio_core::ClipWarp {
                    enabled: true,
                    mode: dstudio_core::WarpMode::Drums,
                    speed: 1.5,
                    original_bpm: 120.0,
                    reverse,
                    transpose: 3,
                    cents: -14,
                    ..Default::default()
                };
                w.set_marker(0, 0.0);
                w.set_marker(4 * 44_100, 9.0);
                c.execute(dstudio_core::Command::SetClipWarp { clip: cl.id, warp: w, label: "Set clip speed".into() });
            }
            if c.ac_clip().is_some_and(|cl| cl.warp.enabled) && std::mem::take(&mut warp_hover) {
                // REVIEW STATE: the pointer rests on the second warp marker.
                c.pr.ac_hover = Some(4 * 44_100);
            }
            if let Some(cl) = c.ac_clip().filter(|cl| cl.warp.enabled).cloned()
                && std::mem::take(&mut warp_off)
            {
                let warp = dstudio_core::ClipWarp { enabled: false, ..cl.warp.clone() };
                c.execute(dstudio_core::Command::SetClipWarp { clip: cl.id, warp, label: "Set clip warp mode".into() });
            }
            if let Some(cl) = c.ac_clip().filter(|cl| looped && cl.warp.enabled && cl.clip_loop.is_none()).cloned() {
                let content = c.project().content_length_ticks(&cl);
                let l = dstudio_core::model::AudioLoop { on: true, start: content / 4, end: content / 2, length: 2 * content };
                c.execute(dstudio_core::Command::SetClipLoop { clip: cl.id, clip_loop: Some(l) });
            }
            if let Some(l) = c.ac_clip().and_then(|cl| cl.clip_loop).filter(|_| loop_drag) {
                // REVIEW STATE: press the middle of the loop bar and drag it an eighth of the content later.
                loop_drag = false;
                let content = c.ac_clip().map_or(0, |cl| c.project().content_length_ticks(cl));
                let v = c.pr_view();
                let mid = (l.start + l.end) / 2;
                if c.pr_loop_press(&v, v.x_of(mid as f64 / dstudio_core::PPQ as f64), 20.5, mid) {
                    c.pr_loop_move(mid + content / 8);
                }
            }
            // review-warp + --clip-menu: open the dropdown once the warped clip is shown.
            if c.ac_clip().is_some_and(|cl| cl.warp.enabled)
                && let Some(m) = menu.take()
            {
                c.clip_menu_open(m);
            }
            if c.ac_clip().is_some_and(|cl| cl.warp.enabled)
                && let Some(f) = edit.take()
            {
                c.ac_edit_start(clip_editor::warpedit::AcEdit::from_index(f));
            }
        });
    }
    Ok(audio_clip_timer)
}

/// Each frame: the clip menu, fades and takes states finish once their audio has been imported.
pub(crate) fn clip_imported(c: &mut Controller) {
    if c.pending_jobs == 0 && CLIP_MENU_AUDIO.load(std::sync::atomic::Ordering::Relaxed) {
        let found = c.project().tracks.iter().find_map(|t| t.clips.first().map(|k| (k.id, k.start, c.project().clip_length_ticks(k))));
        if let Some((id, start, len)) = found {
            CLIP_MENU_AUDIO.store(false, std::sync::atomic::Ordering::Relaxed);
            c.seek_beats((start + len / 2) as f64 / dstudio_core::PPQ as f64);
            c.open_clip_menu(id, 700.0, 215.0, (10_000.0, 10_000.0));
            if CLIP_MENU_BOUNCE.load(std::sync::atomic::Ordering::Relaxed) {
                c.menu.sub_open = true;
                c.menu.sub_for = Some(controller::MenuAction::Bounce);
            }
        }
    }
    if c.pending_jobs == 0 && CLIP_FADES_REVIEW.load(std::sync::atomic::Ordering::Relaxed) {
        let found = c.project().tracks.iter().find_map(|t| t.clips.first().map(|k| (t.id, k.id, c.project().clip_length_ticks(k))));
        if let Some((track, id, len)) = found {
            CLIP_FADES_REVIEW.store(false, std::sync::atomic::Ordering::Relaxed);
            let fades = dstudio_core::ClipFades { fade_in: len / 3, in_curve: 1.0, fade_out: len / 3, ..Default::default() };
            c.execute(dstudio_core::Command::SetClipFades { clip: id, fades });
            c.select_track(track);
            c.select_clip(Some(id));
            c.hover_clip = Some(id);
            c.view.px_per_beat = 48.0;
        }
    }
    if c.pending_jobs == 0 && CLIP_TAKES_REVIEW.load(std::sync::atomic::Ordering::Relaxed) {
        let found = c.project().tracks.iter().find_map(|t| t.clips.first().map(|k| (t.id, k.clone())));
        if let Some((track, k)) = found {
            CLIP_TAKES_REVIEW.store(false, std::sync::atomic::Ordering::Relaxed);
            // As a looped recording leaves it: the loop, playing the last pass.
            let clip = dstudio_core::Clip { source_offset: 192_000, source_length: 96_000, takes: vec![-192_000, -96_000, 0], ..k.clone() };
            let (start, end) = (4 * dstudio_core::PPQ, 8 * dstudio_core::PPQ);
            c.execute(dstudio_core::Command::Batch {
                label: "Record".into(),
                commands: vec![
                    dstudio_core::Command::RemoveClip { clip: k.id },
                    dstudio_core::Command::AddClip { track, clip },
                    dstudio_core::Command::SetLoop { enabled: true, start, end },
                ],
            });
            c.select_track(track);
            c.view.px_per_beat = 60.0;
            if CLIP_TAKES_LANES.load(std::sync::atomic::Ordering::Relaxed) {
                let clip = c.project().clip(k.id).cloned();
                if let Some(takes) = clip.and_then(|k| k.with_take_over(0, 216_000, 252_000, 288_000).ok()) {
                    c.execute(dstudio_core::Command::SetClipTakes { clip: k.id, takes, label: "Comp Takes".into() });
                }
                c.toggle_take_lanes(k.id);
                return;
            }
            c.open_clip_menu(k.id, 700.0, 215.0, (10_000.0, 10_000.0));
            c.menu.sub_open = true;
            c.menu.sub_for = Some(controller::MenuAction::Takes);
        }
    }
}

/// Each frame: review-zoom-fit, which waits for the lanes to have their size.
pub(crate) fn zoom_fit(c: &mut Controller, app: &AppWindow) {
    let zf = ZOOM_FIT_REVIEW.load(std::sync::atomic::Ordering::Relaxed);
    if zf > 3 {
        // Fit once the panels have settled (selecting a track opens its devices).
        ZOOM_FIT_REVIEW.store(zf - 1, std::sync::atomic::Ordering::Relaxed);
        app.window().request_redraw();
    } else if zf == 3 {
        ZOOM_FIT_REVIEW.store(0, std::sync::atomic::Ordering::Relaxed);
        c.zoom_to_fit_width();
        c.zoom_to_fit_height();
    } else if zf > 0 {
        ZOOM_FIT_REVIEW.store(if zf == 1 { 8 } else { 0 }, std::sync::atomic::Ordering::Relaxed);
        // Two instrument rows with parts out to bar 17 (run once the lanes have their size).
        c.add_instrument_track();
        c.add_instrument_track();
        let ids: Vec<_> =
            c.project().tracks.iter().filter(|t| t.kind == dstudio_core::TrackKind::Instrument).map(|t| (t.id, t.kind)).collect();
        let bar = 4 * dstudio_core::PPQ;
        for (k, (track, _)) in ids.iter().enumerate() {
            for (start, len) in [(k as i64 * 2 * bar, 4 * bar), ((8 + k as i64 * 3) * bar, 6 * bar)] {
                let mut clip = dstudio_core::MidiClip::empty(start, len);
                clip.name = format!("Part {}", start / bar + 1);
                c.execute(dstudio_core::Command::AddMidiClip { track: *track, clip });
            }
        }
        c.view.px_per_beat = 90.0;
        c.view.start_beats = 0.0;
        c.rebuild_vis();
    }
}
