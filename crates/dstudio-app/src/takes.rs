//! Takes from a looped recording: every pass around the loop becomes one take of the same
//! clip. The engine writes a looped pass as one growing file, so the passes sit one after
//! another in it; the clip covers the loop and plays one pass.
//!
//! The triangle in such a clip's title opens and closes its take lanes, which open by themselves
//! after a recording: one under the other in the track's row, the newest first, each as wide as
//! the clip and drawn like one. Dragging over a lane plays that take there, a click plays it
//! between the nearest boundaries, and a click on its name plays it all through
//! (`dstudio_core::comp`). The clip menu's Takes picks a whole take too.

use crate::controller::{Controller, MenuAction};
use crate::timeline::{self, CLIP_HEADER, ClipVis};
use dstudio_core::{Clip, ClipId, Command, PPQ, Project, Track};
use std::collections::HashSet;

/// Height of a take lane.
pub const TAKE_PITCH: f32 = 78.5;
/// The least height of the row above open take lanes.
pub const FOLDER_PITCH: f32 = 84.5;
/// A clip with takes shows its triangle and their number from this width on, in the first
/// `CHEVRON_W` of its title.
const CHEVRON_MIN_CLIP: f32 = 28.0;
const CHEVRON_W: f32 = 27.0;
/// A press on a lane is a drag once the pointer moved this far.
const DRAG_PX: f32 = 3.0;

/// The open take folders and what the pointer does in them.
#[derive(Default)]
pub struct TakesUi {
    pub open: HashSet<ClipId>,
    drag: Option<TakeDrag>,
    hover: Option<(ClipId, usize)>,
    /// The lane pressed last: light while its clip is selected, as the clip is.
    picked: Option<(ClipId, usize)>,
    /// The lanes as drawn, rebuilt with the clips (`Controller::rebuild_vis`).
    pub vis: Vec<TakeVis>,
}

/// A press on a take lane.
#[derive(Debug, Clone, Copy)]
struct TakeDrag {
    clip: ClipId,
    take: usize,
    on_name: bool,
    x0: f32,
    moved: bool,
    /// Beats from the start of the clip, on the grid.
    from: f64,
    to: f64,
}

/// One take lane.
pub struct TakeVis {
    pub clip: ClipId,
    pub take: usize,
    /// Counted from the top.
    pub row: usize,
    /// The take as a clip of its own.
    pub look: ClipVis,
    pub hover: bool,
    /// Where the clip plays this take, in beats from its start and in order, or will after the
    /// drag going on.
    pub used: Vec<(f64, f64)>,
}

impl TakeVis {
    /// (x, y, width, height) of the lane.
    pub fn rect(&self, v: &timeline::View) -> (f32, f32, f32, f32) {
        let (x, _, w, _) = self.look.rect(v);
        let y = v.track_top(self.look.track_index) + v.own_pitch(self.look.track_index) + self.row as f32 * TAKE_PITCH;
        (x, y, w, TAKE_PITCH)
    }
}

pub fn take_name(take: usize) -> String {
    format!("Take {}", take + 1)
}

/// A clip's title: of one with takes, the take it plays or "Comp" when it plays several, after
/// the name unless that is still its track's.
pub fn title(track: &Track, c: &Clip) -> String {
    let plays = match c.current_take() {
        Some(_) if !c.comp.is_empty() => "Comp".into(),
        Some(i) if c.takes.len() > 1 => take_name(i),
        _ => return c.name.clone(),
    };
    if c.name == track.name { plays } else { format!("{} · {plays}", c.name) }
}

/// Where a clip changes to another take, in beats from its start (once through, also while it loops).
pub fn cuts(p: &Project, c: &Clip) -> Vec<f64> {
    if c.comp.is_empty() {
        return Vec::new();
    }
    let content = Clip { clip_loop: None, ..c.clone() };
    let inner = content.take_parts().into_iter().skip(1);
    inner.map(|(at, ..)| p.played_ticks_at(&content, at as f64) / PPQ as f64).collect()
}

/// `ranges` with `span` in or taken out.
fn with_span(ranges: Vec<(f64, f64)>, span: (f64, f64), used: bool) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> =
        ranges.into_iter().flat_map(|(a, b)| [(a, b.min(span.0)), (a.max(span.1), b)]).filter(|(a, b)| b > a).collect();
    if used {
        out.push(span);
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    out
}

/// How a recorded take that ran around the loop is cut, in timeline frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopCut {
    /// Frames before the loop start (recording began before the loop): their own clip.
    pub lead: i64,
    /// The looped clip: where it starts on the timeline and its length (the loop, or the part
    /// of it after the recording began).
    pub start: i64,
    pub len: i64,
    /// Where each complete pass starts, in frames from the recording's first kept frame.
    pub passes: Vec<i64>,
}

/// The cut for a recording that kept `frames` timeline frames from `first`, with the loop
/// `(ls, le)` on the whole time. `None` when it never got round the loop (it stays one
/// linear clip). A pass the recording stopped in the middle of is left out.
pub fn loop_cut(first: i64, frames: i64, (ls, le): (i64, i64)) -> Option<LoopCut> {
    if le <= ls || first >= le || first + frames <= le {
        return None;
    }
    let start = first.max(ls);
    let len = le - start;
    let lead = start - first;
    let period = le - ls;
    let passes: Vec<i64> = (0..).map(|k| lead + k * period).take_while(|&off| off + len <= frames).collect();
    Some(LoopCut { lead, start, len, passes })
}

impl Controller {
    /// Whether an audio clip is a take folder: it has takes to choose from.
    fn has_take_lanes(c: &Clip) -> bool {
        c.takes.len() > 1
    }

    /// The folder triangle in clip `id`'s title: `None` for a clip without one, else whether its
    /// lanes are open.
    pub(crate) fn take_chevron(&self, id: ClipId, width: f32) -> Option<bool> {
        let c = self.project().clip(id)?;
        (Self::has_take_lanes(c) && width >= CHEVRON_MIN_CLIP).then(|| self.takes.open.contains(&id))
    }

    /// Height of the open take lanes in the row of each of the first `n` tracks.
    pub(crate) fn take_lane_heights(&self, n: usize) -> Vec<f32> {
        if self.takes.open.is_empty() {
            return Vec::new();
        }
        self.project()
            .tracks
            .iter()
            .take(n)
            .map(|t| {
                if self.hidden_by_fold(t) {
                    return 0.0;
                }
                let open = t.clips.iter().filter(|c| Self::has_take_lanes(c) && self.takes.open.contains(&c.id));
                open.map(|c| c.takes.len()).max().unwrap_or(0) as f32 * TAKE_PITCH
            })
            .collect()
    }

    /// The take lanes to draw, after the clips (`rebuild_vis`).
    pub(crate) fn rebuild_take_lanes(&mut self) {
        let mut vis = Vec::new();
        let p = self.project();
        for (clip, &id) in self.clip_vis.iter().zip(&self.clip_ids).filter(|(_, id)| self.takes.open.contains(id)) {
            // While the clip is dragged to another track its lanes stay behind, out of the way.
            let Some(c) = p.clip(id).filter(|c| Self::has_take_lanes(c)) else { continue };
            if p.tracks.get(clip.track_index).is_none_or(|t| t.clips.iter().all(|k| k.id != id)) {
                continue;
            }
            // Lanes show the takes once through, also while the clip loops.
            let content = Clip { clip_loop: None, ..c.clone() };
            let beats = |t: f64| t / PPQ as f64;
            let len_beats = beats(p.content_length_ticks(&content) as f64);
            let parts = content.take_parts();
            let picked = self.takes.picked.filter(|p| p.0 == id).map(|p| p.1).or(c.current_take());
            for (row, take) in (0..c.takes.len()).rev().enumerate() {
                let mut used: Vec<(f64, f64)> = parts
                    .iter()
                    .filter(|p| p.2 == take)
                    .map(|&(a, b, _)| {
                        let (a, b) = (beats(p.played_ticks_at(&content, a as f64)), beats(p.played_ticks_at(&content, b as f64)));
                        (a.min(b), a.max(b))
                    })
                    .collect();
                if let Some(d) = self.takes.drag.filter(|d| d.clip == id && d.moved && d.from != d.to) {
                    used = with_span(used, (d.from.min(d.to), d.from.max(d.to)), d.take == take);
                }
                let whole = Clip { comp: Vec::new(), ..content.clone() };
                // The clip's own pieces, so a warped take lines up with the clip above it, read at the
                // take's place in the recording.
                let wave = self.clip_wave(&whole).map(|(slot, mut segs)| {
                    let rate = p.asset(c.asset).map_or(self.rate, |a| a.sample_rate);
                    let shift = c.takes[take] as f64 * self.rate / rate * if c.warp.reverse { -1.0 } else { 1.0 };
                    for s in &mut segs {
                        s.frames = (s.frames.0 + shift, s.frames.1 + shift);
                    }
                    (slot, segs)
                });
                vis.push(TakeVis {
                    clip: id,
                    take,
                    row,
                    look: ClipVis {
                        len_beats,
                        selected: clip.selected && picked == Some(take),
                        name: take_name(take),
                        wave,
                        cuts: Vec::new(),
                        ..clip.clone()
                    },
                    hover: self.takes.hover == Some((id, take)),
                    used,
                });
            }
        }
        self.takes.vis = vis;
    }

    /// The take lane under (x, y), and whether that is on its name.
    fn take_lane_at(&self, x: f32, y: f32) -> Option<(ClipId, usize, bool)> {
        if y < self.view.tracks_top() || y >= self.lanes_size.1 - self.view.footer_h() {
            return None;
        }
        self.takes.vis.iter().find_map(|t| {
            let (lx, ly, w, h) = t.rect(&self.view);
            (x >= lx && x < lx + w && y >= ly && y < ly + h).then_some((t.clip, t.take, y < ly + CLIP_HEADER))
        })
    }

    /// The clip whose folder chevron is under (x, y).
    fn take_chevron_at(&self, x: f32, y: f32) -> Option<ClipId> {
        if y < self.view.tracks_top() || y >= self.lanes_size.1 - self.view.footer_h() {
            return None;
        }
        self.clip_vis.iter().zip(&self.clip_ids).rev().find_map(|(c, &id)| {
            let (cx, cy, w, _) = c.rect(&self.view);
            let on = x >= cx && x < cx + CHEVRON_W && y >= cy && y < cy + CLIP_HEADER;
            (on && self.take_chevron(id, w).is_some()).then_some(id)
        })
    }

    /// Whether the pointer at (x, y) is over a take lane or a folder chevron, where the clips'
    /// own cursors do not apply.
    pub(crate) fn over_takes(&self, x: f32, y: f32) -> bool {
        self.take_lane_at(x, y).is_some() || self.take_chevron_at(x, y).is_some()
    }

    pub fn takes_hover(&mut self, x: f32, y: f32) {
        let hover = self.take_lane_at(x, y).map(|(clip, take, _)| (clip, take));
        if hover != self.takes.hover {
            self.takes.hover = hover;
            self.ui_dirty = true;
        }
    }

    /// Opens or closes a clip's take lanes.
    pub fn toggle_take_lanes(&mut self, id: ClipId) {
        if !self.takes.open.remove(&id) {
            self.takes.open.insert(id);
        }
        self.ui_dirty = true;
    }

    /// Beats into clip `id` at lane x, on the grid.
    fn take_beat(&self, id: ClipId, x: f32) -> f64 {
        let start = self.project().clip(id).map_or(0.0, |c| c.start as f64 / PPQ as f64);
        self.snapped_beat(x) - start
    }

    /// A lane press, move or release (kind 0, 1, 2) on a take lane or a folder chevron: whether
    /// they took it.
    pub fn takes_pointer(&mut self, kind: i32, x: f32, y: f32) -> bool {
        if kind == 0 {
            if let Some(id) = self.take_chevron_at(x, y) {
                self.focus_clip(id);
                self.toggle_take_lanes(id);
                return true;
            }
            let Some((clip, take, on_name)) = self.take_lane_at(x, y) else { return false };
            if let Some(t) = self.clip_track(clip) {
                self.select_track(t);
            }
            self.focus_clip(clip);
            let at = self.take_beat(clip, x);
            self.takes.picked = Some((clip, take));
            self.takes.drag = Some(TakeDrag { clip, take, on_name, x0: x, moved: false, from: at, to: at });
            self.ui_dirty = true;
            return true;
        }
        let Some(mut d) = self.takes.drag else { return false };
        d.moved |= !d.on_name && (x - d.x0).abs() >= DRAG_PX;
        d.to = self.take_beat(d.clip, x);
        self.takes.drag = (kind == 1).then_some(d);
        self.ui_dirty = true;
        if kind != 1 {
            self.finish_take_drag(d, x);
        }
        true
    }

    fn finish_take_drag(&mut self, d: TakeDrag, x: f32) {
        let p = self.project();
        let Some(c) = p.clip(d.clip) else { return };
        if d.on_name {
            return self.use_take(d.clip, d.take);
        }
        let content = Clip { clip_loop: None, ..c.clone() };
        let len = p.content_length_ticks(&content) as f64;
        let source = |beats: f64| p.played_source_at(&content, (beats * PPQ as f64).clamp(0.0, len)).round() as u64;
        let (from, to) = if d.moved {
            let (a, b) = (source(d.from), source(d.to));
            (a.min(b), a.max(b))
        } else {
            // A click: the part of the comp under the pointer.
            let at = source(self.view.beat_at(x) - c.start as f64 / PPQ as f64);
            let parts = c.take_parts();
            let Some(&(a, b, _)) = parts.iter().find(|p| at < p.1).or(parts.last()) else { return };
            (a, b)
        };
        if from == to {
            return;
        }
        let frames = p.asset(c.asset).map_or(0, |a| a.frames);
        match c.with_take_over(d.take, from, to, frames) {
            Ok(takes) if takes == c.take_state() => {}
            Ok(takes) => {
                self.execute(Command::SetClipTakes { clip: d.clip, takes, label: "Comp Takes".into() });
            }
            Err(why) => self.set_status(format!("Takes: {why}"), 4),
        }
    }

    /// Escape during a drag over a take lane.
    pub(crate) fn cancel_take_drag(&mut self) -> bool {
        self.ui_dirty |= self.takes.drag.is_some();
        self.takes.drag.take().is_some()
    }

    /// Take `take` all through the clip (no comp any more).
    pub(crate) fn use_take(&mut self, id: ClipId, take: usize) {
        let there = self.project().clip(id).is_some_and(|c| c.comp.is_empty() && c.current_take() == Some(take));
        if !there {
            self.execute(Command::SetClipTake { clip: id, take });
        }
    }

    /// Right-click on a take lane: Use Take N, Delete Take N.
    pub(crate) fn takes_context(&mut self, x: f32, y: f32, wx: f32, wy: f32, win: (f32, f32)) -> bool {
        let Some((clip, take, _)) = self.take_lane_at(x, y) else { return false };
        self.focus_clip(clip);
        self.open_menu(vec![(MenuAction::UseTake, true), (MenuAction::DeleteTake, true)], wx, wy, win);
        self.menu.take = Some((clip, take));
        true
    }

    pub(crate) fn take_menu_activate(&mut self, (clip, take): (ClipId, usize), action: MenuAction) {
        self.menu_close();
        if action == MenuAction::UseTake {
            return self.use_take(clip, take);
        }
        let p = self.project();
        let Some(c) = p.clip(clip) else { return };
        match c.without_take(take, p.asset(c.asset).map_or(0, |a| a.frames)) {
            Ok(takes) => {
                self.execute(Command::SetClipTakes { clip, takes, label: format!("Delete {}", take_name(take)) });
            }
            Err(why) => self.set_status(format!("Takes: {why}"), 4),
        }
    }

    /// While recording: a change to the loop (or turning it off) means the passes are no longer
    /// one loop length apart, so that recording stays linear.
    pub(crate) fn takes_tick(&mut self) {
        if self.rec.recording && self.rec.rec_loop.is_some() && self.loop_frames() != self.rec.rec_loop {
            self.rec.rec_loop = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOP: (i64, i64) = (1000, 2000);

    #[test]
    fn a_recording_inside_the_loop_makes_one_take_per_pass() {
        // From the loop start: three full passes and half of a fourth.
        let c = loop_cut(1000, 3500, LOOP).unwrap();
        assert_eq!(c, LoopCut { lead: 0, start: 1000, len: 1000, passes: vec![0, 1000, 2000] });
    }

    #[test]
    fn a_recording_that_starts_in_the_loop_covers_the_rest_of_it() {
        // Punched in at 1400: the clip is 1400..2000, and each later pass starts 400 into the loop.
        let c = loop_cut(1400, 600 + 1000 + 1000, LOOP).unwrap();
        assert_eq!(c, LoopCut { lead: 0, start: 1400, len: 600, passes: vec![0, 1000, 2000] });
    }

    #[test]
    fn a_recording_from_before_the_loop_keeps_a_lead_in() {
        let c = loop_cut(600, 400 + 1000 + 1000, LOOP).unwrap();
        assert_eq!(c, LoopCut { lead: 400, start: 1000, len: 1000, passes: vec![400, 1400] });
    }

    #[test]
    fn a_recording_that_never_wrapped_stays_linear() {
        assert_eq!(loop_cut(1000, 1000, LOOP), None, "stopped right at the loop end");
        assert_eq!(loop_cut(2000, 5000, LOOP), None, "started after the loop");
        assert_eq!(loop_cut(1000, 5000, (2000, 2000)), None, "empty loop");
    }

    #[test]
    fn one_pass_and_a_bit_is_one_take() {
        let c = loop_cut(1000, 1500, LOOP).unwrap();
        assert_eq!(c.passes, vec![0]);
    }
}
