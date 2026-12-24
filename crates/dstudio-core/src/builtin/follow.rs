//! Follow: a note effect. Whatever keys are played, the instrument behind it
//! gets chords, a melody or a bass line that fit the song's chord.
//!
//! The chords come from the Chords row, or are read from what the MIDI tracks
//! play ([`harmonies`]). The engine gets them as two parameters with a lane
//! each ([`lanes`]): `chord` packs root, bass and scale, `tones` the chord's
//! notes. [`play`] works out the same notes without the engine, for the card's
//! strip and for Flatten; engine/src/devices/follow.cpp is the other half of
//! this contract and explains what the keys do.

use super::arpeggiator::{self, PATTERNS, Press};
use super::*;
use crate::automation::AutomationTarget;
use crate::chord::{Chord, ChordEvent, Quality, chords_in, sounding_notes_of};
use crate::controllers::Controller;
use crate::device::PluginKind;
use crate::midi::{MidiClip, Note};
use crate::model::{Project, ProjectKey, Ticks, Track, TrackKind};
use crate::scale::ScaleKey;

pub const ID: &str = "follow";
pub const PLAYS: &[&str] = &["Chord", "Melody", "Bass"];
pub const STARTS: &[&str] = &["C-1", "C0", "C1", "C2", "C3", "C4"];

// Parameter indexes (engine order).
pub const LAYOUT: usize = 0;
pub const KEY_START: usize = 1;
pub const ZONE_START: usize = 2;
pub const PLAY: usize = 3;
pub const OCTAVE: usize = 4;
pub const HOLD: usize = 5;
pub const ARP: usize = 6;
pub const PATTERN: usize = 7;
pub const RATE: usize = 8;
pub const OCTAVES: usize = 9;
pub const RETRIGGER: usize = 10;
pub const LOW: usize = 11;
pub const HIGH: usize = 12;
pub const SOURCE: usize = 15;
pub const TOUCH: usize = 16;

const C_MAJOR: u32 = 0b1010_1011_0101;
const MAJOR_TRIAD: u32 = 0b1001_0001;

static PARAMS: [ParamDef; 17] = [
    ParamDef::choice("layout", "Layout", &["Keyswitch", "Zones"], 0)
        .help("Keyswitch: the lowest octave picks what all other keys play. Zones: the keyboard is split into bass, chords and melody."),
    ParamDef::choice("keyStart", "Keyswitch Start", STARTS, 2).not_automatable().help("Where the octave of switch keys starts."),
    ParamDef::choice("zoneStart", "Zones Start", STARTS, 1).not_automatable().help("Where the zones start."),
    ParamDef::choice("play", "Play", PLAYS, 0).help("What the keys play in the Keyswitch layout."),
    ParamDef::new("octave", "Octave", -3.0, 3.0, 0.0, LINEAR, "", Format::Plain(0))
        .step(1.0)
        .help("Moves everything that is played by octaves."),
    ParamDef::choice("hold", "Hold", &["Off", "On"], 0).help("Keeps notes on after their keys are let go, until the next ones."),
    ParamDef::choice("arp", "Chord Sound", &["Hold", "Arp"], 0).help("Plays chords as a whole or note by note."),
    ParamDef::choice("pattern", "Pattern", PATTERNS, 2).help("The order an arpeggiated chord plays in."),
    ParamDef::choice("rate", "Rate", DIVISIONS, 14).help("Length of one step of an arpeggiated chord."),
    ParamDef::new("octaves", "Octaves", 1.0, 4.0, 1.0, LINEAR, "", Format::Plain(0))
        .step(1.0)
        .help("How many octaves an arpeggiated chord climbs through."),
    ParamDef::choice("retrigger", "Retrigger", &["Continuous", "Restart"], 1)
        .help("Restart: each new chord starts the pattern over. Continuous: the steps stay on the song's grid."),
    ParamDef::new("low", "Lowest Note", 0.0, 127.0, 36.0, LINEAR, "", Format::Note)
        .step(1.0)
        .not_automatable()
        .help("Arpeggiated notes below come in by octaves."),
    ParamDef::new("high", "Highest Note", 0.0, 127.0, 96.0, LINEAR, "", Format::Note)
        .step(1.0)
        .not_automatable()
        .help("Arpeggiated notes above come in by octaves."),
    ParamDef::new("chord", "Chord", 0.0, 589_823.0, (144 * C_MAJOR) as f32, LINEAR, "", Format::Plain(0))
        .step(1.0)
        .internal()
        .help("The song's chord: root, bass and scale."),
    ParamDef::new("tones", "Chord Notes", 0.0, 16_777_215.0, MAJOR_TRIAD as f32, LINEAR, "", Format::Plain(0))
        .step(1.0)
        .internal()
        .help("The notes of the song's chord above its root."),
    ParamDef::choice("source", "Follow", &["Auto", "Chord Track"], 0)
        .not_automatable()
        .help("Where the chords come from. Auto takes the Chords row, or what the MIDI tracks play while the row is empty."),
    ParamDef::new("touch", "Set by Hand", 0.0, 255.0, 0.0, LINEAR, "", Format::Plain(0))
        .step(1.0)
        .internal()
        .help("Changes when the panel sets Play, Octave or Hold, so they count again after switch keys were used."),
];

pub static FOLLOW: DeviceDef = DeviceDef {
    id: ID,
    name: "Follow",
    kind: PluginKind::Effect,
    category: super::MIDI_CATEGORY,
    purpose: "Turns any keys into chords, melodies and bass lines that fit the song's chords.",
    params: &PARAMS,
    layout: Layout {
        picker: &[],
        view: Some(View::Custom(ID)),
        sliders: &[],
        clusters: &[],
        faces: &[],
        min_height: 220.0,
        shown_when: &[],
        fixed_width: 531.0,
        ..Layout::EMPTY
    },
    factory: &[],
    sidechain: true,
    samples: 0,
};

/// What a key plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Play {
    Chord,
    Melody,
    Bass,
    /// One of the octave that switches.
    Switch,
}

/// The keyboard's split: the first switch key and what the keys do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Split {
    pub zones: bool,
    pub first: i32,
    pub play: Play,
}

impl Split {
    pub fn of(d: &Device) -> Split {
        let v = |i: usize| value(d, i);
        let zones = v(LAYOUT) > 0;
        let first = 12 * (1 + v(if zones { ZONE_START } else { KEY_START }));
        Split { zones, first, play: [Play::Chord, Play::Melody, Play::Bass][v(PLAY).clamp(0, 2) as usize] }
    }

    pub fn part(&self, key: i32) -> Play {
        match key - self.first {
            0..12 => Play::Switch,
            _ if !self.zones => self.play,
            ..24 => Play::Bass,
            24..36 => Play::Chord,
            _ => Play::Melody,
        }
    }
}

fn value(d: &Device, i: usize) -> i32 {
    FOLLOW.value(d, &PARAMS[i]).round() as i32
}

/// The chord in force and the notes that fit it, bit 0 = C.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Harmony {
    pub chord: Chord,
    pub scale: u32,
}

/// Scales to try for a chord that is not in the song's key, by its quality (indexes of `scale::SCALES`).
fn scales_for(q: Quality) -> &'static [u8] {
    match q {
        Quality::Major | Quality::Sus | Quality::Power => &[0, 5, 4, 1],
        Quality::Minor => &[1, 2, 8, 7, 3],
        Quality::Diminished => &[6, 15, 16],
        Quality::Augmented => &[14, 8, 9],
    }
}

fn notes_of(key: ScaleKey) -> u32 {
    (0..12).filter(|&p| key.contains(p)).fold(0, |m, p| m | 1 << p)
}

fn turn(mask: u32, by: u8) -> u32 {
    (mask << (by % 12) | mask >> (12 - by % 12)) & 0xFFF
}

impl Harmony {
    /// The song's key when all of the chord is in it, else the first usual scale that holds the chord.
    pub fn new(chord: Chord, key: Option<ProjectKey>) -> Harmony {
        let tones = chord.intervals().iter().fold(0u32, |m, i| m | 1 << (i % 12));
        let here = turn(tones, chord.root);
        let song = notes_of(ScaleKey::from_project(key));
        let scale = if here & !song == 0 {
            song
        } else {
            let fits = |kind: u8| Some(notes_of(ScaleKey { root: 0, kind })).filter(|s| tones & !s == 0);
            turn(scales_for(chord.quality).iter().copied().chain(0..17).find_map(fits).unwrap_or(0xFFF), chord.root)
        };
        Harmony { chord, scale }
    }

    /// The tonic of the song's key, for a song without chords.
    pub fn home(key: Option<ProjectKey>) -> Harmony {
        let (root, minor) = key.map_or((0, false), |k| (k.root, k.minor));
        let quality = if minor { Quality::Minor } else { Quality::Major };
        Harmony::new(Chord::new(root, quality, crate::chord::Modifier::None), key)
    }

    pub fn contains(&self, key: i32) -> bool {
        self.scale >> key.rem_euclid(12) & 1 == 1
    }

    /// The chord in words: "C major", "F♯m7".
    pub fn name(&self) -> String {
        let root = crate::chord::pitch_name(self.chord.root, self.chord.flats);
        let plain = Chord { flats: self.chord.flats, ..Chord::new(self.chord.root, self.chord.quality, crate::chord::Modifier::None) };
        match self.chord.quality {
            Quality::Major if self.chord == plain => format!("{root} major"),
            Quality::Minor if self.chord == plain => format!("{root} minor"),
            _ => self.chord.symbol(),
        }
    }

    fn bass(&self) -> u8 {
        self.chord.bass.unwrap_or(self.chord.root) % 12
    }

    /// The engine's `chord` and `tones` values.
    pub fn values(&self) -> (f32, f32) {
        let chord = self.chord.root as u32 % 12 + 12 * self.bass() as u32 + 144 * self.scale;
        let tones = self.chord.intervals().iter().filter(|&&i| i < 24).fold(0u32, |m, i| m | 1 << i);
        (chord as f32, tones as f32)
    }

    fn base(&self, key: i32) -> i32 {
        let root = self.chord.root as i32 % 12;
        key / 12 * 12 + if root > 6 { root - 12 } else { root }
    }

    /// Semitones from the root up to its `step`-th scale note.
    fn above(&self, step: i32) -> i32 {
        let count = self.scale.count_ones() as i32;
        let up = (0..12).filter(|u| self.contains(self.chord.root as i32 + u)).nth((step % count) as usize);
        up.unwrap_or(0) + step / count * 12
    }

    /// The notes `key` plays as `play`, in the engine's order.
    pub fn notes(&self, play: Play, key: i32) -> Vec<i32> {
        const STEP_OF_KEY: [i32; 12] = [0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 6, 6];
        let step = STEP_OF_KEY[key.rem_euclid(12) as usize];
        let base = self.base(key);
        let low = (self.bass() != self.chord.root % 12).then(|| base + (self.bass() as i32 - self.chord.root as i32).rem_euclid(12) - 12);
        match play {
            Play::Switch => Vec::new(),
            Play::Melody => (key..key + 12).find(|&k| self.contains(k)).into_iter().collect(),
            Play::Bass if step == 0 => vec![low.unwrap_or(base)],
            Play::Bass => vec![base + self.above(step)],
            Play::Chord if step == 0 => low.into_iter().chain(self.chord.intervals().iter().map(|&i| base + i as i32)).collect(),
            Play::Chord => (0..3).map(|i| base + self.above(step + 2 * i)).collect(),
        }
    }
}

/// The chords `d` on `track` follows, each from its time until the next. Never empty; the first
/// one counts from the start of the song.
pub fn harmonies(p: &Project, track: &Track, d: &Device) -> Vec<(Ticks, Harmony)> {
    let key = p.transport.key;
    let found: Vec<ChordEvent>;
    let chords: &[ChordEvent] = match d.sidechain {
        None if value(d, SOURCE) == 1 || !p.chords.is_empty() => &p.chords,
        source => {
            // Tracks that follow chords themselves say nothing about the song's.
            let heard = |t: &&Track| match source {
                Some(id) => t.id == id,
                None => t.id != track.id && t.kind == TrackKind::Instrument && !t.mute && !t.devices.iter().any(|d| d.plugin.id == ID),
            };
            let notes = sounding_notes_of(p.tracks.iter().filter(heard), Ticks::MIN, Ticks::MAX);
            let end = notes.iter().map(|n| n.1).max().unwrap_or(0);
            found = chords_in(&notes, 0, end, p.ticks_per_bar(), true);
            &found
        }
    };
    let mut out: Vec<(Ticks, Harmony)> = Vec::with_capacity(chords.len());
    for c in chords {
        let h = Harmony::new(c.chord, key);
        if out.last().is_none_or(|(_, last)| *last != h) {
            out.push((c.start, h));
        }
    }
    match out.first_mut() {
        Some(first) => first.0 = 0,
        None => out.push((0, Harmony::home(key))),
    }
    out
}

/// The harmony at `t` (of [`harmonies`]).
pub fn harmony_at(list: &[(Ticks, Harmony)], t: Ticks) -> &Harmony {
    &list[list.partition_point(|h| h.0 <= t).max(1) - 1].1
}

/// The two stepped lanes that carry the chords to the engine, as (target, (time, value) points).
pub fn lanes(p: &Project, track: &Track, d: &Device) -> [(AutomationTarget, Vec<(Ticks, f32)>); 2] {
    let list = harmonies(p, track, d);
    let lane = |param: &str, value: fn(&Harmony) -> f32| {
        let mut points: Vec<(Ticks, f32)> = Vec::with_capacity(2 * list.len());
        for (t, h) in &list {
            let v = value(h);
            // A second point on the same tick makes the step.
            if let Some(&(_, last)) = points.last() {
                if last == v {
                    continue;
                }
                points.push((*t, last));
            }
            points.push((*t, v));
        }
        (AutomationTarget::Builtin { device: d.id, device_type: ID.into(), param: param.into() }, points)
    };
    [lane("chord", |h| h.values().0), lane("tones", |h| h.values().1)]
}

/// A key that is down, and what it is for.
struct Key {
    pitch: u8,
    velocity: u8,
    play: Play,
    down: bool,
}

/// The notes one part has on: start and velocity by pitch, and those that ended.
struct Part {
    on: [Option<(Ticks, u8)>; 128],
    done: Vec<Note>,
}

impl Part {
    fn new() -> Part {
        Part { on: [None; 128], done: Vec::new() }
    }

    fn end(&mut self, pitch: usize, at: Ticks) {
        if let Some((start, velocity)) = self.on[pitch].take()
            && at > start
        {
            self.done.push(Note { id: 0, pitch: pitch as u8, start, length: at - start, velocity, muted: false });
        }
    }

    fn change(&mut self, want: &[u8; 128], at: Ticks) {
        for (pitch, &velocity) in want.iter().enumerate() {
            match (velocity, self.on[pitch]) {
                (0, Some(_)) => self.end(pitch, at),
                (1.., None) => self.on[pitch] = Some((at, velocity)),
                _ => {}
            }
        }
    }
}

/// The notes `d` makes of `notes` (timeline times), as the engine plays them from the start.
/// Sorted by start and pitch.
pub fn play(d: &Device, harmonies: &[(Ticks, Harmony)], notes: &[Note]) -> Vec<Note> {
    let mut split = Split::of(d);
    let (mut octave, mut hold) = (value(d, OCTAVE), value(d, HOLD) > 0);
    let arp = value(d, ARP) > 0;
    // Note ends come first, then the chord, then the keys that go down.
    enum What {
        Up(u8),
        Chord,
        Down(u8, u8),
    }
    let mut events: Vec<(Ticks, u8, What)> = Vec::with_capacity(2 * notes.len() + harmonies.len());
    let mut sorted: Vec<&Note> = notes.iter().filter(|n| n.length > 0).collect();
    sorted.sort_by_key(|n| (n.start, n.pitch));
    for n in sorted {
        events.push((n.start, 2, What::Down(n.pitch.min(127), n.velocity)));
        events.push((n.start + n.length, 0, What::Up(n.pitch.min(127))));
    }
    events.extend(harmonies.iter().map(|h| (h.0, 1, What::Chord)));
    events.sort_by_key(|e| (e.0, e.1));

    let mut keys: Vec<Key> = Vec::new();
    let (mut direct, mut chords) = (Part::new(), Part::new());
    let last = events.last().map_or(0, |e| e.0);
    for (at, _, what) in events {
        let harmony = harmony_at(harmonies, at);
        match what {
            What::Chord => {}
            What::Up(pitch) => {
                let Some(i) = keys.iter().position(|k| k.pitch == pitch && k.down) else { continue };
                if hold {
                    keys[i].down = false;
                } else {
                    keys.remove(i);
                }
            }
            What::Down(pitch, velocity) => match split.part(pitch as i32) {
                Play::Switch => match pitch % 12 {
                    0 if !split.zones => split.play = Play::Chord,
                    2 if !split.zones => split.play = Play::Melody,
                    4 if !split.zones => split.play = Play::Bass,
                    5 => {
                        hold = !hold;
                        keys.retain(|k| hold || k.down);
                    }
                    7 => octave = (octave - 1).max(-3),
                    9 => octave = (octave + 1).min(3),
                    _ => {}
                },
                play => {
                    if keys.iter().all(|k| !k.down) {
                        keys.clear();
                    }
                    keys.retain(|k| k.pitch != pitch);
                    keys.push(Key { pitch, velocity, play, down: true });
                    // A note that already sounds is struck again.
                    let part = if arp && play == Play::Chord { &mut chords } else { &mut direct };
                    for n in harmony.notes(play, pitch as i32) {
                        if let 0..128 = n + 12 * octave {
                            part.end((n + 12 * octave) as usize, at);
                        }
                    }
                }
            },
        }
        let (mut want, mut want_chords) = ([0u8; 128], [0u8; 128]);
        for k in &keys {
            let part = if arp && k.play == Play::Chord { &mut want_chords } else { &mut want };
            for n in harmony.notes(k.play, k.pitch as i32) {
                if let n @ 0..128 = n + 12 * octave {
                    part[n as usize] = k.velocity.max(1);
                }
            }
        }
        direct.change(&want, at);
        chords.change(&want_chords, at);
    }
    for pitch in 0..128 {
        direct.end(pitch, last);
        chords.end(pitch, last);
    }
    let mut out = direct.done;
    if arp {
        let presses: Vec<Press> =
            chords.done.iter().map(|n| Press { start: n.start, end: n.start + n.length, pitch: n.pitch, velocity: n.velocity }).collect();
        let run = arpeggiator::Run {
            pattern: value(d, PATTERN),
            rate: value(d, RATE),
            octaves: value(d, OCTAVES),
            retrigger: value(d, RETRIGGER) > 0,
            low: value(d, LOW),
            high: value(d, HIGH),
        };
        out.extend(run.play(presses));
    }
    out.sort_by_key(|n| (n.start, n.pitch));
    out
}

/// The notes the clips of `track` play, on the timeline.
pub fn clip_notes(track: &Track) -> Vec<Note> {
    let mut out = Vec::new();
    for c in track.midi_clips.iter().filter(|c| !c.disabled) {
        out.extend(c.playing_notes().iter().map(|n| Note { start: c.start + n.start, length: n.length.min(c.length - n.start), ..*n }));
    }
    out
}

/// The clips of `track` with the notes `d` makes of them written into them: loops, patterns and
/// swing are played out. Notes end with the clip they started in.
pub fn flattened_clips(p: &Project, track: &Track, d: &Device) -> Vec<MidiClip> {
    let made = play(d, &harmonies(p, track, d), &clip_notes(track));
    let flat = |c: &MidiClip| {
        let mut notes: Vec<Note> = made
            .iter()
            .filter(|n| n.start >= c.start && n.start < c.end())
            .map(|n| Note { start: n.start - c.start, length: n.length.min(c.end() - n.start), ..*n })
            .collect();
        for (i, n) in notes.iter_mut().enumerate() {
            n.id = i as u32 + 1;
        }
        let mut out = c.clone();
        for controller in Controller::ALL {
            out.set_controller_points(controller, c.playing_points(controller));
        }
        MidiClip { notes, pattern: None, clip_loop: None, swing: None, composer: None, ..out }
    };
    track.midi_clips.iter().map(|c| if c.disabled { c.clone() } else { flat(c) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chord::Modifier;

    fn note(pitch: u8, start: Ticks, length: Ticks) -> Note {
        Note { id: 0, pitch, start, length, velocity: 100, muted: false }
    }
    fn heard(d: &Device, h: &[(Ticks, Harmony)], n: &[Note]) -> Vec<(u8, Ticks, Ticks)> {
        play(d, h, n).iter().map(|n| (n.pitch, n.start, n.length)).collect()
    }
    fn c_major() -> Harmony {
        Harmony::home(None)
    }
    fn a_minor() -> Harmony {
        Harmony::new(Chord::new(9, Quality::Minor, Modifier::None), None)
    }

    // The same cases as engine/tests/devices/test_follow.cpp.
    #[test]
    fn keys_play_chords_bass_and_melody_that_fit() {
        let h = c_major();
        assert_eq!(h.notes(Play::Chord, 60), [60, 64, 67]);
        assert_eq!(h.notes(Play::Chord, 61), [62, 65, 69]);
        assert_eq!(h.notes(Play::Chord, 71), [71, 74, 77]);
        assert_eq!(h.values(), ((144 * C_MAJOR) as f32, MAJOR_TRIAD as f32));
        let mut a = a_minor();
        assert_eq!(a.notes(Play::Chord, 60), [57, 60, 64]);
        assert_eq!(a.notes(Play::Chord, 62), [59, 62, 65]);
        a.chord.bass = Some(0);
        assert_eq!(a.notes(Play::Chord, 60), [48, 57, 60, 64]);
        let g = Harmony::new(Chord::new(7, Quality::Major, Modifier::None), None);
        assert_eq!((g.notes(Play::Melody, 61), g.notes(Play::Bass, 60), g.notes(Play::Bass, 64)), (vec![62], vec![55], vec![59]));
    }

    #[test]
    fn a_chord_outside_the_key_brings_its_own_scale() {
        let key = Some(ProjectKey { root: 0, minor: false });
        // D minor is in C major, so B stays; D7 needs F sharp.
        assert_eq!(Harmony::new(Chord::new(2, Quality::Minor, Modifier::None), key).scale, C_MAJOR);
        let d7 = Harmony::new(Chord::new(2, Quality::Major, Modifier::FlatSeven), key);
        assert!(d7.contains(6) && d7.contains(0) && !d7.contains(5));
        for q in Quality::ALL {
            for m in Modifier::ALL {
                for root in 0..12 {
                    let h = Harmony::new(Chord::new(root, q, m), key);
                    let tones = h.chord.pitch_classes() as u32;
                    assert_eq!(tones & !h.scale, 0, "{}", h.chord.symbol());
                }
            }
        }
    }

    #[test]
    fn held_notes_move_with_the_chord_and_switches_work() {
        let d = FOLLOW.instantiate();
        let h = [(0, c_major()), (960, a_minor())];
        assert_eq!(heard(&d, &h, &[note(60, 0, 1920)]), [(60, 0, 1920), (64, 0, 1920), (67, 0, 960), (57, 960, 960)]);
        // D1 switches to melody: from then on keys play one note.
        assert_eq!(heard(&d, &h[..1], &[note(38, 0, 10), note(61, 100, 50)]), [(62, 100, 50)]);
        // Hold (F1) keeps a note until the next key.
        let held = heard(&d, &h[..1], &[note(38, 0, 10), note(41, 20, 10), note(60, 100, 50), note(64, 960, 50)]);
        assert_eq!(held, [(60, 100, 860), (64, 960, 50)]);
    }

    #[test]
    fn chords_arpeggiate() {
        let mut d = FOLLOW.instantiate();
        d.params.insert("arp".into(), 1.0);
        d.params.insert("pattern".into(), 0.0);
        let notes = heard(&d, &[(0, c_major())], &[note(60, 0, 960)]);
        assert_eq!(notes, [(60, 0, 204), (64, 240, 204), (67, 480, 204), (60, 720, 204)]);
    }
}
