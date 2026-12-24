//! The Voice Shifter's note display and keys, on its card and in its window: the sung note, how
//! far it lies from that note in cents, and the twelve notes that Key picks from and Robot plays.

use super::*;
use crate::devices_ui::modulation::on_accent;
use crate::transport_fields::{KEY_NAMES as NAMES, key_text};
use dstudio_core::builtin::note_name;
use dstudio_core::builtin::voice_shifter as vs;

const WHITE: [usize; 7] = [0, 2, 4, 5, 7, 9, 11];
/// The groups of black keys: their notes and the slot of the first one in half white keys.
const BLACK: [(&[usize], f32); 2] = [(&[1, 3], 0.5), (&[6, 8, 10], 3.5)];

/// Where the parts stand (pt): on the card from its corner, in the window from the display's.
struct Face {
    /// The display's well; the window draws its own.
    well: Option<(f32, f32, f32, f32)>,
    /// Centre, size of the sung note.
    note: (f32, f32),
    note_size: f32,
    /// The cents meter: left, top, right, bottom.
    meter: (f32, f32, f32, f32),
    /// The centre of C, the distance to D, and a lit key's size.
    key: (f32, f32, f32, f32),
    /// The top of each row of keys, and what the row's track adds around them.
    rows: (f32, f32),
    pad: (f32, f32),
}

const CARD: Face = Face {
    well: Some((8.0, 66.0, 300.0, 98.0)),
    note: (158.0, 106.0),
    note_size: 24.0,
    meter: (59.0, 131.0, 258.0, 141.0),
    key: (38.0, 40.0, 38.0, 18.0),
    rows: (173.0, 197.0),
    pad: (2.0, 1.0),
};
const WIN: Face = Face {
    well: None,
    note: (241.0, 57.0),
    note_size: 34.0,
    meter: (37.0, 98.0, 445.0, 122.0),
    key: (67.0, 58.0, 56.0, 24.0),
    rows: (160.0, 194.0),
    pad: (2.0, 2.0),
};
/// The window's caption row, and the button after it that goes back to the project's key.
const CAPTION: (f32, f32, f32) = (12.0, 5.0, 16.0);
const RESET: (f32, f32, f32, f32) = (100.0, 4.0, 18.0, 18.0);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum VoiceHit {
    Note(usize),
    /// Take the notes from the project's key again.
    Follow,
}

/// The left edge, top and size of note `n`'s key.
fn key_box(f: &Face, n: usize) -> (f32, f32, f32, f32) {
    let (c, step, w, h) = f.key;
    let white = WHITE.iter().position(|k| *k == n).map(|i| (i as f32, f.rows.1));
    let (slot, y) = white.unwrap_or_else(|| {
        let at = BLACK.iter().find_map(|(notes, first)| notes.iter().position(|k| *k == n).map(|i| first + i as f32));
        (at.unwrap_or_default(), f.rows.0)
    });
    // The black keys are as wide as their names need: 48 pt where a white one has 56.
    let w = if white.is_some() { w } else { w * 6.0 / 7.0 };
    (c + step * slot - w / 2.0, y, w, h)
}

impl Controller {
    fn voice_mode(&self, d: &Device, def: &DeviceDef) -> i32 {
        self.fv(d, def, vs::MODE).round() as i32
    }

    /// The lit notes, as a mask from C: those Key picks from, or the one Robot plays.
    fn voice_notes(&self, d: &Device, def: &DeviceDef) -> u32 {
        match self.voice_mode(d, def) {
            vs::KEY => vs::notes(d, self.project().transport.key),
            vs::ROBOT => 1 << (self.fv(d, def, vs::PITCH).round() as i32).rem_euclid(12),
            _ => 0,
        }
    }

    fn voice_draw(&self, d: &Device, def: &DeviceDef, f: &Face, accent: Color, c: &mut Canvas) {
        let (hit, _) = self.hover_of(d.id);
        if let Some((x, y, w, h)) = f.well {
            c.fill(PathData::default().rrect(x, y, w, h, 6.0), WELL);
        }
        let heard = self.devices.panel.canvas.readouts.get(&d.id);
        let heard = heard.filter(|r| r.len() > vs::READ_PITCH && r[vs::READ_VOICED] >= 0.5).map(|r| r[vs::READ_PITCH]);

        // The sung note, or a dash while there is none.
        let (cx, cy) = f.note;
        match heard {
            Some(m) => {
                let (w, h) = (4.0 * f.note_size, 1.3 * f.note_size);
                c.text(cx - w / 2.0, cy - h / 2.0, w, h, note_name(m.round() as i32), accent, f.note_size, 700, 1);
            }
            None => c.fill(PathData::default().rrect(cx - f.note_size * 0.3, cy - 2.0, f.note_size * 0.6, 4.0, 1.0), ink(0.35)),
        }

        // How far it lies from that note, -100 to +100 cents.
        let (x0, y0, x1, y1) = f.meter;
        let mid = (x0 + x1) / 2.0;
        c.path(PathData::default().rrect(x0, y0, x1 - x0, y1 - y0, 1.0), ink(0.12), 1.0, rgba(0, 0, 0, 0.12));
        for (x, inward) in [(x0, 4.0), (x1, -4.0)] {
            let bracket = [(x + inward, y0 - 2.5), (x, y0 - 2.5), (x, y1 + 2.5), (x + inward, y1 + 2.5)];
            c.stroke(PathData::default().poly(&bracket), ink(0.55), 1.0);
        }
        c.stroke(PathData::default().m(mid, y0 + 2.0).l(mid, y1 - 2.0), ink(0.45), 1.0);
        if let Some(m) = heard {
            let x = mid + (m - m.round()) * (x1 - x0) / 2.0;
            c.fill(PathData::default().rrect(x.min(mid), y0 + 2.0, (x - mid).abs().max(0.5), y1 - y0 - 4.0, 1.0), alpha(accent, 0.3));
            c.fill(PathData::default().rrect(x - 1.5, y0, 3.0, y1 - y0, 1.5), accent);
        }

        // The keys: two groups of black ones over a row of white ones, each on its own track.
        let mode = self.voice_mode(d, def);
        let lit = self.voice_notes(d, def);
        let groups = [WHITE.as_slice(), BLACK[0].0, BLACK[1].0];
        for notes in groups {
            let (a, b) = (key_box(f, notes[0]), key_box(f, notes[notes.len() - 1]));
            let (px, py) = f.pad;
            let (x, y, w, h) = (a.0 - px, a.1 - py, b.0 + b.2 - a.0 + 2.0 * px, a.3 + 2.0 * py);
            c.fill(PathData::default().rrect(x, y, w, h, h / 2.0), ink(0.06));
            for &n in notes {
                let (x, y, w, h) = key_box(f, n);
                let on = lit >> n & 1 != 0;
                let hot = hit == Hit::Voice(VoiceHit::Note(n));
                if on {
                    c.fill(PathData::default().rrect(x, y, w, h, h / 2.0), if hot { accent.brighter(0.15) } else { accent });
                }
                let color = if on {
                    on_accent(accent)
                } else {
                    ink(if mode == vs::TRANSPOSE {
                        0.35
                    } else if hot {
                        0.9
                    } else {
                        0.6
                    })
                };
                c.text(x, y, w, h, NAMES[n], color, if f.well.is_some() { 10.0 } else { 12.0 }, 600, 1);
            }
        }
    }

    pub(super) fn voice_card(&self, d: &Device, def: &'static DeviceDef, card: &mut DeviceCard) {
        let mut c = Canvas::default();
        self.voice_draw(d, def, &CARD, card.accent, &mut c);
        let knobs: Vec<PanelKnob> = [vs::PITCH, vs::FORMANT, vs::AIR, vs::MIX]
            .iter()
            .zip([39.0, 118.0, 198.0, 277.0])
            .map(|(&i, x)| knob(def, self.fv(d, def, i), i, x))
            .collect();
        card.knobs = ModelRc::from(Rc::new(VecModel::from(knobs)));
        card.canvas = c.into_canvas(def.layout.fixed_width, self.voice_cursor(d, def));
    }

    fn voice_cursor(&self, d: &Device, def: &DeviceDef) -> i32 {
        let live = self.voice_mode(d, def) != vs::TRANSPOSE && matches!(self.hover_of(d.id).0, Hit::Voice(_));
        if live { CURSOR_POINTER } else { 0 }
    }

    /// The window's display (`w` x `h` pt): the card's picture larger, with a caption and a ruler.
    pub(crate) fn voice_window_canvas(&self, d: &Device, def: &'static DeviceDef, accent: Color, w: f32, h: f32) -> PanelCanvas {
        let _origin = TgScope::window_origin();
        let mut c = Canvas::default();
        self.voice_draw(d, def, &WIN, accent, &mut c);
        let (name, value) = match self.voice_mode(d, def) {
            vs::KEY if !vs::follows(d) => ("Notes", "Custom".to_string()),
            vs::KEY => ("Notes", Some(key_text(self.project().transport.key)).filter(|k| !k.is_empty()).unwrap_or_else(|| "No key".into())),
            vs::ROBOT => ("Note", NAMES[self.voice_notes(d, def).trailing_zeros() as usize].to_string()),
            _ => ("Voice", String::new()),
        };
        let (x, y, line) = CAPTION;
        c.text(x, y, 60.0, line, name, ink(0.5), 12.0, 600, 0);
        c.text(x + value_width(name) * 1.2 + 6.0, y, 120.0, line, value, accent, 12.0, 600, 0);
        if self.voice_can_follow(d, def) {
            let (x, y, w, _) = RESET;
            let on = self.hover_of(d.id).0 == Hit::Voice(VoiceHit::Follow);
            let (cx, cy, r) = (x + w / 2.0, y + w / 2.0, 4.5);
            let (left, up) = (cx - 0.87 * r, cy - 0.5 * r);
            let arrow = PathData::default().m(left, up).a(r, true, true, left, cy + 0.5 * r).m(left, cy - 1.35 * r).l(left, up).l(cx, up);
            c.stroke(arrow, ink(if on { 1.0 } else { 0.6 }), 1.2);
        }
        let (x0, _, x1, y1) = WIN.meter;
        for i in 0..=20 {
            let x = x0 + (x1 - x0) * i as f32 / 20.0;
            let big = i % 5 == 0;
            c.stroke(PathData::default().m(x, y1 + 6.0).l(x, y1 + if big { 12.0 } else { 9.0 }), ink(if big { 0.4 } else { 0.18 }), 1.0);
        }
        for (i, text) in ["\u{2212}100", "\u{2212}50", "0", "+50", "+100"].into_iter().enumerate() {
            c.text(x0 + (x1 - x0) * i as f32 / 4.0 - 20.0, y1 + 16.0, 40.0, 14.0, text, ink(0.45), 10.0, 600, 1);
        }
        PanelCanvas {
            visible: true,
            w: w * Z,
            h: h * Z,
            paths: ModelRc::from(Rc::new(VecModel::from(c.paths))),
            texts: ModelRc::from(Rc::new(VecModel::from(c.texts))),
            interactive: true,
            cursor: self.voice_cursor(d, def),
            ..Default::default()
        }
    }

    /// Whether the window offers to take the notes from the project's key again.
    fn voice_can_follow(&self, d: &Device, def: &DeviceDef) -> bool {
        self.voice_mode(d, def) == vs::KEY && !vs::follows(d)
    }

    pub(super) fn voice_hit(&self, d: &Device, def: &DeviceDef, p: (f32, f32), window: bool) -> Hit {
        if window && self.voice_can_follow(d, def) && in_rect(p, RESET.0, RESET.1, RESET.2, RESET.3) {
            return Hit::Voice(VoiceHit::Follow);
        }
        let f = if window { &WIN } else { &CARD };
        let over = |n: &usize| {
            let (x, y, w, h) = key_box(f, *n);
            in_rect(p, x, y, w, h)
        };
        (0..12).find(over).map_or(Hit::None, |n| Hit::Voice(VoiceHit::Note(n)))
    }

    pub(super) fn voice_event(&mut self, device: DeviceId, def: &'static DeviceDef, e: CanvasEvent, hit: Hit) {
        let (DOWN, Hit::Voice(hit)) = (e.kind, hit) else { return };
        let Some((d, _)) = self.panel_def(device) else { return };
        match (hit, self.voice_mode(d, def)) {
            (VoiceHit::Follow, _) => self.set_many(device, "Notes From Key", vec![("notes_follow", 1.0)]),
            (VoiceHit::Note(n), vs::KEY) => {
                let notes = self.voice_notes(d, def) ^ (1 << n);
                self.set_many(device, "Edit Notes", vec![("notes", notes as f32), ("notes_follow", 0.0)]);
            }
            // The robot's note is C moved by Pitch: the way there that moves Pitch least.
            (VoiceHit::Note(n), vs::ROBOT) => {
                let pitch = self.fv(d, def, vs::PITCH).round() as i32;
                let up = (n as i32 - pitch).rem_euclid(12);
                let to = if up > 6 && pitch + up - 12 >= -24 || pitch + up > 24 { pitch + up - 12 } else { pitch + up };
                self.set_many(device, "Change Pitch", vec![("pitch", to as f32)]);
            }
            _ => {}
        }
    }
}
