//! Comping: one performance built from the takes of a looped recording (spec 060).
//!
//! The passes of a looped recording sit one after another in one file, and a clip plays one of
//! them: its take. A comp says where the clip plays another take instead. Its parts are ranges
//! of the file the clip would play without them, so trims, splits, moves, warping and loops need
//! no care of their own. For playback a copy of the audio is made with the parts put in place and
//! a short crossfade at each boundary (`se_asset_comp`), and the clip plays that copy
//! ([`Clip::copy_key`]), as a reversed clip plays a reversed one.

use crate::model::{AssetId, Clip};
use crate::warp::Transient;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// More parts than any performance needs; bounds what a project file can ask for.
pub const MAX_PARTS: usize = 4096;

/// From file frame `start` to `end` the clip plays what is `shift` frames further on in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CompPart {
    pub start: u64,
    pub end: u64,
    pub shift: i64,
}

/// What a clip plays of its recording's takes, as [`crate::Command::SetClipTakes`] sets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipTakes {
    pub source_offset: u64,
    pub takes: Vec<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comp: Vec<CompPart>,
}

/// The copy of an asset's audio a clip plays: with its comp, back to front, or both.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CopyKey {
    pub asset: AssetId,
    pub comp: Vec<CompPart>,
    pub reverse: bool,
}

/// Parts in order, none empty, none overlapping, within a file of `asset_frames`.
pub fn validate(comp: &[CompPart], asset_frames: u64) -> Result<(), String> {
    if comp.len() > MAX_PARTS {
        return Err(format!("a comp has at most {MAX_PARTS} parts"));
    }
    if comp.iter().any(|p| p.end <= p.start) || comp.windows(2).any(|w| w[1].start < w[0].end) {
        return Err("the parts of a comp must be in order and not overlap".into());
    }
    if comp.iter().any(|p| p.end > asset_frames || p.shift.unsigned_abs() > asset_frames) {
        return Err("a comp reaches past the end of its recording".into());
    }
    Ok(())
}

impl Clip {
    /// The copy this clip plays, or `None` when it plays the file as it is.
    pub fn copy_key(&self) -> Option<CopyKey> {
        (self.warp.reverse || !self.comp.is_empty()).then(|| CopyKey {
            asset: self.asset,
            comp: self.comp.clone(),
            reverse: self.warp.reverse,
        })
    }

    /// The clip's takes as they are now.
    pub fn take_state(&self) -> ClipTakes {
        ClipTakes { source_offset: self.source_offset, takes: self.takes.clone(), comp: self.comp.clone() }
    }

    /// The transients of the clip's audio, given those of its file (in file order): with a comp,
    /// each part has those of the take it plays.
    pub fn comp_transients<'a>(&self, detected: &'a [Transient]) -> Cow<'a, [Transient]> {
        if self.comp.is_empty() {
            return Cow::Borrowed(detected);
        }
        let mut all: Vec<Transient> =
            detected.iter().filter(|t| !self.comp.iter().any(|p| (p.start..p.end).contains(&t.source))).copied().collect();
        for p in &self.comp {
            let source = |t: &Transient| u64::try_from(t.source as i64 - p.shift).ok().filter(|s| (p.start..p.end).contains(s));
            all.extend(detected.iter().filter_map(|t| Some(Transient { source: source(t)?, ..*t })));
        }
        all.sort_unstable_by_key(|t| t.source);
        Cow::Owned(all)
    }

    /// What plays where, over the clip's source window: (first frame, end, index of the take),
    /// neighbours with the same take joined. Empty for a clip without takes.
    pub fn take_parts(&self) -> Vec<(u64, u64, usize)> {
        let Some(base) = self.current_take() else { return Vec::new() };
        let (from, to) = (self.source_offset, self.source_offset + self.source_length);
        let mut out: Vec<(u64, u64, usize)> = Vec::new();
        let mut push = |a: u64, b: u64, take: usize| {
            if b <= a {
                return;
            }
            match out.last_mut() {
                Some(last) if last.2 == take => last.1 = b,
                _ => out.push((a, b, take)),
            }
        };
        let mut at = from;
        for p in &self.comp {
            let (a, b) = (p.start.max(from), p.end.min(to));
            if b <= a {
                continue;
            }
            push(at, a, base);
            push(a, b, self.takes.iter().position(|&d| d == p.shift).unwrap_or(base));
            at = b;
        }
        push(at, to, base);
        out
    }

    /// The takes with take `take` playing from file frame `from` to `to` (frames of the clip's
    /// own window, clamped to it). A take that then plays the whole clip is the clip's take, with
    /// no comp. The error says why the take can't play there.
    pub fn with_take_over(&self, take: usize, from: u64, to: u64, asset_frames: u64) -> Result<ClipTakes, String> {
        let &shift = self.takes.get(take).ok_or_else(|| format!("clip {} has no take {}", self.id.0, take + 1))?;
        let (first, last) = (self.source_offset, self.source_offset + self.source_length);
        let (from, to) = (from.clamp(first, last), to.clamp(first, last));
        if to <= from {
            return Err("the range is empty".into());
        }
        if (from as i64 + shift) < 0 || to as i64 + shift > asset_frames as i64 {
            return Err(format!("take {} is outside the recording", take + 1));
        }
        // A part at the clip's edge goes on past it, so that nothing of another take sounds in the
        // crossfade there or when the edge is pulled out.
        let part = CompPart { start: if from == first { 0 } else { from }, end: if to == last { asset_frames } else { to }, shift };
        let mut comp: Vec<CompPart> = Vec::with_capacity(self.comp.len() + 2);
        for p in &self.comp {
            comp.extend([CompPart { end: p.end.min(part.start), ..*p }, CompPart { start: p.start.max(part.end), ..*p }]);
        }
        comp.push(part);
        comp.retain(|p| p.end > p.start && p.shift != 0);
        comp.sort_unstable_by_key(|p| p.start);
        comp.dedup_by(|next, prev| {
            let joined = next.shift == prev.shift && next.start == prev.end;
            if joined {
                prev.end = next.end;
            }
            joined
        });
        let edited = Clip { comp, ..self.clone() };
        if let [(_, _, only)] = edited.take_parts()[..] {
            let (source_offset, takes) = self.with_take(only, asset_frames)?;
            return Ok(ClipTakes { source_offset, takes, comp: Vec::new() });
        }
        Ok(edited.take_state())
    }

    /// The takes without take `take`. Where it played, the clip's own take plays; without that
    /// one, the last of the others becomes the clip's take.
    pub fn without_take(&self, take: usize, asset_frames: u64) -> Result<ClipTakes, String> {
        let &gone = self.takes.get(take).ok_or_else(|| format!("clip {} has no take {}", self.id.0, take + 1))?;
        if self.takes.len() < 2 {
            return Err("a clip keeps its last take".into());
        }
        let mut s = self.take_state();
        s.takes.remove(take);
        s.comp.retain(|p| p.shift != gone);
        if gone != 0 {
            return Ok(s);
        }
        let d = s.takes[s.takes.len() - 1];
        let (offset, _) = Clip { takes: vec![d], ..self.clone() }.with_take(0, asset_frames)?;
        s.source_offset = offset;
        s.takes.iter_mut().for_each(|x| *x -= d);
        // The parts stay where they are in the clip, whose frames all moved by `d`.
        s.comp.retain(|p| p.shift != d);
        for p in &mut s.comp {
            let moved = |f: u64| (f as i64 + d).clamp(0, asset_frames as i64) as u64;
            *p = CompPart { start: moved(p.start), end: moved(p.end), shift: p.shift - d };
        }
        s.comp.retain(|p| p.end > p.start);
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Four takes of 100 frames in a file of 400, playing the second.
    fn clip() -> Clip {
        Clip {
            id: crate::model::ClipId(1),
            asset: AssetId(1),
            name: "Vocal".into(),
            start: 0,
            source_offset: 100,
            source_length: 100,
            gain: 1.0,
            warp: Default::default(),
            disabled: false,
            clip_loop: None,
            fades: Default::default(),
            takes: vec![-100, 0, 100, 200],
            comp: Vec::new(),
        }
    }

    fn with(c: &Clip, s: ClipTakes) -> Clip {
        validate(&s.comp, 400).unwrap();
        Clip { source_offset: s.source_offset, takes: s.takes, comp: s.comp, ..c.clone() }
    }

    #[test]
    fn ranges_put_takes_together_and_a_take_over_all_of_it_ends_the_comp() {
        let c = clip();
        let c = with(&c, c.with_take_over(2, 120, 150, 400).unwrap());
        assert_eq!(c.take_parts(), [(100, 120, 1), (120, 150, 2), (150, 200, 1)]);
        // Over the end of that part, up to the clip's end.
        let c = with(&c, c.with_take_over(0, 140, 999, 400).unwrap());
        assert_eq!(c.take_parts(), [(100, 120, 1), (120, 140, 2), (140, 200, 0)]);
        assert_eq!(c.comp.last().unwrap().end, 400, "past the clip's end the same take goes on");
        // The clip's own take again, in the middle of a part.
        let c = with(&c, c.with_take_over(1, 150, 160, 400).unwrap());
        assert_eq!(c.take_parts(), [(100, 120, 1), (120, 140, 2), (140, 150, 0), (150, 160, 1), (160, 200, 0)]);
        // Take 3 everywhere: the clip plays it, from its own frames.
        let c = with(&c, c.with_take_over(2, 100, 200, 400).unwrap());
        assert_eq!((c.source_offset, &c.takes[..], &c.comp[..]), (200, &[-200, -100, 0, 100][..], &[][..]));
        assert!(c.with_take_over(3, 0, 0, 400).is_err(), "nothing of the clip");
        assert!(c.with_take_over(3, 200, 300, 350).is_err(), "past the end of the file");
    }

    #[test]
    fn a_deleted_take_leaves_the_others_where_they_play() {
        let c = clip();
        let c = with(&c, c.with_take_over(2, 120, 150, 400).unwrap());
        let c = with(&c, c.with_take_over(0, 150, 170, 400).unwrap());
        let less = with(&c, c.without_take(2, 400).unwrap());
        assert_eq!(less.take_parts(), [(100, 150, 1), (150, 170, 0), (170, 200, 1)]);
        // Its own take gone: the last one plays instead, and the parts keep their places.
        let less = with(&c, c.without_take(1, 400).unwrap());
        assert_eq!((less.source_offset, &less.takes[..]), (300, &[-300, -100, 0][..]));
        assert_eq!(less.take_parts(), [(300, 320, 2), (320, 350, 1), (350, 370, 0), (370, 400, 2)]);
        let one = with(&less, less.without_take(2, 400).unwrap());
        let one = with(&one, one.without_take(0, 400).unwrap());
        assert_eq!((one.take_parts().len(), one.takes.len()), (1, 1));
        assert!(one.without_take(0, 400).is_err(), "the last take stays");
    }
}
