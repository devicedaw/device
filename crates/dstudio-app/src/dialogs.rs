//! Export dialog (mixdown or stems to WAV or MP3) and the unsaved-changes prompt shown before
//! File › New Project. DStudio renders with the engine's offline render at the engine sample rate
//! and converts to the file's. A stem is one track, group or return played alone, after its own
//! effects and before the master's.
use crate::ChoiceItem;
use crate::Studio;
use crate::controller::{Controller, sync_model};
use crate::resample::Resampler;
use crate::wavgen;
use dstudio_core::{AutomationTarget, Project, SectionId, Ticks, TrackId};
use dstudio_engine::offline::{self, OfflineError};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Silence rendered after the last bar so reverb and delay tails ring out.
pub const TAIL_S: f64 = 2.0;
/// Tracks menu rows (window points): item row, separator gap, top/bottom padding.
const MENU_ROW: f32 = 21.0;
const MENU_GAP: f32 = 7.0;
const MENU_PAD: f32 = 3.0;
/// The line between two groups of a menu.
fn menu_line() -> ChoiceItem {
    ChoiceItem { hint: true, ..Default::default() }
}

/// File › Open Recent shows a project by its folder name without the extension.
fn recent_name(path: &str) -> String {
    Path::new(path).file_stem().map_or_else(|| path.to_string(), |s| s.to_string_lossy().into_owned())
}

/// What the unsaved-changes prompt goes on to do after Save or Don't Save (besides File › New
/// Project and a Live set import, which have their own state).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AfterUnsaved {
    Open(PathBuf),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Recipe {
    #[default]
    Mixdown,
    Stems,
    /// An Ableton Live set (src/live/set.rs).
    Project,
}

/// Which tracks Stems renders (the Tracks picker).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StemsPick {
    /// One file per heard track that has clips.
    #[default]
    AllTracks,
    /// One file per selected track, group or return, muted or not.
    Selected,
    Track(TrackId),
}

/// What Mixdown and Stems render.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExportRange {
    /// Bar 1 to the end of the last clip, plus a tail for releases and reverb.
    #[default]
    Project,
    /// The loop region exactly (no tail), so the file loops seamlessly.
    Loop,
    /// A marker's bars, plus the tail.
    Section(SectionId),
    /// The bars from one to the other (counted from 1, in either order), plus the tail.
    Bars(i64, i64),
}

/// The dialog's open menu. `Studio.export-menu` counts them from 1, 0 = none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportMenu {
    Tracks,
    Range,
    Effects,
    Bitrate,
}

impl ExportMenu {
    pub fn from_index(i: i32) -> Option<ExportMenu> {
        [ExportMenu::Tracks, ExportMenu::Range, ExportMenu::Effects, ExportMenu::Bitrate].into_iter().find(|m| *m as i32 + 1 == i)
    }
}

/// What the dialog starts with: the choices of the last export.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ExportPrefs {
    pub mp3: bool,
    pub bits16: bool,
    /// The MP3 bitrate and the sample rate; 0 = none chosen yet.
    pub kbps: u32,
    pub rate: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
}

impl ExportPrefs {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// How an export goes about a file, or a stems folder, that is there already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Existing {
    /// Leave it and add a number to the new one's name.
    KeepBoth,
    Replace,
}

pub struct ExportUi {
    pub open: bool,
    pub recipe: Recipe,
    pub stems: StemsPick,
    pub range: ExportRange,
    pub menu: Option<ExportMenu>,
    /// Project (Live set): effects with a Live device stay as Live devices (spec 019) instead of
    /// being rendered.
    pub convert_fx: bool,
    pub bits24: bool,
    /// Mixdown and Stems write MP3 (at `kbps`) instead of WAV.
    pub mp3: bool,
    pub kbps: u32,
    /// The file's sample rate: 44.1 or 48 kHz.
    pub rate: u32,
    /// The Name field: "<name>.wav" (or ".mp3") when one file is written, the stems folder base otherwise.
    pub name: String,
    pub dir: PathBuf,
    /// The name the dialog filled in; while the field still holds it, picking one track
    /// renames it after that track.
    auto_name: String,
    default_name: String,
    /// The dialog asks what to do with this file or folder, which is there already.
    pub replace: Option<PathBuf>,
}

/// "Device Exports" in the Music folder, or the "DStudio Exports" older versions made there while
/// it exists, so exports stay together.
fn default_export_dir(home: &Path) -> PathBuf {
    let music = home.join("Music");
    let old = music.join("DStudio Exports");
    if old.is_dir() { old } else { music.join("Device Exports") }
}

/// The bitrate until another one is chosen.
const MP3_KBPS: u32 = 320;

impl Default for ExportUi {
    fn default() -> Self {
        ExportUi {
            open: false,
            recipe: Recipe::Mixdown,
            stems: StemsPick::AllTracks,
            range: ExportRange::Project,
            menu: None,
            convert_fx: false,
            bits24: true,
            mp3: false,
            kbps: MP3_KBPS,
            rate: 44_100,
            name: "Untitled.wav".into(),
            dir: default_export_dir(&crate::prefs::home_dir().unwrap_or_else(std::env::temp_dir)),
            auto_name: "Untitled".into(),
            default_name: "Untitled".into(),
            replace: None,
        }
    }
}

impl ExportUi {
    /// Start with the choices of the last export.
    pub fn restore(&mut self, last: &ExportPrefs) {
        self.mp3 = last.mp3;
        self.bits24 = !last.bits16;
        if crate::mp3::BITRATES.contains(&last.kbps) {
            self.kbps = last.kbps;
        }
        if [44_100, 48_000].contains(&last.rate) {
            self.rate = last.rate;
        }
        if let Some(dir) = &last.dir {
            self.dir = PathBuf::from(dir);
        }
    }

    fn prefs(&self) -> ExportPrefs {
        ExportPrefs { mp3: self.mp3, bits16: !self.bits24, kbps: self.kbps, rate: self.rate, dir: self.dir.to_str().map(str::to_string) }
    }

    /// Stems written into a folder (all tracks, selected tracks) rather than as one file.
    pub fn writes_folder(&self) -> bool {
        self.recipe == Recipe::Stems && !matches!(self.stems, StemsPick::Track(_))
    }

    /// What Mixdown and Stems write.
    pub fn format(&self) -> FileFormat {
        if self.mp3 { FileFormat::Mp3 { kbps: self.kbps } } else { FileFormat::Wav { bits: if self.bits24 { 24 } else { 16 } } }
    }

    /// The Name field without a ".wav" or ".mp3" ending, trimmed, with characters a file name
    /// can't hold replaced.
    pub fn base_name(&self) -> String {
        let n = self.name.trim();
        let lower = n.to_lowercase();
        let n = if lower.ends_with(".wav") || lower.ends_with(".mp3") { &n[..n.len() - 4] } else { n };
        file_safe(n, usize::MAX)
    }

    fn normalize_name(&mut self) {
        let base = self.base_name();
        if !base.is_empty() {
            self.name =
                if self.writes_folder() || self.recipe == Recipe::Project { base } else { format!("{base}.{}", self.format().ext()) };
        }
    }
}

/// The file type and its one setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileFormat {
    Wav { bits: u16 },
    Mp3 { kbps: u32 },
}

impl FileFormat {
    pub fn ext(self) -> &'static str {
        match self {
            FileFormat::Wav { .. } => "wav",
            FileFormat::Mp3 { .. } => "mp3",
        }
    }

    /// "WAV 24-bit", "MP3 320 kbps".
    pub fn label(self) -> String {
        match self {
            FileFormat::Wav { bits } => format!("WAV {bits}-bit"),
            FileFormat::Mp3 { kbps } => format!("MP3 {kbps} kbps"),
        }
    }

    /// Bytes of one stereo file of `frames` at `rate` Hz.
    pub fn bytes(self, frames: u64, rate: f64) -> f64 {
        match self {
            FileFormat::Wav { bits } => frames as f64 * 2.0 * (bits / 8) as f64,
            FileFormat::Mp3 { kbps } => crate::mp3::estimate_bytes(frames, rate, kbps),
        }
    }

    fn write(self, file: std::fs::File, rate: u32, samples: &[f32]) -> std::io::Result<()> {
        match self {
            FileFormat::Wav { bits } => wavgen::encode_wav_pcm(file, rate, 2, bits, samples),
            FileFormat::Mp3 { kbps } => crate::mp3::encode_mp3(file, rate, kbps, samples),
        }
    }
}

/// A file or folder name: path separators, reserved and control characters become "_",
/// cut to "max" characters; empty stays empty.
pub fn file_safe(name: &str, max: usize) -> String {
    let s: String = name.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).take(max).collect();
    s.trim().to_string()
}

/// "NN Name.wav": the 1-based position in the export, two digits, then the track name (60
/// characters at most, "Track" when it has none).
pub fn stem_file_name(index: usize, track_name: &str) -> String {
    let name = file_safe(track_name, 60);
    format!("{:02} {}.wav", index + 1, if name.is_empty() { "Track" } else { &name })
}

/// Bars covered by the export: up to the bar that holds the end of the last clip (at least one).
pub fn export_bars(p: &Project) -> i64 {
    let end: Ticks = p
        .tracks
        .iter()
        .flat_map(|t| t.clips.iter().map(|c| c.start + p.clip_length_ticks(c)).chain(t.midi_clips.iter().map(|c| c.end())))
        .max()
        .unwrap_or(0);
    let tpb = p.ticks_per_bar();
    ((end + tpb - 1) / tpb).max(1)
}

/// The loop region, when it covers any time (it can be exported whether or not looping is on).
pub fn loop_region(p: &Project) -> Option<(Ticks, Ticks)> {
    let tr = &p.transport;
    (tr.loop_end > tr.loop_start && tr.loop_start >= 0).then_some((tr.loop_start, tr.loop_end))
}

/// Where a range starts and ends, without the tail. A loop or marker that isn't there any more
/// is the whole project.
pub fn range_ticks(p: &Project, range: ExportRange) -> (Ticks, Ticks) {
    let tpb = p.ticks_per_bar();
    let picked = match range {
        ExportRange::Project => None,
        ExportRange::Loop => loop_region(p),
        ExportRange::Section(id) => p.section_index(id).map(|i| (p.section_start(i), p.section_start(i) + p.sections[i].length)),
        ExportRange::Bars(a, b) => Some(((a.min(b) - 1) * tpb, a.max(b) * tpb)),
    };
    picked.filter(|(a, b)| b > a).unwrap_or((0, export_bars(p) * tpb))
}

/// A marker's name as the dialog shows it.
fn section_name(s: &dstudio_core::Section) -> &str {
    Some(s.name.trim()).filter(|n| !n.is_empty()).unwrap_or("Marker")
}

/// The bars a range covers, as the dialog shows them: "Bars 1–6", or "Bars 3–4" for a loop
/// from bar 3 to the start of bar 5 (a loop that ends inside a bar counts that bar).
pub fn range_bars_text(p: &Project, range: ExportRange) -> String {
    let tpb = p.ticks_per_bar();
    let (a, b) = range_ticks(p, range);
    let (first, last) = (a / tpb + 1, (b + tpb - 1) / tpb);
    format!("Bars {first}–{}", last.max(first))
}

/// Tracks the stems export renders, in track order. All tracks: every track that is heard
/// ([Project::heard]) and has a clip that plays; soloed returns don't count, since they don't
/// silence the tracks' stems, which are dry. Selected or one track: those with clips, groups with
/// a track that has some, and returns, whether they are muted or not.
pub fn stem_tracks(p: &Project, pick: StemsPick, selected: &[TrackId]) -> Vec<TrackId> {
    let one;
    let picked = match pick {
        StemsPick::AllTracks => {
            let plays = |t: &&dstudio_core::Track| t.clips.iter().any(|c| !c.disabled) || t.midi_clips.iter().any(|c| !c.disabled);
            let heard = p.heard(false);
            return p.tracks.iter().filter(|t| heard(t)).filter(plays).map(|t| t.id).collect();
        }
        StemsPick::Selected => selected,
        StemsPick::Track(id) => {
            one = [id];
            &one
        }
    };
    let has_clips = |t: &dstudio_core::Track| !t.clips.is_empty() || !t.midi_clips.is_empty();
    let sounds = |t: &&dstudio_core::Track| {
        has_clips(t) || p.tracks.iter().any(|c| has_clips(c) && (t.is_return() || p.groups_around(c).any(|g| g.id == t.id)))
    };
    p.tracks.iter().filter(|t| picked.contains(&t.id)).filter(sounds).map(|t| t.id).collect()
}

/// Silences a track of a stem snapshot. Its mute lane goes too: the lane replaces the mute, so
/// it would bring the track back.
fn silence(t: &mut dstudio_core::snapshot::TrackSnapshot) {
    t.mute = true;
    t.automation.retain(|l| l.target != AutomationTarget::Mute);
}

/// The mix with only track `id` sounding, dry: every other track muted and no track routed
/// through a return (no sends, every output on the master), so a stem whose output goes to a
/// return, which is muted here, still plays.
/// For a return track or a group: that bus alone (soloed, even when muted in the mix) and straight
/// into the master, fed by the sends and outputs of every unmuted track as in the mix, upstream
/// returns and groups included (they keep their mix mutes, and the engine doesn't play a bus
/// feeding a soloed one). Every other bus is muted, so the returns it feeds stay out of its render
/// (spec 016).
/// The master's effects are left out: a stem goes back into a mix that has its own.
pub(crate) fn stem_snapshot(mix: &dstudio_core::snapshot::SessionSnapshot, id: TrackId) -> dstudio_core::snapshot::SessionSnapshot {
    let mut snap = mix.clone();
    snap.tracks.retain(|t| !t.is_master);
    if snap.tracks.iter().any(|t| t.track_id == id.0 && t.is_return) {
        // The buses that reach this return through other buses.
        let mut feeds = vec![id.0];
        loop {
            let more: Vec<u64> = snap
                .tracks
                .iter()
                .filter(|t| {
                    t.is_return
                        && !feeds.contains(&t.track_id)
                        && (t.output.is_some_and(|o| feeds.contains(&o)) || t.sends.iter().any(|s| feeds.contains(&s.target)))
                })
                .map(|t| t.track_id)
                .collect();
            if more.is_empty() {
                break;
            }
            feeds.extend(more);
        }
        for t in &mut snap.tracks {
            t.solo = t.track_id == id.0;
            if t.solo {
                t.mute = false;
                t.output = None;
                t.sends.clear();
            } else if t.is_return && !feeds.contains(&t.track_id) {
                silence(t);
            }
        }
        return snap;
    }
    for t in &mut snap.tracks {
        t.solo = false;
        if t.track_id == id.0 {
            t.mute = false;
        } else {
            silence(t);
        }
        t.output = None;
        t.sends.clear();
    }
    snap
}

/// Spec 019: track `id` of a stem snapshot without its effects, at unity volume and centre pan.
pub(crate) fn make_dry(snap: &mut dstudio_core::snapshot::SessionSnapshot, id: TrackId) {
    if let Some(t) = snap.tracks.iter_mut().find(|t| t.track_id == id.0) {
        t.devices.clear();
        t.gain = 1.0;
        t.pan = 0.0;
    }
}

/// Spec 019: the Live devices for track `t`'s effects, or why it is rendered after them instead.
/// Bypassed effects are left out. Trim, width, mono and automation have no place on Live's side,
/// and chains, LFOs and modulated effects no Live device here.
pub(crate) fn live_chain(t: &dstudio_core::Track) -> Result<Vec<crate::live::devices::LiveDevice>, String> {
    if t.trim_db.abs() > 1e-6 || (t.width - 1.0).abs() > 1e-6 || t.mono {
        return Err("its trim, width or mono".into());
    }
    if !t.automation.is_empty() {
        return Err("its automation".into());
    }
    let mut out = Vec::new();
    for d in t.devices.iter().filter(|d| d.enabled) {
        if d.chain.is_some() || dstudio_core::modulation::outputs(d) > 0 {
            return Err("a chain or LFO".into());
        }
        if t.devices.iter().any(|m| m.links.iter().any(|l| l.target == d.id)) {
            return Err(format!("{} is modulated", d.display_name()));
        }
        out.push(crate::live::devices::convert(d)?);
    }
    if out.is_empty() {
        return Err("every effect is bypassed".into());
    }
    Ok(out)
}

/// "3.7 MB • 0:14" for "files" stereo PCM files of "frames" each at "bits".
pub fn estimate_text(frames: u64, rate: f64, bits: u32, files: usize) -> String {
    format_estimate_text(frames, rate, FileFormat::Wav { bits: bits as u16 }, files)
}

/// "3.7 MB • 0:14" for "files" stereo files of "frames" each in `format`.
pub fn format_estimate_text(frames: u64, rate: f64, format: FileFormat, files: usize) -> String {
    let mb = files as f64 * format.bytes(frames, rate) / 1e6;
    let secs = (frames as f64 / rate).round() as u64;
    format!("{mb:.1} MB • {}:{:02}", secs / 60, secs % 60)
}

/// Opens "dir/<stem>.<ext>", or "<stem> 2.<ext>", "<stem> 3.<ext>", … when taken; never an
/// existing file.
pub(crate) fn create_free_file(dir: &Path, stem: &str, ext: &str) -> Result<(PathBuf, std::fs::File), String> {
    (1..1000)
        .find_map(|n| {
            let path = dir.join(if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} {n}.{ext}") });
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(f) => Some(Ok((path, f))),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None,
                Err(e) => Some(Err(e.to_string())),
            }
        })
        .unwrap_or_else(|| Err("no free file name".into()))
}

/// "dir/<name>", or "<name> 2", "<name> 3", … : the first that doesn't exist or is empty.
fn free_folder(dir: &Path, name: &str) -> Result<PathBuf, String> {
    (1..1000)
        .map(|n| dir.join(if n == 1 { name.to_string() } else { format!("{name} {n}") }))
        .find(|p| std::fs::read_dir(p).map_or(true, |mut d| d.next().is_none()))
        .ok_or_else(|| "no free folder name".into())
}

/// DStudio lets MIDI clips overlap on a track and a Live track can't, so overlapping clips are
/// spread over lanes (one Live track each): in start order, each clip takes the first lane that
/// is free at its start. Disabled clips are left out.
pub fn midi_lanes(clips: &[dstudio_core::MidiClip]) -> Vec<Vec<&dstudio_core::MidiClip>> {
    let mut sorted: Vec<&dstudio_core::MidiClip> = clips.iter().filter(|c| !c.disabled).collect();
    sorted.sort_by_key(|c| c.start);
    let mut lanes: Vec<Vec<&dstudio_core::MidiClip>> = Vec::new();
    for c in sorted {
        match lanes.iter_mut().find(|l| l.last().is_some_and(|last| last.end() <= c.start)) {
            Some(lane) => lane.push(c),
            None => lanes.push(vec![c]),
        }
    }
    lanes
}

/// What one render pass writes.
struct Pass {
    /// None: the mix; Some: that track alone.
    track: Option<TrackId>,
    path: PathBuf,
    file: std::fs::File,
}

impl Controller {
    /// The range Mixdown and Stems render: the one picked, unless it is a loop region or a marker
    /// that isn't there any more. A Project export (Live set) always covers the whole arrangement:
    /// its audio has to line up with the clips it places from bar 1.
    pub fn export_range(&self) -> ExportRange {
        let p = self.project();
        match self.export.range {
            _ if self.export.recipe == Recipe::Project => ExportRange::Project,
            ExportRange::Loop if loop_region(p).is_none() => ExportRange::Project,
            ExportRange::Section(id) if p.section_index(id).is_none() => ExportRange::Project,
            range => range,
        }
    }

    /// Where the render starts and how long it runs, in engine frames.
    pub fn export_span(&self) -> (i64, u64) {
        let p = self.project();
        let rate = self.engine.sample_rate();
        let range = self.export_range();
        let (a, b) = range_ticks(p, range);
        let start = p.ticks_to_frames(a, rate);
        if range == ExportRange::Loop {
            return (start, (p.ticks_to_frames(b, rate) - start).max(1) as u64);
        }
        let secs = p.ticks_to_seconds(b) - p.ticks_to_seconds(a) + TAIL_S;
        (start, (secs * rate).round() as u64)
    }

    /// Engine frames in each render.
    pub fn export_frames(&self) -> u64 {
        self.export_span().1
    }

    /// Frames in each Mixdown or Stems file, at `export_rate`.
    pub fn export_out_frames(&self) -> u64 {
        let rate = self.engine.sample_rate().round() as u32;
        let frames = self.export_frames() as usize;
        Resampler::new(rate, self.export.rate).map_or(frames, |r| r.out_frames(frames)) as u64
    }

    pub fn export_set_rate(&mut self, rate48: bool) {
        self.export.rate = if rate48 { 48_000 } else { 44_100 };
        self.ui_dirty = true;
    }

    fn export_stem_tracks(&self) -> Vec<TrackId> {
        stem_tracks(self.project(), self.export.stems, &self.selected_tracks())
    }

    /// Whether a recording pass is running, with a status that says to stop it: a render plays
    /// the live engine from another position with the audio device stopped, which would ruin it.
    fn export_blocked(&mut self) -> bool {
        if self.rec.recording {
            self.set_status("Stop recording before exporting", 4);
        }
        self.rec.recording
    }

    pub fn export_open(&mut self) {
        if self.export_blocked() {
            return;
        }
        let stem = self.project_dir.as_ref().and_then(|d| d.file_stem()).map(|s| s.to_string_lossy().into_owned());
        let base = stem.unwrap_or_else(|| "Untitled".into());
        self.export.default_name = base.clone();
        self.export.auto_name = base.clone();
        self.export.name = base;
        self.export.recipe = Recipe::Mixdown;
        self.export.menu = None;
        if let StemsPick::Track(id) = self.export.stems
            && self.project().track(id).is_none()
        {
            self.export.stems = StemsPick::AllTracks;
        }
        self.export.normalize_name();
        self.export.open = true;
        self.ui_dirty = true;
    }

    /// Close the export dialog, the unsaved-changes prompt and Check for Updates (Close, ×,
    /// Cancel, OK, Escape).
    pub fn dialogs_close(&mut self) {
        self.export.open = false;
        self.export.menu = None;
        self.export.replace = None;
        self.unsaved_open = false;
        self.after_unsaved = None;
        if let Some(crate::live::import::PendingImport::Loaded(job)) = self.pending_import.take() {
            self.release_live_set(*job);
        }
        self.updates_open = false;
        self.undo_history_open = false;
        self.key_change = None;
        self.feedback.open = false;
        self.ui_dirty = true;
    }

    /// Recipe cards: 0 Mixdown, 1 Stems, 2 Project.
    pub fn export_pick_recipe(&mut self, recipe: i32) {
        self.export.recipe = match recipe {
            1 => Recipe::Stems,
            2 => Recipe::Project,
            _ => Recipe::Mixdown,
        };
        self.export.menu = None;
        self.export_follow_auto_name();
        self.ui_dirty = true;
    }

    /// A press on a menu's pill: opens it in place of another, or closes it.
    pub fn export_toggle_menu(&mut self, menu: ExportMenu) {
        self.export.menu = (self.export.menu != Some(menu)).then_some(menu);
        self.ui_dirty = true;
    }

    /// Escape inside the dialog: closes the question about an existing file, or an open menu, and
    /// reports whether there was one.
    pub fn export_close_menu(&mut self) -> bool {
        let open = self.export.replace.take().is_some() || self.export.menu.take().is_some();
        self.ui_dirty |= open;
        open
    }

    /// The open menu's rows.
    fn export_menu_rows(&self, menu: ExportMenu) -> Vec<ChoiceItem> {
        let ui = &self.export;
        let mut rows: Vec<ChoiceItem> = match menu {
            ExportMenu::Tracks => {
                let named = |t: &dstudio_core::Track| if t.name.trim().is_empty() { "Track".into() } else { t.name.trim().into() };
                let tracks = self.project().tracks.iter();
                [
                    ChoiceItem { label: "All individual tracks".into(), checked: ui.stems == StemsPick::AllTracks, ..Default::default() },
                    ChoiceItem {
                        label: "Selected tracks only".into(),
                        checked: ui.stems == StemsPick::Selected,
                        hint: self.selected_track.is_none(),
                        ..Default::default()
                    },
                    menu_line(),
                ]
                .into_iter()
                .chain(tracks.map(|t| ChoiceItem { label: named(t), checked: ui.stems == StemsPick::Track(t.id), ..Default::default() }))
                .collect()
            }
            ExportMenu::Range => self.export_range_rows().into_iter().map(|(row, _)| row).collect(),
            ExportMenu::Effects => [("Render", false), ("Convert to Live devices", true)]
                .map(|(label, convert)| ChoiceItem { label: label.into(), checked: ui.convert_fx == convert, ..Default::default() })
                .to_vec(),
            ExportMenu::Bitrate => crate::mp3::BITRATES
                .map(|kbps| ChoiceItem { label: format!("{kbps} kbps").into(), checked: ui.kbps == kbps, ..Default::default() })
                .to_vec(),
        };
        let mut y = MENU_PAD;
        for row in &mut rows {
            row.y = y;
            row.h = if row.label.is_empty() { MENU_GAP } else { MENU_ROW };
            y += row.h;
        }
        rows
    }

    /// The Range menu's rows, and what each picks (nothing: a line between two groups, or the loop
    /// region while there is none).
    fn export_range_rows(&self) -> Vec<(ChoiceItem, Option<ExportRange>)> {
        let p = self.project();
        let now = self.export_range();
        let item = |label: &str, pick: Option<ExportRange>| {
            let row = ChoiceItem { label: label.into(), checked: pick == Some(now), hint: pick.is_none(), ..Default::default() };
            (row, pick)
        };
        let mut rows = vec![
            item("Full project", Some(ExportRange::Project)),
            item("Loop region", loop_region(p).map(|_| ExportRange::Loop)),
            (menu_line(), None),
        ];
        for s in &p.sections {
            let range = ExportRange::Section(s.id);
            let (mut row, pick) = item(section_name(s), Some(range));
            if !row.checked {
                row.detail = range_bars_text(p, range).into();
            }
            rows.push((row, pick));
        }
        if !p.sections.is_empty() {
            rows.push((menu_line(), None));
        }
        let bars = if matches!(now, ExportRange::Bars(..)) { now } else { ExportRange::Bars(1, export_bars(p)) };
        rows.push(item("Custom bars", Some(bars)));
        rows
    }

    /// A click on row `row` of the open menu.
    pub fn export_pick(&mut self, row: i32) {
        let Some(menu) = self.export.menu.take() else { return };
        self.ui_dirty = true;
        let Ok(row) = usize::try_from(row) else { return };
        match menu {
            ExportMenu::Tracks => {
                let picked = match row {
                    0 => Some(StemsPick::AllTracks),
                    1 => self.selected_track.map(|_| StemsPick::Selected),
                    2 => None,
                    r => self.project().tracks.get(r - 3).map(|t| StemsPick::Track(t.id)),
                };
                self.export.stems = picked.unwrap_or(self.export.stems);
                self.export_follow_auto_name();
            }
            ExportMenu::Range => {
                if let Some((_, Some(range))) = self.export_range_rows().get(row) {
                    self.export.range = *range;
                }
            }
            ExportMenu::Effects => self.export.convert_fx = row == 1,
            ExportMenu::Bitrate => self.export.kbps = crate::mp3::BITRATES.get(row).copied().unwrap_or(self.export.kbps),
        }
    }

    /// The first or the last bar as typed beside "Custom bars".
    pub fn export_set_bar(&mut self, last: bool, text: &str) {
        if let (ExportRange::Bars(a, b), Ok(bar)) = (self.export.range, text.trim().parse::<i64>()) {
            let bar = bar.clamp(1, 9_999);
            self.export.range = if last { ExportRange::Bars(a, bar) } else { ExportRange::Bars(bar, b) };
            self.ui_dirty = true;
        }
    }

    /// Keep the Name field's form in step with what is written ("name.wav" or a folder base),
    /// and rename it after the picked track while it still holds the dialog's own name.
    fn export_follow_auto_name(&mut self) {
        if self.export.base_name() == self.export.auto_name {
            let track = match (self.export.recipe, self.export.stems) {
                (Recipe::Stems, StemsPick::Track(id)) => self.project().track(id).map(|t| t.name.trim().to_string()),
                _ => None,
            };
            let auto = match track {
                Some(t) if !t.is_empty() => file_safe(&format!("{} {t}", self.export.default_name), usize::MAX),
                _ => self.export.default_name.clone(),
            };
            self.export.auto_name = auto.clone();
            self.export.name = auto;
        }
        self.export.normalize_name();
    }

    pub fn export_set_bits(&mut self, bits24: bool) {
        self.export.bits24 = bits24;
        self.ui_dirty = true;
    }

    /// The Format segments: WAV or MP3 (the Name field's ending follows).
    pub fn export_set_mp3(&mut self, mp3: bool) {
        self.export.mp3 = mp3;
        self.export.normalize_name();
        self.ui_dirty = true;
    }

    pub fn export_set_name(&mut self, name: &str) {
        self.export.name = name.to_string();
        self.ui_dirty = true;
    }

    pub fn export_set_dir(&mut self, dir: PathBuf) {
        self.export.dir = dir;
        self.ui_dirty = true;
    }

    /// Render and write the picked recipe: the mixdown as one file, stems as one file per track
    /// (in a "<name> Stems" folder unless one track is picked), or a Live set.
    /// Not while recording; takes of a stopped pass that are still loading join the project first.
    pub fn export_run(&mut self) {
        self.ui_dirty = true;
        if self.export_blocked() {
            return;
        }
        self.land_takes();
        if self.takes_in_flight() {
            self.set_status("The last recording is still loading: export again in a moment", 5);
            return;
        }
        let base = self.export_base();
        let there = match self.export.recipe {
            // Work done on a Live set stays: another one goes beside it.
            Recipe::Project => None,
            _ if self.export.writes_folder() => {
                let dir = self.export.dir.join(format!("{base} Stems"));
                std::fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_some()).then_some(dir)
            }
            _ => Some(self.export.dir.join(format!("{base}.{}", self.export.format().ext()))).filter(|p| p.exists()),
        };
        if there.is_some() {
            self.export.menu = None;
            self.export.replace = there;
        } else {
            self.export_write(Existing::KeepBoth);
        }
    }

    /// The question about a file or folder that is there already: 0 Cancel, 1 Keep both, 2 Replace.
    pub fn export_replace_answer(&mut self, answer: i32) {
        self.ui_dirty = true;
        if self.export.replace.take().is_some() && answer > 0 && !self.export_blocked() {
            self.export_write(if answer == 2 { Existing::Replace } else { Existing::KeepBoth });
        }
    }

    fn export_base(&self) -> String {
        let base = self.export.base_name();
        if base.is_empty() { "Untitled".to_string() } else { base }
    }

    fn export_write(&mut self, existing: Existing) {
        let base = self.export_base();
        let (rate, format) = (self.export.rate, self.export.format());
        let result = match self.export.recipe {
            Recipe::Mixdown => self.export_plan(&self.export.dir.clone(), &[(None, base)], rate, format, existing),
            Recipe::Stems => {
                let tracks = self.export_stem_tracks();
                if tracks.is_empty() {
                    self.set_status("Export failed: no track to export has clips", 6);
                    return;
                }
                if self.export.writes_folder() {
                    let p = self.project();
                    let names: Vec<(Option<TrackId>, String)> = tracks
                        .iter()
                        .enumerate()
                        .map(|(i, id)| {
                            (
                                Some(*id),
                                stem_file_name(i, p.track(*id).map_or("", |t| t.name.as_str())).trim_end_matches(".wav").to_string(),
                            )
                        })
                        .collect();
                    let folder = format!("{base} Stems");
                    match existing {
                        Existing::Replace => Ok(self.export.dir.join(folder)),
                        Existing::KeepBoth => free_folder(&self.export.dir, &folder),
                    }
                    .and_then(|dir| self.export_plan(&dir, &names, rate, format, existing))
                } else {
                    self.export_plan(&self.export.dir.clone(), &[(Some(tracks[0]), base)], rate, format, existing)
                }
            }
            Recipe::Project => self.export_project(&base),
        };
        match result {
            Ok((written, restart)) => {
                self.export.open = false;
                self.export.menu = None;
                self.settings.prefs.export = self.export.prefs();
                self.save_prefs();
                let what = match written.as_slice() {
                    [one] => one.display().to_string(),
                    many => format!("{} files to {}", many.len(), many[0].parent().map_or(String::new(), |d| d.display().to_string())),
                };
                match restart {
                    Ok(()) => self.set_status(format!("Exported {what}"), 4),
                    Err(e) => self.set_status(format!("Exported {what}, but the audio device did not restart: {e}"), 8),
                }
            }
            Err(e) => self.set_status(format!("Export failed: {e}"), 6),
        }
    }

    /// Export › Project: a "<name> Project" folder holding "<name>.als", every track with clips
    /// rendered after its devices into Samples/Processed/Device (Live can't load Device's devices,
    /// so the set sounds like the project), and "Device Export Notes.txt". Instrument tracks keep
    /// their MIDI clips on a second track next to the audio, turned off. The set is checked
    /// against Live's structure before it is written. Returns the set's path.
    /// A failed export removes its folder (it was new or empty), so no half-written project stays.
    fn export_project(&mut self, name: &str) -> Result<(Vec<PathBuf>, Result<(), String>), String> {
        let folder = free_folder(&self.export.dir, &format!("{name} Project"))?;
        let written = self.write_project(name, &folder);
        if written.is_err() {
            let _ = std::fs::remove_dir_all(&folder);
        }
        written
    }

    fn write_project(&mut self, name: &str, folder: &Path) -> Result<(Vec<PathBuf>, Result<(), String>), String> {
        use crate::live::{
            self,
            set::{LiveSet, SetAudioClip, SetContent, SetMidiClip, SetNote, SetTrack},
        };
        const RENDERS: &str = "Samples/Processed/Device";
        let has_clips = |t: &dstudio_core::Track| !t.clips.is_empty() || !t.midi_clips.is_empty();
        // A return with devices is rendered too (its wet sound, since Live can't load the
        // devices), when a track that plays feeds it, directly or through earlier returns (spec
        // 016: returns send only down the list, so one pass in order finds them all).
        let mut fed: Vec<TrackId> = Vec::new();
        for r in self.project().returns() {
            let feeds = |t: &dstudio_core::Track| {
                !t.mute
                    && (has_clips(t) || fed.contains(&t.id))
                    && (t.output == Some(r.id) || t.sends.iter().any(|s| s.target == r.id && s.level > 0.0))
            };
            if self.project().tracks.iter().any(feeds) {
                fed.push(r.id);
            }
        }
        // Spec 019: with Convert to Live devices, a track whose effects all have a Live device keeps
        // them and is rendered before them.
        let mut live: Vec<(TrackId, Vec<crate::live::devices::LiveDevice>)> = Vec::new();
        let mut kept_rendered: Vec<String> = Vec::new();
        if self.export.convert_fx {
            for t in self.project().tracks.iter().filter(|t| !t.is_return() && has_clips(t) && !t.devices.is_empty()) {
                match live_chain(t) {
                    Ok(devs) => live.push((t.id, devs)),
                    Err(why) => kept_rendered.push(format!("{} ({why})", t.name)),
                }
            }
        }
        let dry: Vec<TrackId> = live.iter().map(|(id, _)| *id).collect();
        let rendered: Vec<(TrackId, String)> = self
            .project()
            .tracks
            .iter()
            .filter(|t| if t.is_return() { !t.devices.is_empty() && fed.contains(&t.id) } else { has_clips(t) })
            .enumerate()
            .map(|(i, t)| (t.id, stem_file_name(i, &t.name)))
            .collect();
        let restart = if rendered.is_empty() {
            Ok(())
        } else {
            let files: Vec<(Option<TrackId>, String)> =
                rendered.iter().map(|(id, f)| (Some(*id), f.trim_end_matches(".wav").to_string())).collect();
            // The set records the renders' length and rate as the engine made them.
            let rate = self.engine.sample_rate().round() as u32;
            let bits = if self.export.bits24 { 24 } else { 16 };
            self.export_plan_dry(&folder.join(RENDERS), &files, &dry, rate, FileFormat::Wav { bits })?.1
        };
        let p = self.project();
        let rate = self.engine.sample_rate();
        let frames = self.export_frames();
        let beats = |ticks: i64| ticks as f64 / dstudio_core::PPQ as f64;
        // The renders' length in beats on the tempo map, and the warp markers that keep them unstretched on
        // the set's tempo envelope (none for one tempo).
        let map = p.tempo_map();
        let render_secs = frames as f64 / rate;
        let render_beats = map.ticks_at(render_secs) / dstudio_core::PPQ as f64;
        let markers = live::set::render_markers(&map, render_secs);
        let mut tracks = Vec::new();
        let mut notes = String::new();
        let mut off = Vec::new();
        let mut in_muted_group = Vec::new();
        let returns: Vec<&dstudio_core::Track> = p.returns().collect();
        let (mut clamped, mut pre_sends, mut to_return) = (Vec::new(), Vec::new(), Vec::new());
        // Sends as Live levels, one per return. A rendered track already carries its volume, so
        // a post-fader send keeps its level and a pre-fader one is divided by the volume.
        // A track whose Out is a return plays through that return alone: "Sends Only" plus a
        // full send to it.
        // A return's sends go into later returns (spec 016). None goes into a rendered return:
        // its render already holds everything that feeds it, and its Live return is off.
        let mut return_sends = Vec::new();
        let mut sends_of = |t: &dstudio_core::Track, baked: bool| -> (Vec<f32>, bool) {
            let levels = returns
                .iter()
                .map(|r| {
                    let mut level = 0.0f32;
                    if t.is_return() && rendered.iter().any(|(id, _)| *id == r.id) {
                        return level;
                    }
                    if t.is_return() && t.sends.iter().any(|s| s.target == r.id && s.level > 0.0) {
                        return_sends.push(format!("{} to {}", t.name, r.name));
                    }
                    for s in t.sends.iter().filter(|s| s.target == r.id) {
                        level += if s.pre_fader && baked {
                            pre_sends.push(format!("{} to {}", t.name, r.name));
                            if t.gain > 0.0 { s.level / t.gain } else { 0.0 }
                        } else {
                            s.level
                        };
                    }
                    if t.output == Some(r.id) {
                        to_return.push(format!("{} to {}", t.name, r.name));
                        level += 1.0;
                    }
                    if level > live::set::SEND_RANGE.1 as f32 + 1e-4 {
                        clamped.push(format!("{} to {}", t.name, r.name));
                    }
                    level.min(live::set::SEND_RANGE.1 as f32)
                })
                .collect();
            (levels, t.output.is_some_and(|o| returns.iter().any(|r| r.id == o)))
        };
        let mut rendered_returns = Vec::new();
        for t in &p.tracks {
            let color = t.color.0 as u32 % 70;
            let render = rendered.iter().find(|(id, _)| *id == t.id).map(|(_, f)| f);
            let content = match (render, t.kind) {
                (Some(file), _) => {
                    let path = folder.join(RENDERS).join(file);
                    SetContent::Audio(vec![SetAudioClip {
                        name: t.name.clone(),
                        start: 0.0,
                        length: render_beats,
                        relative_path: format!("{RENDERS}/{file}"),
                        absolute_path: path.display().to_string(),
                        file_size: std::fs::metadata(&path).map_or(0, |m| m.len()),
                        frames,
                        sample_rate: rate.round() as u32,
                        markers: markers.clone(),
                    }])
                }
                // Live sets don't carry groups yet: a group without a render is an empty audio track.
                (None, dstudio_core::TrackKind::Audio | dstudio_core::TrackKind::Group) => SetContent::Audio(Vec::new()),
                (None, dstudio_core::TrackKind::Instrument) => SetContent::Midi(Vec::new()),
                // A return without a render is a Live return track only (below); the master is the set's own.
                (None, dstudio_core::TrackKind::Return | dstudio_core::TrackKind::Master) => continue,
            };
            if t.is_return() {
                // The return's wet sound as audio, next to the (turned off) Live return. It
                // carries the return's sends into later returns that aren't rendered (spec 016);
                // the render holds its volume, so a pre-fader send is divided by it.
                rendered_returns.push(t.name.clone());
                let (sends, _) = sends_of(t, true);
                tracks.push(SetTrack {
                    name: format!("{} (rendered)", t.name),
                    color,
                    on: !t.mute,
                    volume: 1.0,
                    pan: 0.0,
                    sends,
                    sends_only: false,
                    content,
                    devices: Vec::new(),
                });
                continue;
            }
            if t.mute {
                off.push(t.name.clone());
            }
            // A rendered track already carries its volume and pan; one rendered before its effects
            // (spec 019) doesn't, and Live's mixer and devices take them.
            let devices = live.iter().find(|(id, _)| *id == t.id).map(|(_, d)| d.clone()).unwrap_or_default();
            let baked = render.is_some() && devices.is_empty();
            let (volume, pan) = if baked { (1.0, 0.0) } else { (t.gain, t.pan) };
            let (sends, to_a_return) = sends_of(t, baked);
            // A muted group silences what its tracks play into it, not their sends.
            let group_muted = p.groups_around(t).any(|g| g.mute);
            if group_muted {
                in_muted_group.push(t.name.clone());
            }
            let sends_only = to_a_return || group_muted;
            tracks.push(SetTrack { name: t.name.clone(), color, on: !t.mute, volume, pan, sends, sends_only, content, devices });
            if render.is_some() && !t.midi_clips.is_empty() {
                for (k, lane) in midi_lanes(&t.midi_clips).iter().enumerate() {
                    let clips = lane
                        .iter()
                        .map(|c| SetMidiClip {
                            name: c.name.clone(),
                            start: beats(c.start),
                            length: beats(c.length),
                            notes: if c.pattern.is_some() { c.notes.clone() } else { c.tiled_notes() }
                                .iter()
                                .filter(|n| n.start >= 0 && n.start < c.length && n.length > 0)
                                .map(|n| SetNote {
                                    pitch: n.pitch.min(127),
                                    time: beats(n.start),
                                    duration: beats(n.length.min(c.length - n.start)),
                                    velocity: n.velocity.clamp(1, 127),
                                    muted: n.muted,
                                })
                                .collect(),
                        })
                        .collect();
                    let label = if k == 0 { format!("{} (MIDI)", t.name) } else { format!("{} (MIDI {})", t.name, k + 1) };
                    tracks.push(SetTrack {
                        name: label,
                        color,
                        on: false,
                        volume: t.gain,
                        pan: t.pan,
                        sends: Vec::new(),
                        sends_only: false,
                        content: SetContent::Midi(clips),
                        devices: Vec::new(),
                    });
                }
            }
        }
        let tr = &p.transport;
        let set = LiveSet {
            bpm: tr.bpm,
            tempo: live::set::tempo_envelope(&map),
            numerator: tr.time_signature.numerator as u32,
            denominator: tr.time_signature.denominator as u32,
            loop_on: tr.loop_enabled,
            loop_start: beats(tr.loop_start),
            loop_length: beats(tr.loop_end - tr.loop_start),
            tracks,
            // A rendered return's Live return is turned off, or its sends would sound twice.
            returns: returns
                .iter()
                .map(|r| live::set::SetReturn {
                    name: r.name.clone(),
                    color: r.color.0 as u32 % 70,
                    on: !r.mute && !rendered.iter().any(|(id, _)| *id == r.id),
                    volume: r.gain,
                    pan: r.pan,
                    pre: false,
                    // A rendered return's sends are on its "(rendered)" track.
                    sends: if rendered.iter().any(|(id, _)| *id == r.id) { Vec::new() } else { sends_of(r, false).0 },
                })
                .collect(),
        };
        let xml = live::set::to_xml(&set);
        live::set::mark_project(folder).map_err(|e| e.to_string())?;
        live::set::validate(&xml, Some(folder)).map_err(|e| format!("the Live set failed its structure check: {e}"))?;
        let als = folder.join(format!("{name}.als"));
        let bytes = live::set::gzip(&xml).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        std::fs::write(&als, bytes).map_err(|e| e.to_string())?;
        let group_losses = live::set::group_losses(p);
        let _ = writeln!(notes, "Exported from Device for Ableton Live 11 or later.\n");
        if rendered.is_empty() {
            let _ = writeln!(notes, "No track has clips, so the set has empty tracks only.");
        } else {
            let _ = writeln!(
                notes,
                "Live can't load Device's instruments and effects, so {} rendered as audio after {} devices, into {RENDERS}.{}",
                if rendered.len() == 1 { "1 track was".to_string() } else { format!("{} tracks were", rendered.len()) },
                if rendered.len() == 1 { "its" } else { "their" },
                if group_losses.is_empty() { " The set sounds like the Device project." } else { "" }
            );
            let _ = writeln!(notes, "Instrument tracks keep their MIDI clips on a second track next to the audio, turned off.");
        }
        if self.export.convert_fx {
            let names: Vec<String> = live
                .iter()
                .filter_map(|(id, devs)| {
                    let t = p.track(*id)?;
                    Some(format!("{} ({})", t.name, devs.iter().map(|d| d.name).collect::<Vec<_>>().join(", ")))
                })
                .collect();
            if names.is_empty() {
                let _ = writeln!(
                    notes,
                    "\nConvert to Live devices: no track's effects all have a Live device, so every track was rendered after its effects."
                );
            } else {
                let _ = writeln!(
                    notes,
                    "\nThese tracks were rendered before their effects, which are Live devices with the same settings on the track, and Live's mixer has their volume and pan: {}.",
                    names.join("; ")
                );
            }
            if !kept_rendered.is_empty() {
                let _ = writeln!(notes, "Rendered after their effects instead: {}.", kept_rendered.join("; "));
            }
            let clamped: Vec<String> = live.iter().flat_map(|(_, d)| d.iter().flat_map(|d| d.clamped.clone())).collect();
            if !clamped.is_empty() {
                let _ = writeln!(notes, "Settings outside Live's range were set to its limit: {}.", clamped.join("; "));
            }
        }
        if !off.is_empty() {
            let _ = writeln!(notes, "\nMuted in Device, so turned off in the set: {}.", off.join(", "));
        }
        let groups: Vec<&str> = p.tracks.iter().filter(|t| t.is_group()).map(|t| t.name.as_str()).collect();
        if !groups.is_empty() {
            let _ = writeln!(
                notes,
                "\nGroup tracks ({}) are empty audio tracks in the set, and their tracks play straight into the main track.",
                groups.join(", ")
            );
            if !group_losses.is_empty() {
                let _ = writeln!(
                    notes,
                    "What these groups did to their tracks is missing, so the set sounds different: {}.",
                    group_losses.join("; ")
                );
            }
            if !in_muted_group.is_empty() {
                let _ = writeln!(notes, "In a muted group, so set to Sends Only: {}.", in_muted_group.join(", "));
            }
        }
        let not_carried =
            if live.is_empty() { "automation and device settings" } else { "automation, and the settings of rendered devices" };
        let _ = writeln!(notes, "\nNot carried over: {not_carried}. Track colours are not matched to Live's palette.");
        if !returns.is_empty() {
            let names: Vec<&str> = returns.iter().map(|r| r.name.as_str()).collect();
            let _ = writeln!(
                notes,
                "\nReturn tracks ({}) are Live return tracks with their volume and pan, and every track keeps its sends. Tracks are rendered dry, so the returns are fed inside Live.",
                names.join(", ")
            );
            if !rendered_returns.is_empty() {
                let _ = writeln!(
                    notes,
                    "Returns with devices ({}) were also rendered as audio, on a track named \"<return> (rendered)\", and their Live return track is turned off so nothing sounds twice. To use your own effect instead, put it on the return, turn the return on and delete the rendered track.",
                    rendered_returns.join(", ")
                );
            }
            if !to_return.is_empty() {
                let _ = writeln!(notes, "Out set to a return, so set to Sends Only with a full send in Live: {}.", to_return.join(", "));
            }
            if !return_sends.is_empty() {
                let _ = writeln!(
                    notes,
                    "Sends between return tracks are Live return sends at the same level (a rendered return's audio track carries them, and none goes into a rendered return): {}.",
                    return_sends.join(", ")
                );
            }
            if !pre_sends.is_empty() {
                let _ = writeln!(
                    notes,
                    "Pre-fader sends became post-fader sends with the level raised or lowered by the track's volume (the render already carries it), and follow the track's pan: {}.",
                    pre_sends.join(", ")
                );
            }
            if !clamped.is_empty() {
                let _ = writeln!(notes, "Sends above 0 dB were set to 0 dB, Live's maximum: {}.", clamped.join(", "));
            }
        }
        std::fs::write(folder.join("Device Export Notes.txt"), notes).map_err(|e| e.to_string())?;
        Ok((vec![als], restart))
    }

    /// Opens every destination file first (never an existing one: `existing` says what happens to
    /// those), then renders and writes each pass at `rate` Hz. Returns the written files and the device restart result, which does not
    /// undo them.
    fn export_plan(
        &mut self,
        dir: &Path,
        files: &[(Option<TrackId>, String)],
        rate: u32,
        format: FileFormat,
        existing: Existing,
    ) -> Result<(Vec<PathBuf>, Result<(), String>), String> {
        let (written, restarted) = self.export_plan_dry(dir, files, &[], rate, format)?;
        if existing == Existing::KeepBoth {
            return Ok((written, restarted));
        }
        // The render went into a new file beside the old one, so a failed one leaves that as it was.
        let mut paths = Vec::with_capacity(written.len());
        for (new, (_, stem)) in written.into_iter().zip(files) {
            let path = dir.join(format!("{stem}.{}", format.ext()));
            if new != path {
                std::fs::rename(&new, &path).map_err(|e| format!("{}: {e}", path.display()))?;
            }
            paths.push(path);
        }
        Ok((paths, restarted))
    }

    /// [Self::export_plan], with the tracks in `dry` rendered before their effects, at unity
    /// volume and centre pan (spec 019).
    fn export_plan_dry(
        &mut self,
        dir: &Path,
        files: &[(Option<TrackId>, String)],
        dry: &[TrackId],
        rate: u32,
        format: FileFormat,
    ) -> Result<(Vec<PathBuf>, Result<(), String>), String> {
        let (start, frames) = self.export_span();
        let frames = frames as usize;
        let engine_rate = self.engine.sample_rate().round() as u32;
        let resampler = Resampler::new(engine_rate, rate).ok_or_else(|| format!("can't convert {engine_rate} Hz to {rate} Hz"))?;
        // WAV sizes are 32-bit: refuse before rendering rather than after.
        if let FileFormat::Wav { bits } = format
            && resampler.out_frames(frames) as u64 * 2 * (bits / 8) as u64 > (u32::MAX - 36) as u64
        {
            return Err("too long for a WAV file (4 GB limit)".into());
        }
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let mut passes = Vec::with_capacity(files.len());
        for (track, stem) in files {
            match create_free_file(dir, stem, format.ext()) {
                Ok((path, file)) => passes.push(Pass { track: *track, path, file }),
                Err(e) => {
                    for p in &passes {
                        let _ = std::fs::remove_file(&p.path);
                    }
                    return Err(e);
                }
            }
        }
        let paths: Vec<PathBuf> = passes.iter().map(|p| p.path.clone()).collect();
        let (written, restarted) = self.render_passes(passes, dry, start, frames, rate, &resampler, format);
        match (written, restarted) {
            (Ok(()), restarted) => Ok((paths, restarted)),
            (Err(e), restarted) => {
                for p in &paths {
                    let _ = std::fs::remove_file(p);
                }
                Err(match restarted {
                    Ok(()) => e,
                    Err(r) => format!("{e}; the audio device also did not restart: {r}"),
                })
            }
        }
    }

    /// Plays `frames` of the arrangement from engine frame `start` once per pass (no loop, no
    /// click) and writes it as a stereo `format` file at `out_rate` Hz, converted by `resampler` when the
    /// engine runs at another rate. The audio device is paused for the renders; transport, mutes
    /// and the device are restored afterwards.
    fn render_passes(
        &mut self,
        passes: Vec<Pass>,
        dry: &[TrackId],
        start: i64,
        frames: usize,
        out_rate: u32,
        resampler: &Resampler,
        format: FileFormat,
    ) -> (Result<(), String>, Result<(), String>) {
        let rate = self.engine.sample_rate();
        let restore = self.project().ticks_to_frames(self.playhead_ticks(), rate);
        let solo_passes = passes.iter().any(|p| p.track.is_some());
        let e = self.engine.clone();
        let was_running = e.device_running();
        if was_running && let Err(err) = e.stop_device() {
            return (Err(err.to_string()), Ok(()));
        }
        let metronome_was = std::mem::replace(&mut self.metronome_on, false);
        self.sync_loop_and_click();
        let mix = self.current_snapshot();
        let written = (|| {
            for pass in passes {
                if let Some(id) = pass.track {
                    let mut snap = stem_snapshot(&mix, id);
                    if dry.contains(&id) {
                        make_dry(&mut snap, id);
                    }
                    e.publish(&snap).map_err(|e| e.to_string())?;
                } else if solo_passes {
                    e.publish(&mix).map_err(|e| e.to_string())?;
                }
                // Aligned to the timeline: plugin latency would otherwise shift the file late.
                let out = offline::render_aligned(&e, start, frames, |_| Ok(())).map_err(|e| match e {
                    OfflineError::Failed(why) => why,
                    OfflineError::Cancelled => "cancelled".into(),
                })?;
                e.stop().map_err(|e| e.to_string())?;
                let converted = resampler.process(&out, 2);
                format.write(pass.file, out_rate, &converted).map_err(|e| e.to_string())?;
            }
            Ok::<(), String>(())
        })();
        let _ = e.stop();
        if solo_passes {
            self.publish();
        }
        let _ = e.seek(restore);
        self.metronome_on = metronome_was;
        self.sync_loop_and_click();
        let restarted = if was_running { e.start_device().map_err(|e| e.to_string()) } else { Ok(()) };
        (written, restarted)
    }

    /// Edit › Undo History rows: "Open Project" (the state before any edit), then every edit in
    /// sentence case like the Undo and Redo items, undone ones last. State 0 applied, 1
    /// current, 2 undone.
    fn undo_history_rows(&self) -> Vec<crate::UndoHistoryRow> {
        let depth = self.doc.undo_depth();
        let state = |i: usize| {
            if i < depth {
                0
            } else if i == depth {
                1
            } else {
                2
            }
        };
        let base =
            crate::UndoHistoryRow { number: 1, label: "Open Project".into(), date: "—".into(), time: "—".into(), state: state(0) };
        let steps = self.doc.history_steps().into_iter().enumerate().map(|(i, (label, made))| {
            let made = chrono::DateTime::<chrono::Local>::from(made);
            crate::UndoHistoryRow {
                number: i as i32 + 2,
                label: dstudio_core::history::sentence_case(label).into(),
                date: made.format("%b %-d, %Y").to_string().into(),
                time: made.format("%-I:%M:%S %p").to_string().into(),
                state: state(i + 1),
            }
        });
        std::iter::once(base).chain(steps).collect()
    }

    /// Undo History: undo or redo until row `row` (0 = Open Project) is the current state.
    pub fn undo_history_travel(&mut self, row: i32) {
        let target = row.max(0) as usize;
        while self.doc.undo_depth() > target && self.doc.can_undo() {
            let depth = self.doc.undo_depth();
            self.undo();
            if self.doc.undo_depth() == depth {
                break;
            }
        }
        while self.doc.undo_depth() < target && self.doc.can_redo() {
            let depth = self.doc.undo_depth();
            self.redo();
            if self.doc.undo_depth() == depth {
                break;
            }
        }
        self.ui_dirty = true;
    }

    /// File › New Project: ask first when the project has unsaved changes.
    pub fn new_project_request(&mut self) {
        if self.has_unsaved_work() {
            self.after_unsaved = None;
            self.unsaved_open = true;
            self.ui_dirty = true;
        } else {
            self.new_project();
        }
    }

    /// The unsaved-changes prompt was answered with Save or Don't Save: go on with what asked.
    pub fn unsaved_continue(&mut self) {
        use crate::live::import::PendingImport;
        match self.pending_import.take() {
            Some(PendingImport::File(file)) => {
                self.dialogs_close();
                self.import_live_set(file);
            }
            Some(PendingImport::Loaded(job)) => self.apply_live_set(*job),
            None => match self.after_unsaved.take() {
                Some(AfterUnsaved::Open(dir)) => {
                    self.dialogs_close();
                    self.open_or_forget(&dir);
                }
                Some(AfterUnsaved::Quit) => {
                    self.dialogs_close();
                    self.quit_confirmed = true;
                }
                None => self.new_project(),
            },
        }
    }

    /// The window was asked to close (close button, ⌘Q, Alt-F4). True when it may close now;
    /// otherwise the unsaved-changes prompt opens, and Save or Don't Save then quits.
    pub fn close_request(&mut self) -> bool {
        if self.quit_confirmed || !self.has_unsaved_work() {
            self.quit_confirmed = true;
            return true;
        }
        if !self.unsaved_open {
            self.after_unsaved = Some(AfterUnsaved::Quit);
            self.unsaved_open = true;
            self.ui_dirty = true;
        }
        false
    }

    pub fn new_project(&mut self) {
        self.dialogs_close();
        self.stop_return();
        for ea in self.drain_engine_assets() {
            let _ = self.engine.release_asset(ea);
        }
        self.project_dir = None;
        self.view = Default::default();
        self.replace_project(Project::default());
    }

    pub(crate) fn push_dialogs(&self, s: &Studio) {
        self.push_ask(s);
        s.set_export_open(self.export.open);
        s.set_unsaved_open(self.unsaved_open);
        s.set_relink_open(self.relink.open);
        if self.relink.open {
            let rows: Vec<crate::RelinkRow> =
                self.relink.rows.iter().map(|r| crate::RelinkRow { name: r.name.as_str().into(), was: r.was.as_str().into() }).collect();
            s.set_relink_rows(std::rc::Rc::new(slint::VecModel::from(rows)).into());
            s.set_relink_note(self.relink.note.as_str().into());
            s.set_relink_searching(self.relink.searching);
        }
        s.set_updates_open(self.updates_open);
        s.set_key_change_open(self.key_change.is_some());
        s.set_crash_open(self.autosave.crash.is_some());
        if let Some(crash) = &self.autosave.crash {
            s.set_crash_text(crash.message().into());
            s.set_crash_decline(crash.decline_label().into());
        }
        s.set_mcp_ask_open(self.mcp.asking.is_some());
        s.set_mcp_ask_app(self.mcp.asking.as_ref().map(|(app, _)| app.as_str()).unwrap_or("").into());
        if let Some(k) = &self.key_change {
            s.set_key_change_text(k.message().into());
        }
        s.set_app_version(env!("CARGO_PKG_VERSION").into());
        s.set_undo_history_open(self.undo_history_open);
        s.set_undo_history_current(self.doc.undo_depth() as i32);
        if self.undo_history_open {
            sync_model(&self.undo_history_model, self.undo_history_rows());
        }
        use slint::Model as _;
        let recent = &self.settings.prefs.recent_projects;
        let names = s.get_recent_projects();
        let unchanged = names.row_count() == recent.len()
            && recent.iter().enumerate().all(|(i, p)| names.row_data(i).is_some_and(|n| n == recent_name(p)));
        if !unchanged {
            let rows: Vec<slint::SharedString> = recent.iter().map(|p| recent_name(p).into()).collect();
            s.set_recent_projects(slint::ModelRc::new(slint::VecModel::from(rows)));
        }
        if !self.export.open {
            return;
        }
        // Project renders stay at the engine rate and WAV; Mixdown and Stems use the picked ones.
        let format = if self.export.recipe == Recipe::Project {
            FileFormat::Wav { bits: if self.export.bits24 { 24 } else { 16 } }
        } else {
            self.export.format()
        };
        let (frames, rate) = if self.export.recipe == Recipe::Project {
            (self.export_frames(), self.engine.sample_rate())
        } else {
            (self.export_out_frames(), self.export.rate as f64)
        };
        let p = self.project();
        let stems = self.export.recipe == Recipe::Stems;
        let files = if stems { self.export_stem_tracks().len() } else { stem_tracks(p, StemsPick::AllTracks, &[]).len() };
        s.set_export_recipe(match self.export.recipe {
            Recipe::Mixdown => 0,
            Recipe::Stems => 1,
            Recipe::Project => 2,
        });
        s.set_export_bits24(self.export.bits24);
        s.set_export_rate48(self.export.rate == 48_000);
        s.set_export_mp3(self.export.mp3);
        s.set_export_kbps_label(format!("{} kbps", self.export.kbps).into());
        s.set_export_recipe_text(self.export.format().label().into());
        let plural = if files == 1 { "file" } else { "files" };
        let kind = if self.export.mp3 { "MP3" } else { "WAV" };
        s.set_export_stems_text(format!("{files} {kind} {plural}").into());
        s.set_export_files_text(format!("{files} {plural}").into());
        let range = self.export_range();
        s.set_export_bars_text(range_bars_text(p, range).into());
        s.set_export_range_label(match range {
            ExportRange::Project => "Full project".into(),
            ExportRange::Loop => "Loop region".into(),
            ExportRange::Section(id) => p.section_index(id).map_or("Marker", |i| section_name(&p.sections[i])).into(),
            ExportRange::Bars(..) => "Custom bars".into(),
        });
        let (first, last) = if let ExportRange::Bars(a, b) = range { (a, b) } else { (0, 0) };
        s.set_export_first_bar(first as i32);
        s.set_export_last_bar(last as i32);
        s.set_export_fx_label(if self.export.convert_fx { "Convert to Live devices" } else { "Render" }.into());
        s.set_export_menu(self.export.menu.map_or(0, |m| m as i32 + 1));
        if let Some(menu) = self.export.menu {
            let rows = self.export_menu_rows(menu);
            s.set_export_menu_h(rows.last().map_or(0.0, |r| r.y + r.h) + MENU_PAD);
            sync_model(&self.export_menu_model, rows);
        }
        s.set_export_replace_open(self.export.replace.is_some());
        if let Some(path) = &self.export.replace {
            let name = |p: &Path| p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned());
            let more = if self.export.writes_folder() { " Replacing overwrites the stems with the same names." } else { "" };
            let text = format!("“{}” is already in “{}”.{more}", name(path), name(&self.export.dir));
            s.set_export_replace_text(text.into());
        }
        s.set_export_name(self.export.name.clone().into());
        s.set_export_name_label(if self.export.writes_folder() { "Folder" } else { "Name" }.into());
        s.set_export_dir(self.export.dir.display().to_string().into());
        s.set_export_estimate(format_estimate_text(frames, rate, format, if stems { files } else { 1 }).into());
        let tracks_label = match self.export.stems {
            StemsPick::AllTracks => "All individual tracks".to_string(),
            StemsPick::Selected => "Selected tracks only".to_string(),
            StemsPick::Track(id) => p.track(id).map(|t| t.name.trim()).filter(|n| !n.is_empty()).unwrap_or("Track").to_string(),
        };
        s.set_export_tracks_label(tracks_label.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_stay_in_the_folder_an_older_version_made() {
        let home = std::env::temp_dir().join(format!("dstudio-export-home-{}", std::process::id()));
        assert_eq!(default_export_dir(&home), home.join("Music").join("Device Exports"));
        let old = home.join("Music").join("DStudio Exports");
        std::fs::create_dir_all(&old).unwrap();
        assert_eq!(default_export_dir(&home), old);
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn stem_snapshot_is_dry_and_solo() {
        use dstudio_core::{Track, TrackKind, TrackSend};
        let mut p = Project::default();
        p.tracks.clear();
        let ret = Track::new(TrackId(2), TrackKind::Return, "Return A", dstudio_core::ColorIndex(0));
        let mut a = Track::new(TrackId(1), TrackKind::Audio, "Audio", dstudio_core::ColorIndex(0));
        a.output = Some(ret.id);
        a.sends.push(TrackSend::new(ret.id));
        p.tracks = vec![a, ret];
        let (mix, _) = dstudio_core::snapshot::build(&p, 48000.0, &Default::default());
        assert_eq!(mix.tracks[0].output, Some(2));
        let s = stem_snapshot(&mix, TrackId(1));
        assert!(s.tracks.iter().all(|t| t.output.is_none() && t.sends.is_empty() && !t.solo));
        assert!(!s.tracks[0].mute && s.tracks[1].mute);
    }

    #[test]
    fn a_return_stem_is_that_return_alone_fed_by_the_mix() {
        use dstudio_core::{Track, TrackKind, TrackSend};
        let mut p = Project::default();
        let ra = Track::new(TrackId(2), TrackKind::Return, "Return A", dstudio_core::ColorIndex(0));
        let mut rb = Track::new(TrackId(3), TrackKind::Return, "Return B", dstudio_core::ColorIndex(0));
        rb.mute = true;
        let mut a = Track::new(TrackId(1), TrackKind::Audio, "Audio", dstudio_core::ColorIndex(0));
        a.solo = true;
        a.output = Some(ra.id);
        a.sends.push(TrackSend::new(rb.id));
        let mut quiet = Track::new(TrackId(4), TrackKind::Audio, "Muted", dstudio_core::ColorIndex(0));
        quiet.mute = true;
        p.tracks = vec![a, quiet, ra, rb];
        let (mix, _) = dstudio_core::snapshot::build(&p, 48000.0, &Default::default());
        // Return B is muted in the mix: its stem still plays it, and only it.
        let s = stem_snapshot(&mix, TrackId(3));
        let by_id = |id: u64| s.tracks.iter().find(|t| t.track_id == id).unwrap();
        assert!(by_id(3).solo && !by_id(3).mute, "the return is soloed and plays");
        assert!(by_id(2).mute && !by_id(2).solo, "the other return is silent");
        assert!(!by_id(1).solo && !by_id(1).mute && by_id(4).mute, "tracks keep their mutes, solos are cleared");
        assert_eq!((by_id(1).output, by_id(1).sends.len()), (Some(2), 1), "sends and outputs stay as in the mix");
    }

    /// Spec 016: a return's render includes the returns and groups that feed it (with their mix
    /// mutes) and leaves out the returns it feeds.
    #[test]
    fn a_return_stem_keeps_what_feeds_it_and_drops_what_it_feeds() {
        use dstudio_core::{Track, TrackKind, TrackSend};
        let mut p = Project::default();
        let mut g = Track::new(TrackId(5), TrackKind::Group, "Group", dstudio_core::ColorIndex(0));
        g.sends.push(TrackSend::new(TrackId(3)));
        let mut ra = Track::new(TrackId(2), TrackKind::Return, "Return A", dstudio_core::ColorIndex(0));
        ra.sends.push(TrackSend::new(TrackId(3)));
        let mut rb = Track::new(TrackId(3), TrackKind::Return, "Return B", dstudio_core::ColorIndex(0));
        rb.sends.push(TrackSend::new(TrackId(4)));
        let rc = Track::new(TrackId(4), TrackKind::Return, "Return C", dstudio_core::ColorIndex(0));
        let other = Track::new(TrackId(6), TrackKind::Return, "Return D", dstudio_core::ColorIndex(0));
        p.tracks = vec![g, ra, rb, rc, other];
        let (mix, _) = dstudio_core::snapshot::build(&p, 48000.0, &Default::default());
        let s = stem_snapshot(&mix, TrackId(3));
        let state = |id: u64| s.tracks.iter().find(|t| t.track_id == id).map(|t| (t.solo, t.mute)).unwrap();
        assert_eq!(state(3), (true, false), "Return B soloed");
        assert_eq!((state(2), state(5)), ((false, false), (false, false)), "Return A and the group feed it");
        assert_eq!((state(4), state(6)), ((false, true), (false, true)), "Return C (fed by B) and D are out");
    }

    #[test]
    fn estimate_matches_the_reference_readout() {
        // 6 bars at 120 BPM + tail, 44.1 kHz, 24-bit → "3.7 MB • 0:14".
        assert_eq!(estimate_text(14 * 44_100, 44_100.0, 24, 1), "3.7 MB • 0:14");
        assert_eq!(estimate_text(14 * 44_100, 44_100.0, 24, 2), "7.4 MB • 0:14");
    }

    #[test]
    fn the_file_length_follows_the_picked_rate() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, Project::default());
        let engine_rate = c.engine.sample_rate().round() as usize;
        assert_eq!(c.export.rate, 44_100, "until another one is picked");
        let frames = c.export_frames() as usize;
        assert_eq!(c.export_out_frames() as usize, (frames * 44_100).div_ceil(engine_rate), "{frames} frames at {engine_rate} Hz");
        c.export_set_rate(true);
        assert_eq!(c.export_out_frames() as usize, (frames * 48_000).div_ceil(engine_rate));
    }

    /// An export over a file that is there asks first; the choices come back in the next session.
    #[test]
    fn an_existing_file_is_replaced_only_when_told_to_and_the_choices_are_kept() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, Project::default());
        let dir = std::env::temp_dir().join(format!("dstudio-export-replace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Untitled.wav");
        std::fs::write(&path, b"mine").unwrap();
        let mine = || std::fs::read(&path).unwrap() == b"mine";
        let files = || std::fs::read_dir(&dir).unwrap().count();
        c.export.restore(&ExportPrefs { bits16: true, rate: 48_000, kbps: 7, dir: dir.to_str().map(str::to_string), ..Default::default() });
        assert_eq!((c.export.bits24, c.export.rate, c.export.kbps), (false, 48_000, MP3_KBPS), "a bitrate that isn't offered is left out");
        c.export_open();
        c.export_run();
        assert!(c.export.replace.is_some() && mine());
        assert!(c.export_close_menu() && c.export.open, "Escape leaves the dialog open");
        c.export_run();
        c.export_replace_answer(1);
        assert!(!c.export.open && mine() && files() == 2, "{:?}", c.status_message());
        c.export_open();
        c.export_run();
        c.export_replace_answer(2);
        assert!(!mine() && files() == 2, "{:?}", c.status_message());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(c.settings.prefs.export, c.export.prefs());
    }

    #[test]
    fn a_mixdown_exports_as_mp3_with_the_picked_rate_and_length() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, Project::default());
        let dir = std::env::temp_dir().join(format!("dstudio-mp3-export-{}", std::process::id()));
        c.export_open();
        c.export_set_dir(dir.clone());
        c.export_set_mp3(true);
        assert_eq!((c.export.name.as_str(), c.export.format()), ("Untitled.mp3", FileFormat::Mp3 { kbps: 320 }));
        c.export_toggle_menu(ExportMenu::Bitrate);
        c.export_pick(2);
        assert_eq!(c.export.format().label(), "MP3 192 kbps");
        c.export_set_rate(false);
        let frames = c.export_out_frames();
        c.export_run();
        let path = dir.join("Untitled.mp3");
        let info = c.engine.load_file(&path);
        let _ = std::fs::remove_dir_all(&dir);
        let info = info.unwrap_or_else(|e| panic!("{e:?}; status {:?}", c.status_message()));
        assert_eq!(info.source_sample_rate.round() as u32, 44_100);
        // Loaded at the engine rate: the 44.1 kHz frames converted back.
        let back = (info.frames as f64 * 44_100.0 / c.engine.sample_rate()).round() as u64;
        assert!(back.abs_diff(frames) <= 1, "{back} frames back, {frames} written");
        c.export_set_mp3(false);
        assert_eq!(c.export.name, "Untitled.wav", "the ending follows the format");
    }

    #[test]
    fn overlapping_midi_clips_get_their_own_lanes() {
        use dstudio_core::MidiClip;
        let bar = 4 * dstudio_core::PPQ;
        let clips = [MidiClip::empty(0, 2 * bar), MidiClip::empty(bar, bar), MidiClip::empty(2 * bar, bar), MidiClip::empty(bar, 3 * bar)];
        let lanes = midi_lanes(&clips);
        let starts: Vec<Vec<i64>> = lanes.iter().map(|l| l.iter().map(|c| c.start / bar).collect()).collect();
        assert_eq!(starts, vec![vec![0, 2], vec![1], vec![1]]);
        assert!(lanes.iter().all(|l| l.windows(2).all(|w| w[0].end() <= w[1].start)));
        let off = [MidiClip::empty(0, bar), MidiClip { disabled: true, ..MidiClip::empty(0, bar) }];
        assert_eq!(midi_lanes(&off).iter().map(Vec::len).collect::<Vec<_>>(), vec![1]);
    }

    #[test]
    fn stem_files_are_numbered_and_safe() {
        assert_eq!(stem_file_name(0, "Bass"), "01 Bass.wav");
        assert_eq!(stem_file_name(11, " Vox/Lead: 2 "), "12 Vox_Lead_ 2.wav");
        assert_eq!(stem_file_name(2, ""), "03 Track.wav");
        assert_eq!(stem_file_name(0, &"x".repeat(80)).len(), "01 .wav".len() + 60);
    }

    #[test]
    fn all_tracks_skips_unheard_and_empty_tracks() {
        let mut p = Project::default();
        let (a, b) = (p.tracks[0].id, p.tracks[1].id);
        assert!(stem_tracks(&p, StemsPick::AllTracks, &[]).is_empty(), "no clips, no stems");
        p.tracks[1].midi_clips.push(dstudio_core::MidiClip::empty(0, 4 * dstudio_core::PPQ));
        assert_eq!(stem_tracks(&p, StemsPick::AllTracks, &[]), vec![b]);
        assert_eq!(stem_tracks(&p, StemsPick::Selected, &[a]), vec![]);
        assert_eq!(stem_tracks(&p, StemsPick::Track(b), &[]), vec![b]);
        p.tracks[1].mute = true;
        assert!(stem_tracks(&p, StemsPick::AllTracks, &[]).is_empty(), "muted tracks are not heard");
        assert_eq!(stem_tracks(&p, StemsPick::Track(b), &[]), vec![b], "a picked track renders even when muted");
    }

    #[test]
    fn a_soloed_return_is_not_a_stem_and_does_not_hide_the_tracks() {
        use dstudio_core::{ColorIndex, Track, TrackKind};
        let mut p = Project::default();
        let b = p.tracks[1].id;
        p.tracks[1].midi_clips.push(dstudio_core::MidiClip::empty(0, 4 * dstudio_core::PPQ));
        let r = TrackId(p.alloc_id());
        let mut ret = Track::new(r, TrackKind::Return, "Return A", ColorIndex(9));
        ret.solo = true;
        p.tracks.push(ret);
        assert_eq!(stem_tracks(&p, StemsPick::AllTracks, &[]), vec![b]);
        assert_eq!(stem_tracks(&p, StemsPick::Selected, &[r, b]), vec![b, r], "picked with the tracks, in track order");
        p.tracks[1].midi_clips.clear();
        assert!(stem_tracks(&p, StemsPick::Track(r), &[]).is_empty(), "nothing can reach it");
    }

    /// The tracks of a project with one note each, a group with two members, a loose track, one
    /// whose only clip is disabled and a return, in that order (ids 1 to 6; the group is 1).
    fn grouped_project() -> Project {
        use dstudio_core::{MidiClip, Note, PPQ, Track, TrackKind};
        let mut p = Project::default();
        let track = |id: u64, kind: TrackKind, output: Option<u64>| {
            let mut t = Track::new(TrackId(id), kind, &format!("Track {id}"), dstudio_core::ColorIndex(0));
            t.output = output.map(TrackId);
            if kind == TrackKind::Instrument {
                let mut c = MidiClip::empty(0, 4 * PPQ);
                c.id = dstudio_core::ClipId(100 + id);
                c.notes.push(Note { id: 1, pitch: 60, start: 0, length: PPQ, velocity: 110, muted: false });
                t.midi_clips.push(c);
            }
            t
        };
        p.tracks = vec![
            track(1, TrackKind::Group, None),
            track(2, TrackKind::Instrument, Some(1)),
            track(3, TrackKind::Instrument, Some(1)),
            track(4, TrackKind::Instrument, None),
            track(5, TrackKind::Instrument, None),
            track(6, TrackKind::Return, None),
        ];
        p.tracks[4].midi_clips[0].disabled = true;
        p
    }

    /// Puts the group of [grouped_project] into another group, which it returns.
    fn nest(p: &mut Project) -> &mut dstudio_core::Track {
        p.tracks[0].output = Some(TrackId(7));
        p.tracks.insert(5, dstudio_core::Track::new(TrackId(7), dstudio_core::TrackKind::Group, "Outer", dstudio_core::ColorIndex(0)));
        &mut p.tracks[5]
    }

    /// Whether a new engine plays anything of `snap` in its first tenth of a second.
    fn sounds(snap: &dstudio_core::snapshot::SessionSnapshot) -> bool {
        let e = dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap();
        e.publish(snap).unwrap();
        let out = offline::render_aligned(&e, 0, 4_800, |_| Ok(())).map_err(|_| "render").unwrap();
        out.iter().any(|s| s.abs() > 1e-3)
    }

    fn mute_lane() -> dstudio_core::automation::AutomationLane {
        dstudio_core::automation::AutomationLane {
            target: dstudio_core::AutomationTarget::Mute,
            enabled: true,
            points: vec![dstudio_core::automation::AutoPoint { time: 0, value: 0.0, curve: 0.0 }],
        }
    }

    /// All tracks: exactly the tracks the engine lets through in the mix, group solos and mutes
    /// included.
    #[test]
    fn all_tracks_stems_are_the_tracks_the_engine_plays() {
        type Setup = fn(&mut Project);
        let cases: [(&str, Setup, &[u64]); 12] = [
            ("nothing soloed", |_| {}, &[2, 3, 4]),
            ("group soloed", |p| p.tracks[0].solo = true, &[2, 3]),
            ("group muted", |p| p.tracks[0].mute = true, &[4]),
            ("group soloed and muted", |p| (p.tracks[0].solo, p.tracks[0].mute) = (true, true), &[]),
            ("member soloed", |p| p.tracks[1].solo = true, &[2]),
            ("group and member soloed", |p| (p.tracks[0].solo, p.tracks[1].solo) = (true, true), &[2]),
            ("group and loose track soloed", |p| (p.tracks[0].solo, p.tracks[3].solo) = (true, true), &[4]),
            ("group soloed, member muted", |p| (p.tracks[0].solo, p.tracks[2].mute) = (true, true), &[2]),
            ("group in a group muted", |p| nest(p).mute = true, &[4]),
            ("group in a group soloed", |p| nest(p).solo = true, &[2, 3]),
            (
                "inner of two groups soloed",
                |p| {
                    nest(p);
                    p.tracks[0].solo = true;
                },
                &[2, 3],
            ),
            (
                "muted, but a mute lane plays it",
                |p| {
                    p.tracks[3].mute = true;
                    p.tracks[3].automation.push(mute_lane());
                },
                &[2, 3, 4],
            ),
        ];
        for (what, setup, expect) in cases {
            let mut p = grouped_project();
            setup(&mut p);
            let ids = |v: Vec<TrackId>| v.into_iter().map(|t| t.0).collect::<Vec<_>>();
            let played = p.tracks.iter().map(|t| t.id).filter(|id| {
                let mut one = p.clone();
                one.tracks.iter_mut().filter(|t| t.id != *id).for_each(|t| t.midi_clips.clear());
                sounds(&dstudio_core::snapshot::build(&one, 48_000.0, &Default::default()).0)
            });
            assert_eq!(ids(played.collect()), expect, "{what}: the engine");
            assert_eq!(ids(stem_tracks(&p, StemsPick::AllTracks, &[])), expect, "{what}: the stems");
        }
    }

    /// A mute lane replaces the mute switch in the engine, so it could bring a track back into
    /// another track's stem.
    #[test]
    fn a_mute_lane_does_not_play_a_track_into_another_stem() {
        let mut p = grouped_project();
        p.tracks[1].midi_clips.clear();
        p.tracks[2].midi_clips.clear();
        p.tracks[3].automation.push(mute_lane());
        let mix = dstudio_core::snapshot::build(&p, 48_000.0, &Default::default()).0;
        assert!(sounds(&stem_snapshot(&mix, TrackId(4))), "its own stem");
        assert!(!sounds(&stem_snapshot(&mix, TrackId(2))), "an empty track's stem");
    }

    /// Stems go back into a mix that has the master's effects, and a group's stem is the group.
    #[test]
    fn a_stem_leaves_out_the_master_and_a_group_can_be_one() {
        let mut p = grouped_project();
        nest(&mut p);
        let fx = dstudio_core::builtin::find("compressor").unwrap().instantiate();
        p.master.devices.push(fx);
        let mix = dstudio_core::snapshot::build(&p, 48_000.0, &Default::default()).0;
        assert!(mix.tracks.iter().any(|t| t.is_master));
        for id in [4, 1, 7] {
            let stem = stem_snapshot(&mix, TrackId(id));
            assert!(sounds(&stem) && stem.tracks.iter().all(|t| !t.is_master), "track {id}");
        }
        assert_eq!(stem_tracks(&p, StemsPick::Selected, &[TrackId(7), TrackId(1), TrackId(6)]), [1, 7, 6].map(TrackId));
        p.tracks[1].midi_clips.clear();
        p.tracks[2].midi_clips.clear();
        assert!(stem_tracks(&p, StemsPick::Track(TrackId(7)), &[]).is_empty(), "no clips inside");
    }

    /// Exporting renders on the live engine: it must not run into a pass, and a take that is
    /// still loading belongs in the file.
    #[test]
    fn an_export_leaves_a_recording_pass_alone_and_waits_for_its_takes() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, Project::default());
        let dir = std::env::temp_dir().join(format!("dstudio-export-recording-{}", std::process::id()));
        c.rec.policy = crate::recording::InputPolicy::InjectedOnly;
        let track = c.project().tracks[1].id;
        c.toggle_arm(track);
        c.export_open();
        c.export_set_dir(dir.clone());
        let half = c.engine.sample_rate() as usize / 2;
        let play = |c: &Controller| c.engine.render_offline(&mut vec![0f32; half * 2]).unwrap();
        c.start_recording();
        assert!(c.rec.recording, "{:?}", c.status_message());
        c.engine.midi_inject(0x90, 60, 100).unwrap();
        play(&c);
        c.export_run();
        let status = c.status_message().map(str::to_string);
        play(&c);
        c.engine.midi_inject(0x80, 60, 0).unwrap();
        play(&c);
        c.stop_recording();
        let notes: Vec<(i64, i64)> = c.project().tracks[1].midi_clips.iter().flat_map(|c| &c.notes).map(|n| (n.start, n.length)).collect();
        // Half a second is one beat at 120 BPM.
        assert_eq!(notes, [(0, 2 * dstudio_core::PPQ)], "the held note is recorded whole");
        assert!(!dir.exists(), "nothing was exported");
        assert_eq!(status.as_deref(), Some("Stop recording before exporting"));
        assert!(c.export.open, "the dialog stays for another try");

        // A stopped pass whose take is still loading.
        c.rec.loading_takes += 1;
        c.pending_jobs += 1;
        let midi = crate::recording::recorded_note(&c);
        let done = crate::controller::JobResult::Recorded { doc_epoch: c.doc_epoch, takes: Vec::new(), midi, punch: None, rec_loop: None };
        c.jobs_tx.send(done).unwrap();
        c.export_run();
        let exported = dir.join("Untitled.wav").exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((c.project().tracks[1].midi_clips.len(), exported), (2, true), "{:?}", c.status_message());
    }

    #[test]
    fn pcm24_round_trips() {
        let path = std::env::temp_dir().join(format!("dstudio-pcm24-{}.wav", std::process::id()));
        let s = [0.0f32, 0.5, -0.5, 0.999];
        wavgen::write_wav_pcm(&path, 48_000, 2, 24, &s).unwrap();
        let (rate, ch, back) = wavgen::read_wav(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!((rate, ch, back.len()), (48_000, 2, 4));
        assert!(s.iter().zip(&back).all(|(a, b)| (a - b).abs() < 1e-6));
    }

    #[test]
    fn empty_project_exports_one_bar() {
        assert_eq!(export_bars(&Project::default()), 1);
    }

    #[test]
    fn the_range_text_counts_the_bars_the_loop_touches() {
        let mut p = Project::default();
        let tpb = p.ticks_per_bar();
        p.tracks[1].midi_clips.push(dstudio_core::MidiClip::empty(0, 6 * tpb));
        assert_eq!(range_bars_text(&p, ExportRange::Project), "Bars 1–6");
        p.transport.loop_start = 2 * tpb;
        p.transport.loop_end = 4 * tpb;
        assert_eq!(range_bars_text(&p, ExportRange::Loop), "Bars 3–4");
        p.transport.loop_end = 4 * tpb + 1;
        assert_eq!(range_bars_text(&p, ExportRange::Loop), "Bars 3–5", "a loop that ends inside a bar counts it");
        p.transport.loop_end = p.transport.loop_start;
        assert_eq!(loop_region(&p), None);
        assert_eq!(range_bars_text(&p, ExportRange::Loop), "Bars 1–6", "no loop region: the full project");
    }

    #[test]
    fn the_loop_range_renders_the_loop_exactly_and_falls_back_without_one() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut p = Project::default();
        let tpb = p.ticks_per_bar();
        p.transport.loop_start = 2 * tpb;
        p.transport.loop_end = 4 * tpb;
        let mut c = Controller::new(engine, p);
        let rate = c.engine.sample_rate();
        let full = c.export_span();
        assert_eq!(full.0, 0);
        c.export_toggle_menu(ExportMenu::Range);
        c.export_pick(1);
        assert!(c.export.menu.is_none(), "picking closes the menu");
        assert_eq!(c.export_range(), ExportRange::Loop);
        c.export_pick_recipe(2);
        assert_eq!((c.export_range(), c.export_span()), (ExportRange::Project, full), "a Live set always covers the whole project");
        c.export_pick_recipe(0);
        assert_eq!(c.export_range(), ExportRange::Loop, "the pick comes back with Mixdown");
        let p = c.project();
        let (start, frames) = c.export_span();
        assert_eq!(start, p.ticks_to_frames(2 * tpb, rate));
        assert_eq!(frames as i64, p.ticks_to_frames(4 * tpb, rate) - start, "no tail on a loop");
        c.export_toggle_menu(ExportMenu::Range);
        assert!(c.export_close_menu() && c.export.menu.is_none());
        assert!(!c.export_close_menu(), "nothing left to close");
        // A project without a loop region (an old file, say) renders the full project.
        let mut p = c.project().clone();
        p.transport.loop_end = p.transport.loop_start;
        let mut c = Controller::new(c.engine.clone(), p);
        c.export_toggle_menu(ExportMenu::Range);
        c.export_pick(1);
        assert_eq!((c.export_range(), c.export_span()), (ExportRange::Project, full));
    }

    #[test]
    fn a_marker_or_typed_bars_can_be_exported() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut p = Project::default();
        let tpb = p.ticks_per_bar();
        let section =
            |id: u64, name: &str, bars: i64| dstudio_core::Section { id: SectionId(id), name: name.into(), color: 0, length: bars * tpb };
        p.sections = vec![section(900, "Intro", 4), section(901, " ", 8)];
        let mut c = Controller::new(engine, p);
        let rate = c.engine.sample_rate();
        // Full project, Loop region, a line, the two markers, a line, Custom bars.
        c.export_toggle_menu(ExportMenu::Range);
        let rows = c.export_menu_rows(ExportMenu::Range);
        assert_eq!((rows[4].label.as_str(), rows[4].detail.as_str()), ("Marker", "Bars 5–12"));
        c.export_pick(4);
        assert_eq!(c.export_range(), ExportRange::Section(SectionId(901)));
        let bars = |c: &Controller, n: i64| ((c.project().ticks_to_seconds(n * tpb) + TAIL_S) * rate).round() as u64;
        assert_eq!(c.export_span(), (c.project().ticks_to_frames(4 * tpb, rate), bars(&c, 8)), "its bars and the tail");
        c.export_toggle_menu(ExportMenu::Range);
        c.export_pick(6);
        c.export_set_bar(true, "2");
        c.export_set_bar(false, "3");
        c.export_set_bar(false, "x");
        assert_eq!(range_bars_text(c.project(), c.export_range()), "Bars 2–3", "in either order");
        assert_eq!(c.export_span(), (c.project().ticks_to_frames(tpb, rate), bars(&c, 2)));
    }
}
