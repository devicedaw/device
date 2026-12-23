//! The lane under the piano roll's notes (spec 039): the notes' velocities, or the points of one
//! controller (mod wheel, pitch bend, sustain, aftertouch, expression). Geometry, drawing and
//! gestures; a gesture previews in `PrState::drag` and commits one undo step on release, as the
//! note grid's do.
//!
//! The lane is a header (`LANE_HEAD`, drawn by ui/pianoroll.slint: the lane's name and, for a
//! controller, the Select / Draw tool) over the value area. Its top edge drags to resize it.

use crate::clip_editor::pianoroll::{DOUBLE_CLICK, GRID_X, GRID_Y, PrDrag, PrScene, PrView, ROW_H, WHITE, rgba, vlines};
use crate::controller::Controller;
use crate::gpu::RectInst;
use crate::timeline::{Px, rgb};
use dstudio_core::controllers::{self, Controller as Midi, ControllerPoint};
use dstudio_core::midi::Note;
use dstudio_core::{ClipId, Command, PPQ, Ticks};
use std::collections::BTreeSet;
use std::time::Instant;

/// The lane's header.
pub const LANE_HEAD: f32 = 27.2;
/// Height the lane opens at, header included.
pub const LANE_H: f32 = 68.85;
/// The least value area the top edge can be dragged to.
const AREA_MIN: f32 = 20.0;
/// Insets of the value range in the area: the largest value sits at the top one.
const VALUE_TOP: f32 = 4.5;
const VALUE_BOTTOM: f32 = 5.0;
/// Diameter of the dot on a stem.
const DOT: f32 = 6.8;
/// A press this close to a stem grabs its dot.
const GRAB: f32 = 4.0;
/// A press this close to the lane's top edge resizes it.
const EDGE: f32 = 3.0;

/// The lane menu's entries: the velocities, then the controllers in `Midi::ALL`'s order.
pub const LANE_NAMES: [&str; 6] = ["Velocity", "Modwheel", "Pitchbend", "Sustain", "Aftertouch", "Expression"];

pub fn lane_index(lane: Option<Midi>) -> usize {
    lane.map_or(0, |c| Midi::ALL.iter().position(|&a| a == c).map_or(0, |i| i + 1))
}

/// Lane y of the value 0 and the height of the value range (at least one point).
fn value_range(v: &PrView) -> (f32, f32) {
    let floor = v.h + v.lane - VALUE_BOTTOM;
    (floor, (floor - v.h - LANE_HEAD - VALUE_TOP).max(1.0))
}

/// Lane y of `value` on a scale of 0..=`max`.
pub fn value_y(v: &PrView, value: u16, max: u16) -> f32 {
    let (floor, span) = value_range(v);
    floor - span * value as f32 / max as f32
}

/// Value on a scale of 0..=`max` at lane y.
pub fn value_at(v: &PrView, y: f32, max: u16) -> u16 {
    let (floor, span) = value_range(v);
    ((floor - y) / span * max as f32).round().clamp(0.0, max as f32) as u16
}

pub fn vel_y(v: &PrView, vel: u8) -> f32 {
    value_y(v, vel as u16, 127)
}

/// Velocity at lane y (1..=127: a note can't be silenced from the lane).
pub fn vel_at(v: &PrView, y: f32) -> u8 {
    value_at(v, y, 127).max(1) as u8
}

/// The lane's height for a wanted one: the grid keeps two note rows, and in a panel too short for
/// the lane it is left out.
pub(super) fn fitted_height(wanted: f32, panel_h: f32) -> f32 {
    wanted.min(panel_h - GRID_Y - 2.0 * ROW_H).max(0.0)
}

/// Values named at the left of the lane, with the y of each.
pub fn axis(v: &PrView, lane: Option<Midi>) -> Vec<(f32, &'static str)> {
    let y = |value: u16, max: u16| value_y(v, value, max);
    match lane {
        None => vec![(y(127, 127), "127"), (y(1, 127), "1")],
        Some(c @ Midi::PitchBend) => vec![(y(c.max(), c.max()), "+1"), (y(c.rest(), c.max()), "0"), (y(0, c.max()), "-1")],
        Some(c) => vec![(y(c.max(), c.max()), "127"), (y(0, c.max()), "0")],
    }
}

/// What the lane shows while it is open.
pub struct LaneScene<'a> {
    pub controller: Option<Midi>,
    /// The controller's points, with the drag's edits.
    pub points: Vec<ControllerPoint>,
    pub selected: &'a BTreeSet<Ticks>,
}

/// The lane's value area: grid lines, value guides, then a stem with a dot per note or point.
/// Selected ones are drawn last, with a white dot; those outside the clip range are dimmed.
pub(super) fn draw(o: &mut Vec<RectInst>, sc: &PrScene, lane: &LaneScene, px: &Px) {
    let v = &sc.view;
    let (w, gx, y0) = (v.w, v.gx, v.h);
    if v.lane <= LANE_HEAD {
        return;
    }
    let top = y0 + LANE_HEAD;
    o.push(px.rect(0.0, y0, w, v.lane, rgba(rgb(0x141518), 1.0)));
    vlines(o, sc, px, top, y0 + v.lane, gx);
    let (floor, span) = value_range(v);
    for i in 1..=4 {
        o.push(px.rect(gx, floor - span * i as f32 / 4.0 - 0.25, w - gx, 0.5, rgba(WHITE, if i == 4 { 0.08 } else { 0.04 })));
    }
    o.push(px.rect(gx - 1.0, top, 1.0, v.lane - LANE_HEAD, rgba(rgb(0x333333), 1.0)));
    let mut stem = |at: Ticks, y: f32, selected: bool| {
        let beat = at as f64 / PPQ as f64;
        let x = v.x_of(beat);
        if x < gx - 1.0 || x > w {
            return;
        }
        let a = if beat < sc.range.1 && beat >= sc.range.0 { 1.0 } else { 0.4 };
        o.push(px.rect(x - 0.6, y, 1.2, floor - y, rgba(WHITE, a * 0.9)));
        o.push(px.rounded(x - DOT / 2.0, y - DOT / 2.0, DOT, DOT, DOT / 2.0, rgba(if selected { WHITE } else { sc.color }, a)));
    };
    for pass in [false, true] {
        match lane.controller {
            None => {
                for n in sc.notes.iter().filter(|n| sc.selected.contains(&n.id) == pass) {
                    stem(v.swing.at(n.start), vel_y(v, n.velocity), pass);
                }
            }
            Some(c) => {
                for p in lane.points.iter().filter(|p| lane.selected.contains(&p.at) == pass) {
                    stem(p.at, value_y(v, p.value, c.max()), pass);
                }
            }
        }
    }
}

/// Velocity paint: the notes in `ids` whose stems lie between x `a` and `b` (either order, with
/// the grab reach around a single point) take `vel`.
fn paint_velocity(notes: &mut [Note], ids: &BTreeSet<u32>, v: &PrView, a: f32, b: f32, vel: u8) {
    let (lo, hi) = (a.min(b) - GRAB, a.max(b) + GRAB);
    for n in notes.iter_mut().filter(|n| ids.contains(&n.id)) {
        let x = v.note_x(n.start);
        if x >= lo && x <= hi {
            n.velocity = vel;
        }
    }
}

/// Sets the point at `at`, adding it when there is none.
fn put_point(points: &mut Vec<ControllerPoint>, at: Ticks, value: u16) {
    match points.binary_search_by_key(&at, |p| p.at) {
        Ok(i) => points[i].value = value,
        Err(i) => points.insert(i, ControllerPoint { at, value }),
    }
}

/// The stem nearest to x among `(x, y of the dot, selected, key)`, within reach of it and between
/// its dot and the floor. A selected one wins a tie.
fn nearest<K>(stems: impl Iterator<Item = (f32, f32, bool, K)>, v: &PrView, x: f32, y: f32) -> Option<K> {
    let floor = value_range(v).0;
    stems
        .filter(|(sx, sy, ..)| (sx - x).abs() <= GRAB && y >= sy - DOT / 2.0 - 1.0 && y <= floor + 1.0)
        .min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs()).then(b.2.cmp(&a.2)))
        .map(|s| s.3)
}

impl Controller {
    /// The open lane as it is drawn.
    pub(super) fn lane_scene(&self) -> Option<LaneScene<'_>> {
        self.pr.vel_lane.then(|| LaneScene {
            controller: self.pr.lane,
            points: self.pr.lane.map(|c| self.lane_points(c)).unwrap_or_default(),
            selected: &self.pr.lane_selected,
        })
    }

    /// A controller's points in the open clip, with the edits of the drag in progress.
    fn lane_points(&self, controller: Midi) -> Vec<ControllerPoint> {
        match &self.pr.drag {
            Some(PrDrag::Points { preview, .. }) => preview.clone(),
            _ => self.pr_clip().map(|c| c.controller_points(controller).to_vec()).unwrap_or_default(),
        }
    }

    /// When the open clip's points are (with a drag's edits), to keep the selection to them.
    pub(super) fn lane_times(&self, controller: Midi) -> BTreeSet<Ticks> {
        self.lane_points(controller).iter().map(|p| p.at).collect()
    }

    /// The lane menu: show the velocities (0) or a controller, opening the lane if it is closed.
    pub fn lane_pick(&mut self, index: usize) {
        self.pr.lane = index.checked_sub(1).and_then(|i| Midi::ALL.get(i).copied());
        self.pr.lane_selected.clear();
        self.pr.vel_lane = true;
        self.ui_dirty = true;
    }

    /// Deletes the selected points. False when none are.
    pub fn lane_delete_points(&mut self) -> bool {
        let Some((controller, clip)) = self.pr.lane.zip(self.pr_clip()).filter(|_| self.pr.vel_lane) else { return false };
        let (id, old) = (clip.id, clip.controller_points(controller));
        let left: Vec<ControllerPoint> = old.iter().filter(|p| !self.pr.lane_selected.contains(&p.at)).copied().collect();
        if left.len() == old.len() {
            return false;
        }
        self.pr.lane_selected.clear();
        self.commit_points(id, controller, left);
        true
    }

    fn commit_points(&mut self, clip: ClipId, controller: Midi, points: Vec<ControllerPoint>) {
        if self.project().midi_clip(clip).is_some_and(|c| c.controller_points(controller) != points) {
            self.execute(Command::SetControllerPoints { clip, controller, points });
        }
    }

    /// Pointer in the piano roll (kind 0 down, 1 move, 2 up): true when the lane takes it.
    pub(super) fn lane_pointer(&mut self, kind: i32, x: f32, y: f32, shift: bool) -> bool {
        if !self.pr.vel_lane {
            return false;
        }
        let v = self.pr_view();
        let ours = match kind {
            0 => y >= v.h - EDGE && v.lane > 0.0,
            _ => matches!(
                self.pr.drag,
                Some(PrDrag::LaneSize { .. } | PrDrag::LaneMarquee { .. } | PrDrag::Velocity { .. } | PrDrag::Points { .. })
            ),
        };
        if ours {
            self.ui_dirty = true;
            match kind {
                0 => self.lane_press(&v, x, y, shift),
                1 => self.lane_drag(&v, x, y),
                _ => self.lane_drop(),
            }
        }
        ours
    }

    fn lane_press(&mut self, v: &PrView, x: f32, y: f32, shift: bool) {
        self.pr.focused = true;
        self.menu_close();
        let now = Instant::now();
        let double = self.pr.last_down.is_some_and(|(t, lx, ly)| now - t < DOUBLE_CLICK && (lx - x).abs() < 4.0 && (ly - y).abs() < 4.0);
        self.pr.last_down = Some((now, x, y));
        if y <= v.h + EDGE {
            self.pr.drag = Some(PrDrag::LaneSize { grab: v.h - y });
            return;
        }
        if x < GRID_X || y < v.h + LANE_HEAD {
            return;
        }
        let Some(clip) = self.pr_clip().cloned() else { return };
        let x_of = |at: Ticks| v.x_of(at as f64 / PPQ as f64);
        let marquee = match self.pr.lane {
            None => {
                let sel = &self.pr.selected;
                let hit = nearest(clip.notes.iter().map(|n| (v.note_x(n.start), vel_y(v, n.velocity), sel.contains(&n.id), n.id)), v, x, y);
                match hit {
                    Some(id) => {
                        if shift {
                            self.pr.selected.insert(id);
                        } else if !self.pr.selected.contains(&id) {
                            self.pr.selected = [id].into();
                        }
                        self.pr.drag =
                            Some(PrDrag::Velocity { grab: true, ids: self.pr.selected.clone(), y0: y, last_x: x, preview: clip.notes });
                        false
                    }
                    None if self.pr.pen => {
                        let ids = if sel.is_empty() { clip.notes.iter().map(|n| n.id).collect() } else { sel.clone() };
                        let mut preview = clip.notes;
                        paint_velocity(&mut preview, &ids, v, x, x, vel_at(v, y));
                        self.pr.drag = Some(PrDrag::Velocity { grab: false, ids, y0: y, last_x: x, preview });
                        false
                    }
                    None => true,
                }
            }
            Some(c) => {
                let sel = &self.pr.lane_selected;
                let mut preview = clip.controller_points(c).to_vec();
                let hit = nearest(preview.iter().map(|p| (x_of(p.at), value_y(v, p.value, c.max()), sel.contains(&p.at), p.at)), v, x, y);
                match hit {
                    Some(at) => {
                        if shift {
                            self.pr.lane_selected.insert(at);
                        } else if !self.pr.lane_selected.contains(&at) {
                            self.pr.lane_selected = [at].into();
                        }
                        self.pr.drag = Some(PrDrag::Points { paint: None, y0: y, base: preview.clone(), preview });
                        false
                    }
                    None if self.pr.pen || double => {
                        let at = self.lane_step(v, x);
                        put_point(&mut preview, at, value_at(v, y, c.max()));
                        self.pr.lane_selected = [at].into();
                        let paint = self.pr.pen.then_some((at, value_at(v, y, c.max())));
                        self.pr.drag = Some(PrDrag::Points { paint, y0: y, base: preview.clone(), preview });
                        false
                    }
                    None => true,
                }
            }
        };
        if marquee {
            if !shift {
                self.pr.selected.clear();
                self.pr.lane_selected.clear();
            }
            let (notes, points) = (self.pr.selected.clone(), self.pr.lane_selected.clone());
            self.pr.drag = Some(PrDrag::LaneMarquee { x0: x, y0: y, x1: x, y1: y, notes, points });
        }
    }

    fn lane_drag(&mut self, v: &PrView, x: f32, y: f32) {
        let Some(mut drag) = self.pr.drag.take() else { return };
        match &mut drag {
            PrDrag::LaneSize { grab } => {
                let most = fitted_height(f32::MAX, self.pr.size.1);
                self.pr.lane_h = (self.pr.size.1 - y - *grab).clamp((LANE_HEAD + AREA_MIN).min(most), most);
            }
            PrDrag::Velocity { grab, ids, y0, last_x, preview } => {
                if *grab {
                    let by = ((*y0 - y) / value_range(v).1 * 127.0).round() as i32;
                    let notes = self.pr_clip().map(|c| c.notes.as_slice()).unwrap_or_default();
                    for (p, n) in preview.iter_mut().zip(notes).filter(|(_, n)| ids.contains(&n.id)) {
                        p.velocity = (n.velocity as i32 + by).clamp(1, 127) as u8;
                    }
                } else {
                    paint_velocity(preview, ids, v, *last_x, x, vel_at(v, y));
                }
                *last_x = x;
            }
            PrDrag::Points { paint, y0, base, preview } => {
                let Some(c) = self.pr.lane else { return };
                match paint {
                    // One point on every grid step the pointer crossed, on the line it drew.
                    Some((from, value)) => {
                        let (to, step) = (self.lane_step(v, x), self.lane_grid(v));
                        let end = value_at(v, y, c.max());
                        let n = ((to - *from) / step).abs();
                        for i in 0..=n {
                            let t = if n == 0 { 1.0 } else { i as f32 / n as f32 };
                            let at = *from + step * i * (to - *from).signum();
                            put_point(preview, at, (*value as f32 + (end as f32 - *value as f32) * t).round() as u16);
                            self.pr.lane_selected.insert(at);
                        }
                        (*from, *value) = (to, end);
                    }
                    None => {
                        let by = ((*y0 - y) / value_range(v).1 * c.max() as f32).round() as i32;
                        for (p, b) in preview.iter_mut().zip(base.iter()).filter(|(_, b)| self.pr.lane_selected.contains(&b.at)) {
                            p.value = (b.value as i32 + by).clamp(0, c.max() as i32) as u16;
                        }
                    }
                }
            }
            PrDrag::LaneMarquee { x0, y0, x1, y1, notes, points } => {
                (*x1, *y1) = (x, y.clamp(v.h + LANE_HEAD, v.h + v.lane));
                let (l, r) = (x0.min(*x1), x0.max(*x1));
                let (t, b) = (y0.min(*y1), y0.max(*y1));
                // A stem counts as touched along its whole height.
                let inside = |at: Ticks, dot: f32| {
                    let sx = v.x_of(at as f64 / PPQ as f64);
                    sx + DOT / 2.0 >= l && sx - DOT / 2.0 <= r && dot - DOT / 2.0 <= b && value_range(v).0 >= t
                };
                let Some(clip) = self.pr_clip() else { return };
                match self.pr.lane {
                    None => {
                        let hit = clip.notes.iter().filter(|n| inside(v.swing.at(n.start), vel_y(v, n.velocity))).map(|n| n.id);
                        let selected = notes.iter().copied().chain(hit).collect();
                        self.pr.selected = selected;
                    }
                    Some(c) => {
                        let hit = clip.controller_points(c).iter().filter(|p| inside(p.at, value_y(v, p.value, c.max()))).map(|p| p.at);
                        let selected = points.iter().copied().chain(hit).collect();
                        self.pr.lane_selected = selected;
                    }
                }
            }
            _ => {}
        }
        self.pr.drag = Some(drag);
    }

    fn lane_drop(&mut self) {
        let Some(clip) = self.pr_clip().map(|c| c.id) else { return };
        match self.pr.drag.take() {
            Some(PrDrag::Velocity { preview, .. }) => {
                self.commit_notes(clip, preview, Some("Note Velocity"));
            }
            Some(PrDrag::Points { preview, .. }) => {
                if let Some(c) = self.pr.lane {
                    self.commit_points(clip, c, preview);
                }
            }
            _ => {}
        }
    }

    /// The grid points land on: the snap size, or a sixteenth of a beat with snap off.
    fn lane_grid(&self, v: &PrView) -> Ticks {
        if self.snap.on { self.pr_snap_ticks(v) } else { PPQ / 16 }
    }

    /// The grid step nearest to x, inside the clip.
    fn lane_step(&self, v: &PrView, x: f32) -> Ticks {
        let g = self.lane_grid(v);
        let last = (self.pr_clip().map_or(1, |c| c.length) - 1).max(0) / g;
        ((v.beat_at(x) * PPQ as f64 / g as f64).round() as Ticks).clamp(0, last) * g
    }

    /// The lanes of the open clip played twice, for the Double action.
    pub(super) fn doubled_lanes(clip: &dstudio_core::MidiClip) -> impl Iterator<Item = Command> + '_ {
        clip.controllers.iter().map(|l| Command::SetControllerPoints {
            clip: clip.id,
            controller: l.controller,
            points: controllers::double_points(l.controller, &l.points, clip.length),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip_editor::pianoroll::DEFAULT_SCROLL;

    fn view(lane: f32) -> PrView {
        PrView { lane, ..PrView::fit((1174.5, 281.0 - lane), 4.0, DEFAULT_SCROLL) }
    }

    #[test]
    fn values_map_to_the_area_under_the_header() {
        let v = view(LANE_H);
        assert!((vel_y(&v, 127) - (v.h + LANE_HEAD + VALUE_TOP)).abs() < 1e-3);
        assert!((vel_y(&v, 0) - (v.h + LANE_H - VALUE_BOTTOM)).abs() < 1e-3);
        for vel in [1u8, 40, 64, 100, 127] {
            assert_eq!(vel_at(&v, vel_y(&v, vel)), vel);
        }
        assert_eq!(vel_at(&v, v.h + LANE_H), 1, "the floor can't silence a note");
        assert_eq!(value_at(&v, v.h + LANE_H, 127), 0);
        assert_eq!(value_at(&v, v.h, Midi::PitchBend.max()), 16_383);
        // A lane squeezed to nothing still maps to valid values.
        let flat = view(0.0);
        assert!(vel_at(&flat, flat.h) >= 1);
    }

    #[test]
    fn painting_velocities_reaches_the_stems_crossed() {
        let v = view(LANE_H);
        let note = |id: u32, beat: i64| Note { id, pitch: 60, start: beat * PPQ, length: 240, velocity: 100, muted: false };
        let mut notes = [note(1, 0), note(2, 1), note(3, 2), note(4, 3)];
        // From between 2 and 3 to 4, which is not among the ids.
        paint_velocity(&mut notes, &[1, 2, 3].into(), &v, v.x_of(1.5), v.x_of(3.0), 40);
        assert_eq!(notes.map(|n| n.velocity), [100, 100, 40, 100]);
        // A single point reaches a stem GRAB away.
        paint_velocity(&mut notes, &[1, 2, 3, 4].into(), &v, v.x_of(1.0) + GRAB - 0.5, v.x_of(1.0) + GRAB - 0.5, 7);
        assert_eq!(notes[1].velocity, 7);
    }
}
