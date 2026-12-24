//! The chord track (spec 035): chord symbols along the song.
//!
//! A [Chord] is a root plus what is stacked on it ([Quality], [Modifier], [Extension], an optional
//! slash bass) and how its notes are spelled. [Chord::symbol] writes it ("G♭m7♭5/B") and [parse]
//! reads what people type. A song's chords are [ChordEvent]s on `Project::chords`, sorted by time
//! and never overlapping. [detect] names the chord a set of notes makes, and [chords_in_clips]
//! reads the chords the song's MIDI clips play.

use crate::model::{PPQ, Project, Ticks, Track, TrackKind};
use serde::{Deserialize, Serialize};

/// Most chords a song may have.
pub const MAX_CHORDS: usize = 4096;
/// Shortest chord (a thirty-second note).
pub const MIN_CHORD_LENGTH: Ticks = PPQ / 8;

const FLATS: [&str; 12] = ["C", "D♭", "D", "E♭", "E", "F", "G♭", "G", "A♭", "A", "B♭", "B"];
const SHARPS: [&str; 12] = ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"];

/// Name of pitch class `pc` (0 = C), black keys spelled with flats or sharps.
pub fn pitch_name(pc: u8, flats: bool) -> &'static str {
    let i = pc as usize % 12;
    if flats { FLATS[i] } else { SHARPS[i] }
}

/// The triad under a chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    #[default]
    Major,
    Minor,
    Diminished,
    Augmented,
    /// No third: a fourth above the root, or a second with [Modifier::Two].
    Sus,
    /// Root and fifth only.
    Power,
}

impl Quality {
    /// The qualities the chord builder lists ([Quality::Power] is reached as the chord "5").
    pub const ALL: [Quality; 5] = [Quality::Major, Quality::Minor, Quality::Diminished, Quality::Augmented, Quality::Sus];

    pub fn label(self) -> &'static str {
        match self {
            Quality::Major => "Major",
            Quality::Minor => "Minor",
            Quality::Diminished => "Diminished",
            Quality::Augmented => "Augmented",
            Quality::Sus => "Sus",
            Quality::Power => "5",
        }
    }
}

/// One note added to the triad, or a changed fifth.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Modifier {
    #[default]
    None,
    Two,
    Four,
    FlatFive,
    SharpFive,
    FlatSix,
    Six,
    FlatSeven,
    Seven,
}

impl Modifier {
    pub const ALL: [Modifier; 9] = [
        Modifier::None,
        Modifier::Two,
        Modifier::Four,
        Modifier::FlatFive,
        Modifier::SharpFive,
        Modifier::FlatSix,
        Modifier::Six,
        Modifier::FlatSeven,
        Modifier::Seven,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Modifier::None => "None",
            Modifier::Two => "2",
            Modifier::Four => "4",
            Modifier::FlatFive => "♭5",
            Modifier::SharpFive => "♯5",
            Modifier::FlatSix => "♭6",
            Modifier::Six => "6",
            Modifier::FlatSeven => "♭7",
            Modifier::Seven => "♮7",
        }
    }
}

/// A note stacked above the octave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Extension {
    #[default]
    None,
    FlatNine,
    Nine,
    SharpNine,
    Eleven,
    SharpEleven,
    FlatThirteen,
    Thirteen,
}

impl Extension {
    pub const ALL: [Extension; 8] = [
        Extension::None,
        Extension::FlatNine,
        Extension::Nine,
        Extension::SharpNine,
        Extension::Eleven,
        Extension::SharpEleven,
        Extension::FlatThirteen,
        Extension::Thirteen,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Extension::None => "None",
            Extension::FlatNine => "♭9",
            Extension::Nine => "♮9",
            Extension::SharpNine => "♯9",
            Extension::Eleven => "♮11",
            Extension::SharpEleven => "♯11",
            Extension::FlatThirteen => "♭13",
            Extension::Thirteen => "♮13",
        }
    }

    fn semitones(self) -> Option<u8> {
        Some(match self {
            Extension::None => return None,
            Extension::FlatNine => 13,
            Extension::Nine => 14,
            Extension::SharpNine => 15,
            Extension::Eleven => 17,
            Extension::SharpEleven => 18,
            Extension::FlatThirteen => 20,
            Extension::Thirteen => 21,
        })
    }
}

/// The common chords, by the names the chord list shows.
pub const PRESETS: [(&str, Quality, Modifier); 11] = [
    ("Minor", Quality::Minor, Modifier::None),
    ("Major", Quality::Major, Modifier::None),
    ("Dom7", Quality::Major, Modifier::FlatSeven),
    ("Maj7", Quality::Major, Modifier::Seven),
    ("Min7", Quality::Minor, Modifier::FlatSeven),
    ("Min7♭5", Quality::Diminished, Modifier::FlatSeven),
    ("Maj6", Quality::Major, Modifier::Six),
    ("Min6", Quality::Minor, Modifier::Six),
    ("Sus2", Quality::Sus, Modifier::Two),
    ("Sus4", Quality::Sus, Modifier::Four),
    ("5", Quality::Power, Modifier::None),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Chord {
    /// Pitch class of the root, 0 = C ..= 11 = B.
    pub root: u8,
    #[serde(default)]
    pub quality: Quality,
    #[serde(default)]
    pub modifier: Modifier,
    #[serde(default)]
    pub extension: Extension,
    /// Pitch class of the bass when it is not the root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bass: Option<u8>,
    /// Black keys are written as flats (else sharps).
    #[serde(default = "yes")]
    pub flats: bool,
}

fn yes() -> bool {
    true
}

impl Default for Chord {
    /// C major.
    fn default() -> Self {
        Chord::new(0, Quality::Major, Modifier::None)
    }
}

impl Chord {
    pub fn new(root: u8, quality: Quality, modifier: Modifier) -> Self {
        Chord { root: root % 12, quality, modifier, extension: Extension::None, bass: None, flats: true }
    }

    /// The chord list's entry this chord is, if it is one (a slash bass doesn't change it).
    pub fn preset(&self) -> Option<usize> {
        // Plain Sus means a suspended fourth.
        let modifier = if self.quality == Quality::Sus && self.modifier == Modifier::None { Modifier::Four } else { self.modifier };
        PRESETS.iter().position(|&(_, q, m)| q == self.quality && m == modifier && self.extension == Extension::None)
    }

    /// Semitones of the chord's notes above its root, ascending, without the slash bass.
    pub fn intervals(&self) -> Vec<u8> {
        let mut v: Vec<u8> = match self.quality {
            Quality::Major => vec![0, 4, 7],
            Quality::Minor => vec![0, 3, 7],
            Quality::Diminished => vec![0, 3, 6],
            Quality::Augmented => vec![0, 4, 8],
            Quality::Sus if self.modifier == Modifier::Two => vec![0, 2, 7],
            Quality::Sus => vec![0, 5, 7],
            Quality::Power => vec![0, 7],
        };
        let last = v.len() - 1;
        match self.modifier {
            Modifier::None => {}
            Modifier::Two => v.push(2),
            Modifier::Four => v.push(5),
            Modifier::FlatFive => v[last] = 6,
            Modifier::SharpFive => v[last] = 8,
            Modifier::FlatSix => v.push(8),
            Modifier::Six => v.push(9),
            Modifier::FlatSeven => v.push(10),
            Modifier::Seven => v.push(11),
        }
        v.extend(self.extension.semitones());
        v.sort_unstable();
        v.dedup();
        v
    }

    /// The chord's notes from the octave starting at `base` (a multiple of 12), lowest first, with
    /// the slash bass at the bottom.
    pub fn notes(&self, base: u8) -> Vec<u8> {
        let bass = self.bass.filter(|&b| b % 12 != self.root % 12).map(|b| b % 12);
        // The root moves up an octave when the bass would not be under it otherwise.
        let root = base + self.root % 12 + if bass.is_some_and(|b| b > self.root % 12) { 12 } else { 0 };
        let mut v: Vec<u8> = bass.map(|b| base + b).into_iter().collect();
        v.extend(self.intervals().iter().filter_map(|i| root.checked_add(*i)).filter(|&n| n <= 127));
        v.dedup();
        v
    }

    /// Bit set of the pitch classes the chord sounds, bit 0 = C.
    pub fn pitch_classes(&self) -> u16 {
        let bass = self.bass.map_or(0, |b| 1u16 << (b % 12));
        self.intervals().iter().fold(bass, |m, i| m | 1 << ((self.root + i) % 12))
    }

    /// The chord as written: "C", "Dm7", "G♭m7♭5/B", "A7♯9".
    pub fn symbol(&self) -> String {
        let mut s = pitch_name(self.root, self.flats).to_string();
        let seventh = matches!(self.modifier, Modifier::FlatSeven | Modifier::Seven);
        // A natural extension over a seventh names the chord: C9, Cmaj9, Cm11.
        let number = match (seventh, self.extension) {
            (true, Extension::Nine) => "9",
            (true, Extension::Eleven) => "11",
            (true, Extension::Thirteen) => "13",
            _ => "7",
        };
        let named = seventh && number != "7";
        let mut tail = String::new();
        match self.quality {
            Quality::Major => {}
            Quality::Minor => s.push('m'),
            Quality::Diminished if self.modifier == Modifier::FlatSeven => {
                s.push('m');
                tail.push_str("♭5");
            }
            Quality::Diminished => s.push_str("dim"),
            Quality::Augmented => s.push_str("aug"),
            Quality::Sus => tail.push_str(if self.modifier == Modifier::Two { "sus2" } else { "sus4" }),
            Quality::Power => s.push('5'),
        }
        match self.modifier {
            Modifier::None => {}
            Modifier::Two | Modifier::Four if self.quality == Quality::Sus => {}
            Modifier::Two => s.push_str("add2"),
            Modifier::Four => s.push_str("add4"),
            Modifier::FlatFive => s.push_str("(♭5)"),
            Modifier::SharpFive => s.push_str("(♯5)"),
            Modifier::FlatSix => s.push_str("(♭6)"),
            // A sixth on a diminished triad is its diminished seventh.
            Modifier::Six if self.quality == Quality::Diminished => s.push('7'),
            Modifier::Six => s.push('6'),
            Modifier::FlatSeven => s.push_str(number),
            Modifier::Seven => {
                s.push_str("maj");
                s.push_str(number);
            }
        }
        s.push_str(&tail);
        if !named {
            match self.extension {
                Extension::None => {}
                Extension::Nine => s.push_str("add9"),
                Extension::Eleven => s.push_str("add11"),
                Extension::Thirteen => s.push_str("add13"),
                e if seventh => s.push_str(e.label()),
                e => {
                    s.push('(');
                    s.push_str(e.label());
                    s.push(')');
                }
            }
        }
        if let Some(b) = self.bass {
            s.push('/');
            s.push_str(pitch_name(b, self.flats));
        }
        s
    }

    /// The chord moved by `semitones`.
    pub fn transposed(&self, semitones: i32) -> Chord {
        let up = |pc: u8| (pc as i32 + semitones).rem_euclid(12) as u8;
        Chord { root: up(self.root), bass: self.bass.map(up), ..*self }
    }
}

/// Reads a note name at the start of `s`: pitch class, whether it was spelled with a flat or a
/// sharp (None for a white key) and the rest.
fn parse_note(s: &str) -> Option<(u8, Option<bool>, &str)> {
    let mut chars = s.chars();
    let c = chars.next()?.to_ascii_uppercase();
    let pc: i32 = match c {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    match rest.chars().next() {
        Some('b') => Some(((pc - 1).rem_euclid(12) as u8, Some(true), &rest[1..])),
        Some('#') => Some(((pc + 1).rem_euclid(12) as u8, Some(false), &rest[1..])),
        _ => Some((pc as u8, None, rest)),
    }
}

/// Reads a chord symbol ("c", "F#m7b5/B", "Bbmaj9", "Gsus", "A7#9", "Ddim7", "E-7", "Cø").
/// `flats` spells a chord whose own name has no accidental. None when it is not a chord.
pub fn parse(text: &str, flats: bool) -> Option<Chord> {
    let clean: String = text
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, ',' | '♮'))
        .flat_map(|c| match c {
            '♭' => vec!['b'],
            '♯' => vec!['#'],
            'Δ' | '△' => "maj7".chars().collect(),
            'ø' | 'Ø' => "m7b5".chars().collect(),
            '°' | 'º' => "dim".chars().collect(),
            '−' | '–' => vec!['-'],
            c => vec![c],
        })
        .collect();
    let (root, spelled, body) = parse_note(&clean)?;
    // Only now: in "C(b9)" the flat is the ninth's, not the root's.
    let body = body.replace(['(', ')'], "");
    let mut chord = Chord { root, flats: spelled.unwrap_or(flats), ..Chord::default() };
    // A slash with a note after it is the bass; "6/9" is not.
    let body = match body.rsplit_once('/') {
        Some((head, tail)) => match parse_note(tail) {
            Some((b, s, "")) => {
                chord.bass = Some(b).filter(|&b| b != root);
                if spelled.is_none() {
                    chord.flats = s.unwrap_or(flats);
                }
                head.to_string()
            }
            _ => format!("{head}{tail}"),
        },
        None => body,
    };
    let mut rest = body.as_str();
    let mut major = false;
    while !rest.is_empty() {
        let (n, major_now) = parse_part(rest, &mut chord, major)?;
        major = major_now;
        rest = &rest[n..];
    }
    // "Cmaj" alone is just C; "m7b5" is the half-diminished chord.
    if chord.quality == Quality::Minor && chord.modifier == Modifier::FlatFive {
        chord.quality = Quality::Diminished;
        chord.modifier = Modifier::None;
    }
    if chord.quality == Quality::Sus && chord.modifier == Modifier::None {
        chord.modifier = Modifier::Four;
    }
    Some(chord)
}

/// Reads one part of a chord's name after its root into `chord`. `major` says "maj" came just
/// before, so a 7, 9, 11 or 13 has a major seventh. Returns the bytes read and the new `major`.
fn parse_part(s: &str, chord: &mut Chord, major: bool) -> Option<(usize, bool)> {
    let low = s.to_ascii_lowercase();
    let starts = |words: &[&str]| words.iter().find(|w| low.starts_with(**w)).map(|w| w.len());
    // A capital M is major, a small m minor.
    let word = if low.starts_with("madd") { None } else { starts(&["major", "maj", "ma"]) };
    if let Some(n) = word.or_else(|| s.starts_with('M').then_some(1)) {
        return Some((n, true));
    }
    if let Some(n) = starts(&["minor", "min", "mi", "m", "-"]) {
        chord.quality = Quality::Minor;
        return Some((n, false));
    }
    if let Some(n) = starts(&["diminished", "dim"]) {
        chord.quality = Quality::Diminished;
        return Some((n, false));
    }
    if let Some(n) = starts(&["augmented", "aug", "+"]) {
        chord.quality = Quality::Augmented;
        return Some((n, false));
    }
    if low.starts_with("sus") {
        let second = low.starts_with("sus2");
        chord.quality = Quality::Sus;
        if chord.modifier == Modifier::None {
            chord.modifier = if second { Modifier::Two } else { Modifier::Four };
        }
        return Some((if second || low.starts_with("sus4") { 4 } else { 3 }, false));
    }
    let diminished = chord.quality == Quality::Diminished;
    for (word, extension) in [("add9", Extension::Nine), ("add11", Extension::Eleven), ("add13", Extension::Thirteen)] {
        if low.starts_with(word) {
            chord.extension = extension;
            return Some((word.len(), false));
        }
    }
    for (word, modifier) in [("add2", Modifier::Two), ("add4", Modifier::Four), ("add6", Modifier::Six)] {
        if low.starts_with(word) {
            chord.modifier = modifier;
            return Some((word.len(), false));
        }
    }
    for (words, extension) in [
        (["b9", "-9"], Extension::FlatNine),
        (["#9", "+9"], Extension::SharpNine),
        (["#11", "+11"], Extension::SharpEleven),
        (["b13", "-13"], Extension::FlatThirteen),
    ] {
        if let Some(n) = starts(&words) {
            chord.extension = extension;
            return Some((n, false));
        }
    }
    if low.starts_with("b5") || low.starts_with("#5") {
        let flat = low.starts_with('b');
        // With a seventh in the way the fifth changes the triad: m7b5, 7#5.
        match (flat, chord.quality) {
            (true, Quality::Minor) => chord.quality = Quality::Diminished,
            (false, Quality::Major) if chord.modifier != Modifier::None => chord.quality = Quality::Augmented,
            _ if chord.modifier == Modifier::None => chord.modifier = if flat { Modifier::FlatFive } else { Modifier::SharpFive },
            _ => return None,
        }
        return Some((2, false));
    }
    if low.starts_with("b6") {
        chord.modifier = Modifier::FlatSix;
        return Some((2, false));
    }
    if low.starts_with("69") {
        chord.modifier = Modifier::Six;
        chord.extension = Extension::Nine;
        return Some((2, false));
    }
    if low.starts_with("b7") {
        chord.modifier = Modifier::FlatSeven;
        return Some((2, false));
    }
    let seventh = if major {
        Modifier::Seven
    } else if diminished && low.starts_with('7') {
        Modifier::Six
    } else {
        Modifier::FlatSeven
    };
    for (word, extension) in [("13", Extension::Thirteen), ("11", Extension::Eleven), ("9", Extension::Nine), ("7", Extension::None)] {
        if low.starts_with(word) {
            chord.modifier = seventh;
            if extension != Extension::None {
                chord.extension = extension;
            }
            return Some((word.len(), false));
        }
    }
    let simple = match low.as_bytes().first()? {
        b'6' => Modifier::Six,
        b'2' => Modifier::Two,
        b'4' => Modifier::Four,
        b'5' if chord.quality == Quality::Major && chord.modifier == Modifier::None => {
            chord.quality = Quality::Power;
            Modifier::None
        }
        _ => return None,
    };
    chord.modifier = simple;
    Some((1, false))
}

/// One chord on the chord track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChordEvent {
    pub start: Ticks,
    pub length: Ticks,
    pub chord: Chord,
}

impl ChordEvent {
    pub fn end(&self) -> Ticks {
        self.start + self.length
    }
}

/// Checks a chord list the way `Command::SetChords` does: sorted, none overlapping, inside the
/// timeline, at most [MAX_CHORDS].
pub fn validate(chords: &[ChordEvent]) -> Result<(), String> {
    use crate::command::MAX_TICKS;
    if chords.len() > MAX_CHORDS {
        return Err(format!("at most {MAX_CHORDS} chords"));
    }
    let mut end = 0;
    for (i, c) in chords.iter().enumerate() {
        if c.start < end || c.start > MAX_TICKS {
            return Err(format!("chord {i}: chords must be sorted by time and not overlap"));
        }
        if !(MIN_CHORD_LENGTH..=MAX_TICKS).contains(&c.length) {
            return Err(format!("chord {i}: length outside {MIN_CHORD_LENGTH}..={MAX_TICKS}"));
        }
        if c.chord.root > 11 || c.chord.bass.is_some_and(|b| b > 11) {
            return Err(format!("chord {i}: a pitch class is 0..=11"));
        }
        end = c.end();
    }
    Ok(())
}

/// Makes a loaded chord list valid: drops what cannot be used and trims overlaps.
pub fn repair(chords: &mut Vec<ChordEvent>) {
    use crate::command::MAX_TICKS;
    chords.retain(|c| (0..=MAX_TICKS).contains(&c.start) && c.length >= MIN_CHORD_LENGTH);
    chords.sort_by_key(|c| c.start);
    for c in chords.iter_mut() {
        c.length = c.length.min(MAX_TICKS);
        c.chord.root %= 12;
        c.chord.bass = c.chord.bass.map(|b| b % 12);
    }
    for i in 1..chords.len() {
        let start = chords[i].start;
        let before = &mut chords[i - 1];
        before.length = before.length.min(start - before.start);
    }
    chords.retain(|c| c.length >= MIN_CHORD_LENGTH);
    chords.truncate(MAX_CHORDS);
}

/// The chord at `tick`.
pub fn chord_at(chords: &[ChordEvent], tick: Ticks) -> Option<&ChordEvent> {
    let i = chords.partition_point(|c| c.start <= tick);
    chords[..i].last().filter(|c| tick < c.end())
}

/// `chords` with `new` placed over them: chords it covers go, chords it cuts into are trimmed, and
/// one it lands inside of continues after it.
pub fn place(chords: &[ChordEvent], new: ChordEvent) -> Vec<ChordEvent> {
    let mut out = Vec::with_capacity(chords.len() + 2);
    for c in chords {
        if c.end() <= new.start || c.start >= new.end() {
            out.push(*c);
            continue;
        }
        for (start, end) in [(c.start, new.start), (new.end(), c.end())] {
            if end - start >= MIN_CHORD_LENGTH {
                out.push(ChordEvent { start, length: end - start, chord: c.chord });
            }
        }
    }
    out.push(new);
    out.sort_by_key(|c| c.start);
    out
}

/// The chord that best explains notes sounding with `weight` per pitch class (0 = C) and `bass`
/// the pitch class at the bottom. None when they don't make a chord.
pub fn detect(weight: &[f64; 12], bass: Option<u8>, flats: bool) -> Option<Chord> {
    let total: f64 = weight.iter().sum();
    if total <= 0.0 {
        return None;
    }
    // Classes that sound for a moment are passing notes.
    let sounding: u16 = (0..12).filter(|&i| weight[i] >= total * 0.06).fold(0, |m, i| m | 1 << i);
    if sounding.count_ones() < 3 {
        return None;
    }
    let mut best: Option<(f64, Chord)> = None;
    let extra = [
        (Quality::Augmented, Modifier::None),
        (Quality::Diminished, Modifier::None),
        (Quality::Diminished, Modifier::Six),
        (Quality::Minor, Modifier::Seven),
    ];
    let shapes = PRESETS.iter().filter(|p| p.1 != Quality::Power).map(|&(_, q, m)| (q, m)).chain(extra);
    for (quality, modifier) in shapes {
        for root in 0..12u8 {
            let mut chord = Chord { flats, ..Chord::new(root, quality, modifier) };
            let tones = chord.pitch_classes();
            let missing = (tones & !sounding).count_ones() as f64;
            // A fifth may be left out; any other tone names the chord.
            let fifth = 1u16 << ((root + 7) % 12);
            if missing > 1.0 || (missing == 1.0 && (tones & !sounding) != fifth) || (missing == 1.0 && tones.count_ones() < 4) {
                continue;
            }
            let inside: f64 = (0..12).filter(|i| tones >> i & 1 == 1).map(|i| weight[i]).sum::<f64>() / total;
            let rooted = bass == Some(root);
            let score = inside - 0.1 * missing - 0.012 * tones.count_ones() as f64 + if rooted { 0.08 } else { 0.0 };
            if inside >= 0.8 && best.as_ref().is_none_or(|(s, _)| score > *s + 1e-9) {
                chord.bass = bass.filter(|&b| b != root && tones >> b & 1 == 1);
                best = Some((score, chord));
            }
        }
    }
    best.map(|(_, c)| c)
}

/// What sounds in a stretch: how much of each pitch class, and the class at the bottom.
type Sounding = ([f64; 12], Option<u8>);
/// A beat of audio (start, end) with the pitches heard in it.
type Beat = (Ticks, Ticks, Vec<(u8, f64)>);

/// The chords played in `from..to` by `notes` (start, end, pitch): bars whose notes make one chord
/// get it, others are looked at in halves down to a beat, and equal neighbours join.
pub fn chords_in(notes: &[(Ticks, Ticks, u8)], from: Ticks, to: Ticks, bar: Ticks, flats: bool) -> Vec<ChordEvent> {
    let mut out: Vec<ChordEvent> = Vec::new();
    let bar = bar.max(PPQ);
    let mut at = from.div_euclid(bar) * bar;
    let mut sorted: Vec<_> = notes.iter().filter(|n| n.0 < to && n.1 > from).copied().collect();
    sorted.sort_unstable();
    let (mut next, mut here) = (0, Vec::new());
    while at < to {
        let end = (at + bar).min(to);
        // Only the notes of this bar: a song has thousands.
        here.retain(|n: &(Ticks, Ticks, u8)| n.1 > at);
        while next < sorted.len() && sorted[next].0 < end {
            here.push(sorted[next]);
            next += 1;
        }
        window(&|a, b| notes_sounding(&here, a, b), at.max(from), end, flats, &mut out);
        at += bar;
    }
    out
}

/// The chords heard in `mono`, audio that lasts from `from` to `to`; `frame` is where a tick is in
/// it. The pitches of each beat stand for its notes, then it goes as in [`chords_in`].
pub fn chords_in_audio(
    mono: &[f64],
    rate: f64,
    (from, to): (Ticks, Ticks),
    frame: impl Fn(Ticks) -> f64,
    bar: Ticks,
    flats: bool,
) -> Vec<ChordEvent> {
    let bar = bar.max(PPQ);
    let first = from.div_euclid(bar) * bar;
    let mut beats: Vec<Beat> = Vec::new();
    let mut at = first;
    while at < to {
        let (a, b) = (at.max(from), (at + PPQ).min(to));
        let part = |t: Ticks| (frame(t).max(0.0) as usize).min(mono.len());
        if b > a {
            beats.push((a, b, crate::listen::pitches(&mono[part(a)..part(b).max(part(a))], rate)));
        }
        at += PPQ;
    }
    // Beats far below the loudest are its tail or noise.
    let loud = |b: &Beat| b.2.first().map_or(0.0, |p| p.1);
    let top = beats.iter().map(loud).fold(0.0, f64::max);
    beats.retain(|b| loud(b) > 0.02 * top);
    let sounding = |a: Ticks, b: Ticks| -> Sounding {
        let mut pitch = [0.0f64; 128];
        for (s, e, heard) in &beats {
            // Square roots, so a loud bass doesn't make passing notes of the chord over it.
            let inside = (b.min(*e) - a.max(*s)).max(0) as f64;
            for &(p, w) in heard {
                pitch[p as usize] += w.sqrt() * inside;
            }
        }
        let mut weight = [0.0f64; 12];
        for (p, w) in pitch.iter().enumerate() {
            weight[p % 12] += w;
        }
        let strongest = pitch.iter().fold(0.0f64, |a, &b| a.max(b));
        let bass = pitch.iter().position(|&w| w > 0.0 && w >= 0.3 * strongest).map(|p| p % 12);
        // The bass's fifth is easily lost in its overtone of the same pitch.
        if let Some(b) = bass {
            let fifth = (b + 7) % 12;
            weight[fifth] = weight[fifth].max(0.1 * weight.iter().sum::<f64>());
        }
        (weight, bass.map(|b| b as u8))
    };
    let mut out = Vec::new();
    let mut at = first;
    while at < to {
        window(&sounding, at.max(from), (at + bar).min(to), flats, &mut out);
        at += bar;
    }
    out
}

fn notes_sounding(notes: &[(Ticks, Ticks, u8)], from: Ticks, to: Ticks) -> Sounding {
    let mut weight = [0.0f64; 12];
    let mut bass: Option<u8> = None;
    for &(s, e, pitch) in notes {
        let inside = e.min(to) - s.max(from);
        if inside > 0 {
            weight[pitch as usize % 12] += inside as f64;
            // The bass is the lowest note that sounds for at least a quarter of the window.
            if inside * 4 >= to - from {
                bass = Some(bass.map_or(pitch, |b| b.min(pitch)));
            }
        }
    }
    (weight, bass.map(|b| b % 12))
}

fn window(sounding: &impl Fn(Ticks, Ticks) -> Sounding, from: Ticks, to: Ticks, flats: bool, out: &mut Vec<ChordEvent>) {
    let (weight, bass) = sounding(from, to);
    let half = (to - from) / 2;
    if weight.iter().sum::<f64>() <= 0.0 {
        return;
    }
    let found = detect(&weight, bass, flats);
    // Two different halves mean the chord changes inside: prefer them over one richer chord.
    if half >= PPQ {
        let mut parts = Vec::new();
        window(sounding, from, from + half, flats, &mut parts);
        window(sounding, from + half, to, flats, &mut parts);
        let covered = parts.first().is_some_and(|p| p.start == from) && parts.last().is_some_and(|p| p.end() == to);
        if parts.len() > 1 && covered || found.is_none() {
            for p in parts {
                push_joined(out, p);
            }
            return;
        }
    }
    if let Some(chord) = found {
        push_joined(out, ChordEvent { start: from, length: to - from, chord });
    }
}

fn push_joined(out: &mut Vec<ChordEvent>, c: ChordEvent) {
    match out.last_mut() {
        Some(last) if last.end() == c.start && last.chord == c.chord => last.length += c.length,
        _ => out.push(c),
    }
}

/// What the enabled MIDI clips of the song's instrument tracks play in `from..to`, as
/// (start, end, pitch) on the timeline. Pattern clips on drum pads are left out.
pub fn sounding_notes(p: &Project, from: Ticks, to: Ticks) -> Vec<(Ticks, Ticks, u8)> {
    sounding_notes_of(p.tracks.iter().filter(|t| t.kind == TrackKind::Instrument && !t.mute), from, to)
}

/// [`sounding_notes`] of these tracks.
pub fn sounding_notes_of<'a>(tracks: impl Iterator<Item = &'a Track>, from: Ticks, to: Ticks) -> Vec<(Ticks, Ticks, u8)> {
    let mut out = Vec::new();
    for t in tracks {
        for c in t.midi_clips.iter().filter(|c| !c.disabled && c.start < to && c.end() > from) {
            let drums = c.pattern.as_ref().is_some_and(|p| p.rows == crate::steps::StepRows::Pads);
            if drums {
                continue;
            }
            out.extend(c.playing_notes().iter().map(|n| (c.start + n.start, (c.start + n.start + n.length).min(c.end()), n.pitch)));
        }
    }
    out.retain(|n| n.0 < to && n.1 > from);
    out
}

/// The chords the song's MIDI clips play in `from..to` (see [chords_in]).
pub fn chords_in_clips(p: &Project, from: Ticks, to: Ticks, flats: bool) -> Vec<ChordEvent> {
    chords_in(&sounding_notes(p, from, to), from, to, p.ticks_per_bar(), flats)
}

/// `chords` with the part `from..to` replaced by `new` (sorted, inside the range).
pub fn replace_range(chords: &[ChordEvent], from: Ticks, to: Ticks, new: &[ChordEvent]) -> Vec<ChordEvent> {
    let mut out: Vec<ChordEvent> = Vec::new();
    for c in chords {
        for (start, end) in [(c.start, c.end().min(from)), (c.start.max(to), c.end())] {
            if end - start >= MIN_CHORD_LENGTH {
                out.push(ChordEvent { start, length: end - start, chord: c.chord });
            }
        }
    }
    out.extend(new);
    out.sort_by_key(|c| c.start);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: Ticks = 4 * PPQ;

    fn names(v: &[ChordEvent]) -> Vec<(Ticks, Ticks, String)> {
        v.iter().map(|c| (c.start / PPQ, c.length / PPQ, c.chord.symbol())).collect()
    }

    #[test]
    fn symbols_read_back_as_the_same_chord() {
        let mut n = 0;
        for quality in Quality::ALL.into_iter().chain([Quality::Power]) {
            for modifier in Modifier::ALL {
                for extension in Extension::ALL {
                    for (root, bass, flats) in [(0, None, true), (6, Some(11), true), (6, None, false)] {
                        let c = Chord { root, quality, modifier, extension, bass, flats };
                        let s = c.symbol();
                        let back = parse(&s, true).unwrap_or_else(|| panic!("{s} does not parse ({c:?})"));
                        // Some spellings share notes (C(♯5) and Caug): the notes must survive.
                        assert_eq!(back.pitch_classes(), c.pitch_classes(), "{s}: {c:?} -> {back:?}");
                        assert_eq!((back.root, back.bass), (c.root, c.bass), "{s}");
                        n += 1;
                    }
                }
            }
        }
        assert!(n > 1000);
    }

    #[test]
    fn typed_symbols_are_understood() {
        for (typed, symbol) in [
            ("c", "C"),
            ("F#m7b5/B", "F♯m7♭5/B"),
            ("Gbm7b5/B", "G♭m7♭5/B"),
            ("Bb maj 9", "B♭maj9"),
            ("CM7", "Cmaj7"),
            ("Am", "Am"),
            ("E-7", "Em7"),
            ("Gsus", "Gsus4"),
            ("D7sus4", "D7sus4"),
            ("A7#9", "A7♯9"),
            ("Ddim7", "Ddim7"),
            ("Cø", "Cm7♭5"),
            ("C5", "C5"),
            ("C6/9", "C6add9"),
            ("D/F#", "D/F♯"),
        ] {
            assert_eq!(parse(typed, true).map(|c| c.symbol()).as_deref(), Some(symbol), "{typed}");
        }
        for bad in ["", "H", "Cx", "C//", "hello", "7", "C/Z"] {
            assert_eq!(parse(bad, true), None, "{bad}");
        }
    }

    #[test]
    fn notes_put_the_slash_bass_at_the_bottom() {
        let c = parse("F#m7b5/B", false).unwrap();
        assert_eq!(c.notes(48), vec![59, 66, 69, 72, 76]);
        assert_eq!(parse("D/F#", false).unwrap().notes(48), vec![54, 62, 66, 69]);
        assert_eq!(Chord::default().notes(60), vec![60, 64, 67]);
        assert_eq!(parse("D7", false).unwrap().preset().map(|i| PRESETS[i].0), Some("Dom7"));
    }

    #[test]
    fn placing_a_chord_trims_and_splits_what_it_covers() {
        let ev =
            |start: Ticks, length: Ticks, s: &str| ChordEvent { start: start * PPQ, length: length * PPQ, chord: parse(s, true).unwrap() };
        let song = [ev(0, 4, "C"), ev(4, 4, "F")];
        assert_eq!(names(&place(&song, ev(2, 4, "G"))), [(0, 2, "C".into()), (2, 4, "G".into()), (6, 2, "F".into())]);
        assert_eq!(names(&place(&song, ev(1, 2, "G"))), [(0, 1, "C".into()), (1, 2, "G".into()), (3, 1, "C".into()), (4, 4, "F".into())]);
        assert!(validate(&place(&song, ev(0, 8, "G"))).is_ok());
        assert!(validate(&[ev(0, 4, "C"), ev(3, 4, "F")]).is_err());
        let mut broken = vec![ev(3, 4, "F"), ev(0, 4, "C"), ChordEvent { start: -5, ..song[0] }];
        repair(&mut broken);
        assert_eq!(names(&broken), [(0, 3, "C".into()), (3, 4, "F".into())]);
        assert_eq!(chord_at(&song, 5 * PPQ).map(|c| c.chord.symbol()).as_deref(), Some("F"));
        assert_eq!(chord_at(&song, 8 * PPQ), None);
    }

    #[test]
    fn chords_are_read_from_block_chords_and_arpeggios() {
        // A bar of C, half a bar each of Am7 and F/A, then an arpeggiated G7 over a bar.
        let mut n = Vec::new();
        let mut hold = |from: Ticks, len: Ticks, pitches: &[u8]| n.extend(pitches.iter().map(|&p| (from * PPQ, (from + len) * PPQ, p)));
        hold(0, 4, &[48, 60, 64, 67]);
        hold(4, 2, &[57, 60, 64, 67]);
        hold(6, 2, &[57, 60, 65]);
        for (i, p) in [55, 59, 62, 65].into_iter().enumerate() {
            hold(8 + i as Ticks, 1, &[p]);
        }
        assert_eq!(
            names(&chords_in(&n, 0, 4 * BAR, BAR, true)),
            [(0, 4, "C".into()), (4, 2, "Am7".into()), (6, 2, "F/A".into()), (8, 4, "G7".into())]
        );
        assert!(chords_in(&[(0, BAR, 60)], 0, BAR, BAR, true).is_empty(), "one note is no chord");
    }

    #[test]
    fn chords_are_read_from_audio() {
        // A saw per note over a bass, a snare-like noise burst on every other beat, 120 BPM.
        let rate = 44100.0;
        let song: [(&str, &[u8]); 4] =
            [("C", &[36, 60, 64, 67]), ("Am", &[45, 60, 64, 69]), ("F", &[41, 60, 65, 69]), ("G7", &[43, 59, 62, 65, 67])];
        let bar = rate as usize * 2;
        let tone = |p: u8, t: f64| {
            let hz = 440.0 * ((f64::from(p) - 69.0) / 12.0).exp2();
            (1..=12).map(|h| (std::f64::consts::TAU * hz * f64::from(h) * t).sin() / f64::from(h)).sum::<f64>()
        };
        let mut seed = 1u32;
        let mono: Vec<f64> = (0..bar * song.len())
            .map(|i| {
                let t = i as f64 / rate;
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let beat = (t * 2.0).fract();
                let snare =
                    if (t * 2.0) as usize % 2 == 1 { (-beat * 12.0).exp() * (f64::from(seed) / f64::from(u32::MAX) - 0.5) } else { 0.0 };
                0.1 * song[i / bar].1.iter().map(|&p| tone(p, t)).sum::<f64>() + snare
            })
            .collect();
        let frame = |t: Ticks| t as f64 / PPQ as f64 * rate / 2.0;
        let read = names(&chords_in_audio(&mono, rate, (0, 4 * BAR), frame, BAR, true));
        let want: Vec<_> = song.iter().enumerate().map(|(i, s)| (i as Ticks * 4, 4, s.0.to_string())).collect();
        assert_eq!(read, want);
        assert!(chords_in_audio(&vec![0.0; bar], rate, (0, BAR), frame, BAR, true).is_empty());

        // Two chords in a bar, a bass three times as loud as each note over it.
        let halves: [(&str, &[u8]); 4] =
            [("G", &[43, 62, 67, 71]), ("Em", &[40, 64, 67, 71]), ("F", &[41, 60, 65, 69]), ("Am", &[45, 60, 64, 69])];
        let mono: Vec<f64> = (0..2 * bar)
            .map(|i| {
                let notes = halves[2 * i / bar].1;
                0.1 * (2.0 * tone(notes[0], i as f64 / rate) + notes.iter().map(|&p| tone(p, i as f64 / rate)).sum::<f64>())
            })
            .collect();
        let read = names(&chords_in_audio(&mono, rate, (0, 2 * BAR), frame, BAR, true));
        assert_eq!(read, halves.iter().enumerate().map(|(i, h)| (2 * i as Ticks, 2, h.0.to_string())).collect::<Vec<_>>());
    }
}
