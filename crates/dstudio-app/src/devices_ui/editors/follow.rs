//! Follow's card: the layout and chord choices, the chords of the four bars
//! around the playhead with the notes they become, and a keyboard that shows
//! which keys do what. Drawn and driven like the other custom views (see the
//! parent module).

use super::arp::{key_bits, key_left};
use super::*;
use dstudio_core::Ticks;
use dstudio_core::builtin::follow::{self as fo, Harmony, Play, Split};
use dstudio_core::builtin::note_name;
use dstudio_core::midi::Note;

const W: f32 = 531.0;
const X0: f32 = 8.0;
const X1: f32 = 522.5;
const ROW1: (f32, f32) = (40.0, 20.0); // top, height
const ROW2: (f32, f32) = (68.0, 20.0);
const CHORDS: (f32, f32) = (98.0, 20.0);
const STRIP: (f32, f32) = (126.0, 51.0);
const NAMES: (f32, f32) = (187.5, 16.0);
const BAR: (f32, f32) = (209.0, 3.0);
const KEY_Y: (f32, f32) = (215.0, 43.5);
const SCALES: (f32, f32) = (262.5, 16.0);
const FOOT: (f32, f32) = (284.0, 20.0);
/// Size of the card's captions and values, and how far a lit choice stands in from its row.
const TEXT: f32 = 11.0;
const INSET: f32 = 1.5;
const WHITE_KEYS: i32 = 36;
const LAST_KEY: i32 = 60; // from the first one

// Pills: left edge, width; tab ends.
const LAYOUT: (f32, f32) = (48.0, 125.5);
const LAYOUT_ENDS: [f32; 2] = [110.5, 173.5];
const START: (f32, f32) = (190.0, 88.0);
const SOURCE: (f32, f32) = (348.0, 174.5);
const SOUND: (f32, f32) = (43.5, 71.5);
const SOUND_ENDS: [f32; 2] = [79.0, 115.0];
const PATTERN: (f32, f32) = (131.5, 149.0);
const RATE: (f32, f32) = (296.5, 83.0);
const MORE: (f32, f32) = (395.5, 20.0);
const FLATTEN: (f32, f32) = (460.5, 62.0);
const PLAYS: [(f32, f32); 3] = [(8.0, 59.0), (74.5, 65.0), (147.5, 52.0)];
const HOLD: [(f32, f32); 2] = [(215.5, 51.0), (8.0, 53.0)]; // by layout
const OCTAVE: [(f32, f32); 2] = [(282.5, 161.0), (76.5, 161.0)];

// Menu codes (Controller::follow_pick).
pub(crate) const FLATTEN_NEW: i32 = 1;
pub(crate) const FLATTEN_HERE: i32 = 2;
const FROM_AUTO: i32 = 3;
const FROM_ROW: i32 = 4;
const OCTAVES: i32 = 10; // + octaves
const TRIGGER: i32 = 20; // + value
const RANGE: i32 = 30; // + index
const FROM_TRACK: i32 = 1000; // + project track index
/// Ranges the arpeggiated notes can be kept in.
const RANGES: [(i32, i32); 5] = [(0, 127), (36, 96), (36, 60), (48, 84), (60, 96)];

/// Positions of the playhead across the strip that are drawn apart.
const STRIP_STEPS: Ticks = 160;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum FollowHit {
    Layout(usize),
    Start,
    Source,
    Sound(usize),
    Pattern,
    Rate,
    More,
    Flatten,
    Play(usize),
    Hold,
    /// The octave count itself, -1 or 1 for its buttons.
    Octave(i32),
}

/// The chords of the song and what the clips' notes become under them.
#[derive(Debug)]
pub(super) struct Strip {
    chords: Vec<(Ticks, Harmony)>,
    notes: Vec<Note>,
}

fn part_name(p: Play) -> &'static str {
    match p {
        Play::Chord => "Chord",
        Play::Melody => "Melody",
        Play::Bass => "Bass",
        Play::Switch => "Mods",
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color::from_rgb_u8(m(a.red(), b.red()), m(a.green(), b.green()), m(a.blue(), b.blue()))
}

/// Chords in the track's colour, melody and bass beside it.
fn part_color(p: Play, accent: Color) -> Color {
    match p {
        Play::Chord => accent,
        Play::Melody => mix(accent, Color::from_rgb_u8(255, 255, 255), 0.28),
        Play::Bass => mix(accent, Color::from_rgb_u8(255, 190, 0), 0.6),
        Play::Switch => ink(0.38),
    }
}

/// The outline of a rounded box in dashes.
fn dashes(x: f32, y: f32, w: f32, h: f32) -> PathData {
    const DASH: f32 = 3.0;
    let mut d = PathData::default();
    let mut line = |from: (f32, f32), to: (f32, f32)| {
        let len = (to.0 - from.0).abs() + (to.1 - from.1).abs();
        let n = (len / (2.0 * DASH)).round().max(1.0);
        for i in 0..n as i32 {
            let at = |t: f32| (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
            let (a, b) = (at((i as f32 + 0.25) / n), at((i as f32 + 0.75) / n));
            d = std::mem::take(&mut d).m(a.0, a.1).l(b.0, b.1);
        }
    };
    line((x + 2.0, y), (x + w - 2.0, y));
    line((x + w, y + 2.0), (x + w, y + h - 2.0));
    line((x + w - 2.0, y + h), (x + 2.0, y + h));
    line((x, y + h - 2.0), (x, y + 2.0));
    d
}

pub(super) fn cursor(hit: FollowHit) -> i32 {
    match hit {
        FollowHit::Octave(0) => CURSOR_NS,
        _ => CURSOR_POINTER,
    }
}

impl Controller {
    fn follow_strip(&self, d: &Device) -> Option<Rc<Strip>> {
        let revision = self.doc.revision();
        if let Some((at, s)) = self.devices.panel.editors.strips.borrow().get(&d.id)
            && *at == revision
        {
            return Some(s.clone());
        }
        let p = self.project();
        let (track, _) = p.find_device(d.id)?;
        let chords = fo::harmonies(p, track, d);
        let notes = fo::play(d, &chords, &fo::clip_notes(track));
        let s = Rc::new(Strip { chords, notes });
        self.devices.panel.editors.strips.borrow_mut().insert(d.id, (revision, s.clone()));
        Some(s)
    }

    /// First tick and length of the four bars the playhead is in.
    fn follow_window(&self) -> (Ticks, Ticks) {
        let four = 4 * self.project().ticks_per_bar().max(1);
        (self.playhead_ticks().max(0) / four * four, four)
    }

    /// The poll timer: the strip is drawn again when the playhead moved in it.
    pub(crate) fn follow_tick(&mut self) {
        let shown =
            self.selected_track.and_then(|t| self.project().track(t)).is_some_and(|t| t.devices.iter().any(|d| d.plugin.id == fo::ID));
        if !shown {
            return;
        }
        let at = self.playhead_ticks() * STRIP_STEPS / self.follow_window().1;
        if at != self.devices.panel.editors.strip_at {
            self.devices.panel.editors.strip_at = at;
            self.ui_dirty = true;
        }
    }

    /// What the keys play, the octave and Hold: as switch keys left them, else as set.
    fn follow_state(&self, d: &Device) -> (Split, i32, bool) {
        let mut split = Split::of(d);
        let v = |i: usize| fo::FOLLOW.value(d, &fo::FOLLOW.params[i]).round() as i32;
        let (mut octave, mut hold) = (v(fo::OCTAVE), v(fo::HOLD) > 0);
        // What the engine plays, unless it hasn't yet seen what was picked last.
        let seen = |r: &&Vec<f32>| r.len() >= 10 && d.enabled && r[9].round() as i32 == v(fo::TOUCH);
        if let Some(r) = self.devices.panel.canvas.readouts.get(&d.id).filter(seen) {
            split.play = [Play::Chord, Play::Melody, Play::Bass][(r[0].round().max(0.0) as usize).min(2)];
            octave = r[1].round() as i32;
            hold = r[2] >= 0.5;
        }
        (split, octave, hold)
    }

    pub(super) fn follow_card(&self, d: &Device, def: &'static DeviceDef, card: &mut DeviceCard) {
        let mut c = Canvas::default();
        self.follow_draw(d, def, card.accent, &mut c);
        let cursor = if let (Hit::Follow(h), _) = self.hover_of(d.id) { cursor(h) } else { 0 };
        card.canvas = c.into_canvas(W, cursor);
    }

    fn follow_draw(&self, d: &Device, def: &'static DeviceDef, accent: Color, c: &mut Canvas) {
        let hot = |h: FollowHit| self.hover_of(d.id).0 == Hit::Follow(h);
        let v = self.values(d, def);
        let int = |i: usize| v[i].round().max(0.0) as usize;
        let on_color = |c: Color| {
            if crate::devices_ui::modulation::is_light(c) { rgba(0x14, 0x15, 0x18, 1.0) } else { rgba(255, 255, 255, 1.0) }
        };
        let (split, octave, hold) = self.follow_state(d);
        let layout = usize::from(split.zones);
        let arp = int(fo::ARP) == 1;

        let label = |c: &mut Canvas, row: (f32, f32), t: &str| c.text(X0, row.0, 38.0, row.1, t, ink(0.45), TEXT, 500, 0);
        let menu = |c: &mut Canvas, x: (f32, f32), row: (f32, f32), name: &str, value: String, at: f32, dim: f32, hit: FollowHit| {
            c.pill(x.0, row.0, x.1, row.1, dim == 1.0 && hot(hit));
            c.text(x.0 + 9.0, row.0, at, row.1, name, ink(0.45 * dim), TEXT, 500, 0);
            c.text(x.0 + at, row.0, x.1 - at - 18.0, row.1, value, ink(0.95 * dim), TEXT, 600, 0);
            c.chevron(x.0 + x.1 - 11.0, row.0 + row.1 / 2.0, true, ink(0.6 * dim));
        };
        let tabs =
            |c: &mut Canvas, x: (f32, f32), row: (f32, f32), ends: [f32; 2], names: [&str; 2], cur: usize, hit: fn(usize) -> FollowHit| {
                c.pill(x.0, row.0, x.1, row.1, false);
                for i in 0..2 {
                    let left = if i == 0 { x.0 } else { ends[0] };
                    if i == cur {
                        let (w, h) = (ends[i] - left - 2.0 * INSET, row.1 - 2.0 * INSET);
                        c.fill(PathData::default().rrect(left + INSET, row.0 + INSET, w, h, h / 2.0), accent);
                    }
                    let col = if i == cur { on_color(accent) } else { ink(if hot(hit(i)) { 0.95 } else { 0.7 }) };
                    c.text(left, row.0, ends[i] - left, row.1, names[i], col, TEXT, 600, 1);
                }
            };

        label(c, ROW1, "Layout");
        tabs(c, LAYOUT, ROW1, LAYOUT_ENDS, ["Keyswitch", "Zones"], layout, FollowHit::Layout);
        menu(c, START, ROW1, "Starts at", note_name(split.first), 53.0, 1.0, FollowHit::Start);
        let source = match d.sidechain.and_then(|t| self.project().track(t)) {
            Some(t) => t.name.clone(),
            None => def.params[fo::SOURCE].choices[int(fo::SOURCE).min(1)].to_string(),
        };
        menu(c, SOURCE, ROW1, "Follow", source, 43.0, 1.0, FollowHit::Source);
        label(c, ROW2, "Chord");
        tabs(c, SOUND, ROW2, SOUND_ENDS, ["Hold", "Arp"], usize::from(arp), FollowHit::Sound);
        let dim = if arp { 1.0 } else { 0.4 };
        menu(c, PATTERN, ROW2, "Pattern", def.params[fo::PATTERN].format(v[fo::PATTERN]), 47.5, dim, FollowHit::Pattern);
        menu(c, RATE, ROW2, "Rate", def.params[fo::RATE].format(v[fo::RATE]), 35.0, dim, FollowHit::Rate);
        c.pill(MORE.0, ROW2.0, MORE.1, ROW2.1, arp && hot(FollowHit::More));
        let (mx, my) = (MORE.0 + MORE.1 / 2.0, ROW2.0 + ROW2.1 / 2.0);
        c.fill([-4.0, 0.0, 4.0].iter().fold(PathData::default(), |p, x| p.circle(mx + x, my, 1.1)), ink(0.7 * dim));
        c.pill(FLATTEN.0, ROW2.0, FLATTEN.1, ROW2.1, hot(FollowHit::Flatten));
        c.text(FLATTEN.0 + 8.0, ROW2.0, 40.0, ROW2.1, "Flatten", ink(0.9), TEXT, 600, 0);
        c.chevron(FLATTEN.0 + FLATTEN.1 - 12.5, my, true, ink(0.6));

        let harmony = self.follow_bars(d, accent, c);
        self.follow_keys(d, split, harmony, accent, c);

        // Footer: what the switch keys do, for the mouse.
        let key = |k: i32| note_name(split.first + k);
        let pill = |c: &mut Canvas, x: (f32, f32), name: &str, k: i32, on: Option<Color>, hit: FollowHit| {
            match on {
                Some(col) => c.fill(PathData::default().rrect(x.0, FOOT.0, x.1, FOOT.1, FOOT.1 / 2.0), col),
                None => c.pill(x.0, FOOT.0, x.1, FOOT.1, hot(hit)),
            }
            let col = on.map_or(ink(0.9), on_color);
            c.text(x.0 + 8.0, FOOT.0, x.1 - 24.0, FOOT.1, name, col, TEXT, 600, 0);
            c.text(x.0 + x.1 - 28.0, FOOT.0, 20.0, FOOT.1, key(k), alpha(col, if on.is_some() { 0.7 } else { 0.45 }), TEXT, 500, 2);
        };
        if !split.zones {
            for (i, (x, play)) in PLAYS.into_iter().zip([Play::Chord, Play::Melody, Play::Bass]).enumerate() {
                let on = (split.play == play).then(|| part_color(play, accent));
                pill(c, x, part_name(play), 2 * i as i32, on, FollowHit::Play(i));
            }
        }
        pill(c, HOLD[layout], "Hold", 5, hold.then_some(accent), FollowHit::Hold);
        let o = OCTAVE[layout];
        c.pill(o.0, FOOT.0, o.1, FOOT.1, hot(FollowHit::Octave(0)));
        c.text(o.0 + 8.0, FOOT.0, 40.0, FOOT.1, "Octave", ink(0.45), TEXT, 500, 0);
        for (x, sign, k) in [(59.0, "\u{2212}", 7), (130.0, "+", 9)] {
            let by = if k == 7 { -1 } else { 1 };
            c.text(o.0 + x - 5.0, FOOT.0, 10.0, FOOT.1, sign, ink(if hot(FollowHit::Octave(by)) { 1.0 } else { 0.8 }), 12.0, 600, 1);
            c.text(o.0 + x + 7.0, FOOT.0, 20.0, FOOT.1, key(k), ink(0.45), TEXT, 500, 0);
        }
        let text = if octave > 0 { format!("+{octave}") } else { octave.to_string().replace('-', "\u{2212}") };
        c.text(o.0 + 93.0, FOOT.0, 20.0, FOOT.1, text, ink(0.95), TEXT, 600, 1);
    }

    /// The chords of four bars over what the clips play there. Returns the chord at the playhead.
    fn follow_bars(&self, d: &Device, accent: Color, c: &mut Canvas) -> Harmony {
        let (from, len) = self.follow_window();
        let now = self.playhead_ticks();
        c.fill(PathData::default().rrect(X0, STRIP.0, X1 - X0, STRIP.1, 3.0), rgba(0x24, 0x25, 0x2a, 1.0));
        let x_of = |t: Ticks| X0 + (t - from) as f32 / len as f32 * (X1 - X0);
        let mut grid = [PathData::default(), PathData::default()];
        for i in 1..16 {
            let x = X0 + i as f32 / 16.0 * (X1 - X0);
            let g = &mut grid[usize::from(i % 4 == 0)];
            *g = std::mem::take(g).m(x, STRIP.0).l(x, STRIP.0 + STRIP.1);
        }
        let [beats, bars] = grid;
        c.stroke(beats, ink(0.05), 1.0);
        c.stroke(bars, ink(0.12), 1.0);
        let Some(strip) = self.follow_strip(d) else { return Harmony::home(self.project().transport.key) };
        let w = (X1 - X0 + 3.0) / 4.0;
        for i in 0..4 {
            let start = from + len / 4 * i;
            let here = now >= start && now < start + len / 4;
            let x = X0 + i as f32 * w;
            c.stroke(dashes(x, CHORDS.0, w - 3.0, CHORDS.1), if here { accent } else { ink(0.25) }, 1.0);
            let name = fo::harmony_at(&strip.chords, if here { now } else { start }).name();
            let col = if here { crate::devices_ui::modulation::accent_text(accent) } else { ink(0.5) };
            c.text(x + 3.0, CHORDS.0, w - 9.0, CHORDS.1, name, col, TEXT, 500, 1);
        }
        let seen: Vec<&Note> = strip.notes.iter().filter(|n| n.start < from + len && n.start + n.length > from).collect();
        let (lo, hi) = seen.iter().fold((127, 0), |(lo, hi), n| (n.pitch.min(lo), n.pitch.max(hi)));
        // At least two octaves, so a few notes don't fill the strip.
        let span = ((hi as f32 - lo as f32) + 3.0).max(24.0);
        let mid = (hi as f32 + lo as f32) / 2.0;
        let row = STRIP.1 / span;
        let notes = seen.iter().fold(PathData::default(), |p, n| {
            let (a, b) = (x_of(n.start.max(from)), x_of((n.start + n.length).min(from + len)));
            let y = STRIP.0 + STRIP.1 / 2.0 - (n.pitch as f32 - mid) * row;
            let h = (row * 0.8).clamp(1.4, 4.0);
            p.rrect(a, y - h / 2.0, (b - a - 0.5).max(1.5), h, 0.6)
        });
        c.fill(notes, accent);
        let x = x_of(now.clamp(from, from + len));
        c.stroke(PathData::default().m(x, STRIP.0).l(x, STRIP.0 + STRIP.1), ink(0.9), 1.0);
        *fo::harmony_at(&strip.chords, now)
    }

    fn follow_keys(&self, d: &Device, split: Split, harmony: Harmony, accent: Color, c: &mut Canvas) {
        let w = (X1 - X0) / WHITE_KEYS as f32;
        // The parts from left to right, each with its first and last key.
        let parts: &[(Play, i32, i32)] = if split.zones {
            &[(Play::Switch, 0, 11), (Play::Bass, 12, 23), (Play::Chord, 24, 35), (Play::Melody, 36, LAST_KEY)]
        } else {
            &[(Play::Switch, 0, 11), (split.play, 12, LAST_KEY)]
        };
        for &(play, a, b) in parts {
            let (x0, x1) = (X0 + key_left(a).0 * w, X0 + (key_left(b).0 + 1.0) * w - 0.8);
            c.fill(PathData::default().rrect(x0, BAR.0, x1 - x0, BAR.1, 1.5), alpha(part_color(play, accent), 0.45));
            let name = if play == Play::Switch && !split.zones { "Keyswitch" } else { part_name(play) };
            c.text(x0, NAMES.0, x1 - x0, NAMES.1, name, ink(0.7), TEXT, 500, 1);
            if play != Play::Switch {
                c.text(x0, SCALES.0, x1 - x0, SCALES.1, harmony.name(), ink(0.45), TEXT, 500, 1);
            }
        }
        let down = self.devices.panel.canvas.readouts.get(&d.id).filter(|r| r.len() >= 9).map_or(0, |r| key_bits(&r[3..9]));
        let (_, _, hold) = self.follow_state(d);
        // White and black, each: plain, without a use, down.
        let mut keys: [[PathData; 3]; 2] = Default::default();
        let (mut dots, mut marks, mut marked) = (PathData::default(), PathData::default(), PathData::default());
        for k in 0..=LAST_KEY {
            let (left, black) = key_left(k);
            let x = X0 + left * w;
            let (kw, kh) = if black { (0.62 * w, 0.58 * KEY_Y.1) } else { (w - 0.8, KEY_Y.1) };
            let use_of = |k: i32| match k {
                0 => Some(split.play == Play::Chord),
                2 => Some(split.play == Play::Melody),
                4 => Some(split.play == Play::Bass),
                _ => None,
            };
            let switch = match k {
                5 => Some(hold),
                7 | 9 => Some(false),
                _ if k < 12 && !split.zones => use_of(k),
                _ => None,
            };
            let is_down = u32::try_from(split.first + k).is_ok_and(|p| p < 128 && down >> p & 1 != 0);
            let kind = if is_down { 2 } else { usize::from(k < 12 && switch.is_none() && !black) };
            let slot = &mut keys[usize::from(black)][kind];
            *slot = std::mem::take(slot).rrect(x, KEY_Y.0, kw, kh, 1.0);
            if let Some(on) = switch {
                let m = if on { &mut marked } else { &mut marks };
                *m = std::mem::take(m).rrect(x + 1.5, KEY_Y.0 + 3.0, kw - 3.0, 2.0, 1.0);
            } else if k >= 12 && !black && harmony.contains(split.first + k) {
                dots = dots.circle(x + kw / 2.0, KEY_Y.0 + kh - 7.0, 1.7);
            }
        }
        let [[white, unused, white_down], [black, _, black_down]] = keys;
        // The tint and the see-through black keep the keys white and black in the light theme too.
        c.fill(white, rgba(0xd7, 0xdc, 0xe8, 1.0));
        c.fill(unused, rgba(0x8c, 0x8d, 0x92, 1.0));
        c.fill(white_down, accent);
        c.fill(dots, rgba(0x8c, 0x8d, 0x92, 1.0));
        c.fill(marks, rgba(0x8c, 0x8d, 0x92, 1.0));
        c.fill(marked, accent);
        c.fill(black, rgba(0, 0, 0, 0.89));
        c.fill(black_down, accent);
    }

    pub(super) fn follow_hit(&self, d: &Device, def: &DeviceDef, p: (f32, f32)) -> Hit {
        let arp = self.fv(d, def, fo::ARP) >= 0.5;
        let (split, ..) = self.follow_state(d);
        let layout = usize::from(split.zones);
        let on = |x: (f32, f32), row: (f32, f32)| in_rect(p, x.0, row.0, x.1, row.1);
        let o = OCTAVE[layout];
        let mut spots = vec![
            (LAYOUT, ROW1, FollowHit::Layout(usize::from(p.0 > LAYOUT_ENDS[0]))),
            (START, ROW1, FollowHit::Start),
            (SOURCE, ROW1, FollowHit::Source),
            (SOUND, ROW2, FollowHit::Sound(usize::from(p.0 > SOUND_ENDS[0]))),
            (FLATTEN, ROW2, FollowHit::Flatten),
            (HOLD[layout], FOOT, FollowHit::Hold),
            ((o.0 + 50.0, 38.0), FOOT, FollowHit::Octave(-1)),
            ((o.0 + 121.0, 40.0), FOOT, FollowHit::Octave(1)),
            (o, FOOT, FollowHit::Octave(0)),
        ];
        if arp {
            spots.extend([(PATTERN, ROW2, FollowHit::Pattern), (RATE, ROW2, FollowHit::Rate), (MORE, ROW2, FollowHit::More)]);
        }
        if !split.zones {
            spots.extend(PLAYS.into_iter().enumerate().map(|(i, x)| (x, FOOT, FollowHit::Play(i))));
        }
        if let Some(s) = spots.iter().find(|s| on(s.0, s.1)) {
            return Hit::Follow(s.2);
        }
        // The switch keys themselves.
        let white = ((p.0 - X0) / ((X1 - X0) / WHITE_KEYS as f32)).floor() as i32;
        if in_rect(p, X0, KEY_Y.0, X1 - X0, KEY_Y.1) {
            match white {
                0..=2 if !split.zones => return Hit::Follow(FollowHit::Play(white as usize)),
                3 => return Hit::Follow(FollowHit::Hold),
                4 => return Hit::Follow(FollowHit::Octave(-1)),
                5 => return Hit::Follow(FollowHit::Octave(1)),
                _ => {}
            }
        }
        Hit::None
    }

    pub(super) fn follow_event(&mut self, device: DeviceId, def: &'static DeviceDef, e: CanvasEvent, hit: Hit) {
        let Some((d, _)) = self.panel_def(device) else { return };
        let Hit::Follow(h) = hit else { return };
        let (split, octave, hold) = self.follow_state(d);
        let dir = if e.wheel > 0.0 { 1 } else { -1 };
        let start = if split.zones { fo::ZONE_START } else { fo::KEY_START };
        let choice = |i: usize| MENU_CHOICE + i as i32;
        match (e.kind, h) {
            (DOWN, FollowHit::Layout(i)) => self.panel_choice(device, fo::LAYOUT as i32, i as i32),
            (DOWN, FollowHit::Start) => self.editor_menu(device, def, choice(start), e.wx, e.wy),
            (DOWN, FollowHit::Source) => self.editor_menu(device, def, MENU_FOLLOW, e.wx, e.wy),
            (DOWN, FollowHit::Sound(i)) => self.panel_choice(device, fo::ARP as i32, i as i32),
            (DOWN, FollowHit::Pattern) => self.editor_menu(device, def, choice(fo::PATTERN), e.wx, e.wy),
            (DOWN, FollowHit::Rate) => self.begin_param(device, fo::RATE, hit, e.pt(), e, Some(choice(fo::RATE))),
            (DOWN, FollowHit::More) => self.editor_menu(device, def, MENU_ARP, e.wx, e.wy),
            (DOWN, FollowHit::Flatten) => self.editor_menu(device, def, MENU_FLATTEN, e.wx, e.wy),
            (DOWN, FollowHit::Play(i)) => self.follow_set(device, i as i32, octave, hold),
            (DOWN, FollowHit::Hold) => self.follow_set(device, split.play as i32, octave, !hold),
            (DOWN, FollowHit::Octave(by)) if by != 0 => self.follow_set(device, split.play as i32, (octave + by).clamp(-3, 3), hold),
            (WHEEL, FollowHit::Octave(_)) => self.follow_set(device, split.play as i32, (octave + dir).clamp(-3, 3), hold),
            (DOUBLE, FollowHit::Octave(0)) => self.follow_set(device, split.play as i32, 0, hold),
            (WHEEL, FollowHit::Pattern) => self.panel_step(device, fo::PATTERN as i32, -dir, false),
            (WHEEL, FollowHit::Rate) => self.panel_step(device, fo::RATE as i32, dir, false),
            _ => {}
        }
    }

    /// Play, Octave and Hold as the panel now shows them, whatever switch keys did before.
    fn follow_set(&mut self, device: DeviceId, play: i32, octave: i32, hold: bool) {
        let Some((d, def)) = self.panel_def(device) else { return };
        if self.follow_state(d) == (Split { play: [Play::Chord, Play::Melody, Play::Bass][play as usize], ..Split::of(d) }, octave, hold) {
            return;
        }
        // Counted round, so that two quick presses don't look like none to the device.
        let touch = (self.fv(d, def, fo::TOUCH) + 1.0) % 256.0;
        let values = vec![("play", play as f32), ("octave", octave as f32), ("hold", f32::from(u8::from(hold))), ("touch", touch)];
        self.set_many(device, "Edit Follow", values);
    }

    /// The rows of Follow's own menus.
    #[allow(clippy::type_complexity)]
    pub(super) fn follow_menu(&self, d: &Device, which: i32) -> Vec<(String, String, Option<MenuPick>, bool)> {
        let row = |label: String, on: bool, code: i32, line: bool| {
            (label, if on { "\u{2713}".to_string() } else { String::new() }, Some(MenuPick::View(d.id, code)), line)
        };
        let v = |i: usize| fo::FOLLOW.value(d, &fo::FOLLOW.params[i]).round() as i32;
        match which {
            MENU_FLATTEN => vec![
                row("Flatten to new track".into(), false, FLATTEN_NEW, false),
                row("Flatten in place".into(), false, FLATTEN_HERE, false),
            ],
            MENU_ARP => {
                let octaves =
                    (1..=4).map(|n| row(format!("{n} octave{}", if n == 1 { "" } else { "s" }), v(fo::OCTAVES) == n, OCTAVES + n, false));
                let trigger = [("Restart with each chord", 1), ("Keep running", 0)];
                let trigger = trigger.map(|(t, n)| row(t.into(), v(fo::RETRIGGER) == n, TRIGGER + n, n == 1));
                let ranges = RANGES.iter().enumerate().map(|(i, &(lo, hi))| {
                    let name = if i == 0 { "Any note".into() } else { format!("{} to {}", note_name(lo), note_name(hi)) };
                    row(name, (v(fo::LOW), v(fo::HIGH)) == (lo, hi), RANGE + i as i32, i == 0)
                });
                octaves.chain(trigger).chain(ranges).collect()
            }
            _ => {
                let own = self.project().find_device(d.id).map(|(t, _)| t.id);
                let mut rows = vec![
                    row("Auto".into(), d.sidechain.is_none() && v(fo::SOURCE) == 0, FROM_AUTO, false),
                    row("Chord Track".into(), d.sidechain.is_none() && v(fo::SOURCE) == 1, FROM_ROW, false),
                ];
                let tracks = self.project().tracks.iter().enumerate();
                for (i, t) in tracks.filter(|(_, t)| t.kind == dstudio_core::TrackKind::Instrument && Some(t.id) != own) {
                    rows.push(row(t.name.clone(), d.sidechain == Some(t.id), FROM_TRACK + i as i32, rows.len() == 2));
                }
                rows
            }
        }
    }

    pub(crate) fn follow_pick(&mut self, device: DeviceId, code: i32) {
        let source = |source, row: f32| Command::Batch {
            label: "Follow Change".into(),
            commands: vec![
                Command::SetDeviceSidechain { device, source },
                Command::SetDeviceParam { device, param: "source".into(), value: row },
            ],
        };
        match code {
            FLATTEN_NEW | FLATTEN_HERE => self.follow_flatten(device, code == FLATTEN_NEW),
            FROM_AUTO => drop(self.panel_commit(source(None, 0.0))),
            FROM_ROW => drop(self.panel_commit(source(None, 1.0))),
            c if c >= FROM_TRACK => {
                let Some(t) = self.project().tracks.get((c - FROM_TRACK) as usize).map(|t| t.id) else { return };
                self.panel_commit(source(Some(t), 0.0));
            }
            c if c >= RANGE => {
                let Some(&(lo, hi)) = RANGES.get((c - RANGE) as usize) else { return };
                self.set_many(device, "Edit Follow", vec![("low", lo as f32), ("high", hi as f32)]);
            }
            c if c >= TRIGGER => self.panel_choice(device, fo::RETRIGGER as i32, c - TRIGGER),
            c => self.set_many(device, "Edit Follow", vec![("octaves", (c - OCTAVES) as f32)]),
        }
    }

    /// Write what Follow plays into the clips: of a copy of the track without it, whose original
    /// clips are then switched off, or of the track itself, with Follow switched off.
    fn follow_flatten(&mut self, device: DeviceId, new_track: bool) {
        let p = self.project();
        let (Some((track, _)), Some(d)) = (p.find_device(device), p.device(device)) else { return };
        let ahead = track.devices.iter().take_while(|x| x.id != device);
        if ahead.into_iter().any(|x| x.enabled && dstudio_core::builtin::is_note_effect(x)) {
            return self.set_status("Flatten needs Follow to be the first MIDI effect of the track", 4);
        }
        if track.midi_clips.iter().all(|c| c.disabled || c.notes.is_empty()) {
            return self.set_status("No notes to flatten on this track", 4);
        }
        let clips = fo::flattened_clips(p, track, d);
        let (id, at) = (track.id, p.track_index(track.id).map_or(0, |i| i + 1));
        if new_track {
            let Some(mut copy) = p.track_copy(id, true) else { return };
            // The copy has the same devices and clips under new ids, in the same order.
            let i = track.devices.iter().position(|x| x.id == device);
            let mut commands: Vec<Command> =
                track.midi_clips.iter().filter(|c| !c.disabled).map(|c| Command::SetClipEnabled { clip: c.id, enabled: false }).collect();
            for (c, flat) in copy.midi_clips.iter_mut().zip(clips) {
                *c = dstudio_core::MidiClip { id: c.id, ..flat };
            }
            if let Some(gone) = i.map(|i| copy.devices.remove(i).id) {
                use dstudio_core::AutomationTarget as To;
                copy.automation
                    .retain(|l| !matches!(&l.target, To::Builtin { device, .. } | To::DeviceOn { device, .. } if *device == gone));
            }
            let new = copy.id;
            commands.push(Command::AddTrack { index: Some(at), track: copy });
            if self.execute(Command::Batch { label: "Flatten to New Track".into(), commands }) {
                self.select_track(new);
            }
        } else {
            let mut commands = Vec::new();
            for c in clips.into_iter().filter(|c| !c.disabled) {
                commands.push(Command::RemoveMidiClip { clip: c.id });
                commands.push(Command::AddMidiClip { track: id, clip: c });
            }
            commands.push(Command::SetDeviceEnabled { device, enabled: false });
            self.execute(Command::Batch { label: "Flatten in Place".into(), commands });
        }
        self.ui_dirty = true;
    }
}
