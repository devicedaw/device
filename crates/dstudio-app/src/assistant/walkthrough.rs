//! Point's walkthroughs (spec 068): the controls an answer is about, one at a time. The ring sits
//! on the step's control, or on what leads to it, with a bubble beside it saying what to do; once
//! the control's state has changed and rests, the next step shows.

use crate::assistant::panel::target_label;
use crate::controller::{BottomTab, Controller};
use crate::highlight::{self, Layout, Rect, TrackRow};
use crate::{HighlightRect, WalkMark};
use dstudio_core::assistant::PointAt;
use dstudio_core::{Track, TrackId};
use std::fmt::Debug;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

/// How long a changed control has to rest before its step counts as done.
const SETTLE: Duration = Duration::from_millis(900);

pub struct Walk {
    steps: Vec<PointAt>,
    pub at: usize,
    /// Steps before this one have been passed: looked at again, they don't move on by themselves.
    reached: usize,
    watched: Option<Watched>,
    /// The steps are a lesson's part.
    pub lesson: bool,
}

/// The current step's control since the step began.
struct Watched {
    /// Its id, with the track `track:selected:…` meant when the step began.
    target: String,
    first: Option<u64>,
    last: Option<u64>,
    since: Instant,
}

impl Walk {
    pub fn new(steps: Vec<PointAt>, at: usize, lesson: bool) -> Walk {
        let at = at.min(steps.len().saturating_sub(1));
        Walk { steps, at, reached: at, watched: None, lesson }
    }

    /// The control reads `seen` now; whether that finishes the step.
    fn watch(&mut self, target: &str, seen: Option<u64>, now: Instant) -> bool {
        let w = self.watched.get_or_insert_with(|| Watched { target: target.into(), first: seen, last: seen, since: now });
        if w.last != seen {
            (w.last, w.since) = (seen, now);
        }
        self.at == self.reached && w.first.is_some() && seen.is_some() && seen != w.first && now - w.since >= SETTLE
    }

    /// On to the next step; false when that was the last one.
    fn next(&mut self) -> bool {
        self.watched = None;
        self.at += 1;
        self.reached = self.reached.max(self.at);
        self.at < self.steps.len()
    }

    fn back(&mut self) {
        self.watched = None;
        self.at = self.at.saturating_sub(1);
    }
}

/// Where a step's control is.
enum Way {
    /// On screen.
    Here(Rect),
    /// Behind another control, which has to be used first.
    Behind(Rect, &'static str, String),
    /// Out of sight, with nothing on screen that leads to it.
    Hidden,
}

/// Any state as one number to compare.
fn digest(state: impl Debug) -> Option<u64> {
    let mut h = DefaultHasher::new();
    format!("{state:?}").hash(&mut h);
    Some(h.finish())
}

/// The clips of `tracks`: which, where and how long, and the notes in them.
fn clips_digest<'a>(tracks: impl Iterator<Item = &'a Track>) -> Option<u64> {
    let mut h = DefaultHasher::new();
    for t in tracks {
        for c in &t.clips {
            (c.id.0, c.start, c.source_offset, c.source_length).hash(&mut h);
        }
        for c in &t.midi_clips {
            (c.id.0, c.start, c.length, c.notes.len()).hash(&mut h);
        }
    }
    Some(h.finish())
}

impl Controller {
    pub(crate) fn walk_start(&mut self, steps: Vec<PointAt>, at: usize, lesson: bool) {
        self.walk_close();
        self.tour.hide_coach();
        self.assistant.highlights.clear();
        self.assistant.walk = Some(Walk::new(steps, at, lesson)).filter(|w| !w.steps.is_empty());
        self.walk_reveal();
        self.ui_dirty = true;
    }

    /// × on the bubble, Escape, a message sent: the ring goes. A lesson can be picked up again.
    pub(crate) fn walk_close(&mut self) -> bool {
        let Some(walk) = self.assistant.walk.take() else { return false };
        if walk.lesson {
            self.lesson_pause(walk.at);
        }
        self.ui_dirty = true;
        true
    }

    /// The bubble's buttons: "back", "next", "show", "do", "close".
    pub fn walk_action(&mut self, action: &str) {
        match action {
            "back" => {
                if let Some(w) = &mut self.assistant.walk {
                    w.back();
                }
                self.walk_reveal();
            }
            "next" => self.walk_next(),
            "show" => self.walk_show(),
            "do" => {
                self.walk_close();
                self.assistant_do_for_me();
            }
            "close" => {
                self.walk_close();
            }
            _ => {}
        }
        self.ui_dirty = true;
    }

    fn walk_next(&mut self) {
        let Some(w) = &mut self.assistant.walk else { return };
        if !w.next() {
            let lesson = w.lesson;
            self.assistant.walk = None;
            if lesson {
                self.lesson_part_done();
            }
        }
        self.walk_reveal();
        self.ui_dirty = true;
    }

    /// Scroll to the track the current step's control is on.
    fn walk_reveal(&mut self) {
        let target = self.assistant.walk.as_ref().map(|w| self.ui_target(&w.steps[w.at].target));
        if let Some(id) = target.as_deref().and_then(target_track) {
            self.reveal_track(id);
        }
    }

    /// The ring and bubble for the window as it is laid out now, once the step has had its chance
    /// to finish. Runs at every interface update.
    pub(crate) fn walk_mark(&mut self, l: &Layout) -> Option<WalkMark> {
        for _ in 0..2 {
            let walk = self.assistant.walk.as_ref()?;
            let step = walk.steps[walk.at].clone();
            let target = walk.watched.as_ref().map_or_else(|| self.ui_target(&step.target), |w| w.target.clone());
            let seen = self.target_state(&target, step.track, l.sounds);
            let walk = self.assistant.walk.as_mut()?;
            if !walk.watch(&target, seen, Instant::now()) {
                return Some(self.walk_mark_at(l, &step, &target));
            }
            self.walk_next();
        }
        None // the step after shows at the next update
    }

    fn walk_mark_at(&self, l: &Layout, step: &PointAt, target: &str) -> WalkMark {
        let walk = self.assistant.walk.as_ref();
        let (at, count, lesson) = walk.map_or((0, 0, false), |w| (w.at, w.steps.len(), w.lesson));
        let way = self.way_to(l, step, target);
        let here = matches!(way, Way::Here(_));
        let (rect, title, note) = match way {
            Way::Here(r) => (Some(r), target_label(target), step.note.clone()),
            Way::Behind(r, title, note) => (Some(r), title.into(), note),
            Way::Hidden => (None, target_label(target), step.note.clone()),
        };
        let ring = rect.map(|t| highlight::ring(t, l.w, l.h));
        // Without a ring the bubble stands at the top of the lanes.
        let (bx, by, above) =
            ring.map_or((l.lanes_x() + 13.6, 158.0, false), |r| crate::tour::coach_anchor(r, l.w, l.h, crate::tour::popover_h(&note)));
        let r = ring.unwrap_or_default();
        WalkMark {
            place: HighlightRect { x: r.0, y: r.1, w: r.2, h: r.3, r: r.4, bx, by, above, title: title.into(), note: note.into() },
            ringed: ring.is_some(),
            counter: if count > 1 { format!("{} of {count}", at + 1) } else { String::new() }.into(),
            back: at > 0,
            next: if at + 1 == count {
                "Done"
            } else if here {
                "Next"
            } else {
                "Skip"
            }
            .into(),
            show: !here && self.can_show(target),
            do_it: at == 0 && !lesson && self.provider.available(),
        }
    }

    /// `track:selected:…` with the selected track's id.
    pub(crate) fn ui_target(&self, target: &str) -> String {
        match (target.strip_prefix("track:selected:"), self.selected_track) {
            (Some(part), Some(id)) => format!("track:{}:{part}", id.0),
            _ => target.into(),
        }
    }

    pub(crate) fn rect_of(&self, l: &Layout, target: &str) -> Option<Rect> {
        highlight::target_rect(l, target, |id| {
            let i = self.project().track_index(TrackId(id))?;
            let seen = if self.view.is_pinned(i) {
                (self.view.pinned_top(), self.view.height)
            } else {
                (self.view.tracks_top(), self.view.pinned_top())
            };
            Some(TrackRow { top: self.view.track_top(i), h: self.view.pitch(i) - 0.5, seen })
        })
    }

    fn way_to(&self, l: &Layout, step: &PointAt, target: &str) -> Way {
        let via = |id: &str, title, note: &str| self.rect_of(l, id).map_or(Way::Hidden, |r| Way::Behind(r, title, note.into()));
        let about_track = target.starts_with("inspector.") || target.starts_with("devices.");
        if about_track && let Some(t) = step.track.filter(|t| self.selected_track != Some(*t)).and_then(|t| self.project().track(t)) {
            return via(&format!("track:{}:header", t.id.0), "Select the track", &format!("Click {} first.", t.name));
        }
        if about_track || target == "clip.editor" {
            if self.mixer_open {
                return via("header.mixer_toggle", "Close the mixer", "What comes next is under it.");
            }
            if self.bottom_collapsed() {
                return via("panel.collapse", "Open the panel", "What comes next is in here.");
            }
        }
        if about_track && !l.devices {
            return via("panel.devices", "Open Devices", "Click Devices to see the track's devices.");
        }
        if target == "clip.editor" && !self.clip_panel_shown() {
            return via("panel.clip", "Open the clip editor", "Click Clip to see the selected clip.");
        }
        if target.starts_with("browser.") && !l.sounds {
            return via("header.sounds_toggle", "Open the browser", "Sounds and devices are in here.");
        }
        self.rect_of(l, target).map_or(Way::Hidden, Way::Here)
    }

    /// Whether Show me can bring the control into view.
    fn can_show(&self, target: &str) -> bool {
        ["track:", "inspector.", "devices.", "clip.", "browser."].iter().any(|p| target.starts_with(p))
    }

    /// Show me: opens the panel, selects the track or scrolls to it.
    fn walk_show(&mut self) {
        let Some(walk) = &self.assistant.walk else { return };
        let step = walk.steps[walk.at].clone();
        let target = walk.watched.as_ref().map_or_else(|| self.ui_target(&step.target), |w| w.target.clone());
        if target.starts_with("browser.") {
            self.tour.show_browser = true;
        } else if let Some(id) = target_track(&target) {
            self.reveal_track(id);
        } else {
            if let Some(track) = step.track {
                self.select_track(track);
            }
            self.mixer_open = false;
            if self.bottom_collapsed() {
                self.toggle_bottom_collapse();
            }
            self.set_bottom_tab(if target == "clip.editor" { BottomTab::Clip } else { BottomTab::Devices });
        }
    }

    /// What the user can change with the control, as one number; `None` for controls that are only
    /// looked at or tried out, where the step waits for Next.
    fn target_state(&self, target: &str, track: Option<TrackId>, sounds: bool) -> Option<u64> {
        let p = self.project();
        let tr = &p.transport;
        let engine = self.engine.transport();
        let loop_range = (tr.loop_enabled, tr.loop_start, tr.loop_end);
        let inspected = || track.or(self.selected_track).and_then(|id| p.track(id));
        if let Some(id) = target_track(target) {
            let t = p.track(id)?;
            return match target.rsplit(':').next()? {
                "header" => digest(self.selected_track == Some(id)),
                "mute" => digest(t.mute),
                "solo" => digest(t.solo),
                "arm" => digest(self.is_armed(t)),
                "pan" => digest(t.pan),
                "volume" => digest(t.gain),
                _ => clips_digest(std::iter::once(t)),
            };
        }
        match target {
            "header.sounds_toggle" => digest(sounds),
            "header.master_volume" => digest(p.master.gain),
            "header.assistant_toggle" => digest(self.assistant_open),
            "header.mixer_toggle" => digest(self.mixer_open),
            "header.editor_toggle" => digest((self.device_panel_shown(), self.clip_panel_shown())),
            "header.musical_typing" => digest(self.typing.active),
            "header.settings" => digest(self.settings.open),
            "transport.rewind" => digest(self.playhead_ticks() == 0),
            "transport.play" => digest(engine.playing),
            "transport.record" => digest(self.rec.recording),
            "transport.loop" => digest(tr.loop_enabled),
            "transport.automation_arm" => digest(self.auto.armed),
            "transport.bpm" | "transport.tap" => digest((tr.bpm, tr.tempo.len())),
            "transport.key" => digest(tr.key),
            "transport.time_signature" => digest(tr.time_signature),
            "transport.metronome" => digest(self.metronome_on),
            "browser.devices" | "browser.files" | "browser.library" => digest(self.files.section),
            "timeline.returns" => digest(self.settings.prefs.hide_returns),
            "timeline.master_toggle" => digest(self.settings.prefs.hide_master),
            "timeline.automation_toggle" => digest(self.auto.shown),
            "timeline.draw_mode" => digest(self.auto.draw_mode),
            "timeline.tool" => digest(self.tools.tool),
            "timeline.snap" => digest(self.snap.text()),
            "timeline.vertical_zoom" => digest(&self.view.pitches),
            "timeline.horizontal_zoom" => digest(self.view.px_per_beat),
            "timeline.add_track" => digest(p.tracks.len()),
            "timeline.ruler" if !engine.playing => digest((loop_range, self.playhead_ticks())),
            "timeline.smart_fill" => digest(self.smart.on),
            "timeline.lanes" | "clip.editor" => clips_digest(p.tracks.iter()),
            "inspector.input" => inspected().and_then(|t| digest((&t.input, &t.plugin_input))),
            "inspector.output" => inspected().and_then(|t| digest((&t.output, &t.sends))),
            "inspector.trim" => inspected().and_then(|t| digest(t.trim_db)),
            "inspector.width" => inspected().and_then(|t| digest(t.width)),
            "inspector.pan" => inspected().and_then(|t| digest(t.pan)),
            "inspector.mono" => inspected().and_then(|t| digest(t.mono)),
            "inspector.fader" => inspected().and_then(|t| digest(t.gain)),
            "devices.add_device" => inspected().and_then(|t| digest((t.devices.len(), t.instrument_plugin.is_some()))),
            _ => None,
        }
    }
}

/// The track of a `track:<id>:…` target.
fn target_track(target: &str) -> Option<TrackId> {
    target.strip_prefix("track:")?.split(':').next()?.parse().ok().map(TrackId)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dstudio_core::Command;

    fn at(target: &str) -> PointAt {
        PointAt { target: target.into(), note: "Try it.".into(), track: None }
    }

    #[test]
    fn a_step_is_done_when_its_control_has_changed_and_rests() {
        let mut w = Walk::new(vec![at("transport.bpm"), at("transport.play")], 0, false);
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        assert!(!w.watch("transport.bpm", Some(1), t0) && !w.watch("transport.bpm", Some(1), ms(5_000)), "nothing happened yet");
        // Still being dragged, then at rest.
        assert!(!w.watch("transport.bpm", Some(2), ms(5_100)) && !w.watch("transport.bpm", Some(3), ms(5_800)));
        assert!(!w.watch("transport.bpm", Some(3), ms(6_600)));
        assert!(w.watch("transport.bpm", Some(3), ms(6_700)));
        assert!(w.next());
        // Looked at again, a step waits for Next.
        w.back();
        assert!(!w.watch("transport.bpm", Some(3), ms(7_000)) && !w.watch("transport.bpm", Some(9), ms(9_000)));
        assert!(!w.watch("transport.bpm", Some(9), ms(19_000)));
        assert!(w.next() && !w.next());
        // Put back as it was is not done; a control with no state never is.
        let mut w = Walk::new(vec![at("transport.loop")], 0, false);
        assert!(!w.watch("transport.loop", Some(1), t0) && !w.watch("transport.loop", Some(2), ms(100)));
        assert!(!w.watch("transport.loop", Some(1), ms(200)) && !w.watch("transport.loop", Some(1), ms(9_000)));
    }

    #[test]
    fn a_control_out_of_sight_is_reached_through_what_opens_it() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        let track = c.project().tracks[0].id;
        c.select_track(track);
        c.view.height = 400.0;
        let title = |c: &mut Controller, sounds| {
            let l = c.layout_at(1440.0, 820.0, sounds);
            let m = c.walk_mark(&l).unwrap();
            (m.place.title.to_string(), m.ringed, m.show)
        };
        c.walk_start(vec![at("inspector.pan")], 0, false);
        c.mixer_open = true;
        assert_eq!(title(&mut c, false), ("Close the mixer".into(), true, true));
        c.mixer_open = false;
        c.set_bottom_tab(BottomTab::Clip);
        assert_eq!(title(&mut c, false).0, "Open Devices");
        c.toggle_bottom_collapse();
        assert_eq!(title(&mut c, false).0, "Open the panel");
        c.walk_action("show");
        assert_eq!(title(&mut c, false), ("Pan".into(), true, false));
        // Changing it another way than with the ringed control counts too.
        let before = c.target_state("inspector.pan", None, false);
        c.execute(Command::SetTrackPan { track, pan: 0.5 });
        assert_ne!(c.target_state("inspector.pan", None, false), before);
        // A step about another track selects it first.
        let other = c.project().tracks[1].id;
        c.walk_start(vec![PointAt { track: Some(other), ..at("inspector.fader") }], 0, false);
        assert_eq!(title(&mut c, false).0, "Select the track");
        c.walk_start(vec![at("browser.files")], 0, false);
        assert_eq!(title(&mut c, false).0, "Open the browser");
        assert_eq!(title(&mut c, true).0, "Files");
        assert!(c.walk_close() && !c.walk_close());
    }
}
