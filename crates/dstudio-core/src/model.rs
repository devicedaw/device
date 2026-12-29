//! Authoritative project model. Lives on the application thread only; the
//! audio engine receives derived, immutable snapshots (see `snapshot`).

use crate::automation::{AutomationLane, AutomationTarget};
use crate::device::{Device, DeviceId};
use crate::instrument::SynthParams;
use crate::midi::MidiClip;
use crate::warp::ClipWarp;
use serde::{Deserialize, Serialize};

/// Pulses per quarter note for musical positions.
pub const PPQ: i64 = 960;

/// Musical position/duration in ticks (PPQ = 960).
pub type Ticks = i64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TrackId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClipId(pub u64);

impl TrackId {
    /// The master ([Project::master]). Commands and lookups that take a track id take it too;
    /// tracks never have it (0 asks [crate::Command::AddTrack] for a new id).
    pub const MASTER: TrackId = TrackId(0);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AssetId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SectionId(pub u64);

/// A named, coloured arrangement range. Sections tile the
/// timeline from bar 1 in list order: a section starts where the previous one ends.
/// Labels only: editing sections never moves clips.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub id: SectionId,
    pub name: String,
    /// 0xRRGGBB (the section palette, before display tinting).
    pub color: u32,
    pub length: Ticks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackKind {
    Audio,
    Instrument,
    /// A return track: no clips or input; it plays what other tracks send to it
    /// ([Track::sends], [Track::output]). Return tracks come after every other track.
    Return,
    /// A group (folder) track: no clips or input; it plays the tracks whose [Track::output] is
    /// the group, through its own inserts, volume and pan, into the master. Its tracks follow it
    /// in the track list. Groups sit among the ordinary tracks and don't nest.
    Group,
    /// The master ([Project::master]), never a track in the list: it plays the whole mix through
    /// its inserts, trim, pan and volume. No clips, input, sends or solo.
    Master,
}

/// One send of a track into a return track (spec 002).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TrackSend {
    /// The return track it feeds.
    pub target: TrackId,
    /// Linear gain, 0 ..= [TrackSend::MAX_LEVEL]. 1.0 = 0 dB.
    pub level: f32,
    /// Tap the track after its insert chain, before volume and pan (else after them).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pre_fader: bool,
}

impl TrackSend {
    /// +6 dB.
    pub const MAX_LEVEL: f32 = 1.995_262_3;

    /// A new send: 0 dB, post-fader.
    pub fn new(target: TrackId) -> Self {
        TrackSend { target, level: 1.0, pre_fader: false }
    }
}

/// Track colour: an index into the
/// UI palette; the model stores an index so palettes can be re-themed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ColorIndex(pub u8);

impl ColorIndex {
    /// Colour of a new project's first track: teal (palette index 6). The default project's
    /// second track is orange (5); later tracks take the next unused colour after the last
    /// track's (coral, amber, ...).
    pub const FIRST: ColorIndex = ColorIndex(6);
    /// The default project's second (instrument) track: orange.
    pub const SECOND: ColorIndex = ColorIndex(5);
    /// The master's: white, never a track's.
    pub const MASTER: ColorIndex = ColorIndex(u8::MAX);
}

/// Which device input feeds a track (the "In" selector: "None",
/// "Input 1 (Mono)", ...). Channels are 0-based device input channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputSource {
    /// First (left or mono) device input channel, 0-based.
    pub channel: u16,
    /// Use `channel` and `channel + 1` as a stereo pair.
    pub stereo: bool,
}

/// An extra output of another track's instrument plugin, played by an audio track (spec 033).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginInput {
    /// The instrument track whose plugin it comes from.
    pub track: TrackId,
    /// The plugin's extra output, from 1 (the bus after the main one) to
    /// [PluginInput::MAX_OUTPUT].
    pub output: u16,
}

impl PluginInput {
    /// The most extra outputs the engine gives a plugin.
    pub const MAX_OUTPUT: u16 = 31;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: TrackId,
    pub kind: TrackKind,
    pub name: String,
    pub color: ColorIndex,
    /// Linear gain. 1.0 = 0 dB.
    pub gain: f32,
    /// -1.0 (left) .. +1.0 (right).
    pub pan: f32,
    /// Channel-strip trim in dB ([Track::TRIM_RANGE_DB]), applied after the inserts and before
    /// pre-fader sends and the fader (spec 005).
    #[serde(default, rename = "trim", skip_serializing_if = "is_zero")]
    pub trim_db: f32,
    /// Stereo width ([Track::WIDTH_RANGE]): 0 = mono, 1 = unchanged, 2 = side doubled.
    #[serde(default = "unit_width", skip_serializing_if = "is_unit_width")]
    pub width: f32,
    /// Fold the track to mono (overrides the width).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mono: bool,
    pub mute: bool,
    pub solo: bool,
    /// Armed for recording ("R").
    #[serde(default)]
    pub arm: bool,
    /// Input monitoring on ("I"): the track's input is heard
    /// through its chain while armed or monitoring.
    #[serde(default)]
    pub monitor: bool,
    /// Input routing; None = "None".
    #[serde(default)]
    pub input: Option<InputSource>,
    /// Audio tracks: play an extra output of another track's instrument plugin (spec 033).
    /// A track takes either this or a device [Track::input].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_input: Option<PluginInput>,
    pub clips: Vec<Clip>,
    /// MIDI clips (instrument tracks only). Defaulted so schema-v1 files
    /// without the field still load.
    #[serde(default)]
    pub midi_clips: Vec<MidiClip>,
    /// Built-in instrument settings (used by instrument tracks; defaulted for
    /// older files and harmlessly present on audio tracks).
    #[serde(default)]
    pub synth: SynthParams,
    /// Insert effects, processed in order after the track's source.
    #[serde(default)]
    pub devices: Vec<Device>,
    /// Instrument plugin replacing the built-in synth (instrument tracks).
    #[serde(default)]
    pub instrument_plugin: Option<Device>,
    /// Automation lanes (at most one per target).
    #[serde(default)]
    pub automation: Vec<AutomationLane>,
    /// Row height as a multiple of the default 88 px row ([Track::HEIGHT_RANGE]).
    #[serde(default = "unit_height", skip_serializing_if = "is_unit_height")]
    pub height: f32,
    /// The row is folded to one line, whatever its height.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub slim: bool,
    /// Sends into return tracks, at most one per return (none on return tracks).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sends: Vec<TrackSend>,
    /// Where the track's output goes: a return track, or the master (None). Return tracks
    /// always go to the master.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<TrackId>,
}

fn unit_height() -> f32 {
    1.0
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

fn unit_width() -> f32 {
    1.0
}

fn is_unit_width(w: &f32) -> bool {
    *w == 1.0
}

fn is_unit_height(h: &f32) -> bool {
    *h == 1.0
}

/// Where a device sits on its track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceSlot {
    Insert(usize),
    Instrument,
}

/// An audio clip referencing a media asset.
///
/// Timeline placement is musical (`start`, ticks) so clips follow tempo
/// changes; the played source region is in source frames at the asset's
/// native sample rate. With warp on, the region follows the project tempo
/// (see [`crate::warp`]); with warp off it plays 1:1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: ClipId,
    pub asset: AssetId,
    pub name: String,
    pub start: Ticks,
    pub source_offset: u64,
    pub source_length: u64,
    pub gain: f32,
    #[serde(default, skip_serializing_if = "ClipWarp::is_default")]
    pub warp: ClipWarp,
    /// Disabled clips stay on the timeline but make no sound (the Disable menu entry).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
    /// Clip looping (the editor's Loop switch). Clips saved before it existed load without it.
    #[serde(default, rename = "loop", skip_serializing_if = "Option::is_none")]
    pub clip_loop: Option<AudioLoop>,
    /// Fade-in and fade-out (the handles at the clip's top corners). Clips saved before
    /// fades existed load without them.
    #[serde(default, skip_serializing_if = "ClipFades::is_default")]
    pub fades: ClipFades,
    /// Takes from a looped recording: each loop pass is one take of the same recorded file.
    /// Each entry is that take's start in the asset, in frames, relative to `source_offset`,
    /// so the take that plays is the one at 0 and trims and splits keep the others in step.
    /// Empty for clips that are not a looped take.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub takes: Vec<i64>,
    /// Where the clip plays another of its takes instead ([`crate::comp`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comp: Vec<crate::comp::CompPart>,
}

/// The gain at `t` (0..1) along a fade from its silent end: an S that starts and ends flat, the
/// flatter the more it bends, or a straight line for curve 0.
/// THIS FORMULA IS THE ENGINE CONTRACT (`se_session_publish_v15`); `gpu/shaders.wgsl` has it too.
pub fn fade_gain(t: f32, curve: f32) -> f32 {
    let (t, c) = (t.clamp(0.0, 1.0), curve.clamp(-1.0, 1.0));
    let power = 1.0 + 1.7 * c.abs();
    let (rise, rest) = (t.powf(power), (2.0 + c) / (2.0 - c) * (1.0 - t).powf(power));
    rise / (rise + rest)
}

/// The curve of the fade whose gain halfway along is `middle`, as near as a curve gets there
/// (0.25 to 0.75).
pub fn fade_curve_through(middle: f32) -> f32 {
    (2.0 - 4.0 * middle).clamp(-1.0, 1.0)
}

/// An audio clip's fades: lengths on the timeline, in ticks, from the clip's start (fade-in)
/// and back from its end (fade-out). The gain rises from silence to the clip's gain over the
/// fade-in and falls back to silence over the fade-out, each along its curve. Lengths beyond the
/// clip are kept and clamped where they are used ([ClipFades::clamped]), so trimming a clip
/// shorter and back again keeps its fades.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ClipFades {
    #[serde(default, rename = "in")]
    pub fade_in: Ticks,
    #[serde(default, rename = "out")]
    pub fade_out: Ticks,
    /// The curve of each fade, from silence to full ([fade_gain]): 0 is a straight line, above 0
    /// stays quiet for longer, below 0 is loud sooner.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub in_curve: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub out_curve: f32,
}

impl ClipFades {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The fades of a clip `len` ticks long: each within the clip, the fade-out shortened
    /// so the two don't overlap.
    pub fn clamped(self, len: Ticks) -> Self {
        let len = len.max(0);
        let fade_in = self.fade_in.clamp(0, len);
        Self { fade_in, fade_out: self.fade_out.clamp(0, len - fade_in), ..self }
    }

    /// The fades of a piece cut out of the clip: only the pieces at its start and its end have one.
    pub fn of_piece(self, first: bool, last: bool) -> Self {
        let none = Self::default();
        let (head, tail) = (if first { self } else { none }, if last { self } else { none });
        Self { fade_in: head.fade_in, in_curve: head.in_curve, fade_out: tail.fade_out, out_curve: tail.out_curve }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.fade_in < 0 || self.fade_out < 0 {
            Err(format!("fades {} / {} must not be negative", self.fade_in, self.fade_out))
        } else if ![self.in_curve, self.out_curve].iter().all(|c| (-1.0..=1.0).contains(c)) {
            Err(format!("fade curves {} / {} must be within -1..=1", self.in_curve, self.out_curve))
        } else {
            Ok(())
        }
    }
}

impl Clip {
    /// The clip's own take (the entry at 0), if the clip has takes; its comp may play others.
    pub fn current_take(&self) -> Option<usize> {
        self.takes.iter().position(|&d| d == 0)
    }

    /// The takes with take `take` playing: (new source offset, new takes), or why not.
    pub fn with_take(&self, take: usize, asset_frames: u64) -> Result<(u64, Vec<i64>), String> {
        let &d = self.takes.get(take).ok_or_else(|| format!("clip {} has no take {}", self.id.0, take + 1))?;
        let offset = self.source_offset as i64 + d;
        if offset < 0 || offset as u64 + self.source_length > asset_frames {
            return Err(format!("take {} is outside the recording", take + 1));
        }
        Ok((offset as u64, self.takes.iter().map(|&x| x - d).collect()))
    }
}

/// An audio clip's loop, like a MIDI clip's: the range of the clip's content that repeats,
/// in ticks from the clip start, where content is what the clip plays without the loop. The
/// clip plays from its start to the loop end, then repeats the range until it ends. The range
/// (and the looped length) is kept while looping is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioLoop {
    pub on: bool,
    pub start: Ticks,
    pub end: Ticks,
    /// The clip's length on the timeline while it loops.
    pub length: Ticks,
}

impl AudioLoop {
    pub fn validate(&self) -> Result<(), String> {
        if self.start < 0 || self.end - self.start < crate::midi::ClipLoop::MIN_LEN || self.length <= 0 {
            Err(format!(
                "loop {}..{} (length {}) is shorter than {} ticks or before the clip",
                self.start,
                self.end,
                self.length,
                crate::midi::ClipLoop::MIN_LEN
            ))
        } else {
            Ok(())
        }
    }
}

/// External media reference. Media is never copied into the project unless
/// the user chooses "collect"; paths are stored both relative to the project
/// directory (portable) and absolute (fallback).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    pub id: AssetId,
    pub relative_path: Option<String>,
    pub absolute_path: String,
    pub sample_rate: f64,
    pub channels: u32,
    pub frames: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TimeSignature {
    pub numerator: u8,
    pub denominator: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transport {
    /// The song tempo; with tempo changes, the tempo at bar 1 (the first point's).
    pub bpm: f64,
    /// Tempo changes (spec 015), sorted by time; empty = one tempo for the whole song. A project
    /// with changes is saved as schema 2 (persist), so builds before them refuse it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tempo: Vec<crate::tempo::TempoPoint>,
    pub time_signature: TimeSignature,
    pub loop_enabled: bool,
    pub loop_start: Ticks,
    pub loop_end: Ticks,
    /// Project key (None = not set, shown as "—"). Devices whose Key
    /// Follow is on use it (builtin::engine_device).
    #[serde(default)]
    pub key: Option<ProjectKey>,
}

/// A project key: tonic pitch class and mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectKey {
    /// Pitch class of the tonic, 0 = C .. 11 = B.
    pub root: u8,
    pub minor: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    pub transport: Transport,
    /// The master: a track of its own beside [Project::tracks], with volume, pan, trim, mute,
    /// inserts and their automation. Saved under `master_*` keys, volume and mute where they
    /// were before the master had inserts.
    #[serde(flatten, with = "master_file")]
    pub master: Track,
    pub tracks: Vec<Track>,
    pub assets: Vec<Asset>,
    /// Monotonic id allocator shared by tracks, clips and assets.
    pub next_id: u64,
    /// Bottom panel height (window points) per panel kind ("devices", "clip", "mixer") after the
    /// user dragged the splitter; absent kinds use the default height. Not an undo step.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub bottom_panel_heights: std::collections::BTreeMap<String, f32>,
    /// Arrangement sections in timeline order (see [Section]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<Section>,
    /// The chord track, sorted by time, none overlapping (see [crate::chord]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chords: Vec<crate::chord::ChordEvent>,
}

/// How [Project::master] is saved.
mod master_file {
    use super::*;
    use serde::{Deserializer, Serializer};

    #[derive(Serialize)]
    struct Out<'a> {
        master_gain: f32,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        master_mute: bool,
        #[serde(skip_serializing_if = "is_zero")]
        master_pan: f32,
        #[serde(skip_serializing_if = "is_zero")]
        master_trim_db: f32,
        #[serde(skip_serializing_if = "<[Device]>::is_empty")]
        master_devices: &'a [Device],
        master_automation: &'a [AutomationLane],
    }

    #[derive(Deserialize)]
    struct In {
        master_gain: f32,
        #[serde(default)]
        master_mute: bool,
        #[serde(default)]
        master_pan: f32,
        #[serde(default)]
        master_trim_db: f32,
        #[serde(default)]
        master_devices: Vec<Device>,
        #[serde(default)]
        master_automation: Vec<AutomationLane>,
    }

    pub fn serialize<S: Serializer>(m: &Track, s: S) -> Result<S::Ok, S::Error> {
        Out {
            master_gain: m.gain,
            master_mute: m.mute,
            master_pan: m.pan,
            master_trim_db: m.trim_db,
            master_devices: &m.devices,
            master_automation: &m.automation,
        }
        .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Track, D::Error> {
        let f = In::deserialize(d)?;
        Ok(Track {
            gain: f.master_gain,
            mute: f.master_mute,
            pan: f.master_pan,
            trim_db: f.master_trim_db,
            devices: f.master_devices,
            automation: f.master_automation,
            ..Track::master()
        })
    }
}

impl Default for Project {
    /// The default project: one Audio and one Instrument
    /// track, 120 BPM, 4/4, loop region bars 1–9.
    fn default() -> Self {
        let mut p = Project {
            name: "Untitled".into(),
            transport: Transport {
                bpm: 120.0,
                tempo: Vec::new(),
                time_signature: TimeSignature { numerator: 4, denominator: 4 },
                loop_enabled: false,
                loop_start: 0,
                loop_end: 8 * 4 * PPQ,
                key: None,
            },
            master: Track::master(),
            tracks: Vec::new(),
            assets: Vec::new(),
            next_id: 1,
            bottom_panel_heights: Default::default(),
            sections: Vec::new(),
            chords: Vec::new(),
        };
        let a = p.alloc_id();
        p.tracks.push(Track::new(TrackId(a), TrackKind::Audio, "Audio", ColorIndex::FIRST));
        let b = p.alloc_id();
        p.tracks.push(Track::new(TrackId(b), TrackKind::Instrument, "Instrument", ColorIndex::SECOND));
        crate::builtin::synth_v2::upgrade_project(&mut p);
        p
    }
}

impl Track {
    /// A master with nothing on it.
    pub fn master() -> Self {
        Track::new(TrackId::MASTER, TrackKind::Master, "Master", ColorIndex::MASTER)
    }

    pub fn new(id: TrackId, kind: TrackKind, name: &str, color: ColorIndex) -> Self {
        Track {
            id,
            kind,
            name: name.into(),
            color,
            gain: 1.0,
            pan: 0.0,
            trim_db: 0.0,
            width: 1.0,
            mono: false,
            mute: false,
            solo: false,
            arm: false,
            monitor: false,
            input: None,
            plugin_input: None,
            clips: Vec::new(),
            midi_clips: Vec::new(),
            synth: SynthParams::default(),
            devices: Vec::new(),
            instrument_plugin: None,
            automation: Vec::new(),
            height: 1.0,
            slim: false,
            sends: Vec::new(),
            output: None,
        }
    }

    /// Row height scale limits (the per-track height scale).
    pub const HEIGHT_RANGE: (f32, f32) = (0.2, 6.0);

    /// Channel-strip trim limits in dB.
    pub const TRIM_RANGE_DB: (f32, f32) = (-24.0, 24.0);

    /// Stereo width limits (1 = unchanged).
    pub const WIDTH_RANGE: (f32, f32) = (0.0, 2.0);

    /// Linear trim gain.
    pub fn trim_gain(&self) -> f32 {
        10f32.powf(self.trim_db / 20.0)
    }

    /// True when trim, width and mono leave the signal unchanged.
    pub fn strip_is_neutral(&self) -> bool {
        self.trim_db == 0.0 && self.width == 1.0 && !self.mono
    }

    pub fn is_return(&self) -> bool {
        self.kind == TrackKind::Return
    }

    pub fn is_group(&self) -> bool {
        self.kind == TrackKind::Group
    }

    pub fn is_master(&self) -> bool {
        self.kind == TrackKind::Master
    }

    /// Every device on the track: its inserts, then its instrument plugin.
    pub fn all_devices(&self) -> impl Iterator<Item = &Device> {
        self.devices.iter().chain(self.instrument_plugin.as_ref())
    }

    pub fn all_devices_mut(&mut self) -> impl Iterator<Item = &mut Device> {
        self.devices.iter_mut().chain(self.instrument_plugin.as_mut())
    }

    /// Return and group tracks: a bus of what other tracks play into it, with no source of its own.
    pub fn is_bus(&self) -> bool {
        matches!(self.kind, TrackKind::Return | TrackKind::Group)
    }
}

/// Most return and group tracks a project can have (the engine's SE_MAX_RETURNS).
pub const MAX_RETURNS: usize = 64;

/// The letter of the return track at `index` among the returns: A, B, ... Z, then from A again.
pub fn return_letter(index: usize) -> char {
    (b'A' + (index % 26) as u8) as char
}

impl Project {
    pub fn empty(name: &str) -> Self {
        let mut p = Project { name: name.into(), ..Default::default() };
        p.tracks.clear();
        p
    }

    /// Copies of the tracks `ids` ([Self::track_copy]) and of everything inside those that are
    /// groups, which play into each other as the originals do. Each group is followed by its
    /// contents in order.
    pub fn track_copies(&self, ids: &[TrackId], with_clips: bool) -> Vec<Track> {
        let mut next = self.next_id;
        let from: Vec<TrackId> = ids.iter().flat_map(|&id| std::iter::once(id).chain(self.group_contents(id).map(|t| t.id))).collect();
        let mut copies: Vec<Track> = from.iter().filter_map(|&t| self.copy_with_ids(t, with_clips, &mut next)).collect();
        let to: std::collections::HashMap<TrackId, TrackId> = from.into_iter().zip(copies.iter().map(|t| t.id)).collect();
        for t in &mut copies {
            for other in t.output.iter_mut().chain(t.plugin_input.as_mut().map(|i| &mut i.track)) {
                *other = *to.get(other).unwrap_or(other);
            }
        }
        copies
    }

    /// A copy of track `id` for Duplicate track: the same name, colour, mix settings, devices,
    /// automation and sends, with fresh ids for the track, its devices and (with `with_clips`)
    /// its clips, so the copy can be added next to the original with `Command::AddTrack`. The
    /// copy is not armed or soloed, and links, chains and automation lanes that name one of the
    /// original's devices name the copy's device instead. None when there is no such track.
    pub fn track_copy(&self, id: TrackId, with_clips: bool) -> Option<Track> {
        self.copy_with_ids(id, with_clips, &mut { self.next_id })
    }

    /// [Self::track_copy] with the ids from `next` on, which is left after the last one used.
    fn copy_with_ids(&self, id: TrackId, with_clips: bool, next: &mut u64) -> Option<Track> {
        let src = self.track(id)?;
        let mut fresh = || {
            *next += 1;
            *next - 1
        };
        let mut t = src.clone();
        t.id = TrackId(fresh());
        t.arm = false;
        t.solo = false;
        if with_clips {
            for c in &mut t.clips {
                c.id = ClipId(fresh());
            }
            for c in &mut t.midi_clips {
                c.id = ClipId(fresh());
            }
        } else {
            t.clips.clear();
            t.midi_clips.clear();
        }
        let mut map = std::collections::HashMap::new();
        for d in t.devices.iter_mut().chain(t.instrument_plugin.as_mut()) {
            let new = DeviceId(fresh());
            map.insert(d.id, new);
            d.id = new;
        }
        let remap = |d: &mut DeviceId| {
            if let Some(n) = map.get(d) {
                *d = *n;
            }
        };
        for d in t.devices.iter_mut().chain(t.instrument_plugin.as_mut()) {
            if let Some(c) = d.chain.as_mut() {
                remap(c);
            }
            for l in &mut d.links {
                remap(&mut l.target);
            }
        }
        for lane in &mut t.automation {
            match &mut lane.target {
                AutomationTarget::Plugin { device, .. }
                | AutomationTarget::Builtin { device, .. }
                | AutomationTarget::DeviceOn { device, .. } => remap(device),
                _ => {}
            }
        }
        Some(t)
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// The track `id`, or the master ([TrackId::MASTER]).
    pub fn track(&self, id: TrackId) -> Option<&Track> {
        if id == TrackId::MASTER { Some(&self.master) } else { self.tracks.iter().find(|t| t.id == id) }
    }

    pub fn track_mut(&mut self, id: TrackId) -> Option<&mut Track> {
        if id == TrackId::MASTER { Some(&mut self.master) } else { self.tracks.iter_mut().find(|t| t.id == id) }
    }

    /// The tracks, then the master.
    pub fn with_master(&self) -> impl Iterator<Item = &Track> {
        self.tracks.iter().chain(std::iter::once(&self.master))
    }

    pub fn with_master_mut(&mut self) -> impl Iterator<Item = &mut Track> {
        self.tracks.iter_mut().chain(std::iter::once(&mut self.master))
    }

    pub fn section_index(&self, id: SectionId) -> Option<usize> {
        self.sections.iter().position(|s| s.id == id)
    }

    /// Start of section `i` (the sum of the lengths before it).
    pub fn section_start(&self, i: usize) -> Ticks {
        self.sections[..i.min(self.sections.len())].iter().map(|s| s.length).sum()
    }

    /// Number of ordinary (audio and instrument) tracks; the return tracks follow them.
    pub fn ordinary_track_count(&self) -> usize {
        self.tracks.iter().take_while(|t| !t.is_return()).count()
    }

    /// Tracks of group `group`, in order (the tracks and groups that play straight into it).
    pub fn group_members(&self, group: TrackId) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(move |t| t.output == Some(group))
    }

    /// The buses track `t` plays through, from the one it plays into outwards.
    fn path_out(&self, t: &Track) -> impl Iterator<Item = &Track> {
        // The bound only matters for a file whose outputs run in a circle, before it is repaired.
        std::iter::successors(t.output.and_then(|o| self.track(o)), |b| b.output.and_then(|o| self.track(o))).take(MAX_RETURNS)
    }

    /// The groups track `t` is in, from the innermost outwards.
    pub fn groups_around(&self, t: &Track) -> impl Iterator<Item = &Track> {
        self.path_out(t).filter(|b| b.is_group())
    }

    /// Track `t` is inside group `group`, at any depth.
    pub fn in_group(&self, t: &Track, group: TrackId) -> bool {
        self.groups_around(t).any(|g| g.id == group)
    }

    /// Everything inside group `group` at any depth, in order.
    pub fn group_contents(&self, group: TrackId) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(move |t| self.in_group(t, group))
    }

    /// The index after the last track inside group `group` (after its own row while it is empty):
    /// where a track joins it.
    pub fn group_end(&self, group: TrackId) -> usize {
        self.tracks.iter().rposition(|t| t.id == group || self.in_group(t, group)).map_or(0, |i| i + 1)
    }

    /// Tells whether an ordinary track is heard in the mix through its own output, by the engine's
    /// rule for mute and solo (`apply_routing` in engine/src/render_graph.cpp): a soloed ordinary
    /// track silences the ones that are not, a soloed group everything that isn't inside it,
    /// and a muted group or return the tracks that go to it. A soloed return does as a soloed
    /// group when `solo_returns` is set, and is ignored otherwise. What a track sends doesn't count.
    pub fn heard(&self, solo_returns: bool) -> impl Fn(&Track) -> bool {
        // A mute lane replaces the switch, so such a track can play even when it is muted.
        let muted =
            |t: &Track| t.mute && !t.automation.iter().any(|l| l.target == AutomationTarget::Mute && l.enabled && !l.points.is_empty());
        let track_solo = self.tracks.iter().any(|t| t.solo && !t.is_bus());
        let bus_solo = self.tracks.iter().any(|t| t.solo && (t.is_group() || (solo_returns && t.is_return())));
        move |t| {
            !t.is_bus()
                && !muted(t)
                && (!track_solo || t.solo)
                && self.path_out(t).all(|bus| !muted(bus))
                && (!bus_solo || if t.output.is_some() { self.path_out(t).any(|bus| bus.solo) } else { t.solo })
        }
    }

    /// Name for a new group track: "Group", then "Group 2", "Group 3", ..., the first not in use.
    pub fn next_group_name(&self) -> String {
        (1..)
            .map(|n| if n == 1 { "Group".to_string() } else { format!("Group {n}") })
            .find(|n| !self.tracks.iter().any(|t| &t.name == n))
            .unwrap_or_default()
    }

    /// The return tracks, in order.
    pub fn returns(&self) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(|t| t.is_return())
    }

    /// Position of a return track among the returns (its letter, [return_letter]).
    pub fn return_index(&self, id: TrackId) -> Option<usize> {
        self.returns().position(|t| t.id == id)
    }

    /// Track `from` may send into `to` (spec 016): an ordinary or group track into any return
    /// track, a return track into a return after it. Signal always flows down the return list,
    /// so return sends can't form a loop.
    pub fn send_allowed(&self, from: TrackId, to: TrackId) -> bool {
        let (Some(f), Some(t)) = (self.track_index(from), self.track_index(to)) else { return false };
        from != to && self.tracks[t].is_return() && (!self.tracks[f].is_return() || t > f)
    }

    /// The first send from a return into a return before it, as (sender, target). None in a
    /// valid project.
    pub fn return_order_conflict(&self) -> Option<(TrackId, TrackId)> {
        self.upward_return_send(&(0..self.tracks.len()).collect::<Vec<_>>())
    }

    /// The send from a return into an earlier return that moving `track` to `index` (as
    /// `Command::MoveTrack` does) would leave, as (sender, target). None when the move keeps every
    /// return send pointing down the list, or `track` doesn't exist.
    pub fn return_move_conflict(&self, track: TrackId, index: usize) -> Option<(TrackId, TrackId)> {
        let from = self.track_index(track)?;
        let mut order: Vec<usize> = (0..self.tracks.len()).collect();
        let moved = order.remove(from);
        order.insert(index.min(order.len()), moved);
        self.upward_return_send(&order)
    }

    /// With the tracks in `order` (indices into `tracks`): the first return send whose target
    /// isn't after its sender.
    fn upward_return_send(&self, order: &[usize]) -> Option<(TrackId, TrackId)> {
        let pos = |id: TrackId| order.iter().position(|&k| self.tracks[k].id == id);
        order.iter().enumerate().filter(|&(_, &k)| self.tracks[k].is_return()).find_map(|(at, &k)| {
            let r = &self.tracks[k];
            r.sends.iter().find(|s| pos(s.target).is_some_and(|j| j <= at)).map(|s| (r.id, s.target))
        })
    }

    /// Repairs routing a hand-edited or damaged file could hold: return tracks move after the
    /// ordinary tracks (keeping their order) and lose any output, input, arm or monitor, and any
    /// send that isn't into a later return (spec 016).
    /// A return holding clips or an instrument, or beyond the first [MAX_RETURNS], loads as an
    /// ordinary track instead, so nothing in the file is lost. Sends and outputs that don't name a
    /// return track and duplicate sends are dropped, levels are clamped. Valid projects are unchanged.
    pub fn sanitize_routing(&mut self) {
        let (mut ordinary, mut returns): (Vec<Track>, Vec<Track>) =
            std::mem::take(&mut self.tracks).into_iter().partition(|t| !t.is_return());
        // A return can't hold clips or an instrument, and there are at most MAX_RETURNS. Rather than
        // drop content from a damaged file, such returns load as ordinary tracks at the end of the list.
        let mut kept = Vec::new();
        for mut r in returns.drain(..) {
            let has_content = !r.clips.is_empty() || !r.midi_clips.is_empty() || r.instrument_plugin.is_some();
            if has_content || kept.len() == MAX_RETURNS {
                r.kind = if r.midi_clips.is_empty() && r.instrument_plugin.is_none() { TrackKind::Audio } else { TrackKind::Instrument };
                ordinary.push(r);
            } else {
                r.input = None;
                r.arm = false;
                r.monitor = false;
                kept.push(r);
            }
        }
        let returns = kept;
        let return_ids: Vec<TrackId> = returns.iter().map(|t| t.id).collect();
        // Groups: kept while they hold no content and there is room for their bus next to the
        // returns; otherwise they load as ordinary tracks. A group keeps its sends to returns.
        let mut buses = returns.len();
        for t in &mut ordinary {
            if t.is_group() {
                let has_content = !t.clips.is_empty() || !t.midi_clips.is_empty() || t.instrument_plugin.is_some();
                if has_content || buses == MAX_RETURNS {
                    t.kind =
                        if t.midi_clips.is_empty() && t.instrument_plugin.is_none() { TrackKind::Audio } else { TrackKind::Instrument };
                } else {
                    buses += 1;
                    t.input = None;
                    t.arm = false;
                    t.monitor = false;
                }
            }
        }
        let group_ids: Vec<TrackId> = ordinary.iter().filter(|t| t.is_group()).map(|t| t.id).collect();
        for t in &mut ordinary {
            let mut seen = Vec::new();
            t.sends.retain(|s| {
                let ok = return_ids.contains(&s.target) && !seen.contains(&s.target);
                seen.push(s.target);
                ok
            });
            for s in &mut t.sends {
                s.level = if s.level.is_finite() { s.level.clamp(0.0, TrackSend::MAX_LEVEL) } else { 0.0 };
            }
            if t.output.is_some_and(|o| !group_ids.contains(&o) && (t.is_group() || !return_ids.contains(&o))) {
                t.output = None;
            }
        }
        self.tracks = ordinary;
        // Groups that play into each other in a circle: the first of them goes to the master.
        for id in group_ids {
            if self.track(id).is_some_and(|g| self.in_group(g, id)) {
                self.track_mut(id).expect("listed above").output = None;
            }
        }
        for (i, mut r) in returns.into_iter().enumerate() {
            // A return keeps its sends into later returns (one per target); anything else would
            // send up the list or into a track that isn't a return.
            let mut seen = Vec::new();
            r.sends.retain(|s| {
                let ok = return_ids[i + 1..].contains(&s.target) && !seen.contains(&s.target);
                seen.push(s.target);
                ok
            });
            for s in &mut r.sends {
                s.level = if s.level.is_finite() { s.level.clamp(0.0, TrackSend::MAX_LEVEL) } else { 0.0 };
            }
            r.output = None;
            self.tracks.push(r);
        }
    }

    /// Name for a new return track: "Return A", "Return B", ..., the first letter no return is named after.
    pub fn next_return_name(&self) -> String {
        (0..26)
            .map(|i| format!("Return {}", return_letter(i)))
            .find(|n| !self.returns().any(|t| &t.name == n))
            .unwrap_or_else(|| "Return".into())
    }

    /// Place in the track list (None for the master).
    pub fn track_index(&self, id: TrackId) -> Option<usize> {
        self.tracks.iter().position(|t| t.id == id)
    }

    pub fn asset(&self, id: AssetId) -> Option<&Asset> {
        self.assets.iter().find(|a| a.id == id)
    }

    /// Locate a clip: (track index, clip index).
    pub fn find_clip(&self, id: ClipId) -> Option<(usize, usize)> {
        self.tracks.iter().enumerate().find_map(|(ti, t)| t.clips.iter().position(|c| c.id == id).map(|ci| (ti, ci)))
    }

    /// Locate a MIDI clip: (track index, clip index).
    pub fn find_midi_clip(&self, id: ClipId) -> Option<(usize, usize)> {
        self.tracks.iter().enumerate().find_map(|(ti, t)| t.midi_clips.iter().position(|c| c.id == id).map(|ci| (ti, ci)))
    }

    pub fn midi_clip(&self, id: ClipId) -> Option<&MidiClip> {
        self.find_midi_clip(id).map(|(t, c)| &self.tracks[t].midi_clips[c])
    }

    /// Locate a device, on a track or the master.
    pub fn find_device(&self, id: DeviceId) -> Option<(&Track, DeviceSlot)> {
        self.with_master().find_map(|t| {
            if t.instrument_plugin.as_ref().is_some_and(|d| d.id == id) {
                return Some((t, DeviceSlot::Instrument));
            }
            t.devices.iter().position(|d| d.id == id).map(|i| (t, DeviceSlot::Insert(i)))
        })
    }

    pub fn device(&self, id: DeviceId) -> Option<&Device> {
        self.with_master().flat_map(Track::all_devices).find(|d| d.id == id)
    }

    pub fn device_mut(&mut self, id: DeviceId) -> Option<&mut Device> {
        self.with_master_mut().flat_map(Track::all_devices_mut).find(|d| d.id == id)
    }

    /// True if any clip (audio or MIDI) uses this id.
    pub fn clip_id_in_use(&self, id: ClipId) -> bool {
        self.find_clip(id).is_some() || self.find_midi_clip(id).is_some()
    }

    pub fn clip(&self, id: ClipId) -> Option<&Clip> {
        self.find_clip(id).map(|(t, c)| &self.tracks[t].clips[c])
    }

    pub fn ticks_per_bar(&self) -> Ticks {
        let ts = self.transport.time_signature;
        PPQ * 4 * ts.numerator as i64 / ts.denominator as i64
    }

    /// The tempo map: every conversion between musical and real time goes through it.
    pub fn tempo_map(&self) -> crate::tempo::TempoMap {
        crate::tempo::TempoMap::new(self.transport.bpm, &self.transport.tempo)
    }

    /// The song has tempo changes.
    pub fn has_tempo_changes(&self) -> bool {
        !self.transport.tempo.is_empty()
    }

    /// Tempo in BPM at tick `t`.
    pub fn bpm_at(&self, t: Ticks) -> f64 {
        if self.transport.tempo.is_empty() { self.transport.bpm } else { self.tempo_map().bpm_at(t as f64) }
    }

    /// Ticks → seconds from bar 1, through the tempo map.
    pub fn ticks_to_seconds(&self, t: Ticks) -> f64 {
        if self.transport.tempo.is_empty() {
            return t as f64 / PPQ as f64 * 60.0 / self.transport.bpm;
        }
        self.tempo_map().ticks_to_seconds(t)
    }

    pub fn seconds_to_ticks(&self, s: f64) -> Ticks {
        if self.transport.tempo.is_empty() {
            return (s * self.transport.bpm / 60.0 * PPQ as f64).round() as Ticks;
        }
        self.tempo_map().seconds_to_ticks(s)
    }

    /// Ticks → frames at `rate` (rounded to nearest frame).
    pub fn ticks_to_frames(&self, t: Ticks, rate: f64) -> i64 {
        (self.ticks_to_seconds(t) * rate).round() as i64
    }

    pub fn frames_to_ticks(&self, frames: i64, rate: f64) -> Ticks {
        self.seconds_to_ticks(frames as f64 / rate)
    }

    /// Duration of a clip in ticks at the current tempo: warped clips cover
    /// their beats, the others keep their real-time duration.
    pub fn clip_length_ticks(&self, clip: &Clip) -> Ticks {
        match clip.clip_loop {
            Some(l) if l.on => l.length,
            _ => self.content_length_ticks(clip),
        }
    }

    /// What the clip plays without its loop: the source window at the clip's speed. An unwarped
    /// clip plays in real time, so its length in ticks depends on the tempo under it.
    pub fn content_length_ticks(&self, clip: &Clip) -> Ticks {
        self.content_length_ticks_in(&self.tempo_map(), clip)
    }

    /// [Project::content_length_ticks] with a tempo map built once by the caller.
    pub fn content_length_ticks_in(&self, map: &crate::tempo::TempoMap, clip: &Clip) -> Ticks {
        if clip.warp.enabled {
            return crate::warp::beats_to_ticks(self.warped_clip_beats(clip));
        }
        let rate = self.asset(clip.asset).map(|a| a.sample_rate).unwrap_or(48_000.0);
        let seconds = clip.source_length as f64 / rate / clip.warp.varispeed();
        if map.is_constant() {
            return map.seconds_to_ticks(seconds);
        }
        map.seconds_to_ticks(map.ticks_to_seconds(clip.start) + seconds) - clip.start
    }
}

/// Linear gain ↔ decibels helpers used by UI and AI commands.
pub fn db_to_gain(db: f32) -> f32 {
    if db <= -120.0 { 0.0 } else { 10f32.powf(db / 20.0) }
}

pub fn gain_to_db(g: f32) -> f32 {
    if g <= 1e-6 { f32::NEG_INFINITY } else { 20.0 * g.log10() }
}
