//! Application controller: owns the `Document`, talks to the engine, and
//! translates UI gestures into `dstudio_core::Command`s.
//!
//! The UI never holds authoritative state. After every change we rebuild the
//! engine snapshot (`snapshot::build` + `engine.publish`) and push fresh view
//! models into the `Studio` Slint global. Transient gesture state (a clip being
//! dragged) lives here only until the gesture ends and becomes one Command.

use crate::assistant::panel::AssistantState;
use crate::assistant::provider::Provider;
use crate::clip_editor::pianoroll::{self, PrState};
use crate::devices_ui::synth::SynthUi;
use crate::mixer::{self, Ballistics, MASTER_METER_ID};
use crate::peaks::{L0_FRAMES, PeakStore, Pyramid};
use crate::selection::Placed;
use crate::takes::Folder;
use crate::timeline::{self, ClipVis, Hit, TrackVis, View, Zone};
pub(crate) use crate::ui_helpers::{
    CARD_ACCENT, RECORD_RED, TRACK_COLOR_GRID, db_from_fader, fader_from_db, fmt_db, fmt_pan, fmt_trim, fmt_width, gain_from_slider,
    header_meter, next_track_color, parse_db_text, parse_pan_text, slider_from_gain, slint_color, sync_model, track_color,
    track_palette_len,
};
use crate::{
    AppWindow, AutoExtra, AutoLabel, ChatEntry, ChoiceItem, ClipLabel, DeviceCard, HighlightRect, MenuItem, MixerStrip, PatternRow,
    PluginRow, RulerLabel, SeqCell, SeqNum, SeqRow, ShapeRow, StripMeter, Studio, SynthDisplay, SynthParam, TrackLevel, TrackRow, TreeRow,
    YLabel,
};
use dstudio_core::{
    Asset, AssetId, Clip, ClipId, Command, CopyKey, Document, MidiClip, Origin, PPQ, Project, Ticks, Track, TrackId, TrackKind, db_to_gain,
    gain_to_db, persist, snapshot,
};
use dstudio_engine::{AssetInfo, Engine, Meter, MetronomeConfig};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

// ------------------------------------------------------------------ background jobs

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ImportTarget {
    /// Selected track if it is an audio track, else the first audio track, else a new one.
    Selected,
    NewTrack,
    /// A new track at the end of a group (src/ask.rs).
    NewInGroup(TrackId),
    /// A track resolved from `Selected` when the import was requested (an audio
    /// track, or a new one if it has since been removed). Imports finish on worker
    /// threads in any order, so `Selected` must not be resolved at completion: an
    /// earlier import's new track would be selected by then.
    Track(TrackId),
    /// A built-in sampler's sample slot (`next_free`: the first free layer
    /// of the pad that starts at `slot`).
    DeviceSample {
        device: dstudio_core::DeviceId,
        slot: u32,
        next_free: bool,
    },
}

pub enum JobResult {
    /// A call from an AI app over MCP (src/mcp.rs), answered on the UI thread.
    /// A rating of an answer reached the feedback service, or didn't.
    Rated(Result<(), String>),
    Mcp(crate::mcp::McpCall),
    /// A file import finished. `doc_epoch` is the project it was started in: a
    /// result from a project that has since been closed is dropped.
    Imported {
        path: PathBuf,
        target: ImportTarget,
        at: Ticks,
        doc_epoch: u64,
        result: Result<Imported, String>,
    },
    /// Files imported one after the other on one track, in their order.
    ImportedRow {
        target: ImportTarget,
        at: Ticks,
        doc_epoch: u64,
        files: Vec<(PathBuf, Result<Imported, String>)>,
    },
    /// Media of an opened project reloaded into the engine.
    Reloaded {
        asset: AssetId,
        doc_epoch: u64,
        result: Result<(AssetInfo, Pyramid), String>,
    },
    /// A Relink Media search finished (`relink.rs`).
    Relinked {
        doc_epoch: u64,
        folder: PathBuf,
        found: crate::relink::Found,
    },
    /// Assistant provider reply (raw `AssistantTurn` JSON) for a request started at `started`.
    Assistant {
        started: Instant,
        mode: dstudio_core::assistant::Mode,
        result: Result<String, String>,
    },
    /// Collect All and Save copied its files, or a template was written (collect.rs).
    Collected {
        dir: PathBuf,
        doc_epoch: u64,
        result: crate::collect::Collected,
    },
    TemplateSaved {
        name: String,
        result: Result<(), String>,
    },
    /// A bug report or feedback was posted (feedback.rs).
    Feedback(Result<(), String>),
    /// The latest release was looked up (updates.rs).
    UpdateChecked(Result<Option<crate::updates::Release>, String>),
    /// A crash report from an earlier run was posted (crash.rs).
    CrashReport(Result<(), String>),
    /// Takes of one finished recording pass, loaded into the engine.
    Recorded {
        doc_epoch: u64,
        takes: Vec<(dstudio_engine::RecordedTake, Result<(AssetInfo, Pyramid), String>)>,
        midi: Vec<dstudio_core::midi_record::Recorded>,
        end: crate::recording::PassEnd,
    },
    /// Settings › Audio "Test" tone loaded into the engine.
    TestTone(Result<AssetInfo, String>),
    /// Plugin catalogue scan finished (src/devices.rs).
    PluginScan(Result<dstudio_engine::ScanReport, String>),
    /// Transients of an engine asset (warped clips, src/clip_editor/warpedit.rs).
    Onsets {
        engine_asset: u64,
        result: Result<Vec<dstudio_engine::Onset>, String>,
        tempo: Option<f64>,
    },
    /// A file clicked in Browser › Files, decoded for the preview voice (src/files.rs).
    Auditioned {
        path: PathBuf,
        result: Result<AssetInfo, String>,
    },
    /// A file dragged from Browser › Files, decoded to measure its length (src/files.rs).
    Measured {
        path: PathBuf,
        result: Result<AssetInfo, String>,
    },
    /// A Consolidate, Bounce or Export render written and loaded (src/clip_render.rs).
    ClipRendered(Box<crate::clip_render::ClipRendered>),
    /// The chords or notes heard in an audio clip (src/hear.rs).
    Heard(crate::hear::HeardClip),
    /// Voice input: the recognised text of a take (spec 024).
    Voice(Result<String, String>),
    /// Settings › Downloads: a model's download finished.
    Download(crate::downloads::Download, Result<(), String>),
    /// File › Import Ableton Live Set… read and its samples decoded (src/live/import.rs).
    LiveSet(Box<crate::live::import::LiveSetJob>),
}

/// Blocking decode + peak analysis. Runs on a worker thread.
pub fn load_and_analyse(engine: &Engine, path: &Path) -> Result<(AssetInfo, Pyramid), String> {
    let info = engine.load_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let peaks = Pyramid::of_asset(engine, &info)?;
    Ok((info, peaks))
}

/// An audio file loaded for import, with its onsets and tempo when imports are warped.
pub struct Imported {
    pub info: AssetInfo,
    pub peaks: Pyramid,
    pub analysis: Option<crate::clip_editor::warpedit::Analysis>,
}

fn load_import(engine: &Engine, path: &Path, analyse: Option<f64>) -> Result<Imported, String> {
    let (info, peaks) = load_and_analyse(engine, path)?;
    Ok(Imported { info, peaks, analysis: analyse.map(|rate| crate::clip_editor::warpedit::analyse(engine, info.asset_id, rate)) })
}

// ------------------------------------------------------------------ gestures

#[derive(Debug, Clone)]
enum Drag {
    Scrub,
    /// Arrangement loop bar in the ruler: move body or resize left/right edges.
    LoopRegion {
        zone: Zone,
        orig: (Ticks, Ticks),
        grab_beats: f64,
        cur: (Ticks, Ticks),
    },
    Move {
        clip: ClipId,
        grab_beats: f64,
        orig_track: TrackId,
        orig_start: Ticks,
        track: TrackId,
        start: Ticks,
        /// ⌥-dragged below the last track: the copies go on new tracks (selection.rs).
        new_track: bool,
    },
    TrimLeft {
        clip: ClipId,
        orig: (Ticks, u64, u64),
        cur: (Ticks, u64, u64),
    },
    TrimRight {
        clip: ClipId,
        orig: (Ticks, u64, u64),
        cur: (Ticks, u64, u64),
    },
    /// Right edge of a looping audio clip: its looped length.
    LoopRight {
        clip: ClipId,
        start: Ticks,
        orig: Ticks,
        cur: Ticks,
    },
    /// ⇧-drag on an audio clip's right edge: time-stretch it to a new length (ticks).
    Stretch {
        clip: ClipId,
        start: Ticks,
        orig: Ticks,
        cur: Ticks,
    },
    /// MIDI clip edges: (start, length) in ticks.
    MidiLeft {
        clip: ClipId,
        orig: (Ticks, Ticks),
        cur: (Ticks, Ticks),
    },
    MidiRight {
        clip: ClipId,
        orig: (Ticks, Ticks),
        cur: (Ticks, Ticks),
        /// From the top-right corner of a clip that isn't looping: turn its loop on and
        /// repeat it out to the new end.
        corner: Option<dstudio_core::midi::ClipLoop>,
    },
}

/// Bottom panel tab ("Clip" / "Devices").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BottomTab {
    Devices,
    Clip,
}

/// Internal clipboard (⌘C / ⌘X / ⌘V): one clip with its track kind.
#[derive(Debug, Clone)]
pub enum ClipboardItem {
    Audio { track: TrackId, clip: Clip },
    Midi { track: TrackId, clip: MidiClip },
}

impl ClipboardItem {
    /// The copied clip's id in the project it came from.
    pub(crate) fn clip(&self) -> ClipId {
        match self {
            ClipboardItem::Audio { clip, .. } => clip.id,
            ClipboardItem::Midi { clip, .. } => clip.id,
        }
    }

    /// The track it was copied from, and that track's kind.
    pub(crate) fn track(&self) -> (TrackId, TrackKind) {
        match self {
            ClipboardItem::Audio { track, .. } => (*track, TrackKind::Audio),
            ClipboardItem::Midi { track, .. } => (*track, TrackKind::Instrument),
        }
    }
}

/// Clip context menu entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Cut,
    Copy,
    Duplicate,
    Split,
    Consolidate,
    Bounce,
    /// Submenu of a looped recording's takes (Take 1, Take 2, ...).
    Takes,
    UseTake,
    DeleteTake,
    Delete,
    Disable,
    Enable,
    /// Turn the looping of the selected clips on or off, as the clip editor's Loop switch does.
    LoopOn,
    LoopOff,
    ShowInFinder,
    Rename,
    /// Audio clips: rendered to a new track below (the clip editor's Resample).
    Resample,
    /// Audio clips: cut out what can't be heard.
    RemoveSilence,
    /// Audio clips: a new instrument track whose Sampler plays the clip (src/send_to_sampler.rs).
    SendToSampler,
    /// MIDI clips: the clip as a Standard MIDI File (src/midi_export.rs).
    ExportMidi,
    Export,
    Transpose,
    Quantize,
    Humanize,
    /// DStudio extension: plain MIDI clip to a step pattern, and back.
    ToPattern,
    ToMidi,
    Ask,
    Paste,
    /// A new one-bar MIDI clip: where the empty-lane menu was opened, or at the playhead from the
    /// track header menu.
    InsertMidiClip,
    SectionRename,
    SectionColor,
    SectionInsert,
    SectionDelete,
    SectionClear,
    /// Track header menu (src/track_menu.rs).
    TrackRename,
    TrackDuplicate,
    TrackDuplicateClips,
    /// Put the track in a new group (src/groups.rs).
    TrackGroup,
    /// A group track's menu: remove the group, keeping its tracks.
    TrackUngroup,
    TrackDelete,
    /// The usual row height for the menu's tracks, and for all of them.
    TrackHeightReset,
    TrackHeightsReset,
    /// Track header menu: Bounce track in place (src/clip_render.rs).
    TrackBounce,
    /// Track header menu: show or hide the automation lanes ("Hide automation" while shown).
    TrackAutomation,
    /// Track header menu: copy the track's effects; Paste effects (shown once something is
    /// copied) adds copies of them to the end of another track's chain.
    TrackCopyEffects,
    TrackPasteEffects,
    /// Add-track rows (the track header menu, the empty-lane menu and the Add track menu):
    /// below the clicked track, or at the end from the Add track button (src/track_menu.rs).
    AddAudioTrack,
    AddInstrumentTrack,
    AddSamplerTrack,
    AddDrumTrack,
    AddReturnTrack,
    /// An instrument track's instrument: its plugin window, or its card in the Devices view.
    OpenInstrument,
    /// An expanded automation row's menu (src/automation.rs).
    AutoLaneDelete,
    AutoLaneClose,
    /// A tempo point's menu (src/tempo_lane.rs): ramp to the next point, or hold until it.
    TempoRamp,
    TempoHold,
    /// The audio clip editor's transient menu (src/clip_editor/warpedit.rs).
    InsertTransient,
    DeleteTransient,
    /// The Tempo row (src/song_rows.rs).
    TempoSet,
    TempoDelete,
    TempoFlatten,
    /// The Chords row.
    ChordEdit,
    ChordWrite,
    ChordSplit,
    ChordsClear,
    /// MIDI clips: their chords on the chord track.
    ClipChords,
    /// The same for an audio clip: its submenu picks where the chords go.
    AudioChords,
    /// The notes an audio clip plays, on a new track.
    Transcribe,
    /// Audio clip menu: each stem on its own new track (src/clip_render.rs).
    SplitStems,
}

#[derive(Debug, Default)]
pub struct MenuState {
    pub open: bool,
    pub pos: (f32, f32),
    pub clip: Option<ClipId>,
    pub section: Option<dstudio_core::SectionId>,
    /// Empty-lane menu: the track and timeline position (ticks) it was opened at.
    pub lane: Option<(TrackId, Ticks)>,
    /// Track header menu: the track it was opened on.
    pub track: Option<TrackId>,
    /// The Add track menu (the timeline's and mixer's Add track buttons) is open.
    pub add_track: bool,
    /// An expanded automation row's menu: the track and row index.
    pub auto_lane: Option<(TrackId, usize)>,
    /// A tempo point's menu: the point's index in the tempo map.
    pub tempo_point: Option<usize>,
    /// A take lane's menu: the clip and the take.
    pub take: Option<(ClipId, usize)>,
    /// The audio clip editor's transient menu: the clip and the source frame it was opened at
    /// (the transient there, or where one would be inserted).
    pub ac_transient: Option<(ClipId, u64)>,
    pub items: Vec<(MenuAction, bool)>,
    pub sub_open: bool,
    /// The entry whose submenu `sub_open` shows (Transpose or Bounce).
    pub sub_for: Option<MenuAction>,
}

// ------------------------------------------------------------------ controller

pub struct Controller {
    pub doc: Document,
    pub engine: Arc<Engine>,
    pub rate: f64,
    pub(crate) asset_map: HashMap<AssetId, u64>,
    /// The path each asset was last loaded from (or found missing at): a change to it reloads
    /// the asset (`relink.rs`).
    pub(crate) asset_paths: HashMap<AssetId, String>,
    /// The Missing media dialog (`relink.rs`).
    pub relink: crate::relink::Relink,
    /// The engine's copies of assets that reversed and comped clips play (src/clip_editor/warpedit.rs).
    pub(crate) asset_copies: HashMap<CopyKey, u64>,
    /// Detected transients per engine asset (asset frames), and those being analysed.
    pub(crate) onsets: HashMap<u64, Vec<dstudio_core::Transient>>,
    pub(crate) onsets_pending: std::collections::HashSet<u64>,
    /// Tempo detected from each analysed engine asset's transients (`warp::estimate_bpm`).
    pub(crate) tempos: HashMap<u64, Option<f64>>,
    pub peaks: PeakStore,
    pub selected_track: Option<TrackId>,
    /// The tracks selected beside `selected_track` while it is the one named here
    /// (src/track_select.rs).
    pub(crate) also_tracks: (Option<TrackId>, Vec<TrackId>),
    pub(crate) linked_drag: Option<crate::track_select::LinkedDrag>,
    pub selected_clip: Option<ClipId>,
    /// `selected_clip` while the editors show it without it being selected (src/selection.rs).
    pub(crate) shown_clip: Option<ClipId>,
    /// The other selected clips besides `selected_clip` (src/selection.rs).
    pub extra_clips: Vec<ClipId>,
    /// Selection box being drawn over the lanes (src/selection.rs).
    pub(crate) marquee: Option<crate::selection::Marquee>,
    pub view: View,
    pub(crate) fit_back: crate::fit::FitBack,
    pub lanes_size: (f32, f32),
    drag: Option<Drag>,
    /// Track-height drag preview (src/splitters.rs).
    pub(crate) track_resize: Option<crate::splitters::TrackResize>,
    /// Track header press that may become a reorder drag (src/track_menu.rs).
    pub(crate) track_drag: Option<crate::track_menu::TrackDrag>,
    /// A fade handle being dragged (src/clip_editor/fades.rs).
    pub(crate) fade_drag: Option<crate::clip_editor::fades::FadeDrag>,
    /// The audio clip under the lane pointer, which shows its fade handles.
    pub(crate) hover_clip: Option<ClipId>,
    /// Folded group tracks: their tracks' rows hide (src/groups.rs).
    pub(crate) collapsed: std::collections::HashSet<TrackId>,
    /// The clip drag started with ⌥: its release copies the clips instead of moving them.
    pub(crate) drag_dup: bool,
    /// Timeline / bottom-panel splitter drag (src/splitters.rs).
    pub(crate) bottom_drag: Option<crate::splitters::BottomDrag>,
    /// Saved height (None = default) each bottom panel kind had before its collapse button shut
    /// it, restored when the button reopens it.
    pub(crate) bottom_restore: std::collections::HashMap<&'static str, Option<f32>>,
    /// Docked-assistant width drag (src/splitters.rs).
    pub(crate) chat_drag: Option<crate::splitters::ChatDrag>,
    pub(crate) status: Option<(String, Instant, Duration)>,
    /// A notice ([`Controller::set_notice`]) shows until then, whatever background work reports.
    notice_until: Option<Instant>,
    pub project_dir: Option<PathBuf>,
    /// Export dialog and the unsaved-changes prompt (src/dialogs.rs).
    pub export: crate::dialogs::ExportUi,
    pub clip_render: crate::clip_render::ClipRender,
    /// Test hook: where the next Export MIDI writes, instead of asking with a file dialog.
    pub midi_export_path: Option<std::path::PathBuf>,
    /// Export MIDI waits for the file dialog the main loop runs unborrowed: (clip, suggested name).
    pub midi_dialog_request: Option<(ClipId, String)>,
    pub unsaved_open: bool,
    /// A Live set to import once the unsaved-changes prompt is answered.
    pub(crate) pending_import: Option<crate::live::import::PendingImport>,
    /// What runs once the unsaved-changes prompt is answered with Save or Don't Save (opening
    /// another project, or quitting). None with no import pending means File › New Project.
    pub after_unsaved: Option<crate::dialogs::AfterUnsaved>,
    /// Set once quitting was confirmed (or nothing was unsaved): the window may close.
    pub quit_confirmed: bool,
    /// Backups of unsaved changes and recovery after a crash (src/autosave.rs).
    pub autosave: crate::autosave::Autosave,
    /// Options › Check for Updates… dialog.
    pub updates_open: bool,
    /// The update check and what it found (updates.rs).
    pub updates: crate::updates::Updates,
    /// "Change project key?": the key change waiting on Transpose MIDI / Don't transpose / Cancel.
    pub key_change: Option<crate::transport_fields::KeyChange>,
    /// Settings › General › Playhead on stop: where the last playback started, whether the
    /// transport is paused there since (Space), and a position the user chose since (a seek, or
    /// 0 after Stop), kept because the engine may apply it only at the next block.
    play_start: Option<i64>,
    paused: bool,
    pub(crate) cue: Option<i64>,
    /// Edit › Undo History… dialog.
    pub undo_history_open: bool,
    /// "Report a bug" / "Share your feedback" form (feedback.rs).
    pub feedback: crate::feedback::FeedbackForm,
    pub(crate) undo_history_model: Rc<VecModel<crate::UndoHistoryRow>>,
    pub(crate) jobs_tx: Sender<JobResult>,
    /// Where takes and renders made before the first save go (src/unsaved_media.rs): the
    /// system temp folder, or the app's data folder in a normal session (main.rs).
    pub unsaved_root: PathBuf,
    /// Project templates (collect.rs).
    pub templates: crate::collect::Templates,
    jobs_rx: Receiver<JobResult>,
    pub pending_jobs: usize,
    /// A clip is being listened to (src/hear.rs).
    pub(crate) listening: bool,
    pub(crate) doc_epoch: u64,
    pub(crate) published_rev: Option<u64>,
    ui_rev: Option<u64>,
    pub ui_dirty: bool,
    meters: Vec<Meter>,
    sel_peak_hold: f32,
    /// Displayed meter level: engine `peek_meters` (non-destructive ~50 ms
    /// window) with a visual release of 24 dB/s on top.
    meter_disp: (f32, f32),
    meter_t: Option<Instant>,
    // models (kept to update in place)
    pub(crate) tracks_model: Rc<VecModel<TrackRow>>,
    ruler_model: Rc<VecModel<RulerLabel>>,
    section_label_model: Rc<VecModel<crate::SectionLabel>>,
    tempo_mark_model: Rc<VecModel<crate::TempoMark>>,
    clips_model: Rc<VecModel<ClipLabel>>,
    ruler_key: (i64, i64, i64, i64),
    pub(crate) mm: crate::minimap::State,
    /// Timeline snap toggle, grid size and menu (src/snap.rs).
    pub(crate) snap: crate::snap::State,
    /// Timeline edit tools and the Marquee range (src/tools.rs).
    pub(crate) tools: crate::tools::State,
    /// Smart Fill mode and box (src/smart_fill.rs).
    pub(crate) smart: crate::smart_fill::SmartFill,
    /// Transport bar tempo, signature and key fields (src/transport_fields.rs).
    pub(crate) tf: crate::transport_fields::State,
    /// Devices minimap (src/devices_ui/devminimap.rs) and the pointer hide / warp requests of minimap drags (src/pointer.rs).
    pub(crate) dm: crate::devices_ui::devminimap::State,
    pub(crate) ptr: crate::pointer::Queue,
    pub clip_vis: Vec<ClipVis>,
    /// Group lanes' clip bars (src/groups.rs).
    pub summary_vis: Vec<timeline::SummaryBlock>,
    pub track_vis: Vec<TrackVis>,
    pub(crate) clip_ids: Vec<ClipId>,
    /// Show status messages (disabled for pixel-comparison screenshots).
    pub show_status: bool,
    // ---- clip editing ----
    pub bottom_tab: BottomTab,
    pub pr: PrState,
    pub typing: crate::typing::Typing,
    pub menu: MenuState,
    /// The open take folders (src/takes.rs).
    pub takes: crate::takes::TakesUi,
    pub clipboard: Option<ClipboardItem>,
    /// The other clips of a copied group, pasted at the same offset on their own tracks.
    pub(crate) clipboard_rest: Vec<ClipboardItem>,
    /// The automation that was under the copied clips, by clip.
    pub(crate) clipboard_automation: HashMap<ClipId, dstudio_core::clip_automation::Carried>,
    /// The question that is open (src/ask.rs).
    pub(crate) ask: Option<crate::ask::Ask>,
    /// Files dropped on the window since the last [poll_jobs](Self::poll_jobs): the window hands
    /// them over one by one.
    pub(crate) dropped: Vec<PathBuf>,
    /// Rename popup open for this clip.
    pub rename: Option<ClipId>,
    pub rename_section: Option<dstudio_core::SectionId>,
    /// Marker copied with Cut / Copy (src/sections.rs), pasted with Paste.
    /// The copied marker and what was in it (pasted with it when sections move clips).
    pub section_clipboard: Option<(dstudio_core::Section, dstudio_core::section_follow::SectionContent)>,
    /// Track menu › Copy effects: the copied track's insert devices, in chain order.
    pub effects_clipboard: Vec<dstudio_core::Device>,
    /// Whether effects were the last thing copied, so ⌘V pastes them.
    pub effects_paste_next: bool,
    /// Counts presses on the lanes and the clip editors; the UI moves the keyboard focus back to
    /// the shortcuts on each, so an open name field commits (Studio.press-epoch).
    pub press_epoch: i32,
    /// The last press in the arrangement lanes (time, x, y), for double-clicks (src/clip_editor/clipedit.rs).
    pub(crate) lane_last_down: Option<(std::time::Instant, f32, f32)>,
    /// Where the playhead was before that press moved it (stopped transport only) and the clip
    /// selected before it, put back when the press turns out to start a double-click that made or
    /// renamed something (src/clip_editor/clipedit.rs `lane_press_double`).
    pub(crate) lane_playhead_before: Option<PlayheadState>,
    pub(crate) lane_clip_before: Option<ClipId>,
    /// The press under way completed a double-click: its moves and release do nothing else.
    pub(crate) lane_press_used: bool,
    /// Text typed in an open track name field (Studio.track-rename-draft), committed when the
    /// panel holding the field changes before the field commits itself.
    pub rename_draft: Option<(TrackId, String)>,
    /// Bottom panel state the last push showed (tab, mixer, a track selected).
    rename_panel: Option<(BottomTab, bool, bool)>,
    /// Keyboard rename requests (Studio.rename-open-epoch).
    rename_open_epoch: i32,
    pub selected_section: Option<dstudio_core::SectionId>,
    pub(crate) section_drag: Option<crate::sections::SectionDrag>,
    pub(crate) section_vis: Vec<crate::sections::SectionVis>,
    pub(crate) pr_bar_model: Rc<VecModel<RulerLabel>>,
    pub(crate) pr_key_model: Rc<VecModel<YLabel>>,
    pub(crate) pr_lane_axis: Rc<VecModel<YLabel>>,
    pub(crate) seq_row_model: Rc<VecModel<SeqRow>>,
    pub(crate) seq_cell_model: Rc<VecModel<SeqCell>>,
    pub(crate) seq_num_model: Rc<VecModel<SeqNum>>,
    /// Row tops of the cells the playing step hits (the step sequencer's flash).
    pub(crate) seq_flash_model: Rc<VecModel<f32>>,
    pub(crate) composer_row_model: Rc<VecModel<PatternRow>>,
    /// The rows last pushed to `composer_row_model` (rebuilt only when they change).
    pub(crate) composer_rows_shown: std::cell::RefCell<Vec<crate::composer::RowView>>,
    pub(crate) composer_ui: crate::composer::ComposerUi,
    pub(crate) composer_shape_model: Rc<VecModel<ShapeRow>>,
    pub(crate) composer_shape_shown: std::cell::RefCell<Vec<crate::devices_ui::shape_rack::ShapeRowView>>,
    /// The clip sidebar tab picked (true: Shape); None until one is picked.
    pub(crate) composer_shape_tab: Option<bool>,
    /// Shape tab: the curve the piano roll edits, draw mode, brush.
    pub(crate) shape_ui: crate::devices_ui::shape_rack::ShapeUi,
    pub(crate) menu_model: Rc<VecModel<MenuItem>>,
    pub(crate) sub_model: Rc<VecModel<MenuItem>>,
    /// Metronome on/off (app preference, not saved in the project).
    pub metronome_on: bool,
    // ---- panels (view state owned here, mirrored to Slint) ----
    pub mixer_open: bool,
    pub assistant_open: bool,
    pub assistant: AssistantState,
    pub tour: crate::tour::Tour,
    /// The assistant's voice input (spec 024, assistant/voice.rs).
    pub voice: crate::assistant::voice::Voice,
    pub downloads: crate::downloads::Downloads,
    pub provider: Arc<Provider>,
    /// Where the assistant's API key is kept (src/api_key.rs).
    pub key_store: crate::api_key::KeyStore,
    /// AI apps over MCP (spec 023, src/mcp.rs).
    pub mcp: crate::mcp::McpState,
    ballistics: Ballistics,
    strips_model: Rc<VecModel<MixerStrip>>,
    /// The effects on the mixer's strips (src/mixer_inserts.rs).
    strip_inserts_model: Rc<VecModel<crate::StripInsert>>,
    /// Which rows and mixer strips are in which group (src/groups.rs).
    group_rails_model: Rc<VecModel<crate::GroupRail>>,
    group_bars_model: Rc<VecModel<crate::GroupBar>>,
    strip_meters_model: Rc<VecModel<StripMeter>>,
    track_levels_model: Rc<VecModel<TrackLevel>>,
    chat_model: Rc<VecModel<ChatEntry>>,
    chat_queue_model: Rc<VecModel<SharedString>>,
    basics_model: Rc<VecModel<crate::BasicLesson>>,
    chat_rev: Option<u64>,
    highlights_model: Rc<VecModel<HighlightRect>>,
    // ---- synth device (src/devices_ui/synth/) ----
    pub synth: SynthUi,
    pub(crate) synth_params_model: Rc<VecModel<SynthParam>>,
    pub(crate) synth_displays_model: Rc<VecModel<SynthDisplay>>,
    pub(crate) synth_menu_model: Rc<VecModel<MenuItem>>,
    // ---- recording (src/recording.rs) + settings (src/settings.rs) ----
    pub rec: crate::recording::RecState,
    /// Return tracks, sends and Out (src/routing.rs).
    pub routing: crate::routing::RoutingUi,
    pub settings: crate::settings::SettingsState,
    pub(crate) input_menu_model: Rc<VecModel<ChoiceItem>>,
    pub(crate) export_menu_model: Rc<VecModel<ChoiceItem>>,
    pub(crate) settings_menu_model: Rc<VecModel<ChoiceItem>>,
    // ---- MIDI input (src/midi_in.rs) ----
    pub midi_in: crate::midi_in::MidiInState,
    pub(crate) midi_inputs_model: Rc<VecModel<crate::MidiInputRow>>,
    pub(crate) downloads_model: Rc<VecModel<crate::DownloadRow>>,
    // ---- plugin devices (src/devices.rs) ----
    pub devices: crate::devices::DevicesUi,
    /// Chain card whose open name field saves the chain ("Save as…", src/devices_ui/chain_presets.rs).
    pub(crate) chain_save_as: Option<dstudio_core::DeviceId>,
    pub(crate) tree_model: Rc<VecModel<TreeRow>>,
    // ---- browser Files section and Back / Forward (src/files.rs) ----
    pub files: crate::files::FilesUi,
    pub(crate) files_model: Rc<VecModel<crate::FileRow>>,
    pub(crate) files_guides_model: Rc<VecModel<crate::FileGuide>>,
    pub(crate) cards_model: Rc<VecModel<DeviceCard>>,
    pub(crate) chain_frames_model: Rc<VecModel<crate::ChainFrame>>,
    pub(crate) chain_gaps_model: Rc<VecModel<crate::ChainGap>>,
    pub(crate) window_cards_model: Rc<VecModel<DeviceCard>>,
    pub(crate) add_rows_model: Rc<VecModel<crate::AddRow>>,
    pub(crate) devmenu_model: Rc<VecModel<MenuItem>>,
    pub(crate) devmenu_sides_model: Rc<VecModel<crate::DevMenuSide>>,
    /// The rows of the two folders that can be open beside it.
    pub(crate) devmenu_side_models: [Rc<VecModel<MenuItem>>; 2],
    pub(crate) scan_dirs_model: Rc<VecModel<PluginRow>>,
    pub(crate) plugin_rows_model: Rc<VecModel<PluginRow>>,
    pub(crate) plugin_failed_model: Rc<VecModel<PluginRow>>,
    // ---- automation (src/automation.rs) ----
    pub auto: crate::automation::AutoUi,
    /// The Tempo and Chords rows and the chord editor.
    pub song_rows: crate::song_rows::SongRows,
    pub(crate) auto_labels_model: Rc<VecModel<AutoLabel>>,
    pub(crate) auto_extras_model: Rc<VecModel<AutoExtra>>,
    pub(crate) picker_model: Rc<VecModel<MenuItem>>,
    pub(crate) picker_sub_model: Rc<VecModel<MenuItem>>,
}

/// The window's inside, in design units, below the in-window menu bar (Linux, Windows).
pub(crate) fn content_size(app: &AppWindow) -> (f32, f32) {
    let size = app.window().size().to_logical(app.window().scale_factor());
    (size.width, size.height - app.global::<Studio>().get_menu_dy())
}

impl Controller {
    pub fn new(engine: Arc<Engine>, project: Project) -> Self {
        let (jobs_tx, jobs_rx) = channel();
        let rate = engine.sample_rate();
        let mut c = Controller {
            doc: Document::new(project),
            engine,
            rate,
            asset_map: HashMap::new(),
            asset_paths: HashMap::new(),
            relink: Default::default(),
            asset_copies: HashMap::new(),
            onsets: HashMap::new(),
            onsets_pending: std::collections::HashSet::new(),
            tempos: HashMap::new(),
            peaks: PeakStore::default(),
            selected_track: None,
            also_tracks: Default::default(),
            linked_drag: None,
            selected_clip: None,
            shown_clip: None,
            extra_clips: Vec::new(),
            marquee: None,
            view: View::default(),
            fit_back: Default::default(),
            lanes_size: (983.0, 398.5),
            drag: None,
            track_resize: None,
            track_drag: None,
            fade_drag: None,
            hover_clip: None,
            collapsed: Default::default(),
            drag_dup: false,
            bottom_drag: None,
            bottom_restore: Default::default(),
            chat_drag: None,
            status: None,
            notice_until: None,
            project_dir: None,
            export: Default::default(),
            clip_render: Default::default(),
            midi_export_path: None,
            midi_dialog_request: None,
            unsaved_open: false,
            pending_import: None,
            after_unsaved: None,
            quit_confirmed: false,
            autosave: Default::default(),
            updates_open: false,
            updates: Default::default(),
            key_change: None,
            play_start: None,
            paused: false,
            cue: None,
            undo_history_open: false,
            feedback: Default::default(),
            undo_history_model: Rc::new(VecModel::default()),
            jobs_tx,
            unsaved_root: crate::unsaved_media::temp_root(),
            templates: Default::default(),
            jobs_rx,
            pending_jobs: 0,
            listening: false,
            doc_epoch: 0,
            published_rev: None,
            ui_rev: None,
            ui_dirty: true,
            meters: Vec::new(),
            sel_peak_hold: 0.0,
            meter_disp: (0.0, 0.0),
            meter_t: None,
            tracks_model: Rc::new(VecModel::default()),
            ruler_model: Rc::new(VecModel::default()),
            mm: crate::minimap::State::new(),
            snap: crate::snap::State::new(),
            tools: Default::default(),
            smart: Default::default(),
            tf: crate::transport_fields::State::new(),
            dm: crate::devices_ui::devminimap::State::new(),
            ptr: crate::pointer::Queue::default(),
            section_label_model: Rc::new(VecModel::default()),
            tempo_mark_model: Rc::new(VecModel::default()),
            clips_model: Rc::new(VecModel::default()),
            ruler_key: (i64::MIN, 0, 0, 0),
            clip_vis: Vec::new(),
            summary_vis: Vec::new(),
            track_vis: Vec::new(),
            clip_ids: Vec::new(),
            show_status: true,
            bottom_tab: BottomTab::Devices,
            pr: PrState::default(),
            typing: Default::default(),
            menu: MenuState::default(),
            takes: Default::default(),
            clipboard: None,
            clipboard_rest: Vec::new(),
            clipboard_automation: HashMap::new(),
            ask: None,
            dropped: Vec::new(),
            rename: None,
            rename_section: None,
            section_clipboard: None,
            effects_clipboard: Vec::new(),
            effects_paste_next: false,
            press_epoch: 0,
            lane_last_down: None,
            lane_playhead_before: None,
            lane_clip_before: None,
            lane_press_used: false,
            rename_draft: None,
            rename_panel: None,
            rename_open_epoch: 0,
            selected_section: None,
            section_drag: None,
            section_vis: Vec::new(),
            pr_bar_model: Rc::new(VecModel::default()),
            pr_key_model: Rc::new(VecModel::default()),
            pr_lane_axis: Rc::new(VecModel::default()),
            seq_row_model: Rc::new(VecModel::default()),
            seq_cell_model: Rc::new(VecModel::default()),
            seq_num_model: Rc::new(VecModel::default()),
            seq_flash_model: Rc::new(VecModel::default()),
            composer_row_model: Rc::new(VecModel::default()),
            composer_rows_shown: Default::default(),
            composer_ui: Default::default(),
            composer_shape_model: Rc::new(VecModel::default()),
            composer_shape_shown: Default::default(),
            composer_shape_tab: None,
            shape_ui: Default::default(),
            menu_model: Rc::new(VecModel::default()),
            sub_model: Rc::new(VecModel::default()),
            metronome_on: false,
            mixer_open: false,
            assistant_open: false,
            assistant: AssistantState::default(),
            tour: crate::tour::Tour::default(),
            voice: crate::assistant::voice::Voice::default(),
            downloads: crate::downloads::Downloads::default(),
            provider: Arc::new(Provider::Unavailable),
            key_store: crate::api_key::KeyStore::System,
            mcp: crate::mcp::McpState::default(),
            ballistics: Ballistics::default(),
            strips_model: Rc::new(VecModel::default()),
            strip_inserts_model: Rc::new(VecModel::default()),
            group_rails_model: Rc::new(VecModel::default()),
            group_bars_model: Rc::new(VecModel::default()),
            strip_meters_model: Rc::new(VecModel::default()),
            track_levels_model: Rc::new(VecModel::default()),
            chat_model: Rc::new(VecModel::default()),
            chat_queue_model: Rc::new(VecModel::default()),
            basics_model: Rc::new(VecModel::default()),
            chat_rev: None,
            highlights_model: Rc::new(VecModel::default()),
            synth: SynthUi::default(),
            synth_params_model: Rc::new(VecModel::default()),
            synth_displays_model: Rc::new(VecModel::default()),
            synth_menu_model: Rc::new(VecModel::default()),
            rec: Default::default(),
            routing: Default::default(),
            settings: Default::default(),
            input_menu_model: Rc::new(VecModel::default()),
            export_menu_model: Rc::new(VecModel::default()),
            settings_menu_model: Rc::new(VecModel::default()),
            midi_in: Default::default(),
            midi_inputs_model: Rc::new(VecModel::default()),
            downloads_model: Rc::new(VecModel::default()),
            devices: Default::default(),
            chain_save_as: None,
            tree_model: Rc::new(VecModel::default()),
            files: Default::default(),
            files_model: Rc::new(VecModel::default()),
            files_guides_model: Rc::new(VecModel::default()),
            cards_model: Rc::new(VecModel::default()),
            chain_frames_model: Rc::new(VecModel::default()),
            chain_gaps_model: Rc::new(VecModel::default()),
            window_cards_model: Rc::new(VecModel::default()),
            add_rows_model: Rc::new(VecModel::default()),
            devmenu_model: Rc::new(VecModel::default()),
            devmenu_sides_model: Rc::new(VecModel::default()),
            devmenu_side_models: Default::default(),
            scan_dirs_model: Rc::new(VecModel::default()),
            plugin_rows_model: Rc::new(VecModel::default()),
            plugin_failed_model: Rc::new(VecModel::default()),
            auto: Default::default(),
            song_rows: Default::default(),
            auto_labels_model: Rc::new(VecModel::default()),
            auto_extras_model: Rc::new(VecModel::default()),
            picker_model: Rc::new(VecModel::default()),
            picker_sub_model: Rc::new(VecModel::default()),
        };
        c.selected_track = c.doc.project().tracks.first().map(|t| t.id);
        c.publish();
        c
    }

    pub fn bind_models(&self, app: &AppWindow) {
        let s = app.global::<Studio>();
        s.set_tracks(ModelRc::from(self.tracks_model.clone()));
        s.set_ruler_labels(ModelRc::from(self.ruler_model.clone()));
        s.set_minimap_bars(ModelRc::from(self.mm.model.clone()));
        s.set_devmm_tiles(ModelRc::from(self.dm.model.clone()));
        s.set_snap_menu_items(ModelRc::from(self.snap.model.clone()));
        s.set_sig_menu_items(ModelRc::from(self.tf.sig_model.clone()));
        s.set_section_labels(ModelRc::from(self.section_label_model.clone()));
        s.set_tempo_marks(ModelRc::from(self.tempo_mark_model.clone()));
        s.set_clip_labels(ModelRc::from(self.clip_ids_model()));
        s.set_strips(ModelRc::from(self.strips_model.clone()));
        s.set_strip_inserts(ModelRc::from(self.strip_inserts_model.clone()));
        s.set_group_rails(ModelRc::from(self.group_rails_model.clone()));
        s.set_group_bars(ModelRc::from(self.group_bars_model.clone()));
        s.set_strip_meters(ModelRc::from(self.strip_meters_model.clone()));
        s.set_track_levels(ModelRc::from(self.track_levels_model.clone()));
        s.set_chat(ModelRc::from(self.chat_model.clone()));
        s.set_chat_queue(ModelRc::from(self.chat_queue_model.clone()));
        s.set_basics(ModelRc::from(self.basics_model.clone()));
        s.set_highlights(ModelRc::from(self.highlights_model.clone()));
        s.set_pr_bar_labels(ModelRc::from(self.pr_bar_model.clone()));
        s.set_pr_key_labels(ModelRc::from(self.pr_key_model.clone()));
        s.set_pr_lane_axis(ModelRc::from(self.pr_lane_axis.clone()));
        s.set_seq_rows(ModelRc::from(self.seq_row_model.clone()));
        s.set_seq_cells(ModelRc::from(self.seq_cell_model.clone()));
        s.set_seq_nums(ModelRc::from(self.seq_num_model.clone()));
        s.set_seq_flash_rows(ModelRc::from(self.seq_flash_model.clone()));
        let tips: Vec<SharedString> = std::iter::once("Turn steps on and off")
            .chain(dstudio_core::steps::StepLane::ALL.iter().map(|l| l.spec().tip))
            .map(Into::into)
            .collect();
        s.set_seq_lane_tips(ModelRc::new(VecModel::from(tips)));
        s.set_composer_rows(ModelRc::from(self.composer_row_model.clone()));
        s.set_composer_controls(ModelRc::from(self.composer_ui.controls.clone()));
        s.set_smart_controls(ModelRc::from(self.smart.controls.clone()));
        s.set_composer_shape_rows(ModelRc::from(self.composer_shape_model.clone()));
        s.set_menu_items(ModelRc::from(self.menu_model.clone()));
        s.set_sub_items(ModelRc::from(self.sub_model.clone()));
        s.set_synth_params(ModelRc::from(self.synth_params_model.clone()));
        s.set_synth_displays(ModelRc::from(self.synth_displays_model.clone()));
        s.set_synth_menu_items(ModelRc::from(self.synth_menu_model.clone()));
        s.set_input_menu_items(ModelRc::from(self.input_menu_model.clone()));
        s.set_route_menu_items(ModelRc::from(self.routing.menu_model.clone()));
        s.set_strip_sends(ModelRc::from(self.routing.strip_sends_model.clone()));
        s.set_sel_sends(ModelRc::from(self.routing.sel_sends_model.clone()));
        s.set_export_menu_items(ModelRc::from(self.export_menu_model.clone()));
        s.set_undo_history_rows(ModelRc::from(self.undo_history_model.clone()));
        s.set_settings_menu_items(ModelRc::from(self.settings_menu_model.clone()));
        s.set_midi_inputs(ModelRc::from(self.midi_inputs_model.clone()));
        s.set_downloads(ModelRc::from(self.downloads_model.clone()));
        s.set_tree(ModelRc::from(self.tree_model.clone()));
        s.set_files(ModelRc::from(self.files_model.clone()));
        s.set_files_guides(ModelRc::from(self.files_guides_model.clone()));
        s.set_device_cards(ModelRc::from(self.cards_model.clone()));
        s.set_chain_frames(ModelRc::from(self.chain_frames_model.clone()));
        s.set_chain_gaps(ModelRc::from(self.chain_gaps_model.clone()));
        s.set_device_window_cards(ModelRc::from(self.window_cards_model.clone()));
        s.set_add_rows(ModelRc::from(self.add_rows_model.clone()));
        s.set_devmenu_items(ModelRc::from(self.devmenu_model.clone()));
        s.set_devmenu_sides(ModelRc::from(self.devmenu_sides_model.clone()));
        s.set_scan_dirs(ModelRc::from(self.scan_dirs_model.clone()));
        s.set_plugin_rows(ModelRc::from(self.plugin_rows_model.clone()));
        s.set_plugin_failed(ModelRc::from(self.plugin_failed_model.clone()));
        s.set_auto_labels(ModelRc::from(self.auto_labels_model.clone()));
        s.set_auto_extras(ModelRc::from(self.auto_extras_model.clone()));
        s.set_picker_items(ModelRc::from(self.picker_model.clone()));
        s.set_picker_sub_items(ModelRc::from(self.picker_sub_model.clone()));
        self.bind_song_rows(app);
        let pages: Vec<SharedString> = crate::settings::PAGES.iter().map(|p| SharedString::from(*p)).collect();
        s.set_settings_pages(ModelRc::new(VecModel::from(pages)));
    }

    fn clip_ids_model(&self) -> Rc<VecModel<ClipLabel>> {
        self.clips_model.clone()
    }

    pub fn project(&self) -> &Project {
        self.doc.project()
    }

    pub fn status_text(&self) -> Option<&str> {
        self.status.as_ref().map(|s| s.0.as_str())
    }

    /// The message of the status line (self-test).
    pub(crate) fn status_message(&self) -> Option<&str> {
        self.status.as_ref().map(|s| s.0.as_str())
    }

    pub fn set_status(&mut self, msg: impl Into<String>, secs: u64) {
        let msg = msg.into();
        eprintln!("[status] {msg}");
        self.feedback.remember(&msg);
        self.status = Some((msg, Instant::now(), Duration::from_secs(secs)));
        self.ui_dirty = true;
    }

    /// A status message nobody should miss (crash recovery): background progress reports
    /// ([`Controller::set_background_status`]) do not replace it while it shows.
    pub fn set_notice(&mut self, msg: impl Into<String>, secs: u64) {
        self.set_status(msg, secs);
        self.notice_until = Some(Instant::now() + Duration::from_secs(secs));
    }

    /// A report from work the user did not just ask for (the launch plugin scan, media
    /// loading): shown unless a notice is up.
    pub fn set_background_status(&mut self, msg: impl Into<String>, secs: u64) {
        if self.notice_until.is_some_and(|t| Instant::now() < t) {
            eprintln!("[status, behind a notice] {}", msg.into());
            return;
        }
        self.set_status(msg, secs);
    }

    /// App menu bar items without a shortcut (`Studio.menu-action`). Settings and the
    /// dialogs are modal, so the menu does nothing while one is open.
    pub fn menu_action(&mut self, id: &str) {
        if self.modal_open() {
            return;
        }
        match id {
            "options.audio_midi" => self.open_settings(),
            "edit.undo_history" => {
                self.undo_history_open = true;
                self.ui_dirty = true;
            }
            "options.check_updates" => self.updates_check(true),
            "file.export_ableton" => {
                self.export_open();
                self.export_pick_recipe(2);
            }
            "file.clear_recent" => {
                self.settings.prefs.recent_projects.clear();
                self.settings.prefs.recent_resolved.clear();
                self.save_prefs();
                self.ui_dirty = true;
            }
            "options.check_plugins" => self.start_plugin_scan(false),
            "options.rescan_plugins" => self.start_plugin_scan(true),
            "file.save_template" => self.template_name_open(),
            "file.relink_missing" => self.relink_reopen(),
            "file.show_in_finder" => {
                let Some(dir) = &self.project_dir else { return };
                if let Err(e) = crate::clip_render::reveal(&dir.to_string_lossy()) {
                    self.set_status(format!("Show in {} failed: {e}", crate::clip_render::FILE_MANAGER), 3);
                }
            }
            other => self.set_status(format!("{other}: not implemented yet"), 3),
        }
    }

    pub fn modal_open(&self) -> bool {
        self.settings.open
            || self.export.open
            || self.unsaved_open
            || self.relink.open
            || self.updates_open
            || self.undo_history_open
            || self.key_change.is_some()
            || self.autosave.crash.is_some()
            || self.mcp.asking.is_some()
            || self.feedback.open
    }

    /// File › Open Recent item `i` (newest first). A project that no longer opens leaves the list.
    pub fn open_recent(&mut self, i: usize) {
        if self.modal_open() {
            return;
        }
        let Some(path) = self.settings.prefs.recent_projects.get(i).map(PathBuf::from) else { return };
        self.open_request(path);
    }

    /// Open `dir` (File › Open, Open Recent, the browser): asks first when the project has
    /// unsaved changes. A project in Open Recent that no longer opens leaves the list.
    pub fn open_request(&mut self, dir: PathBuf) {
        if self.has_unsaved_work() {
            self.after_unsaved = Some(crate::dialogs::AfterUnsaved::Open(dir));
            self.unsaved_open = true;
            self.ui_dirty = true;
            return;
        }
        self.open_or_forget(&dir);
    }

    pub(crate) fn open_or_forget(&mut self, dir: &Path) {
        if self.open(dir) {
            return;
        }
        let s = dir.to_string_lossy();
        if let Some(i) = self.settings.prefs.recent_projects.iter().position(|p| *p == s) {
            self.settings.prefs.recent_projects.remove(i);
            if i < self.settings.prefs.recent_resolved.len() {
                self.settings.prefs.recent_resolved.remove(i);
            }
            self.save_prefs();
        }
    }

    fn remember_recent(&mut self, dir: &Path) {
        let path = dir.to_string_lossy().into_owned();
        let resolved = std::fs::canonicalize(dir).map_or_else(|_| path.clone(), |p| p.to_string_lossy().into_owned());
        let prefs = &mut self.settings.prefs;
        prefs.recent_resolved.resize(prefs.recent_projects.len(), String::new());
        let mut entries: Vec<(String, String)> =
            prefs.recent_projects.drain(..).zip(prefs.recent_resolved.drain(..)).filter(|(p, r)| *p != path && *r != resolved).collect();
        entries.insert(0, (path, resolved));
        entries.truncate(10);
        (prefs.recent_projects, prefs.recent_resolved) = entries.into_iter().unzip();
        self.save_prefs();
    }

    // ---------------------------------------------------------------- core glue

    pub fn execute(&mut self, cmd: Command) -> bool {
        match self.doc.execute(cmd, Origin::User) {
            Ok(()) => {
                self.after_change();
                true
            }
            Err(e) => {
                self.set_status(format!("Edit rejected: {e}"), 4);
                false
            }
        }
    }

    /// Runs an edit that puts clips somewhere, or makes them longer: what they cover of the other
    /// clips there goes in the same step.
    pub(crate) fn execute_over(&mut self, cmd: Command) -> bool {
        let cmd = dstudio_core::overlap::over(self.project(), cmd);
        self.execute(cmd)
    }

    /// Publish a new engine snapshot if the document changed.
    pub fn after_change(&mut self) {
        self.reload_moved_assets();
        self.refresh_tempo_lane();
        let p = self.doc.project();
        if let Some(t) = self.selected_track
            && p.track(t).is_none()
        {
            self.selected_track = p.tracks.first().map(|t| t.id);
        }
        if let Some(c) = self.selected_clip
            && !p.clip_id_in_use(c)
        {
            self.selected_clip = None;
        }
        let gone: Vec<ClipId> = self.extra_clips.iter().copied().filter(|&c| !p.clip_id_in_use(c)).collect();
        self.extra_clips.retain(|c| !gone.contains(c));
        if self.selected_clip.is_none() && !self.extra_clips.is_empty() {
            self.selected_clip = Some(self.extra_clips.remove(0));
        }
        if self.selected_section.is_some_and(|s| p.section_index(s).is_none()) {
            self.selected_section = None;
        }
        if self.menu.clip.is_some_and(|c| !p.clip_id_in_use(c)) {
            self.menu_close();
        }
        self.ask_edited();
        self.auto_prune_sel();
        self.pr_sync_clip();
        if self.published_rev != Some(self.doc.revision()) {
            self.publish();
        }
        self.devices_after_change();
        self.ui_dirty = true;
    }

    /// The session the engine should play right now: the document plus any
    /// automation lane being edited.
    pub fn current_snapshot(&self) -> snapshot::SessionSnapshot {
        // A tempo lane drag: the song plays on the map being drawn (every position moves with it).
        if let Some((None, lane)) = &self.auto.pending
            && lane.target == dstudio_core::AutomationTarget::Tempo
        {
            let mut p = self.doc.project().clone();
            let points = crate::automation::tempo_points(lane, p.transport.bpm, p.transport.tempo.is_empty());
            if dstudio_core::tempo::validate(&points).is_ok() {
                p.transport.bpm = points.first().map_or(p.transport.bpm, |q| q.bpm);
                p.transport.tempo = points;
            }
            return snapshot::build_full(&p, self.rate, &self.asset_map, &self.asset_copies, &self.transients_by_asset()).0;
        }
        let (mut snap, _skipped) =
            snapshot::build_full(self.doc.project(), self.rate, &self.asset_map, &self.asset_copies, &self.transients_by_asset());
        // The track armed by selection plays and records like one armed by its R button.
        if let Some(id) = self.auto_armed()
            && let Some(t) = snap.tracks.iter_mut().find(|t| t.track_id == id.0)
        {
            t.arm = true;
        }
        // Automation drag / write preview: the pending lane replaces the model lane.
        if let Some((key, lane)) = &self.auto.pending {
            let p = self.doc.project();
            let ls = snapshot::LaneSnapshot {
                target: lane.target.clone(),
                points: lane.points.iter().map(|q| (p.ticks_to_frames(q.time, self.rate), q.value, q.curve)).collect(),
            };
            let lanes = match key {
                // A muted master stays silent: no volume lane, not even one being drawn.
                None if p.master.mute => None,
                None => Some(&mut snap.master_automation),
                Some(t) => snap.tracks.iter_mut().find(|ts| ts.track_id == t.0).map(|ts| &mut ts.automation),
            };
            if let Some(lanes) = lanes {
                lanes.retain(|l| l.target != lane.target);
                if lane.enabled && !lane.points.is_empty() {
                    lanes.push(ls);
                }
            }
        }
        snap
    }

    pub fn publish(&mut self) {
        self.request_onsets();
        self.ensure_asset_copies();
        let snap = self.current_snapshot();
        self.rec.auto_armed = self.auto_armed();
        match self.engine.publish(&snap) {
            Ok(()) => self.published_rev = Some(self.doc.revision()),
            Err(e) => self.set_status(format!("Engine rejected the session: {e}"), 6),
        }
        self.restore_mod_bases();
        self.sync_loop_and_click();
    }

    /// Push loop region, tempo and metronome grid (all derived from the
    /// project transport) to the engine. Cheap; called after every publish.
    pub(crate) fn sync_loop_and_click(&mut self) {
        let p = self.doc.project();
        let tr = &p.transport;
        let (loop_on, start, end) = self.loop_now();
        let (start, end) = (p.ticks_to_frames(start, self.rate), p.ticks_to_frames(end, self.rate));
        let beat_ticks = PPQ * 4 / tr.time_signature.denominator as i64;
        let frames_per_beat = p.ticks_to_seconds(beat_ticks) * self.rate;
        // A count-in clicks whether the metronome is on or not.
        let enabled = self.metronome_on || self.rec.count_in.is_some();
        let cfg = MetronomeConfig { enabled, gain: 0.5, frames_per_beat, beats_per_bar: tr.time_signature.numerator as u32 };
        // Devices and plugins count quarter notes, whatever the click grid (6/8 clicks eighths).
        let frames_per_quarter = p.ticks_to_seconds(PPQ) * self.rate;
        let r = self
            .engine
            .set_loop(loop_on, start, end)
            .and_then(|_| self.engine.set_tempo(frames_per_quarter))
            .and_then(|_| self.engine.set_metronome(cfg));
        if let Err(e) = r {
            self.set_status(format!("Engine: {e}"), 4);
        }
    }

    /// The loop in force: the project's, or the bars the Smart Fill box is recording.
    pub(crate) fn loop_now(&self) -> (bool, Ticks, Ticks) {
        let tr = &self.doc.project().transport;
        match &self.smart.pass {
            Some(l) if l.looping => (true, l.start, l.end),
            Some(_) => (false, tr.loop_start, tr.loop_end),
            None => (tr.loop_enabled, tr.loop_start, tr.loop_end),
        }
    }

    pub fn toggle_loop(&mut self) {
        // The bars being recorded have a loop of their own.
        if let Some(l) = &mut self.smart.pass {
            l.looping = !l.looping;
            self.sync_loop_and_click();
            self.ui_dirty = true;
            return;
        }
        let tr = self.doc.project().transport.clone();
        self.set_loop(!tr.loop_enabled, tr.loop_start, tr.loop_end);
    }

    /// The song's loop range, and whether it is on. Not an undo step.
    pub(crate) fn set_loop(&mut self, enabled: bool, start: Ticks, end: Ticks) {
        match self.doc.set_loop(enabled, start, end) {
            Ok(()) => self.after_change(),
            Err(e) => self.set_status(format!("Loop: {e}"), 4),
        }
    }

    /// ⌘L: loop from `start` to `end`, or turn the loop off when it plays just that.
    pub(crate) fn toggle_loop_over(&mut self, start: Ticks, end: Ticks) {
        let t = &self.project().transport;
        let on = !(t.loop_enabled && (t.loop_start, t.loop_end) == (start, end));
        self.set_loop(on, start, end);
    }

    pub fn toggle_metronome(&mut self) {
        self.metronome_on = !self.metronome_on;
        self.sync_loop_and_click();
        self.ui_dirty = true;
    }

    /// Undo and redo wait while a MIDI pass records: they could change which
    /// instrument tracks are armed, and the pass records on the ones armed at its start.
    fn history_locked(&mut self) -> bool {
        if self.midi_in.pass.is_some() {
            self.set_status("Stop recording to undo or redo", 4);
            return true;
        }
        false
    }

    pub(crate) fn try_undo(&mut self) -> Result<bool, String> {
        if self.history_locked() {
            return Err("Stop recording to undo.".into());
        }
        self.synth.drop_gesture();
        self.auto.sel = None;
        let before = Placed::of(self.project(), self.pr_clip());
        match self.doc.undo() {
            Ok(true) => {
                self.after_change();
                self.select_changed(&before);
                Ok(true)
            }
            Ok(false) => Ok(false),
            Err(e) => {
                let msg = format!("Undo failed: {e}");
                self.set_status(msg.clone(), 4);
                Err(msg)
            }
        }
    }

    pub(crate) fn try_redo(&mut self) -> Result<bool, String> {
        if self.history_locked() {
            return Err("Stop recording to redo.".into());
        }
        self.synth.drop_gesture();
        self.auto.sel = None;
        let before = Placed::of(self.project(), self.pr_clip());
        match self.doc.redo() {
            Ok(true) => {
                self.after_change();
                self.select_changed(&before);
                Ok(true)
            }
            Ok(false) => Ok(false),
            Err(e) => {
                let msg = format!("Redo failed: {e}");
                self.set_status(msg.clone(), 4);
                Err(msg)
            }
        }
    }

    pub fn undo(&mut self) {
        let _ = self.try_undo();
    }

    pub fn redo(&mut self) {
        let _ = self.try_redo();
    }

    // ---------------------------------------------------------------- transport

    pub fn play_toggle(&mut self) {
        if !self.engine.device_running() {
            self.set_status("No audio device: playback unavailable (offline mode)", 4);
            return;
        }
        let r = if self.engine.transport().playing {
            self.pause_playback()
        } else {
            let from = play_from(self.settings.prefs.general.stop_in_place, self.play_start, self.paused, self.cue.take());
            self.paused = false;
            self.play_start = Some(match from {
                Some(start) if self.engine.seek(start).is_ok() => start,
                _ => self.engine.transport().position,
            });
            self.engine.play()
        };
        if let Err(e) = r {
            self.set_status(format!("Transport: {e}"), 4);
        }
        self.ui_dirty = true;
    }

    /// Playback stops where it is, and goes on from there.
    pub(crate) fn pause_playback(&mut self) -> Result<(), dstudio_engine::EngineError> {
        self.engine.pause()?;
        self.paused = true;
        self.cue = None;
        Ok(())
    }

    pub fn stop_return(&mut self) {
        if self.rec.recording {
            self.stop_recording();
        }
        if self.engine.stop().is_ok() {
            self.paused = false;
            self.cue = Some(0);
        }
        self.ui_dirty = true;
    }

    /// Position the user hears: transport position minus plugin delay
    /// compensation and output latency while playing (equal to the transport
    /// position when stopped). Used for the playhead and all readouts.
    pub fn audible_frames(&self) -> i64 {
        self.engine.audible_position().max(0)
    }

    pub fn playhead_ticks(&self) -> Ticks {
        self.project().frames_to_ticks(self.audible_frames(), self.rate)
    }

    /// The stopped transport's position and cue, to put back with [`Controller::restore_playhead`]
    /// (`None` while playing: the playhead moves on by itself).
    pub(crate) fn playhead_state(&self) -> Option<PlayheadState> {
        (!self.engine.transport().playing).then(|| PlayheadState { frame: self.audible_frames(), paused: self.paused, cue: self.cue })
    }

    pub(crate) fn restore_playhead(&mut self, st: PlayheadState) {
        if self.engine.transport().playing || self.engine.seek(st.frame).is_err() {
            return;
        }
        (self.paused, self.cue) = (st.paused, st.cue);
    }

    pub fn seek_beats(&mut self, beats: f64) {
        let ticks = (beats.max(0.0) * PPQ as f64).round() as Ticks;
        let frame = self.project().ticks_to_frames(ticks, self.rate);
        // Applied immediately when no device runs (engine ABI), else at the next block.
        if self.engine.seek(frame).is_ok() {
            self.paused = false;
            self.cue = Some(frame);
        }
    }

    // ---------------------------------------------------------------- track edits

    pub fn select_track(&mut self, id: TrackId) {
        // A track (header, strip, a new track) takes the selection from the chain's effects.
        self.devices.fx_sel.clear();
        self.files.focused = false;
        self.song_rows_deselect();
        self.ui_dirty |= !std::mem::take(&mut self.also_tracks).1.is_empty();
        if self.selected_track != Some(id) {
            self.selected_section = None;
            self.selected_track = Some(id);
            if let Some(c) = self.selected_clip
                && self.clip_track(c) != Some(id)
            {
                self.selected_clip = None;
                self.extra_clips.clear();
            }
            self.sel_peak_hold = 0.0;
            self.meter_disp = (0.0, 0.0);
            self.synth.drop_gesture();
            self.synth.menu = None;
            // Instrument tracks open their device (Devices tab) unless a clip is selected. The
            // master has nothing but devices to show.
            if self.selected_clip.is_none()
                && self.project().track(id).is_some_and(|t| matches!(t.kind, TrackKind::Instrument | TrackKind::Master))
            {
                self.bottom_tab = BottomTab::Devices;
                self.pr_sync_clip();
            }
            self.ui_dirty = true;
        }
    }

    pub fn add_audio_track(&mut self) -> Option<TrackId> {
        // After the ordinary tracks, before any return tracks.
        self.add_audio_track_at(None)
    }

    /// ⌘L with clips or a section selected: loop exactly that span. Again: turn the loop off.
    pub fn loop_selection(&mut self) {
        let p = self.project();
        let span = if let Some(i) = self.selected_section.and_then(|s| p.section_index(s)) {
            let start = p.section_start(i);
            Some((start, start + p.sections[i].length))
        } else {
            let spans = self.selected_clips().into_iter().filter_map(|id| {
                p.midi_clip(id).map(|m| (m.start, m.end())).or_else(|| p.clip(id).map(|c| (c.start, c.start + p.clip_length_ticks(c))))
            });
            spans.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        };
        let Some((start, end)) = span.filter(|(s, e)| e > s) else {
            self.toggle_loop();
            return;
        };
        self.toggle_loop_over(start, end);
    }

    pub fn delete_selection(&mut self) {
        if let Some(s) = self.selected_section.filter(|s| self.project().section_index(*s).is_some()) {
            self.delete_section(s);
        } else if !self.extra_clips.is_empty() {
            self.delete_clips();
        } else if let Some(c) = self.selected_clip {
            if self.shown_clip == Some(c) {
                return;
            }
            self.selected_clip = None;
            let before = self.automation_under(&[c]);
            let cmd = if self.project().find_midi_clip(c).is_some() {
                Command::RemoveMidiClip { clip: c }
            } else {
                Command::RemoveClip { clip: c }
            };
            if self.execute(cmd) {
                self.automation_deleted(before);
            }
        } else {
            self.delete_tracks();
        }
    }

    pub fn toggle_mute(&mut self, id: TrackId) {
        if id == TrackId::MASTER {
            return self.toggle_master_mute();
        }
        if let Some(t) = self.project().track(id) {
            let mute = !t.mute;
            // An active Mute lane decides (written while armed and playing).
            if self.auto_switch(Some(id), dstudio_core::AutomationTarget::Mute, t.mute) {
                return;
            }
            self.execute(Command::SetTrackMute { track: id, mute });
        }
    }

    /// Rename a track (double-click its name). Surrounding spaces are dropped; an empty or
    /// unchanged name leaves the track as it was (an untouched field keeps a loaded name's own
    /// spaces too).
    pub fn rename_track(&mut self, id: TrackId, name: &str) {
        self.rename_draft = None;
        let raw = name;
        let name = name.trim();
        if name.is_empty() || self.project().track(id).is_none_or(|t| t.name == raw || t.name == name) {
            self.ui_dirty = true;
            return;
        }
        self.execute(Command::RenameTrack { track: id, name: name.to_string() });
    }

    /// Keyboard rename (track.rename): open the selected track's name field in its header row,
    /// scrolled into view.
    pub fn open_rename_field(&mut self) {
        let Some(id) = self.selected_track else { return };
        if self.project().track_index(id).is_none() {
            return;
        }
        self.reveal_track(id);
        self.rename_open_epoch += 1;
        self.ui_dirty = true;
    }

    /// Scroll the timeline vertically so track `id`'s row (or, for a row taller than the lanes,
    /// its middle) is in view.
    pub(crate) fn reveal_track(&mut self, id: TrackId) {
        let Some(i) = self.project().track_index(id) else { return };
        if self.view.is_pinned(i) {
            return; // A pinned return row is always in view.
        }
        let (top, h) = (self.view.track_offset(i), self.view.pitch(i));
        // The scrolling lanes end at the pinned band (return rows and master).
        let visible = self.lanes_size.1 - self.view.tracks_top() - self.view.footer_h();
        let y = self.view.scroll_y as f32;
        if h > visible {
            // Taller than the lanes: the header's controls (the name field with them) sit around
            // the row's middle, so centre that.
            self.view.scroll_y = (top + h / 2.0 - visible / 2.0).max(0.0) as f64;
        } else if top < y {
            self.view.scroll_y = top as f64;
        } else if top + h > y + visible {
            self.view.scroll_y = (top + h - visible).max(0.0) as f64;
        }
        self.view.clamp_scroll(self.project().tracks.len(), self.lanes_size.1);
    }

    /// Commit a name typed in a field that is about to disappear with its panel; true when there was one.
    fn commit_rename_draft(&mut self) -> bool {
        let Some((id, name)) = self.rename_draft.take() else { return false };
        self.rename_track(id, &name);
        true
    }

    pub fn toggle_solo(&mut self, id: TrackId) {
        if let Some(t) = self.project().track(id).filter(|t| !t.is_master()) {
            let solo = !t.solo;
            self.execute(Command::SetTrackSolo { track: id, solo });
        }
    }

    /// Continuous drags: the core coalesces consecutive SetTrackGain/Pan for one target.
    pub fn set_track_gain(&mut self, id: TrackId, gain: f32) {
        if id == TrackId::MASTER {
            return self.set_master_gain(gain);
        }
        let gain = gain.clamp(0.0, dstudio_core::command::MAX_GAIN);
        if self.auto_intercept(Some(id), dstudio_core::AutomationTarget::Volume, gain_to_db(gain)) {
            return;
        }
        if self.project().track(id).map(|t| (t.gain - gain).abs() > 1e-7).unwrap_or(false) {
            self.execute(Command::SetTrackGain { track: id, gain });
        }
    }

    pub fn set_track_pan(&mut self, id: TrackId, pan: f32) {
        let pan = (pan.clamp(-1.0, 1.0) * 100.0).round() / 100.0;
        if self.auto_intercept(Some(id), dstudio_core::AutomationTarget::Pan, pan) {
            return;
        }
        if self.project().track(id).map(|t| (t.pan - pan).abs() > 1e-7).unwrap_or(false) {
            self.execute(Command::SetTrackPan { track: id, pan });
        }
    }

    /// Channel-strip trim in dB, in 0.1 dB steps. A held knob drag is one undo step
    /// (sealed by [Self::strip_gesture_end]).
    pub fn set_track_trim(&mut self, id: TrackId, db: f32) -> bool {
        let (lo, hi) = dstudio_core::Track::TRIM_RANGE_DB;
        let db = (db.clamp(lo, hi) * 10.0).round() / 10.0;
        if self.auto_intercept(Some(id), dstudio_core::AutomationTarget::Trim, db) {
            return false;
        }
        if self.project().track(id).is_none_or(|t| t.trim_db == db) {
            return false;
        }
        let ok = self.execute(Command::SetTrackTrim { track: id, trim_db: db });
        if ok {
            self.doc.hold_coalescing();
        }
        ok
    }

    /// Channel-strip width (0..2, 1 = unchanged) in 1 % steps; one held drag is one undo step.
    pub fn set_track_width(&mut self, id: TrackId, width: f32) -> bool {
        let (lo, hi) = dstudio_core::Track::WIDTH_RANGE;
        let width = (width.clamp(lo, hi) * 100.0).round() / 100.0;
        if self.auto_intercept(Some(id), dstudio_core::AutomationTarget::Width, width) {
            return false;
        }
        if self.project().track(id).is_none_or(|t| t.width == width) {
            return false;
        }
        let ok = self.execute(Command::SetTrackWidth { track: id, width });
        if ok {
            self.doc.hold_coalescing();
        }
        ok
    }

    pub fn toggle_track_mono(&mut self, id: TrackId) -> bool {
        let Some(old) = self.project().track(id).map(|t| t.mono) else { return false };
        if self.auto_switch(Some(id), dstudio_core::AutomationTarget::Mono, old) {
            return false;
        }
        self.execute(Command::SetTrackMono { track: id, mono: !old })
    }

    /// A trim or width knob was released: the next drag is a new undo step.
    pub fn strip_gesture_end(&mut self) {
        self.auto_write_end(|w| matches!(w.target, dstudio_core::AutomationTarget::Trim | dstudio_core::AutomationTarget::Width));
        self.doc.seal_coalescing();
    }

    pub fn set_master_gain(&mut self, gain: f32) {
        if self.auto_intercept(None, dstudio_core::AutomationTarget::Volume, gain_to_db(gain)) {
            return;
        }
        if (self.project().master.gain - gain).abs() > 1e-7 {
            self.execute(Command::SetMasterGain { gain });
        }
    }

    /// The master strip's M: silences the whole mix (the fader keeps its value). Undoable.
    pub fn toggle_master_mute(&mut self) {
        let mute = !self.project().master.mute;
        self.execute(Command::SetMasterMute { mute });
    }

    // ---------------------------------------------------------------- mixer

    /// The mixer button: the mixer or the clip and devices panel. Over a panel that is shut to
    /// its tab row it opens the mixer.
    pub fn toggle_mixer(&mut self) {
        self.mixer_open = !self.mixer_open || self.bottom_collapsed();
        if self.bottom_collapsed() {
            self.toggle_bottom_collapse();
        }
        self.ballistics.reset_hold();
        self.ui_dirty = true;
    }

    /// The mixer's key: opens the mixer, and shuts the panel while it shows.
    pub fn mixer_key(&mut self) {
        if self.mixer_open && !self.bottom_collapsed() { self.toggle_bottom_collapse() } else { self.toggle_mixer() }
    }

    /// Mixer strip fader (0 = +6 dB at the top .. 1 = −∞): same coalesced SetTrackGain as the headers.
    pub fn set_mixer_fader(&mut self, id: TrackId, f: f32) {
        self.set_linked_gain(id, db_to_gain(db_from_fader(f)));
    }

    /// A value typed over a channel control: 0 volume, 1 pan, 3 trim, 4 width. Text that is no
    /// value changes nothing.
    pub fn strip_text(&mut self, id: TrackId, control: i32, text: &str) {
        match control {
            0 => {
                if let Some(db) = parse_db_text(text) {
                    self.set_linked_gain(id, db_to_gain(db));
                }
            }
            1 => {
                if let Some(pan) = parse_pan_text(text) {
                    self.set_linked_pan(id, pan);
                }
            }
            3 => {
                if let Some(db) = parse_db_text(text).filter(|db| db.is_finite()) {
                    self.set_track_trim(id, db);
                }
            }
            4 => {
                if let Ok(percent) = text.trim().trim_end_matches('%').trim_end().parse::<f32>() {
                    self.set_track_width(id, percent / 100.0);
                }
            }
            _ => {}
        }
        self.linked_drag_end();
        self.strip_gesture_end();
    }

    /// Master strip fader: SetMasterGain (coalesced).
    pub fn set_master_fader(&mut self, f: f32) {
        self.set_master_gain(db_to_gain(db_from_fader(f)).min(dstudio_core::command::MAX_GAIN));
    }

    /// Review only: every track and the master clipped 2 s ago and have played at about −12 dB since.
    pub fn review_meter_clip(&mut self) {
        let now = Instant::now();
        let Some(t0) = now.checked_sub(Duration::from_secs(2)) else { return };
        let ids: Vec<u64> = std::iter::once(MASTER_METER_ID).chain(self.project().tracks.iter().map(|t| t.id.0)).collect();
        let at = |g: f32| ids.iter().map(|&id| Meter { track_id: id, peak_l: g, peak_r: g * 0.9 }).collect::<Vec<_>>();
        self.ballistics.update_at(t0, &at(1.3));
        for i in 1..=20 {
            self.ballistics.update_at(t0 + Duration::from_millis(100 * i), &at(0.25));
        }
    }

    pub fn reset_peaks(&mut self) {
        self.ballistics.reset_hold();
        self.sel_peak_hold = 0.0;
    }

    // ---------------------------------------------------------------- import / persistence

    /// Import on worker threads; clips land at `at` (default: the playhead).
    pub fn import_files(&mut self, paths: Vec<PathBuf>, target: ImportTarget, at: Option<Ticks>) {
        let at = at.unwrap_or_else(|| self.playhead_ticks());
        let doc_epoch = self.doc_epoch;
        let target = self.resolve_target(target);
        let more = if let ImportTarget::NewInGroup(_) = target { target } else { ImportTarget::NewTrack };
        for (i, path) in paths.into_iter().enumerate() {
            let engine = self.engine.clone();
            let tx = self.jobs_tx.clone();
            // Additional files go to new tracks so they line up at the playhead.
            let target = if i == 0 || matches!(target, ImportTarget::DeviceSample { .. }) { target } else { more };
            let analyse = self.import_analysis_rate(target);
            self.pending_jobs += 1;
            std::thread::Builder::new()
                .name("import".into())
                .spawn(move || {
                    let result = load_import(&engine, &path, analyse);
                    let _ = tx.send(JobResult::Imported { path, target, at, doc_epoch, result });
                })
                .expect("spawn import thread");
        }
        self.set_status("Importing…", 30);
    }

    fn resolve_target(&self, target: ImportTarget) -> ImportTarget {
        match target {
            ImportTarget::Selected => self.selected_audio_track().map_or(ImportTarget::NewTrack, ImportTarget::Track),
            t => t,
        }
    }

    /// The rate to analyse an imported clip's tempo at, when imports are warped automatically.
    fn import_analysis_rate(&self, target: ImportTarget) -> Option<f64> {
        let clip = !matches!(target, ImportTarget::DeviceSample { .. });
        (clip && self.settings.prefs.general.auto_warp_imports).then_some(self.rate)
    }

    /// Import `paths` one after the other on one track, the first at `at` (default: the playhead).
    /// One undo step.
    pub(crate) fn import_in_a_row(&mut self, paths: Vec<PathBuf>, target: ImportTarget, at: Option<Ticks>) {
        let at = at.unwrap_or_else(|| self.playhead_ticks());
        let (doc_epoch, target) = (self.doc_epoch, self.resolve_target(target));
        let (engine, tx, analyse) = (self.engine.clone(), self.jobs_tx.clone(), self.import_analysis_rate(target));
        self.pending_jobs += 1;
        std::thread::Builder::new()
            .name("import".into())
            .spawn(move || {
                let files = paths.into_iter().map(|p| (load_import(&engine, &p, analyse), p)).map(|(r, p)| (p, r)).collect();
                let _ = tx.send(JobResult::ImportedRow { target, at, doc_epoch, files });
            })
            .expect("spawn import thread");
        self.set_status("Importing…", 30);
    }

    /// The selected track if it is an audio track, else the first audio track.
    fn selected_audio_track(&self) -> Option<TrackId> {
        let p = self.project();
        self.selected_track
            .and_then(|t| p.track(t))
            .filter(|t| t.kind == TrackKind::Audio)
            .or_else(|| p.tracks.iter().find(|t| t.kind == TrackKind::Audio))
            .map(|t| t.id)
    }

    /// Drain finished background jobs (called from a UI timer and each frame).
    /// Returns true if a clip render was in progress or a job or AI app call was handled.
    pub fn poll_jobs(&mut self) -> bool {
        // Read before the tick, which can end the render (a plugin failed to load).
        let mut worked = self.clip_render.busy();
        self.clip_render_tick();
        if !self.dropped.is_empty() {
            worked = true;
            let paths = std::mem::take(&mut self.dropped);
            self.drop_files(paths);
        }
        while let Ok(job) = self.jobs_rx.try_recv() {
            worked = true;
            // AI app calls arrive on this channel too but were never counted as jobs.
            if !matches!(job, JobResult::Mcp(_)) {
                self.pending_jobs = self.pending_jobs.saturating_sub(1);
            }
            match job {
                JobResult::Imported { doc_epoch, result: Ok(Imported { info, .. }), .. } if doc_epoch != self.doc_epoch => {
                    // Started in a project that has since been closed: its target
                    // track id could name a track in the new project.
                    let _ = self.engine.release_asset(info.asset_id);
                }
                JobResult::Imported { doc_epoch, .. } if doc_epoch != self.doc_epoch => {}
                JobResult::Imported { path, target, at, result, .. } => match result {
                    Ok(file) => self.finish_import(vec![(path, file)], target, at),
                    Err(e) => self.set_status(format!("Import failed: {e}"), 6),
                },
                JobResult::ImportedRow { target, at, doc_epoch, files } => {
                    let (mut loaded, mut failed) = (Vec::new(), None);
                    for (path, file) in files {
                        match file {
                            Ok(file) if doc_epoch != self.doc_epoch => {
                                let _ = self.engine.release_asset(file.info.asset_id);
                            }
                            Ok(file) => loaded.push((path, file)),
                            Err(e) => failed = Some(e),
                        }
                    }
                    if !loaded.is_empty() {
                        self.finish_import(loaded, target, at);
                    }
                    if let Some(e) = failed.filter(|_| doc_epoch == self.doc_epoch) {
                        self.set_status(format!("Import failed: {e}"), 6);
                    }
                }
                JobResult::Assistant { started, mode, result } => self.finish_assistant(started, mode, result),
                JobResult::Rated(result) => self.finish_rating(result),
                JobResult::Mcp(call) => self.mcp_call(call),
                JobResult::Feedback(result) => self.finish_feedback(result),
                JobResult::UpdateChecked(result) => self.finish_update_check(result),
                JobResult::CrashReport(result) => self.finish_crash_report(result),
                JobResult::Recorded { doc_epoch, takes, midi, end } => self.finish_recorded(doc_epoch, takes, midi, end),
                JobResult::TestTone(r) => self.finish_test_tone(r),
                JobResult::PluginScan(r) => self.finish_plugin_scan(r),
                JobResult::Onsets { engine_asset, result, tempo } => self.finish_onsets(engine_asset, result, tempo),
                JobResult::Auditioned { path, result } => self.finish_audition(path, result),
                JobResult::Measured { path, result } => self.finish_measure(path, result),
                JobResult::Collected { dir, doc_epoch, result } => self.finish_collect(&dir, doc_epoch, result),
                JobResult::TemplateSaved { name, result } => self.finish_template(&name, result),
                JobResult::ClipRendered(r) => self.finish_clip_render(*r),
                JobResult::Heard(r) => self.finish_listening(r),
                JobResult::Voice(r) => self.finish_voice(r),
                JobResult::Download(what, r) => self.finish_download(what, r),
                JobResult::LiveSet(job) => self.finish_live_set(*job),
                JobResult::Relinked { doc_epoch, folder, found } => self.finish_relink(doc_epoch, &folder, found),
                JobResult::Reloaded { asset, doc_epoch, result } => {
                    if doc_epoch != self.doc_epoch {
                        if let Ok((info, _)) = result {
                            let _ = self.engine.release_asset(info.asset_id);
                        }
                        continue;
                    }
                    match result {
                        Ok((info, pyr)) => {
                            self.peaks.insert(info.asset_id, pyr);
                            self.asset_map.insert(asset, info.asset_id);
                            self.publish();
                            self.ui_dirty = true;
                        }
                        Err(e) => self.set_status(format!("Missing media: {e}"), 6),
                    }
                }
            }
            if self.pending_jobs == 0 && self.status.as_ref().is_some_and(|s| s.0.starts_with("Importing") || s.0.starts_with("Loading")) {
                self.status = None;
                self.ui_dirty = true;
            }
        }
        worked
    }

    /// Loaded files as clips one after the other from `at`, in one undo step (or one file as a
    /// device's sample).
    fn finish_import(&mut self, files: Vec<(PathBuf, Imported)>, target: ImportTarget, at: Ticks) {
        let p = self.project();
        let mut next = p.next_id;
        let mut alloc = || {
            let id = next;
            next += 1;
            id
        };
        let rate = self.rate;
        let stem = |path: &Path, or: &str| path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| or.into());
        let asset_of = |id: AssetId, path: &Path, info: &AssetInfo| Asset {
            id,
            relative_path: None,
            absolute_path: std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()).to_string_lossy().into_owned(),
            sample_rate: info.source_sample_rate,
            channels: info.channels,
            frames: (info.frames as f64 * info.source_sample_rate / rate).round().max(1.0) as u64,
        };
        if let ImportTarget::DeviceSample { device, slot, next_free } = target {
            let asset_id = AssetId(alloc());
            for (path, Imported { info, peaks, .. }) in files {
                let asset = asset_of(asset_id, &path, &info);
                self.peaks.insert(info.asset_id, peaks);
                self.asset_map.insert(asset_id, info.asset_id);
                if !self.finish_device_sample(asset, stem(&path, "Sample"), device, slot, next_free) {
                    self.asset_map.remove(&asset_id);
                    let _ = self.engine.release_asset(info.asset_id);
                }
            }
            self.ui_dirty = true;
            return;
        }
        let mut cmds = Vec::new();
        let ids: Vec<AssetId> = files.iter().map(|_| AssetId(alloc())).collect();
        let existing = match target {
            ImportTarget::DeviceSample { .. } | ImportTarget::NewTrack | ImportTarget::NewInGroup(_) => None,
            ImportTarget::Selected => self.selected_audio_track(),
            ImportTarget::Track(t) => p.track(t).filter(|t| t.kind == TrackKind::Audio).map(|t| t.id),
        };
        let track_id = existing.unwrap_or_else(|| {
            let id = TrackId(alloc());
            let mut track = Track::new(id, TrackKind::Audio, "Audio", next_track_color(p));
            let mut index = None;
            if let ImportTarget::NewInGroup(g) = target
                && p.track(g).is_some()
            {
                index = Some(p.group_end(g));
                track.output = Some(g);
            }
            cmds.push(Command::AddTrack { index, track });
            id
        });
        let (mut start, mut clip_id) = (at.max(0), None);
        // Where the next file starts: a project that has the asset knows how long its clip is.
        let mut sizes = (files.len() > 1).then(|| p.clone());
        for ((path, Imported { info, analysis, .. }), &asset_id) in files.iter().zip(&ids) {
            let asset = asset_of(asset_id, path, info);
            // Imported audio whose tempo is known follows the project's.
            let warp = match analysis.as_ref().and_then(|a| a.tempo) {
                Some(original_bpm) => dstudio_core::ClipWarp { enabled: true, original_bpm, ..Default::default() },
                None => Default::default(),
            };
            let id = ClipId(alloc());
            clip_id = Some(id);
            let clip = Clip {
                id,
                asset: asset_id,
                name: stem(path, "Audio"),
                start,
                source_offset: 0,
                source_length: asset.frames,
                gain: 1.0,
                warp,
                disabled: false,
                clip_loop: None,
                fades: Default::default(),
                takes: Vec::new(),
                comp: Vec::new(),
            };
            if let Some(p) = &mut sizes {
                p.assets.push(asset.clone());
                start += p.clip_length_ticks(&clip).max(1);
            }
            cmds.push(Command::AddAsset { asset });
            cmds.push(Command::AddClip { track: track_id, clip });
        }
        // Engine assets must be known before the snapshot is published.
        let mut analysed = Vec::new();
        for ((_, Imported { info, peaks, analysis }), &asset_id) in files.into_iter().zip(&ids) {
            self.peaks.insert(info.asset_id, peaks);
            self.asset_map.insert(asset_id, info.asset_id);
            analysed.extend(analysis.map(|a| (info.asset_id, a)));
        }
        if self.execute_over(Command::Batch { label: "Import Audio".into(), commands: cmds }) {
            self.selected_track = Some(track_id);
            self.selected_clip = clip_id;
            self.extra_clips.clear();
            for (engine_asset, a) in analysed {
                self.finish_onsets(engine_asset, a.onsets, a.tempo);
            }
            self.ui_dirty = true;
        } else {
            for id in ids {
                if let Some(ea) = self.asset_map.remove(&id) {
                    let _ = self.engine.release_asset(ea);
                }
            }
        }
    }

    /// Retires every live plugin instance, failed-load entry, built-in DSP
    /// instance, and synth/MIDI track state in the engine before loading a new
    /// project (`H3`), so colliding `DeviceId`s never reuse old state.
    fn retire_live_session(&mut self) {
        let _ = self.engine.publish(&snapshot::SessionSnapshot {
            tracks: Vec::new(),
            master_gain: 1.0,
            master_automation: Vec::new(),
            device_assets: HashMap::new(),
            tempo: Vec::new(),
            click_quarters: 1.0,
        });
        self.devices.load_errors.clear();
        self.published_rev = None;
    }

    /// Start over with `project` (no undo history). Used by `--state` setups.
    pub fn replace_project(&mut self, project: Project) {
        self.close_all_editors();
        self.retire_live_session();
        self.route_menu_close(); // its items name tracks of the old project
        self.menu_close(); // so do the track, lane and Add track menus
        self.onsets.clear();
        self.tempos.clear();
        self.doc_epoch += 1;
        self.auto.reset_project_state();
        self.tf.reset_project_gestures();
        self.rename_draft = None;
        self.bottom_restore.clear();
        self.doc = Document::new(project);
        self.assistant_set_chat(Default::default());
        self.devices.modu.bases_pending = true;
        self.selected_track = self.project().tracks.first().map(|t| t.id);
        self.selected_clip = None;
        self.extra_clips.clear();
        self.published_rev = None;
        self.after_change();
    }

    /// What Save and the autosave backup both do before writing the project: pull the state
    /// that lives outside the model into it (no undo step). Plugin instances own their state,
    /// and modulated parameters keep their unmodulated base in the engine.
    pub(crate) fn prepare_for_save(&mut self) {
        let states = self.engine.plugin_states();
        self.doc.sync_device_states(&states);
        let bases = self.mod_bases_now();
        self.doc.sync_mod_bases(&bases);
    }

    pub fn save_to(&mut self, dir: &Path) {
        self.prepare_for_save();
        if let Some(name) = project_name_of(dir) {
            self.doc.set_project_name(&name);
        }
        // Takes and renders made before the first save are in the temp folder: bring them in.
        let paths: Vec<String> = self.project().assets.iter().map(|a| a.absolute_path.clone()).collect();
        let (mut moved, mut failed) = crate::unsaved_media::adopt(&self.unsaved_root, &paths, dir);
        let temp = crate::unsaved_media::temp_root();
        if self.unsaved_root != temp {
            // Sound previews, and takes a version before 0.5 left there (a recovered backup).
            let (more, more_failed) = crate::unsaved_media::adopt(&temp, &paths, dir);
            moved.extend(more);
            failed.extend(more_failed);
        }
        // A project started from a template takes copies of the template's audio.
        if let Some(templates) = &self.templates.dir {
            let (more, more_failed) = crate::unsaved_media::adopt(templates, &paths, dir);
            moved.extend(more);
            failed.extend(more_failed);
        }
        for (from, to) in &moved {
            self.doc.relocate_asset_file(from, to);
        }
        match persist::save(self.project(), dir) {
            Ok(()) => {
                self.doc.mark_saved();
                // The backup is older than what was just saved: it goes now, not at the next
                // timer tick, so a crash in between can't offer it over the save.
                self.autosave_saved();
                self.project_dir = Some(dir.to_path_buf());
                self.remember_recent(dir);
                self.chat_save(dir);
                match (moved.len(), failed.first()) {
                    (_, Some(why)) => {
                        self.set_status(format!("Saved {}, but a recording stayed in the temp folder: {why}", dir.display()), 8)
                    }
                    (0, None) => self.set_status(format!("Saved {}", dir.display()), 3),
                    (n, None) => {
                        self.set_status(format!("Saved {} and moved {n} unsaved recording(s) into its media folder", dir.display()), 4)
                    }
                }
                self.files_refresh();
            }
            Err(e) => self.set_status(format!("Save failed: {e}"), 6),
        }
    }

    /// The title bar's rename field: `name` for the project. A saved project's folder is renamed
    /// on disk (`<name>.dsproj` next to it) and its media, Open Recent and the window follow; an
    /// unsaved one keeps the name for its first save. Not an undo step (it is a file operation).
    /// A name that can't be used, or a rename that fails, says why and changes nothing.
    pub fn rename_project(&mut self, name: &str) -> bool {
        let name = name.trim();
        if let Err(why) = check_project_name(name) {
            self.set_status(format!("Can't rename the project: {why}"), 5);
            return false;
        }
        let Some(old) = self.project_dir.clone() else {
            self.doc.set_project_name(name);
            self.ui_dirty = true;
            return true;
        };
        if project_name_of(&old).as_deref() == Some(name) {
            return true;
        }
        let new = old.with_file_name(format!("{name}.{}", persist::EXTENSION));
        // A case-only change on a case-insensitive disk names the same folder: still a rename.
        let same_folder = std::fs::canonicalize(&new).ok().zip(std::fs::canonicalize(&old).ok()).is_some_and(|(a, b)| a == b);
        if new.exists() && !same_folder {
            self.set_status(format!("Can't rename the project: \"{name}\" already exists in that folder"), 5);
            return false;
        }
        if let Err(e) = std::fs::rename(&old, &new) {
            self.set_status(format!("Can't rename the project: {e}"), 5);
            return false;
        }
        let (old_abs, new_abs) =
            (std::fs::canonicalize(&new).map(|n| n.with_file_name(old.file_name().unwrap_or_default())), std::fs::canonicalize(&new));
        self.doc.relocate_media(&old, &new);
        if let (Ok(o), Ok(n)) = (old_abs, new_abs) {
            self.doc.relocate_media(&o, &n);
        }
        self.doc.set_project_name(name);
        self.project_dir = Some(new.clone());
        let old_s = old.to_string_lossy().into_owned();
        if let Some(i) = self.settings.prefs.recent_projects.iter().position(|p| *p == old_s) {
            self.settings.prefs.recent_projects.remove(i);
            if i < self.settings.prefs.recent_resolved.len() {
                self.settings.prefs.recent_resolved.remove(i);
            }
        }
        self.remember_recent(&new);
        self.files_refresh();
        self.set_status(format!("Renamed the project to {name}"), 3);
        self.ui_dirty = true;
        true
    }

    /// Open the project in `dir`; false (with a status message) when it can't be read.
    pub fn open(&mut self, dir: &Path) -> bool {
        let loaded = match persist::load(dir) {
            Ok(l) => l,
            Err(e) => {
                self.set_status(format!("Open failed: {e}"), 6);
                return false;
            }
        };
        self.stop_return();
        self.close_all_editors();
        self.retire_live_session();
        self.route_menu_close(); // its items name tracks of the old project
        self.menu_close(); // so do the track, lane and Add track menus
        for ea in self.drain_engine_assets() {
            let _ = self.engine.release_asset(ea);
        }
        self.onsets.clear();
        self.tempos.clear();
        self.doc_epoch += 1;
        self.auto.reset_project_state();
        self.tf.reset_project_gestures();
        self.rename_draft = None;
        self.bottom_restore.clear();
        self.doc = Document::new(loaded.project);
        self.assistant_set_chat(crate::assistant::chat_file::load(dir));
        self.devices.modu.bases_pending = true;
        if crate::collect::is_template(self.templates.dir.as_deref(), dir) {
            self.detach_template();
        } else {
            self.project_dir = Some(dir.to_path_buf());
            self.remember_recent(dir);
        }
        self.selected_track = self.project().tracks.first().map(|t| t.id);
        self.selected_clip = None;
        self.extra_clips.clear();
        self.view = View::default();
        self.published_rev = None;
        self.after_change();
        if self.published_rev.is_none() {
            let _ = self.engine.publish(&snapshot::SessionSnapshot {
                tracks: Vec::new(),
                master_gain: 1.0,
                master_automation: Vec::new(),
                device_assets: HashMap::new(),
                tempo: Vec::new(),
                click_quarters: 1.0,
            });
        }
        self.devices_after_open();
        let missing: std::collections::HashSet<String> = loaded.missing_media.iter().cloned().collect();
        self.asset_paths.clear();
        self.relink = Default::default();
        for a in self.project().assets.clone() {
            if missing.contains(&a.absolute_path) {
                self.asset_paths.insert(a.id, a.absolute_path.clone());
            } else {
                self.load_asset(&a);
            }
        }
        if !missing.is_empty() {
            self.relink_show(&loaded.missing_media);
        } else if self.pending_jobs > 0 {
            self.set_background_status("Loading media…", 30);
        }
        true
    }

    /// Load a project asset into the engine on a worker thread (finishes in `poll_jobs`).
    pub(crate) fn load_asset(&mut self, a: &Asset) {
        let engine = self.engine.clone();
        let tx = self.jobs_tx.clone();
        let epoch = self.doc_epoch;
        let (id, path) = (a.id, a.absolute_path.clone());
        self.asset_paths.insert(id, path.clone());
        self.pending_jobs += 1;
        std::thread::spawn(move || {
            let result = load_and_analyse(&engine, Path::new(&path));
            let _ = tx.send(JobResult::Reloaded { asset: id, doc_epoch: epoch, result });
        });
    }

    // ---------------------------------------------------------------- view

    pub fn scroll(&mut self, dx: f32, dy: f32, x: f32, zoom: bool) {
        if zoom {
            self.view.zoom_at((dy as f64 * 0.01).exp(), x);
        } else {
            self.view.start_beats -= dx as f64 / self.view.px_per_beat;
            self.view.scroll_y -= dy as f64;
            self.view.clamp();
        }
        let n = self.lane_tracks();
        self.view.clamp_scroll(n, self.lanes_size.1);
    }

    // ---------------------------------------------------------------- lane gestures

    fn beats_per_bar(&self) -> f64 {
        self.project().ticks_per_bar() as f64 / PPQ as f64
    }

    pub(crate) fn ruler_steps(&self) -> timeline::RulerSteps {
        let beat_len = 4.0 / self.project().transport.time_signature.denominator as f64;
        timeline::RulerSteps::new(self.view.px_per_beat, self.beats_per_bar(), beat_len, self.snap.grid)
    }

    pub fn hover(&self, x: f32, y: f32) -> i32 {
        if let Some(Drag::LoopRegion { zone, .. }) = self.drag {
            return match zone {
                Zone::Left | Zone::Right => 1,
                Zone::Body | Zone::Title => 2,
            };
        }
        if let Some(zone) = timeline::loop_bar_hit(&self.view, self.loop_beats(), x, y) {
            return match zone {
                Zone::Left | Zone::Right => 1,
                Zone::Body | Zone::Title => 2,
            };
        }
        if self.auto.shown && y >= self.view.tracks_top() {
            return 0;
        }
        if self.over_takes(x, y) {
            return 0;
        }
        let grip = self.fade_drag.map(|d| d.grip).or_else(|| Some(timeline::fade_hit(&self.view, &self.clip_vis, x, y)?.1));
        if let Some(grip) = grip {
            return if grip.curve { 3 } else { 1 };
        }
        match timeline::hit_test(&self.view, self.lanes_size, self.lane_tracks(), &self.clip_vis, x, y) {
            Hit::Clip { zone: Zone::Left | Zone::Right, .. } => 1,
            Hit::Clip { zone: Zone::Title, .. } => 2,
            _ => 0,
        }
    }

    /// Cancels an active arrangement loop-bar drag (Escape).
    pub fn cancel_loop_drag(&mut self) -> bool {
        if matches!(self.drag, Some(Drag::LoopRegion { .. })) {
            self.drag = None;
            self.ui_dirty = true;
            return true;
        }
        false
    }

    /// Current loop region in beats, reflecting any live drag preview on the ruler bar.
    pub(crate) fn loop_beats(&self) -> (f64, f64) {
        if let Some(Drag::LoopRegion { cur, .. }) = self.drag {
            (cur.0 as f64 / PPQ as f64, cur.1 as f64 / PPQ as f64)
        } else {
            let (_, start, end) = self.loop_now();
            (start as f64 / PPQ as f64, end as f64 / PPQ as f64)
        }
    }

    /// The clip's loop when it is on, else a new one around the whole clip (the top-right
    /// corner drag turns looping on).
    pub(crate) fn loop_or_whole(&self, c: &dstudio_core::Clip) -> dstudio_core::model::AudioLoop {
        c.clip_loop.filter(|l| l.on).unwrap_or_else(|| {
            let content = self.project().content_length_ticks(c);
            dstudio_core::model::AudioLoop { on: true, start: 0, end: content, length: content }
        })
    }

    /// A ⇧-drag time-stretch can start on this audio clip: its length (ticks) and start. Not
    /// while it loops (its edge sets the loop length then) or with warp off but warp markers
    /// kept (turning warp on would move them).
    fn stretch_start(&self, id: ClipId) -> Option<(Ticks, Ticks)> {
        let p = self.project();
        let c = p.clip(id)?;
        if c.clip_loop.is_some_and(|l| l.on) || (!c.warp.enabled && !c.warp.markers.is_empty()) {
            return None;
        }
        Some((p.content_length_ticks(c), c.start))
    }

    /// The clip's warp stretched from `orig` to `cur` ticks: the speed scales by orig / cur.
    /// With warp off it is turned on first at the tempo that keeps the clip's length.
    pub(crate) fn stretched_warp(&self, c: &dstudio_core::Clip, orig: Ticks, cur: Ticks) -> Option<dstudio_core::warp::ClipWarp> {
        use dstudio_core::warp::{MAX_ORIGINAL_BPM, MAX_SPEED, MIN_ORIGINAL_BPM, MIN_SPEED};
        if cur <= 0 || orig <= 0 {
            return None;
        }
        let mut w = c.warp.clone();
        if !w.enabled {
            if !w.markers.is_empty() {
                return None;
            }
            w.original_bpm = (self.project().bpm_at(c.start) / w.varispeed()).clamp(MIN_ORIGINAL_BPM, MAX_ORIGINAL_BPM);
            w.speed = 1.0;
            w.enabled = true;
        }
        w.speed = (w.speed * orig as f64 / cur as f64).clamp(MIN_SPEED, MAX_SPEED);
        Some(w)
    }

    fn clip_region(&self, id: ClipId) -> Option<(TrackId, Ticks, u64, u64, f64, u64)> {
        let p = self.project();
        let (ti, ci) = p.find_clip(id)?;
        let c = &p.tracks[ti].clips[ci];
        let a = p.asset(c.asset)?;
        Some((p.tracks[ti].id, c.start, c.source_offset, c.source_length, a.sample_rate, a.frames))
    }

    /// Lane pointer with modifiers: automation rows take it while lanes are shown.
    pub fn pointer_mods(&mut self, kind: i32, x: f32, y: f32, shift: bool, alt: bool) {
        if self.drag.is_none() && self.section_pointer(kind, x, y) {
            return;
        }
        if kind == 0 && self.selected_section.take().is_some() {
            self.ui_dirty = true;
        }
        if self.drag.is_none() && self.auto_pointer(kind, x, y, shift, alt) {
            return;
        }
        // Fade handles come first: they sit over the clip's edges and body.
        match kind {
            0 if self.drag.is_none() && !shift && self.fade_press(x, y) => return,
            1 if self.fade_drag.is_some() => return self.fade_move(x, y),
            2.. if self.fade_drag.is_some() => return self.fade_release(),
            _ => {}
        }
        let beat = self.view.beat_at(x).max(0.0);
        match kind {
            0 => {
                let hit = timeline::hit_test(&self.view, self.lanes_size, self.lane_tracks(), &self.clip_vis, x, y);
                match hit {
                    Hit::Ruler => {
                        if self.tempo_mark_click(x, y) {
                            return;
                        }
                        if let Some(zone) = timeline::loop_bar_hit(&self.view, self.loop_beats(), x, y) {
                            let tr = &self.project().transport;
                            let orig = (tr.loop_start, tr.loop_end);
                            self.drag = Some(Drag::LoopRegion { zone, orig, grab_beats: beat - orig.0 as f64 / PPQ as f64, cur: orig });
                            self.ui_dirty = true;
                            return;
                        }
                        self.seek_beats(beat);
                        self.drag = Some(Drag::Scrub);
                    }
                    Hit::Clip { index, zone } => {
                        let id = self.clip_ids[index];
                        self.pr.focused = false;
                        self.smart_dismiss();
                        self.range_clear();
                        // The title moves the clip (⌥ copies it, from anywhere on the clip); a drag over
                        // the body marks time.
                        if zone == Zone::Body && !shift && !alt {
                            self.show_clip(id);
                            if let Some(t) = self.clip_track(id) {
                                self.select_track(t);
                            }
                            self.range_press(x, y);
                            return;
                        }
                        self.drag_dup = alt && matches!(zone, Zone::Body | Zone::Title);
                        if shift {
                            // ⇧-drag an audio clip's right edge: time-stretch. ⇧-click: add to the selection.
                            if let Some((orig, start)) = self.stretch_start(id).filter(|_| zone == Zone::Right) {
                                self.focus_clip(id);
                                self.drag = Some(Drag::Stretch { clip: id, start, orig, cur: orig });
                                self.ui_dirty = true;
                                return;
                            }
                            self.toggle_clip_selection(id);
                            return;
                        }
                        if let Some((ti, ci)) = self.project().find_midi_clip(id) {
                            let (track, c) = (self.project().tracks[ti].id, &self.project().tracks[ti].midi_clips[ci]);
                            let (start, len) = (c.start, c.length);
                            self.focus_clip(id);
                            self.select_track(track);
                            self.drag = Some(match zone {
                                Zone::Body | Zone::Title => Drag::Move {
                                    clip: id,
                                    grab_beats: beat - start as f64 / PPQ as f64,
                                    orig_track: track,
                                    orig_start: start,
                                    track,
                                    start,
                                    new_track: false,
                                },
                                Zone::Left => Drag::MidiLeft { clip: id, orig: (start, len), cur: (start, len) },
                                Zone::Right => {
                                    let in_corner = y < self.clip_vis[index].rect(&self.view).1 + timeline::LOOP_CORNER;
                                    let (kept, looping, pattern) = self.project().midi_clip(id).map_or((None, false, false), |c| {
                                        (c.clip_loop, c.clip_loop.is_some_and(|l| l.on), c.pattern.is_some())
                                    });
                                    let corner = (in_corner && !looping && !pattern).then(|| {
                                        // A kept loop range comes back; otherwise loop the whole clip.
                                        kept.map_or(dstudio_core::midi::ClipLoop::whole(len), |l| dstudio_core::midi::ClipLoop {
                                            on: true,
                                            span: 0,
                                            ..l
                                        })
                                    });
                                    Drag::MidiRight { clip: id, orig: (start, len), cur: (start, len), corner }
                                }
                            });
                            self.ui_dirty = true;
                            return;
                        }
                        let Some((track, start, off, len, _, _)) = self.clip_region(id) else { return };
                        self.focus_clip(id);
                        self.select_track(track);
                        self.drag = Some(match zone {
                            Zone::Body | Zone::Title => Drag::Move {
                                clip: id,
                                grab_beats: beat - start as f64 / PPQ as f64,
                                orig_track: track,
                                orig_start: start,
                                track,
                                start,
                                new_track: false,
                            },
                            Zone::Left => Drag::TrimLeft { clip: id, orig: (start, off, len), cur: (start, off, len) },
                            Zone::Right => match self.project().clip(id).and_then(|c| c.clip_loop).filter(|l| l.on) {
                                Some(l) => Drag::LoopRight { clip: id, start, orig: l.length, cur: l.length },
                                // The top-right corner loops the clip and extends it.
                                None if y < self.clip_vis[index].rect(&self.view).1 + timeline::LOOP_CORNER => {
                                    let content = self.project().clip(id).map_or(0, |c| self.project().content_length_ticks(c));
                                    Drag::LoopRight { clip: id, start, orig: content, cur: content }
                                }
                                None => Drag::TrimRight { clip: id, orig: (start, off, len), cur: (start, off, len) },
                            },
                        });
                    }
                    Hit::Track(i) => {
                        let id = self.project().tracks[i].id;
                        self.select_track(id);
                        if !shift {
                            self.select_clip(None);
                        }
                        self.pr.focused = false;
                        self.smart_dismiss();
                        self.range_clear();
                        self.seek_beats(self.snapped_beat(x));
                        self.marquee_press(x, y, shift);
                        if !shift {
                            self.smart_press(x, i);
                        }
                    }
                    Hit::Empty => {
                        if !shift {
                            self.select_nothing();
                        }
                        self.pr.focused = false;
                        self.smart_dismiss();
                        self.range_clear();
                        self.seek_beats(self.snapped_beat(x));
                        self.marquee_press(x, y, shift);
                    }
                    Hit::Master => {}
                }
                self.ui_dirty = true;
            }
            1 => {
                if self.range_drag(kind, x, y) {
                    return;
                }
                if self.marquee.is_some() {
                    self.marquee_move(x, y);
                    self.smart_move(x, y);
                    return;
                }
                let Some(drag) = self.drag.clone() else { return };
                let (steps, on) = (self.ruler_steps(), self.snap_active());
                let snap = |b: f64| (if on { steps.snap(b) } else { b.max(0.0) } * PPQ as f64).round() as Ticks;
                match drag {
                    Drag::Scrub => self.seek_beats(beat),
                    Drag::LoopRegion { zone, orig, grab_beats, .. } => {
                        let min_len = if on { ((steps.line_beats * PPQ as f64).round() as Ticks).max(PPQ / 4) } else { PPQ / 4 };
                        let max_start = dstudio_core::command::MAX_TICKS;
                        let max_end = 2 * dstudio_core::command::MAX_TICKS;
                        let cur = match zone {
                            Zone::Body | Zone::Title => {
                                let len = orig.1 - orig.0;
                                let want = beat - grab_beats;
                                let start = (if on { steps.snap_move(want, orig.0 as f64 / PPQ as f64) } else { want.max(0.0) }
                                    * PPQ as f64)
                                    .round() as Ticks;
                                let start = start.clamp(0, max_start.min(max_end - len));
                                (start, start + len)
                            }
                            Zone::Left => {
                                let max_l = (orig.1 - min_len).max(0).min(max_start);
                                let start = snap(beat).clamp(0, max_l);
                                (start, orig.1)
                            }
                            Zone::Right => {
                                let min_r = (orig.0 + min_len).min(max_end);
                                let end = snap(beat).clamp(min_r, max_end);
                                (orig.0, end)
                            }
                        };
                        self.drag = Some(Drag::LoopRegion { zone, orig, grab_beats, cur });
                    }
                    Drag::Move { clip, grab_beats, orig_track, orig_start, .. } => {
                        let want = beat - grab_beats;
                        let start = (if on { steps.snap_move(want, orig_start as f64 / PPQ as f64) } else { want.max(0.0) } * PPQ as f64)
                            .round() as Ticks;
                        let new_track = self.drag_dup && self.view.below_tracks(y);
                        let p = self.project();
                        let kind = p.track(orig_track).map(|t| t.kind);
                        let track = self
                            .view
                            .track_at(y)
                            .and_then(|i| p.tracks.get(i))
                            .filter(|t| Some(t.kind) == kind)
                            .map(|t| t.id)
                            .unwrap_or(orig_track);
                        self.drag = Some(Drag::Move { clip, grab_beats, orig_track, orig_start, track, start, new_track });
                    }
                    Drag::TrimLeft { clip, orig, .. } => {
                        let p = self.project();
                        let Some(c) = p.clip(clip) else { return };
                        let (s0, off0, len0) = orig;
                        if c.warp.reverse {
                            // Reversed: the left edge plays the window's end, so it trims (or extends) that.
                            let l0 = p.clip_ticks_at(c, (off0 + len0) as f64);
                            let frames = p.asset(c.asset).map_or(off0 + len0, |a| a.frames);
                            let min_start = s0 + (l0 - p.clip_ticks_at(c, frames as f64)).ceil() as Ticks;
                            let max_start = s0 + l0 as Ticks - PPQ / 4;
                            let start = snap(beat).clamp(min_start.max(0), max_start.max(s0));
                            let end = p.clip_source_at(c, l0 - (start - s0) as f64).round().clamp((off0 + 1) as f64, frames as f64) as u64;
                            self.drag = Some(Drag::TrimLeft { clip, orig, cur: (start, off0, end - off0) });
                            self.ui_dirty = true;
                            return;
                        }
                        let at = |t: Ticks| p.clip_source_at(c, (t - s0) as f64);
                        let mut start = snap(beat);
                        // Source material before the current offset (warped clips follow their map).
                        let min_start = s0 + p.clip_ticks_at(c, 0.0).ceil() as Ticks;
                        let max_start = s0 + p.clip_ticks_at(c, (off0 + len0) as f64) as Ticks - PPQ / 4;
                        start = start.clamp(min_start.max(0), max_start.max(s0));
                        let off = at(start).round().max(0.0) as u64;
                        let len = (len0 as i64 - (off as i64 - off0 as i64)).max(1) as u64;
                        self.drag = Some(Drag::TrimLeft { clip, orig, cur: (start, off, len) });
                    }
                    Drag::MidiLeft { clip, orig, .. } => {
                        let end = orig.0 + orig.1;
                        let start = midi_left_start(snap(beat), orig);
                        self.drag = Some(Drag::MidiLeft { clip, orig, cur: (start, end - start) });
                    }
                    Drag::MidiRight { clip, orig, corner, .. } => {
                        let end = midi_right_end(snap(beat), orig);
                        self.drag = Some(Drag::MidiRight { clip, orig, cur: (orig.0, end - orig.0), corner });
                    }
                    Drag::LoopRight { clip, start, orig, .. } => {
                        let cur = snap(beat).max(start + PPQ / 4) - start;
                        self.drag = Some(Drag::LoopRight { clip, start, orig, cur });
                    }
                    Drag::Stretch { clip, start, orig, .. } => {
                        let cur = stretched_len(snap(beat) - start, orig);
                        self.drag = Some(Drag::Stretch { clip, start, orig, cur });
                    }
                    Drag::TrimRight { clip, orig, .. } => {
                        let Some((_, _, _, _, _, frames)) = self.clip_region(clip) else { return };
                        let (s0, off0, len0) = orig;
                        let p = self.project();
                        let Some(c) = p.clip(clip) else { return };
                        let end = snap(beat).max(s0 + PPQ / 4);
                        if c.warp.reverse {
                            // Reversed: the right edge plays the window's start.
                            let l0 = p.clip_ticks_at(c, (off0 + len0) as f64);
                            let end = end.min((s0 + (l0 - p.clip_ticks_at(c, 0.0)).floor() as Ticks).max(s0 + PPQ / 4));
                            let off = p.clip_source_at(c, l0 - (end - s0) as f64).round().clamp(0.0, (off0 + len0 - 1) as f64) as u64;
                            self.drag = Some(Drag::TrimRight { clip, orig, cur: (s0, off, off0 + len0 - off) });
                            self.ui_dirty = true;
                            return;
                        }
                        let len = (p.clip_source_at(c, (end - s0) as f64) - off0 as f64).round().max(1.0) as u64;
                        let len = len.clamp(1, frames - off0);
                        self.drag = Some(Drag::TrimRight { clip, orig, cur: (s0, off0, len) });
                    }
                }
                self.ui_dirty = true;
            }
            _ => {
                if self.range_drag(kind, x, y) || self.smart_release(x) || self.marquee_release() {
                    return;
                }
                // Clips let go over a folded group go into it.
                if let Some(Drag::Move { clip, orig_start, start, .. }) = self.drag
                    && let Some(group) = self.folded_group_at(y)
                {
                    self.drag = None;
                    self.drop_clips_in_group(clip, start - orig_start, group);
                    self.ui_dirty = true;
                    return;
                }
                // A click on a title takes the playhead to the clip's start, unless it is running.
                if let Some(Drag::Move { orig_track, orig_start, track, start, .. }) = self.drag
                    && (track, start) == (orig_track, orig_start)
                    && !shift
                    && !self.engine.transport().playing
                {
                    self.seek_beats(start as f64 / PPQ as f64);
                }
                match self.drag.take() {
                    Some(Drag::Move { orig_start, start, new_track: true, .. }) => self.copy_clips_to_new_tracks(start - orig_start),
                    Some(Drag::LoopRegion { orig, cur, .. }) if orig != cur => {
                        let enabled = self.project().transport.loop_enabled;
                        self.set_loop(enabled, cur.0, cur.1);
                    }
                    Some(Drag::Move { orig_track, orig_start, track, start, .. }) if !self.extra_clips.is_empty() => {
                        if (track, start) != (orig_track, orig_start) {
                            self.finish_group_move(orig_track, orig_start, track, start);
                        } else if !shift && let Some(c) = self.selected_clip {
                            // A click (no drag) on one of several selected clips selects it alone.
                            self.set_clip_selection(vec![c]);
                        }
                    }
                    Some(Drag::Move { clip, orig_track, orig_start, track, start, .. })
                        if self.drag_dup && (track, start) != (orig_track, orig_start) =>
                    {
                        self.copy_clips_to(&[(clip, track, start)]);
                    }
                    Some(Drag::Move { clip, orig_track, orig_start, track, start, .. }) if (track, start) != (orig_track, orig_start) => {
                        let midi = self.project().find_midi_clip(clip).is_some();
                        let before = self.automation_under(&[clip]);
                        let moved = self.execute_over(if midi {
                            Command::MoveMidiClip { clip, track, start }
                        } else {
                            Command::MoveClip { clip, track, start }
                        });
                        self.select_track(track);
                        if moved {
                            self.automation_moved(before);
                        }
                    }
                    Some(Drag::MidiRight { clip, orig, cur, corner: Some(l) }) if orig != cur => {
                        self.execute_over(Command::SetMidiLoop { clip, clip_loop: Some(l), length: cur.1 });
                    }
                    Some(Drag::MidiRight { clip, orig, cur, .. }) if orig != cur => {
                        self.execute_over(Command::ResizeMidiClip { clip, start: cur.0, length: cur.1 });
                    }
                    Some(Drag::MidiLeft { clip, orig, cur }) if orig != cur => {
                        if let Some(cmd) = self.project().midi_clip(clip).and_then(|c| pianoroll::midi_left_resize(c, cur.0)) {
                            self.execute_over(cmd);
                        }
                    }
                    Some(Drag::TrimLeft { clip, orig, cur } | Drag::TrimRight { clip, orig, cur }) if orig != cur => {
                        self.execute_over(Command::TrimClip { clip, start: cur.0, source_offset: cur.1, source_length: cur.2 });
                    }
                    Some(Drag::Stretch { clip, orig, cur, .. }) if orig != cur => {
                        if let Some(warp) = self.project().clip(clip).and_then(|c| self.stretched_warp(c, orig, cur)) {
                            self.execute_over(Command::SetClipWarp { clip, warp, label: "Stretch Clip".into() });
                        }
                    }
                    Some(Drag::LoopRight { clip, orig, cur, .. }) if orig != cur => {
                        if let Some(l) = self.project().clip(clip).map(|c| self.loop_or_whole(c)) {
                            self.execute_over(Command::SetClipLoop {
                                clip,
                                clip_loop: Some(dstudio_core::model::AudioLoop { length: cur, ..l }),
                            });
                        }
                    }
                    _ => {}
                }
                self.ui_dirty = true;
            }
        }
    }

    // ---------------------------------------------------------------- per-frame

    /// Waveform of an audio clip: where its peaks are (once they exist) and its pieces.
    pub fn clip_wave(&self, clip: &Clip) -> Option<(crate::peaks::Slot, Vec<crate::peaks::WaveSeg>)> {
        let slot = self.clip_engine_asset(clip).and_then(|ea| self.peaks.slot(ea))?;
        Some((slot, crate::peaks::wave_segments(self.project(), clip, self.rate)))
    }

    /// The engine's audio of the open project, forgotten here so that the caller can release it.
    pub(crate) fn drain_engine_assets(&mut self) -> Vec<u64> {
        let files = self.asset_map.drain().map(|(_, ea)| ea);
        files.chain(self.asset_copies.drain().map(|(_, ea)| ea)).collect()
    }

    /// Engine asset with a clip's recording (the reversed copy when it plays back to front).
    pub(crate) fn clip_engine_asset(&self, clip: &Clip) -> Option<u64> {
        if clip.warp.reverse {
            return self.asset_copies.get(&CopyKey { asset: clip.asset, comp: Vec::new(), reverse: true }).copied();
        }
        self.asset_map.get(&clip.asset).copied()
    }

    /// The peaks of a clip's whole recording at the finest level, those of its takes where it has
    /// a comp.
    pub(crate) fn clip_peaks(&self, clip: &Clip) -> Option<Cow<'_, [[f32; 2]]>> {
        let all = self.clip_engine_asset(clip).and_then(|ea| self.peaks.level0(ea))?;
        if clip.comp.is_empty() {
            return Some(all);
        }
        let asset = self.project().asset(clip.asset)?;
        let bins = |frames: f64| frames * self.rate / asset.sample_rate / L0_FRAMES as f64;
        let mut comped = all.to_vec();
        for p in &clip.comp {
            // A reversed clip's peaks are those of the copy that runs back to front.
            let (start, shift) = if clip.warp.reverse { (asset.frames - p.end, -p.shift) } else { (p.start, p.shift) };
            let (from, shift) = (bins(start as f64).round() as usize, bins(shift as f64).round() as i64);
            let to = (from + bins((p.end - p.start) as f64).round() as usize).min(comped.len());
            for (i, bin) in comped.iter_mut().enumerate().take(to).skip(from) {
                *bin = usize::try_from(i as i64 + shift).ok().and_then(|i| all.get(i)).copied().unwrap_or_default();
            }
        }
        Some(Cow::Owned(comped))
    }

    /// Rebuild the clip/track visuals (positions include in-progress drag previews).
    pub fn rebuild_vis(&mut self) {
        self.auto_sync_view();
        self.rebuild_song_rows();
        let p = self.doc.project();
        self.track_vis = p.tracks.iter().map(|t| TrackVis { selected: self.is_track_selected(t.id) }).collect();
        self.section_vis = self.build_section_vis();
        let group = self.group_previews();
        self.summary_vis = self.group_summary();
        let p = self.doc.project();
        self.clip_vis.clear();
        self.clip_ids.clear();
        for (ti, t) in p.tracks.iter().enumerate() {
            // A folded group's tracks have no row to draw their clips in.
            if self.hidden_by_fold(t) {
                continue;
            }
            for c in &t.clips {
                let (mut track_index, mut start, mut off, mut len) = (ti, c.start, c.source_offset, c.source_length);
                let mut clip_loop = c.clip_loop;
                match &self.drag {
                    _ if group.contains_key(&c.id) => (track_index, start) = group[&c.id],
                    Some(Drag::Move { clip, track, start: s, new_track: false, .. }) if *clip == c.id => {
                        track_index = p.track_index(*track).unwrap_or(ti);
                        start = *s;
                    }
                    Some(Drag::TrimLeft { clip, cur, .. } | Drag::TrimRight { clip, cur, .. }) if *clip == c.id => {
                        (start, off, len) = *cur;
                    }
                    Some(Drag::LoopRight { clip, cur, .. }) if *clip == c.id => {
                        clip_loop = Some(dstudio_core::model::AudioLoop { length: *cur, ..self.loop_or_whole(c) });
                    }
                    _ => {}
                }
                let mut shown = dstudio_core::Clip { source_offset: off, source_length: len, clip_loop, ..c.clone() };
                if let Some(Drag::Stretch { clip, orig, cur, .. }) = &self.drag
                    && *clip == c.id
                    && let Some(w) = self.stretched_warp(c, *orig, *cur)
                {
                    shown.warp = w;
                }
                let len_beats = p.clip_length_ticks(&shown) as f64 / PPQ as f64;
                let wave = self.clip_wave(&shown);
                let (fades, fade_curves) = self.shown_fades(c.id, c.fades, p.clip_length_ticks(&shown));
                let folder = Folder::audio(&shown);
                let cuts = crate::takes::cuts(p, folder);
                self.clip_vis.push(ClipVis {
                    track_index,
                    start_beats: start as f64 / PPQ as f64,
                    len_beats,
                    color: track_color(t.color),
                    selected: self.is_clip_selected(c.id),
                    muted: t.mute || c.disabled,
                    name: crate::takes::title(t, &c.name, folder),
                    wave,
                    midi: None,
                    live: None,
                    fades,
                    fade_curves,
                    fade_handles: self.shows_fade_handles(c.id),
                    folder_open: track_index == ti && !self.on_one_line(t) && self.takes.open.contains(&c.id) && folder.is_some(),
                    cuts,
                });
                self.clip_ids.push(c.id);
            }
            for c in &t.midi_clips {
                let (mut track_index, mut start, mut len) = (ti, c.start, c.length);
                match &self.drag {
                    _ if group.contains_key(&c.id) => (track_index, start) = group[&c.id],
                    Some(Drag::Move { clip, track, start: s, new_track: false, .. }) if *clip == c.id => {
                        track_index = p.track_index(*track).unwrap_or(ti);
                        start = *s;
                    }
                    Some(Drag::MidiLeft { clip, cur, .. } | Drag::MidiRight { clip, cur, .. }) if *clip == c.id => (start, len) = *cur,
                    _ => {}
                }
                // Notes as displayed: piano-roll gesture preview for the open clip.
                let notes = if self.pr.clip == Some(c.id) {
                    let swing = self.pr_swing();
                    self.pr_notes().into_iter().map(|n| dstudio_core::Note { start: swing.at(n.start), ..n }).collect()
                } else {
                    c.swung_notes().into_owned()
                };
                let shift = start - c.start; // left-resize preview keeps notes in place on the timeline
                // A looping clip repeats its loop to the clip end; repeats are drawn dimmer.
                let looped = match &self.drag {
                    Some(Drag::MidiRight { clip, corner: Some(l), .. }) if *clip == c.id => Some(*l),
                    _ if self.pr.clip == Some(c.id) => self.pr_loop_preview(),
                    _ => c.clip_loop,
                }
                .filter(|l| l.on && c.pattern.is_none());
                let notes: Vec<(dstudio_core::Note, bool)> = match looped {
                    Some(l) => l.unroll(&notes, shift + len),
                    None => notes.into_iter().map(|n| (n, false)).collect(),
                };
                let folder = Folder::midi(c);
                self.clip_vis.push(ClipVis {
                    track_index,
                    start_beats: start as f64 / PPQ as f64,
                    len_beats: len as f64 / PPQ as f64,
                    color: track_color(t.color),
                    selected: self.is_clip_selected(c.id),
                    muted: t.mute || c.disabled,
                    name: crate::takes::title(t, &c.name, folder),
                    wave: None,
                    midi: Some(mini_notes(&notes, shift, len)),
                    live: None,
                    fades: (0.0, 0.0),
                    fade_curves: (0.0, 0.0),
                    fade_handles: false,
                    folder_open: track_index == ti && !self.on_one_line(t) && self.takes.open.contains(&c.id) && folder.is_some(),
                    cuts: crate::takes::cuts(p, folder),
                });
                self.clip_ids.push(c.id);
            }
        }
        self.rebuild_take_lanes();
        self.rebuild_live();
    }

    /// The clip move among the tracks in progress: (original track, original start, track, start).
    pub(crate) fn move_drag(&self) -> Option<(TrackId, Ticks, TrackId, Ticks)> {
        match &self.drag {
            Some(Drag::Move { orig_track, orig_start, track, start, new_track: false, .. }) => {
                Some((*orig_track, *orig_start, *track, *start))
            }
            _ => None,
        }
    }

    /// The clip being ⌥-dragged below the last track, and the start its copy gets.
    pub(crate) fn new_track_drag(&self) -> Option<(ClipId, Ticks)> {
        match self.drag {
            Some(Drag::Move { clip, start, new_track: true, .. }) => Some((clip, start)),
            _ => None,
        }
    }

    /// Track that holds a clip (audio or MIDI).
    pub fn clip_track(&self, id: ClipId) -> Option<TrackId> {
        let p = self.project();
        p.find_clip(id).or_else(|| p.find_midi_clip(id)).map(|(t, _)| p.tracks[t].id)
    }

    /// Select a clip (or none). Selecting a MIDI clip opens the Clip tab (piano roll).
    pub fn select_clip(&mut self, id: Option<ClipId>) {
        self.selected_clip = id;
        self.shown_clip = None;
        self.extra_clips.clear();
        self.files.focused = false;
        if id.is_some() {
            self.selected_section = None;
            self.devices.fx_sel.clear();
            self.song_rows_deselect();
        }
        if id.is_some_and(|c| self.project().find_midi_clip(c).is_some()) {
            self.bottom_tab = BottomTab::Clip;
        }
        self.pr_sync_clip();
        self.ui_dirty = true;
    }

    pub fn set_bottom_tab(&mut self, tab: BottomTab) {
        self.bottom_tab = tab;
        self.pr_sync_clip();
        self.ui_dirty = true;
    }

    pub fn scene<'a>(&'a self, scale: f32) -> timeline::Scene<'a> {
        timeline::Scene {
            view: self.view.clone(),
            size: self.lanes_size,
            scale,
            tracks: &self.track_vis,
            clips: &self.clip_vis,
            summary: &self.summary_vis,
            live: &self.rec.live_vis,
            playhead_beats: self.playhead_ticks() as f64 / PPQ as f64,
            loop_beats: self.loop_beats(),
            loop_on: self.loop_now().0,
            beats_per_bar: self.beats_per_bar(),
            steps: self.ruler_steps(),
            auto: None,
            takes: &self.takes.vis,
            sections: &self.section_vis,
            song: self.song_rows.draw.as_ref(),
            range: self.range_vis(),
        }
    }

    /// Push transport readouts, meters and (when dirty) models to Slint.
    /// Returns true while something is animating (playing, meters decaying, jobs).
    pub fn update_ui(&mut self, app: &AppWindow) -> bool {
        let s = app.global::<Studio>();
        self.push_theme(app);
        {
            let win = content_size(app);
            let sounds = s.get_sounds_visible();
            if win != self.devices.win || sounds != self.devices.sounds {
                self.devices.win = win;
                self.devices.sounds = sounds;
                self.ui_dirty = true;
            }
        }
        let tp = self.engine.transport();
        let pos = self.audible_frames();
        let p = self.doc.project();
        // Transport readouts from the engine (audible position, see audible_frames).
        let ticks = p.frames_to_ticks(pos, self.rate).max(0);
        let bar = ticks / p.ticks_per_bar() + 1;
        let secs = pos as f64 / self.rate;
        let ms_total = (secs * 1000.0).floor() as i64;
        let set_if = |cur: SharedString, new: String, f: &dyn Fn(SharedString)| {
            if cur.as_str() != new {
                f(new.into());
            }
        };
        set_if(s.get_bar_text(), format!("{bar:03}"), &|v| s.set_bar_text(v));
        set_if(s.get_time_text(), format!("{:02}:{:02}.{:03}", ms_total / 60_000, (ms_total / 1000) % 60, ms_total % 1000), &|v| {
            s.set_time_text(v)
        });
        if s.get_playing() != tp.playing {
            s.set_playing(tp.playing);
        }
        // App preference (not a document revision), so synced every frame.
        if s.get_metronome_on() != self.metronome_on {
            s.set_metronome_on(self.metronome_on);
        }

        let previewing = self.push_audition(&s);
        self.files.audition.animating = previewing;

        // Meters (master first, then tracks).
        self.engine.peek_meters(&mut self.meters, 256);
        let sel_id = match self.selected_track {
            Some(TrackId::MASTER) => Some(MASTER_METER_ID),
            t => t.map(|t| t.0),
        };
        let (nl, nr) = self.meters.iter().find(|m| Some(m.track_id) == sel_id).map(|m| (m.peak_l, m.peak_r)).unwrap_or((0.0, 0.0));
        let now = Instant::now();
        let dt = self.meter_t.map(|t| (now - t).as_secs_f32()).unwrap_or(0.0).min(0.25);
        self.meter_t = Some(now);
        let fall = db_to_gain(-24.0 * dt);
        let ml = nl.max(self.meter_disp.0 * fall);
        let mr = nr.max(self.meter_disp.1 * fall);
        self.meter_disp = (if ml < 1e-5 { 0.0 } else { ml }, if mr < 1e-5 { 0.0 } else { mr });
        let (ml, mr) = self.meter_disp;
        let fl = fader_from_db(gain_to_db(ml));
        let fr = fader_from_db(gain_to_db(mr));
        if (s.get_sel_meter_l() - fl).abs() > 1e-4 || (s.get_sel_meter_r() - fr).abs() > 1e-4 {
            s.set_sel_meter_l(fl);
            s.set_sel_meter_r(fr);
        }
        // Peak hold readout (since selection change), shown on the "−∞" button.
        self.sel_peak_hold = self.sel_peak_hold.max(ml.max(mr));
        let peak_text = fmt_db(gain_to_db(self.sel_peak_hold));
        if s.get_sel_peak_text().as_str() != peak_text {
            s.set_sel_peak_text(peak_text.into());
        }
        let mut metering = ml > 1e-5 || mr > 1e-5;

        // Meters between the device chain's cards (src/devices_ui/chain_gaps.rs).
        metering |= self.chain_meters_tick();

        // Track-header meters (always shown) and the mixer meters share one ballistics state.
        metering |= self.ballistics.update(&self.meters);
        let p = self.doc.project();
        let level = |id: u64| {
            let (l, r, _) = self.ballistics.get(id);
            TrackLevel { l: header_meter(l), r: header_meter(r), clip: self.ballistics.clipping(id) }
        };
        let n = self.lane_tracks();
        let levels: Vec<TrackLevel> = p.tracks.iter().take(n).map(|t| level(t.id.0)).collect();
        sync_model(&self.track_levels_model, levels);
        let ml = level(MASTER_METER_ID);
        if s.get_master_level() != ml {
            s.set_master_level(ml);
        }

        // Mixer meters (all strips + master), only while the mixer is visible.
        if self.mixer_open {
            let p = self.doc.project();
            let rows: Vec<StripMeter> = p
                .tracks
                .iter()
                .map(|t| {
                    let (l, r, hold) = self.ballistics.get(t.id.0);
                    StripMeter { l: fader_from_db(gain_to_db(l)), r: fader_from_db(gain_to_db(r)), peak: mixer::fmt_peak(hold).into() }
                })
                .collect();
            sync_model(&self.strip_meters_model, rows);
            let (l, r, hold) = self.ballistics.get(MASTER_METER_ID);
            let (fl, fr) = (fader_from_db(gain_to_db(l)), fader_from_db(gain_to_db(r)));
            if (s.get_master_meter_l() - fl).abs() > 1e-4 || (s.get_master_meter_r() - fr).abs() > 1e-4 {
                s.set_master_meter_l(fl);
                s.set_master_meter_r(fr);
            }
            let pt = mixer::fmt_peak(hold);
            if s.get_master_peak_text().as_str() != pt {
                s.set_master_peak_text(pt.into());
            }
        }

        // Getting started coach mark: follows its area as the layout changes.
        if std::mem::take(&mut self.tour.show_browser) {
            s.set_sounds_visible(true);
        }
        let coach = if self.tour.coach && !self.settings.prefs.assistant_tour.closed {
            let (w, h) = content_size(app);
            let layout = self.layout_at(w, h, s.get_sounds_visible());
            crate::tour::coach_rect(&layout, &self.settings.prefs.assistant_tour)
        } else {
            None
        };
        if s.get_coach_visible() != coach.is_some() {
            s.set_coach_visible(coach.is_some());
        }
        if let Some(c) = coach
            && s.get_coach() != c
        {
            s.set_coach(c);
        }

        // A Point walkthrough's step, moving on when it is done.
        if self.assistant.walk.is_some() || s.get_walk_visible() {
            let (w, h) = content_size(app);
            let mark = self.walk_mark(&self.layout_at(w, h, s.get_sounds_visible()));
            s.set_walk_visible(mark.is_some());
            if let Some(m) = mark.filter(|m| s.get_walk() != *m) {
                s.set_walk(m);
            }
        }

        // Assistant highlights (pulse for HIGHLIGHT_SECS, then expire).
        let highlighting = !self.assistant.highlights.is_empty();
        if highlighting || self.highlights_model.row_count() > 0 {
            let (w, h) = content_size(app);
            let layout = self.layout_at(w, h, s.get_sounds_visible());
            let rects = self.highlight_rects(&layout);
            sync_model(&self.highlights_model, rects);
        }

        // Status expiry.
        if let Some((_, t0, d)) = &self.status
            && t0.elapsed() > *d
        {
            self.status = None;
            self.ui_dirty = true;
        }

        self.seq_tick(&s);
        if self.ui_rev != Some(self.doc.revision()) {
            self.ui_dirty = true;
        }
        if self.ui_dirty {
            self.ui_dirty = false;
            self.ui_rev = Some(self.doc.revision());
            self.push_models(app);
        }
        self.auto_sync_view();
        self.view.clamp_scroll(self.lane_tracks(), self.lanes_size.1);
        s.set_scroll_y(self.view.scroll_y as f32);
        self.update_labels();
        self.update_minimap(app);
        self.update_devmm(app);
        self.push_snap(&s);
        self.push_record_options(&s);
        self.push_song_rows(app);
        self.push_tools(&s);
        self.push_smart_fill(&s);
        self.push_transport_fields(&s);
        s.set_press_epoch(self.press_epoch);
        s.set_doc_epoch(self.doc_epoch as i32);
        s.set_rename_open_id(self.selected_track.map_or(-1, |t| t.0 as i32));
        s.set_rename_open_epoch(self.rename_open_epoch);
        crate::pointer::apply(app, self.ptr.take());
        s.set_section_add_x(self.section_add_x());
        self.update_auto_labels();
        if self.auto_any_active() {
            self.push_auto_feedback(&s);
        }
        // The record button state follows the engine every frame while recording.
        if s.get_recording() != self.rec.recording {
            s.set_recording(self.rec.recording);
        }
        if s.get_counting_in() != self.counting_in() {
            s.set_counting_in(self.counting_in());
        }
        tp.playing
            || previewing
            || metering
            || highlighting
            || self.pending_jobs > 0
            || self.drag.is_some()
            || self.pr_animating()
            || self.rec.recording
            || self.test_tone_active()
            || self.devmm_animating()
    }

    fn push_models(&mut self, app: &AppWindow) {
        // The bottom panel's name field goes away with the panel (tab switch, mixer, selection
        // cleared) without seeing its focus loss: commit what it held first.
        let panel = (self.bottom_tab, self.mixer_open, self.selected_track.is_some());
        if self.rename_panel.is_some_and(|p| p != panel) && self.commit_rename_draft() {
            // The field held the keyboard focus: give it back to the shortcuts.
            self.press_epoch += 1;
        }
        self.rename_panel = Some(panel);
        self.rebuild_vis();
        let s = app.global::<Studio>();
        self.auto_sync_view();
        let rows = self.track_rows();
        sync_model(&self.group_rails_model, self.group_rails(&rows));
        let p = self.doc.project();
        sync_model(&self.tracks_model, rows);
        // The folder's name once saved (a project folder renamed in the Finder shows its new name).
        let name = self.project_dir.as_deref().and_then(project_name_of).unwrap_or_else(|| p.name.clone());
        s.set_project_name(name.into());
        s.set_project_edited(self.doc.is_dirty());
        let sentence = dstudio_core::history::sentence_case;
        s.set_undo_text(self.doc.undo_label().map_or("Undo".into(), |l| format!("Undo {}", sentence(l))).into());
        s.set_redo_text(self.doc.redo_label().map_or("Redo".into(), |l| format!("Redo {}", sentence(l))).into());
        s.set_can_undo(self.doc.can_undo());
        s.set_can_redo(self.doc.can_redo());
        s.set_can_copy(!self.selected_clips().is_empty());
        s.set_project_on_disk(self.project_dir.is_some());
        s.set_file_manager(crate::clip_render::FILE_MANAGER.into());
        s.set_loop_enabled(self.loop_now().0);
        s.set_sig_text(format!("{}/{}", p.transport.time_signature.numerator, p.transport.time_signature.denominator).into());
        s.set_master_pos(slider_from_gain(p.master.gain));
        s.set_master_pan(p.master.pan);
        s.set_master_selected(self.selected_track == Some(TrackId::MASTER));
        let sel = self.selected_track.and_then(|t| p.track(t));
        s.set_has_selection(sel.is_some());
        s.set_sel_master(sel.is_some_and(|t| t.is_master()));
        if let Some(t) = sel {
            s.set_sel_id(t.id.0 as i32);
            s.set_sel_number(p.track_index(t.id).map_or(0, |i| i as i32 + 1));
            s.set_sel_name(t.name.clone().into());
            s.set_sel_instrument(t.kind == TrackKind::Instrument);
            s.set_sel_color(self.panel_color(t.color));
            s.set_sel_mute(self.switch_now(Some(t.id), &dstudio_core::AutomationTarget::Mute, t.mute));
            s.set_sel_solo(t.solo);
            s.set_sel_pan(t.pan);
            s.set_sel_pan_text(fmt_pan(t.pan).into());
            let (trim, width, mono) = self.strip_now(t.id);
            s.set_sel_trim(trim);
            s.set_sel_trim_text(fmt_trim(trim).into());
            s.set_sel_width(width);
            s.set_sel_width_text(fmt_width(width).into());
            s.set_sel_mono(mono);
            let db = gain_to_db(t.gain);
            s.set_sel_fader(fader_from_db(db));
            s.set_sel_db_text(fmt_db(db).into());
        }
        // ---- mixer strips ----
        s.set_mixer_open(self.mixer_open);
        let first_return = p.ordinary_track_count();
        // Each strip's range in the strip-sends model (push_routing: every track in order, one
        // send slot per return it can send into).
        let mut send_first = 0;
        // Strips shown so far: the ordinary ones, then the returns, which stand beside the master.
        let mut shown = [0, 0];
        let (inserts, insert_ranges, master_inserts) = self.strip_inserts();
        let strips: Vec<MixerStrip> = p
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let n = self.send_slots(t).count() as i32;
                send_first += n;
                (i, t, send_first - n, n)
            })
            .map(|(i, t, first, n)| {
                let hidden = self.hidden_by_fold(t);
                let count = &mut shown[usize::from(t.is_return())];
                let col = *count;
                *count += i32::from(!hidden);
                (i, t, first, n, hidden, col)
            })
            .map(|(i, t, first, n, hidden, col)| MixerStrip {
                column: col,
                hidden,
                folded: self.collapsed.contains(&t.id),
                group_muted: p.groups_around(t).any(|g| g.mute),
                send_first: first,
                send_count: n,
                id: t.id.0 as i32,
                name: t.name.clone().into(),
                instrument: t.kind == TrackKind::Instrument,
                is_return: t.is_return(),
                is_group: t.is_group(),
                group_start: t.is_return() && i == first_return,
                color: slint_color(track_color(t.color)),
                selected: self.is_track_selected(t.id),
                mute: self.switch_now(Some(t.id), &dstudio_core::AutomationTarget::Mute, t.mute),
                solo: t.solo,
                pan: t.pan,
                pan_text: mixer::fmt_strip_pan(t.pan).into(),
                fader: fader_from_db(gain_to_db(t.gain)),
                gain_text: mixer::fmt_gain(gain_to_db(t.gain)).into(),
                level_text: fmt_db(gain_to_db(t.gain)).into(),
                insert_first: insert_ranges[i].start as i32,
                insert_count: insert_ranges[i].len() as i32,
            })
            .collect();
        s.set_strip_columns(shown[0]);
        s.set_strip_returns(shown[1]);
        let bars = self.group_bars();
        s.set_mixer_group_lanes(bars.iter().map(|b| b.level + 1).max().unwrap_or(0));
        sync_model(&self.group_bars_model, bars);
        sync_model(&self.strip_inserts_model, inserts);
        s.set_master_insert_first(master_inserts.start as i32);
        s.set_master_insert_count(master_inserts.len() as i32);
        sync_model(&self.strips_model, strips);
        s.set_master_gain_text(mixer::fmt_gain(gain_to_db(p.master.gain)).into());
        s.set_master_level_text(fmt_db(gain_to_db(p.master.gain)).into());
        if self.strip_meters_model.row_count() != p.tracks.len() {
            self.strip_meters_model.set_vec(vec![StripMeter { l: 1.0, r: 1.0, peak: "−∞".into() }; p.tracks.len()]);
        }
        s.set_master_fader(fader_from_db(gain_to_db(p.master.gain)));
        s.set_master_mute(p.master.mute);
        // ---- assistant ----
        s.set_assistant_open(self.assistant_open);
        s.set_assistant_pref_w(match self.chat_drag {
            Some(d) => d.w,
            None => self.chat_saved_w(),
        });
        s.set_chat_available(self.provider.available());
        s.set_chat_key_saved(self.assistant.key_saved);
        s.set_chat_busy(self.assistant.busy.is_some());
        let waiting: Vec<SharedString> = self.assistant.queue.iter().map(|a| a.prompt.as_str().into()).collect();
        sync_model(&self.chat_queue_model, waiting);
        self.push_rating(&s);
        // Voice input (spec 024): the mic's look, and recognised text into the composer.
        s.set_voice_state(self.voice.ui_state());
        s.set_voice_level(self.voice.level);
        let ready = self.is_downloaded(crate::downloads::Download::Speech);
        s.set_voice_ready(ready);
        if let Some(text) = self.voice.draft.take() {
            let cur = s.get_chat_draft();
            let cur = cur.trim_end();
            s.set_chat_draft(if cur.is_empty() { text.into() } else { format!("{cur} {text}").into() });
        }
        s.set_chat_notice(self.assistant.notice_visible);
        // Getting started tour (src/tour.rs).
        let tp = &self.settings.prefs.assistant_tour;
        s.set_tour_visible(!tp.closed);
        s.set_tour_collapsed(self.tour.collapsed);
        s.set_tour_counter(crate::tour::counter(tp).into());
        s.set_tour_progress((crate::tour::Tour::step_index(tp) + 1) as f32 / crate::tour::STEPS.len() as f32);
        s.set_tour_title(crate::tour::STEPS[crate::tour::Tour::step_index(tp)].title.into());
        s.set_tour_first(crate::tour::Tour::step_index(tp) == 0);
        s.set_tour_last(crate::tour::Tour::step_index(tp) + 1 == crate::tour::STEPS.len());
        s.set_lesson(self.lesson_card());
        let basics = self.basics_rows().into_iter().map(|(title, done)| crate::BasicLesson { title: title.into(), done }).collect();
        sync_model(&self.basics_model, basics);
        // Ask focuses the composer once the panel exists (an update after it opened).
        if self.assistant.focus_pending && self.assistant.shown && self.assistant_open {
            self.assistant.focus_pending = false;
            self.assistant.focus_epoch += 1;
        } else if self.assistant.focus_pending {
            self.ui_dirty = true;
        }
        self.assistant.shown = self.assistant_open;
        self.assistant_remember_open();
        s.set_chat_focus_epoch(self.assistant.focus_epoch);
        s.set_assistant_full(self.settings.prefs.assistant_full);
        s.set_teach_mode(self.assistant.mode == dstudio_core::assistant::Mode::Teach);
        if self.chat_rev != Some(self.assistant.rev) {
            self.chat_rev = Some(self.assistant.rev);
            self.chat_model.set_vec(self.assistant.to_model());
            self.assistant.fresh_from = self.assistant.entries.len();
        }
        match self.assistant_context() {
            Some(sel) => {
                s.set_chat_context_visible(true);
                s.set_chat_context_name(sel.name.into());
                s.set_chat_context_scope(sel.scope.into());
                s.set_chat_context_color(slint_color(track_color(sel.color)));
                s.set_chat_context_instrument(sel.instrument);
            }
            None => s.set_chat_context_visible(false),
        }
        self.push_clip_editor(&s);
        self.push_synth(&s);
        self.push_recording(&s);
        self.push_routing(&s);
        self.push_settings(&s);
        self.push_dialogs(&s);
        self.push_feedback(&s);
        self.push_updates(&s);
        self.push_clip_render(&s);
        self.push_devices(&s);
        self.push_files(&s);
        self.push_automation(&s);
        self.push_track_drag(&s);
        self.push_marquee(&s);
        s.set_bottom_h(self.bottom_h());
        s.set_bottom_collapsed(self.bottom_collapsed());
        s.set_panels_stacked(self.panels_stacked());
        s.set_stack_h(self.stack_h());
        let status = if self.show_status { self.status.as_ref().map(|s| s.0.clone()).unwrap_or_default() } else { String::new() };
        s.set_status_text(status.into());
        self.ruler_key.0 = i64::MIN; // force label refresh
    }

    fn update_labels(&mut self) {
        let v = self.view.clone();
        // Section names: 6 px (at 100% zoom) in, hidden under 10 px of room (sections.rs).
        let w = self.lanes_size.0;
        let section_labels: Vec<crate::SectionLabel> = self
            .section_vis
            .iter()
            .filter_map(|s| {
                let x0 = v.x_of(s.start_beats);
                let x1 = v.x_of(s.start_beats + s.len_beats);
                let lx = (x0 + 5.1).max(3.4);
                let room = x1 - 5.1 - lx;
                (room >= 8.5 && x1 > 0.0 && x0 < w).then(|| {
                    let ink = crate::sections::label_ink(crate::sections::lift(s.color, s.state));
                    crate::SectionLabel {
                        x: lx,
                        w: room,
                        text: s.name.clone().into(),
                        ink: slint::Color::from_rgb_f32(ink[0], ink[1], ink[2]),
                    }
                })
            })
            .collect();
        crate::controller::sync_model(&self.section_label_model, section_labels);
        let marks: Vec<crate::TempoMark> =
            self.tempo_marks().into_iter().map(|m| crate::TempoMark { x: m.x, text_x: m.text_x, text: m.text.into() }).collect();
        crate::controller::sync_model(&self.tempo_mark_model, marks);
        let key = (
            (v.start_beats * 4096.0) as i64,
            (v.px_per_beat * 4096.0) as i64,
            self.lanes_size.0 as i64,
            (self.beats_per_bar() * 1024.0) as i64,
        );
        if key != self.ruler_key {
            self.ruler_key = key;
            let labels = timeline::ruler_labels(&v, self.lanes_size.0, &self.ruler_steps());
            self.ruler_model.set_vec(labels.into_iter().map(|(x, t)| RulerLabel { x, text: t.into() }).collect::<Vec<_>>());
        }
        let w = self.lanes_size.0;
        let bottom = self.lanes_size.1 - v.footer_h();
        // A title strip `h` high at `y` that is on screen: its x and width there.
        let strip = |x: f32, y: f32, sw: f32, h: f32| {
            let shown = x <= w && x + sw >= 0.0 && y >= v.tracks_top() - 1.0 && y + h <= bottom;
            shown.then(|| (x.max(0.0), (x + sw).min(w) - x.max(0.0)))
        };
        let folders = self.clip_ids.iter().map(Some).chain(std::iter::repeat(None));
        let clips = self.clip_vis.iter().chain(self.rec.live_vis.iter()).zip(folders).filter_map(|(c, id)| {
            let (cx, y, cw, _) = c.rect(&v);
            let (x, w) = strip(cx, y, cw, timeline::CLIP_HEADER)?;
            let folder = id
                .filter(|_| x == cx)
                .and_then(|&id| Some((self.take_chevron(id, cw)?, crate::takes::Folder::of(self.project(), id)?.takes())));
            Some(ClipLabel {
                x,
                y,
                w,
                h: timeline::CLIP_HEADER,
                text: c.name.clone().into(),
                fold: folder.map_or(0, |(open, _)| 1 + open as i32),
                takes: folder.map_or(0, |(_, n)| n as i32),
                live: c.color == RECORD_RED,
            })
        });
        let takes = self.takes.vis.iter().filter_map(|t| {
            let (tx, y, tw, _) = t.rect(&v);
            let (x, w) = strip(tx, y, tw, timeline::CLIP_HEADER)?;
            Some(ClipLabel { x, y, w, h: timeline::CLIP_HEADER, text: t.look.name.clone().into(), fold: 0, takes: 0, live: false })
        });
        let labels: Vec<ClipLabel> = clips.chain(takes).collect();
        let same = self.clips_model.row_count() == labels.len()
            && labels.iter().enumerate().all(|(i, l)| self.clips_model.row_data(i).as_ref() == Some(l));
        if !same {
            self.clips_model.set_vec(labels);
        }
    }
}

/// Mini note view of a MIDI clip: (rel start, rel length, rel pitch 0 top .. 1 bottom).
/// `shift` = ticks the clip start moved (left-resize preview).
pub(crate) fn mini_notes(notes: &[(dstudio_core::Note, bool)], shift: Ticks, len: Ticks) -> Vec<[f32; 4]> {
    if notes.is_empty() || len <= 0 {
        return Vec::new();
    }
    let lo = notes.iter().map(|n| n.0.pitch).min().unwrap_or(60) as f32;
    let hi = notes.iter().map(|n| n.0.pitch).max().unwrap_or(60) as f32;
    let pad = ((12.0 - (hi - lo)) / 2.0).max(0.0);
    let (lo, hi) = (lo - pad, hi + pad);
    notes
        .iter()
        .filter_map(|&(n, repeat)| {
            let s = n.start - shift;
            (s < len && s + n.length > 0).then(|| {
                let s0 = s.max(0);
                [
                    s0 as f32 / len as f32,
                    ((s + n.length).min(len) - s0) as f32 / len as f32,
                    (hi - n.pitch as f32) / (hi - lo).max(1.0),
                    if repeat { 0.5 } else { 1.0 },
                ]
            })
        })
        .collect()
}

/// Why `name` can't name a project folder, if it can't: empty, too long, a path separator or a
/// character the file systems refuse, or a leading dot (a hidden folder).
pub(crate) fn check_project_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("the name is empty");
    }
    if name.chars().count() > 128 {
        return Err("the name is longer than 128 characters");
    }
    if name.starts_with('.') {
        return Err("the name can't start with a dot");
    }
    if name.chars().any(|c| matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()) {
        return Err("the name can't contain / \\ : * ? \" < > |");
    }
    Ok(())
}

/// The project's name for its folder `dir` (`Song.dsproj` is "Song").
fn project_name_of(dir: &Path) -> Option<String> {
    dir.file_stem().and_then(|s| s.to_str()).map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

/// A stopped transport's playhead (see [`Controller::playhead_state`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlayheadState {
    frame: i64,
    paused: bool,
    cue: Option<i64>,
}

/// Playhead on stop: with Return to start, playback resumes where the previous one started,
/// unless the playhead was moved since it stopped; Stop in place resumes where it stopped.
/// Where Play starts: a position the user chose since the last pause, else the last playback's
/// start after a pause (Return to start), else wherever the transport is (None).
fn play_from(stop_in_place: bool, play_start: Option<i64>, paused: bool, cue: Option<i64>) -> Option<i64> {
    cue.or(play_start.filter(|_| paused && !stop_in_place))
}

/// Shortest a MIDI clip gets from an edge drag: a beat, or its own length when it is shorter.
fn midi_min_len(len: Ticks) -> Ticks {
    len.clamp(0, PPQ)
}

/// Start of a MIDI clip `orig` = (start, length) whose left edge is dragged to tick `want`: the
/// end stays, and the clip keeps at least [midi_min_len].
fn midi_left_start(want: Ticks, orig: (Ticks, Ticks)) -> Ticks {
    let end = orig.0 + orig.1;
    want.clamp(0, (end - midi_min_len(orig.1)).max(0))
}

/// End of a MIDI clip `orig` = (start, length) whose right edge is dragged to tick `want`.
fn midi_right_end(want: Ticks, orig: (Ticks, Ticks)) -> Ticks {
    want.max(orig.0 + midi_min_len(orig.1))
}

/// Timeline length of an audio clip `orig` ticks long stretched to `want` ticks: within the warp
/// speed range, and at least a quarter beat unless the clip is already shorter.
fn stretched_len(want: Ticks, orig: Ticks) -> Ticks {
    use dstudio_core::warp::{MAX_SPEED, MIN_SPEED};
    let hi = orig as f64 / MIN_SPEED;
    let lo = (orig as f64 / MAX_SPEED).max(orig.min(PPQ / 4) as f64).min(hi);
    (want as f64).clamp(lo, hi).round() as Ticks
}

#[cfg(test)]
mod tests {
    #[test]
    fn project_names_that_cannot_name_a_folder_are_refused() {
        use super::check_project_name as check;
        assert!(check("My Song 2").is_ok());
        assert!(check("Café — take 3").is_ok());
        for bad in ["", ".hidden", "a/b", "a:b", "a\\b", "what?", &"x".repeat(129)] {
            assert!(check(bad).is_err(), "{bad:?}");
        }
    }

    use super::*;

    #[test]
    fn short_midi_clip_edges_keep_their_length_floor() {
        // A clip from 0 to half a beat: the left edge used to panic (clamp(0, -PPQ / 2)).
        let short = (0, PPQ / 2);
        assert_eq!(midi_left_start(PPQ, short), 0, "the left edge can't pass the end");
        assert_eq!(midi_left_start(-5, short), 0);
        assert_eq!(midi_right_end(0, short), PPQ / 2, "a sub-beat clip isn't snapped out to a beat");
        assert_eq!(midi_right_end(3 * PPQ, short), 3 * PPQ);
        // Clips of a beat or more keep the one-beat minimum.
        let long = (4 * PPQ, 4 * PPQ);
        assert_eq!(midi_left_start(10 * PPQ, long), 7 * PPQ);
        assert_eq!(midi_left_start(5 * PPQ, long), 5 * PPQ);
        assert_eq!(midi_right_end(4 * PPQ, long), 5 * PPQ);
    }
    #[test]
    fn stretching_a_very_short_audio_clip_stays_in_range() {
        // 10 ticks: the quarter-beat floor (PPQ / 4) is above the slowest stretch (80 ticks), which panicked.
        assert_eq!(stretched_len(0, 10), 10);
        assert_eq!(stretched_len(1000, 10), 80);
        assert_eq!(stretched_len(40, 10), 40);
        // A normal clip: the quarter-beat floor and the speed range still apply.
        assert_eq!(stretched_len(0, 4 * PPQ), (4 * PPQ) / 8);
        assert_eq!(stretched_len(0, PPQ), PPQ / 4);
        assert_eq!(stretched_len(100 * PPQ, PPQ), 8 * PPQ);
    }
    #[test]
    fn playhead_on_stop() {
        assert_eq!(play_from(false, Some(100), true, None), Some(100), "Return to start");
        assert_eq!(play_from(false, Some(100), false, Some(900)), Some(900), "a seek since the pause wins");
        assert_eq!(play_from(false, Some(100), false, Some(0)), Some(0), "Stop since the pause");
        assert_eq!(play_from(true, Some(100), true, None), None, "Stop in place");
        assert_eq!(play_from(true, Some(100), false, Some(900)), Some(900), "Stop in place still honours a seek");
        assert_eq!(play_from(false, None, false, None), None, "first playback");
    }
    /// CHR-24: imports finish on worker threads in any order. A file meant for the selected audio
    /// track must land there even when a later import (on a new track) finishes first and
    /// selects its own track.
    #[test]
    fn import_target_survives_completion_order() {
        let engine = Arc::new(Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, Project::default());
        let dir = std::env::temp_dir().join(format!("dstudio-import-order-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.wav"), dir.join("b.wav"));
        crate::wavgen::write_wav(&a, 48_000, 1, &vec![0.25; 4_800]).unwrap();
        crate::wavgen::write_wav(&b, 48_000, 1, &vec![0.25; 4_800]).unwrap();
        c.import_files(vec![a.clone()], ImportTarget::Selected, Some(0));
        c.import_files(vec![b], ImportTarget::NewTrack, Some(10 * PPQ));
        let mut done: Vec<JobResult> = (0..2).map(|_| c.jobs_rx.recv_timeout(Duration::from_secs(20)).expect("import result")).collect();
        done.sort_by_key(|j| matches!(j, JobResult::Imported { path, .. } if *path == a));
        for j in done {
            c.jobs_tx.send(j).unwrap();
        }
        c.poll_jobs();
        let _ = std::fs::remove_dir_all(&dir);
        let starts: Vec<Vec<Ticks>> = c.project().tracks.iter().map(|t| t.clips.iter().map(|k| k.start).collect()).collect();
        assert_eq!(starts, vec![vec![0], vec![], vec![10 * PPQ]]);
    }
    /// The poll timer redraws the window when this says so: never for an idle AI app server, always
    /// for a call or a finished job.
    #[test]
    fn poll_jobs_reports_work_only_when_there_was_some() {
        let engine = Arc::new(Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, Project::default());
        c.mcp.server = Some(crate::mcp::start(c.jobs_tx.clone(), None).unwrap());
        assert!(!c.poll_jobs(), "an idle server");

        let (reply, _answer) = channel();
        let call = crate::mcp::McpCall::new("Test".into(), "get_project".into(), serde_json::json!({}), reply);
        c.jobs_tx.send(JobResult::Mcp(call)).unwrap();
        assert!(c.poll_jobs(), "an AI app call");
        assert!(!c.poll_jobs(), "the call is done");

        c.pending_jobs += 1;
        c.jobs_tx.send(JobResult::TestTone(Err("no file".into()))).unwrap();
        assert!(c.poll_jobs(), "the last pending job");
        assert_eq!(c.pending_jobs, 0);
        assert!(!c.poll_jobs(), "the job is done");
    }
    /// A loaded name with its own surrounding spaces: committing the field untouched keeps it and
    /// adds no undo step; a real edit is trimmed.
    #[test]
    fn an_untouched_rename_keeps_a_loaded_name() {
        let engine = Arc::new(Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut p = Project::default();
        p.tracks[0].name = "  Bass  ".into();
        let mut c = Controller::new(engine, p);
        let (id, rev) = (c.project().tracks[0].id, c.doc.revision());
        c.rename_track(id, "  Bass  ");
        assert_eq!((c.project().tracks[0].name.as_str(), c.doc.revision()), ("  Bass  ", rev));
        c.rename_track(id, "  Sub bass ");
        assert_eq!(c.project().tracks[0].name, "Sub bass");
        assert_ne!(c.doc.revision(), rev);
    }
    /// A splitter drag forgets only its own panel's collapse-button height: the mixer, shut by
    /// the button at a custom height, still reopens there after the Devices panel is dragged.
    #[test]
    fn a_drag_keeps_another_panels_restore_height() {
        let engine = Arc::new(Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, Project::default());
        c.bottom_restore.insert("mixer", Some(400.0));
        c.bottom_restore.insert("devices", None);
        c.mixer_open = false;
        c.bottom_tab = BottomTab::Devices;
        c.bottom_resize(0, 500.0);
        c.bottom_resize(1, 400.0);
        c.bottom_resize(2, 400.0);
        assert_eq!(c.bottom_restore.get("mixer"), Some(&Some(400.0)));
        assert!(!c.bottom_restore.contains_key("devices"));
    }
    /// Two quick reverses of one audio clip are two undo steps: one Undo leaves it reversed.
    #[test]
    fn each_reverse_is_its_own_undo_step() {
        let engine = Arc::new(Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, Project::default());
        let (asset, clip, track) = (AssetId(9001), ClipId(9002), TrackId(9003));
        c.execute(Command::Batch {
            label: "Fixture".into(),
            commands: vec![
                Command::AddAsset {
                    asset: Asset {
                        id: asset,
                        relative_path: None,
                        absolute_path: "fixture.wav".into(),
                        sample_rate: 48_000.0,
                        channels: 2,
                        frames: 48_000,
                    },
                },
                Command::AddTrack { index: None, track: Track::new(track, TrackKind::Audio, "Audio", next_track_color(c.project())) },
                Command::AddClip {
                    track,
                    clip: Clip {
                        id: clip,
                        asset,
                        name: "Loop".into(),
                        start: 0,
                        source_offset: 0,
                        source_length: 48_000,
                        gain: 1.0,
                        warp: Default::default(),
                        disabled: false,
                        clip_loop: None,
                        fades: Default::default(),
                        takes: Vec::new(),
                        comp: Vec::new(),
                    },
                },
            ],
        });
        c.select_clip(Some(clip));
        c.reverse_clip();
        c.reverse_clip();
        assert!(!c.project().clip(clip).unwrap().warp.reverse, "reversed twice");
        c.undo();
        assert!(c.project().clip(clip).unwrap().warp.reverse, "one Undo goes back to after the first reverse");
    }
    /// A master volume lane being drawn must not bring a muted master back.
    #[test]
    fn a_muted_master_ignores_a_lane_being_drawn() {
        let engine = Arc::new(Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, Project::default());
        let lane = dstudio_core::AutomationLane {
            target: dstudio_core::AutomationTarget::Volume,
            enabled: true,
            points: vec![dstudio_core::AutoPoint { time: 0, value: 1.0, curve: 0.0 }],
        };
        c.auto.pending = Some((None, lane));
        assert_eq!(c.current_snapshot().master_automation.len(), 1, "unmuted: the drawn lane plays");
        c.execute(Command::SetMasterMute { mute: true });
        let snap = c.current_snapshot();
        assert!(snap.master_automation.is_empty() && snap.master_gain == 0.0);
    }
    #[test]
    fn open_clears_previous_session_when_publish_fails() {
        let engine = Arc::new(Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(Arc::clone(&engine), Project::default());
        let inst = c.project().tracks[1].id;
        let mut mc = dstudio_core::MidiClip::empty(0, dstudio_core::PPQ * 4);
        mc.notes.push(dstudio_core::Note { id: 1, pitch: 60, start: 0, length: dstudio_core::PPQ * 2, velocity: 100, muted: false });
        assert!(c.execute(Command::AddMidiClip { track: inst, clip: mc }));
        assert!(c.published_rev.is_some());
        engine.play().unwrap();
        let mut buf = vec![0.0f32; 512 * 2];
        engine.render_offline(&mut buf).unwrap();
        assert!(buf.iter().any(|&s| s.abs() > 1e-4), "first project renders audio");
        engine.stop().unwrap();

        // Save a project whose session is rejected by the engine on publish (synth out of range).
        let mut bad = Project::default();
        bad.tracks[1].synth.output = 999.0;
        let dir = std::env::temp_dir().join(format!("dstudio-open-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        persist::save(&bad, &dir).unwrap();

        assert!(c.open(&dir));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(c.published_rev.is_none(), "rejected publish must leave published_rev unset");
        engine.seek(0).unwrap();
        engine.play().unwrap();
        buf.fill(0.0);
        engine.render_offline(&mut buf).unwrap();
        assert!(buf.iter().all(|&s| s == 0.0), "previous project must stop playing");
    }

    #[test]
    fn open_and_replace_project_retire_colliding_plugin_instances() {
        use dstudio_core::{Device, DeviceId, PluginFormat, PluginKind, PluginRef, device::b64};

        let clap_path = dstudio_engine::test_plugin_dir().join("DStudioTestGain.clap");
        let gain_state = |g: f32| b64::encode(&g.to_le_bytes());
        let read_gain = |encoded: &str| -> f32 {
            let bytes = b64::decode(encoded).expect("valid base64 state");
            assert_eq!(bytes.len(), 4);
            f32::from_le_bytes(bytes.try_into().unwrap())
        };
        let make_plugin = |path: &Path| PluginRef {
            format: PluginFormat::Clap,
            id: "studio.dstudio.test.gain".into(),
            path: Some(path.to_string_lossy().into_owned()),
            name: "DStudio Test Gain".into(),
            vendor: "DStudio".into(),
            version: "1.0.0".into(),
            kind: PluginKind::Effect,
        };
        let catalog_entry =
            |path: &Path| dstudio_engine::PluginInfo { plugin: make_plugin(path), has_editor: false, audio_inputs: 2, audio_outputs: 2 };
        let make_project = |path: PathBuf, gain: f32| {
            let mut p = Project::default();
            p.tracks[0].devices.push(Device { id: DeviceId(10), state: Some(gain_state(gain)), ..Device::new(make_plugin(&path)) });
            p.next_id = p.next_id.max(11);
            p
        };

        let base = std::env::temp_dir().join(format!("dstudio-h3-test-{}", std::process::id()));
        let dir_a = base.join("proj_a.dsproj");
        let dir_b = base.join("proj_b.dsproj");
        let _ = std::fs::remove_dir_all(&base);

        let proj_a = make_project(clap_path.clone(), 0.25);
        let proj_b = make_project(clap_path.clone(), 0.75);
        persist::save(&proj_a, &dir_a).unwrap();
        persist::save(&proj_b, &dir_b).unwrap();

        let engine = Arc::new(Engine::new(dstudio_engine::Config::default()).unwrap());
        engine.set_plugin_catalog(&[catalog_entry(&clap_path)]);
        let mut c = Controller::new(Arc::clone(&engine), Project::default());

        // Open A and mutate its live plugin state to 0.90.
        assert!(c.open(&dir_a));
        assert!(engine.plugin_load_errors().is_empty());
        engine.plugin_set_param(10, 0, 0.90).unwrap();
        engine.play().unwrap();
        let mut buf = vec![0.0f32; 256 * 2];
        engine.render_offline(&mut buf).unwrap();
        engine.stop().unwrap();
        let live_a = engine.plugin_states().into_iter().find(|(id, _)| id.0 == 10).unwrap().1;
        assert!((read_gain(&live_a) - 0.90).abs() < 1e-5);

        // Open B (same DeviceId 10 & plugin id): must apply B's saved 0.75, not reuse 0.90.
        assert!(c.open(&dir_b));
        let live_b = engine.plugin_states().into_iter().find(|(id, _)| id.0 == 10).unwrap().1;
        assert!((read_gain(&live_b) - 0.75).abs() < 1e-5);
        c.prepare_for_save();
        let saved_b = c.project().tracks[0].devices[0].state.as_deref().unwrap();
        assert!((read_gain(saved_b) - 0.75).abs() < 1e-5);

        // replace_project(A) must likewise retire B and apply A's 0.25.
        c.replace_project(proj_a);
        let live_a2 = engine.plugin_states().into_iter().find(|(id, _)| id.0 == 10).unwrap().1;
        assert!((read_gain(&live_a2) - 0.25).abs() < 1e-5);

        // Failed plugin load is cleared and retried on reopening once path is valid.
        let missing_path = base.join("nonexistent-missing.clap");
        engine.set_plugin_catalog(&[catalog_entry(&missing_path)]);
        let proj_missing = make_project(missing_path, 0.50);
        c.replace_project(proj_missing);
        assert!(engine.plugin_load_errors().iter().any(|(id, _)| id.0 == 10));
        engine.set_plugin_catalog(&[catalog_entry(&clap_path)]);
        assert!(c.open(&dir_a));
        assert!(engine.plugin_load_errors().is_empty());
        assert!(c.devices.load_errors.is_empty());
        let live_retry = engine.plugin_states().into_iter().find(|(id, _)| id.0 == 10).unwrap().1;
        assert!((read_gain(&live_retry) - 0.25).abs() < 1e-5);

        let _ = std::fs::remove_dir_all(&base);
    }
}
