//! Smart Fill (specs 021, 069): a drag along the empty lane of one track marks bars and opens the
//! Smart Fill box for them. With the mode on (the timeline header's Smart Fill pill) the bar under
//! the pointer is outlined and a click opens the box for it.
//! Create fills the range with a MIDI clip from Device's pattern library (or asks the assistant,
//! when a part is described); Record records into the range with the typing, count-in and loop
//! switches. The mode, the range and the box are view state; only Create and Record edit.

use crate::controller::Controller;
use crate::timeline::Hit;
use dstudio_core::library::{self, Composer, MadeSet, PartType};
use dstudio_core::range::TimeRange;
use dstudio_core::{ClipId, Command, MidiClip, PPQ, Ticks, TrackId, TrackKind};

/// Type menu rows: Any, then the library's parts.
pub const TYPES: [&str; 5] = ["Any", "Chords", "Bass", "Lead", "Arp"];

#[derive(Debug, Default)]
pub struct SmartFill {
    /// The mode is on (the pill is lit).
    pub on: bool,
    /// A press on an empty lane that may mark bars: its beat and track index.
    drag: Option<(f64, usize)>,
    /// The bar a click would open the box for.
    hover: Option<TimeRange>,
    pub fill: Option<FillBox>,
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
    /// 0 no menu, 1 Type, 2 Genre.
    pub menu: u8,
    pub query: String,
    pub looping: bool,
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
        let kind = self.project().tracks.get(track).map(|t| t.kind);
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
        self.smart.fill = Some(FillBox {
            track: t.id,
            start: r.start,
            end: r.end,
            tab: if t.kind == TrackKind::Instrument { 0 } else { 1 },
            text: String::new(),
            part: 0,
            genre: 0,
            menu: 0,
            query: String::new(),
            looping: false,
        });
        self.ui_dirty = true;
        true
    }

    /// A press elsewhere in the lanes puts the box away.
    pub(crate) fn smart_dismiss(&mut self) {
        self.smart.drag = None;
        if self.smart.fill.take().is_some() {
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

    /// × or Escape: the box closes (an open menu first); the mode stays on.
    pub fn smart_close(&mut self) -> bool {
        if let Some(f) = self.smart.fill.as_mut()
            && f.menu != 0
        {
            f.menu = 0;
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
            f.menu = 0;
        }
    }

    pub fn smart_text(&mut self, text: &str) {
        if let Some(f) = self.smart_box() {
            f.text = text.to_string();
        }
    }

    /// Type (1) or Genre (2) menu: open it, or close it when it is open.
    pub fn smart_menu(&mut self, which: u8) {
        if let Some(f) = self.smart_box() {
            f.menu = if f.menu == which { 0 } else { which };
            f.query.clear();
        }
    }

    pub fn smart_pick_type(&mut self, row: usize) {
        if let Some(f) = self.smart_box() {
            f.part = row.min(TYPES.len() - 1);
            f.menu = 0;
        }
    }

    /// A Genre menu row (of the rows matching the search).
    pub fn smart_pick_genre(&mut self, row: usize) {
        if let Some(f) = self.smart_box() {
            if let Some(&g) = genres_matching(&f.query).get(row) {
                f.genre = g;
            }
            f.menu = 0;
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
            _ => {
                if let Some(f) = self.smart_box() {
                    f.looping = !f.looping;
                }
            }
        }
        self.ui_dirty = true;
    }

    /// Create: a described part goes to the assistant; otherwise the range fills at once with a
    /// MIDI clip from the pattern library.
    pub fn smart_create(&mut self) {
        let Some(f) = self.smart.fill.clone() else { return };
        if self.project().track(f.track).is_none_or(|t| t.kind != TrackKind::Instrument) {
            return;
        }
        if !f.text.trim().is_empty() {
            self.smart_ask(&f);
            return;
        }
        if self.smart_fill_from_library(&f) {
            self.smart_close();
        }
    }

    /// One "Smart Fill" undo step adding a MIDI clip over the range: the first pattern of a new
    /// library set for the Type and Genre, with the set kept so the Patterns tab can swap it.
    pub(crate) fn smart_fill_from_library(&mut self, f: &FillBox) -> bool {
        let p = self.project();
        let part = part_of(f.part);
        let len = f.end - f.start;
        let set = 0;
        let Some(first) = library::create_set(part, f.genre, p.transport.key, set, len, p.ticks_per_bar()).into_iter().next() else {
            return false;
        };
        let id = ClipId(p.next_id);
        let mut clip = MidiClip::empty(f.start, len);
        clip.id = id;
        clip.name = part.label().to_string();
        clip.notes = first.notes;
        clip.pattern = first.pattern;
        clip.composer = Some(Composer {
            part,
            genre: f.genre as u8,
            made: vec![MadeSet { set, ..MadeSet::first(Some(part), f.genre as u8) }],
            playing: Some(0),
            ..Default::default()
        });
        let cmd = Command::Batch { label: "Smart Fill".into(), commands: vec![Command::AddMidiClip { track: f.track, clip }] };
        if self.execute(cmd) {
            self.select_clip(Some(id));
            true
        } else {
            false
        }
    }

    /// A described part: the assistant writes it (Assist mode), told the track, range, Type and Genre.
    fn smart_ask(&mut self, f: &FillBox) {
        let Some(t) = self.project().track(f.track) else { return };
        let tpb = self.project().ticks_per_bar();
        let bar = |ticks: Ticks| ticks as f64 / tpb as f64 + 1.0;
        let kind = if f.part == 0 { "part".to_string() } else { format!("{} part", TYPES[f.part].to_lowercase()) };
        let genre = if f.genre == 0 { String::new() } else { format!(" in a {} style", library::GENRES[f.genre]) };
        let prompt = format!(
            "Smart Fill: write a {kind}{genre} on the track \"{}\" as one new MIDI clip from tick {} to tick {} (bar {:.2} to bar {:.2}), its notes inside that range: {}",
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

    /// Record: the track armed, the playhead at the range (looped with Loop on), recording on.
    pub fn smart_record(&mut self) {
        let Some(f) = self.smart.fill.clone() else { return };
        if self.project().track(f.track).is_some_and(|t| !t.arm) {
            self.toggle_arm(f.track);
        }
        if f.looping {
            self.execute(Command::SetLoop { enabled: true, start: f.start, end: f.end });
        }
        self.select_track(f.track);
        self.seek_beats(f.start as f64 / PPQ as f64);
        self.smart_close();
        if !self.rec.recording {
            self.start_recording();
        }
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
        s.set_smart_x((x0 + x1) / 2.0);
        s.set_smart_y(self.view.track_top(i) + self.view.pitch(i));
        s.set_smart_track(SharedString::from(t.name.as_str()));
        s.set_smart_audio(t.kind == TrackKind::Audio);
        s.set_smart_tab(f.tab as i32);
        s.set_smart_text(SharedString::from(f.text.as_str()));
        s.set_smart_type(SharedString::from(TYPES[f.part]));
        s.set_smart_genre(SharedString::from(if f.genre == 0 { "Genre" } else { library::GENRES[f.genre] }));
        s.set_smart_menu(f.menu as i32);
        let rows: Vec<crate::ChoiceItem> = match f.menu {
            1 => TYPES.iter().enumerate().map(|(i, l)| (l.to_string(), i == f.part)).collect::<Vec<_>>(),
            2 => genres_matching(&f.query).into_iter().map(|g| (library::GENRES[g].to_string(), g == f.genre)).collect(),
            _ => Vec::new(),
        }
        .into_iter()
        .enumerate()
        .map(|(i, (label, checked))| crate::ChoiceItem {
            label: label.into(),
            checked,
            hint: false,
            y: crate::clip_editor::clipedit::MENU_PAD + i as f32 * crate::clip_editor::clipedit::MENU_ROW,
            h: crate::clip_editor::clipedit::MENU_ROW,
            ..Default::default()
        })
        .collect();
        s.set_smart_menu_h(crate::clip_editor::clipedit::MENU_PAD * 2.0 + rows.len() as f32 * crate::clip_editor::clipedit::MENU_ROW);
        // A new model rebuilds the menu's rows, and a row rebuilt while it is pressed loses its click.
        if !s.get_smart_items().iter().eq(rows.iter().cloned()) {
            s.set_smart_items(ModelRc::new(VecModel::from(rows)));
        }
        s.set_smart_typing(self.typing.active);
        s.set_smart_count_in(self.count_in_bars() > 0);
        s.set_smart_loop(f.looping);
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
        assert_eq!(part_of(2), PartType::Bass);
        assert_eq!(part_of(4), PartType::Arp);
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
