//! The dynamics windows: the level-history family, Transient Shaper and Multiband Compressor.

use super::controls::Head;
use super::{
    ACT_HOLD, ACT_MB_BAND, ACT_SECTION, ACT_SPAN, ACT_TAME_BAND, Builder, CC_CLEAN, CC_OPTO, CC_RMS_VCA, Item, MB_BANDS, PILL_ACTION,
};
use crate::controller::Controller;
use crate::devices_ui::window_dynamics::{SPAN_NAMES, SPANS, SQUARE};
use dstudio_core::builtin::DeviceDef;
use dstudio_core::{Device, DeviceId};
use std::time::Instant;

impl Controller {
    pub(crate) fn win_span(&self, id: DeviceId, sp: &crate::devices_ui::window_dynamics::DynSpec) -> f32 {
        self.devices.wins.span.get(&id).copied().unwrap_or(sp.span)
    }

    pub(crate) fn win_held(&self, id: DeviceId) -> bool {
        self.devices.wins.held.contains(&id)
    }

    /// Where the pointer is in the picture of device `id`'s window (px from its left edge).
    pub(crate) fn win_probe(&self, id: DeviceId) -> Option<f32> {
        self.devices.wins.probe.filter(|p| p.0 == id).map(|p| p.1)
    }

    pub(crate) fn win_history(&self, id: DeviceId) -> Option<&std::collections::VecDeque<crate::devices_ui::window_dynamics::Sample>> {
        self.devices.wins.history.get(&id)
    }

    /// The histories' clock now (s).
    pub(crate) fn win_now(&self) -> f64 {
        self.devices.wins.epoch.map_or(0.0, |e| Instant::now().duration_since(e).as_secs_f64())
    }

    pub(crate) fn project_playing(&self) -> bool {
        self.engine.transport().playing
    }

    /// Header and cards of a level-history window: the window lengths, the device's circuit and
    /// the track it listens to; then its controls with its transfer square.
    pub(super) fn dynamics_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let Some(sp) = crate::devices_ui::window_dynamics::spec(def.id) else { return };
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let knob = |id, name| Item::Knob(id, name, false);
        let switch = |id, name| Item::Switch(id, name, false);
        let span = self.win_span(d.id, &sp);
        let spans =
            SPANS.iter().zip(SPAN_NAMES).enumerate().map(|(i, (s, name))| (name.to_string(), (span - s).abs() < 1e-3, i as i32)).collect();
        let time = vec![Head::Pills(PILL_ACTION, ACT_SPAN, spans, "Time", 2.0)];
        let sidechain = || vec![Head::Menu(self.track_menu(d), "Sidechain", TRACK_MENU_W, d.sidechain.is_none())];
        let square = || vec![Item::Picture(SQUARE)];

        let mut second = None;
        let (header, gap, first) = match def.id {
            "compressor" => (
                vec![time, vec![Head::ActSwitch(ACT_HOLD, self.win_held(d.id), "Hold view")], vec![Head::Choice("style", "")], sidechain()],
                14.0,
                vec![
                    vec![knob("threshold", "Threshold"), knob("ratio", "Ratio")],
                    vec![
                        knob("attack", "Attack"),
                        knob("release", "Release"),
                        knob("knee", "Knee"),
                        knob("makeup_gain", "Gain"),
                        knob("mix", "Mix"),
                    ],
                    vec![Item::Knob("sidechain_gain", "Sidechain Gain", d.sidechain.is_none())],
                    square(),
                    vec![knob("output_gain", "Output")],
                ],
            ),
            "limiter" => (
                vec![time, vec![Head::Switch("true_peak", "True Peak")]],
                26.0,
                vec![
                    vec![knob("input_gain", "Input")],
                    vec![knob("ceiling", "Ceiling"), knob("release", "Release")],
                    vec![knob("lookahead", "Lookahead")],
                    square(),
                    vec![knob("mix", "Mix"), knob("output_gain", "Output")],
                ],
            ),
            "gate" => (
                vec![time, sidechain()],
                14.0,
                vec![
                    vec![knob("threshold", "Threshold"), knob("ratio", "Ratio")],
                    vec![knob("attack", "Attack"), knob("hold", "Hold"), knob("release", "Release")],
                    square(),
                    vec![knob("lookahead", "Lookahead"), knob("sidechain_hpf", "Sidechain HPF")],
                    vec![knob("mix", "Mix")],
                ],
            ),
            "mastering-limiter" => {
                second = Some(vec![
                    vec![knob("lookahead", "Lookahead"), knob("attack", "Attack")],
                    vec![knob("transient_link", "Transient Link"), knob("release_link", "Release Link"), switch("ms_mode", "Mid-Side")],
                    vec![Item::Pills("oversampling", labels(def, "oversampling"), "Oversampling", false)],
                    vec![
                        Item::Picker(self.menu(d, def, "dither_bits"), "Dither", false),
                        Item::Picker(self.menu(d, def, "dither_shape"), "Shape", false),
                    ],
                ]);
                (
                    vec![time, vec![Head::Choice("style", "")]],
                    26.0,
                    vec![
                        vec![knob("threshold", "Threshold"), knob("ceiling", "Ceiling"), switch("true_peak", "True Peak")],
                        vec![knob("release", "Release"), switch("auto_release", "Auto")],
                        square(),
                        vec![switch("unity_monitor", "Unity"), switch("delta_monitor", "Delta")],
                    ],
                )
            }
            "character-compressor" => {
                second = Some(self.character_compressor_section(d, def));
                let model = Head::Menu(self.menu(d, def, "model"), "Model", 0.0, false);
                (vec![time, vec![model], sidechain()], 26.0, self.character_compressor_main(def, val("model").round() as i32))
            }
            _ => {
                second = Some(vec![
                    vec![knob("range", "Range"), knob("makeup", "Makeup")],
                    vec![knob("color", "Color"), knob("mix", "Mix")],
                    vec![knob("output_gain", "Output")],
                ]);
                (
                    vec![time, vec![Head::Choice("sc_hpf", "SC HPF (Hz)")], sidechain()],
                    26.0,
                    vec![
                        vec![knob("threshold", "Threshold"), Item::Pills("ratio", numbers(def, "ratio"), "Ratio", false)],
                        square(),
                        vec![
                            Item::Pills("attack", numbers(def, "attack"), "Attack (ms)", false),
                            Item::Pills("release", numbers(def, "release"), "Release (s)", false),
                        ],
                    ],
                )
            }
        };
        self.win_header(d, def, b, header);
        let y = b.y;
        let at = self.win_card(d, def, b, gap, first);
        if let Some(x) = at.first() {
            Self::win_picture(b, self.dynamics_square(d, def, b.accent), *x, y);
        }
        if let Some(second) = second {
            self.win_card(d, def, b, gap, second);
        }
    }

    /// Character Compressor's first card: what the model's circuit has.
    fn character_compressor_main(&self, def: &'static DeviceDef, model: i32) -> Vec<Vec<Item>> {
        let knob = |id, name| Item::Knob(id, name, false);
        let ratio = if model == CC_OPTO {
            Item::Pills("ratio", vec![("Comp", 3.0), ("Limit", 8.0)], "Ratio", false)
        } else {
            knob("ratio", "Ratio")
        };
        let first = vec![knob("threshold", "Threshold"), ratio];
        let times = vec![knob("attack", "Attack"), knob("release", "Release")];
        let drive = vec![knob("drive", "Drive"), Item::Pills("oversampling", labels(def, "oversampling"), "Oversampling", false)];
        let square = vec![Item::Picture(SQUARE)];
        let out = vec![
            knob("mix", "Mix"),
            knob("makeup", "Makeup"),
            Item::Switch("auto_gain", "Auto Gain", false),
            Item::Switch("delta_monitor", "Delta", false),
        ];
        match model {
            CC_CLEAN => vec![first, std::iter::once(knob("knee", "Knee")).chain(times).collect(), square, out],
            CC_OPTO | CC_RMS_VCA => vec![first, square, drive, out],
            _ => vec![first, times, square, drive, out],
        }
    }

    /// Transient Shaper: Attack and Sustain, Sense, the shape picture (its handles set the two
    /// times), then Mix and Output.
    pub(super) fn shaper_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let header = vec![vec![Head::ActSwitch(ACT_HOLD, self.win_held(d.id), "Hold view")], vec![Head::Switch("clip", "Clip")]];
        self.win_header(d, def, b, header);
        let knob = |id, name| Item::Knob(id, name, false);
        let clusters = vec![
            vec![knob("attack", "Attack"), knob("sustain", "Sustain")],
            vec![knob("sensitivity", "Sense")],
            vec![Item::Picture(crate::devices_ui::window_shaper::PIC_W)],
            vec![knob("mix", "Mix"), knob("output_gain", "Output")],
        ];
        let y = b.y;
        let at = self.win_card(d, def, b, 14.0, clusters);
        Self::win_picture(b, self.shaper_picture(d, def, b.accent), at[0], y);
    }

    /// Multiband Compressor: the global card (Input, the crossovers, Depth and Time, the
    /// upward and downward amounts, Mix and Output), then the band the header picks (Band
    /// Input, its thresholds and ratios, its times and makeup, its transfer).
    pub(super) fn multiband_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) {
        let band = self.multiband_band(d.id);
        let bands = MB_BANDS.iter().enumerate().map(|(i, l)| (l.to_string(), i == band, i as i32)).collect();
        self.win_header(d, def, b, vec![vec![Head::Pills(PILL_ACTION, ACT_MB_BAND, bands, "Band", 2.0)]]);
        let knob = |id, name| Item::Knob(id, name, false);
        let first = vec![
            vec![knob("input_gain", "Input")],
            vec![knob("low_crossover", "Low Crossover"), knob("high_crossover", "High Crossover")],
            vec![knob("depth", "Depth"), knob("time", "Time")],
            vec![knob("upward", "Upward"), knob("downward", "Downward")],
            vec![knob("mix", "Mix"), knob("output_gain", "Output")],
        ];
        self.win_card(d, def, b, 26.0, first);
        let ids = dstudio_core::builtin::MULTIBAND_BANDS[band];
        let second = vec![
            vec![knob(ids[5], "Band Input")],
            vec![knob(ids[0], "Threshold"), knob(ids[1], "Ratio")],
            vec![knob(ids[6], "Up Threshold"), knob(ids[7], "Up Ratio")],
            vec![knob(ids[2], "Attack"), knob(ids[3], "Release"), knob(ids[4], "Makeup")],
            vec![Item::Picture(SQUARE)],
        ];
        let y = b.y;
        let at = self.win_card(d, def, b, 26.0, second);
        Self::win_picture(b, self.dynamics_square(d, def, b.accent), at[0], y);
    }

    /// Character Compressor's second card: the Section pills, then the section's controls
    /// (Detector: release behaviour, lookahead and stereo; Sidechain: the detector's source
    /// and filters; Level: the slow rider and its weighting bands).
    fn character_compressor_section(&self, d: &Device, def: &'static DeviceDef) -> Vec<Vec<Item>> {
        let model = def.param("model").map_or(0, |p| self.panel_value(d, def, p).round() as i32);
        let section = self.devices.wins.section.get(&d.id).copied().unwrap_or(0).min(2);
        let knob = |id, name| Item::Knob(id, name, false);
        let switch = |id, name| Item::Switch(id, name, false);
        let head = vec![Item::ActionPills(ACT_SECTION, vec!["Detector", "Sidechain", "Level"], section, "Section", false)];
        match section {
            1 => vec![
                head,
                vec![Item::Pills("sc_source", labels(def, "sc_source"), "Source", false)],
                vec![switch("sc_hpf_on", "HPF"), knob("sc_hpf_freq", "HPF Freq")],
                vec![knob("sc_eq_freq", "Bell Freq"), knob("sc_eq_gain", "Bell Gain"), knob("sc_eq_q", "Bell Q")],
                vec![switch("sc_listen", "Listen")],
            ],
            2 => {
                const BANDS: [[&str; 4]; 4] = [
                    ["level1_enabled", "level1_freq", "level1_q", "level1_weight"],
                    ["level2_enabled", "level2_freq", "level2_q", "level2_weight"],
                    ["level3_enabled", "level3_freq", "level3_q", "level3_weight"],
                    ["level4_enabled", "level4_freq", "level4_q", "level4_weight"],
                ];
                let band = self.devices.wins.tame_band.get(&d.id).copied().unwrap_or(0).min(3);
                let [on, freq, q, weight] = BANDS[band];
                vec![
                    head,
                    vec![
                        switch("level_enabled", "Level"),
                        knob("level_amount", "Amount"),
                        knob("level_response", "Response"),
                        knob("level_tilt", "Tilt"),
                        Item::ActionPills(ACT_TAME_BAND, vec!["1", "2", "3", "4"], band, "Band", false),
                        switch(on, "Band On"),
                        knob(freq, "Freq"),
                        knob(q, "Q"),
                        knob(weight, "Weight"),
                    ],
                ]
            }
            _ => {
                let mut release = vec![knob("range", "Range")];
                if !matches!(model, CC_OPTO | CC_RMS_VCA) {
                    release.splice(0..0, [switch("adapt", "Adapt"), knob("hold", "Hold")]);
                }
                vec![
                    head,
                    release,
                    vec![knob("lookahead", "Lookahead")],
                    vec![knob("stereo_link", "Stereo Link"), Item::Pills("ms_mode", labels(def, "ms_mode"), "M/S Mode", false)],
                ]
            }
        }
    }
}

/// Least width of a header menu that names a track.
pub(super) const TRACK_MENU_W: f32 = 152.0;

/// A choice parameter's pills: each label with its value.
pub(super) fn labels(def: &'static DeviceDef, id: &str) -> Vec<(&'static str, f32)> {
    def.param(id).map_or_else(Vec::new, |p| p.choices.iter().enumerate().map(|(i, c)| (*c, i as f32)).collect())
}

/// The same with the numbers alone, where the column's name carries the unit.
fn numbers(def: &'static DeviceDef, id: &str) -> Vec<(&'static str, f32)> {
    labels(def, id).into_iter().map(|(l, v)| (l.split(' ').next().unwrap_or(l), v)).collect()
}
