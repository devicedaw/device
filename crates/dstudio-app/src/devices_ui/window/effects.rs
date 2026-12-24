//! Windows of the remaining effects: waveshapers, Utility, Spectrum, Tuner, the repair tools,
//! Trance Gate, Widener, Shaper, LFO and Pitch Corrector.

use super::{
    ACT_HOLD, ACT_SPEC_RESET, BOX_CARD, BOX_DISPLAY, Builder, INSET, Item, Kit, MENU_TRIGGER, PILL_GHOST, PILL_GHOST_LATCH, Row, TEXT,
    TG_DISPLAY_X, accent_of, kit, pill_w,
};
use crate::PanelText;
use crate::controller::Controller;
use crate::devices_ui::model;
use crate::devices_ui::panel::{Z, sidechain_name};
use dstudio_core::Device;
use dstudio_core::builtin::DeviceDef;
use slint::Color;

impl Controller {
    /// Waveshapers and the Bit Crusher: one card under the display. Distortion: Drive and
    /// Bias, the Mode pills, Tone, then Gain, Mix and Output. Tape Saturation: Drive and
    /// Compression, Mode, Warmth and Noise, Mix and Output. Soft Clipper: Input and Ceiling,
    /// Shape and Softness, Gain Match, Mix and Output. Bit Crusher (its card under the
    /// display only, the meters running beside it): Bit Depth, Dither, Downsample and
    /// Jitter, Mix.
    pub(super) fn wave_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let pills = |id: &str| -> Vec<(&'static str, f32)> {
            def.param(id).map_or_else(Vec::new, |p| p.choices.iter().enumerate().map(|(i, c)| (*c, i as f32)).collect())
        };
        let knob = |id, name, size, w| Item::Knob(id, name, size, w, false);
        let row = Row::main(y);
        let clusters = match def.id {
            "distortion" => vec![
                (vec![knob("drive", "Drive", 2, 70.0), knob("bias", "Bias", 1, 52.0)], 8.0),
                (vec![Item::Pills("mode", pills("mode"), "Mode", 268.0)], 8.0),
                (vec![knob("tone", "Tone", 1, 52.0)], 8.0),
                (vec![knob("output", "Gain", 1, 62.0), knob("mix", "Mix", 1, 52.0), knob("output_gain", "Output", 1, 62.0)], 8.0),
            ],
            "tapesaturation" => vec![
                (vec![knob("drive", "Drive", 2, 70.0), knob("compression", "Compression", 1, 76.0)], 8.0),
                (vec![Item::Pills("mode", pills("mode"), "Mode", 224.0)], 8.0),
                (vec![knob("warmth", "Warmth", 1, 76.0), knob("noise", "Noise", 1, 76.0)], 8.0),
                (vec![knob("mix", "Mix", 1, 76.0), knob("output_gain", "Output", 1, 76.0)], 8.0),
            ],
            "soft-clipper" => vec![
                (vec![knob("input", "Input", 2, 64.0), knob("ceiling", "Ceiling", 2, 64.0)], 12.0),
                (vec![Item::Pills("shape", pills("shape"), "Shape", 184.0), knob("softness", "Softness", 1, 62.0)], 24.0),
                (
                    vec![
                        Item::ToggleW("gain_match", "Gain Match", 72.0),
                        knob("mix", "Mix", 1, 62.0),
                        knob("output_gain", "Output", 1, 62.0),
                    ],
                    14.0,
                ),
            ],
            "declipper" => vec![
                (vec![knob("threshold", "Threshold", 2, 76.0), knob("ceiling", "Ceiling", 2, 76.0)], 8.0),
                (vec![Item::Pills("oversampling", pills("oversampling"), "Oversampling", 130.0)], 8.0),
                (vec![knob("mix", "Mix", 1, 62.0)], 8.0),
            ],
            _ => vec![
                (vec![knob("bitdepth", "Bit Depth", 2, 70.0)], 8.0),
                (
                    vec![knob("dither", "Dither", 1, 76.0), knob("downsample", "Downsample", 1, 76.0), knob("jitter", "Jitter", 1, 76.0)],
                    14.0,
                ),
                (vec![knob("mix", "Mix", 1, 76.0)], 8.0),
            ],
        };
        // The Bit Crusher's card ends under the display, its meters running down beside it.
        let full = b.w;
        if def.id == "bitcrusher" {
            b.w = kit(def).display.2 + 2.0 * INSET;
        }
        self.win_card(d, def, b, row, clusters);
        b.w = full;
        row.y + row.h + 16.0
    }

    /// Utility: three cards in the face's left part, each its controls centred: Channel
    /// Mode and the two phase switches; Width, Mono, Bass Mono with its frequency and
    /// Listen; Gain, Balance, Mute and DC Filter.
    pub(super) fn utility_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) -> f32 {
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let label = |id: &str| def.param(id).map_or_else(String::new, |p| p.format(self.panel_value(d, def, p)));
        let knob = |id, name, size, w, inert| Item::Knob(id, name, size, w, inert);
        let full = b.w;
        b.w = kit(def).display.2 + 2.0 * INSET;
        let bass = val("bass_mono") >= 0.5;
        let rows = [
            (
                Row { y: 60.0, h: 96.0, dial: 28.0, value: 45.0, pill: 11.0, picker: 11.0 },
                vec![
                    Item::Picker(idx("channel_mode"), label("channel_mode"), "Channel Mode", 116.0, false),
                    Item::ToggleW("phase_l", "Phase L", 100.0),
                    Item::ToggleW("phase_r", "Phase R", 56.0),
                ],
            ),
            (
                Row { y: 168.0, h: 112.0, dial: 29.0, value: 54.0, pill: 27.0, picker: 27.0 },
                vec![
                    knob("width", "Width", 1, 78.0, false),
                    Item::ToggleW("mono", "Mono", 78.0),
                    Item::ToggleW("bass_mono", "Bass Mono", 106.0),
                    knob("bass_mono_freq", "Frequency", 1, 52.0, !bass),
                    Item::Latch("bass_mono_audition", "Listen", "Audition", 120.0, !bass),
                ],
            ),
            (
                Row { y: 292.0, h: 118.0, dial: 32.0, value: 59.0, pill: 35.0, picker: 35.0 },
                vec![
                    knob("gain", "Gain", 2, 81.0, false),
                    knob("balance", "Balance", 1, 87.0, false),
                    Item::ToggleW("mute", "Mute", 92.0),
                    Item::ToggleW("dc_filter", "DC Filter", 64.0),
                ],
            ),
        ];
        for (row, items) in rows {
            self.win_card(d, def, b, row, vec![(items, 0.0)]);
        }
        b.w = full;
        700.0
    }

    /// Spectrum: header (View pills, Reset and Hold view, History and Color), the analyser
    /// in the display (the Split view's spectrogram in a well of its own below the 2D
    /// part), and one card: FFT, Window, Channel | Slope, Ceiling, Range | Smoothing,
    /// Averaging, Peak Hold, Decay.
    pub(super) fn spectrum_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let label = |id: &str| def.param(id).map_or_else(String::new, |p| p.format(self.panel_value(d, def, p)));
        let mode = val("display_mode").round() as i32;
        let mut x = self.header_choice(d, def, b, "display_mode", b.w - INSET);
        x = Self::header_rule(b, x);
        let rw = pill_w("Reset") + 4.0;
        b.pill(PILL_GHOST, ACT_SPEC_RESET, 0, x - rw, 10.5, rw, "Reset", false);
        x -= rw + 10.0 + 77.5;
        b.pill(PILL_GHOST_LATCH, ACT_HOLD, 0, x, 10.5, 77.5, "Hold view", self.win_held(d.id));
        x = Self::header_rule(b, x);
        x = self.header_picker(d, def, b, "history_depth", "History", x, mode == crate::devices_ui::window_spectrum::MODE_2D);
        self.header_picker(d, def, b, "color_scheme", "Color", x - 24.0, false);
        // Split: the 2D part in the display, the spectrogram in its own well below.
        if mode == crate::devices_ui::window_spectrum::MODE_SPLIT {
            let k = kit(def);
            if let Some(bx) = b.boxes.iter_mut().find(|bx| bx.kind == BOX_DISPLAY) {
                bx.h = (k.plot.1 + crate::devices_ui::window_spectrum::SPLIT_GRAM_Y - 16.0) * Z;
            }
        }
        let row = Row::main(y);
        self.win_card(
            d,
            def,
            b,
            row,
            vec![
                (
                    vec![
                        Item::Picker(idx("fft_size"), label("fft_size"), "FFT", 104.0, false),
                        Item::Picker(idx("window"), label("window"), "Window", 104.0, false),
                        Item::Picker(idx("channel_mode"), label("channel_mode"), "Channel", 104.0, false),
                    ],
                    0.0,
                ),
                (
                    vec![
                        Item::Knob("slope", "Slope", 2, 70.0, false),
                        Item::Knob("db_ceiling", "Ceiling", 2, 70.0, false),
                        Item::Knob("db_range", "Range", 2, 70.0, false),
                    ],
                    4.0,
                ),
                (
                    vec![
                        Item::Knob("smoothing", "Smoothing", 1, 76.0, false),
                        Item::Knob("averaging", "Averaging", 1, 76.0, false),
                        Item::Picker(idx("peak_hold"), label("peak_hold"), "Peak Hold", 90.0, false),
                        Item::Knob("decay", "Decay", 1, 70.0, false),
                    ],
                    4.0,
                ),
            ],
        );
        row.y + row.h + 16.0
    }

    /// Tuner: a short card: Tuning and Reference, then Mute Output.
    pub(super) fn tuner_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let label = |id: &str| def.param(id).map_or_else(String::new, |p| p.format(self.panel_value(d, def, p)));
        let row = Row { y, h: 68.0, dial: 20.0, value: 17.0, pill: 4.0, picker: 4.0 };
        self.win_card(
            d,
            def,
            b,
            row,
            vec![
                (
                    vec![
                        Item::Picker(idx("tuning"), label("tuning"), "Tuning", 124.0, false),
                        Item::Picker(idx("reference"), label("reference"), "Reference", 124.0, false),
                    ],
                    0.0,
                ),
                (vec![Item::ToggleW("mute_output", "Mute Output", 96.0)], 0.0),
            ],
        );
        row.y + row.h + 16.0
    }

    /// De-Esser, De-Hummer and De-Noiser: one card with every control (the De-Esser's Listen
    /// switch in a cluster of its own).
    pub(super) fn repair_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let listen = || Item::Pills("listen", vec![("Off", 0.0), ("On", 1.0)], "Listen", 96.0);
        let knob = |id, name, size, w| Item::Knob(id, name, size, w, false);
        let row = Row::main(y);
        let clusters = match def.id {
            "deesser" => vec![
                (
                    vec![
                        knob("frequency", "Frequency", 2, 86.0),
                        knob("bandwidth", "Bandwidth", 2, 86.0),
                        knob("threshold", "Threshold", 1, 76.0),
                        knob("reduction", "Reduction", 1, 76.0),
                        knob("mix", "Mix", 1, 76.0),
                    ],
                    0.0,
                ),
                (vec![listen()], 0.0),
            ],
            "dehummer" => vec![
                (
                    vec![
                        knob("frequency", "Frequency", 2, 86.0),
                        knob("num_harmonics", "Harmonics", 2, 86.0),
                        knob("notch_width", "Q", 1, 66.0),
                        knob("depth", "Depth", 1, 66.0),
                        knob("mix", "Mix", 1, 66.0),
                    ],
                    0.0,
                ),
                (vec![listen()], 0.0),
            ],
            _ => vec![
                (
                    vec![
                        knob("threshold", "Threshold", 2, 86.0),
                        knob("reduction", "Reduction", 2, 86.0),
                        knob("frequency_smoothing", "Freq Smooth", 1, 92.0),
                        knob("attack", "Attack", 1, 92.0),
                        knob("release", "Release", 1, 92.0),
                        knob("mix", "Mix", 1, 92.0),
                    ],
                    0.0,
                ),
                (vec![listen()], 0.0),
            ],
        };
        self.win_card(d, def, b, row, clusters);
        row.y + row.h + 16.0
    }

    /// Trance Gate: the ring panel down the left; under the envelope, one card with the
    /// envelope's Attack, Decay, Sustain and Release, Swing, and Mix.
    pub(super) fn trance_gate_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let knob = |id, name| Item::Knob(id, name, 1, 62.0, false);
        let row = Row { y, h: 100.0, dial: 26.0, value: 52.0, pill: 28.0, picker: 44.0 };
        b.rect(BOX_CARD, INSET, 56.0, TG_DISPLAY_X - INSET - 14.0, row.y + row.h - 56.0);
        b.left = TG_DISPLAY_X;
        self.win_card(
            d,
            def,
            b,
            row,
            vec![
                (vec![knob("attack", "Attack"), knob("decay", "Decay"), knob("sustain", "Sustain"), knob("release", "Release")], 0.0),
                (vec![knob("swing", "Swing")], 0.0),
                (vec![knob("mix", "Mix")], 0.0),
            ],
        );
        b.left = INSET;
        row.y + row.h + 16.0
    }

    /// Stereo Widener: one card under the display: Width and Low Cut, Mid and Side Gain, Mix.
    pub(super) fn widener_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let knob = |id, name, size, w| Item::Knob(id, name, size, w, false);
        let full = b.w;
        b.w = kit(def).display.2 + 2.0 * INSET;
        let row = Row::main(y);
        self.win_card(
            d,
            def,
            b,
            row,
            vec![
                (vec![knob("width2", "Width", 2, 76.0), knob("lowcut", "Low Cut", 2, 76.0)], 10.0),
                (vec![knob("midgain", "Mid Gain", 1, 76.0), knob("sidegain", "Side Gain", 1, 76.0)], 2.0),
                (vec![knob("mix", "Mix", 2, 76.0)], 10.0),
            ],
        );
        b.w = full;
        row.y + row.h + 16.0
    }

    /// Shaper: the shown lane's Rate and Depth, the trigger's Threshold (inert while synced),
    /// then Mix and Output.
    pub(super) fn shaper_lanes_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        use dstudio_core::builtin::shaper as sh;
        let val = |i: usize| def.params.get(i).map_or(0.0, |p| self.panel_value(d, def, p));
        let base = sh::lane_base(self.shaper_lane(d.id));
        let rate = &def.params[base + sh::RATE];
        let synced = val(def.index_of("trigger").unwrap_or(0)) < 0.5;
        let row = Row::main(y);
        self.win_card(
            d,
            def,
            b,
            row,
            vec![
                (
                    vec![
                        Item::Picker((base + sh::RATE) as i32, rate.format(val(base + sh::RATE)), "Rate", 72.0, false),
                        Item::Knob(def.params[base + sh::DEPTH].id, "Depth", 2, 72.0, false),
                    ],
                    14.0,
                ),
                (vec![Item::Knob("threshold", "Threshold", 2, 84.0, synced)], 14.0),
                (vec![Item::Knob("mix", "Mix", 2, 72.0, false), Item::Knob("output", "Output", 2, 72.0, false)], 14.0),
            ],
        );
        row.y + row.h + 16.0
    }

    /// Ducker: Length and the Trigger in the header; Mix and Shift, then the band that ducks, the
    /// key that starts it (inert while synced), Smooth and Output.
    pub(super) fn ducker_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let left = Self::header_menu(b, MENU_TRIGGER, &self.trigger_source(d, def), "Trigger", b.w - INSET, false);
        let right = Self::header_rule(b, left);
        self.header_choice(d, def, b, "length", right);
        let (full, synced) = (val("band") < 0.5, val("trigger") < 0.5);
        let row = Row::main(y);
        self.win_card(
            d,
            def,
            b,
            row,
            vec![
                (vec![Item::Knob("mix", "Mix", 2, 62.0, false), Item::Knob("shift", "Shift", 2, 62.0, false)], 14.0),
                (
                    vec![
                        Item::Pills("band", vec![("Full", 0.0), ("Lows", 1.0)], "Band", 86.0),
                        Item::Knob("split", "Split", 2, 62.0, full),
                        Item::Toggle("listen", "Listen", full),
                    ],
                    14.0,
                ),
                (
                    vec![
                        Item::PillsDim("key_band", vec![("Full", 0.0), ("Lows", 1.0), ("Highs", 2.0)], "Key", 136.0, synced),
                        Item::Knob("threshold", "Threshold", 2, 72.0, synced),
                        Item::Toggle("loop", "Loop", synced),
                    ],
                    14.0,
                ),
                (vec![Item::Toggle("smooth", "Smooth", false)], 0.0),
                (vec![Item::Knob("output", "Output", 2, 62.0, false)], 0.0),
            ],
        );
        row.y + row.h + 16.0
    }

    /// Carve: Speed, Listen and the track to make room for in the header; Amount and Range, Focus,
    /// the two limits and the Output below.
    pub(super) fn carve_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let source = d.sidechain.map_or("None", |t| self.project().track(t).map_or("Removed", |t| t.name.as_str()));
        let left = Self::header_menu(b, -1, source, sidechain_name(def), b.w - INSET, false);
        let right = Self::header_rule(b, left);
        let left = self.header_latch(d, def, b, "listen", right);
        let left = Self::header_name(b, "Listen", left - 8.0, false);
        let right = Self::header_rule(b, left);
        self.header_choice(d, def, b, "speed", right);
        let row = Row::main(y);
        let knob = |id, name| Item::Knob(id, name, 2, 72.0, false);
        let clusters = vec![
            (vec![knob("amount", "Amount"), knob("range", "Range")], 14.0),
            (vec![knob("focus", "Focus")], 0.0),
            (vec![knob("low_limit", "Low Limit"), knob("high_limit", "High Limit")], 14.0),
            (vec![knob("output", "Output")], 0.0),
        ];
        self.win_card(d, def, b, row, clusters);
        row.y + row.h + 16.0
    }

    /// Voice Shifter: Mode and Link in the header; Pitch, Formant, Air and Mix below.
    pub(super) fn voice_shifter_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let left = self.header_latch(d, def, b, "link", b.w - INSET);
        let left = Self::header_name(b, "Link", left - 8.0, false);
        let right = Self::header_rule(b, left);
        self.header_choice(d, def, b, "mode", right);
        let row = Row::rack(y);
        let knob = |id, name| Item::Knob(id, name, 2, 62.0, false);
        let clusters = vec![
            (vec![knob("pitch", "Pitch")], 0.0),
            (vec![knob("formant", "Formant")], 0.0),
            (vec![knob("air", "Air"), knob("mix", "Mix")], 14.0),
        ];
        // The meters stand beside the dials too, down the whole window.
        let full = b.w;
        b.w = kit(def).display.2 + 2.0 * INSET;
        self.win_card(d, def, b, row, clusters);
        b.w = full;
        row.y + row.h + 16.0
    }

    /// LFO: the wave (two cycles, the live position dotted; drag sideways for Rate, up or
    /// down for Depth) across the display, captioned with the shape and the cycle length,
    /// over Shape, Timebase, Rate, Phase and Depth.
    pub(super) fn lfo_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, k: &Kit, y: f32) -> f32 {
        use slint::Model;
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let fmt = |id: &str| def.param(id).map_or_else(String::new, |p| p.format(val(id)));
        let sync = val("sync") >= 0.5;
        let rate = if sync { "rateSync" } else { "rate" };
        let (dx, dy, dw, dh) = k.display;
        let (l, t, r, bt) = k.plot;
        let mut wave = self.lfo_window_wave(d, def, (dw - l - r) * Z, (dh - t - bt) * Z, accent_of(b));
        wave.x = (dx + l) * Z;
        wave.y = (dy + t) * Z;
        let cy = -(t - 12.0) * Z;
        let cycle = if sync { format!("{} per cycle", fmt("rateSync")) } else { fmt("rate") };
        let mut texts: Vec<PanelText> = wave.texts.iter().collect();
        texts.push(crate::devices_ui::canvas::text(0.0, cy, 60.0 * Z, "Shape", Color::from_argb_u8(0x8c, 0xe5, 0xe5, 0xe8), 12.0 * Z, 0));
        let shape = fmt("shape");
        let at = (crate::text_measure::value_width("Shape") + 12.0) * Z;
        texts.push(crate::devices_ui::canvas::text(at, cy, 200.0 * Z, shape.clone(), TEXT, 13.0 * Z, 0));
        let at = at + (crate::text_measure::value_width(&shape) + 16.0) * Z;
        texts.push(crate::devices_ui::canvas::text(at, cy, 200.0 * Z, cycle, Color::from_argb_u8(0xb3, 0xe5, 0xe5, 0xe8), 11.0 * Z, 0));
        wave.texts = model(texts);
        b.square = wave;
        let row = Row::main(y);
        self.win_card(
            d,
            def,
            b,
            row,
            vec![
                (
                    vec![
                        Item::Picker(idx("shape"), fmt("shape"), "Shape", 118.0, false),
                        Item::Pills("sync", vec![("Free", 0.0), ("Sync", 1.0)], "Timebase", 108.0),
                    ],
                    14.0,
                ),
                (vec![Item::Knob(rate, "Rate", 2, 72.0, false), Item::Knob("phase", "Phase", 2, 72.0, false)], 14.0),
                (vec![Item::Knob("depth", "Depth", 2, 72.0, false)], 14.0),
            ],
        );
        row.y + row.h + 16.0
    }

    /// Pitch Corrector: Follow, Key and Scale (the Key picker inert while the project's key is
    /// followed), then Speed, Retune Speed and Humanize, then Mix.
    pub(super) fn pitch_corrector_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let fmt = |id: &str| def.param(id).map_or_else(String::new, |p| p.format(val(id)));
        let row = Row::main(y);
        self.win_card(
            d,
            def,
            b,
            row,
            vec![
                (
                    vec![
                        Item::Pills("key_follow", vec![("Manual", 0.0), ("Project", 1.0)], "Follow", 136.0),
                        Item::Picker(idx("key"), fmt("key"), "Key", 56.0, val("key_follow") >= 0.5),
                        Item::Pills("scale", vec![("Chromatic", 0.0), ("Major", 1.0), ("Minor", 2.0)], "Scale", 210.0),
                    ],
                    16.0,
                ),
                (
                    vec![
                        Item::Knob("speed", "Speed", 2, 72.0, false),
                        Item::Knob("retune_speed_ms", "Retune Speed", 2, 96.0, false),
                        Item::Knob("humanize", "Humanize", 1, 72.0, false),
                    ],
                    14.0,
                ),
                (vec![Item::Knob("mix", "Mix", 2, 72.0, false)], 14.0),
            ],
        );
        row.y + row.h + 16.0
    }
}
