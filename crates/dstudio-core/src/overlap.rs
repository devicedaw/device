//! What happens where an edit puts a clip over others on its track: the clip put there is heard
//! whole, and the others lose what it covers. An audio clip that comes in or goes out with a fade
//! blends with its neighbour over that fade instead.

use crate::command::Command;
use crate::model::{Clip, ClipFades, ClipId, Project, Ticks, TrackId};
use std::collections::HashMap;

/// Where a clip plays on its track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    id: ClipId,
    track: TrackId,
    start: Ticks,
    end: Ticks,
}

impl Span {
    fn meets(&self, o: &Span) -> bool {
        self.track == o.track && self.start < o.end && o.start < self.end
    }
}

fn spans(p: &Project) -> impl Iterator<Item = Span> {
    p.tracks.iter().flat_map(|t| {
        let audio = t.clips.iter().map(|c| Span { id: c.id, track: t.id, start: c.start, end: c.start + p.clip_length_ticks(c) });
        audio.chain(t.midi_clips.iter().map(|c| Span { id: c.id, track: t.id, start: c.start, end: c.end() }))
    })
}

/// `edit`, with what it takes to clear the space under the clips it adds, moves or makes longer,
/// as one step under its own name. The clips it touches don't cut each other.
pub fn over(p: &Project, edit: Command) -> Command {
    let mut q = p.clone();
    if edit.clone().apply(&mut q).is_err() {
        return edit;
    }
    let before: HashMap<ClipId, Span> = spans(p).map(|s| (s.id, s)).collect();
    let placed: Vec<Span> = spans(&q).filter(|s| before.get(&s.id) != Some(s)).collect();
    let mut work = Work { q, commands: Vec::new() };
    for s in &placed {
        if let Some(old) = before.get(&s.id) {
            work.part_crossfades(p, old);
        }
    }
    for s in &placed {
        let others: Vec<Span> = spans(&work.q).filter(|o| o.meets(s) && !placed.iter().any(|p| p.id == o.id)).collect();
        for o in others {
            work.clear(s, &o);
        }
    }
    if work.commands.is_empty() {
        return edit;
    }
    let label = edit.label();
    let mut commands = match edit {
        Command::Batch { commands, .. } => commands,
        one => vec![one],
    };
    commands.append(&mut work.commands);
    Command::Batch { label, commands }
}

/// How long audio clips `a` and `b` of `p` play together, `a` fading out and `b` fading in for
/// exactly that long; `None` when they aren't crossfaded.
fn crossfade(p: &Project, a: &Span, b: &Span) -> Option<Ticks> {
    let overlap = a.end - b.start;
    let faded = a.start < b.start && a.meets(b) && p.clip(a.id)?.fades.fade_out == overlap && p.clip(b.id)?.fades.fade_in == overlap;
    faded.then_some(overlap)
}

/// The project after the edit, and the commands added to it.
struct Work {
    q: Project,
    commands: Vec<Command>,
}

impl Work {
    fn run(&mut self, cmd: Command) -> bool {
        let done = cmd.clone().apply(&mut self.q).is_ok();
        if done {
            self.commands.push(cmd);
        }
        done
    }

    fn set_fades(&mut self, id: ClipId, change: impl FnOnce(&mut ClipFades)) {
        let Some(old) = self.q.clip(id).map(|c| c.fades) else { return };
        let mut fades = old;
        change(&mut fades);
        if fades != old {
            self.run(Command::SetClipFades { clip: id, fades });
        }
    }

    /// Two crossfaded clips of `p` that no longer meet play up to their edges again. `moved` is where
    /// one of them stood.
    fn part_crossfades(&mut self, p: &Project, moved: &Span) {
        let now: HashMap<ClipId, Span> = spans(&self.q).map(|s| (s.id, s)).collect();
        for o in spans(p).filter(|o| o.id != moved.id && o.meets(moved)) {
            let (a, b) = if o.start < moved.start { (&o, moved) } else { (moved, &o) };
            let apart = !matches!((now.get(&a.id), now.get(&b.id)), (Some(a), Some(b)) if a.meets(b));
            if apart && crossfade(p, a, b).is_some() {
                self.set_fades(a.id, |f| f.fade_out = 0);
                self.set_fades(b.id, |f| f.fade_in = 0);
            }
        }
    }

    /// Takes away what clip `s` covers of clip `o`.
    fn clear(&mut self, s: &Span, o: &Span) {
        let fades = |c: &Clip| c.fades.clamped(s.end - s.start);
        // Only audio fades, and tracks hold one kind of clip.
        let f = self.q.clip(s.id).map(fades).unwrap_or_default();
        let blend_in = if o.start < s.start { f.fade_in.min(o.end - s.start) } else { 0 };
        let blend_out = if o.end > s.end { f.fade_out.min(s.end - o.start) } else { 0 };
        let right = self.cut(o, (s.start + blend_in).max(o.start), (s.end - blend_out).min(o.end));
        if blend_in > 0 {
            self.set_fades(o.id, |l| (l.fade_out, l.out_curve) = (blend_in, f.in_curve));
            self.set_fades(s.id, |m| m.fade_in = blend_in);
        }
        if blend_out > 0 {
            self.set_fades(right, |r| (r.fade_in, r.in_curve) = (blend_out, f.out_curve));
            self.set_fades(s.id, |m| m.fade_out = blend_out);
        }
    }

    /// Takes `from..to` out of clip `o`, and returns the clip that is left of it after `to`. What is
    /// left on one side alone keeps the fades of the whole clip. A clip that can't be cut there stays.
    fn cut(&mut self, o: &Span, from: Ticks, to: Ticks) -> ClipId {
        if from >= to {
            return o.id;
        }
        let whole = self.q.clip(o.id).map(|c| c.fades);
        let (mut left, mut covered, mut right) = (None, o.id, None);
        if from > o.start {
            let Some(rest) = self.split(o.id, from) else { return o.id };
            (left, covered) = (Some(o.id), rest);
        }
        if to < o.end {
            right = self.split(covered, to);
            if right.is_none() {
                return covered;
            }
        }
        let midi = self.q.midi_clip(covered).is_some();
        self.run(if midi { Command::RemoveMidiClip { clip: covered } } else { Command::RemoveClip { clip: covered } });
        if let (Some(whole), Some(alone)) = (whole, left.xor(right)) {
            self.set_fades(alone, |f| *f = whole);
        }
        right.unwrap_or(o.id)
    }

    /// Splits `clip` at `at`: the id of the right part.
    fn split(&mut self, clip: ClipId, at: Ticks) -> Option<ClipId> {
        let new_id = ClipId(self.q.next_id);
        self.run(Command::SplitClip { clip, at, new_id }).then_some(new_id)
    }
}
