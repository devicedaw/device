//! The command line: [`Args`], [`parse_args`] and the usage text below, which `--help` prints
//! from this comment.
//!
//! ```text
//! device-studio [--open <dir>] [--import <wav>...] [--save-to <dir>] [--no-audio]
//!              [--demo] [--state reference-default|reference-mixer|reference-assistant|reference-midi-clip|reference-pianoroll|reference-synth|reference-input-menu|reference-clip-menu|review-clip-menu|reference-settings-audio|review-settings-audio-devices|review-settings-recording-offset|reference-devices-effects|reference-automation|review-automation|review-automation-picker|review-recording|review-midi-recording|review-settings-midi|review-device-chain|review-settings-plugins]
//!              [--synth-page <0..8>  (with --state reference-synth: category page to show)]
//!              [--assistant-fixture <turns.json>  (TEST provider: canned replies, no network)]
//!              [--plugin-fixture <plugins.json>  (TEST seam: fixed plugin catalogue instead of scanning)]
//!              [--load-sample <file.wav>  (into the selected track's sampler, as a file drop)]
//!              [--sampler-tab <0..4>  (with a sampler state: Sample, Pitch, Filter, Amp or Mod tab)]
//!              [--hold-note <0..127>  (with a synth state: hold the note and render 0.75 s offline first)]
//!              [--screenshot <out.png>] [--offscreen] [--exit-after-frames N] [--frame-stats] [--render-bench N] [--self-test]
//!              [--self-test-part <1..3>  (with --self-test or --self-test-audio: the shared setup and one part's sections, for running the parts side by side)]
//!              [--window-width <pt>  (OS window width, default 1440)] [--window-height <pt>  (default 820)] [--assistant-width <px>  (saved docked-assistant width, 297..600)]
//!              [--timeline-zoom <percent>  (horizontal timeline zoom, 100 = default; 100 is 12.76 pt per beat)]
//!              [--zoom <percent>  (interface zoom, default 100 or the saved level; 85 = the design units)]
//!              [--clip-menu <0|1|3|4|5>  (open a clip editor dropdown after --state: Speed, Warp, Grid, Type, Genre; 2, Mode, is disabled)]
//!              [--card-accent <RRGGBB>  (device cards in that colour, e.g. white as on the Master track)]
//!              [--theme <dark|light>  (draw in that theme instead of the saved one; not saved)]
//! ```

use crate::downloads::DOWNLOADS_PAGE;
use crate::review_states::{CLIP_FADES_REVIEW, CLIP_MENU_BOUNCE, CLIP_TAKES_LANES, CLIP_TAKES_REVIEW, ZOOM_FIT_REVIEW};
use crate::{controller, feedback, selftest, settings_search, showcase, timeline};
use std::path::PathBuf;

#[derive(Default, Debug)]
pub(crate) struct Args {
    pub open: Option<PathBuf>,
    pub import: Vec<PathBuf>,
    pub save_to: Option<PathBuf>,
    pub audio: bool,
    pub demo: bool,
    /// `--theme dark|light`: the theme for this run (spec 034), over the saved preference.
    pub theme_light: Option<bool>,
    pub reference_default: bool,
    /// Extra panels for the `reference-*` states.
    pub open_mixer: bool,
    pub open_assistant: bool,
    /// `--state review-report-bug` / `review-feedback`: the feedback form, open with a draft.
    pub feedback_demo: Option<feedback::Kind>,
    /// review-master-mute: the master starts muted.
    pub master_muted: bool,
    /// review-panel-collapsed: the bottom panel starts shut to its tab row.
    pub panel_collapsed: bool,
    /// reference-assistant / review-assistant-<name>: canned transcript (assistant::panel::assistant_demo).
    pub assistant_demo: Option<String>,
    /// 1 = reference-midi-clip, 2 = reference-pianoroll.
    pub midi_state: u8,
    pub audio_clip_state: bool,
    /// review-resample: the audio clip editor's Resample pressed once the clip is open.
    pub resample_state: bool,
    /// review-warp: the audio clip state with drum hits, warped (Drums, 1.5x, one marker).
    pub warp_state: bool,
    /// review-audio-clip-loop: review-warp with the clip looping its second quarter out to
    /// twice its content.
    pub audio_loop_state: bool,
    /// review-audio-loop-drag: the audio loop state with the loop bar mid-drag, an eighth later.
    pub audio_loop_drag: bool,
    /// review-reverse: review-warp with the clip reversed.
    pub reverse_state: bool,
    /// review-warp-stereo: review-warp from a stereo file (hits on the left only).
    pub stereo_state: bool,
    /// review-warp-hover: review-warp with the pointer over the second warp marker.
    pub warp_hover: bool,
    /// review-warp-off: review-warp with warp switched off afterwards (dimmed markers).
    pub warp_off: bool,
    /// reference-synth: Instrument track selected, Devices tab, test-state synth preset.
    pub synth_state: bool,
    /// --synth-page N: open that category page of the synth device (review screenshots).
    pub synth_page: Option<usize>,
    /// reference-input-menu: Instrument + Audio tracks, Audio selected, "In" popup open.
    pub input_menu_state: bool,
    /// review-plugin-outputs-in / -menu: a multi-output test plugin on a "Drums" track, its
    /// outputs on audio tracks; 1 = an audio track's "In" popup open, 2 = the instrument menu.
    pub plugin_outputs_review: u8,
    /// reference-clip-menu: Instrument track with a 1-bar MIDI clip at bar 6, its context menu open.
    pub clip_menu_state: bool,
    /// review-clip-menu: the first audio clip's menu open with the playhead inside it.
    pub clip_menu_audio: bool,
    /// Step sequencer review state: lane tab shown (0 Steps .. 4 Tie), or None.
    pub seq_state: Option<i32>,
    /// Clip sidebar pattern list review: 0 empty MIDI clip, 1 chords made, 2 drum patterns made.
    pub patterns_state: Option<i32>,
    /// reference-settings-audio: Settings open on the Audio page.
    pub settings_state: bool,
    /// review-settings-audio-devices: Settings › Audio with the Output menu open over the real device list.
    pub settings_devices_review: bool,
    /// review-settings-recording-offset: Settings › Audio with a +4.5 ms recording offset on the fake input.
    pub rec_offset_review: bool,
    /// 1 export dialog, 2 unsaved-changes prompt, 3 export dialog on Stems, 4 with its Tracks menu open, 5 on Project,
    /// 6 Check for Updates, 7 Undo History (after a few edits, the last one undone), 8 export dialog at 44.1 kHz,
    /// 9 with a loop region over bars 3-4 and the Range menu open on it.
    pub dialog_state: u8,
    /// review-update-available / review-update-dialog: the update check finds a newer release
    /// (updates::sample_release), shown as the title-bar pill, or (with dialog state 6) in the dialog.
    pub update_review: bool,
    pub settings_general_state: bool,
    /// review-recording: a take in progress (injected input, offline engine) for reviewing
    /// the live recording clip.
    pub recording_review: bool,
    /// review-midi-recording: the Instrument track armed and a MIDI pass in progress
    /// (injected notes, offline engine).
    pub midi_recording_review: bool,
    /// review-midi-takes: 1 = a clip recorded three times round a loop with its take lanes open, two
    /// of the takes put together; 2 (`-live`) = in the middle of the third time round.
    pub midi_takes_review: u8,
    /// review-drum-take: two bars just recorded on a Drum Rack, open in the step sequencer
    /// (injected hits, offline engine).
    pub drum_take_review: bool,
    /// review-settings-midi: Settings › MIDI with a SCREENSHOT-ONLY fake input list.
    pub settings_midi_review: bool,
    /// Settings › MIDI › Default instrument: 1 = its menu open, 2 = a missing plugin chosen.
    pub default_instrument_review: u8,
    /// Settings › Search settings with this text typed (review-settings-search*).
    pub settings_search_review: Option<&'static str>,
    /// review-settings-help: Settings › Audio with Buffer size's (i) hovered, its help showing.
    pub settings_help_review: bool,
    /// review-settings-privacy: Settings › Privacy or review-settings-downloads: Downloads.
    pub settings_page_review: Option<usize>,
    /// review-settings-downloads-progress / -ready: the speech model row downloading (false) or
    /// downloaded (true).
    pub speech_model_review: Option<bool>,
    /// Settings › Shortcuts: 1 the page, 2 recording keys for Tap tempo, 3 Tap tempo unmapped,
    /// 4-6 searching "track", "notes", "transpose".
    pub shortcuts_review: u8,
    /// reference-automation: Instrument track 1 (MIDI clip at bar 6), Audio track 2 selected,
    /// playhead at bar 6, automation lanes shown (Track Volume at +0.0).
    pub automation_state: bool,
    /// reference-live (100 % zoom): the default project
    /// with the assistant panel open and the automation lanes shown.
    pub live_state: bool,
    /// review-automation / review-automation-picker / review-automation-menu: lanes with points
    /// (active, disabled, curved, an expanded extra lane, master) for review; the second also
    /// opens the picker with the Synth submenu; the third shows the Synth's Cutoff lane with a
    /// hovered point's readout and opens the Cutoff knob's right-click menu.
    pub automation_review: u8,
    /// review-track-heights / review-bottom-collapsed: the demo tracks at 0.25x, 0.5x and 2x
    /// height; the second instead collapses the bottom panel to its tab row.
    pub splitters_review: u8,
    /// review-files-projects / review-files-folders / review-files-project: Browser › Files with
    /// an empty projects folder, with a generated
    /// "audio" folder of two WAVs open, and with a
    /// saved project open to its tracks, audio files and MIDI clips.
    /// review-files-preview: the audio folder with sine-a440-pulsed.wav playing in the preview
    /// bar.
    /// review-files-sort: the audio folder with the sort menu open.
    /// review-files-templates: Projects › Templates with two templates, one selected.
    pub files_review: u8,
    /// review-section-added / review-sections-two: one new 8-bar section,
    /// or two with the second selected; review-marker-menu: two, with the first one's menu and
    /// its Color submenu open.
    pub sections_review: u8,
    /// reference-devices-effects: browser Devices › Effects sub-tab.
    pub devices_effects_state: bool,
    /// review-device-chain: Instrument track with the Synth and one AU effect.
    pub device_chain_review: bool,
    /// review-meter-clip: every track and the master clipped 2 s ago and now play at about −12 dB.
    pub meter_clip_review: bool,
    /// review-chain-gaps (1: instrument track, 2: audio track): meters and "+" between cards.
    pub chain_gaps_review: u8,
    /// review-effect-selection: three effects on the audio track, the first two selected.
    pub effect_selection_review: bool,
    /// review-devices-minimap: Instrument track with the Synth and a long chain of built-in effects (the Devices minimap shows).
    pub devices_minimap_review: bool,
    /// review-tool-menu (1): the timeline's edit tool menu open; review-marquee-range (2): two
    /// MIDI clips with a Marquee range across both tracks.
    pub tools_review: u8,
    /// review-smart-fill (1), review-smart-fill-type (2), review-smart-fill-record (3): Smart Fill on,
    /// bars 5 to 7 of the Instrument track marked, the box open on Create, its Type menu, or Record;
    /// -controls (4) and -way (5) those menus; -recording (6) while it records.
    pub smart_fill_review: u8,
    /// review-snap-menu: the timeline's snap menu open, with 1/8 chosen.
    pub snap_menu_review: bool,
    pub key_change_review: bool,
    pub relink_review: bool,
    /// review-count-in-menu: count-in set to 1 bar, the record button's count-in menu open.
    pub count_in_menu_review: bool,
    /// review-tempo-lane: a song with tempo changes (120, a ramp from 140 at bar 3 down to 96 at
    /// bar 5), the master row on Song › Tempo, a MIDI clip across the changes, the playhead in the
    /// ramp (spec 015).
    pub tempo_review: bool,
    /// review-ask-automation: "Include automation?" under a moved clip (1); review-settings-files
    /// (-menu): Settings › Files & projects (2) with a list open (3); review-settings-general (4).
    pub ask_review: u8,
    /// review-song-rows: the Tempo and Chords rows shown, a song with a tempo ramp and chords.
    /// review-chord-editor(-builder): the chord editor open on one of them (2; 3 with its builder).
    pub song_rows_review: u8,
    /// review-track-menu: track 1's header menu open with its Color submenu.
    /// review-track-drag: track 1's header dragged below track 2, the drop line showing.
    pub track_menu_review: u8,
    /// review-clip-selection: three MIDI clips on the Instrument track, two selected, and a
    /// selection box being drawn over the third.
    pub clip_selection_review: bool,
    /// review-returns: the default project with two return tracks (Audio sends to A post-fader
    /// and B pre-fader, Instrument to A), the mixer open with the Sends sections expanded.
    /// review-returns-strip: the same project, Audio selected, channel strip on its Sends tab.
    /// review-returns-empty: the default project, Audio selected, Sends tab with no returns yet.
    /// review-returns-options: review-returns with the options of Audio's send to B open.
    /// review-return-sends: review-returns with Return A sending into Return B at -6 dB and
    /// Return A selected (spec 016). review-return-sends-strip: the same, mixer closed, channel
    /// strip on Return A's Sends tab.
    pub returns_review: u8,
    /// review-groups*: 1 the two tracks in a group, 2 folded, 3 in the mixer.
    pub groups_review: u8,
    /// review-master: the master selected, panned left, with a compressor and a reverb, and
    /// automation shown; review-master-mixer: the same in the mixer.
    pub master_review: bool,
    /// review-strip-trim: the default project, Audio selected, its channel strip at -6.0 dB trim,
    /// 150 % width, mono on (spec 005).
    pub strip_review: bool,
    /// review-transport-sig / review-transport-key: tempo 97.5, 6/8 and A minor set, with the
    /// transport bar's Sig menu (1) or key picker (2) open.
    pub transport_review: u8,
    /// review-track-rename: track 1 renamed "Lead vox", the inspector's name field open.
    pub track_rename_review: bool,
    /// reference-<built-in device id>: that device alone in an audio track's chain (an instrument on an instrument track).
    pub device_state: Option<&'static str>,
    /// A parameter the device review sets first (review-window-spectrum-2d / -split, review-reverb-granular
    /// and review-window-reverb-granular).
    pub device_param: Option<(&'static str, f32)>,
    /// window-<built-in device id>: as reference-<id>, with the device's window open.
    pub device_window: bool,
    /// review-window-<id>: a test signal runs through the device so its window's meters and
    /// analyser show something.
    pub window_signal: bool,
    /// Files loaded as if dropped on the window (after the state is set up).
    pub load_sample: Vec<PathBuf>,
    /// --sampler-tab N: with a sampler state, show that tab (review screenshots).
    pub sampler_tab: Option<i32>,
    /// Test hook: hold this note on the selected synth and render 0.75 s offline before the
    /// first frame, so the pictures show a voice's live modulation.
    pub hold_note: Option<u8>,
    /// Never show the window (renders for --screenshot fall back to offscreen snapshots).
    pub offscreen: bool,
    /// review-analyzers: Pitch Corrector, Tuner and Spectrum fed 2 s of a sung-like line.
    pub analyzers_review: bool,
    /// reference-lfo / reference-envelope-follower: 1 / 5 the modulator aimed at a Compressor;
    /// reference-chain: 2 a chain head (macro panel open) holding a Compressor and the CLAP test plugin's card.
    /// review-chain-presets: 3 the factory chain "Lead Vocal Polish" with its name menu open and
    /// Browser › Devices › Chains › Vocals; review-chain-add: 4 Add device › Chains › Vocals.
    pub modulation_state: u8,
    /// review-settings-plugins: Settings open on the Plugins page.
    pub plugins_page_review: bool,
    /// review-plugin-folders: the same with two custom plugin folders, one of them missing.
    pub plugin_folders_review: bool,
    pub assistant_fixture: Option<PathBuf>,
    pub plugin_fixture: Option<PathBuf>,
    pub screenshot: Option<PathBuf>,
    pub exit_after_frames: Option<u64>,
    pub zoom: Option<u32>,
    /// --window-width <pt>: OS window width in points (default 1440), for narrow-window reviews.
    pub window_width: Option<f32>,
    /// --window-height <pt>: OS window height in points (default 820), for tall device windows.
    pub window_height: Option<f32>,
    /// --assistant-width <px>: saved docked-assistant width in 100%-zoom px (297..600), for reviews.
    pub assistant_width: Option<f32>,
    /// review-assistant-full: the docked assistant at the full window height.
    pub assistant_full: bool,
    /// review-title-rename: the title bar's project name field open.
    pub title_rename_review: bool,
    /// review-synth-presets: reference-synth with the Synth's factory sound list open.
    pub synth_presets_review: bool,
    /// review-instrument-sounds: reference-synth with the Instruments browser open on the Synth's
    /// Bass sounds.
    pub instrument_sounds_review: bool,
    /// review-sound-preview: review-instrument-sounds with Analog Kick clicked (Drums open): its
    /// note plays in the preview bar.
    pub sound_preview_review: bool,
    pub clip_menu: Option<i32>,
    /// --ac-edit N: with review-warp, open the typed-value box (0 Original BPM, 1 Transpose).
    pub ac_edit: Option<i32>,
    pub frame_stats: bool,
    /// --bench-clip-render idle|bounce: frame statistics split around a clip render (src/clip_bench.rs).
    pub bench_clip_render: Option<bool>,
    /// --timeline-zoom <percent>: horizontal timeline zoom at start (100 = the default).
    pub timeline_zoom: Option<f64>,
    /// --render-bench N: offscreen, render the state N times and print the mean / median /
    /// p95 milliseconds per full window render (Slint + wgpu surfaces + readback), then exit.
    pub render_bench: u32,
    /// --drag-bench track|bottom|devmm|devmm-still: with --render-bench, move a track-height or splitter drag
    /// one step (controller update + view-model sync) before each render; devmm adds and removes
    /// a device every 24 renders so the Devices minimap fades and glides (devmm-still: the same without the motion, as a baseline).
    pub drag_bench: Option<String>,
    /// --showcase <view>: after --open, one of the artwork views (src/showcase.rs).
    pub showcase: Option<String>,
    pub self_test: bool,
    /// --self-test-part K: run only part K of the self-test (selftest::SECTIONS).
    pub self_test_part: Option<usize>,
}

pub(crate) fn parse_args() -> Result<Args, String> {
    let mut a = Args { audio: true, ..Default::default() };
    let v: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    let value = |i: &mut usize| -> Result<String, String> {
        *i += 1;
        v.get(*i).cloned().ok_or_else(|| format!("missing value for {}", v[*i - 1]))
    };
    while i < v.len() {
        match v[i].as_str() {
            "--open" => a.open = Some(value(&mut i)?.into()),
            "--import" => {
                a.import.push(value(&mut i)?.into());
                while v.get(i + 1).is_some_and(|s| !s.starts_with("--")) {
                    i += 1;
                    a.import.push(v[i].clone().into());
                }
            }
            "--save-to" => a.save_to = Some(value(&mut i)?.into()),
            "--no-audio" => a.audio = false,
            "--demo" => a.demo = true,
            "--state" => match value(&mut i)?.as_str() {
                "reference-default" => a.reference_default = true,
                "reference-mixer" => {
                    a.reference_default = true;
                    a.open_mixer = true;
                }
                "review-master-mute" => {
                    a.reference_default = true;
                    a.open_mixer = true;
                    a.master_muted = true;
                }
                "review-panel-collapsed" => {
                    a.reference_default = true;
                    a.panel_collapsed = true;
                }
                "reference-assistant" => {
                    a.reference_default = true;
                    a.open_assistant = true;
                    a.assistant_demo = Some("turn".into());
                }
                "review-assistant-narrow" => {
                    a.reference_default = true;
                    a.open_assistant = true;
                    a.assistant_demo = Some("turn".into());
                    a.assistant_width = Some(600.0);
                    a.window_width.get_or_insert(1470.0);
                }
                "review-assistant-full" => {
                    a.reference_default = true;
                    a.open_assistant = true;
                    a.assistant_demo = Some("turn".into());
                    a.assistant_full = true;
                }
                "review-title-rename" => {
                    a.reference_default = true;
                    a.title_rename_review = true;
                }
                s if s.starts_with("review-assistant-") => {
                    a.reference_default = true;
                    a.open_assistant = true;
                    a.assistant_demo = s.strip_prefix("review-assistant-").map(String::from);
                }
                "review-report-bug" => {
                    a.reference_default = true;
                    a.feedback_demo = Some(feedback::Kind::Bug);
                }
                "review-feedback" => {
                    a.reference_default = true;
                    a.feedback_demo = Some(feedback::Kind::Feedback);
                }
                "reference-midi-clip" => {
                    a.reference_default = true;
                    a.midi_state = 1;
                }
                "reference-pianoroll" => {
                    a.reference_default = true;
                    a.midi_state = 2;
                }
                "review-scale" => {
                    a.reference_default = true;
                    a.midi_state = 5;
                }
                "review-scale-fold" => {
                    a.reference_default = true;
                    a.midi_state = 6;
                }
                "review-scale-menu" => {
                    a.reference_default = true;
                    a.midi_state = 7;
                }
                "review-footer-focus" => {
                    a.reference_default = true;
                    a.midi_state = 10;
                }
                "review-pr-zoom" => {
                    a.reference_default = true;
                    a.midi_state = 11;
                }

                "review-pr-typing" => {
                    a.reference_default = true;
                    a.midi_state = 12;
                }
                "review-pr-reverse" => {
                    a.reference_default = true;
                    a.midi_state = 13;
                }
                "review-pr-velocity" => {
                    a.reference_default = true;
                    a.midi_state = 14;
                }
                "review-pr-muted" => {
                    a.reference_default = true;
                    a.midi_state = 17;
                }
                "review-pr-lane" => {
                    a.reference_default = true;
                    a.midi_state = 18;
                }
                "review-pr-lane-menu" => {
                    a.reference_default = true;
                    a.midi_state = 19;
                }
                "review-stacked" => {
                    a.reference_default = true;
                    a.midi_state = 20;
                }
                "review-stacked-empty" => {
                    a.reference_default = true;
                    a.midi_state = 21;
                }
                "review-clip-loop" => {
                    a.reference_default = true;
                    a.midi_state = 8;
                }
                "review-clip-loop-off" => {
                    a.reference_default = true;
                    a.midi_state = 9;
                }
                "review-corner-loop-before" => {
                    a.reference_default = true;
                    a.midi_state = 15;
                }
                "review-corner-loop-after" => {
                    a.reference_default = true;
                    a.midi_state = 16;
                }
                "review-smart-quantize" => {
                    a.reference_default = true;
                    a.midi_state = 3;
                }
                "review-smart-quantize-done" => {
                    a.reference_default = true;
                    a.midi_state = 4;
                }
                "reference-audio-clip" => {
                    a.reference_default = true;
                    a.audio_clip_state = true;
                }
                "review-resample" => {
                    a.reference_default = true;
                    a.audio_clip_state = true;
                    a.resample_state = true;
                }
                s @ ("review-warp"
                | "review-warp-hover"
                | "review-warp-off"
                | "review-reverse"
                | "review-warp-stereo"
                | "review-audio-clip-loop"
                | "review-audio-loop-drag") => {
                    a.reference_default = true;
                    a.audio_clip_state = true;
                    a.warp_state = true;
                    a.audio_loop_state = s == "review-audio-clip-loop" || s == "review-audio-loop-drag";
                    a.audio_loop_drag = s == "review-audio-loop-drag";
                    a.reverse_state = s == "review-reverse";
                    a.stereo_state = s == "review-warp-stereo";
                    a.warp_hover = s == "review-warp-hover";
                    a.warp_off = s == "review-warp-off";
                }
                "reference-synth" => {
                    a.reference_default = true;
                    a.synth_state = true;
                }
                "review-synth-presets" => {
                    a.reference_default = true;
                    a.synth_state = true;
                    a.synth_presets_review = true;
                }
                "review-sound-preview" => {
                    a.reference_default = true;
                    a.synth_state = true;
                    a.instrument_sounds_review = true;
                    a.sound_preview_review = true;
                }
                "review-instrument-sounds" => {
                    a.reference_default = true;
                    a.synth_state = true;
                    a.instrument_sounds_review = true;
                }
                "reference-input-menu" => {
                    a.reference_default = true;
                    a.input_menu_state = true;
                }
                s @ ("review-plugin-outputs-in" | "review-plugin-outputs-menu") => {
                    a.reference_default = true;
                    a.plugin_outputs_review = if s.ends_with("-in") { 1 } else { 2 };
                }
                s if s.starts_with("review-patterns-") => {
                    a.reference_default = true;
                    a.patterns_state = s.rsplit('-').next().and_then(|l| l.parse().ok());
                }
                s if s.starts_with("review-step-sequencer") => {
                    a.reference_default = true;
                    a.seq_state = Some(s.rsplit('-').next().and_then(|l| l.parse().ok()).unwrap_or(0));
                }
                "reference-export" => {
                    a.reference_default = true;
                    a.dialog_state = 1;
                }
                "reference-unsaved" => {
                    a.reference_default = true;
                    a.dialog_state = 2;
                }
                "review-export-stems" => {
                    a.reference_default = true;
                    a.dialog_state = 3;
                }
                "review-export-stems-menu" => {
                    a.reference_default = true;
                    a.dialog_state = 4;
                }
                "review-export-project" => {
                    a.reference_default = true;
                    a.dialog_state = 5;
                }
                "review-check-updates" => {
                    a.reference_default = true;
                    a.dialog_state = 6;
                }
                "review-update-available" => {
                    a.reference_default = true;
                    a.update_review = true;
                }
                "review-update-dialog" => {
                    a.reference_default = true;
                    a.update_review = true;
                    a.dialog_state = 6;
                }
                "review-export-44k" => {
                    a.reference_default = true;
                    a.dialog_state = 8;
                }
                "review-export-range" => {
                    a.reference_default = true;
                    a.dialog_state = 9;
                }
                "review-export-mp3" => {
                    a.reference_default = true;
                    a.dialog_state = 10;
                }
                "review-export-effects" => {
                    a.reference_default = true;
                    a.dialog_state = 11;
                }
                "review-undo-history" => {
                    a.reference_default = true;
                    a.dialog_state = 7;
                }
                "reference-settings-general" => {
                    a.reference_default = true;
                    a.settings_state = true;
                    a.settings_general_state = true;
                }
                "reference-clip-menu" => {
                    a.reference_default = true;
                    a.clip_menu_state = true;
                }
                "review-clip-menu" => {
                    a.reference_default = true;
                    a.clip_menu_audio = true;
                }
                "review-clip-fades" => {
                    a.reference_default = true;
                    CLIP_FADES_REVIEW.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                "review-clip-takes" => {
                    a.reference_default = true;
                    CLIP_TAKES_REVIEW.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                "review-take-lanes" => {
                    a.reference_default = true;
                    CLIP_TAKES_REVIEW.store(true, std::sync::atomic::Ordering::Relaxed);
                    CLIP_TAKES_LANES.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                "review-clip-bounce-menu" => {
                    a.reference_default = true;
                    a.clip_menu_audio = true;
                    CLIP_MENU_BOUNCE.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                "reference-settings-audio" => {
                    a.reference_default = true;
                    a.settings_state = true;
                }
                "review-settings-recording-offset" => {
                    a.reference_default = true;
                    a.settings_state = true;
                    a.rec_offset_review = true;
                }
                "review-settings-audio-devices" => {
                    a.reference_default = true;
                    a.settings_state = true;
                    a.settings_devices_review = true;
                }
                "reference-live" => {
                    a.reference_default = true;
                    a.open_assistant = true;
                    a.live_state = true;
                }
                "reference-automation" => {
                    a.reference_default = true;
                    a.automation_state = true;
                }
                "review-track-heights" => {
                    a.reference_default = true;
                    a.splitters_review = 1;
                }
                "review-section-added" => {
                    a.reference_default = true;
                    a.sections_review = 1;
                }
                st @ ("review-zoom-fit" | "review-zoom-fit-before") => {
                    a.reference_default = true;
                    ZOOM_FIT_REVIEW.store(if st == "review-zoom-fit" { 1 } else { 2 }, std::sync::atomic::Ordering::Relaxed);
                }
                "review-sections-two" => {
                    a.reference_default = true;
                    a.sections_review = 2;
                }
                "review-marker-menu" => {
                    a.reference_default = true;
                    a.sections_review = 3;
                }
                "review-bottom-collapsed" => {
                    a.reference_default = true;
                    a.splitters_review = 2;
                }
                s if s.starts_with("review-files-") => {
                    a.reference_default = true;
                    a.files_review = match s {
                        "review-files-projects" => 1,
                        "review-files-folders" => 2,
                        "review-files-project" => 3,
                        "review-files-preview" => 4,
                        "review-files-sort" => 5,
                        "review-files-templates" => 6,
                        _ => {
                            return Err(format!(
                                "unknown state {s} (supported: review-files-projects, review-files-folders, review-files-project, review-files-preview, review-files-sort, review-files-templates)"
                            ));
                        }
                    };
                }
                "review-automation" => {
                    a.reference_default = true;
                    a.automation_review = 1;
                }
                "review-automation-picker" => {
                    a.reference_default = true;
                    a.automation_review = 2;
                }
                "review-automation-menu" => {
                    a.reference_default = true;
                    a.automation_review = 3;
                }
                st @ ("review-automation-lanes" | "review-automation-lane-menu") => {
                    a.reference_default = true;
                    a.automation_review = if st == "review-automation-lanes" { 4 } else { 5 };
                }
                "reference-devices-effects" => {
                    a.reference_default = true;
                    a.devices_effects_state = true;
                }
                st @ ("review-chain-gaps" | "review-chain-gaps-audio") => {
                    a.reference_default = true;
                    a.chain_gaps_review = if st.ends_with("audio") { 2 } else { 1 };
                }
                "review-effect-selection" => {
                    a.reference_default = true;
                    a.effect_selection_review = true;
                }
                "review-device-chain" => {
                    a.reference_default = true;
                    a.device_chain_review = true;
                }
                "review-meter-clip" => {
                    a.reference_default = true;
                    a.meter_clip_review = true;
                }
                "review-devices-minimap" => {
                    a.reference_default = true;
                    a.devices_minimap_review = true;
                }
                "review-returns" => {
                    a.reference_default = true;
                    a.open_mixer = true;
                    a.returns_review = 1;
                }
                st @ ("review-groups" | "review-groups-folded" | "review-groups-mixer" | "review-group-sends") => {
                    a.reference_default = true;
                    a.open_mixer = matches!(st, "review-groups-mixer" | "review-group-sends");
                    a.groups_review = match st {
                        "review-groups" => 1,
                        "review-groups-folded" => 2,
                        "review-groups-mixer" => 3,
                        _ => 4,
                    };
                }
                "review-returns-strip" => {
                    a.reference_default = true;
                    a.returns_review = 2;
                }
                "review-strip-trim" => {
                    a.reference_default = true;
                    a.strip_review = true;
                }
                st @ ("review-master" | "review-master-mixer") => {
                    a.reference_default = true;
                    a.open_mixer = st == "review-master-mixer";
                    a.master_review = true;
                }
                "review-returns-empty" => {
                    a.reference_default = true;
                    a.returns_review = 3;
                }
                "review-returns-options" => {
                    a.reference_default = true;
                    a.open_mixer = true;
                    a.returns_review = 4;
                }
                st @ ("review-return-sends" | "review-return-sends-strip") => {
                    a.reference_default = true;
                    a.open_mixer = st == "review-return-sends";
                    a.returns_review = if st == "review-return-sends" { 5 } else { 6 };
                }
                "review-track-rename" => {
                    a.reference_default = true;
                    a.track_rename_review = true;
                }
                "review-relink" => {
                    a.reference_default = true;
                    a.relink_review = true;
                }
                "review-key-change" => {
                    a.reference_default = true;
                    a.key_change_review = true;
                }
                st if st == "review-smart-fill" || st.starts_with("review-smart-fill-") => {
                    a.reference_default = true;
                    a.smart_fill_review = match st.trim_start_matches("review-smart-fill") {
                        "" => 1,
                        "-type" => 2,
                        "-record" => 3,
                        "-controls" => 4,
                        "-way" => 5,
                        "-recording" => 6,
                        _ => 0,
                    };
                }
                st @ ("review-tool-menu" | "review-marquee-range") => {
                    a.reference_default = true;
                    a.tools_review = if st == "review-tool-menu" { 1 } else { 2 };
                }
                "review-snap-menu" => {
                    a.reference_default = true;
                    a.snap_menu_review = true;
                }
                "review-count-in-menu" => {
                    a.reference_default = true;
                    a.count_in_menu_review = true;
                }
                "review-tempo-lane" => {
                    a.reference_default = true;
                    a.tempo_review = true;
                }
                st @ ("review-song-rows" | "review-chord-editor" | "review-chord-editor-builder") => {
                    a.reference_default = true;
                    a.song_rows_review = match st {
                        "review-song-rows" => 1,
                        "review-chord-editor" => 2,
                        _ => 3,
                    };
                }
                st @ ("review-ask-automation" | "review-settings-files" | "review-settings-files-menu" | "review-settings-general") => {
                    a.reference_default = true;
                    a.ask_review = match st {
                        "review-ask-automation" => 1,
                        "review-settings-files" => 2,
                        "review-settings-files-menu" => 3,
                        _ => 4,
                    };
                }
                "review-clip-selection" => {
                    a.reference_default = true;
                    a.clip_selection_review = true;
                }
                st @ ("review-add-track-menu" | "review-lane-menu") => {
                    a.reference_default = true;
                    a.track_menu_review = if st == "review-add-track-menu" { 3 } else { 4 };
                }
                st @ ("review-track-menu" | "review-track-drag") => {
                    a.reference_default = true;
                    a.track_menu_review = if st.ends_with("menu") { 1 } else { 2 };
                }
                st @ ("review-transport-sig" | "review-transport-key") => {
                    a.reference_default = true;
                    a.transport_review = if st.ends_with("sig") { 1 } else { 2 };
                }
                "reference-lfo" => {
                    a.reference_default = true;
                    a.modulation_state = 1;
                }
                "reference-envelope-follower" => {
                    a.reference_default = true;
                    a.modulation_state = 5;
                }
                "reference-chain" => {
                    a.reference_default = true;
                    a.modulation_state = 2;
                }
                st @ ("review-chain-presets" | "review-chain-add") => {
                    a.reference_default = true;
                    a.modulation_state = if st.ends_with("presets") { 3 } else { 4 };
                }
                s if s.strip_prefix("reference-").and_then(dstudio_core::builtin::find).is_some() => {
                    a.reference_default = true;
                    a.device_state = s.strip_prefix("reference-").and_then(dstudio_core::builtin::find).map(|d| d.id);
                }
                s if s.strip_prefix("window-").and_then(dstudio_core::builtin::find).is_some() => {
                    a.reference_default = true;
                    a.device_state = s.strip_prefix("window-").and_then(dstudio_core::builtin::find).map(|d| d.id);
                    a.device_window = true;
                }
                st @ ("review-window-spectrum-2d" | "review-window-spectrum-split") => {
                    a.reference_default = true;
                    a.device_state = Some("spectrum");
                    a.device_window = true;
                    a.window_signal = true;
                    a.device_param = Some(("display_mode", if st.ends_with("2d") { 0.0 } else { 2.0 }));
                }
                st @ ("review-reverb-granular" | "review-window-reverb-granular") => {
                    a.reference_default = true;
                    a.device_state = Some("reverb");
                    a.device_window = st.starts_with("review-window-");
                    a.window_signal = a.device_window;
                    a.device_param = Some(("mode2", dstudio_core::builtin::reverb::GRANULAR as f32));
                }
                s if s.strip_prefix("review-window-").and_then(dstudio_core::builtin::find).is_some() => {
                    a.reference_default = true;
                    a.device_state = s.strip_prefix("review-window-").and_then(dstudio_core::builtin::find).map(|d| d.id);
                    a.device_window = true;
                    a.window_signal = true;
                }
                "review-settings-plugins" => {
                    a.reference_default = true;
                    a.plugins_page_review = true;
                }
                "review-plugin-folders" => {
                    a.reference_default = true;
                    a.plugins_page_review = true;
                    a.plugin_folders_review = true;
                }
                "review-analyzers" => {
                    a.reference_default = true;
                    a.analyzers_review = true;
                    a.audio = false;
                }
                "review-recording" => {
                    a.reference_default = true;
                    a.recording_review = true;
                    a.audio = false;
                }
                "review-midi-recording" => {
                    a.reference_default = true;
                    a.midi_recording_review = true;
                    a.audio = false;
                }
                st @ ("review-midi-takes" | "review-midi-takes-live") => {
                    a.reference_default = true;
                    a.midi_takes_review = if st.ends_with("live") { 2 } else { 1 };
                    a.audio = false;
                }
                "review-drum-take" => {
                    a.reference_default = true;
                    a.drum_take_review = true;
                    a.audio = false;
                }
                "review-settings-midi" => {
                    a.reference_default = true;
                    a.settings_midi_review = true;
                }
                st @ ("review-settings-privacy" | "review-settings-downloads") => {
                    a.reference_default = true;
                    a.settings_page_review = Some(if st.ends_with("privacy") { settings_search::PRIVACY_PAGE } else { DOWNLOADS_PAGE });
                }
                // Voice input (spec 024): Downloads with the speech model part way down (31 of 82 MB)
                // or downloaded.
                st @ ("review-settings-downloads-progress" | "review-settings-downloads-ready") => {
                    a.reference_default = true;
                    a.settings_page_review = Some(DOWNLOADS_PAGE);
                    a.speech_model_review = Some(st.ends_with("ready"));
                }
                "review-settings-help" => {
                    a.reference_default = true;
                    a.settings_help_review = true;
                }
                st @ ("review-settings-search" | "review-settings-search-none") => {
                    a.reference_default = true;
                    a.settings_search_review = Some(if st.ends_with("none") { "zzz" } else { "latency" });
                }
                st @ ("review-default-instrument" | "review-default-instrument-missing") => {
                    a.reference_default = true;
                    a.settings_midi_review = true;
                    a.default_instrument_review = if st.ends_with("missing") { 2 } else { 1 };
                }
                st @ ("review-shortcuts"
                | "review-shortcuts-recording"
                | "review-shortcuts-unmapped"
                | "review-shortcuts-tracks"
                | "review-shortcuts-notes"
                | "review-shortcuts-transpose"
                | "review-shortcuts-strip"
                | "review-shortcuts-zoom"
                | "review-shortcuts-move"
                | "review-shortcuts-mouse"
                | "review-shortcuts-preset-menu"
                | "review-shortcuts-logic"
                | "review-shortcuts-compare") => {
                    a.reference_default = true;
                    a.shortcuts_review = match st {
                        "review-shortcuts-recording" => 2,
                        "review-shortcuts-unmapped" => 3,
                        "review-shortcuts-tracks" => 4,
                        "review-shortcuts-notes" => 5,
                        "review-shortcuts-transpose" => 6,
                        "review-shortcuts-strip" => 7,
                        "review-shortcuts-zoom" => 8,
                        "review-shortcuts-move" => 9,
                        "review-shortcuts-mouse" => 10,
                        "review-shortcuts-preset-menu" => 11,
                        "review-shortcuts-logic" => 12,
                        "review-shortcuts-compare" => 13,
                        _ => 1,
                    };
                }
                s => {
                    return Err(format!(
                        "unknown state {s} (supported: reference-default, reference-mixer, reference-assistant, reference-midi-clip, reference-pianoroll, reference-synth, reference-input-menu, review-plugin-outputs-<in|menu>, reference-settings-audio, review-settings-audio-devices, review-settings-recording-offset, reference-devices-effects, reference-automation, reference-live, review-automation, review-automation-picker, review-recording, review-midi-recording, review-settings-midi, review-shortcuts, review-shortcuts-recording, review-shortcuts-unmapped, review-shortcuts-tracks, review-shortcuts-notes, review-shortcuts-transpose, review-shortcuts-strip, review-shortcuts-zoom, review-shortcuts-move, review-shortcuts-mouse, review-shortcuts-preset-menu, review-shortcuts-logic, review-shortcuts-compare, review-device-chain, review-meter-clip, review-effect-selection, review-devices-minimap, review-returns, review-returns-strip, review-returns-empty, review-returns-options, review-return-sends, review-return-sends-strip, review-master(-mixer), review-tool-menu, review-marquee-range, review-smart-fill(-<type|controls|way|record|recording>), review-synth-presets, review-instrument-sounds, review-sound-preview, review-title-rename, review-snap-menu, review-count-in-menu, review-tempo-lane, review-song-rows, review-chord-editor(-builder), review-ask-automation, review-settings-files(-menu), review-settings-general, review-clip-takes, review-take-lanes, review-track-menu, review-add-track-menu, review-lane-menu, review-track-drag, review-clip-selection, review-transport-sig, review-transport-key, review-track-rename, review-audio-loop-drag, review-pr-zoom, review-pr-typing, review-pr-reverse, review-pr-velocity, review-pr-muted, review-pr-lane(-menu), review-stacked(-empty), reference-<built-in device id> e.g. reference-compressor, window-<id> and review-window-<id> (expanded window, review- with a test signal), review-window-spectrum-<2d|split>, reference-lfo, reference-envelope-follower, reference-chain, review-chain-presets, review-chain-add, review-settings-plugins, review-settings-search, review-settings-search-none, review-settings-help, review-strip-trim, review-plugin-folders, review-analyzers, review-assistant-<empty|key|turn|point|draft|steps|error|busy|queue|how|rate|rate-card|highlight|walk|walk-behind|lesson|lesson-next|basics|narrow|full>)"
                    ));
                }
            },
            "--showcase" => {
                let view = value(&mut i)?;
                if !showcase::VIEWS.contains(&view.as_str()) {
                    return Err(format!("--showcase: want one of {}, got {view}", showcase::VIEWS.join(", ")));
                }
                a.showcase = Some(view);
            }
            "--synth-page" => a.synth_page = Some(value(&mut i)?.parse().map_err(|e| format!("--synth-page: {e}"))?),
            "--assistant-fixture" => a.assistant_fixture = Some(value(&mut i)?.into()),
            "--plugin-fixture" => a.plugin_fixture = Some(value(&mut i)?.into()),
            "--screenshot" => a.screenshot = Some(value(&mut i)?.into()),
            "--offscreen" => a.offscreen = true,
            "--theme" => {
                a.theme_light = Some(match value(&mut i)?.as_str() {
                    "dark" => false,
                    "light" => true,
                    t => return Err(format!("--theme: want dark or light, got {t:?}")),
                })
            }
            "--card-accent" => {
                let hex = value(&mut i)?;
                let hex = hex.trim_start_matches('#');
                if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(format!("--card-accent: want six hex digits (RRGGBB), got {hex:?}"));
                }
                let c = u32::from_str_radix(hex, 16).map_err(|e| format!("--card-accent: {e}"))?;
                let _ = controller::CARD_ACCENT.set(timeline::rgb(c));
            }
            "--load-sample" => a.load_sample.push(value(&mut i)?.into()),
            "--hold-note" => a.hold_note = Some(value(&mut i)?.parse().map_err(|e| format!("--hold-note: {e}"))?),
            "--sampler-tab" => a.sampler_tab = Some(value(&mut i)?.parse().map_err(|e| format!("--sampler-tab: {e}"))?),
            "--exit-after-frames" => a.exit_after_frames = Some(value(&mut i)?.parse().map_err(|e| format!("--exit-after-frames: {e}"))?),
            "--clip-menu" => {
                let m: i32 = value(&mut i)?.parse().map_err(|e| format!("--clip-menu: {e}"))?;
                if ![0, 1, 3, 4, 5].contains(&m) {
                    return Err(format!("--clip-menu: want 0, 1, 3, 4 or 5 (2, Mode, is disabled), got {m}"));
                }
                a.clip_menu = Some(m);
            }
            "--window-width" => {
                let w: f32 = value(&mut i)?.parse().map_err(|e| format!("--window-width: {e}"))?;
                if !(600.0..=4000.0).contains(&w) {
                    return Err(format!("--window-width: want 600..4000 points, got {w}"));
                }
                a.window_width = Some(w);
            }
            "--window-height" => {
                let h: f32 = value(&mut i)?.parse().map_err(|e| format!("--window-height: {e}"))?;
                if !(400.0..=3000.0).contains(&h) {
                    return Err(format!("--window-height: want 400..3000 points, got {h}"));
                }
                a.window_height = Some(h);
            }
            "--assistant-width" => {
                let w: f32 = value(&mut i)?.parse().map_err(|e| format!("--assistant-width: {e}"))?;
                if !w.is_finite() {
                    return Err(format!("--assistant-width: {w} is not a width"));
                }
                a.assistant_width = Some(w.clamp(297.0, 600.0));
            }
            "--ac-edit" => a.ac_edit = Some(value(&mut i)?.parse().map_err(|e| format!("--ac-edit: {e}"))?),
            "--zoom" => a.zoom = Some(value(&mut i)?.trim_end_matches('%').parse().map_err(|e| format!("--zoom: {e}"))?),
            "--frame-stats" => a.frame_stats = true,
            "--bench-clip-render" => {
                a.bench_clip_render = Some(match value(&mut i)?.as_str() {
                    "idle" => false,
                    "bounce" => true,
                    v => return Err(format!("--bench-clip-render: want idle or bounce, got {v}")),
                })
            }
            "--timeline-zoom" => {
                let z: f64 = value(&mut i)?.trim_end_matches('%').parse().map_err(|e| format!("--timeline-zoom: {e}"))?;
                if z.is_nan() {
                    return Err(format!("--timeline-zoom: invalid percentage {z}"));
                }
                a.timeline_zoom = Some(z);
            }
            "--drag-bench" => {
                let v = value(&mut i)?;
                if !["track", "bottom", "devmm", "devmm-still"].contains(&v.as_str()) {
                    return Err(format!("--drag-bench: want track, bottom, devmm or devmm-still, got {v:?}"));
                }
                a.drag_bench = Some(v.to_string());
            }
            "--render-bench" => {
                a.render_bench = value(&mut i)?.parse().map_err(|e| format!("--render-bench: {e}"))?;
                if a.render_bench == 0 {
                    return Err("--render-bench: the count must be at least 1".into());
                }
                a.offscreen = true;
                a.audio = false;
            }
            "--self-test" | "--self-test-audio" => {
                a.self_test = true;
                a.demo = true;
                // --self-test-audio also plays ~1 s through the device at -40 dB master.
                a.audio = v[i] == "--self-test-audio";
            }
            "--self-test-part" => {
                let v = value(&mut i)?;
                let k = v.parse::<usize>().ok().filter(|k| (1..=selftest::PARTS).contains(k));
                a.self_test_part = Some(k.ok_or(format!("--self-test-part: want 1 to {}, got {v:?}", selftest::PARTS))?);
            }
            "-h" | "--help" => {
                println!(
                    "{}",
                    include_str!("cli.rs")
                        .lines()
                        .take_while(|l| l.starts_with("//!"))
                        .skip(3)
                        .filter(|l| !l.contains("```"))
                        .map(|l| l.trim_start_matches("//! "))
                        .collect::<Vec<_>>()
                        .join("\n")
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other}")),
        }
        i += 1;
    }
    // Screenshot / benchmark runs are offline: no audio output while verifying.
    if a.screenshot.is_some() || a.exit_after_frames.is_some() {
        a.audio = false;
    }
    if a.screenshot.is_some() && a.exit_after_frames.is_none() {
        a.exit_after_frames = Some(30);
    }
    if a.self_test_part.is_some() && !a.self_test {
        return Err("--self-test-part needs --self-test or --self-test-audio".into());
    }
    Ok(a)
}
