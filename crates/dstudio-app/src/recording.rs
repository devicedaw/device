//! Arm / monitor / input routing, the record transport and the live recording
//! clip (docs/adr/0002-recording.md).
//!
//! Every project change is a `dstudio_core::Command`: R = `SetTrackArm`,
//! I = `SetTrackMonitor` (audio and instrument tracks), the inspector "In"
//! popup = `SetTrackInput` (audio tracks), and a finished recording pass = ONE
//! `Batch` "Record": `AddAsset` + `AddClip` per audio take (with one armed
//! track that is exactly one take), then the notes each
//! armed instrument track received (`midi_in.rs`, spec 003), in new clips or in the ones
//! they were played over. Device I/O
//! goes through the engine's recording API; every engine error is shown as a
//! status message.
//!
//! Where takes are written (`Controller::recording_dir`): `<project dir>/media/`
//! when the project has been saved, else `<system temp dir>/Device Studio/Unsaved
//! recordings/`, which the system may purge: Save moves those takes into
//! `<project>/media/` (src/unsaved_media.rs).

use crate::controller::{Controller, JobResult, RECORD_RED, load_and_analyse, sync_model, track_color};
use crate::peaks::Pyramid;
use crate::smart_fill::LanePass;
use crate::timeline::ClipVis;
use crate::{ChoiceItem, Studio};
use dstudio_core::builtin::drum_rack::is_drum_rack;
use dstudio_core::midi_record::{self, FrameNote, RecordMode, Recorded};
use dstudio_core::{Asset, AssetId, Clip, ClipId, Command, InputSource, Note, PPQ, PluginInput, Ticks, TrackId, TrackKind};
use dstudio_engine::{AssetInfo, AudioDeviceInfo, RecordedTake};
use std::path::PathBuf;

/// The most of a live waveform that is read again on every frame: points on screen since the
/// recording began.
const MAX_LIVE_PEAKS: usize = 1 << 16;
/// Room for "Take 12" in a clip's title, in points.
const NAME_W: f64 = 38.0;

/// The name of a clip recorded now, as in "MIDI Recording 3:34:36 PM".
pub(crate) fn recording_name(kind: &str) -> String {
    format!("{kind} Recording {}", chrono::Local::now().format("%-I:%M:%S %p"))
}

/// A clip being recorded, with its `peaks` one every `step` points.
fn live(track_index: usize, start_beats: f64, len_beats: f64, color: [f32; 3], name: &str, peaks: Vec<[f32; 2]>, step: f32) -> ClipVis {
    ClipVis {
        track_index,
        start_beats,
        len_beats,
        color,
        selected: false,
        muted: false,
        name: name.into(),
        wave: None,
        midi: None,
        live: Some((peaks, step)),
        fades: (0.0, 0.0),
        fade_curves: (0.0, 0.0),
        fade_handles: false,
        folder_open: false,
        cuts: Vec::new(),
    }
}

/// Where recorded input may come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputPolicy {
    /// Normal app: record from the configured input device.
    #[default]
    Device,
    /// `--self-test`: input is injected with `Engine::render_offline_with_input`;
    /// no real input device is ever opened or required.
    InjectedOnly,
}

#[derive(Debug, Default)]
pub struct RecState {
    pub recording: bool,
    pub policy: InputPolicy,
    /// `Controller::auto_armed` as the engine last heard it.
    pub auto_armed: Option<TrackId>,
    /// Overrides `recording_dir()` (self-test scratch directory).
    pub dir_override: Option<PathBuf>,
    /// The "In" popup, while open: its entries (label, source).
    pub input_menu: Option<Vec<(String, InputChoice)>>,
    /// Hint row under "None" when no device inputs can be listed.
    pub input_hint: String,
    /// Live takes drawn on the timeline (rebuilt every frame while recording).
    pub live_vis: Vec<ClipVis>,
    /// Label of the last finished pass (self-test reads it).
    pub last_pass: Option<String>,
    /// The engine is recording audio takes in this pass (MIDI-only passes don't).
    pub audio: bool,
    /// The record options (src/count_in.rs) are open.
    pub options: bool,
    /// Counting in: the frame the recording starts at, while the playhead is still before it.
    pub count_in: Option<i64>,
    /// The pass's punch-in frame after a count-in: what was recorded before it is dropped.
    pub punch: Option<i64>,
    /// The loop (frames) that was on when the pass started, while it stays unchanged: each
    /// time round it makes one take (src/takes.rs).
    pub rec_loop: Option<(i64, i64)>,
    /// The engine's write-error count when the pass started (it counts across passes).
    pub write_errors_at_start: u64,
    /// Takes of the last stopped pass that the engine cut short (file size limit or a
    /// write error): they keep what was written, and the status line says so.
    pub cut_short: u64,
    /// Stopped passes whose takes are still loading on a worker thread: they join the project
    /// (and make it unsaved) only when `JobResult::Recorded` arrives.
    pub loading_takes: usize,
}

/// The longest closing the project waits for a stopped pass's takes to load.
const TAKE_LANDING_LIMIT: std::time::Duration = std::time::Duration::from_secs(30);

/// Status suffix for takes the engine had to cut short; empty when there are none.
pub fn cut_short_note(n: u64) -> String {
    match n {
        0 => String::new(),
        1 => "; 1 take was cut short (file size limit or a disk error), kept up to that point".into(),
        n => format!("; {n} takes were cut short (file size limit or a disk error), kept up to that point"),
    }
}

/// Rows of the "In" selector: "None", then "Input k (Mono)" per device input
/// channel, then "Input k/k+1 (Stereo)" pairs when the device has ≥ 2 inputs.
/// An entry of the "In" popup: a device input (None = "None"), or an extra output of an
/// instrument plugin (spec 033).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputChoice {
    Device(Option<InputSource>),
    Plugin(PluginInput),
}

pub fn input_choices(dev: Option<&AudioDeviceInfo>) -> Vec<(String, InputChoice)> {
    let mut v = vec![("None".to_string(), InputChoice::Device(None))];
    if let Some(d) = dev {
        let n = d.input_channels.min(u16::MAX as u32) as u16;
        for c in 0..n {
            let src = Some(InputSource { channel: c, stereo: false });
            v.push((input_label(src), InputChoice::Device(src)));
        }
        for c in (0..n.saturating_sub(1)).step_by(2) {
            let src = Some(InputSource { channel: c, stereo: true });
            v.push((input_label(src), InputChoice::Device(src)));
        }
    }
    v
}

/// Inspector "In" field text.
pub fn input_label(src: Option<InputSource>) -> String {
    match src {
        None => "Select audio input".into(),
        Some(InputSource { channel, stereo: false }) => format!("Input {} (Mono)", channel as u32 + 1),
        Some(InputSource { channel, stereo: true }) => format!("Input {}/{} (Stereo)", channel as u32 + 1, channel as u32 + 2),
    }
}

/// SCREENSHOT-ONLY fake device listing, used exclusively by `--state
/// reference-input-menu` and `--state reference-settings-audio` so those
/// captures are deterministic. Never configured on the engine.
pub fn screenshot_fake_devices() -> Vec<AudioDeviceInfo> {
    vec![
        AudioDeviceInfo {
            id: "fake:speakers".into(),
            name: "Built-in Speakers".into(),
            input_channels: 0,
            output_channels: 2,
            sample_rates: vec![44_100.0, 48_000.0],
            is_default_input: false,
            is_default_output: true,
        },
        AudioDeviceInfo {
            id: "fake:microphone".into(),
            name: "Built-in Microphone".into(),
            input_channels: 1,
            output_channels: 0,
            sample_rates: vec![44_100.0, 48_000.0],
            is_default_input: true,
            is_default_output: false,
        },
    ]
}

/// Popup geometry (window points): rows 21 pt, 3 pt padding, hint rows 30 pt.
pub const IN_ROW: f32 = 21.0;
pub const IN_HINT_ROW: f32 = 30.0;
pub const IN_PAD: f32 = 3.0;

/// What a recording pass leaves behind for its takes, which load on a worker thread.
#[derive(Debug, Clone, Copy, Default)]
pub struct PassEnd {
    /// Where the recording started, after a count-in.
    pub punch: Option<i64>,
    /// The loop that was on for the whole pass (its passes become takes).
    pub rec_loop: Option<(i64, i64)>,
    /// The bars it recorded over, when the Smart Fill box started it.
    pub lane: Option<LanePass>,
}

impl Controller {
    // ---------------------------------------------------------------- devices

    /// Device listing: the SCREENSHOT fake list in `--state` captures, else the engine's.
    pub fn device_list(&self) -> Result<Vec<AudioDeviceInfo>, String> {
        if self.settings.fake_devices {
            return Ok(screenshot_fake_devices());
        }
        self.engine.list_devices().map_err(|e| e.message.clone())
    }

    /// The input device the "In" selector lists channels for: the one chosen in
    /// Settings › Audio (preference), else the one the engine reports open.
    /// No fallback to the system default: an input is only ever opened after the
    /// user picks it deliberately (macOS microphone prompt).
    pub fn current_input_device(&self) -> Result<Option<AudioDeviceInfo>, String> {
        let devs = self.device_list()?;
        if let Some(id) = &self.settings.prefs.audio.input
            && let Some(d) = devs.iter().find(|d| &d.id == id)
        {
            return Ok(Some(d.clone()));
        }
        if !self.settings.fake_devices
            && let Some(name) = self.engine.device_status().input_name
        {
            return Ok(devs.into_iter().find(|d| d.name == name && d.input_channels > 0));
        }
        Ok(None)
    }

    // ---------------------------------------------------------------- arm / monitor / input

    fn audio_track(&self, id: TrackId) -> Option<&dstudio_core::Track> {
        self.project().track(id).filter(|t| t.kind == TrackKind::Audio)
    }

    /// R button: `SetTrackArm` (one undo step). An armed instrument track also plays
    /// the MIDI keyboard and records it.
    /// While a MIDI pass records, instrument tracks keep their arm state: the pass
    /// records on the tracks armed when it started, which are the ones hearing the keyboard.
    pub fn toggle_arm(&mut self, id: TrackId) {
        let Some((kind, arm)) = self.project().track(id).filter(|t| !t.is_master()).map(|t| (t.kind, t.arm)) else { return };
        if self.midi_in.pass.is_some() && kind == TrackKind::Instrument {
            self.set_status("Stop recording to arm or disarm instrument tracks", 4);
            return;
        }
        self.execute(Command::SetTrackArm { track: id, arm: !arm });
        if !arm {
            self.assistant.highlights.retain(|h| !h.target.ends_with(":arm"));
        }
    }

    /// The track that is armed because it is selected: an audio or instrument track, while no
    /// track is armed by its R button. A pass keeps the one it started with.
    pub fn auto_armed(&self) -> Option<TrackId> {
        if self.rec.recording {
            return self.rec.auto_armed;
        }
        let p = self.project();
        let t = p.track(self.selected_track?).filter(|t| matches!(t.kind, TrackKind::Audio | TrackKind::Instrument))?;
        (!p.tracks.iter().any(|t| t.arm)).then_some(t.id)
    }

    /// Armed by its R button or by being selected.
    pub fn is_armed(&self, t: &dstudio_core::Track) -> bool {
        t.arm || self.auto_armed() == Some(t.id)
    }

    /// The engine learns of a track armed by selection with the session: publish it again when
    /// the selection arms another one.
    pub(crate) fn auto_arm_tick(&mut self) {
        if self.auto_armed() != self.rec.auto_armed {
            self.publish();
            self.ui_dirty = true;
        }
    }

    /// I button: `SetTrackMonitor`. On an instrument track: plays the MIDI keyboard
    /// without arming it.
    pub fn toggle_monitor(&mut self, id: TrackId) {
        if let Some(monitor) = self.project().track(id).filter(|t| !t.is_master()).map(|t| !t.monitor) {
            self.execute(Command::SetTrackMonitor { track: id, monitor });
        }
    }

    pub fn set_track_input(&mut self, id: TrackId, input: Option<InputSource>) {
        let Some(t) = self.audio_track(id) else { return };
        if t.input != input || (input.is_none() && t.plugin_input.is_some()) {
            // "None" also stops a plugin output; picking a device input replaces one (spec 033).
            if t.plugin_input.is_some() {
                let commands = vec![Command::SetTrackPluginInput { track: id, input: None }, Command::SetTrackInput { track: id, input }];
                self.execute(Command::Batch { label: "Input Change".into(), commands });
            } else {
                self.execute(Command::SetTrackInput { track: id, input });
            }
            if input.is_some() {
                self.assistant.highlights.retain(|h| h.target != "inspector.input" && h.target != "header.settings");
            }
        }
    }

    /// Open the inspector "In" popup for the selected audio track.
    pub fn open_input_menu(&mut self) {
        let Some(t) = self.selected_track.and_then(|t| self.audio_track(t)).map(|t| t.id) else { return };
        let (dev, hint) = match self.current_input_device() {
            Ok(Some(d)) => (Some(d), String::new()),
            Ok(None) => (None, "No input device. Open Settings › Audio…".to_string()),
            Err(e) => (None, format!("Inputs unavailable: {e}")),
        };
        let mut items = input_choices(dev.as_ref());
        items.extend(self.plugin_input_choices(t).into_iter().map(|(label, i)| (label, InputChoice::Plugin(i))));
        self.rec.input_menu = Some(items);
        self.rec.input_hint = hint;
        self.ui_dirty = true;
    }

    pub fn input_menu_close(&mut self) {
        self.rec.input_menu = None;
        self.ui_dirty = true;
    }

    pub fn input_menu_pick(&mut self, i: usize) {
        let Some(items) = self.rec.input_menu.take() else { return };
        let has_hint = !self.rec.input_hint.is_empty();
        // When a hint row is shown right after "None" (index 1), clicking it opens Settings › Audio.
        if has_hint && i == 1 {
            self.open_settings();
            return;
        }
        let item_idx = if has_hint && i > 1 { i - 1 } else { i };
        match (items.get(item_idx), self.selected_track) {
            (Some((_, InputChoice::Device(src))), Some(t)) => self.set_track_input(t, *src),
            (Some((_, InputChoice::Plugin(i))), Some(t)) => self.set_track_plugin_input(t, Some(*i)),
            _ => {}
        }
        self.ui_dirty = true;
    }

    // ---------------------------------------------------------------- record transport

    /// Armed audio tracks that have an input (the ones a recording captures).
    pub fn armed_with_input(&self) -> Vec<TrackId> {
        self.project().tracks.iter().filter(|t| t.kind == TrackKind::Audio && self.is_armed(t) && t.input.is_some()).map(|t| t.id).collect()
    }

    /// Takes go to `<project>/media/` once saved, else to "Unsaved recordings" in the app's data
    /// folder (not the system temp folder, which a restart may empty: crash recovery needs them).
    pub fn recording_dir(&self) -> PathBuf {
        if let Some(d) = &self.rec.dir_override {
            return d.clone();
        }
        match &self.project_dir {
            Some(p) => p.join("media"),
            None => self.unsaved_root.join("Unsaved recordings"),
        }
    }

    /// Guide the user when they press Record with nothing ready to capture: point directly at
    /// a track's `R` arm button, the inspector's `In` selector, or Settings › Audio.
    fn guide_record_setup(&mut self) {
        use crate::assistant::panel::Highlight;
        let until = std::time::Instant::now() + std::time::Duration::from_secs(8);
        let armed_audio = self.project().tracks.iter().find(|t| t.kind == TrackKind::Audio && self.is_armed(t)).map(|t| t.id);
        if let Some(track_id) = armed_audio {
            // An audio track is already armed, so only its input is missing.
            let has_device = matches!(self.current_input_device(), Ok(Some(_)));
            if !has_device {
                self.assistant.highlights = vec![Highlight {
                    target: "header.settings".into(),
                    note: "Open Settings › Audio to choose a microphone or audio interface, then pick an input under In.".into(),
                    until,
                }];
                self.set_status("Nothing to record: choose an input device in Settings › Audio, then pick an input under In", 7);
            } else {
                self.select_track(track_id);
                if !self.device_panel_shown() {
                    self.set_bottom_tab(crate::controller::BottomTab::Devices);
                }
                self.assistant.highlights = vec![Highlight {
                    target: "inspector.input".into(),
                    note: "Choose an input channel here for your armed audio track, then press Record.".into(),
                    until,
                }];
                self.set_status("Nothing to record: choose an input channel under In for your armed audio track", 7);
            }
            self.ui_dirty = true;
            return;
        }
        match self.project().tracks.iter().find(|t| matches!(t.kind, TrackKind::Audio | TrackKind::Instrument)) {
            Some(t) => {
                self.assistant.highlights = vec![Highlight {
                    target: format!("track:{}:arm", t.id.0),
                    note: "Select this track, or click its R button to arm it, then press Record.".into(),
                    until,
                }];
                self.set_status("Nothing to record: select an audio or instrument track, or click R on its header to arm it", 7);
            }
            None => self.set_status("Nothing to record: add an audio or instrument track", 7),
        }
        self.ui_dirty = true;
    }

    /// Header record button / `R` (transport.record).
    pub fn record_toggle(&mut self) {
        if self.rec.recording {
            self.stop_recording();
        } else if !self.arm_selected_tracks() {
            self.start_recording();
        }
    }

    /// With several tracks selected and none armed, the first Record arms them and the next one
    /// records. One selected track is armed already ([Controller::auto_armed]).
    fn arm_selected_tracks(&mut self) -> bool {
        let p = self.project();
        let records = |id: &TrackId| p.track(*id).is_some_and(|t| matches!(t.kind, TrackKind::Audio | TrackKind::Instrument));
        let tracks: Vec<TrackId> = self.selected_tracks().into_iter().filter(records).collect();
        if tracks.len() < 2 || p.tracks.iter().any(|t| t.arm) {
            return false;
        }
        let n = tracks.len();
        let commands = tracks.into_iter().map(|track| Command::SetTrackArm { track, arm: true }).collect();
        self.execute(Command::Batch { label: "Arm Tracks".into(), commands });
        self.set_status(format!("{n} tracks armed. Record again to start"), 4);
        true
    }

    /// Starts a pass: audio takes on armed audio tracks with an input, MIDI on armed
    /// instrument tracks. When audio can't be recorded but MIDI can, records MIDI only.
    pub fn start_recording(&mut self) {
        self.auto_arm_tick();
        let audio = !self.armed_with_input().is_empty();
        let midi = !self.armed_midi().is_empty();
        if !audio && !midi {
            self.guide_record_setup();
            return;
        }
        match self.rec.policy {
            InputPolicy::Device if !self.engine.device_running() => {
                self.set_status("Can't record: no audio device (offline mode)", 5);
                return;
            }
            InputPolicy::InjectedOnly if self.engine.device_running() => {
                self.set_status("Can't record: injected-input recording needs the offline engine (--no-audio)", 5);
                return;
            }
            _ => {}
        }
        let mut audio_err = None;
        if audio && self.rec.policy == InputPolicy::Device && self.engine.device_status().input_name.is_none() {
            let why = self.engine.input_error().map(|e| format!(" ({e})")).unwrap_or_default();
            audio_err = Some(format!("no audio input device{why}. Choose one in Settings › Audio"));
        }
        // Count-in: back up the playhead and click until the recording point.
        self.rec.punch = self.count_in_begin();
        let mut audio_started = false;
        if audio && audio_err.is_none() {
            let dir = self.recording_dir();
            if let Err(e) = std::fs::create_dir_all(&dir) {
                audio_err = Some(format!("{}: {e}", dir.display()));
            } else {
                match self.engine.start_recording(&dir) {
                    Ok(()) => {
                        audio_started = true;
                        self.rec.write_errors_at_start = self.engine.recording_stats().write_errors;
                        self.autosave_mark_recording(&dir);
                    }
                    Err(e) => audio_err = Some(format!("recording failed: {e}")),
                }
            }
        }
        if let Some(e) = &audio_err
            && !midi
        {
            self.count_in_cancel();
            self.set_status(format!("Can't record: {e}"), 6);
            self.ui_dirty = true;
            return;
        }
        if midi {
            // The engine starts the transport for audio takes; a MIDI-only pass starts it here.
            if !audio_started && let Err(e) = self.engine.play() {
                self.count_in_cancel();
                self.set_status(format!("Can't record: {e}"), 6);
                return;
            }
            self.midi_pass_start();
        }
        self.rec.recording = true;
        self.rec.audio = audio_started;
        self.rec.rec_loop = self.loop_frames();
        match audio_err {
            Some(e) => self.set_status(format!("Recording MIDI only: {e}"), 6),
            None if self.rec.count_in.is_some() => self.set_status("Counting in…", 2),
            None => self.set_status("Recording…", 2),
        }
        self.ui_dirty = true;
    }

    pub fn stop_recording(&mut self) {
        self.rec.recording = false;
        let punch = self.rec.punch;
        self.takes_tick();
        let rec_loop = self.rec.rec_loop.take();
        self.count_in_cancel();
        self.rec.live_vis.clear();
        self.ui_dirty = true;
        let midi = self.midi_pass_finish();
        self.rec.punch = None;
        let lane = self.smart_pass_end();
        let end = PassEnd { punch, rec_loop, lane };
        if !std::mem::take(&mut self.rec.audio) {
            self.finish_midi_only(midi, &[], lane);
            return;
        }
        let takes = match self.engine.stop_recording() {
            Ok(t) => {
                self.rec.cut_short = self.engine.recording_stats().write_errors.saturating_sub(self.rec.write_errors_at_start);
                t
            }
            Err(e) => {
                self.set_status(format!("Stopping the recording failed: {e}"), 6);
                if !midi.is_empty() {
                    self.finish_midi_only(midi, &[format!("audio takes lost ({e})")], lane);
                }
                return;
            }
        };
        if takes.is_empty() {
            if midi.is_empty() {
                self.set_status("Recording stopped: no takes", 3);
                self.smart_missed(lane);
            } else {
                self.finish_midi_only(midi, &[], lane);
            }
            return;
        }
        if lane.is_some() {
            self.smart_close();
        }
        // Decode + analyse on a worker thread, as imports do; the "Record" batch is
        // executed when the engine assets exist (JobResult::Recorded).
        let engine = self.engine.clone();
        let tx = self.jobs_tx.clone();
        let epoch = self.doc_epoch;
        self.pending_jobs += 1;
        self.rec.loading_takes += 1;
        std::thread::Builder::new()
            .name("recorded-takes".into())
            .spawn(move || {
                let takes = takes
                    .into_iter()
                    .map(|t| {
                        let r = load_and_analyse(&engine, &t.path);
                        (t, r)
                    })
                    .collect();
                let _ = tx.send(JobResult::Recorded { doc_epoch: epoch, takes, midi, end });
            })
            .expect("spawn take loader");
        self.set_status("Loading recording…", 30);
    }

    /// A pass is recording, or a stopped pass's takes are still loading: they are not in the
    /// project yet, so closing it now would lose them.
    pub fn takes_in_flight(&self) -> bool {
        self.rec.recording || self.rec.loading_takes > 0
    }

    /// Before the project closes (quit, the close button, Open, New, a Live set import): stop a
    /// recording pass and wait for its takes to join the project, so that the unsaved-changes
    /// prompt covers them and Save keeps them. Gives up after `TAKE_LANDING_LIMIT`.
    pub fn land_takes(&mut self) {
        if self.rec.recording {
            self.stop_return();
        }
        let until = std::time::Instant::now() + TAKE_LANDING_LIMIT;
        while self.rec.loading_takes > 0 && std::time::Instant::now() < until {
            self.poll_jobs();
            if self.rec.loading_takes > 0 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }

    /// Whether closing the project now would throw work away: unsaved changes, or takes that
    /// have not joined the project yet.
    pub fn has_unsaved_work(&mut self) -> bool {
        self.land_takes();
        self.doc.is_dirty() || self.takes_in_flight()
    }

    /// A pass without usable audio takes: its MIDI clips are the "Record" step.
    /// `skipped` names audio takes that were lost, so the status still reports them.
    fn finish_midi_only(&mut self, midi: Vec<Recorded>, skipped: &[String], lane: Option<LanePass>) {
        let midi = midi_record::land(self.project(), midi, self.settings.prefs.midi_record);
        let skipped = if skipped.is_empty() { String::new() } else { format!("; skipped: {}", skipped.join("; ")) };
        if midi.is_empty() {
            let secs = if skipped.is_empty() { 3 } else { 6 };
            self.set_status(format!("Recording stopped: nothing was played{skipped}"), secs);
            self.smart_missed(lane);
            return;
        }
        let n = midi.len();
        let folders = self.midi_folders(&midi);
        if self.execute(Command::Batch { label: "Record".into(), commands: midi }) {
            self.open_midi_folders(&folders);
            self.rec.last_pass = Some("Record".into());
            let secs = if skipped.is_empty() { 3 } else { 6 };
            self.set_status(format!("Recorded {n} MIDI clip{}{skipped}", if n == 1 { "" } else { "s" }), secs);
            self.smart_landed(lane);
        }
    }

    /// Where a recording's commands make takes: the track and the start of each such clip.
    fn midi_folders(&self, commands: &[Command]) -> Vec<(TrackId, Ticks)> {
        let p = self.project();
        let at = |c: &Command| match c {
            Command::AddMidiClip { track, clip } if clip.takes.is_some() => Some((*track, clip.start)),
            Command::SetMidiTakes { clip, .. } => Some((self.clip_track(*clip)?, p.midi_clip(*clip)?.start)),
            _ => None,
        };
        commands.iter().filter_map(at).collect()
    }

    /// Opens the take lanes of the clips that `midi_folders` found.
    fn open_midi_folders(&mut self, folders: &[(TrackId, Ticks)]) {
        let p = self.project();
        let clip = |&(track, start): &(TrackId, Ticks)| p.track(track)?.midi_clips.iter().find(|c| c.start == start && c.takes.is_some());
        let open: Vec<ClipId> = folders.iter().filter_map(clip).map(|c| c.id).collect();
        self.takes.open.extend(open);
    }

    /// Worker finished loading the takes of one pass: ONE undoable `Batch` "Record"
    /// (audio takes, then the pass's MIDI clips).
    pub(crate) fn finish_recorded(
        &mut self,
        doc_epoch: u64,
        takes: Vec<(RecordedTake, Result<(AssetInfo, Pyramid), String>)>,
        midi: Vec<Recorded>,
        PassEnd { punch, rec_loop, lane }: PassEnd,
    ) {
        self.rec.loading_takes = self.rec.loading_takes.saturating_sub(1);
        if doc_epoch != self.doc_epoch {
            for (_, r) in takes {
                if let Ok((info, _)) = r {
                    let _ = self.engine.release_asset(info.asset_id);
                }
            }
            return;
        }
        let mut next = self.project().next_id;
        let mut alloc = || {
            let id = next;
            next += 1;
            id
        };
        let mut cmds = Vec::new();
        let mut loaded = Vec::new();
        let mut errors = Vec::new();
        let mut passes = 0usize; // the most loop passes one take made
        let mut folders = Vec::new();
        for (take, res) in takes {
            let (info, pyr) = match res {
                Ok(v) => v,
                Err(e) => {
                    errors.push(e);
                    continue;
                }
            };
            let track = TrackId(take.track_id);
            let Some(name) = self.audio_track(track).map(|t| t.name.clone()) else {
                let _ = self.engine.release_asset(info.asset_id);
                errors.push(format!("track {} is gone", take.track_id));
                continue;
            };
            let rate = if take.sample_rate > 0.0 { take.sample_rate } else { info.source_sample_rate };
            let frames =
                if take.frames > 0 { take.frames } else { (info.frames as f64 * info.source_sample_rate / self.rate).round() as u64 };
            if frames == 0 {
                let _ = self.engine.release_asset(info.asset_id);
                continue;
            }
            // Latency compensation can put the first sample before 0, and a count-in records
            // before the punch-in point: trim those off.
            let first = crate::count_in::first_kept_frame(take.start_frame, punch);
            let skip = ((first - take.start_frame) as f64 * rate / self.rate).round().max(0.0) as u64;
            // A pass over marked bars ends with them.
            let until = lane.map_or(i64::MAX, |l| if l.looping { i64::MAX } else { l.frames.1 });
            let used = ((until.saturating_sub(take.start_frame)) as f64 * rate / self.rate).round().clamp(0.0, frames as f64) as u64;
            if skip >= used {
                let _ = self.engine.release_asset(info.asset_id);
                continue;
            }
            let asset_id = AssetId(alloc());
            let asset = Asset {
                id: asset_id,
                relative_path: None,
                absolute_path: std::fs::canonicalize(&take.path).unwrap_or_else(|_| take.path.clone()).to_string_lossy().into_owned(),
                sample_rate: rate,
                channels: take.channels.max(1),
                frames,
            };
            // The takes of a loop are called by their numbers, so their clip keeps the track's name.
            let recorded = recording_name("Audio");
            let clip_at = |id: u64, at: i64, offset: u64, length: u64, takes: Vec<i64>| Clip {
                id: ClipId(id),
                asset: asset_id,
                name: if takes.is_empty() { recorded.clone() } else { name.clone() },
                start: self.project().frames_to_ticks(at, self.rate),
                source_offset: offset,
                source_length: length,
                gain: 1.0,
                warp: Default::default(),
                disabled: false,
                clip_loop: None,
                fades: Default::default(),
                takes,
                comp: Vec::new(),
            };
            // Timeline frames <-> the take's own frames.
            let to_asset = |tl: i64| (tl as f64 * rate / self.rate).round().max(0.0) as u64;
            let kept = ((used - skip) as f64 * self.rate / rate).round() as i64;
            let mut clips = Vec::new();
            // Round the loop: one clip over the loop playing the last complete pass, with every
            // pass as a take (and the part before the loop, if any, as a clip of its own).
            if let Some(cut) = rec_loop.and_then(|l| crate::takes::loop_cut(first, kept, l)) {
                if cut.lead > 0 {
                    clips.push(clip_at(alloc(), first, skip, to_asset(cut.lead), Vec::new()));
                }
                let len = to_asset(cut.len);
                let starts: Vec<u64> = cut.passes.iter().map(|&o| skip + to_asset(o)).filter(|&o| o + len <= used).collect();
                if let Some(&last) = starts.last() {
                    let takes = if starts.len() > 1 { starts.iter().map(|&o| o as i64 - last as i64).collect() } else { Vec::new() };
                    passes = passes.max(starts.len());
                    clips.push(clip_at(alloc(), cut.start, last, len, takes));
                } else {
                    clips.clear(); // no whole pass after rounding: keep the take linear
                }
            }
            if clips.is_empty() {
                clips.push(clip_at(alloc(), first, skip, used - skip, Vec::new()));
            }
            folders.extend(clips.iter().filter(|c| c.takes.len() > 1).map(|c| c.id));
            cmds.push(Command::AddAsset { asset });
            cmds.extend(clips.into_iter().map(|clip| Command::AddClip { track, clip }));
            loaded.push((asset_id, info.asset_id, pyr));
        }
        if cmds.is_empty() {
            if midi.is_empty() {
                let cut = cut_short_note(std::mem::take(&mut self.rec.cut_short));
                self.set_status(
                    format!(
                        "Recording produced no usable takes{}{}",
                        if errors.is_empty() { String::new() } else { format!(": {}", errors.join("; ")) },
                        cut
                    ),
                    6,
                );
            } else {
                self.finish_midi_only(midi, &errors, lane);
            }
            return;
        }
        // MIDI clips last: they take their ids when the batch runs, after the takes' ids.
        // A MIDI clip whose track was deleted while the takes loaded is dropped, so it
        // can't fail the batch and lose the audio takes with it.
        let midi = midi_record::land(self.project(), midi, self.settings.prefs.midi_record);
        let midi_clips = midi.len();
        let midi_takes = self.midi_folders(&midi);
        cmds.extend(midi);
        for (asset_id, ea, pyr) in &loaded {
            self.peaks.insert(*ea, pyr.clone());
            self.asset_map.insert(*asset_id, *ea);
        }
        if self.execute(Command::Batch { label: "Record".into(), commands: cmds }) {
            self.rec.last_pass = Some("Record".into());
            self.smart_landed(lane);
            self.takes.open.extend(folders);
            self.open_midi_folders(&midi_takes);
            let mut extra = if midi_clips > 0 { format!(" and {midi_clips} MIDI clip(s)") } else { String::new() };
            if passes > 1 {
                extra += &format!(", {passes} loop takes");
            }
            let cut = std::mem::take(&mut self.rec.cut_short);
            extra += &cut_short_note(cut);
            if errors.is_empty() && cut == 0 {
                self.set_status(format!("Recorded {} take(s){extra}", loaded.len()), 3);
            } else if errors.is_empty() {
                self.set_status(format!("Recorded {} take(s){extra}", loaded.len()), 8);
            } else {
                self.set_status(format!("Recorded {} take(s){extra}; skipped: {}", loaded.len(), errors.join("; ")), 6);
            }
        } else {
            for (asset_id, ea, _) in loaded {
                self.asset_map.remove(&asset_id);
                let _ = self.engine.release_asset(ea);
            }
        }
    }

    // ---------------------------------------------------------------- live clip

    /// Growing clips of the takes in progress (from `recording_state()` and
    /// `recording_peaks()`), plus follow-playhead while recording.
    pub fn rebuild_live(&mut self) {
        self.rec.live_vis.clear();
        if !self.rec.recording {
            return;
        }
        let st = self.engine.recording_state();
        let p = self.doc.project();
        // Frames per beat at the playhead (for the peak resolution; positions use the tempo map).
        let fpb = self.rate * 60.0 / self.bpm_now();
        // About one peak pair per logical point at the current zoom; the engine works in
        // multiples of 64 frames, so round to that and scale the pair width to match.
        let frames_per_pt = fpb / self.view.px_per_beat;
        let fpp = ((frames_per_pt / 64.0).round().max(1.0) * 64.0) as u32;
        for (k, t) in st.takes.iter().enumerate() {
            let Some(ti) = p.track_index(TrackId(t.track_id)) else { continue };
            let start_beats = p.frames_to_ticks(t.start_frame, self.rate) as f64 / PPQ as f64;
            let len_beats = if p.has_tempo_changes() {
                (p.frames_to_ticks(t.start_frame + t.frames as i64, self.rate) as f64 / PPQ as f64) - start_beats
            } else {
                t.frames as f64 / fpb
            };
            let max_pairs = ((t.frames as f64 / fpp as f64).ceil() as usize + 1).min(MAX_LIVE_PEAKS);
            // recording_peaks() serves the newest take of a track (a seek starts a new take).
            let newest = !st.takes[k + 1..].iter().any(|n| n.track_id == t.track_id);
            let peaks = if newest { self.engine.recording_peaks(t.track_id, fpp, max_pairs) } else { Vec::new() };
            let step = (fpp as f64 / frames_per_pt) as f32;
            let beats = |frames: i64| p.frames_to_ticks(frames, self.rate) as f64 / PPQ as f64;
            // Round the loop: the last whole pass in the track's colour, and this one over it.
            let around = self.rec.rec_loop.and_then(|l| Some((l, crate::takes::loop_cut(t.start_frame, t.frames as i64, l)?)));
            if let Some(((ls, le), cut)) = around {
                let part = |from: i64, frames: i64| {
                    let at = (from / fpp as i64) as usize;
                    peaks.iter().skip(at).take((frames / fpp as i64) as usize + 1).copied().collect::<Vec<_>>()
                };
                let track = &p.tracks[ti];
                if cut.lead > 0 {
                    let (from, to) = (start_beats, beats(cut.start));
                    self.rec.live_vis.push(live(ti, from, to - from, track_color(track.color), "Recording", part(0, cut.lead), step));
                }
                let last = cut.passes[cut.passes.len() - 1];
                // Where this pass came round, in frames of the recording.
                let round = last + cut.len;
                let now = t.frames as i64 - round;
                let (from, again) = (beats(cut.start), beats(ls));
                let len = beats(ls + now) - again;
                // The name is on whichever of the two has room for it, not on both.
                let name = crate::takes::take_name(cut.passes.len() - 1);
                let names = if len * self.view.px_per_beat < NAME_W { (&name[..], "") } else { ("", &name[..]) };
                self.rec.live_vis.push(live(ti, from, beats(le) - from, track_color(track.color), names.0, part(last, cut.len), step));
                self.rec.live_vis.push(live(ti, again, len, RECORD_RED, names.1, part(round, now), step));
                continue;
            }
            self.rec.live_vis.push(live(ti, start_beats, len_beats.max(0.0), RECORD_RED, "Recording", peaks, step));
        }
        self.rebuild_live_midi();
        // Follow the playhead: page forward when it nears the right edge.
        let ph = self.playhead_ticks() as f64 / PPQ as f64;
        let x = self.view.x_of(ph);
        let w = self.lanes_size.0;
        if x > w * 0.92 || x < 0.0 {
            self.view.start_beats = (ph - (w as f64 * 0.1) / self.view.px_per_beat).max(0.0);
        }
    }

    /// The growing "Recording" clip of each armed instrument track, with the notes so far.
    fn rebuild_live_midi(&mut self) {
        let Some(pass) = &self.midi_in.pass else { return };
        let now = self.audible_frames();
        let bounds = self.midi_pass_bounds(pass, now);
        let notes = midi_record::pair_notes(&pass.events, &bounds);
        let p = self.doc.project();
        let bar = p.ticks_per_bar().max(1);
        let ticks = |f: i64| p.frames_to_ticks(f.max(0), self.rate);
        // A clip from one tick to another with those of the notes that `of` takes.
        let clip = |from: Ticks, to: Ticks, color: [f32; 3], name: &str, of: &dyn Fn(&FrameNote) -> bool| {
            let len = (to - from).max(1);
            let rel: Vec<(Note, bool)> = notes
                .iter()
                .filter(|n| of(n))
                .map(|n| {
                    let (start, length) = (ticks(n.start) - from, (ticks(n.end) - ticks(n.start)).max(1));
                    (Note { id: 0, pitch: n.pitch, start, length, velocity: n.velocity, muted: false }, false)
                })
                .collect();
            let midi = Some(crate::controller::mini_notes(&rel, 0, len));
            ClipVis { midi, live: None, ..live(0, from as f64 / PPQ as f64, len as f64 / PPQ as f64, color, name, Vec::new(), 1.0) }
        };
        let mut from = ticks(bounds.start);
        let mut to = ticks(now).max(from);
        if let Some((ls, le)) = bounds.wrapped_loop {
            from = from.min(ticks(ls));
            to = to.max(ticks(le));
        }
        from = from.div_euclid(bar) * bar;
        for &t in &pass.tracks {
            let Some(ti) = p.track_index(t) else { continue };
            let track = &p.tracks[ti];
            let own = track_color(track.color);
            let rack = track.instrument_plugin.as_ref().is_some_and(is_drum_rack);
            let takes = self.settings.prefs.midi_record == RecordMode::Replace && !rack;
            let vis = match bounds.wrapped_loop.filter(|_| takes && bounds.round > 0) {
                // Round the loop as an audio take: the last whole round in the track's colour, and
                // this one over it.
                Some((ls, le)) => {
                    let (start, end) = (ticks(ls), ticks(le));
                    let name = crate::takes::take_name(bounds.round as usize - 1);
                    let here = ticks(now).clamp(start, end);
                    let narrow = (here - start) as f64 / PPQ as f64 * self.view.px_per_beat < NAME_W;
                    let names = if narrow { (&name[..], "") } else { ("", &name[..]) };
                    let mut vis = Vec::new();
                    if from < start {
                        vis.push(clip(from, start, own, "Recording", &|n| n.start < ls));
                    }
                    vis.push(clip(start, end, own, names.0, &|n| n.start >= ls && n.round + 1 == bounds.round));
                    vis.push(clip(start, here, RECORD_RED, names.1, &|n| n.start >= ls && n.round == bounds.round));
                    vis
                }
                None => vec![clip(from, to, RECORD_RED, "Recording", &|_| true)],
            };
            self.rec.live_vis.extend(vis.into_iter().map(|c| ClipVis { track_index: ti, ..c }));
        }
    }

    pub(crate) fn push_recording(&self, s: &Studio) {
        s.set_recording(self.rec.recording);
        s.set_record_ready(!self.armed_with_input().is_empty() || !self.armed_midi().is_empty());
        let sel = self.selected_track.and_then(|t| self.project().track(t));
        s.set_sel_arm(sel.is_some_and(|t| t.arm));
        s.set_sel_auto_arm(self.selected_track.is_some() && self.auto_armed() == self.selected_track);
        s.set_sel_monitor(sel.is_some_and(|t| t.monitor));
        let plugin_in = sel.and_then(|t| t.plugin_input);
        let text = match plugin_in {
            Some(i) => self.plugin_input_label(i),
            None => input_label(sel.and_then(|t| t.input)),
        };
        s.set_sel_input_text(text.into());
        match &self.rec.input_menu {
            Some(items) => {
                let cur = match plugin_in {
                    Some(i) => InputChoice::Plugin(i),
                    None => InputChoice::Device(sel.and_then(|t| t.input)),
                };
                let mut y = IN_PAD;
                let mut rows = Vec::new();
                for (i, (label, src)) in items.iter().enumerate() {
                    rows.push(ChoiceItem {
                        label: label.clone().into(),
                        checked: *src == cur,
                        hint: false,
                        y,
                        h: IN_ROW,
                        ..Default::default()
                    });
                    y += IN_ROW;
                    if i == 0 && !self.rec.input_hint.is_empty() {
                        rows.push(ChoiceItem {
                            label: self.rec.input_hint.clone().into(),
                            checked: false,
                            hint: true,
                            y,
                            h: IN_HINT_ROW,
                            ..Default::default()
                        });
                        y += IN_HINT_ROW;
                    }
                }
                s.set_input_menu_h(y + IN_PAD);
                // Plugin outputs ("Drums › Kick") can be longer than the device inputs.
                let longest = items.iter().map(|(l, _)| l.chars().count()).max().unwrap_or(0) as f32;
                let base = if self.rec.input_hint.is_empty() { 136.0 } else { 200.0 };
                s.set_input_menu_w((longest * 7.0 + 40.0).clamp(base, 320.0));
                sync_model(&self.input_menu_model, rows);
                s.set_input_menu_open(true);
            }
            None => s.set_input_menu_open(false),
        }
    }
}

/// One note on the default project's instrument track, sixteen beats in, as a pass delivers it.
#[cfg(test)]
pub(crate) fn recorded_note(c: &Controller) -> Vec<Recorded> {
    use dstudio_core::{MidiClip, Note, PPQ};
    let start = 16 * PPQ;
    let note = Note { id: 1, pitch: 60, start: 0, length: PPQ, velocity: 100, muted: false };
    let clip = MidiClip { notes: vec![note], ..MidiClip::empty(start, 4 * PPQ) };
    vec![Recorded { track: c.project().tracks[1].id, clip, span: (start, start + 4 * PPQ), rounds: None }]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dev(ch: u32) -> AudioDeviceInfo {
        AudioDeviceInfo {
            id: "x".into(),
            name: "X".into(),
            input_channels: ch,
            output_channels: 0,
            sample_rates: vec![],
            is_default_input: false,
            is_default_output: false,
        }
    }
    #[test]
    fn cut_short_takes_are_named_in_the_status() {
        assert_eq!(cut_short_note(0), "");
        assert!(cut_short_note(1).contains("1 take was cut short"));
        assert!(cut_short_note(3).contains("3 takes were cut short"));
    }
    /// A controller whose last recording pass has stopped and is still loading its takes: the
    /// pass brings one MIDI clip when it joins the project.
    fn pass_still_loading() -> crate::controller::Controller {
        use std::sync::Arc;
        let engine = Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = crate::controller::Controller::new(engine, dstudio_core::Project::default());
        assert!(!c.doc.is_dirty());
        c.rec.loading_takes += 1;
        c.pending_jobs += 1;
        let midi = recorded_note(&c);
        let done = crate::controller::JobResult::Recorded { doc_epoch: c.doc_epoch, takes: Vec::new(), midi, end: PassEnd::default() };
        c.jobs_tx.send(done).unwrap();
        c
    }

    #[test]
    fn closing_waits_for_the_last_take_and_then_asks() {
        let mut c = pass_still_loading();
        assert!(!c.close_request(), "the window stays open");
        assert!(c.unsaved_open, "the unsaved-changes prompt asks");
        assert_eq!(c.project().tracks[1].midi_clips.len(), 1, "the take joined the project first");
        assert!(!c.takes_in_flight());
    }

    #[test]
    fn opening_or_starting_a_project_keeps_a_loading_take() {
        let mut c = pass_still_loading();
        c.open_request(std::path::PathBuf::from("/nowhere/Other.dsproj"));
        assert!(c.unsaved_open && matches!(c.after_unsaved, Some(crate::dialogs::AfterUnsaved::Open(_))));
        assert_eq!(c.project().tracks[1].midi_clips.len(), 1, "not thrown away by the project change");
        let mut c = pass_still_loading();
        c.new_project_request();
        assert!(c.unsaved_open);
        assert_eq!(c.project().tracks[1].midi_clips.len(), 1);
    }

    #[test]
    fn choices() {
        let labels = |d: Option<&AudioDeviceInfo>| input_choices(d).into_iter().map(|(l, _)| l).collect::<Vec<_>>();
        assert_eq!(labels(None), ["None"]);
        assert_eq!(labels(Some(&dev(1))), ["None", "Input 1 (Mono)"]);
        assert_eq!(labels(Some(&dev(2))), ["None", "Input 1 (Mono)", "Input 2 (Mono)", "Input 1/2 (Stereo)"]);
        assert_eq!(labels(Some(&dev(5))).len(), 1 + 5 + 2);
        let c = input_choices(Some(&dev(4)));
        assert_eq!(c.last().unwrap().1, InputChoice::Device(Some(InputSource { channel: 2, stereo: true })));
        assert_eq!(input_label(None), "Select audio input");
    }
}
