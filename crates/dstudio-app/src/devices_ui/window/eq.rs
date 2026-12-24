//! The EQ windows: Channel EQ, Character EQ and Depth EQ.

use super::{
    ACT_ANALYZER, ACT_BAND_ON, ACT_DRIVE, ACT_HOLD, ACT_LISTEN, ACT_SECTION, ACT_TAME_BAND, Analyzer, BOX_HEADER_RULE, BOX_TRACK, Builder,
    INSET, Item, MENU_ANALYZER, MENU_BANDS, PILL_ACTION, PILL_BAND, PILL_GHOST, PILL_GHOST_LATCH, PILL_PICKER, Row, WIN_W, accent_of,
    drive_step, gutter,
};
use crate::controller::Controller;
use crate::devices_ui::panel::{Z, s};
use dstudio_core::Device;
use dstudio_core::builtin::eq::{EqView, Shape};
use dstudio_core::builtin::{DeviceDef, View};

impl Controller {
    /// Band pills of an EQ header: the selected band lit, bands out of the chain dimmed.
    fn eq_band_pills(&self, d: &Device, def: &DeviceDef, v: &EqView) -> Vec<(String, bool, i32)> {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let sel = self.eq_selected(d, v);
        (0..v.bands.len())
            .map(|i| ((i + 1).to_string(), i == sel, i as i32))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|(l, a, i)| {
                let _ = v.band_on(i as usize, &val);
                (l, a, i)
            })
            .collect()
    }

    /// Marks the band pills of bands out of the chain (drawn dimmed).
    fn dim_parked(&self, d: &Device, def: &DeviceDef, v: &EqView, b: &mut Builder, from: usize) {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        for p in b.pills[from..].iter_mut().filter(|p| p.kind == PILL_BAND) {
            p.dim = !v.band_on(p.index as usize, &val);
        }
    }

    /// The band field of an EQ window: Band On / Listen latches over the band picker.
    fn eq_band_field(&self, d: &Device, def: &DeviceDef, v: &EqView, b: &mut Builder, row: Row, x: f32, w: f32) {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let sel = self.eq_selected(d, v);
        let on = v.band_on(sel, &val);
        let listen = def.param("listen").is_some_and(|_| val("listen").round() as usize == sel + 1);
        let top = row.top();
        let half = (w - 2.0) / 2.0;
        // Each latch sits on its own track, as wide as its wider state plus padding.
        for (i, (action, label, active, pw)) in
            [(ACT_BAND_ON, if on { "Band On" } else { "Band Off" }, on, 73.4), (ACT_LISTEN, "Listen", listen, 75.1)].into_iter().enumerate()
        {
            let cx = x + half * i as f32 + (half - pw - 4.0) / 2.0 + if i == 1 { 2.0 } else { 0.0 };
            b.rect(BOX_TRACK, cx, top + 14.0, pw + 4.0, 28.0);
            b.pill(PILL_ACTION, action, 0, cx + 2.0, top + 16.0, pw, label, active);
        }
        b.pill(PILL_PICKER, MENU_BANDS, 0, x + w / 2.0, top + row.picker, 0.0, &(sel + 1).to_string(), false);
        b.name(x, w, row.name_y(), "Band", false);
    }

    /// Type / Slope pickers and the band knobs of an EQ's selected band.
    fn eq_band_items(&self, d: &Device, def: &DeviceDef, v: &EqView, md: f32, sm: f32) -> (Vec<Item>, Vec<Item>) {
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let sel = self.eq_selected(d, v);
        let band = &v.bands[sel];
        let shape = v.shape(val(band.kind));
        let gain_off = !shape.has_gain();
        // Dual Low: the gain is the low boost and the Q knob's place holds the cut.
        let knobs = match (shape, band.low_atten) {
            (Shape::DualLow, Some(cut)) => {
                vec![
                    Item::Knob(band.freq, "Freq", 2, md, false),
                    Item::Knob(band.gain, "Boost", 2, md, false),
                    Item::Knob(cut, "Cut", 1, sm, false),
                ]
            }
            _ => vec![
                Item::Knob(band.freq, "Freq", 2, md, false),
                Item::Knob(band.gain, "Gain", 2, md, gain_off),
                Item::Knob(band.q, "Q", 1, sm, false),
            ],
        };
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let slope = v.slope_param(sel, shape).filter(|_| matches!(shape, Shape::HighPass | Shape::LowPass));
        let slope_text = slope
            .and_then(|sp| def.param(sp).map(|p| format!("{} dB/oct", p.format(val(sp)).trim_end_matches(" dB/oct"))))
            .unwrap_or_else(|| "None".into());
        let w = if v.staged() {
            113.0
        } else if v.bank.is_some() {
            98.0
        } else {
            96.0
        };
        let slope_name = match shape {
            Shape::HighPass if v.staged() => "HP Slope",
            Shape::LowPass if v.staged() => "LP Slope",
            _ => "Slope",
        };
        let pickers = vec![
            Item::Picker(idx(band.kind), shape.name().to_string(), "Type", w, false),
            Item::Picker(slope.map_or(-1, idx), slope_text, slope_name, w, slope.is_none()),
        ];
        (knobs, pickers)
    }

    pub(super) fn channel_eq_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) -> f32 {
        let Some(View::Eq(v)) = def.layout.view else { return 584.0 };
        let from = b.pills.len();
        self.win_header(b, vec![(PILL_BAND, -1, self.eq_band_pills(d, def, v), 8.0, true)]);
        self.dim_parked(d, def, v, b, from);
        // Left of the band strip: the analyser's view and its Hold view latch.
        let strip_x = b.boxes.last().map_or(WIN_W, |r| r.x / Z);
        b.rect(BOX_HEADER_RULE, strip_x - 17.0, 11.5, 1.0, 20.0);
        let view = self.devices.wins.analyzer.get(&d.id).copied().unwrap_or_default();
        let hold_x = strip_x - 33.0 - 77.5;
        b.pill(PILL_GHOST_LATCH, ACT_HOLD, 0, hold_x, 10.5, 77.5, "Hold view", self.devices.wins.held.contains(&d.id));
        let widths = [41.0, 48.0, 38.0];
        let mut x = hold_x - 33.0 - (widths.iter().sum::<f32>() + 2.0 * 8.0);
        for (i, (a, w)) in Analyzer::ALL.iter().zip(widths).enumerate() {
            b.pill(PILL_GHOST, ACT_ANALYZER, i as i32, x, 10.5, w, a.label(), *a == view);
            x += w + 8.0;
        }
        let row = Row::main(462.0);
        let (knobs, pickers) = self.eq_band_items(d, def, v, 72.0, 62.0);
        let mut first = vec![Item::Blank(172.0)];
        first.extend(knobs);
        // The band's own shape leads the Type / Slope cluster.
        let mut second = vec![Item::Blank(86.0)];
        second.extend(pickers);
        self.win_card(d, def, b, row, vec![(first, 14.0), (second, 14.0), (vec![Item::Knob(v.output, "Output", 1, 62.0, false)], 14.0)]);
        let (xs, _) = gutter(INSET, WIN_W - 2.0 * INSET, &[172.0 + 72.0 * 2.0 + 62.0 + 42.0, 86.0 + 96.0 * 2.0 + 28.0, 62.0]);
        self.eq_band_field(d, def, v, b, row, xs[0], 172.0);
        let mut sq = self.eq_shape_card(d, def, v, accent_of(b), 78.0 * Z);
        sq.x = (xs[1] + 4.0) * Z;
        sq.y = (row.top() + 4.0) * Z;
        sq.well = true;
        b.square = sq;
        584.0
    }

    /// Depth EQ: the view, the bands, the selected band's switch and Listen in the header; its
    /// knobs, its Depth, its Type and Slope and the Output below the stage.
    pub(super) fn depth_eq_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder, y: f32) -> f32 {
        let Some(View::Eq(v)) = def.layout.view else { return y };
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let sel = self.eq_selected(d, v);
        let left = Self::header_switch(b, ACT_LISTEN, val("listen").round() as usize == sel + 1, b.w - INSET);
        let left = Self::header_name(b, "Listen", left - 8.0, false);
        let right = Self::header_rule(b, left);
        let left = Self::header_switch(b, ACT_BAND_ON, v.band_on(sel, &val), right);
        let bands = self.eq_band_pills(d, def, v);
        let w = Builder::row_w(&bands.iter().map(|b| b.0.as_str()).collect::<Vec<_>>(), 2.0);
        let from = b.pills.len();
        b.pill_row(PILL_BAND, -1, left - 8.0 - w, 7.5, &bands, 2.0, true);
        self.dim_parked(d, def, v, b, from);
        let left = Self::header_name(b, "Band", left - 16.0 - w, false);
        let right = Self::header_rule(b, left);
        self.header_views(d, def, b, right);

        let (knobs, pickers) = self.eq_band_items(d, def, v, 62.0, 62.0);
        let row = Row::rack(y);
        let depth = Item::Knob(v.bands[sel].depth.unwrap_or_default(), "Depth", 1, 62.0, false);
        let clusters =
            vec![(knobs, 14.0), (vec![depth], 0.0), (pickers, 15.0), (vec![Item::Knob(v.output, "Output", 1, 62.0, false)], 0.0)];
        self.win_card(d, def, b, row, clusters);
        row.y + row.h + 16.0
    }

    pub(super) fn character_eq_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) -> f32 {
        let Some(View::Eq(v)) = def.layout.view else { return 644.0 };
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        // Header: the bank picker, then the band strip.
        let bank = v.bank.and_then(|bp| def.param(bp).map(|p| p.format(val(bp)))).unwrap_or_default();
        let from = b.pills.len();
        self.win_header(b, vec![(PILL_BAND, -1, self.eq_band_pills(d, def, v), 8.0, true)]);
        self.dim_parked(d, def, v, b, from);
        let strip_x = b.boxes.last().map_or(WIN_W, |r| r.x / Z);
        b.rect(BOX_HEADER_RULE, strip_x - 17.0, 11.5, 1.0, 20.0);
        let p = b.pill(PILL_PICKER, v.bank.map_or(-1, idx), 0, strip_x - 34.0, 9.5, 0.0, &bank, false);
        p.name = s("Bank");
        p.w = -1.0; // right-aligned at x

        // Main card: band field + band knobs | type, slope | output, auto gain, analyser view.
        let view = self.devices.wins.analyzer.get(&d.id).copied().unwrap_or_default();
        let row = Row::main(410.0);
        let (knobs, pickers) = self.eq_band_items(d, def, v, 72.0, 60.0);
        let mut first = vec![Item::Blank(168.0)];
        first.extend(knobs);
        let auto = v.auto_gain.unwrap_or("auto_gain");
        self.win_card(
            d,
            def,
            b,
            row,
            vec![
                (first, 10.0),
                (pickers, 10.0),
                (
                    vec![
                        Item::Knob(v.output, "Output", 1, 60.0, false),
                        Item::Toggle(auto, "Auto Gain", false),
                        Item::Picker(MENU_ANALYZER, view.label().to_string(), "Analyzer", 60.0, false),
                    ],
                    10.0,
                ),
            ],
        );
        let (xs, _) = gutter(INSET, WIN_W - 2.0 * INSET, &[168.0 + 72.0 * 2.0 + 60.0 + 30.0, 98.0 * 2.0 + 10.0, 60.0 + 56.0 + 60.0 + 20.0]);
        self.eq_band_field(d, def, v, b, row, xs[0], 168.0);

        // Rack card: the section switch and the selected section's controls.
        let rack = Row::rack(528.0);
        let section = self.devices.wins.section.get(&d.id).copied().unwrap_or(0);
        let sel = self.eq_selected(d, v);
        let band = &v.bands[sel];
        let sections =
            Item::ActionPills(ACT_SECTION, vec!["Band", "Dynamics", "Warmth", "Valve", "Tame"], section, "Section", 324.0, false);
        let n = sel + 1;
        // Parameter ids are static strings of the definition: find the selected band's.
        let pid = |suffix: &str| -> &'static str {
            let want = format!("band{n}_{suffix}");
            def.params.iter().find(|p| p.id == want).map_or("", |p| p.id)
        };
        let clusters: Vec<(Vec<Item>, f32)> = match section {
            1 => {
                let dyn_on = band.dyn_on.is_some_and(|p| val(p) >= 0.5);
                let auto_on = val(pid("dyn_auto")) >= 0.5;
                vec![
                    (vec![sections], 10.0),
                    (
                        vec![
                            Item::Toggle(band.dyn_on.unwrap_or(""), "Dynamic", false),
                            Item::Knob(band.dyn_range.unwrap_or(""), "Range", 1, 60.0, !dyn_on),
                        ],
                        10.0,
                    ),
                    (
                        vec![
                            Item::Toggle(pid("dyn_auto"), "Auto", !dyn_on),
                            Item::Knob(pid("dyn_thresh"), "Threshold", 1, 60.0, !dyn_on || auto_on),
                            Item::Knob(pid("dyn_attack"), "Attack", 1, 60.0, !dyn_on),
                            Item::Knob(pid("dyn_release"), "Release", 1, 60.0, !dyn_on),
                        ],
                        10.0,
                    ),
                ]
            }
            2 => vec![
                (vec![sections], 10.0),
                (
                    vec![
                        Item::Knob("warmth_amount", "Warmth", 1, 60.0, false),
                        Item::Pills("warmth_slope", vec![("6 dB/oct", 0.0), ("12 dB/oct", 1.0)], "Slope", 156.0),
                        Item::Knob("warmth_tail", "Tail", 1, 60.0, false),
                    ],
                    10.0,
                ),
            ],
            3 => vec![
                (vec![sections], 10.0),
                (
                    vec![
                        Item::Toggle("valve_enabled", "Valve", false),
                        Item::Knob("valve_trim", "Trim", 1, 60.0, false),
                        Item::Knob("valve_mix", "Mix", 1, 60.0, false),
                    ],
                    10.0,
                ),
                (vec![Item::Pills("oversampling", vec![("2x", 0.0), ("4x", 1.0)], "Oversampling", 84.0)], 10.0),
            ],
            4 => {
                let t = self.devices.wins.tame_band.get(&d.id).copied().unwrap_or(0).min(3);
                let tid = |suffix: &str| -> &'static str {
                    let want = format!("tame{}_{suffix}", t + 1);
                    def.params.iter().find(|p| p.id == want).map_or("", |p| p.id)
                };
                let t_on = val(tid("enabled")) >= 0.5;
                vec![
                    (vec![sections], 10.0),
                    (vec![Item::Toggle("tame_enabled", "Tame", false), Item::Knob("tame_amount", "Amount", 1, 60.0, false)], 10.0),
                    (
                        vec![
                            Item::ActionPills(ACT_TAME_BAND, vec!["1", "2", "3", "4"], t, "Weighting", 136.0, false),
                            Item::Toggle(tid("enabled"), "On", false),
                            Item::Knob(tid("freq"), "Freq", 1, 60.0, !t_on),
                            Item::Knob(tid("q"), "Width", 1, 60.0, !t_on),
                            Item::Knob(tid("weight"), "Weight", 1, 60.0, !t_on),
                        ],
                        10.0,
                    ),
                ]
            }
            _ => {
                let shape = v.shape(val(band.kind));
                let bell = shape == Shape::Bell;
                // Overshoot shapes the corner of shelves and passes only.
                let corner = matches!(shape, Shape::LowShelf | Shape::HighShelf | Shape::HighPass | Shape::LowPass);
                vec![
                    (vec![sections], 10.0),
                    (
                        vec![
                            Item::Knob(band.overshoot.unwrap_or(""), "Overshoot", 1, 60.0, !corner),
                            Item::Toggle(band.prop_q.unwrap_or(""), "Prop Q", !bell),
                        ],
                        10.0,
                    ),
                    // Band drive saturates bells and shelves only.
                    (
                        vec![Item::ActionPills(
                            ACT_DRIVE,
                            vec!["Off", "Low", "Medium", "High"],
                            drive_step(val(pid("drive"))),
                            "Drive",
                            220.0,
                            !matches!(shape, Shape::Bell | Shape::LowShelf | Shape::HighShelf),
                        )],
                        10.0,
                    ),
                ]
            }
        };
        self.win_card(d, def, b, rack, clusters);
        644.0
    }
}
