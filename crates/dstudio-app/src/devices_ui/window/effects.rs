//! Windows of the remaining effects: waveshapers, Utility, Spectrum, Tuner, the repair tools,
//! Trance Gate, Widener, Shaper, LFO and Pitch Corrector.

use super::controls::{Head, knob, switch};
use super::dynamics::{TRACK_MENU_W, labels};
use super::{
    ACT_HOLD, ACT_SPEC_RESET, BOX_CARD, BOX_DISPLAY, Builder, INSET, Item, Kit, MENU_TRIGGER, Menu, PILL_CHOICE, TEXT, TG_DISPLAY_X, kit,
};
use crate::PanelText;
use crate::controller::Controller;
use crate::devices_ui::model;
use crate::devices_ui::panel::{Z, sidechain_name};
use dstudio_core::Device;
use dstudio_core::builtin::DeviceDef;
use slint::Color;

impl Controller {
    /// Waveshapers and the Bit Crusher: the mode in the header, one card under the display.
    pub(super) fn wave_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let out = || vec![knob("mix", "Mix"), knob("output_gain", "Output")];
        let (header, clusters) = match def.id {
            "distortion" => (
                vec![vec![Head::Choice("mode", "Mode")]],
                vec![
                    vec![knob("drive", "Drive"), knob("bias", "Bias")],
                    vec![knob("tone", "Tone")],
                    vec![knob("output", "Gain"), knob("mix", "Mix"), knob("output_gain", "Output")],
                ],
            ),
            "tapesaturation" => (
                vec![vec![Head::Choice("mode", "Mode")]],
                vec![
                    vec![knob("drive", "Drive"), knob("compression", "Compression")],
                    vec![knob("warmth", "Warmth"), knob("noise", "Noise")],
                    out(),
                ],
            ),
            "soft-clipper" => (
                vec![vec![Head::Choice("shape", "Shape")], vec![Head::Switch("gain_match", "Gain Match")]],
                vec![vec![knob("input", "Input"), knob("ceiling", "Ceiling")], vec![knob("softness", "Softness")], out()],
            ),
            "declipper" => (
                vec![vec![Head::Choice("oversampling", "Oversampling")]],
                vec![vec![knob("threshold", "Threshold"), knob("ceiling", "Ceiling")], vec![knob("mix", "Mix")]],
            ),
            _ => (
                vec![vec![Head::Switch("smooth", "Smooth")]],
                vec![
                    vec![knob("bitdepth", "Bit Depth")],
                    vec![knob("dither", "Dither"), knob("downsample", "Downsample"), knob("jitter", "Jitter")],
                    out(),
                ],
            ),
        };
        self.win_header(d, def, b, header);
        self.win_card(d, def, b, 26.0, clusters);
    }

    /// Utility: three cards, each its controls centred: Channel Mode and the two phase
    /// switches; Width, Mono, Bass Mono with its frequency and Audition; Gain, Balance, Mute
    /// and DC Filter.
    pub(super) fn utility_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let off = def.param("bass_mono").is_none_or(|p| self.panel_value(d, def, p) < 0.5);
        // (card top, height, where its controls' row starts)
        let cards = [
            (60.0, 96.0, 50.0, vec![Item::Picker(self.menu(d, def, "channel_mode"), "Channel Mode", false)]),
            (168.0, 112.0, 174.0, vec![knob("width", "Width"), switch("mono", "Mono")]),
            (292.0, 112.0, 298.0, vec![knob("gain", "Gain"), knob("balance", "Balance")]),
        ];
        let rest = [
            vec![switch("phase_l", "Phase L"), switch("phase_r", "Phase R")],
            vec![
                switch("bass_mono", "Bass Mono"),
                Item::Knob("bass_mono_freq", "Frequency", off),
                Item::Switch("bass_mono_audition", "Audition", off),
            ],
            vec![switch("mute", "Mute"), switch("dc_filter", "DC Filter")],
        ];
        for ((y, h, row, mut items), rest) in cards.into_iter().zip(rest) {
            b.rect(BOX_CARD, b.left, y, b.right - b.left, h);
            // The two halves stand further apart than the controls of each.
            items.push(Item::Picture(0.0));
            items.extend(rest);
            self.win_row(d, def, b, row, UTILITY_GAP, vec![items]);
        }
    }

    /// Spectrum: colours and history, the held picture and Reset, the view in the header; the
    /// analysis, the scale and the ballistics below.
    pub(super) fn spectrum_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        use crate::devices_ui::window_spectrum::{MODE_2D, MODE_SPLIT, SPLIT_GRAM_Y};
        let mode = def.param("display_mode").map_or(0, |p| self.panel_value(d, def, p).round() as i32);
        let header = vec![
            vec![
                Head::NamedMenu(self.menu(d, def, "color_scheme"), "Color", false),
                Head::NamedMenu(self.menu(d, def, "history_depth"), "History", mode == MODE_2D),
            ],
            vec![Head::ActSwitch(ACT_HOLD, self.win_held(d.id), "Hold view"), Head::Button(ACT_SPEC_RESET, "Reset")],
            vec![Head::Choice("display_mode", "")],
        ];
        self.win_header(d, def, b, header);
        // Split: the 2D part in the display, the spectrogram in its own well below.
        if mode == MODE_SPLIT
            && let Some(bx) = b.boxes.iter_mut().find(|bx| bx.kind == BOX_DISPLAY)
        {
            bx.h = (kit(def).plot.1 + SPLIT_GRAM_Y - 16.0) * Z;
        }
        let pick = |id, name| Item::Picker(self.menu(d, def, id), name, false);
        // As wide as the usual choices; the longest name is wider.
        let window = self.menu(d, def, "window").at_least("Blackman");
        let clusters = vec![
            vec![pick("fft_size", "FFT"), Item::Picker(window, "Window", false), pick("channel_mode", "Channel")],
            vec![knob("slope", "Slope"), knob("db_ceiling", "Ceiling"), knob("db_range", "Range")],
            vec![knob("smoothing", "Smoothing"), knob("averaging", "Averaging"), pick("peak_hold", "Peak Hold"), knob("decay", "Decay")],
        ];
        self.win_card(d, def, b, 14.0, clusters);
    }

    /// Tuner: Tuning, Reference and Mute in the header; the display fills the window.
    pub(super) fn tuner_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let menu = |id, name| vec![Head::Menu(self.menu(d, def, id), name, 0.0, false)];
        let header = vec![menu("tuning", "Tuning"), menu("reference", "Reference"), vec![Head::Switch("mute_output", "Mute")]];
        self.win_header(d, def, b, header);
    }

    /// The De-Hummer's mains pills: they set Frequency, which reaches the odd hums in between.
    fn mains(&self, d: &Device, def: &'static DeviceDef) -> Head {
        let hz = def.param("frequency").map_or(0.0, |p| self.panel_value(d, def, p));
        let index = def.index_of("frequency").map_or(-1, |i| i as i32);
        let items = [50.0, 60.0].iter().enumerate().map(|(i, v)| (format!("{v:.0} Hz"), (hz - v).abs() < 0.05, i as i32)).collect();
        Head::Pills(PILL_CHOICE, index, items, "Mains", 2.0)
    }

    /// De-Esser, De-Hummer and De-Noiser: Listen in the header, one card with every control.
    pub(super) fn repair_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let listen = vec![Head::Switch("listen", "Listen")];
        let (header, controls) = match def.id {
            "deesser" => (
                vec![listen],
                vec![
                    knob("frequency", "Frequency"),
                    knob("bandwidth", "Bandwidth"),
                    knob("threshold", "Threshold"),
                    knob("reduction", "Reduction"),
                    knob("mix", "Mix"),
                ],
            ),
            "dehummer" => (
                vec![vec![self.mains(d, def)], listen],
                vec![
                    knob("frequency", "Frequency"),
                    knob("num_harmonics", "Harmonics"),
                    knob("notch_width", "Q"),
                    knob("depth", "Depth"),
                    knob("mix", "Mix"),
                ],
            ),
            _ => (
                vec![listen],
                vec![
                    knob("threshold", "Threshold"),
                    knob("reduction", "Reduction"),
                    knob("frequency_smoothing", "Freq Smooth"),
                    knob("attack", "Attack"),
                    knob("release", "Release"),
                    knob("mix", "Mix"),
                ],
            ),
        };
        self.win_header(d, def, b, header);
        self.win_card(d, def, b, 26.0, vec![controls]);
    }

    /// Trance Gate: the ring panel down the left; under the envelope, one card with the
    /// envelope's Attack, Decay, Sustain and Release, Swing, and Mix.
    pub(super) fn trance_gate_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let (_, top, _, _) = kit(def).display;
        b.rect(BOX_CARD, INSET, top, TG_DISPLAY_X - INSET - 12.0, b.y + super::CARD_H - top);
        let envelope = vec![knob("attack", "Attack"), knob("decay", "Decay"), knob("sustain", "Sustain"), knob("release", "Release")];
        self.win_card(d, def, b, 26.0, vec![envelope, vec![knob("swing", "Swing")], vec![knob("mix", "Mix")]]);
    }

    /// Stereo Widener: Mono in the header; Width and Low Cut, Mid and Side Gain, Mix and Output.
    pub(super) fn widener_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        self.win_header(d, def, b, vec![vec![Head::Switch("mono", "Mono")]]);
        let clusters = vec![
            vec![knob("width2", "Width"), knob("lowcut", "Low Cut")],
            vec![knob("midgain", "Mid Gain"), knob("sidegain", "Side Gain")],
            vec![knob("mix", "Mix"), knob("output_gain", "Output")],
        ];
        self.win_card(d, def, b, 26.0, clusters);
    }

    /// Shaper: the Trigger in the header; the shown lane's Rate and Depth, the band it works on,
    /// what the Filter and Crush lanes set, the trigger's Threshold (inert while synced), then Mix and Output.
    pub(super) fn shaper_lanes_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        use dstudio_core::builtin::shaper as sh;
        let trigger = Menu::of(MENU_TRIGGER, &self.trigger_source(d, def), &[]);
        self.win_header(d, def, b, vec![vec![Head::Menu(trigger, "Trigger", TRACK_MENU_W, false)]]);
        let val = |i: usize| def.params.get(i).map_or(0.0, |p| self.panel_value(d, def, p));
        let base = sh::lane_base(self.shaper_lane(d.id));
        let id = |i: usize| def.params[base + i].id;
        let synced = val(def.index_of("trigger").unwrap_or(0)) < 0.5;
        let full = val(base + sh::BAND) < 0.5;
        let mut clusters = vec![
            vec![Item::Picker(self.menu(d, def, id(sh::RATE)), "Rate", false), knob(id(sh::DEPTH), "Depth")],
            vec![Item::Pills(id(sh::BAND), labels(def, id(sh::BAND)), "Band", false), Item::Knob(id(sh::SPLIT), "Split", full)],
            vec![Item::Knob("threshold", "Threshold", synced)],
            vec![knob("mix", "Mix"), knob("output", "Output")],
        ];
        // The Filter lane's group fills the card: its controls stand closer.
        let gap = match self.shaper_lane(d.id) {
            4 => {
                let types = Item::Pills("filter_type", labels(def, "filter_type"), "Type", false);
                clusters
                    .insert(2, vec![types, knob("filter_low", "Low"), knob("filter_high", "High"), knob("filter_resonance", "Resonance")]);
                10.0
            }
            5 => {
                clusters.insert(2, vec![knob("crush_bits", "Bits"), knob("crush_decimate", "Decimate")]);
                26.0
            }
            _ => 26.0,
        };
        b.y += crate::devices_ui::editors::SHAPER_SHAPES_H;
        self.win_card(d, def, b, gap, clusters);
    }

    /// Ducker: Length and the Trigger in the header; Mix and Shift, then the band that ducks, the
    /// key that starts it (inert while synced), Smooth and Output.
    pub(super) fn ducker_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let trigger = Menu::of(MENU_TRIGGER, &self.trigger_source(d, def), &[]);
        let header = vec![vec![Head::Choice("length", "")], vec![Head::Menu(trigger, "Trigger", TRACK_MENU_W, false)]];
        self.win_header(d, def, b, header);
        let (full, synced) = (val("band") < 0.5, val("trigger") < 0.5);
        let clusters = vec![
            vec![knob("mix", "Mix"), knob("shift", "Shift")],
            vec![
                Item::Pills("band", labels(def, "band"), "Band", false),
                Item::Knob("split", "Split", full),
                Item::Switch("listen", "Listen", full),
            ],
            vec![
                Item::Pills("key_band", labels(def, "key_band"), "Key", synced),
                Item::Knob("threshold", "Threshold", synced),
                Item::Switch("loop", "Loop", synced),
            ],
            vec![switch("smooth", "Smooth")],
            vec![knob("output", "Output")],
        ];
        b.y += crate::devices_ui::editors::DUCK_SHAPES_H;
        self.win_card(d, def, b, 14.0, clusters);
    }

    /// Carve: Speed, Listen and the track to make room for in the header; Amount and Range, Focus,
    /// the two limits and the Output below.
    pub(super) fn carve_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let header = vec![
            vec![Head::Choice("speed", "")],
            vec![Head::Switch("listen", "Listen")],
            vec![Head::Menu(self.track_menu(d), sidechain_name(def), TRACK_MENU_W, false)],
        ];
        self.win_header(d, def, b, header);
        let clusters = vec![
            vec![knob("amount", "Amount"), knob("range", "Range")],
            vec![knob("focus", "Focus")],
            vec![knob("low_limit", "Low Limit"), knob("high_limit", "High Limit")],
            vec![knob("output", "Output")],
        ];
        self.win_card(d, def, b, 26.0, clusters);
    }

    /// Voice Shifter: Mode and Link in the header; Pitch, Formant, Air and Mix below.
    pub(super) fn voice_shifter_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        self.win_header(d, def, b, vec![vec![Head::Choice("mode", "")], vec![Head::Switch("link", "Link")]]);
        let clusters = vec![vec![knob("pitch", "Pitch")], vec![knob("formant", "Formant")], vec![knob("air", "Air"), knob("mix", "Mix")]];
        self.win_card(d, def, b, 26.0, clusters);
    }

    /// LFO: the wave (two cycles, the live position dotted; drag sideways for Rate, up or
    /// down for Depth) across the display, captioned with the shape and the cycle length,
    /// over Shape, Timebase, Rate, Phase and Depth.
    pub(super) fn lfo_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, k: &Kit) {
        use slint::Model;
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let fmt = |id: &str| def.param(id).map_or_else(String::new, |p| p.format(val(id)));
        let sync = val("sync") >= 0.5;
        let rate = if sync { "rateSync" } else { "rate" };
        let (dx, dy, dw, dh) = k.display;
        let (l, t, r, bt) = k.plot;
        let mut wave = self.lfo_window_wave(d, def, (dw - l - r) * Z, (dh - t - bt) * Z, b.accent);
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
        let clusters = vec![
            vec![Item::Picker(self.menu(d, def, "shape"), "Shape", false), Item::Pills("sync", labels(def, "sync"), "Timebase", false)],
            vec![knob(rate, "Rate"), knob("phase", "Phase")],
            vec![knob("depth", "Depth")],
        ];
        self.win_card(d, def, b, 26.0, clusters);
    }

    /// Pitch Corrector: Follow, Key (inert while the project's key is followed) and Scale in the
    /// header; Speed, Retune Speed and Humanize, then Mix.
    pub(super) fn pitch_corrector_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let header = vec![
            vec![Head::Choice("key_follow", "Follow")],
            vec![Head::Menu(self.menu(d, def, "key"), "Key", 0.0, false)],
            vec![Head::Menu(self.menu(d, def, "scale"), "Scale", 0.0, false)],
        ];
        self.win_header(d, def, b, header);
        let speeds = vec![knob("speed", "Speed"), knob("retune_speed_ms", "Retune Speed"), knob("humanize", "Humanize")];
        self.win_card(d, def, b, 26.0, vec![speeds, vec![knob("mix", "Mix")]]);
    }
}

/// Space between the controls of a Utility card.
const UTILITY_GAP: f32 = 16.0;
