//! Pattern controls (spec 053): how the next Create bends the library's patterns.
//!
//! Eight controls from -100 to 100 (0: the pattern as its style writes it) and a few plain words
//! that move them. `steer` rewrites a line's or chord part's notes, `steer_steps` a drum grid.
//! Everything is worked out from the pattern's seed, so a made set can be written again later.

use crate::library::{GENRES, PartType, styles_named};
use crate::midi::Note;
use crate::model::ProjectKey;
use crate::shape::{Scale, degree, pitch_of, scale_of};
use crate::steps::{StepLane, StepPattern};
use crate::{PPQ, Ticks};
use serde::{Deserialize, Serialize};

/// The controls, in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    /// Fewer or more notes.
    Density,
    /// Shorter or longer notes.
    Length,
    /// Up to two octaves down or up.
    Octave,
    /// A narrower or wider spread of pitches.
    Range,
    /// On the beat or between the beats.
    Offbeat,
    /// Every bar its own, or every bar like the first.
    Repeat,
    /// Filled gaps, or silence at the end of the phrase.
    Space,
    /// Held pitches or moving ones.
    Motion,
}

impl Control {
    pub const ALL: [Control; 8] = [
        Control::Density,
        Control::Length,
        Control::Octave,
        Control::Range,
        Control::Offbeat,
        Control::Repeat,
        Control::Space,
        Control::Motion,
    ];

    /// The controls that mean something on a drum grid.
    pub const DRUMS: [Control; 4] = [Control::Density, Control::Offbeat, Control::Repeat, Control::Space];

    pub fn label(self) -> &'static str {
        match self {
            Control::Density => "Density",
            Control::Length => "Length",
            Control::Octave => "Octave",
            Control::Range => "Range",
            Control::Offbeat => "Offbeat",
            Control::Repeat => "Repeat",
            Control::Space => "Space",
            Control::Motion => "Motion",
        }
    }
}

/// Furthest a control goes either way.
pub const MAX: i8 = 100;

/// The eight values, by `Control`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Controls([i8; Control::ALL.len()]);

impl Controls {
    pub fn is_neutral(&self) -> bool {
        self.0.iter().all(|&v| v == 0)
    }

    pub fn get(&self, c: Control) -> i8 {
        self.0[c as usize]
    }

    pub fn set(&mut self, c: Control, v: i32) {
        self.0[c as usize] = v.clamp(-(MAX as i32), MAX as i32) as i8;
    }

    /// Both added, each within its range.
    pub fn plus(mut self, other: Controls) -> Controls {
        for c in Control::ALL {
            self.set(c, self.get(c) as i32 + other.get(c) as i32);
        }
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        self.0.iter().all(|v| (-MAX..=MAX).contains(v)).then_some(()).ok_or("pattern control out of range".into())
    }

    /// -1..=1.
    fn amount(&self, c: Control) -> f64 {
        self.get(c) as f64 / MAX as f64
    }
}

/// What a description asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wish {
    pub controls: Controls,
    pub genre: Option<u8>,
    /// Index of a style of the part (`library::styles_named`).
    pub style: Option<u8>,
}

impl Wish {
    pub fn is_empty(&self) -> bool {
        *self == Wish::default()
    }
}

/// Words a description may use, and what they move. A word also matches with an ending
/// ("sync" in "syncopated").
const WORDS: [(&str, Control, i8); 46] = [
    ("busy", Control::Density, 60),
    ("dense", Control::Density, 60),
    ("fast", Control::Density, 50),
    ("driving", Control::Density, 40),
    ("sparse", Control::Density, -60),
    ("minimal", Control::Density, -60),
    ("simple", Control::Density, -40),
    ("slow", Control::Density, -50),
    ("calm", Control::Density, -40),
    ("long", Control::Length, 60),
    ("legato", Control::Length, 80),
    ("sustain", Control::Length, 70),
    ("smooth", Control::Length, 50),
    ("short", Control::Length, -60),
    ("staccato", Control::Length, -80),
    ("pluck", Control::Length, -50),
    ("tight", Control::Length, -40),
    ("high", Control::Octave, 50),
    ("bright", Control::Octave, 50),
    ("low", Control::Octave, -50),
    ("deep", Control::Octave, -50),
    ("dark", Control::Octave, -50),
    ("wide", Control::Range, 60),
    ("big", Control::Range, 50),
    ("narrow", Control::Range, -60),
    ("sync", Control::Offbeat, 60),
    ("offbeat", Control::Offbeat, 70),
    ("off-beat", Control::Offbeat, 70),
    ("funk", Control::Offbeat, 50),
    ("groov", Control::Offbeat, 40),
    ("straight", Control::Offbeat, -70),
    ("steady", Control::Offbeat, -50),
    ("repeat", Control::Repeat, 70),
    ("repetitive", Control::Repeat, 70),
    ("hypnotic", Control::Repeat, 70),
    ("catchy", Control::Repeat, 50),
    ("varied", Control::Repeat, -60),
    ("evolving", Control::Repeat, -70),
    ("spac", Control::Space, 60),
    ("airy", Control::Space, 50),
    ("breath", Control::Space, 50),
    ("melodic", Control::Motion, 40),
    ("flowing", Control::Motion, 50),
    ("jump", Control::Motion, 70),
    ("static", Control::Motion, -70),
    ("drone", Control::Motion, -80),
];

/// Reads a description by its words: a genre's name, a word of a style's name ("walking",
/// "stabs"), and the words in `WORDS`; "less" and "not" turn the next word round. What it does
/// not know it leaves out. `part` is None for the drums.
pub fn read_wish(text: &str, part: Option<PartType>) -> Wish {
    let text = text.to_lowercase();
    let mut wish = Wish {
        // Longest name first, so "drum & bass" is not read as another genre's shorter name.
        genre: (1..GENRES.len())
            .filter(|&i| has_phrase(&text, &GENRES[i].to_lowercase()))
            .max_by_key(|&i| GENRES[i].len())
            .map(|i| i as u8),
        ..Wish::default()
    };
    let words: Vec<&str> = text.split(|c: char| !(c.is_alphanumeric() || c == '-')).filter(|w| !w.is_empty()).collect();
    wish.style = part.and_then(|p| {
        let names = styles_named(p);
        // The part's own name is in every style's name and says nothing.
        let telling = |w: &str| w.len() > 3 && !p.plural().starts_with(w) && !w.starts_with(&p.label().to_lowercase());
        words
            .iter()
            .filter(|w| telling(w))
            .find_map(|w| names.iter().position(|n| n.to_lowercase().split([' ', '-']).any(|x| x == *w)))
            .map(|i| i as u8)
    });
    let mut turn = 1;
    for w in words {
        if matches!(w, "less" | "not" | "no" | "without") {
            turn = -1;
            continue;
        }
        if let Some(&(_, c, v)) = WORDS.iter().find(|(k, ..)| w.starts_with(k)) {
            let sum = wish.controls.get(c) as i32 + turn * v as i32;
            wish.controls.set(c, sum);
        }
        turn = 1;
    }
    wish
}

/// `phrase` in `text`, not as a part of a longer word.
fn has_phrase(text: &str, phrase: &str) -> bool {
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    text.match_indices(phrase).any(|(i, _)| edge(text[..i].chars().next_back()) && edge(text[i + phrase.len()..].chars().next()))
}

const HALF: Ticks = PPQ / 2;
const S16: Ticks = PPQ / 4;

/// The notes that start together: a chord, or one note of a line.
#[derive(Debug, Clone)]
struct Onset {
    start: Ticks,
    notes: Vec<Note>,
}

fn onsets(notes: Vec<Note>) -> Vec<Onset> {
    let mut out: Vec<Onset> = Vec::with_capacity(notes.len());
    for n in notes {
        match out.last_mut() {
            Some(o) if o.start == n.start => o.notes.push(n),
            _ => out.push(Onset { start: n.start, notes: vec![n] }),
        }
    }
    out
}

/// One pattern under the controls. `notes` are sorted by start; what comes back is sorted, inside
/// the clip and numbered from 1.
pub struct Steer<'a> {
    pub controls: &'a Controls,
    pub key: Option<ProjectKey>,
    pub seed: u64,
    pub clip: Ticks,
    pub bar: Ticks,
}

impl Steer<'_> {
    /// Deterministic 0..1 for one onset and one control.
    fn chance(&self, c: Control, i: usize) -> f64 {
        crate::shape::noise(self.seed ^ ((c as u64 + 1) << 48) ^ i as u64)
    }

    pub fn notes(&self, notes: Vec<Note>) -> Vec<Note> {
        if self.controls.is_neutral() || notes.is_empty() {
            return notes;
        }
        let scale = scale_of(&notes, self.key);
        let mut v = onsets(notes);
        self.repeat(&mut v, scale);
        self.density(&mut v);
        self.offbeat(&mut v);
        self.motion(&mut v, scale);
        self.range(&mut v, scale);
        self.octave(&mut v);
        self.space(&mut v);
        self.length(&mut v);
        let end = self.clip.max(PPQ);
        let mut out: Vec<Note> = Vec::with_capacity(v.iter().map(|o| o.notes.len()).sum());
        for o in v.into_iter().filter(|o| o.start < end) {
            for n in o.notes {
                out.push(Note { start: o.start, length: n.length.min(end - o.start).max(1), ..n });
            }
        }
        crate::midi::sort_notes(&mut out);
        out.dedup_by(|b, a| a.start == b.start && a.pitch == b.pitch);
        for (id, n) in out.iter_mut().enumerate() {
            n.id = id as u32 + 1;
        }
        out
    }

    /// Up: a bar plays the first bar's rhythm on its own chord, or the first bar's line moved to
    /// where this bar starts. Down: later bars change notes.
    fn repeat(&self, v: &mut Vec<Onset>, scale: Scale) {
        let r = self.controls.amount(Control::Repeat);
        if r == 0.0 || self.clip <= self.bar {
            return;
        }
        if r < 0.0 {
            for (i, o) in v.iter_mut().enumerate().filter(|(_, o)| o.start >= self.bar) {
                if self.chance(Control::Repeat, i) < -0.6 * r {
                    turn(o, scale, if i % 2 == 0 { 2 } else { -1 });
                }
            }
            return;
        }
        let first: Vec<Onset> = v.iter().take_while(|o| o.start < self.bar).cloned().collect();
        let mut out = first.clone();
        let mut start = self.bar;
        while start < self.clip {
            let own: Vec<Onset> = v.iter().filter(|o| (start..start + self.bar).contains(&o.start)).cloned().collect();
            if own.is_empty() || first.is_empty() || self.chance(Control::Repeat, (start / self.bar) as usize) >= r {
                out.extend(own);
            } else {
                out.extend(first.iter().map(|o| repeated(o, &first, &own, start, scale)));
            }
            start += self.bar;
        }
        *v = out;
    }

    /// Up: an onset with room after it plays again halfway. Down: onsets fall out, those between
    /// the beats first; the first stays.
    fn density(&self, v: &mut Vec<Onset>) {
        let d = self.controls.amount(Control::Density);
        if d < 0.0 {
            let mut i = 0;
            v.retain(|o| {
                let hold = if i == 0 {
                    0.0
                } else if o.start % self.bar == 0 {
                    0.3
                } else if o.start % PPQ == 0 {
                    0.75
                } else {
                    1.0
                };
                i += 1;
                self.chance(Control::Density, i) >= -d * hold
            });
            return;
        }
        for pass in 0..(2.0 * d).ceil() as usize {
            let mut out = Vec::with_capacity(2 * v.len());
            for (i, o) in v.iter().enumerate() {
                let gap = v.get(i + 1).map_or(self.clip, |n| n.start) - o.start;
                let half = (gap / 2 / S16) * S16;
                if half < S16 || self.chance(Control::Density, i + 1000 * pass) >= d {
                    out.push(o.clone());
                    continue;
                }
                let mut a = o.clone();
                let mut b = Onset { start: o.start + half, notes: o.notes.clone() };
                for (x, y) in a.notes.iter_mut().zip(&mut b.notes) {
                    let whole = x.length;
                    x.length = whole.min(half);
                    y.length = (whole - half).clamp(S16 / 2, gap - half);
                    y.velocity = (x.velocity as u32 * 85 / 100).max(1) as u8;
                }
                out.push(a);
                out.push(b);
            }
            *v = out;
        }
    }

    /// Up: notes on a beat (bar lines aside) move half a beat on; chords that only change on bar
    /// lines come in half a beat early. Down: notes between the beats move back to theirs.
    fn offbeat(&self, v: &mut Vec<Onset>) {
        let f = self.controls.amount(Control::Offbeat);
        if f == 0.0 {
            return;
        }
        if f > 0.0 && v.iter().all(|o| o.start % self.bar == 0) {
            for i in 1..v.len() {
                if self.chance(Control::Offbeat, i) < f {
                    v[i].start -= HALF;
                    v[i].notes.iter_mut().for_each(|n| n.length += HALF);
                    let room = v[i].start - v[i - 1].start;
                    v[i - 1].notes.iter_mut().for_each(|n| n.length = n.length.min(room));
                }
            }
            return;
        }
        let mut taken: Vec<Ticks> = v.iter().map(|o| o.start).collect();
        for (i, o) in v.iter_mut().enumerate() {
            let to = match o.start % PPQ {
                0 if f > 0.0 && o.start % self.bar != 0 => o.start + HALF,
                r if f < 0.0 && r != 0 => o.start - r,
                _ => continue,
            };
            if self.chance(Control::Offbeat, i) >= f.abs() {
                continue;
            }
            // Where something plays already, a pushed note stays; one pulled to the beat gives way.
            if taken.contains(&to) {
                if f < 0.0 {
                    o.notes.clear();
                }
                continue;
            }
            o.start = to;
            taken.push(to);
        }
        v.retain(|o| !o.notes.is_empty());
        v.sort_by_key(|o| o.start);
    }

    /// Up: a note that hardly moves from the one before steps away from it, up and down in turn;
    /// every other chord turns over. Down: notes stay where the one before was.
    fn motion(&self, v: &mut [Onset], scale: Scale) {
        let m = self.controls.amount(Control::Motion);
        let mut up = true;
        for i in 1..v.len() {
            if self.chance(Control::Motion, i) >= m.abs() {
                continue;
            }
            let before = v[i - 1].notes[0].pitch;
            let line = v[i].notes.len() == 1 && v[i - 1].notes.len() == 1;
            if m > 0.0 && (!line || (v[i].notes[0].pitch as i32 - before as i32).abs() < 3) {
                turn(&mut v[i], scale, if up { 2 } else { -2 });
                up = !up;
            } else if m < 0.0 && line {
                v[i].notes[0].pitch = before;
            }
        }
    }

    /// A line's distance from its middle, scaled from a tenth to twice; a chord's outer notes open
    /// by an octave or fold back into one.
    fn range(&self, v: &mut [Onset], scale: Scale) {
        let g = self.controls.amount(Control::Range);
        if g == 0.0 {
            return;
        }
        let mut degrees: Vec<i32> = v.iter().filter(|o| o.notes.len() == 1).map(|o| degree(o.notes[0].pitch as i32, scale).0).collect();
        degrees.sort_unstable();
        let middle = degrees.get(degrees.len() / 2).copied().unwrap_or(0);
        let by = if g < 0.0 { 1.0 + 0.9 * g } else { 1.0 + g };
        for o in v {
            if let [n] = &mut o.notes[..] {
                let d = degree(n.pitch as i32, scale).0;
                n.pitch = in_midi(pitch_of(middle + ((d - middle) as f64 * by).round() as i32, scale));
                continue;
            }
            let low = o.notes.iter().map(|n| n.pitch).min().unwrap_or(0);
            let high = o.notes.iter().map(|n| n.pitch).max().unwrap_or(0);
            for n in &mut o.notes {
                let p = n.pitch as i32;
                n.pitch = in_midi(match n.pitch {
                    x if g > 0.3 && x == high => p + 12,
                    x if g > 0.7 && x == low => p - 12,
                    x if g < 0.0 && x > low + 12 => p - 12,
                    _ => p,
                });
            }
        }
    }

    fn octave(&self, v: &mut [Onset]) {
        let by = 12 * (2.0 * self.controls.amount(Control::Octave)).round() as i32;
        for n in v.iter_mut().flat_map(|o| &mut o.notes) {
            n.pitch = in_midi(n.pitch as i32 + by);
        }
    }

    /// Up: the end of each two-bar phrase falls silent, up to three quarters of it. Down: notes
    /// reach towards the next.
    fn space(&self, v: &mut Vec<Onset>) {
        let s = self.controls.amount(Control::Space);
        if s > 0.0 {
            let phrase = (2 * self.bar).min(self.clip.max(PPQ));
            let sounding = ((phrase as f64 * (1.0 - 0.75 * s)) as Ticks / S16).max(1) * S16;
            v.retain(|o| o.start % phrase < sounding);
            for o in v {
                let left = sounding - o.start % phrase;
                o.notes.iter_mut().for_each(|n| n.length = n.length.min(left));
            }
        } else if s < 0.0 {
            self.stretch(v, |length, gap| length + ((gap - length) as f64 * -s) as Ticks);
        }
    }

    fn length(&self, v: &mut [Onset]) {
        let l = self.controls.amount(Control::Length);
        if l != 0.0 {
            self.stretch(v, |length, _| (length as f64 * (2.0 * l).exp2()) as Ticks);
        }
    }

    /// Give each note the length `to` works out from its own and the time to the next onset, which
    /// it reaches at most (or keeps the length it had, when it already rang over).
    fn stretch(&self, v: &mut [Onset], to: impl Fn(Ticks, Ticks) -> Ticks) {
        for i in 0..v.len() {
            let gap = v.get(i + 1).map_or(self.clip.max(PPQ), |n| n.start) - v[i].start;
            for n in &mut v[i].notes {
                n.length = to(n.length, gap).clamp(S16 / 4, gap.max(n.length).max(S16 / 4));
            }
        }
    }
}

fn in_midi(p: i32) -> u8 {
    // By octaves, so a note keeps its name.
    let mut p = p;
    while p < 0 {
        p += 12;
    }
    while p > 127 {
        p -= 12;
    }
    p as u8
}

/// A line's note moved by scale steps; a chord turned over (its lowest note an octave up, or its
/// highest an octave down).
fn turn(o: &mut Onset, scale: Scale, steps: i32) {
    if let [n] = &mut o.notes[..] {
        n.pitch = in_midi(pitch_of(degree(n.pitch as i32, scale).0 + steps, scale));
        return;
    }
    let moved = if steps > 0 { o.notes.iter_mut().min_by_key(|n| n.pitch) } else { o.notes.iter_mut().max_by_key(|n| n.pitch) };
    if let Some(n) = moved {
        n.pitch = in_midi(n.pitch as i32 + 12 * steps.signum());
    }
}

/// An onset of the first bar as the bar at `start` repeats it.
fn repeated(o: &Onset, first: &[Onset], own: &[Onset], start: Ticks, scale: Scale) -> Onset {
    let at = start + o.start;
    if let [n] = &o.notes[..] {
        let from = degree(first[0].notes[0].pitch as i32, scale).0;
        let to = degree(own[0].notes[0].pitch as i32, scale).0;
        let d = degree(n.pitch as i32, scale).0;
        return Onset { start: at, notes: vec![Note { pitch: in_midi(pitch_of(d + to - from, scale)), ..*n }] };
    }
    let chord = own.iter().rev().find(|c| c.start <= at).unwrap_or(&own[0]);
    Onset {
        start: at,
        notes: chord.notes.iter().map(|n| Note { length: o.notes[0].length, velocity: o.notes[0].velocity, ..*n }).collect(),
    }
}

const KICK: u8 = 36;
const SNARE: u8 = 37;
const HAT: u8 = 38;
const PADS: std::ops::Range<u8> = 36..42;
const STEPS: u16 = 16;

/// A drum groove under the controls the drums have (`Control::DRUMS`). The first kick stays.
pub fn steer_steps(mut p: StepPattern, controls: &Controls, seed: u64) -> StepPattern {
    let roll = |c: Control, pad: u8, step: u16| crate::shape::noise(seed ^ ((c as u64 + 1) << 48) ^ ((pad as u64) << 8) ^ step as u64);
    let hit = |p: StepPattern, pad: u8, step: u16, v: i32| p.toggled(pad, step).with_lane(pad, step, StepLane::Velocity, v);
    let level = |p: &StepPattern, pad: u8, step: u16| p.cell(pad, step).map(|c| c.velocity as i32);

    let r = controls.amount(Control::Repeat);
    for pad in PADS {
        for step in STEPS / 2..STEPS {
            if roll(Control::Repeat, pad, step) >= r.abs() * if r < 0.0 { 0.3 } else { 1.0 } {
                continue;
            }
            let (now, first) = (level(&p, pad, step), level(&p, pad, step - STEPS / 2));
            p = match (r > 0.0, now, first) {
                (true, None, Some(v)) => hit(p, pad, step, v),
                (true, Some(_), None) => p.toggled(pad, step),
                (false, Some(_), _) if pad != SNARE => p.toggled(pad, step),
                (false, None, _) if pad != SNARE => hit(p, pad, step, 60),
                _ => p,
            };
        }
    }

    let d = controls.amount(Control::Density);
    let f = controls.amount(Control::Offbeat);
    let s = controls.amount(Control::Space);
    let sounding = (STEPS as f64 * (1.0 - 0.75 * s)).round() as u16;
    for pad in PADS {
        for step in 0..STEPS {
            let Some(v) = level(&p, pad, step) else {
                // Ghost hits: mostly hats, a few snares; less space adds them at the end of the bar.
                let some = match pad {
                    HAT => 0.8,
                    SNARE => 0.25,
                    _ => 0.0,
                };
                let end = if step >= STEPS - 4 && pad == SNARE { -s } else { 0.0 };
                if roll(Control::Density, pad, step) < (d * some).max(end) {
                    p = hit(p, pad, step, 52);
                }
                continue;
            };
            if pad == KICK && step == 0 {
                continue;
            }
            let hold = if step % 4 == 0 { 0.5 } else { 1.0 };
            if (s > 0.0 && step >= sounding) || roll(Control::Density, pad, step) < -d * hold {
                p = p.toggled(pad, step);
                continue;
            }
            // Between the beats means two steps on; the snare holds the groove together.
            let to = match step % 4 {
                0 if f > 0.0 => step + 2,
                2 if f < 0.0 => step - 2,
                _ => continue,
            };
            if pad != SNARE && roll(Control::Offbeat, pad, step) < f.abs() {
                p = p.toggled(pad, step);
                if p.cell(pad, to).is_none() {
                    p = hit(p, pad, to, v);
                }
            }
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{LibPattern, MadeSet, create_drum_set, patterns_of};

    const BAR: Ticks = 4 * PPQ;

    fn made(part: Option<PartType>, c: Control, v: i32) -> Vec<LibPattern> {
        let mut controls = Controls::default();
        controls.set(c, v);
        patterns_of(MadeSet { controls, ..MadeSet::first(part, 0) }, None, 4 * BAR, BAR)
    }

    /// The whole set as one number, to compare the two ends of a control.
    fn sum(set: &[LibPattern], f: impl Fn(&Note) -> f64) -> f64 {
        set.iter().flat_map(|p| &p.notes).map(f).sum()
    }

    fn mean(set: &[LibPattern], f: impl Fn(&Note) -> f64) -> f64 {
        sum(set, f) / sum(set, |_| 1.0)
    }

    #[test]
    fn each_control_moves_its_own_quality() {
        for part in PartType::ALL {
            let ends = |c| (made(Some(part), c, -100), made(Some(part), c, 100));
            let (less, more) = ends(Control::Density);
            assert!(sum(&less, |_| 1.0) < 0.8 * sum(&more, |_| 1.0), "{part:?} density");
            let (short, long) = ends(Control::Length);
            assert!(mean(&short, |n| n.length as f64) < 0.5 * mean(&long, |n| n.length as f64), "{part:?} length");
            let (low, high) = ends(Control::Octave);
            assert!((mean(&high, |n| n.pitch as f64) - mean(&low, |n| n.pitch as f64) - 48.0).abs() < 0.1, "{part:?} octave");
            let (on, off) = ends(Control::Offbeat);
            let between = |n: &Note| f64::from(u8::from(n.start % PPQ != 0));
            assert!(mean(&on, between) < 0.1 && mean(&off, between) > 0.5, "{part:?} offbeat");
            let (full, silent) = ends(Control::Space);
            assert!(sum(&silent, |n| n.length as f64) < 0.5 * sum(&full, |n| n.length as f64), "{part:?} space");
        }
        let spread = |set: &[LibPattern]| {
            let of = |p: &LibPattern| {
                let pitches = || p.notes.iter().map(|n| n.pitch as i32);
                pitches().max().unwrap_or(0) - pitches().min().unwrap_or(0)
            };
            set.iter().map(of).sum::<i32>()
        };
        assert!(spread(&made(Some(PartType::Lead), Control::Range, -100)) < 20);
        assert!(spread(&made(Some(PartType::Lead), Control::Range, 100)) > 100);
    }

    #[test]
    fn repeat_plays_the_first_bars_rhythm_again_and_motion_can_hold_a_note() {
        for p in made(Some(PartType::Lead), Control::Repeat, 100) {
            let bar = |b: Ticks| p.notes.iter().filter(|n| n.start / BAR == b).map(|n| n.start % BAR).collect::<Vec<_>>();
            assert!((1..4).all(|b| bar(b) == bar(0)), "{}", p.name);
        }
        for p in made(Some(PartType::Lead), Control::Motion, -100) {
            assert!(p.notes.iter().all(|n| n.pitch == p.notes[0].pitch), "{}", p.name);
        }
    }

    #[test]
    fn steered_patterns_are_valid_and_neutral_ones_untouched() {
        for part in [None, Some(PartType::Chords), Some(PartType::Lead)] {
            for c in Control::ALL {
                for v in [-100, -37, 60, 100] {
                    for p in made(part, c, v) {
                        crate::midi::validate_notes(&p.notes).unwrap_or_else(|e| panic!("{part:?} {c:?} {v} {}: {e}", p.name));
                        assert!(!p.notes.is_empty() && p.notes.iter().all(|n| n.start + n.length <= 4 * BAR), "{part:?} {c:?} {v}");
                    }
                }
            }
        }
        assert_eq!(made(None, Control::Density, 0), create_drum_set(0, 0));
        let hits = |v| made(None, Control::Density, v).iter().map(|p| p.notes.len()).sum::<usize>();
        assert!(hits(-80) < hits(0) && hits(0) < hits(80));
    }

    #[test]
    fn a_description_is_read_by_its_words() {
        let w = read_wish("Busy, offbeat walking line, less high, for drum & bass", Some(PartType::Bass));
        assert_eq!((w.controls.get(Control::Density), w.controls.get(Control::Offbeat)), (60, 70));
        assert_eq!(w.controls.get(Control::Octave), -50);
        assert_eq!(w.genre.map(|g| GENRES[g as usize]), Some("Drum & bass"));
        assert_eq!(w.style.map(|s| styles_named(PartType::Bass)[s as usize]), Some("Walking bass"));
        assert!(read_wish("something for my cousin's popcorn stand", Some(PartType::Lead)).is_empty());
    }
}
