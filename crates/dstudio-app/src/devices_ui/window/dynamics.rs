//! The dynamics windows: the level-history family, Transient Shaper and Multiband Compressor.

use super::{
    ACT_HOLD, ACT_LOUD_RESET, ACT_MB_BAND, ACT_SECTION, ACT_SPAN, ACT_TAME_BAND, ACT_TARGET, BOX_HEADER_RULE, Builder, CC_CLEAN, CC_OPTO,
    CC_RMS_VCA, INSET, Item, MB_BANDS, MENU_MB_BAND, MENU_TARGET, PILL_CHOICE, PILL_GHOST, PILL_GHOST_LATCH, Row, accent_of, gutter,
};
use crate::controller::Controller;
use crate::devices_ui::panel::Z;
use crate::devices_ui::window_dynamics::TARGETS;
use dstudio_core::builtin::DeviceDef;
use dstudio_core::{Device, DeviceId};
use std::time::Instant;

impl Controller {
    pub(crate) fn win_span(&self, id: DeviceId, sp: &crate::devices_ui::window_dynamics::DynSpec) -> f32 {
        self.devices.wins.span.get(&id).copied().unwrap_or(sp.span)
    }

    pub(crate) fn win_target(&self, id: DeviceId) -> usize {
        self.devices.wins.target.get(&id).copied().unwrap_or(0).min(TARGETS.len() - 1)
    }

    /// Where the loudness measurement starts (history clock, s).
    pub(crate) fn win_loud_from(&self, id: DeviceId) -> f64 {
        self.devices.wins.loud_from.get(&id).copied().unwrap_or(f64::MIN)
    }

    /// Loudness target menu rows (panel-menu code MENU_TARGET).
    pub(crate) fn win_target_rows(&self, device: DeviceId) -> crate::devices_ui::modulation::MenuRows {
        let cur = self.win_target(device);
        TARGETS
            .iter()
            .enumerate()
            .map(|(i, (name, lufs))| {
                (
                    format!("{name}  \u{2212}{:.0} LUFS", -lufs),
                    if i == cur { "\u{2713}".to_string() } else { String::new() },
                    Some(crate::devices::MenuPick::Window(device, ACT_TARGET, i as i32)),
                    false,
                )
            })
            .collect()
    }

    pub(crate) fn win_held(&self, id: DeviceId) -> bool {
        self.devices.wins.held.contains(&id)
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

    /// The 1s / 4s / 10s pills, right-aligned at `right`; returns their left edge.
    fn win_span_pills(&self, b: &mut Builder, span: f32, right: f32) -> f32 {
        let widths = [33.2, 36.1, 40.8];
        let left = right - widths.iter().sum::<f32>() - 2.0 * 8.0;
        let mut x = left;
        for (i, (s, w)) in crate::devices_ui::window_dynamics::SPANS.iter().zip(widths).enumerate() {
            b.pill(PILL_GHOST, ACT_SPAN, i as i32, x, 10.5, w, &format!("{s:.0}s"), (span - s).abs() < 1e-3);
            x += w + 8.0;
        }
        left
    }

    /// Header and control cards of a level-history window: the window lengths (and the
    /// Compressor's Hold view and style), then the device's controls with its transfer square.
    pub(super) fn dynamics_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let Some(sp) = crate::devices_ui::window_dynamics::spec(def.id) else { return y };
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        // Header, from the right: the style pills, Hold view, then the window lengths.
        let span = self.win_span(d.id, &sp);
        let mut x = b.w - INSET;
        // The circuit pills: Compressor's style (then Hold view), Character Compressor's model.
        let circuit = match def.id {
            "compressor" => Some("style"),
            "character-compressor" => Some("model"),
            "mastering-limiter" => Some("style"),
            _ => None,
        };
        // Character Compressor keeps its window lengths at the right edge.
        let spans_first = matches!(def.id, "character-compressor" | "mastering-limiter");
        if spans_first {
            x = self.win_span_pills(b, span, x);
            b.rect(BOX_HEADER_RULE, x - 17.0, 11.5, 1.0, 20.0);
            x -= 34.0;
        }
        if let Some(id) = circuit {
            let cur = val(id).round() as i32;
            let labels: Vec<&str> = def.param(id).map_or_else(Vec::new, |p| p.choices.to_vec());
            let items: Vec<(String, bool, i32)> =
                labels.iter().enumerate().map(|(i, l)| (l.to_string(), cur == i as i32, i as i32)).collect();
            let w = Builder::row_w(&labels, 8.0);
            x -= w;
            b.pill_row(PILL_CHOICE, idx(id), x, 7.5, &items, 8.0, true);
            b.rect(BOX_HEADER_RULE, x - 17.0, 11.5, 1.0, 20.0);
            x -= 34.0;
            if def.id == "compressor" {
                x -= 77.5;
                b.pill(PILL_GHOST_LATCH, ACT_HOLD, 0, x, 10.5, 77.5, "Hold view", self.win_held(d.id));
                b.rect(BOX_HEADER_RULE, x - 17.0, 11.5, 1.0, 20.0);
                x -= 34.0;
            }
        }
        if !spans_first {
            self.win_span_pills(b, span, x);
        }

        let sidechain = || {
            let source = match d.sidechain {
                None => "None".to_string(),
                Some(t) => self.project().track(t).map_or_else(|| "Removed".to_string(), |t| t.name.clone()),
            };
            Item::Picker(-1, source, "Sidechain", 112.0, false)
        };
        let square = Item::Blank(86.0);
        let row = Row::main(y);
        let clusters: Vec<(Vec<Item>, f32)> = match def.id {
            "compressor" => vec![
                (vec![Item::Knob("threshold", "Threshold", 2, 70.0, false), Item::Knob("ratio", "Ratio", 2, 70.0, false)], 10.0),
                (
                    vec![
                        Item::Knob("attack", "Attack", 1, 52.0, false),
                        Item::Knob("release", "Release", 1, 52.0, false),
                        Item::Knob("knee", "Knee", 1, 52.0, false),
                        Item::Knob("makeup_gain", "Gain", 1, 52.0, false),
                        Item::Knob("mix", "Mix", 1, 52.0, false),
                    ],
                    10.0,
                ),
                (vec![sidechain(), Item::Knob("sidechain_gain", "Sidechain Gain", 1, 82.0, d.sidechain.is_none())], 10.0),
                (vec![square], 10.0),
                (vec![Item::Knob("output_gain", "Output", 1, 52.0, false)], 10.0),
            ],
            "limiter" => vec![
                (vec![Item::Knob("input_gain", "Input", 1, 64.0, false)], 14.0),
                (vec![Item::Knob("ceiling", "Ceiling", 2, 70.0, false), Item::Knob("release", "Release", 1, 64.0, false)], 14.0),
                (vec![Item::Knob("lookahead", "Lookahead", 1, 64.0, false), Item::Toggle("true_peak", "True Peak", false)], 14.0),
                (vec![square], 14.0),
                (vec![Item::Knob("mix", "Mix", 1, 64.0, false), Item::Knob("output_gain", "Output", 1, 64.0, false)], 14.0),
            ],
            "gate" => vec![
                (vec![Item::Knob("threshold", "Threshold", 2, 70.0, false), Item::Knob("ratio", "Ratio", 1, 64.0, false)], 14.0),
                (
                    vec![
                        Item::Knob("attack", "Attack", 1, 64.0, false),
                        Item::Knob("hold", "Hold", 1, 64.0, false),
                        Item::Knob("release", "Release", 1, 64.0, false),
                    ],
                    14.0,
                ),
                (vec![square], 14.0),
                (
                    vec![
                        Item::Knob("lookahead", "Lookahead", 1, 64.0, false),
                        Item::Knob("sidechain_hpf", "Sidechain HPF", 1, 82.0, false),
                    ],
                    14.0,
                ),
                (vec![Item::Knob("mix", "Mix", 1, 64.0, false)], 14.0),
            ],
            "mastering-limiter" => {
                let target = TARGETS[self.win_target(d.id)].0.to_string();
                vec![
                    (vec![Item::Knob("threshold", "Threshold", 2, 64.0, false), Item::Knob("ceiling", "Ceiling", 2, 64.0, false)], 10.0),
                    (vec![Item::Knob("release", "Release", 1, 64.0, false), Item::ToggleW("auto_release", "Auto", 56.0)], 10.0),
                    (vec![square], 10.0),
                    (vec![Item::ToggleW("unity_monitor", "Unity", 64.0), Item::ToggleW("delta_monitor", "Delta", 64.0)], 10.0),
                    (
                        vec![
                            Item::Picker(MENU_TARGET, target, "Target", 104.0, false),
                            Item::Button(ACT_LOUD_RESET, "Reset", "Loudness", 64.0),
                        ],
                        10.0,
                    ),
                ]
            }
            "character-compressor" => {
                let model = val("model").round() as i32;
                let first = if model == CC_OPTO {
                    let ratio = vec![("Comp", 3.0), ("Limit", 8.0)];
                    (vec![Item::Knob("threshold", "Threshold", 2, 64.0, false), Item::Pills("ratio", ratio, "Ratio", 112.0)], 10.0)
                } else {
                    (vec![Item::Knob("threshold", "Threshold", 2, 64.0, false), Item::Knob("ratio", "Ratio", 2, 64.0, false)], 10.0)
                };
                let os = vec![("2x", 0.0), ("4x", 1.0)];
                let drive =
                    (vec![Item::Knob("drive", "Drive", 1, 56.0, false), Item::Pills("oversampling", os, "Oversampling", 112.0)], 10.0);
                let out = (
                    vec![
                        Item::Knob("mix", "Mix", 1, 56.0, false),
                        Item::Knob("makeup", "Makeup", 1, 56.0, false),
                        Item::ToggleW("auto_gain", "Auto Gain", 64.0),
                        Item::ToggleW("delta_monitor", "Delta", 64.0),
                    ],
                    10.0,
                );
                let times = |knee: bool| {
                    let mut v = Vec::new();
                    if knee {
                        v.push(Item::Knob("knee", "Knee", 1, 56.0, false));
                    }
                    v.push(Item::Knob("attack", "Attack", 1, 56.0, false));
                    v.push(Item::Knob("release", "Release", 1, 56.0, false));
                    (v, 10.0)
                };
                match model {
                    CC_CLEAN => vec![first, times(true), (vec![square], 10.0), out],
                    CC_OPTO | CC_RMS_VCA => vec![first, (vec![square], 10.0), drive, out],
                    _ => vec![first, times(false), (vec![square], 10.0), drive, out],
                }
            }
            _ => {
                // The unit is in the column's name: the pills carry the numbers alone.
                let pills = |id: &'static str| -> Vec<(&'static str, f32)> {
                    def.param(id).map_or_else(Vec::new, |p| {
                        p.choices.iter().enumerate().map(|(i, c)| (c.split(' ').next().unwrap_or(c), i as f32)).collect()
                    })
                };
                vec![
                    (vec![Item::Knob("threshold", "Threshold", 2, 64.0, false), Item::Pills("ratio", pills("ratio"), "Ratio", 125.0)], 9.0),
                    (vec![square], 9.0),
                    (
                        vec![
                            Item::Pills("attack", pills("attack"), "Attack (ms)", 248.0),
                            Item::Pills("release", pills("release"), "Release (s)", 207.0),
                        ],
                        9.0,
                    ),
                ]
            }
        };
        // The square's column: find it to place the transfer canvas.
        let widths: Vec<f32> = clusters
            .iter()
            .map(|(items, gap)| items.iter().map(Item::width).sum::<f32>() + gap * (items.len().saturating_sub(1)) as f32)
            .collect();
        let sq_at = clusters.iter().position(|(items, _)| items.len() == 1 && matches!(items[0], Item::Blank(w) if w == 86.0));
        self.win_card(d, def, b, row, clusters);
        if let Some(i) = sq_at {
            let (xs, _) = gutter(INSET, b.w - 2.0 * INSET, &widths);
            let mut sq = self.dynamics_square(d, def, accent_of(b));
            sq.x = (xs[i] + 4.0) * Z;
            sq.y = (row.top() + 4.0) * Z;
            sq.well = true;
            b.square = sq;
        }
        if matches!(def.id, "character-compressor" | "mastering-limiter") {
            let rack = Row::rack(row.y + row.h + 12.0);
            let clusters = if def.id == "mastering-limiter" {
                let choice = |id: &str| def.param(id).and_then(|p| p.choices.get(val(id).round() as usize)).map_or("", |c| *c).to_string();
                let os = def
                    .param("oversampling")
                    .map_or_else(Vec::new, |p| p.choices.iter().enumerate().map(|(i, c)| (*c, i as f32)).collect());
                vec![
                    (vec![Item::Knob("lookahead", "Lookahead", 1, 64.0, false), Item::Knob("attack", "Attack", 1, 56.0, false)], 10.0),
                    (
                        vec![
                            Item::Knob("transient_link", "Transient Link", 2, 80.0, false),
                            Item::Knob("release_link", "Release Link", 2, 80.0, false),
                            Item::ToggleW("ms_mode", "Mid-Side", 56.0),
                        ],
                        10.0,
                    ),
                    (vec![Item::Pills("oversampling", os, "Oversampling", 156.0), Item::ToggleW("true_peak", "True Peak", 56.0)], 10.0),
                    (
                        vec![
                            Item::Picker(idx("dither_bits"), choice("dither_bits"), "Dither", 88.0, false),
                            Item::Picker(idx("dither_shape"), choice("dither_shape"), "Shape", 88.0, false),
                        ],
                        10.0,
                    ),
                ]
            } else {
                self.character_compressor_rack(d, def)
            };
            self.win_card(d, def, b, rack, clusters);
            return rack.y + rack.h + 16.0;
        }
        if def.id != "glue-compressor" {
            return row.y + row.h + 16.0;
        }
        let pills = |id: &'static str| -> Vec<(&'static str, f32)> {
            def.param(id).map_or_else(Vec::new, |p| p.choices.iter().enumerate().map(|(i, c)| (*c, i as f32)).collect())
        };
        let rack = Row::rack(row.y + row.h + 12.0);
        self.win_card(
            d,
            def,
            b,
            rack,
            vec![
                (vec![sidechain(), Item::Pills("sc_hpf", pills("sc_hpf"), "SC HPF (Hz)", 207.0)], 9.0),
                (vec![Item::Knob("range", "Range", 1, 52.0, false), Item::Knob("makeup", "Makeup", 1, 52.0, false)], 9.0),
                (vec![Item::Knob("color", "Color", 1, 52.0, false), Item::Knob("mix", "Mix", 1, 52.0, false)], 9.0),
                (vec![Item::Knob("output_gain", "Output", 1, 52.0, false)], 9.0),
            ],
        );
        rack.y + rack.h + 16.0
    }

    /// Transient Shaper: Hold view in the header; one card with Attack and Sustain, Sense,
    /// the shape picture (its handles set the two times), then Mix, Output and Clip.
    pub(super) fn shaper_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let x = b.w - INSET - 77.5;
        b.pill(PILL_GHOST_LATCH, ACT_HOLD, 0, x, 10.5, 77.5, "Hold view", self.win_held(d.id));
        let row = Row::tall(y);
        let pic = crate::devices_ui::window_shaper::PIC_W;
        let clusters = vec![
            (vec![Item::Knob("attack", "Attack", 2, 70.0, false), Item::Knob("sustain", "Sustain", 2, 70.0, false)], 10.0),
            (vec![Item::Knob("sensitivity", "Sense", 1, 52.0, false)], 10.0),
            (vec![Item::Blank(pic)], 10.0),
            (
                vec![
                    Item::Knob("mix", "Mix", 1, 56.0, false),
                    Item::Knob("output_gain", "Output", 1, 56.0, false),
                    Item::ToggleW("clip", "Clip", 56.0),
                ],
                10.0,
            ),
        ];
        let widths: Vec<f32> = clusters
            .iter()
            .map(|(items, gap)| items.iter().map(Item::width).sum::<f32>() + gap * (items.len().saturating_sub(1)) as f32)
            .collect();
        self.win_card(d, def, b, row, clusters);
        let (xs, _) = gutter(INSET, b.w - 2.0 * INSET, &widths);
        let mut sq = self.shaper_picture(d, def, accent_of(b));
        sq.x = xs[2] * Z;
        sq.y = (row.top() + 4.0) * Z;
        sq.well = true;
        b.square = sq;
        row.y + row.h + 16.0
    }

    /// Multiband Compressor: the global card (Input, the crossovers, Depth and Time, the
    /// upward and downward amounts, Mix and Output), then the rack card of the selected band
    /// (picker, Band Input, its thresholds and ratios, its times and makeup, its transfer).
    pub(super) fn multiband_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let row = Row::main(y);
        self.win_card(
            d,
            def,
            b,
            row,
            vec![
                (vec![Item::Knob("input_gain", "Input", 1, 52.0, false)], 10.0),
                (
                    vec![
                        Item::Knob("low_crossover", "Low Crossover", 1, 84.0, false),
                        Item::Knob("high_crossover", "High Crossover", 1, 84.0, false),
                    ],
                    10.0,
                ),
                (vec![Item::Knob("depth", "Depth", 2, 64.0, false), Item::Knob("time", "Time", 2, 64.0, false)], 10.0),
                (vec![Item::Knob("upward", "Upward", 2, 64.0, false), Item::Knob("downward", "Downward", 2, 64.0, false)], 10.0),
                (vec![Item::Knob("mix", "Mix", 1, 52.0, false), Item::Knob("output_gain", "Output", 1, 52.0, false)], 10.0),
            ],
        );
        let band = self.multiband_band(d.id);
        let ids = dstudio_core::builtin::MULTIBAND_BANDS[band];
        let rack = Row::main(row.y + row.h + 12.0);
        let clusters = vec![
            (
                vec![
                    Item::Picker(MENU_MB_BAND, MB_BANDS[band].to_string(), "Band", 72.0, false),
                    Item::Knob(ids[5], "Band Input", 2, 64.0, false),
                ],
                10.0,
            ),
            (vec![Item::Knob(ids[0], "Threshold", 2, 64.0, false), Item::Knob(ids[1], "Ratio", 2, 64.0, false)], 10.0),
            (vec![Item::Knob(ids[6], "Up Threshold", 2, 80.0, false), Item::Knob(ids[7], "Up Ratio", 2, 60.0, false)], 10.0),
            (
                vec![
                    Item::Knob(ids[2], "Attack", 1, 56.0, false),
                    Item::Knob(ids[3], "Release", 1, 56.0, false),
                    Item::Knob(ids[4], "Makeup", 1, 56.0, false),
                ],
                6.0,
            ),
            (vec![Item::Blank(86.0)], 10.0),
        ];
        let widths: Vec<f32> = clusters
            .iter()
            .map(|(items, gap)| items.iter().map(Item::width).sum::<f32>() + gap * (items.len().saturating_sub(1)) as f32)
            .collect();
        self.win_card(d, def, b, rack, clusters);
        let (xs, _) = gutter(INSET, b.w - 2.0 * INSET, &widths);
        let mut sq = self.dynamics_square(d, def, accent_of(b));
        sq.x = (xs[4] + 4.0) * Z;
        sq.y = (rack.top() + 4.0) * Z;
        sq.well = true;
        b.square = sq;
        rack.y + rack.h + 16.0
    }

    /// Band picker menu rows (panel-menu code MENU_MB_BAND).
    pub(crate) fn win_mb_band_rows(&self, device: DeviceId) -> crate::devices_ui::modulation::MenuRows {
        let cur = self.multiband_band(device);
        MB_BANDS
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let pick = Some(crate::devices::MenuPick::Window(device, ACT_MB_BAND, i as i32));
                (name.to_string(), if i == cur { "\u{2713}".to_string() } else { String::new() }, pick, false)
            })
            .collect()
    }

    /// Character Compressor's rack card: the Section pills, then the section's controls
    /// (Detector: release behaviour, lookahead and stereo; Sidechain: the detector's source
    /// and filters; Level: the slow rider and its weighting bands).
    fn character_compressor_rack(&self, d: &Device, def: &'static DeviceDef) -> Vec<(Vec<Item>, f32)> {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let section = self.devices.wins.section.get(&d.id).copied().unwrap_or(0).min(2);
        let pills = |id: &'static str| -> Vec<(&'static str, f32)> {
            def.param(id).map_or_else(Vec::new, |p| p.choices.iter().enumerate().map(|(i, c)| (*c, i as f32)).collect())
        };
        let head = (vec![Item::ActionPills(ACT_SECTION, vec!["Detector", "Sidechain", "Level"], section, "Section", 220.0, false)], 10.0);
        match section {
            1 => vec![
                head,
                (vec![Item::Pills("sc_source", pills("sc_source"), "Source", 156.0)], 10.0),
                (vec![Item::ToggleW("sc_hpf_on", "HPF", 64.0), Item::Knob("sc_hpf_freq", "HPF Freq", 1, 64.0, false)], 10.0),
                (
                    vec![
                        Item::Knob("sc_eq_freq", "Bell Freq", 1, 64.0, false),
                        Item::Knob("sc_eq_gain", "Bell Gain", 1, 64.0, false),
                        Item::Knob("sc_eq_q", "Bell Q", 1, 64.0, false),
                    ],
                    6.0,
                ),
                (vec![Item::ToggleW("sc_listen", "Listen", 64.0)], 10.0),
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
                    (
                        vec![
                            Item::ToggleW("level_enabled", "Level", 64.0),
                            Item::Knob("level_amount", "Amount", 1, 58.0, false),
                            Item::Knob("level_response", "Response", 1, 58.0, false),
                            Item::Knob("level_tilt", "Tilt", 1, 58.0, false),
                        ],
                        10.0,
                    ),
                    (
                        vec![
                            Item::ActionPills(ACT_TAME_BAND, vec!["1", "2", "3", "4"], band, "Band", 136.0, false),
                            Item::ToggleW(on, "Band On", 64.0),
                            Item::Knob(freq, "Freq", 1, 56.0, false),
                            Item::Knob(q, "Q", 1, 56.0, false),
                            Item::Knob(weight, "Weight", 1, 56.0, false),
                        ],
                        10.0,
                    ),
                ]
            }
            _ => {
                let model = val("model").round() as i32;
                let release = if matches!(model, CC_OPTO | CC_RMS_VCA) {
                    vec![Item::Knob("range", "Range", 1, 56.0, false)]
                } else {
                    vec![
                        Item::ToggleW("adapt", "Adapt", 64.0),
                        Item::Knob("hold", "Hold", 1, 56.0, false),
                        Item::Knob("range", "Range", 1, 56.0, false),
                    ]
                };
                vec![
                    head,
                    (release, 10.0),
                    (vec![Item::Knob("lookahead", "Lookahead", 1, 64.0, false)], 10.0),
                    (
                        vec![
                            Item::Knob("stereo_link", "Stereo Link", 1, 64.0, false),
                            Item::Pills("ms_mode", pills("ms_mode"), "M/S Mode", 156.0),
                        ],
                        10.0,
                    ),
                ]
            }
        }
    }
}
