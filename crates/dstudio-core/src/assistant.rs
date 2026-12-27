//! AI assistant command layer (provider-agnostic, offline-safe).
//!
//! The language model never touches the project or the engine directly. It
//! returns an [`AssistantTurn`] (JSON matching [`tool_schema`]); [`plan`]
//! validates it against the current mode and a dry run on a copy of the
//! project; [`commit`] executes the result as ONE undo step through the same
//! [`Document`] the UI uses.
//!
//! * **Assist** mode: edits allowed (validated), plus highlights/explanations.
//! * **Teach** mode: no edits at all; only highlights of real UI targets and
//!   explanations. The UI calls this "Point".
//!
//! Network access, model choice and prompting live outside this crate, so
//! the DAW works fully offline.

use crate::command::{Command, EditError};
use crate::history::{Document, Origin, assign_ids};
use crate::model::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Assist,
    Teach,
}

/// One action proposed by the model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant, reason = "a handful per assistant turn; `Edit` holds a `Command`, see its note")]
pub enum AssistantAction {
    /// Any validated edit command (see `Command`).
    Edit { command: Command },
    /// Convenience for models: volume in decibels instead of linear gain.
    SetTrackVolumeDb { track: TrackId, db: f32 },
    /// Add a built-in device by its id (`builtin_devices[].id` in the state) with optional
    /// parameter values (plain values in each parameter's unit). Effects go into the track's
    /// chain at `index` (the end when absent); instruments replace the track's instrument.
    AddBuiltinDevice {
        track: TrackId,
        device: String,
        #[serde(default)]
        index: Option<usize>,
        #[serde(default)]
        params: std::collections::BTreeMap<String, f32>,
    },
    /// Put one of the project's audio files (`assets[].id`) into a sample slot of a built-in
    /// device: slot 0 of the Sampler, or a pad of the Drum Rack (slot = pad index).
    LoadSample { device: crate::device::DeviceId, slot: u32, asset: AssetId },
    /// Point at a UI element. In Point mode a turn's highlights are the steps of a walkthrough.
    Highlight(PointAt),
    /// Point mode: something with several parts, taught one after the other.
    Lesson(Lesson),
    /// Plain-language explanation shown in the chat.
    Explain { text: String },
    /// Something done to the app rather than to the project.
    App { action: AppAction },
    /// The answer explains how to do something with Device's controls: the chat offers to show it.
    OfferToShow,
}

/// One control to use, and what to do with it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PointAt {
    /// A stable target id from [`UI_TARGETS`], or a per-track one like `track:<id>:volume`
    /// (`track:selected:volume` for the track that is selected by then).
    pub target: String,
    pub note: String,
    /// The track that has to be selected for the control to be about it (inspector and devices).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<TrackId>,
}

/// A lesson: parts that are each walked through, then heard.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Lesson {
    pub title: String,
    pub parts: Vec<LessonPart>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LessonPart {
    pub title: String,
    pub steps: Vec<PointAt>,
    /// First and last bar to play in a loop once the part is in place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bars: Option<(i64, i64)>,
}

/// What the assistant can ask of the app itself. [`plan`] checks it like an edit; the app runs it
/// once the turn's edits are in the project. Not for other apps ([`project_tool_schema`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum AppAction {
    /// Play, from the start of `bar` (1-based; 2.5 is halfway through bar 2) or from the playhead.
    Play {
        #[serde(default)]
        bar: Option<f64>,
    },
    /// Stop playing or recording.
    Stop,
    /// Record onto `track` (the armed or selected tracks when absent), from `bar` or the playhead.
    Record {
        #[serde(default)]
        track: Option<TrackId>,
        #[serde(default)]
        bar: Option<f64>,
    },
    Save,
    /// Open the export window with these picked; the user presses Export.
    Export {
        #[serde(default)]
        format: Option<ExportFormat>,
        #[serde(default)]
        section: Option<SectionId>,
        /// First and last bar.
        #[serde(default)]
        bars: Option<(i64, i64)>,
    },
    SetMode {
        mode: ModeName,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Wav,
    Mp3,
}

/// The modes as the user knows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModeName {
    Assist,
    Point,
}

impl From<ModeName> for Mode {
    fn from(m: ModeName) -> Mode {
        match m {
            ModeName::Assist => Mode::Assist,
            ModeName::Point => Mode::Teach,
        }
    }
}

fn check_bars(bars: Option<(i64, i64)>) -> Result<(), EditError> {
    match bars {
        Some((a, b)) if !(1..=9_999).contains(&a) || !(a..=9_999).contains(&b) => {
            Err(EditError::InvalidValue { field: "bars", reason: "must be the first and the last bar, from 1".into() })
        }
        _ => Ok(()),
    }
}

impl AppAction {
    /// Point answers may start and stop playback and switch the mode; the rest is the user's to do.
    fn allowed_in_point(&self) -> bool {
        matches!(self, AppAction::Play { .. } | AppAction::Stop | AppAction::SetMode { .. })
    }

    /// Checks what it names against the project as the turn's edits leave it.
    fn check(&self, p: &Project) -> Result<(), EditError> {
        let bar_ok = |bar: &Option<f64>| match bar {
            Some(b) if !(1.0..=9_999.0).contains(b) => Err(EditError::InvalidValue { field: "bar", reason: "must be in 1..=9999".into() }),
            _ => Ok(()),
        };
        match self {
            AppAction::Play { bar } => bar_ok(bar),
            AppAction::Record { track, bar } => {
                if let Some(id) = track {
                    let t = p.track(*id).ok_or(EditError::TrackNotFound(*id))?;
                    if !matches!(t.kind, TrackKind::Audio | TrackKind::Instrument) {
                        return Err(EditError::InvalidValue { field: "track", reason: format!("{} can't record", t.name) });
                    }
                }
                bar_ok(bar)
            }
            AppAction::Export { section, bars, .. } => {
                if let Some(id) = section
                    && p.section_index(*id).is_none()
                {
                    return Err(EditError::SectionNotFound(*id));
                }
                check_bars(*bars)
            }
            AppAction::Stop | AppAction::Save | AppAction::SetMode { .. } => Ok(()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssistantTurn {
    pub actions: Vec<AssistantAction>,
}

#[derive(Debug, Error, PartialEq)]
pub enum AssistantError {
    #[error("Point mode cannot modify the project (action {index})")]
    EditInTeachMode { index: usize },
    #[error("unknown UI target {0:?}")]
    UnknownTarget(String),
    #[error("a lesson needs parts, each with steps")]
    EmptyLesson,
    #[error("action {index} is invalid: {error}")]
    InvalidEdit { index: usize, error: EditError },
    #[error("malformed assistant output: {0}")]
    Malformed(String),
}

/// Validated, ready-to-commit result of a turn.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// All edits as one atomic batch (None when the turn has no edits).
    pub batch: Option<Command>,
    pub highlights: Vec<PointAt>,
    pub lesson: Option<Lesson>,
    pub explanations: Vec<String>,
    /// Plain sentences describing each edit, as in the action log
    /// ("Added an audio track, Drums.").
    pub summary: Vec<String>,
    /// What to do to the app once the edits are in, in order.
    pub app: Vec<AppAction>,
    /// The answer comes with an offer to show it in Point mode.
    pub offer_to_show: bool,
}

/// Stable ids for highlightable UI elements.
pub const UI_TARGETS: &[&str] = &[
    "header.sounds_toggle",
    "transport.rewind",
    "transport.play",
    "transport.record",
    "transport.loop",
    "transport.automation_arm",
    "transport.bar",
    "transport.time",
    "transport.bpm",
    "transport.tap",
    "transport.key",
    "transport.time_signature",
    "transport.metronome",
    "header.master_volume",
    "header.assistant_toggle",
    "header.mixer_toggle",
    "header.editor_toggle",
    "header.musical_typing",
    "header.settings",
    "browser.search",
    "browser.library",
    "browser.devices",
    "browser.files",
    "timeline.returns",
    "timeline.master_toggle",
    "timeline.overview",
    "timeline.smart_fill",
    "timeline.automation_toggle",
    "timeline.draw_mode",
    "timeline.tool",
    "timeline.vertical_zoom",
    "timeline.horizontal_zoom",
    "timeline.snap",
    "timeline.add_track",
    "timeline.ruler",
    "timeline.lanes",
    "browser.panel",
    "inspector.input",
    "inspector.output",
    "inspector.trim",
    "inspector.width",
    "inspector.pan",
    "inspector.mono",
    "inspector.fader",
    "devices.add_device",
    "clip.editor",
];

const TRACK_TARGET_PARTS: &[&str] = &["header", "mute", "solo", "arm", "pan", "volume", "lane"];

fn valid_target(p: &Project, t: &str) -> bool {
    if UI_TARGETS.contains(&t) {
        return true;
    }
    // track:<id>:<part>
    let mut it = t.split(':');
    match (it.next(), it.next(), it.next(), it.next()) {
        (Some("track"), Some(id), Some(part), None) => {
            let known = id == "selected" || id.parse::<u64>().is_ok_and(|id| p.track(TrackId(id)).is_some());
            known && TRACK_TARGET_PARTS.contains(&part)
        }
        _ => false,
    }
}

fn check_lesson(p: &Project, l: &Lesson) -> Result<(), AssistantError> {
    if l.parts.is_empty() || l.parts.iter().any(|part| part.steps.is_empty()) {
        return Err(AssistantError::EmptyLesson);
    }
    for (index, part) in l.parts.iter().enumerate() {
        part.steps.iter().try_for_each(|at| check_point(p, at))?;
        check_bars(part.bars).map_err(|error| AssistantError::InvalidEdit { index, error })?;
    }
    Ok(())
}

fn check_point(p: &Project, at: &PointAt) -> Result<(), AssistantError> {
    if !valid_target(p, &at.target) || at.track.is_some_and(|t| p.track(t).is_none()) {
        return Err(AssistantError::UnknownTarget(at.target.clone()));
    }
    Ok(())
}

/// Parse raw model output (JSON) into a turn.
pub fn parse_turn(json_text: &str) -> Result<AssistantTurn, AssistantError> {
    let mut v: Value = serde_json::from_str(json_text).map_err(|e| AssistantError::Malformed(e.to_string()))?;
    lenient_colors(&mut v);
    number_new_notes(&mut v);
    serde_json::from_value(v).map_err(|e| AssistantError::Malformed(e.to_string()))
}

/// Colours are numbers (a track's palette index, a section's 0xRRGGBB), but models sometimes send
/// a CSS colour ("#3a7bd5") or a name. A `color` that isn't a number becomes 0 rather than failing
/// the whole turn: the colour is cosmetic, and the user can change it in one click.
fn lenient_colors(v: &mut Value) {
    match v {
        Value::Object(map) => {
            for (k, child) in map.iter_mut() {
                if k == "color" && !child.is_number() {
                    *child = json!(0);
                } else {
                    lenient_colors(child);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(lenient_colors),
        _ => {}
    }
}

/// Note ids only need to be unique within a clip, and models often send 0 (or nothing) for every
/// note of a new bassline. In any `notes` list, a note whose id is 0 or missing gets the next id
/// after the largest one in that list, so such a reply is accepted instead of failing as
/// "duplicate note id 0". Non-zero ids are kept as sent.
fn number_new_notes(v: &mut Value) {
    match v {
        Value::Object(map) => {
            for (k, child) in map.iter_mut() {
                if k == "notes"
                    && let Value::Array(notes) = child
                {
                    let id_of = |n: &Value| n.get("id").and_then(Value::as_u64).unwrap_or(0);
                    // Ids past the limit don't count: validation refuses them.
                    let mut next = notes.iter().map(id_of).filter(|&id| id <= crate::midi::MAX_NOTE_ID.into()).max().unwrap_or(0) + 1;
                    for n in notes.iter_mut() {
                        if let Value::Object(note) = n
                            && note.get("id").and_then(Value::as_u64).unwrap_or(0) == 0
                        {
                            note.insert("id".into(), json!(next));
                            next += 1;
                        }
                    }
                } else {
                    number_new_notes(child);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(number_new_notes),
        _ => {}
    }
}

/// Validate a turn for `mode` against the document without changing it.
pub fn plan(doc: &Document, mode: Mode, turn: &AssistantTurn) -> Result<Plan, AssistantError> {
    let mut highlights = Vec::new();
    let mut lesson = None;
    let mut explanations = Vec::new();
    let mut edits = Vec::new();
    let mut app = Vec::new();
    let mut offer_to_show = false;
    for (index, action) in turn.actions.iter().enumerate() {
        match action {
            AssistantAction::App { action } if mode == Mode::Teach && !action.allowed_in_point() => {
                return Err(AssistantError::EditInTeachMode { index });
            }
            // Checked after the dry run, as highlights are.
            AssistantAction::App { action } => app.push((index, action.clone())),
            AssistantAction::OfferToShow => offer_to_show = mode == Mode::Assist,
            // Checked after the dry run: a turn may point at a track it creates.
            AssistantAction::Highlight(at) => highlights.push(at.clone()),
            AssistantAction::Lesson(l) => lesson = (mode == Mode::Teach).then(|| l.clone()),
            AssistantAction::Explain { text } => explanations.push(text.clone()),
            AssistantAction::Edit { .. }
            | AssistantAction::SetTrackVolumeDb { .. }
            | AssistantAction::AddBuiltinDevice { .. }
            | AssistantAction::LoadSample { .. }
                if mode == Mode::Teach =>
            {
                return Err(AssistantError::EditInTeachMode { index });
            }
            AssistantAction::AddBuiltinDevice { track, device, index: at, params } => {
                edits
                    .push((index, add_builtin(*track, device, *at, params).map_err(|error| AssistantError::InvalidEdit { index, error })?));
            }
            AssistantAction::LoadSample { device, slot, asset } => {
                let name = doc
                    .project()
                    .asset(*asset)
                    .and_then(|a| std::path::Path::new(&a.absolute_path).file_stem().map(|s| s.to_string_lossy().into_owned()))
                    .unwrap_or_else(|| format!("Sample {}", asset.0));
                let sample = crate::device::DeviceSample { slot: *slot, asset: *asset, name, slices: Vec::new() };
                edits.push((index, Command::SetDeviceSample { device: *device, slot: *slot, sample: Some(sample) }));
            }
            AssistantAction::Edit { command } => edits.push((index, command.clone())),
            AssistantAction::SetTrackVolumeDb { track, db } => {
                edits.push((index, Command::SetTrackGain { track: *track, gain: db_to_gain(*db) }));
            }
        }
    }

    // Dry run on a scratch copy: assigns ids, validates every step in
    // sequence (later edits may depend on earlier ones) and builds summaries.
    let mut scratch = doc.project().clone();
    let mut summary = Vec::new();
    let mut commands = Vec::new();
    for (index, mut cmd) in edits {
        assign_ids(&mut cmd, &mut scratch);
        let before = scratch.clone();
        cmd.clone().apply(&mut scratch).map_err(|error| AssistantError::InvalidEdit { index, error })?;
        summary.push(describe(&cmd, &before, &scratch));
        commands.push(cmd);
    }
    for at in &highlights {
        check_point(&scratch, at)?;
    }
    if let Some(l) = &lesson {
        check_lesson(&scratch, l)?;
    }
    for (index, action) in &app {
        action.check(&scratch).map_err(|error| AssistantError::InvalidEdit { index: *index, error })?;
    }
    let batch = (!commands.is_empty()).then(|| Command::Batch { label: "Assistant Edit".into(), commands });
    let app = app.into_iter().map(|(_, action)| action).collect();
    Ok(Plan { batch, highlights, lesson, explanations, summary, app, offer_to_show })
}

/// The edit behind [`AssistantAction::AddBuiltinDevice`].
fn add_builtin(
    track: TrackId,
    id: &str,
    index: Option<usize>,
    params: &std::collections::BTreeMap<String, f32>,
) -> Result<Command, EditError> {
    let def = crate::builtin::find(id)
        .ok_or_else(|| EditError::InvalidValue { field: "device", reason: format!("no built-in device {id:?}") })?;
    let mut device = def.instantiate();
    for (k, v) in params {
        let p = def
            .param(k)
            .ok_or_else(|| EditError::InvalidValue { field: "params", reason: format!("{} has no parameter {k:?}", def.name) })?;
        device.params.insert(k.clone(), p.snap(v.clamp(p.min.min(p.max), p.max.max(p.min))));
    }
    Ok(match def.kind {
        crate::device::PluginKind::Instrument => Command::SetInstrumentPlugin { track, device: Some(device) },
        crate::device::PluginKind::Effect => Command::AddDevice { track, index, device },
    })
}

/// A device as the model sees it: its id, what it is, on or off, and its parameter values.
fn device_json(d: &crate::device::Device) -> Value {
    match crate::builtin::def_of(d) {
        Some(def) => json!({
            "id": d.id.0,
            "builtin": def.id,
            "name": d.label.clone().unwrap_or_else(|| def.name.to_string()),
            "enabled": d.enabled,
            "preset": d.preset,
            "chain": d.chain.map(|c| c.0),
            // Only what differs from the defaults (the catalogue has every parameter and its default).
            "params": def
                .params
                .iter()
                .filter(|p| (def.value(d, p) - p.default).abs() > f32::EPSILON)
                .map(|p| (p.id.to_string(), json!(def.value(d, p))))
                .collect::<serde_json::Map<_, _>>(),
            "samples": d.samples.iter().map(|s| json!({"slot": s.slot, "asset": s.asset.0, "name": s.name})).collect::<Vec<_>>(),
        }),
        None => json!({"id": d.id.0, "plugin": d.plugin.name, "format": d.plugin.format, "enabled": d.enabled}),
    }
}

/// The built-in devices the model may add: id, name, kind, category and each parameter as
/// `[id, min, max, default, unit]`.
pub fn builtin_catalog() -> Value {
    crate::builtin::all()
        .iter()
        .map(|d| {
            json!({
                "id": d.id,
                "name": d.name,
                "kind": d.kind,
                "category": d.category,
                "params": d.params.iter().map(|p| json!([p.id, p.min, p.max, p.default, p.unit])).collect::<Vec<_>>(),
            })
        })
        .collect()
}

/// Execute a validated plan as a single undo step.
pub fn commit(doc: &mut Document, plan: &Plan) -> Result<(), EditError> {
    match &plan.batch {
        Some(batch) => doc.execute(batch.clone(), Origin::Assistant),
        None => Ok(()),
    }
}

/// Compact description of the project for the model's context window.
pub fn describe_state(p: &Project) -> Value {
    json!({
        "tempo_bpm": p.transport.bpm,
        "time_signature": format!("{}/{}", p.transport.time_signature.numerator, p.transport.time_signature.denominator),
        "ppq": PPQ,
        "ticks_per_bar": p.ticks_per_bar(),
        "key": p.transport.key,
        "loop": {"enabled": p.transport.loop_enabled, "start_ticks": p.transport.loop_start, "end_ticks": p.transport.loop_end},
        // Sections follow each other from bar 1.
        "sections": p.sections.iter().enumerate().map(|(i, s)| json!({
            "id": s.id.0,
            "name": s.name,
            "start_bar": 1.0 + p.section_start(i) as f64 / p.ticks_per_bar() as f64,
            "bars": s.length as f64 / p.ticks_per_bar() as f64,
        })).collect::<Vec<_>>(),
        "note_format": "midi_clips[].notes entries are [id, pitch, start_ticks, length_ticks, velocity]",
        "master": {
            "id": p.master.id.0,
            "volume_db": round1(gain_to_db(p.master.gain)),
            "pan": p.master.pan,
            "mute": p.master.mute,
            "devices": p.master.devices.iter().map(device_json).collect::<Vec<_>>(),
        },
        "assets": p.assets.iter().map(|a| json!({
            "id": a.id.0,
            "name": std::path::Path::new(&a.absolute_path).file_stem().map(|s| s.to_string_lossy().into_owned()),
            "seconds": (a.frames as f64 / a.sample_rate * 100.0).round() / 100.0,
            "frames": a.frames,
        })).collect::<Vec<_>>(),
        "tracks": p.tracks.iter().enumerate().map(|(i, t)| json!({
            "id": t.id.0,
            "number": i + 1,
            "name": t.name,
            "kind": t.kind,
            "color": t.color.0,
            "volume_db": round1(gain_to_db(t.gain)),
            "pan": t.pan,
            "mute": t.mute,
            "solo": t.solo,
            "output": t.output.map(|o| o.0),
            "sends": t.sends.iter().map(|s| json!({"target": s.target.0, "level": s.level})).collect::<Vec<_>>(),
            "instrument": t.instrument_plugin.as_ref().map(device_json),
            "devices": t.devices.iter().map(device_json).collect::<Vec<_>>(),
            "automation": t.automation.iter().map(|l| json!({"target": l.target, "enabled": l.enabled, "points": l.points.len()})).collect::<Vec<_>>(),
            "clips": t.clips.iter().map(|c| json!({
                "id": c.id.0,
                "name": c.name,
                "start_bar": 1.0 + c.start as f64 / p.ticks_per_bar() as f64,
                "length_seconds": p.asset(c.asset).map(|a| c.source_length as f64 / a.sample_rate),
            })).collect::<Vec<_>>(),
            "synth": (t.kind == TrackKind::Instrument).then(|| serde_json::to_value(&t.synth).unwrap_or(Value::Null)),
            "midi_clips": t.midi_clips.iter().map(|c| json!({
                "id": c.id.0,
                "name": c.name,
                "start_bar": 1.0 + c.start as f64 / p.ticks_per_bar() as f64,
                "start_ticks": c.start,
                "length_ticks": c.length,
                "notes": c.notes.iter().map(|n| json!([n.id, n.pitch, n.start, n.length, n.velocity])).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

fn round1(v: f32) -> Value {
    if v.is_finite() { json!((v * 10.0).round() / 10.0) } else { json!("-inf") }
}

/// The edit commands the model is told about: an example of each, and what to know about it. The
/// examples are real commands on a project with an audio track (1), an instrument track (2), a
/// return (4), an audio file (5), an audio clip (6), a MIDI clip (7), a compressor (8) and a section (9);
/// `tests/assistant.rs` runs every one, so what is documented here is what is accepted.
const EDIT_EXAMPLES: &[(&str, &str)] = &[
    (
        r#"{"op":"add_track","index":0,"track":{"id":0,"kind":"audio","name":"Drums","color":5,"gain":1,"pan":0,"mute":false,"solo":false,"clips":[]}}"#,
        "id 0 = new; index may be left out (last); kind audio|instrument; color is an integer 0..12: 0 sky, 1 periwinkle, 2 violet, \
         3 purple, 4 pink, 5 orange, 6 teal, 7 coral, 8 amber, 9 lime, 10 green, 11 mint, 12 aqua",
    ),
    (r#"{"op":"remove_track","track":1}"#, ""),
    (r#"{"op":"rename_track","track":1,"name":"Vocals"}"#, ""),
    (r#"{"op":"set_track_gain","track":1,"gain":0.5}"#, "linear 0..3.98"),
    (r#"{"op":"set_track_pan","track":1,"pan":-0.25}"#, "-1..1"),
    (r#"{"op":"set_track_mute","track":1,"mute":true}"#, ""),
    (r#"{"op":"set_track_solo","track":1,"solo":true}"#, ""),
    (r#"{"op":"set_master_gain","gain":0.8}"#, "linear 0..3.98"),
    (r#"{"op":"set_tempo","bpm":128}"#, "20..999"),
    (r#"{"op":"set_time_signature","numerator":3,"denominator":4}"#, ""),
    (r#"{"op":"set_loop","enabled":true,"start":0,"end":15360}"#, ""),
    (r#"{"op":"set_project_key","key":{"root":9,"minor":true}}"#, "root 0 = C .. 11 = B; key null = none"),
    (
        r#"{"op":"insert_section","index":1,"section":{"id":0,"name":"Chorus","color":3831765,"length":30720}}"#,
        "sections follow each other from bar 1, so a section starts where the one before it ends; index null = last; color is \
         red*65536 + green*256 + blue; they only name parts of the song: clips stay where they are",
    ),
    (r#"{"op":"rename_section","section":9,"name":"Verse"}"#, ""),
    (r#"{"op":"set_section_length","section":9,"length":15360}"#, ""),
    (r#"{"op":"move_section","section":9,"index":0}"#, ""),
    (r#"{"op":"remove_section","section":9}"#, ""),
    (r#"{"op":"set_clip_enabled","clip":7,"enabled":false}"#, "audio or MIDI clip; a disabled clip is silent"),
    (r#"{"op":"split_clip","clip":7,"at":1920,"new_id":0}"#, "audio or MIDI clip; at is a timeline position inside it"),
    (
        r#"{"op":"add_clip","track":1,"clip":{"id":0,"asset":5,"name":"Take","start":0,"source_offset":0,"source_length":48000,"gain":1}}"#,
        "audio track; asset is an assets[].id; source_offset and source_length are frames of that file",
    ),
    (r#"{"op":"move_clip","clip":6,"track":1,"start":3840}"#, "audio clips"),
    (r#"{"op":"trim_clip","clip":6,"start":0,"source_offset":0,"source_length":24000}"#, "audio clips; frames as in add_clip"),
    (r#"{"op":"set_clip_gain","clip":6,"gain":0.5}"#, "audio clips; linear 0..3.98"),
    (r#"{"op":"set_clip_fades","clip":6,"fades":{"in":480,"out":960}}"#, "audio clips; ticks from each end"),
    (r#"{"op":"remove_clip","clip":6}"#, "audio clips"),
    (
        r#"{"op":"add_midi_clip","track":2,"clip":{"id":0,"name":"Bass","start":0,"length":3840,"notes":[{"id":0,"pitch":36,"start":0,"length":480,"velocity":100}]}}"#,
        "instrument track; notes as in set_midi_notes",
    ),
    (r#"{"op":"move_midi_clip","clip":7,"track":2,"start":3840}"#, ""),
    (r#"{"op":"resize_midi_clip","clip":7,"start":0,"length":7680}"#, ""),
    (r#"{"op":"remove_midi_clip","clip":7}"#, ""),
    (
        r#"{"op":"set_midi_notes","clip":7,"notes":[{"id":0,"pitch":60,"start":0,"length":480,"velocity":100}]}"#,
        "replaces all notes; id 0 = new note; pitch 0..127 (60 = C4); start is relative to the clip; velocity 1..127",
    ),
    (
        r#"{"op":"set_device_param","device":8,"param":"threshold","value":-18}"#,
        "device ids are in tracks[].devices and instrument; value in the param's unit",
    ),
    (r#"{"op":"set_device_params","device":8,"params":{"threshold":-18,"ratio":4}}"#, "several at once; may also name a \"preset\""),
    (r#"{"op":"set_device_enabled","device":8,"enabled":false}"#, ""),
    (r#"{"op":"move_device","device":8,"track":2,"index":0}"#, ""),
    (r#"{"op":"remove_device","device":8}"#, ""),
    (
        r#"{"op":"set_synth_params","track":2,"params":{"osc":[{"wave":"saw","shape":0,"octave":0,"semitones":0,"fine_cents":-5,"level":0.6},{"wave":"square","shape":0,"octave":0,"semitones":0,"fine_cents":5,"level":0.5}],"cross_fm":0,"sub_level":0,"noise_level":0,"filter":{"mode":"low_pass","cutoff_hz":2093,"resonance":0.1,"key_track":1,"env_amount":0},"amp_env":{"attack":0.005,"decay":0.2,"sustain":0.6,"release":0.25},"filter_env":{"attack":0.005,"decay":0.3,"sustain":0,"release":0.3},"lfo":{"wave":"sine","rate_hz":5,"to_pitch_cents":0,"to_cutoff_oct":0,"to_amp":0},"voice":{"polyphony":16,"glide":0,"unison":1,"unison_detune_cents":12},"output":1,"preset":"Init"}}"#,
        "only heard on a track whose instrument is null (else use set_device_params on its instrument); send the track's whole synth object \
         with your changes",
    ),
    (r#"{"op":"set_sends","track":1,"sends":[{"target":4,"level":0.5}]}"#, "replaces all; target is a return track; level 0..1"),
    (r#"{"op":"set_track_output","track":1,"output":4}"#, "a return or group track, or null for the master"),
    (
        r#"{"op":"set_automation_lane","track":1,"target":{"kind":"volume"},"lane":{"target":{"kind":"volume"},"enabled":true,"points":[{"time":0,"value":-60,"curve":0},{"time":3840,"value":0,"curve":0}]}}"#,
        "replaces the lane; both targets must be the same; volume is in dB -60..6; track null = the master (volume only)",
    ),
    (
        r#"{"op":"set_automation_lane","track":1,"target":{"kind":"builtin","device":8,"device_type":"compressor","param":"threshold"},"lane":{"target":{"kind":"builtin","device":8,"device_type":"compressor","param":"threshold"},"enabled":true,"points":[{"time":0,"value":-18,"curve":0}]}}"#,
        "a built-in device's parameter, in its unit; device_type is the device's builtin id",
    ),
    (r#"{"op":"set_automation_lane","track":1,"target":{"kind":"pan"},"lane":null}"#, "lane null deletes it; pan is -1..1"),
];

/// What the model is told about [`AppAction`]: an example of each and what to know about it, on the
/// project of [`EDIT_EXAMPLES`].
const APP_EXAMPLES: &[(&str, &str)] = &[
    (r#"{"do":"play","bar":17}"#, "from a bar (a section's start_bar, say); without bar from the playhead"),
    (r#"{"do":"stop"}"#, "stops playback or recording"),
    (r#"{"do":"record","track":1,"bar":9}"#, "without track, the tracks that are armed or selected; it goes on until it is stopped"),
    (r#"{"do":"save"}"#, "only when the user asks for it"),
    (
        r#"{"do":"export","format":"mp3","section":9}"#,
        "opens the export window with these picked, and the user presses Export; format wav|mp3; instead of section, \"bars\":[first,last]; \
         neither = the whole song",
    ),
    (r#"{"do":"set_mode","mode":"point"}"#, "assist|point, when the user asks to switch"),
];

/// "`intro`", then one example a line, each followed by its note.
fn examples_help(intro: &str, examples: &[(&str, &str)]) -> String {
    let mut s = String::from(intro);
    for (example, note) in examples {
        s.push('\n');
        s.push_str(example);
        if !note.is_empty() {
            s.push_str(" - ");
            s.push_str(note);
        }
    }
    s
}

/// JSON Schema for one assistant turn, given to the model as its tool/output schema.
pub fn tool_schema() -> Value {
    let mut schema = project_tool_schema();
    if let Some(kinds) = schema.pointer_mut("/properties/actions/items/oneOf").and_then(Value::as_array_mut) {
        kinds.push(json!({"type": "object", "required": ["type", "action"], "properties": {
            "type": {"const": "app"},
            "action": {"type": "object", "required": ["do"], "description": examples_help(
                "Something done to the app, after the turn's edits. One of these; the ids and values are examples.", APP_EXAMPLES)}
        }}));
        kinds.push(json!({"type": "object", "required": ["type", "title", "parts"], "description":
            "Point mode, for something with several parts (a beat with a bass line): instead of highlights, a lesson of 2 to 6 parts, \
             starting with the tempo and the key if they matter. Each part is walked through, then plays in a loop over its bars.",
            "properties": {
                "type": {"const": "lesson"}, "title": {"type": "string"},
                "parts": {"type": "array", "items": {"type": "object", "required": ["title", "steps"], "properties": {
                    "title": {"type": "string"},
                    "steps": {"type": "array", "items": {"type": "object", "required": ["target", "note"], "properties": point_schema(None)}},
                    "bars": {"type": "array", "items": {"type": "integer", "minimum": 1}, "description": "[first, last]"}}}}}}));
        kinds.push(json!({"type": "object", "required": ["type"], "description":
            "Add this when your `explain` answers a how-to question by walking through Device's controls: the chat then offers to show it.",
            "properties": {"type": {"const": "offer_to_show"}}}));
    }
    schema
}

/// The fields of a [`PointAt`], with the action's `type` where it is one.
fn point_schema(kind: Option<&str>) -> Value {
    let mut fields = json!({
        "target": {"type": "string", "description":
            "One of UI_TARGETS or track:<id>:<header|mute|solo|arm|pan|volume|lane>; track:selected:... is the track selected by then",
            "examples": UI_TARGETS},
        "note": {"type": "string", "description": "What to do with this control, one short sentence"},
        "track": {"type": "integer", "minimum": 1, "description": "For inspector and device controls: the track that has to be selected first"},
    });
    if let Some(kind) = kind {
        fields["type"] = json!({"const": kind});
    }
    fields
}

/// [`tool_schema`] without what acts on the app itself: for other apps that control Device.
pub fn project_tool_schema() -> Value {
    let id = json!({"type": "integer", "minimum": 1});
    json!({
        "type": "object",
        "required": ["actions"],
        "properties": { "actions": { "type": "array", "items": { "oneOf": [
            {"type": "object", "required": ["type", "command"], "properties": {
                "type": {"const": "edit"},
                "command": {"type": "object", "required": ["op"], "description": examples_help(
                    "Edit command, one of these ops. The ids and values are examples: use ids from the project state. Positions and lengths are ticks (960 per quarter note).",
                    EDIT_EXAMPLES)}
            }},
            {"type": "object", "required": ["type", "track", "db"], "properties": {
                "type": {"const": "set_track_volume_db"}, "track": id, "db": {"type": "number", "maximum": 12}}},
            {"type": "object", "required": ["type", "track", "device"], "description":
                "Add a built-in device (builtin_devices[].id): effects go into the track's chain at index (end when absent); \
                 instruments (synth, sampler, drum rack...) replace an instrument track's instrument. params: {param_id: value}.",
             "properties": {
                "type": {"const": "add_builtin_device"}, "track": id, "device": {"type": "string"},
                "index": {"type": "integer", "minimum": 0}, "params": {"type": "object", "additionalProperties": {"type": "number"}}}},
            {"type": "object", "required": ["type", "device", "slot", "asset"], "description":
                "Load a project audio file (assets[].id) into a sample slot: the Sampler's slot 0, or a Drum Rack pad (slot = pad).",
             "properties": {"type": {"const": "load_sample"}, "device": id, "slot": {"type": "integer", "minimum": 0}, "asset": id}},
            {"type": "object", "required": ["type", "target", "note"], "properties": point_schema(Some("highlight"))},
            {"type": "object", "required": ["type", "text"], "properties": {
                "type": {"const": "explain"}, "text": {"type": "string"}}}
        ]}}}
    })
}

fn track_name(p: &Project, id: TrackId) -> String {
    p.track(id).map(|t| t.name.clone()).unwrap_or_else(|| format!("track {}", id.0))
}

/// Plain-language sentence for an applied command.
fn describe(cmd: &Command, before: &Project, after: &Project) -> String {
    match cmd {
        Command::AddTrack { track, .. } | Command::RestoreTrack { track, .. } => format!(
            "Added {} track, {}.",
            match track.kind {
                TrackKind::Audio => "an audio",
                TrackKind::Instrument => "an instrument",
                TrackKind::Return => "a return",
                TrackKind::Group => "a group",
                TrackKind::Master => "a master",
            },
            track.name
        ),
        Command::RemoveTrack { track } => format!("Deleted {}.", track_name(before, *track)),
        Command::RenameTrack { track, name } | Command::RestoreTrackName { track, name } => {
            format!("Renamed {} to {}.", track_name(before, *track), name)
        }
        Command::SetTrackGain { track, gain } => format!("Set {} volume to {:.1} dB.", track_name(after, *track), gain_to_db(*gain)),
        Command::SetTrackPan { track, pan } => {
            let side = if pan.abs() < 0.005 {
                "centre".to_string()
            } else {
                format!("{:.0}% {}", pan.abs() * 100.0, if *pan < 0.0 { "left" } else { "right" })
            };
            format!("Panned {} {}.", track_name(after, *track), side)
        }
        Command::SetTrackTrim { track, trim_db } => format!("Set {} trim to {trim_db:+.1} dB.", track_name(after, *track)),
        Command::SetTrackWidth { track, width } => format!("Set {} width to {:.0}%.", track_name(after, *track), width * 100.0),
        Command::SetTrackMono { track, mono } => {
            format!("Turned mono {} on {}.", if *mono { "on" } else { "off" }, track_name(after, *track))
        }
        Command::MoveTrack { track, index } => format!("Moved {} to position {}.", track_name(after, *track), index + 1),
        Command::SetTrackColor { track, .. } => format!("Changed the colour of {}.", track_name(after, *track)),
        Command::SetTrackMute { track, mute } => format!("{} {}.", if *mute { "Muted" } else { "Unmuted" }, track_name(after, *track)),
        Command::SetTrackSolo { track, solo } => format!("{} {}.", if *solo { "Soloed" } else { "Unsoloed" }, track_name(after, *track)),
        Command::SetMasterGain { gain } => format!("Set master volume to {:.1} dB.", gain_to_db(*gain)),
        Command::SetMasterMute { mute } => format!("{} the master.", if *mute { "Muted" } else { "Unmuted" }),
        Command::SetTempo { bpm, .. } => format!("Changed tempo to {bpm} BPM."),
        Command::SetChords { chords } => match chords.as_slice() {
            [] => "Cleared the chord track.".into(),
            c => format!("Set the chord track: {}.", c.iter().map(|c| c.chord.symbol()).collect::<Vec<_>>().join(", ")),
        },
        Command::SetTimeSignature { numerator, denominator } => format!("Changed time signature to {numerator}/{denominator}."),
        Command::MoveClip { clip, track, start } => format!(
            "Moved {} to bar {:.2} on {}.",
            before.clip(*clip).map(|c| c.name.as_str()).unwrap_or("clip"),
            1.0 + *start as f64 / after.ticks_per_bar() as f64,
            track_name(after, *track)
        ),
        Command::AddDevice { track, device, .. } => format!("Added {} to {}.", device_name(device), track_name(after, *track)),
        Command::SetInstrumentPlugin { track, device: Some(device) } => {
            format!("Set the instrument of {} to {}.", track_name(after, *track), device_name(device))
        }
        Command::SetDeviceParam { device, param, value } => {
            let d = after.device(*device);
            let name = d.map_or_else(|| "a device".to_string(), device_name);
            let label = d.and_then(crate::builtin::def_of).and_then(|def| def.param(param)).map_or(param.as_str(), |p| p.name);
            format!("Set {name} {label} to {value}.")
        }
        Command::SetDeviceSample { sample: Some(s), .. } => format!("Loaded {} into a sample slot.", s.name),
        Command::SetSends { track, .. } => format!("Changed the sends of {}.", track_name(after, *track)),
        Command::SetAutomationLane { track: Some(track), lane: Some(_), .. } => {
            format!("Wrote automation on {}.", track_name(after, *track))
        }
        other => format!("{}.", other.label()),
    }
}

fn device_name(d: &crate::device::Device) -> String {
    d.label.clone().unwrap_or_else(|| crate::builtin::def_of(d).map_or_else(|| d.plugin.name.clone(), |def| def.name.to_string()))
}
