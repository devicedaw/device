//! Auto Filter's window.

use super::{Builder, INSET, Item, PILL_CHOICE, PILL_PICKER, Row, WIN_W, gutter};
use crate::controller::Controller;
use dstudio_core::Device;
use dstudio_core::builtin::DeviceDef;

impl Controller {
    pub(super) fn auto_filter_window(&self, d: &Device, def: &'static DeviceDef, b: &mut Builder) -> f32 {
        let idx = |id: &str| def.index_of(id).map_or(-1, |i| i as i32);
        let val = |id: &str| def.param(id).map_or(0.0, |p| self.panel_value(d, def, p));
        let dj = val("mode") >= 0.5;
        let kind = val("filter_type").round() as i32;
        let slope = val("slope").round() as i32;
        let types: Vec<(String, bool, i32)> = ["LP", "HP", "BP", "Notch", "DJ"]
            .iter()
            .enumerate()
            .map(|(i, l)| (l.to_string(), if i == 4 { dj } else { !dj && kind == i as i32 }, i as i32))
            .collect();
        self.win_header(
            b,
            vec![
                (PILL_CHOICE, idx("slope"), vec![("12 dB/oct".into(), slope == 0, 0), ("24 dB/oct".into(), slope == 1, 1)], 8.0, true),
                (PILL_CHOICE, idx("filter_type"), types, 8.0, true),
            ],
        );
        let row = Row::main(462.0);
        let sync = val("lfo_sync") >= 0.5;
        let shape = def.param("lfo_shape").map(|p| p.format(val("lfo_shape"))).unwrap_or_default();
        let corner = if dj { "dj_position" } else { "frequency" };
        let rate = if sync { "lfo_rate_sync" } else { "lfo_rate_free" };
        self.win_card(
            d,
            def,
            b,
            row,
            vec![
                (
                    vec![
                        Item::Knob(corner, "Freq", 2, 60.0, false),
                        Item::Knob("resonance", "Reso", 2, 52.0, false),
                        Item::Knob("drive", "Drive", 1, 54.0, false),
                    ],
                    14.0,
                ),
                (
                    vec![
                        Item::Knob("env_amount", "Env", 2, 62.0, dj),
                        Item::Knob("env_attack", "Attack", 1, 62.0, dj),
                        Item::Knob("env_release", "Release", 1, 58.0, dj),
                    ],
                    14.0,
                ),
                (
                    vec![
                        Item::Knob("lfo_amount", "LFO", 2, 52.0, dj),
                        Item::Knob(rate, "Rate", 2, 64.0, dj),
                        Item::Blank(108.0),
                        Item::Knob("lfo_stereo", "Stereo", 1, 54.0, dj),
                    ],
                    14.0,
                ),
                (vec![Item::Knob("mix", "Mix", 1, 52.0, false)], 14.0),
            ],
        );
        // LFO mode field: Free / Sync over the shape picker (in the Blank column).
        let (xs, _) = gutter(INSET, WIN_W - 2.0 * INSET, &[194.0, 210.0, 320.0, 52.0]);
        let fx = xs[2] + 52.0 + 14.0 + 64.0 + 14.0;
        let top = row.top();
        let rw = Builder::row_w(&["Free", "Sync"], 2.0);
        let start = b.pills.len();
        b.pill_row(
            PILL_CHOICE,
            idx("lfo_sync"),
            fx + (108.0 - rw) / 2.0,
            top + 14.0,
            &[("Free".into(), !sync, 0), ("Sync".into(), sync, 1)],
            2.0,
            true,
        );
        b.pill(PILL_PICKER, idx("lfo_shape"), 0, fx + 54.0, top + row.picker, 0.0, &shape, false);
        b.name(fx, 108.0, row.name_y(), "Shape", dj);
        if dj {
            for p in &mut b.pills[start..] {
                p.inert = true;
            }
        }
        584.0
    }
}
