//! Group (folder) tracks: a group plays the tracks routed into it (their `output` is the
//! group) through its own inserts, volume and pan, and its tracks sit right below it in the
//! track list. A group can be one of the tracks of another. The engine runs a group as a bus,
//! like a return track. Folding a group hides its tracks' rows (view state, not saved and not
//! undoable).

use crate::controller::{Controller, slint_color, track_color};
use crate::track_select::outermost;
use crate::{GroupBar, GroupRail, TrackRow};
use dstudio_core::{Command, MAX_RETURNS, Project, Track, TrackId, TrackKind};

/// Moves (track, final index) that turn `order` into `target` (the same tracks), applied one
/// after another.
pub fn moves_to(order: &[TrackId], target: &[TrackId]) -> Vec<(TrackId, usize)> {
    let mut order = order.to_vec();
    let mut moves = Vec::new();
    let mut to = |order: &mut Vec<TrackId>, from: usize, to: usize| {
        let t = order.remove(from);
        order.insert(to, t);
        moves.push((t, to));
    };
    for (k, id) in target.iter().enumerate() {
        if order[k] == *id {
            continue;
        }
        let place = |order: &[TrackId], t: TrackId| order.iter().position(|&o| o == t).expect("the same tracks");
        if order[k + 1] == *id {
            // The track here goes further down: one move instead of one for each track it passes.
            let end = place(target, order[k]);
            to(&mut order, k, end);
        } else {
            let from = place(&order, *id);
            to(&mut order, from, k);
        }
    }
    moves
}

/// `order` with `block` (tracks of `order`, in the order they get) moved together before the track
/// at `gap` (an index into `order`; past the end = at the end).
pub fn block_moved(order: &[TrackId], block: &[TrackId], gap: usize) -> Vec<TrackId> {
    let at = order[..gap.min(order.len())].iter().filter(|t| !block.contains(t)).count();
    let mut rest: Vec<TrackId> = order.iter().copied().filter(|t| !block.contains(t)).collect();
    rest.splice(at..at, block.iter().copied());
    rest
}

/// Where a dragged track header would land.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropSpot {
    /// The track goes before the one at this index of the track list (its end for the last place).
    pub gap: usize,
    /// The group it is in there.
    pub group: Option<TrackId>,
    /// The list's y at which the drop line shows.
    pub line: f32,
}

/// Where `track` lands when it is let go at `y` of the track list, whose track i has the row
/// `row(i)` (top and height, 0 for one that a folded group hides): above or below the row there,
/// by which half of it `y` is in, and into the group that row is in. The lower half of a group's
/// own row is the first place inside the group, the last while it is `folded`. None over the
/// track itself, over the others in `moved` that go along, and over what is inside them.
pub fn drop_spot(
    p: &Project,
    track: TrackId,
    moved: &[TrackId],
    y: f32,
    row: impl Fn(usize) -> (f32, f32),
    folded: impl Fn(TrackId) -> bool,
) -> Option<DropSpot> {
    let i = p.track_index(track)?;
    let ordinary = p.ordinary_track_count();
    // Returns stay among themselves, below the other tracks.
    let range = if p.tracks[i].is_return() { ordinary..p.tracks.len() } else { 0..ordinary };
    let rows = || range.clone().map(|k| (k, row(k))).filter(|(_, (_, h))| *h > 0.0);
    let end = range.end;
    let Some((k, (top, h))) = rows().find(|(_, (top, h))| y < top + h) else {
        let (top, h) = rows().last()?.1;
        return Some(DropSpot { gap: end, group: None, line: top + h });
    };
    let over = &p.tracks[k];
    if moved.iter().any(|&t| over.id == t || p.in_group(over, t)) {
        return None;
    }
    let around = p.groups_around(over).next().map(|g| g.id);
    if y < top + h / 2.0 {
        return Some(DropSpot { gap: k, group: around, line: top });
    }
    let line = top + h;
    if !over.is_group() {
        return Some(DropSpot { gap: k + 1, group: around, line });
    }
    let gap = if folded(over.id) { p.group_end(over.id) } else { k + 1 };
    Some(DropSpot { gap, group: Some(over.id), line })
}

/// Track `id`, then everything inside it when it is a group.
fn with_contents(p: &Project, id: TrackId) -> Vec<TrackId> {
    std::iter::once(id).chain(p.group_contents(id).map(|t| t.id)).collect()
}

impl Controller {
    /// Can `id` go into a group? Audio and instrument tracks and other groups can.
    pub fn groupable(&self, id: TrackId) -> bool {
        self.project().track(id).is_some_and(|t| matches!(t.kind, TrackKind::Audio | TrackKind::Instrument | TrackKind::Group))
    }

    /// A new group track in place of the first of `ids`, holding all of them (in track order), in
    /// the group that one was in. One undo step, "Group Tracks". Returns the group.
    pub fn group_tracks(&mut self, ids: &[TrackId]) -> Option<TrackId> {
        let p = self.project();
        // A track that comes along inside a group of `ids` stays in that group.
        let members: Vec<&Track> = outermost(p, ids).into_iter().filter(|&t| self.groupable(t)).filter_map(|t| p.track(t)).collect();
        let first = p.track_index(members.first()?.id)?;
        if p.tracks.iter().filter(|t| t.is_bus()).count() >= MAX_RETURNS {
            self.set_status(format!("A project has at most {MAX_RETURNS} group and return tracks"), 3);
            return None;
        }
        let id = TrackId(p.next_id);
        let mut group = Track::new(id, TrackKind::Group, &p.next_group_name(), p.tracks[first].color);
        group.output = p.groups_around(members[0]).next().map(|g| g.id);
        let mut order: Vec<TrackId> = p.tracks.iter().map(|t| t.id).collect();
        order.insert(first, id);
        let block: Vec<TrackId> = std::iter::once(id).chain(members.iter().flat_map(|t| with_contents(p, t.id))).collect();
        let target = block_moved(&order, &block, first);
        let ids: Vec<TrackId> = members.iter().map(|t| t.id).collect();
        let mut commands = vec![Command::AddTrack { index: Some(first), track: group }];
        commands.extend(moves_to(&order, &target).into_iter().map(|(track, index)| Command::MoveTrack { track, index }));
        commands.extend(ids.iter().map(|&track| Command::SetTrackOutput { track, output: Some(id) }));
        self.doc.seal_coalescing();
        let ok = self.execute(Command::Batch { label: "Group Tracks".into(), commands });
        self.doc.seal_coalescing();
        if ok {
            self.select_track(id);
            self.ui_dirty = true;
            return Some(id);
        }
        None
    }

    /// Remove group `group`: its tracks stay where they are and play where it did, into the group
    /// around it or the master. One undo step, "Ungroup".
    pub fn ungroup(&mut self, group: TrackId) -> bool {
        if !self.project().track(group).is_some_and(|t| t.is_group()) {
            return false;
        }
        let first = self.project().group_members(group).next().map(|t| t.id);
        self.collapsed.remove(&group);
        self.doc.seal_coalescing();
        let ok = self.execute(Command::Batch { label: "Ungroup".into(), commands: vec![Command::RemoveTrack { track: group }] });
        self.doc.seal_coalescing();
        if ok {
            if let Some(t) = first {
                self.select_track(t);
            }
            self.ui_dirty = true;
        }
        ok
    }

    /// Route `track` into group `group` and move it, with what is inside it, below the group's
    /// other tracks ("Output Change"), or out of its group to the master (`group` None, it stays
    /// put).
    pub fn route_to_group(&mut self, track: TrackId, group: Option<TrackId>) -> bool {
        let p = self.project();
        let (Some(t), true) = (p.track(track), self.groupable(track)) else { return false };
        if t.output == group {
            return false;
        }
        let gap = group.map_or_else(|| p.track_index(track).unwrap_or(0), |g| p.group_end(g));
        self.place_tracks(&[track], gap, group, "Output Change")
    }

    /// A track header let go at a [DropSpot]: `track` and those it is selected with, each with
    /// what is inside it, go before the track at `gap` and into `group` (None: into no group).
    /// One undo step, "Move Track".
    pub fn drop_track(&mut self, track: TrackId, gap: usize, group: Option<TrackId>) -> bool {
        let p = self.project();
        let is_return = |id: TrackId| p.track(id).is_some_and(|t| t.is_return());
        let mut tracks = outermost(p, &self.tracks_with(track));
        tracks.retain(|&t| is_return(t) == is_return(track));
        self.place_tracks(&tracks, gap, group, "Move Track")
    }

    fn place_tracks(&mut self, tracks: &[TrackId], gap: usize, group: Option<TrackId>, label: &str) -> bool {
        let p = self.project();
        let order: Vec<TrackId> = p.tracks.iter().map(|t| t.id).collect();
        let block: Vec<TrackId> = tracks.iter().flat_map(|&t| with_contents(p, t)).collect();
        let target = block_moved(&order, &block, gap);
        let mut commands: Vec<Command> =
            moves_to(&order, &target).into_iter().map(|(track, index)| Command::MoveTrack { track, index }).collect();
        // A track that plays into a return is in no group and keeps playing there.
        let moves_group = |t: &&Track| tracks.contains(&t.id) && p.groups_around(t).next().map(|g| g.id) != group;
        commands.extend(p.tracks.iter().filter(moves_group).map(|t| Command::SetTrackOutput { track: t.id, output: group }));
        if commands.is_empty() {
            return false;
        }
        self.doc.seal_coalescing();
        let ok = self.execute(Command::Batch { label: label.into(), commands });
        self.doc.seal_coalescing();
        ok
    }

    /// Bars for the group lanes: every clip of each track inside a group, one row per track that
    /// holds clips, in the track's colour while the group is folded and grey while it is open.
    pub fn group_summary(&self) -> Vec<crate::timeline::SummaryBlock> {
        use dstudio_core::PPQ;
        const OPEN: [f32; 3] = [158.0 / 255.0, 160.65 / 255.0, 170.85 / 255.0];
        let p = self.project();
        let mut out = Vec::new();
        for (gi, g) in p.tracks.iter().enumerate().filter(|(_, t)| t.is_group()) {
            let folded = self.collapsed.contains(&g.id);
            let members: Vec<&Track> = p.group_contents(g.id).filter(|t| !t.clips.is_empty() || !t.midi_clips.is_empty()).collect();
            let rows = members.len();
            for (row, t) in members.into_iter().enumerate() {
                let rgb = if folded { track_color(t.color) } else { OPEN };
                let muted = t.mute || p.groups_around(t).any(|g| g.mute);
                let clips = t
                    .clips
                    .iter()
                    .map(|c| (c.id, c.start, p.clip_length_ticks(c), c.disabled))
                    .chain(t.midi_clips.iter().map(|c| (c.id, c.start, c.length, c.disabled)));
                for (id, start, len, disabled) in clips {
                    let silent = muted || disabled;
                    let alpha = match (folded, self.is_clip_selected(id), silent) {
                        (true, true, _) => 1.0,
                        (true, false, true) => 0.3,
                        (true, false, false) => 0.75,
                        (false, true, _) => 0.55,
                        (false, false, true) => 0.14,
                        (false, false, false) => 0.3,
                    };
                    out.push(crate::timeline::SummaryBlock {
                        track_index: gi,
                        start_beats: start as f64 / PPQ as f64,
                        len_beats: len as f64 / PPQ as f64,
                        row,
                        rows,
                        color: [rgb[0], rgb[1], rgb[2], alpha],
                    });
                }
            }
        }
        out
    }

    /// The groups' colours beside the `rows` of the tracks inside them, outermost group first.
    pub fn group_rails(&self, rows: &[TrackRow]) -> Vec<GroupRail> {
        let p = self.project();
        let mut rails = Vec::new();
        for (row, t) in rows.iter().zip(&p.tracks).filter(|(row, _)| row.h > 0.0) {
            rails.extend(p.groups_around(t).enumerate().map(|(k, g)| GroupRail {
                y: row.y,
                h: row.row_h + 0.5,
                level: row.depth - 1 - k as i32,
                color: slint_color(track_color(g.color)),
            }));
        }
        rails
    }

    /// The groups' bars across the tops of the mixer strips, their own and those of the tracks
    /// inside them that show.
    pub fn group_bars(&self) -> Vec<GroupBar> {
        let p = self.project();
        let shown: Vec<&Track> = p.tracks.iter().filter(|t| !t.is_return() && !self.hidden_by_fold(t)).collect();
        let mut bars = Vec::new();
        for g in shown.iter().filter(|t| t.is_group()) {
            let (level, color) = (p.groups_around(g).count() as i32, slint_color(track_color(g.color)));
            let columns = shown.iter().enumerate().filter(|(_, t)| t.id == g.id || p.in_group(t, g.id)).map(|(i, _)| i as i32);
            for column in columns {
                match bars.last_mut() {
                    Some(GroupBar { column: from, span, level: l, color: c }) if (*l, *c) == (level, color) && *from + *span == column => {
                        *span += 1
                    }
                    _ => bars.push(GroupBar { column, span: 1, level, color }),
                }
            }
        }
        bars
    }

    /// Fold or unfold group `group` (its tracks' rows hide).
    pub fn toggle_group_folded(&mut self, group: TrackId) {
        if !self.collapsed.remove(&group) && self.project().track(group).is_some_and(|t| t.is_group()) {
            self.collapsed.insert(group);
            // A hidden track can't stay selected.
            if self.selected_track.and_then(|id| self.project().track(id)).is_some_and(|t| self.hidden_by_fold(t)) {
                self.select_track(group);
            }
        }
        self.ui_dirty = true;
    }

    /// Whether track `t`'s row is hidden by a folded group around it.
    pub fn hidden_by_fold(&self, t: &Track) -> bool {
        self.project().groups_around(t).any(|g| self.collapsed.contains(&g.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[u64]) -> Vec<TrackId> {
        v.iter().map(|&i| TrackId(i)).collect()
    }

    /// Applies the moves to `order` as MoveTrack would.
    fn apply(order: &[TrackId], moves: &[(TrackId, usize)]) -> Vec<TrackId> {
        let mut o = order.to_vec();
        for &(id, to) in moves {
            let from = o.iter().position(|&t| t == id).unwrap();
            let t = o.remove(from);
            o.insert(to, t);
        }
        o
    }

    #[test]
    fn a_block_moves_together() {
        let order = ids(&[1, 9, 2, 3, 4, 5]);
        let block = ids(&[9, 2, 3]);
        for (gap, want, moves) in [
            (5, ids(&[1, 4, 9, 2, 3, 5]), 1), // below track 4, which moves up over the block
            (0, ids(&[9, 2, 3, 1, 4, 5]), 1),
            (6, ids(&[1, 4, 5, 9, 2, 3]), 2),
            (2, order.clone(), 0), // inside itself
        ] {
            let target = block_moved(&order, &block, gap);
            assert_eq!(target, want, "gap {gap}");
            let steps = moves_to(&order, &target);
            assert_eq!((apply(&order, &steps), steps.len()), (target, moves), "gap {gap}");
        }
        // One track passes any number of others in one move, up or down.
        for (block, gap) in [(1, 6), (5, 0)] {
            let target = block_moved(&order, &ids(&[block]), gap);
            assert_eq!(moves_to(&order, &target).len(), 1);
        }
    }

    /// Tracks 1, group 2 (3, group 4 (5), 6), 7 and return 8, each with a row 10 high.
    fn nested() -> Project {
        let mut p = Project::default();
        p.tracks.clear();
        for (id, kind, group) in [
            (1, TrackKind::Audio, None),
            (2, TrackKind::Group, None),
            (3, TrackKind::Audio, Some(2)),
            (4, TrackKind::Group, Some(2)),
            (5, TrackKind::Audio, Some(4)),
            (6, TrackKind::Audio, Some(2)),
            (7, TrackKind::Audio, None),
            (8, TrackKind::Return, None),
        ] {
            let mut t = Track::new(TrackId(id), kind, "Track", dstudio_core::ColorIndex(0));
            t.output = group.map(TrackId);
            p.tracks.push(t);
        }
        p
    }

    #[test]
    fn a_dragged_track_lands_in_the_group_it_is_over() {
        let p = nested();
        let at = |track: u64, y: f32| {
            drop_spot(&p, TrackId(track), &[TrackId(track)], y, |i| (i as f32 * 10.0, 10.0), |_| false)
                .map(|s| (s.gap, s.group.map(|g| g.0), s.line))
        };
        assert_eq!(at(7, 2.0), Some((0, None, 0.0)));
        assert_eq!(at(7, 12.0), Some((1, None, 10.0)), "the upper half of a group's row: before the group");
        assert_eq!(at(7, 18.0), Some((2, Some(2), 20.0)), "its lower half: the group's first track");
        assert_eq!(at(1, 38.0), Some((4, Some(4), 40.0)), "a group inside a group");
        assert_eq!(at(1, 47.0), Some((5, Some(4), 50.0)), "below the inner group's last track, still in it");
        assert_eq!(at(1, 52.0), Some((5, Some(2), 50.0)), "the same line from below: the outer group");
        assert_eq!(at(3, 62.0), Some((6, None, 60.0)), "out of the group");
        assert_eq!(at(3, 500.0), Some((7, None, 70.0)));
        // Over itself, or what is inside it, there is nowhere to go.
        assert_eq!((at(3, 25.0), at(2, 45.0), at(4, 47.0)), (None, None, None));
    }

    #[test]
    fn a_folded_group_takes_a_track_at_its_end() {
        let p = nested();
        // Group 2 is folded: the rows of tracks 3 to 6 are gone.
        let row = |i: usize| if (2..6).contains(&i) { (20.0, 0.0) } else { (if i < 2 { i } else { i - 4 } as f32 * 10.0, 10.0) };
        let at = |track, y| {
            drop_spot(&p, TrackId(track), &[TrackId(track)], y, row, |g| g == TrackId(2)).map(|s| (s.gap, s.group.map(|g| g.0), s.line))
        };
        assert_eq!(at(7, 18.0), Some((6, Some(2), 20.0)));
        assert_eq!(at(1, 22.0), Some((6, None, 20.0)), "after the folded group, not in it");
    }
}
