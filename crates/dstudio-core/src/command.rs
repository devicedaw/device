//! Structured edit commands.
//!
//! Every mutation of the project goes through [`Command::apply`], which validates
//! its arguments, mutates the model and returns the exact inverse command.
//! The same commands are used by the UI, keyboard shortcuts, scripting, tests
//! and the AI assistant (they are serde-serialisable, so an LLM tool call can
//! be deserialised straight into a `Command` and validated before execution).

use crate::automation::{AutomationLane, AutomationTarget};
use crate::comp::{self, ClipTakes};
use crate::controllers::{self, Controller, ControllerPoint};
use crate::device::{Device, DeviceId, DeviceSample, ModLink, PluginKind};
use crate::instrument::SynthParams;
use crate::midi::{self, MidiClip, Note};
use crate::midi_takes::{MidiTakeState, MidiTakes};
use crate::model::*;
use crate::steps::{self, StepPattern};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// What a `SetComposer` does (its undo label).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComposerEdit {
    Create,
    Load,
    Original,
    Keep,
    Type,
    Genre,
    Controls,
    Shape,
}

impl ComposerEdit {
    pub fn label(self) -> &'static str {
        match self {
            ComposerEdit::Create => "Create Patterns",
            ComposerEdit::Load => "Load Pattern",
            ComposerEdit::Original => "Load Original",
            ComposerEdit::Keep => "Keep Pattern",
            ComposerEdit::Type => "Pattern Type Change",
            ComposerEdit::Genre => "Pattern Genre Change",
            ComposerEdit::Controls => "Pattern Controls Change",
            ComposerEdit::Shape => "Shape Change",
        }
    }
}

#[derive(Debug, Error, PartialEq)]
pub enum EditError {
    #[error("track {0:?} not found")]
    TrackNotFound(TrackId),
    #[error("clip {0:?} not found")]
    ClipNotFound(ClipId),
    #[error("section {0:?} not found")]
    SectionNotFound(SectionId),
    #[error("asset {0:?} not found")]
    AssetNotFound(AssetId),
    #[error("invalid value for {field}: {reason}")]
    InvalidValue { field: &'static str, reason: String },
    #[error("id {0} already in use")]
    DuplicateId(u64),
}

fn invalid(field: &'static str, reason: impl Into<String>) -> EditError {
    EditError::InvalidValue { field, reason: reason.into() }
}

/// Limits enforced by validation.
pub const MAX_GAIN: f32 = 3.981_071_7; // +12 dB
pub const MIN_BPM: f64 = 20.0;
pub const MAX_BPM: f64 = 999.0;
/// Latest clip start and longest clip length, in ticks (100,000 4/4 bars at 960 PPQ): far past
/// any song, and small enough that a clip's end and its position in frames cannot overflow.
pub const MAX_TICKS: Ticks = 384_000_000;

/// The undo label of choosing a take.
const CHOOSE_TAKE: &str = "Choose Take";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant, reason = "built once per edit, never on the audio path; boxing `Track` would touch every caller")]
pub enum Command {
    /// Insert a track. If `track.id` is 0 a fresh id is allocated.
    AddTrack {
        index: Option<usize>,
        track: Track,
    },
    RemoveTrack {
        track: TrackId,
    },
    /// The undo of `RemoveTrack`: puts the track back exactly as it was, at `index`, without
    /// the Synth `AddTrack` gives an instrument track that has no instrument. Not accepted from
    /// outside.
    #[serde(skip_deserializing)]
    RestoreTrack {
        index: usize,
        track: Track,
    },
    /// Swap a track for another version of itself, at the same place and with the same id
    /// (Bounce Track in Place). Audio and instrument tracks only; the kind may change between
    /// them, and an audio track holds no MIDI clips. The new version may reuse the old one's clip
    /// and device ids. The inverse is the same command with the old track.
    ReplaceTrack {
        track: Track,
    },
    /// A new name, trimmed, 1..=128 characters.
    RenameTrack {
        track: TrackId,
        name: String,
    },
    /// Move a track to `index` within its group (ordinary tracks first, then the returns).
    MoveTrack {
        track: TrackId,
        index: usize,
    },
    /// A track's colour, an index into the app's track palette.
    SetTrackColor {
        track: TrackId,
        color: ColorIndex,
    },
    /// The undo of `RenameTrack`: puts the previous name back exactly as it was, even one a
    /// rename would refuse (an imported name over 128 characters). Not accepted from outside.
    #[serde(skip_deserializing)]
    RestoreTrackName {
        track: TrackId,
        name: String,
    },
    /// Insert a section at `index` (end when `None`). If `section.id` is 0 a fresh id is allocated.
    InsertSection {
        index: Option<usize>,
        section: Section,
    },
    RemoveSection {
        section: SectionId,
    },
    RenameSection {
        section: SectionId,
        name: String,
    },
    /// A section's colour (0xRRGGBB).
    SetSectionColor {
        section: SectionId,
        color: u32,
    },
    /// Length in ticks, at least one beat. Later sections move with its end.
    SetSectionLength {
        section: SectionId,
        length: Ticks,
    },
    /// Move a section to `index` in the list (sections stay contiguous).
    MoveSection {
        section: SectionId,
        index: usize,
    },
    SetTrackGain {
        track: TrackId,
        gain: f32,
    },
    SetTrackPan {
        track: TrackId,
        pan: f32,
    },
    /// Channel-strip trim in dB ([Track::TRIM_RANGE_DB]).
    SetTrackTrim {
        track: TrackId,
        trim_db: f32,
    },
    /// Stereo width ([Track::WIDTH_RANGE], 1 = unchanged).
    SetTrackWidth {
        track: TrackId,
        width: f32,
    },
    /// Fold the track to mono.
    SetTrackMono {
        track: TrackId,
        mono: bool,
    },
    SetTrackMute {
        track: TrackId,
        mute: bool,
    },
    SetTrackSolo {
        track: TrackId,
        solo: bool,
    },
    SetMasterGain {
        gain: f32,
    },
    SetMasterMute {
        mute: bool,
    },
    /// Register an imported media asset (id 0 → allocate).
    AddAsset {
        asset: Asset,
    },
    RemoveAsset {
        asset: AssetId,
    },
    /// The undo of `RemoveAsset`: puts the asset back at its place in the list. Not accepted
    /// from outside.
    #[serde(skip_deserializing)]
    RestoreAsset {
        index: usize,
        asset: Asset,
    },
    /// Point media assets at files somewhere else (Relink Media): (asset, new absolute path).
    RelinkAssets {
        paths: Vec<(AssetId, String)>,
    },
    /// Insert a clip on a track (id 0 → allocate).
    AddClip {
        track: TrackId,
        clip: Clip,
    },
    RemoveClip {
        clip: ClipId,
    },
    /// Move a clip in time and/or to another track.
    MoveClip {
        clip: ClipId,
        track: TrackId,
        start: Ticks,
    },
    /// Set the visible region of a clip (left/right trim).
    TrimClip {
        clip: ClipId,
        start: Ticks,
        source_offset: u64,
        source_length: u64,
    },
    SetClipGain {
        clip: ClipId,
        gain: f32,
    },
    /// Cut an audio or MIDI clip in two at the absolute timeline position at.
    /// The left part keeps the clip's id; the right part gets new_id (0 means
    /// allocate) and the same name. MIDI notes that cross the cut are cut in
    /// two. A looping clip is cut as it plays: a looping MIDI clip's repeats become notes of
    /// the parts; an audio clip cut inside its looped range gets a third part (the next free
    /// id) so that the right part can finish the loop pass and the third loop from the range's
    /// start. A pattern clip's right part stays a pattern where its grid plays the same from the
    /// cut on, else it becomes notes. Refused where a part would hold no audio.
    SplitClip {
        clip: ClipId,
        at: Ticks,
        new_id: ClipId,
    },
    /// Disable or re-enable an audio or MIDI clip (it stays on the timeline but is silent).
    SetClipEnabled {
        clip: ClipId,
        enabled: bool,
    },
    /// Replace a clip's warp settings. `label` names the edit for undo
    /// ("Set clip speed", "Move warp marker", …); successive edits with the
    /// same label on the same clip coalesce (drags).
    SetClipWarp {
        clip: ClipId,
        warp: crate::warp::ClipWarp,
        label: String,
    },
    /// The song tempo. With tempo changes (spec 015) it sets the point in effect at tick `at`
    /// (the last point at or before it, or the first point before the first change; `None` =
    /// bar 1), as the transport field does at the playhead.
    SetTempo {
        bpm: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<Ticks>,
    },
    /// Replace the tempo map (spec 015): every lane gesture is one of these. Empty `points`
    /// removes the tempo changes; the song then keeps `bpm`, or, when `bpm` is None, the tempo it
    /// had at bar 1. `bpm` is ignored while there are points (the tempo at bar 1 is the first
    /// point's).
    SetTempoMap {
        points: Vec<crate::tempo::TempoPoint>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bpm: Option<f64>,
    },
    /// Replace the chord track: chords sorted by time, none overlapping (see [crate::chord]).
    SetChords {
        chords: Vec<crate::chord::ChordEvent>,
    },
    SetTimeSignature {
        numerator: u8,
        denominator: u8,
    },
    SetLoop {
        enabled: bool,
        start: Ticks,
        end: Ticks,
    },
    /// Set or clear the project key.
    SetProjectKey {
        key: Option<ProjectKey>,
    },
    /// Insert a MIDI clip on an instrument track (id 0 → allocate).
    AddMidiClip {
        track: TrackId,
        clip: MidiClip,
    },
    RemoveMidiClip {
        clip: ClipId,
    },
    /// Move a MIDI clip in time and/or to another instrument track.
    MoveMidiClip {
        clip: ClipId,
        track: TrackId,
        start: Ticks,
    },
    /// Change a MIDI clip's start and length (notes keep clip-relative times).
    ResizeMidiClip {
        clip: ClipId,
        start: Ticks,
        length: Ticks,
    },
    /// Replace all notes of a MIDI clip (draw, erase, move, resize, velocity,
    /// quantize, transpose... each editor gesture is one of these).
    SetMidiNotes {
        clip: ClipId,
        notes: Vec<Note>,
    },
    /// Replace the points of one controller lane of a MIDI clip (spec 039).
    SetControllerPoints {
        clip: ClipId,
        controller: Controller,
        points: Vec<ControllerPoint>,
    },
    /// Make a MIDI clip a pattern clip, or change its pattern (its notes are
    /// re-baked from the grid; notes on keys that aren't rows stay), or with
    /// `None` make it a plain MIDI clip again (the repeats become notes).
    SetStepPattern {
        clip: ClipId,
        pattern: Option<StepPattern>,
    },
    /// Replace a MIDI clip's notes and pattern as they are (the exact inverse
    /// of the two commands above).
    SetMidiContent {
        clip: ClipId,
        notes: Vec<Note>,
        pattern: Option<StepPattern>,
    },
    /// The clip sidebar's pattern list: its state and the clip content it loads
    /// (`crate::library`). The inverse is the same command with the old values.
    SetComposer {
        clip: ClipId,
        edit: ComposerEdit,
        composer: Option<crate::library::Composer>,
        notes: Vec<Note>,
        pattern: Option<StepPattern>,
    },
    /// Replace an instrument track's synth parameters (knob drags coalesce
    /// per track; loading a preset is one step).
    SetSynthParams {
        track: TrackId,
        params: SynthParams,
    },
    /// A MIDI clip's loop (Loop switch, Position, Length, loop bar) and its length.
    SetMidiLoop {
        clip: ClipId,
        clip_loop: Option<midi::ClipLoop>,
        length: Ticks,
    },
    /// An audio clip's loop (Loop switch, timeline right edge while looping).
    SetClipLoop {
        clip: ClipId,
        clip_loop: Option<AudioLoop>,
    },
    /// An audio clip's fade-in and fade-out (ticks).
    SetClipFades {
        clip: ClipId,
        fades: crate::model::ClipFades,
    },
    /// Which take of a looped recording an audio clip plays (index into `Clip::takes`), all of it:
    /// a comp ends.
    SetClipTake {
        clip: ClipId,
        take: usize,
    },
    /// An audio clip's takes and where it plays each of them (`Clip::with_take_over`,
    /// `Clip::without_take`). `label` names the edit for undo.
    SetClipTakes {
        clip: ClipId,
        takes: ClipTakes,
        label: String,
    },
    /// The same for a MIDI clip (`MidiClip::with_midi_take_over`, `MidiClip::without_midi_take`).
    SetMidiTakes {
        clip: ClipId,
        state: MidiTakeState,
        label: String,
    },
    /// The piano roll's scale view of a MIDI clip (root, type, highlight, scale rows).
    SetClipScale {
        clip: ClipId,
        scale: Option<crate::scale::ClipScale>,
    },
    /// The piano roll's Swing of a MIDI clip.
    SetClipSwing {
        clip: ClipId,
        swing: Option<midi::ClipSwing>,
    },
    SetTrackArm {
        track: TrackId,
        arm: bool,
    },
    SetTrackMonitor {
        track: TrackId,
        monitor: bool,
    },
    SetTrackInput {
        track: TrackId,
        input: Option<InputSource>,
    },
    /// Make an audio track play an extra output of another track's instrument plugin, or stop
    /// (`None`) (spec 033). A track takes either a device input or a plugin output.
    SetTrackPluginInput {
        track: TrackId,
        input: Option<PluginInput>,
    },
    /// Insert an effect plugin into a track's chain (id 0 → allocate).
    AddDevice {
        track: TrackId,
        index: Option<usize>,
        device: Device,
    },
    RemoveDevice {
        device: DeviceId,
    },
    /// The undo of `RemoveDevice` on an insert: puts it back exactly as it was, even where
    /// `AddDevice` would refuse it (its chain head has been removed or moved away since). Not
    /// accepted from outside.
    #[serde(skip_deserializing)]
    RestoreDevice {
        track: TrackId,
        index: usize,
        device: Device,
    },
    /// Reorder an insert, possibly onto another track.
    MoveDevice {
        device: DeviceId,
        track: TrackId,
        index: usize,
    },
    /// Bypass toggle.
    SetDeviceEnabled {
        device: DeviceId,
        enabled: bool,
    },
    /// Set or clear an instrument track's instrument plugin (None = built-in synth).
    SetInstrumentPlugin {
        track: TrackId,
        device: Option<Device>,
    },
    /// Set one parameter of a built-in device (plain value in the
    /// parameter's unit; knob drags coalesce per parameter).
    SetDeviceParam {
        device: DeviceId,
        param: String,
        value: f32,
    },
    /// Set several parameters of a built-in device at once (preset load, one
    /// undo step). `preset` becomes the name shown in the card header.
    SetDeviceParams {
        device: DeviceId,
        params: std::collections::BTreeMap<String, f32>,
        preset: Option<String>,
    },
    /// Load, replace or clear (`sample: None`) the audio file in one sample
    /// slot of a built-in device (sampler, pads); slice edits replace the
    /// sample with its new slices.
    SetDeviceSample {
        device: DeviceId,
        slot: u32,
        sample: Option<DeviceSample>,
    },
    /// Pick (or clear) the sidechain source track of a built-in device.
    SetDeviceSidechain {
        device: DeviceId,
        source: Option<TrackId>,
    },
    /// The undo of `SetDeviceSidechain`: puts the previous source back even when a pick would
    /// refuse it (a track deleted since, which the device keeps, or its own track after a move).
    /// Not accepted from outside.
    #[serde(skip_deserializing)]
    RestoreDeviceSidechain {
        device: DeviceId,
        source: Option<TrackId>,
    },
    /// Add a modulation link to a source device (LFO, chain head) at `index`
    /// (None = the end). Refused past three sources per parameter.
    AddModLink {
        source: DeviceId,
        index: Option<usize>,
        link: ModLink,
    },
    RemoveModLink {
        source: DeviceId,
        index: usize,
    },
    /// Undo-only inverse of `RemoveModLink`: restores a previously removed
    /// link without failing when its target device has since been deleted.
    /// Not accepted from outside.
    #[serde(skip_deserializing)]
    RestoreModLink {
        source: DeviceId,
        index: usize,
        link: ModLink,
    },
    /// Change a link's range (amount drags coalesce per link).
    SetModLink {
        source: DeviceId,
        index: usize,
        min: f32,
        max: f32,
    },
    /// Put an insert into the chain headed by `chain` (it must follow the
    /// head or its members) or take it out (None).
    SetDeviceChain {
        device: DeviceId,
        chain: Option<DeviceId>,
    },
    /// The undo of `SetDeviceChain`: puts the previous head back even when the device no longer
    /// follows it. Not accepted from outside.
    #[serde(skip_deserializing)]
    RestoreDeviceChain {
        device: DeviceId,
        chain: Option<DeviceId>,
    },
    /// Rename a device's card (None = the plugin name).
    SetDeviceLabel {
        device: DeviceId,
        label: Option<String>,
    },
    /// Rename macro `index` of a chain head ("" = default name).
    SetMacroName {
        device: DeviceId,
        index: usize,
        name: String,
    },
    /// Card fold state; `collapsed` hides a chain head's members.
    SetDeviceView {
        device: DeviceId,
        folded: bool,
        collapsed: bool,
    },
    /// Parameters shown on a third-party plugin's card, in order.
    SetCardParams {
        device: DeviceId,
        params: Vec<u32>,
    },
    /// Swap an insert for another device in the same slot (and chain). The
    /// new device's id 0 allocates one. Neither of the two may be a chain head.
    ReplaceDevice {
        device: DeviceId,
        with: Device,
    },
    /// Create, replace (points, enabled) or delete (`lane: None`) the lane for
    /// `target` on a track, or on the master when `track` is None.
    SetAutomationLane {
        track: Option<TrackId>,
        target: AutomationTarget,
        lane: Option<AutomationLane>,
    },
    /// The undo of deleting a lane: puts it back at its place in the list. Not accepted from
    /// outside.
    #[serde(skip_deserializing)]
    RestoreAutomationLane {
        track: Option<TrackId>,
        index: usize,
        lane: AutomationLane,
    },
    /// Replace a track's sends into return tracks (spec 002). The app wraps adds and removals in
    /// a labelled `Batch` ("Add Send", "Remove Send"); level drags coalesce per track.
    SetSends {
        track: TrackId,
        sends: Vec<TrackSend>,
    },
    /// Route a track's output to a return track, or to the master (`None`).
    SetTrackOutput {
        track: TrackId,
        output: Option<TrackId>,
    },
    /// Several commands applied atomically (all or nothing).
    Batch {
        label: String,
        commands: Vec<Command>,
    },
}

impl Command {
    /// Human-readable label used for "Undo ⟨label⟩" (the Edit menu
    /// titles the action, e.g. "Undo Shortcut Change").
    pub fn label(&self) -> String {
        match self {
            Command::AddTrack { track, .. } | Command::RestoreTrack { track, .. } => format!("Add {} Track", kind_name(track.kind)),
            Command::ReplaceTrack { .. } => "Replace Track".into(),
            Command::RemoveTrack { .. } => "Delete Track".into(),
            Command::RenameTrack { .. } | Command::RestoreTrackName { .. } => "Rename Track".into(),
            Command::MoveTrack { .. } => "Move Track".into(),
            Command::SetTrackColor { .. } => "Track Color Change".into(),
            Command::InsertSection { .. } => "Add Section".into(),
            Command::RemoveSection { .. } => "Delete Section".into(),
            Command::RenameSection { .. } => "Rename Section".into(),
            Command::SetSectionColor { .. } => "Section Color".into(),
            Command::SetSectionLength { .. } => "Resize Section".into(),
            Command::MoveSection { .. } => "Move Section".into(),
            Command::SetTrackGain { .. } => "Track Volume Change".into(),
            Command::SetTrackPan { track: TrackId::MASTER, .. } => "Master Pan Change".into(),
            Command::SetTrackPan { .. } => "Track Pan Change".into(),
            Command::SetTrackTrim { track: TrackId::MASTER, .. } => "Master Trim Change".into(),
            Command::SetTrackTrim { .. } => "Trim Change".into(),
            Command::SetTrackWidth { .. } => "Width Change".into(),
            Command::SetTrackMono { .. } => "Mono Change".into(),
            Command::SetTrackMute { .. } => "Mute Change".into(),
            Command::SetTrackSolo { .. } => "Solo Change".into(),
            Command::SetMasterGain { .. } => "Master Volume Change".into(),
            Command::SetMasterMute { .. } => "Master Mute Change".into(),
            Command::AddAsset { .. } | Command::RestoreAsset { .. } => "Import Audio".into(),
            Command::RemoveAsset { .. } => "Remove Audio".into(),
            Command::RelinkAssets { .. } => "Relink Media".into(),
            Command::AddClip { .. } => "Add Clip".into(),
            Command::RemoveClip { .. } => "Delete Clip".into(),
            Command::MoveClip { .. } => "Move Clip".into(),
            Command::TrimClip { .. } => "Trim Clip".into(),
            Command::SetClipGain { .. } => "Clip Gain Change".into(),
            Command::SplitClip { .. } => "Split Clip".into(),
            Command::SetClipEnabled { enabled, .. } => (if *enabled { "Enable Clip" } else { "Disable Clip" }).into(),
            Command::SetClipWarp { label, .. } | Command::SetClipTakes { label, .. } | Command::SetMidiTakes { label, .. } => label.clone(),
            Command::SetTempo { .. } => "Tempo Change".into(),
            Command::SetTempoMap { points, .. } => {
                (if points.is_empty() { "Delete Tempo Automation" } else { "Edit Tempo Automation" }).into()
            }
            Command::SetChords { .. } => "Edit Chords".into(),
            Command::SetTimeSignature { .. } => "Time Signature Change".into(),
            Command::SetLoop { .. } => "Loop Change".into(),
            Command::SetProjectKey { .. } => "Key Change".into(),
            Command::AddMidiClip { .. } => "Insert MIDI Clip".into(),
            Command::RemoveMidiClip { .. } => "Delete Clip".into(),
            Command::MoveMidiClip { .. } => "Move Clip".into(),
            Command::ResizeMidiClip { .. } => "Resize Clip".into(),
            Command::SetMidiNotes { .. } | Command::SetMidiContent { .. } => "Edit Notes".into(),
            Command::SetControllerPoints { .. } => "Edit Controller".into(),
            Command::SetComposer { edit, .. } => edit.label().into(),
            Command::SetStepPattern { pattern: Some(_), .. } => "Edit Step Sequencer".into(),
            Command::SetStepPattern { pattern: None, .. } => "Convert to MIDI Clip".into(),
            Command::SetSynthParams { .. } => "Synth Parameter Change".into(),
            Command::SetMidiLoop { .. } | Command::SetClipLoop { .. } => "Clip Loop".into(),
            Command::SetClipScale { .. } => "Clip Scale".into(),
            Command::SetClipSwing { .. } => "Swing".into(),
            Command::SetClipFades { .. } => "Clip Fade Change".into(),
            Command::SetClipTake { .. } => CHOOSE_TAKE.into(),
            Command::SetTrackArm { arm, .. } => (if *arm { "Arm Track" } else { "Disarm Track" }).into(),
            Command::SetTrackMonitor { .. } => "Input Monitoring Change".into(),
            Command::SetTrackInput { .. } => "Input Change".into(),
            Command::SetTrackPluginInput { .. } => "Input Change".into(),
            Command::AddDevice { device, .. } | Command::RestoreDevice { device, .. } => format!("Add {}", device.plugin.name),
            Command::RemoveDevice { .. } => "Remove Device".into(),
            Command::MoveDevice { .. } => "Move Device".into(),
            Command::SetDeviceEnabled { enabled, .. } => (if *enabled { "Enable Device" } else { "Bypass Device" }).into(),
            Command::SetDeviceParam { .. } => "Device Parameter Change".into(),
            Command::SetDeviceParams { preset: Some(name), .. } => format!("Load Preset {name}"),
            Command::SetDeviceParams { preset: None, .. } => "Device Parameters Change".into(),
            Command::SetDeviceSidechain { .. } | Command::RestoreDeviceSidechain { .. } => "Sidechain Change".into(),
            Command::SetDeviceSample { sample: None, .. } => "Remove Sample".into(),
            Command::SetDeviceSample { sample: Some(_), .. } => "Sample Change".into(),
            Command::SetInstrumentPlugin { device, .. } => match device {
                Some(d) => format!("Load {}", d.plugin.name),
                None => "Use Built-in Synth".into(),
            },
            Command::SetAutomationLane { lane, target, .. } => match lane {
                None => format!("Delete {} Automation", target.labels().1),
                Some(_) => format!("Edit {} Automation", target.labels().1),
            },
            Command::RestoreAutomationLane { lane, .. } => format!("Edit {} Automation", lane.target.labels().1),
            Command::AddModLink { .. } | Command::RestoreModLink { .. } => "Add Modulation".into(),
            Command::RemoveModLink { .. } => "Remove Modulation".into(),
            Command::SetModLink { .. } => "Modulation Amount Change".into(),
            Command::SetDeviceChain { chain: Some(_), .. } | Command::RestoreDeviceChain { chain: Some(_), .. } => {
                "Move Effect into Chain".into()
            }
            Command::SetDeviceChain { chain: None, .. } | Command::RestoreDeviceChain { chain: None, .. } => {
                "Remove Effect from Chain".into()
            }
            Command::SetDeviceLabel { .. } => "Rename Device".into(),
            Command::SetMacroName { .. } => "Rename Macro".into(),
            Command::SetDeviceView { folded, .. } => (if *folded { "Fold Device" } else { "Unfold Device" }).into(),
            Command::SetCardParams { .. } => "Device Controls Change".into(),
            Command::ReplaceDevice { with, .. } => format!("Swap to {}", with.plugin.name),
            Command::SetSends { .. } => "Send Level Change".into(),
            Command::SetTrackOutput { .. } => "Output Change".into(),
            Command::Batch { label, .. } => label.clone(),
        }
    }

    /// Key used to coalesce rapid successive edits (e.g. a fader drag) into a
    /// single undo step. `None` means never coalesce.
    pub fn coalesce_key(&self) -> Option<String> {
        match self {
            Command::SetTrackGain { track, .. } => Some(format!("gain:{}", track.0)),
            Command::SetTrackPan { track, .. } => Some(format!("pan:{}", track.0)),
            // One drag moves the volume or the pan of several tracks.
            Command::Batch { commands, .. }
                if commands.iter().all(|c| matches!(c, Command::SetTrackGain { .. } | Command::SetTrackPan { .. })) =>
            {
                commands.iter().map(Command::coalesce_key).collect::<Option<Vec<_>>>().map(|keys| keys.join(","))
            }
            Command::SetTrackTrim { track, .. } => Some(format!("trim:{}", track.0)),
            Command::SetTrackWidth { track, .. } => Some(format!("width:{}", track.0)),
            Command::SetSends { track, .. } => Some(format!("sends:{}", track.0)),
            Command::SetMasterGain { .. } => Some("master_gain".into()),
            Command::SetClipGain { clip, .. } => Some(format!("clipgain:{}", clip.0)),
            Command::SetClipWarp { clip, label, .. } => Some(format!("clipwarp:{}:{label}", clip.0)),
            Command::SetTempo { at: None, .. } => Some("tempo".into()),
            Command::SetTempo { at: Some(t), .. } => Some(format!("tempo:{t}")),
            Command::SetSynthParams { track, params } => Some(format!("synth:{}:{}", track.0, params.preset)),
            Command::SetDeviceParam { device, param, .. } => Some(format!("devparam:{}:{param}", device.0)),
            Command::SetModLink { source, index, .. } => Some(format!("modlink:{}:{index}", source.0)),
            Command::SetComposer { clip, edit: ComposerEdit::Shape, .. } => Some(format!("shape:{}", clip.0)),
            Command::SetComposer { clip, edit: ComposerEdit::Controls, .. } => Some(format!("patterncontrols:{}", clip.0)),
            _ => None,
        }
    }

    /// Validate and apply; returns the inverse command. On error the project is unchanged.
    pub fn apply(self, p: &mut Project) -> Result<Command, EditError> {
        match self {
            Command::AddTrack { index, track } => add_track(p, index, track, false),
            Command::RestoreTrack { index, track } => add_track(p, Some(index), track, true),
            Command::ReplaceTrack { track } => replace_track(p, track),
            Command::RemoveTrack { track } => remove_track(p, track),
            Command::InsertSection { index, section } => insert_section(p, index, section),
            Command::RemoveSection { section } => remove_section(p, section),
            Command::RenameSection { section, name } => rename_section(p, section, name),
            Command::SetSectionColor { section, color } => set_section_color(p, section, color),
            Command::SetSectionLength { section, length } => set_section_length(p, section, length),
            Command::MoveSection { section, index } => move_section(p, section, index),
            Command::RenameTrack { track, name } => rename_track(p, track, name),
            Command::RestoreTrackName { track, name } => restore_track_name(p, track, name),
            Command::SetTrackGain { track, gain } => set_track_gain(p, track, gain),
            Command::SetTrackPan { track, pan } => set_track_pan(p, track, pan),
            Command::SetTrackTrim { track, trim_db } => set_track_trim(p, track, trim_db),
            Command::SetTrackWidth { track, width } => set_track_width(p, track, width),
            Command::SetTrackMono { track, mono } => set_track_mono(p, track, mono),
            Command::MoveTrack { track, index } => move_track(p, track, index),
            Command::SetTrackColor { track, color } => set_track_color(p, track, color),
            Command::SetTrackMute { track, mute } => set_track_mute(p, track, mute),
            Command::SetTrackSolo { track, solo } => set_track_solo(p, track, solo),
            Command::SetMasterGain { gain } => set_master_gain(p, gain),
            Command::SetMasterMute { mute } => set_master_mute(p, mute),
            Command::AddAsset { asset } => add_asset(p, asset),
            Command::RemoveAsset { asset } => remove_asset(p, asset),
            Command::RestoreAsset { index, asset } => restore_asset(p, index, asset),
            Command::RelinkAssets { paths } => relink_assets(p, paths),
            Command::AddClip { track, clip } => add_clip(p, track, clip),
            Command::RemoveClip { clip } => remove_clip(p, clip),
            Command::MoveClip { clip, track, start } => move_clip(p, clip, track, start),
            Command::TrimClip { clip, start, source_offset, source_length } => trim_clip(p, clip, start, source_offset, source_length),
            Command::SetClipLoop { clip, clip_loop } => set_clip_loop(p, clip, clip_loop),
            Command::SetClipFades { clip, fades } => set_clip_fades(p, clip, fades),
            Command::SetClipTake { clip, take } => set_clip_take(p, clip, take),
            Command::SetClipTakes { clip, takes, label } => set_clip_takes(p, clip, takes, label),
            Command::SetMidiTakes { clip, state, label } => set_midi_takes(p, clip, state, label),
            Command::SetClipGain { clip, gain } => set_clip_gain(p, clip, gain),
            Command::SplitClip { clip, at, new_id } => split_clip(p, clip, at, new_id),
            Command::SetClipEnabled { clip, enabled } => set_clip_enabled(p, clip, enabled),
            Command::SetClipWarp { clip, warp, label } => set_clip_warp(p, clip, warp, label),
            Command::SetTempo { bpm, at } => set_tempo(p, bpm, at),
            Command::SetTempoMap { points, bpm } => set_tempo_map(p, points, bpm),
            Command::SetChords { chords } => set_chords(p, chords),
            Command::SetTimeSignature { numerator, denominator } => set_time_signature(p, numerator, denominator),
            Command::SetProjectKey { key } => set_project_key(p, key),
            Command::SetLoop { enabled, start, end } => set_loop(p, enabled, start, end),
            Command::AddMidiClip { track, clip } => add_midi_clip(p, track, clip),
            Command::RemoveMidiClip { clip } => remove_midi_clip(p, clip),
            Command::MoveMidiClip { clip, track, start } => move_midi_clip(p, clip, track, start),
            Command::ResizeMidiClip { clip, start, length } => resize_midi_clip(p, clip, start, length),
            Command::SetMidiNotes { clip, notes } => set_midi_notes(p, clip, notes),
            Command::SetControllerPoints { clip, controller, points } => set_controller_points(p, clip, controller, points),
            Command::SetStepPattern { clip, pattern } => set_step_pattern(p, clip, pattern),
            Command::SetMidiLoop { clip, clip_loop, length } => set_midi_loop(p, clip, clip_loop, length),
            Command::SetClipScale { clip, scale } => set_clip_scale(p, clip, scale),
            Command::SetClipSwing { clip, swing } => set_clip_swing(p, clip, swing),
            Command::SetComposer { clip, edit, composer, notes, pattern } => set_composer(p, clip, edit, composer, notes, pattern),
            Command::SetMidiContent { clip, notes, pattern } => set_midi_content(p, clip, notes, pattern),
            Command::SetSynthParams { track, params } => set_synth_params(p, track, params),
            Command::SetTrackArm { track, arm } => set_track_arm(p, track, arm),
            Command::SetTrackMonitor { track, monitor } => set_track_monitor(p, track, monitor),
            Command::SetTrackInput { track, input } => set_track_input(p, track, input),
            Command::SetTrackPluginInput { track, input } => set_track_plugin_input(p, track, input),
            Command::AddDevice { track, index, device } => add_device(p, track, index, device),
            Command::RemoveDevice { device } => remove_device(p, device),
            Command::RestoreDevice { track, index, device } => restore_device(p, track, index, device),
            Command::MoveDevice { device, track, index } => move_device(p, device, track, index),
            Command::SetDeviceEnabled { device, enabled } => set_device_enabled(p, device, enabled),
            Command::SetInstrumentPlugin { track, device } => set_instrument_plugin(p, track, device),
            Command::SetDeviceParam { device, param, value } => set_device_param(p, device, param, value),
            Command::SetDeviceParams { device, params, preset } => set_device_params(p, device, params, preset),
            Command::SetDeviceSample { device, slot, sample } => set_device_sample(p, device, slot, sample),
            Command::SetDeviceSidechain { device, source } => set_device_sidechain(p, device, source),
            Command::RestoreDeviceSidechain { device, source } => restore_device_sidechain(p, device, source),
            Command::AddModLink { source, index, link } => add_mod_link(p, source, index, link),
            Command::RemoveModLink { source, index } => remove_mod_link(p, source, index),
            Command::RestoreModLink { source, index, link } => restore_mod_link(p, source, index, link),
            Command::SetModLink { source, index, min, max } => set_mod_link(p, source, index, min, max),
            Command::SetDeviceChain { device, chain } => set_device_chain(p, device, chain),
            Command::RestoreDeviceChain { device, chain } => restore_device_chain(p, device, chain),
            Command::SetDeviceLabel { device, label } => set_device_label(p, device, label),
            Command::SetMacroName { device, index, name } => set_macro_name(p, device, index, name),
            Command::SetDeviceView { device, folded, collapsed } => set_device_view(p, device, folded, collapsed),
            Command::SetCardParams { device, params } => set_card_params(p, device, params),
            Command::ReplaceDevice { device, with } => replace_device(p, device, with),
            Command::SetAutomationLane { track, target, lane } => set_automation_lane(p, track, target, lane),
            Command::RestoreAutomationLane { track, index, lane } => restore_automation_lane(p, track, index, lane),
            Command::SetSends { track, sends } => set_sends(p, track, sends),
            Command::SetTrackOutput { track, output } => set_track_output(p, track, output),
            Command::Batch { label, commands } => apply_batch(p, label, commands),
        }
    }
}

// ---------------------------------------------------------------- edits: tracks

fn remove_track(p: &mut Project, track: TrackId) -> Result<Command, EditError> {
    let idx = p.track_index(track).ok_or(EditError::TrackNotFound(track))?;
    // Sends to a removed return go with it; what played into it plays where it did, so the tracks
    // of a group inside another stay in the outer one.
    let output = p.tracks[idx].output;
    let mut restore = Vec::new();
    for t in p.tracks.iter_mut().filter(|t| t.id != track) {
        if t.sends.iter().any(|s| s.target == track) {
            restore.push(Command::SetSends { track: t.id, sends: t.sends.clone() });
            t.sends.retain(|s| s.target != track);
        }
        if t.output == Some(track) {
            restore.push(Command::SetTrackOutput { track: t.id, output: std::mem::replace(&mut t.output, output) });
        }
        // Tracks playing one of its plugin's outputs go back to no input.
        if t.plugin_input.is_some_and(|i| i.track == track) {
            restore.push(Command::SetTrackPluginInput { track: t.id, input: t.plugin_input.take() });
        }
    }
    let t = p.tracks.remove(idx);
    let add = Command::RestoreTrack { index: idx, track: t };
    if restore.is_empty() {
        return Ok(add);
    }
    Ok(Command::Batch { label: "Delete Track".into(), commands: std::iter::once(add).chain(restore).collect() })
}

/// Refuses an edit of what the master doesn't have.
fn not_master(track: TrackId, what: &str) -> Result<(), EditError> {
    if track == TrackId::MASTER { Err(invalid("track", format!("the master has no {what}"))) } else { Ok(()) }
}

fn rename_track(p: &mut Project, track: TrackId, name: String) -> Result<Command, EditError> {
    not_master(track, "name of its own")?;
    let name = name.trim().to_string();
    if name.is_empty() || name.chars().count() > 128 {
        return Err(invalid("name", "must be 1..=128 characters"));
    }
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    let old = std::mem::replace(&mut t.name, name);
    Ok(Command::RestoreTrackName { track, name: old })
}

fn restore_track_name(p: &mut Project, track: TrackId, name: String) -> Result<Command, EditError> {
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    let old = std::mem::replace(&mut t.name, name);
    Ok(Command::RenameTrack { track, name: old })
}

fn move_track(p: &mut Project, track: TrackId, index: usize) -> Result<Command, EditError> {
    let i = p.track_index(track).ok_or(EditError::TrackNotFound(track))?;
    let ordinary = p.ordinary_track_count();
    let (lo, hi) = if p.tracks[i].is_return() { (ordinary, p.tracks.len()) } else { (0, ordinary) };
    if index < lo || index >= hi {
        return Err(invalid("index", format!("{index} is outside {lo}..{hi}")));
    }
    // A return sends only down the list (spec 016): refuse a move that would turn one
    // of its sends, or a send into it, upward.
    if let Some((from, to)) = p.return_move_conflict(track, index) {
        return Err(invalid("index", return_move_refusal(p, from, to)));
    }
    let t = p.tracks.remove(i);
    p.tracks.insert(index, t);
    Ok(Command::MoveTrack { track, index: i })
}

fn set_track_color(p: &mut Project, track: TrackId, color: ColorIndex) -> Result<Command, EditError> {
    not_master(track, "colour of its own")?;
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    let old = std::mem::replace(&mut t.color, color);
    Ok(Command::SetTrackColor { track, color: old })
}

fn set_track_gain(p: &mut Project, track: TrackId, gain: f32) -> Result<Command, EditError> {
    validate_gain("gain", gain)?;
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    let old = std::mem::replace(&mut t.gain, gain);
    Ok(Command::SetTrackGain { track, gain: old })
}

fn set_track_pan(p: &mut Project, track: TrackId, pan: f32) -> Result<Command, EditError> {
    validate_pan(pan)?;
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    let old = std::mem::replace(&mut t.pan, pan);
    Ok(Command::SetTrackPan { track, pan: old })
}

fn set_track_trim(p: &mut Project, track: TrackId, trim_db: f32) -> Result<Command, EditError> {
    validate_trim(trim_db)?;
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    let old = std::mem::replace(&mut t.trim_db, trim_db);
    Ok(Command::SetTrackTrim { track, trim_db: old })
}

fn set_track_width(p: &mut Project, track: TrackId, width: f32) -> Result<Command, EditError> {
    not_master(track, "stereo width")?;
    validate_width(width)?;
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    let old = std::mem::replace(&mut t.width, width);
    Ok(Command::SetTrackWidth { track, width: old })
}

fn set_track_mono(p: &mut Project, track: TrackId, mono: bool) -> Result<Command, EditError> {
    not_master(track, "mono switch")?;
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    let old = std::mem::replace(&mut t.mono, mono);
    Ok(Command::SetTrackMono { track, mono: old })
}

fn set_track_mute(p: &mut Project, track: TrackId, mute: bool) -> Result<Command, EditError> {
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    let old = std::mem::replace(&mut t.mute, mute);
    Ok(Command::SetTrackMute { track, mute: old })
}

fn set_track_solo(p: &mut Project, track: TrackId, solo: bool) -> Result<Command, EditError> {
    not_master(track, "solo")?;
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    let old = std::mem::replace(&mut t.solo, solo);
    Ok(Command::SetTrackSolo { track, solo: old })
}

fn set_track_arm(p: &mut Project, track: TrackId, arm: bool) -> Result<Command, EditError> {
    not_master(track, "input")?;
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    // Audio tracks record their input; instrument tracks record MIDI; returns record nothing.
    if arm && t.is_bus() {
        return Err(invalid("track", "return and group tracks cannot be armed"));
    }
    let old = std::mem::replace(&mut t.arm, arm);
    Ok(Command::SetTrackArm { track, arm: old })
}

fn set_track_monitor(p: &mut Project, track: TrackId, monitor: bool) -> Result<Command, EditError> {
    not_master(track, "input")?;
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    // Audio tracks hear their input; instrument tracks hear MIDI input; returns have no input.
    if monitor && t.is_bus() {
        return Err(invalid("track", "return and group tracks have no input to monitor"));
    }
    let old = std::mem::replace(&mut t.monitor, monitor);
    Ok(Command::SetTrackMonitor { track, monitor: old })
}

fn set_track_input(p: &mut Project, track: TrackId, input: Option<InputSource>) -> Result<Command, EditError> {
    if let Some(i) = input
        && i.stereo
        && i.channel == u16::MAX
    {
        return Err(invalid("input", "stereo pair exceeds channel range"));
    }
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    if input.is_some() && t.kind != TrackKind::Audio {
        return Err(invalid("track", "only audio tracks take an audio input"));
    }
    if input.is_some() && t.plugin_input.is_some() {
        return Err(invalid("input", "the track already plays a plugin output"));
    }
    let old = std::mem::replace(&mut t.input, input);
    Ok(Command::SetTrackInput { track, input: old })
}

/// A plugin output `track` may play: an output in range of another track that is an
/// instrument track.
fn validate_plugin_input(p: &Project, track: TrackId, input: PluginInput) -> Result<(), EditError> {
    if input.output == 0 || input.output > PluginInput::MAX_OUTPUT {
        return Err(invalid("plugin_input", format!("output {} outside 1..={}", input.output, PluginInput::MAX_OUTPUT)));
    }
    if input.track == track {
        return Err(invalid("plugin_input", "a track cannot play its own output"));
    }
    match p.track(input.track) {
        Some(s) if s.kind == TrackKind::Instrument => Ok(()),
        Some(_) => Err(invalid("plugin_input", "the source must be an instrument track")),
        None => Err(EditError::TrackNotFound(input.track)),
    }
}

fn set_track_plugin_input(p: &mut Project, track: TrackId, input: Option<PluginInput>) -> Result<Command, EditError> {
    if let Some(i) = input {
        validate_plugin_input(p, track, i)?;
    }
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    if input.is_some() && t.kind != TrackKind::Audio {
        return Err(invalid("track", "only audio tracks play a plugin output"));
    }
    if input.is_some() && t.input.is_some() {
        return Err(invalid("plugin_input", "the track already takes a device input"));
    }
    let old = std::mem::replace(&mut t.plugin_input, input);
    Ok(Command::SetTrackPluginInput { track, input: old })
}

fn set_sends(p: &mut Project, track: TrackId, sends: Vec<TrackSend>) -> Result<Command, EditError> {
    let at = p.track_index(track).ok_or(EditError::TrackNotFound(track))?;
    let t = &p.tracks[at];
    validate_routing(p, track, t.kind, at, &sends, t.output)?;
    let old = std::mem::replace(&mut p.track_mut(track).expect("checked").sends, sends);
    Ok(Command::SetSends { track, sends: old })
}

fn set_track_output(p: &mut Project, track: TrackId, output: Option<TrackId>) -> Result<Command, EditError> {
    let at = p.track_index(track).ok_or(EditError::TrackNotFound(track))?;
    let t = &p.tracks[at];
    validate_routing(p, track, t.kind, at, &[], output)?;
    let old = std::mem::replace(&mut p.track_mut(track).expect("checked").output, output);
    Ok(Command::SetTrackOutput { track, output: old })
}

fn set_synth_params(p: &mut Project, track: TrackId, params: SynthParams) -> Result<Command, EditError> {
    params.validate().map_err(|r| invalid("synth", r))?;
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    if t.kind != TrackKind::Instrument {
        return Err(invalid("track", "only instrument tracks have a synth"));
    }
    let old = std::mem::replace(&mut t.synth, params);
    Ok(Command::SetSynthParams { track, params: old })
}

// ---------------------------------------------------------------- edits: sections

fn insert_section(p: &mut Project, index: Option<usize>, mut section: Section) -> Result<Command, EditError> {
    let name = section.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 128 {
        return Err(invalid("name", "must be 1..=128 characters"));
    }
    if !(PPQ..=MAX_TICKS).contains(&section.length) {
        return Err(invalid("length", format!("must be in {PPQ}..={MAX_TICKS}")));
    }
    if section.color > 0xff_ffff {
        return Err(invalid("color", "0xRRGGBB"));
    }
    if section.id.0 == 0 {
        section.id = SectionId(p.alloc_id());
    } else {
        validate_id("section", section.id.0)?;
        if p.section_index(section.id).is_some() {
            return Err(EditError::DuplicateId(section.id.0));
        }
        p.next_id = p.next_id.max(section.id.0.saturating_add(1));
    }
    section.name = name;
    let id = section.id;
    let at = index.unwrap_or(p.sections.len()).min(p.sections.len());
    p.sections.insert(at, section);
    Ok(Command::RemoveSection { section: id })
}

fn remove_section(p: &mut Project, section: SectionId) -> Result<Command, EditError> {
    let i = p.section_index(section).ok_or(EditError::SectionNotFound(section))?;
    let s = p.sections.remove(i);
    Ok(Command::InsertSection { index: Some(i), section: s })
}

fn rename_section(p: &mut Project, section: SectionId, name: String) -> Result<Command, EditError> {
    let name = name.trim().to_string();
    if name.is_empty() || name.chars().count() > 128 {
        return Err(invalid("name", "must be 1..=128 characters"));
    }
    let i = p.section_index(section).ok_or(EditError::SectionNotFound(section))?;
    let old = std::mem::replace(&mut p.sections[i].name, name);
    Ok(Command::RenameSection { section, name: old })
}

fn set_section_color(p: &mut Project, section: SectionId, color: u32) -> Result<Command, EditError> {
    if color > 0xff_ffff {
        return Err(invalid("color", "0xRRGGBB"));
    }
    let i = p.section_index(section).ok_or(EditError::SectionNotFound(section))?;
    let old = std::mem::replace(&mut p.sections[i].color, color);
    Ok(Command::SetSectionColor { section, color: old })
}

fn set_section_length(p: &mut Project, section: SectionId, length: Ticks) -> Result<Command, EditError> {
    if !(PPQ..=MAX_TICKS).contains(&length) {
        return Err(invalid("length", format!("must be in {PPQ}..={MAX_TICKS}")));
    }
    let i = p.section_index(section).ok_or(EditError::SectionNotFound(section))?;
    let old = std::mem::replace(&mut p.sections[i].length, length);
    Ok(Command::SetSectionLength { section, length: old })
}

fn move_section(p: &mut Project, section: SectionId, index: usize) -> Result<Command, EditError> {
    let i = p.section_index(section).ok_or(EditError::SectionNotFound(section))?;
    if index >= p.sections.len() {
        return Err(invalid("index", format!("{index} past the last section")));
    }
    let s = p.sections.remove(i);
    p.sections.insert(index, s);
    Ok(Command::MoveSection { section, index: i })
}

// ---------------------------------------------------------------- edits: master, tempo, key and loop

fn set_master_gain(p: &mut Project, gain: f32) -> Result<Command, EditError> {
    validate_gain("master_gain", gain)?;
    let old = std::mem::replace(&mut p.master.gain, gain);
    Ok(Command::SetMasterGain { gain: old })
}

fn set_master_mute(p: &mut Project, mute: bool) -> Result<Command, EditError> {
    let old = std::mem::replace(&mut p.master.mute, mute);
    Ok(Command::SetMasterMute { mute: old })
}

fn set_tempo(p: &mut Project, bpm: f64, at: Option<Ticks>) -> Result<Command, EditError> {
    if !(MIN_BPM..=MAX_BPM).contains(&bpm) {
        return Err(invalid("bpm", format!("must be within {MIN_BPM}..={MAX_BPM}")));
    }
    if at.is_some_and(|t| t < 0) {
        return Err(invalid("at", "must be >= 0"));
    }
    let tr = &mut p.transport;
    if tr.tempo.is_empty() {
        let old = std::mem::replace(&mut tr.bpm, bpm);
        return Ok(Command::SetTempo { bpm: old, at });
    }
    let i = tr.tempo.partition_point(|q| q.time <= at.unwrap_or(0)).max(1) - 1;
    let old = std::mem::replace(&mut tr.tempo[i].bpm, bpm);
    tr.bpm = tr.tempo[0].bpm;
    Ok(Command::SetTempo { bpm: old, at })
}

fn set_tempo_map(p: &mut Project, points: Vec<crate::tempo::TempoPoint>, bpm: Option<f64>) -> Result<Command, EditError> {
    crate::tempo::validate(&points).map_err(|e| invalid("points", e))?;
    if bpm.is_some_and(|b| !(MIN_BPM..=MAX_BPM).contains(&b)) {
        return Err(invalid("bpm", format!("must be within {MIN_BPM}..={MAX_BPM}")));
    }
    let tr = &mut p.transport;
    let old_bpm = tr.bpm;
    let old = std::mem::replace(&mut tr.tempo, points);
    tr.bpm = match tr.tempo.first() {
        Some(f) => f.bpm,
        None => bpm.unwrap_or(old_bpm),
    };
    // Without changes before, the inverse has to put the single tempo back too.
    Ok(Command::SetTempoMap { bpm: old.is_empty().then_some(old_bpm), points: old })
}

fn set_chords(p: &mut Project, chords: Vec<crate::chord::ChordEvent>) -> Result<Command, EditError> {
    crate::chord::validate(&chords).map_err(|e| invalid("chords", e))?;
    Ok(Command::SetChords { chords: std::mem::replace(&mut p.chords, chords) })
}

fn set_time_signature(p: &mut Project, numerator: u8, denominator: u8) -> Result<Command, EditError> {
    if numerator == 0 || numerator > 32 || ![1, 2, 4, 8, 16, 32].contains(&denominator) {
        return Err(invalid("time_signature", "numerator 1..=32, denominator power of two ≤ 32"));
    }
    let ts = &mut p.transport.time_signature;
    let old = Command::SetTimeSignature { numerator: ts.numerator, denominator: ts.denominator };
    *ts = TimeSignature { numerator, denominator };
    Ok(old)
}

fn set_project_key(p: &mut Project, key: Option<ProjectKey>) -> Result<Command, EditError> {
    if key.is_some_and(|k| k.root > 11) {
        return Err(invalid("key", "root must be a pitch class 0..=11"));
    }
    let old = std::mem::replace(&mut p.transport.key, key);
    Ok(Command::SetProjectKey { key: old })
}

pub(crate) fn set_loop(p: &mut Project, enabled: bool, start: Ticks, end: Ticks) -> Result<Command, EditError> {
    if !(0..=MAX_TICKS).contains(&start) || end <= start || end > 2 * MAX_TICKS {
        return Err(invalid("loop", format!("requires 0 <= start <= {MAX_TICKS} and start < end <= {}", 2 * MAX_TICKS)));
    }
    let t = &mut p.transport;
    let old = Command::SetLoop { enabled: t.loop_enabled, start: t.loop_start, end: t.loop_end };
    t.loop_enabled = enabled;
    t.loop_start = start;
    t.loop_end = end;
    Ok(old)
}

// ---------------------------------------------------------------- edits: media assets

fn add_asset(p: &mut Project, mut asset: Asset) -> Result<Command, EditError> {
    if asset.id.0 == 0 {
        asset.id = AssetId(p.alloc_id());
    } else {
        validate_id("asset", asset.id.0)?;
        if p.asset(asset.id).is_some() {
            return Err(EditError::DuplicateId(asset.id.0));
        }
        p.next_id = p.next_id.max(asset.id.0.saturating_add(1));
    }
    if asset.sample_rate.is_nan() || asset.sample_rate <= 0.0 || asset.channels == 0 {
        return Err(invalid("asset", "sample_rate and channels must be positive"));
    }
    let id = asset.id;
    p.assets.push(asset);
    Ok(Command::RemoveAsset { asset: id })
}

fn remove_asset(p: &mut Project, asset: AssetId) -> Result<Command, EditError> {
    if p.tracks.iter().flat_map(|t| &t.clips).any(|c| c.asset == asset) {
        return Err(invalid("asset", "still referenced by clips"));
    }
    if p.with_master().flat_map(Track::all_devices).flat_map(|d| &d.samples).any(|s| s.asset == asset) {
        return Err(invalid("asset", "still played by a device"));
    }
    let idx = p.assets.iter().position(|a| a.id == asset).ok_or(EditError::AssetNotFound(asset))?;
    let a = p.assets.remove(idx);
    Ok(Command::RestoreAsset { index: idx, asset: a })
}

fn restore_asset(p: &mut Project, index: usize, asset: Asset) -> Result<Command, EditError> {
    if p.asset(asset.id).is_some() {
        return Err(EditError::DuplicateId(asset.id.0));
    }
    if index > p.assets.len() {
        return Err(invalid("index", "out of range"));
    }
    let id = asset.id;
    p.assets.insert(index, asset);
    Ok(Command::RemoveAsset { asset: id })
}

fn relink_assets(p: &mut Project, paths: Vec<(AssetId, String)>) -> Result<Command, EditError> {
    if paths.iter().any(|(_, path)| path.is_empty()) {
        return Err(invalid("path", "must not be empty"));
    }
    if let Some((id, _)) = paths.iter().find(|(id, _)| p.asset(*id).is_none()) {
        return Err(EditError::AssetNotFound(*id));
    }
    let mut old = Vec::with_capacity(paths.len());
    for (id, path) in paths {
        let a = p.assets.iter_mut().find(|a| a.id == id).ok_or(EditError::AssetNotFound(id))?;
        old.push((id, std::mem::replace(&mut a.absolute_path, path)));
        // Worked out again at the next save, from the new file.
        a.relative_path = None;
    }
    old.reverse();
    Ok(Command::RelinkAssets { paths: old })
}

// ---------------------------------------------------------------- edits: audio clips

fn add_clip(p: &mut Project, track: TrackId, mut clip: Clip) -> Result<Command, EditError> {
    match p.track(track) {
        None => return Err(EditError::TrackNotFound(track)),
        Some(t) if t.is_bus() => return Err(invalid("track", "return and group tracks take no clips")),
        Some(_) => {}
    }
    if clip.id.0 == 0 {
        clip.id = ClipId(p.alloc_id());
    } else {
        validate_id("clip", clip.id.0)?;
        if p.clip_id_in_use(clip.id) {
            return Err(EditError::DuplicateId(clip.id.0));
        }
        p.next_id = p.next_id.max(clip.id.0.saturating_add(1));
    }
    validate_clip(p, &clip)?;
    let id = clip.id;
    let t = p.track_mut(track).expect("checked");
    t.clips.push(clip);
    t.clips.sort_by_key(|c| (c.start, c.id));
    Ok(Command::RemoveClip { clip: id })
}

fn remove_clip(p: &mut Project, clip: ClipId) -> Result<Command, EditError> {
    let (ti, ci) = p.find_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let track = p.tracks[ti].id;
    let c = p.tracks[ti].clips.remove(ci);
    Ok(Command::AddClip { track, clip: c })
}

fn move_clip(p: &mut Project, clip: ClipId, track: TrackId, start: Ticks) -> Result<Command, EditError> {
    validate_start(start)?;
    let (ti, ci) = p.find_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let dest = p.track_index(track).ok_or(EditError::TrackNotFound(track))?;
    if p.tracks[dest].kind != p.tracks[ti].kind {
        return Err(invalid("track", "clip cannot move between audio and instrument tracks"));
    }
    let old_track = p.tracks[ti].id;
    let mut c = p.tracks[ti].clips.remove(ci);
    let old_start = std::mem::replace(&mut c.start, start);
    p.tracks[dest].clips.push(c);
    p.tracks[dest].clips.sort_by_key(|c| (c.start, c.id));
    Ok(Command::MoveClip { clip, track: old_track, start: old_start })
}

fn trim_clip(p: &mut Project, clip: ClipId, start: Ticks, source_offset: u64, source_length: u64) -> Result<Command, EditError> {
    let (ti, ci) = p.find_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let mut probe = p.tracks[ti].clips[ci].clone();
    probe.start = start;
    probe.source_offset = source_offset;
    probe.source_length = source_length;
    validate_clip(p, &probe)?;
    let c = &mut p.tracks[ti].clips[ci];
    let inv = Command::TrimClip { clip, start: c.start, source_offset: c.source_offset, source_length: c.source_length };
    *c = probe;
    p.tracks[ti].clips.sort_by_key(|c| (c.start, c.id));
    Ok(inv)
}

fn set_clip_loop(p: &mut Project, clip: ClipId, clip_loop: Option<AudioLoop>) -> Result<Command, EditError> {
    if let Some(l) = &clip_loop {
        validate_audio_loop(l)?;
    }
    let (ti, ci) = p.find_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let old = std::mem::replace(&mut p.tracks[ti].clips[ci].clip_loop, clip_loop);
    Ok(Command::SetClipLoop { clip, clip_loop: old })
}

fn set_clip_fades(p: &mut Project, clip: ClipId, fades: crate::model::ClipFades) -> Result<Command, EditError> {
    validate_fades(fades)?;
    let (ti, ci) = p.find_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let old = std::mem::replace(&mut p.tracks[ti].clips[ci].fades, fades);
    Ok(Command::SetClipFades { clip, fades: old })
}

fn set_clip_take(p: &mut Project, clip: ClipId, take: usize) -> Result<Command, EditError> {
    let (ti, ci) = p.find_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let c = &p.tracks[ti].clips[ci];
    let frames = p.asset(c.asset).map(|a| a.frames).ok_or(EditError::AssetNotFound(c.asset))?;
    let (source_offset, takes) = c.with_take(take, frames).map_err(|r| invalid("take", r))?;
    set_clip_takes(p, clip, ClipTakes { source_offset, takes, comp: Vec::new() }, CHOOSE_TAKE.into())
}

fn set_clip_takes(p: &mut Project, clip: ClipId, takes: ClipTakes, label: String) -> Result<Command, EditError> {
    let (ti, ci) = p.find_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let c = &p.tracks[ti].clips[ci];
    let old = c.take_state();
    let probe = Clip { source_offset: takes.source_offset, takes: takes.takes, comp: takes.comp, ..c.clone() };
    validate_clip(p, &probe)?;
    p.tracks[ti].clips[ci] = probe;
    Ok(Command::SetClipTakes { clip, takes: old, label })
}

fn set_midi_takes(p: &mut Project, clip: ClipId, state: MidiTakeState, label: String) -> Result<Command, EditError> {
    let MidiTakeState { mut notes, takes } = state;
    midi::validate_notes(&notes).map_err(|r| invalid("notes", r))?;
    validate_midi_takes(&takes)?;
    let (ti, ci) = p.find_midi_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    midi::sort_notes(&mut notes);
    let c = &mut p.tracks[ti].midi_clips[ci];
    if c.pattern.is_some() {
        return Err(invalid("takes", "a pattern clip plays its grid"));
    }
    let old = MidiTakeState { notes: std::mem::replace(&mut c.notes, notes), takes: std::mem::replace(&mut c.takes, takes) };
    Ok(Command::SetMidiTakes { clip, state: old, label })
}

fn set_clip_gain(p: &mut Project, clip: ClipId, gain: f32) -> Result<Command, EditError> {
    validate_gain("clip_gain", gain)?;
    let (ti, ci) = p.find_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let old = std::mem::replace(&mut p.tracks[ti].clips[ci].gain, gain);
    Ok(Command::SetClipGain { clip, gain: old })
}

fn set_clip_enabled(p: &mut Project, clip: ClipId, enabled: bool) -> Result<Command, EditError> {
    if let Some((ti, ci)) = p.find_clip(clip) {
        let was = !std::mem::replace(&mut p.tracks[ti].clips[ci].disabled, !enabled);
        return Ok(Command::SetClipEnabled { clip, enabled: was });
    }
    let (ti, ci) = p.find_midi_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let was = !std::mem::replace(&mut p.tracks[ti].midi_clips[ci].disabled, !enabled);
    Ok(Command::SetClipEnabled { clip, enabled: was })
}

fn set_clip_warp(p: &mut Project, clip: ClipId, warp: crate::warp::ClipWarp, label: String) -> Result<Command, EditError> {
    let (ti, ci) = p.find_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let mut probe = p.tracks[ti].clips[ci].clone();
    probe.warp = warp;
    validate_clip(p, &probe)?;
    let old = std::mem::replace(&mut p.tracks[ti].clips[ci].warp, probe.warp);
    Ok(Command::SetClipWarp { clip, warp: old, label })
}

// ---------------------------------------------------------------- edits: MIDI clips

fn add_midi_clip(p: &mut Project, track: TrackId, mut clip: MidiClip) -> Result<Command, EditError> {
    let ti = p.track_index(track).ok_or(EditError::TrackNotFound(track))?;
    if p.tracks[ti].kind != TrackKind::Instrument {
        return Err(invalid("track", "MIDI clips belong on instrument tracks"));
    }
    if clip.id.0 == 0 {
        clip.id = ClipId(p.alloc_id());
    } else {
        validate_id("clip", clip.id.0)?;
        if p.clip_id_in_use(clip.id) {
            return Err(EditError::DuplicateId(clip.id.0));
        }
        p.next_id = p.next_id.max(clip.id.0.saturating_add(1));
    }
    validate_midi_clip(&clip)?;
    midi::sort_notes(&mut clip.notes);
    let id = clip.id;
    let t = &mut p.tracks[ti];
    t.midi_clips.push(clip);
    t.midi_clips.sort_by_key(|c| (c.start, c.id));
    Ok(Command::RemoveMidiClip { clip: id })
}

fn remove_midi_clip(p: &mut Project, clip: ClipId) -> Result<Command, EditError> {
    let (ti, ci) = p.find_midi_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let track = p.tracks[ti].id;
    let c = p.tracks[ti].midi_clips.remove(ci);
    Ok(Command::AddMidiClip { track, clip: c })
}

fn move_midi_clip(p: &mut Project, clip: ClipId, track: TrackId, start: Ticks) -> Result<Command, EditError> {
    validate_start(start)?;
    let (ti, ci) = p.find_midi_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let dest = p.track_index(track).ok_or(EditError::TrackNotFound(track))?;
    if p.tracks[dest].kind != TrackKind::Instrument {
        return Err(invalid("track", "MIDI clips belong on instrument tracks"));
    }
    let old_track = p.tracks[ti].id;
    let mut c = p.tracks[ti].midi_clips.remove(ci);
    let old_start = std::mem::replace(&mut c.start, start);
    p.tracks[dest].midi_clips.push(c);
    p.tracks[dest].midi_clips.sort_by_key(|c| (c.start, c.id));
    Ok(Command::MoveMidiClip { clip, track: old_track, start: old_start })
}

fn resize_midi_clip(p: &mut Project, clip: ClipId, start: Ticks, length: Ticks) -> Result<Command, EditError> {
    validate_span(start, length)?;
    let (ti, ci) = p.find_midi_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let c = &mut p.tracks[ti].midi_clips[ci];
    let inv = Command::ResizeMidiClip { clip, start: c.start, length: c.length };
    c.start = start;
    c.length = length;
    p.tracks[ti].midi_clips.sort_by_key(|c| (c.start, c.id));
    Ok(inv)
}

fn set_midi_notes(p: &mut Project, clip: ClipId, mut notes: Vec<Note>) -> Result<Command, EditError> {
    midi::validate_notes(&notes).map_err(|r| invalid("notes", r))?;
    let (ti, ci) = p.find_midi_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    midi::sort_notes(&mut notes);
    let c = &mut p.tracks[ti].midi_clips[ci];
    let Some(pattern) = c.pattern.take() else {
        let old = std::mem::replace(&mut c.notes, notes);
        return Ok(Command::SetMidiNotes { clip, notes: old });
    };
    // A piano-roll edit of a pattern clip: the rows it touched are read back into the grid.
    c.pattern = Some(steps::rederive(&pattern, &c.notes, &notes));
    let old = std::mem::replace(&mut c.notes, notes);
    Ok(Command::SetMidiContent { clip, notes: old, pattern: Some(pattern) })
}

fn set_controller_points(
    p: &mut Project,
    clip: ClipId,
    controller: Controller,
    points: Vec<ControllerPoint>,
) -> Result<Command, EditError> {
    controllers::validate_points(controller, &points).map_err(|r| invalid("points", r))?;
    let (ti, ci) = p.find_midi_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let old = p.tracks[ti].midi_clips[ci].set_controller_points(controller, points);
    Ok(Command::SetControllerPoints { clip, controller, points: old })
}

fn set_step_pattern(p: &mut Project, clip: ClipId, pattern: Option<StepPattern>) -> Result<Command, EditError> {
    if let Some(pat) = &pattern {
        pat.validate().map_err(|r| invalid("pattern", r))?;
    }
    let (ti, ci) = p.find_midi_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let c = &mut p.tracks[ti].midi_clips[ci];
    if pattern.is_none() && c.pattern.is_none() {
        return Err(invalid("pattern", "the clip is not a pattern clip"));
    }
    let notes = match &pattern {
        Some(pat) => steps::bake_into(pat, &c.notes),
        None => c.tiled_notes(),
    };
    let old_notes = std::mem::replace(&mut c.notes, notes);
    let old_pattern = std::mem::replace(&mut c.pattern, pattern);
    Ok(Command::SetMidiContent { clip, notes: old_notes, pattern: old_pattern })
}

fn set_midi_loop(p: &mut Project, clip: ClipId, clip_loop: Option<midi::ClipLoop>, length: Ticks) -> Result<Command, EditError> {
    if let Some(l) = &clip_loop {
        validate_midi_loop(l)?;
    }
    if !(1..=MAX_TICKS).contains(&length) {
        return Err(invalid("clip", format!("requires length 1..={MAX_TICKS}")));
    }
    let (ti, ci) = p.find_midi_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let c = &mut p.tracks[ti].midi_clips[ci];
    let inv = Command::SetMidiLoop { clip, clip_loop: c.clip_loop, length: c.length };
    c.clip_loop = clip_loop;
    c.length = length;
    Ok(inv)
}

fn set_clip_swing(p: &mut Project, clip: ClipId, swing: Option<midi::ClipSwing>) -> Result<Command, EditError> {
    if let Some(s) = &swing {
        s.validate().map_err(|r| invalid("swing", r))?;
    }
    let (ti, ci) = p.find_midi_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let old = std::mem::replace(&mut p.tracks[ti].midi_clips[ci].swing, swing);
    Ok(Command::SetClipSwing { clip, swing: old })
}

fn set_clip_scale(p: &mut Project, clip: ClipId, scale: Option<crate::scale::ClipScale>) -> Result<Command, EditError> {
    if let Some(s) = &scale {
        s.validate().map_err(|r| invalid("scale", r))?;
    }
    let (ti, ci) = p.find_midi_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let old = std::mem::replace(&mut p.tracks[ti].midi_clips[ci].scale, scale);
    Ok(Command::SetClipScale { clip, scale: old })
}

fn set_composer(
    p: &mut Project,
    clip: ClipId,
    edit: ComposerEdit,
    composer: Option<crate::library::Composer>,
    mut notes: Vec<Note>,
    pattern: Option<StepPattern>,
) -> Result<Command, EditError> {
    midi::validate_notes(&notes).map_err(|r| invalid("notes", r))?;
    if let Some(pat) = &pattern {
        pat.validate().map_err(|r| invalid("pattern", r))?;
    }
    if let Some(c) = &composer {
        c.validate().map_err(|r| invalid("composer", r))?;
    }
    let (ti, ci) = p.find_midi_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    midi::sort_notes(&mut notes);
    let c = &mut p.tracks[ti].midi_clips[ci];
    let old_notes = std::mem::replace(&mut c.notes, notes);
    let old_pattern = std::mem::replace(&mut c.pattern, pattern);
    let old_composer = std::mem::replace(&mut c.composer, composer);
    Ok(Command::SetComposer { clip, edit, composer: old_composer, notes: old_notes, pattern: old_pattern })
}

fn set_midi_content(p: &mut Project, clip: ClipId, mut notes: Vec<Note>, pattern: Option<StepPattern>) -> Result<Command, EditError> {
    midi::validate_notes(&notes).map_err(|r| invalid("notes", r))?;
    if let Some(pat) = &pattern {
        pat.validate().map_err(|r| invalid("pattern", r))?;
    }
    let (ti, ci) = p.find_midi_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    midi::sort_notes(&mut notes);
    let c = &mut p.tracks[ti].midi_clips[ci];
    let old_notes = std::mem::replace(&mut c.notes, notes);
    let old_pattern = std::mem::replace(&mut c.pattern, pattern);
    Ok(Command::SetMidiContent { clip, notes: old_notes, pattern: old_pattern })
}

// ---------------------------------------------------------------- edits: devices

/// Note effects work on the way to the instrument, so they stand at the start of the chain and only
/// on instrument tracks: the place `device` gets for a wanted `index` among `devs`.
fn chain_slot(kind: TrackKind, devs: &[Device], device: &Device, index: usize) -> Result<usize, EditError> {
    let notes = crate::builtin::note_effects(devs);
    if !crate::builtin::is_note_effect(device) {
        return Ok(index.max(notes));
    }
    if kind != TrackKind::Instrument {
        return Err(invalid("device", "MIDI effects go on instrument tracks"));
    }
    if device.chain.is_some() {
        return Err(invalid("chain", "chains don't hold MIDI effects"));
    }
    Ok(index.min(notes))
}

fn add_device(p: &mut Project, track: TrackId, index: Option<usize>, mut device: Device) -> Result<Command, EditError> {
    let kind = p.track(track).ok_or(EditError::TrackNotFound(track))?.kind;
    if device.plugin.kind != PluginKind::Effect {
        return Err(invalid("device", "only effect plugins go in the insert chain"));
    }
    sanitize_builtin(p, &mut device)?;
    if device.id.0 == 0 {
        device.id = DeviceId(p.alloc_id());
    } else {
        validate_id("device", device.id.0)?;
        if p.find_device(device.id).is_some() {
            return Err(EditError::DuplicateId(device.id.0));
        }
        p.next_id = p.next_id.max(device.id.0.saturating_add(1));
    }
    let devs = &mut p.track_mut(track).ok_or(EditError::TrackNotFound(track))?.devices;
    let n = devs.len();
    let idx = index.unwrap_or(n);
    if idx > n {
        return Err(invalid("index", format!("{idx} > {n}")));
    }
    let idx = chain_slot(kind, devs, &device, idx)?;
    if let Some(h) = device.chain {
        let hi = devs.iter().position(|d| d.id == h && crate::modulation::is_rack(d));
        let run = hi.map(|hi| crate::modulation::members(devs, hi));
        if crate::modulation::outputs(&device) > 0 || !run.is_some_and(|r| idx >= r.start && idx <= r.end) {
            return Err(invalid("chain", "a chain member goes right after its head or another member"));
        }
    } else {
        if (0..n).any(|hi| crate::modulation::members(devs, hi).contains(&idx)) {
            return Err(invalid("chain", "a device outside a chain cannot go between its members"));
        }
    }
    let id = device.id;
    devs.insert(idx, device);
    Ok(Command::RemoveDevice { device: id })
}

fn remove_device(p: &mut Project, device: DeviceId) -> Result<Command, EditError> {
    let (track, slot) = find_device(p, device)?;
    let t = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    match slot {
        DeviceSlot::Insert(i) => {
            let d = t.devices.remove(i);
            Ok(Command::RestoreDevice { track, index: i, device: d })
        }
        DeviceSlot::Instrument => {
            let d = t.instrument_plugin.take();
            Ok(Command::SetInstrumentPlugin { track, device: d })
        }
    }
}

fn restore_device(p: &mut Project, track: TrackId, index: usize, device: Device) -> Result<Command, EditError> {
    if p.device(device.id).is_some() {
        return Err(EditError::DuplicateId(device.id.0));
    }
    let devs = &mut p.track_mut(track).ok_or(EditError::TrackNotFound(track))?.devices;
    if index > devs.len() {
        return Err(invalid("index", "out of range"));
    }
    let id = device.id;
    devs.insert(index, device);
    Ok(Command::RemoveDevice { device: id })
}

fn move_device(p: &mut Project, device: DeviceId, track: TrackId, index: usize) -> Result<Command, EditError> {
    let (old_track, slot) = find_device(p, device)?;
    let DeviceSlot::Insert(from) = slot else {
        return Err(invalid("device", "instrument plugins can't be moved into a chain"));
    };
    let there = p.track(track).ok_or(EditError::TrackNotFound(track))?.devices.len();
    if index > there - usize::from(track == old_track) {
        return Err(invalid("index", "out of range"));
    }
    let d = p.track_mut(old_track).ok_or(EditError::TrackNotFound(old_track))?.devices.remove(from);
    let there = p.track_mut(track).ok_or(EditError::TrackNotFound(track))?;
    match chain_slot(there.kind, &there.devices, &d, index) {
        Ok(index) => there.devices.insert(index, d),
        Err(e) => {
            p.track_mut(old_track).ok_or(EditError::TrackNotFound(old_track))?.devices.insert(from, d);
            return Err(e);
        }
    }
    Ok(Command::MoveDevice { device, track: old_track, index: from })
}

fn replace_device(p: &mut Project, device: DeviceId, mut with: Device) -> Result<Command, EditError> {
    if find_device(p, device)?.1 == DeviceSlot::Instrument {
        return Err(invalid("device", "use SetInstrumentPlugin for instruments"));
    }
    if with.plugin.kind != PluginKind::Effect {
        return Err(invalid("with", "only effects go in the insert chain"));
    }
    sanitize_builtin(p, &mut with)?;
    if with.id.0 == 0 {
        with.id = DeviceId(p.alloc_id());
    } else {
        validate_id("device", with.id.0)?;
        if with.id != device && p.device(with.id).is_some() {
            return Err(EditError::DuplicateId(with.id.0));
        }
        p.next_id = p.next_id.max(with.id.0.saturating_add(1));
    }
    let old = insert_mut(p, device)?;
    if old.chain.is_some() && crate::modulation::outputs(&with) > 0 {
        return Err(invalid("with", "chains don't hold LFOs or other chains"));
    }
    if crate::modulation::is_rack(old) || crate::modulation::is_rack(&with) {
        return Err(invalid("device", "a chain head can't be swapped"));
    }
    if crate::builtin::is_note_effect(old) != crate::builtin::is_note_effect(&with) {
        return Err(invalid("with", "MIDI effects and audio effects don't take each other's place"));
    }
    with.chain = old.chain;
    let new_id = with.id;
    let old = std::mem::replace(old, with);
    Ok(Command::ReplaceDevice { device: new_id, with: old })
}

fn set_instrument_plugin(p: &mut Project, track: TrackId, mut device: Option<Device>) -> Result<Command, EditError> {
    if p.track(track).ok_or(EditError::TrackNotFound(track))?.kind != TrackKind::Instrument {
        return Err(invalid("track", "instrument plugins belong on instrument tracks"));
    }
    if let Some(d) = device.as_mut() {
        if d.plugin.kind != PluginKind::Instrument {
            return Err(invalid("device", "not an instrument plugin"));
        }
        sanitize_builtin(p, d)?;
        if d.id.0 == 0 {
            d.id = DeviceId(p.alloc_id());
        } else {
            validate_id("device", d.id.0)?;
            if p.find_device(d.id).is_some_and(|(t, s)| !(t.id == track && s == DeviceSlot::Instrument)) {
                return Err(EditError::DuplicateId(d.id.0));
            }
            p.next_id = p.next_id.max(d.id.0.saturating_add(1));
        }
    }
    let old = std::mem::replace(&mut p.track_mut(track).ok_or(EditError::TrackNotFound(track))?.instrument_plugin, device);
    Ok(Command::SetInstrumentPlugin { track, device: old })
}

fn set_device_enabled(p: &mut Project, device: DeviceId, enabled: bool) -> Result<Command, EditError> {
    let d = insert_or_instrument_mut(p, device)?;
    let old = std::mem::replace(&mut d.enabled, enabled);
    Ok(Command::SetDeviceEnabled { device, enabled: old })
}

fn set_device_param(p: &mut Project, device: DeviceId, param: String, value: f32) -> Result<Command, EditError> {
    let (d, def) = builtin_mut(p, device)?;
    let v = crate::builtin::validate_value(def, &param, value).map_err(|r| invalid("value", r))?;
    let old = d.params.insert(param.clone(), v).unwrap_or_else(|| def.param(&param).map(|q| q.default).unwrap_or(v));
    Ok(Command::SetDeviceParam { device, param, value: old })
}

fn set_device_params(
    p: &mut Project,
    device: DeviceId,
    params: std::collections::BTreeMap<String, f32>,
    preset: Option<String>,
) -> Result<Command, EditError> {
    let (d, def) = builtin_mut(p, device)?;
    let mut checked = std::collections::BTreeMap::new();
    for (k, v) in &params {
        checked.insert(k.clone(), crate::builtin::validate_value(def, k, *v).map_err(|r| invalid("value", r))?);
    }
    let mut old = std::collections::BTreeMap::new();
    for (k, v) in checked {
        let prev = d.params.insert(k.clone(), v).unwrap_or_else(|| def.param(&k).map(|q| q.default).unwrap_or(v));
        old.insert(k, prev);
    }
    let old_preset = std::mem::replace(&mut d.preset, preset);
    Ok(Command::SetDeviceParams { device, params: old, preset: old_preset })
}

fn set_device_sample(p: &mut Project, device: DeviceId, slot: u32, sample: Option<DeviceSample>) -> Result<Command, EditError> {
    if let Some(s) = &sample {
        s.validate().map_err(|r| invalid("sample", r))?;
        if s.slot != slot {
            return Err(invalid("sample", "sample.slot must equal slot"));
        }
        if p.asset(s.asset).is_none() {
            return Err(EditError::AssetNotFound(s.asset));
        }
    }
    let (d, def) = builtin_mut(p, device)?;
    if slot >= def.samples {
        return Err(invalid("slot", format!("{} has {} sample slots", def.name, def.samples)));
    }
    let pos = d.samples.iter().position(|s| s.slot == slot);
    let old = match (pos, sample) {
        (Some(i), Some(s)) => Some(std::mem::replace(&mut d.samples[i], s)),
        (Some(i), None) => Some(d.samples.remove(i)),
        (None, Some(s)) => {
            let at = d.samples.partition_point(|x| x.slot < slot);
            d.samples.insert(at, s);
            None
        }
        (None, None) => None,
    };
    Ok(Command::SetDeviceSample { device, slot, sample: old })
}

fn set_device_sidechain(p: &mut Project, device: DeviceId, source: Option<TrackId>) -> Result<Command, EditError> {
    let (track, _) = find_device(p, device)?;
    if let Some(s) = source {
        p.track_index(s).ok_or(EditError::TrackNotFound(s))?;
        if s == track {
            return Err(invalid("source", "a device can't sidechain from its own track"));
        }
    }
    let (d, def) = builtin_mut(p, device)?;
    if !def.sidechain {
        return Err(invalid("device", format!("{} has no sidechain input", def.name)));
    }
    let old = std::mem::replace(&mut d.sidechain, source);
    Ok(Command::RestoreDeviceSidechain { device, source: old })
}

fn restore_device_sidechain(p: &mut Project, device: DeviceId, source: Option<TrackId>) -> Result<Command, EditError> {
    let (d, _) = builtin_mut(p, device)?;
    let old = std::mem::replace(&mut d.sidechain, source);
    Ok(Command::RestoreDeviceSidechain { device, source: old })
}

fn set_device_label(p: &mut Project, device: DeviceId, label: Option<String>) -> Result<Command, EditError> {
    let label = label.map(|l| l.trim().to_string()).filter(|l| !l.is_empty());
    let d = insert_mut(p, device)?;
    let old = std::mem::replace(&mut d.label, label);
    Ok(Command::SetDeviceLabel { device, label: old })
}

fn set_device_view(p: &mut Project, device: DeviceId, folded: bool, collapsed: bool) -> Result<Command, EditError> {
    let d = insert_or_instrument_mut(p, device)?;
    let old = (std::mem::replace(&mut d.folded, folded), std::mem::replace(&mut d.collapsed, collapsed));
    Ok(Command::SetDeviceView { device, folded: old.0, collapsed: old.1 })
}

fn set_card_params(p: &mut Project, device: DeviceId, params: Vec<u32>) -> Result<Command, EditError> {
    let d = insert_or_instrument_mut(p, device)?;
    if d.plugin.format == crate::device::PluginFormat::Builtin {
        return Err(invalid("device", "built-in devices have a fixed panel"));
    }
    let mut seen = std::collections::HashSet::new();
    let params: Vec<u32> = params.into_iter().filter(|id| seen.insert(*id)).collect();
    let old = std::mem::replace(&mut d.card_params, params);
    Ok(Command::SetCardParams { device, params: old })
}

// ---------------------------------------------------------------- edits: modulation and chains

fn add_mod_link(p: &mut Project, source: DeviceId, index: Option<usize>, mut link: ModLink) -> Result<Command, EditError> {
    let (t, _) = p.find_device(source).ok_or_else(|| invalid("source", format!("{} not found", source.0)))?;
    let s = t.devices.iter().find(|d| d.id == source).ok_or_else(|| invalid("source", "not in an insert chain"))?;
    if let Some(why) = crate::modulation::link_refusal(t, s, link.slot, link.target, &link.param) {
        return Err(invalid("link", why));
    }
    (link.min, link.max) = crate::modulation::clamp_range(s, link.min, link.max).ok_or_else(|| invalid("link", "range must be finite"))?;
    let s = insert_mut(p, source)?;
    let i = index.unwrap_or(s.links.len());
    if i > s.links.len() {
        return Err(invalid("index", "out of range"));
    }
    s.links.insert(i, link);
    Ok(Command::RemoveModLink { source, index: i })
}

fn remove_mod_link(p: &mut Project, source: DeviceId, index: usize) -> Result<Command, EditError> {
    let s = insert_mut(p, source)?;
    if index >= s.links.len() {
        return Err(invalid("index", "out of range"));
    }
    let link = s.links.remove(index);
    Ok(Command::RestoreModLink { source, index, link })
}

fn restore_mod_link(p: &mut Project, source: DeviceId, index: usize, mut link: ModLink) -> Result<Command, EditError> {
    let s = insert_mut(p, source)?;
    (link.min, link.max) = crate::modulation::clamp_range(s, link.min, link.max).ok_or_else(|| invalid("link", "range must be finite"))?;
    if index > s.links.len() {
        return Err(invalid("index", "out of range"));
    }
    s.links.insert(index, link);
    Ok(Command::RemoveModLink { source, index })
}

fn set_mod_link(p: &mut Project, source: DeviceId, index: usize, min: f32, max: f32) -> Result<Command, EditError> {
    let s = insert_mut(p, source)?;
    let (min, max) = crate::modulation::clamp_range(s, min, max).ok_or_else(|| invalid("link", "range must be finite"))?;
    let l = s.links.get_mut(index).ok_or_else(|| invalid("index", "out of range"))?;
    let old = (std::mem::replace(&mut l.min, min), std::mem::replace(&mut l.max, max));
    Ok(Command::SetModLink { source, index, min: old.0, max: old.1 })
}

fn set_device_chain(p: &mut Project, device: DeviceId, chain: Option<DeviceId>) -> Result<Command, EditError> {
    let (t, slot) = p.find_device(device).ok_or_else(|| invalid("device", format!("{} not found", device.0)))?;
    let DeviceSlot::Insert(i) = slot else { return Err(invalid("device", "instruments don't go in a chain")) };
    let devs = &t.devices;
    if let Some(h) = chain {
        if crate::modulation::outputs(&devs[i]) > 0 {
            return Err(invalid("device", "chains don't hold LFOs or other chains"));
        }
        if crate::builtin::is_note_effect(&devs[i]) {
            return Err(invalid("device", "chains don't hold MIDI effects"));
        }
        let hi = devs.iter().position(|d| d.id == h).ok_or_else(|| invalid("chain", "the chain head must be on the same track"))?;
        if !crate::modulation::is_rack(&devs[hi]) {
            return Err(invalid("chain", "not a chain head"));
        }
        // The device must sit right after the head or one of its members.
        let run = crate::modulation::members(devs, hi);
        if i != run.end && !run.contains(&i) {
            return Err(invalid("chain", "move the device next to the chain first"));
        }
    }
    let old = std::mem::replace(&mut insert_mut(p, device)?.chain, chain);
    Ok(Command::RestoreDeviceChain { device, chain: old })
}

fn restore_device_chain(p: &mut Project, device: DeviceId, chain: Option<DeviceId>) -> Result<Command, EditError> {
    let d = insert_mut(p, device)?;
    let old = std::mem::replace(&mut d.chain, chain);
    Ok(Command::RestoreDeviceChain { device, chain: old })
}

fn set_macro_name(p: &mut Project, device: DeviceId, index: usize, name: String) -> Result<Command, EditError> {
    let d = insert_mut(p, device)?;
    if !crate::modulation::is_rack(d) || index >= crate::builtin::rack::MACROS {
        return Err(invalid("index", "not a macro of a chain head"));
    }
    if d.macro_names.len() <= index {
        d.macro_names.resize(index + 1, String::new());
    }
    let old = std::mem::replace(&mut d.macro_names[index], name.trim().to_string());
    while d.macro_names.last().is_some_and(|n| n.is_empty()) {
        d.macro_names.pop();
    }
    Ok(Command::SetMacroName { device, index, name: old })
}

// ---------------------------------------------------------------- edits: automation

fn set_automation_lane(
    p: &mut Project,
    track: Option<TrackId>,
    target: AutomationTarget,
    lane: Option<AutomationLane>,
) -> Result<Command, EditError> {
    if target == AutomationTarget::Tempo {
        return Err(invalid("target", "the tempo is edited with set_tempo_map"));
    }
    if let Some(l) = &lane {
        if l.target != target {
            return Err(invalid("lane", "lane.target must equal target"));
        }
        l.validate().map_err(|r| invalid("automation", r))?;
    }
    let t = automated(p, track)?;
    let on_track = |id: DeviceId| t.all_devices().find(|d| d.id == id);
    match &target {
        target if t.is_master() && !target.fits_master() => {
            return Err(invalid("target", "the master has volume, pan, trim and device automation"));
        }
        AutomationTarget::Synth { .. } if t.kind != TrackKind::Instrument => {
            return Err(invalid("target", "synth automation needs an instrument track"));
        }
        AutomationTarget::Plugin { device, .. } if on_track(*device).is_none() => {
            return Err(invalid("target", "plugin automation must target a device on the same track"));
        }
        AutomationTarget::DeviceOn { device, .. } if on_track(*device).is_none() => {
            return Err(invalid("target", "device automation must target a device on the same track"));
        }
        AutomationTarget::Builtin { device, device_type, param } => {
            let d = on_track(*device).ok_or_else(|| invalid("target", "device automation must target a device on the same track"))?;
            let def =
                crate::builtin::def_of(d).filter(|def| def.id == device_type).ok_or_else(|| invalid("target", "device kind mismatch"))?;
            if !def.param(param).is_some_and(|q| q.automatable) {
                return Err(invalid("target", format!("{} has no automatable parameter {param:?}", def.name)));
            }
        }
        _ => {}
    }
    let lanes = &mut t.automation;
    let pos = lanes.iter().position(|l| l.target == target);
    let old = match (pos, lane) {
        (Some(i), Some(l)) => Some(std::mem::replace(&mut lanes[i], l)),
        (Some(i), None) => return Ok(Command::RestoreAutomationLane { track, index: i, lane: lanes.remove(i) }),
        (None, Some(l)) => {
            lanes.push(l);
            None
        }
        (None, None) => None,
    };
    Ok(Command::SetAutomationLane { track, target, lane: old })
}

/// The track lanes of `track` are on: None is the master, as [TrackId::MASTER] is.
fn automated(p: &mut Project, track: Option<TrackId>) -> Result<&mut Track, EditError> {
    let id = track.unwrap_or(TrackId::MASTER);
    p.track_mut(id).ok_or(EditError::TrackNotFound(id))
}

fn restore_automation_lane(p: &mut Project, track: Option<TrackId>, index: usize, lane: AutomationLane) -> Result<Command, EditError> {
    let lanes = &mut automated(p, track)?.automation;
    if index > lanes.len() || lanes.iter().any(|l| l.target == lane.target) {
        return Err(invalid("lane", "its place is out of range or its target already has a lane"));
    }
    let target = lane.target.clone();
    lanes.insert(index, lane);
    Ok(Command::SetAutomationLane { track, target, lane: None })
}

// ---------------------------------------------------------------- edits: batch

fn apply_batch(p: &mut Project, label: String, commands: Vec<Command>) -> Result<Command, EditError> {
    let mut inverses = Vec::with_capacity(commands.len());
    for cmd in commands {
        match cmd.apply(p) {
            Ok(inv) => inverses.push(inv),
            Err(e) => {
                // Roll back what was applied so the batch is atomic.
                for inv in inverses.into_iter().rev() {
                    inv.apply(p).expect("inverse of a successful command must apply");
                }
                return Err(e);
            }
        }
    }
    inverses.reverse();
    Ok(Command::Batch { label, commands: inverses })
}

// ---------------------------------------------------------------- shared checks and helpers

/// The track (or master) a device is on, and its place there.
fn find_device(p: &Project, id: DeviceId) -> Result<(TrackId, DeviceSlot), EditError> {
    p.find_device(id).map(|(t, slot)| (t.id, slot)).ok_or_else(|| invalid("device", format!("{} not found", id.0)))
}

/// The built-in device `id` and its definition.
fn builtin_mut(p: &mut Project, id: DeviceId) -> Result<(&mut Device, &'static crate::builtin::DeviceDef), EditError> {
    let d = insert_or_instrument_mut(p, id)?;
    let def = crate::builtin::def_of(d).ok_or_else(|| invalid("device", "not a built-in device"))?;
    Ok((d, def))
}

/// An insert by id.
fn insert_mut(p: &mut Project, id: DeviceId) -> Result<&mut Device, EditError> {
    if find_device(p, id)?.1 == DeviceSlot::Instrument {
        return Err(invalid("device", "not an insert"));
    }
    insert_or_instrument_mut(p, id)
}

/// An insert or an instrument plugin by id.
fn insert_or_instrument_mut(p: &mut Project, id: DeviceId) -> Result<&mut Device, EditError> {
    p.device_mut(id).ok_or_else(|| invalid("device", format!("{} not found", id.0)))
}

type SortedParams = Box<[(&'static crate::builtin::ParamDef, f32)]>;

/// Pre-sorted parameter definitions and snapped defaults indexed alongside `crate::builtin::all()`.
fn sorted_builtin_params(idx: usize) -> &'static [(&'static crate::builtin::ParamDef, f32)] {
    static SORTED: std::sync::OnceLock<Vec<SortedParams>> = std::sync::OnceLock::new();
    let table = SORTED.get_or_init(|| {
        crate::builtin::all()
            .iter()
            .map(|def| {
                let mut v: Vec<(&'static crate::builtin::ParamDef, f32)> = def.params.iter().map(|q| (q, q.snap(q.default))).collect();
                v.sort_by_key(|(q, _)| q.id);
                v.into_boxed_slice()
            })
            .collect()
    });
    &table[idx]
}

/// Canonicalise the parameter map and validate the sample table of a built-in
/// device before it enters the project: sample slots belong to the device and
/// resolve to assets in `p`, every stored value is snapped to range, unknown
/// keys are dropped and missing keys are filled with defaults (so saved state
/// stays complete).
fn sanitize_builtin(p: &Project, d: &mut Device) -> Result<(), EditError> {
    if d.plugin.format != crate::device::PluginFormat::Builtin {
        if !d.samples.is_empty() {
            return Err(invalid("device", "only built-in devices hold samples"));
        }
        return Ok(());
    }
    let (idx, def) = crate::builtin::all()
        .iter()
        .copied()
        .enumerate()
        .find(|(_, def)| def.id == d.plugin.id)
        .ok_or_else(|| invalid("device", format!("unknown built-in device {:?}", d.plugin.id)))?;
    d.samples.sort_by_key(|s| s.slot);
    for (i, s) in d.samples.iter().enumerate() {
        s.validate().map_err(|r| invalid("sample", r))?;
        if s.slot >= def.samples || (i > 0 && d.samples[i - 1].slot == s.slot) {
            return Err(invalid("sample", format!("slot {} is not a free slot of {}", s.slot, def.name)));
        }
        if p.asset(s.asset).is_none() {
            return Err(EditError::AssetNotFound(s.asset));
        }
    }
    let sorted = sorted_builtin_params(idx);
    let fast_ok = d.params.len() == sorted.len() && {
        let mut ok = true;
        for ((k, v), (q, snapped_default)) in d.params.iter_mut().zip(sorted.iter()) {
            if k.as_str() != q.id {
                ok = false;
                break;
            }
            if v.to_bits() != snapped_default.to_bits() {
                *v = q.snap(*v);
            }
        }
        ok
    };
    if !fast_ok {
        let mut values = std::collections::BTreeMap::new();
        for q in def.params {
            let v = d.params.get(q.id).copied().map_or(q.default, |v| q.snap(v));
            values.insert(q.id.to_string(), v);
        }
        d.params = values;
    }
    if !def.sidechain {
        d.sidechain = None;
    }
    Ok(())
}

fn kind_name(k: TrackKind) -> &'static str {
    match k {
        TrackKind::Audio => "Audio",
        TrackKind::Instrument => "Instrument",
        TrackKind::Return => "Return",
        TrackKind::Group => "Group",
        TrackKind::Master => "Master",
    }
}

/// Sends and output of track `id` (of `kind`; id 0 = a track not added yet), which sits at (or
/// is inserted at) index `at` of the track list: each send into a different return track at
/// 0 ..= +6 dB, and from a return only into a return after it (spec 016), so sends never loop;
/// the output is the master or, for ordinary tracks, a return or group track. A group plays into
/// the master or another group that is not inside it, a return into the master.
fn validate_routing(
    p: &Project,
    id: TrackId,
    kind: TrackKind,
    at: usize,
    sends: &[TrackSend],
    output: Option<TrackId>,
) -> Result<(), EditError> {
    let is_return_track = |t: TrackId| t != id && p.track(t).is_some_and(|t| t.is_return());
    let is_bus_track = |t: TrackId| t != id && p.track(t).is_some_and(|t| t.is_bus());
    // A track already in the list is passed over; one being inserted pushes the later ones down.
    let present = p.track_index(id).is_some();
    let later = |t: TrackId| p.track_index(t).is_some_and(|j| if present { j > at } else { j >= at });
    if kind == TrackKind::Return && output.is_some() {
        return Err(invalid("track", "a return track plays into the master"));
    }
    for (i, s) in sends.iter().enumerate() {
        if !is_return_track(s.target) {
            return Err(invalid("sends", format!("{} is not a return track", s.target.0)));
        }
        if kind == TrackKind::Return && !later(s.target) {
            return Err(invalid("sends", format!("a return track sends only into a later return, not {}", s.target.0)));
        }
        if !(0.0..=TrackSend::MAX_LEVEL).contains(&s.level) {
            return Err(invalid("sends", format!("level {} is outside 0..={}", s.level, TrackSend::MAX_LEVEL)));
        }
        if sends[..i].iter().any(|o| o.target == s.target) {
            return Err(invalid("sends", format!("two sends into {}", s.target.0)));
        }
    }
    if let Some(o) = output
        && !is_bus_track(o)
    {
        return Err(invalid("output", format!("{} is not a return or group track", o.0)));
    }
    // A group plays into the master or into another group, never into one that is inside it.
    if let Some(o) = output.filter(|_| kind == TrackKind::Group) {
        let into = p.track(o).filter(|o| o.is_group()).ok_or_else(|| invalid("output", "a group plays into a group or the master"))?;
        if p.groups_around(into).any(|g| g.id == id) {
            return Err(invalid("output", format!("group {} is inside group {}", o.0, id.0)));
        }
    }
    Ok(())
}

/// Why a return move is refused, for the status line: "Return B sends into Return C: remove that
/// send to move it here".
fn return_move_refusal(p: &Project, from: TrackId, to: TrackId) -> String {
    let name = |id: TrackId| p.track(id).map(|t| t.name.clone()).unwrap_or_default();
    format!("{} sends into {}: remove that send to move it here", name(from), name(to))
}

fn validate_gain(field: &'static str, g: f32) -> Result<(), EditError> {
    if !g.is_finite() || !(0.0..=MAX_GAIN).contains(&g) {
        return Err(invalid(field, format!("{g} outside 0..={MAX_GAIN} (linear)")));
    }
    Ok(())
}

fn validate_trim(db: f32) -> Result<(), EditError> {
    let (lo, hi) = Track::TRIM_RANGE_DB;
    if !db.is_finite() || !(lo..=hi).contains(&db) {
        return Err(invalid("trim", format!("{db} outside {lo}..={hi} dB")));
    }
    Ok(())
}

fn validate_width(w: f32) -> Result<(), EditError> {
    let (lo, hi) = Track::WIDTH_RANGE;
    if !w.is_finite() || !(lo..=hi).contains(&w) {
        return Err(invalid("width", format!("{w} outside {lo}..={hi}")));
    }
    Ok(())
}

fn validate_pan(pan: f32) -> Result<(), EditError> {
    if !pan.is_finite() || !(-1.0..=1.0).contains(&pan) {
        return Err(invalid("pan", format!("{pan} outside -1..=1")));
    }
    Ok(())
}

/// Insert a track: `AddTrack`, or with `restore` the undo of `RemoveTrack`, which puts the
/// track back as it was.
fn add_track(p: &mut Project, index: Option<usize>, mut track: Track, restore: bool) -> Result<Command, EditError> {
    if track.is_master() {
        return Err(invalid("kind", "a project has one master, made with it"));
    }
    if track.id.0 != 0 {
        validate_id("track", track.id.0)?;
        if p.track(track.id).is_some() {
            return Err(EditError::DuplicateId(track.id.0));
        }
    }
    validate_gain("gain", track.gain)?;
    validate_pan(track.pan)?;
    validate_trim(track.trim_db)?;
    validate_width(track.width)?;
    if !restore {
        validate_track_fields(p, &mut track)?;
    }
    for c in &track.clips {
        validate_clip(p, c)?;
    }
    if !restore {
        validate_new_track_content(p, &track)?;
    }
    // Ordinary tracks come first, then the returns.
    let ordinary = p.ordinary_track_count();
    if track.is_bus() {
        if !track.clips.is_empty()
            || !track.midi_clips.is_empty()
            || track.instrument_plugin.is_some()
            || track.arm
            || track.monitor
            || track.input.is_some()
        {
            return Err(invalid("track", "a return or group track has no clips, instrument or input"));
        }
        // Returns and groups each take one of the engine's buses.
        if p.tracks.iter().filter(|t| t.is_bus()).count() >= MAX_RETURNS {
            return Err(invalid("track", format!("at most {MAX_RETURNS} return and group tracks")));
        }
    }
    let (lo, hi) = if track.is_return() { (ordinary, p.tracks.len()) } else { (0, ordinary) };
    let idx = index.unwrap_or(hi);
    if idx < lo || idx > hi {
        return Err(invalid("index", format!("{idx} is outside {lo}..={hi}")));
    }
    validate_routing(p, track.id, track.kind, idx, &track.sends, track.output)?;
    if track.id.0 == 0 {
        track.id = TrackId(p.alloc_id());
    }
    let ids = track
        .clips
        .iter()
        .map(|c| c.id.0)
        .chain(track.midi_clips.iter().map(|c| c.id.0))
        .chain(track.devices.iter().chain(track.instrument_plugin.as_ref()).map(|d| d.id.0));
    p.next_id = ids.chain([track.id.0]).fold(p.next_id, |n, id| n.max(id.saturating_add(1)));
    let id = track.id;
    if !restore {
        // New clips and devices without an id get one (a restored track keeps its own).
        for c in &mut track.clips {
            if c.id.0 == 0 {
                c.id = ClipId(p.alloc_id());
            }
        }
        for c in &mut track.midi_clips {
            if c.id.0 == 0 {
                c.id = ClipId(p.alloc_id());
            }
        }
        for d in track.devices.iter_mut().chain(track.instrument_plugin.as_mut()) {
            if d.id.0 == 0 {
                d.id = DeviceId(p.alloc_id());
            }
        }
    }
    p.tracks.insert(idx, track);
    // A new instrument track plays the built-in Synth.
    if !restore {
        crate::builtin::synth_v2::upgrade_track(p, idx);
    }
    Ok(Command::RemoveTrack { track: id })
}

fn replace_track(p: &mut Project, mut track: Track) -> Result<Command, EditError> {
    validate_id("track", track.id.0)?;
    let i = p.track_index(track.id).ok_or(EditError::TrackNotFound(track.id))?;
    if p.tracks[i].is_bus() || track.is_bus() {
        return Err(invalid("track", "only audio and instrument tracks can be replaced"));
    }
    if track.kind == TrackKind::Audio && !track.midi_clips.is_empty() {
        return Err(invalid("track", "an audio track has no MIDI clips"));
    }
    validate_gain("gain", track.gain)?;
    validate_pan(track.pan)?;
    validate_trim(track.trim_db)?;
    validate_width(track.width)?;
    validate_track_fields(p, &mut track)?;
    for c in &track.clips {
        validate_clip(p, c)?;
    }
    // Ids and routing are checked as if the old version were gone, so it may lend its ids.
    let mut without = p.clone();
    without.tracks.remove(i);
    validate_new_track_content(&without, &track)?;
    if track.clips.iter().map(|c| c.id).chain(track.midi_clips.iter().map(|c| c.id)).any(|id| id.0 == 0)
        || track.devices.iter().chain(track.instrument_plugin.as_ref()).any(|d| d.id.0 == 0)
    {
        return Err(invalid("track", "every clip and device needs its id"));
    }
    validate_routing(p, track.id, track.kind, i, &track.sends, track.output)?;
    let ids = track
        .clips
        .iter()
        .map(|c| c.id.0)
        .chain(track.midi_clips.iter().map(|c| c.id.0))
        .chain(track.devices.iter().chain(track.instrument_plugin.as_ref()).map(|d| d.id.0));
    p.next_id = ids.fold(p.next_id, |n, id| n.max(id.saturating_add(1)));
    let old = std::mem::replace(&mut p.tracks[i], track);
    Ok(Command::ReplaceTrack { track: old })
}

fn validate_id(field: &'static str, id: u64) -> Result<(), EditError> {
    if id >= crate::persist::MAX_ID {
        return Err(invalid(field, format!("id {id} must be < {}", crate::persist::MAX_ID)));
    }
    Ok(())
}

fn validate_height(h: f32) -> Result<(), EditError> {
    let (lo, hi) = Track::HEIGHT_RANGE;
    if !h.is_finite() || !(lo..=hi).contains(&h) {
        return Err(invalid("height", format!("{h} outside {lo}..={hi}")));
    }
    Ok(())
}

fn validate_track_fields(p: &Project, track: &mut Track) -> Result<(), EditError> {
    let name = track.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 128 {
        return Err(invalid("name", "must be 1..=128 characters"));
    }
    track.name = name;
    validate_height(track.height)?;
    if let Some(i) = track.input {
        if track.kind != TrackKind::Audio {
            return Err(invalid("input", "only audio tracks take an audio input"));
        }
        if i.stereo && i.channel == u16::MAX {
            return Err(invalid("input", "stereo pair exceeds channel range"));
        }
    }
    if let Some(i) = track.plugin_input {
        if track.kind != TrackKind::Audio {
            return Err(invalid("plugin_input", "only audio tracks play a plugin output"));
        }
        if track.input.is_some() {
            return Err(invalid("plugin_input", "the track already takes a device input"));
        }
        validate_plugin_input(p, track.id, i)?;
    }
    track.synth.validate().map_err(|r| invalid("synth", r))?;
    for d in &mut track.devices {
        if d.plugin.kind != PluginKind::Effect {
            return Err(invalid("device", "only effect plugins go in the insert chain"));
        }
        sanitize_builtin(p, d)?;
    }
    let is_bus = track.is_bus();
    if let Some(d) = track.instrument_plugin.as_mut() {
        if is_bus {
            return Err(invalid("track", "return and group tracks have no instrument"));
        }
        if d.plugin.kind != PluginKind::Instrument {
            return Err(invalid("device", "not an instrument plugin"));
        }
        sanitize_builtin(p, d)?;
    }
    for lane in &track.automation {
        if lane.target == AutomationTarget::Tempo {
            return Err(invalid("automation", "tempo automation belongs on the transport"));
        }
        if matches!(lane.target, AutomationTarget::Synth { .. }) && track.is_bus() {
            return Err(invalid("automation", "synth automation does not belong on a bus track"));
        }
        lane.validate().map_err(|r| invalid("automation", r))?;
    }
    Ok(())
}

/// A new track's MIDI clips are valid, and its clip and device ids (other than 0, which
/// means allocate one) are `< MAX_ID` and not used anywhere else.
fn validate_new_track_content(p: &Project, track: &Track) -> Result<(), EditError> {
    for c in &track.midi_clips {
        validate_midi_clip(c)?;
    }
    let mut clip_ids = std::collections::HashSet::new();
    for id in track.clips.iter().map(|c| c.id).chain(track.midi_clips.iter().map(|c| c.id)).filter(|id| id.0 != 0) {
        validate_id("clip", id.0)?;
        if p.clip_id_in_use(id) || !clip_ids.insert(id) {
            return Err(EditError::DuplicateId(id.0));
        }
    }
    let mut device_ids = std::collections::HashSet::new();
    for id in track.devices.iter().chain(track.instrument_plugin.as_ref()).map(|d| d.id).filter(|id| id.0 != 0) {
        validate_id("device", id.0)?;
        if p.find_device(id).is_some() || !device_ids.insert(id) {
            return Err(EditError::DuplicateId(id.0));
        }
    }
    Ok(())
}

fn split_clip(p: &mut Project, clip: ClipId, at: Ticks, new_id: ClipId) -> Result<Command, EditError> {
    if new_id.0 != 0 {
        validate_id("new_id", new_id.0)?;
        if p.clip_id_in_use(new_id) {
            return Err(EditError::DuplicateId(new_id.0));
        }
    }
    if let Some((ti, ci)) = p.find_clip(clip) {
        return split_audio_clip(p, ti, ci, at, new_id);
    }
    let (ti, ci) = p.find_midi_clip(clip).ok_or(EditError::ClipNotFound(clip))?;
    let uncut = p.tracks[ti].midi_clips[ci].clone();
    if at <= uncut.start || at >= uncut.end() {
        return Err(invalid("at", "must fall inside the clip"));
    }
    let rel = at - uncut.start;
    if let Some(pattern) = &uncut.pattern {
        let new_id = if new_id.0 == 0 { ClipId(p.alloc_id()) } else { new_id };
        p.next_id = p.next_id.max(new_id.0 + 1);
        let (left_lanes, right_lanes) = controllers::split_lanes(&uncut.controllers, rel);
        let right = MidiClip { id: new_id, controllers: right_lanes, takes: None, ..pattern_clip_from(&uncut, pattern, rel) };
        let left = MidiClip { length: rel, controllers: left_lanes, takes: None, ..uncut.clone() };
        return Ok(replace_midi_clip(p, ti, ci, left, right));
    }
    // Where the parts would swing differently from the whole, they keep the notes as they play.
    let looped = uncut.clip_loop.is_some_and(|l| l.on);
    let written = uncut.active_swing().is_some() && (looped || !uncut.swing_survives_shift(rel));
    let c = if written { uncut.with_swing_written() } else { uncut.clone() };
    // A looping clip is cut as it plays: its repeats become notes of the parts, which then
    // loop over themselves as a new clip does. Repeated notes get fresh ids.
    let notes = if looped {
        let mut next = c.next_note_id();
        let mut seen = std::collections::HashSet::new();
        c.tiled_notes()
            .into_iter()
            .map(|n| {
                if seen.insert(n.id) {
                    n
                } else {
                    next += 1;
                    Note { id: next - 1, ..n }
                }
            })
            .collect()
    } else {
        c.notes.clone()
    };
    let mut left_notes = Vec::new();
    let mut right_notes = Vec::new();
    for n in notes.iter().filter(|n| n.start < c.length) {
        let end = (n.start + n.length).min(c.length);
        if end <= rel {
            left_notes.push(*n);
        } else if n.start >= rel {
            right_notes.push(Note { start: n.start - rel, length: end - n.start, ..*n });
        } else {
            left_notes.push(Note { length: rel - n.start, ..*n });
            right_notes.push(Note { start: 0, length: end - rel, ..*n });
        }
    }
    midi::sort_notes(&mut left_notes);
    midi::sort_notes(&mut right_notes);
    // The controllers as they play, for a looping clip.
    let lanes = if looped {
        let mut flat = c.clone();
        for l in &c.controllers {
            let points = c.playing_points(l.controller).into_iter().filter(|p| p.at < c.length).collect();
            flat.set_controller_points(l.controller, points);
        }
        flat.controllers
    } else {
        c.controllers.clone()
    };
    let (left_lanes, right_lanes) = controllers::split_lanes(&lanes, rel);
    // A part too short to loop plays the same without one.
    let part_loop = |len| if looped { Some(midi::ClipLoop::whole(len)).filter(|l| l.validate().is_ok()) } else { c.clip_loop };
    let new_id = if new_id.0 == 0 { ClipId(p.alloc_id()) } else { new_id };
    p.next_id = p.next_id.max(new_id.0 + 1);
    // A clip that repeats its loop has none of its takes at the cut.
    let repeats = looped && c.clip_loop != Some(midi::ClipLoop::whole(c.length));
    let (left_takes, right_takes) = c.takes.as_ref().filter(|_| !repeats).map(|t| t.with_edits(&c.notes).split(rel)).unzip();
    let right = MidiClip {
        id: new_id,
        start: at,
        length: c.length - rel,
        notes: right_notes,
        takes: right_takes,
        clip_loop: part_loop(c.length - rel),
        controllers: right_lanes,
        ..c.clone()
    };
    let left =
        MidiClip { length: rel, notes: left_notes, takes: left_takes, controllers: left_lanes, clip_loop: part_loop(rel), ..c.clone() };
    Ok(replace_midi_clip(p, ti, ci, left, right))
}

/// The end of [split_clip]: `left` takes the place of the MIDI clip at (ti, ci), `right` joins it.
fn replace_midi_clip(p: &mut Project, ti: usize, ci: usize, left: MidiClip, right: MidiClip) -> Command {
    let t = &mut p.tracks[ti];
    let (track, clip, new_id) = (t.id, left.id, right.id);
    let uncut = std::mem::replace(&mut t.midi_clips[ci], left);
    t.midi_clips.push(right);
    t.midi_clips.sort_by_key(|c| (c.start, c.id));
    Command::Batch {
        label: "Split Clip".into(),
        commands: vec![
            Command::RemoveMidiClip { clip: new_id },
            Command::RemoveMidiClip { clip },
            Command::AddMidiClip { track, clip: uncut },
        ],
    }
}

/// The part of a pattern clip from `rel` ticks in. It stays a pattern where the grid, started at
/// the cut, plays the same; elsewhere (a cut between steps, or through a held step) it becomes
/// the notes that play there.
fn pattern_clip_from(c: &MidiClip, pattern: &StepPattern, rel: Ticks) -> MidiClip {
    let step = pattern.rate.ticks();
    let length = c.length - rel;
    let mut notes = Vec::new();
    for n in c.tiled_notes() {
        let end = n.start + n.length;
        if n.start >= rel {
            notes.push(Note { start: n.start - rel, ..n });
        } else if end - rel >= step {
            notes.push(Note { start: 0, length: end - rel, ..n });
        }
        // The rest of a hit that began before the cut would only sound as a second hit.
    }
    midi::sort_notes(&mut notes);
    let part = MidiClip { start: c.start + rel, length, ..c.clone() };
    if rel % step == 0 {
        let started = pattern.started_at((rel / step % pattern.steps as Ticks) as u16);
        let period = pattern.length();
        let others = c.notes.iter().filter(|n| n.start < period).map(|n| Note { start: (n.start - rel).rem_euclid(period), ..*n });
        let grid = MidiClip { notes: steps::bake_into(&started, &others.collect::<Vec<_>>()), pattern: Some(started), ..part.clone() };
        let mut played = grid.tiled_notes();
        midi::sort_notes(&mut played);
        let same =
            |a: &Note, b: &Note| (a.pitch, a.start, a.length, a.velocity, a.muted) == (b.pitch, b.start, b.length, b.velocity, b.muted);
        if played.len() == notes.len() && played.iter().zip(&notes).all(|(a, b)| same(a, b)) {
            return grid;
        }
    }
    for (n, id) in notes.iter_mut().zip(1..) {
        n.id = id;
        n.muted |= !pattern.audible(n.pitch);
    }
    MidiClip { notes, pattern: None, ..part }
}

/// [split_clip] for the audio clip at (ti, ci). A looping clip is cut as it plays: the left
/// part plays up to the cut, and the rest of the loop pass the cut falls in (when it falls
/// inside the looped range) becomes a part of its own, followed by a part that loops the range
/// from its start. That part gets the next free id. Every part keeps the clip's warp and
/// direction: a reversed clip's left part plays the end of the source.
fn split_audio_clip(p: &mut Project, ti: usize, ci: usize, at: Ticks, new_id: ClipId) -> Result<Command, EditError> {
    let c = p.tracks[ti].clips[ci].clone();
    let len = p.clip_length_ticks(&c);
    if at <= c.start || at >= c.start + len {
        return Err(invalid("at", "must fall inside the clip"));
    }
    let src_end = c.source_offset + c.source_length;
    let content = p.content_length_ticks(&c);
    let frame = |ticks: Ticks| (p.played_source_at(&c, ticks as f64).round() as u64).clamp(c.source_offset, src_end);
    // The source (first frame, length) that plays from content tick `from` up to `to`; None is
    // the content's end.
    let window = |from: Ticks, to: Option<Ticks>| {
        let (a, b) = (frame(from), to.filter(|&t| t < content).map(frame));
        if c.warp.reverse {
            let first = b.unwrap_or(c.source_offset);
            (first, a.saturating_sub(first))
        } else {
            (a, b.unwrap_or(src_end).saturating_sub(a))
        }
    };
    let rel = at - c.start;
    // (timeline start, source, loop) of the left part and of each part after the cut.
    let mut parts: Vec<(Ticks, (u64, u64), Option<AudioLoop>)> = Vec::new();
    match c.clip_loop.filter(|l| l.on) {
        None => {
            parts.push((c.start, window(0, Some(rel)), c.clip_loop));
            parts.push((at, window(rel, None), c.clip_loop));
        }
        Some(l) => {
            // The loop as it plays: its end is cut at the end of the audio.
            let le = l.end.min(content);
            if le - l.start <= 0 {
                return Err(invalid("clip", "the loop lies past the end of the clip's audio"));
            }
            parts.push((c.start, (c.source_offset, c.source_length), Some(AudioLoop { length: rel, ..l })));
            // A part that plays the content from `from`, then loops the range, until the end.
            let looping = |start: Ticks, from: Ticks| {
                let l = AudioLoop { on: true, start: l.start - from, end: l.end - from, length: c.start + len - start };
                (start, window(from, None), Some(l))
            };
            let pos = if rel < le { rel } else { l.start + (rel - le) % (le - l.start) };
            if pos <= l.start {
                parts.push(looping(at, pos));
            } else {
                // The rest of this pass, then the loop from its start.
                let rest = (le - pos).min(len - rel);
                parts.push((at, window(pos, Some(pos + rest)), None));
                if rel + rest < len {
                    parts.push(looping(at + rest, l.start));
                }
            }
        }
    }
    if parts.iter().any(|&(_, (_, frames), _)| frames == 0) {
        return Err(invalid("at", "the clip is too short to split there"));
    }
    let fades = c.fades.clamped(len);
    let last = parts.len() - 1;
    let mut ids = Vec::with_capacity(last);
    let parts: Vec<Clip> = parts
        .into_iter()
        .enumerate()
        .map(|(i, (start, (source_offset, source_length), clip_loop))| {
            let id = match i {
                0 => c.id,
                1 if new_id.0 != 0 => new_id,
                _ => ClipId(p.alloc_id()),
            };
            if i > 0 {
                p.next_id = p.next_id.max(id.0.saturating_add(1));
                ids.push(id);
            }
            let fades = fades.of_piece(i == 0, i == last);
            Clip { id, start, source_offset, source_length, clip_loop, fades, ..c.clone() }
        })
        .collect();
    let track = p.tracks[ti].id;
    let t = &mut p.tracks[ti];
    t.clips.remove(ci);
    t.clips.extend(parts);
    t.clips.sort_by_key(|c| (c.start, c.id));
    let mut commands: Vec<Command> = ids.into_iter().rev().map(|clip| Command::RemoveClip { clip }).collect();
    commands.extend([Command::RemoveClip { clip: c.id }, Command::AddClip { track, clip: c }]);
    Ok(Command::Batch { label: "Split Clip".into(), commands })
}

fn validate_start(start: Ticks) -> Result<(), EditError> {
    if !(0..=MAX_TICKS).contains(&start) {
        return Err(invalid("start", format!("must be in 0..={MAX_TICKS}")));
    }
    Ok(())
}

fn validate_span(start: Ticks, length: Ticks) -> Result<(), EditError> {
    if !(0..=MAX_TICKS).contains(&start) || !(1..=MAX_TICKS).contains(&length) {
        return Err(invalid("clip", format!("requires start 0..={MAX_TICKS} and length 1..={MAX_TICKS}")));
    }
    Ok(())
}

fn validate_audio_loop(l: &AudioLoop) -> Result<(), EditError> {
    l.validate().map_err(|r| invalid("loop", r))?;
    if l.start > MAX_TICKS || l.end > MAX_TICKS || l.length > MAX_TICKS {
        return Err(invalid("loop", format!("points and length must be <= {MAX_TICKS}")));
    }
    Ok(())
}

fn validate_midi_loop(l: &midi::ClipLoop) -> Result<(), EditError> {
    l.validate().map_err(|r| invalid("loop", r))?;
    if l.start > MAX_TICKS || l.end > MAX_TICKS || l.span > MAX_TICKS {
        return Err(invalid("loop", format!("points and span must be <= {MAX_TICKS}")));
    }
    Ok(())
}

fn validate_fades(fades: ClipFades) -> Result<(), EditError> {
    fades.validate().map_err(|r| invalid("fades", r))?;
    if fades.fade_in > MAX_TICKS || fades.fade_out > MAX_TICKS {
        return Err(invalid("fades", format!("fades must be <= {MAX_TICKS}")));
    }
    Ok(())
}

fn validate_midi_clip(c: &MidiClip) -> Result<(), EditError> {
    validate_span(c.start, c.length)?;
    midi::validate_notes(&c.notes).map_err(|r| invalid("notes", r))?;
    controllers::validate_lanes(&c.controllers).map_err(|r| invalid("controllers", r))?;
    if let Some(l) = &c.clip_loop {
        validate_midi_loop(l)?;
    }
    if let Some(k) = &c.composer {
        k.validate().map_err(|r| invalid("composer", r))?;
    }
    if let Some(s) = &c.scale {
        s.validate().map_err(|r| invalid("scale", r))?;
    }
    validate_midi_takes(&c.takes)?;
    match &c.pattern {
        Some(p) => p.validate().map_err(|r| invalid("pattern", r)),
        None => Ok(()),
    }
}

fn validate_midi_takes(takes: &Option<MidiTakes>) -> Result<(), EditError> {
    takes.as_ref().map_or(Ok(()), |t| t.validate().map_err(|r| invalid("takes", r)))
}

fn validate_clip(p: &Project, c: &Clip) -> Result<(), EditError> {
    let a = p.asset(c.asset).ok_or(EditError::AssetNotFound(c.asset))?;
    validate_start(c.start)?;
    if c.source_length == 0 {
        return Err(invalid("source_length", "must be > 0"));
    }
    if c.source_offset.checked_add(c.source_length).is_none_or(|end| end > a.frames) {
        return Err(invalid(
            "source_region",
            format!("offset {} + length {} exceeds asset length {}", c.source_offset, c.source_length, a.frames),
        ));
    }
    if let Some(l) = &c.clip_loop {
        validate_audio_loop(l)?;
    }
    validate_fades(c.fades)?;
    c.warp.validate(a).map_err(|r| invalid("warp", r))?;
    comp::validate(&c.comp, a.frames).map_err(|r| invalid("comp", r))?;
    validate_gain("clip_gain", c.gain)
}
