//! Derivation of the immutable session description sent to the audio engine.
//!
//! Pure data (no FFI) so it is testable without the engine. The engine crate
//! converts it into the C ABI structs (`se_session_desc`). All positions are
//! converted from musical time to frames at the engine sample rate here, through
//! the project's tempo map (crate::tempo), so the real-time thread never converts
//! positions. It only gets the map itself ([SessionSnapshot::tempo]) for the
//! metronome and the tempo and song position devices and plugins see.

use crate::automation::AutomationTarget;
use crate::builtin::follow;
use crate::comp::CopyKey;
use crate::device::Device;
use crate::model::{AssetId, Clip, Project};
use crate::tempo::TempoMap;
use crate::warp::{Transient, WarpMode, engine_mode};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct ClipSnapshot {
    pub clip_id: u64,
    pub engine_asset: u64,
    pub timeline_start: i64,
    pub source_offset: i64,
    pub length: i64,
    pub gain: f32,
    /// Warp on: how the clip follows the tempo (`se_clip_warp_desc`).
    pub warp: Option<WarpSnapshot>,
    /// Looping: (loop start, loop end) in content frames from the clip start
    /// (`se_clip_loop_desc`); `length` is then the looped length.
    pub clip_loop: Option<(i64, i64)>,
    /// (fade-in, fade-out) in timeline frames from the clip's start and back from its end
    /// (`se_clip_fade_desc`); (0, 0) plays without fades.
    pub fades: (i64, i64),
    /// The curve of the fade-in and of the fade-out (`se_clip_fade_curve_desc`).
    pub fade_curves: (f32, f32),
}

/// A warped clip in engine frames.
#[derive(Debug, Clone, PartialEq)]
pub struct WarpSnapshot {
    /// `SE_WARP_*`.
    pub mode: u8,
    /// (timeline frame, source frame), strictly increasing, at least two.
    pub points: Vec<(i64, f64)>,
    /// Slices (source frame, percussive) for Drums and Auto, sorted.
    pub slices: Vec<(f64, bool)>,
    /// Semitones for the stretch modes.
    pub transpose: f32,
}

/// A note as absolute engine frames: [start, end) with the clip boundary
/// already applied (notes crossing the clip end are cut; notes starting at
/// or after it are dropped).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoteSnapshot {
    pub start: i64,
    pub end: i64,
    pub pitch: u8,
    pub velocity: u8,
}

/// A controller of a MIDI clip reaching a value at an absolute engine frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ControllerSnapshot {
    pub frame: i64,
    pub controller: crate::controllers::Controller,
    pub value: u16,
}

/// An enabled automation lane with points converted to engine frames.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneSnapshot {
    pub target: crate::automation::AutomationTarget,
    /// (frame, plain value, curve), sorted by frame.
    pub points: Vec<(i64, f32, f32)>,
}

fn lanes<'a>(map: &TempoMap, lanes: impl IntoIterator<Item = &'a crate::automation::AutomationLane>, rate: f64) -> Vec<LaneSnapshot> {
    lanes
        .into_iter()
        .filter(|l| l.enabled && !l.points.is_empty())
        .map(|l| LaneSnapshot {
            target: l.target.clone(),
            points: l.points.iter().map(|q| (map.ticks_to_frames(q.time, rate), q.value, q.curve)).collect(),
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackSnapshot {
    pub track_id: u64,
    pub gain: f32,
    pub pan: f32,
    /// Channel strip (spec 005): linear trim, width (1 = unchanged) and mono fold.
    pub trim: f32,
    pub width: f32,
    pub mono: bool,
    pub mute: bool,
    pub solo: bool,
    pub clips: Vec<ClipSnapshot>,
    /// True for instrument tracks (render `notes` through the built-in instrument).
    pub instrument: bool,
    /// All playable notes of the track's MIDI clips, sorted by start frame.
    pub notes: Vec<NoteSnapshot>,
    /// The controller points of those clips, by controller, then frame (one value per frame).
    pub controllers: Vec<ControllerSnapshot>,
    /// Enabled, non-empty automation lanes.
    pub automation: Vec<LaneSnapshot>,
    /// Recording/monitoring state (audio tracks: their input; instrument tracks: MIDI input).
    pub arm: bool,
    pub monitor: bool,
    pub input: Option<crate::model::InputSource>,
    /// Audio tracks: an extra output of another track's instrument plugin, as (source track id,
    /// 1-based output) (spec 033).
    pub plugin_input: Option<(u64, u16)>,
    /// Insert effects in processing order.
    pub devices: Vec<crate::device::Device>,
    /// Instrument plugin (replaces the built-in synth when present).
    pub instrument_plugin: Option<crate::device::Device>,
    /// Built-in instrument parameters (instrument tracks only).
    pub synth: Option<crate::instrument::SynthParams>,
    /// A return track: its source is what other tracks send to it (spec 002).
    pub is_return: bool,
    /// The master's inserts, pan and trim (spec 041): its source is everything that plays on the
    /// master. Last in the list, and only there when they do something; the master's volume
    /// stays in [SessionSnapshot::master_gain].
    pub is_master: bool,
    /// Where the track plays into: a return track's id, or the master (None).
    pub output: Option<u64>,
    /// Sends into return tracks.
    pub sends: Vec<SendSnapshot>,
}

/// One send of a track into a return track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SendSnapshot {
    pub target: u64,
    /// Linear gain.
    pub gain: f32,
    pub pre_fader: bool,
}

/// One segment of the tempo map in engine frames (`se_tempo_segment`; the formula is in
/// crate::tempo and engine/README.md › Tempo).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TempoSegment {
    /// Exact (unrounded) timeline frame where the segment starts.
    pub start_frame: f64,
    /// Quarter notes from bar 1 there.
    pub start_quarter: f64,
    pub start_bpm: f64,
    /// Equal to `start_bpm` for a hold; a ramp reaches it at the next segment's start.
    pub end_bpm: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionSnapshot {
    pub tracks: Vec<TrackSnapshot>,
    pub master_gain: f32,
    /// Master volume automation (enabled, non-empty lanes).
    pub master_automation: Vec<LaneSnapshot>,
    /// Engine assets of the audio files built-in devices play
    /// (`Device::samples`); samples whose asset isn't loaded are left out.
    pub device_assets: HashMap<AssetId, u64>,
    /// The tempo map (spec 015); empty when the song has one tempo.
    pub tempo: Vec<TempoSegment>,
    /// Quarter notes per metronome beat (4 / the time signature's denominator); the engine clicks
    /// on the tempo map's beats with it when `tempo` is not empty.
    pub click_quarters: f64,
}

/// The engine's segments of a tempo map at `rate`.
pub fn tempo_segments(map: &TempoMap, rate: f64) -> Vec<TempoSegment> {
    map.segments()
        .iter()
        .map(|g| TempoSegment {
            start_frame: g.seconds * rate,
            start_quarter: g.tick as f64 / crate::PPQ as f64,
            start_bpm: g.start_bpm,
            end_bpm: g.end_bpm,
        })
        .collect()
}

/// Build a snapshot. `engine_assets` maps model assets to loaded engine
/// assets; clips whose asset isn't loaded (missing media, still importing)
/// are skipped and reported in the second return value.
pub fn build(project: &Project, engine_rate: f64, engine_assets: &HashMap<AssetId, u64>) -> (SessionSnapshot, Vec<u64>) {
    build_with_transients(project, engine_rate, engine_assets, &HashMap::new())
}

/// [`build`] with the detected transients of each asset (asset frames), which
/// warped clips in Drums and Auto mode slice at. Without them Drums plays the
/// clip as one slice and Auto stretches.
pub fn build_with_transients(
    project: &Project,
    engine_rate: f64,
    engine_assets: &HashMap<AssetId, u64>,
    transients: &HashMap<AssetId, Vec<Transient>>,
) -> (SessionSnapshot, Vec<u64>) {
    build_full(project, engine_rate, engine_assets, &HashMap::new(), transients)
}

/// [`build_with_transients`] with the engine's copies of assets that reversed and comped clips
/// play (`se_asset_reverse`, `se_asset_comp`). Such a clip is skipped while its copy is missing.
pub fn build_full(
    project: &Project,
    engine_rate: f64,
    engine_assets: &HashMap<AssetId, u64>,
    copies: &HashMap<CopyKey, u64>,
    transients: &HashMap<AssetId, Vec<Transient>>,
) -> (SessionSnapshot, Vec<u64>) {
    let mut skipped = Vec::new();
    let map = project.tempo_map();
    // Notes are the bulk of a snapshot: with one tempo they use the same arithmetic as before
    // tempo maps existed (bit for bit), chosen once here so the per-note loop has no branch.
    let bpm = project.transport.bpm;
    let one_tempo = |t: crate::model::Ticks| crate::tempo::nearest(t as f64 / crate::PPQ as f64 * 60.0 / bpm * engine_rate);
    let on_map = |t: crate::model::Ticks| map.ticks_to_frames(t, engine_rate);
    let tracks = project
        .tracks
        .iter()
        .chain(has_master_bus(&project.master).then_some(&project.master))
        .map(|t| TrackSnapshot {
            track_id: if t.is_master() { MASTER_BUS } else { t.id.0 },
            gain: if t.is_master() { crate::render_plan::CENTRE_UNITY_GAIN } else { t.gain },
            pan: t.pan,
            trim: t.trim_gain(),
            width: t.width,
            mono: t.mono,
            mute: t.mute && !t.is_master(),
            solo: t.solo,
            clips: t
                .clips
                .iter()
                .filter(|c| !c.disabled)
                .filter_map(|c| {
                    let (Some(&ea), Some(asset)) = (engine_assets.get(&c.asset), project.asset(c.asset)) else {
                        skipped.push(c.id.0);
                        return None;
                    };
                    let ratio = engine_rate / asset.sample_rate;
                    let ea = match c.copy_key().map(|k| copies.get(&k)) {
                        None => ea,
                        Some(Some(&copy)) => copy,
                        Some(None) => {
                            skipped.push(c.id.0);
                            return None;
                        }
                    };
                    let varispeed = !c.warp.enabled && c.warp.pitch_cents() != 0;
                    let start = map.ticks_to_frames(c.start, engine_rate);
                    let frames_at = |t| map.ticks_to_frames(c.start + t, engine_rate) - start;
                    let cs = ClipSnapshot {
                        clip_id: c.id.0,
                        engine_asset: ea,
                        timeline_start: start,
                        source_offset: (c.source_offset as f64 * ratio).round() as i64,
                        length: if c.warp.enabled || varispeed {
                            frames_at(project.content_length_ticks_in(&map, c))
                        } else {
                            (c.source_length as f64 * ratio).round() as i64
                        },
                        gain: c.gain,
                        warp: if varispeed {
                            Some(varispeed_snapshot(project, &map, c, ratio, engine_rate))
                        } else {
                            c.warp.enabled.then(|| {
                                warp_snapshot(
                                    project,
                                    &map,
                                    c,
                                    asset.sample_rate,
                                    engine_rate,
                                    &c.comp_transients(transients.get(&c.asset).map_or(&[][..], |v| v)),
                                )
                            })
                        },
                        clip_loop: None,
                        fades: Default::default(),
                        fade_curves: Default::default(),
                    };
                    let frames = asset.frames as f64 * ratio;
                    let mut cs =
                        if c.warp.reverse { mirror(cs, frames - (c.source_offset + c.source_length) as f64 * ratio, frames) } else { cs };
                    // With tempo changes a reversed warped clip mirrors in beats, not frames.
                    if c.warp.reverse
                        && c.warp.enabled
                        && !map.is_constant()
                        && let Some(w) = &mut cs.warp
                    {
                        w.points = project.reversed_warp_map_in(&map, c, engine_rate, frames);
                    }
                    cs.length = cs.length.max(0);
                    if let Some(l) = c.clip_loop.filter(|l| l.on) {
                        let (ls, le) = (frames_at(l.start).max(0), frames_at(l.end).min(cs.length));
                        cs.length = frames_at(l.length).max(0);
                        cs.clip_loop = (le > ls).then_some((ls, le));
                    }
                    // Fades follow the clip on the timeline (a reversed clip keeps its fades where they are).
                    // Clips without fades (nearly all of them) skip the length lookup.
                    if !c.fades.is_default() {
                        let len_ticks = project.clip_length_ticks(c);
                        let f = c.fades.clamped(len_ticks);
                        let fade_in = frames_at(f.fade_in).clamp(0, cs.length);
                        let fade_out = (frames_at(len_ticks) - frames_at(len_ticks - f.fade_out)).clamp(0, cs.length - fade_in);
                        cs.fades = (fade_in, fade_out);
                        cs.fade_curves = (f.in_curve, f.out_curve);
                    }
                    Some(cs)
                })
                .collect(),
            instrument: t.kind == crate::model::TrackKind::Instrument,
            synth: (t.kind == crate::model::TrackKind::Instrument).then(|| t.synth.clone()),
            // A chain head's switch bypasses its members too.
            devices: t
                .devices
                .iter()
                .enumerate()
                .map(|(i, d)| Device {
                    enabled: crate::modulation::effectively_enabled(&t.devices, i),
                    ..crate::builtin::engine_device(d, project.transport.key)
                })
                .collect(),
            instrument_plugin: if t.kind == crate::model::TrackKind::Instrument { t.instrument_plugin.clone() } else { None },
            automation: {
                let mut v =
                    lanes(&map, t.automation.iter().filter(|l| !t.is_master() || l.target != AutomationTarget::Volume), engine_rate);
                for d in t.devices.iter().filter(|d| d.plugin.id == follow::ID) {
                    v.extend(follow::lanes(project, t, d).map(|(target, points)| LaneSnapshot {
                        target,
                        points: points.iter().map(|&(at, value)| (map.ticks_to_frames(at, engine_rate), value, 0.0)).collect(),
                    }));
                }
                v
            },
            arm: t.arm,
            monitor: t.monitor,
            input: t.input,
            plugin_input: t.plugin_input.filter(|_| t.kind == crate::model::TrackKind::Audio).map(|p| (p.track.0, p.output)),
            is_return: t.is_bus(),
            is_master: t.is_master(),
            output: t.output.map(|o| o.0),
            sends: t.sends.iter().map(|s| SendSnapshot { target: s.target.0, gain: s.level, pre_fader: s.pre_fader }).collect(),
            controllers: track_controllers(&t.midi_clips, |t| map.ticks_to_frames(t, engine_rate)),
            notes: if map.is_constant() { track_notes(&t.midi_clips, one_tempo) } else { track_notes(&t.midi_clips, on_map) },
        })
        .collect();
    // A muted master is silent: no gain, and no volume lane to bring it back.
    let m = &project.master;
    let volume = m.automation.iter().filter(|l| l.target == AutomationTarget::Volume);
    let master_automation = if m.mute { Vec::new() } else { lanes(&map, volume, engine_rate) };
    let master_gain = if m.mute { 0.0 } else { m.gain };
    let device_assets = project
        .with_master()
        .flat_map(crate::Track::all_devices)
        .flat_map(|d| d.samples.iter())
        .filter_map(|s| Some((s.asset, *engine_assets.get(&s.asset)?)))
        .collect();
    let tempo = tempo_segments(&map, engine_rate);
    let click_quarters = 4.0 / project.transport.time_signature.denominator.max(1) as f64;
    (SessionSnapshot { tracks, master_gain, master_automation, device_assets, tempo, click_quarters }, skipped)
}

/// Engine track id of the master's inserts (0 is the master itself there).
pub const MASTER_BUS: u64 = u64::MAX;

/// Whether the master has more to do than its volume.
pub fn has_master_bus(m: &crate::Track) -> bool {
    !m.devices.is_empty() || m.pan != 0.0 || m.trim_db != 0.0 || m.automation.iter().any(|l| l.target != AutomationTarget::Volume)
}

/// A track's playing notes in engine frames (`frames` converts ticks), sorted by start and pitch.
fn track_notes(clips: &[crate::midi::MidiClip], frames: impl Fn(crate::model::Ticks) -> i64) -> Vec<NoteSnapshot> {
    let mut v = Vec::new();
    for c in clips.iter().filter(|c| !c.disabled) {
        if c.pattern.is_none() && c.clip_loop.is_none_or(|l| !l.on) {
            let notes = c.swung_notes();
            v.reserve(notes.len());
            for n in notes.iter().filter(|n| !n.muted) {
                if n.start < c.length {
                    let len = n.length.min(c.length - n.start);
                    let s = c.start + n.start;
                    let start = frames(s);
                    let end = frames(s + len);
                    if end > start {
                        v.push(NoteSnapshot { start, end, pitch: n.pitch, velocity: n.velocity });
                    }
                }
            }
        } else {
            let notes = c.playing_notes();
            v.reserve(notes.len());
            for n in notes {
                let s = c.start + n.start;
                let start = frames(s);
                let end = frames(s + n.length);
                if end > start {
                    v.push(NoteSnapshot { start, end, pitch: n.pitch, velocity: n.velocity });
                }
            }
        }
    }
    v.sort_by_key(|n| (n.start, n.pitch));
    v
}

/// A track's controller points in engine frames. Where one clip ends as the next starts, the next
/// clip's value wins over the first one's return to rest.
fn track_controllers(clips: &[crate::midi::MidiClip], frames: impl Fn(crate::model::Ticks) -> i64) -> Vec<ControllerSnapshot> {
    let mut out: Vec<ControllerSnapshot> = Vec::new();
    if clips.iter().all(|c| c.controllers.is_empty()) {
        return out;
    }
    for controller in crate::controllers::Controller::ALL {
        let from = out.len();
        for c in clips.iter().filter(|c| !c.disabled) {
            out.extend(c.playing_points(controller).iter().map(|q| ControllerSnapshot {
                frame: frames(c.start + q.at),
                controller,
                value: q.value,
            }));
        }
        out[from..].sort_by_key(|q| q.frame);
    }
    out.dedup_by(|b, a| {
        let same = a.controller == b.controller && a.frame == b.frame;
        if same {
            a.value = b.value;
        }
        same
    });
    out
}

/// A clip playing the engine's reversed copy (`frames` long, engine rate) of
/// its asset: the source window and the warp map mirrored, so timeline frame
/// start + length - t plays what the forward clip plays at t, back to front.
/// `start` is the window's first frame in the copy.
fn mirror(mut cs: ClipSnapshot, start: f64, frames: f64) -> ClipSnapshot {
    cs.source_offset = start.round() as i64;
    let ends = 2 * cs.timeline_start + cs.length;
    if let Some(w) = &mut cs.warp {
        w.points = w.points.iter().rev().map(|&(t, s)| (ends - t, frames - s)).collect();
        // Slice i of the copy holds forward slice i - 1 backwards, so it takes that slice's flag.
        if let Some(&(_, last)) = w.slices.last() {
            let fwd = std::mem::take(&mut w.slices);
            w.slices = std::iter::once((start, last)).chain((1..fwd.len()).rev().map(|i| (frames - fwd[i].0, fwd[i - 1].1))).collect();
        }
    }
    cs
}

fn warp_snapshot(project: &Project, map: &TempoMap, c: &Clip, asset_rate: f64, engine_rate: f64, detected: &[Transient]) -> WarpSnapshot {
    let mut mode = c.warp.mode;
    let mut slices = Vec::new();
    if matches!(mode, WarpMode::Drums | WarpMode::Auto) {
        let ratio = engine_rate / asset_rate;
        let all = c.warp.transients(detected, asset_rate);
        let start = c.source_offset;
        let end = c.source_offset + c.source_length;
        // The clip start is a slice boundary, in the passage it falls in.
        let head = all.iter().rev().find(|t| t.source <= start).is_none_or(|t| t.percussive);
        slices.push((start as f64 * ratio, head));
        slices.extend(all.iter().filter(|t| t.source > start && t.source < end).map(|t| (t.source as f64 * ratio, t.percussive)));
        if mode == WarpMode::Auto && all.is_empty() {
            mode = WarpMode::Melody;
            slices.clear();
        }
    }
    WarpSnapshot {
        mode: engine_mode(mode),
        points: project.warp_map_in(map, c, engine_rate),
        slices,
        transpose: c.warp.stretch_transpose(),
    }
}

/// An unwarped, transposed clip: Re-pitch along a straight map from its start
/// to its end, so the source plays 2^(st/12) times as fast.
fn varispeed_snapshot(project: &Project, map: &TempoMap, c: &Clip, ratio: f64, engine_rate: f64) -> WarpSnapshot {
    let start = map.ticks_to_frames(c.start, engine_rate);
    let end = map.ticks_to_frames(c.start + project.content_length_ticks_in(map, c), engine_rate).max(start + 1);
    let source = c.source_offset as f64 * ratio;
    let points = vec![(start, source), (end, source + c.source_length as f64 * ratio)];
    WarpSnapshot { mode: engine_mode(WarpMode::Repitch), points, slices: Vec::new(), transpose: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Asset, AssetId, AudioLoop, Clip, ClipFades, ClipId, Project};
    use crate::warp::ClipWarp;

    #[test]
    fn negative_or_zero_loop_length_with_fades_does_not_panic() {
        let mut p = Project::default();
        p.assets.push(Asset {
            id: AssetId(100),
            relative_path: None,
            absolute_path: "a.wav".into(),
            sample_rate: 48_000.0,
            channels: 1,
            frames: 48_000,
        });
        p.tracks[0].clips.push(Clip {
            id: ClipId(101),
            asset: AssetId(100),
            name: "bad".into(),
            start: 0,
            source_offset: 0,
            source_length: 48_000,
            gain: 1.0,
            warp: ClipWarp::default(),
            disabled: false,
            clip_loop: Some(AudioLoop { on: true, start: 0, end: 1920, length: -100 }),
            fades: ClipFades { fade_in: 480, fade_out: 480, ..Default::default() },
            takes: Vec::new(),
            comp: Vec::new(),
        });
        let assets = HashMap::from([(AssetId(100), 1u64)]);
        let (snap, skipped) = build(&p, 48_000.0, &assets);
        assert!(skipped.is_empty());
        assert_eq!(snap.tracks[0].clips[0].length, 0);
        assert_eq!(snap.tracks[0].clips[0].fades, (0, 0));
    }
}
