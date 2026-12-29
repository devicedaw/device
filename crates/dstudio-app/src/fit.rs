//! Zoom to fit (View menu, W and H): W fits the song (or the selected clips) to the width of
//! the lanes, H fits every track row into their height. Pressed again, each goes back to the zoom
//! before it. View state only: not undoable.

use crate::controller::Controller;
use crate::timeline::{ClipVis, DEFAULT_PX_PER_BEAT, MAX_PX_PER_BEAT, MIN_AUTO_PITCH, MIN_PX_PER_BEAT, MIN_TRACK_PITCH, TRACK_PITCH};
use dstudio_core::{Track, TrackId};

/// Empty project: W shows the first eight bars.
const EMPTY_FIT_BEATS: f64 = 32.0;
/// The lanes show this many times the fitted range, and start [LEAD] of their width before it.
const ROOM: f64 = 1.1;
const LEAD: f64 = 0.036;

/// What W and H changed, to go back to.
#[derive(Default)]
pub struct FitBack {
    /// Start beat and pixels per beat.
    width: Option<(f64, f64)>,
    /// Vertical scroll and the rows' height scales.
    height: Option<(f64, Vec<(TrackId, f32)>)>,
}

/// The range W fits (start, end beats): the selected clips if any, else every clip from the
/// song start.
pub fn fit_range(clips: &[ClipVis]) -> (f64, f64) {
    let sel: Vec<&ClipVis> = clips.iter().filter(|c| c.selected).collect();
    if !sel.is_empty() {
        let start = sel.iter().map(|c| c.start_beats).fold(f64::INFINITY, f64::min);
        let end = sel.iter().map(|c| c.start_beats + c.len_beats).fold(0.0, f64::max);
        return (start, end);
    }
    let end = crate::minimap::content_end(clips);
    (0.0, if end > 0.0 { end } else { EMPTY_FIT_BEATS })
}

/// Start beat and pixels per beat that show beats `range` across `lanes_w` px.
pub fn fit_horizontal(range: (f64, f64), lanes_w: f32) -> (f64, f64) {
    let w = lanes_w.max(1.0) as f64;
    let span = (range.1 - range.0).max(f64::MIN_POSITIVE);
    let ppb = (w / ROOM / span).clamp(MIN_PX_PER_BEAT, MAX_PX_PER_BEAT);
    ((range.0 - LEAD * w / ppb).max(0.0), ppb)
}

/// Height scale for each of `rows` rows (with `extra` px of automation rows between them) to
/// fill `room` px, within [Track::HEIGHT_RANGE].
pub fn fit_vertical(rows: usize, extra: f32, room: f32) -> f32 {
    let (lo, hi) = Track::HEIGHT_RANGE;
    if rows == 0 {
        return 1.0;
    }
    ((room - extra).max(0.0) / rows as f32 / TRACK_PITCH).clamp(lo, hi)
}

/// The timeline header's zoom sliders. Horizontal, a log scale: half the default zoom at the left
/// end to the closest zoom at the right, so the default sits near the left as in a new project;
/// ⌘-scroll reaches past the left end, where the knob rests at 0. Vertical, even steps: the track
/// height scale from one line to five default rows; taller rows leave the knob at the right end.
pub const H_SLIDER: (f64, f64) = (DEFAULT_PX_PER_BEAT / 2.0, MAX_PX_PER_BEAT);
pub const V_SLIDER: (f32, f32) = (MIN_TRACK_PITCH / TRACK_PITCH, 5.0);

/// Slider position 0..1 of `v` on the log scale `lo..hi`.
pub fn slider_pos(v: f64, (lo, hi): (f64, f64)) -> f32 {
    ((v.max(lo).ln() - lo.ln()) / (hi.ln() - lo.ln())).clamp(0.0, 1.0) as f32
}

/// Value at slider position `z` on the log scale `lo..hi`.
pub fn slider_value(z: f32, (lo, hi): (f64, f64)) -> f64 {
    (lo.ln() + z.clamp(0.0, 1.0) as f64 * (hi.ln() - lo.ln())).exp()
}

impl Controller {
    /// The height slider's ends: [V_SLIDER], from the shortest row an automation lane fits in while
    /// those are shown.
    fn height_slider(&self) -> (f32, f32) {
        if self.auto.shown { (MIN_AUTO_PITCH / TRACK_PITCH, V_SLIDER.1) } else { V_SLIDER }
    }

    /// The header sliders' positions: (vertical, horizontal).
    pub fn timeline_zoom_pos(&self) -> (f32, f32) {
        let h = self.project().tracks.iter().take(self.view.pinned_from).find(|t| !self.hidden_by_fold(t)).map_or(1.0, |t| t.height);
        let (lo, hi) = self.height_slider();
        let v = ((h - lo) / (hi - lo)).clamp(0.0, 1.0);
        (v, slider_pos(self.view.px_per_beat, H_SLIDER))
    }

    /// A header slider moved to `z`: axis 0 sets every shown track's height, axis 1 the zoom
    /// (around the middle of the lanes).
    pub fn timeline_zoom(&mut self, axis: i32, z: f32) {
        if axis == 0 {
            let (lo, hi) = self.height_slider();
            self.set_shown_track_heights(lo + z.clamp(0.0, 1.0) * (hi - lo));
        } else {
            let ppb = slider_value(z, H_SLIDER);
            self.view.zoom_at(ppb / self.view.px_per_beat, self.lanes_size.0 / 2.0);
        }
        self.ui_dirty = true;
    }

    /// Double-click on a header slider: back to the default row height or zoom.
    pub fn timeline_zoom_reset(&mut self, axis: i32) {
        if axis == 0 {
            self.set_shown_track_heights(1.0);
        } else {
            self.view.zoom_at(DEFAULT_PX_PER_BEAT / self.view.px_per_beat, self.lanes_size.0 / 2.0);
        }
        self.ui_dirty = true;
    }

    fn set_shown_track_heights(&mut self, h: f32) {
        let (lo, hi) = Track::HEIGHT_RANGE;
        let p = self.project();
        let n = p.tracks.len().min(self.view.pinned_from);
        let rows: Vec<_> = p.tracks[..n].iter().filter(|t| !self.hidden_by_fold(t)).map(|t| t.id).collect();
        for id in rows {
            let _ = self.doc.set_track_height(id, h.clamp(lo, hi));
        }
        let n = self.lane_tracks();
        self.view.clamp_scroll(n, self.lanes_size.1);
    }

    /// The rows of tracks `ids` back to the usual height, those folded to one line open again. The
    /// return rows keep theirs.
    pub fn reset_track_heights(&mut self, ids: &[TrackId]) {
        for &id in ids {
            if self.project().track(id).is_some_and(|t| !t.is_return()) {
                let _ = self.doc.set_track_height(id, 1.0);
                let _ = self.doc.set_track_slim(id, false);
            }
        }
        self.auto_sync_view();
        let n = self.lane_tracks();
        self.view.clamp_scroll(n, self.lanes_size.1);
        self.ui_dirty = true;
    }

    /// W: the song (or the selected clips) across the lanes. When they are already, back to the
    /// zoom before that.
    pub fn zoom_to_fit_width(&mut self) {
        let now = (self.view.start_beats, self.view.px_per_beat);
        let fitted = fit_horizontal(fit_range(&self.clip_vis), self.lanes_size.0);
        let to = match self.fit_back.width.take_if(|_| now == fitted) {
            Some(back) => back,
            None => {
                self.fit_back.width = Some(now);
                fitted
            }
        };
        (self.view.start_beats, self.view.px_per_beat) = to;
        self.ui_dirty = true;
    }

    /// ⌥ + scroll: every shown track row taller (scrolling up) or shorter, by the same factor.
    pub fn zoom_track_heights(&mut self, dy: f32) {
        let (lo, hi) = dstudio_core::Track::HEIGHT_RANGE;
        let factor = (dy * 0.01).exp();
        let p = self.project();
        let n = p.tracks.len().min(self.view.pinned_from);
        let rows: Vec<_> = p.tracks[..n].iter().filter(|t| !self.hidden_by_fold(t)).map(|t| (t.id, t.height)).collect();
        for (id, h) in rows {
            let _ = self.doc.set_track_height(id, (h * factor).clamp(lo, hi));
        }
        let n = self.lane_tracks();
        self.view.clamp_scroll(n, self.lanes_size.1);
        self.ui_dirty = true;
    }

    /// H: every shown track row (not the pinned return rows, not the rows of folded groups or slim ones)
    /// sized to fill the lanes' height, scrolled to the top. When they are already, back to the
    /// heights before that.
    pub fn zoom_to_fit_height(&mut self) {
        let p = self.project();
        let n = p.tracks.len().min(self.view.pinned_from);
        let rows = p.tracks[..n].iter().enumerate().filter(|(_, t)| !self.hidden_by_fold(t));
        let (slim, shown): (Vec<_>, Vec<_>) = rows.map(|(i, t)| (i, t.id)).partition(|&(i, _)| p.tracks[i].slim);
        let extra = slim.iter().map(|&(i, _)| self.view.track_span(i)).sum::<f32>()
            + shown.iter().map(|&(i, _)| self.view.track_span(i) - self.view.own_pitch(i)).sum::<f32>();
        // Lanes height less the ruler, the master and pinned rows, and the room under the last row.
        let room = self.lanes_size.1 - self.view.tracks_top() - self.view.footer_h() - 1.0;
        let scale = fit_vertical(shown.len(), extra, room);
        let now: Vec<_> = shown.iter().map(|&(i, id)| (id, p.tracks[i].height)).collect();
        let fits = self.view.scroll_y == 0.0 && now.iter().all(|&(_, h)| h == scale);
        let (scroll_y, heights) = match self.fit_back.height.take_if(|_| fits) {
            Some(back) => back,
            None => {
                let fitted = now.iter().map(|&(id, _)| (id, scale)).collect();
                self.fit_back.height = Some((self.view.scroll_y, now));
                (0.0, fitted)
            }
        };
        for (id, height) in heights {
            let _ = self.doc.set_track_height(id, height);
        }
        self.view.scroll_y = scroll_y;
        self.ui_dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(start: f64, len: f64, selected: bool) -> ClipVis {
        ClipVis {
            track_index: 0,
            start_beats: start,
            len_beats: len,
            color: [1.0; 3],
            selected,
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
        }
    }

    #[test]
    fn w_fits_the_song_or_the_selection() {
        let clips = [clip(0.0, 16.0, false), clip(32.0, 32.0, false)];
        assert_eq!(fit_range(&clips), (0.0, 64.0));
        let clips = [clip(0.0, 16.0, false), clip(32.0, 32.0, true)];
        assert_eq!(fit_range(&clips), (32.0, 64.0));
        assert_eq!(fit_range(&[]), (0.0, EMPTY_FIT_BEATS));
    }

    #[test]
    fn the_fitted_range_spans_the_lanes_with_a_margin() {
        let (start, ppb) = fit_horizontal((0.0, 64.0), 1000.0);
        assert_eq!(start, 0.0);
        assert!((ppb * 64.0 - 1000.0 / ROOM).abs() < 1e-9, "{ppb}");
        // A selection in the middle has room on both sides.
        let (start, ppb) = fit_horizontal((32.0, 48.0), 1000.0);
        assert!(((32.0 - start) * ppb - 36.0).abs() < 1e-9);
    }

    #[test]
    fn w_and_h_pressed_again_go_back() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::empty("Song"));
        c.lanes_size = (1000.0, 600.0);
        let id = c.add_audio_track().unwrap();
        c.auto_sync_view();
        c.view.start_beats = 3.0;
        c.doc.set_track_height(id, 2.0).unwrap();
        let state = |c: &Controller| (c.view.start_beats, c.view.px_per_beat, c.project().track(id).unwrap().height);
        let before = state(&c);
        c.zoom_to_fit_width();
        c.zoom_to_fit_height();
        assert!(state(&c).1 != before.1 && state(&c).2 != before.2);
        c.zoom_to_fit_width();
        c.zoom_to_fit_height();
        assert_eq!(state(&c), before);

        // After another zoom, W fits again.
        c.zoom_to_fit_width();
        c.view.zoom_at(2.0, 0.0);
        let zoomed = state(&c);
        c.zoom_to_fit_width();
        assert_ne!(state(&c), zoomed);
        c.zoom_to_fit_width();
        assert_eq!(state(&c), zoomed);
    }

    #[test]
    fn h_shares_the_height_within_the_row_limits() {
        assert!((fit_vertical(2, 0.0, 2.0 * TRACK_PITCH * 1.5) - 1.5).abs() < 1e-6);
        assert!((fit_vertical(2, TRACK_PITCH, 3.0 * TRACK_PITCH) - 1.0).abs() < 1e-6);
        assert_eq!(fit_vertical(100, 0.0, 300.0), Track::HEIGHT_RANGE.0);
        assert_eq!(fit_vertical(1, 0.0, 1e6), Track::HEIGHT_RANGE.1);
        assert_eq!(fit_vertical(0, 0.0, 300.0), 1.0);
    }
}
