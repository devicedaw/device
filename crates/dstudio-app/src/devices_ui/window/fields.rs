//! The field windows: the modulation effects' Field view, and the devices that draw a field of
//! their own (Delay, Echo, Reverb, Pitch Shifter, Grains).

use super::{
    ACT_DELAY_BAND, ACT_HOLD, ACT_SECTION, ACT_SEED, BOX_DISPLAY, Builder, CM_MODES, INSET, Item, Kit, MENU_DELAY_BAND, PILL_CHOICE,
    PILL_GHOST_LATCH, PILL_PICKER, Row, TEXT, accent_of, gutter, pill_w,
};
use crate::controller::Controller;
use crate::devices_ui::model;
use crate::devices_ui::panel::{Z, s};
use crate::{PanelCanvas, PanelText};
use dstudio_core::builtin::DeviceDef;
use dstudio_core::{Device, DeviceId};
use slint::Color;

impl Controller {
    /// Control card of a field window (one row at y): the LFO's Timebase, Rate and Depth
    /// (Ring Mod: its modulator), the device's own selector, then its secondary knobs.
    /// Returns the window's content height.
    pub(super) fn field_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        if def.id == "character-mod" {
            return self.character_mod_window(d, def, b, y);
        }
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let rate = if val("sync") >= 0.5 { "rate_sync" } else { "rate" };
        let lfo = || {
            vec![
                Item::Pills("sync", vec![("Free", 0.0), ("Sync", 1.0)], "Timebase", 108.0),
                Item::Knob(rate, "Rate", 2, 70.0, false),
                Item::Knob("depth", "Depth", 2, 70.0, false),
            ]
        };
        let tail = || {
            vec![
                Item::Knob("feedback", "Feedback", 1, 66.0, false),
                Item::Knob("width", "Width", 1, 52.0, false),
                Item::Knob("mix", "Mix", 1, 52.0, false),
                Item::Knob("output_gain", "Output", 1, 52.0, false),
            ]
        };
        let clusters = match def.id {
            "tremolo" => vec![
                lfo(),
                vec![Item::Pills("shape", vec![("Sine", 0.0), ("Triangle", 1.0), ("Square", 2.0), ("Saw Down", 3.0)], "Shape", 278.0)],
                vec![Item::Knob("stereo_phase", "Stereo Phase", 1, 84.0, false), Item::Knob("mix", "Mix", 1, 52.0, false)],
            ],
            "autopanner" => vec![
                lfo(),
                vec![Item::Pills("shape", vec![("Sine", 0.0), ("Triangle", 1.0), ("Square", 2.0), ("Random", 3.0)], "Shape", 250.0)],
                vec![Item::Knob("phase", "Phase", 1, 52.0, false), Item::Knob("mix", "Mix", 1, 52.0, false)],
            ],
            "chorus" => {
                vec![lfo(), vec![Item::Pills("voices", vec![("1", 0.0), ("2", 1.0), ("3", 2.0), ("4", 3.0)], "Voices", 186.0)], tail()]
            }
            "flanger" => {
                vec![lfo(), vec![Item::Pills("mode", vec![("Classic", 0.0), ("Jet", 1.0), ("Thru-Zero", 2.0)], "Mode", 238.0)], tail()]
            }
            "phaser" => {
                vec![lfo(), vec![Item::Pills("stages", vec![("2", 0.0), ("4", 1.0), ("6", 2.0), ("12", 3.0)], "Stages", 186.0)], tail()]
            }
            _ => {
                let idx = def.index_of("modulator").map_or(-1, |i| i as i32);
                let shape = def.param("modulator").map(|p| p.format(val("modulator"))).unwrap_or_default();
                vec![
                    vec![
                        Item::Picker(idx, shape, "Modulator", 118.0, false),
                        Item::Knob("frequency", "Frequency", 2, 70.0, false),
                        Item::Knob("spread", "Spread", 1, 60.0, false),
                    ],
                    vec![Item::Knob("bias", "Bias", 1, 60.0, false), Item::Knob("rectify", "Rectify", 1, 60.0, false)],
                    vec![Item::Knob("mix", "Mix", 1, 60.0, false), Item::Knob("output", "Output", 1, 60.0, false)],
                ]
            }
        };
        let row = Row::main(y);
        self.win_card(d, def, b, row, clusters.into_iter().map(|c| (c, 14.0)).collect());
        y + row.h + 16.0
    }

    /// Character Mod's two cards: the circuit and its motion, then its rack (Input, the
    /// circuit's artifacts, the mid / side depths, Seed and Mono, Output). A control the
    /// circuit lacks leaves the row, and the gutters close up around it.
    fn character_mod_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let label = |id: &str| def.param(id).map(|p| p.format(val(id))).unwrap_or_default();
        let circuit = (val("model").round().max(0.0) as usize).min(CM_MODES.len() - 1);
        let mut character = vec![Item::Picker(idx("model"), label("model"), "Character", 112.0, false)];
        if let Some(mode) = CM_MODES[circuit] {
            character.push(Item::Picker(idx(mode), label(mode), "Mode", 104.0, false));
        }
        let rate = if val("sync") >= 0.5 { "note" } else { "rate" };
        let main = Row::main(y);
        self.win_card(
            d,
            def,
            b,
            main,
            vec![
                (character, 10.0),
                (
                    vec![
                        Item::Pills("sync", vec![("Free", 0.0), ("Sync", 1.0)], "Timebase", 108.0),
                        Item::Knob(rate, "Rate", 2, 70.0, false),
                        Item::Knob("depth", "Depth", 2, 70.0, false),
                        Item::Knob("mix", "Mix", 1, 56.0, false),
                    ],
                    10.0,
                ),
                (
                    vec![
                        Item::Knob("width", "Width", 1, 56.0, false),
                        Item::Knob("drift", "Drift", 1, 56.0, false),
                        Item::Knob("voice", "Voice", 1, 56.0, false),
                    ],
                    10.0,
                ),
            ],
        );
        let shown = |id: &str| def.is_shown(d, id);
        let artifacts: Vec<Item> = [("art_hiss", "Hiss"), ("art_drive", "Drive"), ("art_darken", "Darken"), ("art_wow", "Wow")]
            .into_iter()
            .filter(|(id, _)| shown(id))
            .map(|(id, name)| Item::Knob(id, name, 1, 56.0, false))
            .collect();
        let mut clusters = vec![(vec![Item::Pills("input", vec![("Off", 0.0), ("Lo", 1.0), ("Hi", 2.0)], "Input", 120.0)], 10.0)];
        if !artifacts.is_empty() {
            clusters.push((artifacts, 10.0));
        }
        clusters.push((vec![Item::Knob("depth_m", "Depth-M", 1, 60.0, false), Item::Knob("depth_s", "Depth-S", 1, 60.0, false)], 10.0));
        let take = format!("Take {}", val("seed").round() as i32);
        clusters.push((vec![Item::Action(ACT_SEED, take, "Seed", 96.0), Item::ToggleW("mono_audition", "Mono", 64.0)], 10.0));
        clusters.push((vec![Item::Knob("trim", "Output", 1, 56.0, false)], 10.0));
        let rack = Row::rack(y + main.h + 12.0);
        self.win_card(d, def, b, rack, clusters);
        rack.y + rack.h + 16.0
    }

    /// The display of a field device (Delay, Echo, Reverb): its card's field drawn at the
    /// plot's size, with the view's caption in the band above it. Pointer events over it come
    /// back through the card's field handlers with the window's geometry.
    pub(super) fn field_window_display(&self, d: &Device, def: &'static DeviceDef, k: &Kit) -> PanelCanvas {
        let (_, _, dw, dh) = k.display;
        let (l, t, r, bt) = k.plot;
        let (w, h) = ((dw - l - r) * Z, (dh - t - bt) * Z);
        let mut c = self.field_canvas(d, def, w, h, true);
        c.well = false;
        let (caption, value, right) = self.field_window_caption(d, def);
        use slint::Model;
        let mut texts: Vec<PanelText> = c.texts.iter().collect();
        let y = -(t - 12.0) * Z;
        texts.push(crate::devices_ui::canvas::text(
            0.0,
            y,
            160.0 * Z,
            caption.clone(),
            Color::from_argb_u8(0x8c, 0xe5, 0xe5, 0xe8),
            12.0 * Z,
            0,
        ));
        let at = (crate::text_measure::value_width(&caption) * 1.0 + 12.0) * Z;
        texts.push(crate::devices_ui::canvas::text(at, y, 240.0 * Z, value, TEXT, 13.0 * Z, 0));
        if !right.is_empty() {
            texts.push(crate::devices_ui::canvas::text(
                w - 240.0 * Z,
                y,
                240.0 * Z,
                right,
                Color::from_argb_u8(0xb3, 0xe5, 0xe5, 0xe8),
                11.0 * Z,
                2,
            ));
        }
        c.texts = model(texts);
        c.label = s(caption);
        c
    }

    /// Caption of a field window's display: (caption, its value, a right-aligned note).
    fn field_window_caption(&self, d: &Device, def: &'static DeviceDef) -> (String, String, String) {
        let fmt = |id: &str| def.param(id).map_or_else(String::new, |p| p.format(self.panel_value(d, def, p)));
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        match def.id {
            "echo" => ("Tail".into(), String::new(), String::new()),
            "grains" | "weave" => ("Buffer".into(), String::new(), String::new()),
            "pitch-shifter" => {
                ("Interval".into(), dstudio_core::builtin::pitch_shifter::interval_text(val("semitones"), val("cents")), String::new())
            }
            "delay" => {
                let synced = val("sync") >= 0.5;
                let (l, r) = if synced { (fmt("timeDivision"), fmt("timeDivisionR")) } else { (fmt("timeMs"), fmt("timeMsR")) };
                let r = if val("link") >= 0.5 { l.clone() } else { r };
                if self.card_view(d.id) == 1 {
                    let band = dstudio_core::builtin::delay::BANDS[self.delay_band(d.id)].0;
                    ("Feedback Filter".into(), band.into(), format!("L {l}   R {r}"))
                } else if l == r {
                    ("Echoes".into(), l, String::new())
                } else {
                    ("Echoes".into(), format!("L {l}   R {r}"), String::new())
                }
            }
            _ => (String::new(), String::new(), String::new()),
        }
    }

    /// Delay: header (Link, Sync, Hold view, View, Dry, Mode), the echo train or repeat EQ
    /// in the display, and one card: the times, Feedback and Grit, the wobble and width, the
    /// selected repeat-EQ band, Mix.
    pub(super) fn delay_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let mut x = self.header_choice(d, def, b, "mode", b.w - INSET);
        x = Self::header_rule(b, x);
        x = self.header_latch(d, def, b, "dry", x);
        x = Self::header_rule(b, x);
        x = self.header_views(d, def, b, x);
        x = Self::header_rule(b, x) - 77.5;
        b.pill(PILL_GHOST_LATCH, ACT_HOLD, 0, x, 10.5, 77.5, "Hold view", self.win_held(d.id));
        x = Self::header_rule(b, x);
        x = self.header_latch(d, def, b, "sync", x);
        self.header_latch(d, def, b, "link", x - 8.0);

        let synced = val("sync") >= 0.5;
        let linked = val("link") >= 0.5;
        let (tl, tr, names) =
            if synced { ("timeDivision", "timeDivisionR", ["Note L", "Note R"]) } else { ("timeMs", "timeMsR", ["Time L", "Time R"]) };
        let band = self.delay_band(d.id);
        let ids = crate::devices_ui::panel_fields::DELAY_BAND_IDS[band];
        let on = val(ids[3]) >= 0.5;
        let latch = if on { "Band On" } else { "Band Off" };
        let band_name = dstudio_core::builtin::delay::BANDS[band].0.to_string();
        let row = Row::main(y);
        self.win_card(
            d,
            def,
            b,
            row,
            vec![
                (vec![Item::Knob(tl, names[0], 1, 62.0, false), Item::Knob(tr, names[1], 1, 62.0, linked)], 10.0),
                (vec![Item::Knob("feedback", "Feedback", 2, 72.0, false), Item::Knob("grit", "Grit", 1, 62.0, false)], 10.0),
                (
                    vec![
                        Item::Knob("modSpeed", "Rate", 1, 62.0, false),
                        Item::Knob("modDepth", "Depth", 1, 62.0, false),
                        Item::Knob("stereoWidth", "Width", 1, 62.0, false),
                    ],
                    10.0,
                ),
                (
                    vec![
                        Item::LatchPicker(idx(ids[3]), latch.into(), on, MENU_DELAY_BAND, band_name, "Band", 96.0),
                        Item::Knob(ids[0], "Freq", 2, 72.0, false),
                        Item::Knob(ids[1], "Gain", 2, 72.0, false),
                        Item::Knob(ids[2], "Q", 1, 62.0, false),
                    ],
                    10.0,
                ),
                (vec![Item::Knob("mix", "Mix", 2, 72.0, false)], 10.0),
            ],
        );
        row.y + row.h + 16.0
    }

    /// Reverb: header (View, Dry, Mode), the tail picture (or the EQ wash) in the display,
    /// and one card: Decay, Damping, Size; the Filter range; Pre-Delay, Width; Diffusion and
    /// the modulation; the shimmer's shifts and amount (lit in Shimmer); Mix.
    pub(super) fn reverb_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let fmt = |id: &str| def.param(id).map_or_else(String::new, |p| p.format(val(id)));
        let mut x = self.header_choice(d, def, b, "mode2", b.w - INSET);
        x = Self::header_rule(b, x);
        x = self.header_latch(d, def, b, "dry", x);
        x = Self::header_rule(b, x);
        self.header_views(d, def, b, x);

        let shimmer = val("mode2").round() as u32 != dstudio_core::builtin::reverb::SHIMMER;
        let row = Row::main(y);
        const RANGE_W: f32 = 150.0;
        let clusters = vec![
            (
                vec![
                    Item::Knob("decay", "Decay", 2, 72.0, false),
                    Item::Knob("damping", "Damping", 2, 72.0, false),
                    Item::Knob("size", "Size", 1, 62.0, false),
                ],
                14.0,
            ),
            (vec![Item::Blank(RANGE_W)], 14.0),
            (vec![Item::Knob("predelay", "Pre-Delay", 1, 62.0, false), Item::Knob("width", "Width", 1, 62.0, false)], 14.0),
            (
                vec![
                    Item::Knob("diffusion", "Diffusion", 1, 62.0, false),
                    Item::Knob("moddepth", "Mod", 1, 62.0, false),
                    Item::Knob("modrate", "Rate", 1, 62.0, false),
                ],
                14.0,
            ),
            (
                vec![
                    Item::Pickers2([(idx("shift1"), fmt("shift1")), (idx("shift2"), fmt("shift2"))], "Shift", 88.0, shimmer),
                    Item::Knob("shimmer", "Shimmer", 1, 62.0, shimmer),
                ],
                14.0,
            ),
            (vec![Item::Knob("mix", "Mix", 2, 72.0, false)], 14.0),
        ];
        let widths: Vec<f32> = clusters
            .iter()
            .map(|(items, gap)| items.iter().map(Item::width).sum::<f32>() + gap * (items.len().saturating_sub(1)) as f32)
            .collect();
        self.win_card(d, def, b, row, clusters);
        let (xs, _) = gutter(INSET, b.w - 2.0 * INSET, &widths);
        let top = row.top();
        b.name(xs[1], RANGE_W, row.name_y(), "Filter", false);
        b.texts.push(PanelText {
            x: (xs[1] - 8.0) * Z,
            y: (top + row.value) * Z,
            w: (RANGE_W + 16.0) * Z,
            h: 16.0 * Z,
            text: s(format!("{} \u{2013} {}", fmt("lowcut2"), fmt("highcut2"))),
            color: accent_of(b),
            size: 12.0 * Z,
            weight: 600,
            align: 1,
        });
        let mut range = self.range_canvas(d, def, ("lowcut2", "highcut2"), RANGE_W, accent_of(b));
        range.x = xs[1] * Z;
        range.y = (top + 12.0) * Z;
        b.square = range;
        row.y + row.h + 16.0
    }

    /// Pitch Shifter: Semitones and Cents, the Formant switch (Shift, or Keep), Mix.
    pub(super) fn pitch_shifter_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let keep = def.param("formant_preserve").is_some_and(|p| self.panel_value(d, def, p) >= 0.5);
        let row = Row::main(y);
        self.win_card(
            d,
            def,
            b,
            row,
            vec![
                (vec![Item::Knob("semitones", "Semitones", 2, 72.0, false), Item::Knob("cents", "Cents", 2, 72.0, false)], 14.0),
                (vec![Item::Latch("formant_preserve", if keep { "Keep" } else { "Shift" }, "Formant", 120.0, false)], 14.0),
                (vec![Item::Knob("mix", "Mix", 2, 72.0, false)], 14.0),
            ],
        );
        row.y + row.h + 16.0
    }

    /// Weave: the families, the family's styles, Reverse and Hold in the header; two cards of what
    /// is read back and how it sounds.
    pub(super) fn weave_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        use dstudio_core::builtin::weave::{FAMILIES, STYLES};
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let fmt = |id: &str| def.param(id).map_or_else(String::new, |p| p.format(val(id)));
        let left = self.header_latch(d, def, b, "hold", b.w - INSET);
        let left = Self::header_name(b, "Hold", left - 8.0, false);
        let right = Self::header_rule(b, left);
        let left = self.header_latch(d, def, b, "reverse", right);
        let left = Self::header_name(b, "Reverse", left - 8.0, false);
        let mut right = Self::header_rule(b, left);
        let per = STYLES.len() / FAMILIES.len();
        let style = (val("style").round() as usize).min(STYLES.len() - 1);
        let family = style / per;
        let styles: Vec<(&str, usize)> = (family * per..(family + 1) * per).map(|i| (STYLES[i], i)).collect();
        let families: Vec<(&str, usize)> = FAMILIES.iter().enumerate().map(|(i, name)| (*name, i * per)).collect();
        for (row, lit) in [(styles, style), (families, family * per)] {
            let labels: Vec<&str> = row.iter().map(|r| r.0).collect();
            let items: Vec<(String, bool, i32)> = row.iter().map(|(name, i)| (name.to_string(), *i == lit, *i as i32)).collect();
            right -= Builder::row_w(&labels, 2.0);
            b.pill_row(PILL_CHOICE, idx("style"), right, 7.5, &items, 2.0, true);
            right -= 12.0;
        }

        let knob = |id, name| Item::Knob(id, name, 2, 72.0, false);
        let pick = |id, name| Item::Picker(idx(id), fmt(id), name, 88.0, false);
        let row = Row::rack(y);
        let read = vec![
            (vec![knob("amount", "Amount"), knob("length", "Length")], 14.0),
            (vec![pick("time", "Time"), knob("smooth", "Smooth")], 14.0),
            (vec![pick("octaves", "Octaves"), pick("color", "Color")], 14.0),
            (vec![knob("wobble", "Wobble"), knob("wobble_rate", "Rate")], 14.0),
        ];
        self.win_card(d, def, b, row, read);
        let row = Row::rack(row.y + row.h + 12.0);
        let sound = vec![
            (vec![knob("width", "Width"), knob("tone", "Tone")], 14.0),
            (vec![knob("space", "Space"), pick("space_mode", "Mode")], 14.0),
            (vec![knob("mix", "Mix"), Item::Toggle("mix_lock", "Mix Lock", false)], 14.0),
            (vec![knob("output", "Output")], 0.0),
        ];
        self.win_card(d, def, b, row, sound);
        row.y + row.h + 16.0
    }

    /// Grains: Cloud / Rhythm and Freeze in the header; the grain card (where, how long and
    /// how often, pitch) over the sound card (texture, Character, Mix, Output). Rhythm swaps
    /// Position, Size and Density for its note, Gate, Rate and Chance.
    pub(super) fn grains_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let fmt = |id: &str| def.param(id).map_or_else(String::new, |p| p.format(val(id)));
        let x = self.header_latch(d, def, b, "freeze", b.w - INSET);
        let x = Self::header_rule(b, x);
        self.header_choice(d, def, b, "mode", x);

        let rhythm = val("mode").round() as u32 == dstudio_core::builtin::grains::RHYTHM;
        let (where_, timing) = if rhythm {
            (
                vec![
                    Item::Picker(idx("position_note"), fmt("position_note"), "Position", 72.0, false),
                    Item::Knob("spray", "Spray", 1, 62.0, false),
                    Item::Knob("drift", "Drift", 1, 62.0, false),
                ],
                vec![
                    Item::Picker(idx("rate"), fmt("rate"), "Rate", 72.0, false),
                    Item::Knob("gate", "Gate", 1, 62.0, false),
                    Item::Knob("chance", "Chance", 1, 62.0, false),
                    Item::Knob("shape", "Shape", 1, 62.0, false),
                ],
            )
        } else {
            (
                vec![
                    Item::Knob("position", "Position", 1, 62.0, false),
                    Item::Knob("spray", "Spray", 1, 62.0, false),
                    Item::Knob("drift", "Drift", 1, 62.0, false),
                ],
                vec![
                    Item::Knob("size", "Size", 1, 62.0, false),
                    Item::Knob("density", "Density", 1, 62.0, false),
                    Item::Knob("shape", "Shape", 1, 62.0, false),
                ],
            )
        };
        let row = Row::main(y);
        self.win_card(
            d,
            def,
            b,
            row,
            vec![
                (where_, 8.0),
                (timing, 8.0),
                (
                    vec![
                        Item::Knob("pitch", "Pitch", 1, 62.0, false),
                        Item::Knob("spread", "Spread", 1, 62.0, rhythm),
                        Item::Picker(idx("scale"), fmt("scale"), "Scale", 84.0, false),
                        Item::Knob("reverse", "Reverse", 1, 62.0, false),
                    ],
                    8.0,
                ),
            ],
        );
        let row2 = Row { h: 100.0, ..Row::main(row.y + row.h + 12.0) };
        self.win_card(
            d,
            def,
            b,
            row2,
            vec![
                (
                    vec![
                        Item::Knob("width", "Width", 1, 56.0, false),
                        Item::Knob("feedback", "Feedback", 1, 56.0, false),
                        Item::Knob("blur", "Blur", 1, 56.0, false),
                        Item::Knob("tone", "Tone", 1, 56.0, false),
                        Item::Knob("space", "Space", 1, 56.0, false),
                    ],
                    8.0,
                ),
                (vec![Item::Picker(idx("character"), fmt("character"), "Character", 96.0, false)], 8.0),
                (vec![Item::Knob("mix", "Mix", 1, 56.0, false), Item::Toggle("mix_lock", "Mix Lock", false)], 10.0),
                (vec![Item::Knob("output", "Output", 1, 62.0, false)], 8.0),
            ],
        );
        row2.y + row2.h + 16.0
    }

    /// A two-handle range on a line (Reverb's Filter): the span between the handles lit, each
    /// handle dragged along the line in its parameter's control range.
    fn range_canvas(&self, d: &Device, def: &'static DeviceDef, ids: (&str, &str), w: f32, accent: Color) -> PanelCanvas {
        use crate::devices_ui::canvas::{fill, stroke, white};
        let (pw, ph) = (w * Z, 28.0 * Z);
        let (x0, x1) = (6.0 * Z, pw - 6.0 * Z);
        let cy = ph / 2.0;
        let norm = |id: &str| def.param(id).map_or(0.0, |p| p.to_normalized(self.panel_value(d, def, p)));
        let (a, bx) = (x0 + norm(ids.0) * (x1 - x0), x0 + norm(ids.1) * (x1 - x0));
        let circle = |cx: f32| {
            let r = 4.5 * Z;
            format!("M{:.1} {cy:.1} a{r:.1} {r:.1} 0 1 0 {:.1} 0 a{r:.1} {r:.1} 0 1 0 {:.1} 0 Z", cx - r, 2.0 * r, -2.0 * r)
        };
        let mut paths = vec![
            stroke(format!("M{x0:.1} {cy:.1} H{x1:.1}"), white(0.15), 1.5 * Z),
            stroke(format!("M{a:.1} {cy:.1} H{bx:.1}"), accent, 1.5 * Z),
        ];
        for cx in [a, bx] {
            paths.push(fill(circle(cx), Color::from_rgb_u8(0x1c, 0x1c, 0x20)));
            paths.push(stroke(circle(cx), accent, 1.25 * Z));
        }
        let rate = 1.0 / (x1 - x0);
        let zones = [(ids.0, a), (ids.1, bx)]
            .iter()
            .map(|(id, cx)| crate::PanelZone {
                x: cx - 7.0 * Z,
                y: 0.0,
                w: 14.0 * Z,
                h: ph,
                param_x: def.index_of(id).map_or(-1, |i| i as i32),
                param_y: -1,
                rate_x: rate,
                rate_y: 0.0,
            })
            .collect();
        PanelCanvas { visible: true, w: pw, h: ph, paths: model(paths), zones: model(zones), label: "Filter".into(), ..Default::default() }
    }

    /// Echo: header (the machine's Mode menu, the machine pills), the tape strip with its
    /// heads, the tail in the display, the main card (spacing, the transport, width, mix,
    /// Throw) and a rack that shows the tail filters and ducking, or the machine's character.
    pub(super) fn echo_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let fmt = |id: &str| def.param(id).map_or_else(String::new, |p| p.format(val(id)));
        let machine = (val("machine").round() as usize).min(2);
        let mut x = self.header_choice(d, def, b, "machine", b.w - INSET);
        x = Self::header_rule(b, x);
        let mode = ["mode_loop", "combo_drum", "mode_cartridge"][machine];
        let label = fmt(mode);
        let pw = pill_w(&label) + 14.0;
        b.pill(PILL_PICKER, idx(mode), 0, x - pw / 2.0, 9.5, 0.0, &label, false);
        let lw = crate::text_measure::value_width("Mode") * 1.15 + 6.0;
        b.texts.push(PanelText {
            x: (x - pw - 8.0 - lw) * Z,
            y: 13.5 * Z,
            w: lw * Z,
            h: 16.0 * Z,
            text: s("Mode"),
            color: Color::from_argb_u8(0xb3, 0xe5, 0xe5, 0xe8),
            size: 12.0 * Z,
            weight: 600,
            align: 2,
        });

        // The tape strip: the machine's name, the Character latch and the heads on the tape.
        let character = self.devices.wins.section.get(&d.id).copied().unwrap_or(0) == 1;
        b.rect(BOX_DISPLAY, INSET, 52.0, b.w - 2.0 * INSET, 96.0);
        b.pill(PILL_GHOST_LATCH, ACT_SECTION, if character { 0 } else { 1 }, b.w - INSET - 86.0, 58.0, 77.8, "Character", character);
        let mut strip = self.echo_tape_canvas(d, def, b.w - 2.0 * INSET, accent_of(b));
        strip.x = INSET * Z;
        strip.y = 52.0 * Z;
        b.square = strip;

        let heads = ["heads_machine", "heads"];
        let row = Row::main(y);
        self.win_card(
            d,
            def,
            b,
            row,
            vec![
                (
                    vec![
                        Item::Picker(idx("spacing"), fmt("spacing"), "Spacing", 88.0, false),
                        Item::Knob("spacing_morph", "Morph", 1, 60.0, false),
                        Item::Picker(idx(heads[1]), fmt(heads[1]), "Heads", 88.0, false),
                    ],
                    10.0,
                ),
                (
                    vec![
                        Item::Knob("motor", "Motor", 2, 64.0, false),
                        Item::Knob("intensity", "Intensity", 2, 64.0, false),
                        Item::Knob("generations", "Generations", 2, 72.0, false),
                        Item::Knob("swell", "Smear", 1, 60.0, false),
                    ],
                    10.0,
                ),
                (vec![Item::Knob("width", "Width", 1, 60.0, false), Item::Knob("mix", "Mix", 2, 64.0, false)], 10.0),
                (vec![Item::Momentary("throw", "Tap", "Throw", 64.0)], 10.0),
            ],
        );
        let rack = Row::rack(row.y + row.h + 12.0);
        let clusters = if character {
            vec![
                (vec![Item::Knob("input_drive", "Input", 1, 60.0, false), Item::Knob("rec_level", "Rec Level", 1, 60.0, false)], 10.0),
                (vec![Item::Knob("tone_bass", "Bass", 1, 60.0, false), Item::Knob("tone_treble", "Treble", 1, 60.0, false)], 10.0),
                (
                    vec![
                        Item::Knob("art_hiss", "Hiss", 1, 60.0, false),
                        Item::Knob("art_wf", "Wow & Flutter", 1, 84.0, false),
                        Item::Knob("art_splice", "Splice", 1, 60.0, false),
                        Item::Knob("art_bias", "Bias", 1, 60.0, false),
                        Item::Knob("art_scrape", "Scrape", 1, 60.0, false),
                    ],
                    10.0,
                ),
                (vec![Item::ToggleW("spring_on", "Spring", 56.0), Item::Knob("spring", "Amount", 1, 60.0, false)], 10.0),
            ]
        } else {
            let tail = val("tail_on") < 0.5;
            let duck = val("duck_on") < 0.5;
            vec![
                (
                    vec![
                        Item::ToggleW("tail_on", "Tail", 56.0),
                        Item::Knob("tail_hp_l", "HP Left", 1, 60.0, tail),
                        Item::Knob("tail_lp_l", "LP Left", 1, 60.0, tail),
                        Item::Knob("tail_hp_r", "HP Right", 1, 60.0, tail),
                        Item::Knob("tail_lp_r", "LP Right", 1, 60.0, tail),
                    ],
                    6.0,
                ),
                (
                    vec![
                        Item::ToggleW("duck_on", "Duck", 56.0),
                        Item::Knob("duck_amount", "Amount", 1, 60.0, duck),
                        Item::Knob("duck_thresh", "Threshold", 2, 64.0, duck),
                        Item::Knob("duck_attack", "Attack", 1, 60.0, duck),
                        Item::Knob("duck_release", "Release", 1, 60.0, duck),
                        Item::Picker(idx("duck_key"), fmt("duck_key"), "Key", 76.0, duck),
                        Item::ToggleW("duck_fb_only", "FB Only", 56.0),
                    ],
                    6.0,
                ),
            ]
        };
        self.win_card(d, def, b, rack, clusters);
        rack.y + rack.h + 16.0
    }

    /// Echo's tape strip: the machine's name over the tape, the erase and record heads at its
    /// start and each playback head at its distance (lit while it plays).
    fn echo_tape_canvas(&self, d: &Device, def: &'static DeviceDef, w: f32, accent: Color) -> PanelCanvas {
        use crate::devices_ui::canvas::{fill, stroke, text, white};
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let machine = (val("machine").round() as usize).min(2);
        let spec = dstudio_core::builtin::echo::MACHINE_SPECS[machine];
        let pic = self.echo_picture(d, def);
        let (pw, ph) = (w * Z, 96.0 * Z);
        let mut paths = Vec::new();
        let mut texts = vec![text(16.0 * Z, 13.0 * Z, 200.0 * Z, dstudio_core::builtin::echo::MACHINES[machine], white(0.75), 12.0 * Z, 0)];
        // The tape: a long capsule.
        let (x0, x1, ty, th) = (20.0 * Z, pw - 16.0 * Z, 56.0 * Z, 28.0 * Z);
        let r = th / 2.0;
        paths.push(stroke(
            format!(
                "M{:.1} {ty:.1} H{:.1} A{r:.1} {r:.1} 0 0 1 {:.1} {:.1} H{:.1} A{r:.1} {r:.1} 0 0 1 {:.1} {ty:.1} Z",
                x0 + r,
                x1 - r,
                x1 - r,
                ty + th,
                x0 + r,
                x0 + r
            ),
            white(0.45),
            1.0,
        ));
        let rec_x = 68.0 * Z;
        let far = spec.heads_mm.iter().chain(pic.heads.iter().map(|h| &h.mm)).fold(1.0f32, |m, v| m.max(*v));
        let x_of = |mm: f32| rec_x + mm / (far * 1.25) * (x1 - 40.0 * Z - rec_x);
        let head = |x: f32, lit: bool, color: Color, paths: &mut Vec<_>| {
            let rect = format!("M{:.1} {:.1} h{:.1} v{:.1} h{:.1} Z", x - 3.0 * Z, ty - 10.0 * Z, 6.0 * Z, 20.0 * Z, -6.0 * Z);
            if lit {
                paths.push(fill(rect, color));
            } else {
                paths.push(stroke(rect, white(0.5), 1.0));
            }
        };
        let erase_x = rec_x - 30.0 * Z;
        head(erase_x, false, white(0.9), &mut paths);
        head(rec_x, true, white(0.9), &mut paths);
        texts.push(text(erase_x - 20.0 * Z, ty - 18.0 * Z, 40.0 * Z, "Erase", white(0.4), 9.0 * Z, 1));
        texts.push(text(rec_x - 20.0 * Z, ty - 18.0 * Z, 40.0 * Z, "Rec", white(0.4), 9.0 * Z, 1));
        for (i, h) in pic.heads.iter().enumerate() {
            let x = x_of(h.mm);
            head(x, h.on, accent, &mut paths);
            texts.push(text(
                x - 20.0 * Z,
                ty - 18.0 * Z,
                40.0 * Z,
                format!("{}", i + 1),
                if h.on { accent } else { white(0.4) },
                9.0 * Z,
                1,
            ));
        }
        PanelCanvas { visible: true, w: pw, h: ph, paths: model(paths), texts: model(texts), label: "Tape".into(), ..Default::default() }
    }

    /// Delay band picker menu rows (panel-menu code MENU_DELAY_BAND).
    pub(crate) fn win_delay_band_rows(&self, device: DeviceId) -> crate::devices_ui::modulation::MenuRows {
        let cur = self.delay_band(device);
        dstudio_core::builtin::delay::BANDS
            .iter()
            .enumerate()
            .map(|(i, (name, ..))| {
                let pick = Some(crate::devices::MenuPick::Window(device, ACT_DELAY_BAND, i as i32));
                (name.to_string(), if i == cur { "\u{2713}".to_string() } else { String::new() }, pick, false)
            })
            .collect()
    }
}
