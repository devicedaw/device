//! Smart Fill (specs 021, 069): a drag along the empty lane of one track marks bars and opens the
//! Smart Fill box for them. With the mode on (the timeline header's Smart Fill pill) the bar under
//! the pointer is outlined and a click opens the box for it.
//! Create fills the range with a MIDI clip from Device's pattern library, or asks the Assistant,
//! when a part is described (`Way` says which). Record records those bars and stops at their end,
//! or goes round them with Loop on; the box then shows how it goes and a Stop button, and comes back
//! when nothing was played. The mode, the range and the box are view state; only what Create and
//! Record leave behind is an edit.

use crate::clip_editor::clipedit::{MENU_PAD, MENU_ROW};
use crate::composer::{control_value, controls_said, push_controls};
use crate::controller::Controller;
use crate::timeline::Hit;
use crate::ui_helpers::{slint_color, track_color};
use dstudio_core::library::{self, Composer, MadeSet, PartType};
use dstudio_core::range::TimeRange;
use dstudio_core::steer::{self, Control, Controls, Wish};
use dstudio_core::{ClipId, Command, MidiClip, PPQ, Ticks, TrackId, TrackKind};
use slint::VecModel;
use std::rc::Rc;

/// Type menu rows: Any, then the library's parts.
pub const TYPES: [&str; 6] = ["Any", "Chords", "Pads", "Bass", "Lead", "Arp"];

/// The box's gap to the bars it is for.
const GAP: f32 = 10.0;

/// What a Create goes by (the menu in the description field, in this order).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// A description of words Device knows is made at once; any other goes to the Assistant.
    #[default]
    Auto,
    /// The Assistant reads the description (Device does, without an API key).
    Detailed,
    /// No description: the Type, the Genre and the Controls.
    Quick,
}

impl Way {
    const ALL: [Way; 3] = [Way::Auto, Way::Detailed, Way::Quick];
}

/// The open menu of the box.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum BoxMenu {
    #[default]
    None,
    Type,
    Genre,
    Controls,
    Way,
}

impl BoxMenu {
    pub fn from_index(i: i32) -> Self {
        [Self::None, Self::Type, Self::Genre, Self::Controls, Self::Way].get(i as usize).copied().unwrap_or_default()
    }
}

#[derive(Default)]
pub struct SmartFill {
    /// The mode is on (the pill is lit).
    pub on: bool,
    /// A press on an empty lane that may mark bars: its beat and track index.
    drag: Option<(f64, usize)>,
    /// The bar a click would open the box for.
    hover: Option<TimeRange>,
    pub fill: Option<FillBox>,
    /// What the box was last set to.
    pub way: Way,
    pub looping: bool,
    /// The recording the box started, while it runs.
    pub pass: Option<LanePass>,
    pub controls: Rc<VecModel<crate::PatternControl>>,
}

/// A recording over the bars of the box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LanePass {
    pub track: TrackId,
    pub start: Ticks,
    pub end: Ticks,
    /// The same in engine frames.
    pub frames: (i64, i64),
    pub looping: bool,
    /// The time round the bars, from 1, and where playback last was.
    take: usize,
    at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FillBox {
    pub track: TrackId,
    pub start: Ticks,
    pub end: Ticks,
    /// 0 Create, 1 Record.
    pub tab: u8,
    pub text: String,
    /// Type menu row (0 Any).
    pub part: usize,
    /// Genre: index into `library::GENRES` (0 Any).
    pub genre: usize,
    pub controls: Controls,
    pub menu: BoxMenu,
    pub query: String,
    /// The last Record came back with nothing.
    pub missed: bool,
}

impl FillBox {
    /// The box as it opens for a range of a track.
    pub fn new(track: TrackId, start: Ticks, end: Ticks, tab: u8) -> Self {
        Self {
            track,
            start,
            end,
            tab,
            text: String::new(),
            part: 0,
            genre: 0,
            controls: Controls::default(),
            menu: BoxMenu::None,
            query: String::new(),
            missed: false,
        }
    }

    /// The Controls the box offers: without a Type there is nothing to say about Motion.
    fn sliders(&self) -> &'static [Control] {
        if self.part == 0 { &Control::ALL[..7] } else { &Control::ALL }
    }
}

/// The genres the Genre menu lists for `query` (without Any), as indexes into `library::GENRES`.
pub fn genres_matching(query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    (1..library::GENRES.len()).filter(|&i| q.is_empty() || library::GENRES[i].to_lowercase().contains(&q)).collect()
}

/// The part a Create from the library makes for Type row `row` (Any makes chords).
pub fn part_of(row: usize) -> PartType {
    PartType::ALL.get(row.wrapping_sub(1)).copied().unwrap_or(PartType::Chords)
}

impl Controller {
    pub fn smart_fill_toggle(&mut self) {
        self.smart.on = !self.smart.on;
        self.smart.hover = None;
        self.smart_close();
        if self.smart.on {
            self.set_tool(crate::tools::Tool::Selector);
        }
        self.ui_dirty = true;
    }

    /// The marked range is Smart Fill's: outlined, not the grey one the edit keys act on.
    pub(crate) fn smart_marks(&self) -> bool {
        self.tools.range.is_some() && (self.smart.drag.is_some() || self.smart.fill.is_some())
    }

    /// A press on the empty lane of track `track`: a drag along it marks bars for the box.
    pub(crate) fn smart_press(&mut self, x: f32, track: usize) {
        let kind = self.project().tracks.get(track).map(|t| t.kind).filter(|_| self.smart.pass.is_none());
        if matches!(kind, Some(TrackKind::Audio | TrackKind::Instrument)) {
            self.smart.drag = Some((self.view.beat_at(x).max(0.0), track));
        }
    }

    /// The move of a selection box that started with `smart_press`: while it stays on that track and
    /// touches no clip, it marks bars instead.
    pub(crate) fn smart_move(&mut self, x: f32, y: f32) {
        let Some((from, track)) = self.smart.drag else { return };
        let marks = self.marquee_active() && self.view.track_at(y) == Some(track) && self.selected_clips().is_empty();
        self.tools.range = marks.then(|| self.smart_range(from, self.view.beat_at(x).max(0.0), track)).flatten();
        self.ui_dirty = true;
    }

    /// Its release: the box opens for the bars marked, or, with the mode on, for the bar clicked.
    pub(crate) fn smart_release(&mut self, x: f32) -> bool {
        let clicked = !self.marquee_active() && self.smart.on;
        let Some((from, track)) = self.smart.drag.take() else { return false };
        if clicked || self.tools.range.is_some() {
            self.tools.range = self.smart_range(from, self.view.beat_at(x).max(0.0), track);
        }
        let Some(r) = self.tools.range.clone() else { return false };
        self.marquee_release();
        self.seek_beats(r.start as f64 / PPQ as f64);
        self.smart.hover = None;
        let t = &self.project().tracks[track];
        self.smart.fill = Some(FillBox::new(t.id, r.start, r.end, if t.kind == TrackKind::Instrument { 0 } else { 1 }));
        self.ui_dirty = true;
        true
    }

    /// A press elsewhere in the lanes puts the box away.
    pub(crate) fn smart_dismiss(&mut self) {
        self.smart.drag = None;
        if self.smart.pass.is_none() && self.smart.fill.take().is_some() {
            self.tools.range = None;
            self.ui_dirty = true;
        }
    }

    /// The pointer over the lanes with the mode on: the empty bar under it, which a click opens.
    pub(crate) fn smart_hover(&mut self, x: f32, y: f32) {
        use crate::timeline::hit_test;
        let hover = (self.smart.on && self.smart.fill.is_none() && !self.auto.shown).then(|| {
            let hit = hit_test(&self.view, self.lanes_size, self.lane_tracks(), &self.clip_vis, x, y);
            let Hit::Track(i) = hit else { return None };
            let kind = self.project().tracks.get(i)?.kind;
            let beat = self.view.beat_at(x).max(0.0);
            matches!(kind, TrackKind::Audio | TrackKind::Instrument).then(|| self.smart_range(beat, beat, i)).flatten()
        });
        let hover = hover.flatten();
        if hover != self.smart.hover {
            self.smart.hover = hover;
            self.ui_dirty = true;
        }
    }

    /// The range between two beats of a track, grown to whole bars, or to the lines of the grid that
    /// is picked. With snapping off it is what was marked.
    fn smart_range(&self, a: f64, b: f64, track: usize) -> Option<TimeRange> {
        let id = self.project().tracks.get(track)?.id;
        let (a, b) = (a.min(b), a.max(b));
        let step = match self.snap.grid {
            None => self.project().ticks_per_bar() as f64 / PPQ as f64,
            Some(_) => self.ruler_steps().line_beats,
        };
        let (a, b) = if self.snap_active() {
            // A pointer on a line is on either side of it by a rounding error.
            let first = (a / step + 1e-3).floor();
            (first * step, (b / step - 1e-3).ceil().max(first + 1.0) * step)
        } else {
            (a, b)
        };
        let ticks = |x: f64| (x * PPQ as f64).round() as Ticks;
        let r = TimeRange { start: ticks(a), end: ticks(b), tracks: vec![id] };
        (!r.is_empty()).then_some(r)
    }

    /// × or Escape: the box closes (an open menu first); the mode stays on. While it records it
    /// stays.
    pub fn smart_close(&mut self) -> bool {
        if self.smart.pass.is_some() {
            return false;
        }
        if let Some(f) = self.smart.fill.as_mut()
            && f.menu != BoxMenu::None
        {
            f.menu = BoxMenu::None;
            self.ui_dirty = true;
            return true;
        }
        let open = self.smart.fill.take().is_some();
        if open {
            self.tools.range = None;
            self.ui_dirty = true;
        }
        open
    }

    fn smart_box(&mut self) -> Option<&mut FillBox> {
        self.ui_dirty = true;
        self.smart.fill.as_mut()
    }

    pub fn smart_tab(&mut self, tab: u8) {
        let audio = self.smart.fill.as_ref().and_then(|f| self.project().track(f.track)).is_some_and(|t| t.kind == TrackKind::Audio);
        if let Some(f) = self.smart_box() {
            f.tab = if audio { 1 } else { tab.min(1) };
            f.menu = BoxMenu::None;
            f.missed = false;
        }
    }

    pub fn smart_text(&mut self, text: &str) {
        if let Some(f) = self.smart_box() {
            f.text = text.to_string();
        }
    }

    /// Opens a menu, or closes it when it is open.
    pub fn smart_menu(&mut self, which: BoxMenu) {
        if let Some(f) = self.smart_box() {
            f.menu = if f.menu == which { BoxMenu::None } else { which };
            f.query.clear();
        }
    }

    /// A row of the open menu (in the Genre menu, of the rows matching the search).
    pub fn smart_pick(&mut self, row: usize) {
        let Some(f) = self.smart_box() else { return };
        let menu = std::mem::take(&mut f.menu);
        match menu {
            BoxMenu::Type => f.part = row.min(TYPES.len() - 1),
            BoxMenu::Genre => f.genre = genres_matching(&f.query).get(row).copied().unwrap_or(f.genre),
            BoxMenu::Way => self.smart.way = Way::ALL.get(row).copied().unwrap_or_default(),
            BoxMenu::None | BoxMenu::Controls => {}
        }
    }

    /// A slider of the Controls (`composer::control_op`).
    pub fn smart_control(&mut self, i: usize, op: i32, value: f32) {
        if op == crate::composer::control_op::RELEASE {
            return;
        }
        if let Some(f) = self.smart_box()
            && let Some(&c) = f.sliders().get(i)
        {
            f.controls.set(c, control_value(op, value));
        }
    }

    pub fn smart_genre_query(&mut self, text: &str) {
        if let Some(f) = self.smart_box() {
            f.query = text.to_string();
        }
    }

    /// Record tab switches: 0 Typing, 1 Count-in, 2 Loop.
    pub fn smart_switch(&mut self, which: u8) {
        match which {
            0 => self.typing_toggle(),
            1 => {
                let bars = if self.count_in_bars() > 0 { 0 } else { 1 };
                self.set_count_in_bars(bars);
            }
            _ => self.smart.looping = !self.smart.looping,
        }
        self.ui_dirty = true;
    }

    /// Create: what is described goes to the Assistant or is read here (`Way`); the range then
    /// fills at once with a MIDI clip from the pattern library.
    pub fn smart_create(&mut self) {
        let Some(f) = self.smart.fill.clone() else { return };
        if self.project().track(f.track).is_none_or(|t| t.kind != TrackKind::Instrument) {
            return;
        }
        let text = if self.smart.way == Way::Quick { "" } else { f.text.trim() };
        let part = Some(part_of(f.part));
        let known = self.smart.way == Way::Auto && !steer::read_wish(text, part).is_empty();
        if !text.is_empty() && !known && self.provider.available() {
            self.smart_ask(&f);
            return;
        }
        let wish = self.read_wish(text, part);
        if self.smart_fill_from_library(&f, wish) {
            self.smart_close();
        }
    }

    /// One "Smart Fill" undo step adding a MIDI clip over the range: the first pattern of a new
    /// library set for the Type, the Genre and the Controls, and what the description adds, with the
    /// set kept so the Patterns tab can swap it.
    pub(crate) fn smart_fill_from_library(&mut self, f: &FillBox, wish: Wish) -> bool {
        let p = self.project();
        let part = part_of(f.part);
        let len = f.end - f.start;
        let made = MadeSet {
            genre: wish.genre.unwrap_or(f.genre as u8),
            controls: f.controls.plus(wish.controls),
            style: wish.style,
            ..MadeSet::first(Some(part), f.genre as u8)
        };
        let Some(first) = library::patterns_of(made, p.transport.key, len, p.ticks_per_bar()).into_iter().next() else {
            return false;
        };
        let id = ClipId(p.next_id);
        let mut clip = MidiClip::empty(f.start, len);
        clip.id = id;
        clip.name = part.label().to_string();
        clip.notes = first.notes;
        clip.pattern = first.pattern;
        clip.composer =
            Some(Composer { part, genre: f.genre as u8, made: vec![made], playing: Some(0), controls: f.controls, ..Default::default() });
        let cmd = Command::Batch { label: "Smart Fill".into(), commands: vec![Command::AddMidiClip { track: f.track, clip }] };
        if self.execute_over(cmd) {
            self.select_clip(Some(id));
            true
        } else {
            false
        }
    }

    /// A described part: the assistant writes it (Assist mode), told the track, range, Type, Genre
    /// and Controls.
    fn smart_ask(&mut self, f: &FillBox) {
        let Some(t) = self.project().track(f.track) else { return };
        let tpb = self.project().ticks_per_bar();
        let bar = |ticks: Ticks| ticks as f64 / tpb as f64 + 1.0;
        let kind = if f.part == 0 { "part".to_string() } else { format!("{} part", TYPES[f.part].to_lowercase()) };
        let genre = if f.genre == 0 { String::new() } else { format!(" in a {} style", library::GENRES[f.genre]) };
        let controls = controls_said(f.sliders(), &f.controls);
        let prompt = format!(
            "Smart Fill: write a {kind}{genre}{controls} on the track \"{}\" as one new MIDI clip from tick {} to tick {} (bar {:.2} to bar {:.2}), its notes inside that range: {}",
            t.name,
            f.start,
            f.end,
            bar(f.start),
            bar(f.end),
            f.text.trim()
        );
        self.assistant_open = true;
        if self.assistant_do(&prompt) {
            self.smart_close();
        }
        self.ui_dirty = true;
    }

    /// Enter on the Record tab. False when the key is not the box's.
    pub(crate) fn smart_key(&mut self, key: &str) -> bool {
        let records = self.smart.pass.is_none() && self.smart.fill.as_ref().is_some_and(|f| f.tab == 1);
        if records && key == "Enter" {
            self.smart_record();
        }
        records && key == "Enter"
    }

    /// Record: the bars, on the track of the box, round and round with Loop on.
    pub fn smart_record(&mut self) {
        if self.rec.recording {
            return;
        }
        let Some(f) = self.smart_box() else { return };
        (f.menu, f.missed) = (BoxMenu::None, false);
        let (track, start, end) = (f.track, f.start, f.end);
        self.select_track(track);
        if self.project().track(track).is_some_and(|t| !self.is_armed(t)) {
            self.toggle_arm(track);
        }
        self.seek_beats(start as f64 / PPQ as f64);
        let frames = [start, end].map(|t| self.project().ticks_to_frames(t, self.rate));
        let pass = LanePass { track, start, end, frames: frames.into(), looping: self.smart.looping, take: 1, at: i64::MIN };
        self.smart.pass = Some(pass);
        self.sync_loop_and_click();
        self.start_recording();
        if !self.rec.recording {
            self.smart_pass_end();
        }
    }

    /// Stop on the box: what was recorded is kept.
    pub fn smart_stop(&mut self) {
        if self.smart.pass.is_some() {
            self.stop_recording();
            if let Err(e) = self.pause_playback() {
                self.set_status(format!("Transport: {e}"), 4);
            }
            self.ui_dirty = true;
        }
    }

    /// Every UI tick: the end of the bars ends the recording, or starts the next take.
    pub(crate) fn smart_pass_tick(&mut self) {
        let at = self.audible_frames();
        let Some(l) = &mut self.smart.pass else { return };
        if l.looping {
            if at < l.at {
                l.take += 1;
                self.ui_dirty = true;
            }
            l.at = at;
        } else if at >= l.frames.1 {
            let end = l.end;
            self.smart_stop();
            self.seek_beats(end as f64 / PPQ as f64);
        }
    }

    /// The recording stopped: the loop is the project's again.
    pub(crate) fn smart_pass_end(&mut self) -> Option<LanePass> {
        let pass = self.smart.pass.take()?;
        self.sync_loop_and_click();
        self.ui_dirty = true;
        Some(pass)
    }

    /// Nothing came of it: the box is back, and says so.
    pub(crate) fn smart_missed(&mut self, pass: Option<LanePass>) {
        if let Some(f) = self.smart_box().filter(|_| pass.is_some()) {
            f.missed = true;
        }
    }

    /// What a recording of the box left in the project is selected, and the box closes.
    pub(crate) fn smart_landed(&mut self, pass: Option<LanePass>) {
        let Some(l) = pass else { return };
        let Some(t) = self.project().track(l.track) else { return };
        let midi = t.midi_clips.iter().map(|c| (c.id, c.start, c.end()));
        let audio = t.clips.iter().map(|c| (c.id, c.start, c.start + self.project().clip_length_ticks(c)));
        let made = midi.chain(audio).filter(|&(_, from, to)| from < l.end && to > l.start).map(|(id, ..)| id).max_by_key(|id| id.0);
        self.smart_close();
        self.select_clip(made);
    }

    pub(crate) fn push_smart_fill(&self, s: &crate::Studio) {
        use slint::{Model, ModelRc, SharedString, VecModel};
        s.set_smart_on(self.smart.on);
        let marked = if self.smart_marks() { &self.tools.range } else { &self.smart.hover };
        let place = |r: &TimeRange| {
            let i = self.project().track_index(*r.tracks.first()?)?;
            let (x0, x1) = (self.view.x_of(r.start as f64 / PPQ as f64), self.view.x_of(r.end as f64 / PPQ as f64));
            Some((x0, x1 - x0, self.view.track_top(i), self.view.pitch(i) - 0.5))
        };
        let place = marked.as_ref().and_then(place);
        s.set_smart_mark(if place.is_none() {
            0
        } else if self.smart_marks() {
            1
        } else {
            2
        });
        if let Some((x, w, y, h)) = place {
            s.set_smart_mark_x(x);
            s.set_smart_mark_w(w);
            s.set_smart_mark_y(y);
            s.set_smart_mark_h(h);
        }
        let Some(f) = &self.smart.fill else {
            s.set_smart_open(false);
            return;
        };
        let Some(t) = self.project().track(f.track) else {
            s.set_smart_open(false);
            return;
        };
        let i = self.project().track_index(f.track).unwrap_or(0);
        let x0 = self.view.x_of(f.start as f64 / PPQ as f64);
        let x1 = self.view.x_of(f.end as f64 / PPQ as f64);
        s.set_smart_open(true);
        let audio = t.kind == TrackKind::Audio;
        let rec = match &self.smart.pass {
            None => 0,
            Some(_) if self.counting_in() => 1,
            Some(_) => 2,
        };
        let height = match (rec, f.tab) {
            (1.., _) => 58.0,
            (_, 0) => 79.0,
            _ => 61.0 + if audio { 27.0 } else { 0.0 } + if f.missed { 20.0 } else { 0.0 },
        };
        // Under the bars, or over them when the lanes end before it.
        let (top, bottom) = (self.view.track_top(i), self.view.track_top(i) + self.view.pitch(i));
        s.set_smart_x((x0 + x1) / 2.0);
        s.set_smart_y(if bottom + GAP + height <= self.lanes_size.1 { bottom + GAP } else { top - GAP - height });
        s.set_smart_h(height);
        s.set_smart_rec(rec);
        s.set_smart_take(self.smart.pass.map_or(0, |l| l.take as i32));
        s.set_smart_missed(f.missed);
        s.set_smart_way(self.smart.way as i32);
        self.push_words_hint(s);
        s.set_smart_track(SharedString::from(t.name.as_str()));
        s.set_smart_color(slint_color(track_color(t.color)));
        s.set_smart_audio(audio);
        s.set_smart_tab(f.tab as i32);
        s.set_smart_text(SharedString::from(f.text.as_str()));
        s.set_smart_type(SharedString::from(TYPES[f.part]));
        s.set_smart_genre(SharedString::from(if f.genre == 0 { "Genre" } else { library::GENRES[f.genre] }));
        s.set_smart_menu(f.menu as i32);
        let rows: Vec<crate::ChoiceItem> = match f.menu {
            BoxMenu::Type => TYPES.iter().enumerate().map(|(i, l)| (l.to_string(), i == f.part)).collect::<Vec<_>>(),
            BoxMenu::Genre => genres_matching(&f.query).into_iter().map(|g| (library::GENRES[g].to_string(), g == f.genre)).collect(),
            _ => Vec::new(),
        }
        .into_iter()
        .enumerate()
        .map(|(i, (label, checked))| crate::ChoiceItem {
            label: label.into(),
            checked,
            hint: false,
            y: MENU_PAD + i as f32 * MENU_ROW,
            h: MENU_ROW,
            ..Default::default()
        })
        .collect();
        s.set_smart_menu_h(MENU_PAD * 2.0 + rows.len() as f32 * MENU_ROW);
        // A new model rebuilds the menu's rows, and a row rebuilt while it is pressed loses its click.
        if !s.get_smart_items().iter().eq(rows.iter().cloned()) {
            s.set_smart_items(ModelRc::new(VecModel::from(rows)));
        }
        let sliders: Vec<_> = f.sliders().iter().map(|&c| (c, f.controls.get(c))).collect();
        push_controls(&self.smart.controls, &sliders);
        s.set_smart_typing(self.typing.active);
        s.set_smart_count_in(self.count_in_bars() > 0);
        s.set_smart_loop(self.smart.looping);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_along_an_empty_lane_opens_the_box_for_whole_bars() {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        c.lanes_size = (1200.0, 600.0);
        c.rebuild_vis();
        let bar = c.project().ticks_per_bar();
        let y = [0, 1].map(|i| c.view.track_top(i) + 30.0);
        let drag = |c: &mut Controller, (b0, y0): (f64, f32), (b1, y1): (f64, f32)| {
            let (x0, x1) = (c.view.x_of(b0), c.view.x_of(b1));
            c.pointer_mods(0, x0, y0, false, false);
            c.pointer_mods(1, x1, y1, false, false);
            c.pointer_mods(2, x1, y1, false, false);
        };
        drag(&mut c, (5.0, y[1]), (13.0, y[1]));
        let f = c.smart.fill.clone().expect("the box, with the mode off");
        assert_eq!((f.start, f.end, f.tab), (bar, 4 * bar, 0));
        assert_eq!((c.range_vis(), c.playhead_ticks()), (None, bar), "outlined, not a range for the edit keys");
        drag(&mut c, (5.0, y[0]), (13.0, y[1]));
        assert!(c.smart.fill.is_none() && c.tools.range.is_none(), "across tracks it is a selection box");
        drag(&mut c, (5.0, y[0]), (5.0, y[0]));
        assert!(c.smart.fill.is_none(), "a click opens nothing while the mode is off");
        c.smart_fill_toggle();
        drag(&mut c, (5.0, y[0]), (5.0, y[0]));
        assert_eq!(c.smart.fill.as_ref().map(|f| (f.start, f.end, f.tab)), Some((bar, 2 * bar, 1)));
    }

    #[test]
    fn any_makes_chords_and_the_other_types_their_part() {
        assert_eq!(part_of(0), PartType::Chords);
        for (row, label) in TYPES.iter().enumerate().skip(1) {
            assert_eq!(part_of(row).label(), *label);
        }
    }

    /// Bars 3 and 4 of the default project's instrument track in the box, ready to record offline.
    fn ready_to_record() -> Controller {
        let engine = std::sync::Arc::new(dstudio_engine::Engine::new(dstudio_engine::Config::default()).unwrap());
        let mut c = Controller::new(engine, dstudio_core::Project::default());
        c.rec.policy = crate::recording::InputPolicy::InjectedOnly;
        c.set_count_in_bars(0);
        let bar = c.project().ticks_per_bar();
        c.smart.fill = Some(FillBox::new(c.project().tracks[1].id, 2 * bar, 4 * bar, 1));
        c
    }

    /// Plays on for `beats`, with a UI tick every quarter of a beat.
    fn play(c: &mut Controller, beats: usize) {
        let mut out = vec![0.0; (c.rate * 15.0 / c.bpm_now()) as usize * 2];
        for _ in 0..beats * 4 {
            c.engine.render_offline(&mut out).unwrap();
            c.midi_tick();
        }
    }

    #[test]
    fn record_stops_at_the_end_of_the_bars_and_leaves_one_clip_over_them() {
        let mut c = ready_to_record();
        let bar = c.project().ticks_per_bar();
        assert!(c.smart_key("Enter"), "Enter records");
        assert!(c.rec.recording && c.smart.pass.is_some() && !c.smart_close(), "the box stays while it records");
        play(&mut c, 7);
        c.engine.midi_inject(0x90, 60, 100).unwrap();
        play(&mut c, 2);
        assert!(!c.rec.recording && !c.engine.transport().playing, "the bars are over");
        let clips = &c.project().tracks[1].midi_clips;
        let made: Vec<_> =
            clips.iter().map(|m| (m.start, m.length, m.notes.iter().map(|n| (n.pitch, n.start + n.length)).collect())).collect();
        assert_eq!(made, [(2 * bar, 2 * bar, vec![(60, 2 * bar)])], "the held note ends with them");
        assert_eq!((c.selected_clip, c.smart.fill.is_none()), (Some(clips[0].id), true));
    }

    #[test]
    fn loop_goes_round_the_bars_without_touching_the_projects_loop() {
        let mut c = ready_to_record();
        let before = c.project().transport.clone();
        c.smart_switch(2);
        c.smart_record();
        play(&mut c, 9);
        assert_eq!((c.rec.recording, c.smart.pass.map(|l| l.take)), (true, Some(2)));
        assert_eq!(c.loop_now(), (true, 2 * c.project().ticks_per_bar(), 4 * c.project().ticks_per_bar()));
        c.smart_stop();
        assert_eq!((&c.project().transport, c.loop_now().0), (&before, before.loop_enabled));
        assert!(c.smart.fill.as_ref().is_some_and(|f| f.missed), "nothing was played: the box is back");
        assert!(!c.doc.can_undo() || c.doc.undo_label() == Some("Arm Track"), "{:?}", c.doc.undo_label());
    }

    #[test]
    fn auto_makes_what_it_understands_and_quick_ignores_the_words() {
        let mut c = ready_to_record();
        let made = |c: &Controller| c.project().tracks[1].midi_clips.last().and_then(|m| m.composer.clone()).unwrap().made[0];
        let fill = c.smart.fill.as_mut().unwrap();
        (fill.tab, fill.text, fill.part) = (0, "sparse techno".into(), 2);
        fill.controls.set(Control::Octave, 50);
        let again = c.smart.fill.clone();
        c.smart_create();
        let m = made(&c);
        assert_eq!((m.part, library::GENRES[m.genre as usize]), (Some(PartType::Pads), "Techno"));
        assert!(m.controls.get(Control::Octave) == 50 && m.controls.get(Control::Density) < 0);
        (c.smart.fill, c.smart.way) = (again, Way::Quick);
        c.smart_create();
        assert_eq!((made(&c).genre, made(&c).controls.get(Control::Density)), (0, 0));
    }

    #[test]
    fn genre_search_filters_and_never_lists_any() {
        assert_eq!(genres_matching("").len(), library::GENRES.len() - 1);
        assert!(genres_matching("").iter().all(|&g| g != 0));
        assert_eq!(genres_matching("house").iter().map(|&g| library::GENRES[g]).collect::<Vec<_>>(), ["House"]);
    }

    #[test]
    fn a_library_fill_stays_inside_its_range_for_every_type() {
        // Two bars at 4/4 for each part: every note starts and ends inside the clip.
        for part in PartType::ALL {
            let len = 8 * PPQ;
            let first = library::create_set(part, 0, None, 0, len, 4 * PPQ).into_iter().next().expect("a pattern");
            assert!(!first.notes.is_empty(), "{part:?} has notes");
            assert!(first.notes.iter().all(|n| n.start >= 0 && n.start + n.length <= len), "{part:?} inside its clip");
        }
    }
}
