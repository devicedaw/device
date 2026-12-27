//! Undo and redo are exact for every edit, whatever came before it: random commands from fixed
//! seeds, and the edits whose undo depends on something an earlier edit took away.

use dstudio_core::chord::{Modifier, Quality};
use dstudio_core::*;
use std::time::{Duration, Instant};

const SEEDS: u64 = 32;
const COMMANDS_PER_SEED: usize = 120;

fn assert_same(got: &Project, want: &Project, what: &str) {
    // Undo keeps the ids it handed out, so that they are never used twice.
    if (Project { next_id: want.next_id, ..got.clone() }) == *want {
        return;
    }
    let lines = |p: &Project| serde_json::to_string_pretty(p).unwrap().lines().map(str::to_owned).collect::<Vec<_>>();
    let (g, w) = (lines(got), lines(want));
    let at = g.iter().zip(&w).position(|(a, b)| a != b).unwrap_or(0);
    let around = |v: &[String]| v[at.saturating_sub(4).min(v.len())..(at + 4).min(v.len())].join("\n");
    panic!("{what}\n--- got\n{}\n--- want\n{}", around(&g), around(&w));
}

fn asset() -> Asset {
    let absolute_path = "/nonexistent/t.wav".into();
    Asset { id: AssetId(0), relative_path: None, absolute_path, sample_rate: 48_000.0, channels: 2, frames: 480_000 }
}

fn device(id: &str) -> Device {
    builtin::find(id).unwrap().instantiate()
}

/// xorshift64: the same commands on every run and platform.
struct Rng(u64);

impl Rng {
    /// 0..n.
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 16) % n.max(1) as u64) as usize
    }

    fn flip(&mut self) -> bool {
        self.below(2) == 0
    }

    /// 0..=1 in steps that JSON stores exactly.
    fn unit(&mut self) -> f32 {
        self.below(65) as f32 / 64.0
    }

    /// A sixteenth in the first four bars.
    fn time(&mut self) -> Ticks {
        self.below(64) as Ticks * PPQ / 4
    }

    fn pick<T: Clone>(&mut self, from: &[T]) -> Option<T> {
        (!from.is_empty()).then(|| from[self.below(from.len())].clone())
    }

    fn notes(&mut self) -> Vec<Note> {
        let n = self.below(6) as u32;
        (1..=n)
            .map(|id| Note {
                id,
                pitch: self.below(128) as u8,
                start: self.time(),
                length: 1 + self.time(),
                velocity: 1 + self.below(127) as u8,
                muted: false,
            })
            .collect()
    }

    /// Any command, aimed at what `p` holds; many are refused, which must leave `p` alone. None
    /// when `p` has nothing for the kind of command drawn.
    fn command(&mut self, p: &Project) -> Option<Command> {
        match self.below(10) {
            0 | 1 => self.track_command(p),
            2 => self.song_command(p),
            3 | 4 => self.clip_command(p),
            5 => self.midi_command(p),
            6..=8 => self.device_command(p),
            _ => {
                // Later commands often aim at what earlier ones changed, and a refused one rolls
                // the batch back.
                let commands = (0..3).filter_map(|_| self.pick(&[0, 1, 2, 3]).and_then(|k| self.single(p, k))).collect();
                Some(Command::Batch { label: "Batch".into(), commands })
            }
        }
    }

    fn single(&mut self, p: &Project, kind: usize) -> Option<Command> {
        match kind {
            0 => self.track_command(p),
            1 => self.clip_command(p),
            2 => self.midi_command(p),
            _ => self.device_command(p),
        }
    }

    fn track_command(&mut self, p: &Project) -> Option<Command> {
        let ids: Vec<TrackId> = p.tracks.iter().map(|t| t.id).collect();
        // The master takes some of these edits and refuses the others.
        let track = if self.below(8) == 0 { TrackId::MASTER } else { self.pick(&ids)? };
        Some(match self.below(15) {
            0 => {
                let kind = self.pick(&[TrackKind::Audio, TrackKind::Instrument, TrackKind::Return, TrackKind::Group])?;
                Command::AddTrack { index: None, track: Track::new(TrackId(0), kind, "New", ColorIndex(1)) }
            }
            1 => Command::AddTrack { index: None, track: p.track_copy(track, true)? },
            2 | 3 => Command::RemoveTrack { track },
            4 => Command::MoveTrack { track, index: self.below(ids.len()) },
            5 => Command::ReplaceTrack { track: Track { name: "Replaced".into(), ..p.track(track)?.clone() } },
            6 => Command::SetTrackGain { track, gain: self.unit() },
            7 => Command::SetTrackArm { track, arm: self.flip() },
            8 => {
                let returns: Vec<TrackId> = p.returns().map(|t| t.id).collect();
                Command::SetSends { track, sends: self.pick(&returns).map(TrackSend::new).into_iter().collect() }
            }
            9 => Command::SetTrackOutput { track, output: if self.flip() { self.pick(&ids) } else { None } },
            10 => {
                let source = self.pick(&ids)?;
                let input = self.flip().then(|| PluginInput { track: source, output: 1 + self.below(3) as u16 });
                Command::SetTrackPluginInput { track, input }
            }
            _ => {
                let target = self.pick(&[AutomationTarget::Volume, AutomationTarget::Pan, AutomationTarget::Mute])?;
                let mut lane = AutomationLane::new(target.clone());
                lane.points = (0..self.below(4)).map(|i| AutoPoint { time: i as Ticks * PPQ, value: 0.5, curve: 0.0 }).collect();
                // The master or the first track, which so gets several lanes.
                let track = if self.below(5) > 0 { ids.first().copied() } else { None };
                Command::SetAutomationLane { track, target, lane: (self.below(3) > 0).then_some(lane) }
            }
        })
    }

    fn song_command(&mut self, p: &Project) -> Option<Command> {
        let sections: Vec<SectionId> = p.sections.iter().map(|s| s.id).collect();
        Some(match self.below(9) {
            0 | 1 => {
                let section = Section { id: SectionId(0), name: "Verse".into(), color: 1, length: PPQ * (1 + self.below(8) as Ticks) };
                Command::InsertSection { index: Some(self.below(5)), section }
            }
            2 => Command::RemoveSection { section: self.pick(&sections)? },
            3 => Command::MoveSection { section: self.pick(&sections)?, index: self.below(sections.len()) },
            4 => Command::SetTempo { bpm: 60.0 + self.below(100) as f64, at: self.flip().then(|| self.time()) },
            5 => {
                let point =
                    |i: usize, r: &mut Rng| TempoPoint { time: i as Ticks * 4 * PPQ, bpm: 60.0 + r.below(100) as f64, ramp: r.flip() };
                Command::SetTempoMap { points: (0..self.below(4)).map(|i| point(i, self)).collect(), bpm: None }
            }
            7 => {
                let chord = |i: usize, r: &mut Rng| ChordEvent {
                    start: i as Ticks * 4 * PPQ,
                    length: PPQ * (1 + r.below(4) as Ticks),
                    chord: Chord::new(r.below(12) as u8, Quality::Minor, Modifier::FlatSeven),
                };
                Command::SetChords { chords: (0..self.below(4)).map(|i| chord(i, self)).collect() }
            }
            6 => Command::SetTimeSignature { numerator: 1 + self.below(12) as u8, denominator: 1 << self.below(5) },
            _ => {
                let start = self.time();
                Command::SetLoop { enabled: self.flip(), start, end: start + 1 + self.time() }
            }
        })
    }

    fn clip_command(&mut self, p: &Project) -> Option<Command> {
        let assets: Vec<AssetId> = p.assets.iter().map(|a| a.id).collect();
        let tracks: Vec<TrackId> = p.tracks.iter().map(|t| t.id).collect();
        let clips: Vec<Clip> = p.tracks.iter().flat_map(|t| t.clips.iter().cloned()).collect();
        let kind = self.below(14);
        if kind < 6 {
            return Some(match kind {
                0 | 1 => Command::AddAsset { asset: asset() },
                2 => Command::RemoveAsset { asset: self.pick(&assets)? },
                _ => {
                    let clip = Clip {
                        id: ClipId(0),
                        asset: self.pick(&assets)?,
                        name: "Clip".into(),
                        start: self.time(),
                        source_offset: self.below(1000) as u64,
                        source_length: 1 + self.below(400_000) as u64,
                        gain: 1.0,
                        warp: Default::default(),
                        disabled: self.flip(),
                        clip_loop: None,
                        fades: Default::default(),
                        takes: vec![],
                        comp: vec![],
                    };
                    Command::AddClip { track: self.pick(&tracks)?, clip }
                }
            });
        }
        let c = self.pick(&clips)?;
        let clip = c.id;
        Some(match kind {
            6 => Command::RemoveClip { clip },
            7 => Command::MoveClip { clip, track: self.pick(&tracks)?, start: self.time() },
            8 => {
                let (source_offset, source_length) = (self.below(300_000) as u64, self.below(300_000) as u64);
                Command::TrimClip { clip, start: self.time(), source_offset, source_length }
            }
            9 | 10 => {
                let at = c.start + self.below(p.clip_length_ticks(&c) as usize) as Ticks;
                Command::SplitClip { clip, at, new_id: ClipId(0) }
            }
            11 => {
                let mut warp = c.warp.clone();
                match self.below(3) {
                    0 => warp.enabled = !warp.enabled,
                    1 => warp.reverse = !warp.reverse,
                    _ => warp.speed = 0.5 + self.unit() as f64,
                }
                Command::SetClipWarp { clip, warp, label: "Warp".into() }
            }
            12 => {
                let start = self.time();
                let l = AudioLoop { on: self.flip(), start, end: start + 1 + self.time(), length: 1 + self.time() };
                Command::SetClipLoop { clip, clip_loop: self.flip().then_some(l) }
            }
            _ => Command::SetClipFades { clip, fades: ClipFades { fade_in: self.time(), fade_out: self.time(), ..Default::default() } },
        })
    }

    fn midi_command(&mut self, p: &Project) -> Option<Command> {
        let tracks: Vec<TrackId> = p.tracks.iter().map(|t| t.id).collect();
        let clips: Vec<MidiClip> = p.tracks.iter().flat_map(|t| t.midi_clips.iter().cloned()).collect();
        let kind = self.below(9);
        if kind < 2 {
            let clip = MidiClip { notes: self.notes(), ..MidiClip::empty(self.time(), 1 + self.time()) };
            return Some(Command::AddMidiClip { track: self.pick(&tracks)?, clip });
        }
        let c = self.pick(&clips)?;
        let clip = c.id;
        Some(match kind {
            2 => Command::RemoveMidiClip { clip },
            3 => Command::MoveMidiClip { clip, track: self.pick(&tracks)?, start: self.time() },
            4 => Command::ResizeMidiClip { clip, start: self.time(), length: 1 + self.time() },
            5 => Command::SetMidiNotes { clip, notes: self.notes() },
            6 => {
                let pattern = StepPattern::from_notes(&c.notes, c.length, StepRows::Pads);
                Command::SetStepPattern { clip, pattern: c.pattern.is_none().then_some(pattern) }
            }
            7 => {
                let start = self.time();
                let l = midi::ClipLoop { on: self.flip(), start, end: start + PPQ + self.time(), span: 0 };
                Command::SetMidiLoop { clip, clip_loop: self.flip().then_some(l), length: 1 + self.time() }
            }
            _ => {
                // Often close to the start, where a part is too short to loop.
                let within = if self.flip() { c.length } else { c.length.min(PPQ / 8) };
                Command::SplitClip { clip, at: c.start + self.below(within as usize) as Ticks, new_id: ClipId(0) }
            }
        })
    }

    fn device_command(&mut self, p: &Project) -> Option<Command> {
        const EFFECTS: [&str; 5] = ["compressor", "delay", "gate", modulation::LFO_ID, modulation::RACK_ID];
        let tracks: Vec<TrackId> = p.with_master().map(|t| t.id).collect();
        let devices: Vec<Device> = p.with_master().flat_map(|t| t.devices.iter().cloned()).collect();
        let track = self.pick(&tracks)?;
        let kind = self.below(18);
        if kind < 5 {
            let mut new = device(self.pick(&EFFECTS)?);
            let there = &p.track(track)?.devices;
            let head = self.pick(there).filter(modulation::is_rack);
            let index = match &head {
                Some(h) => there.iter().position(|d| d.id == h.id)? + 1,
                None => self.below(there.len() + 1),
            };
            new.chain = head.map(|h| h.id);
            return Some(Command::AddDevice { track, index: Some(index), device: new });
        }
        if kind == 5 {
            let instrument = self.pick(&["sampler-steam", "drum-rack"])?;
            return Some(Command::SetInstrumentPlugin { track, device: self.flip().then(|| device(instrument)) });
        }
        let d = self.pick(&devices)?;
        let device_id = d.id;
        Some(match kind {
            6 | 7 => Command::RemoveDevice { device: device_id },
            8 | 9 => Command::MoveDevice { device: device_id, track, index: self.below(4) },
            10 => Command::ReplaceDevice { device: device_id, with: device(self.pick(&EFFECTS)?) },
            11 | 12 => Command::SetDeviceSidechain { device: device_id, source: self.flip().then_some(track) },
            13 | 14 => {
                let head = self.pick(&devices)?.id;
                Command::SetDeviceChain { device: device_id, chain: d.chain.is_none().then_some(head) }
            }
            15 => {
                let target = self.pick(&devices)?;
                let param = self.pick(builtin::def_of(&target)?.params)?;
                let link = ModLink {
                    slot: self.below(3) as u8,
                    target: target.id,
                    param: ModParam::Builtin(param.id.into()),
                    min: -self.unit(),
                    max: self.unit(),
                };
                Command::AddModLink { source: device_id, index: None, link }
            }
            16 => Command::RemoveModLink { source: device_id, index: 0 },
            _ => {
                let q = self.pick(builtin::def_of(&d)?.params)?;
                Command::SetDeviceParam { device: device_id, param: q.id.into(), value: q.min + (q.max - q.min) * self.unit() }
            }
        })
    }
}

#[test]
fn random_edits_undo_and_redo_exactly() {
    for seed in 1..=SEEDS {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut doc = Document::new(Project::default());
        // Every edit is its own step, so that each state can be compared.
        doc.coalesce_window = Duration::ZERO;
        let start = Instant::now();
        let mut states = vec![doc.project().clone()];
        for step in 0..COMMANDS_PER_SEED {
            let Some(cmd) = rng.command(doc.project()) else { continue };
            let what = format!("seed {seed}, step {step}: {cmd:?}");
            let before = states.last().unwrap();
            if doc.execute_at(cmd, start + Duration::from_secs(step as u64)).is_err() {
                assert_same(doc.project(), before, &format!("a refused edit changed the project, {what}"));
                continue;
            }
            let after = doc.project().clone();
            doc.undo().unwrap_or_else(|e| panic!("undo failed ({e}), {what}"));
            assert_same(doc.project(), before, &format!("undo, {what}"));
            doc.redo().unwrap_or_else(|e| panic!("redo failed ({e}), {what}"));
            assert_same(doc.project(), &after, &format!("redo, {what}"));
            states.push(after);
        }
        let saved = serde_json::to_string(doc.project()).unwrap();
        assert_same(&serde_json::from_str(&saved).unwrap(), doc.project(), &format!("JSON round trip, seed {seed}"));
        // The whole history, there and back.
        for (i, want) in states.iter().enumerate().rev().skip(1) {
            assert!(doc.undo().unwrap(), "seed {seed}: a step is missing");
            assert_same(doc.project(), want, &format!("undo to state {i}, seed {seed}"));
        }
        assert!(!doc.can_undo());
        for (i, want) in states.iter().enumerate().skip(1) {
            assert!(doc.redo().unwrap(), "seed {seed}: a step is missing");
            assert_same(doc.project(), want, &format!("redo to state {i}, seed {seed}"));
        }
    }
}

/// The source track of a sidechain is deleted, then the sidechain is changed: undo brings back
/// the deleted source's id, and then the track itself.
#[test]
fn a_sidechain_from_a_deleted_track_comes_back() {
    let mut d = Document::new(Project::default());
    let (key, own) = (d.project().tracks[0].id, d.project().tracks[1].id);
    d.execute(Command::AddDevice { track: own, index: None, device: device("compressor") }, Origin::User).unwrap();
    let comp = d.project().track(own).unwrap().devices[0].id;
    d.execute(Command::SetDeviceSidechain { device: comp, source: Some(key) }, Origin::User).unwrap();
    let with_source = d.project().clone();
    d.execute(Command::RemoveTrack { track: key }, Origin::User).unwrap();
    let without = d.project().clone();

    let clear = Command::SetDeviceSidechain { device: comp, source: None };
    let refused = Command::SetTrackMute { track: key, mute: true };
    let batch = Command::Batch { label: "Refused".into(), commands: vec![clear.clone(), refused] };
    assert_eq!(d.execute(batch, Origin::User), Err(EditError::TrackNotFound(key)), "rolls back");
    assert_same(d.project(), &without, "a refused batch");

    d.execute(clear, Origin::User).unwrap();
    d.undo().unwrap();
    assert_same(d.project(), &without, "undo of the sidechain change");
    d.redo().unwrap();
    assert_eq!(d.project().device(comp).unwrap().sidechain, None);
    d.undo().unwrap();
    d.undo().unwrap();
    assert_same(d.project(), &with_source, "undo of the track removal");
}

/// A chain head goes before its member does: undo brings back the member, which names a head that
/// isn't there, and then the head.
#[test]
fn a_chain_member_left_without_its_head_comes_back() {
    let mut d = Document::new(Project::default());
    let track = d.project().tracks[0].id;
    d.execute(Command::AddDevice { track, index: None, device: device(modulation::RACK_ID) }, Origin::User).unwrap();
    let head = d.project().tracks[0].devices[0].id;
    let member = Device { chain: Some(head), ..device("compressor") };
    d.execute(Command::AddDevice { track, index: None, device: member }, Origin::User).unwrap();
    let member = d.project().tracks[0].devices[1].id;
    let chain = d.project().clone();

    d.execute(Command::RemoveDevice { device: head }, Origin::User).unwrap();
    let headless = d.project().clone();
    for edit in [Command::SetDeviceChain { device: member, chain: None }, Command::RemoveDevice { device: member }] {
        d.execute(edit, Origin::User).unwrap();
        d.undo().unwrap();
        assert_same(d.project(), &headless, "undo of an edit to the member");
    }
    d.undo().unwrap();
    assert_same(d.project(), &chain, "undo of the head's removal");
}
