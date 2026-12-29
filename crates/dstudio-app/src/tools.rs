//! Timeline edit tools (spec 012): the tool menu in the timeline header (Selector, Marquee tool,
//! Scissors), T to toggle Scissors, the time range across tracks (dragged with the Marquee tool, or
//! with the Selector over the body of a clip) and what the edit keys do with it, and the Scissors
//! click that splits a clip. The tool and the range are
//! view state: never saved, never undoable. The edits go through `dstudio_core::range`.

use crate::Studio;
use crate::controller::Controller;
use crate::timeline::{self, Hit};
use dstudio_core::range::{self, Piece, TimeRange};
use dstudio_core::{ClipId, Command, PPQ, Ticks};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Selector,
    Marquee,
    Scissors,
}

impl Tool {
    pub const ALL: [Tool; 3] = [Tool::Selector, Tool::Marquee, Tool::Scissors];

    pub fn index(self) -> i32 {
        Tool::ALL.iter().position(|t| *t == self).unwrap_or(0) as i32
    }
}

/// A drag marking a range: where it started (beat, track index) and where it is now.
#[derive(Debug, Clone, Copy)]
struct RangeDrag {
    from: (f64, usize),
    to: (f64, usize),
    moved: bool,
}

#[derive(Default)]
pub struct State {
    pub tool: Tool,
    /// The tool T goes back to from Scissors.
    prev: Tool,
    /// The menu is open, anchored at the button's bottom-left (window units).
    pub menu: Option<(f32, f32)>,
    /// The marked range.
    pub range: Option<TimeRange>,
    drag: Option<RangeDrag>,
    /// Scissors hover: the lane x of the cut line and the hovered clip's top and height.
    pub cut_line: Option<(f32, f32, f32)>,
    /// What ⌘C / ⌘X of a range copied: the pieces and the range start they are laid out from.
    pub clipboard: Option<(Vec<Piece>, Ticks)>,
}

impl Controller {
    pub fn tool_menu_toggle(&mut self, x: f32, y: f32) {
        self.tools.menu = if self.tools.menu.is_some() { None } else { Some((x, y)) };
        self.ui_dirty = true;
    }

    pub fn tool_menu_dismiss(&mut self) {
        self.tools.menu = None;
        self.ui_dirty = true;
    }

    /// Pick a tool (menu row index or a key). Leaving the Marquee tool drops the range.
    pub fn set_tool(&mut self, tool: Tool) {
        self.tools.menu = None;
        if tool != self.tools.tool {
            self.tools.prev = self.tools.tool;
            self.tools.tool = tool;
        }
        if tool != Tool::Marquee {
            self.range_clear();
        }
        self.tools.cut_line = None;
        self.ui_dirty = true;
    }

    /// T: Scissors, or back to the tool used before them.
    pub fn toggle_scissors(&mut self) {
        let next = match (self.tools.tool, self.tools.prev) {
            (Tool::Scissors, Tool::Scissors) => Tool::Selector,
            (Tool::Scissors, prev) => prev,
            _ => Tool::Scissors,
        };
        self.set_tool(next);
    }

    pub fn range_clear(&mut self) {
        if self.tools.range.take().is_some() || self.tools.drag.take().is_some() {
            self.ui_dirty = true;
        }
    }

    pub(crate) fn snapped_beat(&self, x: f32) -> f64 {
        let beat = self.view.beat_at(x).max(0.0);
        if self.snap_active() { self.ruler_steps().snap(beat).max(0.0) } else { beat }
    }

    /// A lane press, move or release (kind 0, 1, 2) with the Marquee tool or Scissors: whether
    /// the tool took it. The ruler, the master lane and pinned rows keep their own behaviour.
    pub fn tool_pointer(&mut self, kind: i32, x: f32, y: f32) -> bool {
        if self.tools.tool == Tool::Selector {
            return false;
        }
        if kind != 0 && self.tools.drag.is_none() {
            // Scissors (or a Marquee press the lanes took) has nothing to follow.
            return kind == 1 && self.tools.tool == Tool::Scissors;
        }
        let hit = timeline::hit_test(&self.view, self.lanes_size, self.lane_tracks(), &self.clip_vis, x, y);
        if kind == 0 && matches!(hit, Hit::Ruler | Hit::Master) {
            return false;
        }
        match self.tools.tool {
            Tool::Scissors => {
                if kind == 0
                    && let Hit::Clip { index, .. } = hit
                {
                    let at = (self.snapped_beat(x) * PPQ as f64).round() as Ticks;
                    self.scissors_split(self.clip_ids[index], at);
                }
                true
            }
            Tool::Marquee => {
                if kind != 0 {
                    return self.range_drag(kind, x, y);
                }
                if self.lane_tracks() > 0 {
                    self.select_clip(None);
                    self.selected_section = None;
                    self.pr.focused = false;
                    self.range_press(x, y);
                }
                true
            }
            Tool::Selector => false,
        }
    }

    /// The track row at lane height `y`, or the nearest one.
    fn track_row_at(&self, y: f32) -> usize {
        self.view.track_at(y).unwrap_or(usize::MAX).min(self.lane_tracks().saturating_sub(1))
    }

    /// A press that marks a range once it is dragged: the playhead goes there, an earlier range goes.
    pub(crate) fn range_press(&mut self, x: f32, y: f32) {
        let at = (self.snapped_beat(x), self.track_row_at(y));
        self.smart.fill = None;
        self.tools.range = None;
        self.tools.drag = Some(RangeDrag { from: at, to: at, moved: false });
        self.seek_beats(at.0);
        self.ui_dirty = true;
    }

    /// The move (1) or release (2) after `range_press`: whether there was one.
    pub(crate) fn range_drag(&mut self, kind: i32, x: f32, y: f32) -> bool {
        let at = (self.snapped_beat(x), self.track_row_at(y));
        let Some(mut d) = self.tools.drag else { return false };
        if kind == 1 {
            d.to = at;
            if at != d.from && !d.moved {
                d.moved = true;
                // The edit keys act on the range now, not on what was selected.
                self.shown_clip = self.selected_clip;
                self.extra_clips.clear();
            }
            self.tools.drag = Some(d);
        }
        self.tools.range = if d.moved { self.range_of(d) } else { None };
        if kind != 1 {
            self.tools.drag = None;
            if let Some(r) = &self.tools.range {
                self.seek_beats(r.start as f64 / PPQ as f64);
            }
        }
        self.ui_dirty = true;
        true
    }

    fn range_of(&self, d: RangeDrag) -> Option<TimeRange> {
        let (b0, b1) = (d.from.0.min(d.to.0), d.from.0.max(d.to.0));
        let (t0, t1) = (d.from.1.min(d.to.1), d.from.1.max(d.to.1));
        let p = self.project();
        let tracks = p.tracks.get(t0..=t1.min(p.tracks.len().saturating_sub(1)))?.iter().map(|t| t.id).collect();
        let ticks = |b: f64| (b * PPQ as f64).round() as Ticks;
        let r = TimeRange { start: ticks(b0), end: ticks(b1), tracks };
        (!r.is_empty()).then_some(r)
    }

    /// Scissors click: cut clip `id` at `at`, select the right part. One undo step.
    pub fn scissors_split(&mut self, id: ClipId, at: Ticks) {
        let new_id = ClipId(self.project().next_id);
        if self.execute(Command::SplitClip { clip: id, at, new_id }) {
            self.select_clip(Some(new_id));
        } else {
            self.set_status("The clip is too short to split there", 3);
        }
    }

    /// Lane hover with Scissors: the cut line over the clip under the pointer.
    pub fn tool_hover(&mut self, x: f32, y: f32) {
        if self.tools.tool != Tool::Scissors {
            return;
        }
        let hit = timeline::hit_test(&self.view, self.lanes_size, self.lane_tracks(), &self.clip_vis, x, y);
        let line = match hit {
            Hit::Clip { index, .. } => {
                let (_, cy, _, ch) = self.clip_vis[index].rect(&self.view);
                Some((self.view.x_of(self.snapped_beat(x)), cy, ch))
            }
            _ => None,
        };
        if line != self.tools.cut_line {
            self.tools.cut_line = line;
            self.ui_dirty = true;
        }
    }

    /// Delete / Backspace with a range: remove its content.
    pub fn range_delete(&mut self) {
        let Some(r) = self.tools.range.clone() else { return };
        if let Some(cmd) = range::delete(self.project(), &r) {
            self.execute(cmd);
        }
    }

    /// ⌘C with a range: its content to the range clipboard.
    pub fn range_copy(&mut self) -> bool {
        let Some(r) = self.tools.range.clone() else { return false };
        let pieces = range::copy(self.project(), &r);
        if pieces.is_empty() {
            return false;
        }
        self.song_rows.clipboard.clear();
        self.effects_paste_next = false;
        self.tools.clipboard = Some((pieces, r.start));
        true
    }

    /// ⌘X with a range: copy, then delete ("Cut Range").
    pub fn range_cut(&mut self) {
        if !self.range_copy() {
            return;
        }
        let Some(r) = self.tools.range.clone() else { return };
        if let Some(cmd) = range::delete_labelled(self.project(), &r, "Cut Range") {
            self.execute(cmd);
        }
    }

    /// ⌘V after a range copy: the pieces at the playhead (snapped to the beat), what was at the
    /// range's start landing there. Whether it pasted.
    pub fn range_paste(&mut self) -> bool {
        let Some((pieces, anchor)) = self.tools.clipboard.clone() else { return false };
        let at = ((self.playhead_ticks() as f64 / PPQ as f64).round() as Ticks * PPQ).max(0);
        let p = self.project();
        let (cmds, ids) = range::add_pieces(p, &pieces, at - anchor, p.next_id);
        if cmds.is_empty() {
            return false;
        }
        let label = if cmds.len() == 1 { "Paste Clip".to_string() } else { format!("Paste {} Clips", cmds.len()) };
        if self.execute_over(Command::Batch { label, commands: cmds }) {
            self.set_clip_selection(ids);
        }
        true
    }

    /// ⌘D with a range: its content again right after it; the range moves onto the copy.
    pub fn range_duplicate(&mut self) {
        let Some(r) = self.tools.range.clone() else { return };
        let Some((cmd, _)) = range::duplicate(self.project(), &r) else { return };
        if self.execute(cmd) {
            let len = r.len();
            self.tools.range = Some(TimeRange { start: r.start + len, end: r.end + len, tracks: r.tracks });
            self.ui_dirty = true;
        }
    }

    /// ⌘E with a range: split the clips crossing its edges.
    pub fn range_split(&mut self) {
        let Some(r) = self.tools.range.clone() else { return };
        if let Some(cmd) = range::split(self.project(), &r) {
            self.execute(cmd);
        }
    }

    /// ⌘L with a range: loop it. Again: turn the loop off.
    pub fn range_loop(&mut self) {
        if let Some((start, end)) = self.tools.range.as_ref().map(|r| (r.start, r.end)) {
            self.toggle_loop_over(start, end);
        }
    }

    /// The range as the timeline draws it.
    pub(crate) fn range_vis(&self) -> Option<timeline::RangeVis> {
        let r = self.tools.range.as_ref().filter(|_| !self.smart_marks())?;
        let p = self.project();
        let rows = r.tracks.iter().filter_map(|t| p.track_index(*t));
        let (lo, hi) = rows.fold((usize::MAX, 0), |(lo, hi), i| (lo.min(i), hi.max(i)));
        (lo <= hi).then_some(timeline::RangeVis { beats: (r.start as f64 / PPQ as f64, r.end as f64 / PPQ as f64), rows: (lo, hi) })
    }

    pub(crate) fn push_tools(&self, s: &Studio) {
        s.set_tool(self.tools.tool.index());
        let (v, h) = self.timeline_zoom_pos();
        s.set_tl_vzoom(v);
        s.set_tl_hzoom(h);
        match self.tools.menu {
            Some((x, y)) => {
                s.set_tool_menu_x(x);
                s.set_tool_menu_y(y);
                s.set_tool_menu_open(true);
            }
            None => s.set_tool_menu_open(false),
        }
        match self.tools.cut_line {
            Some((x, y, h)) => {
                s.set_cut_x(x);
                s.set_cut_y(y);
                s.set_cut_h(h);
                s.set_cut_on(true);
            }
            None => s.set_cut_on(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dstudio_core::{ColorIndex, MidiClip, Project, Track, TrackId, TrackKind};

    /// Two instrument tracks, each with a clip on beats 0-8, and the lane height of a clip's title
    /// and body on each.
    fn controller() -> Controller {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, Project::empty("Song"));
        c.lanes_size = (1200.0, 600.0);
        for i in 1..=2 {
            let mut t = Track::new(TrackId(i), TrackKind::Instrument, "Keys", ColorIndex::FIRST);
            t.midi_clips = vec![MidiClip { id: ClipId(10 + i), ..MidiClip::empty(0, 8 * PPQ) }];
            c.execute(Command::AddTrack { index: None, track: t });
        }
        c.rebuild_vis();
        c.select_clip(None);
        c
    }

    fn drag(c: &mut Controller, (b0, y0): (f64, f32), (b1, y1): (f64, f32)) {
        let (x0, x1) = (c.view.x_of(b0), c.view.x_of(b1));
        c.pointer_mods(0, x0, y0, false, false);
        c.pointer_mods(1, (x0 + x1) / 2.0, y1, false, false);
        c.pointer_mods(1, x1, y1, false, false);
        c.pointer_mods(2, x1, y1, false, false);
        c.rebuild_vis();
    }

    #[test]
    fn a_clip_moves_by_its_title_and_its_body_marks_time() {
        let mut c = controller();
        let (title, body) = (c.view.track_top(0) + 8.0, c.view.track_top(0) + 40.0);
        let below = c.view.track_top(1) + 40.0;
        drag(&mut c, (2.0, body), (6.0, below));
        let want = TimeRange { start: 2 * PPQ, end: 6 * PPQ, tracks: vec![TrackId(1), TrackId(2)] };
        assert_eq!(c.tools.range, Some(want));
        assert_eq!(c.range_vis(), Some(timeline::RangeVis { beats: (2.0, 6.0), rows: (0, 1) }));
        assert_eq!(c.playhead_ticks(), 2 * PPQ);
        c.range_delete();
        let spans =
            |c: &Controller, t: usize| c.project().tracks[t].midi_clips.iter().map(|m| (m.start / PPQ, m.end() / PPQ)).collect::<Vec<_>>();
        assert_eq!((spans(&c, 0), spans(&c, 1)), (vec![(0, 2), (6, 8)], vec![(0, 2), (6, 8)]));
        c.undo();
        assert_eq!(c.selected_clips(), [ClipId(11), ClipId(12)]);
        c.select_clip(None);
        c.rebuild_vis();

        drag(&mut c, (2.0, title), (6.0, title));
        assert_eq!((spans(&c, 0), c.tools.range.clone()), (vec![(4, 12)], None), "the title moves the clip and drops the range");
        assert_eq!(c.selected_clips(), [ClipId(11)]);
    }

    #[test]
    fn a_clip_dropped_on_another_replaces_what_it_covers() {
        let mut c = controller();
        let title = |c: &Controller, t| c.view.track_top(t) + 8.0;
        let (from, to) = (title(&c, 0), title(&c, 1));
        drag(&mut c, (1.0, from), (5.0, to));
        let bass: Vec<_> = c.project().tracks[1].midi_clips.iter().map(|m| (m.id.0, m.start / PPQ, m.end() / PPQ)).collect();
        assert_eq!(bass, [(12, 0, 4), (11, 4, 12)]);
        assert_eq!(c.selected_clips(), [ClipId(11)]);
        c.undo();
        assert_eq!(c.project().tracks.iter().map(|t| (t.midi_clips.len(), t.midi_clips[0].end() / PPQ)).collect::<Vec<_>>(), [(1, 8); 2]);
    }

    #[test]
    fn select_all_loop_and_a_click_below_the_tracks() {
        let mut c = controller();
        c.select_all_clips();
        assert_eq!(c.selected_clips(), [ClipId(11), ClipId(12)]);

        // ⌘L loops them, and turns that loop off again. Undo doesn't touch it.
        let steps = c.doc.undo_depth();
        let loops = |c: &Controller| (c.project().transport.loop_enabled, c.project().transport.loop_start, c.project().transport.loop_end);
        c.loop_selection();
        assert_eq!(loops(&c), (true, 0, 8 * PPQ));
        c.loop_selection();
        assert_eq!((loops(&c), c.doc.undo_depth()), ((false, 0, 8 * PPQ), steps));

        let below = c.view.track_top(1) + 200.0;
        drag(&mut c, (6.0, below), (6.0, below));
        assert_eq!((c.selected_clips(), c.selected_track, c.playhead_ticks()), (vec![], None, 6 * PPQ));
    }

    #[test]
    fn a_click_on_a_body_shows_the_clip_without_selecting_it() {
        let mut c = controller();
        let (title, body) = (c.view.track_top(1) + 8.0, c.view.track_top(1) + 40.0);
        drag(&mut c, (4.0, body), (4.0, body));
        assert_eq!((c.selected_clip, c.selected_track, c.playhead_ticks()), (Some(ClipId(12)), Some(TrackId(2)), 4 * PPQ));
        assert!(c.selected_clips().is_empty() && c.tools.range.is_none());
        c.delete_selection();
        assert!(c.project().midi_clip(ClipId(12)).is_some(), "Delete leaves a clip alone that is only shown");

        drag(&mut c, (4.0, title), (4.0, title));
        assert_eq!((c.selected_clips(), c.playhead_ticks()), (vec![ClipId(12)], 0), "a title click selects and goes to the start");
        drag(&mut c, (4.0, body), (4.0, body));
        assert_eq!(c.selected_clips(), [ClipId(12)], "a selected clip stays selected");
    }
}
