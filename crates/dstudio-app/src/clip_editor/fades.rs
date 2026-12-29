//! Audio clip fades in the timeline: the square handles at a clip's top corners (shown while
//! the clip is hovered or selected) drag its fade-in and fade-out lengths, the diamonds on the
//! fades bend their curves. A double-click on a handle removes its fade, on a diamond its bend.

use crate::controller::Controller;
use crate::timeline::{self, FadeGrip};
use dstudio_core::automation::{curve_with_middle, shape};
use dstudio_core::{ClipFades, ClipId, Command, PPQ, Ticks};

/// A fade handle or diamond being dragged.
#[derive(Debug, Clone, Copy)]
pub struct FadeDrag {
    pub clip: ClipId,
    pub(crate) grip: FadeGrip,
    /// Clip start and timeline length (ticks) when the drag began.
    start: Ticks,
    len: Ticks,
    orig: ClipFades,
    pub cur: ClipFades,
    /// Pointer tick minus the fade's edge at the press, so the fade doesn't jump to the pointer.
    grab: Ticks,
    /// The same for a diamond: pointer height minus its own (px).
    grab_y: f32,
    /// Where the clip's fades are full and silent (lane y).
    ys: (f32, f32),
}

/// The fades while the `out` handle (or the fade-in one) is at tick `at` on the timeline of a
/// clip `start`..`start + len`: the dragged fade ends there, kept within what the other leaves.
pub fn dragged_fades(f: ClipFades, out: bool, start: Ticks, len: Ticks, at: Ticks) -> ClipFades {
    let f = f.clamped(len);
    if out {
        ClipFades { fade_out: (start + len - at).clamp(0, len - f.fade_in), ..f }
    } else {
        ClipFades { fade_in: (at - start).clamp(0, len - f.fade_out), ..f }
    }
}

/// The fades with a fade-out's curve (else the fade-in's) set.
fn with_curve(f: ClipFades, out: bool, curve: f32) -> ClipFades {
    if out { ClipFades { out_curve: curve, ..f } } else { ClipFades { in_curve: curve, ..f } }
}

impl Controller {
    /// The fades an audio clip shows, lengths in beats and curves: its own (clamped to its
    /// length), or the drag's.
    pub(crate) fn shown_fades(&self, id: ClipId, own: ClipFades, len: Ticks) -> ((f64, f64), (f32, f32)) {
        let f = match self.fade_drag {
            Some(d) if d.clip == id => d.cur,
            _ => own.clamped(len),
        };
        ((f.fade_in as f64 / PPQ as f64, f.fade_out as f64 / PPQ as f64), (f.in_curve, f.out_curve))
    }

    /// Whether a clip shows its fade handles: hovered, selected or being faded.
    pub(crate) fn shows_fade_handles(&self, id: ClipId) -> bool {
        self.hover_clip == Some(id) || self.is_clip_selected(id) || self.fade_drag.is_some_and(|d| d.clip == id)
    }

    /// Lane hover: remembers the audio clip under the pointer so its handles show.
    pub fn clip_hover(&mut self, x: f32, y: f32) {
        let hit = match timeline::hit_test(&self.view, self.lanes_size, self.lane_tracks(), &self.clip_vis, x, y) {
            timeline::Hit::Clip { index, .. } if self.clip_vis[index].midi.is_none() => self.clip_ids.get(index).copied(),
            // Handles just outside a narrow clip still count as the clip.
            _ => timeline::fade_hit(&self.view, &self.clip_vis, x, y).and_then(|(i, _)| self.clip_ids.get(i).copied()),
        };
        if hit != self.hover_clip {
            self.hover_clip = hit;
            self.ui_dirty = true;
        }
    }

    /// Press at lane (x, y): takes a fade handle or diamond if one is there.
    pub(crate) fn fade_press(&mut self, x: f32, y: f32) -> bool {
        let Some((index, grip)) = timeline::fade_hit(&self.view, &self.clip_vis, x, y) else { return false };
        let ys = self.clip_vis[index].fade_ys(&self.view);
        let Some(&id) = self.clip_ids.get(index) else { return false };
        let p = self.project();
        let Some(c) = p.clip(id) else { return false };
        let (start, len, orig) = (c.start, p.clip_length_ticks(c), c.fades);
        if !self.is_clip_selected(id) {
            if let Some(track) = self.clip_track(id) {
                self.select_track(track);
            }
            self.select_clip(Some(id));
        }
        let cur = orig.clamped(len);
        let edge = if grip.out { start + len - cur.fade_out } else { start + cur.fade_in };
        let grab = self.pointer_tick(x) - edge;
        let curve = if grip.out { cur.out_curve } else { cur.in_curve };
        let grab_y = y - (ys.1 - shape(0.5, curve) * (ys.1 - ys.0));
        self.fade_drag = Some(FadeDrag { clip: id, grip, start, len, orig, cur, grab, grab_y, ys });
        self.ui_dirty = true;
        true
    }

    fn pointer_tick(&self, x: f32) -> Ticks {
        (self.view.beat_at(x) * PPQ as f64).round() as Ticks
    }

    /// Drag a fade handle to lane x, or a diamond to lane y (follows the pointer; no snapping).
    pub(crate) fn fade_move(&mut self, x: f32, y: f32) {
        let Some(mut d) = self.fade_drag else { return };
        d.cur = if d.grip.curve {
            let middle = (d.ys.1 - (y - d.grab_y)) / (d.ys.1 - d.ys.0).max(1.0);
            with_curve(d.cur, d.grip.out, (curve_with_middle(middle) * 100.0).round() / 100.0)
        } else {
            dragged_fades(d.cur, d.grip.out, d.start, d.len, self.pointer_tick(x) - d.grab)
        };
        self.fade_drag = Some(d);
        self.ui_dirty = true;
    }

    /// Release: one undo step when the fades changed.
    pub(crate) fn fade_release(&mut self) {
        let Some(d) = self.fade_drag.take() else { return };
        self.ui_dirty = true;
        if d.cur != d.orig.clamped(d.len) {
            self.execute(Command::SetClipFades { clip: d.clip, fades: d.cur });
        }
    }

    /// Double-click at lane (x, y): on a fade handle it removes the fade, on a diamond the bend.
    pub(crate) fn fade_double(&mut self, x: f32, y: f32) -> bool {
        let Some((index, grip)) = timeline::fade_hit(&self.view, &self.clip_vis, x, y) else { return false };
        let Some((clip, old)) = self.clip_ids.get(index).and_then(|&id| Some((id, self.project().clip(id)?.fades))) else { return false };
        let fades = with_curve(old, grip.out, 0.0);
        let fades = match grip {
            FadeGrip { curve: true, .. } => fades,
            FadeGrip { out: true, .. } => ClipFades { fade_out: 0, ..fades },
            FadeGrip { out: false, .. } => ClipFades { fade_in: 0, ..fades },
        };
        if fades != old {
            self.execute(Command::SetClipFades { clip, fades });
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_a_handle_sets_its_fade_within_the_clip() {
        let f = ClipFades { fade_in: PPQ, fade_out: PPQ, ..Default::default() };
        // Clip at beat 4, 8 beats long.
        let (s, l) = (4 * PPQ, 8 * PPQ);
        assert_eq!(dragged_fades(f, false, s, l, 7 * PPQ), ClipFades { fade_in: 3 * PPQ, fade_out: PPQ, ..Default::default() });
        assert_eq!(dragged_fades(f, true, s, l, 9 * PPQ), ClipFades { fade_in: PPQ, fade_out: 3 * PPQ, ..Default::default() });
        // Past the other fade: stops where it begins. Before the clip: no fade.
        assert_eq!(dragged_fades(f, false, s, l, 20 * PPQ), ClipFades { fade_in: 7 * PPQ, fade_out: PPQ, ..Default::default() });
        assert_eq!(dragged_fades(f, false, s, l, 0), ClipFades { fade_in: 0, fade_out: PPQ, ..Default::default() });
        assert_eq!(dragged_fades(f, true, s, l, 20 * PPQ), ClipFades { fade_in: PPQ, fade_out: 0, ..Default::default() });
    }

    #[test]
    fn handles_sit_under_the_title_strip_inside_the_clip() {
        let v = timeline::View::default();
        let mut c = timeline::ClipVis {
            track_index: 0,
            start_beats: 4.0,
            len_beats: 8.0,
            color: [1.0; 3],
            selected: false,
            muted: false,
            name: String::new(),
            wave: None,
            midi: None,
            live: None,
            fades: (0.0, 0.0),
            fade_curves: (0.0, 0.0),
            fade_handles: false,
            folder_open: false,
            cuts: Vec::new(),
        };
        c.fade_handles = true;
        c.fades = (2.0, 0.0);
        let (x, y, w, _) = c.rect(&v);
        let [(ix, iy), (ox, _)] = c.fade_handle_centres(&v);
        assert!((ix - (x + 2.0 * v.px_per_beat as f32)).abs() < 1e-3);
        assert!(iy > y + timeline::CLIP_HEADER && iy < y + timeline::CLIP_HEADER + 2.0 * timeline::FADE_GRAB);
        assert!(ox < x + w && ox > x + w - timeline::FADE_GRAB);
        let grip = |out, curve| Some((0, FadeGrip { out, curve }));
        assert_eq!(timeline::fade_hit(&v, &[c.clone()], ix + 1.0, iy), grip(false, false));
        assert_eq!(timeline::fade_hit(&v, &[c.clone()], ox, iy + 1.0), grip(true, false));
        assert_eq!(timeline::fade_hit(&v, &[c.clone()], (ix + ox) / 2.0, iy), None);
        // The diamond is halfway along the fade, at the height of its curve there.
        let (top, bottom) = c.fade_ys(&v);
        c.fade_curves = (1.0, 0.0);
        let [Some((dx, dy)), None] = c.fade_diamonds(&v) else { panic!("only the fade-in has one") };
        assert!((dx - (x + ix) / 2.0).abs() < 1e-3 && (dy - (bottom - (bottom - top) / 16.0)).abs() < 1e-3);
        assert_eq!(timeline::fade_hit(&v, &[c.clone()], dx, dy), grip(false, true));
        c.fade_handles = false;
        assert_eq!(timeline::fade_hit(&v, &[c], ix, iy), None);
    }
}
