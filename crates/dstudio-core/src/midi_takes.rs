//! The takes of a looped MIDI recording (spec 074): the notes of every pass, and which pass the
//! clip plays where.
//!
//! `MidiClip::notes` are always what plays, so everything else reads and edits a clip with takes
//! like any other. The takes catch up when one is picked: what was edited since goes into the take
//! that was playing there ([`MidiTakes::with_edits`]).

use crate::midi::{self, MidiClip, Note};
use crate::model::Ticks;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// More than any recording needs; they bound what a project file can ask for.
const MAX_TAKES: usize = 4096;
const MAX_PARTS: usize = 4096;

/// From `start` (ticks into the clip) on, the clip plays take `take`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakePart {
    pub start: Ticks,
    pub take: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiTakes {
    /// The notes of each take, the oldest take first, relative to the clip start.
    pub all: Vec<Vec<Note>>,
    /// What plays where, in order: the first part from the clip start, the last to its end.
    pub parts: Vec<TakePart>,
}

/// A clip's notes with its takes, as [`crate::Command::SetMidiTakes`] sets them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiTakeState {
    pub notes: Vec<Note>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub takes: Option<MidiTakes>,
}

/// Gives every note whose id was already used a new one.
fn renumber(notes: &mut [Note]) {
    let mut next = notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
    let mut used = HashSet::new();
    for n in notes {
        if !used.insert(n.id) {
            n.id = next;
            next += 1;
        }
    }
}

impl MidiTakes {
    /// `all`, with take `take` playing all through.
    pub fn new(all: Vec<Vec<Note>>, take: usize) -> Self {
        MidiTakes { all, parts: vec![TakePart { start: 0, take }] }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.all.is_empty() || self.all.len() > MAX_TAKES || self.parts.len() > MAX_PARTS {
            return Err(format!("a clip has 1 to {MAX_TAKES} takes and at most {MAX_PARTS} parts"));
        }
        if self.parts.first().is_none_or(|p| p.start != 0) || self.parts.windows(2).any(|w| w[1].start <= w[0].start) {
            return Err("the parts of a comp go from the start of the clip on, in order".into());
        }
        if let Some(p) = self.parts.iter().find(|p| p.take >= self.all.len()) {
            return Err(format!("there is no take {}", p.take + 1));
        }
        self.all.iter().try_for_each(|t| midi::validate_notes(t))
    }

    /// (start, end, take) of each part of a clip `length` ticks long.
    pub fn ranges(&self, length: Ticks) -> Vec<(Ticks, Ticks, usize)> {
        let ends = self.parts.iter().skip(1).map(|p| p.start).chain([Ticks::MAX]);
        self.parts.iter().zip(ends).map(|(p, end)| (p.start, end.min(length), p.take)).filter(|r| r.1 > r.0).collect()
    }

    /// The notes the parts play. One that rings on into another take's part stops there.
    pub fn played(&self) -> Vec<Note> {
        let part = |(from, to, take): (Ticks, Ticks, usize)| {
            let of_it = self.all[take].iter().filter(move |n| n.start >= from && n.start < to);
            of_it.map(move |n| Note { length: n.length.min(to - n.start), ..*n })
        };
        let mut notes: Vec<Note> = self.ranges(Ticks::MAX).into_iter().flat_map(part).collect();
        renumber(&mut notes);
        midi::sort_notes(&mut notes);
        notes
    }

    /// The takes with the clip's edits in them: where a take plays it has the clip's `notes`.
    pub fn with_edits(&self, notes: &[Note]) -> MidiTakes {
        let mut out = self.clone();
        if notes == self.played() {
            return out;
        }
        for (from, to, take) in self.ranges(Ticks::MAX) {
            let own = &self.all[take];
            let inside = |n: &&Note| n.start >= from && n.start < to;
            // A note that only stops where the next part begins still rings on in its take.
            let whole = |n: &Note| {
                let cut = n.start + n.length == to;
                let same = |k: &&Note| (k.pitch, k.start, k.velocity, k.muted) == (n.pitch, n.start, n.velocity, n.muted);
                own.iter().find(same).filter(|k| cut && k.length > n.length).copied().unwrap_or(*n)
            };
            let edited = &mut out.all[take];
            edited.retain(|n| !inside(&n));
            edited.extend(notes.iter().filter(inside).map(whole));
            renumber(edited);
            midi::sort_notes(edited);
        }
        out
    }

    /// Take `take` playing from `from` to `to`; the end of the clip is `length`.
    fn over(mut self, take: usize, from: Ticks, to: Ticks, length: Ticks) -> MidiTakes {
        // What played at `to` goes on there.
        let after = self.parts.iter().rev().find(|p| p.start <= to).copied();
        self.parts.retain(|p| p.start < from || p.start > to);
        self.parts.push(TakePart { start: from, take });
        if let Some(p) = after.filter(|_| to < length) {
            self.parts.push(TakePart { start: to, ..p });
        } else {
            self.parts.retain(|p| p.start <= from);
        }
        self.parts.sort_by_key(|p| p.start);
        self.parts.dedup_by_key(|p| p.take);
        self
    }

    /// The two halves of the takes where their clip is split `at` ticks in.
    pub(crate) fn split(&self, at: Ticks) -> (MidiTakes, MidiTakes) {
        let (mut left, mut right) = (self.clone(), self.clone());
        for (l, r) in left.all.iter_mut().zip(&mut right.all) {
            l.retain(|n| n.start < at);
            l.iter_mut().for_each(|n| n.length = n.length.min(at - n.start));
            r.retain(|n| n.start + n.length > at);
            for n in r.iter_mut() {
                let end = n.start + n.length - at;
                n.start = (n.start - at).max(0);
                n.length = end - n.start;
            }
            midi::sort_notes(r);
        }
        left.parts.retain(|p| p.start < at);
        let here = right.parts.iter().rposition(|p| p.start <= at).unwrap_or(0);
        right.parts.drain(..here);
        right.parts.iter_mut().for_each(|p| p.start = (p.start - at).max(0));
        (left, right)
    }
}

impl MidiClip {
    /// The clip's takes when there is one to choose. A pattern clip plays its grid instead.
    pub fn take_choice(&self) -> Option<&MidiTakes> {
        self.takes.as_ref().filter(|t| t.all.len() > 1 && self.pattern.is_none())
    }

    fn takes_now(&self) -> Result<MidiTakes, String> {
        let takes = self.take_choice().ok_or_else(|| format!("clip {} has no takes", self.id.0))?;
        Ok(takes.with_edits(&self.notes))
    }

    /// The clip with take `take` playing from `from` to `to` (ticks into it, clamped to it).
    pub fn with_midi_take_over(&self, take: usize, from: Ticks, to: Ticks) -> Result<MidiTakeState, String> {
        let takes = self.takes_now()?;
        if take >= takes.all.len() {
            return Err(format!("clip {} has no take {}", self.id.0, take + 1));
        }
        let (from, to) = (from.clamp(0, self.length), to.clamp(0, self.length));
        if to <= from {
            return Err("the range is empty".into());
        }
        let takes = takes.over(take, from, to, self.length);
        Ok(MidiTakeState { notes: takes.played(), takes: Some(takes) })
    }

    /// The clip without take `take`: the newest of the others plays where it did.
    pub fn without_midi_take(&self, take: usize) -> Result<MidiTakeState, String> {
        let mut takes = self.takes_now()?;
        if take >= takes.all.len() {
            return Err(format!("clip {} has no take {}", self.id.0, take + 1));
        }
        takes.all.remove(take);
        let newest = takes.all.len() - 1;
        for p in &mut takes.parts {
            p.take = match p.take {
                t if t == take => newest,
                t if t > take => t - 1,
                t => t,
            };
        }
        takes.parts.dedup_by_key(|p| p.take);
        Ok(MidiTakeState { notes: takes.played(), takes: Some(takes) })
    }

    /// The clip with `passes` recorded over it: they join its takes, or what it played is the first
    /// of them. Pass `take` plays.
    pub(crate) fn with_passes(&self, passes: &[Vec<Note>], take: usize) -> MidiTakeState {
        let mut all = match &self.takes {
            Some(t) => t.with_edits(&self.notes).all,
            None if self.notes.is_empty() => Vec::new(),
            None => vec![self.notes.clone()],
        };
        let take = all.len() + take;
        all.extend_from_slice(passes);
        let takes = MidiTakes::new(all, take);
        MidiTakeState { notes: takes.played(), takes: Some(takes) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PPQ;

    fn note(id: u32, pitch: u8, beat: Ticks, beats: Ticks) -> Note {
        Note { id, pitch, start: beat * PPQ, length: beats * PPQ, velocity: 100, muted: false }
    }

    /// Four beats with three takes, the last playing: a note on beats 1 and 3 in each, two beats
    /// long in the last.
    fn clip() -> MidiClip {
        let take = |k: u32, len| vec![note(1, 60 + k as u8, 0, len), note(2, 70 + k as u8, 2, len)];
        let takes = MidiTakes::new(vec![take(0, 1), take(1, 1), take(2, 2)], 2);
        MidiClip { notes: takes.played(), takes: Some(takes), ..MidiClip::empty(0, 4 * PPQ) }
    }

    fn set(c: &MidiClip, s: Result<MidiTakeState, String>) -> MidiClip {
        let s = s.unwrap();
        s.takes.as_ref().unwrap().validate().unwrap();
        MidiClip { notes: s.notes, takes: s.takes, ..c.clone() }
    }

    fn pitches(c: &MidiClip) -> Vec<u8> {
        c.notes.iter().map(|n| n.pitch).collect()
    }

    fn parts(c: &MidiClip) -> Vec<(Ticks, Ticks, usize)> {
        c.takes.as_ref().unwrap().ranges(c.length).into_iter().map(|(a, b, t)| (a / PPQ, b / PPQ, t)).collect()
    }

    #[test]
    fn a_range_plays_another_take_and_notes_stop_at_its_edges() {
        let c = clip();
        let c = set(&c, c.with_midi_take_over(0, PPQ, 3 * PPQ));
        assert_eq!(parts(&c), [(0, 1, 2), (1, 3, 0), (3, 4, 2)]);
        assert_eq!(c.notes.iter().map(|n| (n.pitch, n.length / PPQ)).collect::<Vec<_>>(), [(62, 1), (70, 1)]);
        let c = set(&c, c.with_midi_take_over(1, 2 * PPQ, 4 * PPQ));
        assert_eq!((parts(&c), pitches(&c)), (vec![(0, 1, 2), (1, 2, 0), (2, 4, 1)], vec![62, 71]));
        // A take over all of it leaves one part, and the cut note rings on again.
        let c = set(&c, c.with_midi_take_over(2, 0, 9 * PPQ));
        assert_eq!((parts(&c), &c.notes), (vec![(0, 4, 2)], &clip().notes));
    }

    #[test]
    fn edits_stay_with_the_take_they_were_made_in() {
        let mut c = clip();
        c.notes[1].pitch = 40;
        c.notes.push(note(9, 41, 3, 1));
        let first = set(&c, c.with_midi_take_over(0, 0, 4 * PPQ));
        assert_eq!(pitches(&first), [60, 70]);
        let back = set(&first, first.with_midi_take_over(2, 0, 4 * PPQ));
        assert_eq!(pitches(&back), [62, 40, 41]);
    }

    #[test]
    fn a_deleted_take_gives_way_to_the_newest_other() {
        let c = clip();
        let c = set(&c, c.with_midi_take_over(0, 0, PPQ));
        let less = set(&c, c.without_midi_take(2));
        assert_eq!((parts(&less), pitches(&less)), (vec![(0, 1, 0), (1, 4, 1)], vec![60, 71]));
        let one = set(&less, less.without_midi_take(0));
        assert_eq!((pitches(&one), one.take_choice()), (vec![61, 71], None));
    }

    #[test]
    fn split_clips_keep_their_part_of_every_take() {
        let c = clip();
        let c = set(&c, c.with_midi_take_over(0, 0, PPQ));
        let (l, r) = c.takes.as_ref().unwrap().split(3 * PPQ);
        assert_eq!((l.ranges(3 * PPQ).len(), r.ranges(PPQ)), (2, vec![(0, PPQ, 2)]));
        assert_eq!(l.all[2].iter().map(|n| n.length / PPQ).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(r.all.iter().map(Vec::len).collect::<Vec<_>>(), [0, 0, 1]);
        assert_eq!((r.all[2][0].start, r.all[2][0].length), (0, PPQ));
        l.validate().unwrap();
        r.validate().unwrap();
    }
}
