//! Project persistence.
//!
//! A project is a directory `Name.dsproj/` (portable, VCS-friendly) holding
//! `project.json`. Media stays where it is and is referenced by both a
//! project-relative and an absolute path. The JSON envelope carries a schema
//! version; `migrate` upgrades older documents step by step.
//!
//! SQLite is reserved for large, query-heavy metadata (sample library index,
//! analysis caches), not for the project document itself. See docs/architecture.md.

use crate::model::Project;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use thiserror::Error;

pub const FORMAT: &str = "device-studio-project";
/// The newest schema this build reads. Version 2 adds tempo changes (spec 015), version 3 effects,
/// pan and trim on the master (spec 041); a project without
/// them is still written as version 1 ([schema_version_for]), so builds before 2 keep opening it,
/// and refuse (never misread) one that has them.
pub const SCHEMA_VERSION: u32 = 3;
pub const PROJECT_FILE: &str = "project.json";
pub const EXTENSION: &str = "dsproj";

#[derive(Debug, Error)]
pub enum PersistError {
    #[error("i/o error at {path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("malformed project file: {0}")]
    Format(#[from] serde_json::Error),
    #[error(
        "not a Device project (format = {0:?}); a project saved before the app was renamed has to be opened in an earlier build and saved again with Save As under a .dsproj name"
    )]
    WrongFormat(String),
    #[error("project schema {found} is newer than supported {supported}")]
    TooNew { found: u32, supported: u32 },
    #[error("damaged project file: {0}")]
    Damaged(String),
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> PersistError + '_ {
    move |source| PersistError::Io { path: path.to_path_buf(), source }
}

#[derive(Deserialize)]
struct Envelope {
    format: String,
    schema_version: u32,
    project: serde_json::Value,
}

/// [Envelope] for writing: the project goes straight to JSON, not through a tree of values.
#[derive(Serialize)]
struct SavedEnvelope<'a> {
    format: &'a str,
    schema_version: u32,
    /// For people reading the file; the loader ignores it.
    saved_with: &'a str,
    project: &'a Project,
}

/// Result of loading: the project plus media that couldn't be found.
#[derive(Debug)]
pub struct Loaded {
    pub project: Project,
    pub missing_media: Vec<String>,
}

/// The schema a project is written with: the oldest that holds everything in it.
pub fn schema_version_for(project: &Project) -> u32 {
    if crate::snapshot::has_master_bus(&project.master) {
        return 3;
    }
    if project.transport.tempo.is_empty() { 1 } else { 2 }
}

/// Save atomically (write temp file, fsync, rename).
pub fn save(project: &Project, dir: &Path) -> Result<(), PersistError> {
    fs::create_dir_all(dir).map_err(io(dir))?;
    let mut p = project.clone();
    let abs_dir = resolved(dir);
    for a in &mut p.assets {
        let target = Path::new(&a.absolute_path);
        a.relative_path = relative_to(&abs_dir, &fs::canonicalize(target).unwrap_or_else(|_| normalize(target)));
    }
    let env = SavedEnvelope {
        format: FORMAT,
        schema_version: schema_version_for(&p),
        saved_with: concat!("dstudio-core ", env!("CARGO_PKG_VERSION")),
        project: &p,
    };
    let json = serde_json::to_vec_pretty(&env)?;
    let target = dir.join(PROJECT_FILE);
    let tmp = dir.join(format!(".{PROJECT_FILE}.tmp"));
    {
        let mut f = fs::File::create(&tmp).map_err(io(&tmp))?;
        f.write_all(&json).map_err(io(&tmp))?;
        f.sync_all().map_err(io(&tmp))?;
    }
    fs::rename(&tmp, &target).map_err(io(&target))?;
    Ok(())
}

/// Loads the project folder at `dir`: reads its envelope, rejects anything that is not the current
/// format or is newer than this build, migrates older schemas, and returns the project with any missing media files.
pub fn load(dir: &Path) -> Result<Loaded, PersistError> {
    let path = dir.join(PROJECT_FILE);
    let bytes = fs::read(&path).map_err(io(&path))?;
    let env: Envelope = serde_json::from_slice(&bytes)?;
    if env.format != FORMAT {
        return Err(PersistError::WrongFormat(env.format));
    }
    if env.schema_version > SCHEMA_VERSION {
        return Err(PersistError::TooNew { found: env.schema_version, supported: SCHEMA_VERSION });
    }
    let value = migrate(env.schema_version, env.project);
    let mut project = deserialize(value)?;
    repair_project(&mut project);
    // Resolve media: prefer the project-relative path (project was moved
    // together with its media), fall back to the absolute path.
    let abs_dir = resolved(dir);
    let mut missing = Vec::new();
    for a in &mut project.assets {
        let rel = a.relative_path.as_ref().map(|r| normalize(&abs_dir.join(r)));
        if let Some(r) = rel.filter(|r| r.exists()) {
            a.absolute_path = r.to_string_lossy().into_owned();
        } else if !Path::new(&a.absolute_path).exists() {
            missing.push(a.absolute_path.clone());
        }
    }
    Ok(Loaded { project, missing_media: missing })
}

/// Upgrade a project JSON value from `from` to the current schema.
fn migrate(from: u32, value: serde_json::Value) -> serde_json::Value {
    #[allow(clippy::match_single_binding)]
    match from {
        // v2 only adds `transport.tempo` and v3 the master's inserts, pan and trim, which older
        // files don't have (they default to empty).
        _ => value,
    }
}

/// Deserializes the project. A float that was not finite when saved is written as `null`, which
/// would make the file unreadable; each such `null` loads as 0 instead (and [repair] then puts
/// the fields it knows back in range), so a project never becomes unloadable through a bad float.
fn deserialize(value: serde_json::Value) -> Result<Project, PersistError> {
    let null_float = |e: &serde_json::Error| e.is_data() && e.to_string().starts_with("invalid type: null, expected f");
    let first = match Project::deserialize(&value) {
        Ok(p) => return Ok(p),
        Err(e) if null_float(&e) => e,
        Err(e) => return Err(e.into()),
    };
    // Compact text (one line), so an error's column is a byte offset into it.
    let mut text = serde_json::to_string(&value)?;
    for _ in 0..text.matches("null").count() {
        match serde_json::from_str(&text) {
            Ok(p) => return Ok(p),
            Err(e) if null_float(&e) && e.line() == 1 && text.get(..e.column()).is_some_and(|t| t.ends_with("null")) => {
                text.replace_range(e.column() - 4..e.column(), "0");
            }
            Err(e) => return Err(e.into()),
        }
    }
    Err(first.into())
}

/// Ids from here on leave too little room to allocate new ones; commands reject them and
/// [repair_project] renumbers them into the valid range.
pub const MAX_ID: u64 = u64::MAX / 2;
/// Latest timeline position a loaded clip, note or loop may have.
const MAX_TICKS: crate::Ticks = crate::command::MAX_TICKS;
pub const MIN_ASSET_RATE: f64 = 1_000.0;
pub const MAX_ASSET_RATE: f64 = 768_000.0;
pub const MAX_ASSET_FRAMES: u64 = 256_000_000;

/// Repairs what a hand-edited, damaged, imported or older file could hold that commands would
/// never produce, so the project opens cleanly and every edit (and undo) works: out-of-range
/// values are clamped or reset, invalid notes/loops/lanes fixed or dropped, and invalid (`0`,
/// `>= MAX_ID`) or duplicate ids renumbered while keeping all internal references intact.
/// Valid projects are unchanged.
pub fn repair_project(project: &mut Project) {
    use crate::automation::AutomationTarget;
    use crate::command::{MAX_BPM, MAX_GAIN, MIN_BPM};
    use crate::model::{AssetId, TimeSignature, Track};
    let fin = |v: f32, lo: f32, hi: f32, default: f32| if v.is_finite() { v.clamp(lo, hi) } else { default };

    // Sanitize ids first so any Synth upgrade allocations can safely advance `next_id`.
    sanitize_ids(project);
    crate::builtin::synth_v2::upgrade_project(project);
    sanitize_ids(project);
    project.sanitize_routing();

    repair_assets(project);
    let asset_frames: std::collections::HashMap<AssetId, u64> = project.assets.iter().map(|a| (a.id, a.frames)).collect();

    // Transport: the same ranges SetTempo, SetTimeSignature and SetLoop accept, so undoing a
    // change to them can restore the loaded value.
    let t = &mut project.transport;
    t.bpm = if t.bpm.is_finite() && t.bpm > 0.0 { t.bpm.clamp(MIN_BPM, MAX_BPM) } else { 120.0 };
    let ts = t.time_signature;
    if ts.numerator == 0 || ts.numerator > 32 || ![1, 2, 4, 8, 16, 32].contains(&ts.denominator) {
        t.time_signature = TimeSignature { numerator: 4, denominator: 4 };
    }
    // Tempo changes: the ranges SetTempoMap accepts, sorted, one point per tick, and the tempo at
    // bar 1 kept as the song tempo.
    t.tempo.retain(|q| q.bpm.is_finite() && q.time >= 0);
    for q in &mut t.tempo {
        q.bpm = q.bpm.clamp(MIN_BPM, MAX_BPM);
        q.time = q.time.min(crate::tempo::MAX_TEMPO_TICK);
    }
    t.tempo.sort_by_key(|q| q.time);
    t.tempo.dedup_by_key(|q| q.time);
    t.tempo.truncate(crate::tempo::MAX_TEMPO_POINTS);
    if let Some(f) = t.tempo.first() {
        t.bpm = f.bpm;
    }
    if t.key.is_some_and(|k| k.root > 11) {
        t.key = None;
    }
    t.loop_start = t.loop_start.clamp(0, MAX_TICKS);
    if t.loop_end <= t.loop_start || t.loop_end > 2 * MAX_TICKS {
        let ts = t.time_signature;
        t.loop_end = t.loop_start + 8 * crate::PPQ * 4 * ts.numerator as i64 / ts.denominator as i64;
    }
    // Sections: what InsertSection accepts, so deleting one can be undone.
    for (i, s) in project.sections.iter_mut().enumerate() {
        s.length = s.length.clamp(crate::PPQ, MAX_TICKS);
        s.color &= 0xff_ffff;
        let name: String = s.name.trim().chars().take(128).collect();
        s.name = if name.is_empty() { format!("Marker {}", i + 1) } else { name.trim_end().to_string() };
    }

    crate::chord::repair(&mut project.chords);

    for track in project.with_master_mut() {
        track.gain = fin(track.gain, 0.0, MAX_GAIN, 1.0);
        track.pan = fin(track.pan, -1.0, 1.0, 0.0);
        track.trim_db = fin(track.trim_db, Track::TRIM_RANGE_DB.0, Track::TRIM_RANGE_DB.1, 0.0);
        track.width = fin(track.width, Track::WIDTH_RANGE.0, Track::WIDTH_RANGE.1, 1.0);
        track.height = fin(track.height, Track::HEIGHT_RANGE.0, Track::HEIGHT_RANGE.1, 1.0);
        repair_audio_clips(&mut track.clips, &asset_frames);
        repair_midi_clips(&mut track.midi_clips);
        let master = track.is_master();
        track.automation.retain(|l| if master { l.target.fits_master() } else { l.target != AutomationTarget::Tempo });
        repair_lanes(&mut track.automation);
    }
}

fn repair_assets(project: &mut Project) {
    for a in &mut project.assets {
        a.sample_rate =
            if a.sample_rate.is_finite() && a.sample_rate > 0.0 { a.sample_rate.clamp(MIN_ASSET_RATE, MAX_ASSET_RATE) } else { 48_000.0 };
        a.channels = a.channels.clamp(1, 2);
        a.frames = a.frames.min(MAX_ASSET_FRAMES);
    }
}

fn repair_lanes(lanes: &mut [crate::automation::AutomationLane]) {
    for lane in lanes {
        let (lo, hi) = lane.target.range();
        lane.points.retain(|q| q.value.is_finite() && q.curve.is_finite());
        for q in &mut lane.points {
            q.time = q.time.clamp(0, MAX_TICKS);
            q.value = q.value.clamp(lo, hi);
            q.curve = q.curve.clamp(-1.0, 1.0);
        }
        if !lane.points.is_sorted_by_key(|q| q.time) {
            lane.points.sort_by_key(|q| q.time);
        }
    }
}

fn repair_warp(warp: &mut crate::warp::ClipWarp, asset_frames: Option<u64>) {
    use crate::warp::{MAX_CENTS, MAX_ORIGINAL_BPM, MAX_SPEED, MAX_TRANSPOSE, MIN_ORIGINAL_BPM, MIN_SPEED};
    if warp.is_default() {
        return;
    }
    warp.original_bpm = if warp.original_bpm.is_finite() { warp.original_bpm.clamp(MIN_ORIGINAL_BPM, MAX_ORIGINAL_BPM) } else { 120.0 };
    warp.speed = if warp.speed.is_finite() { warp.speed.clamp(MIN_SPEED, MAX_SPEED) } else { 1.0 };
    warp.transpose = warp.transpose.clamp(-MAX_TRANSPOSE, MAX_TRANSPOSE);
    warp.cents = warp.cents.clamp(-MAX_CENTS, MAX_CENTS);
    let cap = asset_frames.unwrap_or(MAX_ASSET_FRAMES);
    let bad_markers = warp.markers.iter().any(|m| !m.beat.is_finite() || m.source > cap)
        || warp.markers.windows(2).any(|w| w[1].source <= w[0].source || w[1].beat <= w[0].beat);
    if bad_markers {
        warp.markers.retain(|m| m.beat.is_finite() && m.source <= cap);
        warp.markers.sort_by_key(|m| m.source);
        let mut kept = Vec::with_capacity(warp.markers.len());
        let mut last: Option<crate::warp::WarpMarker> = None;
        for m in warp.markers.drain(..) {
            if last.is_none_or(|p| m.source > p.source && m.beat > p.beat) {
                kept.push(m);
                last = Some(m);
            }
        }
        warp.markers = kept;
    }
    for list in [&mut warp.transients_added, &mut warp.transients_removed] {
        if list.windows(2).any(|w| w[1] <= w[0]) || list.last().is_some_and(|&t| t >= cap) {
            list.retain(|&t| t < cap);
            list.sort_unstable();
            list.dedup();
        }
    }
}

fn repair_audio_clips(clips: &mut [crate::model::Clip], asset_frames: &std::collections::HashMap<crate::model::AssetId, u64>) {
    use crate::command::MAX_GAIN;
    for c in clips {
        c.start = c.start.clamp(0, MAX_TICKS);
        c.gain = if c.gain.is_finite() { c.gain.clamp(0.0, MAX_GAIN) } else { 1.0 };
        let frames = asset_frames.get(&c.asset).copied();
        if let Some(n) = frames {
            c.source_offset = c.source_offset.min(n);
            c.source_length = c.source_length.min(n - c.source_offset);
        } else {
            c.source_offset = c.source_offset.min(MAX_ASSET_FRAMES);
            c.source_length = c.source_length.min(MAX_ASSET_FRAMES);
        }
        c.fades.fade_in = c.fades.fade_in.clamp(0, MAX_TICKS);
        c.fades.fade_out = c.fades.fade_out.clamp(0, MAX_TICKS);
        for curve in [&mut c.fades.in_curve, &mut c.fades.out_curve] {
            *curve = if curve.is_finite() { curve.clamp(-1.0, 1.0) } else { 0.0 };
        }
        if let Some(mut l) = c.clip_loop {
            l.start = l.start.clamp(0, MAX_TICKS);
            l.end = l.end.clamp(0, MAX_TICKS);
            l.length = l.length.clamp(1, MAX_TICKS);
            c.clip_loop = l.validate().is_ok().then_some(l);
        }
        if crate::comp::validate(&c.comp, frames.unwrap_or(MAX_ASSET_FRAMES)).is_err() {
            c.comp.clear();
        }
        repair_warp(&mut c.warp, frames);
    }
}

fn repair_midi_clips(clips: &mut [crate::midi::MidiClip]) {
    for c in clips {
        c.start = c.start.clamp(0, MAX_TICKS);
        c.length = c.length.clamp(1, MAX_TICKS);
        // The engine refuses a whole session over one note it can't play, so notes the
        // commands would refuse are fixed where that keeps the note, and dropped otherwise.
        if crate::midi::validate_notes(&c.notes).is_err() {
            let used: std::collections::HashSet<u32> = c.notes.iter().map(|n| n.id).collect();
            let mut free = (1..).filter(|id| !used.contains(id));
            let mut ids = std::collections::HashSet::new();
            c.notes.retain_mut(|n| {
                n.velocity = n.velocity.clamp(1, 127);
                n.length = n.length.min(MAX_TICKS);
                if n.id > crate::midi::MAX_NOTE_ID || !ids.insert(n.id) {
                    n.id = free.next().unwrap_or(0);
                }
                n.pitch <= 127 && (0..=MAX_TICKS).contains(&n.start) && n.length > 0
            });
        }
        // The notes that play are the clip's own, so nothing is lost to the ear without its takes.
        if c.takes.as_ref().is_some_and(|t| t.validate().is_err()) {
            c.takes = None;
        }
        // Controller points out of range are dropped, and a second lane for the same controller.
        if crate::controllers::validate_lanes(&c.controllers).is_err() {
            for mut l in std::mem::take(&mut c.controllers) {
                l.points.retain(|p| (0..=MAX_TICKS).contains(&p.at) && p.value <= l.controller.max());
                if c.controller_points(l.controller).is_empty() {
                    c.set_controller_points(l.controller, l.points);
                }
            }
        }
        c.swing = c.swing.filter(|s| s.validate().is_ok());
        if let Some(mut l) = c.clip_loop {
            l.start = l.start.clamp(0, MAX_TICKS);
            l.end = l.end.clamp(0, MAX_TICKS);
            l.span = l.span.clamp(0, MAX_TICKS);
            c.clip_loop = l.validate().is_ok().then_some(l);
        }
        // A step pattern the editor can't hold is dropped: the notes are the clip's content,
        // so the clip loads as plain MIDI with nothing lost.
        if c.pattern.as_ref().is_some_and(|p| p.validate().is_err()) {
            c.pattern = None;
        }
        // Likewise a pattern list the sidebar can't show: the clip keeps the notes it plays.
        if c.composer.as_ref().is_some_and(|k| k.validate().is_err()) {
            c.composer = None;
        }
    }
}

struct IdAlloc {
    used: std::collections::HashSet<u64>,
    next: u64,
}

impl IdAlloc {
    fn new(used: std::collections::HashSet<u64>) -> Self {
        let max_valid = used.iter().copied().max().unwrap_or(0);
        let mut next = max_valid.saturating_add(1).max(1);
        if next >= MAX_ID {
            next = 1;
        }
        Self { used, next }
    }

    fn alloc(&mut self) -> u64 {
        while self.used.contains(&self.next) || self.next == 0 || self.next >= MAX_ID {
            self.next = if self.next + 1 >= MAX_ID { 1 } else { self.next + 1 };
        }
        let id = self.next;
        self.used.insert(id);
        self.next += 1;
        id
    }
}

/// Who holds each id a file used: the ids its holders have now, in file order.
#[derive(Default)]
struct Holders(std::collections::HashMap<u64, Vec<u64>>);

impl Holders {
    /// Records that `old` in the file is now `new`; returns how many holders came before it.
    fn add(&mut self, old: u64, new: u64) -> usize {
        let held = self.0.entry(old).or_default();
        held.push(new);
        held.len() - 1
    }

    /// The id that `target`, as the file has it, means to its `owner` (its own old id and how many
    /// holders came before it): the first holder's, or for a copy, the one copied along with it.
    fn resolve(&self, owner: (u64, usize), target: u64) -> u64 {
        let Some(held) = self.0.get(&target) else { return target };
        let copy = if owner.0 == target { 0 } else { owner.1 };
        held.get(copy).copied().unwrap_or(held[0])
    }
}

/// Gives a fresh valid id (`1..MAX_ID`) to every track, clip, device, asset and section whose
/// id is invalid (`0`, `>= MAX_ID`) or already in use by an earlier entity of its kind, updating
/// all internal references (`output`, `plugin_input`, `sends`, `sidechain`, `chain`, `links`, `samples`,
/// `Clip::asset`, track automation device targets) and pulling `project.next_id` into `1..MAX_ID`.
/// A reference to an id with several holders stays with the first, except inside a copy: a copied
/// track or device refers to the copies made with it (a group's copied tracks play into its copy).
fn sanitize_ids(project: &mut Project) -> bool {
    use crate::automation::AutomationTarget;
    use crate::device::DeviceId;
    use crate::model::{AssetId, ClipId, SectionId, TrackId};
    use std::collections::HashSet;

    let valid = |id: u64| id > 0 && id < MAX_ID;
    let mut used = HashSet::new();
    for &id in project
        .with_master()
        .flat_map(|t| {
            let clips = t.clips.iter().map(|c| c.id.0).chain(t.midi_clips.iter().map(|c| c.id.0));
            let devices = t.all_devices().map(|d| d.id.0);
            std::iter::once(t.id.0).chain(clips).chain(devices)
        })
        .chain(project.assets.iter().map(|a| a.id.0))
        .chain(project.sections.iter().map(|s| s.id.0))
        .collect::<Vec<_>>()
        .iter()
    {
        if valid(id) {
            used.insert(id);
        }
    }
    let mut alloc = IdAlloc::new(used);

    let (mut seen_tracks, mut seen_clips, mut seen_devices, mut seen_assets, mut seen_sections) =
        (HashSet::new(), HashSet::new(), HashSet::new(), HashSet::new(), HashSet::new());
    let (mut tracks, mut assets) = (Holders::default(), Holders::default());
    let mut track_owners = Vec::with_capacity(project.tracks.len() + 1);
    let mut tracks_changed = false;

    for a in &mut project.assets {
        let old = a.id.0;
        if !valid(a.id.0) || !seen_assets.insert(a.id) {
            a.id = AssetId(alloc.alloc());
            seen_assets.insert(a.id);
        }
        assets.add(old, a.id.0);
    }
    for t in project.with_master_mut() {
        let old = t.id.0;
        if t.is_master() {
            track_owners.push((0, 0)); // nothing refers to it
        } else {
            if !valid(t.id.0) || !seen_tracks.insert(t.id) {
                t.id = TrackId(alloc.alloc());
                seen_tracks.insert(t.id);
                tracks_changed = true;
            }
            track_owners.push((old, tracks.add(old, t.id.0)));
        }
        for id in t.clips.iter_mut().map(|c| &mut c.id).chain(t.midi_clips.iter_mut().map(|c| &mut c.id)) {
            if !valid(id.0) || !seen_clips.insert(*id) {
                let new = ClipId(alloc.alloc());
                *id = new;
                seen_clips.insert(new);
            }
        }
        // Device references stay on their track, so each track resolves its own.
        let mut devices = Holders::default();
        let mut device_owners = Vec::new();
        for d in t.devices.iter_mut().chain(t.instrument_plugin.as_mut()) {
            let old = d.id.0;
            // A chain member belongs to the nearest head before it.
            if let Some(c) = d.chain.as_mut()
                && let Some(&head) = devices.0.get(&c.0).and_then(|held| held.last())
            {
                c.0 = head;
            }
            if !valid(d.id.0) || !seen_devices.insert(d.id) {
                d.id = DeviceId(alloc.alloc());
                seen_devices.insert(d.id);
            }
            device_owners.push((old, devices.add(old, d.id.0)));
        }
        for (d, &owner) in t.devices.iter_mut().chain(t.instrument_plugin.as_mut()).zip(&device_owners) {
            if let Some(c) = d.chain.as_mut() {
                c.0 = devices.resolve((0, 0), c.0); // a head that only comes later
            }
            for l in &mut d.links {
                l.target.0 = devices.resolve(owner, l.target.0);
            }
        }
        for lane in &mut t.automation {
            match &mut lane.target {
                AutomationTarget::Plugin { device, .. }
                | AutomationTarget::Builtin { device, .. }
                | AutomationTarget::DeviceOn { device, .. } => device.0 = devices.resolve((0, 0), device.0),
                _ => {}
            }
        }
    }
    for s in &mut project.sections {
        if !valid(s.id.0) || !seen_sections.insert(s.id) {
            let new = SectionId(alloc.alloc());
            s.id = new;
            seen_sections.insert(new);
        }
    }

    for (t, &owner) in project.with_master_mut().zip(&track_owners) {
        for target in t.output.iter_mut().chain(t.sends.iter_mut().map(|s| &mut s.target)) {
            target.0 = tracks.resolve(owner, target.0);
        }
        if let Some(i) = t.plugin_input.as_mut() {
            i.track.0 = tracks.resolve(owner, i.track.0);
        }
        for c in &mut t.clips {
            c.asset.0 = assets.resolve((0, 0), c.asset.0);
        }
        for d in t.devices.iter_mut().chain(t.instrument_plugin.as_mut()) {
            if let Some(source) = d.sidechain.as_mut() {
                source.0 = tracks.resolve(owner, source.0);
            }
            for s in &mut d.samples {
                s.asset.0 = assets.resolve((0, 0), s.asset.0);
            }
        }
    }

    let max = project
        .with_master()
        .flat_map(|t| {
            let clips = t.clips.iter().map(|c| c.id.0).chain(t.midi_clips.iter().map(|c| c.id.0));
            let devices = t.all_devices().map(|d| d.id.0);
            std::iter::once(t.id.0).chain(clips).chain(devices)
        })
        .chain(project.assets.iter().map(|a| a.id.0))
        .chain(project.sections.iter().map(|s| s.id.0))
        .max()
        .unwrap_or(0);
    if project.next_id <= max || project.next_id >= MAX_ID {
        project.next_id = if max + 1 < MAX_ID { max + 1 } else { alloc.alloc() };
    }
    tracks_changed
}

/// The project folder as an absolute path with symlinks and `..` resolved, the way media paths
/// are stored at import, so the relative media paths saved and resolved against it agree.
fn resolved(dir: &Path) -> PathBuf {
    fs::canonicalize(dir).unwrap_or_else(|_| normalize(&absolute(dir)))
}

fn absolute(p: &Path) -> PathBuf {
    if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().map(|c| c.join(p)).unwrap_or_else(|_| p.to_path_buf()) }
}

/// Lexically resolve `.` and `..` (no filesystem access, symlinks untouched).
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Lexical relative path from `base` dir to `target` (both absolute).
fn relative_to(base: &Path, target: &Path) -> Option<String> {
    if !target.is_absolute() {
        return None;
    }
    let b: Vec<Component> = base.components().collect();
    let t: Vec<Component> = target.components().collect();
    // Different roots/prefixes (e.g. Windows drives) → no relative path.
    if b.first() != t.first() {
        return None;
    }
    let common = b.iter().zip(&t).take_while(|(x, y)| x == y).count();
    let mut rel = PathBuf::new();
    for _ in common..b.len() {
        rel.push("..");
    }
    for c in &t[common..] {
        rel.push(c.as_os_str());
    }
    // Store with forward slashes for portability across platforms.
    Some(rel.to_string_lossy().replace('\\', "/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// An absolute path on this platform ("/a/b" on Unix, "C:/a/b" on Windows,
    /// where a path without a drive is not absolute).
    fn abs(p: &str) -> PathBuf {
        if cfg!(windows) { PathBuf::from(format!("C:{p}")) } else { PathBuf::from(p) }
    }

    #[test]
    fn relative_paths() {
        assert_eq!(relative_to(&abs("/a/b/p.dsproj"), &abs("/a/b/media/x.wav")).as_deref(), Some("../media/x.wav"));
        assert_eq!(relative_to(&abs("/a/p"), &abs("/a/p/x.wav")).as_deref(), Some("x.wav"));
    }

    #[test]
    fn repair_project_sanitizes_bounds_ids_and_lanes() {
        use crate::automation::{AutoPoint, AutomationLane, AutomationTarget};
        use crate::device::{Device, DeviceId, PluginFormat, PluginKind, PluginRef};
        use crate::midi::ClipLoop;
        use crate::model::{Asset, AssetId, AudioLoop, Clip, ClipFades, ClipId, TrackId, TrackSend};
        use crate::warp::{ClipWarp, WarpMarker};

        let mut p = Project::default();
        p.tracks[0].id = TrackId(u64::MAX);
        p.tracks[1].output = Some(TrackId(u64::MAX));
        p.tracks[1].sends.push(TrackSend::new(TrackId(u64::MAX)));
        p.assets.push(Asset {
            id: AssetId(MAX_ID),
            relative_path: None,
            absolute_path: "x.wav".into(),
            sample_rate: 100.0,
            channels: 9,
            frames: 500_000_000,
        });
        let dev = Device::new(PluginRef {
            format: PluginFormat::Builtin,
            id: "gain".into(),
            path: None,
            name: "Gain".into(),
            vendor: "DStudio".into(),
            version: "1".into(),
            kind: PluginKind::Effect,
        });
        p.tracks[0].devices.push(Device { sidechain: Some(TrackId(u64::MAX)), ..dev });
        p.tracks[0].clips.push(Clip {
            id: ClipId(u64::MAX - 1),
            asset: AssetId(MAX_ID),
            name: "c".into(),
            start: -50,
            source_offset: MAX_ASSET_FRAMES + 100,
            source_length: 999,
            gain: f32::NAN,
            warp: ClipWarp {
                enabled: true,
                original_bpm: 9999.0,
                speed: 0.001,
                transpose: 99,
                markers: vec![
                    WarpMarker { source: 100, beat: f64::NAN },
                    WarpMarker { source: 200, beat: 1.0 },
                    WarpMarker { source: 150, beat: 2.0 },
                    WarpMarker { source: 300, beat: 2.0 },
                ],
                ..ClipWarp::default()
            },
            disabled: false,
            clip_loop: Some(AudioLoop { on: true, start: 500, end: 100, length: -10 }),
            fades: ClipFades { fade_in: -20, fade_out: MAX_TICKS + 1, ..Default::default() },
            takes: Vec::new(),
            comp: Vec::new(),
        });
        p.tracks[0].automation.push(AutomationLane {
            target: AutomationTarget::Volume,
            enabled: true,
            points: vec![
                AutoPoint { time: 200, value: 40.0, curve: 3.0 },
                AutoPoint { time: 100, value: -12.0, curve: 0.0 },
                AutoPoint { time: 100, value: -6.0, curve: 0.0 },
                AutoPoint { time: 300, value: f32::NAN, curve: 0.0 },
            ],
        });
        p.tracks[0].automation.push(AutomationLane {
            target: AutomationTarget::Builtin { device: DeviceId(0), device_type: "gain".into(), param: "gain".into() },
            enabled: true,
            points: vec![AutoPoint { time: -5, value: 0.5, curve: 0.0 }],
        });
        p.tracks[0].automation.push(AutomationLane::new(AutomationTarget::Tempo));
        p.master.automation.push(AutomationLane::new(AutomationTarget::Width));
        p.master.automation.push(AutomationLane {
            target: AutomationTarget::Volume,
            enabled: true,
            points: vec![AutoPoint { time: MAX_TICKS + 5, value: 25.0, curve: -2.0 }],
        });
        p.tracks[1].midi_clips.push(crate::midi::MidiClip {
            clip_loop: Some(ClipLoop { on: true, start: 100, end: 100, span: -5 }),
            ..crate::midi::MidiClip::empty(0, 1920)
        });

        repair_project(&mut p);

        assert!(p.tracks[0].id.0 > 0 && p.tracks[0].id.0 < MAX_ID);
        assert!(p.assets[0].id.0 > 0 && p.assets[0].id.0 < MAX_ID);
        assert_eq!(p.tracks[0].clips[0].asset, p.assets[0].id);
        assert!(p.tracks[0].devices[0].id.0 > 0 && p.tracks[0].devices[0].id.0 < MAX_ID);
        assert_eq!(p.tracks[0].devices[0].sidechain, Some(p.tracks[0].id));
        assert!(p.next_id < MAX_ID);

        assert_eq!(p.assets[0].sample_rate, MIN_ASSET_RATE);
        assert_eq!(p.assets[0].channels, 2);
        assert_eq!(p.assets[0].frames, MAX_ASSET_FRAMES);

        let c = &p.tracks[0].clips[0];
        assert_eq!(c.start, 0);
        assert_eq!(c.source_offset, MAX_ASSET_FRAMES);
        assert_eq!(c.source_length, 0);
        assert!(c.clip_loop.is_none());
        assert_eq!(c.fades, ClipFades { fade_in: 0, fade_out: MAX_TICKS, ..Default::default() });
        assert!(c.warp.validate(&p.assets[0]).is_ok());

        assert_eq!(p.tracks[0].automation.len(), 2);
        assert_eq!(p.tracks[0].automation[0].points.len(), 3); // vertical step at 100 preserved
        assert_eq!(p.tracks[0].automation[0].points[0].time, 100);
        assert_eq!(p.tracks[0].automation[0].points[1].time, 100);
        assert_eq!(p.tracks[0].automation[0].points[2].value, 6.0);
        assert_eq!(p.tracks[0].automation[0].points[2].curve, 1.0);
        match &p.tracks[0].automation[1].target {
            AutomationTarget::Builtin { device, .. } => assert_eq!(*device, p.tracks[0].devices[0].id),
            other => panic!("unexpected target: {other:?}"),
        }
        assert_eq!(p.master.automation.len(), 1);
        assert_eq!(p.master.automation[0].points[0].time, MAX_TICKS);
        assert_eq!(p.master.automation[0].points[0].value, 6.0);
        assert_eq!(p.master.automation[0].points[0].curve, -1.0);
        assert!(p.tracks[1].midi_clips[0].clip_loop.is_none());
    }
}
